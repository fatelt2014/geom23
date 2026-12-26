// 代码风格鸿蒙化
// USD 未涉及：本文件是案例的壳（持一台 Studio），不碰场景几何 / 像素 / 窗口 / USD。
//! 是什么：案例的**壳**——`App` 的一句实现：持一台 [`Studio`]（引擎 `geom23_studio` 的运行时宿主：
//!   Windows 真窗口 + 帧循环 + 三维路径追踪视口 + 旋转动画回放 + 轨道相机交互 + 性能面板 + 上屏），
//!   一帧一句 `studio.tick(frame)`；舞台声明在 `stage.rs`，启动配置在 `main.rs`。
//! 参数和返回：`CubeCase::new(studio)` 收 `main` 的 `.boot(shell::CubeCase::new)` 在开窗后交给它的宿主；
//!   `impl App` 的 `frame` 由引擎帧循环每帧调一次。
//! 一般用法：只由 `main.rs` 在 `Studio::boot` 里传入。
//! 与 V2 的差别：V2 壳自己持 `nav: Active`、每帧先 `navEvents` 再 `nav.drive`；V3 把相机交互 /
//!   动画时间推进 / 重渲节奏 / 面板落笔全收进引擎 `Runtime3d`，壳只留一句 `tick`。

use geom23_studio::{App, Frame, Studio, StudioError};

/// 本案的壳：没有画面状态，舞台全在 `stage.rs`，相机交互与动画回放全在引擎；宿主 `Studio` 由 `main` 的 `.boot` 注进来。
pub(crate) struct CubeCase {
    /// 三维视口与 UI 覆盖层（含已声明的性能面板配置）的运行时宿主。
    studio: Studio,
}

impl CubeCase {
    /// 组装案例壳（与 06_shader / 10_graphic_2d 同一个写法：`main` 的 `.boot(shell::CubeCase::new)`）。
    pub(crate) fn new(studio: Studio) -> Self {
        Self { studio }
    }
}

impl App for CubeCase {
    fn frame(&mut self, frame: &mut Frame) -> Result<(), StudioError> {
        // 一帧一句话：消息泵 → 输入（Esc / R 复位 / 滚轮推拉或滚面板 / 左键拖动旋转）→ 客户区自适应
        // → 动画帧推进（绕 Y 轴旋转）→ 路径追踪渲染 → 面板落笔 → sRGB 上屏；
        // 返回 true 表示该关窗（窗口 × / Esc / GEOM23_FRAMES 到数）。
        if self.studio.tick(frame) {
            frame.request_close();
        }
        Ok(())
    }
}
