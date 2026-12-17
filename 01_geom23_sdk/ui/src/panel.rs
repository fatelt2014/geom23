// USD 符合性待核：未过契约 §21 三闸
//! 是什么：面板数据层（与绘制无关的纯数据）：标题、分组、行、量程、选中 / 禁用 / 可见、命中回填、滚动夹取。
//! 参数和返回：[`PanelRow`] / [`PanelChoice`] / [`PanelSection`]；[`RowKind`] 由数据推导；[`HitSlot`] 回填命中。
//! 一般用法：案例只填这些数据，控件形态由数据推导；点击 / 改值 / 滚动结果由 ui 层回填给案例。
//! 约束：本模块零 egui、零 `Frame`；不画任何东西，不持有画布句柄。

/// 一行控件的形态：由行的数据推导，案例不直接选绘制方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// 纯展示：不可点、不可拖（禁用或纯文本行）。
    Label,
    /// 可点按钮。
    Button,
    /// 带量程的滑条（可拖）。
    Slider,
    /// 颜色块（色板弹层里的一色）。
    Swatch,
}

/// 一行数据：标签、当前值文案、归一化位置、量程、启用 / 可见状态、业务键。
#[derive(Clone, Debug, PartialEq)]
pub struct PanelRow {
    /// 业务键：回填「哪个 id 被点了 / 值改成多少」时用它对齐。
    pub key: String,
    /// 行标签（左侧文案）。
    pub label: String,
    /// 当前值文案（右侧展示，纯展示用）。
    pub value: String,
    /// 量程 `(min, max)`；`None` 表示这行不是滑条。
    pub range: Option<(f32, f32)>,
    /// 是否可交互；禁用行退化成 [`RowKind::Label`]。
    pub enabled: bool,
    /// 是否可见；不可见行不参与布局与命中。
    pub visible: bool,
    /// 颜色块色值 `0xRRGGBB`；`Some` 时这行是 [`RowKind::Swatch`]。
    pub swatch: Option<u32>,
}

impl PanelRow {
    /// 由数据推导控件形态：禁用 → Label；有色块 → Swatch；有量程 → Slider；其余 → Button。
    pub fn kind(&self) -> RowKind {
        if !self.enabled {
            return RowKind::Label;
        }
        if self.swatch.is_some() {
            return RowKind::Swatch;
        }
        if self.range.is_some() {
            return RowKind::Slider;
        }
        RowKind::Button
    }
}

/// 一颗可选按钮：文案 + 选中 + 可点。
#[derive(Clone, Debug, PartialEq)]
pub struct PanelChoice {
    pub label: String,
    pub selected: bool,
    pub enabled: bool,
}

/// 一块面板：标题条 + 可选按钮组 + 数据行。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelSection {
    pub title: String,
    pub choices: Vec<PanelChoice>,
    pub rows: Vec<PanelRow>,
}

impl PanelSection {
    /// 只返回可见行（保持原序），布局与命中都只看这一份。
    pub fn visible_rows(&self) -> Vec<&PanelRow> {
        self.rows.iter().filter(|r| r.visible).collect()
    }
}

/// 命中回填：本帧哪颗按钮、哪一行被点到（`None` = 没点中）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HitSlot {
    pub choice: Option<usize>,
    pub row: Option<usize>,
}

/// 矩形命中判定：`rect = (x, y, w, h)`，点 `(x, y)` 在矩形内（含边界）返回 `true`。
pub fn hit_rect(rect: (f32, f32, f32, f32), x: f32, y: f32) -> bool {
    let (rx, ry, rw, rh) = rect;
    x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
}

/// 滚动位置夹取：`scroll ∈ [0, max(0, content_h - avail)]`；非有限值回 0。
///
/// 目的：内容装得下时 `content_h - avail <= 0`，滚动钉死在 0；滚轮拖过头也不会出现负滚动或空白尾部。
pub fn clamp_scroll(content_h: f32, avail: f32, scroll: f32) -> f32 {
    if !content_h.is_finite() || !avail.is_finite() || scroll.is_nan() {
        return 0.0;
    }
    let max = (content_h - avail).max(0.0);
    // 无穷大夹到上限；只有 NaN 才回 0。
    scroll.clamp(0.0, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(enabled: bool, range: Option<(f32, f32)>, swatch: Option<u32>) -> PanelRow {
        PanelRow {
            key: "k".to_owned(),
            label: "标签".to_owned(),
            value: "值".to_owned(),
            range,
            enabled,
            visible: true,
            swatch,
        }
    }

    #[test]
    fn row_kind_maps_from_data() {
        assert_eq!(row(true, None, None).kind(), RowKind::Button);
        assert_eq!(row(true, Some((0.0, 1.0)), None).kind(), RowKind::Slider);
        assert_eq!(row(true, None, Some(0xFF8A1E)).kind(), RowKind::Swatch);
        // 禁用行退化成 Label，即使带量程 / 色块。
        assert_eq!(row(false, Some((0.0, 1.0)), None).kind(), RowKind::Label);
        assert_eq!(row(false, None, Some(0xFF8A1E)).kind(), RowKind::Label);
    }

    #[test]
    fn visible_rows_filters_hidden() {
        let mut s = PanelSection::default();
        s.rows.push(PanelRow {
            key: "a".into(),
            label: "A".into(),
            value: String::new(),
            range: None,
            enabled: true,
            visible: true,
            swatch: None,
        });
        s.rows.push(PanelRow {
            key: "b".into(),
            label: "B".into(),
            value: String::new(),
            range: None,
            enabled: true,
            visible: false,
            swatch: None,
        });
        let visible = s.visible_rows();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].key, "a");
    }

    #[test]
    fn hit_rect_inside_and_outside() {
        let rect = (10.0, 20.0, 100.0, 40.0);
        assert!(hit_rect(rect, 10.0, 20.0)); // 左上角含边界
        assert!(hit_rect(rect, 110.0, 60.0)); // 右下角含边界
        assert!(hit_rect(rect, 60.0, 40.0)); // 内部
        assert!(!hit_rect(rect, 9.0, 20.0)); // 左外
        assert!(!hit_rect(rect, 110.0, 61.0)); // 下外
    }

    #[test]
    fn scroll_is_clamped_to_valid_range() {
        // 内容装得下：滚动钉 0。
        assert_eq!(clamp_scroll(80.0, 100.0, 30.0), 0.0);
        assert_eq!(clamp_scroll(80.0, 100.0, -10.0), 0.0);
        // 内容超出 60：滚动 ∈ [0, 60]。
        assert_eq!(clamp_scroll(160.0, 100.0, -5.0), 0.0);
        assert_eq!(clamp_scroll(160.0, 100.0, 90.0), 60.0);
        assert_eq!(clamp_scroll(160.0, 100.0, 30.0), 30.0);
        // 非有限值回 0，不让 NaN 渗进布局。
        assert_eq!(clamp_scroll(f32::NAN, 100.0, 10.0), 0.0);
        assert_eq!(clamp_scroll(160.0, 100.0, f32::INFINITY), 60.0);
    }

    #[test]
    fn hit_slot_backfills_choice_and_row() {
        let mut slot = HitSlot::default();
        assert_eq!(
            slot,
            HitSlot {
                choice: None,
                row: None
            }
        );
        slot.choice = Some(2);
        slot.row = Some(7);
        assert_eq!(slot.choice, Some(2));
        assert_eq!(slot.row, Some(7));
    }
}
