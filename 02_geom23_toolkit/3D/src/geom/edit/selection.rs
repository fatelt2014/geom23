// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**选区 `Sel`**——点/边/面三域各自的位图，一个时刻只有一域是主域。
//! 参数和返回：`Sel::{new, kind, set_kind, clear, set, toggle, remove, contains, count, faces, edges}`；
//!   `affected_vertices(&PolygonTopology) -> Vec<u32>`。
//! 一般用法：`sel.set(ElemKind::Face, 0, false)` 选一个面；操作里用 `sel.faces()` 取面号。
//! 用在案例：`geom23-demo-editmod`（点选、面板元素类型、操作前置检查）
//!
//! ## 为什么是位图
//!
//! 立方体只有 8 个点，但拖选到 10 万个点时，`Vec<Element>` 的「是否已选」查询是 O(n)，
//! 每次框选/重绘都退化成 O(n²)。位图三件事都是 O(1)：选中、取消、查询；遍历只花 popcount。
//! 一份 `Vec<u64>` 对 1 万个点只有 1.25 KB。
//!
//! ## 只有一个主域
//!
//! 文档 §4.3 定的是「一个时刻只写当前 `ElemKind` 的域」，其余两域**派生**：
//! - 选面 → 点域由 `affected_vertices` 从面的角表算出来；
//! - 选边 → 点域是这条边两个端点；
//! - 选点 → 点域就是它自己。
//!
//! 这样「点/边/面混选」在数据结构层不存在歧义（第一版也不支持混选，见 §4.2 否定规则）。
//! **边域的位号是 `PolygonTopology::edge_index` 的稠密下标**，不是 `EdgeId` 本身——
//! `EdgeId` 是 `{a,b}` 两个 u32，压不进位图。

use super::sketch::FaceId;
use super::topology::PolygonTopology;
use crate::geom::ops::topology::EdgeId;

/// 元素类型：编辑模式下「点 / 边 / 面」三选一。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ElemKind {
    #[default]
    Vertex,
    Edge,
    Face,
}

impl ElemKind {
    pub const ALL: [ElemKind; 3] = [ElemKind::Vertex, ElemKind::Edge, ElemKind::Face];

    /// 面板上的中文名（案例直接显示，别处不许再写一遍）。
    pub fn label(self) -> &'static str {
        match self {
            ElemKind::Vertex => "点",
            ElemKind::Edge => "边",
            ElemKind::Face => "面",
        }
    }

    /// 面板键后缀（`em.elem.face` 这类），稳定、可存日志。
    pub fn key(self) -> &'static str {
        match self {
            ElemKind::Vertex => "vertex",
            ElemKind::Edge => "edge",
            ElemKind::Face => "face",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

/// 可增长的位图：按下标置位，长度不够自动补零。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bits {
    words: Vec<u64>,
    len: usize,
}

impl Bits {
    pub fn new(len: usize) -> Self {
        Self {
            words: vec![0; len.div_ceil(64)],
            len,
        }
    }

    /// 位图「覆盖到的最大下标 + 1」。**不是**置位数。
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    pub fn get(&self, index: usize) -> bool {
        let word = index / 64;
        self.words.get(word).is_some_and(|w| w & (1 << (index % 64)) != 0)
    }

    pub fn insert(&mut self, index: usize) {
        let word = index / 64;
        if self.words.len() <= word {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= 1 << (index % 64);
        self.len = self.len.max(index + 1);
    }

    pub fn remove(&mut self, index: usize) {
        let word = index / 64;
        if let Some(slot) = self.words.get_mut(word) {
            *slot &= !(1 << (index % 64));
        }
    }

    pub fn clear(&mut self) {
        self.words.clear();
        self.len = 0;
    }

    /// 置位数。
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// 升序遍历置位下标。
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(word, &bits)| {
            let mut bits = bits;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let bit = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                Some(word * 64 + bit)
            })
        })
    }
}

/// 选区：三域位图 + 当前主域。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sel {
    kind: ElemKind,
    verts: Bits,
    edges: Bits,
    faces: Bits,
}

impl Sel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn kind(&self) -> ElemKind {
        self.kind
    }

    /// 换主域：**会清空整份选区**（换类型等于换纪元，别偷偷留一半）。
    pub fn set_kind(&mut self, kind: ElemKind) {
        if self.kind != kind {
            self.clear();
            self.kind = kind;
        }
    }

    pub fn clear(&mut self) {
        self.verts.clear();
        self.edges.clear();
        self.faces.clear();
    }

    pub fn bits(&self, kind: ElemKind) -> &Bits {
        match kind {
            ElemKind::Vertex => &self.verts,
            ElemKind::Edge => &self.edges,
            ElemKind::Face => &self.faces,
        }
    }

    fn bits_mut(&mut self, kind: ElemKind) -> &mut Bits {
        match kind {
            ElemKind::Vertex => &mut self.verts,
            ElemKind::Edge => &mut self.edges,
            ElemKind::Face => &mut self.faces,
        }
    }

    pub fn contains(&self, kind: ElemKind, index: usize) -> bool {
        self.bits(kind).get(index)
    }

    pub fn count(&self) -> usize {
        self.bits(self.kind).count()
    }

    pub fn count_of(&self, kind: ElemKind) -> usize {
        self.bits(kind).count()
    }

    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    /// 选中一个元素。`additive == false` 时先只清空**本域**（Shift 加选走 `true`）。
    ///
    /// 传入的 `kind` 与当前主域不同时，整份选区换域（等价 `set_kind` 再选）。
    pub fn set(&mut self, kind: ElemKind, index: usize, additive: bool) {
        self.set_kind(kind);
        if !additive {
            self.bits_mut(kind).clear();
        }
        self.bits_mut(kind).insert(index);
    }

    /// 反选一个元素（`additive` 语义同上）。
    pub fn toggle(&mut self, kind: ElemKind, index: usize, additive: bool) {
        self.set_kind(kind);
        if !additive {
            self.bits_mut(kind).clear();
        }
        if self.contains(kind, index) {
            self.bits_mut(kind).remove(index);
        } else {
            self.bits_mut(kind).insert(index);
        }
    }

    pub fn remove(&mut self, kind: ElemKind, index: usize) {
        self.bits_mut(kind).remove(index);
    }

    /// 当前主域被选中的下标（升序）。
    pub fn list(&self) -> Vec<usize> {
        self.bits(self.kind).iter().collect()
    }

    pub fn faces(&self) -> Vec<FaceId> {
        self.bits(ElemKind::Face).iter().map(FaceId).collect()
    }

    /// 当前主域选中的边 id（按 `PolygonTopology` 的稠密下标反查）。
    pub fn edges(&self, topo: &PolygonTopology) -> Vec<EdgeId> {
        self.bits(ElemKind::Edge)
            .iter()
            .filter_map(|index| topo.edges().get(index).map(|e| e.id))
            .collect()
    }

    /// 选区牵到的顶点（升序去重）：选面取面的角，选边取两端，选点就是自己。
    ///
    /// 空选区返回空 `Vec`——「空选 = 全选」是**操作**的语义，不是选区的事。
    pub fn affected_vertices(&self, topo: &PolygonTopology) -> Vec<u32> {
        let mut out: Vec<u32> = match self.kind {
            ElemKind::Vertex => self.verts.iter().map(|v| v as u32).collect(),
            ElemKind::Edge => {
                let mut v = Vec::new();
                for edge in self.edges(topo) {
                    v.push(edge.a);
                    v.push(edge.b);
                }
                v
            }
            ElemKind::Face => {
                let mut v = Vec::new();
                for face in self.faces() {
                    v.extend_from_slice(topo.face(face.index()));
                }
                v
            }
        };
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::edit::sketch::Sketch;

    #[test]
    fn bits_grow_on_demand_and_count_exactly() {
        let mut bits = Bits::new(0);
        assert_eq!(bits.count(), 0);
        bits.insert(70);
        bits.insert(3);
        bits.insert(3);
        assert_eq!(bits.count(), 2, "重复置位不算两次");
        assert_eq!(bits.len(), 71);
        assert_eq!(bits.iter().collect::<Vec<_>>(), vec![3, 70]);
        bits.remove(70);
        assert_eq!(bits.count(), 1);
        bits.clear();
        assert_eq!(bits.len(), 0);
    }

    #[test]
    fn selecting_a_face_derives_its_corners() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        assert_eq!(sel.count(), 1);
        assert_eq!(sel.affected_vertices(&topo), vec![4, 5, 6, 7]);
        assert!(!sel.is_empty());
        // 非加选会替换（先清本域）
        sel.set(ElemKind::Face, 1, false);
        assert_eq!(sel.faces(), vec![FaceId(1)]);
        // 加选累加
        sel.set(ElemKind::Face, 0, true);
        assert_eq!(sel.count(), 2);
    }

    #[test]
    fn selecting_an_edge_derives_both_ends() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        let index = topo.edge_index(EdgeId::new(2, 6)).unwrap();
        let mut sel = Sel::new();
        sel.set(ElemKind::Edge, index, false);
        let mut ends = sel.affected_vertices(&topo);
        ends.sort_unstable();
        assert_eq!(ends, vec![2, 6]);
        assert_eq!(sel.edges(&topo), vec![EdgeId::new(2, 6)]);
    }

    #[test]
    fn switching_kind_clears_the_old_domain() {
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 3, false);
        assert_eq!(sel.count_of(ElemKind::Face), 1);
        sel.set_kind(ElemKind::Vertex);
        assert_eq!(sel.count_of(ElemKind::Face), 0, "换域必须清空");
        assert_eq!(sel.count(), 0);
    }

    #[test]
    fn toggling_removes_then_adds() {
        let mut sel = Sel::new();
        sel.set(ElemKind::Vertex, 2, false);
        sel.toggle(ElemKind::Vertex, 2, true);
        assert!(sel.is_empty());
        sel.toggle(ElemKind::Vertex, 2, true);
        assert_eq!(sel.count(), 1);
    }
}
