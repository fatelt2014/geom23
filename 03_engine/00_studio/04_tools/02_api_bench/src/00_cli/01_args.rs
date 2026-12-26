//! 参数：`--lib <名>` / `--batches <N>` / `-h`。

/// 用法文本。
pub const USAGE: &str = "\
用法：cargo run --release -p api_bench -- [选项]

  --lib <名字>      只基准某个库，可重复（如 --lib math）
  --batches <N>     每条的采样批数，默认 200；批越大分位越稳、越慢
  -h, --help        打这段

批大小不用管：按条目的档位自动推（纯标量 1000 / 小分配 1000 / 重活 100），
保证总调用数在 20 万上下。";

/// 一次运行的参数。
#[derive(Debug)]
pub struct Args {
    /// 只看这些库；空表示全部。
    pub libs: Vec<String>,
    /// 采样批数；`None` 用默认。
    pub batches: Option<u64>,
}

/// 解析命令行（不含程序名）。
pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut out = Args {
        libs: Vec::new(),
        batches: None,
    };

    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "-h" | "--help" => return Err("这是帮助".to_string()),
            "--lib" => {
                i += 1;
                let name = argv.get(i).ok_or("--lib 后面要跟库名，如 --lib math")?;
                out.libs.push(name.clone());
            }
            "--batches" => {
                i += 1;
                let raw = argv.get(i).ok_or("--batches 后面要跟批数")?;
                let n = raw
                    .parse::<u64>()
                    .map_err(|_| format!("--batches 要一个正整数，收到 `{raw}`"))?;
                // 至少 20 批：样本太少算不出 p99。
                if n < 20 {
                    return Err("--batches 至少 20，否则 p99 没有意义".to_string());
                }
                out.batches = Some(n);
            }
            other => return Err(format!("不认识的参数 `{other}`")),
        }
        i += 1;
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::parse;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn defaults_are_empty() {
        let a = parse(&args(&[])).expect("空参数合法");
        assert!(a.libs.is_empty());
        assert!(a.batches.is_none());
    }

    #[test]
    fn batches_below_20_rejected() {
        assert!(parse(&args(&["--batches", "10"])).is_err(), "p99 要够样本");
        assert!(parse(&args(&["--batches", "20"])).is_ok());
    }

    #[test]
    fn unknown_flag_errors() {
        assert!(parse(&args(&["--batch", "1"])).is_err());
    }
}
