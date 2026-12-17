// USD 符合性待核：未过契约 §21 三闸
//! 是什么：场景段的**选中集**——唯一一处回答「现在选中了谁」。
//!
//! 为什么住这里（不是 `03_edit`、不是案例的壳）：
//! - `03_edit` 依赖本 crate（`geom23-demo-editmod` 的 `Cargo.toml` 里有 `geom23-demo-light`），
//!   选中集放进编辑段，最小案例就得反向依赖编辑段，直接成环。
//! - 放进壳里则是「每个案例一份」，`03_edit` 那份永远收不回来，和「事件一处、把手一份、导航一份」
//!   是同一个毛病——现在全库已经有三份（`03_edit::Scene::active`、`01_light::Lighting::selected`、
//!   `demo_mini::shell::selected`），本模块就是要把它们收成一份。
//!
//! 为什么用 [`ObjId`] 而不是「网格下标」或 `enum { Plane, Cube }`：
//! 选中集**不该认识种类**。灯光、摄像机、模型将来都要能点、能出把手（同一套逻辑），
//! 只要它们各自持有一个号，选中集就完全一样地工作——种类差异全部收在
//! 「给我这个 id 的把手锚点」（[`Anchor`]）这一次查询里，不在选中集里分叉。
//!
//! 它**不做**三件事：不算射线（那是 `geom23_3d::picking`）、不生成把手几何（那是
//! `02_geom23_toolkit/handler`）、不决定颜色（那是 `handler::theme`）。本模块只有「谁被选中」。

use geom23_core::math::Vec3;

use crate::model::HandleSet;

/// 场景对象的稳定标识：灯光、摄像机、模型共用一个号段。
///
/// 用 u64 而不是 `(Kind, u32)`：跨类别天然不冲突（灯 3 号与立方体 3 号是两个对象），
/// 删掉再建不会「复用旧号」（复用会让异步引用复活到别的物体上）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjId(u64);

impl ObjId {
    /// 直接给号（反序列化 / 测试用；正常路径走 [`ObjIds::issue`]）。
    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// 原始号（写进存档 / 日志用）。
    pub fn raw(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for ObjId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "obj#{}", self.0)
    }
}

/// 号牌：一处发号，一号一对象，永不复用。
///
/// 场景（不论是最小案例还是完整编辑器）持有一份，建对象时 `issue()`，删对象时什么都不用做——
/// 号不回收，[`Selection::retain`] 负责把死号从选中集里摘掉。
#[derive(Clone, Debug, Default)]
pub struct ObjIds {
    next: u64,
}

impl ObjIds {
    pub fn new() -> Self {
        Self { next: 0 }
    }

    /// 发一个新号（从 1 起，`0` 从不出现，方便「0 = 没有」这种零值判断走 `Option` 之外的地方）。
    pub fn issue(&mut self) -> ObjId {
        self.next += 1;
        ObjId(self.next)
    }

    /// 已经发过多少个（存档校验 / 测试断言用）。
    pub fn issued(&self) -> u64 {
        self.next
    }
}

/// 选中集：只有 id 与「谁是主选」，不含种类、不含几何、不含颜色。
///
/// 主选（`active`）在多选里只该有一个：把手最终只跟主选走（Blender 的 active object 口径），
/// 其余的选中项只高亮轮廓。所以把手是「一份」，不会因为多选长出几套轴。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    ids: Vec<ObjId>,
    active: Option<ObjId>,
}

impl Selection {
    pub fn new() -> Self {
        Self::default()
    }

    /// 选中的对象（顺序 = 选中顺序，主选排在最前）。
    pub fn ids(&self) -> &[ObjId] {
        &self.ids
    }

    /// 主选：把手跟它走。
    pub fn active(&self) -> Option<ObjId> {
        self.active
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// 这个对象在不在选中集里。
    pub fn hit(&self, id: ObjId) -> bool {
        self.ids.contains(&id)
    }

    /// 清空（点空白处、Esc、切场景）。
    pub fn clear(&mut self) {
        self.ids.clear();
        self.active = None;
    }

    /// 单选：清空后只留这一个，并把它定为主选。
    pub fn select(&mut self, id: ObjId) {
        self.ids.clear();
        self.ids.push(id);
        self.active = Some(id);
    }

    /// 追加（Shift 点选）：已经在里面就把它提为主选，不重复入表。
    pub fn add(&mut self, id: ObjId) {
        if !self.hit(id) {
            self.ids.push(id);
        }
        self.active = Some(id);
    }

    /// 移除一个（Shift 点已选中的对象）：主选被移除时，落到剩下的第一个。
    pub fn remove(&mut self, id: ObjId) {
        self.ids.retain(|x| *x != id);
        if self.active == Some(id) {
            self.active = self.ids.first().copied();
        }
    }

    /// 切换（有无之间翻转），是 Shift 点选的完整语义。
    pub fn toggle(&mut self, id: ObjId) {
        if self.hit(id) {
            self.remove(id);
        } else {
            self.add(id);
        }
    }

    /// **点选规则的唯一落点**：`hit = None` 表示点在空白处。
    ///
    /// - 点空白 + 不加选 ⇒ 清空（「点击物体才出现把手」，所以点空白就该消失）；
    /// - 点空白 + 加选 ⇒ 不动（Shift 点空白是常见的手滑，不该把已选的清掉）；
    /// - 点中 + 不加选 ⇒ 单选；
    /// - 点中 + 加选 ⇒ 切换。
    pub fn apply(&mut self, hit: Option<ObjId>, additive: bool) {
        match (hit, additive) {
            (None, false) => self.clear(),
            (None, true) => {}
            (Some(id), false) => self.select(id),
            (Some(id), true) => self.toggle(id),
        }
    }

    /// 场景删过对象之后清理死号（号不复用，所以「不在表里」就等于已死）。
    pub fn retain(&mut self, mut alive: impl FnMut(ObjId) -> bool) {
        self.ids.retain(|id| alive(*id));
        if let Some(active) = self.active {
            if !self.hit(active) {
                self.active = self.ids.first().copied();
            }
        }
    }
}

/// 一个对象被选中之后给出的**把手锚点**：模型、灯、相机都回答同一张表。
///
/// 有了它，「选中 → 出把手」这条链对三类对象一字不差：
/// 选中集给 id ⇒ 场景给 [`Anchor`] ⇒ `crate::handle::build` 出几何。相机将来被选中也是填这张表，
/// 而不是在壳里写 `if 是相机 { ... }`。
///
/// **锚点不回答「用哪一把」**：它只说「在哪儿、多能出哪几把」。「这一刻画哪把」是工具状态
/// （壳的 `W`/`E`/`R`），「能不能画」是 [`HandleSet`]。以前这里是一个 `mode: Mode` 单值，
/// 等于「一个对象一个模式」——灯（要拖要转）和相机（要拖）都装不进去。
///
/// **锚点也不回答「多大」**：把手大小是屏幕口径（`world_per_pixel × style::GIZMO_SIZE_PX`），
/// 得知道相机和视口高，只有装配段（`07_handle`）有。这里报世界尺寸（`half`），
/// 不报一个会随物体缩放跑偏的 `size`——那种字段必然写着「跟着对象尺度走」然后和屏幕口径打架。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// 把手原点（世界空间）：物体中心、灯的发光点、相机的机位。
    pub origin: Vec3,
    /// 包围盒半边（世界空间）：选中盒的 12 条棱按它拉开。灯 / 相机没有体积就给一个小的常数。
    pub half: Vec3,
    /// 这个对象**能出哪几把**（可多选）：模型 `MOVE|ROTATE|SCALE`，灯 `MOVE|ROTATE`，
    /// 相机 `MOVE`，只改方向的太阳 `ROTATE`。由对象自己声明，不是由 `anchor()` 选。
    pub handles: HandleSet,
}

impl Anchor {
    pub fn new(origin: Vec3, half: Vec3, handles: HandleSet) -> Self {
        Self {
            origin,
            half,
            handles,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (ObjId, ObjId, ObjId) {
        let mut r = ObjIds::new();
        (r.issue(), r.issue(), r.issue())
    }

    #[test]
    fn ids_are_unique_and_never_zero() {
        let (a, b, c) = ids();
        assert_eq!(a.raw(), 1);
        assert_eq!(b.raw(), 2);
        assert_eq!(c.raw(), 3);
        assert_ne!(a, b, "一号一对象，不重复");
    }

    #[test]
    fn a_fresh_selection_holds_nothing() {
        let s = Selection::new();
        assert!(s.is_empty());
        assert_eq!(s.active(), None);
    }

    #[test]
    fn clicking_an_object_selects_it_and_makes_it_active() {
        let (a, b, _) = ids();
        let mut s = Selection::new();
        s.apply(Some(a), false);
        assert!(s.hit(a));
        assert_eq!(s.active(), Some(a));
        s.apply(Some(b), false);
        assert!(!s.hit(a), "不按 Shift 点另一个对象是单选，旧的让位");
        assert_eq!(s.active(), Some(b));
    }

    #[test]
    fn clicking_empty_space_clears_but_shift_clicking_it_does_not() {
        let (a, _, _) = ids();
        let mut s = Selection::new();
        s.apply(Some(a), false);
        s.apply(None, true);
        assert!(s.hit(a), "Shift 点空白是手滑，不该把已选的清掉");
        s.apply(None, false);
        assert!(s.is_empty(), "点空白要清空：把手跟着消失");
        assert_eq!(s.active(), None);
    }

    #[test]
    fn shift_click_toggles_and_moves_the_active_object() {
        let (a, b, _) = ids();
        let mut s = Selection::new();
        s.apply(Some(a), false);
        s.apply(Some(b), true);
        assert_eq!(s.len(), 2);
        assert_eq!(s.active(), Some(b), "后加进来的那个成为主选");

        s.apply(Some(b), true);
        assert_eq!(s.len(), 1, "Shift 点已选中的对象是取消它");
        assert_eq!(s.active(), Some(a), "主选被取消后落到剩下的那个");
    }

    #[test]
    fn active_falls_back_when_the_object_disappears() {
        let (a, b, _) = ids();
        let mut s = Selection::new();
        s.apply(Some(a), false);
        s.apply(Some(b), true);
        // b 被删了：主选落回 a，a 自己也被删就空。
        s.retain(|id| id != b);
        assert_eq!(s.ids(), &[a]);
        assert_eq!(s.active(), Some(a));
        s.retain(|_| false);
        assert!(s.is_empty());
        assert_eq!(s.active(), None);
    }

    #[test]
    fn the_selection_is_kind_blind() {
        // 同一个选中集里放「一盏灯」和「一个模型」：它只认号，不认种类——
        // 这正是「灯光与相机走一样逻辑」在数据层的保证。
        let mut r = ObjIds::new();
        let lamp = r.issue();
        let cube = r.issue();
        let mut s = Selection::new();
        s.apply(Some(lamp), false);
        s.apply(Some(cube), true);
        assert_eq!(s.len(), 2);
        assert_eq!(s.active(), Some(cube));
    }
}
