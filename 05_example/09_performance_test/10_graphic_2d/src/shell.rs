// 代码风格鸿蒙化
// USD 未涉及：本文件是案例的壳（持一台 Studio），不碰场景几何 / 像素 / 窗口。
//! 是什么：案例的**壳**——`App` 的一句实现：持一台 [`Studio`]（引擎 `geom23_studio` 的运行时宿主：
//!   Windows 真窗口 + 帧循环 + 动画回放 + 合成上屏 + 输入），一帧一句 `studio.tick(frame)`；
//!   画面声明在 `canvas.rs`，启动配置在 `main.rs`。与 V2 `10_graphic_2d/src/shell.rs` 三页分工同形。
//! 参数和返回：`StarCase::new(studio)` 收 `main` 的 `.boot(shell::StarCase::new)` 在开窗后交给它的宿主；
//!   `impl App` 的 `frame` 由引擎帧循环每帧调一次。
//! 一般用法：只由 `main.rs` 在 `Studio::boot` 里传入。

use geom23_studio::{App, Frame, Studio, StudioError};

/// 本案的壳：没有画面状态，画面全在 `canvas.rs`；宿主 `Studio` 由 `main` 的 `.boot` 注进来。
pub(crate) struct StarCase {
    /// 二维视口层与 UI 覆盖层（含已声明的性能面板配置）的运行时宿主。
    studio: Studio,
}

impl StarCase {
    /// 组装案例壳（与三维 / 其它案例同一个写法：`main` 的 `.boot(shell::StarCase::new)`）。
    pub(crate) fn new(studio: Studio) -> Self {
        Self { studio }
    }
}

impl App for StarCase {
    fn frame(&mut self, frame: &mut Frame) -> Result<(), StudioError> {
        // 一帧一句话：消息泵 → 输入（Esc / 滚轮缩放 / 左键拖动平移）→ 客户区自适应 → 墙钟回放
        // → 合成（隔离组缓存）→ sRGB 上屏；返回 true 表示该关窗（窗口 × / Esc / GEOM23_FRAMES 到数）。
        if self.studio.tick(frame) {
            frame.request_close();
        }
        Ok(())
    }
}
