//! 网格层内部 `[f64; 3]` 向量运算适配：公式全部委托 `geom23_math::mat`，
//! 本模块只做 `[f64; 3]` ↔ 契约 `Vector3` 的折返，不再在各文件各写一份。
//!
//! `normalize` 沿用网格层口径：退化向量返回零向量（不编造方向）；需要可判空的调用方用
//! [`normalized`]。`cross_len` 是叉积长度（平行四边形面积），面积度量用。

use geom23_contracts::base::Vector3;

#[inline]
fn to_vec(a: [f64; 3]) -> Vector3 {
    Vector3 {
        x: a[0],
        y: a[1],
        z: a[2],
    }
}

#[inline]
fn from_vec(v: Vector3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

/// 加法。
#[inline]
pub(crate) fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    from_vec(geom23_math::mat::add(to_vec(a), to_vec(b)))
}

/// 减法（`a - b`）。
#[inline]
pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    from_vec(geom23_math::mat::sub(to_vec(a), to_vec(b)))
}

/// 数乘。
#[inline]
pub(crate) fn scale(a: [f64; 3], factor: f64) -> [f64; 3] {
    from_vec(geom23_math::mat::scale(to_vec(a), factor))
}

/// 点积。
#[inline]
pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    geom23_math::mat::dot(to_vec(a), to_vec(b))
}

/// 叉积。
#[inline]
pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    from_vec(geom23_math::mat::cross(to_vec(a), to_vec(b)))
}

/// 长度。
#[inline]
pub(crate) fn length(a: [f64; 3]) -> f64 {
    geom23_math::mat::length(to_vec(a))
}

/// 单位化；退化向量返回零向量。
#[inline]
pub(crate) fn normalize(vector: [f64; 3]) -> [f64; 3] {
    geom23_math::mat::normalize(to_vec(vector))
        .map(from_vec)
        .unwrap_or([0.0, 0.0, 0.0])
}

/// 单位化；退化向量返回 `None`。
#[inline]
pub(crate) fn normalized(vector: [f64; 3]) -> Option<[f64; 3]> {
    geom23_math::mat::normalize(to_vec(vector)).map(from_vec)
}

/// 线性插值。
#[inline]
pub(crate) fn lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    from_vec(geom23_math::mat::lerp_vector(to_vec(a), to_vec(b), t))
}

/// 叉积长度（平行四边形面积）。
#[inline]
pub(crate) fn cross_len(lhs: [f64; 3], rhs: [f64; 3]) -> f64 {
    geom23_math::mat::length(geom23_math::mat::cross(to_vec(lhs), to_vec(rhs)))
}

/// 多边形面积（三角扇求和）；不足三点返回 0。
#[inline]
pub(crate) fn polygon_area(points: &[[f64; 3]]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let anchor = points[0];
    let mut area = 0.0;
    for index in 1..points.len() - 1 {
        area += 0.5 * cross_len(sub(points[index], anchor), sub(points[index + 1], anchor));
    }
    area
}
