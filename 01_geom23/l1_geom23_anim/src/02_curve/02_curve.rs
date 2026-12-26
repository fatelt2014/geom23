//! 关键帧曲线与求值（`动画.md` §5 / §6）。
//!
//! 一条 [`AnimCurve`] 只回答「这条曲线在 t 时刻取值多少」：
//! 关键帧按时间升序常驻，求值时二分定位区间，再按 [`KeyInterpolation`] + [`Easing`](crate::keyframe::Easing) 插值。
//!
//! 两端之外按首尾关键帧保持（`动画.md` §5），不做无限外插——
//! 契约 `TrackSource::sample` 的「区间外 `None`」由 [`crate::track::AnimTrack`] 负责表达。

use geom23_contracts::anim::TimeRange;
use geom23_contracts::base::Point3D;
use geom23_math::curve as math_curve;

use crate::error::{AnimError, Result};
use crate::keyframe::{KeyInterpolation, KeyValue, Keyframe};
use crate::time::TimeCode;

/// 贝塞尔求值的二分次数：固定值，保证同一输入逐位复现（`动画.md` §13-1）。
const BEZIER_BISECT_STEPS: u32 = 32;

/// 一条关键帧曲线。
///
/// 不变量：`keys` 恒按 [`TimeCode`] 升序；同时间的关键帧按插入顺序稳定排列
/// （后插入的排在后面，求值时取后者，等价于「覆盖」）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimCurve {
    keys: Vec<Keyframe>,
}

impl AnimCurve {
    /// 空曲线。
    pub fn new() -> Self {
        Self { keys: Vec::new() }
    }

    /// 由关键帧构造：内部稳定排序，调用方不必自己排。
    pub fn from_keys(keys: Vec<Keyframe>) -> Self {
        let mut curve = Self { keys };
        curve.sort_keys();
        curve
    }

    /// 全部关键帧，升序。
    pub fn keys(&self) -> &[Keyframe] {
        &self.keys
    }

    /// 关键帧数量。
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// 是否没有关键帧。
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// 关键帧覆盖的时间范围；空曲线返回 `None`。
    pub fn time_range(&self) -> Option<TimeRange> {
        let first = self.keys.first()?;
        let last = self.keys.last()?;
        Some(TimeRange {
            start: first.time.seconds,
            end: last.time.seconds,
        })
    }

    /// 插入一个关键帧，保持升序；返回它最终所在的下标。
    ///
    /// 与已有时间相同的关键帧会落在已有者之后（后写覆盖）。
    pub fn insert(&mut self, key: Keyframe) -> usize {
        let at = self
            .keys
            .partition_point(|existing| existing.time.seconds <= key.time.seconds);
        self.keys.insert(at, key);
        at
    }

    /// 按时间查关键帧下标（同一时间取最后一个）。
    pub fn index_at(&self, t: TimeCode) -> Option<usize> {
        let count = self
            .keys
            .partition_point(|key| key.time.seconds <= t.seconds);
        count.checked_sub(1)
    }

    /// 删除第 `index` 个关键帧。
    pub fn remove(&mut self, index: usize) -> Option<Keyframe> {
        if index >= self.keys.len() {
            return None;
        }
        Some(self.keys.remove(index))
    }

    /// 删除时间最接近 `t` 的关键帧。
    pub fn remove_nearest(&mut self, t: TimeCode) -> Option<Keyframe> {
        let index = self.index_at(t)?;
        self.remove(index)
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.keys.clear();
    }

    /// 在 `t` 时刻求值；空曲线返回 `None`，两端之外保持首尾值。
    ///
    /// 求值规则：
    /// 1. 二分定位 `keys[i] <= t < keys[i+1]`；
    /// 2. `Hold` → 取 `keys[i]`，`Linear` → 按时间权重插值，
    ///    `Bezier` → 由手柄决定三次贝塞尔；`Float` 用手柄的「值」通道精确求值，
    ///    其余类型只借手柄的「时间」通道重映射权重后线性插值；
    /// 3. 非 `Bezier` 时再叠加 [`Easing`](crate::keyframe::Easing)（只改权重，所以对手感的影响是不分类型的）。
    pub fn evaluate(&self, t: TimeCode) -> Option<KeyValue> {
        let (lhs, rhs) = match self.keys.as_slice() {
            [] => return None,
            [only] => return Some(only.value),
            keys => {
                if t.seconds <= keys[0].time.seconds {
                    return Some(keys[0].value);
                }
                let last = keys.len() - 1;
                if t.seconds >= keys[last].time.seconds {
                    return Some(keys[last].value);
                }
                let i = keys.partition_point(|key| key.time.seconds <= t.seconds) - 1;
                (keys[i], keys[i + 1])
            }
        };

        let span = rhs.time.seconds - lhs.time.seconds;
        if span <= 0.0 {
            return Some(rhs.value);
        }
        let u = ((t.seconds - lhs.time.seconds) / span).clamp(0.0, 1.0);

        // `Float` + 贝塞尔：手柄的值通道直接给值（Adobe 手感）。
        if lhs.interpolation == KeyInterpolation::Bezier {
            if let (KeyValue::Float(from), KeyValue::Float(to)) = (lhs.value, rhs.value) {
                let (_, value) = bezier_solve(span, from, to, lhs.tangent_out, rhs.tangent_in, u);
                return Some(KeyValue::Float(value));
            }
        }

        let weight = match lhs.interpolation {
            // `Hold` 与 `Step` 同义：保持左值到下一帧
            KeyInterpolation::Hold | KeyInterpolation::Step => 0.0,
            KeyInterpolation::Linear => u,
            KeyInterpolation::Bezier => {
                let (parameter, _) =
                    bezier_solve(span, 0.0, 1.0, lhs.tangent_out, rhs.tangent_in, u);
                parameter
            }
        };
        let weight = if lhs.interpolation == KeyInterpolation::Bezier {
            weight
        } else {
            lhs.easing.apply(weight)
        };

        match lhs.value.lerp(rhs.value, weight) {
            Some(value) => Some(value),
            // 同一轨道内出现不同类型：按「取左值」兜底，真正的类型校验在
            // [`AnimCurve::validate`] 与 [`crate::track::AnimTrack`] 构造处。
            None => Some(lhs.value),
        }
    }

    /// 校验同一曲线的关键帧是否同为一种值类型（`动画.md` §5）。
    pub fn validate(&self) -> Result<()> {
        let mut iter = self.keys.iter();
        let Some(first) = iter.next() else {
            return Err(AnimError::EmptyCurve);
        };
        let expected = first.value.kind_name();
        for key in iter {
            if key.value.kind_name() != expected {
                return Err(AnimError::ValueMismatch {
                    expected,
                    found: key.value.kind_name(),
                });
            }
        }
        Ok(())
    }

    /// 按时间升序做稳定排序。
    fn sort_keys(&mut self) {
        self.keys
            .sort_by(|lhs, rhs| lhs.time.seconds.total_cmp(&rhs.time.seconds));
    }
}

impl From<Vec<Keyframe>> for AnimCurve {
    fn from(keys: Vec<Keyframe>) -> Self {
        Self::from_keys(keys)
    }
}

/// 解三次贝塞尔的「时间 → 参数」，同时给出值通道上的取值。
///
/// 端点 `(0, from)` / `(1, to)`，回车柄 `[时间, 值]` 以秒与值原单位给出、相对端点；
/// 缺省手柄取 `1/3` 时间、值不偏移，此时曲线与线性完全重合（见单测）。
///
/// 时间通道做固定步数二分（[`BEZIER_BISECT_STEPS`]），保证逐位可复现。
fn bezier_solve(
    span: f64,
    from: f64,
    to: f64,
    tangent_out: Option<[f64; 2]>,
    tangent_in: Option<[f64; 2]>,
    u: f64,
) -> (f64, f64) {
    // 缺省手柄与线性重合：时间取 1/3，值取曲线位移的 1/3。
    let delta = to - from;
    let handle_out = tangent_out.unwrap_or([span / 3.0, delta / 3.0]);
    let handle_in = tangent_in.unwrap_or([-span / 3.0, -delta / 3.0]);

    // 时间通道夹到 [0, 1] 才能保证 x(s) 单调，二分才成立。
    let x1 = (handle_out[0] / span).clamp(0.0, 1.0);
    let x2 = (1.0 + handle_in[0] / span).clamp(0.0, 1.0);

    let p0 = Point3D {
        x: 0.0,
        y: from,
        z: 0.0,
    };
    let p1 = Point3D {
        x: x1,
        y: from + handle_out[1],
        z: 0.0,
    };
    let p2 = Point3D {
        x: x2,
        y: to + handle_in[1],
        z: 0.0,
    };
    let p3 = Point3D {
        x: 1.0,
        y: to,
        z: 0.0,
    };

    let mut low = 0.0_f64;
    let mut high = 1.0_f64;
    for _ in 0..BEZIER_BISECT_STEPS {
        let mid = 0.5 * (low + high);
        if math_curve::bezier_cubic(p0, p1, p2, p3, mid).x < u {
            low = mid;
        } else {
            high = mid;
        }
    }
    let parameter = 0.5 * (low + high);
    let point = math_curve::bezier_cubic(p0, p1, p2, p3, parameter);
    (parameter, point.y)
}

/// 采样表线性插值（先采样、后插值，USD `timeSamples` 口径；帧外夹到端点值）。
///
/// - `times` / `values` 按短的一列截断对齐；
/// - 样本为空返回 `0.0`；`t <= 首时刻` 取首值，`t >= 末时刻` 取末值；
/// - 落在两样本之间按线性插值；相邻时刻相等（跨度为 0）取右值。
///
/// 供舞台旋转关键帧等「等距采样表」直接求值；需要缓动 / 贝塞尔 / 阶跃等曲线语义时用 [`AnimCurve`]。
#[must_use]
pub fn sample_linear(times: &[f64], values: &[f64], t: f64) -> f64 {
    let count = times.len().min(values.len());
    if count == 0 {
        return 0.0;
    }
    let times = &times[..count];
    let values = &values[..count];
    if t <= times[0] {
        return values[0];
    }
    let last = count - 1;
    if t >= times[last] {
        return values[last];
    }
    for index in 0..last {
        if t >= times[index] && t <= times[index + 1] {
            let span = times[index + 1] - times[index];
            if span <= 0.0 {
                return values[index + 1];
            }
            let w = (t - times[index]) / span;
            return values[index] + (values[index + 1] - values[index]) * w;
        }
    }
    values[last]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyframe::Easing;

    fn scalar_curve(points: &[(f64, f64)]) -> AnimCurve {
        AnimCurve::from_keys(
            points
                .iter()
                .map(|(t, v)| Keyframe::new(TimeCode::new(*t), KeyValue::Float(*v)))
                .collect(),
        )
    }

    #[test]
    fn empty_curve_has_no_value() {
        let curve = AnimCurve::new();
        assert!(curve.is_empty());
        assert_eq!(curve.evaluate(TimeCode::new(1.0)), None);
        assert_eq!(curve.time_range(), None);
        assert!(matches!(curve.validate(), Err(AnimError::EmptyCurve)));
    }

    #[test]
    fn insert_keeps_ascending_order() {
        let mut curve = scalar_curve(&[(0.0, 0.0), (2.0, 2.0)]);
        assert_eq!(
            curve.insert(Keyframe::new(TimeCode::new(1.0), KeyValue::Float(1.0))),
            1
        );
        let times: Vec<f64> = curve.keys().iter().map(|k| k.time.seconds).collect();
        assert_eq!(times, vec![0.0, 1.0, 2.0]);
        assert_eq!(
            curve.time_range(),
            Some(TimeRange {
                start: 0.0,
                end: 2.0
            })
        );
    }

    #[test]
    fn linear_and_hold_and_easing() {
        let linear = scalar_curve(&[(0.0, 0.0), (2.0, 4.0)]);
        assert_eq!(
            linear.evaluate(TimeCode::new(1.0)),
            Some(KeyValue::Float(2.0))
        );

        let held = AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0))
                .with_interpolation(KeyInterpolation::Hold),
            Keyframe::new(TimeCode::new(2.0), KeyValue::Float(4.0)),
        ]);
        assert_eq!(
            held.evaluate(TimeCode::new(1.9)),
            Some(KeyValue::Float(0.0))
        );

        // Step 与 Hold 走同一条分支：保持左值到下一帧
        let stepped = AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0))
                .with_interpolation(KeyInterpolation::Step),
            Keyframe::new(TimeCode::new(2.0), KeyValue::Float(4.0)),
        ]);
        assert_eq!(
            stepped.evaluate(TimeCode::new(1.9)),
            Some(KeyValue::Float(0.0))
        );
        assert_eq!(
            stepped.evaluate(TimeCode::new(2.0)),
            Some(KeyValue::Float(4.0))
        );

        let eased = AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0))
                .with_easing(Easing::EaseInCubic),
            Keyframe::new(TimeCode::new(1.0), KeyValue::Float(1.0)),
        ]);
        // 0.5³ = 0.125
        assert_eq!(
            eased.evaluate(TimeCode::new(0.5)),
            Some(KeyValue::Float(0.125))
        );
    }

    #[test]
    fn default_bezier_handles_match_linear() {
        let curve = AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0))
                .with_interpolation(KeyInterpolation::Bezier),
            Keyframe::new(TimeCode::new(1.0), KeyValue::Float(1.0)),
        ]);
        // 32 步二分的时间精度是 2^-32，值误差同量级
        for step in 0..=10 {
            let u = f64::from(step) / 10.0;
            let value = curve.evaluate(TimeCode::new(u)).unwrap();
            assert!(value.max_abs_diff(KeyValue::Float(u)) < 1e-9);
        }
    }

    #[test]
    fn bezier_handles_bend_the_value_curve() {
        // 出手柄在 1/3 时间处把值压到 −1：u=0.5 时应明显低于线性
        let curve = AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0))
                .with_interpolation(KeyInterpolation::Bezier)
                .with_tangents([-0.333, 0.0], [0.333, -1.0]),
            Keyframe::new(TimeCode::new(1.0), KeyValue::Float(1.0)),
        ]);
        let mid = curve.evaluate(TimeCode::new(0.5)).unwrap();
        assert!(mid.max_abs_diff(KeyValue::Float(0.5)) > 0.2);
        // 端点仍精确
        assert_eq!(
            curve.evaluate(TimeCode::new(0.0)),
            Some(KeyValue::Float(0.0))
        );
        assert_eq!(
            curve.evaluate(TimeCode::new(1.0)),
            Some(KeyValue::Float(1.0))
        );
    }

    #[test]
    fn outside_range_holds_endpoints() {
        let curve = scalar_curve(&[(1.0, 5.0), (2.0, 7.0)]);
        assert_eq!(
            curve.evaluate(TimeCode::new(0.0)),
            Some(KeyValue::Float(5.0))
        );
        assert_eq!(
            curve.evaluate(TimeCode::new(9.0)),
            Some(KeyValue::Float(7.0))
        );
    }

    #[test]
    fn evaluate_is_deterministic() {
        let curve = AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Vec3([0.0, 0.0, 0.0]))
                .with_interpolation(KeyInterpolation::Bezier),
            Keyframe::new(TimeCode::new(1.0), KeyValue::Vec3([3.0, -2.0, 0.5]))
                .with_interpolation(KeyInterpolation::Bezier),
        ]);
        let first = curve.evaluate(TimeCode::new(0.37));
        for _ in 0..8 {
            assert_eq!(curve.evaluate(TimeCode::new(0.37)), first);
        }
    }

    #[test]
    fn validate_rejects_mixed_value_kinds() {
        let curve = AnimCurve::from_keys(vec![
            Keyframe::new(TimeCode::new(0.0), KeyValue::Float(0.0)),
            Keyframe::new(TimeCode::new(1.0), KeyValue::Vec3([0.0; 3])),
        ]);
        assert!(matches!(
            curve.validate(),
            Err(AnimError::ValueMismatch {
                expected: "float",
                found: "vec3"
            })
        ));
    }

    #[test]
    fn remove_and_clear() {
        let mut curve = scalar_curve(&[(0.0, 0.0), (1.0, 1.0)]);
        assert_eq!(
            curve
                .remove_nearest(TimeCode::new(1.2))
                .map(|k| k.time.seconds),
            Some(1.0)
        );
        assert_eq!(curve.len(), 1);
        assert!(curve.remove(9).is_none());
        curve.clear();
        assert!(curve.is_empty());
    }
    #[test]
    fn sample_linear_clamps_ends_and_interpolates_between_samples() {
        let times = [0.0, 24.0, 48.0];
        let values = [0.0, 90.0, 90.0];
        assert_eq!(sample_linear(&times, &values, -5.0), 0.0);
        assert_eq!(sample_linear(&times, &values, 0.0), 0.0);
        assert!((sample_linear(&times, &values, 12.0) - 45.0).abs() < 1e-9);
        assert!((sample_linear(&times, &values, 36.0) - 90.0).abs() < 1e-9);
        assert_eq!(sample_linear(&times, &values, 100.0), 90.0);
        assert_eq!(sample_linear(&[], &[], 1.0), 0.0);
        // 两列不等长：按短的一列截断。
        assert_eq!(sample_linear(&times, &[1.0], 100.0), 1.0);
    }
}