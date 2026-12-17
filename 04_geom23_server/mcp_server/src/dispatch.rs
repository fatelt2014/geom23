// USD 符合性待核：未过契约 §21 三闸
//! JSON-RPC 分发。
//!
//! 输入是一条 JSON，输出是「零条或一条响应」。分发层只做路由与错误归类，
//! 业务全部在 `tools` / `resources` 里。
//!
//! ## 计划 API
//!
//! ```text
//! pub enum Inbound {
//!     Request { id: Id, method: String, params: Json },
//!     Notification { method: String, params: Json },
//!     Response { id: Id, result: Result<Json, RpcError> },   // 我们对客户端请求的回应
//!     Invalid(RpcError),
//! }
//!
//! pub fn dispatch(server: &mut Server, msg: Inbound) -> Option<Json>;
//! ```
//!
//! ## 方法表
//!
//! | method | 类型 | 归属 |
//! |---|---|---|
//! | `initialize` | 请求 | `lifecycle` |
//! | `notifications/initialized` | 通知 | `lifecycle` |
//! | `tools/list` | 请求 | `tools` |
//! | `tools/call` | 请求 | `tools` |
//! | `resources/list` | 请求 | `resources` |
//! | `resources/read` | 请求 | `resources` |
//! | `ping` | 请求 | 直接回 `{}` |
//! | `notifications/cancelled` | 通知 | `dispatch`（转给执行中的任务） |
//!
//! ## 通知不回包
//!
//! 任何 `notifications/*` 都**不能有响应**。回了会让客户端报
//! 「收到未知 id 的响应」并可能直接断开——这是最容易犯的低级错误。
//!
//! ## 错误码的分界（与 `engine::ai::mcp` 一致）
//!
//! | 情况 | 返回 |
//! |---|---|
//! | 方法不存在 | `-32601` |
//! | 参数结构不合法 | `-32602` |
//! | 未握手就调用 | `-32002` |
//! | 工具执行失败（业务原因） | **正常结果**，`isError: true` + 文本 |
//! | 用户拒绝 / 只读模式拦截 | 正常结果，`isError: true` + 原因 |
//!
//! 业务失败用协议错误是错的：AI 会当成「协议故障」重试，而重试一百次也不会成功。
//!
//! ## 单请求超时
//!
//! 每个请求有 `--timeout-secs`（默认 120）。超时**不杀进程**，回一条
//! `isError: true`（「操作超时，已取消」）并继续服务。
//!
//! 长任务（导出、减面）必须报 `notifications/progress`，否则 AI 侧看起来像卡住，
//! 会重试同一个导出三次。
//!
//! ## 明确不做
//!
//! - **不做批量请求（JSON-RPC batch）**：MCP 客户端基本不用；实现了反而要处理
//!   「批里一半成功一半失败」的响应顺序问题。
//! - **不做方法名模糊匹配**：拼错就是 `-32601`，别猜。

// TODO(M5): Inbound、dispatch、方法表、单请求超时与取消。