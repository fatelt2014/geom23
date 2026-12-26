//! 对象绑定（`3d场景.md` §5 `MeshBinding` / §15）：网格、材质、灯光的引用。
//!
//! 只做绑定，不做定义：网格数据类型在 `geom23_contracts::mesh`（与 `geom23_mesh`、
//! `geom23_usd` 共用一份），材质与灯光的参数在契约层。
//! `3d场景.md` §15 的「材质定义放哪」仍待确认，这里只留名字与 USD 路径的引用。

use geom23_contracts::base::Color4;
use geom23_contracts::light::{LightIntensity, LightKind};
use geom23_contracts::mesh::Mesh;
use geom23_usd::path::SdfPath;

/// 网格引用：一份网格数据 + 它的 USD 出处（新建场景为 `None`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshRef {
    /// 网格数据本身（扁平数组，口径见契约层）。
    pub mesh: Mesh,
    /// USD 侧路径；新建未保存的场景没有。
    pub path: Option<SdfPath>,
}

impl MeshRef {
    /// 只要数据。
    #[must_use]
    pub fn new(mesh: Mesh) -> Self {
        Self { mesh, path: None }
    }

    /// 数据 + USD 路径。
    #[must_use]
    pub fn with_path(mesh: Mesh, path: SdfPath) -> Self {
        Self {
            mesh,
            path: Some(path),
        }
    }

    /// 顶点数。
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.mesh.vertex_count()
    }

    /// 没有面也没有点。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mesh.is_empty()
    }
}

/// 材质引用（定义未定，见 `3d场景.md` §15）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialRef {
    /// 材质名（显示与查找用）。
    pub name: String,
    /// USD 侧路径（`/World/Looks/...`）。
    pub path: Option<SdfPath>,
}

impl MaterialRef {
    /// 只要名字。
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            path: None,
        }
    }

    /// 名字 + USD 路径。
    #[must_use]
    pub fn with_path(name: impl Into<String>, path: SdfPath) -> Self {
        Self {
            name: name.into(),
            path: Some(path),
        }
    }
}

/// 网格节点上的绑定。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshBinding {
    /// 网格引用。
    pub mesh: MeshRef,
    /// 材质引用；`None` 表示默认材质。
    pub material: Option<MaterialRef>,
}

impl MeshBinding {
    /// 只绑网格。
    #[must_use]
    pub fn new(mesh: Mesh) -> Self {
        Self {
            mesh: MeshRef::new(mesh),
            material: None,
        }
    }

    /// 绑上材质。
    #[must_use]
    pub fn with_material(mut self, material: MaterialRef) -> Self {
        self.material = Some(material);
        self
    }
}

/// 灯光节点上的参数（契约层类型，单位随 `LightKind`，§2.4）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightBinding {
    /// 灯光类型。
    pub kind: LightKind,
    /// 强度与曝光。
    pub intensity: LightIntensity,
    /// 颜色（线性、非预乘，§2.3）。
    pub color: Color4,
}

impl Default for LightBinding {
    fn default() -> Self {
        Self {
            kind: LightKind::Point,
            intensity: LightIntensity {
                value: 1.0,
                exposure: 0.0,
            },
            color: Color4::default(),
        }
    }
}

impl LightBinding {
    /// 有效强度：`value × 2^exposure`。
    #[must_use]
    pub fn effective_intensity(&self) -> f64 {
        self.intensity.effective()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_ref_keeps_data_and_path() {
        let mesh = Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            ..Mesh::new()
        };
        let bare = MeshRef::new(mesh.clone());
        assert_eq!(bare.vertex_count(), 2);
        assert!(!bare.is_empty());
        assert_eq!(bare.path, None);

        let path = SdfPath::parse("/World/Cube").unwrap();
        let bound = MeshRef::with_path(mesh, path.clone());
        assert_eq!(bound.path, Some(path));
    }

    #[test]
    fn mesh_binding_defaults_to_no_material() {
        let binding = MeshBinding::default();
        assert!(binding.mesh.is_empty());
        assert_eq!(binding.material, None);

        let material = MaterialRef::with_path(
            "PreviewSurface",
            SdfPath::parse("/World/Looks/PreviewSurface").unwrap(),
        );
        let with_material = MeshBinding::new(Mesh::new()).with_material(material);
        assert_eq!(
            with_material.material.unwrap().name,
            "PreviewSurface".to_string()
        );
    }

    #[test]
    fn light_binding_applies_exposure() {
        let light = LightBinding {
            kind: LightKind::Spot,
            intensity: LightIntensity {
                value: 10.0,
                exposure: 2.0,
            },
            color: Color4::default(),
        };
        assert!((light.effective_intensity() - 40.0).abs() < 1e-12);
        assert_eq!(LightBinding::default().kind, LightKind::Point);
    }
}
