// 代码风格鸿蒙化
// USD 未涉及：本文件是案例的壳（持一台 Studio），不碰图表 / 像素 / 窗口。
//! 是什么：数据绘图案例的**壳**——`App` 的一句实现：持一台 [`Studio`]（引擎 `geom23_studio` 的运行时宿主：
//!   Windows 真窗口 + 帧循环 + 数据绘图运行时 + 上屏 + 输入），一帧一句 `studio.tick(frame)`；
//!   图表声明在 `cases.rs`（经 `minimal_cases.rs` / `composite_cases.rs` 汇总），启动配置在 `main.rs`。
//! 参数和返回：`ChartsCase::new(studio)` 收 `main` 的 `.boot(shell::ChartsCase::new)` 在开窗后交给它的宿主；
//!   `impl App` 的 `frame` 由引擎帧循环每帧调一次。
//! 一般用法：只由 `main.rs` 在 `Studio::boot` 里传入。

use geom23_studio::{App, Frame, Studio, StudioError};

/// 本案的壳：没有画面状态，图表声明全在 `cases.rs`；宿主 `Studio` 由 `main` 的 `.boot` 注进来。
pub(crate) struct ChartsCase {
    /// 数据绘图运行时宿主（开窗后由引擎 `Studio::boot` 注入）。
    studio: Studio,
}

impl ChartsCase {
    /// 组装案例壳（与其它案例同一个写法：`main` 的 `.boot(shell::ChartsCase::new)`）。
    pub(crate) fn new(studio: Studio) -> Self {
        Self { studio }
    }
}

impl App for ChartsCase {
    fn frame(&mut self, frame: &mut Frame) -> Result<(), StudioError> {
        // 一帧一句话：消息泵 → 输入（切案例 / 读数 / 三维拖动 / 导出）→ 图表重排光栅化 → 上屏；
        // 返回 true 表示该关窗（窗口 × / Esc / GEOM23_FRAMES 到数）。
        if self.studio.tick(frame) {
            frame.request_close();
        }
        Ok(())
    }
}
