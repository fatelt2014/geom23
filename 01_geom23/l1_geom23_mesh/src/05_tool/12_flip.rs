//! 翻转（`网格.md` §7）：翻转面朝向、重算法线向外。
//!
//! 翻面 = 把面的顶点环反序（USD `faceVertexIndices` 里那一段反过来），拓扑不变。
//! `recalc_outward` 只对**闭合**网格有效：先按带符号体积判断整体是否朝内，朝内就整份翻一遍；
//! 网格不闭合（有边界）时如实报 `Unsupported`，不按局部体积猜方向。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::vec3::{cross, dot};
use crate::normal::NormalWeight;
use crate::select::Selection;
use crate::tool::{EmptyPreview, MeshTool, ToolResult};

/// 翻转工具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flip;

/// 翻转参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlipParams {
    /// 只翻选中面（`false` 时整网格翻转）。
    pub selected_only: bool,
    /// 翻完按体积符号重算朝外（闭合网格才有效）。
    pub recalc_outward: bool,
}

impl Default for FlipParams {
    fn default() -> Self {
        Self {
            selected_only: true,
            recalc_outward: false,
        }
    }
}

impl MeshTool for Flip {
    type Params = FlipParams;
    type Preview = EmptyPreview;

    fn preview(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<Self::Preview> {
        // 预览只做可行性判断：要翻的面是否都存在。
        for face in self.faces_to_flip(mesh, selection, params)? {
            mesh.face(face)
                .map_err(|_| MeshError::InvalidParam("flip：面号越界"))?;
        }
        Ok(EmptyPreview)
    }

    fn apply(
        &self,
        mesh: &mut Mesh,
        selection: &Selection,
        params: &Self::Params,
    ) -> Result<ToolResult> {
        let faces = self.faces_to_flip(mesh, selection, params)?;
        if faces.is_empty() {
            return Err(MeshError::EmptySelection);
        }
        for face in &faces {
            reverse_face(mesh, *face)?;
        }
        if params.recalc_outward {
            make_outward(mesh)?;
        }
        if mesh.normals.is_some() {
            crate::normal::recompute(mesh, NormalWeight::Area)?;
        }
        let revision = mesh.touch();
        Ok(ToolResult {
            revision,
            ..ToolResult::default()
        })
    }
}

impl Flip {
    /// 这次要翻哪些面（升序）。
    ///
    /// `selected_only` 为真但面集为空时返回空表——是否算错由调用方按
    /// [`MeshError::EmptySelection`] 决定，`apply` 里按错误处理。
    fn faces_to_flip(
        &self,
        mesh: &Mesh,
        selection: &Selection,
        params: &FlipParams,
    ) -> Result<Vec<u32>> {
        if params.selected_only {
            Ok(selection.faces.as_slice().to_vec())
        } else {
            Ok((0..mesh.face_count() as u32).collect())
        }
    }
}

/// 把一个面在 `face_vertex_indices` 里的那一段反序。
fn reverse_face(mesh: &mut Mesh, face: u32) -> Result<()> {
    let range = mesh
        .face_range(face)
        .map_err(|_| MeshError::InvalidParam("flip：面号越界"))?;
    mesh.face_vertex_indices[range].reverse();
    Ok(())
}

/// 闭合网格整体朝外：带符号体积为负才整份翻。
fn make_outward(mesh: &mut Mesh) -> Result<()> {
    if has_boundary(mesh)? {
        return Err(MeshError::Unsupported(
            "flip：recalc_outward 需要闭合网格，当前网格有边界",
        ));
    }
    if signed_volume(mesh)? >= 0.0 {
        return Ok(());
    }
    for face in 0..mesh.face_count() as u32 {
        reverse_face(mesh, face)?;
    }
    Ok(())
}

/// 是否有边界（存在只被一个面使用的无向边）。
fn has_boundary(mesh: &Mesh) -> Result<bool> {
    let structure = crate::topology::HalfedgeMesh::build(mesh)?;
    for halfedge in 0..structure.halfedge_count() as u32 {
        if structure.face_of(halfedge).is_none() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 带符号体积（散度定理，按三角扇累加）。
fn signed_volume(mesh: &Mesh) -> Result<f64> {
    let mut volume = 0.0;
    for face in 0..mesh.face_count() as u32 {
        let corners = mesh
            .face(face)
            .map_err(|_| MeshError::InvalidParam("flip：面号越界"))?;
        let a = point(mesh, corners[0])?;
        for slot in 1..corners.len() - 1 {
            let b = point(mesh, corners[slot])?;
            let c = point(mesh, corners[slot + 1])?;
            volume += dot(a, cross(b, c)) / 6.0;
        }
    }
    Ok(volume)
}

fn point(mesh: &Mesh, vertex: u32) -> Result<[f64; 3]> {
    mesh.point(vertex)
        .map_err(|_| MeshError::InvalidParam("flip：顶点号越界"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cube::{self, CubeSpec};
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

    #[test]
    fn flip_defaults_to_selected_faces_only() {
        let params = FlipParams::default();
        assert!(params.selected_only);
        assert!(!params.recalc_outward);
    }

    #[test]
    fn flipping_reverses_the_winding_and_the_normal() {
        let mut mesh = quad();
        let mut selection = Selection::new();
        selection.apply(SelectMode::Face, crate::select::SelectOp::Set, &[0]);
        let params = FlipParams::default();
        Flip.apply(&mut mesh, &selection, &params).unwrap();
        assert_eq!(mesh.face_vertex_indices, vec![1, 2, 3, 0]);
        let normal = crate::normal::face_normals(&mesh).unwrap()[0];
        // 原来朝上（+Y），翻完朝下
        assert!((normal[1] + 1.0).abs() < 1e-9);
    }

    #[test]
    fn empty_face_selection_is_refused() {
        let mut mesh = quad();
        assert!(matches!(
            Flip.apply(&mut mesh, &Selection::new(), &FlipParams::default()),
            Err(MeshError::EmptySelection)
        ));
        // 网格没被动过
        assert_eq!(mesh.face_vertex_indices, vec![0, 3, 2, 1]);
    }

    #[test]
    fn whole_mesh_flip_works_when_selected_only_is_off() {
        let mut mesh = quad();
        let params = FlipParams {
            selected_only: false,
            recalc_outward: false,
        };
        Flip.apply(&mut mesh, &Selection::new(), &params).unwrap();
        assert_eq!(mesh.face_vertex_indices, vec![1, 2, 3, 0]);
    }

    #[test]
    fn recalc_outward_turns_a_closed_cube_inside_out() {
        let mut mesh = cube::build(&CubeSpec::default()).unwrap();
        // 先整份翻成朝内
        let inside_out = FlipParams {
            selected_only: false,
            recalc_outward: false,
        };
        Flip.apply(&mut mesh, &Selection::new(), &inside_out)
            .unwrap();
        assert!(signed_volume(&mesh).unwrap() < 0.0);
        let outward = FlipParams {
            selected_only: false,
            recalc_outward: true,
        };
        Flip.apply(&mut mesh, &Selection::new(), &outward).unwrap();
        assert!(signed_volume(&mesh).unwrap() > 0.0);
    }

    #[test]
    fn recalc_outward_refuses_open_meshes() {
        let mut mesh = quad();
        let params = FlipParams {
            selected_only: false,
            recalc_outward: true,
        };
        assert!(matches!(
            Flip.apply(&mut mesh, &Selection::new(), &params),
            Err(MeshError::Unsupported(_))
        ));
    }
}
