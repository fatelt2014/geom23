//! 多分辨率（`网格.md` §8「多分辨率」）：雕刻在细分级上进行，同时保留基础网格，
//! 可以回到低级别改大形。
//!
//! 实现口径（落到 V3 [`crate::subdiv::subdivide`] 上）：
//! - `subdivide_once` 以当前层的 `mesh.subdiv` 为细分方案细分一级，新层追加到栈顶并切为当前层；
//!   当前层网格的 `subdiv` 为 `None` 时如实报 `InvalidParam`（不替调用方猜方案）；
//! - 在低层（非栈顶）再细分时，**栈顶之上原有的高层被丢弃**，用低层的新细分结果重建——
//!   低层改了形，高层细节已经与新形状对不上，留着是错的；
//!   高层细节「重新投影」到新大形上需要把细节存成位移场，本期未做（见 `网格.md` §8）。

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;

/// 多分辨率层级栈：第 0 级是基础网格。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Multires {
    levels: Vec<Mesh>,
    active: usize,
}

impl Multires {
    /// 以给定网格为第 0 级。
    #[must_use]
    pub fn new(base: Mesh) -> Self {
        Self {
            levels: vec![base],
            active: 0,
        }
    }

    /// 层数（含第 0 级）。
    #[must_use]
    pub fn level_count(&self) -> usize {
        self.levels.len()
    }

    /// 当前编辑层号。
    #[must_use]
    pub fn active_level(&self) -> usize {
        self.active
    }

    /// 取某一级网格。
    #[must_use]
    pub fn level(&self, level: usize) -> Option<&Mesh> {
        self.levels.get(level)
    }

    /// 取当前编辑层的网格（可改点做雕刻，拓扑不变）。
    pub fn active_mesh_mut(&mut self) -> Option<&mut Mesh> {
        self.levels.get_mut(self.active)
    }

    /// 切换当前编辑层；高层保留细节，回低层改大形后需重新细分（高层会按新低层重建）。
    pub fn set_active_level(&mut self, level: usize) -> Result<()> {
        if level >= self.levels.len() {
            return Err(MeshError::IndexOutOfBounds {
                context: "set_active_level",
                index: level,
                len: self.levels.len(),
            });
        }
        self.active = level;
        Ok(())
    }

    /// 在当前层之上细分一级（细分方案由网格自己的 [`crate::subdiv::SubdivisionScheme`] 给）。
    ///
    /// 当前层已经是栈顶：直接把新细分结果压栈并切到新层；
    /// 当前层不是栈顶：丢弃高层，从当前层重新细分一级（低层已改形，旧高层不再匹配）。
    pub fn subdivide_once(&mut self) -> Result<()> {
        let Some(current) = self.levels.get(self.active) else {
            return Err(MeshError::InvalidParam("multires：当前层不存在"));
        };
        let scheme = current.subdiv;
        if scheme.is_none() {
            return Err(MeshError::InvalidParam(
                "multires：当前层网格的 subdiv 为 None，未指定细分方案（先在网格上设 CatmullClark / Loop）",
            ));
        }
        let mut next = crate::subdiv::subdivide(current, scheme, 1)?;
        // 细分输出自身不带方案标记（`subdivide` 产物 `subdiv = None`）；多层栈上沿用同一方案，
        // 否则第二次 `subdivide_once` 就没有方案可读。
        next.subdiv = scheme;
        self.levels.truncate(self.active + 1);
        self.levels.push(next);
        self.active = self.levels.len() - 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subdiv::SubdivisionScheme;

    fn cube_with_scheme(scheme: SubdivisionScheme) -> Mesh {
        let mut mesh = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        mesh.subdiv = scheme;
        mesh
    }

    #[test]
    fn base_mesh_is_level_zero() {
        let multires = Multires::new(Mesh::new());
        assert_eq!(multires.level_count(), 1);
        assert_eq!(multires.active_level(), 0);
        assert_eq!(multires.level(0), Some(&Mesh::new()));
        assert_eq!(multires.level(1), None);
    }

    #[test]
    fn switching_level_is_bounds_checked() {
        let mut multires = Multires::new(Mesh::new());
        assert!(multires.set_active_level(0).is_ok());
        assert!(matches!(
            multires.set_active_level(1),
            Err(MeshError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn subdivide_appends_a_level_and_follows_the_mesh_scheme() {
        let mut multires = Multires::new(cube_with_scheme(SubdivisionScheme::CatmullClark));
        multires.subdivide_once().unwrap();
        assert_eq!(multires.level_count(), 2);
        assert_eq!(multires.active_level(), 1);
        // 立方体 6 个四边面 → Catmull-Clark 一级 24 面。
        assert_eq!(multires.level(0).unwrap().face_count(), 6);
        assert_eq!(multires.level(1).unwrap().face_count(), 24);
        multires.subdivide_once().unwrap();
        assert_eq!(multires.level_count(), 3);
        assert_eq!(multires.level(2).unwrap().face_count(), 96);
        crate::validate::validate(multires.level(2).unwrap()).unwrap();
    }

    #[test]
    fn subdividing_from_a_lower_level_rebuilds_the_upper_levels() {
        let mut multires = Multires::new(cube_with_scheme(SubdivisionScheme::CatmullClark));
        multires.subdivide_once().unwrap();
        multires.subdivide_once().unwrap();
        assert_eq!(multires.level_count(), 3);

        // 回第 0 层改大形（移动一个顶点），再细分 → 高层丢弃，从改过的第 0 层重建。
        multires.set_active_level(0).unwrap();
        multires.active_mesh_mut().unwrap().points[0][1] += 1.0;
        multires.subdivide_once().unwrap();
        assert_eq!(multires.level_count(), 2);
        assert_eq!(multires.active_level(), 1);
        assert_eq!(
            multires.level(1).unwrap().face_count(),
            24,
            "重建后只有一级细分"
        );
    }

    #[test]
    fn subdividing_without_a_scheme_is_refused() {
        let mut multires = Multires::new(cube_with_scheme(SubdivisionScheme::None));
        assert!(matches!(
            multires.subdivide_once(),
            Err(MeshError::InvalidParam(_))
        ));
        assert_eq!(multires.level_count(), 1);
    }
}
