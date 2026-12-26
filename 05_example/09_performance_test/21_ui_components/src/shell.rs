// 代码风格鸿蒙化
// USD 未涉及：案例壳——只持一台 Studio，一帧一句 tick，不碰界面 / 窗口 / 像素。
//! 是什么：`21_ui_components` 的壳（`impl App`）：控件目录的整帧驱动（开窗消息泵、输入分发、
//!   声明树排版落笔、3D / 2D 视口槽位渲染、上屏、读数回填）全在引擎 `geom23_studio::showcase::Showcase`，
//!   壳只留一句 `studio.tick(frame)`。
//! 参数和返回：`UiCase::new(studio)` 由 `main` 的 `.boot(..)` 在开窗后注入；`frame` 每帧调一次。
//! 用在：05_example/09_performance_test/21_ui_components。

use geom23_studio::{App, Frame, Studio, StudioError};

/// 本案的壳：业务状态在 `config::Catalog`（开窗时随 `.ui(..)` 交给引擎），壳只持宿主。
pub(crate) struct UiCase {
    /// 引擎运行时宿主（`Runtime::Ui`）。
    studio: Studio,
}

impl UiCase {
    /// 组装案例壳（与 01_animation / 10_graphic_2d 同一个写法）。
    pub(crate) fn new(studio: Studio) -> Self {
        Self { studio }
    }
}

impl App for UiCase {
    fn frame(&mut self, frame: &mut Frame) -> Result<(), StudioError> {
        // 一帧一句话：消息泵 → 输入（点击 / 悬停 / 滚轮 / Esc）→ 声明 → 排版 → 视口槽位渲染 → 落笔 → 上屏；
        // 返回 true 表示该关窗（窗口 × / Esc / GEOM23_FRAMES 到数）。
        if self.studio.tick(frame) {
            frame.request_close();
        }
        Ok(())
    }
}