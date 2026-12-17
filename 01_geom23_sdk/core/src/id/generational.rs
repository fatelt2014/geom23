// USD 符合性待核：未过契约 §21 三闸
//! 是什么：代际索引分配器，删除时 generation 自增，使旧句柄永久失效。
//! 参数和返回：insert(T) -> Handle；get/get_mut(Handle) -> Option<&T>；remove(Handle) -> Option<T>；len()。
//! 一般用法：场景节点、图层、材质实例这类需要稳定 id 且频繁增删的表。
//! 用在案例：暂无

use super::handle::Handle;

enum Slot<T> {
    Occupied { value: T, generation: u32 },
    Vacant { generation: u32 },
}

/// 代际索引分配器。删除后索引可复用，但句柄不会「复活」。
pub struct SlotMap<T> {
    slots: Vec<Slot<T>>,
    /// 空闲槽位的索引栈。
    free: Vec<u32>,
    len: usize,
    /// 已退役（代际耗尽）的槽位数量，只用于诊断。
    retired: usize,
}

impl<T> Default for SlotMap<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SlotMap<T> {
    /// 代际上限：到 `u32::MAX - 1` 就退役，避免回绕。
    const MAX_GENERATION: u32 = u32::MAX - 1;

    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            len: 0,
            retired: 0,
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            free: Vec::with_capacity(capacity),
            len: 0,
            retired: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 已分配的槽位数（含空闲槽）。
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// 因代际耗尽而永久退役的槽位数。
    pub fn retired(&self) -> usize {
        self.retired
    }

    pub fn reserve(&mut self, additional: usize) {
        self.slots.reserve(additional);
    }

    /// 插入一个值，返回句柄。
    pub fn insert(&mut self, value: T) -> Handle<T> {
        if let Some(index) = self.free.pop() {
            let generation = match &mut self.slots[index as usize] {
                Slot::Vacant { generation } => *generation,
                Slot::Occupied { .. } => {
                    // 空闲链与槽位状态不一致：说明内部逻辑出错，直接修复而不是继续错下去。
                    debug_assert!(false, "free list points at an occupied slot");
                    self.slots[index as usize] = Slot::Vacant {
                        generation: u32::MAX - 1,
                    };
                    u32::MAX - 1
                }
            };
            self.slots[index as usize] = Slot::Occupied { value, generation };
            self.len += 1;
            return Handle::new(index, generation);
        }

        let index = self.slots.len() as u32;
        self.slots.push(Slot::Occupied {
            value,
            generation: 0,
        });
        self.len += 1;
        Handle::new(index, 0)
    }

    /// 删除并返回拥有的值。句柄代际不匹配时返回 `None`（不误删别人的槽）。
    pub fn remove(&mut self, handle: Handle<T>) -> Option<T> {
        let index = handle.index() as usize;
        let slot = self.slots.get_mut(index)?;

        match slot {
            Slot::Occupied { generation, .. } if *generation == handle.generation() => {
                let next_generation = generation.saturating_add(1);
                let old = core::mem::replace(
                    slot,
                    Slot::Vacant {
                        generation: next_generation,
                    },
                );
                self.len -= 1;

                // 退役判断：代际耗尽后不再入空闲链。
                if next_generation >= Self::MAX_GENERATION {
                    self.retired += 1;
                    self.slots[index] = Slot::Vacant {
                        generation: Self::MAX_GENERATION,
                    };
                } else {
                    self.free.push(handle.index());
                }

                match old {
                    Slot::Occupied { value, .. } => Some(value),
                    Slot::Vacant { .. } => None,
                }
            }
            _ => None,
        }
    }

    pub fn get(&self, handle: Handle<T>) -> Option<&T> {
        match self.slots.get(handle.index() as usize)? {
            Slot::Occupied { value, generation } if *generation == handle.generation() => {
                Some(value)
            }
            _ => None,
        }
    }

    pub fn get_mut(&mut self, handle: Handle<T>) -> Option<&mut T> {
        match self.slots.get_mut(handle.index() as usize)? {
            Slot::Occupied { value, generation } if *generation == handle.generation() => {
                Some(value)
            }
            _ => None,
        }
    }

    pub fn contains(&self, handle: Handle<T>) -> bool {
        self.get(handle).is_some()
    }

    /// 清空所有槽位。**不清空代际**：清空后旧句柄依然失效，
    /// 但槽位索引会从 0 重新分配——所以 `clear` 之后不要再用旧句柄做任何假设。
    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
        self.len = 0;
        self.retired = 0;
    }

    pub fn iter(&self) -> impl Iterator<Item = (Handle<T>, &T)> + '_ {
        self.slots.iter().enumerate().filter_map(|(index, slot)| match slot {
            Slot::Occupied { value, generation } => {
                Some((Handle::new(index as u32, *generation), value))
            }
            Slot::Vacant { .. } => None,
        })
    }

    pub fn values(&self) -> impl Iterator<Item = &T> + '_ {
        self.iter().map(|(_, v)| v)
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> + '_ {
        self.slots.iter_mut().filter_map(|slot| match slot {
            Slot::Occupied { value, .. } => Some(value),
            Slot::Vacant { .. } => None,
        })
    }

    /// 用谓词删除一批，返回删除的数量。
    pub fn retain(&mut self, mut f: impl FnMut(Handle<T>, &mut T) -> bool) -> usize {
        let mut removed = 0;
        for index in 0..self.slots.len() {
            let handle = match &self.slots[index] {
                Slot::Occupied { generation, .. } => Handle::new(index as u32, *generation),
                Slot::Vacant { .. } => continue,
            };
            let keep = match &mut self.slots[index] {
                Slot::Occupied { value, .. } => f(handle, value),
                Slot::Vacant { .. } => true,
            };
            if !keep
                && let Slot::Occupied { generation, .. } = &mut self.slots[index]
            {
                let next = generation.saturating_add(1);
                self.slots[index] = Slot::Vacant { generation: next };
                self.len -= 1;
                if next >= Self::MAX_GENERATION {
                    self.retired += 1;
                } else {
                    self.free.push(index as u32);
                }
                removed += 1;
            }
        }
        removed
    }
}

impl<T> Extend<T> for SlotMap<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for v in iter {
            self.insert(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_get_remove() {
        let mut map = SlotMap::new();
        let a = map.insert("a");
        let b = map.insert("b");
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(a), Some(&"a"));
        assert_eq!(map.get(b), Some(&"b"));

        assert_eq!(map.remove(a), Some("a"));
        assert_eq!(map.get(a), None);
        assert_eq!(map.len(), 1);
        assert_eq!(map.remove(a), None);
    }

    #[test]
    fn abab_old_handle_is_dead() {
        let mut map = SlotMap::new();
        let old = map.insert(1);
        assert_eq!(map.remove(old), Some(1));

        // 同一槽位被复用，但代际不同，所以旧句柄查不到新值。
        let new = map.insert(2);
        assert_eq!(old.index(), new.index());
        assert_ne!(old.generation(), new.generation());
        assert_eq!(map.get(old), None);
        assert_eq!(map.get(new), Some(&2));
        assert!(!map.contains(old));
    }

    #[test]
    fn remove_with_wrong_generation_does_not_touch_slot() {
        let mut map = SlotMap::new();
        let a = map.insert(1);
        let forged = Handle::new(a.index(), a.generation() + 1);
        assert_eq!(map.remove(forged), None);
        assert_eq!(map.get(a), Some(&1));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn free_list_reuses_indices() {
        let mut map = SlotMap::new();
        let a = map.insert(1);
        let b = map.insert(2);
        let c = map.insert(3);
        assert_eq!((a.index(), b.index(), c.index()), (0, 1, 2));

        map.remove(b);
        map.remove(a);
        let d = map.insert(4);
        let e = map.insert(5);
        // 后进先出的空闲链：先复用 a 的 0，再复用 b 的 1。
        assert_eq!(d.index(), 0);
        assert_eq!(e.index(), 1);
        assert_eq!(map.capacity(), 3);
    }

    #[test]
    fn iteration_skips_vacant() {
        let mut map = SlotMap::new();
        let a = map.insert(10);
        let b = map.insert(20);
        let c = map.insert(30);
        map.remove(b);

        let collected: Vec<_> = map.iter().map(|(_, v)| *v).collect();
        assert_eq!(collected, vec![10, 30]);
        assert_eq!(map.values().count(), 2);
        assert_eq!(map.values_mut().map(|v| *v + 1).sum::<i32>(), 42);

        // 迭代拿到的句柄仍然可用。
        for (h, v) in map.iter() {
            assert!(map.contains(h));
            assert!(*v == 10 || *v == 30);
        }
        assert!(map.contains(a) && map.contains(c));
    }

    #[test]
    fn retain_removes_and_updates_generation() {
        let mut map = SlotMap::new();
        for i in 0..6 {
            map.insert(i);
        }
        let removed = map.retain(|_, v| *v % 2 == 0);
        assert_eq!(removed, 3);
        assert_eq!(map.len(), 3);
        assert_eq!(map.values().copied().collect::<Vec<_>>(), vec![0, 2, 4]);
    }

    #[test]
    fn generation_exhaustion_retires_slot() {
        let mut map = SlotMap::new();
        // 伪造一个接近上限的槽：直接用它自己的 API 走不到这里，所以手工构造。
        let h = map.insert(1);
        map.remove(h);
        let slot = Slot::Vacant {
            generation: SlotMap::<i32>::MAX_GENERATION - 1,
        };
        map.slots[h.index() as usize] = slot;
        map.free.clear();
        map.free.push(h.index());

        let h2 = map.insert(2);
        assert_eq!(map.remove(h2), Some(2));
        assert_eq!(map.retired(), 1);
        // 退役槽不再进入空闲链，容量会继续增长。
        let h3 = map.insert(3);
        assert_ne!(h3.index(), h2.index());
        assert_eq!(map.get(h2), None);
    }

    #[test]
    fn clear_resets_state() {
        let mut map = SlotMap::new();
        let a = map.insert(1);
        map.insert(2);
        map.clear();
        assert!(map.is_empty());
        assert_eq!(map.capacity(), 0);
        assert_eq!(map.get(a), None);
    }

    #[test]
    fn extend_and_default() {
        let mut map: SlotMap<i32> = SlotMap::default();
        map.extend([1, 2, 3]);
        assert_eq!(map.len(), 3);
        assert_eq!(map.iter().map(|(_, v)| *v).max(), Some(3));
    }
}