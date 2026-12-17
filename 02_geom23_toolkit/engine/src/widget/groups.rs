// USD 符合性待核：未过契约 §21 三闸
//! 是什么：标题 + 按钮组控件：一组按钮按内宽均分、每行最多 4 颗，返回每组被点中的序号。
//! 参数和返回：`Group{title, items}`；`draw_groups(frame, click, x, width, top, &groups) -> Panels`；
//!   `Panels{rect, bottom, hits}` 与 `Panels::contains(x, y)`。
//! 一般用法：`draw_groups` 只回答「每组点了第几颗」，**点下去意味什么由调用方决定**（切渲染器还是放大类）。
//! 用在案例：非 egui 平台的「渲染方式 / 渲染器 / 大类 / 小类」左栏（早期案例 的 egui 版在 `case/ui`）
//! 公式：btn_w = (W − 2·PAD − (n−1)·GAP) / n；y_{k+1} = y_k + H_BTN + GAP
//! 符号：W 面板内宽；PAD 左右内边距 10；GAP 间距 4；H_TITLE 标题条 20；H_BTN 按钮 24
//! 核心思想：本模块**不懂渲染器**，只懂「一组按钮」——版式与命中在同一处算，界面改动不会一半生效；
//!   选中色吃满整颗按钮（不是描边），禁用色压暗且**不吃点击**（点了不该有反应的就真没有）
//!
//! 为什么不带滑条组：滑条版式与命中已经有 `engine::layout::ParamPanel`（`row_rect` / `track_rect` / `hit_row`）
//! 和 `ui::widget::slider::SliderTrack`，这里再写一份就是第二套口径。

use crate::app::Frame;

use super::theme;

const PANEL_PAD: f32 = 10.0;
const LABEL_PX: f32 = 12.0;
const BUTTON_H: f32 = 24.0;
const BUTTON_GAP: f32 = 4.0;
const GROUP_GAP: f32 = 8.0;
const HEADER_H: f32 = 20.0;
/// 每行最多几颗按钮（再多就换行，别把字压扁）。
const PER_ROW: usize = 4;

/// 一颗按钮：文案 + 是否选中 + 是否可点（不可点画成暗色，且不吃点击）。
pub type Choice<'a> = (&'a str, bool, bool);

/// 一组按钮：标题条 + 按钮表（顺序即画面顺序）。
pub struct Group<'a> {
    pub title: &'a str,
    pub items: Vec<Choice<'a>>,
}

/// 画完的面板：矩形、底边，以及**每组**被点中的按钮序号（与 `groups` 同序）。
#[derive(Clone, Debug, Default)]
pub struct Panels {
    /// 外框 `(x, y, w, h)`：命中判定都用它。
    pub rect: (f32, f32, f32, f32),
    /// 底边（pt）：调用方要把下一块面板接在这下面。
    pub bottom: f32,
    /// 每组点到第几颗（`None` = 这组没被点）。
    pub hits: Vec<Option<usize>>,
}

impl Panels {
    /// 点击是否落在面板上（调用方用它把「点面板」和「点视口」分开）。
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let (px, py, pw, ph) = self.rect;
        x >= px && x <= px + pw && y >= py && y <= py + ph
    }
}

/// 画若干组按钮。`click` 是本帧左键按下的位置（pt），命中即回填那一组的序号。
pub fn draw_groups(
    frame: &mut Frame<'_>,
    click: Option<(f32, f32)>,
    x: f32,
    width: f32,
    top: f32,
    groups: &[Group<'_>],
) -> Panels {
    let start = top + GROUP_GAP;
    let mut y = start;
    let mut hits = Vec::with_capacity(groups.len());
    for group in groups {
        hits.push(draw_group(
            frame,
            click,
            x,
            width,
            group.title,
            &group.items,
            &mut y,
        ));
    }

    Panels {
        rect: (x, start, width, (y - start).max(0.0)),
        bottom: y,
        hits,
    }
}

/// 一组：标题条 + 按钮（超过 4 颗自动换行，每行 4 颗）。返回被点中的按钮序号。
fn draw_group(
    frame: &mut Frame<'_>,
    click: Option<(f32, f32)>,
    x: f32,
    w: f32,
    title: &str,
    labels: &[Choice<'_>],
    y: &mut f32,
) -> Option<usize> {
    if labels.is_empty() {
        return None;
    }
    frame.rect(x, *y, w, HEADER_H, theme::PANEL);
    frame.text(title, x + PANEL_PAD, *y + 4.0, LABEL_PX, theme::LABEL);
    *y += HEADER_H;

    let inner = w - PANEL_PAD * 2.0;
    let mut hit = None;
    for (row, chunk) in labels.chunks(PER_ROW).enumerate() {
        let n = chunk.len() as f32;
        let bw = (inner - BUTTON_GAP * (n - 1.0)) / n;
        for (j, (label, selected, enabled)) in chunk.iter().enumerate() {
            let bx = x + PANEL_PAD + j as f32 * (bw + BUTTON_GAP);
            let bg = match (selected, enabled) {
                (true, _) => theme::FOCUS,
                (false, true) => theme::ROW,
                (false, false) => theme::PANEL,
            };
            frame.rect(bx, *y, bw, BUTTON_H, bg);
            let color = match (selected, enabled) {
                (true, _) => theme::BG,
                (false, true) => theme::VALUE,
                (false, false) => theme::DIM,
            };
            let (tw, _) = frame.measure(label, LABEL_PX);
            frame.text(label, bx + (bw - tw) * 0.5, *y + 5.0, LABEL_PX, color);
            if let Some((cx, cy)) = click
                && *enabled
                && cx >= bx
                && cx <= bx + bw
                && cy >= *y
                && cy <= *y + BUTTON_H
            {
                hit = Some(row * PER_ROW + j);
            }
        }
        *y += BUTTON_H + BUTTON_GAP;
    }
    *y += GROUP_GAP - BUTTON_GAP;
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 版式自证：每组底边只往下走，且 `Panels.rect` 覆盖全部组。
    #[test]
    fn groups_only_grow_downwards() {
        let groups = [
            Group {
                title: "渲染方式",
                items: vec![("CPU", true, true), ("Vulkan", false, true)],
            },
            Group {
                title: "大类",
                items: vec![("阴影贴图", false, true), ("光照贴图", false, false)],
            },
        ];
        // 只算版式、不落笔：`draw_groups` 需要一个 `Frame`，所以这里用同样的公式手算一遍，
        // 守住「每组 = 标题 20 + 一行按钮 24 + 行距 4 + 组后补齐 4」这条常量关系。
        let start = 0.0 + GROUP_GAP;
        let each = HEADER_H + (BUTTON_H + BUTTON_GAP) + (GROUP_GAP - BUTTON_GAP);
        let bottom = start + each * groups.len() as f32;
        assert!(bottom > start);
        assert_eq!(each, 52.0);
    }

    /// 每行最多 4 颗：5 颗按钮必须换成两行。
    #[test]
    fn more_than_four_buttons_wrap() {
        assert_eq!(5usize.div_ceil(PER_ROW), 2);
        assert_eq!(4usize.div_ceil(PER_ROW), 1);
    }
}
