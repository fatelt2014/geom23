// 代码风格鸿蒙化
// USD 未涉及：轨道相机控制器只做机位参数与显式相机变换，不读写 USD。
//! 轨道相机控制器：绕 `target` 旋转 / 推拉的观察机位。
//!
//! 位置公式：`target + distance · (cos(pitch)·sin(yaw), sin(pitch), cos(pitch)·cos(yaw))`，
//! 即 `yaw = 0, pitch = 10.5°, distance = 11.5` 时机位落在 `(0, 2.1, 11.3)`（正前方略抬高）。

use geom23_contracts::base::{Point3D, Vector3};
use geom23_math::mat::{length, normalize};

/// 轨道相机距目标的最小距离（米）。
pub const MIN_DISTANCE: f64 = 1.2;
/// 轨道相机距目标的最大距离（米）。
pub const MAX_DISTANCE: f64 = 40.0;
/// 拖 1 pt 转多少度（俯仰 / 偏航同一刻度）。
pub const ROTATE_DEG_PER_PT: f64 = 0.3;
/// 每格滚轮的距离倍率（正向上滚 = 推近）。
pub const DOLLY_STEP: f64 = 0.9;
/// 俯仰角上限（±度；不让机位翻到头顶正上方导致 up 退化）。
pub const PITCH_LIMIT_DEG: f64 = 85.0;

/// 轨道相机：绕 `target` 转的机位。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    /// 观察目标点。
    pub target: Point3D,
    /// 距目标的距离（米）。
    pub distance: f64,
    /// 水平角（度；0 = 从 +Z 侧看，朝 +X 增大）。
    pub yaw_deg: f64,
    /// 仰角（度；正 = 从上方往下看）。
    pub pitch_deg: f64,
    /// 水平视场角（度）。
    pub fov_deg: f64,
}

impl Orbit {
    /// 直接指定轨道参数（俯仰夹在 ±[`PITCH_LIMIT_DEG`]，距离夹在
    /// [`MIN_DISTANCE`, `MAX_DISTANCE`]，偏航折回 `(-180, 180]`）。
    #[must_use]
    pub fn new(target: Point3D, distance: f64, yaw_deg: f64, pitch_deg: f64, fov_deg: f64) -> Self {
        Self {
            target,
            distance: distance.clamp(MIN_DISTANCE, MAX_DISTANCE),
            yaw_deg: wrap_deg(yaw_deg),
            pitch_deg: pitch_deg.clamp(-PITCH_LIMIT_DEG, PITCH_LIMIT_DEG),
            fov_deg,
        }
    }

    /// 由「机位 + 看向点 + 水平视场角」反推轨道参数（看相机所在的观测方向）。
    #[must_use]
    pub fn from_eye(eye: Point3D, target: Point3D, fov_deg: f64) -> Self {
        let offset = Vector3 {
            x: eye.x - target.x,
            y: eye.y - target.y,
            z: eye.z - target.z,
        };
        let distance = length(offset).max(1.0e-6);
        let pitch_deg = (offset.y / distance).clamp(-1.0, 1.0).asin().to_degrees();
        let yaw_deg = offset.x.atan2(offset.z).to_degrees();
        Self {
            target,
            distance,
            yaw_deg: wrap_deg(yaw_deg),
            pitch_deg,
            fov_deg,
        }
    }

    /// 当前机位（世界坐标，米）。
    #[must_use]
    pub fn position(&self) -> Point3D {
        let yaw = self.yaw_deg.to_radians();
        let pitch = self.pitch_deg.to_radians();
        let flat = pitch.cos() * self.distance;
        Point3D {
            x: self.target.x + flat * yaw.sin(),
            y: self.target.y + pitch.sin() * self.distance,
            z: self.target.z + flat * yaw.cos(),
        }
    }

    /// 当前前向（机位指向目标，已归一）；机位与目标重合返回 `None`。
    #[must_use]
    pub fn forward(&self) -> Option<Vector3> {
        let eye = self.position();
        normalize(Vector3 {
            x: self.target.x - eye.x,
            y: self.target.y - eye.y,
            z: self.target.z - eye.z,
        })
    }

    /// 左键拖动：`dx_pt` 向右为正、`dy_pt` 向下为正（逻辑像素），拖动 1 pt 转
    /// [`ROTATE_DEG_PER_PT`] 度；俯仰夹在 ±[`PITCH_LIMIT_DEG`]。
    pub fn rotate(&mut self, dx_pt: f64, dy_pt: f64) {
        self.yaw_deg = wrap_deg(self.yaw_deg - dx_pt * ROTATE_DEG_PER_PT);
        self.pitch_deg =
            (self.pitch_deg + dy_pt * ROTATE_DEG_PER_PT).clamp(-PITCH_LIMIT_DEG, PITCH_LIMIT_DEG);
    }

    /// 滚轮推拉：`notches` 为正向上滚（推近），距离乘 `DOLLY_STEP^notches` 并夹在
    /// `[MIN_DISTANCE, MAX_DISTANCE]`；距离真的变了返回 `true`（到边界返回 `false`）。
    pub fn dolly(&mut self, notches: f64) -> bool {
        let before = self.distance;
        self.distance =
            (self.distance * DOLLY_STEP.powf(notches)).clamp(MIN_DISTANCE, MAX_DISTANCE);
        (self.distance - before).abs() > 1.0e-12
    }
    /// 轨道相机平移：把屏幕拖动 `(dx_pt, dy_pt)`（逻辑像素，右 / 下为正）折成世界平移量改
    /// [`Orbit::target`]，内容跟手（右拖内容右移、下拖内容下移）。
    ///
    /// 每像素世界长度 = `2 · distance · tan(fov / 2) / width`，沿相机右 / 上方向反向移目标点
    ///（右方向 `(cos yaw, 0, −sin yaw)`，上方向 `(−sin pitch·sin yaw, cos pitch, −sin pitch·cos yaw)`）。
    /// 参数非有限、视口宽高 ≤ 0 或距离 ≤ 0 时不改机位并返回 `false`。
    pub fn pan(&mut self, dx_pt: f64, dy_pt: f64, width: f64, height: f64) -> bool {
        if !(dx_pt.is_finite() && dy_pt.is_finite() && width.is_finite() && height.is_finite())
            || width <= 0.0
            || height <= 0.0
            || self.distance <= 0.0
        {
            return false;
        }
        let yaw = self.yaw_deg.to_radians();
        let pitch = self.pitch_deg.to_radians();
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let right = [cy, 0.0, -sy];
        let up = [-sp * sy, cp, -sp * cy];
        let tan_x = (self.fov_deg.to_radians() * 0.5).tan();
        let world_per_px = 2.0 * self.distance * tan_x / width;
        if !world_per_px.is_finite() || world_per_px <= 0.0 {
            return false;
        }
        let shift_x = dx_pt * world_per_px;
        let shift_y = dy_pt * world_per_px;
        self.target.x += -right[0] * shift_x + up[0] * shift_y;
        self.target.y += -right[1] * shift_x + up[1] * shift_y;
        self.target.z += -right[2] * shift_x + up[2] * shift_y;
        true
    }
}

/// 把角度折回 `(-180, 180]`。
fn wrap_deg(deg: f64) -> f64 {
    let mut value = deg % 360.0;
    if value > 180.0 {
        value -= 360.0;
    } else if value <= -180.0 {
        value += 360.0;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    #[test]
    fn from_eye_round_trips_through_position() {
        let eye = point(2.0, 6.0, 10.0);
        let orbit = Orbit::from_eye(eye, point(0.0, 0.0, 0.0), 60.0);
        let back = orbit.position();
        assert!((back.x - eye.x).abs() < 1e-9);
        assert!((back.y - eye.y).abs() < 1e-9);
        assert!((back.z - eye.z).abs() < 1e-9);
        let forward = orbit.forward().expect("前向有定义");
        assert!(forward.y < 0.0, "从上往下看：{forward:?}");
    }

    #[test]
    fn rotate_and_dolly_clamp_to_limits() {
        let mut orbit = Orbit::from_eye(point(0.0, 2.1, 11.3), point(0.0, 0.0, 0.0), 60.0);
        orbit.rotate(30.0, 0.0);
        assert!((orbit.yaw_deg + 9.0).abs() < 1e-6);
        orbit.rotate(0.0, 10_000.0);
        assert!((orbit.pitch_deg - PITCH_LIMIT_DEG).abs() < 1e-6);
        assert!(orbit.dolly(1.0));
        assert!(orbit.dolly(10_000.0));
        assert!((orbit.distance - MIN_DISTANCE).abs() < 1e-9);
        assert!(!orbit.dolly(1.0));
        assert!(orbit.dolly(-10_000.0));
        assert!((orbit.distance - MAX_DISTANCE).abs() < 1e-9);
    }

    #[test]
    fn pan_moves_target_along_camera_right_and_up() {
        let mut orbit = Orbit::new(Point3D { x: 0.0, y: 0.0, z: 0.0 }, 10.0, 0.0, 0.0, 60.0);
        assert!(orbit.pan(100.0, 0.0, 1000.0, 500.0));
        assert!(orbit.target.x < -0.5, "右拖目标应左移：{}", orbit.target.x);
        assert!(orbit.target.y.abs() < 1e-9);
        let before = orbit.target.y;
        assert!(orbit.pan(0.0, 100.0, 1000.0, 500.0));
        assert!(orbit.target.y > before + 0.5, "下拖目标应上移：{}", orbit.target.y);
        assert!(!orbit.pan(1.0, 1.0, 0.0, 0.0), "零视口不动");
    }
}