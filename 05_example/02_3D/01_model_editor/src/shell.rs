// 代码风格鸿蒙化
// USD 未涉及：本文件是案例的壳（持一台 Studio），不碰场景几何 / 像素 / 窗口 / USD。
//! 是什么：案例的**壳**——`App` 的一句实现：持一台 [`Studio`]（引擎运行时宿主：Windows 真窗口 + 帧循环 +
//!   三维视口 + 模型编辑器（左侧 240 pt 按钮面板 / 物体模式 / 编辑模式）+ 上屏），一帧一句 `studio.tick(frame)`；
//!   舞台声明在 `stage.rs`，启动配置在 `main.rs`。
//! 参数和返回：`ModelEditorCase::new(studio)` 收 `main` 的 `.boot(shell::ModelEditorCase::new)` 在开窗后交给它的宿主；
//!   `impl App` 的 `frame` 由引擎帧循环每帧调一次。
//! 一般用法：只由 `main.rs` 在 `Studio::boot` 里传入。

use geom23_studio::{App, Frame, Studio, StudioError};

/// 本案的壳：没有画面状态；舞台在 `stage.rs`，编辑交互与面板全在引擎；宿主 `Studio` 由 `main` 的 `.boot` 注进来。
pub(crate) struct ModelEditorCase {
    /// 三维视口与模型编辑器的运行时宿主。
    studio: Studio,
}

impl ModelEditorCase {
    /// 组装案例壳（与 01_animation / 06_shader / 10_graphic_2d 同一个写法）。
    pub(crate) fn new(studio: Studio) -> Self {
        Self { studio }
    }
}

impl App for ModelEditorCase {
    fn frame(&mut self, frame: &mut Frame) -> Result<(), StudioError> {
        // 一帧一句话：消息泵 → 输入（面板点击 / 视口点选 / 拖把手 / 相机导航）→ 客户区自适应 →
        // 光栅化渲染 → 叠加层与面板落笔 → sRGB 上屏；返回 true 表示该关窗。
        if self.studio.tick(frame) {
            frame.request_close();
        }
        Ok(())
    }
}