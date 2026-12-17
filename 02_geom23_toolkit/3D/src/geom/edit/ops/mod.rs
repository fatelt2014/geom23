// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编辑层的六个操作（`poke` / `triangulate` / `edge_face_add` / `subdivide_face` /
//!   `inset` / `extrude_region`）与它们共用的**结果读写器 `FaceSink`**。
//! 参数和返回：每个子模块都导出同一组四个函数：`available/ counts/ apply/ PARAMS`，由
//!   `edit::registry` 装进 `OPS` 表。`FaceSink::{new, copy_positions, copy_face, push_point,
//!   push_face, finish}`。
//! 一般用法：案例只调 `OPS[i].apply(...)`，不直接碰这些函数；补测试时直接调。
//! 用在案例：`geom23-demo-editmod`（操作面板每一项背后就是这里的一个模块）
//!
//! ## 统一形状（§4.3）
//!
//! ```text
//! available(&Sketch, &Sel) -> bool            // 按钮能不能点
//! counts(&Sketch, &PolygonTopology, &Sel, &Params) -> Counts   // 预算，纯算术
//! apply(&Sketch, &PolygonTopology, &Sel, &Params)
//!     -> (Option<Sketch>, Skipped)            // None = 一个面都没动
//! ```
//!
//! 四条纪律（违反就是 P0）：
//! 1. **不改输入**：`&Sketch` 进、`Option<Sketch>` 出，没有 `&mut`。
//! 2. **不建临时 `Mesh`**：`to_mesh` / `from_mesh` 是转换层的事，操作只在面表上算。
//! 3. **不读场景**：没有相机、没有变换矩阵、没有渲染器——操作是纯几何。
//! 4. **`None` 有话说**：什么都没做成要返回 `None` + `Skipped`，案例据此提示，不许静默。
//!
//! ## `Skipped` 的口径
//!
//! `out_of_range` = 下标/参数越界（选了个不存在的面、`cells = 0`）；
//! `not_applicable` = 下标合法但这个元素不适用（拿三角形去 `subdivide_face`、拿退化面去 `poke`）。
//! 两者都**不影响其余元素**：一个面跳过，别的面照做。

pub mod edge_face_add;
pub mod extrude_region;
pub mod inset;
pub mod poke;
pub mod subdivide_face;
pub mod triangulate;

use geom23_core::math::Vec3;

use super::sketch::Sketch;
use crate::geom::ops::extrude::Skipped;

/// 结果读写器：按预算一次分配，顺序追加点与面，最后装配成 `Sketch`。
///
/// 存在的唯一理由是把「`with_capacity` 一次到位」这条硬指标（§5.1）收在一处——
/// 六个操作谁都不许自己 `Vec::new()` 再涨。
pub struct FaceSink {
    positions: Vec<Vec3>,
    face_start: Vec<u32>,
    face_verts: Vec<u32>,
}

impl FaceSink {
    /// 按 `Counts` 预算一次分配。
    pub fn new(vertices: usize, faces: usize, corners: usize) -> Self {
        let mut face_start = Vec::with_capacity(faces + 1);
        face_start.push(0);
        Self {
            positions: Vec::with_capacity(vertices),
            face_start,
            face_verts: Vec::with_capacity(corners.max(1)),
        }
    }

    /// 把输入的顶点原样抄过来（新点从后面追加）。
    pub fn copy_positions(&mut self, sketch: &Sketch) {
        self.positions.extend_from_slice(sketch.positions());
    }

    pub fn push_point(&mut self, p: Vec3) -> u32 {
        self.positions.push(p);
        (self.positions.len() - 1) as u32
    }

    /// 追加一个面（角表原样，环序即绕序）。少于 3 个角直接忽略。
    pub fn push_face(&mut self, ids: &[u32]) {
        if ids.len() < 3 {
            return;
        }
        self.face_verts.extend_from_slice(ids);
        self.face_start.push(self.face_verts.len() as u32);
    }

    /// 原样抄一个面。
    pub fn copy_face(&mut self, sketch: &Sketch, face: usize) {
        let c = sketch.face(face);
        if c.len() < 3 {
            return;
        }
        self.face_verts.extend_from_slice(c);
        self.face_start.push(self.face_verts.len() as u32);
    }

    /// 抄一个面但把角映射到新点（挤出盖、内插内面用）。
    pub fn push_mapped_face(&mut self, source: &[u32], map: &[u32]) {
        if source.len() < 3 {
            return;
        }
        for &id in source {
            self.face_verts.push(map[id as usize]);
        }
        self.face_start.push(self.face_verts.len() as u32);
    }

    pub fn face_count(&self) -> usize {
        self.face_start.len() - 1
    }

    pub fn finish(self, revision: u32) -> Sketch {
        Sketch::from_csr(self.positions, self.face_start, self.face_verts, revision)
    }
}

/// 选区里的面号（升序），顺手过滤掉越界项并记账。
pub(crate) fn selected_faces(sel: &super::selection::Sel, sketch: &Sketch, skipped: &mut Skipped) -> Vec<usize> {
    let mut out = Vec::with_capacity(sel.count());
    for face in sel.faces() {
        if face.index() < sketch.face_count() {
            out.push(face.index());
        } else {
            skipped.out_of_range += 1;
        }
    }
    out
}

/// 「选中的面都在范围内」——面域操作共用的 `available` 前半句。
pub(crate) fn faces_in_range(sel: &super::selection::Sel, sketch: &Sketch) -> bool {
    sel.kind() == super::selection::ElemKind::Face
        && !sel.is_empty()
        && sel.faces().iter().all(|f| f.index() < sketch.face_count())
}

/// 测试公用的解包：`(Some, Skipped)` 才算成功。
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn ok(out: (Option<Sketch>, Skipped)) -> (Sketch, Skipped) {
        (out.0.expect("这一步不该失败"), out.1)
    }
}
