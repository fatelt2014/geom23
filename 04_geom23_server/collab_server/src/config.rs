// USD 符合性待核：未过契约 §21 三闸
//! 服务端配置与命令行解析。
//!
//! 不引入 `clap`：服务端只有 5 个参数，手写 40 行就够，也省掉一个在无人值守环境里
//! 出问题时说不清的依赖（argparse 库对「未知参数是报错还是忽略」的处理各有脾气）。
//!
//! ## 参数
//!
//! ```text
//! --bind <ip>            监听地址，默认 127.0.0.1（默认不对外，避免误暴露）
//! --port <u16>           监听端口，默认 7777
//! --history <n>          保留命令条数，默认 2000
//! --history-secs <n>     保留时长（秒），默认 1800
//! --asset-dir <path>     资产目录，默认 ./geom23-assets
//! --asset-max <bytes>    单个资产上限，默认 64 MiB
//! -h, --help             打印用法
//! -V, --version          打印版本
//! ```
//!
//! ## 两个约定
//!
//! 1. **默认只绑 127.0.0.1**。绑 `0.0.0.0` 是显式动作，因为它是「把编辑器和命令日志
//!    暴露给整个网络」的决定，不该由默认值替用户做。
//! 2. **保留窗口有两个维度（条数、时长），取先到者**。只按条数会让一个安静的下午之后
//!    重连拿到三天前的命令；只按时长会让高频编辑时内存爆掉。

use std::fmt;
use std::path::PathBuf;

/// 服务端配置。全部字段都有默认值，命令行只覆盖显式给出的项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    /// 监听地址。默认 `127.0.0.1`。
    pub bind: String,
    /// 监听端口。默认 `7777`。
    pub port: u16,
    /// 保留的命令条数。
    pub history: usize,
    /// 保留的命令时长（秒）。
    pub history_secs: u64,
    /// 资产目录。
    pub asset_dir: PathBuf,
    /// 单个资产上限（字节）。
    pub asset_max_bytes: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".to_owned(),
            port: 7777,
            history: 2000,
            history_secs: 1800,
            asset_dir: PathBuf::from("geom23-assets"),
            asset_max_bytes: 64 * 1024 * 1024,
        }
    }
}

impl ServerConfig {
    /// 监听地址的完整写法，`--bind` + `--port` 的组合结果。
    pub fn addr(&self) -> String {
        format!("{}:{}", self.bind, self.port)
    }

    /// 校验。**在绑定端口之前调用**，避免「连得上但一加资产就失败」。
    pub fn validate(&self) -> Result<(), CliError> {
        if self.port == 0 {
            return Err(CliError::BadValue("--port", "不能为 0"));
        }
        if self.history == 0 && self.history_secs == 0 {
            return Err(CliError::BadValue(
                "--history/--history-secs",
                "不能同时为 0，否则重连永远只能拉快照",
            ));
        }
        if self.asset_max_bytes == 0 {
            return Err(CliError::BadValue("--asset-max", "不能为 0"));
        }
        Ok(())
    }
}

/// 解析结果。`--help` / `--version` 也是命令，便于 `main` 统一映射退出码。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    Run(ServerConfig),
}

/// 参数错误。文案直接面向执行者，所以带上是哪个参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    /// 未知参数。
    UnknownFlag(String),
    /// 需要值但没给。
    MissingValue(&'static str),
    /// 值不合法。
    BadValue(&'static str, &'static str),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFlag(flag) => write!(f, "未知参数：{flag}（--help 看用法）"),
            Self::MissingValue(flag) => write!(f, "{flag} 需要一个值"),
            Self::BadValue(flag, why) => write!(f, "{flag} 的值不合法：{why}"),
        }
    }
}

impl std::error::Error for CliError {}

/// 用法文本。
pub const USAGE: &str = "\
geom23-collab — geom23 协作服务端（骨架，协议尚未实现）

用法：
  geom23-collab [选项]

选项：
  --bind <ip>          监听地址，默认 127.0.0.1
  --port <u16>         监听端口，默认 7777
  --history <n>        保留命令条数，默认 2000
  --history-secs <n>   保留时长（秒），默认 1800
  --asset-dir <path>   资产目录，默认 ./geom23-assets
  --asset-max <bytes>  单个资产上限，默认 67108864
  -h, --help           打印用法
  -V, --version        打印版本
";

/// 解析命令行参数（不含 `argv[0]`）。
pub fn parse<I>(args: I) -> Result<Command, CliError>
where
    I: IntoIterator<Item = String>,
{
    let mut config = ServerConfig::default();
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--bind" => config.bind = take(&mut iter, "--bind")?,
            "--port" => config.port = number(&mut iter, "--port")?,
            "--history" => config.history = number(&mut iter, "--history")?,
            "--history-secs" => config.history_secs = number(&mut iter, "--history-secs")?,
            "--asset-dir" => config.asset_dir = PathBuf::from(take(&mut iter, "--asset-dir")?),
            "--asset-max" => config.asset_max_bytes = number(&mut iter, "--asset-max")?,
            other => return Err(CliError::UnknownFlag(other.to_owned())),
        }
    }

    config.validate()?;
    Ok(Command::Run(config))
}

fn take<I>(iter: &mut I, flag: &'static str) -> Result<String, CliError>
where
    I: Iterator<Item = String>,
{
    iter.next().ok_or(CliError::MissingValue(flag))
}

fn number<I, T>(iter: &mut I, flag: &'static str) -> Result<T, CliError>
where
    I: Iterator<Item = String>,
    T: std::str::FromStr,
{
    let raw = take(iter, flag)?;
    raw.parse::<T>()
        .map_err(|_| CliError::BadValue(flag, "不是合法数字"))
}

// TODO(M5): --tls-cert / --tls-key（WSS 需要），以及从环境变量（GEOM23_COLLAB_*）读默认值。

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, CliError> {
        parse(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn defaults_are_loopback_and_documented() {
        let Command::Run(cfg) = parse_args(&[]).unwrap() else {
            panic!("无参数应进入运行模式");
        };
        assert_eq!(cfg.bind, "127.0.0.1");
        assert_eq!(cfg.port, 7777);
        assert_eq!(cfg.history, 2000);
        assert_eq!(cfg.history_secs, 1800);
        assert_eq!(cfg.addr(), "127.0.0.1:7777");
    }

    #[test]
    fn overrides_are_applied() {
        let Command::Run(cfg) =
            parse_args(&["--bind", "0.0.0.0", "--port", "9001", "--asset-max", "1024"]).unwrap()
        else {
            panic!("应进入运行模式");
        };
        assert_eq!(cfg.addr(), "0.0.0.0:9001");
        assert_eq!(cfg.asset_max_bytes, 1024);
    }

    #[test]
    fn help_and_version_short_circuit() {
        assert_eq!(parse_args(&["--help"]).unwrap(), Command::Help);
        assert_eq!(parse_args(&["-V"]).unwrap(), Command::Version);
        // 即使后面跟着非法参数，也先返回 help。
        assert_eq!(parse_args(&["-h", "--nope"]).unwrap(), Command::Help);
    }

    #[test]
    fn bad_input_is_rejected_with_the_flag_name() {
        assert_eq!(
            parse_args(&["--port"]).unwrap_err(),
            CliError::MissingValue("--port")
        );
        assert_eq!(
            parse_args(&["--port", "abc"]).unwrap_err(),
            CliError::BadValue("--port", "不是合法数字")
        );
        assert_eq!(
            parse_args(&["--nope"]).unwrap_err(),
            CliError::UnknownFlag("--nope".to_owned())
        );
        // 端口 0 会被系统随机分配，运维会以为「服务起来了但连不上」。
        assert_eq!(
            parse_args(&["--port", "0"]).unwrap_err(),
            CliError::BadValue("--port", "不能为 0")
        );
    }

    #[test]
    fn both_history_windows_zero_is_rejected() {
        assert_eq!(
            parse_args(&["--history", "0", "--history-secs", "0"]).unwrap_err(),
            CliError::BadValue("--history/--history-secs", "不能同时为 0，否则重连永远只能拉快照")
        );
    }
}