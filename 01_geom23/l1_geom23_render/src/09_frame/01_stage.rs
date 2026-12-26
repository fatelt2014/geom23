//! 帧阶段登记（协作看板 `## geom23_kernel · 阶段登记` 裁定项，本库落地 2026-12-25）。
//!
//! 裁定要求 `ui` / `scene2d` / `scene3d` / `render` 各自按契约 `StageKind` 向
//! `Scheduler::register` 登记 work，登记齐后八段每阶段耗时才可对预算验收。
//!
//! 本库依赖口径是「只依赖 `geom23_contracts`」，**不能**依赖 `l3_geom23_kernel`
//! （`Scheduler` / `Stage` / `FrameContext` 都是内核类型），所以这里不复制调度器，
//! 只交两样东西，适配留在宿主侧：
//!
//! - [`STAGE_WORKS`]：本库要登记的清单（阶段 + 全局唯一名字 + 同阶段依赖），
//!   宿主按它逐条 `register`；
//! - [`submit_frame`] / [`present_frame`]：登记进去的那两件工作该调的入口，
//!   签名只用契约类型（`RenderBackend` / `Presenter` / `SurfaceLease` / `PixelBufferHandle`）。
//!
//! 口径：
//!
//! - 提交归 `StageKind::Render`（[`SUBMIT_WORK`]）、上屏归 `StageKind::Present`
//!   （[`PRESENT_WORK`]）；两件工作**跨阶段**，故 `deps` 都为空——内核的
//!   `Scheduler::register` 只接受同阶段依赖，跨阶段顺序由 `StagePlan` 决定。
//! - 提交前先看**帧票**（契约 `SurfaceTicket`：代次 + 尺寸）：票与当前租约不符、
//!   或任一提交自带代次与票不一致，整帧丢（[`DropReason::StaleTicket`]），不碰后端、
//!   不半投；票合格再轮询 fence，`Pending` 同样整帧丢（[`DropReason::FencePending`]，
//!   契约「fence 未就绪丢帧不阻塞」），丢帧都不算错误。
//! - 上屏前再比一次票：不符直接返 `StaleGeneration` / `Layout`，**不进** `Presenter`；
//!   合格才转交，代次 / 尺寸 / 次优三态判定仍在 `Presenter` 实现里，本层不另存状态。

use geom23_contracts::error::Result;
use geom23_contracts::frame::StageKind;
use geom23_contracts::pixel::PixelBufferHandle;
use geom23_contracts::present::{PresentOutcome, Presenter};
use geom23_contracts::render::{FencePoll, RenderBackend, RenderSubmission};
use geom23_contracts::surface::{SurfaceLease, SurfaceTicket};

use crate::error::RenderError;

/// 提交阶段的工作名（登记在 `StageKind::Render`）。
pub const SUBMIT_WORK: &str = "geom23_render.submit";

/// 上屏阶段的工作名（登记在 `StageKind::Present`）。
pub const PRESENT_WORK: &str = "geom23_render.present";

/// 一件待登记的工作：阶段、全局唯一名字、同阶段依赖。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageWorkSpec {
    /// 所属阶段（契约 `StageKind`）。
    pub kind: StageKind,
    /// 工作名，宿主调度表的主键，全库唯一。
    pub name: &'static str,
    /// 同阶段依赖的工作名；跨阶段顺序不写在这里（归宿主 `StagePlan`）。
    pub deps: &'static [&'static str],
}

/// 本库要登记的全部工作，数组顺序即登记顺序。
pub const STAGE_WORKS: [StageWorkSpec; 2] = [
    StageWorkSpec {
        kind: StageKind::Render,
        name: SUBMIT_WORK,
        deps: &[],
    },
    StageWorkSpec {
        kind: StageKind::Present,
        name: PRESENT_WORK,
        deps: &[],
    },
];

/// 一次提交阶段的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubmitReport {
    /// 本帧真正交给后端的提交条数。
    pub submitted: usize,
    /// 本次轮询到的 fence 状态；整帧因票过期直接被拦时是 `None`（没有碰后端）。
    pub fence: Option<FencePoll>,
    /// 本帧为什么没投；`None` 表示正常投出。
    pub dropped: Option<DropReason>,
}

impl SubmitReport {
    /// 本帧是否被整帧丢掉（票过期或 fence 未就绪）。
    #[must_use]
    pub const fn is_dropped(&self) -> bool {
        self.dropped.is_some()
    }
}

/// 整帧丢弃的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropReason {
    /// 帧票与当前租约不符（代次变了或 Surface 尺寸变了）。
    StaleTicket {
        /// 调度时抓的票。
        ticket: SurfaceTicket,
        /// 提交时租约的票。
        current: SurfaceTicket,
    },
    /// 上一帧的 fence 还没就绪。
    FencePending,
}

/// 提交阶段入口：先验帧票，再轮询 fence，都合格才按序逐条提交。
///
/// 参数：
/// - `backend`：本帧使用的渲染后端（由宿主持有，含交换链与 fence 状态）；
/// - `lease`：本帧的 Surface 租约（票的比对基准）；
/// - `ticket`：调度时抓的票（只有代次与尺寸，可跨线程）；
/// - `submissions`：本帧的提交清单，顺序即提交顺序（层序由各条自带 `z_order` 表达）。
///
/// 返回：投递条数、轮询到的 fence、丢帧原因。
#[must_use]
pub fn submit_frame(
    backend: &mut dyn RenderBackend,
    lease: &SurfaceLease,
    ticket: SurfaceTicket,
    submissions: &[RenderSubmission<'_>],
) -> SubmitReport {
    let current = SurfaceTicket::of(lease);
    // 票过期：Surface 已重建（代次变）或尺寸已变，这一帧算出来的画面投不出去了；
    // 任一提交自带代次与票不一致同样按整帧丢处理（不半投）。
    let stale = !ticket.matches(&current)
        || submissions
            .iter()
            .any(|submission| submission.generation.get().get() != ticket.generation.get().get());
    if stale {
        return SubmitReport {
            submitted: 0,
            fence: None,
            dropped: Some(DropReason::StaleTicket { ticket, current }),
        };
    }

    let fence = backend.poll_fence();
    if fence == FencePoll::Pending {
        return SubmitReport {
            submitted: 0,
            fence: Some(fence),
            dropped: Some(DropReason::FencePending),
        };
    }
    for submission in submissions {
        backend.submit(submission);
    }
    SubmitReport {
        submitted: submissions.len(),
        fence: Some(fence),
        dropped: None,
    }
}

/// 契约 `FrameCtx` 口径的提交入口：帧票直接读 `ctx.ticket`（看板 `## geom23_contracts`「删
/// `FrameCtx.lease`」裁定的落地面——`FrameCtx` 上唯一的租约快照口径就是 `ticket`）。
///
/// 口径：
/// - `ctx.ticket` 为空（本帧没登记 Surface）→ 整帧丢（`StaleTicket`，票记现价），不碰后端；
/// - 有票 → 与 [`submit_frame`] 完全同一套 `SurfaceTicket::matches` 自检（代次 / 尺寸不符、
///   提交自带代次与票不一致都整帧丢）。
#[must_use]
pub fn submit_frame_for_ctx(
    backend: &mut dyn RenderBackend,
    lease: &SurfaceLease,
    ctx: &geom23_contracts::frame::FrameCtx,
    submissions: &[RenderSubmission<'_>],
) -> SubmitReport {
    match ctx.ticket {
        Some(ticket) => submit_frame(backend, lease, ticket, submissions),
        None => {
            let current = SurfaceTicket::of(lease);
            SubmitReport {
                submitted: 0,
                fence: None,
                dropped: Some(DropReason::StaleTicket {
                    ticket: current,
                    current,
                }),
            }
        }
    }
}

/// 上屏阶段入口：验票通过后把本帧像素交给 `Presenter`。
///
/// 票与租约不符时**不进** `Presenter`：代次变了返 `StaleGeneration`，只有尺寸变了返
/// `Layout`（`context` 固定 `"surface ticket extent"`，两个数字是像素总数）。
/// 票合格后 `Presenter` 自己回 `Skipped` / `Suboptimal` 的情况本层一律不改写。
pub fn present_frame(
    presenter: &mut dyn Presenter,
    lease: &SurfaceLease,
    ticket: SurfaceTicket,
    image: PixelBufferHandle,
) -> Result<PresentOutcome> {
    let current = SurfaceTicket::of(lease);
    if ticket.generation.get().get() != current.generation.get().get() {
        return Err(RenderError::StaleGeneration {
            seen: ticket.generation.get().get(),
            current: current.generation.get().get(),
        }
        .into());
    }
    if ticket.extent.width != current.extent.width || ticket.extent.height != current.extent.height
    {
        let pixels = |extent: geom23_contracts::base::Extent2D| {
            usize::try_from(u64::from(extent.width) * u64::from(extent.height))
                .unwrap_or(usize::MAX)
        };
        return Err(RenderError::Layout {
            context: "surface ticket extent",
            expected: pixels(ticket.extent),
            got: pixels(current.extent),
        }
        .into());
    }
    presenter.present(lease, image)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashSet;

    use geom23_contracts::base::{Extent2D, Rect2D};
    use geom23_contracts::present::PresentMode;
    use geom23_contracts::render::{RenderPayload, RendererKind};
    use geom23_contracts::surface::{Generation, NativeSurface, SurfaceCaps};

    use crate::error::RenderError;

    struct Tag(&'static str);

    impl RenderPayload for Tag {
        fn tag(&self) -> &'static str {
            self.0
        }
    }

    /// 记账后端：只记提交顺序、fence 档位与轮询次数。
    #[derive(Default)]
    struct RecordingBackend {
        tag: &'static str,
        fence: Option<FencePoll>,
        polls: usize,
        seen: Vec<(i32, &'static str)>,
    }

    impl RecordingBackend {
        fn ready() -> Self {
            Self {
                fence: Some(FencePoll::Ready),
                ..Self::default()
            }
        }

        fn pending() -> Self {
            Self {
                fence: Some(FencePoll::Pending),
                ..Self::default()
            }
        }
    }

    impl RenderBackend for RecordingBackend {
        fn submit(&mut self, submission: &RenderSubmission<'_>) {
            let tag = submission.payload.tag();
            self.seen.push((submission.z_order, tag));
            self.tag = tag;
        }

        fn poll_fence(&mut self) -> FencePoll {
            self.polls += 1;
            self.fence.unwrap_or(FencePoll::Ready)
        }
    }

    /// 记账上屏器：只记被要求上屏的像素句柄与代次。
    struct RecordingPresenter {
        outcome: PresentOutcome,
        mode: PresentMode,
        seen: Vec<(u64, u64)>,
    }

    impl RecordingPresenter {
        fn new(outcome: PresentOutcome) -> Self {
            Self {
                outcome,
                mode: PresentMode::Fifo,
                seen: Vec::new(),
            }
        }
    }

    impl Presenter for RecordingPresenter {
        fn present(
            &mut self,
            lease: &SurfaceLease,
            image: PixelBufferHandle,
        ) -> Result<PresentOutcome> {
            self.seen.push((lease.generation.get().get(), image.0));
            Ok(self.outcome)
        }

        fn reconfigure(
            &mut self,
            _caps: &SurfaceCaps,
            _extent: Extent2D,
            mode: PresentMode,
        ) -> Result<()> {
            self.mode = mode;
            Ok(())
        }

        fn mode(&self) -> PresentMode {
            self.mode
        }

        fn images_in_flight(&self) -> u32 {
            2
        }
    }

    fn lease(width: u32, height: u32) -> SurfaceLease {
        lease_at(Generation::FIRST, width, height)
    }

    fn lease_at(generation: Generation, width: u32, height: u32) -> SurfaceLease {
        let mut anchor = 0u8;
        SurfaceLease {
            generation,
            native: NativeSurface::from_ptr((&mut anchor as *mut u8).cast::<core::ffi::c_void>()),
            caps: SurfaceCaps {
                gles_version: 30,
                ..SurfaceCaps::default()
            },
            extent: Extent2D { width, height },
            dpi: 1.0,
        }
    }

    fn ticket_of(width: u32, height: u32) -> SurfaceTicket {
        SurfaceTicket::of(&lease(width, height))
    }

    /// 契约 `FrameCtx` 字面量（`ticket` 是它唯一的租约快照字段）。
    fn frame_ctx(ticket: Option<SurfaceTicket>) -> geom23_contracts::frame::FrameCtx {
        geom23_contracts::frame::FrameCtx {
            frame_index: 1,
            time: 0.0,
            delta_time: 1.0 / 60.0,
            dirty: geom23_contracts::frame::DirtySet::empty(),
            ticket,
        }
    }

    #[test]
    fn submit_reads_the_ticket_from_the_contract_frame_ctx() {
        let mut backend = RecordingBackend::ready();
        let live = lease(16, 16);
        let a = Tag("2d.batch");
        let submissions = vec![submission(&a, 0)];

        // 无票（本帧没登记 Surface）→ 整帧丢，不碰后端。
        let report = submit_frame_for_ctx(&mut backend, &live, &frame_ctx(None), &submissions);
        assert_eq!(report.submitted, 0);
        assert_eq!(backend.polls, 0, "无票时不轮询 fence、不提交");
        assert!(matches!(
            report.dropped,
            Some(DropReason::StaleTicket { .. })
        ));

        // 票与现价同代同尺寸 → 正常投出。
        let report = submit_frame_for_ctx(
            &mut backend,
            &live,
            &frame_ctx(Some(SurfaceTicket::of(&live))),
            &submissions,
        );
        assert_eq!(report.submitted, 1);
        assert!(report.dropped.is_none());

        // 票是上一代（Surface 已重建）→ 整帧丢（SurfaceTicket::matches 自检）。
        let mut backend = RecordingBackend::ready();
        let stale = SurfaceTicket::of(&lease_at(second_generation(), 16, 16));
        let report =
            submit_frame_for_ctx(&mut backend, &live, &frame_ctx(Some(stale)), &submissions);
        assert_eq!(report.submitted, 0);
        assert!(matches!(
            report.dropped,
            Some(DropReason::StaleTicket { .. })
        ));
    }

    fn second_generation() -> Generation {
        Generation::new(core::num::NonZeroU64::new(2).expect("2 非零"))
    }

    fn submission<'a>(payload: &'a Tag, z_order: i32) -> RenderSubmission<'a> {
        submission_at(payload, z_order, Generation::FIRST)
    }

    fn submission_at<'a>(
        payload: &'a Tag,
        z_order: i32,
        generation: Generation,
    ) -> RenderSubmission<'a> {
        RenderSubmission {
            payload,
            viewport: Rect2D {
                x: 0.0,
                y: 0.0,
                width: 16.0,
                height: 16.0,
            },
            generation,
            surface: NativeSurface::from_ptr(core::ptr::null_mut()),
            z_order,
            renderer: RendererKind::Raster,
        }
    }

    /// 照内核 `Scheduler::register` 的语义（名字唯一、依赖必须同阶段）做的最小登记表。
    #[derive(Default)]
    struct MockScheduler {
        items: Vec<(StageKind, &'static str)>,
    }

    impl MockScheduler {
        fn register(&mut self, spec: &StageWorkSpec) -> core::result::Result<(), &'static str> {
            if self.items.iter().any(|(_, name)| *name == spec.name) {
                return Err("重名");
            }
            for dep in spec.deps {
                let known = self
                    .items
                    .iter()
                    .any(|(kind, name)| *kind == spec.kind && name == dep);
                if !known {
                    return Err("依赖未知");
                }
            }
            self.items.push((spec.kind, spec.name));
            Ok(())
        }
    }

    #[test]
    fn stage_works_are_unique_and_keyed_by_contract_stage() {
        let mut names = HashSet::new();
        for spec in &STAGE_WORKS {
            assert!(names.insert(spec.name), "工作名必须全局唯一：{}", spec.name);
        }
        assert_eq!(STAGE_WORKS.len(), 2, "本库只有提交与上屏两件工作");
        assert_eq!(STAGE_WORKS[0].kind, StageKind::Render);
        assert_eq!(STAGE_WORKS[0].name, SUBMIT_WORK);
        assert_eq!(STAGE_WORKS[1].kind, StageKind::Present);
        assert_eq!(STAGE_WORKS[1].name, PRESENT_WORK);
        // 跨阶段顺序由宿主 `StagePlan` 决定，deps 不能写成跨阶段依赖。
        assert!(STAGE_WORKS.iter().all(|spec| spec.deps.is_empty()));
    }

    #[test]
    fn stage_works_can_be_registered_into_a_kernel_shaped_scheduler() {
        let mut scheduler = MockScheduler::default();
        for spec in &STAGE_WORKS {
            scheduler.register(spec).expect("两件工作都该登记成功");
        }
        assert_eq!(
            scheduler.items,
            vec![
                (StageKind::Render, SUBMIT_WORK),
                (StageKind::Present, PRESENT_WORK)
            ],
            "登记顺序与阶段必须与清单一致"
        );
    }

    #[test]
    fn registering_the_same_work_twice_is_rejected() {
        let mut scheduler = MockScheduler::default();
        scheduler.register(&STAGE_WORKS[0]).unwrap();
        assert_eq!(scheduler.register(&STAGE_WORKS[0]), Err("重名"));
    }

    #[test]
    fn pending_fence_drops_the_whole_frame() {
        let mut backend = RecordingBackend::pending();
        let payload = Tag("soft");
        let submissions = [submission(&payload, 0), submission(&payload, 1)];
        let lease = lease(16, 16);
        let report = submit_frame(&mut backend, &lease, ticket_of(16, 16), &submissions);
        assert_eq!(
            report.dropped,
            Some(DropReason::FencePending),
            "fence Pending 必须整帧丢"
        );
        assert!(report.is_dropped());
        assert_eq!(report.submitted, 0);
        assert_eq!(report.fence, Some(FencePoll::Pending));
        assert_eq!(backend.polls, 1, "票合格才会去轮询 fence");
        assert!(backend.seen.is_empty(), "丢帧时不许半投");
    }

    #[test]
    fn ready_fence_submits_everything_in_order() {
        let mut backend = RecordingBackend::ready();
        let payload = Tag("soft");
        let submissions = [
            submission(&payload, 0),
            submission(&payload, 2),
            submission(&payload, 5),
        ];
        let lease = lease(16, 16);
        let report = submit_frame(&mut backend, &lease, ticket_of(16, 16), &submissions);
        assert!(!report.is_dropped());
        assert_eq!(report.submitted, 3);
        assert_eq!(report.fence, Some(FencePoll::Ready));
        assert_eq!(
            backend.seen,
            vec![(0, "soft"), (2, "soft"), (5, "soft")],
            "提交顺序必须是清单顺序"
        );
    }

    #[test]
    fn empty_frame_submits_nothing_but_still_polls() {
        let mut backend = RecordingBackend::ready();
        let lease = lease(8, 8);
        let report = submit_frame(&mut backend, &lease, ticket_of(8, 8), &[]);
        assert_eq!(report.submitted, 0);
        assert!(!report.is_dropped(), "没东西可投不等于丢帧");
        assert_eq!(report.fence, Some(FencePoll::Ready));
        assert_eq!(backend.polls, 1);
    }

    #[test]
    fn stale_ticket_drops_the_frame_without_touching_the_backend() {
        // Surface 被重建（代次变了）：这一帧的画面对不上新 Surface，整帧丢，
        // 且不去轮询 fence / 提交任何东西（后端的 Surface 可能已经失效）。
        let mut backend = RecordingBackend::ready();
        let payload = Tag("soft");
        let submissions = [submission(&payload, 0)];
        let lease = lease_at(second_generation(), 16, 16);
        let report = submit_frame(&mut backend, &lease, ticket_of(16, 16), &submissions);
        assert!(
            matches!(report.dropped, Some(DropReason::StaleTicket { .. })),
            "代次不符必须整帧丢：{:?}",
            report.dropped
        );
        assert_eq!(report.submitted, 0);
        assert_eq!(report.fence, None, "票过期时不许碰后端");
        assert_eq!(backend.polls, 0, "票过期时不许轮询 fence");
        assert!(backend.seen.is_empty());
    }

    #[test]
    fn resized_surface_with_the_same_generation_is_also_a_stale_ticket() {
        // 尺寸变了但代次没变（resize 不重建 Surface 的实现）：票同样作废。
        let mut backend = RecordingBackend::ready();
        let payload = Tag("soft");
        let submissions = [submission(&payload, 0)];
        let lease = lease(32, 16);
        let report = submit_frame(&mut backend, &lease, ticket_of(16, 16), &submissions);
        assert!(matches!(
            report.dropped,
            Some(DropReason::StaleTicket { .. })
        ));
        assert_eq!(report.submitted, 0);
        assert_eq!(backend.polls, 0);
    }

    #[test]
    fn a_submission_carrying_another_generation_is_dropped_as_stale() {
        // 门票与租约一致，但清单里有条提交自带旧代次：不许半投，整帧丢。
        let mut backend = RecordingBackend::ready();
        let payload = Tag("soft");
        let submissions = [
            submission(&payload, 0),
            submission_at(&payload, 1, second_generation()),
        ];
        let lease = lease(16, 16);
        let report = submit_frame(&mut backend, &lease, ticket_of(16, 16), &submissions);
        assert!(matches!(
            report.dropped,
            Some(DropReason::StaleTicket { .. })
        ));
        assert_eq!(report.submitted, 0);
        assert!(backend.seen.is_empty(), "一条过期也不许先投前一条");
    }

    #[test]
    fn present_forwards_the_presenter_outcome_untouched() {
        let lease = lease(8, 8);
        for outcome in [
            PresentOutcome::Presented,
            PresentOutcome::Suboptimal,
            PresentOutcome::Skipped,
        ] {
            let mut presenter = RecordingPresenter::new(outcome);
            let got = present_frame(
                &mut presenter,
                &lease,
                ticket_of(8, 8),
                PixelBufferHandle(7),
            )
            .unwrap();
            assert_eq!(got, outcome, "本层不得改写上屏结果");
            assert_eq!(
                presenter.seen,
                vec![(Generation::FIRST.get().get(), 7)],
                "代次与像素句柄必须原样转交"
            );
        }
    }

    #[test]
    fn present_rejects_a_stale_ticket_before_reaching_the_presenter() {
        let mut presenter = RecordingPresenter::new(PresentOutcome::Presented);
        let lease = lease_at(second_generation(), 8, 8);
        let error = present_frame(
            &mut presenter,
            &lease,
            ticket_of(8, 8),
            PixelBufferHandle(1),
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                geom23_contracts::error::ContractError::StaleGeneration
            ),
            "代次不符必须在上屏前拦下：{error:?}"
        );
        assert!(presenter.seen.is_empty(), "被拦下的帧不许进 Presenter");
    }

    #[test]
    fn present_rejects_a_resized_ticket_as_a_layout_mismatch() {
        let mut presenter = RecordingPresenter::new(PresentOutcome::Presented);
        let lease = lease(8, 16);
        let error = present_frame(
            &mut presenter,
            &lease,
            ticket_of(8, 8),
            PixelBufferHandle(1),
        )
        .unwrap_err();
        assert!(
            matches!(error, geom23_contracts::error::ContractError::Backend(_)),
            "尺寸不符折成契约 Backend 档（只能靠消息定位）：{error:?}"
        );
        assert!(presenter.seen.is_empty(), "被拦下的帧不许进 Presenter");
    }

    #[test]
    fn present_errors_pass_through_as_contract_errors() {
        struct Stale;
        impl Presenter for Stale {
            fn present(
                &mut self,
                lease: &SurfaceLease,
                _image: PixelBufferHandle,
            ) -> Result<PresentOutcome> {
                Err(RenderError::StaleGeneration {
                    seen: lease.generation.get().get(),
                    current: 99,
                }
                .into())
            }

            fn reconfigure(
                &mut self,
                _caps: &SurfaceCaps,
                _extent: Extent2D,
                _mode: PresentMode,
            ) -> Result<()> {
                Ok(())
            }

            fn mode(&self) -> PresentMode {
                PresentMode::Fifo
            }

            fn images_in_flight(&self) -> u32 {
                1
            }
        }

        let lease = lease(4, 4);
        let error =
            present_frame(&mut Stale, &lease, ticket_of(4, 4), PixelBufferHandle(1)).unwrap_err();
        assert!(
            matches!(
                error,
                geom23_contracts::error::ContractError::StaleGeneration
            ),
            "StaleGeneration 必须原样上抛：{error:?}"
        );
    }

    #[test]
    fn a_full_frame_runs_submit_then_present() {
        // 冒烟：按登记顺序跑一遍两件工作——先提交（Ready），再上屏（Presented）。
        let mut backend = RecordingBackend::ready();
        let payload = Tag("present_smoke");
        let submissions = [submission(&payload, 0)];
        let lease = lease(16, 16);
        let ticket = SurfaceTicket::of(&lease);
        let submit = submit_frame(&mut backend, &lease, ticket, &submissions);
        assert_eq!(submit.submitted, 1);

        let mut presenter = RecordingPresenter::new(PresentOutcome::Presented);
        let outcome = present_frame(&mut presenter, &lease, ticket, PixelBufferHandle(3)).unwrap();
        assert_eq!(outcome, PresentOutcome::Presented);
        assert_eq!(presenter.seen.len(), 1, "一帧只上一次屏");
    }
}
