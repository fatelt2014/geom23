// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Blender 5.3.1 默认主题（Dark）里与 3D 视口把手有关的全部取值。
//! 参数和返回：只有常量，没有函数（除了把 hex 转成 [`Color`] 的两个 `const fn`）。
//! 一般用法：把手模块一律从这里取色与像素尺寸，**不在把手代码里写死 rgb**。
//! 用在案例：`03_geom23_demo` 下所有案例的 3D 视口。
//! 数据源（逐条可查，改色必须改这里并同步注释里的行）：
//! - `D:\Blender\blender-5.3.1\release\datafiles\userdef\userdef_default_theme.c`
//!   · `.space_view3d`（约 360–430 行）：`back / grid / wire / wire_edit / select / lamp / active /
//!     transform / vertex / vertex_select / edge / edge_select / edge_mode_select / face /
//!     face_select / face_mode_select / editmesh_active / vertex_size / edge_width /
//!     outline_width / obcenter_dia / facedot_size`
//!   · `.tui`（约 262–269 行）：`xaxis / yaxis / zaxis / waxis / gizmo_hi / gizmo_primary /
//!     gizmo_secondary / gizmo_view_align`
//! - `D:\Blender\blender-5.3.1\source\blender\editors\transform\transform_gizmo.hh`
//!   第 39 行：`#define GIZMO_AXIS_LINE_WIDTH 2.0f`。
//! - `D:\Blender\blender-5.3.1\source\blender\editors\transform\transform_gizmo_3d.cc`
//!   第 1374 行：`#define MAN_AXIS_SCALE_PLANE_SCALE 0.7f`；第 1534 行：高亮线宽 = 基础线宽 + 1。
//! 边界：这里只放「样式常量」。几何怎么摆、怎么投影、怎么上屏由同级模块负责。

use geom23_core::math::Color;

// ───────────────────────── 坐标轴（`.tui` 段） ─────────────────────────
//
// 轴色与把手色已搬去 `style.rs`（把手可调参数的唯一落点），这里只把它们再导出一份：
// 老代码写 `theme::AXIS_X` 照旧能用，但**改色请去 `style.rs`**。

pub use crate::style::{
    AXIS_VIEW, AXIS_X, AXIS_Y, AXIS_Z, GIZMO_HI, GIZMO_PRIMARY, LINE_WIDTH_HOT_ADD_PX,
    LINE_WIDTH_PX,
};

/// 把手次色：`gizmo_secondary` = `#63FFFF`。
/// （只在多轴同时高亮的场合用，参数表在 `style.rs` 里没列，缺了再加。）
pub const GIZMO_SECONDARY: Color = Color::from_hex(0x63FFFF);

// ───────────────────────── 物体（`.space_view3d` 段） ─────────────────────────

/// 选中物体的描边色：`select` = `#ED5700`。
pub const SELECT: Color = Color::from_hex(0xED5700);
/// 活动物体（唯一那个）的描边色：`active` = `#FFA028`。
pub const ACTIVE: Color = Color::from_hex(0xFFA028);
/// 变换把手本体在「无轴」状态下用 `transform` = `#FFFFFF`（与 `select` 区分）。
pub const TRANSFORM: Color = Color::from_hex(0xFFFFFF);
/// 未选中物体的线框：`wire` = `#000000`（Blender 默认是纯黑，不是灰）。
pub const WIRE: Color = Color::from_hex(0x000000);
/// 编辑模式未选中线框：`wire_edit` = `#000000`。
pub const WIRE_EDIT: Color = Color::from_hex(0x000000);
/// 灯光物体外观：`lamp` = `#00000050`（黑，约 31% 不透明）。
pub const LAMP: Color = Color::rgba(0x00, 0x00, 0x00, 0x50);

// ───────────────────────── 编辑模式点 / 线 / 面 ─────────────────────────

/// 顶点（未选中）：`vertex` = `#000000`。
pub const VERTEX: Color = Color::from_hex(0x000000);
/// 顶点（选中）：`vertex_select` = `#FF7A00`。
pub const VERTEX_SELECT: Color = Color::from_hex(0xFF7A00);
/// 边（未选中）：`edge` = `#000000`。
pub const EDGE: Color = Color::from_hex(0x000000);
/// 边（选中）：`edge_select` = `#FF9900`。
pub const EDGE_SELECT: Color = Color::from_hex(0xFF9900);
/// 边（边的整条模式被选中）：`edge_mode_select` = `#FFD800`。
pub const EDGE_MODE_SELECT: Color = Color::from_hex(0xFFD800);
/// 面（未选中）：`face` = `#FFFFFF02`（几乎全透明，只在 X-Ray 下有观感）。
pub const FACE: Color = Color::rgba(0xFF, 0xFF, 0xFF, 0x02);
/// 面（选中）：`face_select` = `#FFA30033`。
pub const FACE_SELECT: Color = Color::rgba(0xFF, 0xA3, 0x00, 0x33);
/// 面（面的整块模式被选中）：`face_mode_select` = `#FFB70033`。
pub const FACE_MODE_SELECT: Color = Color::rgba(0xFF, 0xB7, 0x00, 0x33);
/// 编辑模式活动元素的外扩高亮：`editmesh_active` = `#FFFFFF33`。
pub const EDITMESH_ACTIVE: Color = Color::rgba(0xFF, 0xFF, 0xFF, 0x33);

// ───────────────────────── 像素尺寸 ─────────────────────────

/// **所有 AABB 线框通用的外扩像素**：物体包围盒、选中盒、任何 `box_edges` 出来的方框。
///
/// 这是 AABB 的显示口径，不是把手专有：`0` = 原始大小（正好套住物体）；填了数就每边往外撑这么多像素。
/// 屏幕恒定（推远推近看着一样松）。外扩后的盒子仍然只比物体大一圈，不会盖住物体的边线。
pub const AABB_MARGIN_PX: f32 = 12.0;

/// 选中物体**画不画 AABB 线框**。**默认不画**——Blender 的选中态是橙色轮廓 + 原点圆点，
/// 没有包围盒；这个盒子只是排查包围盒对不对时开的观察窗。
pub const SELECT_BOX: bool = false;

/// 选中物体的**原点圆点**半径（像素）：Blender 那个小橙点，屏幕恒定。
pub const ORIGIN_DOT_PX: f32 = 3.5;

// 把手线宽与缩放平面系数也搬去 `style.rs`，这里只做转出口。
pub use crate::style::SCALE_PLANE_SCALE;
/// 编辑模式顶点方块边长：`vertex_size` = 3 px。
pub const VERTEX_SIZE_PX: f32 = 3.0;
/// 编辑模式边线宽：`edge_width` = 1 px。
pub const EDGE_WIDTH_PX: f32 = 1.0;
/// 面心点边长：`facedot_size` = 3 px。
pub const FACEDOT_SIZE_PX: f32 = 3.0;
/// 物体原点圆点直径：`obcenter_dia` = 6 px。
pub const OB_CENTER_DIA_PX: f32 = 6.0;
/// 选中描边宽度：**8**（用户定；和上一版同一个单位口径，写到渲染里是物理像素）。
///
/// 单位说明：公式 `p' = p + n · width · world_per_pixel(视口高)` 里的视口高是**物理像素**，
/// 所以这个数落到渲染时是「物理像素」。本机 dpi=200% 时 8 物理像素 ≈ 4 pt 视觉宽。
pub const OUTLINE_WIDTH_PX: f32 = 8.0;

/// 把 `select`/`active` 换算成描边该用的那一个：活动物体取 `active`，其余选中取 `select`。
pub const fn outline_color(active: bool) -> Color {
    if active { ACTIVE } else { SELECT }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 钉住「色板就是 Blender 默认主题」：抽查三条最容易被人手滑改掉的。
    #[test]
    fn palette_matches_blender_default_theme() {
        assert_eq!(AXIS_X.r, 0xFF);
        assert_eq!(AXIS_X.g, 0x33);
        assert_eq!(AXIS_X.b, 0x52);
        assert_eq!(SELECT.r, 0xED);
        assert_eq!(ACTIVE.b, 0x28);
        assert_eq!(VERTEX_SELECT.g, 0x7A);
        // `face_select` 的 alpha 是 0x33：半透明是 Blender 的设定，不是笔误。
        assert!(FACE_SELECT.a > 0x30 && FACE_SELECT.a < 0x36);
    }

    /// 线宽与活动物体取色的两条换算。
    #[test]
    fn widths_follow_the_theme_macros() {
        assert!((LINE_WIDTH_PX - 2.0).abs() < f32::EPSILON);
        assert!((LINE_WIDTH_PX + LINE_WIDTH_HOT_ADD_PX - 3.0).abs() < f32::EPSILON);
        assert_eq!(outline_color(true), ACTIVE);
        assert_eq!(outline_color(false), SELECT);
    }
}
