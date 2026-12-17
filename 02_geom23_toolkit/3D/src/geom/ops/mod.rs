// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**网格操作层**——「对已有网格上的一块元素做一件事」。与「生成一个形状」严格分开。
//! 参数和返回：见下表；每个操作都是 `&Mesh -> Mesh`（点挤出返回线段，因为它没有面产物）。
//! 一般用法：图元给形状，操作给它加密 / 起鼓 / 削角；**选区、距离、块数由调用方决定**。
//!   形状归 `primitive`，变化归 `ops`（示例：`plane(..).subdivide(块数)`，块数由案例配）。
//! 用在案例：`geom23-demo-min` 的地面（细分）；`extrude`/`bevel` 暂无案例接入
//! 公式：见各操作自己的文件
//! 符号：无（本层只做分派与契约）
//! 核心思想：**形状是图元的，变化是操作的；操作的落点是元素（点/线/面），不是物体。**
//!
//! ## 一、为什么这条线必须划清
//!
//! 把细分写成 `plane(half, cells, z)` 的参数，会带来三个连锁后果：每个调用方都得先答一个
//! 它不关心的问题（于是抄魔数，一个立方体 + 一块平面的场景铺了 4608 个三角形）；图元参数表
//! 无限膨胀（圆柱 `segments`、立方体 `bevel_segments`、球 `subdiv_level`……）；操作没法复用
//! （「把网格切细」对球、对立方体、对导入模型是同一件事）。
//!
//! ## 二、三域：点 / 线 / 面
//!
//! 拓扑单元只有三种，操作的适用范围是它们的一个子集。这张表是**语义**上的，不是进度表：
//!
//! | 操作 | 点 | 线 | 面 | 说明 |
//! | --- | --- | --- | --- | --- |
//! | `extrude` 挤出 | ✓ | ✓ | ✓ | 面挤出盖 + 侧壁；边挤出一条面条；点挤出**只长出一条边** |
//! | `bevel` 倒角 | ✓ | ✓ | ✗ | 削角、削棱 |
//! | `subdivide` 细分 / 环切 | ✗ | ✗ | ✓ | 只对面上做：加密是「一块面切成几块」 |
//! | `sphere` / `prism` 织密 | ✗ | ✗ | ✗ | 这两个不是元素操作，是**换织法**（见 §四） |
//!
//! 表里唯一那个 ✗ 需要解释，因为它是被问得最多的：
//!
//! - **没有「倒角面」**。倒角服务的是**棱**（法线是硬的、曲率奇异）与**角**。面本来就有面积，
//!   没有棱可削；把一块面沿边削掉一圈变成环，那是 `inset`（内插面），是另一个操作。
//!   所以 `bevel` 没有 `faces` 入口，将来加 `inset` 也不要挂在 `bevel` 名下。
//! - **没有「挤出物体」**。整体拉长一个模型是**变换**（矩阵 / `transform`），不是拓扑操作。
//!   `extrude::faces(全部面, d)` 得到的是「每个面各自鼓出一块」，和把模型沿某轴拉长不是一回事。
//!   所以 `extrude` 的入口收元素 id，不收 `&mut Scene`、不收「物体」。
//! - **环切只对面上**。环切是「在选中的面环上插一圈边」，起点必须是面（边和点没有「环」）。
//!   本仓的 `subdivide` 是它的最简形式：每块面切成 `cells × cells`。
//!
//! ## 三、层内规矩
//!
//! - 操作**不改输入**，返回新网格（`&Mesh -> Mesh`），所以能链式重复调用（细分再细分）。
//! - 操作**不改形状语义**（细分只加密、倒角只削棱），改了形状的必须写进名字（`project_to_sphere`）。
//! - 操作面对「不适用」的输入**原样返回**并计数（`Skipped`），不猜、不 panic：
//!   边界棱没有两侧所以倒不了，内部棱没有两侧所以挤不了。
//! - 每个操作自带**面数预览**与**支持域常量**（`subdivide::DOMAINS` 等），测试与文档都从这里取。
//! - 元素 id 的口径：**面 = 三角形下标**（`Mesh::triangle_count()` 口径）、**点 = 焊接后的位置 id**、
//!   **边 = `EdgeId(a, b)` 无序对**。都从 `Topology::from_mesh` 推出，见 `topology`。
//!
//! ## 四、为什么 `sphere` / `prism` 不算元素操作
//!
//! 「把球织得更密」不是对某个点/线/面下手，而是**换一套织法**（经线纬线数）。它没有选区，
//! 也没有「选中多少个元素」这回事。所以它们单独成模块，并明确标注：**这不是倒角/挤出**，
//! 只是给「形状已定、密度待定」的场合一个按解析式织的入口（比 `subdivide` + 投影更准）。
//!
//! ## 五、预留位（还没有实现，写给下一个人）
//!
//! `inset`（内插面，面域）、`bridge`（桥接两条边，线域）、`weld`（焊接点，点域）、
//! `triangulate`（三角化，面域）都归这层。加它们的时候**不要**回头改 `primitive::*` 的签名。

pub mod bevel;
pub mod build;
pub mod extrude;
pub mod prism;
pub mod sphere;
pub mod subdivide;
pub mod topology;

pub use bevel::DOMAINS as BEVEL_DOMAINS;
pub use build::MeshBuilder;
pub use extrude::{Skipped, DOMAINS as EXTRUDE_DOMAINS};
pub use prism::{cone_counts, cone_with, cylinder_counts, cylinder_with};
pub use sphere::{uv_sphere_with, SphereCounts, SphereDesc};
pub use subdivide::{quad_grid_counts, subdivide_quads, GridCounts, DOMAINS as SUBDIVIDE_DOMAINS};
pub use topology::{Domain, Edge, EdgeId, Supports, Topology};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_table_is_exactly_the_documented_one() {
        // 与模块头那张表一一对应；任何一项被改动，这里先红。
        assert_eq!(EXTRUDE_DOMAINS, Supports::new(true, true, true));
        assert_eq!(BEVEL_DOMAINS, Supports::new(true, true, false));
        assert_eq!(SUBDIVIDE_DOMAINS, Supports::new(false, false, true));
        assert!(BEVEL_DOMAINS.has(Domain::Vertex));
        assert!(!BEVEL_DOMAINS.has(Domain::Face), "没有倒角面");
        assert!(!SUBDIVIDE_DOMAINS.has(Domain::Edge), "环切只对面上");
    }

    #[test]
    fn ops_do_not_touch_their_input() {
        use crate::geom::primitive::cube;
        let mesh = cube(1.0);
        let before = (mesh.triangle_count(), mesh.quad_count(), mesh.vertices().len());
        let _ = extrude::faces(&mesh, &[0], 0.5);
        let _ = bevel::edges(&mesh, &[EdgeId::new(0, 1)], 0.1);
        let _ = mesh.subdivide(2);
        assert_eq!((mesh.triangle_count(), mesh.quad_count(), mesh.vertices().len()), before);
    }
}
