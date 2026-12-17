// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视图状态与领域状态的划分。
//! 参数和返回：ViewState 及字段分组。
//! 一般用法：可撤销的进领域态，纯显示偏好留视图态。
//! 用在案例：暂无

use std::collections::HashMap;

use geom23_core::math::vec::Vec2;

/// 面板编号。取值由调用方定义（左栏 / 右栏 / 底部栏……），`ui` 只当键用。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct PanelId(pub u16);

/// 分组编号（图层树里的可折叠节点）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct GroupId(pub u64);

/// 工具编号（钢笔 / 铅笔 / 选择……）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct ToolId(pub u16);

/// 控件编号。立即模式下控件的身份靠「每帧算同一串哈希」得到，不靠对象地址。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct WidgetId(pub u64);

/// 领域对象的编号。不透明：`ui` 不知道它背后是图元、图层还是场景节点。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct ObjectId(pub u64);

/// 画布视口：缩放与平移。**不是** `2d::canvas::viewport`，
/// 那一份管坐标换算，这一份只管「用户上次看到哪」，重启后应当保留。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CanvasView {
    /// 1.0 = 100%。夹在 [`ViewState::MIN_ZOOM`] 与 [`ViewState::MAX_ZOOM`] 之间。
    pub zoom: f32,
    /// 画布原点的屏幕偏移（逻辑像素）。
    pub pan: Vec2,
}

impl Default for CanvasView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

/// 三栏布局的宽度 / 高度（逻辑像素）。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PanelLayout {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            left: 240.0,
            right: 280.0,
            bottom: 200.0,
        }
    }
}

/// 会话级视图态。
///
/// 默认值有意做成「打开就是可用状态」：工具是第一个、无选中、分组折叠、
/// 画布 100%、三栏是默认宽度。任何一项默认成 0 都会让第一次启动的界面看起来坏了。
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ViewState {
    pub active_tool: ToolId,
    pub selection: Vec<ObjectId>,
    pub expanded: HashMap<GroupId, bool>,
    pub scroll: HashMap<PanelId, f32>,
    pub canvas: CanvasView,
    pub panels: PanelLayout,
    /// 键盘焦点所在的控件。`None` 表示焦点在画布 / 窗口本身。
    pub focus: Option<WidgetId>,
}

impl ViewState {
    pub const MIN_ZOOM: f32 = 0.02;
    pub const MAX_ZOOM: f32 = 64.0;
    /// 面板宽高下限：再小就放不下标题文字了。
    pub const MIN_PANEL: f32 = 120.0;
    pub const MAX_PANEL: f32 = 720.0;

    pub fn new() -> Self {
        Self::default()
    }

    // ---- 折叠 ----

    /// 未记录过的分组按**展开**处理。
    ///
    /// 折叠是例外而不是常态：新建分组就藏起来，用户会以为「我建的东西丢了」。
    pub fn is_expanded(&self, group: GroupId) -> bool {
        self.expanded.get(&group).copied().unwrap_or(true)
    }

    pub fn set_expanded(&mut self, group: GroupId, expanded: bool) {
        self.expanded.insert(group, expanded);
    }

    /// 返回切换后的状态，省一次 `is_expanded`。
    pub fn toggle_expanded(&mut self, group: GroupId) -> bool {
        let next = !self.is_expanded(group);
        self.set_expanded(group, next);
        next
    }

    /// 丢掉已经不存在的分组的折叠记录。打开工程后调一次，避免表无限增长。
    pub fn retain_groups(&mut self, alive: impl Fn(GroupId) -> bool) {
        self.expanded.retain(|g, _| alive(*g));
    }

    // ---- 滚动 ----

    pub fn scroll_of(&self, panel: PanelId) -> f32 {
        self.scroll.get(&panel).copied().unwrap_or(0.0)
    }

    /// 设置滚动位置。负值与 NaN 统一夹成 0：滚动位置是「已经滚过去多少」，
    /// 负数没有物理意义，而 NaN 会污染后续所有布局计算。
    pub fn set_scroll(&mut self, panel: PanelId, offset: f32) {
        let v = if offset.is_finite() {
            offset.max(0.0)
        } else {
            0.0
        };
        self.scroll.insert(panel, v);
    }

    // ---- 画布 ----

    pub fn set_zoom(&mut self, zoom: f32) {
        if zoom.is_finite() {
            self.canvas.zoom = zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        }
    }

    /// 按倍率缩放。滚轮缩放传的就是这个（`1.1` / `0.9` 这类）。
    pub fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.set_zoom(self.canvas.zoom * factor);
        }
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        if dx.is_finite() && dy.is_finite() {
            self.canvas.pan = Vec2::new(self.canvas.pan.x + dx, self.canvas.pan.y + dy);
        }
    }

    /// 回到 100% 且居中。
    pub fn reset_view(&mut self) {
        self.canvas = CanvasView::default();
    }

    // ---- 选择 ----

    pub fn is_selected(&self, id: ObjectId) -> bool {
        self.selection.contains(&id)
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    /// 只选这一个（替换原选择）。
    pub fn select_only(&mut self, id: ObjectId) {
        self.selection.clear();
        self.selection.push(id);
    }

    pub fn add_to_selection(&mut self, id: ObjectId) {
        if !self.is_selected(id) {
            self.selection.push(id);
        }
    }

    /// 点一下：已选则取消，未选则加入。返回操作后是否处于选中态。
    pub fn toggle_selection(&mut self, id: ObjectId) -> bool {
        if let Some(pos) = self.selection.iter().position(|s| *s == id) {
            self.selection.remove(pos);
            false
        } else {
            self.selection.push(id);
            true
        }
    }

    // ---- 焦点 ----

    pub fn is_focused(&self, id: WidgetId) -> bool {
        self.focus == Some(id)
    }

    pub fn set_focus(&mut self, id: WidgetId) {
        self.focus = Some(id);
    }

    pub fn clear_focus(&mut self) {
        self.focus = None;
    }

    /// 把焦点交给下一个控件（Tab 键）。`order` 是本帧可见控件的顺序表，
    /// 不在表里的旧焦点会被丢弃——控件消失后焦点不能悬空。
    pub fn focus_next(&mut self, order: &[WidgetId], forward: bool) {
        if order.is_empty() {
            self.focus = None;
            return;
        }
        let current = self.focus.and_then(|f| order.iter().position(|w| *w == f));
        self.focus = Some(match current {
            None => order[0],
            Some(i) => {
                let n = order.len();
                let next = if forward {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                };
                order[next]
            }
        });
    }

    // ---- 布局 ----

    /// 拖动面板分隔条。夹在 [`Self::MIN_PANEL`] 与 [`Self::MAX_PANEL`] 之间：
    /// 不设下限会出现「面板被拖没了」，不设上限会出现「主视图被挤成一条缝」。
    pub fn set_panel(&mut self, edge: PanelEdge, size: f32) {
        if !size.is_finite() {
            return;
        }
        let v = size.clamp(Self::MIN_PANEL, Self::MAX_PANEL);
        match edge {
            PanelEdge::Left => self.panels.left = v,
            PanelEdge::Right => self.panels.right = v,
            PanelEdge::Bottom => self.panels.bottom = v,
        }
    }
}

/// 三栏里被拖动的那一条。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelEdge {
    Left,
    Right,
    Bottom,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u64) -> ObjectId {
        ObjectId(n)
    }

    #[test]
    fn new_groups_are_expanded_by_default() {
        let mut s = ViewState::new();
        assert!(s.is_expanded(GroupId(1)));
        assert!(!s.toggle_expanded(GroupId(1)));
        assert!(!s.is_expanded(GroupId(1)));
        assert!(s.toggle_expanded(GroupId(1)));
    }

    #[test]
    fn scroll_rejects_negative_and_nan() {
        let mut s = ViewState::new();
        let p = PanelId(2);
        assert_eq!(s.scroll_of(p), 0.0);
        s.set_scroll(p, 42.0);
        assert_eq!(s.scroll_of(p), 42.0);
        s.set_scroll(p, -5.0);
        assert_eq!(s.scroll_of(p), 0.0);
        s.set_scroll(p, f32::NAN);
        assert_eq!(s.scroll_of(p), 0.0);
    }

    #[test]
    fn zoom_stays_inside_limits() {
        let mut s = ViewState::new();
        s.set_zoom(1000.0);
        assert_eq!(s.canvas.zoom, ViewState::MAX_ZOOM);
        s.set_zoom(0.0);
        assert_eq!(s.canvas.zoom, ViewState::MIN_ZOOM);
        s.reset_view();
        assert_eq!(s.canvas.zoom, 1.0);
        s.zoom_by(f32::NAN);
        assert_eq!(s.canvas.zoom, 1.0);
        s.zoom_by(2.0);
        assert_eq!(s.canvas.zoom, 2.0);
    }

    #[test]
    fn selection_toggle_and_single_select() {
        let mut s = ViewState::new();
        assert!(s.toggle_selection(id(1)));
        assert!(s.toggle_selection(id(2)));
        assert_eq!(s.selection.len(), 2);
        assert!(!s.toggle_selection(id(1)));
        assert_eq!(s.selection, vec![id(2)]);
        s.select_only(id(3));
        assert_eq!(s.selection, vec![id(3)]);
        s.add_to_selection(id(3));
        assert_eq!(s.selection.len(), 1, "重复加入不应产生重复项");
        s.clear_selection();
        assert!(s.selection.is_empty());
    }

    #[test]
    fn tab_focus_cycles_and_survives_missing_widget() {
        let mut s = ViewState::new();
        let order = [WidgetId(10), WidgetId(11), WidgetId(12)];

        s.focus_next(&order, true);
        assert!(s.is_focused(WidgetId(10)));
        s.focus_next(&order, true);
        assert!(s.is_focused(WidgetId(11)));
        s.focus_next(&order, true);
        assert!(s.is_focused(WidgetId(12)));
        s.focus_next(&order, true);
        assert!(s.is_focused(WidgetId(10)), "到末尾应回到第一个");
        s.focus_next(&order, false);
        assert!(s.is_focused(WidgetId(12)));

        // 焦点控件消失（这一帧不在表里）时，Tab 从第一个重新开始。
        s.set_focus(WidgetId(99));
        s.focus_next(&order, true);
        assert!(s.is_focused(WidgetId(10)));

        s.focus_next(&[], true);
        assert!(s.focus.is_none());
    }

    #[test]
    fn panel_sizes_are_clamped() {
        let mut s = ViewState::new();
        s.set_panel(PanelEdge::Left, 10.0);
        assert_eq!(s.panels.left, ViewState::MIN_PANEL);
        s.set_panel(PanelEdge::Left, 9999.0);
        assert_eq!(s.panels.left, ViewState::MAX_PANEL);
        s.set_panel(PanelEdge::Bottom, f32::NAN);
        assert_eq!(s.panels.bottom, 200.0, "非法值不改变布局");
    }

    #[test]
    fn dead_groups_are_dropped() {
        let mut s = ViewState::new();
        s.set_expanded(GroupId(1), false);
        s.set_expanded(GroupId(2), false);
        s.retain_groups(|g| g.0 == 1);
        assert_eq!(s.expanded.len(), 1);
        assert!(s.is_expanded(GroupId(2)), "被丢掉的分组回到默认展开");
    }
}
