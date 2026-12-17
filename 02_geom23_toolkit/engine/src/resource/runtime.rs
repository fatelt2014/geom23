// USD 符合性待核：未过契约 §21 三闸
//! 是什么：运行时资源表：四态前进、延迟回收、帧末一次 flush、二次 remove 拒绝。
//! 参数和返回：RuntimeTable<T> 的 new/spawn/attach_dependent/publish/get/get_mut/state/remove/end_frame。
//! 一般用法：spawn 拿句柄，publish 交付，remove 标删除，end_frame 统一回收。
//! 用在案例：3D 案例 的渲染目标与帧内临时对象

use geom23_core::id::handle::Handle;
use crate::resource::{LifecycleState, RemoveError, Resources};

use super::ledger::{Counts, Ledger};

/// 是什么：运行时资源表，一张表一种资源；内部直接复用 `engine::resource::Resources` 的四态与代际，不自建槽位。
/// 参数：无（`T` 是资源载荷类型）。
/// 返回：无。
/// 用在哪：案例自己的运行时资源；`common::sence` 的 `Node` 也以它作底层容器，只 `use`、不改本表形状。
pub struct RuntimeTable<T> {
    table: Resources<T>,
    ledger: Ledger,
    /// owner → 从属（运行时依赖）。用 `Vec` 而非 `HashMap`：条目通常个位数。
    deps: Vec<(Handle<T>, Vec<Handle<T>>)>,
}

impl<T> Default for RuntimeTable<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> RuntimeTable<T> {
    /// 是什么：建一张空表，账本归零、从属登记为空。
    /// 参数：无。
    /// 返回：空 `RuntimeTable<T>`。
    /// 用在哪：案例初始化时建一次；别在一帧内重建（会丢掉账本的历史 `created`）。
    pub fn new() -> Self {
        Self {
            table: Resources::new(),
            ledger: Ledger::new(),
            deps: Vec::new(),
        }
    }

    /// 是什么：登记一条新资源，态为 `Created`。
    /// 参数：`value` 资源载荷，交出所有权。
    /// 返回：`Handle<T>` 代际句柄；该资源 `Freed` 之后此句柄自动失效。
    /// 用在哪：案例新建渲染目标 / 缓冲 / 临时对象时；随后 `publish` 才算「已提交过绘制」。
    pub fn spawn(&mut self, value: T) -> Handle<T> {
        let handle = self.table.insert(value);
        self.ledger.on_spawn();
        self.ledger.assert_consistent();
        handle
    }

    /// 是什么：登记从属关系——`owner` 退场时 `dep` 一起退，这是运行时级联的唯一形态。
    /// 参数：`owner` 主资源句柄；`dep` 从属句柄（从属还能再挂更深的从属）。
    /// 返回：无。
    /// 用在哪：视图 / 临时缓冲挂在渲染目标上时；场景节点的子树不在这里，归 `common::sence`。
    pub fn attach_dependent(&mut self, owner: Handle<T>, dep: Handle<T>) {
        if let Some((_, list)) = self.deps.iter_mut().find(|(h, _)| *h == owner) {
            list.push(dep);
        } else {
            self.deps.push((owner, vec![dep]));
        }
    }

    /// 是什么：`Created → Live`，表示这条资源已经提交过绘制。
    /// 参数：`handle` 要提交的资源。
    /// 返回：`Ok(())` 成功；`Err(AlreadyRetiring)` 已在退场队列；`Err(InvalidHandle)` 句柄失效。
    /// 用在哪：每帧提交之后、`flush` 之前。
    pub fn publish(&mut self, handle: Handle<T>) -> Result<(), RemoveError> {
        let result = self.table.commit(handle);
        if result.is_ok() {
            self.ledger.on_publish();
        }
        result
    }

    /// 是什么：只读查询，`Created` / `Live` / `Retiring` 都取得到；`Freed` 之后取不到。
    /// 参数：`handle` 目标句柄。
    /// 返回：`Some(&T)` 仍在表里；`None` 已 `Freed` 或句柄失效，不 panic。
    /// 用在哪：`Retiring` 期间读数据；要改数据走 `get_mut`。
    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        self.table.get(handle)
    }

    /// 是什么：可写查询，`Retiring` 与 `Freed` 一律 `None`。
    /// 参数：`handle` 目标句柄。
    /// 返回：`Some(&mut T)` 只有 `Created` / `Live` 给；否则 `None`。
    /// 用在哪：`publish` 之前与 `Live` 期间的写入。
    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        self.table.get_mut(handle)
    }

    /// 是什么：查当前四态之一。
    /// 参数：`handle` 目标句柄。
    /// 返回：`Option<LifecycleState>`；`Freed` 之后为 `None`。
    /// 用在哪：诊断读数与单测断言。
    pub fn state(&self, handle: Handle<T>) -> Option<LifecycleState> {
        self.table.state(handle)
    }

    /// 是什么：请求退场，**只标记**，并把从属资源一起标记。
    /// 参数：`handle` 要退的资源。
    /// 返回：`Ok(n)` 本次新标记进 `Retiring` 的条目数（含从属）；`Err(AlreadyRetiring)` 二次 remove 拒绝；`Err(InvalidHandle)` 句柄失效。
    /// 用在哪：删资源时调一次；真正归还等帧末 `flush`。从属里已 `Retiring` 的跳过（幂等、不重复计数）。
    pub fn remove(&mut self, handle: Handle<T>) -> Result<u32, RemoveError> {
        match self.table.state(handle) {
            None => return Err(RemoveError::InvalidHandle),
            Some(LifecycleState::Retiring) => return Err(RemoveError::AlreadyRetiring),
            Some(_) => {}
        }

        // 先取整棵从属子树，深的先退（从属先于 owner 进入 Retiring）。
        let subtree = self.dependents_of(handle);
        let mut marked = 0u32;
        for h in subtree {
            if matches!(self.table.state(h), Some(LifecycleState::Created | LifecycleState::Live))
                && self.table.remove(h).is_ok()
            {
                marked += 1;
            }
        }
        // owner 最后退；上面已确认它不是 Retiring，所以这里应当成功。
        if self.table.remove(handle).is_ok() {
            marked += 1;
        }

        self.ledger.on_retire(marked);
        self.ledger.assert_consistent();
        Ok(marked)
    }

    /// 是什么：帧末一次统一回收 `Retiring → Freed`。
    /// 参数：无。
    /// 返回：本帧真正 `Freed` 的条目数。
    /// 用在哪：一帧只调一次，在提交之后；退场完成的从属登记也在这里清掉，稳态不增长。
    pub fn flush(&mut self) -> usize {
        let freed = self.table.end_frame();
        self.ledger.on_freed(freed);
        // 两个字段分开借：`table` 只读、`deps` 可写，闭包里同时用不冲突。
        if freed > 0 {
            let table = &self.table;
            let deps = &mut self.deps;
            deps.retain_mut(|(owner, list)| {
                list.retain(|d| table.state(*d).is_some());
                // owner 还在表里（含 Retiring）或还有从属，就留着条目，便于诊断。
                table.state(*owner).is_some() || !list.is_empty()
            });
        }
        self.ledger.assert_consistent();
        freed
    }

    /// 是什么：账本四数的快照。
    /// 参数：无。
    /// 返回：`Counts`（`created` / `live` / `retiring` / `freed`，单位条目）。
    /// 用在哪：喂给 `readout::Readout`，别在案例里自己拼字符串。
    pub fn counts(&self) -> Counts {
        self.ledger.counts()
    }

    /// 是什么：表内条目数（含 `Retiring`、未 `Freed` 的）。
    /// 参数：无。
    /// 返回：`usize`。
    /// 用在哪：对账 `len() == live + retiring`。
    pub fn len(&self) -> usize {
        self.table.len()
    }

    /// 是什么：表是否为空。
    /// 参数：无。
    /// 返回：`true` 表内无条目。
    /// 用在哪：案例开跑前的自检。
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// 是什么：待归还条目数（出口侧口径）。
    /// 参数：无。
    /// 返回：`usize`。
    /// 用在哪：诊断与测试；不参与对账。
    pub fn pending(&self) -> usize {
        self.table.pending()
    }

    /// 是什么：对账——账本自身自洽，且账本与表长度交叉一致（`len() == live + retiring`）。
    /// 参数：无。
    /// 返回：`Ok(())`；`Err(ChecksumMismatch)` 带两种差异之一。
    /// 用在哪：交付前、单测末尾；生产路径上的崩溃保护由 `LEDGER_ASSERT` 那套自检代劳。
    pub fn check(&self) -> Result<(), ChecksumMismatch> {
        let counts = self.ledger.counts();
        let expected = counts.live + counts.retiring;
        if let Err(e) = self.ledger.check() {
            return Err(ChecksumMismatch::Ledger(e));
        }
        if self.table.len() as u64 != expected {
            return Err(ChecksumMismatch::TableLen {
                len: self.table.len() as u64,
                live_plus_retiring: expected,
            });
        }
        Ok(())
    }

    /// 从 `handle` 出发收集从属子树（不含 `handle` 自身），深的后、浅的先返回。
    fn dependents_of(&self, handle: Handle<T>) -> Vec<Handle<T>> {
        let mut out: Vec<Handle<T>> = Vec::new();
        let mut frontier: Vec<Handle<T>> = vec![handle];
        while let Some(cur) = frontier.pop() {
            if let Some((_, list)) = self.deps.iter().find(|(h, _)| *h == cur) {
                for d in list {
                    if *d != handle && !out.contains(d) {
                        out.push(*d);
                        frontier.push(*d);
                    }
                }
            }
        }
        out.reverse();
        out
    }
}

/// 是什么：对账失败的两种原因——账目自身不符，或账本与表长度不符。
/// 参数：无。
/// 返回：无。
/// 用在哪：`RuntimeTable::check` 的 `Err` 载荷。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksumMismatch {
    Ledger(super::ledger::Mismatch),
    TableLen { len: u64, live_plus_retiring: u64 },
}

impl core::fmt::Display for ChecksumMismatch {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Ledger(m) => write!(f, "{}", m),
            Self::TableLen {
                len,
                live_plus_retiring,
            } => write!(
                f,
                "账本与表不符：表内 {} 条 != live + retiring = {}",
                len, live_plus_retiring
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Res {
        name: &'static str,
    }

    fn table() -> RuntimeTable<Res> {
        RuntimeTable::new()
    }

    /// 四态只准前进——`Created → Live → Retiring → Freed`，`Retiring` 不许回 `Live`。
    #[test]
    fn s31_four_states_only_forward() {
        let mut t = table();
        let h = t.spawn(Res { name: "rt" });
        assert_eq!(t.state(h), Some(LifecycleState::Created));

        assert!(t.publish(h).is_ok());
        assert_eq!(t.state(h), Some(LifecycleState::Live));

        assert_eq!(t.remove(h), Ok(1));
        assert_eq!(t.state(h), Some(LifecycleState::Retiring));

        // Retiring 不能回 Live：再次 publish 被拒，态不变
        assert_eq!(t.publish(h), Err(RemoveError::AlreadyRetiring));
        assert_eq!(t.state(h), Some(LifecycleState::Retiring));

        assert_eq!(t.flush(), 1);
        assert_eq!(t.state(h), None);
        assert_eq!(
            t.counts(),
            Counts {
                created: 1,
                live: 0,
                retiring: 0,
                freed: 1
            }
        );
        assert!(t.check().is_ok());
    }

    /// `Retiring` 期间只读可取、`get_mut` 返回 `None`。
    #[test]
    fn s34_retiring_is_readonly() {
        let mut t = table();
        let h = t.spawn(Res { name: "buf" });
        assert!(t.publish(h).is_ok());
        assert!(t.get_mut(h).is_some(), "Live 应可写");

        assert_eq!(t.remove(h), Ok(1));
        assert_eq!(t.get(h).map(|r| r.name), Some("buf"), "Retiring 仍可只读");
        assert!(t.get_mut(h).is_none(), "Retiring 不许写");
    }

    /// 删了又建不复用同一块——跨帧复用同一槽位时，代际号必定变化（ABA 不发生）。
    #[test]
    fn s34_same_frame_recreate_gets_new_generation() {
        let mut t = table();
        let h1 = t.spawn(Res { name: "old" });
        assert!(t.publish(h1).is_ok());

        // 同一帧删了又建：Retiring 的槽位还没还，所以新实体拿新槽；旧句柄读不到新数据。
        assert_eq!(t.remove(h1), Ok(1));
        let h2 = t.spawn(Res { name: "new" });
        assert_ne!(h1, h2);
        assert_eq!(t.get(h2).map(|r| r.name), Some("new"));

        // 下一帧 flush 之后旧槽被回收；再建一条很可能复用到同一 index，
        // 此时必须靠代际号区分——旧句柄依旧取不到新数据。
        assert_eq!(t.flush(), 1);
        assert!(t.get(h1).is_none(), "Freed 之后旧句柄必须失效");
        let h3 = t.spawn(Res { name: "third" });
        if h3.index() == h1.index() {
            assert_ne!(
                h3.generation(),
                h1.generation(),
                "同一 index 复用时代际必须自增（否则就是 ABA）"
            );
        }
        assert!(t.get(h1).is_none(), "旧句柄不许读到复用槽里的新数据");
        assert_eq!(t.get(h3).map(|r| r.name), Some("third"));
    }

    /// 同一句柄二次 `remove` 返回「已失效」，不二次归还。
    #[test]
    fn s34_double_remove_is_rejected() {
        let mut t = table();
        let h = t.spawn(Res { name: "tex" });
        assert_eq!(t.remove(h), Ok(1));
        assert_eq!(t.remove(h), Err(RemoveError::AlreadyRetiring));

        assert_eq!(t.flush(), 1);
        // Freed 之后连句柄都认不出来了
        assert_eq!(t.remove(h), Err(RemoveError::InvalidHandle));
        assert_eq!(t.counts().freed, 1, "只归还了一次");
    }

    /// 级联只做一种形态——运行时从属一起退。这里的 children 指从属资源
    /// （渲染目标 → 挂在它上面的视图 / 临时缓冲）；场景节点子树归 `common::sence`。
    #[test]
    fn s36_cascade_frees_children() {
        let mut t = table();
        let rt = t.spawn(Res { name: "rt" });
        let view_a = t.spawn(Res { name: "view_a" });
        let view_b = t.spawn(Res { name: "view_b" });
        let temp = t.spawn(Res { name: "temp" });
        // 二级从属：temp 挂在 view_a 上
        t.attach_dependent(rt, view_a);
        t.attach_dependent(rt, view_b);
        t.attach_dependent(view_a, temp);

        // 删 owner：自己 + 两级从属一起进 Retiring
        assert_eq!(t.remove(rt), Ok(4));
        assert_eq!(t.state(temp), Some(LifecycleState::Retiring));

        let freed = t.flush();
        assert_eq!(freed, 4);
        for h in [rt, view_a, view_b, temp] {
            assert!(t.get(h).is_none(), "从属也必须一起 Freed");
        }
        assert_eq!(
            t.counts(),
            Counts {
                created: 4,
                live: 0,
                retiring: 0,
                freed: 4
            }
        );
        assert!(t.check().is_ok());
    }

    /// `Freed` 之后任何访问返回 `None`，**不 panic**。
    #[test]
    fn s32_freed_access_returns_none() {
        let mut t = table();
        let h = t.spawn(Res { name: "gone" });
        assert_eq!(t.remove(h), Ok(1));
        assert_eq!(t.flush(), 1);

        assert!(t.get(h).is_none());
        assert!(t.get_mut(h).is_none());
        assert_eq!(t.state(h), None);
        // 无效句柄同样只是 `InvalidHandle`，不是 panic
        assert_eq!(t.remove(Handle::INVALID), Err(RemoveError::InvalidHandle));
    }

    /// 账本与表交叉对账——`len() == live + retiring`，且不变量自洽。
    #[test]
    fn s4_table_len_matches_ledger() {
        let mut t = table();
        let a = t.spawn(Res { name: "a" });
        let b = t.spawn(Res { name: "b" });
        assert!(t.check().is_ok());

        assert_eq!(t.remove(a), Ok(1));
        // Retiring 条目仍在表里，所以 len 仍是 2
        assert_eq!(t.len(), 2);
        assert!(t.check().is_ok());

        assert_eq!(t.flush(), 1);
        assert_eq!(t.len(), 1);
        assert!(t.check().is_ok());
        assert_eq!(t.get(b).map(|r| r.name), Some("b"));
    }
}
