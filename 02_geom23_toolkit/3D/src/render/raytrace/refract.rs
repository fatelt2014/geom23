// USD 符合性待核：未过契约 §21 三闸
//! 是什么：折射/透射——Snell 定律 + 全内反射 + Schlick 菲涅耳（`12` 第三编 §二十五.4）。
//! 参数和返回：`refract(incident, normal, ior_from, ior_to) -> Refraction`；
//! 返回折射方向（全反射时 `None`）、界面的反射率 `fresnel`、以及是否全反射。
//! 一般用法：光追积分器（`integrator.rs`）在 `Hit::refraction > 0` 时调它，按 `fresnel` 把一次命中拆成
//! 「反射支 × F」+「折射支 × (1−F)·refraction」两支；**全反射必须退回反射支**（`dir = None`）。
//! 用在案例：`03` 装配点 的 CPU 光追档（玻璃球 / 水面）。
//!
//! 为什么签名比清单里的 `trace_refraction_ray(p, r, ior)` 多两个参数：那三件东西**不够**——
//! 折射方向取决于界面法线与两侧介质，只给 `ior` 无法决定 `eta` 该是 `1/n` 还是 `n/1`，
//! 也没有法线算 `cosθ`。清单条目已按本实现同步（`00_doc/00_必读/08_API清单.md` A5）。

use geom23_core::math::Vec3;
use geom23_render::brdf::fresnel;

/// 一次界面折射的结果。
#[derive(Clone, Copy, Debug)]
pub struct Refraction {
    /// 折射方向（单位向量）；全内反射时为 `None`，此时调用方只能走反射支。
    pub dir: Option<Vec3>,
    /// 界面反射率 \(F\in[0,1]\)（Schlick，全反射时恒为 1）。
    pub fresnel: f32,
    /// 是否发生全内反射。
    pub total_internal: bool,
}

/// 折射：`eta = ior_from / ior_to`，`t = eta·i + (eta·cosθ_i − √k)·n`，`k = 1 − eta²(1 − cos²θ_i)`。
///
/// `normal` 必须**迎着入射光**（`incident · normal < 0`）；从物体内部出射时由调用方把法线取反、
/// 并把 `ior_from/ior_to` 对调——本函数不猜「我在里面还是外面」。
///
/// `k < 0` 即全内反射（`eta > 1` 且入射角超过临界角 `asin(ior_to / ior_from)`）：
/// 这时折射支不存在，`fresnel = 1`，能量全部交给反射支。
pub fn refract(incident: Vec3, normal: Vec3, ior_from: f32, ior_to: f32) -> Refraction {
    let i = incident.normalized_or_zero();
    let mut n = normal.normalized_or_zero();
    // 法线朝向纠正：保证它是「迎着入射光」的那一侧，否则后面的 cosθ 与根号全反号。
    if i.dot(n) > 0.0 {
        n = -n;
    }
    let from = if ior_from.is_finite() {
        ior_from.max(1.0e-3)
    } else {
        1.0
    };
    let to = if ior_to.is_finite() {
        ior_to.max(1.0e-3)
    } else {
        1.0
    };
    let eta = from / to;
    let cos_i = (-i).dot(n).clamp(0.0, 1.0);
    let k = 1.0 - eta * eta * (1.0 - cos_i * cos_i);
    // 界面反射率：Schlick 用两侧折射率算 `F0 = ((n1−n2)/(n1+n2))²`，与 `brdf::fresnel` 同一份。
    let f0 = ((from - to) / (from + to)).powi(2);
    let f = fresnel(f0, cos_i);
    if k < 0.0 {
        return Refraction {
            dir: None,
            fresnel: 1.0,
            total_internal: true,
        };
    }
    let dir = (i * eta + n * (eta * cos_i - k.sqrt())).normalized_or_zero();
    Refraction {
        dir: Some(dir),
        fresnel: f.clamp(0.0, 1.0),
        total_internal: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 垂直入射不偏折（`n = +Z`、`i = −Z`）：方向不变，反射率是 `F0`。
    #[test]
    fn normal_incidence_does_not_bend() {
        let r = refract(Vec3::new(0.0, 0.0, -1.0), Vec3::Z, 1.0, 1.5);
        assert!(!r.total_internal);
        let d = r.dir.expect("垂直入射必须有折射支");
        assert!(d.z < -0.99, "方向应保持 -Z：{d:?}");
        let want = ((1.0 - 1.5) / (1.0 + 1.5_f32)).powi(2);
        assert!((r.fresnel - want).abs() < 1.0e-5, "F={} want {want}", r.fresnel);
    }

    /// 斜入射向法线偏折（1 → 1.5），且斯涅尔定律成立：`sinθ_t · n_t = sinθ_i · n_i`。
    #[test]
    fn oblique_ray_bends_toward_the_normal() {
        let i = Vec3::new(0.5, 0.0, -0.866_025_4).normalized();
        let r = refract(i, Vec3::Z, 1.0, 1.5);
        let d = r.dir.expect("未到临界角必须有折射支");
        let sin_i = i.cross(Vec3::Z).length();
        let sin_t = d.cross(Vec3::Z).length();
        assert!((sin_t * 1.5 - sin_i * 1.0).abs() < 1.0e-5, "违反 Snell");
        assert!(sin_t < sin_i, "进入光密介质必须向法线偏折");
    }

    /// 从玻璃射向空气、超过临界角 → 全反射：没有折射方向，反射率 1。
    #[test]
    fn total_internal_reflection_past_critical_angle() {
        // 临界角 asin(1/1.5) ≈ 41.8°，这里取 60°。
        let i = Vec3::new(60.0_f32.to_radians().sin(), 0.0, -60.0_f32.to_radians().cos());
        let r = refract(i, Vec3::Z, 1.5, 1.0);
        assert!(r.total_internal, "60° 从玻璃出射必须全反射");
        assert!(r.dir.is_none());
        assert!((r.fresnel - 1.0).abs() < 1.0e-6);
    }

    /// 法线朝里给（`incident · n > 0`）也要得到同一个结果：朝向纠正不能被跳过。
    #[test]
    fn flipped_normal_is_normalised_internally() {
        let i = Vec3::new(0.0, 0.0, -1.0);
        let a = refract(i, Vec3::Z, 1.0, 1.5);
        let b = refract(i, -Vec3::Z, 1.0, 1.5);
        assert!((a.fresnel - b.fresnel).abs() < 1.0e-6);
        assert!((a.dir.unwrap() - b.dir.unwrap()).length() < 1.0e-6);
    }
}
