// USD 符合性待核：未过契约 §21 三闸
//! `geom23-mcp` 进程入口。
//!
//! **纪律：stdout 只能写协议数据。** 这里所有人类可读的输出一律走 stderr，
//! 唯一的例外是 `--help`（它不是协议会话，宿主不会读到）。

use std::process::ExitCode;

use geom23_mcp_server::{Command, McpConfig, config, run};

fn main() -> ExitCode {
    match config::parse(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            print!("{}", config::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("geom23-mcp {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Run(cfg)) => dispatch(cfg),
        Err(err) => {
            // 参数错误时用法也走 stderr：stdout 是协议通道，一次污染就足够让宿主断开。
            eprintln!("geom23-mcp: {err}\n{}", config::USAGE);
            ExitCode::from(2)
        }
    }
}

fn dispatch(cfg: McpConfig) -> ExitCode {
    if let geom23_mcp_server::Transport::Http(addr) = &cfg.transport {
        eprintln!("geom23-mcp: --http {addr} 还未实现（当前只有 --stdio）");
        return ExitCode::from(2);
    }
    eprintln!(
        "geom23-mcp: 启动 stdio 服务（只读={}，超时={}s）",
        !cfg.allow_write, cfg.timeout_secs
    );
    match run(&cfg) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("geom23-mcp: {err}（协议实现计划在 M5）");
            ExitCode::from(3)
        }
    }
}