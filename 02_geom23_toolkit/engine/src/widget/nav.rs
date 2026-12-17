// USD 符合性待核：未过契约 §21 三闸
//! 是什么：`< BACK` 返回按钮：版式、落笔、命中与退出（右上角 / 左上角两版）。
//! 参数和返回：`rect` / `rect_left` 给矩形；`draw` / `draw_left` 落笔；`hit` / `hit_left` 判命中；`leave() -> !` 退出进程。
//! 一般用法：每帧先 `draw` 再 `hit`，命中就调 `leave()`。
//! 用在案例：所有带窗口案例的返回按钮（早期案例 等）
//! 公式：x = frame_w − MARGIN − WIDTH；y = MARGIN；h = FONT_PT × 1.5（与参数面板同一行高比例）
//! 符号：frame_w 窗口宽（pt）；MARGIN 角边距 12；WIDTH 固定宽 76（`rect` 不接 `Frame`，不能按文字量宽）
//! 核心思想：**命中矩形与落笔矩形是同一个函数算的**——两处各写一遍，界面一动就会「看得见的地方点不到」

use crate::app::Frame;
use crate::layout::ParamPanel;

use super::theme;

/// 按钮文字（ASCII）。
const LABEL: &str = "< BACK";

const FONT_PT: f32 = 13.0;
const PAD_PT: f32 = 9.0;
/// 行高 = 字号 × 1.5，与参数面板同比例。
const LINE_PT: f32 = FONT_PT * 1.5;
/// 离窗口角的边距（pt）。
const MARGIN_PT: f32 = 12.0;
/// 固定宽度：`rect()` 不接 `Frame`（命中要在只有数字的地方算），不能按文字量宽。
const WIDTH_PT: f32 = 76.0;

/// 是什么：退出案例进程（回终端）。
/// 返回：不返回（`process::exit(0)`，跳过 `Drop`；软光栅档没有外部句柄，接入 GPU 后要改成正常退出路径）。
/// 用在哪：点中按钮时。
pub fn leave() -> ! {
    std::process::exit(0)
}

/// 是什么：右上角按钮矩形。参数：`frame_w_pt` 窗口宽（`Frame::size()`，pt）。返回：`(x, y, 宽, 高)`。
pub fn rect(frame_w_pt: f32) -> (f32, f32, f32, f32) {
    (
        frame_w_pt - MARGIN_PT - WIDTH_PT,
        MARGIN_PT,
        WIDTH_PT,
        LINE_PT,
    )
}

/// 是什么：左上角按钮矩形——给「共享场景」标题让位，`< BACK` 站在标题前面。
pub fn rect_left() -> (f32, f32, f32, f32) {
    (MARGIN_PT, MARGIN_PT, WIDTH_PT, LINE_PT)
}

/// 是什么：画左上角版本的按钮（与 [`draw`] 二选一，场景类案例用这个）。
pub fn draw_left(frame: &mut Frame<'_>, hovered: bool) {
    let (x, y, w, h) = rect_left();
    frame.rect(
        x,
        y,
        w,
        h,
        if hovered { theme::BUTTON_HOVER } else { theme::BUTTON },
    );
    frame.text(
        LABEL,
        x + PAD_PT,
        y + (h - FONT_PT) * 0.4,
        FONT_PT,
        theme::BUTTON_TEXT,
    );
}

/// 是什么：左上角按钮的命中测试。
pub fn hit_left(x_pt: f32, y_pt: f32) -> bool {
    let (bx, by, bw, bh) = rect_left();
    x_pt >= bx && x_pt <= bx + bw && y_pt >= by && y_pt <= by + bh
}

/// 是什么：按钮几何（内边距/行高/字号走 `ParamPanel`，不另起一套）。
fn metrics(frame_w_pt: f32) -> ParamPanel {
    let (x, y, w, _h) = rect(frame_w_pt);
    ParamPanel::new(x, y, w, PAD_PT, LINE_PT, FONT_PT)
}

/// 是什么：画右上角按钮。参数：`hovered` 由案例按 `hit` 的结果给。用在哪：每帧画完面板之后。
pub fn draw(frame: &mut Frame<'_>, hovered: bool) {
    let (frame_w_pt, _frame_h_pt) = frame.size();
    let m = metrics(frame_w_pt);
    frame.rect(
        m.x,
        m.y,
        m.width,
        m.line,
        if hovered { theme::BUTTON_HOVER } else { theme::BUTTON },
    );
    // 垂直居中：19.5 pt 行高里放 13 pt 的字，上边留 4 成。
    frame.text(
        LABEL,
        m.x + m.pad,
        m.y + (m.line - m.font) * 0.4,
        m.font,
        theme::BUTTON_TEXT,
    );
}

/// 是什么：右上角按钮的命中测试。参数：`x_pt`/`y_pt` 指针位置（pt）；`frame_w_pt` 窗口宽（pt）。
pub fn hit(x_pt: f32, y_pt: f32, frame_w_pt: f32) -> bool {
    let (bx, by, bw, bh) = rect(frame_w_pt);
    x_pt >= bx && x_pt <= bx + bw && y_pt >= by && y_pt <= by + bh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_sits_in_the_top_right_corner() {
        let (x, y, w, h) = rect(1200.0);
        assert_eq!(x, 1200.0 - 12.0 - 76.0);
        assert_eq!(y, 12.0);
        assert_eq!(w, 76.0);
        assert_eq!(h, 19.5);
        assert!(x + w <= 1200.0);
    }

    #[test]
    fn hit_matches_draw_rect() {
        let (x, y, w, h) = rect(1200.0);
        assert!(hit(x + 1.0, y + 1.0, 1200.0));
        assert!(hit(x + w - 1.0, y + h - 1.0, 1200.0));
        assert!(!hit(12.0, 12.0, 1200.0), "左上角的面板不该被判成按钮");
    }

    #[test]
    fn window_narrower_than_the_button_does_not_panic() {
        let (x, _, _, _) = rect(10.0);
        assert!(x.is_finite());
        assert!(!hit(5.0, 20.0, 10.0));
    }
}
