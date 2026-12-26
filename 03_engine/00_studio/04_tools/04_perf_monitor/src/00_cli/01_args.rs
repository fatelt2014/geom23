//! 参数：`--seconds <N>` / `--interval <MS>` / `--port <PORT>` / `--stdin` / `--demo` / `--fps <HZ>` / `-h`。

use crate::frames::Source;

/// 用法文本。
pub const USAGE: &str = "\
用法：cargo run --release -p perf_monitor -- [选项]

  --seconds <N>     采样总时长（秒），默认 10
  --interval <MS>   采样节拍（毫秒），默认 1000；最小 200
                    （Windows 性能计数器自身约 1 s 刷新一次，低于 1 s 的节拍读到的是同一份计数）
  --port <PORT>     FPS 帧标记来源：监听 127.0.0.1:PORT，每个 UDP 数据报 = 一帧
  --stdin           FPS 帧标记来源：标准输入，每行 = 一帧
  --demo            帧标记来源：内置演示节拍器（自检工具用）
  --fps <HZ>        --demo 的帧率，默认 60
  -h, --help        打这段

不给帧源时只统计 CPU / GPU，FPS 与 ms 两列显示 --。
--port / --stdin / --demo 三选一。";

/// 采样节拍下限（毫秒）：再快读到的还是同一份性能计数。
pub const MIN_INTERVAL_MS: u64 = 200;

/// 一次运行的参数。
#[derive(Clone, Debug, PartialEq)]
pub struct Args {
    /// 采样总时长（秒）。
    pub seconds: f64,
    /// 采样节拍（毫秒）。
    pub interval_ms: u64,
    /// FPS 帧标记来源；`None` 表示不接帧源（FPS / ms 显示 `--`）。
    pub frame_source: Option<Source>,
}

/// 解析命令行（不含程序名）。
pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut seconds = 10.0_f64;
    let mut interval_ms = 1000_u64;
    let mut frame_source: Option<Source> = None;
    let mut fps: Option<f64> = None;

    let mut set_source = |source: Source| -> Result<(), String> {
        if frame_source.is_some() {
            return Err("--port / --stdin / --demo 只能给一个".to_string());
        }
        frame_source = Some(source);
        Ok(())
    };

    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "-h" | "--help" => return Err("这是帮助".to_string()),
            "--seconds" => {
                i += 1;
                let raw = argv.get(i).ok_or("--seconds 后面要跟秒数")?;
                let n = raw
                    .parse::<f64>()
                    .map_err(|_| format!("--seconds 要一个正数，收到 `{raw}`"))?;
                if !n.is_finite() || n <= 0.0 {
                    return Err(format!("--seconds 要一个正数，收到 `{raw}`"));
                }
                seconds = n;
            }
            "--interval" => {
                i += 1;
                let raw = argv.get(i).ok_or("--interval 后面要跟毫秒数")?;
                let n = raw
                    .parse::<u64>()
                    .map_err(|_| format!("--interval 要一个整数毫秒，收到 `{raw}`"))?;
                if n < MIN_INTERVAL_MS {
                    return Err(format!(
                        "--interval 至少 {MIN_INTERVAL_MS} ms（性能计数器约 1 s 才刷新一次）"
                    ));
                }
                interval_ms = n;
            }
            "--port" => {
                i += 1;
                let raw = argv.get(i).ok_or("--port 后面要跟端口号")?;
                let port = raw
                    .parse::<u16>()
                    .map_err(|_| format!("--port 要 1..=65535，收到 `{raw}`"))?;
                if port == 0 {
                    return Err("--port 要 1..=65535，收到 0".to_string());
                }
                set_source(Source::Port(port))?;
            }
            "--stdin" => set_source(Source::Stdin)?,
            "--demo" => set_source(Source::Demo(60.0))?,
            "--fps" => {
                i += 1;
                let raw = argv.get(i).ok_or("--fps 后面要跟帧率")?;
                let hz = raw
                    .parse::<f64>()
                    .map_err(|_| format!("--fps 要一个正数，收到 `{raw}`"))?;
                if !hz.is_finite() || hz <= 0.0 || hz > 1000.0 {
                    return Err(format!("--fps 要落在 (0, 1000]，收到 `{raw}`"));
                }
                fps = Some(hz);
            }
            other => return Err(format!("不认识的参数 `{other}`")),
        }
        i += 1;
    }

    if let Some(hz) = fps {
        match frame_source {
            Some(Source::Demo(_)) => frame_source = Some(Source::Demo(hz)),
            _ => return Err("--fps 只配合 --demo 使用".to_string()),
        }
    }

    Ok(Args {
        seconds,
        interval_ms,
        frame_source,
    })
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::frames::Source;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn defaults_are_ten_seconds_one_second_tick_and_no_frame_source() {
        let a = parse(&args(&[])).expect("空参数合法");
        assert_eq!(a.seconds, 10.0);
        assert_eq!(a.interval_ms, 1000);
        assert!(a.frame_source.is_none());
    }

    #[test]
    fn interval_below_the_minimum_is_rejected() {
        assert!(parse(&args(&["--interval", "100"])).is_err());
        assert_eq!(
            parse(&args(&["--interval", "200"])).unwrap().interval_ms,
            200
        );
    }

    #[test]
    fn seconds_must_be_positive_and_finite() {
        assert!(parse(&args(&["--seconds", "0"])).is_err());
        assert!(parse(&args(&["--seconds", "-1"])).is_err());
        assert!(parse(&args(&["--seconds", "NaN"])).is_err());
        assert_eq!(parse(&args(&["--seconds", "2.5"])).unwrap().seconds, 2.5);
    }

    #[test]
    fn frame_sources_are_exclusive() {
        assert_eq!(
            parse(&args(&["--port", "47800"])).unwrap().frame_source,
            Some(Source::Port(47800))
        );
        assert_eq!(
            parse(&args(&["--stdin"])).unwrap().frame_source,
            Some(Source::Stdin)
        );
        assert!(parse(&args(&["--demo", "--stdin"])).is_err());
        assert!(parse(&args(&["--port", "47800", "--demo"])).is_err());
    }

    #[test]
    fn port_zero_and_bad_port_are_rejected() {
        assert!(parse(&args(&["--port", "0"])).is_err());
        assert!(parse(&args(&["--port", "70000"])).is_err());
        assert!(parse(&args(&["--port"])).is_err());
    }

    #[test]
    fn fps_only_applies_to_demo() {
        assert_eq!(
            parse(&args(&["--demo", "--fps", "120"]))
                .unwrap()
                .frame_source,
            Some(Source::Demo(120.0))
        );
        assert_eq!(
            parse(&args(&["--fps", "120", "--demo"]))
                .unwrap()
                .frame_source,
            Some(Source::Demo(120.0))
        );
        assert!(parse(&args(&["--fps", "120"])).is_err());
        assert!(parse(&args(&["--stdin", "--fps", "120"])).is_err());
        assert!(parse(&args(&["--demo", "--fps", "0"])).is_err());
    }

    #[test]
    fn unknown_flag_errors() {
        assert!(parse(&args(&["--duration", "5"])).is_err());
    }
}
