// USD 符合性待核：未过契约 §21 三闸
//! 定序与去重。
//!
//! 这是整个协作系统里**唯一不需要商量的部分**：顺序由服务器给，客户端只负责按序重放。
//! 让服务端做什么、不做什么，这一层要划清楚。
//!
//! ## 计划 API
//!
//! ```text
//! pub struct Sequencer {
//!     next_seq: u64,                       // 从 1 开始单调递增
//!     watermark: HashMap<PeerId, u64>,     // 每个 peer 已接收的 local_seq 水位
//!     history: VecDeque<SeqEntry>,         // 保留窗口内的命令
//! }
//!
//! impl Sequencer {
//!     pub fn submit(&mut self, peer: PeerId, local_seq: u64, payload: Vec<u8>)
//!         -> SubmitOutcome;                // Accepted { seq } / Duplicate / Rejected(reason)
//!     pub fn since(&self, seq: u64) -> Vec<SeqEntry>;
//!     pub fn trim(&mut self, max_len: usize, max_age: Duration);
//! }
//! ```
//!
//! ## 三条不变量
//!
//! 1. **`seq` 从 1 开始，连续，无空洞**。客户端收到不连续的 `seq` 会暂存等待
//!    （见 `engine::collab::sync`），服务器留空洞等于让客户端无限等待。
//! 2. **被拒绝的命令不消耗 `seq`**。权限不足、哈希未知、参数不合法，都发生在分配 `seq`
//!    之前。否则客户端会看到「5 号命令永远收不到」。
//! 3. **去重按 `(peer, local_seq)`，不按内容哈希**。两条内容完全相同的命令（比如
//!    「复制两次同样的方块」）是合法的，按内容去重会吃掉第二条。
//!
//! ## 拒绝 vs 丢弃
//!
//! ```text
//! 权限不足      → Rejected(Denied)，回给作者，客户端回滚
//! 重复消息      → Duplicate，回 Ack（不重放），静默
//! 引用未知资产  → 先 NeedAsset，命令暂存，资产到了再进 seq
//! Frame 超限    → 断开连接（协议层的恶意/损坏），不是 Rejected
//! ```
//!
//! 「静默丢弃」只允许用在重复消息上。其余情况**必须有回执**，否则作者会一直等一个
//! 永远不会来的 `Ack`，表现是「我改的东西别人看不到，我这边还留着」。
//!
//! ## 分配永久 ID：成段给，不要逐次往返
//!
//! `engine::collab` 的临时 ID 是负数。服务端在 `Accepted` 时把该 peer 的临时 ID
//! 映射成永久 ID。逐条往返会让「新建 50 个物体」变成 50 次 RTT，所以**成段分配**：
//!
//! ```text
//! AllocateRange { peer, start, count }   // 每个连接首次提交时预取 256 个
//! ```
//!
//! 预取的段用不完就浪费，这不重要；重要的是别让拖拽画图时每帧都等一次往返。
//!
//! ## 保留窗口
//!
//! `trim` 同时受条数与时长约束（取先到者），且**只从头部裁，不动 `watermark`**。
//! 水位是去重用的，裁掉它会让重传的消息被当成新命令，创建出重复对象。
//!
//! ## 明确不做
//!
//! - **不做优先级队列**：命令之间可能有依赖（6 创建、7 修改），重排等于破坏因果。
//! - **不做「冲突自动解决」**：互斥操作（一人删、一人改）后到者失败并回滚，让用户看见。
//! - **不做多副本复制**：单实例 + 定期快照。需要高可用时是下一阶段的事，不是这一版。

// TODO(M5): Sequencer、SubmitOutcome、AllocateRange。