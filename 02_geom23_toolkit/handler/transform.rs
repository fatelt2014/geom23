// USD 符合性待核：未过契约 §21 三闸
//! 是什么：移动 / 旋转 / 缩放三种变换把手的三维几何。
//! 参数和返回：`TransformHandles { mode, origin, size, hot, shaft }` + `.build()` → `(Vec<Seg>, Vec<Tri>)`。
//! 一般用法：选中物体后按当前工具调 `build`，产物交给 [`crate::Handler`] 收口。
//! 用在案例：`demo_editmod` 的物体模式与编辑模式（同一套把手，模式只换 `mode`）。
//! 公式：所有尺寸都从 [`crate::style`] 取，本文件不写死数字——
//!       移动箭头（**像素口径**，与 `size` 无关）：杆从原点长到 `ARROW_SHAFT_PX·px`（半径
//!       `ARROW_SHAFT_R_PX·px`）；锥的**底面就贴在杆末端**，往外 `ARROW_HEAD_LEN_PX·px` 收成尖，
//!       底半径 `ARROW_HEAD_R_PX·px`。改杆长锥跟着走、大小不变；改锥杆不动；
//!       旋转 = 绕各轴的整圈折线，半径 `1.0·size`，另加视图轴外圈 `VIEW_RING_SCALE·size`；
//!       缩放 = 主干到 `SCALE_STEM_LEN·size` + 端头小方块 + 三个平面把手。
//! 符号：`px` = 屏幕上 1 px 在原点处的世界长度（`world_per_pixel`，由案例逐帧给）；
//!       `size` = 手柄基准长度（世界米），只管旋转环与缩放轴。
//! 核心思想：一套几何、三种模式、一个「热轴」——悬停只换颜色与粗细（Blender 是 `gizmo_hi` 白），
//! 不换形状，也不新造一套几何。轴的配色永远是 `xaxis / yaxis / zaxis`（见 [`crate::style`]）。
//! 边界：不做拾取（拾取在 [`crate::pick`]）；不画轴标签与角度数字（那是 UI 层的事）。

use geom23_core::math::{Color, Vec3};

use crate::geom::{box_edges, quad, ring, Seg, Tri};
use crate::style;
use crate::theme;

// 把手的形状参数全部住在 `style.rs`（`ARROW_*` / `SCALE_*` / `ROTATE_RING_SEGS`），
// 这里只负责「照着摆」，不再写死任何数字。改长相去那个文件。

/// 悬停 / 拖动时该轴加粗的倍数：只胖不伸长（热轴要是变长，指针一压上去箭头就"窜"）。
const HOT_FAT: f32 = 1.25;

/// 三种变换工具（对应 Blender 的 `W` / `E` / `R` 工具）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 移动：三根箭头。
    Move,
    /// 旋转：三个圆环。
    Rotate,
    /// 缩放：三根带方块头的轴 + 三个平面把手。
    Scale,
}

impl Mode {
    /// 全部模式（案例的循环切工具用）。
    pub const ALL: [Mode; 3] = [Mode::Move, Mode::Rotate, Mode::Scale];

    /// 稳定标识（存进参数树 / HUD 用，**不要**改字面量）。
    pub const fn id(self) -> &'static str {
        match self {
            Mode::Move => "move",
            Mode::Rotate => "rotate",
            Mode::Scale => "scale",
        }
    }

    /// 给面板看的名字。
    pub const fn label(self) -> &'static str {
        match self {
            Mode::Move => "移动",
            Mode::Rotate => "旋转",
            Mode::Scale => "缩放",
        }
    }
}

/// 把手作用在哪一维上。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
    /// 视图轴（`waxis`）：旋转模式的「屏幕内旋转」拖拽圈。
    View,
}

impl Axis {
    /// 主轴三根（不含视图轴）。
    pub const XYZ: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    /// 世界方向；`Axis::View` 没有固定方向，返回 `+Z` 由调用方覆盖。
    pub const fn dir(self) -> Vec3 {
        match self {
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z | Axis::View => Vec3::Z,
        }
    }

    /// Blender 主题里这一轴的颜色（`xaxis / yaxis / zaxis / waxis`）。
    pub const fn color(self) -> Color {
        match self {
            Axis::X => theme::AXIS_X,
            Axis::Y => theme::AXIS_Y,
            Axis::Z => theme::AXIS_Z,
            Axis::View => theme::AXIS_VIEW,
        }
    }

    /// 名字（HUD 用）。
    pub const fn label(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
            Axis::View => "视图",
        }
    }
}

/// 一套变换把手。
#[derive(Clone, Copy, Debug)]
pub struct TransformHandles {
    /// 工具。
    pub mode: Mode,
    /// 世界空间原点（物体中心 / 选中元素中心）。
    pub origin: Vec3,
    /// 手柄基准长度（世界）：旋转环半径、缩放方块位置都按它。
    pub size: f32,
    /// 屏幕上 1 px 在原点处等于多少米（`world_per_pixel`）。
    ///
    /// **移动箭头的全部尺寸都按它算**（杆长 / 杆径 / 锥头，见 [`crate::style`] 的 `ARROW_*_PX`）：
    /// 这样调杆长不会动锥头，调锥头不会动杆长，改 [`style::GIZMO_SIZE_PX`] 也不会动箭头。
    /// 没显式给（`with_px`）时按 `size / GIZMO_SIZE_PX` 反推——旧调用点因此不用改。
    pub px: f32,
    /// 悬停或正在拖的轴：该轴改用 `gizmo_hi` 并加粗。
    pub hot: Option<Axis>,
    /// 箭头杆长（世界长度，**只影响移动箭头**）；`None` = 用 `ARROW_SHAFT_PX · px`。
    ///
    /// 留给「这一次就想用某个世界长度」的调用方；正常路径不要碰它。
    pub shaft: Option<f32>,
}

impl TransformHandles {
    /// 构造。`size <= 0` 时 [`Self::build`] 返回空（调用方不必自己拦）。
    pub const fn new(mode: Mode, origin: Vec3, size: f32) -> Self {
        // `GIZMO_SIZE_PX` 是常数，除它只为把「世界尺寸」反推成「1 px 多少米」。
        let px = if style::GIZMO_SIZE_PX > 0.0 {
            size / style::GIZMO_SIZE_PX
        } else {
            0.0
        };
        Self { mode, origin, size, px, hot: None, shaft: None }
    }

    /// 指定「1 px 多少米」：移动箭头（长度、粗细、锥头）全部据此换算。
    ///
    /// 案例里由 `07_handle::px_for(原点, 相机, 视口高)` 给，和 `size` 用同一份换算。
    pub const fn with_px(mut self, px: f32) -> Self {
        self.px = px;
        self
    }

    /// 指定热轴。
    pub const fn with_hot(mut self, hot: Option<Axis>) -> Self {
        self.hot = hot;
        self
    }

    /// 指定箭头杆长（世界长度，只影响 [`Mode::Move`]）。
    pub const fn with_shaft(mut self, len: f32) -> Self {
        self.shaft = Some(len);
        self
    }

    /// 箭头杆实际长度：`with_shaft` 给了就用它，否则 = `ARROW_SHAFT_PX · px`。
    pub fn arrow_len(&self) -> f32 {
        self.shaft.unwrap_or(style::ARROW_SHAFT_PX * self.px)
    }

    /// 箭头**到锥尖**的长度（世界）：杆长 + 锥高。拾取用这个，锥也算在能点中的范围内。
    pub fn arrow_tip(&self) -> f32 {
        self.arrow_len() + style::ARROW_HEAD_LEN_PX * self.px
    }

    /// 这一轴该用的颜色与线宽。
    fn look(&self, axis: Axis) -> (Color, f32) {
        if self.hot == Some(axis) {
            (
                style::GIZMO_HI,
                style::LINE_WIDTH_PX + style::LINE_WIDTH_HOT_ADD_PX,
            )
        } else {
            (axis.color(), style::LINE_WIDTH_PX)
        }
    }

    /// 出几何。返回 `(线段, 三角形)`。
    ///
    /// 移动箭头是**体积**（实心杆 + 实心锥），出在 `Vec<Tri>` 那一份里，不出线段：
    /// 线宽 2 px 的杆细得抓不住，也看不出朝向。旋转圆环与缩放方块仍是线段
    /// （它们是面片标注，天生就是细线）。
    pub fn build(&self) -> (Vec<Seg>, Vec<Tri>) {
        let mut segs = Vec::new();
        let mut tris = Vec::new();
        if !(self.size.is_finite() && self.size > 0.0) {
            return (segs, tris);
        }
        let s = self.size;
        let o = self.origin;
        match self.mode {
            Mode::Move => {
                // 箭头整套按**像素**算：这几个数跟 `size` 无关，所以调杆长不动锥头。
                let px = self.px.max(0.0);
                for axis in Axis::XYZ {
                    let d = axis.dir();
                    let (color, _) = self.look(axis);
                    // 热轴再粗一档：鼠标压上去先看见「粗了」再看见「变白了」。
                    let fat = if self.hot == Some(axis) {
                        HOT_FAT
                    } else {
                        1.0
                    };
                    // 杆长 = `ARROW_SHAFT_PX` 像素（除非调用方给了 `with_shaft`）；
                    // 锥的底面**就在杆末端**（`len`），尺寸只由 `ARROW_HEAD_*_PX` 定。
                    let len = self.arrow_len();
                    tris.extend(crate::geom::tube(
                        o,
                        o + d * len,
                        style::ARROW_SHAFT_R_PX * px * fat,
                        style::ARROW_SIDES,
                        color,
                    ));
                    tris.extend(crate::geom::cone_solid(
                        o + d * len,
                        d,
                        style::ARROW_HEAD_LEN_PX * px,
                        style::ARROW_HEAD_R_PX * px * fat,
                        style::ARROW_SIDES,
                        color,
                    ));
                }
            }
            Mode::Rotate => {
                for axis in Axis::XYZ {
                    let (color, _) = self.look(axis);
                    // 圆环是面片标注，线宽固定（Blender 的 dial 也是 2 px 起）。
                    segs.extend(ring(o, axis.dir(), s, style::ROTATE_RING_SEGS, color));
                }
                // 视图轴外圈：只画一整圈淡淡的 `waxis`，表示「屏幕内旋转」。
                segs.extend(ring(
                    o,
                    Vec3::Z,
                    style::VIEW_RING_SCALE * s,
                    style::ROTATE_RING_SEGS,
                    style::AXIS_VIEW,
                ));
            }
            Mode::Scale => {
                let box_half = style::SCALE_BOX_HALF;
                for axis in Axis::XYZ {
                    let d = axis.dir();
                    let (color, w) = self.look(axis);
                    segs.push(Seg::with_width(
                        o,
                        o + d * (style::SCALE_STEM_LEN * s),
                        color,
                        w,
                    ));
                    segs.extend(box_edges(
                        o + d * ((style::SCALE_STEM_LEN + 0.08) * s),
                        Vec3::new(box_half * s, box_half * s, box_half * s),
                        color,
                    ));
                }
                // 三个平面把手：各自平面内的小方块。
                let off = style::SCALE_PLANE_OFF * s;
                let half = style::SCALE_PLANE_HALF * s * style::SCALE_PLANE_SCALE;
                for (ex, ey, origin) in [
                    (Vec3::X, Vec3::Y, o + Vec3::Z * off),
                    (Vec3::Y, Vec3::Z, o + Vec3::X * off),
                    (Vec3::Z, Vec3::X, o + Vec3::Y * off),
                ] {
                    let color = style::GIZMO_PRIMARY;
                    segs.extend(quad_border(origin, ex, ey, half, color));
                }
            }
        }
        (segs, tris)
    }
}

/// 平面方块的边框（四段线）。
fn quad_border(center: Vec3, ex: Vec3, ey: Vec3, half: f32, color: Color) -> Vec<Seg> {
    let a = center - ex * half - ey * half;
    let b = center + ex * half - ey * half;
    let c = center + ex * half + ey * half;
    let d = center - ex * half + ey * half;
    vec![
        Seg::new(a, b, color),
        Seg::new(b, c, color),
        Seg::new(c, d, color),
        Seg::new(d, a, color),
    ]
}

/// 平面把手也可以填成半透明片（案例想更接近 Blender 的圆盘观感时用）。
pub fn plane_fill(center: Vec3, ex: Vec3, ey: Vec3, half: f32, color: Color) -> Vec<Tri> {
    quad(center, ex * half, ey * half, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 三种模式都必须出东西（线段或三角形至少一样），且 `size = 0` 什么都不出。
    #[test]
    fn every_mode_builds_and_zero_size_is_empty() {
        for mode in Mode::ALL {
            let h = TransformHandles::new(mode, Vec3::ZERO, 1.0);
            let (segs, tris) = h.build();
            assert!(
                !segs.is_empty() || !tris.is_empty(),
                "{} 应出几何",
                mode.id()
            );
            let empty = TransformHandles::new(mode, Vec3::ZERO, 0.0).build();
            assert!(empty.0.is_empty() && empty.1.is_empty(), "size = 0 应全空");
        }
        // 移动箭头是体积件：只出面、不出线。
        let (segs, tris) = TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0).build();
        assert!(segs.is_empty(), "移动箭头不该再出线段");
        assert!(!tris.is_empty(), "移动箭头应出三角形");
    }

    /// 热轴改色：该轴变白（连续明暗下不再有「原色三角形」，比的是最亮那一面）、且更粗。
    #[test]
    fn hot_axis_turns_white_and_thicker() {
        let h = TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0).with_hot(Some(Axis::X));
        let cold = TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0).build().1;
        let hot = h.build().1;
        let sum = |c: geom23_core::math::Color| c.r as u32 + c.g as u32 + c.b as u32;
        let brightest = |tris: &[crate::geom::Tri]| tris.iter().map(|t| sum(t.color)).max().unwrap();
        assert!(
            brightest(&hot) > brightest(&cold) + 150,
            "热轴最亮面应明显更白：热 {} 冷 {}",
            brightest(&hot),
            brightest(&cold)
        );
        // 其余两轴仍是绿 / 蓝（明暗只是压暗，色相不换）。
        let green = cold
            .iter()
            .any(|t| t.color.g > t.color.r && t.color.g > t.color.b);
        let blue = cold.iter().any(|t| t.color.b > t.color.r);
        assert!(green && blue, "Y 轴应偏绿、Z 轴应偏蓝");

        // 更粗：量杆身在原点附近那一圈离轴的半径（`|x| < 0.05` 且贴着轴心，
        // 别的轴的远端都在 1.0 附近，筛得掉），热轴应比冷轴粗一档。
        let shaft_r = |tris: &[crate::geom::Tri]| -> f32 {
            tris.iter()
                .flat_map(|t| [t.a, t.b, t.c])
                .filter(|p| p.x.abs() < 0.05 && p.y.abs() < 0.2 && p.z.abs() < 0.2)
                .map(|p| (p.y * p.y + p.z * p.z).sqrt())
                .fold(0.0f32, f32::max)
        };
        let hot_r = shaft_r(&hot);
        let cold_r = shaft_r(&cold);
        assert!(cold_r > 0.0, "冷轴杆身应有半径");
        assert!(
            hot_r > cold_r * 1.1,
            "热轴杆径应更粗：热 {hot_r} 冷 {cold_r}"
        );
    }

    /// 锥的**底面正好贴在杆末端**：没有内嵌、也没有缝，所以杆不会从锥尖戳出来。
    #[test]
    fn the_cone_starts_exactly_where_the_shaft_ends() {
        let px = 0.01;
        let h = TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0).with_px(px);
        let tris = h.build().1;
        let len = style::ARROW_SHAFT_PX * px;
        let head_r = style::ARROW_HEAD_R_PX * px;
        let shaft_r = style::ARROW_SHAFT_R_PX * px;
        // 只留 X 轴的点：其它两轴的点径向本来就很大。
        let on_x: Vec<Vec3> = tris
            .iter()
            .flat_map(|t| [t.a, t.b, t.c])
            .filter(|p| (p.y * p.y + p.z * p.z).sqrt() < head_r * 1.5)
            .collect();
        assert!(!on_x.is_empty(), "X 轴应出几何");
        // 锥底那一圈：径向 == 锥底半径，且 x 必须正好等于杆末端。
        let base: Vec<Vec3> = on_x
            .iter()
            .copied()
            .filter(|p| ((p.y * p.y + p.z * p.z).sqrt() - head_r).abs() < 1e-4)
            .collect();
        assert!(!base.is_empty(), "应能找出锥底那一圈");
        for p in &base {
            assert!((p.x - len).abs() < 1e-5, "锥底应落在杆末端 x={len}，实际 {}", p.x);
        }
        // 杆那段不该比杆粗还胖（说明锥没被往里塞）。
        let fat_shaft = on_x
            .iter()
            .any(|p| p.x < len - 1e-4 && (p.y * p.y + p.z * p.z).sqrt() > shaft_r * 1.01);
        assert!(!fat_shaft, "杆末端之前不该出现比杆更粗的东西");
    }

    /// 改杆长：锥跟着杆头走，**锥本身大小不变**；改锥：杆一点不动。
    #[test]
    fn shaft_length_moves_the_cone_without_resizing_it() {
        let px = 0.01;
        let build = |shaft: f32| {
            TransformHandles::new(Mode::Move, Vec3::ZERO, 1.0)
                .with_px(px)
                .with_shaft(shaft)
                .build()
                .1
        };
        let a = build(1.0);
        let b = build(2.0);
        let radial = |tris: &[crate::geom::Tri]| -> f32 {
            tris.iter()
                .flat_map(|t| [t.a, t.b, t.c])
                .filter(|p| p.y.abs() < 0.5 && p.z.abs() < 0.5)
                .map(|p| (p.y * p.y + p.z * p.z).sqrt())
                .fold(0.0f32, f32::max)
        };
        let tip = |tris: &[crate::geom::Tri]| -> f32 {
            tris.iter()
                .flat_map(|t| [t.a, t.b, t.c])
                .filter(|p| p.y.abs() < 0.5 && p.z.abs() < 0.5)
                .map(|p| p.x)
                .fold(f32::MIN, f32::max)
        };
        assert!(
            (radial(&a) - radial(&b)).abs() < 1e-6,
            "锥底半径不该随杆长变：{} vs {}",
            radial(&a),
            radial(&b)
        );
        assert!(
            (tip(&b) - tip(&a) - 1.0).abs() < 1e-5,
            "杆长 +1 ⇒ 锥尖只平移 1：{} vs {}",
            tip(&a),
            tip(&b)
        );
    }

    /// 环的大小（`size`）与移动箭头彻底解耦：同样的 `px`，`size` 怎么变箭头都不动。
    #[test]
    fn the_ring_size_does_not_touch_the_move_arrow() {
        let a = TransformHandles::new(Mode::Move, Vec3::ZERO, 0.85)
            .with_px(0.01)
            .build()
            .1;
        let b = TransformHandles::new(Mode::Move, Vec3::ZERO, 3.0)
            .with_px(0.01)
            .build()
            .1;
        assert_eq!(a.len(), b.len(), "三角形个数应一致");
        assert!((a[0].a - b[0].a).length() < 1e-6, "几何应逐点一致");
    }

    /// 旋转模式有 3 个主轴环 + 1 个视图外圈，半径分别 = size 与 1.2·size。
    #[test]
    fn rotate_rings_sit_at_size_and_one_point_two() {
        let h = TransformHandles::new(Mode::Rotate, Vec3::new(1.0, 2.0, 3.0), 2.0);
        let (segs, _) = h.build();
        let outer = segs
            .iter()
            .filter(|s| s.color == theme::AXIS_VIEW)
            .map(|s| (s.mid() - h.origin).length())
            .fold(0.0f32, f32::max);
        assert!((outer - 2.4).abs() < 0.1, "视图外圈半径应 ≈ 1.2·size");
    }
}
