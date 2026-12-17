// USD 符合性待核：未过契约 §21 三闸
//! 是什么：标量常量与工具：EPSILON、近似比较、常用限幅。
//! 参数和返回：EPSILON 与 EPSILON_F64；approx_eq(a,b) -> bool；其余为纯函数。
//! 一般用法：所有浮点比较走这里，不要在别处各自写 1e-6。
//! 用在案例：暂无
//! 公式：smoothstep：t = clamp((x−e0)/(e1−e0), 0, 1)，s = t²(3−2t)；remap：o0 + (v−i0)·(o1−o0)/(i1−i0)；相对比较 abs(a−b) ≤ eps·max(abs(a), abs(b))
//! 符号：x 输入值；e0、e1 边界；i0、i1 输入区间；o0、o1 输出区间；v 待映射值；eps 容差；abs 取绝对值
//! 核心思想：浮点相等一律走带容差的比较，禁止裸 ==；绝对值比较看小量、相对比较看大数量级；clamp 把 NaN 吞成边界值，防止 NaN 一路传染到矩阵

/// 默认绝对误差容限。约等于 `f32` 在 1.0 附近的 8 倍机器精度。
pub const EPSILON: f32 = 1.0e-6;

/// `f64` 侧的默认绝对误差容限。
pub const EPSILON_F64: f64 = 1.0e-12;

/// 绝对误差比较：`|a - b| <= eps`。NaN 参与比较一律返回 `false`。
pub fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

/// 用 [`EPSILON`] 做绝对误差比较。
pub fn approx_eq_abs(a: f32, b: f32) -> bool {
    approx_eq(a, b, EPSILON)
}

/// 相对误差比较，适合数量级很大的量（顶点坐标、时间戳）。
///
/// 判据是 `|a - b| <= eps * max(1, |a|, |b|)`：既照顾了接近 0 的情况，
/// 又不会在 `1e9` 量级上要求「差 1e-6 才算相等」。
pub fn approx_eq_rel(a: f32, b: f32) -> bool {
    let scale = a.abs().max(b.abs()).max(1.0);
    (a - b).abs() <= EPSILON * scale
}

/// 线性插值。`t` 不夹取，允许外插（曲线与动画常需要）。
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// [`lerp`] 的逆运算：给定 `v` 求参数 `t`。`b == a` 时返回 0，不产生 NaN。
pub fn inv_lerp(a: f32, b: f32, v: f32) -> f32 {
    let d = b - a;
    if d == 0.0 { 0.0 } else { (v - a) / d }
}

/// 把 `v` 从 `[in_min, in_max]` 映射到 `[out_min, out_max]`。输入区间退化为点时返回 `out_min`。
pub fn remap(v: f32, in_min: f32, in_max: f32, out_min: f32, out_max: f32) -> f32 {
    let t = inv_lerp(in_min, in_max, v);
    lerp(out_min, out_max, t)
}

/// 平滑阶跃：`x <= edge0` 返回 0，`x >= edge1` 返回 1，中间用三次 Hermite 过渡。
///
/// `edge0 == edge1` 时退化为阶跃函数（不做除零），这是 UI 动画里会遇到的边界。
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge0 == edge1 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = clamp01((x - edge0) / (edge1 - edge0));
    t * t * (3.0 - 2.0 * t)
}

/// 夹到 `[0, 1]`。NaN 会被夹成 0（`f32::clamp` 遇 NaN 会 panic，这里不 panic）。
pub fn clamp01(x: f32) -> f32 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) }
}

/// 角度转弧度。
pub fn deg_to_rad(deg: f32) -> f32 {
    deg * (core::f32::consts::PI / 180.0)
}

/// 弧度转角度。
pub fn rad_to_deg(rad: f32) -> f32 {
    rad * (180.0 / core::f32::consts::PI)
}

/// 角度折回 `[0, 360)`。
///
/// 「转了多少圈不重要、朝向是哪个方向才重要」的地方都走这一处：方位角累加、罗盘读数、
/// 面板显示。`-30` 得 `330`、`480` 得 `120`；非有限值原样返回（`NaN` 不装作能归一）。
pub fn wrap_deg(deg: f32) -> f32 {
    if !deg.is_finite() {
        return deg;
    }
    let wrapped = deg % 360.0;
    if wrapped < 0.0 { wrapped + 360.0 } else { wrapped }
}

/// [`approx_eq`] 的 `f64` 版本。
pub fn approx_eq_f64(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

/// [`approx_eq_rel`] 的 `f64` 版本。
pub fn approx_eq_rel_f64(a: f64, b: f64) -> bool {
    let scale = a.abs().max(b.abs()).max(1.0);
    (a - b).abs() <= EPSILON_F64 * scale
}

/// [`lerp`] 的 `f64` 版本。
pub fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// [`smoothstep`] 的 `f64` 版本。
pub fn smoothstep_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    if edge0 == edge1 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approx_eq_tolerates_epsilon_but_not_more() {
        assert!(approx_eq_abs(1.0, 1.0 + EPSILON * 0.5));
        assert!(!approx_eq_abs(1.0, 1.0 + EPSILON * 10.0));
        assert!(!approx_eq_abs(f32::NAN, f32::NAN));
    }

    #[test]
    fn relative_compare_handles_large_magnitudes() {
        // 绝对误差在 1e6 量级上会误判，相对误差不会。
        assert!(!approx_eq_abs(1.0e6, 1.0e6 + 10.0));
        assert!(approx_eq_rel(1.0e6, 1.0e6 + 0.5));
        assert!(approx_eq_rel(0.0, 1.0e-9));
    }

    #[test]
    fn lerp_and_inverse_round_trip() {
        let v = lerp(2.0, 8.0, 0.25);
        assert!(approx_eq_abs(v, 3.5));
        assert!(approx_eq_abs(inv_lerp(2.0, 8.0, v), 0.25));
        // 退化区间不能除零。
        assert_eq!(inv_lerp(3.0, 3.0, 9.0), 0.0);
        assert_eq!(remap(5.0, 5.0, 5.0, 1.0, 2.0), 1.0);
    }

    #[test]
    fn smoothstep_edges() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!(approx_eq_abs(smoothstep(0.0, 1.0, 0.5), 0.5));
        assert_eq!(smoothstep(1.0, 1.0, 0.5), 0.0);
        assert_eq!(smoothstep(1.0, 1.0, 1.5), 1.0);
    }

    #[test]
    fn clamp01_swallows_nan() {
        assert_eq!(clamp01(f32::NAN), 0.0);
        assert_eq!(clamp01(-3.0), 0.0);
        assert_eq!(clamp01(0.4), 0.4);
    }

    #[test]
    fn degrees_and_radians() {
        assert!(approx_eq_abs(deg_to_rad(180.0), core::f32::consts::PI));
        assert!(approx_eq_abs(rad_to_deg(core::f32::consts::FRAC_PI_2), 90.0));
    }

    #[test]
    fn wrap_deg_stays_in_one_turn() {
        assert!(approx_eq_abs(wrap_deg(0.0), 0.0));
        assert!(approx_eq_abs(wrap_deg(305.0), 305.0));
        assert!(approx_eq_abs(wrap_deg(480.0), 120.0));
        assert!(approx_eq_abs(wrap_deg(-30.0), 330.0));
        assert!(approx_eq_abs(wrap_deg(360.0), 0.0));
        assert!(wrap_deg(f32::NAN).is_nan(), "NaN 不装作能归一");
        assert!(wrap_deg(f32::INFINITY).is_infinite());
    }
}