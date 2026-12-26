// 代码风格鸿蒙化
// USD 未涉及：本文件是案例壳契约（一帧一句），不碰场景几何 / 像素 / 窗口。
//! 案例壳契约：`main.rs` 的 `.boot(壳构造器)` 收一台 [`Studio`](crate::Studio)，
//! 引擎的消息泵与帧循环每帧调一次 [`App::frame`]；壳里只有一句 `studio.tick(frame)`。

use crate::error::StudioError;

/// 案例的壳（V2 `geom23_runtime::app::App` 同形）：持一台 `Studio`，一帧一句 `studio.tick(frame)`。
pub trait App {
    /// 一帧：`frame` 带本帧的帧序号 / 墙钟秒 / 舞台帧号 / 客户区像素尺寸；要退出就 `frame.request_close()`。
    ///
    /// # Errors
    ///
    /// 壳内自定义逻辑失败时返回 [`StudioError`]；引擎的 `boot` 立刻停帧循环并把错误交回 `main`。
    fn frame(&mut self, frame: &mut Frame) -> Result<(), StudioError>;
}

/// 一帧的上下文（由引擎每帧填写，只读；唯一的写操作是 `request_close`）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// 自启动起的帧序号（从 1 起）。
    index: u64,
    /// 墙钟秒（自开窗起，单调时钟）。
    seconds: f64,
    /// 舞台当前帧号（`seconds × fps` 对时间范围取模）。
    stage_frame: f64,
    /// 客户区像素尺寸（宽）。
    content_width: u32,
    /// 客户区像素尺寸（高）。
    content_height: u32,
    /// 是否请求关闭（壳或引擎置位）。
    close: bool,
}

impl Frame {
    /// 本帧的帧序号（从 1 起）。
    #[must_use]
    pub fn index(&self) -> u64 {
        self.index
    }

    /// 本帧的墙钟秒（自开窗起）。
    #[must_use]
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    /// 本帧的舞台帧号（回放按时间范围循环后的帧号）。
    #[must_use]
    pub fn stage_frame(&self) -> f64 {
        self.stage_frame
    }

    /// 本帧客户区像素尺寸 `(宽, 高)`。
    #[must_use]
    pub fn content_size(&self) -> (u32, u32) {
        (self.content_width, self.content_height)
    }

    /// 请求关闭窗口（等价点右上角 ×；帧循环在本帧结束后退出）。
    pub fn request_close(&mut self) {
        self.close = true;
    }

    /// 是否已请求关闭。
    #[must_use]
    pub fn close_requested(&self) -> bool {
        self.close
    }

    /// 引擎在每帧调用 `App::frame` 之前清空关闭请求。
    pub(crate) fn begin(&mut self) {
        self.close = false;
    }

    /// 引擎在 `tick` 末尾填写本帧快照。
    pub(crate) fn record(
        &mut self,
        index: u64,
        seconds: f64,
        stage_frame: f64,
        content_width: u32,
        content_height: u32,
    ) {
        self.index = index;
        self.seconds = seconds;
        self.stage_frame = stage_frame;
        self.content_width = content_width;
        self.content_height = content_height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_fills_the_snapshot_and_begin_clears_only_close() {
        let mut frame = Frame::default();
        frame.record(3, 0.125, 3.0, 1280, 720);
        assert_eq!(frame.index(), 3);
        assert!((frame.seconds() - 0.125).abs() < 1e-12);
        assert!((frame.stage_frame() - 3.0).abs() < 1e-12);
        assert_eq!(frame.content_size(), (1280, 720));
        frame.request_close();
        assert!(frame.close_requested());
        frame.begin();
        assert!(!frame.close_requested(), "新一帧清空关闭请求");
        assert_eq!(frame.index(), 3, "快照其余字段保留到下一次 record");
    }
}
