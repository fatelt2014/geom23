// USD 符合性待核：未过契约 §21 三闸
//! `geom23-collab` 进程入口。
//!
//! 这里只做三件事：拿参数 → 调 [`geom23_collab_server::run`] → 把结果映射成退出码。
//! **任何业务逻辑都不写在这一层**，否则它就没法被集成测试直接调用。

use std::process::ExitCode;

use geom23_collab_server::{Command, config, run};

fn main() -> ExitCode {
    match config::parse(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            print!("{}", config::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("geom23-collab {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Run(cfg)) => {
            // 这行必须走 stderr：stdout 预留给协议数据（未来 stdio 模式会用到）。
            eprintln!("geom23-collab: 绑定 {}", cfg.addr());
            match run(&cfg) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("geom23-collab: {err}（协议实现计划在 M5）");
                    ExitCode::from(3)
                }
            }
        }
        Err(err) => {
            eprintln!("geom23-collab: {err}");
            print!("{}", config::USAGE);
            ExitCode::from(2)
        }
    }
}