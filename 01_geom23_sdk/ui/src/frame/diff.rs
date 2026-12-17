// USD 符合性待核：未过契约 §21 三闸
//! 是什么：是否需要重建界面的判定。
//! 参数和返回：FrameMemo；Step 枚举；decide(version, input_seq, size)。
//! 一般用法：判为跳过时不重建整棵树。
//! 用在案例：暂无

use crate::model::snapshot::Version;

/// 这一帧要干多少活。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// 三个输入都没变：不建树、不绘制，继续休眠。
    Skip,
    /// 只是重绘：文字排版、纹理、矢量三角化这些准备阶段的缓存可以复用。
    ReuseCache,
    /// 全部重算：尺寸变了，或调用方强制。
    Full,
}

impl Step {
    /// 是否值得跑这一帧（`Skip` 之外都要跑）。
    pub const fn runs(self) -> bool {
        !matches!(self, Step::Skip)
    }

    /// 准备阶段的缓存能不能复用。
    pub const fn reuses_cache(self) -> bool {
        matches!(self, Step::ReuseCache)
    }
}

/// 跨帧记住上一帧的判定输入。
#[derive(Clone, Copy, Debug)]
pub struct FrameMemo {
    last_version: Version,
    last_input_seq: u64,
    last_size: (u32, u32),
    /// 调试开关：强制每帧 `Full`。排查「是不是判定错了」时打开，
    /// 打开后仍然更新内部状态，关掉后立刻恢复正常判定。
    force_full: bool,
}

impl Default for FrameMemo {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameMemo {
    /// 构造时把「上一帧」设成不可能出现的值，保证第一帧一定是 `Full`。
    ///
    /// 如果初始值设成「和第一帧一样」，第一帧会被判成 `Skip`，窗口开出来是黑的。
    pub const fn new() -> Self {
        Self {
            last_version: Version::ZERO,
            last_input_seq: 0,
            // 0×0 不是合法的客户区尺寸，因此第一帧必然判为尺寸变化。
            last_size: (0, 0),
            force_full: false,
        }
    }

    pub const fn force_full(&self) -> bool {
        self.force_full
    }

    pub fn set_force_full(&mut self, on: bool) {
        self.force_full = on;
    }

    /// 判定并记住这一帧的输入。**每次调用都会推进内部状态**，
    /// 包括判成 `Skip` 的那一次——否则下一帧会拿旧值比较，永远判成「变了」。
    pub fn decide(&mut self, version: Version, input_seq: u64, size: (u32, u32)) -> Step {
        let size_changed = size != self.last_size;
        let version_changed = version != self.last_version;
        let input_changed = input_seq != self.last_input_seq;

        self.last_size = size;
        self.last_version = version;
        self.last_input_seq = input_seq;

        if size_changed || self.force_full {
            return Step::Full;
        }
        match (version_changed, input_changed) {
            // 模型与输入同时变了：这一帧大概率要重排，直接全算，别省。
            (true, true) => Step::Full,
            // 只有模型变了：文字排版与纹理没变，可以复用缓存。
            (true, false) => Step::ReuseCache,
            // 只有输入变了（悬停、光标移动）：界面外观可能要变，但排版没变。
            (false, true) => Step::ReuseCache,
            // 三者全不变：休眠。
            (false, false) => Step::Skip,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (900, 560);

    #[test]
    fn first_frame_is_always_full() {
        let mut m = FrameMemo::new();
        // 即使版本与输入序号都「没变」，尺寸从 0×0 变成真实尺寸也必须是 Full。
        assert_eq!(m.decide(Version::ZERO, 0, SIZE), Step::Full);
    }

    #[test]
    fn identical_inputs_skip() {
        let mut m = FrameMemo::new();
        m.decide(Version::ZERO, 1, SIZE);
        assert_eq!(m.decide(Version::ZERO, 1, SIZE), Step::Skip);
        // 连判两次 Skip 也必须还是 Skip（内部状态已经推进过）。
        assert_eq!(m.decide(Version::ZERO, 1, SIZE), Step::Skip);
    }

    #[test]
    fn model_or_input_alone_reuses_cache() {
        let mut m = FrameMemo::new();
        m.decide(Version::ZERO, 1, SIZE);
        assert_eq!(m.decide(Version::new(1), 1, SIZE), Step::ReuseCache);
        assert_eq!(m.decide(Version::new(1), 2, SIZE), Step::ReuseCache);
        assert_eq!(m.decide(Version::new(2), 3, SIZE), Step::Full);
    }

    #[test]
    fn size_change_forces_full() {
        let mut m = FrameMemo::new();
        m.decide(Version::new(5), 1, SIZE);
        assert_eq!(m.decide(Version::new(5), 1, (901, 560)), Step::Full);
        assert_eq!(m.decide(Version::new(5), 1, (901, 560)), Step::Skip);
    }

    #[test]
    fn force_full_paints_every_frame_and_restores() {
        let mut m = FrameMemo::new();
        m.decide(Version::ZERO, 1, SIZE);
        m.set_force_full(true);
        assert_eq!(m.decide(Version::ZERO, 1, SIZE), Step::Full);
        assert_eq!(m.decide(Version::ZERO, 1, SIZE), Step::Full);
        m.set_force_full(false);
        assert_eq!(m.decide(Version::ZERO, 1, SIZE), Step::Skip);
    }

    #[test]
    fn step_helpers() {
        assert!(!Step::Skip.runs());
        assert!(Step::ReuseCache.runs());
        assert!(Step::ReuseCache.reuses_cache());
        assert!(!Step::Full.reuses_cache());
    }
}
