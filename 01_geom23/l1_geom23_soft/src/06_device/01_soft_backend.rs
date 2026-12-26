//! CPU 后端：`RenderBackend` 的兜底实现（契约 `render::RenderBackend`，`软光栅.md` §8）。
//!
//! CPU 基线是**同步**执行器：一次 `submit` 在调用线程里就把活干完，因此
//! [`RenderBackend::poll_fence`] 恒为 `Ready`（没有「上一帧还没完成」这回事，
//! 也就不会走到 `Pending` 丢帧那条路）。
//!
//! 本模块只留下「谁提交了什么」的记账面：真正画图的两个入口是
//! [`crate::triangle`] 的光栅化与 [`crate::path`] 的路径追踪，由上层（产品线 / kernel）
//! 按 `RenderSubmission.renderer` 挑一个调用。**本库不依赖 `geom23_render`**
//! （能力层彼此零依赖），所以载荷分派表不在这里。

use geom23_contracts::render::{FencePoll, RenderBackend, RenderSubmission, RendererKind};

/// 一次提交的记账。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubmissionRecord {
    /// 层序。
    pub z_order: i32,
    /// 本条提交声明的渲染器。
    pub renderer: RendererKind,
    /// 载荷 tag。
    pub tag: &'static str,
}

/// CPU 后端。
#[derive(Clone, Debug, Default)]
pub struct SoftBackend {
    submissions: u64,
    last: Option<SubmissionRecord>,
    skipped_frames: u32,
}

impl SoftBackend {
    /// 新建。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 累计提交次数。
    #[must_use]
    pub const fn submissions(&self) -> u64 {
        self.submissions
    }

    /// 最近一次提交的记账。
    #[must_use]
    pub const fn last(&self) -> Option<SubmissionRecord> {
        self.last
    }

    /// 本后端从未丢帧（同步执行）。
    #[must_use]
    pub const fn skipped_frames(&self) -> u32 {
        self.skipped_frames
    }
}

impl RenderBackend for SoftBackend {
    fn submit(&mut self, submission: &RenderSubmission<'_>) {
        self.submissions += 1;
        self.last = Some(SubmissionRecord {
            z_order: submission.z_order,
            renderer: submission.renderer,
            tag: submission.payload.tag(),
        });
    }

    fn poll_fence(&mut self) -> FencePoll {
        FencePoll::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Rect2D;
    use geom23_contracts::render::{RenderPayload, RenderSubmission};
    use geom23_contracts::surface::{Generation, NativeSurface};

    struct BatchPayload;

    impl RenderPayload for BatchPayload {
        fn tag(&self) -> &'static str {
            "2d.batch"
        }
    }

    fn submission(
        payload: &dyn RenderPayload,
        renderer: RendererKind,
        z: i32,
    ) -> RenderSubmission<'_> {
        RenderSubmission {
            payload,
            viewport: Rect2D {
                x: 0.0,
                y: 0.0,
                width: 4.0,
                height: 4.0,
            },
            generation: Generation::FIRST,
            surface: NativeSurface::from_ptr(core::ptr::null_mut()),
            z_order: z,
            renderer,
        }
    }

    #[test]
    fn cpu_fence_is_always_ready() {
        let mut backend = SoftBackend::new();
        assert_eq!(backend.poll_fence(), FencePoll::Ready);
        assert_eq!(backend.skipped_frames(), 0);
    }

    #[test]
    fn submissions_are_recorded_in_order() {
        let mut backend = SoftBackend::new();
        let payload = BatchPayload;
        backend.submit(&submission(&payload, RendererKind::Raster, 3));
        backend.submit(&submission(&payload, RendererKind::PathTrace, 7));
        assert_eq!(backend.submissions(), 2);
        assert_eq!(
            backend.last(),
            Some(SubmissionRecord {
                z_order: 7,
                renderer: RendererKind::PathTrace,
                tag: "2d.batch",
            })
        );
        assert_eq!(SoftBackend::default().last(), None);
    }
}
