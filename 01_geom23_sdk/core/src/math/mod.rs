// USD 符合性待核：未过契约 §21 三闸
//! 是什么：数学模块入口：右手系、列主序矩阵、Vulkan 的 0 到 1 深度。
//! 参数和返回：无导出函数；转发 vec、mat、quat、transform、projection、bounds、ray、rect、viewport、color、half、scalar、rand。
//! 一般用法：use geom23_core::math::*; 之后直接用 Vec3、Mat4 等值类型。
//! 用在案例：暂无

pub mod bounds;
pub mod color;
pub mod half;
pub mod lens;
pub mod mat;
pub mod projection;
pub mod quat;
pub mod rand;
pub mod ray;
pub mod rect;
pub mod scalar;
pub mod transform;
pub mod vec;
pub mod viewport;

pub use bounds::{Aabb2, Aabb3};
pub use color::{linear_to_srgb, linear_to_srgb8, Color, Hsla, Rgba, Rgba16F, Rgba8};
pub use half::{f16_bits_to_f32, f32_to_f16, f32_to_f16_bits, F16};
pub use lens::{
    DEFAULT_CLIPPING, DEFAULT_FOCAL_LENGTH, DEFAULT_H_APERTURE, DEFAULT_LENS,
    DEFAULT_V_APERTURE, Lens,
};
pub use mat::{Mat2, Mat3, Mat4};
pub use projection::{DepthRange, Frustum, Intersect, Orthographic, Perspective, YFlip};
pub use quat::{EulerOrder, Quat};
pub use rand::Rand;
pub use ray::{Plane, Ray};
pub use rect::{Rect, RectI};
pub use scalar::{wrap_deg, EPSILON};
pub use transform::{Transform, TransformStack};
pub use vec::{Vec2, Vec3, Vec4};
pub use viewport::Viewport;