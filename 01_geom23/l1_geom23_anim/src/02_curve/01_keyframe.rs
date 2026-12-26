//! 关键帧、插值与缓动（`动画.md` §5）。
//!
//! 一个 [`Keyframe`] = 时间 + 值 + 插值方式 + 缓动 + 两侧贝塞尔手柄。
//!
//! 值域刻意比契约 [`ChannelValue`] 宽：2D 文档需要 `Bool / Int / Vec2`
//! （Adobe 关键帧有整型与布尔），契约只覆盖渲染侧四种通道。
//! 两者之间的换算只在这里做一次：交给下游前用 [`KeyValue::to_channel`]。

use geom23_contracts::anim::ChannelValue;
use geom23_contracts::base::{Color4, Quat};
use geom23_math::{curve as math_curve, quat3};

use crate::time::TimeCode;

/// 一个关键帧上存的值。
///
/// `Quat` / `Color` 直接复用契约 `base` 的量（`00_doc/00_契约.md` §10-12
/// 「一个名词一处定义」）：四元数只有 `Quat` 一份、颜色只有 `Color4` 一份。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyValue {
    /// 布尔（可见性、开关）。
    Bool(bool),
    /// 整数（帧号、枚举下标）。
    Int(i64),
    /// 标量（opacity、fov、位移单分量）。
    Float(f64),
    /// 二维向量（2D 位置、尺寸），单位与含义由属性路径决定。
    Vec2([f64; 2]),
    /// 三维向量（位置、缩放、欧拉角，角度制见契约 §2.2）。
    Vec3([f64; 3]),
    /// 四元数 `(w, x, y, z)`，Hamilton（契约 §2.2）。
    Quat(Quat),
    /// 颜色，线性 RGBA 非预乘（契约 §2.3）。
    Color(Color4),
}

impl KeyValue {
    /// 类型名，用于报错与调试。
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Bool(_) => "bool",
            Self::Int(_) => "int",
            Self::Float(_) => "float",
            Self::Vec2(_) => "vec2",
            Self::Vec3(_) => "vec3",
            Self::Quat(_) => "quat",
            Self::Color(_) => "color",
        }
    }

    /// 是否是标量（缓动对它的手感最直接，`动画.md` §5）。
    pub fn is_scalar(&self) -> bool {
        matches!(self, Self::Float(_))
    }

    /// 换算成契约通道值，交给 render / document / scene3d。
    ///
    /// - `Bool` → `Scalar(0.0 / 1.0)`、`Int` → `Scalar`：下游按标量处理最省事；
    /// - `Vec2` → `None`：契约没有二维通道，2D 侧请拆成两条标量轨道，或升成 `Vec3` 补 0。
    pub fn to_channel(self) -> Option<ChannelValue> {
        match self {
            Self::Bool(flag) => Some(ChannelValue::Scalar(if flag { 1.0 } else { 0.0 })),
            Self::Int(int) => Some(ChannelValue::Scalar(int as f64)),
            Self::Float(scalar) => Some(ChannelValue::Scalar(scalar)),
            Self::Vec2(_) => None,
            Self::Vec3(vec) => Some(ChannelValue::Vec3(vec)),
            Self::Quat(quat) => Some(ChannelValue::Quat(quat)),
            Self::Color(color) => Some(ChannelValue::Color(color)),
        }
    }

    /// 从契约通道值构造；`Scalar` 一律落成 [`KeyValue::Float`]。
    pub fn from_channel(value: ChannelValue) -> Self {
        match value {
            ChannelValue::Scalar(scalar) => Self::Float(scalar),
            ChannelValue::Vec3(vec) => Self::Vec3(vec),
            ChannelValue::Quat(quat) => Self::Quat(quat),
            ChannelValue::Color(color) => Self::Color(color),
        }
    }

    /// 同类型之间按权重 `w ∈ [0, 1]` 插值；类型不同返回 `None`。
    ///
    /// - `Bool` / `Int` 走步进（`w < 0.5` 保持左值），整数不做小数插值；
    /// - `Quat` 走最短弧球面插值（`geom23_math::quat3::slerp`）；
    /// - `Color` 分量线性插值，保持线性非预乘（契约 §2.3）。
    pub fn lerp(self, rhs: Self, w: f64) -> Option<Self> {
        let w = w.clamp(0.0, 1.0);
        match (self, rhs) {
            (Self::Bool(lhs), Self::Bool(rhs)) => Some(Self::Bool(if w < 0.5 { lhs } else { rhs })),
            (Self::Int(lhs), Self::Int(rhs)) => Some(Self::Int(if w < 0.5 { lhs } else { rhs })),
            (Self::Float(lhs), Self::Float(rhs)) => Some(Self::Float(lhs + (rhs - lhs) * w)),
            (Self::Vec2(lhs), Self::Vec2(rhs)) => Some(Self::Vec2([
                lhs[0] + (rhs[0] - lhs[0]) * w,
                lhs[1] + (rhs[1] - lhs[1]) * w,
            ])),
            (Self::Vec3(lhs), Self::Vec3(rhs)) => Some(Self::Vec3([
                lhs[0] + (rhs[0] - lhs[0]) * w,
                lhs[1] + (rhs[1] - lhs[1]) * w,
                lhs[2] + (rhs[2] - lhs[2]) * w,
            ])),
            (Self::Quat(lhs), Self::Quat(rhs)) => Some(Self::Quat(quat3::slerp(lhs, rhs, w))),
            (Self::Color(lhs), Self::Color(rhs)) => Some(Self::Color(Color4 {
                r: lhs.r + (rhs.r - lhs.r) * w as f32,
                g: lhs.g + (rhs.g - lhs.g) * w as f32,
                b: lhs.b + (rhs.b - lhs.b) * w as f32,
                a: lhs.a + (rhs.a - lhs.a) * w as f32,
            })),
            _ => None,
        }
    }

    /// 两个值的最大分量绝对差；类型不同返回 [`f64::INFINITY`]。
    ///
    /// 供 [`crate::bake::reduce`] 判误差、供测试判逐位一致。
    pub fn max_abs_diff(self, rhs: Self) -> f64 {
        match (self, rhs) {
            (Self::Bool(lhs), Self::Bool(rhs)) => {
                if lhs == rhs {
                    0.0
                } else {
                    1.0
                }
            }
            (Self::Int(lhs), Self::Int(rhs)) => (lhs - rhs).abs() as f64,
            (Self::Float(lhs), Self::Float(rhs)) => (lhs - rhs).abs(),
            (Self::Vec2(lhs), Self::Vec2(rhs)) => {
                [(lhs[0] - rhs[0]).abs(), (lhs[1] - rhs[1]).abs()]
                    .into_iter()
                    .fold(0.0, f64::max)
            }
            (Self::Vec3(lhs), Self::Vec3(rhs)) => [
                (lhs[0] - rhs[0]).abs(),
                (lhs[1] - rhs[1]).abs(),
                (lhs[2] - rhs[2]).abs(),
            ]
            .into_iter()
            .fold(0.0, f64::max),
            (Self::Quat(lhs), Self::Quat(rhs)) => [
                (lhs.w - rhs.w).abs(),
                (lhs.x - rhs.x).abs(),
                (lhs.y - rhs.y).abs(),
                (lhs.z - rhs.z).abs(),
            ]
            .into_iter()
            .fold(0.0, f64::max),
            (Self::Color(lhs), Self::Color(rhs)) => [
                (lhs.r - rhs.r).abs() as f64,
                (lhs.g - rhs.g).abs() as f64,
                (lhs.b - rhs.b).abs() as f64,
                (lhs.a - rhs.a).abs() as f64,
            ]
            .into_iter()
            .fold(0.0, f64::max),
            _ => f64::INFINITY,
        }
    }
}

/// 插值方式（`动画.md` §5）。
///
/// 与 USD 的一一对应：`held` → [`KeyInterpolation::Hold`]、`linear` → [`KeyInterpolation::Linear`]、
/// `cubic` → [`KeyInterpolation::Bezier`]（USD 的切线在 io 边界换算成 Adobe 风格的
/// 「(时间, 值)」手柄，本 crate 只认手柄）。
///
/// [`KeyInterpolation::Step`] 与 [`KeyInterpolation::Hold`] 语义相同（保持左值到下一帧），
/// 之所以两个都留：`动画.md` §5 的枚举列了四个，Adobe 叫「定格」、USD 叫 `held`、
/// 有的 DCC 叫 `step`；本 crate 按文档原样保留两个名字，做法上走同一条分支。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyInterpolation {
    /// 线性（默认）。
    #[default]
    Linear,
    /// 三次贝塞尔，靠两侧手柄；手柄缺省时退化成线性。
    Bezier,
    /// 定格：保持左关键帧的值，直到下一帧瞬间切换（USD `held`、Adobe「定格」）。
    Hold,
    /// 阶跃：与 [`KeyInterpolation::Hold`] 同义（部分 DCC 的 `step` 命名）。
    Step,
}

impl KeyInterpolation {
    /// 是否是「保持左值」的阶跃类插值（`Hold` / `Step`）。
    pub fn is_step(self) -> bool {
        matches!(self, Self::Hold | Self::Step)
    }

    /// `Step` 的别名常量，写法上更贴近 USD / DCC 的口径。
    pub const STEP: Self = Self::Step;
}

/// 缓动：只作用于权重，`Float` 类分量的手感由它决定（`动画.md` §5）。
///
/// 具体曲线全部取自 `geom23_math::curve`，本 crate 不重复实现缓动公式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Easing {
    /// 不缓动（默认）。
    #[default]
    None,
    /// Hermite 平滑阶跃，端点一阶导为 0。
    Smooth,
    /// 缓入（三次）。
    EaseInCubic,
    /// 缓出（三次）。
    EaseOutCubic,
    /// 缓入缓出（三次）。
    EaseInOutCubic,
    /// 缓入缓出（正弦）。
    EaseInOutSine,
    /// 弹簧过冲（UI 弹层手感）。
    OutBack,
}

impl Easing {
    /// 把线性权重 `t ∈ [0, 1]` 映射成缓动后的权重。
    pub fn apply(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::None => t,
            Self::Smooth => math_curve::smoothstep(0.0, 1.0, t),
            Self::EaseInCubic => math_curve::ease_in_cubic(t),
            Self::EaseOutCubic => math_curve::ease_out_cubic(t),
            Self::EaseInOutCubic => math_curve::ease_in_out_cubic(t),
            Self::EaseInOutSine => math_curve::ease_in_out_sine(t),
            Self::OutBack => math_curve::ease_out_back(t),
        }
    }
}

/// 一个关键帧。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyframe {
    /// 时间点，秒。
    pub time: TimeCode,
    /// 该时刻的值。
    pub value: KeyValue,
    /// 离开本关键帧时的插值方式。
    pub interpolation: KeyInterpolation,
    /// 缓动，仅在 `interpolation != Bezier` 时叠加。
    pub easing: Easing,
    /// 入手柄 `(时间, 值)`，相对本关键帧；Adobe 风格的贝塞尔手柄。
    pub tangent_in: Option<[f64; 2]>,
    /// 出手柄 `(时间, 值)`，相对本关键帧。
    pub tangent_out: Option<[f64; 2]>,
}

impl Keyframe {
    /// 线性关键帧。
    pub fn new(time: TimeCode, value: KeyValue) -> Self {
        Self {
            time,
            value,
            interpolation: KeyInterpolation::Linear,
            easing: Easing::None,
            tangent_in: None,
            tangent_out: None,
        }
    }

    /// 改插值方式。
    pub fn with_interpolation(mut self, interpolation: KeyInterpolation) -> Self {
        self.interpolation = interpolation;
        self
    }

    /// 改缓动。
    pub fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    /// 给两侧手柄（相对本关键帧的 `(时间, 值)`）。
    pub fn with_tangents(mut self, tangent_in: [f64; 2], tangent_out: [f64; 2]) -> Self {
        self.tangent_in = Some(tangent_in);
        self.tangent_out = Some(tangent_out);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_math::error::approx_eq;

    fn color(r: f32) -> Color4 {
        Color4 {
            r,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        }
    }

    #[test]
    fn scalar_lerp_is_exact_at_ends() {
        let lhs = KeyValue::Float(1.0);
        let rhs = KeyValue::Float(3.0);
        assert_eq!(lhs.lerp(rhs, 0.0), Some(KeyValue::Float(1.0)));
        assert_eq!(lhs.lerp(rhs, 1.0), Some(KeyValue::Float(3.0)));
        assert_eq!(lhs.lerp(rhs, 0.5), Some(KeyValue::Float(2.0)));
    }

    #[test]
    fn int_and_bool_step_instead_of_blending() {
        assert_eq!(
            KeyValue::Int(1).lerp(KeyValue::Int(9), 0.4),
            Some(KeyValue::Int(1))
        );
        assert_eq!(
            KeyValue::Int(1).lerp(KeyValue::Int(9), 0.6),
            Some(KeyValue::Int(9))
        );
        assert_eq!(
            KeyValue::Bool(false).lerp(KeyValue::Bool(true), 0.6),
            Some(KeyValue::Bool(true))
        );
    }

    #[test]
    fn mismatched_kinds_are_rejected() {
        assert_eq!(KeyValue::Float(1.0).lerp(KeyValue::Int(1), 0.5), None);
        assert_eq!(
            KeyValue::Float(1.0).max_abs_diff(KeyValue::Int(1)),
            f64::INFINITY
        );
    }

    #[test]
    fn channel_bridge_covers_all_variants() {
        assert_eq!(
            KeyValue::Bool(true).to_channel(),
            Some(ChannelValue::Scalar(1.0))
        );
        assert_eq!(KeyValue::Vec2([1.0, 2.0]).to_channel(), None);
        assert_eq!(
            KeyValue::from_channel(ChannelValue::Color(color(0.5))),
            KeyValue::Color(color(0.5))
        );
    }

    #[test]
    fn easing_matches_math_and_stays_in_bounds() {
        assert!(approx_eq(Easing::None.apply(0.3), 0.3));
        assert!(approx_eq(Easing::EaseInOutCubic.apply(0.5), 0.5));
        assert!(approx_eq(Easing::EaseInOutSine.apply(0.0), 0.0));
        assert!(approx_eq(Easing::Smooth.apply(1.0), 1.0));
        // 端点夹取：越界权重不会把值推出去
        assert!(approx_eq(Easing::EaseInCubic.apply(-1.0), 0.0));
        assert_eq!(KeyInterpolation::STEP, KeyInterpolation::Step);
        assert!(KeyInterpolation::Step.is_step());
        assert!(KeyInterpolation::Hold.is_step());
        assert!(!KeyInterpolation::Linear.is_step());
        assert_ne!(KeyInterpolation::Step, KeyInterpolation::Hold);
    }
}
