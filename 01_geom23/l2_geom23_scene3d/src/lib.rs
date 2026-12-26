//! `geom23_scene3d`：3D 场景层（能力层 `l2_`，设计见 `l2_geom23_scene3d/3d场景.md`）。
//!
//! # 定位
//!
//! 只回答「3D 场景里有哪些对象、在哪里、占多大范围」：节点树、变换、包围盒、拾取，
//! 以及按相机整理出的渲染数据。**不负责**建模、动画曲线求值、渲染、上屏、撤销与选择
//! 状态、业务语义（`3d场景.md` §1 §13 §14）。
//!
//! # 依赖口径（`3d场景.md` §12）
//!
//! | 依赖 | 用途 |
//! | --- | --- |
//! | `geom23_contracts` | `camera`（`CameraParams`）、`light`（`LightKind` / `LightIntensity`）、`space`（`AffineTransform`）、`base`（`Point3D` / `Vector3` / `Quat` / `Color4` / `BBox3D`）、`mesh::Mesh`、`frame`（`DirtySet`）、`error` |
//! | `geom23_math` | 4×4 矩阵与四元数（`mat` / `quat3`）、投影与视锥（`projection`）、包围盒与求交（`bbox::from_points` / `union` / `transformed` / `ray_hit` / `ray_triangle`） |
//! | `geom23_usd` | `path::SdfPath` 作 USD 节点引用；本层的「节点 ⇄ USD 数据」交接见 [`object::write_to_usd`] / [`object::read_from_usd`] |
//! | `geom23_anim` | 骨架期没有调用点：动画求值由 kernel 的时间阶段取，本层只吃已求值的数据 |
//!
//! 网格数据类型住在契约层（`l1_geom23_usd/usd.md` §11 的第一种做法），所以本层**不依赖**
//! `geom23_mesh`：网格编辑仍在那边，本层只持有数据与引用。
//!
//! # 数据口径
//!
//! - 坐标：调用方给的数据已是家族空间（右手、Y 上、正面 +Z、单位米，`00_doc/00_契约.md` §2.1）；
//!   与 USD 的换算只在 `geom23_usd` 边界做一次。
//! - 矩阵：行主序 4×4、行向量左乘 `p' = p * M`、平移在第 4 行（契约 §2.2），与
//!   [`geom23_math::transform`] 的 TRS 语义一致。
//! - 变换堆栈：按 OpenUSD 的 `xformOpOrder`，**列表里靠后的操作先作用于点**
//!   （`[translate, rotate, scale]` = 先缩放、再旋转、最后平移）；`reset_stack` 断开父级。
//! - 节点编号：`NodeId` 是槽位下标，删掉的编号**不复用**，脏标记与缓存不会串。
//! - 相机：外参取自场景里第一台可见相机节点的世界变换（相机局部看向 −Z），内参来自
//!   [`geom23_contracts::camera::CameraParams`]；本层不额外存一套相机位置。
//! - 相机与灯光不参与包围盒（`3d场景.md` §8）；可见性按层级向下继承。
//!
//! # 目录（对应 `3d场景.md` §4 的七个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_node` | 节点编号与种类、槽位表、节点树、相机查找 | [`node`] [`store`] [`scene`] |
//! | `02_xform` | 变换操作堆栈、局部 / 世界变换、欧拉角互转 | [`xform_op`] [`world`] |
//! | `03_object` | 网格 / 材质 / 灯光绑定、对象读写、USD 数据交接 | [`binding`] [`object`] |
//! | `04_bounds` | 局部 / 世界包围盒、包围盒缓存 | [`bounds`] |
//! | `05_update` | 变化收集、脏标记、统一重算与两档缓存 | [`dirty`] |
//! | `06_pick` | 视口、射线、屏幕拾取 | [`pick`] |
//! | `07_view` | 相机矩阵、视锥裁剪、渲染数据 | [`view`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_mesh`、`l1_geom23_usd` 一致）。
//!
//! # 落地状态（`3d场景.md` §17 的五期全部接通）
//!
//! | 期 | 模块 | 落点 |
//! | --- | --- | --- |
//! | 一 | [`node`] [`store`] [`scene`] [`xform_op`] [`world`] | 节点树增删改 / 换父 / 先序 / 可见性继承；`local_transform`、`world_transform`（含 `reset_stack` 断链）、`to_euler_deg` / `from_euler_deg` |
//! | 二 | [`binding`] [`object`] [`bounds`] | 绑定与对象读写；局部盒由点集算、世界盒由局部盒经世界变换重取轴对齐盒、子树并集 |
//! | 三 | [`dirty`] [`view`] | [`dirty::apply`] 按队列重算世界变换与盒并写 [`dirty::UpdateCache`]；[`view::build_view`] 出相机矩阵、六平面视锥裁剪、按材质分组、灯光列表 |
//! | 四 | [`pick`] | 屏幕 → 世界射线，世界包围盒预筛 + 扇形三角化后逐三角形求交，取最近命中 |
//! | 五 | [`object`] | 节点 ⇄ [`object::UsdNodeSpec`] 双向转换：导出按先序摊平（子名取来源名，否则「类型名 + 槽位号」），导入按 prim 路径还原父子层级，未知类型保留为空节点 + 原类型名 |
//!
//! 仍未在本 crate 内完成的一步只有「把 [`object::UsdNodeSpec`] 落到 Stage 上」：
//! `geom23_usd` 的 `Stage::{open,create,save}` 还是它自己的 `Unsupported`，归那边期次，
//! 本层不碰文件（`3d场景.md` §11 §14）。
//!
//! ```text
//! // 后续给上层用的约定（十行提醒）
//! 1  改了变换 / 属性只 mark，不重算；帧前调一次 update::apply
//! 2  mark_subtree 已展开后代，apply 不再扩散范围；recompute_count 就是验收口径
//! 3  相机 / 灯光不进包围盒，也不进 items，只进 lights
//! 4  build_view / pick 都要求场景里有可见相机节点，否则 InvalidParam
//! 5  正交相机的宽度按 horizontal_fov_deg 在 focus_distance 处换算（契约没有单独字段）
//! 6  USD 交接只到 UsdNodeSpec，Stage 读写归 geom23_usd
//! 7  不认识的 USD 类型走空节点 + 原类型名，保存时原样写回；导入按路径层级挂回父子
//! 8  网格数据类型来自契约层，本层不依赖 geom23_mesh
//! 9  所有矩阵都是行向量口径，别混用列向量乘法
//! 10 不引入第三方 crate（00_契约 §10-12）
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_node/01_node.rs"]
pub mod node;
#[path = "01_node/02_store.rs"]
pub mod store;
#[path = "01_node/03_scene.rs"]
pub mod scene;

#[path = "02_xform/01_op.rs"]
pub mod xform_op;
#[path = "02_xform/02_world.rs"]
pub mod world;

#[path = "03_object/01_binding.rs"]
pub mod binding;
#[path = "03_object/02_object.rs"]
pub mod object;

#[path = "04_bounds/01_bounds.rs"]
pub mod bounds;

#[path = "05_update/01_dirty.rs"]
pub mod dirty;

#[path = "06_pick/01_pick.rs"]
pub mod pick;

#[path = "07_view/01_view.rs"]
pub mod view;
#[path = "07_view/02_orbit.rs"]
pub mod orbit;

pub use error::{Scene3dResult, SceneError};
pub use node::{Node, NodeId, NodeKind, UsdPrimRef};
pub use scene::Scene3d;

#[cfg(test)]
mod contract_alignment {
    //! 依赖口径与端到端链路的证据：相机 / 网格类型只有契约层一份（`00_doc/00_契约.md` §10-12）。

    use geom23_contracts::base::{Point3D, Vector3};
    use geom23_contracts::camera::{CameraParams, Projection};
    use geom23_contracts::mesh::Mesh;

    use crate::binding::MeshBinding;
    use crate::node::NodeKind;
    use crate::xform_op::{XformOp, XformOps};

    fn camera() -> CameraParams {
        CameraParams {
            projection: Projection::Perspective,
            horizontal_fov_deg: 60.0,
            clipping_range: (0.1, 100.0),
            focus_distance: 5.0,
            f_stop: 0.0,
        }
    }

    #[test]
    fn camera_params_come_from_contracts() {
        assert_eq!(NodeKind::Camera(camera()).type_name(), "Camera");
    }

    #[test]
    fn mesh_bounds_really_wrap_the_points() {
        let mut scene = crate::Scene3d::new();
        let node = scene
            .add_child(
                scene.root,
                NodeKind::mesh(MeshBinding::new(Mesh {
                    points: vec![[0.0, 0.0, 0.0], [1.0, 2.0, 3.0]],
                    ..Mesh::new()
                })),
            )
            .unwrap();
        let bounds = crate::bounds::local_bounds(&scene, node).unwrap().unwrap();
        assert_eq!(
            bounds.min,
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0
            }
        );
        assert_eq!(
            bounds.max,
            Point3D {
                x: 1.0,
                y: 2.0,
                z: 3.0
            }
        );
    }

    #[test]
    fn scene_root_is_a_group_and_tree_grows() {
        let mut scene = crate::Scene3d::new();
        assert_eq!(scene.kind(scene.root).unwrap().type_name(), "Scope");
        let world = scene.add_child(scene.root, NodeKind::Group).unwrap();
        assert_eq!(scene.node(world).unwrap().parent, Some(scene.root));
        assert_eq!(scene.descendants(scene.root).unwrap(), vec![world]);
        assert!(scene.revision() > 0);
    }

    #[test]
    fn whole_chain_from_transform_to_pick_and_view() {
        // 一台朝 −Z 的相机 + 一块会动的方块：改变换 → 标记 → 重算 → 出渲染数据 → 拾取
        let mut scene = crate::Scene3d::new();
        let camera_node = scene
            .add_child(
                scene.root,
                NodeKind::Xform(XformOps::with_ops(vec![XformOp::Translate(Vector3 {
                    x: 0.0,
                    y: 0.0,
                    z: 10.0,
                })])),
            )
            .unwrap();
        scene
            .add_child(camera_node, NodeKind::Camera(camera()))
            .unwrap();
        let holder = scene
            .add_child(scene.root, NodeKind::Xform(XformOps::new()))
            .unwrap();
        let quad = scene
            .add_child(
                holder,
                NodeKind::mesh(MeshBinding::new(Mesh {
                    points: vec![
                        [-1.0, -1.0, 0.0],
                        [1.0, -1.0, 0.0],
                        [1.0, 1.0, 0.0],
                        [-1.0, 1.0, 0.0],
                    ],
                    face_vertex_counts: vec![4],
                    face_vertex_indices: vec![0, 1, 2, 3],
                    ..Mesh::new()
                })),
            )
            .unwrap();

        let viewport = crate::pick::Viewport::new(800.0, 600.0).unwrap();
        let view = crate::view::build_view(&scene, &camera(), &viewport).unwrap();
        assert_eq!(view.item_count(), 1);
        assert_eq!(view.items[0].node, quad);

        let mut queue = crate::dirty::DirtyQueue::new();
        let mut cache = crate::dirty::UpdateCache::new();
        queue.mark_subtree(&scene, holder).unwrap();
        let report = crate::dirty::apply(&scene, &mut queue, &mut cache).unwrap();
        assert_eq!(report.recompute_count, 2);

        let hit = crate::pick::pick(&scene, &camera(), &viewport, [400.0, 300.0])
            .unwrap()
            .unwrap();
        assert_eq!(hit.node, quad);
        assert!((hit.distance - 10.0).abs() < 1e-9);
    }
}

#[path = "08_gizmo/01_gizmo.rs"]
pub mod gizmo;
