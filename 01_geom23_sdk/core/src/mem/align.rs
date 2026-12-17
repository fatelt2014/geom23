// USD 符合性待核：未过契约 §21 三闸
//! 是什么：对齐与步长计算工具。
//! 参数和返回：align_up(v, align) -> usize，align 必须是 2 的幂否则 panic；align_down；stride_with_padding。
//! 一般用法：计算常量缓冲 256 字节对齐、顶点 step 时用它，不要手写取整。
//! 用在案例：暂无
//! 公式：align_up(v, a) = (v + a − 1) & ~(a − 1)；padding = align_up(off, a) − off
//! 符号：v 原始值；a 对齐字节数（必须是 2 的幂）；off 当前偏移；&、~ 按位与、按位取反
//! 核心思想：用位与代替除法取整，前提是 a 为 2 的幂（非 2 的幂直接 panic 暴露错误）；stride 与 size 分开，避免把对齐后的跨度当成元素大小用

/// 向上对齐到 `align` 的整数倍。`align` 必须是 2 的幂。
pub const fn align_up(value: usize, align: usize) -> usize {
    assert!(align.is_power_of_two(), "align must be a power of two");
    (value + align - 1) & !(align - 1)
}

/// 向下对齐到 `align` 的整数倍。`align` 必须是 2 的幂。
pub const fn align_down(value: usize, align: usize) -> usize {
    assert!(align.is_power_of_two(), "align must be a power of two");
    value & !(align - 1)
}

/// `value` 是否已经是 `align` 的整数倍。
pub const fn is_aligned(value: usize, align: usize) -> bool {
    align.is_power_of_two() && (value & (align - 1)) == 0
}

/// 不小于 `v` 的最小 2 的幂。`0` 返回 `1`。
pub const fn next_power_of_two(v: usize) -> usize {
    if v <= 1 {
        return 1;
    }
    let mut p = 1usize;
    while p < v {
        p <<= 1;
    }
    p
}

/// 从 `offset` 走到下一个 `align` 边界还需要多少字节。已经对齐时返回 0。
pub const fn padding_for(offset: usize, align: usize) -> usize {
    align_up(offset, align) - offset
}

/// 向上对齐到 `align` 的整数倍（`u64` 版，**GPU 偏移专用**）。
///
/// 与 [`align_up`] 的两点差别都是有意的，别合并：
///
/// 1. **不要求 `align` 是 2 的幂**。GPU 的对齐值来自设备查询
///    （`minStorageBufferOffsetAlignment`、`optimalBufferCopyOffsetAlignment` 等），
///    规范保证是 2 的幂，但驱动给什么就信什么——这里用 `div_ceil` 而不是位掩码，
///    拿到非 2 的幂也能算出正确结果，而不是 panic 掉一个正在运行的渲染循环。
/// 2. **`align <= 1` 直接返回原值**，包括 `align == 0`。对抗的是「设备没报这项限制」
///    的最坏情况：`0` 当除数会 panic，`align_up(v, 0)` 在 CPU 侧靠断言拦住，这里不拦。
///
/// 不提供 `usize` 重载：`usize` 版要能进 `const` 上下文（静态偏移、`assert_size`），
/// 而 GPU 侧的对齐是运行期从设备读出来的值，两者用途不重叠。
///
/// 之前 `gpu::allocator` 与 `render::graph` 各有一份同名实现，判定条件还不一样
/// （一处判 `align <= 1`、一处判 `align == 0`），已统一到这里。
pub const fn align_up_u64(value: u64, align: u64) -> u64 {
    if align <= 1 {
        return value;
    }
    value.div_ceil(align) * align
}

/// 把元素大小补到 `align` 的整数倍，得到 GPU 顶点缓冲里的 stride。
///
/// 例子：`Vec3` 是 12 字节，`std430` 里要求 16 字节对齐，此时 stride 必须是 16。
pub const fn stride_with_padding(size: usize, align: usize) -> usize {
    align_up(size, align)
}

/// 编译期断言：`T` 的对齐不超过 `align`。
///
/// 用在 `const _: () = assert_aligned::<Vertex>(4);` 里，字段一改就编译失败。
pub const fn assert_aligned<T>(align: usize) {
    assert!(
        core::mem::align_of::<T>() <= align,
        "type alignment exceeds the declared GPU alignment"
    );
}

/// 编译期断言：`T` 的大小正好是 `size`。
///
/// 用在 `const _: () = assert_size::<Uniforms>(64);` 里，防止加字段后静默改变布局。
pub const fn assert_size<T>(size: usize) {
    assert!(
        core::mem::size_of::<T>() == size,
        "type size does not match the declared layout"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_up_rounds_up() {
        assert_eq!(align_up(0, 4), 0);
        assert_eq!(align_up(1, 4), 4);
        assert_eq!(align_up(4, 4), 4);
        assert_eq!(align_up(5, 16), 16);
        assert_eq!(align_up(255, 256), 256);
    }

    #[test]
    fn align_down_rounds_down() {
        assert_eq!(align_down(5, 4), 4);
        assert_eq!(align_down(4, 4), 4);
        assert_eq!(align_down(3, 4), 0);
    }

    #[test]
    fn padding_and_stride() {
        assert_eq!(padding_for(0, 16), 0);
        assert_eq!(padding_for(12, 16), 4);
        assert_eq!(padding_for(16, 16), 0);
        // Vec3（12 字节）在 std430 下的 stride。
        assert_eq!(stride_with_padding(12, 16), 16);
    }

    #[test]
    fn align_up_u64_is_permissive_about_align() {
        assert_eq!(align_up_u64(0, 256), 0);
        assert_eq!(align_up_u64(1, 256), 256);
        assert_eq!(align_up_u64(256, 256), 256);
        assert_eq!(align_up_u64(257, 16), 272);
        // 0 / 1 直通，不 panic：设备没报这项限制时调用方不必自己加分支。
        assert_eq!(align_up_u64(123, 0), 123);
        assert_eq!(align_up_u64(123, 1), 123);
        // 非 2 的幂也能算（位掩码写法在这里会算错）。
        assert_eq!(align_up_u64(10, 3), 12);
        assert_eq!(align_up_u64(64 * 1024 + 1, 4096), 68 * 1024);
    }

    #[test]
    fn alignment_check() {
        assert!(is_aligned(16, 16));
        assert!(!is_aligned(17, 16));
        // 非 2 的幂不算对齐，而不是按取模判断。
        assert!(!is_aligned(9, 3));
    }

    #[test]
    fn next_power_of_two_including_zero() {
        assert_eq!(next_power_of_two(0), 1);
        assert_eq!(next_power_of_two(1), 1);
        assert_eq!(next_power_of_two(3), 4);
        assert_eq!(next_power_of_two(5), 8);
        assert_eq!(next_power_of_two(1024), 1024);
    }

    #[test]
    #[should_panic(expected = "align must be a power of two")]
    fn non_power_of_two_panics() {
        align_up(1, 3);
    }

    #[test]
    fn layout_assertions_accept_matching_types() {
        // 编译期断言在这里实际生效：类型布局一改就编译失败。
        const _: () = assert_size::<crate::math::Vec3>(12);
        const _: () = assert_aligned::<crate::math::Vec3>(4);
        assert_eq!(core::mem::size_of::<crate::math::Mat4>(), 64);
    }
}