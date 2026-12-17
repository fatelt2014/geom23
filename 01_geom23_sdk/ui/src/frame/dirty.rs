// USD 符合性待核：未过契约 §21 三闸
//! 是什么：脏区集合与合并。
//! 参数和返回：Region 六种；DirtySet 的 mark/is_empty/take。
//! 一般用法：只置位不动作，帧末 take 一次统一重绘。
//! 用在案例：暂无

/// 界面区域。位集下标，**不要重排顺序**：重排会让已经写进缓存键里的编号错位。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Region {
    Canvas,
    Layers,
    Properties,
    Timeline,
    StatusBar,
    /// 全部区域。是掩码而不是独立的一位，`contains(All)` 等价于「全部都被标脏」。
    All,
}

impl Region {
    /// 五个可独立标记的区域，顺序即位序。
    pub const EACH: [Region; 5] = [
        Region::Canvas,
        Region::Layers,
        Region::Properties,
        Region::Timeline,
        Region::StatusBar,
    ];

    /// 位下标。`All` 没有下标，返回 `None`。
    pub const fn index(self) -> Option<u8> {
        match self {
            Region::Canvas => Some(0),
            Region::Layers => Some(1),
            Region::Properties => Some(2),
            Region::Timeline => Some(3),
            Region::StatusBar => Some(4),
            Region::All => None,
        }
    }
}

/// 一帧内的脏区集合。位集而不是 `HashSet`：判定是一次与运算，
/// 而 `HashSet` 在每帧几百次查询下会成为热点。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DirtySet {
    bits: u8,
    continuous: bool,
}

impl DirtySet {
    /// 全部区域都脏（尺寸 / DPI / 主题变化时用）。
    pub const FULL: DirtySet = DirtySet {
        bits: 0b1_1111,
        continuous: false,
    };

    pub const fn new() -> Self {
        Self {
            bits: 0,
            continuous: false,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.bits == 0 && !self.continuous
    }

    /// 只置位，不做任何副作用——一帧内调 500 次也只留几个位。
    pub fn mark(&mut self, region: Region) {
        self.bits |= match region {
            Region::All => 0b1_1111,
            Region::Canvas => 1 << 0,
            Region::Layers => 1 << 1,
            Region::Properties => 1 << 2,
            Region::Timeline => 1 << 3,
            Region::StatusBar => 1 << 4,
        };
    }

    /// 标记全部区域。等价于 `mark(Region::All)`，读起来更直白。
    pub fn mark_all(&mut self) {
        self.bits = 0b1_1111;
    }

    /// 这一区域是否被标脏。`All` 查的是「是否全部都被标脏」。
    pub const fn contains(&self, region: Region) -> bool {
        match region {
            Region::All => self.bits == 0b1_1111,
            Region::Canvas => self.bits & (1 << 0) != 0,
            Region::Layers => self.bits & (1 << 1) != 0,
            Region::Properties => self.bits & (1 << 2) != 0,
            Region::Timeline => self.bits & (1 << 3) != 0,
            Region::StatusBar => self.bits & (1 << 4) != 0,
        }
    }

    /// 取走并清空。**帧末必须调用**：跨帧累积会让「干净」的区域其实已经变了，
    /// 从而复用过期缓存。
    pub fn take(&mut self) -> Self {
        let taken = *self;
        self.bits = 0;
        // `continuous` 不是脏区，是渲染模式，不随 take 清空——
        // 播放中被 `take` 一次就掉回休眠，表现为「播放一帧就停」。
        taken
    }

    /// 清空脏区与连续渲染标志。暂停播放、退出预览时调。
    pub fn clear(&mut self) {
        self.bits = 0;
        self.continuous = false;
    }

    /// 持续渲染模式：播放视频 / 拖拽动画期间置位。
    pub const fn is_continuous(&self) -> bool {
        self.continuous
    }

    pub fn set_continuous(&mut self, on: bool) {
        self.continuous = on;
    }

    /// 帧末是否需要再来一帧。`continuous` 为真时**总是**要。
    pub const fn needs_frame(&self) -> bool {
        self.bits != 0 || self.continuous
    }

    /// 被标脏的区域列表，供缓存失效逐区处理。
    pub fn iter(&self) -> impl Iterator<Item = Region> + '_ {
        let bits = self.bits;
        Region::EACH
            .into_iter()
            .filter(move |r| bits & (1 << r.index().unwrap()) != 0)
    }

    pub const fn bits(&self) -> u8 {
        self.bits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marking_is_idempotent() {
        let mut d = DirtySet::new();
        assert!(d.is_empty());
        for _ in 0..500 {
            d.mark(Region::Properties);
        }
        assert_eq!(d.bits(), 1 << 2);
        assert!(d.contains(Region::Properties));
        assert!(!d.contains(Region::Canvas));
        assert!(d.needs_frame());
    }

    #[test]
    fn take_clears_and_returns_previous() {
        let mut d = DirtySet::new();
        d.mark(Region::Canvas);
        d.mark(Region::Timeline);
        let taken = d.take();
        assert!(taken.contains(Region::Canvas) && taken.contains(Region::Timeline));
        assert!(d.is_empty(), "帧末必须清空，否则会复用过期缓存");
        assert!(!d.needs_frame());
    }

    #[test]
    fn all_covers_every_region_but_is_a_mask() {
        let mut d = DirtySet::new();
        d.mark(Region::All);
        for r in Region::EACH {
            assert!(d.contains(r), "{r:?} 应被 All 覆盖");
        }
        assert!(d.contains(Region::All));
        assert_eq!(Region::All.index(), None);

        let mut half = DirtySet::new();
        half.mark(Region::Layers);
        assert!(!half.contains(Region::All), "只脏一块不应算作全脏");
    }

    #[test]
    fn continuous_survives_take() {
        let mut d = DirtySet::new();
        d.set_continuous(true);
        assert!(d.needs_frame());
        let taken = d.take();
        assert!(taken.is_continuous());
        assert!(
            d.is_continuous(),
            "连续渲染是模式不是脏区，take 后不能掉回休眠"
        );
        d.clear();
        assert!(d.is_empty());
        assert!(!d.is_continuous());
    }

    #[test]
    fn iter_yields_only_marked_regions_in_order() {
        let mut d = DirtySet::new();
        d.mark(Region::StatusBar);
        d.mark(Region::Canvas);
        let got: Vec<_> = d.iter().collect();
        assert_eq!(got, vec![Region::Canvas, Region::StatusBar]);
        assert_eq!(DirtySet::FULL.iter().count(), 5);
    }
}
