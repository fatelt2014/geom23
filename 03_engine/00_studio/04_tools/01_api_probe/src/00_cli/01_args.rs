//! 参数解析：手写，零依赖（家族底线）。
//!
//! 只认四个：`--lib <名>`（可重复）、`--repeat <N>`、`--list`、`-h`。
//! 不认识的参数当场报错，不做「猜用户想干什么」——小工具的错要喊出来。

/// 用法文本，出错时跟着错误一起打。
pub const USAGE: &str = "\
用法：cargo run -p api_probe -- [选项]

  --lib <名字>     只跑某个库的探针，可重复（如 --lib math --lib contracts）
  --repeat <N>     覆盖每条探针的循环次数（默认按条目自带的，细粒度 1e7）
  --list           只列清单，不跑
  --strict         有 err 也算失败（默认只有 panic 才让退出码非 0）
  -h, --help       打这段

退出码：0 正常（含「被测 API 自己报的 err」）/ 1 有 panic 或 --strict 下有 err / 2 参数错误

为什么要 --strict：探针里故意造了失败样本（如传 NaN），它们 err 是**预期**的，
不加 --strict 时不该让整次运行看起来像挂了；给 CI 用就加 --strict。";

/// 一次运行的全部参数。
#[derive(Debug)]
pub struct Args {
    /// 要跑的库；空表示全跑。
    pub libs: Vec<String>,
    /// 覆盖所有条目的循环次数。
    pub repeat: Option<u64>,
    /// 只列清单。
    pub list: bool,
    /// 有 err 也让退出码非 0（默认只有 panic 才非 0）。
    pub strict: bool,
}

/// 解析命令行（不含程序名）。
pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut out = Args {
        libs: Vec::new(),
        repeat: None,
        list: false,
        strict: false,
    };

    let mut i = 0;
    while i < argv.len() {
        let arg = argv[i].as_str();
        match arg {
            "-h" | "--help" => return Err("这是帮助".to_string()),
            "--list" => out.list = true,
            "--strict" => out.strict = true,
            "--lib" => {
                i += 1;
                let name = argv.get(i).ok_or("--lib 后面要跟库名，如 --lib math")?;
                out.libs.push(name.clone());
            }
            "--repeat" => {
                i += 1;
                let raw = argv
                    .get(i)
                    .ok_or("--repeat 后面要跟次数，如 --repeat 1000")?;
                let n = raw
                    .parse::<u64>()
                    .map_err(|_| format!("--repeat 要一个正整数，收到 `{raw}`"))?;
                if n == 0 {
                    return Err("--repeat 不能是 0".to_string());
                }
                out.repeat = Some(n);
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
    fn empty_means_run_all() {
        let a = parse(&args(&[])).expect("空参数合法");
        assert!(a.libs.is_empty());
        assert!(!a.list);
        assert!(a.repeat.is_none());
    }

    #[test]
    fn lib_can_repeat() {
        let a = parse(&args(&["--lib", "math", "--lib", "contracts"])).expect("多次 --lib");
        assert_eq!(a.libs, vec!["math", "contracts"]);
    }

    #[test]
    fn repeat_zero_is_rejected() {
        assert!(parse(&args(&["--repeat", "0"])).is_err(), "0 次没法取均值");
    }

    #[test]
    fn unknown_flag_is_an_error() {
        let e = parse(&args(&["--libs", "math"])).expect_err("拼错的参数要报错");
        assert!(e.contains("--libs"), "错误里要指明是哪个参数：{e}");
    }

    #[test]
    fn missing_value_names_the_flag() {
        let e = parse(&args(&["--lib"])).expect_err("--lib 缺值");
        assert!(e.contains("--lib"), "错误里要指明是哪个参数：{e}");
    }
}
