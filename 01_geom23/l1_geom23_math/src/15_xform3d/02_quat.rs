//! 四元数运算（大模块 14 的第二块）。
//!
//! 口径：`Quat(w, x, y, z)`、Hamilton 乘法、单位四元数（`00_doc/00_契约.md` §2.2）。
//! contracts 的 `base::Quat` 只存数据，乘法、插值、与矩阵互转都在这里以自由函数提供。

use geom23_contracts::base::{Quat, Vector3};

use crate::error::approx_eq;
use crate::mat::{Mat3, Mat4, DEG_TO_RAD};

/// 单位四元数（恒等旋转）。
pub const fn identity() -> Quat {
    Quat {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    }
}

/// 从轴角构造；轴内部归一化，零轴退回恒等旋转。
pub fn from_axis_angle(axis: Vector3, degrees: f64) -> Quat {
    let axis = match crate::mat::normalize(axis) {
        Some(unit) => unit,
        None => return identity(),
    };
    let half = degrees * DEG_TO_RAD * 0.5;
    let (s, c) = half.sin_cos();
    Quat {
        w: c,
        x: axis.x * s,
        y: axis.y * s,
        z: axis.z * s,
    }
}

/// Hamilton 乘法 `lhs * rhs`（先 `rhs` 旋转再 `lhs`，与矩阵左乘顺序一致见 [`to_mat3`]）。
pub fn multiply(lhs: Quat, rhs: Quat) -> Quat {
    Quat {
        w: lhs.w * rhs.w - lhs.x * rhs.x - lhs.y * rhs.y - lhs.z * rhs.z,
        x: lhs.w * rhs.x + lhs.x * rhs.w + lhs.y * rhs.z - lhs.z * rhs.y,
        y: lhs.w * rhs.y - lhs.x * rhs.z + lhs.y * rhs.w + lhs.z * rhs.x,
        z: lhs.w * rhs.z + lhs.x * rhs.y - lhs.y * rhs.x + lhs.z * rhs.w,
    }
}

/// 共轭（单位四元数下等于逆）。
pub fn conjugate(q: Quat) -> Quat {
    Quat {
        w: q.w,
        x: -q.x,
        y: -q.y,
        z: -q.z,
    }
}

/// 范数。
pub fn norm(q: Quat) -> f64 {
    (q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z).sqrt()
}

/// 归一化；零四元数返回 `None`。
pub fn normalize(q: Quat) -> Option<Quat> {
    let len = norm(q);
    if len < 1e-12 {
        return None;
    }
    Some(Quat {
        w: q.w / len,
        x: q.x / len,
        y: q.y / len,
        z: q.z / len,
    })
}

/// 四元数点积（用于取最短弧与"是否同向"判断）。
pub fn dot(lhs: Quat, rhs: Quat) -> f64 {
    lhs.w * rhs.w + lhs.x * rhs.x + lhs.y * rhs.y + lhs.z * rhs.z
}

/// 旋转一个方向向量。
pub fn rotate_vector(q: Quat, v: Vector3) -> Vector3 {
    // v' = v + 2w(q×v) + 2q×(q×v)，避免构造矩阵。
    let u = Vector3 {
        x: q.x,
        y: q.y,
        z: q.z,
    };
    let uv = crate::mat::cross(u, v);
    let uuv = crate::mat::cross(u, uv);
    Vector3 {
        x: v.x + 2.0 * (q.w * uv.x + uuv.x),
        y: v.y + 2.0 * (q.w * uv.y + uuv.y),
        z: v.z + 2.0 * (q.w * uv.z + uuv.z),
    }
}

/// 绕任意轴旋转一个方向向量 `degrees` 度（右手定则；轴内部归一化，零轴 / 0 度原样返回）。
pub fn rotate_axis(v: Vector3, axis: Vector3, degrees: f64) -> Vector3 {
    if degrees == 0.0 {
        return v;
    }
    let quat = from_axis_angle(axis, degrees);
    rotate_vector(quat, v)
}

/// 绕 +Y 轴旋转一个方向向量 `degrees` 度（右手定则：`+X → −Z`；0 度原样返回）。
pub fn rotate_y(v: Vector3, degrees: f64) -> Vector3 {
    if degrees == 0.0 {
        return v;
    }
    let radians = degrees.to_radians();
    rotate_y_cos_sin(v, radians.cos(), radians.sin())
}

/// 用预计算的 `cosθ / sinθ` 绕 +Y 轴旋转方向向量（右手定则：`+X → −Z`）。
///
/// 批量变换同一角度下的点 / 法线 / 切线时，调用方只需算一次 [`f64::to_radians`] + `cos/sin`，
/// 逐顶点直接走这里，避免重复三角函数；公式与 [`rotate_y`] 共用这一处定义。
pub fn rotate_y_cos_sin(v: Vector3, cos: f64, sin: f64) -> Vector3 {
    Vector3 {
        x: v.x * cos + v.z * sin,
        y: v.y,
        z: -v.x * sin + v.z * cos,
    }
}

/// 转 3×3 旋转矩阵（行向量左乘口径，即 `to_mat3(q)` 的转置等于列向量版）。
pub fn to_mat3(q: Quat) -> Mat3 {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    Mat3::from_rows([
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + w * z),
            2.0 * (x * z - w * y),
        ],
        [
            2.0 * (x * y - w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + w * x),
        ],
        [
            2.0 * (x * z + w * y),
            2.0 * (y * z - w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ])
}

/// 转 4×4 旋转矩阵。
pub fn to_mat4(q: Quat) -> Mat4 {
    let rot = to_mat3(q);
    let mut out = Mat4::identity();
    for r in 0..3 {
        for c in 0..3 {
            out.rows[r][c] = rot.rows[r][c];
        }
    }
    out
}

/// 从旋转矩阵反解四元数（Shepperd 分支法，数值最稳）。
///
/// 入参是**行向量口径**的旋转矩阵（[`to_mat3`] 的产出），内部先转成列向量口径再套公式。
pub fn from_mat3(m: &Mat3) -> Quat {
    let mut r = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = m.rows[j][i];
        }
    }
    let trace = r[0][0] + r[1][1] + r[2][2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat {
            w: 0.25 * s,
            x: (r[2][1] - r[1][2]) / s,
            y: (r[0][2] - r[2][0]) / s,
            z: (r[1][0] - r[0][1]) / s,
        }
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        Quat {
            w: (r[2][1] - r[1][2]) / s,
            x: 0.25 * s,
            y: (r[0][1] + r[1][0]) / s,
            z: (r[0][2] + r[2][0]) / s,
        }
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        Quat {
            w: (r[0][2] - r[2][0]) / s,
            x: (r[0][1] + r[1][0]) / s,
            y: 0.25 * s,
            z: (r[1][2] + r[2][1]) / s,
        }
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        Quat {
            w: (r[1][0] - r[0][1]) / s,
            x: (r[0][2] + r[2][0]) / s,
            y: (r[1][2] + r[2][1]) / s,
            z: 0.25 * s,
        }
    };
    normalize(q).unwrap_or_else(identity)
}

/// 从欧拉角构造（USD 口径：XYZ 顺序，先 X 再 Y 再 Z，角度制）。
///
/// 走矩阵相乘而不是四元数连乘，保证与 [`to_euler_xyz`] 的反解严格互逆。
pub fn from_euler_xyz(degrees: Vector3) -> Quat {
    let axis_x = Vector3 {
        x: 1.0,
        y: 0.0,
        z: 0.0,
    };
    let axis_y = Vector3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    let axis_z = Vector3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };
    let m = Mat3::from_axis_angle(axis_x, degrees.x)
        .mul(&Mat3::from_axis_angle(axis_y, degrees.y))
        .mul(&Mat3::from_axis_angle(axis_z, degrees.z));
    from_mat3(&m)
}

/// 反解欧拉角（与 [`from_euler_xyz`] 互逆，角度制）。
pub fn to_euler_xyz(q: Quat) -> Vector3 {
    let m = to_mat3(q).rows;
    let sy = (-m[0][2]).clamp(-1.0, 1.0);
    let locked = 1.0 - sy.abs() < 1e-12;
    // 锁定时把 y 夹到精确的 ±90°：asin 在 ±1 附近对舍入极敏感（√eps 量级误差）。
    let y = if locked {
        if sy >= 0.0 {
            std::f64::consts::FRAC_PI_2
        } else {
            -std::f64::consts::FRAC_PI_2
        }
    } else {
        sy.asin()
    };
    let (x, z) = if locked {
        // 万向节锁：把 X 归零，全部转到 Z。
        // 用 |sy| 判锁而不是 y.cos()：asin 在 ±1 附近的舍入会让 cos(y) 偏大而漏判。
        // x = 0 时本族行矩阵的 y 列给出 m[1][0] = -sin z、m[1][1] = cos z，故 z 取反号。
        (0.0, -m[1][0].atan2(m[1][1]))
    } else {
        (m[1][2].atan2(m[2][2]), m[0][1].atan2(m[0][0]))
    };
    Vector3 {
        x: x / DEG_TO_RAD,
        y: y / DEG_TO_RAD,
        z: z / DEG_TO_RAD,
    }
}

/// 球面线性插值（走最短弧，`t ∈ [0, 1]`）。
pub fn slerp(lhs: Quat, rhs: Quat, t: f64) -> Quat {
    let mut target = rhs;
    let mut cos_theta = dot(lhs, rhs);
    if cos_theta < 0.0 {
        cos_theta = -cos_theta;
        target = Quat {
            w: -rhs.w,
            x: -rhs.x,
            y: -rhs.y,
            z: -rhs.z,
        };
    }
    if cos_theta > 0.999_5 {
        return normalize(Quat {
            w: lhs.w + t * (target.w - lhs.w),
            x: lhs.x + t * (target.x - lhs.x),
            y: lhs.y + t * (target.y - lhs.y),
            z: lhs.z + t * (target.z - lhs.z),
        })
        .unwrap_or(lhs);
    }
    let theta = cos_theta.acos();
    let sin_theta = theta.sin();
    let w_lhs = ((1.0 - t) * theta).sin() / sin_theta;
    let w_rhs = (t * theta).sin() / sin_theta;
    Quat {
        w: lhs.w * w_lhs + target.w * w_rhs,
        x: lhs.x * w_lhs + target.x * w_rhs,
        y: lhs.y * w_lhs + target.y * w_rhs,
        z: lhs.z * w_lhs + target.z * w_rhs,
    }
}

/// 是否为单位四元数（容差内）。
pub fn is_unit(q: Quat) -> bool {
    approx_eq(norm(q), 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mat::approx_vec;

    #[test]
    fn axis_angle_matches_matrix() {
        let axis = Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        };
        let q = from_axis_angle(axis, 90.0);
        let from_quat = to_mat3(q);
        let from_angle = Mat3::from_axis_angle(axis, 90.0);
        for r in 0..3 {
            for c in 0..3 {
                assert!(approx_eq(from_quat.rows[r][c], from_angle.rows[r][c]));
            }
        }
        let v = rotate_vector(
            q,
            Vector3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
        );
        assert!(approx_vec(
            v,
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0
            }
        ));
    }

    #[test]
    fn rotate_y_turns_plus_x_toward_minus_z() {
        let v = Vector3 {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        };
        assert_eq!(rotate_y(v, 0.0), v);
        let turned = rotate_y(v, 90.0);
        let rad = 90.0_f64.to_radians();
        assert!(approx_vec(
            rotate_y_cos_sin(v, rad.cos(), rad.sin()),
            turned
        ));
        assert!(approx_vec(
            turned,
            Vector3 {
                x: 0.0,
                y: 2.0,
                z: -1.0
            }
        ));
        let around_x = rotate_axis(
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            Vector3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
            90.0,
        );
        assert!(approx_vec(
            around_x,
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0
            }
        ));
        let around_z = rotate_axis(
            Vector3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            90.0,
        );
        assert!(approx_vec(
            around_z,
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0
            }
        ));
    }

    #[test]
    fn matrix_round_trip() {
        let q = from_euler_xyz(Vector3 {
            x: 20.0,
            y: -35.0,
            z: 10.0,
        });
        let back = from_mat3(&to_mat3(q));
        assert!(approx_eq(dot(q, back).abs(), 1.0));
        let euler = to_euler_xyz(q);
        let again = from_euler_xyz(euler);
        assert!(approx_eq(dot(q, again).abs(), 1.0));
    }

    #[test]
    fn euler_round_trips_through_gimbal_lock() {
        for &(x, y, z) in &[
            (20.0, 90.0, 10.0),
            (0.0, 90.0, 20.0),
            (-35.0, -90.0, 40.0),
            (20.0, -90.0, 10.0),
            (17.5, 89.99, -23.0),
            (-12.0, -89.99, 31.0),
        ] {
            let q = from_euler_xyz(Vector3 { x, y, z });
            let e = to_euler_xyz(q);
            let again = from_euler_xyz(e);
            let m1 = to_mat3(q);
            let m2 = to_mat3(again);
            for r in 0..3 {
                for c in 0..3 {
                    assert!(
                        (m1.rows[r][c] - m2.rows[r][c]).abs() < 1e-9,
                        "({x},{y},{z}) -> {e:?} 矩阵不一致"
                    );
                }
            }
        }
    }

    #[test]
    fn slerp_hits_endpoints_and_midpoint() {
        let a = identity();
        let b = from_axis_angle(
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            90.0,
        );
        assert!(approx_eq(dot(slerp(a, b, 0.0), a), 1.0));
        assert!(approx_eq(dot(slerp(a, b, 1.0), b), 1.0));
        let mid = slerp(a, b, 0.5);
        assert!(approx_eq(
            dot(
                mid,
                from_axis_angle(
                    Vector3 {
                        x: 0.0,
                        y: 0.0,
                        z: 1.0
                    },
                    45.0
                )
            ),
            1.0
        ));
        assert!(is_unit(mid));
    }
}
