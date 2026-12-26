// 代码风格鸿蒙化
// USD 未涉及：性能面板（2D / 3D 共用件 + 2D 壳）只摊读数、排版与落笔，不碰 USD 场景。
//! 性能面板模块（迁自 V2 `02_engine/perf` 的共用件 `common` + 二维壳 `src/2d.rs`）：
//!
//! | 文件 | 内容（V2 来处） |
//! | --- | --- |
//! | `01_format.rs` | 读数排版：毫秒 / 字节 / FPS / 千分位（V2 `common/src/format.rs`） |
//! | `02_stats.rs` | 账本：滑窗 / 分位 / 掉帧 / 卡顿 / FPS / 分配 / 进程 CPU 与常驻内存（V2 `common/src/stats.rs`） |
//! | `03_rows.rs` | 二维面板清单页：`Recorder::panel_rows()`（V2 `src/2d.rs` 的 `rows` + `recorder`） |
//! | `04_panel.rs` | 面板版面与落笔：圆角底板 + 字形图集 + 折行 + 滚轮（V2 `common/src/ui/{style,layout}.rs` 的样式与控件树，落笔由引擎自绘） |
//!
//! 没搬（V3 还没有对应用途，记协作看板）：V2 `common/src/book.rs`（3D 分账账本）、
//! `common/src/stats.rs` 的 `PartsMeter`、`src/3d.rs`（88 KB 三维壳，等 3D 视口迁来再搬）、
//! `common/src/config/01_hotkey.rs`（1/2/3 切执行链——V3 引擎目前只有 CPU 软件合成一条链）。
//!
//! 用法（引擎内）：`Recorder::new()` → 每帧 `submit(FrameSample)` / `set_steps(..)` →
//! `panel_rows()` → `PanelUi::paint(&mut frame, &rows)`。

#[path = "01_format.rs"]
pub mod format;
#[path = "04_panel.rs"]
pub mod panel;
#[path = "03_rows.rs"]
pub mod rows;
#[path = "02_stats.rs"]
pub mod stats;

pub use format::{bytes, fps, ms, thousands};
pub use panel::{PanelRect, PanelUi};
pub use rows::{Recorder, Row, Tone};
pub use stats::{Dist, FrameSample, Ledger, Scene, StepRow, DEFAULT_BUDGET_MS, WINDOW};

/// 面板抬头（V2 `geom23_perf::TITLE` 同字）。
pub const TITLE: &str = "性能参数";

/// 面板距视口左边距 / 上边距（pt）：V2 `common/src/ui/style.rs` 的 `PANEL_MARGIN`（2）。
pub const PANEL_MARGIN: f32 = 2.0;

/// 面板宽度（pt）：V2 `common/src/ui/style.rs` 的 `PANEL_WIDTH`（350），全库唯一一档。
pub const PANEL_WIDTH: f32 = 350.0;

/// 读数行字号（pt）：V2 `common/src/ui/style.rs` 的 `ROW_FONT`（12）。
pub const ROW_FONT: f32 = 12.0;

/// 行间距（pt）：V2 `common/src/ui/style.rs` 的 `ROW_GAP`（0；视觉行盒由 `panel::ROW_HEIGHT` = 24 pt 给）。
pub const ROW_GAP: f32 = 0.0;

/// 性能面板类别（`with_perf_panel(perf::D2, UiLayer::Panel)`）。与 V2 `perf::D2` / `perf::D3` 同形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// 二维性能面板（2D 案例 `with_perf_panel(perf::D2, ..)`）。
    TwoD,
    /// 三维性能面板（3D 案例 `with_perf_panel(perf::D3, ..)`）。
    ThreeD,
}

impl Panel {
    /// 短名（`D2` / `D3`）。
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::TwoD => "D2",
            Self::ThreeD => "D3",
        }
    }
}

/// 二维性能面板（`perf::D2`）。
pub const D2: Panel = Panel::TwoD;

/// 三维性能面板（`perf::D3`；V3 引擎暂无 3D 视口，声明它开窗时显式报错）。
pub const D3: Panel = Panel::ThreeD;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_kinds_have_v2_names() {
        assert_eq!(D2.name(), "D2");
        assert_eq!(D3.name(), "D3");
        assert_eq!(TITLE, "性能参数");
        // 样式常量：V2 `ui/style.rs` 最终值（2 / 350 / 12 / 0）。
        assert!((PANEL_MARGIN - 2.0).abs() < 1e-6);
        assert!((PANEL_WIDTH - 350.0).abs() < 1e-6);
        assert!((ROW_FONT - 12.0).abs() < 1e-6);
        assert_eq!(ROW_GAP, 0.0);
    }
}
