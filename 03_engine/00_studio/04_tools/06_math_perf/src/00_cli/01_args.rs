// 代码风格鸿蒙化
// USD 未涉及：只量数学库耗时 / 带宽 / 分配 / 误差，不认场景
//! 参数：`--vertices` / `--rounds` / `--threads` / `--mem-bandwidth-gbs` / `--suite` / `--check` / `-h`。

/// 用法文本。
pub const USAGE: &str = "\
用法：cargo run --release -p math_perf -- [选项]

  --vertices <N>            顶点数，默认 1000000（百万面负载；常见 100 万 ~ 300 万）
  --rounds <N>              每个用例计时轮数，取中位数，默认 5（至少 3）
  --threads <N>             多核加速比用线程数，默认逻辑核数
  --mem-bandwidth-gbs <X>   单核流式访存实测带宽基线 GB/s（算「有效带宽占基线 %」），默认 27（本机实测上限）；可按机器覆盖
  --suite <f32|f64>         被测内核：f32 渲染热路径（render_f32，默认）或 f64 Array 套件
  --check                   有指标未达「合格线」时返回 1（优化回归门禁）
  -h, --help                打这段";

/// 被测内核套件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suite {
    /// 渲染热路径 f32 批量内核（`render_f32`）。
    F32,
    /// f64 `Array` 公开 API。
    F64,
}

impl Suite {
    /// 中文标签。
    pub fn label(self) -> &'static str {
        match self {
            Suite::F32 => "f32 渲染热路径",
            Suite::F64 => "f64 Array",
        }
    }
}

/// 一次运行的参数。
#[derive(Clone, Debug, PartialEq)]
pub struct Args {
    /// 顶点数。
    pub vertices: usize,
    /// 计时轮数（取中位数）。
    pub rounds: usize,
    /// 多核加速比的线程数；`None` = 用逻辑核数。
    pub threads: Option<usize>,
    /// 单核流式访存实测带宽基线（GB/s），用于算有效带宽占比。
    pub bandwidth_gbs: f64,
    /// 被测套件。
    pub suite: Suite,
    /// 有指标未达合格线时返回 1。
    pub check: bool,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            vertices: 1_000_000,
            rounds: 5,
            threads: None,
            bandwidth_gbs: 27.0,
            suite: Suite::F32,
            check: false,
        }
    }
}

fn parse_usize(flag: &str, raw: &str) -> Result<usize, String> {
    raw.parse::<usize>()
        .map_err(|_| format!("{flag} 要一个正整数，收到 `{raw}`"))
}

/// 解析命令行（不含程序名）。
pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--vertices" => {
                i += 1;
                let raw = argv.get(i).ok_or("--vertices 后面要跟顶点数")?;
                let n = parse_usize("--vertices", raw)?;
                if n == 0 {
                    return Err("--vertices 至少为 1".to_string());
                }
                out.vertices = n;
            }
            "--rounds" => {
                i += 1;
                let raw = argv.get(i).ok_or("--rounds 后面要跟轮数")?;
                let n = parse_usize("--rounds", raw)?;
                if n < 3 {
                    return Err("--rounds 至少 3，轮数太少中位数不稳".to_string());
                }
                out.rounds = n;
            }
            "--threads" => {
                i += 1;
                let raw = argv.get(i).ok_or("--threads 后面要跟线程数")?;
                let n = parse_usize("--threads", raw)?;
                if n == 0 {
                    return Err("--threads 至少为 1".to_string());
                }
                out.threads = Some(n);
            }
            "--mem-bandwidth-gbs" => {
                i += 1;
                let raw = argv
                    .get(i)
                    .ok_or("--mem-bandwidth-gbs 后面要跟 GB/s 数值")?;
                let v = raw
                    .parse::<f64>()
                    .map_err(|_| format!("--mem-bandwidth-gbs 要一个正数，收到 `{raw}`"))?;
                if !v.is_finite() || v <= 0.0 {
                    return Err("--mem-bandwidth-gbs 要一个正的有限数".to_string());
                }
                out.bandwidth_gbs = v;
            }
            "--suite" => {
                i += 1;
                let raw = argv.get(i).ok_or("--suite 后面要跟 f32 或 f64")?;
                out.suite = match raw.as_str() {
                    "f32" => Suite::F32,
                    "f64" => Suite::F64,
                    _ => return Err(format!("--suite 只能是 f32 或 f64，收到 `{raw}`")),
                };
            }
            "--check" => out.check = true,
            other => return Err(format!("不认识的参数 `{other}`")),
        }
        i += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{parse, Args};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn defaults_are_million_vertices() {
        let a = parse(&args(&[])).expect("空参数合法");
        assert_eq!(a, Args::default());
        assert_eq!(a.vertices, 1_000_000);
        assert_eq!(a.rounds, 5);
        assert_eq!(a.threads, None);
        assert!((a.bandwidth_gbs - 27.0).abs() < 1e-12);
        assert_eq!(a.suite, super::Suite::F32);
        assert!(!a.check);
    }

    #[test]
    fn custom_values_parse() {
        let a = parse(&args(&[
            "--vertices",
            "3000000",
            "--rounds",
            "7",
            "--threads",
            "8",
            "--mem-bandwidth-gbs",
            "80",
            "--suite",
            "f64",
            "--check",
        ]))
        .expect("合法参数");
        assert_eq!(a.vertices, 3_000_000);
        assert_eq!(a.rounds, 7);
        assert_eq!(a.threads, Some(8));
        assert!((a.bandwidth_gbs - 80.0).abs() < 1e-12);
        assert_eq!(a.suite, super::Suite::F64);
        assert!(a.check);
    }

    #[test]
    fn bad_values_rejected() {
        assert!(parse(&args(&["--vertices", "0"])).is_err());
        assert!(parse(&args(&["--vertices", "abc"])).is_err());
        assert!(parse(&args(&["--rounds", "2"])).is_err());
        assert!(parse(&args(&["--threads", "0"])).is_err());
        assert!(parse(&args(&["--mem-bandwidth-gbs", "0"])).is_err());
        assert!(parse(&args(&["--mem-bandwidth-gbs", "NaN"])).is_err());
        assert!(parse(&args(&["--suite", "f16"])).is_err());
        assert!(parse(&args(&["--vertices"])).is_err());
    }

    #[test]
    fn unknown_flag_errors() {
        assert!(parse(&args(&["--vertex", "1000"])).is_err());
    }
}
