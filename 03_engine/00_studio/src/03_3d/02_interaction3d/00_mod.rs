// 代码风格鸿蒙化
// USD 未涉及：三维交互层（视口导航 / 拾取 / 变换把手），坐标一律走 V3 契约（右手系、Y 上）。
//! 三维交互与编辑层（迁自 V2 `02_engine/3d` 的 `nav` / `input` / `handle`）。
//!
//! # 文件
//!
//! | 文件 | 是什么（V2 来处） |
//! | --- | --- |
//! | **删除**（原 `01_nav.rs`） | 相机导航补充：轨道相机**平移** [`nav::pan`]（V2 `nav/pan.rs` 的 `panOffset`；旋转 / 推拉由 SDK `geom23_scene3d::orbit::Orbit` 原生提供）；薄壳已内联为下方 `pub mod nav`，调用路径不变 |
//! | `02_pick.rs` | 视口针孔相机 [`pick::ViewCamera`]：屏幕 → 世界射线、世界 → 屏幕投影、**点选实体** [`pick::pick_entity`]、实体世界包围盒 [`pick::entity_bounds`]（V2 `input/picking.rs` + `handle/geometry.rs`） |
//! | `03_gizmo.rs` | 三维变换把手 [`gizmo::Selection3d`]：选中实体 → 蓝色包围盒 + 三轴把手（X 红 / Y 绿 / Z 蓝），模式 `Move / Rotate / Scale`，按轴拖动改实体变换（V2 `handle/{pick,edit,style}`；几何折成屏幕投影线，落笔进像素目标） |
//! | `04_lamp.rs` | 灯光把手 [`lamp::LightHandles`] / [`lamp::LampShape`]：UsdLux 六种灯（`Distant / Sphere / Rect / Disk / Cylinder / Dome` + `Shaping` 锥）的屏幕把手 + 拾取 + 拖光源点（迁自 V2 `handle/lamp.rs` + `handle/geometry.rs`，按 V3 `Model` 口径） |
//! | `05_blender_gizmo.rs` | Blender 5.3.1 口径变换把手 [`blender_gizmo`]：轴箭头 / 平面块 / 视向把手 + 射线 1:1 变换增量，物体模式与编辑模式共用 |
//! | [`paint`] | 屏幕叠加绘制原语 [`Painter`]（V2 `paint` 场景管线由 V3 `03_3d/01_renderer` 替代；像素落笔归 `geom23_image::overlay`，这里只再导出） |
//!
//! # 分工边界
//!
//! - 引擎仍只依赖 `01_geom23` SDK（`geom23_scene3d::Orbit` 做轨道相机）；渲染器场景重建走
//!   `StageRuntime::sync_model`（`Model::{translate_entity, rotate_entity, scale_entity_axis}`）。
//! - 多相机 rig：`StageRuntime::cycle_camera` 循环 `Model` 里的相机并把机位摆到声明位置；
//!   活动摄像机导航走 [`camera_gesture`]：**Alt + 左键拖动 = 平移，Alt + 右键拖动 = 旋转，滚轮 = 推进拉远**；
//!   未按住 Alt 时沿用兼容口径（右键 / 中键拖动 = 平移，Shift + 左键拖动 = 平移，左键拖动空白 = 旋转）。

use geom23_contracts::input::PointerButton;

/// 活动摄像机导航手势（Alt + 鼠标键；滚轮推拉由 `Orbit::dolly` 直接处理）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraGesture {
    /// Alt + 左键拖动：平移轨道相机目标点（内容跟手）。
    Pan,
    /// Alt + 右键拖动：绕目标旋转。
    Rotate,
}

/// 判定本次按下是否由活动摄像机接管（全仓一份口径，三维主视口与 Showcase 槽位共用）。
///
/// - `Alt + 左键`（或 `Alt + 中键`）→ [`CameraGesture::Pan`]；
/// - `Alt + 右键` → [`CameraGesture::Rotate`]；
/// - 未按 Alt → `None`，由调用方沿用既有兼容口径（点选 / 把手 / 右键平移）。
#[inline]
pub fn camera_gesture(button: PointerButton, alt_held: bool) -> Option<CameraGesture> {
    if !alt_held {
        return None;
    }
    match button {
        PointerButton::Primary | PointerButton::Middle => Some(CameraGesture::Pan),
        PointerButton::Secondary => Some(CameraGesture::Rotate),
        _ => None,
    }
}

/// 三维视口轨道相机平移（转调 SDK `geom23_scene3d::orbit::Orbit::pan`，全仓一份实现）。
pub mod nav {
    use geom23_scene3d::orbit::Orbit;

    /// 屏幕拖动 `(dx_pt, dy_pt)` → 平移轨道相机目标点：内容跟手（右拖内容右移、下拖内容下移）。
    ///
    /// 实现见 [`Orbit::pan`]；`width` / `height` 是视口逻辑画幅（像素），`orbit.fov_deg` 是水平视场角（度）。
    pub fn pan(orbit: &mut Orbit, dx_pt: f64, dy_pt: f64, width: f64, height: f64) -> bool {
        orbit.pan(dx_pt, dy_pt, width, height)
    }
}

#[path = "02_pick.rs"]
pub mod pick;
#[path = "03_gizmo.rs"]
pub mod gizmo;
#[path = "04_lamp.rs"]
pub mod lamp;
#[path = "05_blender_gizmo.rs"]
pub mod blender_gizmo;

/// 屏幕叠加绘制器（`geom23_image::overlay::{Painter, Stroke}` 原样再导出）。
pub mod paint {
    pub use geom23_image::overlay::{Painter, Stroke};
}

pub use blender_gizmo::{GizmoFrame, XformDelta, XformDrag, XformHandle};
pub use gizmo::{Axis, GizmoMode, Selection3d};
pub use lamp::{LampHandles, LampShape, LightHandles};
pub use paint::{Painter, Stroke};
pub use pick::{EntityPick, ViewCamera};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_left_pans_and_alt_right_rotates() {
        assert_eq!(
            camera_gesture(PointerButton::Primary, true),
            Some(CameraGesture::Pan)
        );
        assert_eq!(
            camera_gesture(PointerButton::Secondary, true),
            Some(CameraGesture::Rotate)
        );
        assert_eq!(
            camera_gesture(PointerButton::Middle, true),
            Some(CameraGesture::Pan)
        );
    }

    #[test]
    fn without_alt_camera_does_not_take_over() {
        for button in [
            PointerButton::Primary,
            PointerButton::Secondary,
            PointerButton::Middle,
            PointerButton::None,
        ] {
            assert_eq!(camera_gesture(button, false), None);
        }
    }
}
