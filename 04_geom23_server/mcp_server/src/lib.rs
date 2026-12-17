// USD 符合性待核：未过契约 §21 三闸
//! # MCP 服务端
//!
//! 文档里一直写着「`geom23 --mcp` 启动 stdio 服务」，但**这个可执行入口从来不存在**：
//! `engine::ai::mcp` 只有协议说明，`engine` 是库，也不是 `geom23` 门面的子命令。
//! 需求「AI 大模型与 MCP 接入友好」因此无法验收——协议写得再细，编辑器也没有一个
//! 能被 Claude Desktop / 各类 Agent 拉起来的进程。
//!
//! 这个 crate 就干这一件事：**提供一个能被 `command` 直接拉起的 stdio MCP 服务**。
//!
//! ## 为什么独立 crate
//!
//! | 理由 | 具体后果 |
//! |---|---|
//! | 进程模型不同 | 服务端是 AI 拉起的**子进程**，生命周期由宿主决定，不能开窗 |
//! | 依赖不同 | 只需要 `engine::ai` 与工具系统，不需要 gpu / render / ui |
//! | 输出纪律不同 | stdio 模式下 **stdout 只能有协议数据**，日志必须走 stderr |
//! | 权限模型不同 | 宿主（AI 客户端）决定能调什么，服务端还要再过一遍 `ai::policy` |
//!
//! 塞进门面 bin（`geom23 --mcp`）看似省事，实际会引入一个死结：
//! 门面开着 `2d/3d` 甚至 `ui`，MCP 服务端会被动继承全部依赖；而 `ui` 在 Windows
//! 上等于 egui 全家桶。给一个「只被 AI 调命令」的进程装 UI 框架，没有任何收益。
//!
//! ## 传输
//!
//! | 方式 | 状态 | 说明 |
//! |---|---|---|
//! | stdio | **本版唯一** | 一行一条 JSON，stdout 只放响应 |
//! | Streamable HTTP | 预留 | `--http <addr>`，需要断线续传与鉴权，排到 M5 之后 |
//!
//! ## 文件结构
//!
//! ```text
//! mcp_server/
//!   main.rs        bin 入口：参数 → run → 退出码
//!   lib.rs         本文件：职责边界、启动顺序、stdio 纪律
//!   config.rs      McpConfig 与命令行解析
//!   stdio.rs       逐行读、逐行写、flush 时机、超限与坏行处理
//!   lifecycle.rs   握手状态机与版本协商（initialize → initialized → 正常）
//!   dispatch.rs    JSON-RPC 分发：请求 / 通知 / 响应三种流向
//!   tools.rs       tools/list 与 tools/call：从 engine::ai 生成 schema
//!   resources.rs   resources/list 与 resources/read：geom23:// URI 与分页
//! ```
//!
//! ## stdio 的三条纪律（破了任何一条，客户端就「连上但什么都不工作」）
//!
//! 1. **stdout 只写协议帧**。任何 `println!`、进度条、`dbg!` 都是污染。
//!    本 crate 在 `main` 顶部就把 `print!` 的用途封死：除协议外一律 `eprintln!`。
//! 2. **每条响应写完整一行并 flush**。缓冲未刷新时客户端在等，看起来像挂死。
//! 3. **EOF 就退出，退出码 0**。宿主关闭 stdin 是正常的终止信号，不是错误。
//!
//! ## 启动顺序
//!
//! ```text
//! 1. 解析参数（--stdio / --workspace / --max-result-bytes / --timeout）
//! 2. 初始化工具表与策略（此时还没和宿主握手）
//! 3. 进入读循环：initialize → notifications/initialized → 正常请求
//! ```
//!
//! 第 2 步放在握手之前，是为了「工具表初始化失败」能在第一个字节交换前就失败退出，
//! 而不是让客户端连上后再收到一堆 `-32603`。
//!
//! ## 退出码
//!
//! | 码 | 含义 |
//! |---|---|
//! | 0 | stdin EOF（宿主正常关闭） |
//! | 2 | 参数错误 |
//! | 3 | 工作目录/策略初始化失败 |
//! | 4 | 协议帧持续不合法（连续 N 行解析失败后放弃） |
//!
//! ## 当前状态
//!
//! **骨架。** 只有 `config` 有实现（命令行解析）；`run()` 返回 `Error::NotImplemented`，
//! 所以现在拉起它会明确失败并说明原因，而不是安静地不回任何消息
//! （后者才是 MCP 客户端最难排查的形态）。

pub mod config;
pub mod dispatch;
pub mod lifecycle;
pub mod resources;
pub mod stdio;
pub mod tools;

use geom23_core::error::{Error, Result};

pub use config::{CliError, Command, McpConfig, Transport};

/// 服务入口。骨架期固定返回 [`Error::NotImplemented`]。
///
/// 计划（M5）：
///
/// 1. 初始化工具表（`engine::ai::tools`）与策略（`engine::ai::policy`）；
/// 2. 进入 stdio 读循环，按 `dispatch` 分发；
/// 3. stdin EOF 时正常返回 `Ok(())`，退出码 0。
pub fn run(config: &McpConfig) -> Result<()> {
    let _ = config;
    Err(Error::NotImplemented)
}

// TODO(M5): 读循环与分发；`--http` 传输另起一个模块，不改动 stdio 路径。