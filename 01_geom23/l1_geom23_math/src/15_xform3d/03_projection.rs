//! 相机与投影矩阵（三维变换的配套件）。
//!
//! 口径（`00_doc/00_契约.md` §2.1）：右手、Y 上、**相机看向 −Z**、`fov` 以角度制暴露。
//! 坐标系是行向量左乘，因此 `view` 的行就是相机的三个轴，`projection` 把场景压到 NDC `[-1, 1]`。

use geom23_contracts::base::{Point3D, Vector3};

use crate::mat::{cross, dot, length, normalize, Mat4, DEG_TO_RAD};

/// 相机基：位置 + 右/上/前三个单位正交轴。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraBasis {
    /// 相机位置。
    pub eye: Point3D,
    /// 右方向（相机 +X）。
    pub right: Vector3,
    /// 上方向（相机 +Y）。
    pub up: Vector3,
    /// 视线方向（相机 −Z）。
    pub forward: Vector3,
}

/// 构造相机基；`eye == target` 或 `up` 与视线共线时返回 `None`。
pub fn camera_basis(eye: Point3D, target: Point3D, up: Vector3) -> Option<CameraBasis> {
    let forward = normalize(Vector3 {
        x: target.x - eye.x,
        y: target.y - eye.y,
        z: target.z - eye.z,
    })?;
    let right = normalize(cross(forward, up))?;
    let true_up = cross(right, forward);
    Some(CameraBasis {
        eye,
        right,
        up: true_up,
        forward,
    })
}

/// 视图矩阵（世界 → 相机）：行即相机轴，平移行取 `-eye·axis`。
pub fn look_at(eye: Point3D, target: Point3D, up: Vector3) -> Option<Mat4> {
    let basis = camera_basis(eye, target, up)?;
    let back = Vector3 {
        x: -basis.forward.x,
        y: -basis.forward.y,
        z: -basis.forward.z,
    };
    let eye_v = Vector3 {
        x: basis.eye.x,
        y: basis.eye.y,
        z: basis.eye.z,
    };
    Some(Mat4::from_rows([
        [basis.right.x, basis.right.y, basis.right.z, 0.0],
        [basis.up.x, basis.up.y, basis.up.z, 0.0],
        [back.x, back.y, back.z, 0.0],
        [
            -dot(eye_v, basis.right),
            -dot(eye_v, basis.up),
            -dot(eye_v, back),
            1.0,
        ],
    ]))
}

/// 透视投影（水平 fov、角度制）；`aspect = 宽/高`。
///
/// 非法入参（`fov ∉ (0, 180)`、`aspect <= 0`、`near <= 0`、`far <= near`）返回 `None`，
/// 不静默产出坏矩阵。
pub fn perspective(horizontal_fov_deg: f64, aspect: f64, near: f64, far: f64) -> Option<Mat4> {
    if horizontal_fov_deg <= 0.0
        || horizontal_fov_deg >= 180.0
        || aspect <= 0.0
        || near <= 0.0
        || far <= near
    {
        return None;
    }
    let f = 1.0 / (horizontal_fov_deg * DEG_TO_RAD * 0.5).tan();
    let depth = near - far;
    Some(Mat4::from_rows([
        [f, 0.0, 0.0, 0.0],
        [0.0, f * aspect, 0.0, 0.0],
        [0.0, 0.0, (far + near) / depth, -1.0],
        [0.0, 0.0, 2.0 * far * near / depth, 0.0],
    ]))
}

/// 正交投影（宽高按世界单位，相机看向 −Z）。
pub fn orthographic(width: f64, height: f64, near: f64, far: f64) -> Option<Mat4> {
    if width <= 0.0 || height <= 0.0 || far <= near {
        return None;
    }
    let span = far - near;
    Some(Mat4::from_rows([
        [2.0 / width, 0.0, 0.0, 0.0],
        [0.0, 2.0 / height, 0.0, 0.0],
        [0.0, 0.0, -2.0 / span, 0.0],
        [0.0, 0.0, -(near + far) / span, 1.0],
    ]))
}

/// 视图 × 投影。
pub fn view_projection(view: &Mat4, projection: &Mat4) -> Mat4 {
    view.mul(projection)
}

/// 从垂直 fov 换算水平 fov（Houdini / usdview 常见对接口径）。
pub fn vertical_to_horizontal_fov(vertical_fov_deg: f64, aspect: f64) -> Option<f64> {
    if aspect <= 0.0 || !(vertical_fov_deg > 0.0 && vertical_fov_deg < 180.0) {
        return None;
    }
    let half_v = vertical_fov_deg * DEG_TO_RAD * 0.5;
    Some(2.0 * (half_v.tan() * aspect).atan() / DEG_TO_RAD)
}

/// 相机到目标的距离（做 LOD 与景深时常用）。
pub fn distance_to(eye: Point3D, target: Point3D) -> f64 {
    length(Vector3 {
        x: target.x - eye.x,
        y: target.y - eye.y,
        z: target.z - eye.z,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::approx_eq;

    fn p(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    fn v(x: f64, y: f64, z: f64) -> Vector3 {
        Vector3 { x, y, z }
    }

    #[test]
    fn look_at_puts_eye_at_origin_looking_down_neg_z() {
        let view = look_at(p(0.0, 0.0, 5.0), p(0.0, 0.0, 0.0), v(0.0, 1.0, 0.0)).unwrap();
        let at_eye = view.mul_point(p(0.0, 0.0, 5.0));
        assert!(approx_eq(at_eye.x, 0.0) && approx_eq(at_eye.y, 0.0) && approx_eq(at_eye.z, 0.0));

        let in_front = view.mul_point(p(0.0, 0.0, 0.0));
        assert!(
            approx_eq(in_front.z, -5.0),
            "相机前方必须是 -Z，z = {}",
            in_front.z
        );
        assert!(look_at(p(0.0, 0.0, 0.0), p(0.0, 0.0, 0.0), v(0.0, 1.0, 0.0)).is_none());
    }

    #[test]
    fn perspective_maps_near_and_far_to_ndc() {
        let proj = perspective(60.0, 16.0 / 9.0, 0.1, 100.0).unwrap();
        let near = proj.mul_point(p(0.0, 0.0, -0.1));
        let far = proj.mul_point(p(0.0, 0.0, -100.0));
        assert!(approx_eq(near.z, -1.0), "near z = {}", near.z);
        assert!(approx_eq(far.z, 1.0), "far z = {}", far.z);
        assert!(perspective(0.0, 1.0, 0.1, 100.0).is_none());
        assert!(perspective(60.0, 0.0, 0.1, 100.0).is_none());
    }

    #[test]
    fn orthographic_and_fov_conversion() {
        let ortho = orthographic(2.0, 2.0, 0.0, 10.0).unwrap();
        assert!(approx_eq(ortho.mul_point(p(1.0, 1.0, -5.0)).x, 1.0));
        let h = vertical_to_horizontal_fov(60.0, 16.0 / 9.0).unwrap();
        assert!(h > 60.0);
        assert!(vertical_to_horizontal_fov(0.0, 1.0).is_none());
        assert!(vertical_to_horizontal_fov(180.0, 1.0).is_none());
    }
}
