// USD 符合性待核：未过契约 §21 三闸
//! 是什么：场景级读数：实例数与总面数。
//! 参数和返回：聚合场景中所有节点的实例与面数。
//! 一般用法：面板显示一条聚合，不要逐物体列出。
//! 用在案例：3D 案例 的面数读数

use crate::geom::Mesh;
use crate::picking::Instance;

// Toolkit-3d：场景读数聚合（实例数 + 面数），面数一律走 `Mesh::face_count()`。

/// 场景读数：`instances` 个实例、合计 `faces` 个面。
///
/// `faces` 用 `u64`：一个大型场景（几十万实例 × 几万面）轻易超过 `u32` 的 42 亿，
/// 而面板只是显示一个数，不必为此在聚合中途溢出。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneStats {
    pub instances: u32,
    pub faces: u64,
}

impl SceneStats {
    pub const fn empty() -> Self {
        Self {
            instances: 0,
            faces: 0,
        }
    }

    /// 各实例自带网格（混用不同网格时用这个）。O(N)。
    ///
    /// 空切片返回 `empty()`，不 panic。
    pub fn of(instances: &[Instance<'_>]) -> Self {
        let mut faces: u64 = 0;
        for instance in instances {
            faces = faces.saturating_add(instance.mesh.face_count() as u64);
        }
        Self {
            instances: instances.len().min(u32::MAX as usize) as u32,
            faces,
        }
    }

    /// 一份网格摆 `instances.len()` 次（复制体 / 阵列）。O(1)。
    ///
    /// 调用方必须确认所有实例共用这一份网格；不确认就用 `of`。
    pub fn of_shared(instances: &[Instance<'_>], mesh: &Mesh) -> Self {
        let instances = instances.len().min(u32::MAX as usize) as u32;
        Self {
            instances,
            faces: (mesh.face_count() as u64).saturating_mul(instances as u64),
        }
    }

    /// 每个实例的平均面数（面板「每球 50,250」那一格）。空场景返回 0。
    pub fn faces_per_instance(&self) -> u64 {
        if self.instances == 0 {
            0
        } else {
            self.faces / self.instances as u64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;
    use geom23_core::math::{Mat4, Vec3};

    fn sphere(segments: u32, rings: u32) -> Mesh {
        uv_sphere(segments, rings)
    }

    #[test]
    fn empty_scene_is_all_zero() {
        let stats = SceneStats::of(&[]);
        assert_eq!(stats, SceneStats::empty());
        assert_eq!(stats.faces_per_instance(), 0);
        // 共享网格的空场景同样是 0（不能因为乘了个数就把网格面数报出来）。
        let mesh = sphere(8, 6);
        assert_eq!(SceneStats::of_shared(&[], &mesh), SceneStats::empty());
    }

    #[test]
    fn shared_and_mixed_aggregation_agree_on_one_mesh() {
        let mesh = sphere(250, 201);
        let models = [
            Mat4::translation(Vec3::new(1.0, 0.0, 0.0)),
            Mat4::translation(Vec3::new(-1.0, 0.0, 0.0)),
            Mat4::translation(Vec3::new(0.0, 0.0, 1.0)),
        ];
        let instances: Vec<Instance<'_>> = models.iter().map(|m| Instance::new(&mesh, *m)).collect();

        let mixed = SceneStats::of(&instances);
        let shared = SceneStats::of_shared(&instances, &mesh);
        assert_eq!(mixed.instances, 3);
        assert_eq!(mixed.instances, shared.instances);
        assert_eq!(mixed.faces, shared.faces);
        // 50,250 / 球 × 3 = 150,750；不是 149,750（那是把四边面当三角的口径）。
        assert_eq!(mixed.faces, 150_750);
        assert_eq!(mixed.faces_per_instance(), 50_250);
    }

    #[test]
    fn mixed_meshes_sum_each_instances_own_faces() {
        let coarse = sphere(16, 10);
        let fine = sphere(64, 34);
        let instances = [
            Instance::new(&coarse, Mat4::IDENTITY),
            Instance::new(&fine, Mat4::IDENTITY),
            Instance::new(&fine, Mat4::translation(Vec3::X)),
        ];
        let stats = SceneStats::of(&instances);
        assert_eq!(stats.instances, 3);
        assert_eq!(
            stats.faces,
            coarse.face_count() as u64 + 2 * fine.face_count() as u64
        );
        // 混用网格时每一格都不该等于「细网格 × 3」。
        assert!(stats.faces != SceneStats::of_shared(&instances, &fine).faces);
    }

    #[test]
    fn single_instance_reports_the_mesh_reading() {
        let mesh = sphere(250, 201);
        let one = [Instance::new(&mesh, Mat4::IDENTITY)];
        let stats = SceneStats::of(&one);
        assert_eq!(stats.instances, 1);
        assert_eq!(stats.faces, mesh.face_count() as u64);
        assert_eq!(stats.faces_per_instance(), mesh.face_count() as u64);
    }
}