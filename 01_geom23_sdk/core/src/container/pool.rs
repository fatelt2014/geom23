// USD 符合性待核：未过契约 §21 三闸
//! 是什么：定长对象池 Pool，槽位复用，避免运行期反复分配。
//! 参数和返回：Pool::with_capacity(n)；insert(T) -> Handle；get/get_mut(Handle)；remove(Handle)；len()。
//! 一般用法：启动时按上限建池，运行期只 insert/remove，句柄失效后槽位自动回收。
//! 用在案例：暂无

use core::mem;

/// 池中槽位的轻量句柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    index: u32,
    generation: u32,
}

impl Slot {
    pub const INVALID: Self = Self {
        index: u32::MAX,
        generation: u32::MAX,
    };

    pub const fn index(self) -> u32 {
        self.index
    }

    pub const fn generation(self) -> u32 {
        self.generation
    }

    pub const fn is_valid(self) -> bool {
        self.index != u32::MAX
    }
}

struct Entry<T> {
    value: T,
    generation: u32,
    occupied: bool,
}

/// 定长对象池。
pub struct Pool<T> {
    entries: Vec<Entry<T>>,
    free: Vec<u32>,
    used: usize,
}

impl<T: Default> Pool<T> {
    /// 预填充 `capacity` 个默认值。
    pub fn new(capacity: usize) -> Self {
        let mut entries = Vec::with_capacity(capacity);
        let mut free = Vec::with_capacity(capacity);
        for i in 0..capacity {
            entries.push(Entry {
                value: T::default(),
                generation: 0,
                occupied: false,
            });
            // 逆序入栈，保证第一次 acquire 拿到索引 0。
            free.push((capacity - 1 - i) as u32);
        }
        Self {
            entries,
            free,
            used: 0,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::new(capacity)
    }
}

impl<T> Pool<T> {
    const MAX_GENERATION: u32 = u32::MAX - 1;

    /// 取一个空闲槽位。池满返回 `None`。
    pub fn acquire(&mut self) -> Option<Slot> {
        let index = self.free.pop()?;
        let entry = &mut self.entries[index as usize];
        entry.occupied = true;
        self.used += 1;
        Some(Slot {
            index,
            generation: entry.generation,
        })
    }

    /// 归还槽位。句柄无效或已归还时返回 `false`（不误回收别人的槽）。
    pub fn release(&mut self, slot: Slot) -> bool {
        let index = slot.index as usize;
        let entry = match self.entries.get_mut(index) {
            Some(e) => e,
            None => return false,
        };
        if !entry.occupied || entry.generation != slot.generation {
            return false;
        }
        entry.occupied = false;
        entry.generation = entry.generation.saturating_add(1);
        self.used -= 1;

        // 代际耗尽：退役该槽，不再复用。
        if entry.generation < Self::MAX_GENERATION {
            self.free.push(slot.index);
        }
        true
    }

    fn entry(&self, slot: Slot) -> Option<&Entry<T>> {
        let e = self.entries.get(slot.index as usize)?;
        if e.occupied && e.generation == slot.generation {
            Some(e)
        } else {
            None
        }
    }

    pub fn get(&self, slot: Slot) -> Option<&T> {
        self.entry(slot).map(|e| &e.value)
    }

    pub fn get_mut(&mut self, slot: Slot) -> Option<&mut T> {
        let index = slot.index as usize;
        let e = self.entries.get_mut(index)?;
        if e.occupied && e.generation == slot.generation {
            Some(&mut e.value)
        } else {
            None
        }
    }

    /// 在池中就地重置一个元素（`T: Default`）。返回是否成功。
    pub fn reset_value(&mut self, slot: Slot) -> bool
    where
        T: Default,
    {
        match self.get_mut(slot) {
            Some(v) => {
                *v = T::default();
                true
            }
            None => false,
        }
    }

    pub fn len(&self) -> usize {
        self.used
    }

    pub fn capacity(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.used == 0
    }

    /// 所有槽位归还（元素保留，代际自增，旧句柄失效）。
    pub fn clear(&mut self) {
        self.free.clear();
        for (i, e) in self.entries.iter_mut().enumerate() {
            if e.occupied {
                e.occupied = false;
                e.generation = e.generation.saturating_add(1);
            }
            self.free.push(i as u32);
        }
        // 逆序，让下一次 acquire 从索引 0 开始。
        self.free.reverse();
        self.used = 0;
    }

    pub fn iter(&self) -> impl Iterator<Item = (Slot, &T)> + '_ {
        self.entries.iter().enumerate().filter_map(|(i, e)| {
            if !e.occupied {
                return None;
            }
            Some((
                Slot {
                    index: i as u32,
                    generation: e.generation,
                },
                &e.value,
            ))
        })
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Slot, &mut T)> + '_ {
        self.entries.iter_mut().enumerate().filter_map(|(i, e)| {
            if !e.occupied {
                return None;
            }
            let slot = Slot {
                index: i as u32,
                generation: e.generation,
            };
            Some((slot, &mut e.value))
        })
    }

    /// 交换两个槽位的值。用于「交换删除」式的紧凑化。
    pub fn swap_values(a: &mut T, b: &mut T) {
        mem::swap(a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default, Debug, PartialEq)]
    struct Particle {
        alive: bool,
        x: f32,
    }

    #[test]
    fn acquire_returns_first_index_first() {
        let mut pool: Pool<Particle> = Pool::new(4);
        assert_eq!(pool.capacity(), 4);
        let a = pool.acquire().unwrap();
        assert_eq!(a.index(), 0);
        let b = pool.acquire().unwrap();
        assert_eq!(b.index(), 1);
        assert_eq!(pool.len(), 2);
    }

    #[test]
    fn exhausted_pool_returns_none() {
        let mut pool: Pool<u32> = Pool::new(2);
        pool.acquire().unwrap();
        pool.acquire().unwrap();
        assert!(pool.acquire().is_none());
        assert_eq!(pool.len(), 2);
    }

    #[test]
    fn release_then_acquire_invalidates_old_slot() {
        let mut pool: Pool<u32> = Pool::new(2);
        let a = pool.acquire().unwrap();
        *pool.get_mut(a).unwrap() = 42;
        assert!(pool.release(a));
        assert_eq!(pool.get(a), None);

        let b = pool.acquire().unwrap();
        // 槽位复用，但代际不同，旧句柄取不到值。
        assert_eq!(b.index(), a.index());
        assert_ne!(b.generation(), a.generation());
        assert_eq!(pool.get(a), None);
    }

    #[test]
    fn double_release_is_rejected() {
        let mut pool: Pool<u32> = Pool::new(2);
        let a = pool.acquire().unwrap();
        assert!(pool.release(a));
        assert!(!pool.release(a));
        assert_eq!(pool.len(), 0);
    }

    #[test]
    fn values_persist_across_release() {
        let mut pool: Pool<u32> = Pool::new(1);
        let a = pool.acquire().unwrap();
        *pool.get_mut(a).unwrap() = 7;
        pool.release(a);

        let b = pool.acquire().unwrap();
        // 池不 drop 元素：新租户看到的是上一个租户留下的值。
        assert_eq!(*pool.get(b).unwrap(), 7);
        assert!(pool.reset_value(b));
        assert_eq!(*pool.get(b).unwrap(), 0);
    }

    #[test]
    fn invalid_slot_is_safe() {
        let pool: Pool<u32> = Pool::new(4);
        assert!(pool.get(Slot::INVALID).is_none());
        assert!(!Slot::INVALID.is_valid());

        let mut pool: Pool<u32> = Pool::new(1);
        let forged = Slot {
            index: 0,
            generation: 99,
        };
        assert!(!pool.release(forged));
        assert!(pool.get(forged).is_none());
    }

    #[test]
    fn iteration_and_clear() {
        let mut pool: Pool<u32> = Pool::new(4);
        let a = pool.acquire().unwrap();
        let b = pool.acquire().unwrap();
        *pool.get_mut(a).unwrap() = 1;
        *pool.get_mut(b).unwrap() = 2;

        assert_eq!(pool.iter().map(|(_, v)| *v).sum::<u32>(), 3);
        for (_, v) in pool.iter_mut() {
            *v *= 10;
        }
        assert_eq!(pool.iter().map(|(_, v)| *v).sum::<u32>(), 30);

        pool.clear();
        assert!(pool.is_empty());
        assert_eq!(pool.iter().count(), 0);
        // 清空后重新分配从 0 开始，且旧句柄失效。
        let c = pool.acquire().unwrap();
        assert_eq!(c.index(), 0);
        assert_eq!(pool.get(a), None);
    }
}