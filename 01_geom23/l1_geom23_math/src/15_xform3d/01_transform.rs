//! 三维变换（`数学库.md` 第 18 项：3D 必需的独立模块）。
//!
//! 语义固定为 USD 那一套（`00_doc/00_契约.md` §2.1/§2.2）：
//! 顺序 `平移 · 旋转 · 缩放`，绕 `pivot` 施加旋转与缩放，角度制，行向量左乘。
//! 也就是 `p' = ((p - pivot) * S * R) + pivot + translate`。

use geom23_contracts::base::{Point3D, Quat, Vector3};
use geom23_contracts::space::AffineTransform;

use crate::mat::{Mat3, Mat4};
use crate::quat3;

/// 三维 TRS 变换（平移 + 旋转 + 缩放 + 支点）。
///
/// 名字只叫 `Trs`：矩阵本体归契约 `space::AffineTransform`（本模块末尾 `pub use ... as Transform`
/// 转出，同一类型），`to_affine` / `from_affine` 直接对接；`to_mat4` / `from_mat4` 走 math 的
/// 固定尺寸运算核 [`Mat4`]，两者逐项相同。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trs {
    /// 平移。
    pub translate: Vector3,
    /// 旋转（单位四元数）。
    pub rotate: Quat,
    /// 缩放（逐轴）。
    pub scale: Vector3,
    /// 旋转与缩放的支点。
    pub pivot: Point3D,
}

impl Default for Trs {
    fn default() -> Self {
        Self::identity()
    }
}

impl Trs {
    /// 恒等变换。
    pub const fn identity() -> Self {
        Self {
            translate: Vector3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            rotate: Quat {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            scale: Vector3 {
                x: 1.0,
                y: 1.0,
                z: 1.0,
            },
            pivot: Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        }
    }

    /// 只有平移。
    pub fn from_translation(translate: Vector3) -> Self {
        Self {
            translate,
            ..Self::identity()
        }
    }

    /// 只有旋转。
    pub fn from_rotation(rotate: Quat) -> Self {
        Self {
            rotate,
            ..Self::identity()
        }
    }

    /// 只有缩放。
    pub fn from_scale(scale: Vector3) -> Self {
        Self {
            scale,
            ..Self::identity()
        }
    }

    /// 转 4×4 矩阵。
    pub fn to_mat4(&self) -> Mat4 {
        let un_pivot = Mat4::translation(Vector3 {
            x: -self.pivot.x,
            y: -self.pivot.y,
            z: -self.pivot.z,
        });
        let re_pivot = Mat4::translation(Vector3 {
            x: self.pivot.x,
            y: self.pivot.y,
            z: self.pivot.z,
        });
        let translate = Mat4::translation(self.translate);
        un_pivot
            .mul(&Mat4::scaling(self.scale))
            .mul(&quat3::to_mat4(self.rotate))
            .mul(&re_pivot)
            .mul(&translate)
    }

    /// 从 4×4 矩阵反解（要求仿射且三轴缩放非零）。
    ///
    /// 分支：`scale` 由三行长度得出；行列式为负时把 X 轴缩放取负，保证旋转部分仍是纯旋转。
    pub fn from_mat4(matrix: &Mat4) -> Self {
        let rows = matrix.rows;
        let translate = Vector3 {
            x: rows[3][0],
            y: rows[3][1],
            z: rows[3][2],
        };
        let axis_vector = |row: [f64; 4]| Vector3 {
            x: row[0],
            y: row[1],
            z: row[2],
        };
        let r0 = axis_vector(rows[0]);
        let r1 = axis_vector(rows[1]);
        let r2 = axis_vector(rows[2]);
        let mut scale = Vector3 {
            x: crate::mat::length(r0),
            y: crate::mat::length(r1),
            z: crate::mat::length(r2),
        };
        let det = matrix.determinant();
        if det < 0.0 {
            scale.x = -scale.x;
        }
        let safe = |len: f64| if len < 1e-12 { 1.0 } else { len };
        let unit = |row: Vector3, len: f64| Vector3 {
            x: row.x / safe(len),
            y: row.y / safe(len),
            z: row.z / safe(len),
        };
        let rot_rows = [
            unit(r0, scale.x.abs()),
            unit(r1, scale.y),
            unit(r2, scale.z),
        ];
        let rotation = Mat3::from_rows([
            [rot_rows[0].x, rot_rows[0].y, rot_rows[0].z],
            [rot_rows[1].x, rot_rows[1].y, rot_rows[1].z],
            [rot_rows[2].x, rot_rows[2].y, rot_rows[2].z],
        ]);
        Self {
            translate,
            rotate: quat3::from_mat3(&rotation),
            scale,
            pivot: Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        }
    }

    /// 转契约矩阵 `space::AffineTransform`（行主序 4×4，行向量左乘，平移在 `rows[3][0..3]`）。
    ///
    /// 与 [`Self::to_mat4`] 数值逐项相同；3D 与契约侧交换变换矩阵时走这一口。
    pub fn to_affine(&self) -> AffineTransform {
        AffineTransform::from_rows(self.to_mat4().rows)
    }

    /// 从契约矩阵 `space::AffineTransform` 反解 TRS（要求仿射且三轴缩放非零）。
    pub fn from_affine(matrix: &AffineTransform) -> Self {
        Self::from_mat4(&Mat4::from_rows(matrix.rows()))
    }

    /// 变换点。
    pub fn transform_point(&self, point: Point3D) -> Point3D {
        self.to_mat4().mul_point(point)
    }

    /// 变换方向（不受平移影响，缩放照常作用）。
    pub fn transform_vector(&self, vector: Vector3) -> Vector3 {
        self.to_mat4().mul_vector(vector)
    }

    /// 组合：先 `self` 再 `next`（与 `Mat4::mul` 的"左边先做"一致）。
    pub fn compose(&self, next: &Trs) -> Self {
        Self::from_mat4(&self.to_mat4().mul(&next.to_mat4()))
    }

    /// 求逆；缩放有 0 轴时返回 `None`。
    pub fn inverse(&self) -> Option<Self> {
        let inverse = self.to_mat4().inverse()?;
        Some(Self::from_mat4(&inverse))
    }

    /// 插值：平移/缩放/支点线性，旋转走最短弧 slerp。
    pub fn lerp(&self, other: &Self, t: f64) -> Self {
        let lerp_v = |a: Vector3, b: Vector3| Vector3 {
            x: a.x + t * (b.x - a.x),
            y: a.y + t * (b.y - a.y),
            z: a.z + t * (b.z - a.z),
        };
        Self {
            translate: lerp_v(self.translate, other.translate),
            rotate: quat3::slerp(self.rotate, other.rotate, t),
            scale: lerp_v(self.scale, other.scale),
            pivot: Point3D {
                x: self.pivot.x + t * (other.pivot.x - self.pivot.x),
                y: self.pivot.y + t * (other.pivot.y - self.pivot.y),
                z: self.pivot.z + t * (other.pivot.z - self.pivot.z),
            },
        }
    }
}

/// 便捷构造：平移 + 绕 Y 轴角度（度）+ 均匀缩放。
pub fn trs_y(translate: Vector3, degrees_y: f64, uniform_scale: f64) -> Trs {
    Trs {
        translate,
        rotate: quat3::from_axis_angle(
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            degrees_y,
        ),
        scale: Vector3 {
            x: uniform_scale,
            y: uniform_scale,
            z: uniform_scale,
        },
        pivot: Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
    }
}

/// 矩阵本体只有一份：math 的 `Transform` 就是契约 `space::AffineTransform`（不再自持）。
pub use geom23_contracts::space::AffineTransform as Transform;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::approx_eq;
    use crate::mat::{approx_point, approx_vec};

    fn v(x: f64, y: f64, z: f64) -> Vector3 {
        Vector3 { x, y, z }
    }

    fn p(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    #[test]
    fn matrix_matches_semantics() {
        let t = Trs {
            translate: v(1.0, 0.0, 0.0),
            rotate: quat3::from_axis_angle(v(0.0, 1.0, 0.0), 90.0),
            scale: v(2.0, 2.0, 2.0),
            pivot: p(0.0, 0.0, 0.0),
        };
        // (1,0,0) 先缩放成 (2,0,0)，再绕 Y 转 90° 到 (0,0,-2)，再平移 → (1,0,-2)
        let out = t.transform_point(p(1.0, 0.0, 0.0));
        assert!(approx_point(out, p(1.0, 0.0, -2.0)), "got {out:?}");
    }

    #[test]
    fn pivot_keeps_center_fixed() {
        let t = Trs {
            rotate: quat3::from_axis_angle(v(0.0, 0.0, 1.0), 45.0),
            pivot: p(5.0, 5.0, 0.0),
            ..Trs::identity()
        };
        let center = t.transform_point(p(5.0, 5.0, 0.0));
        assert!(approx_point(center, p(5.0, 5.0, 0.0)));
    }

    #[test]
    fn round_trip_and_inverse() {
        let t = trs_y(v(3.0, -1.0, 2.0), 37.0, 1.5);
        let back = Trs::from_mat4(&t.to_mat4());
        assert!(approx_vec(back.translate, t.translate));
        assert!(approx_eq(back.scale.x, t.scale.x));
        assert!(approx_eq(quat3::dot(back.rotate, t.rotate).abs(), 1.0));

        let point = p(1.0, 2.0, 3.0);
        let moved = t.transform_point(point);
        let restored = t.inverse().unwrap().transform_point(moved);
        assert!(approx_point(restored, p(1.0, 2.0, 3.0)));
    }

    #[test]
    fn lerp_endpoints() {
        let a = Trs::identity();
        let b = trs_y(v(0.0, 10.0, 0.0), 90.0, 2.0);
        assert!(approx_vec(a.lerp(&b, 0.0).translate, a.translate));
        assert!(approx_vec(a.lerp(&b, 1.0).translate, b.translate));
    }

    #[test]
    fn affine_bridge_uses_the_contract_matrix() {
        let t = trs_y(v(3.0, -1.0, 2.0), 37.0, 1.5);
        let affine = t.to_affine();
        assert_eq!(affine.rows(), t.to_mat4().rows, "契约矩阵与 Mat4 逐项相同");
        let back = Trs::from_affine(&affine);
        assert!(approx_vec(back.translate, t.translate));
        assert!(approx_eq(back.scale.y, t.scale.y));
        assert!(approx_eq(quat3::dot(back.rotate, t.rotate).abs(), 1.0));
        // 本模块转出的 `Transform` 就是契约 `space::AffineTransform`，不是第二份矩阵。
        let alias: Transform = affine;
        assert_eq!(alias, affine);
    }
}
