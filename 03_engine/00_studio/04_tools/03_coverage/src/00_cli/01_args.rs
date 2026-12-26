//! 参数：`--api <目录>` / `--emit` / `--lib <名>` / `-h`。

use std::path::{Path, PathBuf};

/// 用法文本。
pub const USAGE: &str = "\
用法：cargo run -p coverage -- [选项]

  --api <目录>     02_API 目录，默认从 crate 目录向上逐级查找仓库根的 02_API；
                  递归扫子目录里的 lN_geom23_*.md
  --lib <名字>     只统计某个库，可重复（如 --lib math）
  --emit           给「可补」的每条打一段探针模板，直接能抄进 registry
  -h, --help       打这段

退出码：0 没有欠账 / 1 还有可补 / 2 参数或清单错误";

/// 默认清单目录：从本 crate 目录逐级向上找第一个含 `02_API` 的祖先（仓库根口径，不依赖固定层级）；
/// 都找不到时退回旧的固定层级（仅用于给出可读的报错路径）。
pub fn default_api_dir() -> PathBuf {
    let start = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cursor = Some(start);
    while let Some(dir) = cursor {
        let candidate = dir.join("02_API");
        if candidate.is_dir() {
            return candidate;
        }
        cursor = dir.parent();
    }
    start.join("..").join("..").join("..").join("..").join("02_API")
}

/// 一次运行的参数。
#[derive(Debug)]
pub struct Args {
    /// 清单目录。
    pub api_dir: Option<PathBuf>,
    /// 只看这些库；空表示全部。
    pub libs: Vec<String>,
    /// 输出探针模板。
    pub emit: bool,
}

/// 解析命令行（不含程序名）。
pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut out = Args {
        api_dir: None,
        libs: Vec::new(),
        emit: false,
    };

    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "-h" | "--help" => return Err("这是帮助".to_string()),
            "--emit" => out.emit = true,
            "--api" => {
                i += 1;
                let p = argv.get(i).ok_or("--api 后面要跟目录")?;
                out.api_dir = Some(PathBuf::from(p));
            }
            "--lib" => {
                i += 1;
                let name = argv.get(i).ok_or("--lib 后面要跟库名，如 --lib math")?;
                out.libs.push(name.clone());
            }
            other => return Err(format!("不认识的参数 `{other}`")),
        }
        i += 1;
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{default_api_dir, parse};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn defaults_point_at_02_api() {
        let d = default_api_dir();
        assert!(
            d.ends_with("02_API"),
            "默认目录要指向 02_API：{}",
            d.display()
        );
    }

    #[test]
    fn emit_and_lib_parse() {
        let a = parse(&args(&["--emit", "--lib", "math"])).expect("合法");
        assert!(a.emit);
        assert_eq!(a.libs, vec!["math"]);
    }

    #[test]
    fn unknown_flag_errors() {
        assert!(parse(&args(&["--emm"])).is_err(), "拼错的参数要报错");
    }
}
