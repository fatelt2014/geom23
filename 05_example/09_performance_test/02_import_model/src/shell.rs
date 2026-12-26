// 代码风格鸿蒙化
// USD 未涉及：本文件是案例的壳（持一台 Studio），不碰场景几何 / 像素 / 窗口 / USD。
//! 是什么：案例的**壳**——`App` 的一句实现：持一台 [`Studio`]（引擎 `geom23_studio` 的运行时宿主：
//!   Windows 真窗口 + 帧循环 + 三维视口 + 轨道相机交互 + 性能面板 + 右上角「导出 USD 场景…」按钮面板 +
//!   上屏），一帧一句 `studio.tick(frame)`；舞台声明在 `stage.rs`，启动配置在 `main.rs`。
//! 参数和返回：`ModelCase::new(studio)` 收 `main` 的 `.boot(shell::ModelCase::new)` 在开窗后交给它的宿主；
//!   `impl App` 的 `frame` 由引擎帧循环每帧调一次。
//! 一般用法：只由 `main.rs` 在 `Studio::boot` 里传入。
//! 与 V2 的差别：V2 壳自己持 `nav: Active`、每帧 `navEvents → nav.drive` 再 `tick`，并自己挂
//!   `ExportPanel` 业务面板；V3 把相机交互 / 渲染节奏 / 面板落笔 / 导出按钮与另存为全收进引擎运行时，
//!   壳只留一句 `tick`。

use geom23_studio::{App, Frame, Studio, StudioError};

/// 本案的壳：没有画面状态，舞台全在 `stage.rs`，相机交互与导出面板全在引擎；宿主 `Studio` 由 `main` 的 `.boot` 注进来。
pub(crate) struct ModelCase {
    /// 三维视口与 UI 覆盖层（含已声明的性能面板 / 导出按钮面板）的运行时宿主。
    studio: Studio,
}

impl ModelCase {
    /// 组装案例壳（与 01_animation / 06_shader / 10_graphic_2d 同一个写法：`main` 的 `.boot(shell::ModelCase::new)`）。
    pub(crate) fn new(studio: Studio) -> Self {
        Self { studio }
    }
}

impl App for ModelCase {
    fn frame(&mut self, frame: &mut Frame) -> Result<(), StudioError> {
        // 一帧一句话：消息泵 → 输入（Esc / R 复位 / 1·2·3 切执行链 / Q·W·E 切渲染器 / 滚轮推拉 /
        // Alt + 左右键拖相机 / 点右上角导出按钮）→ 客户区自适应 → 渲染 → 面板落笔 → sRGB 上屏；
        // 返回 true 表示该关窗（窗口 × / Esc / GEOM23_FRAMES 到数）。
        if self.studio.tick(frame) {
            frame.request_close();
        }
        Ok(())
    }
}
