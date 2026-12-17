// USD 符合性待核：未过契约 §21 三闸
//! MCP 服务端配置与命令行解析。
//!
//! ## 参数
//!
//! ```text
//! --stdio                   stdio 传输（默认，也是当前唯一实现）
//! --http <addr>             Streamable HTTP 传输（预留，未实现）
//! --workspace <path>        允许访问的工程根目录，可重复；不指定则只读当前目录
//! --max-result-bytes <n>    单次返回上限，默认 65536（64 KB）
//! --timeout-secs <n>        单次工具调用超时，默认 120
//! --allow-write             允许执行会改状态的工具（默认只读）
//! -h, --help                打印用法
//! -V, --version             打印版本
//! ```
//!
//! ## 为什么默认只读
//!
//! 宿主（AI 客户端）拉起这个进程时，用户往往还没意识到「它现在能改我的工程」。
//! 默认只读、`--allow-write` 显式打开，是个便宜的保险：
//!
//! - 只读时 `tools/call` 遇到写工具，返回**正常结果** `isError: true` +
//!   「当前以只读模式运行，请用 --allow-write 启动」——不是 JSON-RPC 错误，
//!   因为这不是协议故障，AI 看到说明后能自己调整策略。
//! - 这个「返回 isError 还是报错」的分界，与 `engine::ai::mcp` 里写的一致。
//!
//! ## `--workspace` 的意义
//!
//! 没有它，工具能读整个文件系统。有了它，所有路径先做「规范化后是否在前缀内」的判断。
//! 判断必须在服务端做，且**不能只做字符串前缀比较**（`/a/b` 与 `/a/bc` 会误判），
//! 要按路径分段比较。

use std::fmt;
use std::path::PathBuf;

/// 传输方式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    /// stdio：一行一条 JSON。
    Stdio,
    /// Streamable HTTP（预留）。
    Http(String),
}

/// 服务端配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpConfig {
    /// 传输方式。
    pub transport: Transport,
    /// 允许访问的根目录；空表示「当前工作目录」。
    pub workspaces: Vec<PathBuf>,
    /// 单次返回上限（字节）。
    pub max_result_bytes: u64,
    /// 单次调用超时（秒）。
    pub timeout_secs: u64,
    /// 是否允许会改变状态的工具。
    pub allow_write: bool,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            transport: Transport::Stdio,
            workspaces: Vec::new(),
            max_result_bytes: 64 * 1024,
            timeout_secs: 120,
            allow_write: false,
        }
    }
}

impl McpConfig {
    /// 校验。工具表初始化之前调用。
    pub fn validate(&self) -> Result<(), CliError> {
        if self.max_result_bytes == 0 {
            return Err(CliError::BadValue("--max-result-bytes", "不能为 0"));
        }
        if self.timeout_secs == 0 {
            return Err(CliError::BadValue("--timeout-secs", "不能为 0"));
        }
        Ok(())
    }
}

/// 解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    Run(McpConfig),
}

/// 参数错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    UnknownFlag(String),
    MissingValue(&'static str),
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
geom23-mcp — geom23 MCP 服务端（骨架，协议尚未实现）

用法：
  geom23-mcp [选项]

选项：
  --stdio                 stdio 传输（默认）
  --http <addr>           Streamable HTTP 传输（预留，未实现）
  --workspace <path>      允许访问的工程根目录，可重复
  --max-result-bytes <n>  单次返回上限，默认 65536
  --timeout-secs <n>      单次调用超时（秒），默认 120
  --allow-write           允许执行会改状态的工具（默认只读）
  -h, --help              打印用法
  -V, --version           打印版本
";

/// 解析命令行参数（不含 `argv[0]`）。
pub fn parse<I>(args: I) -> Result<Command, CliError>
where
    I: IntoIterator<Item = String>,
{
    let mut config = McpConfig::default();
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--stdio" => config.transport = Transport::Stdio,
            "--http" => config.transport = Transport::Http(take(&mut iter, "--http")?),
            "--workspace" => config.workspaces.push(PathBuf::from(take(&mut iter, "--workspace")?)),
            "--max-result-bytes" => config.max_result_bytes = number(&mut iter, "--max-result-bytes")?,
            "--timeout-secs" => config.timeout_secs = number(&mut iter, "--timeout-secs")?,
            "--allow-write" => config.allow_write = true,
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

// TODO(M5): 环境变量兜底（GEOM23_MCP_*），供宿主只能配 command+args 时使用。

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, CliError> {
        parse(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn defaults_are_stdio_and_read_only() {
        let Command::Run(cfg) = parse_args(&[]).unwrap() else {
            panic!("无参数应进入运行模式");
        };
        assert_eq!(cfg.transport, Transport::Stdio);
        assert!(!cfg.allow_write, "默认必须是只读：宿主拉起时用户还没同意被改工程");
        assert_eq!(cfg.max_result_bytes, 64 * 1024);
        assert_eq!(cfg.timeout_secs, 120);
        assert!(cfg.workspaces.is_empty());
    }

    #[test]
    fn workspace_is_repeatable() {
        let Command::Run(cfg) = parse_args(&["--workspace", "a", "--workspace", "b"]).unwrap()
        else {
            panic!("应进入运行模式");
        };
        assert_eq!(cfg.workspaces, vec![PathBuf::from("a"), PathBuf::from("b")]);
    }

    #[test]
    fn http_is_parsed_but_not_implemented_yet() {
        let Command::Run(cfg) = parse_args(&["--http", "127.0.0.1:9000"]).unwrap() else {
            panic!("应进入运行模式");
        };
        assert_eq!(cfg.transport, Transport::Http("127.0.0.1:9000".to_owned()));
    }

    #[test]
    fn bad_input_is_rejected() {
        assert_eq!(
            parse_args(&["--workspace"]).unwrap_err(),
            CliError::MissingValue("--workspace")
        );
        assert_eq!(
            parse_args(&["--timeout-secs", "0"]).unwrap_err(),
            CliError::BadValue("--timeout-secs", "不能为 0")
        );
        assert_eq!(
            parse_args(&["--wat"]).unwrap_err(),
            CliError::UnknownFlag("--wat".to_owned())
        );
    }
}