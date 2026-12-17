// USD 符合性待核：未过契约 §21 三闸
//! 握手状态机与版本协商。
//!
//! 四步握手，**顺序不能错**，而第 3 步最常被漏（漏了的表现是「连上了但什么都不能用」）：
//!
//! ```text
//! 1. client → initialize
//! 2. server → initialize 结果
//! 3. client → notifications/initialized
//! 4. 之后才允许 tools/list、tools/call、resources/read
//! ```
//!
//! ## 计划 API
//!
//! ```text
//! pub enum Phase { Fresh, Initialized, Ready }
//!
//! pub enum Gate {
//!     Allowed,
//!     NotInitialized,          // 回 -32002 "Server not initialized"
//!     UnsupportedVersion { supported: &'static str },
//! }
//!
//! impl Lifecycle {
//!     pub fn on_request(&mut self, method: &str) -> Gate;
//!     pub fn on_notification(&mut self, method: &str);
//!     pub fn phase(&self) -> Phase;
//! }
//! ```
//!
//! ## 版本协商：降级，不报错
//!
//! 若客户端请求的 `protocolVersion` 不支持，**返回自己支持的最新版本**，由客户端决定
//! 是否继续。直接报错的后果是「旧客户端 + 新服务端」这种最常见的组合直接不可用——
//! 而它们通常只是差一个字段，完全跑得起来。
//!
//! 但有一条底线：**主版本不同就不假装兼容**。主版本变化意味着消息语义变了
//! （比如 `tools/call` 的返回结构），按旧格式回只会让 AI 得到半截数据。
//!
//! ## 在 `Fresh` 阶段收到工具调用怎么办
//!
//! 回 `-32002 Server not initialized`，**不执行**，也不断开。
//!
//! 两种都不优雅的做法：默默执行（状态没准备好，可能读到空工程），
//! 或直接断开（客户端只会看到连接被关闭，完全不知道该先 initialize）。
//!
//! ## 容量与能力声明要如实
//!
//! `initialize` 结果里的 `capabilities` 必须与真实实现一致：
//!
//! - 没有实现 `resources/subscribe` 就不要声明 `subscribe: true`；
//! - 没实现 `prompts` 就不要声明 `prompts: {}`。
//!
//! 声明了却没实现，客户端会一直调用并一直失败，而错误看起来像「服务端有 bug」。
//! 本版计划声明：`tools`（list + call）、`resources`（list + read），**不声明 prompts**。
//!
//! ## 明确不做
//!
//! - **不做 `sampling`**：让 AI 反向请求模型补全会引入「谁付钱、用哪个模型」。
//! - **不做客户端能力缓存**：每次握手重新协商，省掉一类「陈旧能力」问题。

// TODO(M5): Lifecycle、Gate、Phase 与 capabilities 声明。