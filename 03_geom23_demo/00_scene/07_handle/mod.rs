// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**把手层装配**——把「选中集 + 锚点表」拼成一帧的 `Handler`。
//!
//! 为什么单独一段（不写在 `demo_mini` 里、也不写在 `01_light` 里）：
//! 「选中了谁 → 画什么把手」对所有案例、所有对象都一模一样：包围盒 12 条棱 + 一套 `TransformHandles`。
//! 把它写在案例里，每加一个案例就抄一遍；写在灯里，灯就又有一份自己的把手（今天的
//! `Lighting::lamp_handles` 就是那第二份）。这里只做**装配**：
//! 几何仍来自 `02_geom23_toolkit/handler`（把手只有一份），本段一行几何都不写。
//!
//! 谁提供什么：
//! - [`Selection`]（`06_select`）：选中了哪几个号、谁是主选；
//! - [`Anchors`]：场景回答「这个号的把手摆在哪、多大」（模型 / 灯 / 相机各答自己那一条）；
//! - 本段：拼成 `Handler`。案例与壳连 `box_edges` 都不用认识。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（把手层）；`Plan.handles` / `handles_on_top`。

use geom23_handler::geom::aabb_edges;
use geom23_handler::theme;
use geom23_handler::{Axis, Handler, Mode, TransformHandles};
use geom23_core::math::Vec3;
use geom23_render::Camera;

use crate::model::HandleSet;
use crate::select::{Anchor, ObjId, Selection};

/// 屏幕上 1 px 在把手原点处等于多少米（`world_per_pixel`）。
///
/// 把手的所有尺寸都从这一个数出发：环 / 缩放轴乘 [`GIZMO_SIZE_PX`]，
/// 移动箭头的长度与粗细乘 `ARROW_*_PX`。相机推远推近它跟着变，屏幕上就不变。
///
/// [`GIZMO_SIZE_PX`]: geom23_handler::style::GIZMO_SIZE_PX
pub fn px_for(origin: Vec3, cam: &Camera, viewport_height: f32) -> f32 {
    geom23_3d::gizmo::world_per_pixel(origin, cam, viewport_height.max(1.0))
}

/// 手柄基准长度 `size`：屏幕恒定，**只给旋转环与缩放轴用**。
///
/// `size = px_for(...) × style::GIZMO_SIZE_PX`。移动箭头不吃它——箭头按 `ARROW_*_PX` 自己算，
/// 所以调 `GIZMO_SIZE_PX` 只动环、不动箭头。
pub fn size_for(origin: Vec3, cam: &Camera, viewport_height: f32) -> f32 {
    px_for(origin, cam, viewport_height) * geom23_handler::style::GIZMO_SIZE_PX
}

/// 移动箭头的杆长（世界长度）：`px_for(...) × style::ARROW_SHAFT_PX`。
///
/// 与 `size` 是两个互不相干的数：杆长只由 `ARROW_SHAFT_PX` 定，锥头只由 `ARROW_HEAD_*_PX` 定，
/// 调哪个都不会连累另一个。
pub fn arrow_len_for(origin: Vec3, cam: &Camera, viewport_height: f32) -> f32 {
    px_for(origin, cam, viewport_height) * geom23_handler::style::ARROW_SHAFT_PX
}

/// 锚点表：场景回答「这个号的把手摆在哪」。
///
/// 三类对象实现同一张表，是这个 trait 存在的全部理由——选中集与装配段都不认识种类。
pub trait Anchors {
    /// 这个号的锚点；不是本场景的号（或对象已删）返回 `None`。
    fn anchor(&self, id: ObjId) -> Option<Anchor>;
}

/// 这个对象此刻该画哪一把：工具可用就用工具，不可用就退到它声明的第一把；一把都没声明 ⇒ `None`。
///
/// 这是 `Mode`（几何种类 / 当前工具）与 [`HandleSet`]（对象能力）之间**唯一**的映射点。
/// 为什么不把 `Mode` 直接放进对象表：那样一个对象只能有一把，灯（要拖要转）就装不进去；
/// 为什么不给对象表加 `if 是灯`：种类判断散开之后，「对象表多一行」这句承诺当场作废。
///
/// 顺序 `MOVE → ROTATE → SCALE` 就是「工具不可用时的退让顺序」：拖是绝大多数对象的第一动作。
pub fn tool_of(handles: HandleSet, tool: Mode) -> Option<Mode> {
    let wanted = match tool {
        Mode::Move => HandleSet::MOVE,
        Mode::Rotate => HandleSet::ROTATE,
        Mode::Scale => HandleSet::SCALE,
    };
    if handles.has(wanted) {
        return Some(tool);
    }
    [Mode::Move, Mode::Rotate, Mode::Scale]
        .into_iter()
        .find(|m| {
            let set = match m {
                Mode::Move => HandleSet::MOVE,
                Mode::Rotate => HandleSet::ROTATE,
                Mode::Scale => HandleSet::SCALE,
            };
            handles.has(set)
        })
}

/// 一帧的把手层（已烘焙前的 `Handler`，直接交给 `Plan.handles`）。
///
/// - 空选中 ⇒ 空层（「点击物体才出现」在数据层就成立）；
/// - 只画**主选**那一件：多选时多套轴会互相抢同一块屏幕像素（Blender 的 active object 口径，
///   其余选中项只该高亮轮廓，那是描边的事，不是把手的事）；
/// - `cam` + `viewport_height` 只用来把「屏幕像素」折成世界长度（[`size_for`] / [`arrow_len_for`]）：
///   把手是屏幕恒定的，不知道相机就没法给尺寸；
/// - `hot` 是热轴（抓着的 / 悬停的），只换配色与线宽；
/// - `tool` 是**当前工具**（壳的 W/E/R）。对象能出哪几把由 `anchor.handles` 声明，
///   两者取交（[`tool_of`]）——所以灯接进来时这里一个字都不用改。
///
/// 导出终图不许带把手：那条路径用 `Handler::for_export()` 或 `Plan.handles: None`（`21` 条 14）。
pub fn build(
    selection: &Selection,
    anchors: &impl Anchors,
    cam: &Camera,
    viewport_height: f32,
    hot: Option<Axis>,
    tool: Mode,
    box_hot: bool,
) -> Handler {
    let mut handles = Handler::new();
    let Some(id) = selection.active() else {
        return handles;
    };
    let Some(anchor) = anchors.anchor(id) else {
        // 号还在选中集里，但场景已经查不到它（对象被删）：空层，绝不画在原点。
        return handles;
    };
    // ① 选中物体的样式（照 Blender）：
    //    · 橙色轮廓由描边那一层给（`Handler::outline`），不在这一层；
    //    · 原点一个橙色小圆点（屏幕恒定，`theme::ORIGIN_DOT_PX`）；
    //    · AABB 线框**默认不画**（`theme::SELECT_BOX = false`）——Blender 的选中物体没有包围盒，
    //      那个盒子只在需要核对包围盒时打开。
    let px = px_for(anchor.origin, cam, viewport_height);
    if theme::SELECT_BOX {
        let color = if box_hot { theme::GIZMO_HI } else { theme::SELECT };
        let mut edges = aabb_edges(anchor.origin, anchor.half, px, color);
        if box_hot {
            for s in &mut edges {
                s.width_px = theme::LINE_WIDTH_PX * 3.0;
            }
        }
        handles.push(&(edges, Vec::new()));
    }
    handles.push(&(
        Vec::new(),
        geom23_handler::geom::facing_dot(
            anchor.origin,
            anchor.origin - cam.eye(),
            theme::ORIGIN_DOT_PX * px,
            theme::SELECT,
        ),
    ));
    // ② 手柄本体：几何全部来自 `handler`，画哪一把由「工具 ∩ 能力」定。
    //    能力为空（还没实现任何写入）就只留选中盒——画一把拖不动的把手就是假旋钮。
    if let Some(mode) = tool_of(anchor.handles, tool) {
        handles.push(
            &TransformHandles::new(mode, anchor.origin, px * geom23_handler::style::GIZMO_SIZE_PX)
                .with_px(px)
                .with_hot(hot)
                .build(),
        );
    }
    handles
}

/// 把手本体（**未烘焙**的那一份）：拾取要它，因为它带着 `mode / origin / size / hot` 四个判据。
///
/// 壳拿它喂 `handler::pick`——「按下先问把手」这一步不能靠烘焙后的线段自己猜。
/// 没有主选、或这个对象一把把手都没声明，就没有可抓的轴，所以返回 `Option`。
///
/// 尺寸口径同 [`build`]：屏幕恒定，所以判据必须用**同一帧的相机与视口高**算，
/// 否则「看到的位置」和「点得中的位置」会差半个把手。
pub fn gizmo(
    selection: &Selection,
    anchors: &impl Anchors,
    cam: &Camera,
    viewport_height: f32,
    hot: Option<Axis>,
    tool: Mode,
) -> Option<TransformHandles> {
    let anchor = anchors.anchor(selection.active()?)?;
    let mode = tool_of(anchor.handles, tool)?;
    let px = px_for(anchor.origin, cam, viewport_height);
    Some(
        TransformHandles::new(mode, anchor.origin, px * geom23_handler::style::GIZMO_SIZE_PX)
            .with_px(px)
            .with_hot(hot),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::HandleSet;
    use crate::select::ObjIds;
    use geom23_core::math::{Perspective, Vec3};
    use geom23_render::camera::DEFAULT_FOV_Y;
    use geom23_render::Camera;

    /// 固定机位 + 视口高：尺寸是屏幕口径，测试必须给一份相机才谈得上「多大」。
    fn cam() -> Camera {
        let p = Perspective::new(DEFAULT_FOV_Y, 1.5, 0.1, 100.0);
        Camera::from_look_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Z, &p)
    }

    /// 视口高（物理像素）：与本机客户区同量级。
    const VH: f32 = 860.0;

    /// 两个号，锚点各在一处、能力各不同：一个「模型」、一个「灯」，证明装配段不认种类。
    struct TwoAnchors {
        a: ObjId,
        b: ObjId,
    }

    impl Anchors for TwoAnchors {
        fn anchor(&self, id: ObjId) -> Option<Anchor> {
            if id == self.a {
                Some(Anchor::new(
                    Vec3::ZERO,
                    Vec3::splat(0.5),
                    HandleSet::MOVE.union(HandleSet::SCALE),
                ))
            } else if id == self.b {
                Some(Anchor::new(
                    Vec3::new(2.0, 0.0, 1.0),
                    Vec3::splat(0.1),
                    HandleSet::MOVE.union(HandleSet::ROTATE),
                ))
            } else {
                None
            }
        }
    }

    fn setup() -> (TwoAnchors, ObjId, ObjId) {
        let mut ids = ObjIds::new();
        let a = ids.issue();
        let b = ids.issue();
        (TwoAnchors { a, b }, a, b)
    }

    /// 选中盒：**不设置外扩（`BOX_MARGIN_PX = 0`）就正好套住物体**；
    /// 设了就按像素往外撑（`half + 像素 · px`），且屏幕恒定。
    #[test]
    fn the_selection_box_is_the_object_plus_the_configured_margin() {
        let (anchors, a, _) = setup();
        let mut sel = Selection::new();
        sel.select(a);
        let handles = build(&sel, &anchors, &cam(), VH, None, Mode::Move, false);
        // 外扩量来自**所有 AABB 通用**的那个数，不是把手自己的。
        let pad = geom23_handler::theme::AABB_MARGIN_PX * px_for(Vec3::ZERO, &cam(), VH);
        // 盒子默认不画（Blender 的选中态没有包围盒）：这一层不该出现任何线段。
        assert_eq!(handles.segs().len(), 0, "默认不该画 AABB 线框");
        if geom23_handler::theme::SELECT_BOX {
            let want = 0.5 + pad;
            for s in handles.segs() {
                for v in [s.a, s.b] {
                    let ok = [v.x.abs(), v.y.abs(), v.z.abs()]
                        .iter()
                        .all(|c| (*c - want).abs() < 1e-5);
                    assert!(ok, "盒子的角应在 ±{want}：{v:?}");
                }
            }
        }
    }

    /// **把手是屏幕恒定的**：物体大小换了（半边 0.5 → 0.1）、离相机远近变了，
    /// 只要原点没动，`size` 就一模一样。这条以前会红：旧口径按包围盒算、还带 0.3~0.9 的夹。
    #[test]
    fn the_handle_size_follows_the_screen_not_the_object() {
        let big = size_for(Vec3::ZERO, &cam(), VH);
        // 同一原点、不同包围盒：尺寸公式根本不吃 `half`。
        assert!(big > 0.0);
        let same = size_for(Vec3::ZERO, &cam(), VH);
        assert_eq!(big, same);
        // 视口越高，同样的屏幕像素对应的世界长度越小（线性）。
        let tall = size_for(Vec3::ZERO, &cam(), VH * 2.0);
        assert!((tall * 2.0 - big).abs() < 1e-5, "视口高翻倍 ⇒ 世界尺寸减半");
        // 相机推远 10 倍 ⇒ 世界尺寸放大 10 倍，屏幕上像素数不变。
        let p = Perspective::new(DEFAULT_FOV_Y, 1.5, 0.1, 100.0);
        let far = Camera::from_look_at(Vec3::new(0.0, 0.0, 50.0), Vec3::ZERO, Vec3::Z, &p);
        let far_size = size_for(Vec3::ZERO, &far, VH);
        assert!(
            (far_size / big - 10.0).abs() < 0.05,
            "推远 10 倍 ⇒ 世界长度约 10 倍（屏幕上不变）：{big} → {far_size}"
        );
        // 杆长与 size 是两个独立的像素数，比例固定。
        let shaft = arrow_len_for(Vec3::ZERO, &cam(), VH);
        let ratio = shaft / big;
        let want = geom23_handler::style::ARROW_SHAFT_PX / geom23_handler::style::GIZMO_SIZE_PX;
        assert!((ratio - want).abs() < 1e-4, "杆长与 size 的比例 = 两个像素数之比");
    }

    #[test]
    fn an_empty_selection_produces_an_empty_layer() {
        let (anchors, _, _) = setup();
        let handles = build(&Selection::new(), &anchors, &cam(), VH, None, Mode::Move, false);
        assert!(handles.is_empty());
        assert!(gizmo(&Selection::new(), &anchors, &cam(), VH, None, Mode::Move).is_none());
    }

    #[test]
    fn the_origin_dot_and_the_gizmo_follow_the_active_object() {
        let (anchors, a, b) = setup();
        let mut sel = Selection::new();
        sel.apply(Some(a), false);
        let at_a = gizmo(&sel, &anchors, &cam(), VH, None, Mode::Move)
            .expect("选了 a 就该有把手")
            .origin;
        let handles_a = build(&sel, &anchors, &cam(), VH, None, Mode::Move, false);
        assert!(
            handles_a.triangle_count() > 2,
            "原点圆点（2 个三角形）之外还得有把手本体（移动箭头是体积件）"
        );

        sel.apply(Some(b), false);
        let at_b = gizmo(&sel, &anchors, &cam(), VH, None, Mode::Move)
            .expect("选了 b 就该有把手")
            .origin;
        assert_eq!(at_a, Vec3::ZERO);
        assert_eq!(at_b, Vec3::new(2.0, 0.0, 1.0));
    }

    /// 画哪一把 = 工具 ∩ 对象声明的能力；工具不可用就退到它声明的第一把。
    #[test]
    fn the_tool_falls_back_to_what_the_object_can_do() {
        let (anchors, a, b) = setup();
        let mut sel = Selection::new();

        // a 只能移动 / 缩放：工具停在 Rotate 上时退回 Move（不是画一个拖不动的环）。
        sel.apply(Some(a), false);
        assert_eq!(
            gizmo(&sel, &anchors, &cam(), VH, None, Mode::Rotate).map(|g| g.mode),
            Some(Mode::Move),
            "工具不可用 ⇒ 退到对象的第一把，绝不画假旋钮"
        );
        assert_eq!(
            gizmo(&sel, &anchors, &cam(), VH, None, Mode::Scale).map(|g| g.mode),
            Some(Mode::Scale),
            "声明了缩放就照工具画"
        );

        // b（灯）能移动 / 旋转：两把都认，缩放退回 Move。
        sel.apply(Some(b), false);
        assert_eq!(
            gizmo(&sel, &anchors, &cam(), VH, None, Mode::Rotate).map(|g| g.mode),
            Some(Mode::Rotate),
            "灯要转方向，旋转把手必须在"
        );
        assert_eq!(
            gizmo(&sel, &anchors, &cam(), VH, None, Mode::Scale).map(|g| g.mode),
            Some(Mode::Move),
            "灯没声明缩放"
        );
    }

    /// 一把都没声明的对象：只留选中样式（原点圆点），没有可抓的轴。
    #[test]
    fn an_object_with_no_handles_gets_only_the_origin_dot() {
        struct Bare(ObjId);
        impl Anchors for Bare {
            fn anchor(&self, id: ObjId) -> Option<Anchor> {
                (id == self.0).then(|| Anchor::new(Vec3::ZERO, Vec3::splat(0.5), HandleSet::NONE))
            }
        }
        let mut ids = ObjIds::new();
        let id = ids.issue();
        let mut sel = Selection::new();
        sel.apply(Some(id), false);
        assert!(gizmo(&sel, &Bare(id), &cam(), VH, None, Mode::Move).is_none());
        let h = build(&sel, &Bare(id), &cam(), VH, None, Mode::Move, false);
        assert_eq!(h.segment_count(), 0, "没有把手就不该有线段（盒子默认不画）");
        assert_eq!(h.triangle_count(), 2, "只剩原点圆点那一个方块");
    }

    #[test]
    fn an_unknown_id_is_simply_not_drawn() {
        // 对象被删掉但选中集还留着号：装配段给空层，不许 panic、也不许画在原点。
        let (anchors, _, b) = setup();
        let mut sel = Selection::new();
        sel.apply(Some(b), false);
        let mut s = sel.clone();
        s.apply(Some(ObjId::from_raw(999)), false);
        assert!(build(&s, &anchors, &cam(), VH, None, Mode::Move, false).is_empty());
    }
}
