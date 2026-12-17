// USD 符合性待核：未过契约 §21 三闸
//! 是什么：选中物体的**轮廓源**——把物体搬到世界空间后原样交出去，描边由渲染器在屏幕空间画。
//! 参数和返回：`outline(mesh, model, active)` → `Option<Overlay>`（世界空间网格 + 描边色）。
//! 一般用法：主选物体的网格 + 模型阵进来，出去一份「拿去做覆盖掩码」的网格。
//! 用在案例：`demo_mini` 的选中态（经 `MiniScene::outline_of`）。
//! 公式：无。本模块**不算几何**：`p_world = M · p`，索引原样。
//! 符号：`M` 对象 → 世界模型阵；`p` 对象空间顶点。
//! 核心思想：描边改走屏幕空间轮廓（`geom23_3d::render::outline::Coverage`）。
//! 为什么不再在工具层造外扩壳：零厚度面片（`plane`）沿法线外扩是「同一块面片抬高」，
//! 翻绕序后背对相机 ⇒ 一个像素都画不出（2026-12-16 用户点名「平面怎么没有选中状态」）。
//! 屏幕空间只看覆盖，平的面片、共面、互穿都出得来。
//! 边界：`model` 不可逆（零缩放）时返回 `None`——这时也画不出东西。

use geom23_core::math::Mat4;
use geom23_3d::geom::{Mesh, Vertex3D};
use geom23_core::math::{Vec2, Vec3};

use crate::geom::Overlay;
use crate::theme;

/// 生成选中描边的**轮廓源**（世界空间网格 + 颜色）。
pub fn outline(mesh: &Mesh, model: &Mat4, active: bool) -> Option<Overlay> {
    if mesh.indices().is_empty() || model.inverse().is_none() {
        return None;
    }
    // ⚠⚠ 必须搬到世界空间：掩码 pass 用 `IDENTITY` 画它，剩下的「模型缩放」这一层
    // 已经在这里吃掉了；留在对象空间会让同一个物体被缩放两次（或漏缩放）。
    let verts: Vec<Vertex3D> = mesh
        .vertices()
        .iter()
        .map(|v| {
            Vertex3D::new(
                model.transform_point3(v.position()),
                model
                    .transform_dir3(v.normal())
                    .try_normalized()
                    .unwrap_or(v.normal()),
                Vec2::ZERO,
                Vec3::X,
            )
        })
        .collect();
    let world = Mesh::from_triangles(verts, mesh.indices().to_vec());
    Some(Overlay {
        mesh: world,
        base: theme::outline_color(active),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Vec3;

    /// 颜色跟着「是不是活动物体」走。
    #[test]
    fn active_and_select_colors() {
        let cube = geom23_3d::geom::primitive::cube(1.0);
        assert_eq!(outline(&cube, &Mat4::IDENTITY, true).unwrap().base, theme::ACTIVE);
        assert_eq!(outline(&cube, &Mat4::IDENTITY, false).unwrap().base, theme::SELECT);
    }

    /// **交出去的是物体本身**（顶点数与三角形数不变），不是外扩壳。
    /// 壳交给屏幕空间那一层就没意义了，而且零厚度面片的壳是「一块抬高的面片」。
    #[test]
    fn the_source_is_the_object_itself() {
        let plane = geom23_3d::geom::primitive::plane(1.0, 0.0);
        let o = outline(&plane, &Mat4::IDENTITY, true).unwrap();
        assert_eq!(o.mesh.vertices().len(), plane.vertices().len());
        assert_eq!(o.mesh.indices().len(), plane.indices().len());
    }

    /// 模型阵被吃进顶点里（不是留到后面再乘）。
    #[test]
    fn the_model_matrix_is_baked_into_the_vertices() {
        let cube = geom23_3d::geom::primitive::cube(1.0);
        let model = Mat4::from_trs(Vec3::new(3.0, 0.0, 0.0), geom23_core::math::Quat::IDENTITY, Vec3::ONE);
        let o = outline(&cube, &model, true).unwrap();
        let xs: Vec<f32> = o.mesh.vertices().iter().map(|v| v.position().x).collect();
        let max = xs.iter().cloned().fold(f32::MIN, f32::max);
        assert!((max - 4.0).abs() < 1e-5, "顶点没被搬到世界空间：{max}");
    }

    /// 空网格 / 零缩放模型：不交东西出去（也不 panic）。
    #[test]
    fn empty_mesh_and_zero_scale_give_nothing() {
        let cube = geom23_3d::geom::primitive::cube(1.0);
        assert!(outline(&Mesh::empty(), &Mat4::IDENTITY, true).is_none());
        let zero = Mat4::from_trs(Vec3::ZERO, geom23_core::math::Quat::IDENTITY, Vec3::ZERO);
        assert!(outline(&cube, &zero, true).is_none());
    }
}
