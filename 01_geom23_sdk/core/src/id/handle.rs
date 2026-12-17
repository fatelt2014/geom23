// USD 符合性待核：未过契约 §21 三闸
//! 是什么：类型化句柄 Handle，index 加 generation 加 PhantomData，防止跨类型混用。
//! 参数和返回：不导出构造函数，由表发放；比较与哈希按 (index, generation)。
//! 一般用法：结构体里存句柄，用时向表换取引用，取不到即表示已失效。
//! 用在案例：暂无

use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;

/// 指向 `SlotMap<T>` 中某个槽位的类型化句柄。
pub struct Handle<T> {
    index: u32,
    generation: u32,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    /// 无效句柄（`index` 与 `generation` 都是 `u32::MAX`）。
    pub const INVALID: Self = Self {
        index: u32::MAX,
        generation: u32::MAX,
        _marker: PhantomData,
    };

    pub const fn new(index: u32, generation: u32) -> Self {
        Self {
            index,
            generation,
            _marker: PhantomData,
        }
    }

    pub const fn index(self) -> u32 {
        self.index
    }

    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// 只判断「不是 `INVALID`」。是否真的还活着要问
    /// [`SlotMap::get`](super::generational::SlotMap::get)。
    pub const fn is_valid(self) -> bool {
        self.index != u32::MAX
    }

    /// 压成 `u64`：高 32 位是 generation，低 32 位是 index。
    pub const fn to_bits(self) -> u64 {
        ((self.generation as u64) << 32) | (self.index as u64)
    }

    pub const fn from_bits(bits: u64) -> Self {
        Self::new(bits as u32, (bits >> 32) as u32)
    }
}

impl<T> Default for Handle<T> {
    fn default() -> Self {
        Self::INVALID
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}

impl<T> Eq for Handle<T> {}

impl<T> Hash for Handle<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.generation.hash(state);
    }
}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_valid() {
            write!(f, "Handle({}v{})", self.index, self.generation)
        } else {
            f.write_str("Handle(INVALID)")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    struct Mesh;

    #[test]
    fn layout_is_two_u32() {
        assert_eq!(size_of::<Handle<Mesh>>(), 8);
        assert_eq!(size_of::<Option<Handle<Mesh>>>(), 12);
    }

    #[test]
    fn invalid_handle() {
        let h: Handle<Mesh> = Handle::INVALID;
        assert!(!h.is_valid());
        assert_eq!(h, Handle::<Mesh>::default());
        assert_eq!(h.index(), u32::MAX);
    }

    #[test]
    fn bits_round_trip() {
        let h = Handle::<Mesh>::new(7, 3);
        assert!(h.is_valid());
        assert_eq!(Handle::<Mesh>::from_bits(h.to_bits()), h);
        // 高 32 位是代际，低 32 位是索引。
        assert_eq!(h.to_bits(), (3u64 << 32) | 7);
    }

    #[test]
    fn equality_includes_generation() {
        assert_eq!(Handle::<Mesh>::new(1, 1), Handle::<Mesh>::new(1, 1));
        assert_ne!(Handle::<Mesh>::new(1, 1), Handle::<Mesh>::new(1, 2));
        assert_ne!(Handle::<Mesh>::new(1, 1), Handle::<Mesh>::new(2, 1));
    }

    #[test]
    fn handles_of_different_types_are_independent() {
        // 编译期就不能比较：这里只验证同类型句柄互不干扰。
        struct Texture;
        let a = Handle::<Mesh>::new(0, 0);
        let b = Handle::<Texture>::new(0, 0);
        assert_eq!(a.to_bits(), b.to_bits());
    }
}