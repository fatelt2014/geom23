// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::02_camera` —— 相机：位置朝向 → `view_projection`，相机不进 `stamp`。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §11。
//!
//! 是什么：**机位**（eye / target / up）→ SDK 的相机。本段只决定「相机摆在哪、朝哪」，
//!   投影矩阵、近远平面、`view_projection` 的乘法一行都不重写——那些是 `geom23_render::Camera`
//!   的事（相机是渲染输入，不是缓存项）。
//! 参数和返回：[`Shot`] 是机位；`Shot::camera(aspect)` 交 SDK 相机；`view_projection(aspect)` 交矩阵；
//!   `Shot::orbit_of(..)` 按「绕 target 的球坐标（度）」摆机位；`yaw_pitch()` / `distance()` 反向读。
//! 一般用法：场景持有 `Shot`，每帧 `shot.camera(vw / vh)` 拼进渲染计划。
//! 边界：不做拾取、不做轨道手柄、不吃鼠标事件（那些在交互壳里）；不持有渲染器、不持有窗口。

use geom23_core::math::{Mat4, Vec3};
use geom23_render::Camera;

mod rig;
pub use rig::{Drag, Rig, RigParams, DEFAULT_TURN_DEG, DEFAULT_WHEEL_STEP};

/// USD规范要求：世界 `upAxis = "Z"`（规范 §27.1），本仓的机位一律以 `+Z` 为世界 up。
pub const UP: Vec3 = Vec3::Z;

/// 一个机位：眼睛位置 + 看向的点 + 上方向。
///
/// USD规范要求：相机自身局部 `−Z` 为视线、`+Y` 为上、`+X` 为右；世界 up 恒为 `+Z`（规范 §11 / §27.1）。
/// 这里 `up` 是给相机局部 `+Y` 的提示（常规机位取世界 `+Z`，俯仰使视线与 `+Z` 共线时须另取不共线向量）；
/// 视线方向由 `eye → target` 给出，等价于相机局部 `−Z`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// 眼睛位置（米）。
    pub eye: Vec3,
    /// 看向的世界点（米）。
    pub target: Vec3,
    /// 世界 up。
    pub up: Vec3,
}

impl Shot {
    /// 直接给眼睛与看向点，`up` 取世界 `+Z`。
    pub fn new(eye: Vec3, target: Vec3) -> Self {
        Self {
            eye,
            target,
            up: UP,
        }
    }

    /// 按「绕 `target` 的球坐标」摆机位：`yaw` 绕世界 `+Z`，`pitch` 抬升，都为角度。
    ///
    /// `eye = target + d · (cos pitch·cos yaw, cos pitch·sin yaw, sin pitch)`——
    /// 与 `OrbitController` 的口径一致，改口径只改这一行。
    pub fn orbit_of(target: Vec3, distance: f32, yaw_deg: f32, pitch_deg: f32) -> Self {
        let yaw = yaw_deg.to_radians();
        let pitch = pitch_deg.to_radians();
        let (cp, sp) = (pitch.cos(), pitch.sin());
        let eye = target
            + Vec3::new(yaw.cos() * cp, yaw.sin() * cp, sp) * distance.max(1e-3);
        Self::new(eye, target)
    }

    /// 交 SDK 相机（投影与乘法的唯一实现都在 `geom23_render::Camera`）。
    pub fn camera(&self, aspect: f32) -> Camera {
        Camera::from_eye_target(self.eye, self.target, self.up, aspect)
    }

    /// 交 `view_projection` 矩阵（相机进渲染器的唯一出口）。
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        *self.camera(aspect).view_projection()
    }

    /// 眼睛到看向点的距离（米）。把手半径、剔除半径这类「按机位缩放」的量读它。
    pub fn distance(&self) -> f32 {
        self.eye.distance(self.target)
    }

    /// 反向读球坐标：`(yaw 度, pitch 度)`；相机贴在 target 上时返回 `(0, 0)`。
    pub fn yaw_pitch(&self) -> (f32, f32) {
        let d = self.eye - self.target;
        let dist = d.length();
        if !(dist > 1e-6) {
            return (0.0, 0.0);
        }
        let pitch = (d.z / dist).clamp(-1.0, 1.0).asin().to_degrees();
        let yaw = d.y.atan2(d.x).to_degrees();
        (yaw, pitch)
    }

    /// 绕 target 转一点（度）：交互壳拖鼠标就调它，几何与矩阵不用重建。
    pub fn orbit(&mut self, d_yaw_deg: f32, d_pitch_deg: f32) {
        let (yaw, pitch) = self.yaw_pitch();
        // 俯仰收在 ±89°，避免与 up 共线后 `look_at` 退化。
        let pitch = (pitch + d_pitch_deg).clamp(-89.0, 89.0);
        let next = Self::orbit_of(self.target, self.distance(), yaw + d_yaw_deg, pitch);
        self.eye = next.eye;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_of_lands_at_the_requested_distance() {
        let shot = Shot::orbit_of(Vec3::new(0.0, 0.0, 0.5), 4.0, 40.0, 20.0);

        assert!((shot.distance() - 4.0).abs() < 1e-4, "距离由 construction 定死");
        assert!(shot.eye.z > 0.5, "20° 抬升：眼睛要高于看向点");
    }

    #[test]
    fn yaw_pitch_reads_back_what_orbit_of_wrote() {
        let (yaw, pitch) = (37.0_f32, 18.0_f32);
        let shot = Shot::orbit_of(Vec3::ZERO, 3.0, yaw, pitch);
        let (got_yaw, got_pitch) = shot.yaw_pitch();

        assert!((got_yaw - yaw).abs() < 1e-3, "yaw {got_yaw} != {yaw}");
        assert!((got_pitch - pitch).abs() < 1e-3, "pitch {got_pitch} != {pitch}");
    }

    #[test]
    fn view_projection_is_finite_and_not_identity() {
        let shot = Shot::orbit_of(Vec3::new(0.0, 0.0, 0.5), 4.0, 0.0, 15.0);
        let m = shot.view_projection(16.0 / 9.0);

        for c in m.cols {
            for v in c {
                assert!(v.is_finite(), "矩阵不能出现 NaN / inf");
            }
        }
        assert_ne!(m, Mat4::IDENTITY, "机位一摆，矩阵就不该是单位阵");
    }

    #[test]
    fn orbit_keeps_the_distance_and_clamps_pitch() {
        let mut shot = Shot::orbit_of(Vec3::ZERO, 2.0, 0.0, 0.0);
        shot.orbit(0.0, 500.0);

        assert!((shot.distance() - 2.0).abs() < 1e-4, "转动不改距离");
        let (_, pitch) = shot.yaw_pitch();
        assert!(pitch <= 89.0 + 1e-3, "俯仰要收在 ±89°：{pitch}");
    }
}
