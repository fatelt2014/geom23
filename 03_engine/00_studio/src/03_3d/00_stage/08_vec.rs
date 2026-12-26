//! 引擎三维模块的定长数组向量工具：公式全部委托 `geom23_math::mat`，
//! 只做 `[f64; 3]` / `[f32; 3]` ↔ 契约 `Vector3` 的折返，避免各交互文件重复写一份。

use geom23_contracts::base::Vector3;

#[inline]
pub(crate) fn to_vec(a: [f64; 3]) -> Vector3 {
    Vector3 {
        x: a[0],
        y: a[1],
        z: a[2],
    }
}

#[inline]
pub(crate) fn from_vec(v: Vector3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

#[inline]
pub(crate) fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    from_vec(geom23_math::mat::add(to_vec(a), to_vec(b)))
}

#[inline]
pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    from_vec(geom23_math::mat::sub(to_vec(a), to_vec(b)))
}

#[inline]
pub(crate) fn mul(a: [f64; 3], s: f64) -> [f64; 3] {
    from_vec(geom23_math::mat::scale(to_vec(a), s))
}

#[inline]
pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    geom23_math::mat::dot(to_vec(a), to_vec(b))
}

#[inline]
pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    from_vec(geom23_math::mat::cross(to_vec(a), to_vec(b)))
}

/// `[f64; 3]` 单位化；退化返回 `None`。
#[inline]
pub(crate) fn normalize(a: [f64; 3]) -> Option<[f64; 3]> {
    geom23_math::mat::normalize(to_vec(a)).map(from_vec)
}

/// `[f32; 3]` 单位化；退化返回 `fallback`（GPU 适配的 f32 路径用）。
#[inline]
pub(crate) fn normalize_f32_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 1e-9 {
        [v[0] / length, v[1] / length, v[2] / length]
    } else {
        fallback
    }
}
