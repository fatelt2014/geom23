//! 选中元素的变换（`网格.md` §6.2）。
//!
//! 口径：
//! - 移动点、边、面时，边和面带动它们的全部顶点；
//! - 旋转 / 缩放围绕调用方给的轴心；
//! - 连续调用（拖拽每帧一次），不改拓扑，结束时不写撤销记录（归调用方）。
//!
//! 三个参考系的确切含义（`网格.md` §6.2 只列了名目，这里定口径）：
//! - [`TransformSpace::Global`]：轴心与轴都用调用方给的（世界轴）；
//! - [`TransformSpace::Local`]：轴心换成选择中心，轴仍是世界轴（局部帧不带朝向）；
//! - [`TransformSpace::Normal`]：轴心换成选择中心，轴取「Z = 选中面平均法线」的正交基，
//!   调用方给的轴与缩放系数按该基的坐标解释。
//!
//! 改完必须过 [`crate::validate::validate`]；不过就整份回滚，不留下半改的网格。

use geom23_contracts::base::Vector3;

use crate::error::{MeshError, Result};
use crate::vec3::{add, cross, dot, length, normalize, scale, sub};
use crate::mesh::Mesh;
use crate::normal::face_normals;
use crate::select::Selection;
use crate::topology::HalfedgeMesh;
use crate::transform_op::{TransformOp, TransformResult, TransformSpace};
use crate::validate::validate;

/// 对选中元素做一次变换，返回被改动的顶点。
///
/// 空选择返回 [`MeshError::EmptySelection`]；改完必须通过
/// [`crate::validate::validate`]，否则不改网格。
pub fn transform(
    mesh: &mut Mesh,
    selection: &Selection,
    space: TransformSpace,
    op: &TransformOp,
) -> Result<TransformResult> {
    if selection.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let vertices = affected_vertices(mesh, selection)?;
    if vertices.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let frame = Frame::resolve(mesh, selection, space, op)?;
    let snapshot = mesh.points.clone();
    for vertex in &vertices {
        let point = mesh.points[*vertex as usize];
        mesh.points[*vertex as usize] = frame.apply(point, op);
    }
    if let Err(error) = validate(mesh) {
        mesh.points = snapshot;
        return Err(error);
    }
    let revision = mesh.touch();
    Ok(TransformResult { vertices, revision })
}

/// 选择集覆盖到的全部顶点（边 / 面带到其顶点，升序去重）。
pub fn affected_vertices(mesh: &Mesh, selection: &Selection) -> Result<Vec<u32>> {
    let mut vertices: Vec<u32> = selection.vertices.as_slice().to_vec();
    if !selection.edges.is_empty() {
        let structure = HalfedgeMesh::build(mesh)?;
        for edge in selection.edges.as_slice() {
            let (from, to) = structure
                .edge_vertices(*edge)
                .ok_or(MeshError::InvalidParam(
                    "transform::affected_vertices：边号越界",
                ))?;
            vertices.push(from);
            vertices.push(to);
        }
    }
    for face in selection.faces.as_slice() {
        let corners = mesh
            .face(*face)
            .map_err(|_| MeshError::InvalidParam("transform::affected_vertices：面号越界"))?;
        vertices.extend_from_slice(corners);
    }
    vertices.sort_unstable();
    vertices.dedup();
    if vertices
        .iter()
        .any(|vertex| *vertex as usize >= mesh.vertex_count())
    {
        return Err(MeshError::InvalidParam(
            "transform::affected_vertices：顶点号越界",
        ));
    }
    Ok(vertices)
}

/// 选择中心（轴心候选）：所有被选顶点的平均坐标。
pub fn selection_center(mesh: &Mesh, selection: &Selection) -> Result<[f64; 3]> {
    let vertices = affected_vertices(mesh, selection)?;
    if vertices.is_empty() {
        return Err(MeshError::EmptySelection);
    }
    let mut sum = [0.0_f64; 3];
    for vertex in &vertices {
        let point = mesh.points[*vertex as usize];
        for axis in 0..3 {
            sum[axis] += point[axis];
        }
    }
    let count = vertices.len() as f64;
    Ok([sum[0] / count, sum[1] / count, sum[2] / count])
}

/// 一次变换的参考系：轴心 + 正交基（三行，行向量）。
struct Frame {
    pivot: [f64; 3],
    basis: [[f64; 3]; 3],
}

impl Frame {
    fn identity_basis() -> [[f64; 3]; 3] {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    }

    fn resolve(
        mesh: &Mesh,
        selection: &Selection,
        space: TransformSpace,
        op: &TransformOp,
    ) -> Result<Self> {
        match space {
            TransformSpace::Global => Ok(Self {
                pivot: op.pivot().unwrap_or([0.0; 3]),
                basis: Self::identity_basis(),
            }),
            TransformSpace::Local => Ok(Self {
                pivot: selection_center(mesh, selection)?,
                basis: Self::identity_basis(),
            }),
            TransformSpace::Normal => {
                let center = selection_center(mesh, selection)?;
                Ok(Self {
                    pivot: center,
                    basis: normal_basis(mesh, selection)?,
                })
            }
        }
    }

    /// 世界向量 → 基坐标。
    fn to_local(&self, vector: [f64; 3]) -> [f64; 3] {
        [
            dot(vector, self.basis[0]),
            dot(vector, self.basis[1]),
            dot(vector, self.basis[2]),
        ]
    }

    /// 基坐标 → 世界向量。
    fn to_world(&self, local: [f64; 3]) -> [f64; 3] {
        [
            local[0] * self.basis[0][0] + local[1] * self.basis[1][0] + local[2] * self.basis[2][0],
            local[0] * self.basis[0][1] + local[1] * self.basis[1][1] + local[2] * self.basis[2][1],
            local[0] * self.basis[0][2] + local[1] * self.basis[1][2] + local[2] * self.basis[2][2],
        ]
    }

    /// 把一次操作作用到一个点上。
    fn apply(&self, point: [f64; 3], op: &TransformOp) -> [f64; 3] {
        match *op {
            TransformOp::Translate(offset) => [
                point[0] + offset[0],
                point[1] + offset[1],
                point[2] + offset[2],
            ],
            TransformOp::Rotate {
                axis, angle_deg, ..
            } => {
                let local = self.to_local(sub(point, self.pivot));
                let axis_local = normalize(self.to_local(axis));
                let rotated = rotate_about_axis(local, axis_local, angle_deg);
                add(self.pivot, self.to_world(rotated))
            }
            TransformOp::Scale { factor, .. } => {
                let local = self.to_local(sub(point, self.pivot));
                let scaled = [
                    local[0] * factor[0],
                    local[1] * factor[1],
                    local[2] * factor[2],
                ];
                add(self.pivot, self.to_world(scaled))
            }
        }
    }
}

/// 选中面的平均法线基：Z 取平均法线，X / Y 由世界 X 正交化得到。
fn normal_basis(mesh: &Mesh, selection: &Selection) -> Result<[[f64; 3]; 3]> {
    let normals = face_normals(mesh)?;
    let mut average = [0.0_f64; 3];
    if !selection.faces.is_empty() {
        for face in selection.faces.as_slice() {
            let normal = normals
                .get(*face as usize)
                .copied()
                .ok_or(MeshError::InvalidParam("transform::normal_basis：面号越界"))?;
            for axis in 0..3 {
                average[axis] += normal[axis];
            }
        }
    } else {
        // 点 / 边选择没有面法线，退回「选中顶点相邻面的平均法线」。
        let structure = HalfedgeMesh::build(mesh)?;
        let mut counted = 0usize;
        for vertex in affected_vertices(mesh, selection)? {
            for face in 0..structure.face_count() as u32 {
                if !structure.face_vertices(face).contains(&vertex) {
                    continue;
                }
                if let Some(normal) = normals.get(face as usize) {
                    for axis in 0..3 {
                        average[axis] += normal[axis];
                    }
                    counted += 1;
                }
            }
        }
        if counted == 0 {
            return Err(MeshError::InvalidParam(
                "transform::normal_basis：选择集没有可用法线",
            ));
        }
    }
    let z = normalize(average);
    if length(z) <= 1e-12 {
        return Err(MeshError::InvalidParam(
            "transform::normal_basis：平均法线为零（选择退化）",
        ));
    }
    // 取一个与 Z 不平行的世界轴做 X，正交化后得到右手基。
    let seed = if z[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let mut x = sub(seed, scale(z, dot(seed, z)));
    x = normalize(x);
    if length(x) <= 1e-12 {
        return Err(MeshError::InvalidParam(
            "transform::normal_basis：法线基退化",
        ));
    }
    let y = normalize(cross(z, x));
    Ok([x, y, z])
}

/// 绕单位轴转 `angle_deg` 度；公式归 `geom23_math::quat3::rotate_axis`，此处只做数组折返。
fn rotate_about_axis(vector: [f64; 3], axis: [f64; 3], angle_deg: f64) -> [f64; 3] {
    let rotated = geom23_math::quat3::rotate_axis(
        Vector3 {
            x: vector[0],
            y: vector[1],
            z: vector[2],
        },
        Vector3 {
            x: axis[0],
            y: axis[1],
            z: axis[2],
        },
        angle_deg,
    );
    [rotated.x, rotated.y, rotated.z]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::SelectMode;

    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 3, 2, 1],
            ..Mesh::new()
        }
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "期望 {b}，实际 {a}");
    }

    #[test]
    fn translate_moves_only_the_selected_vertices() {
        let mut mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, crate::select::SelectOp::Set, &[0, 1]);
        let op = TransformOp::Translate([0.0, 2.0, 0.0]);
        let result = transform(&mut mesh, &selection, TransformSpace::Global, &op).unwrap();
        assert_eq!(result.vertices, vec![0, 1]);
        close(mesh.points[0][1], 2.0);
        close(mesh.points[1][1], 2.0);
        // 未选的顶点不动
        close(mesh.points[2][1], 0.0);
    }

    #[test]
    fn face_selection_drags_all_its_vertices() {
        let mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, crate::select::SelectOp::Set, &[0]);
        assert_eq!(
            affected_vertices(&mesh, &selection).unwrap(),
            vec![0, 1, 2, 3]
        );
    }

    #[test]
    fn edge_selection_maps_to_its_two_endpoints() {
        let mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Edge, crate::select::SelectOp::Set, &[0]);
        let vertices = affected_vertices(&mesh, &selection).unwrap();
        assert_eq!(vertices.len(), 2);
        close(selection_center(&mesh, &selection).unwrap()[1], 0.0);
    }

    #[test]
    fn scale_around_pivot_keeps_the_pivot_fixed() {
        let mut mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, crate::select::SelectOp::Set, &[0]);
        let op = TransformOp::Scale {
            pivot: [0.5, 0.0, 0.5],
            factor: [2.0, 1.0, 2.0],
        };
        transform(&mut mesh, &selection, TransformSpace::Global, &op).unwrap();
        close(mesh.points[1][0], 1.5);
        close(mesh.points[2][2], 1.5);
        close(mesh.points[0][0], -0.5);
    }

    #[test]
    fn rotate_around_y_turns_the_quad() {
        let mut mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, crate::select::SelectOp::Set, &[0]);
        let op = TransformOp::Rotate {
            pivot: [0.0, 0.0, 0.0],
            axis: [0.0, 1.0, 0.0],
            angle_deg: 90.0,
        };
        transform(&mut mesh, &selection, TransformSpace::Global, &op).unwrap();
        // (1,0,0) 绕 +Y 转 90° → (0,0,-1)
        close(mesh.points[1][2], -1.0);
        close(mesh.points[1][0], 0.0);
    }

    #[test]
    fn local_space_uses_the_selection_center_as_pivot() {
        let mut mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, crate::select::SelectOp::Set, &[0]);
        let op = TransformOp::Scale {
            pivot: [100.0, 100.0, 100.0],
            factor: [2.0, 2.0, 2.0],
        };
        transform(&mut mesh, &selection, TransformSpace::Local, &op).unwrap();
        // 轴心被换成选择中心 (0.5, 0, 0.5)，四角各向外扩一倍。
        close(mesh.points[0][0], -0.5);
        close(mesh.points[2][0], 1.5);
    }

    #[test]
    fn normal_space_basis_follows_the_average_normal() {
        let mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, crate::select::SelectOp::Set, &[0]);
        let basis = normal_basis(&mesh, &selection).unwrap();
        // 面法线 +Y，故基的 Z 就是 +Y
        close(basis[2][1], 1.0);
        close(length(basis[0]), 1.0);
        close(dot(basis[0], basis[2]), 0.0);
    }

    #[test]
    fn empty_selection_is_refused_and_mesh_untouched() {
        let mesh_before = quad();
        let mut mesh = mesh_before.clone();
        let before = mesh.points.clone();
        let op = TransformOp::Translate([1.0, 0.0, 0.0]);
        assert!(matches!(
            transform(&mut mesh, &Selection::new(), TransformSpace::Global, &op),
            Err(MeshError::EmptySelection)
        ));
        assert_eq!(mesh.points, before);
        assert!(matches!(
            selection_center(&mesh, &Selection::new()),
            Err(MeshError::EmptySelection)
        ));
    }

    #[test]
    fn out_of_range_selection_is_reported() {
        let mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Vertex, crate::select::SelectOp::Set, &[99]);
        assert!(matches!(
            affected_vertices(&mesh, &selection),
            Err(MeshError::InvalidParam(_))
        ));
    }
}
