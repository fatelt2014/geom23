// 代码风格鸿蒙化
// USD 未涉及：GPU 缓冲的对齐与 POD 长度换算（迁自 V2 `geom23::core::mem::align` / `pod`）。
//! 是什么：GPU 内核自足的内存小工具——对齐与 POD 字节长度。
//! 为什么不依赖 SDK：`geom23_contracts` / `geom23_math` 不承载这类实现工具，
//! 按「一个名词一处定义」在本 crate 内只放这一份，供 allocator / buffer / texture 共用。

/// 任意正数对齐（**不要求 2 的幂**），`align <= 1` 直通。
#[must_use]
pub const fn alignUp(value: usize, align: usize) -> usize {
    if align <= 1 {
        return value;
    }
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value + (align - rem)
    }
}

/// `u64` 口径的 [`alignUp`]，显存子分配账本用。
#[must_use]
pub const fn alignUpU64(value: u64, align: u64) -> u64 {
    if align <= 1 {
        return value;
    }
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value + (align - rem)
    }
}

/// 可按原始字节拷贝的平凡类型（Vulkan 映射读写不解释其内存布局）。
pub trait Pod: Copy + 'static {}

impl<T: Copy + 'static> Pod for T {}

/// `count` 个 `T` 占用的字节数。
#[must_use]
pub const fn byteLen<T: Pod>(count: usize) -> usize {
    count * core::mem::size_of::<T>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_accepts_non_power_of_two() {
        assert_eq!(alignUp(10, 4), 12);
        assert_eq!(alignUp(12, 4), 12);
        assert_eq!(alignUp(10, 3), 12);
        assert_eq!(alignUpU64(10, 3), 12);
        assert_eq!(alignUpU64(7, 1), 7);
        assert_eq!(byteLen::<u32>(3), 12);
    }
}
