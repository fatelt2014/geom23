// USD 符合性待核：未过契约 §21 三闸
//! 是什么：栈上内联小数组 SmallVec，超过 N 个元素才转到堆。
//! 参数和返回：SmallVec::new()；push(v)；len()/as_slice()；容量 N 由类型参数给定。
//! 一般用法：绝大多数情况只有 1 到 4 个元素的列表，比如一条路径上的少量控制点。
//! 用在案例：暂无

use core::fmt;

/// 内联容量 `N` 的小数组。
pub struct SmallVec<T, const N: usize> {
    inline: [Option<T>; N],
    len: usize,
    /// 一旦溢出就常驻，即使之后 `len <= N` 也不搬回内联区。
    spill: Option<Vec<T>>,
}

impl<T, const N: usize> Default for SmallVec<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> SmallVec<T, N> {
    pub fn new() -> Self {
        Self {
            inline: core::array::from_fn(|_| None),
            len: 0,
            spill: None,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let mut v = Self::new();
        if capacity > N {
            v.spill = Some(Vec::with_capacity(capacity));
        }
        v
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 当前是否还在栈上（没有发生过溢出）。
    pub fn is_inline(&self) -> bool {
        self.spill.is_none()
    }

    /// 不扩容的前提下能放多少元素。
    pub fn capacity(&self) -> usize {
        match &self.spill {
            Some(v) => v.capacity(),
            None => N,
        }
    }

    pub fn push(&mut self, value: T) {
        if let Some(spill) = &mut self.spill {
            spill.push(value);
            self.len += 1;
            return;
        }

        if self.len < N {
            self.inline[self.len] = Some(value);
            self.len += 1;
            return;
        }

        // 溢出：把内联内容整体搬到堆上。
        let mut spill = Vec::with_capacity(N * 2);
        for slot in self.inline.iter_mut() {
            if let Some(v) = slot.take() {
                spill.push(v);
            }
        }
        spill.push(value);
        self.len += 1;
        self.spill = Some(spill);
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        match &mut self.spill {
            Some(v) => v.pop(),
            None => self.inline[self.len].take(),
        }
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        match &self.spill {
            Some(v) => v.get(index),
            None => self.inline[index].as_ref(),
        }
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len {
            return None;
        }
        match &mut self.spill {
            Some(v) => v.get_mut(index),
            None => self.inline[index].as_mut(),
        }
    }

    pub fn first(&self) -> Option<&T> {
        self.get(0)
    }

    pub fn last(&self) -> Option<&T> {
        if self.len == 0 { None } else { self.get(self.len - 1) }
    }

    pub fn clear(&mut self) {
        self.len = 0;
        if let Some(v) = &mut self.spill {
            v.clear();
            return;
        }
        for slot in self.inline.iter_mut() {
            *slot = None;
        }
    }

    /// 截断到 `len`，多余的元素 drop。
    pub fn truncate(&mut self, len: usize) {
        while self.len > len {
            self.pop();
        }
    }

    /// 删除第 `index` 个并返回它。后面的元素整体前移。
    pub fn remove(&mut self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        let removed = match &mut self.spill {
            Some(v) => Some(v.remove(index)),
            None => self.inline[index].take(),
        };
        self.len -= 1;

        // 内联区需要手工把后面的元素往前挪一格。
        if self.spill.is_none() {
            for i in index..self.len {
                self.inline[i] = self.inline[i + 1].take();
            }
        }
        removed
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        (0..self.len).filter_map(move |i| self.get(i))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ {
        /// 两个分支的迭代器类型不同，用一个极小的枚举把它们统一起来。
        enum Either<A, B> {
            A(A),
            B(B),
        }

        impl<A, B> Iterator for Either<A, B>
        where
            A: Iterator,
            B: Iterator<Item = A::Item>,
        {
            type Item = A::Item;

            fn next(&mut self) -> Option<Self::Item> {
                match self {
                    Either::A(a) => a.next(),
                    Either::B(b) => b.next(),
                }
            }
        }

        // 注意：这里不能写成 `(0..len).filter_map(|i| self.get_mut(i))`——
        // 闭包捕获 `&mut self`，返回的引用会逃逸出闭包调用，借用检查器不允许。
        // 改成直接遍历内部存储：`iter_mut` 的每个元素本身就是 `&mut Option<T>`，
        // `as_mut()` 得到的 `&mut T` 生命周期来自元素而非闭包捕获，因此合法。
        match &mut self.spill {
            Some(v) => Either::B(v.iter_mut()),
            None => Either::A(self.inline.iter_mut().filter_map(|slot| slot.as_mut())),
        }
    }

    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.iter().cloned().collect()
    }

    pub fn into_vec(mut self) -> Vec<T> {
        match self.spill.take() {
            Some(v) => v,
            None => {
                let mut out = Vec::with_capacity(self.len);
                for slot in self.inline.iter_mut() {
                    if let Some(v) = slot.take() {
                        out.push(v);
                    }
                }
                out
            }
        }
    }
}

impl<T, const N: usize> fmt::Debug for SmallVec<T, N>
where
    T: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T, const N: usize> Clone for SmallVec<T, N>
where
    T: Clone,
{
    fn clone(&self) -> Self {
        let mut out = Self::new();
        for v in self.iter() {
            out.push(v.clone());
        }
        out
    }
}

impl<T, const N: usize> Extend<T> for SmallVec<T, N> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for v in iter {
            self.push(v);
        }
    }
}

impl<T, const N: usize> FromIterator<T> for SmallVec<T, N> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut out = Self::new();
        out.extend(iter);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_inline_until_full() {
        let mut v: SmallVec<i32, 4> = SmallVec::new();
        for i in 0..4 {
            v.push(i);
        }
        assert_eq!(v.len(), 4);
        assert!(v.is_inline());
        assert_eq!(v.capacity(), 4);
        assert_eq!(v.iter().copied().collect::<Vec<_>>(), vec![0, 1, 2, 3]);
    }

    #[test]
    fn spills_to_heap_and_keeps_order() {
        let mut v: SmallVec<i32, 2> = SmallVec::new();
        v.push(1);
        v.push(2);
        assert!(v.is_inline());
        v.push(3);
        assert!(!v.is_inline());
        assert_eq!(v.len(), 3);
        assert_eq!(v.get(2), Some(&3));
        assert_eq!(v.iter().copied().collect::<Vec<_>>(), vec![1, 2, 3]);
    }

    #[test]
    fn pop_after_spill_then_push_again() {
        let mut v: SmallVec<i32, 2> = SmallVec::new();
        v.extend([1, 2, 3]);
        assert_eq!(v.pop(), Some(3));
        assert_eq!(v.pop(), Some(2));
        // 溢出后即使长度回到内联容量以内也不搬回去（避免反复搬运）。
        assert!(!v.is_inline());
        v.push(9);
        assert_eq!(v.to_vec(), vec![1, 9]);
    }

    #[test]
    fn get_out_of_range_is_none() {
        let v: SmallVec<i32, 2> = SmallVec::from_iter([1]);
        assert_eq!(v.get(1), None);
        assert_eq!(v.get(usize::MAX), None);
        assert_eq!(v.first(), Some(&1));
        assert_eq!(v.last(), Some(&1));
        let mut empty: SmallVec<i32, 2> = SmallVec::new();
        assert_eq!(empty.last(), None);
        assert_eq!(empty.pop(), None);
    }

    #[test]
    fn remove_shifts_inline_elements() {
        let mut v: SmallVec<i32, 4> = SmallVec::from_iter([10, 20, 30, 40]);
        assert_eq!(v.remove(1), Some(20));
        assert_eq!(v.to_vec(), vec![10, 30, 40]);
        assert_eq!(v.remove(10), None);

        let mut big: SmallVec<i32, 2> = SmallVec::from_iter([1, 2, 3, 4]);
        assert_eq!(big.remove(0), Some(1));
        assert_eq!(big.to_vec(), vec![2, 3, 4]);
    }

    #[test]
    fn truncate_and_clear() {
        let mut v: SmallVec<i32, 4> = SmallVec::from_iter([1, 2, 3, 4]);
        v.truncate(2);
        assert_eq!(v.to_vec(), vec![1, 2]);
        v.clear();
        assert!(v.is_empty());
        assert_eq!(v.iter().count(), 0);
        v.push(5);
        assert_eq!(v.to_vec(), vec![5]);
    }

    #[test]
    fn into_vec_preserves_values() {
        let mut v: SmallVec<String, 2> = SmallVec::new();
        v.push("a".to_string());
        v.push("b".to_string());
        assert_eq!(v.into_vec(), vec!["a".to_string(), "b".to_string()]);

        let mut v: SmallVec<String, 1> = SmallVec::new();
        v.push("x".to_string());
        v.push("y".to_string());
        assert_eq!(v.into_vec(), vec!["x".to_string(), "y".to_string()]);
    }

    #[test]
    fn mutable_iteration_and_clone() {
        let mut v: SmallVec<i32, 3> = SmallVec::from_iter([1, 2]);
        for x in v.iter_mut() {
            *x *= 2;
        }
        let c = v.clone();
        assert_eq!(c.to_vec(), vec![2, 4]);
        assert!(format!("{c:?}").contains('2'));
    }

    #[test]
    fn zero_inline_capacity_goes_straight_to_heap() {
        let mut v: SmallVec<i32, 0> = SmallVec::new();
        v.push(1);
        assert!(!v.is_inline());
        assert_eq!(v.to_vec(), vec![1]);
    }
}