// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Plain Old Data 标记 trait，替代 bytemuck 的安全前提。
//! 参数和返回：trait Pod: Copy + 'static；配套的编译期尺寸与对齐断言。
//! 一般用法：结构体派生 Copy 后手写 impl Pod，并加一条尺寸断言。
//! 用在案例：暂无

use core::mem::{align_of, size_of};

use crate::math::{
    Color, Mat2, Mat3, Mat4, Quat, Rect, RectI, Rgba8, Rgba16F, Transform, Vec2, Vec3, Vec4,
};

/// 可以按字节复制的普通数据类型（Plain Old Data）。
///
/// 实现它表示两件事：`#[repr(C)]`（或原始类型）、且不含指针/引用/`Drop`。
/// 详见模块文档中关于「为什么不是 `unsafe trait`」的说明。
pub trait Pod: Copy + 'static {}

macro_rules! impl_pod {
    ($($t:ty),* $(,)?) => {
        $(impl Pod for $t {})*
    };
}

impl_pod!(
    u8, u16, u32, u64, i8, i16, i32, i64, f32, f64, usize, isize, char
);

impl<T: Pod, const N: usize> Pod for [T; N] {}

impl_pod!(
    Vec2, Vec3, Vec4, Mat2, Mat3, Mat4, Quat, Color, Rgba8, Rgba16F, Rect, RectI, Transform
);

/// `T` 的字节大小。
pub fn size_bytes<T: Pod>() -> usize {
    size_of::<T>()
}

/// `count` 个 `T` 占用的字节数。
pub fn byte_len<T: Pod>(count: usize) -> usize {
    size_of::<T>() * count
}

/// `(size_of, align_of)`。写顶点布局时用，比两处分别调用更不容易写错。
pub fn layout<T: Pod>() -> (usize, usize) {
    (size_of::<T>(), align_of::<T>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug)]
    #[repr(C)]
    struct Vertex {
        position: Vec3,
        uv: Vec2,
        color: Rgba8,
    }

    impl Pod for Vertex {}

    #[test]
    fn primitive_sizes() {
        assert_eq!(size_bytes::<f32>(), 4);
        assert_eq!(size_bytes::<u32>(), 4);
        assert_eq!(byte_len::<f32>(10), 40);
        assert_eq!(layout::<u32>(), (4, 4));
    }

    #[test]
    fn array_is_pod() {
        assert_eq!(size_bytes::<[f32; 4]>(), 16);
        assert_eq!(size_bytes::<[Vec3; 3]>(), 36);
    }

    #[test]
    fn math_types_are_pod() {
        assert_eq!(size_of::<Vec3>(), 12);
        assert_eq!(size_of::<Mat4>(), 64);
        assert_eq!(size_of::<Quat>(), 16);
        assert_eq!(size_of::<Transform>(), 40);
    }

    #[test]
    fn custom_vertex_layout_is_stable() {
        // 12 + 8 + 4 = 24，无填充。
        assert_eq!(size_of::<Vertex>(), 24);
        assert_eq!(layout::<Vertex>(), (24, 4));
        assert_eq!(byte_len::<Vertex>(100), 2400);
    }
}