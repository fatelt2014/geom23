//! 总装：一块客户区 = 若干视图 + 一个仲裁器 + 一棵图层树。
//!
//! 这一层只做「把三件东西连起来」，自己不新增语义：
//! 视图从 [`Views`] 来，去向从 [`Arbiter`] 来，顺序从 [`order`] 来。
//! 帧内调用顺序由 kernel 的 `StagePlan` 决定（`Layout` → `Composite` → `Render`），
//! 本层只提供对应的三个入口：`layout` / `poll` / `render`。
//!
//! 接线口径：**内容归图层树，视图只记层号**。契约 `layer` 说「UI 与文档共用一棵合成树」，
//! 所以视口、文档图层、工具覆盖层都挂在同一棵 [`LayerTree`] 上，谁也不在视图里另存一份内容。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::camera::CameraParams;
use geom23_contracts::frame::{DirtySet, FrameCtx};
use geom23_contracts::hit::Hit;
use geom23_contracts::input::{KeyEvent, PointerEvent, PointerKind};
use geom23_contracts::input_capture::OwnerId;
use geom23_contracts::layer::{LayerContent, LayerHost, LayerPoll, RootPolicy};

use crate::arbiter::Arbiter;
use crate::dirty;
use crate::error::{Result, UiSceneError};
use crate::hit::{self, OwnerHit};
use crate::host::LayerTree;
use crate::order::{self, ComposeEntry, ComposeStats};
use crate::priority::Claim;
use crate::rect;
use crate::registry::Views;
use crate::route::{self, KeyRoute, Routed};
use crate::view::{Sample, ViewDesc, ViewId, ViewKind, ViewNode};
use crate::viewport3d::Viewport3D;

/// 界面场景：客户区里的视图、输入与图层。
///
/// 一个窗口一个 `UiScene`；两个窗口就两个，互不共享状态。
pub struct UiScene {
    viewport: Rect2D,
    views: Views,
    arbiter: Arbiter,
    layers: LayerTree,
    policy: RootPolicy,
    problems: Vec<UiSceneError>,
}

impl Default for UiScene {
    fn default() -> Self {
        Self::new(RootPolicy::Shared)
    }
}

impl UiScene {
    /// 空场景：没有视图、没有图层，客户区为零矩形。
    pub fn new(policy: RootPolicy) -> Self {
        Self {
            viewport: Rect2D::default(),
            views: Views::new(),
            arbiter: Arbiter::new(),
            layers: LayerTree::new(),
            policy,
            problems: Vec::new(),
        }
    }

    /// 当前客户区。
    pub fn viewport(&self) -> Rect2D {
        self.viewport
    }

    /// 改客户区并顺手重排（窗口 resize 走这里）。
    pub fn set_viewport(&mut self, viewport: Rect2D) {
        self.viewport = viewport;
        self.layout();
    }

    /// 当前根策略。
    pub fn policy(&self) -> RootPolicy {
        self.policy
    }

    /// 换根策略（不改已有图层树，只影响合成遍数）。
    pub fn set_policy(&mut self, policy: RootPolicy) {
        self.policy = policy;
    }

    /// 视图表。
    pub fn views(&self) -> &Views {
        &self.views
    }

    /// 视图表（可改）。
    pub fn views_mut(&mut self) -> &mut Views {
        &mut self.views
    }

    /// 仲裁器。
    pub fn arbiter(&self) -> &Arbiter {
        &self.arbiter
    }

    /// 仲裁器（可改）。
    pub fn arbiter_mut(&mut self) -> &mut Arbiter {
        &mut self.arbiter
    }

    /// 图层树。
    pub fn layers(&self) -> &LayerTree {
        &self.layers
    }

    /// 图层树（可改）。
    pub fn layers_mut(&mut self) -> &mut LayerTree {
        &mut self.layers
    }

    /// 挂一个视图，指向图层树上已经存在的层；返回视图号。
    ///
    /// 内容不在这里 —— 先用 [`LayerTree::mount`] 挂好，
    /// 再把节点号交给这里。视图只记层号，出图与命中都问那棵树。
    pub fn add(&mut self, desc: ViewDesc, owner: OwnerId, layer: u64) -> ViewId {
        let id = self.views.add(desc, owner, layer);
        self.layout();
        id
    }

    /// 挂一个视图并顺手把内容挂成根图层（一次性用例、案例与测试走这条）。
    ///
    /// 返回 `(视图号, 图层号)`。
    pub fn add_with_content(
        &mut self,
        desc: ViewDesc,
        owner: OwnerId,
        content: Box<dyn LayerContent>,
    ) -> (ViewId, u64) {
        let layer = self
            .layers
            .mount(None, geom23_contracts::layer::LayerNode::Leaf(content));
        let id = self.add(desc, owner, layer);
        (id, layer)
    }

    /// 卸一个视图。
    ///
    /// 该归属方不再有任何视图时，顺带清掉它在仲裁器里的捕获 / 焦点 / 模态层 ——
    /// 不清的话指针会被一个已经不存在的方一直捕获。图层树不动（层可能还有别的东西要看）。
    pub fn remove_view(&mut self, id: ViewId) -> Result<()> {
        let owner = self.views.get(id).map(|node| node.owner);
        self.views.remove(id)?;
        if let Some(owner) = owner {
            if self.views.count_owner(owner) == 0 {
                self.arbiter.release_owner(owner);
            }
        }
        Ok(())
    }

    /// 改一个视图的叠放次序。
    pub fn set_z(&mut self, id: ViewId, z: i32) -> Result<()> {
        self.views.set_z(id, z)
    }

    /// 给三维视图设一份相机快照（投影参数；相机位姿在 `scene3d`）。
    pub fn set_camera(&mut self, id: ViewId, camera: Option<CameraParams>) -> Result<()> {
        match self.views.get_mut(id) {
            Some(node) => {
                node.set_camera(camera);
                Ok(())
            }
            None => Err(UiSceneError::UnknownView(id.raw())),
        }
    }

    /// 重排所有视图（`StageKind::Layout`）。
    pub fn layout(&mut self) {
        self.views.layout(self.viewport);
    }

    /// 汇合本帧刷新诉求（`StageKind::Composite` 之前取）：整棵图层树里最坏的那个。
    pub fn poll(&mut self) -> LayerPoll {
        self.layers.poll_all()
    }

    /// 把本帧的脏状态折成脏位写进 `dirty`，返回采样到的图层脏状态。
    ///
    /// 位表在 [`dirty`]：`LAYOUT = 8 / PAINT = 9 / COMPOSITE = 10`。
    pub fn record_dirty(&mut self, bits: &mut DirtySet) -> LayerPoll {
        let poll = self.poll();
        dirty::record(bits, poll);
        poll
    }

    /// 出图（`StageKind::Render` 之前调）：按 `z` 升序、按根策略分遍调各图层的 `render`。
    pub fn render(&mut self, frame: &mut FrameCtx) -> ComposeStats {
        let entries = self.compose_entries();
        order::run(frame, &mut self.layers, self.policy, &entries)
    }

    /// 当前合成计划（视图 → 合成条目），供上层查「这一帧打算按什么次序画」。
    pub fn compose_entries(&self) -> Vec<ComposeEntry> {
        self.views
            .z_order()
            .into_iter()
            .filter_map(|id| {
                let node = self.views.get(id)?;
                Some(ComposeEntry {
                    layer: node.layer,
                    z: node.desc.z,
                    root: self.root_of(node.layer),
                })
            })
            .collect()
    }

    /// 一个图层的树根（沿父链走到头；号不存在时返回它自己）。
    fn root_of(&self, node: u64) -> u64 {
        let mut current = node;
        while let Some(parent) = self.layers.parent_of(current) {
            if parent == current {
                break;
            }
            current = parent;
        }
        current
    }

    /// 该点上最上层视图的采样结果。
    pub fn sample(&self, point: Point2D) -> Option<(ViewId, Sample)> {
        let id = self.views.topmost(point)?;
        let sample = self.views.get(id)?.sample(point)?;
        Some((id, sample))
    }

    /// 命中：折成「谁拿事件」。最上层的可交互视图先答。
    ///
    /// * 2D 视图：客户区点换成内容局部坐标，交给图层树问内容；
    /// * 3D 视图：有相机快照就给视图空间射线（[`Viewport3D::ray`]），没有就
    ///   **记一条 `Unsupported` 并返回 `None`** —— 不静默当成「没点到」。
    pub fn hit(&mut self, point: Point2D) -> Option<OwnerHit> {
        for id in self.views.stack_at(point).into_iter().rev() {
            if let Some(folded) = self.hit_view(id, point) {
                return Some(folded);
            }
        }
        None
    }

    /// 单个视图的命中测试。
    pub fn hit_view(&mut self, id: ViewId, point: Point2D) -> Option<OwnerHit> {
        let (layer, owner, kind, rect, camera) = {
            let node = self.views.get(id)?;
            (
                node.layer,
                node.owner,
                node.desc.kind,
                node.rect,
                node.camera,
            )
        };
        match kind {
            ViewKind::Canvas2D => {
                let local = rect::to_local(rect, point);
                let found = self.layers.hit_point(layer, local);
                hit::owner_of_layer(
                    id,
                    found.as_ref().map_or(layer, |f| f.node),
                    owner,
                    found.map(|f| f.hit),
                )
            }
            ViewKind::Viewport3D => {
                let Some(params) = camera else {
                    self.report(UiSceneError::Unsupported(
                        "3D 拾取缺少相机快照（set_camera 未设）",
                    ));
                    return None;
                };
                let ray = Viewport3D::ray(rect, point, &params)?;
                let found = self.layers.hit_ray(layer, ray);
                hit::owner_of_layer(
                    id,
                    found.as_ref().map_or(layer, |f| f.node),
                    owner,
                    found.map(|f| f.hit),
                )
            }
        }
    }

    /// 该点上所有真的命中内容、且可交互的视图，按 `z` 升序给成仲裁候选。
    pub fn claims_at(&mut self, point: Point2D) -> Vec<Claim> {
        let stack = self.views.stack_at(point);
        let mut claims = Vec::with_capacity(stack.len());
        for id in stack {
            let Some(owner) = self.views.get(id).map(|node| node.owner) else {
                continue;
            };
            let Some(kind) = self.views.get(id).map(|node| node.desc.kind) else {
                continue;
            };
            if self.hit_view(id, point).is_some() {
                claims.push(Claim::of_kind(kind, owner));
            }
        }
        claims
    }

    /// 给一次指针事件定去向（`StageKind::DrainInput`）。
    ///
    /// 候选来自真的命中的那些视图（[`UiScene::claims_at`]），再由仲裁器按
    /// 「捕获 → 模态 → 分层」定；`Up` / `Cancel` 时先定去向再释放捕获。
    pub fn route(&mut self, event: &PointerEvent) -> Routed {
        let claims = self.claims_at(event.pos);
        route::pointer_claims(&mut self.arbiter, event, &claims)
    }

    /// 给一次键盘事件定去向；Esc 且栈顶声明 `dismiss_on_escape` 时顺带弹栈。
    pub fn key(&mut self, event: &KeyEvent) -> KeyRoute {
        route::key(&mut self.arbiter, event)
    }

    /// 指针这一下是否「抬起类」事件（`Up` / `Cancel`），窗口失焦时上层据此收尾。
    pub fn ends_pointer(event: &PointerEvent) -> bool {
        matches!(event.kind, PointerKind::Up | PointerKind::Cancel)
    }

    /// 记录一条问题（同一条只记一次，免得每帧都堆）。
    pub(crate) fn report(&mut self, problem: UiSceneError) {
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }

    /// 取走累积的问题（含图层树里的、本层自己记的），取完即清。
    pub fn take_problems(&mut self) -> Vec<UiSceneError> {
        let mut all = self.layers.take_problems();
        for problem in core::mem::take(&mut self.problems) {
            if !all.contains(&problem) {
                all.push(problem);
            }
        }
        all
    }

    /// 仅供参考：某个视图当前命中结果的深度（没有命中给 `None`）。
    pub fn hit_depth(&mut self, id: ViewId, point: Point2D) -> Option<f64> {
        let folded: Option<OwnerHit> = self.hit_view(id, point);
        let Hit { depth, .. } = folded?.hit;
        Some(depth)
    }

    /// 视图节点（诊断用）。
    pub fn node(&self, id: ViewId) -> Option<&ViewNode> {
        self.views.get(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    use geom23_contracts::camera::Projection;
    use geom23_contracts::hit::{InstanceId, RayOrPoint};
    use geom23_contracts::input::{DeviceId, KeyCode, KeyState, Modifiers, PointerId};
    use geom23_contracts::input_capture::{InputArbiter, InputRoute, KeyboardFocus, ModalLayer};
    use geom23_contracts::layer::LayerHost;

    use crate::region::RegionSource;

    /// 会命中的桩内容：记录自己被画过几次、被什么方式命中过。
    #[derive(Default)]
    struct Clickable {
        log: Rc<RefCell<Vec<&'static str>>>,
    }

    impl Clickable {
        fn new(log: &Rc<RefCell<Vec<&'static str>>>) -> Self {
            Self {
                log: Rc::clone(log),
            }
        }
    }

    impl LayerContent for Clickable {
        fn tag(&self) -> &'static str {
            "clickable"
        }

        fn bounds(&self) -> Rect2D {
            Rect2D {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            }
        }

        fn poll(&mut self) -> LayerPoll {
            LayerPoll::Clean
        }

        fn render(&mut self, _frame: &mut FrameCtx) {
            self.log.borrow_mut().push("render");
        }

        fn hit(&self, at: RayOrPoint) -> Option<Hit> {
            let (tag, depth) = match at {
                RayOrPoint::Point(_) => ("point", 0.0),
                RayOrPoint::Ray(_) => ("ray", 3.0),
            };
            self.log.borrow_mut().push(tag);
            Some(Hit {
                instance_id: InstanceId(1),
                depth,
                uv: Point2D { x: 0.5, y: 0.5 },
                extra: 0,
            })
        }
    }

    fn log() -> Rc<RefCell<Vec<&'static str>>> {
        Rc::new(RefCell::new(Vec::new()))
    }

    fn area(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    fn scene() -> UiScene {
        let mut scene = UiScene::new(RootPolicy::Shared);
        scene.set_viewport(area(0.0, 0.0, 800.0, 600.0));
        scene
    }

    fn frame() -> FrameCtx {
        FrameCtx {
            frame_index: 1,
            time: 0.0,
            delta_time: 0.016,
            dirty: DirtySet::empty(),
            ticket: None,
        }
    }

    fn pointer_event(kind: PointerKind, pos: Point2D) -> PointerEvent {
        PointerEvent {
            button: geom23_contracts::input::PointerButton::None,
            device: DeviceId(0),
            pointer: PointerId(1),
            kind,
            pos,
            pressure: 0.5,
            tilt: Point2D::default(),
            wheel_delta: Point2D::default(),
            time: 0.0,
        }
    }

    fn camera() -> CameraParams {
        CameraParams {
            projection: Projection::Perspective,
            horizontal_fov_deg: 60.0,
            clipping_range: (0.1, 1000.0),
            focus_distance: 10.0,
            f_stop: 0.0,
        }
    }

    #[test]
    fn add_points_a_view_at_an_existing_layer_and_lays_it_out() {
        let mut scene = scene();
        let layer = scene.layers_mut().mount(
            None,
            geom23_contracts::layer::LayerNode::Leaf(Box::new(Clickable::default())),
        );
        let id = scene.add(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
            OwnerId(1),
            layer,
        );
        assert_eq!(scene.node(id).map(|node| node.layer), Some(layer));
        assert_eq!(scene.node(id).map(|node| node.rect), Some(scene.viewport()));
        assert_eq!(scene.node(id).map(|node| node.camera), Some(None));
    }

    #[test]
    fn add_with_content_mounts_a_root_layer_and_renders_in_z_order() {
        let mut scene = scene();
        let painted = log();
        let (upper, upper_layer) = scene.add_with_content(
            ViewDesc::new(ViewKind::Viewport3D, RegionSource::Viewport).with_z(9),
            OwnerId(2),
            Box::new(Clickable::new(&painted)),
        );
        let (lower, lower_layer) = scene.add_with_content(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
            OwnerId(1),
            Box::new(Clickable::new(&painted)),
        );
        assert_eq!(scene.views().z_order(), vec![lower, upper]);
        assert_eq!(scene.node(upper).map(|node| node.layer), Some(upper_layer));

        let stats = scene.render(&mut frame());
        assert_eq!(stats.passes, 1, "Shared 一遍");
        assert_eq!(stats.rendered, 2);
        assert_eq!(painted.borrow().len(), 2, "两个叶都画了");
        assert_eq!(scene.compose_entries().len(), 2);
        assert_eq!(
            scene.compose_entries()[0].layer,
            lower_layer,
            "条目按 z 升序"
        );
    }

    #[test]
    fn isolated_policy_composes_root_by_root() {
        let mut scene = scene();
        scene.set_policy(RootPolicy::Isolated);
        for owner in 1..3 {
            scene.add_with_content(
                ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
                OwnerId(owner),
                Box::new(Clickable::default()),
            );
        }
        let stats = scene.render(&mut frame());
        assert_eq!(stats.passes, 2, "两棵根各一遍");
        assert_eq!(stats.rendered, 2);
    }

    #[test]
    fn resize_keeps_viewport_views_matching_the_new_client_area() {
        let mut scene = scene();
        scene.add_with_content(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
            OwnerId(1),
            Box::new(Clickable::default()),
        );
        scene.set_viewport(area(0.0, 0.0, 1024.0, 768.0));
        let rect = scene.views().iter().next().map(|node| node.rect).unwrap();
        assert_eq!((rect.width, rect.height), (1024.0, 768.0));
    }

    #[test]
    fn hit_folds_the_topmost_content_hit_to_its_owner_and_layer() {
        let mut scene = scene();
        let painted = log();
        let (_, lower_layer) = scene.add_with_content(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
            OwnerId(1),
            Box::new(Clickable::new(&painted)),
        );
        let (upper, upper_layer) = scene.add_with_content(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport).with_z(5),
            OwnerId(2),
            Box::new(Clickable::new(&painted)),
        );
        let folded = scene.hit(Point2D { x: 10.0, y: 10.0 }).expect("上层命中");
        assert_eq!(folded.owner, OwnerId(2));
        assert_eq!(folded.view, upper);
        assert_eq!(folded.layer, upper_layer, "命中的是上层自己的叶");
        assert_ne!(folded.layer, lower_layer);
        assert!(scene.take_problems().is_empty());

        // 点出界：谁都不命中
        assert!(scene
            .hit(Point2D {
                x: 5000.0,
                y: 5000.0
            })
            .is_none());
    }

    #[test]
    fn hit_3d_needs_a_camera_and_reports_the_gap_only_once() {
        let mut scene = scene();
        let painted = log();
        let id = scene
            .add_with_content(
                ViewDesc::new(ViewKind::Viewport3D, RegionSource::Viewport),
                OwnerId(3),
                Box::new(Clickable::new(&painted)),
            )
            .0;
        assert!(scene.hit(Point2D { x: 10.0, y: 10.0 }).is_none());
        assert!(scene.hit(Point2D { x: 20.0, y: 20.0 }).is_none());
        let problems = scene.take_problems();
        assert_eq!(problems.len(), 1, "同一条只记一次");
        assert!(matches!(problems[0], UiSceneError::Unsupported(_)));

        // 给了相机快照：射线交给内容，命中照常折成归属
        scene.set_camera(id, Some(camera())).expect("视图存在");
        let folded = scene
            .hit(Point2D { x: 10.0, y: 10.0 })
            .expect("有相机就能命中");
        assert_eq!(folded.owner, OwnerId(3));
        assert_eq!(folded.hit.depth, 3.0, "走的是射线分支");
        assert!(painted.borrow().contains(&"ray"));
    }

    #[test]
    fn route_uses_claims_then_capture_and_releases_on_up() {
        let mut scene = scene();
        scene.add_with_content(
            ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
            OwnerId(7),
            Box::new(Clickable::default()),
        );
        let down = pointer_event(PointerKind::Down, Point2D { x: 10.0, y: 10.0 });
        assert_eq!(scene.route(&down).route, InputRoute::Hit(OwnerId(7)));

        // 建立捕获后，事件直达捕获方，即使点在视图外
        scene.arbiter_mut().capture(PointerId(1), OwnerId(7));
        let outside = pointer_event(
            PointerKind::Move,
            Point2D {
                x: 5000.0,
                y: 5000.0,
            },
        );
        let routed = scene.route(&outside);
        assert_eq!(routed.route, InputRoute::Captured(OwnerId(7)));
        assert!(!routed.released);

        // 抬起这一下仍直达捕获方，随后释放
        let up = pointer_event(
            PointerKind::Up,
            Point2D {
                x: 5000.0,
                y: 5000.0,
            },
        );
        let routed = scene.route(&up);
        assert_eq!(routed.route, InputRoute::Captured(OwnerId(7)));
        assert!(routed.released);
        assert!(scene.arbiter().capture_of(PointerId(1)).is_none());
        assert!(UiScene::ends_pointer(&up));
    }

    #[test]
    fn remove_view_clears_arbiter_state_when_the_owner_has_nothing_left() {
        let mut scene = scene();
        let painted = log();
        let id = scene
            .add_with_content(
                ViewDesc::new(ViewKind::Canvas2D, RegionSource::Viewport),
                OwnerId(4),
                Box::new(Clickable::new(&painted)),
            )
            .0;
        scene.arbiter_mut().capture(PointerId(1), OwnerId(4));
        scene.arbiter_mut().set_focus(Some(KeyboardFocus {
            owner: OwnerId(4),
            text_input: false,
        }));
        scene.remove_view(id).expect("存在");
        assert!(scene.arbiter().capture_of(PointerId(1)).is_none());
        assert!(scene.arbiter().focus().is_none());
        assert!(scene.views().is_empty());
        assert!(matches!(
            scene.remove_view(id),
            Err(UiSceneError::UnknownView(_))
        ));
    }

    #[test]
    fn escape_closes_the_top_modal_through_the_scene() {
        let mut scene = scene();
        let modal = ModalLayer {
            owner: OwnerId(9),
            dismiss_on_escape: true,
        };
        scene.arbiter_mut().push_modal(modal);
        let escape = KeyEvent {
            key: KeyCode(27),
            modifiers: Modifiers::default(),
            state: KeyState::Pressed,
            time: 0.0,
        };
        let routed = scene.key(&escape);
        assert!(routed.dismissed);
        assert_eq!(routed.route, InputRoute::Hit(OwnerId(9)));
        assert_eq!(scene.arbiter().modal_depth(), 0);
    }

    #[test]
    fn dirty_bits_follow_the_layer_poll() {
        let mut scene = scene();
        let layer = scene.layers_mut().mount(
            None,
            geom23_contracts::layer::LayerNode::Leaf(Box::new(Clickable::default())),
        );
        assert_eq!(layer, 0);
        let mut bits = DirtySet::empty();
        assert_eq!(scene.record_dirty(&mut bits), LayerPoll::Clean);
        assert!(bits.is_empty(), "干净的一帧不置位");
    }

    #[test]
    fn problems_from_layers_and_scene_are_both_collected() {
        let mut scene = scene();
        let painted = log();
        let parent = scene.layers_mut().mount(
            None,
            geom23_contracts::layer::LayerNode::Leaf(Box::new(Clickable::new(&painted))),
        );
        scene.layers_mut().mount(
            Some(parent),
            geom23_contracts::layer::LayerNode::Leaf(Box::new(Clickable::new(&painted))),
        );
        scene.add(
            ViewDesc::new(ViewKind::Viewport3D, RegionSource::Viewport),
            OwnerId(1),
            parent,
        );
        scene.hit(Point2D { x: 10.0, y: 10.0 });
        let problems = scene.take_problems();
        assert!(problems
            .iter()
            .any(|problem| matches!(problem, UiSceneError::ParentIsLeaf(_))));
        assert!(problems
            .iter()
            .any(|problem| matches!(problem, UiSceneError::Unsupported(_))));
        assert!(scene.take_problems().is_empty(), "取完即清");
    }
}
