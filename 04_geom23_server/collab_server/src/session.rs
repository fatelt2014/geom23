// USD 符合性待核：未过契约 §21 三闸
//! 房间与成员。
//!
//! 一个进程托管多个房间（一个房间 = 一份工程）。房间之间**零共享状态**，
//! 这也是「一个连接只服务一个房间」这个决定的前提：跨房间的消息复用会让
//! 权限、快照、seq 三套状态互相污染。
//!
//! ## 计划 API
//!
//! ```text
//! pub struct Session {
//!     id: SessionId,
//!     members: Vec<Member>,          // 按加入顺序，用于决定 owner 继承
//!     sequencer: Sequencer,
//!     snapshot: SnapshotStore,
//! }
//!
//! pub enum JoinOutcome {
//!     Welcome { member: Member, seq: u64, snapshot: Option<SnapshotRef> },
//!     Backfill { since: u64, commands: Vec<SeqEntry> },
//!     FullSnapshot { snapshot: SnapshotRef },   // 离线太久，增量已不可用
//!     Rejected(JoinReject),
//! }
//!
//! impl Session {
//!     pub fn join(&mut self, hello: Hello) -> JoinOutcome;
//!     pub fn leave(&mut self, peer: PeerId);
//!     pub fn on_disconnect(&mut self, peer: PeerId);   // 保留 30s 便于重连
//! }
//! ```
//!
//! ## 加入的三种结果（不是两种）
//!
//! 客户端 `Hello` 会带 `last_seq`。服务端按它分三种情况：
//!
//! | `last_seq` | 结果 | 理由 |
//! |---|---|---|
//! | 在保留窗口内 | `Backfill`，补发其后的命令 | 最省流量，几秒内追上 |
//! | 早于窗口，但快照可用 | `FullSnapshot` | 硬凑增量会状态错乱 |
//! | 未知房间 / 无权限 | `Rejected` | 明确报错，不要「建一个空房间」 |
//!
//! 「`last_seq` 大于服务端当前 `seq`」只有两种可能：服务端换过实例（seq 从头开始）、
//! 或者客户端连错了房间。**一律按 `FullSnapshot` 处理**，不要让客户端「等未来的命令」。
//!
//! ## 断线不等于离开
//!
//! 网络抖动会让人瞬间掉线又连回来。所以：
//!
//! - 断线只标记 `offline`，**保留 30 秒**成员位与权限；
//! - 30 秒内重连带同一个 `token`，直接复用成员身份，不触发「某人加入」广播；
//! - 超时才广播 `MemberLeft`，并把 owner 转给下一个成员（若离开的是 owner）。
//!
//! 不做这一步的常见症状：开会时网络闪一下，所有人看到「XX 离开了」又「XX 加入了」，
//! 编辑历史里还多出一条「所有权转移」。
//!
//! ## 欢迎包里必须有什么
//!
//! ```text
//! Welcome { session, members, seq, my_peer_id, permissions }
//! ```
//!
//! `my_peer_id` 容易漏：客户端要靠它把自己发出去的命令和回显对应起来。
//! 漏了只能靠「比对自己发的字节」，然后第一次遇到两条相同内容就错乱。
//!
//! ## 明确不做
//!
//! - **不做房间发现/列表**：房间由 URL 指定，服务端不维护目录。
//! - **不做「房主转移投票」**：owner 走了就顺位继承，简单可预测。
//! - **不做成员上限的硬拒绝**：超过 50 人只告警。硬拒绝会让「多开两个窗口看」
//!   这种常见行为变成不可用。

// TODO(M5): Session、Member、JoinOutcome、Welcome 包。