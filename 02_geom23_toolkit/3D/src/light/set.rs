// USD 符合性待核：未过契约 §21 三闸
//! 是什么：有上限的灯光集合与当前选中。
//! 参数和返回：增删、上限检查、选中切换。
//! 一般用法：超出上限要拒绝并提示，不要静默丢弃。
//! 用在案例：3D 案例 的灯光面板

use core::slice::Iter;

// Toolkit-3d：灯集合的容量与选中夹逼（来源：geometry 案例 `suns` + `sun` 两个字段）。

/// 有容量上限的灯集合，附带一个永远有效的「当前选中」。
///
/// `L` 是调用方自己的灯类型：本类型不知道灯的字段，只负责**数量上限**与**选中索引**。
#[derive(Clone, Debug)]
pub struct LampList<L> {
    lights: Vec<L>,
    /// 上限。0 表示「一盏也放不进来」，这是合法配置（用来临时禁用灯光编辑）。
    capacity: usize,
    /// 上次选中的下标。可能已失效（删灯后 linger），**对外一律经 `clamped()` 取**。
    selected: usize,
}

impl<L> LampList<L> {
    /// 容量上限由调用方给：SDK 不预设「四盏太阳」这类业务数字。
    pub fn new(capacity: usize) -> Self {
        Self {
            lights: Vec::new(),
            capacity,
            selected: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.lights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lights.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.lights.len() >= self.capacity
    }

    pub fn iter(&self) -> Iter<'_, L> {
        self.lights.iter()
    }

    pub fn get(&self, index: usize) -> Option<&L> {
        self.lights.get(index)
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut L> {
        self.lights.get_mut(index)
    }

    /// 当前选中下标；空集合返回 `None`（「选中的第几盏」在没有灯时不成立）。
    pub fn selected(&self) -> Option<usize> {
        if self.lights.is_empty() {
            None
        } else {
            Some(self.clamped())
        }
    }

    /// 选中下标夹到 `[0, len)`。先夹再取，所以删灯后不需要调用方再补一次 `min`。
    fn clamped(&self) -> usize {
        self.selected.min(self.lights.len().saturating_sub(1))
    }

    pub fn current(&self) -> Option<&L> {
        self.lights.get(self.clamped())
    }

    pub fn current_mut(&mut self) -> Option<&mut L> {
        let index = self.clamped();
        self.lights.get_mut(index)
    }

    /// 选中第 `index` 盏：越界（或空集合）不改动已有选中，返回 `false`。
    ///
    /// 返回布尔而不是 panic：面板/快捷键点到一个刚被删掉的槽是正常输入，不是程序错误。
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.lights.len() {
            self.selected = index;
            true
        } else {
            false
        }
    }

    /// 追加一盏灯，返回它的下标；已满返回 `None`（**不静默丢弃调用方的灯**，由调用方决定提示）。
    ///
    /// 成功后选中移到新灯——「加完就调新的那盏」是摆灯时的默认意图，省得调用方再 `select` 一次。
    pub fn add(&mut self, light: L) -> Option<usize> {
        if self.is_full() {
            return None;
        }
        self.lights.push(light);
        self.selected = self.lights.len() - 1;
        Some(self.selected)
    }

    /// 删最后一盏并返回它；空集合返回 `None`。
    ///
    /// 删完选中自动夹回范围（`clamped()`），因此不会出现「删到只剩一盏但选中还是 #3」。
    pub fn remove_last(&mut self) -> Option<L> {
        self.lights.pop()
    }

    /// 清空灯与选中。
    pub fn clear(&mut self) {
        self.lights.clear();
        self.selected = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_stops_at_capacity_and_selects_newest() {
        let mut set = LampList::new(3);
        assert_eq!(set.add(1u32), Some(0));
        assert_eq!(set.selected(), Some(0));
        assert_eq!(set.add(2u32), Some(1));
        assert_eq!(set.selected(), Some(1));
        assert_eq!(set.add(3u32), Some(2));
        assert_eq!(set.selected(), Some(2));
        // 满了：不放进来、不改选中，返回 None。
        assert!(set.is_full());
        assert_eq!(set.add(4u32), None);
        assert_eq!(set.len(), 3);
        assert_eq!(set.selected(), Some(2));
    }

    #[test]
    fn zero_capacity_accepts_nothing() {
        let mut set = LampList::new(0);
        assert_eq!(set.add(1u8), None);
        assert!(set.is_empty());
        assert!(set.is_full());
        assert_eq!(set.selected(), None);
        assert!(set.current().is_none());
    }

    #[test]
    fn remove_last_clamps_selection() {
        let mut set = LampList::new(8);
        for i in 0..4 {
            set.add(i);
        }
        set.select(3);
        assert_eq!(set.selected(), Some(3));
        assert_eq!(set.remove_last(), Some(3));
        // 删掉了选中的那盏（最后一盏）：选中夹到新的最后一盏 #2。
        assert_eq!(set.selected(), Some(2));
        assert_eq!(set.remove_last(), Some(2));
        assert_eq!(set.remove_last(), Some(1));
        assert_eq!(set.selected(), Some(0));
        assert_eq!(set.remove_last(), Some(0));
        // 空了：选中不存在，继续删返回 None，不 panic。
        assert_eq!(set.selected(), None);
        assert_eq!(set.remove_last(), None);
        assert!(set.is_empty());
    }

    #[test]
    fn selection_clamps_after_shrinking_from_far_index() {
        let mut set = LampList::new(4);
        for i in 0..4 {
            set.add(i);
        }
        set.select(2);
        // 连删两盏：删除前选中 #2 还在，删到长度 2 时夹到 #1。
        set.remove_last();
        set.remove_last();
        assert_eq!(set.len(), 2);
        assert_eq!(set.selected(), Some(1));
        assert_eq!(set.current().copied(), Some(1));
    }

    #[test]
    fn select_rejects_out_of_range_without_changing_state() {
        let mut set = LampList::new(4);
        set.add('a');
        set.add('b');
        assert!(set.select(1));
        assert!(!set.select(2));
        assert!(!set.select(99));
        assert_eq!(set.selected(), Some(1));
        assert_eq!(set.current().copied(), Some('b'));
    }

    #[test]
    fn current_mut_edits_the_selected_light() {
        let mut set = LampList::new(4);
        set.add(10i32);
        set.add(20i32);
        set.select(0);
        *set.current_mut().unwrap() += 5;
        assert_eq!(set.get(0), Some(&15));
        assert_eq!(set.get(1), Some(&20));
        assert_eq!(set.iter().copied().collect::<Vec<_>>(), vec![15, 20]);
    }

    #[test]
    fn clear_resets_selection_but_keeps_capacity() {
        let mut set = LampList::new(2);
        set.add(1u8);
        set.add(2u8);
        set.clear();
        assert!(set.is_empty());
        assert_eq!(set.selected(), None);
        assert_eq!(set.capacity(), 2);
        // 清空后还能继续加，上限没被清掉。
        assert_eq!(set.add(3u8), Some(0));
    }
}