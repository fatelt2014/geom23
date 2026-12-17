// USD 符合性待核：未过契约 §21 三闸
//! tools：列表与调用。
//!
//! 工具不是这个 crate 写的，而是从 `engine::ai::tools` **生成**的——
//! 那里定义「有哪些命令能暴露给 AI」，这里只负责翻译成 MCP 的 `ToolDef` 并执行。
//!
//! ## 计划 API
//!
//! ```text
//! pub struct ToolTable { defs: Vec<ToolDef>, by_name: HashMap<String, Index>, readonly: bool }
//!
//! impl ToolTable {
//!     pub fn build(catalog: &ai::tools::Catalog) -> ToolTable;
//!     pub fn list(&self) -> &[ToolDef];
//!     pub fn call(&mut self, name: &str, args: Json) -> Result<CallToolResult, RpcError>;
//! }
//! ```
//!
//! ## 为什么 schema 要生成而不是手写
//!
//! 手写意味着「命令改了、schema 没改」，AI 会按旧 schema 传参，工具报参数错误，
//! 而人类看不出哪里不对（两边各自都说自己是对的）。生成的前提是唯一事实来源：
//! `engine::edit::command` 的描述 + 参数类型。
//!
//! 生成出来的 schema 必须是**封闭的**：`additionalProperties: false`。
//! 放开会让 AI 塞一堆想当然的字段，然后工具静默忽略它们——比报错更糟。
//!
//! ## 只读模式
//!
//! `--allow-write` 未开启时：
//!
//! - `tools/list` 仍然**列出**写工具（否则 AI 会以为没有这个能力，转而用别的方式乱试）；
//! - `tools/call` 打到写工具时回 `isError: true` + 「当前以只读模式运行」。
//!
//! 「不列出」看似更安全，实际更糟：AI 看不到能力就不知道边界在哪。
//!
//! ## 结果大小
//!
//! 单次返回不超过 `--max-result-bytes`（默认 64 KB）。超出的换成引用：
//!
//! ```text
//! { content: [{ type: "text", text: "结果过大，见 geom23://scene/nodes?page=1" }] }
//! ```
//!
//! 直接截断是最坏的选择：AI 会基于半截数据下结论，而且它不知道自己看到的是半截。
//!
//! ## 幂等与重试
//!
//! 工具调用可能被客户端重试（超时、网络抖动）。所以每个**写工具**要带幂等键：
//!
//! - 服务端按 `(tool, args_hash, idempotency_key)` 去重；
//! - 没有幂等键的写工具，重试会产生两次相同修改——在协作场景里表现为「两个一样的方块」。
//!
//! ## 明确不做
//!
//! - **不做工具的嵌套调用**（工具内部再调工具）：会让超时与取消的语义变得不可推理。
//! - **不做动态注册**（运行期新增工具）：工具表在启动时定型，便于 `tools/list` 稳定。

// TODO(M5): ToolTable、schema 生成、只读拦截、结果大小控制、幂等键。