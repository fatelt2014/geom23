// 代码风格鸿蒙化
// USD 未涉及：本文件只声明网格层模块与文档；USD 读写在 geom23_usd。
//! `geom23_mesh`：网格与建模层（能力层 `l1_`，设计见 `l1_geom23_mesh/网格.md`）。
//!
//! # 定位
//!
//! 只回答「网格长什么样、怎么改」：网格数据与拓扑、点线面选择与变换、建模工具、
//! 雕刻、基本体、法线 / UV / 细分 / 减面 / 度量与 OBJ 几何写出。**不负责**鼠标拾取与 gizmo 显示
//! （属 ui_scene / 编辑器）、撤销栈管理（属 document）、材质、骨骼蒙皮、渲染、外部格式的路径 /
//! 资源分派（`网格.md` §1 §11；l5 负责格式注册表、文件路径、资产与 IO 分派）。
//!
//! # 依赖口径（`网格.md` §10）
//!
//! | 依赖 | 用途 |
//! | --- | --- |
//! | `geom23_contracts` | `base`（`Point3D` / `Vector3` / `Color4` / `BBox3D`）、`mesh`（缓冲布局 **+ 网格数据类型**，与 `l1_geom23_usd` 共用）、`error` |
//! | `geom23_math` | 向量与矩阵运算、`bbox` 度量；数值核的唯一来源 |
//! | `geom23_num`（待建） | 并行与统计（雕刻按区域并行）；建库前不另行造轮子，见文末提醒 |
//!
//! 零第三方依赖（`00_doc/需求与目标/02_安全性保障.md`）：不引入 `rayon` / `nalgebra` /
//! `glam` 之类。
//!
//! # 数据口径（`网格.md` §5 §9）
//!
//! - 坐标 `f64`，右手系、Y 上、单位米（`00_doc/00_契约.md` §2.1）。
//! - 存储即 USD 扁平数组：`points` + `face_vertex_counts` + `face_vertex_indices`，
//!   面内顶点**逆时针为正面**（`UsdGeomMesh`）；类型本身住在 `geom23_contracts::mesh`，
//!   与 `l1_geom23_usd` 共用一份定义（`usd.md` §11）。
//! - 编辑时内部用半边结构，交回调用方前转回扁平数组（[`topology`] ↔ [`mesh`]）。
//! - 每次修改 `revision` 加一；操作结束必须过 [`validate::validate`]，不合法则不改网格
//!   并返回错误（§9 第一条）。
//! - 属性（法线 / UV / primvar）随拓扑一起处理，不留悬空数据；改位置后重算法线，
//!   除非调用方手改过（[`normal`] 与 [`shading`] 区分）。
//!
//! # 目录（对应 `网格.md` §4 的十三个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_data` | 网格数据类型再导出（定义在 `geom23_contracts::mesh`）、primvar、校验 | [`mesh`] [`primvar`] [`validate`] |
//! | `02_topology` | 半边结构、邻接查询、流形检查、扇形三角化 | [`topology`] [`adjacency`] [`manifold`] [`triangulate`] |
//! | `03_select` | 点线面选择集、相连扩展、选择历史 | [`select`] [`grow`] [`selection_history`] |
//! | `04_transform` | 选中元素的移动 / 旋转 / 缩放 | [`transform_op`] [`transform`] |
//! | `05_tool` | 建模工具（预览 → 确认） | [`tool`] [`extrude`] [`inset`] [`bevel`] [`knife`] [`bridge`] [`connect`] [`split`] [`merge`] [`fill`] [`delete`] [`flip`] [`smooth`] |
//! | `06_sculpt` | 雕刻会话、笔刷、空间索引、多分辨率 | [`sculpt`] [`brush`] [`spatial`] [`multires`] |
//! | `07_build` | 基本体创建 | [`cube`] [`plane`] [`sphere`] [`cylinder`] [`cone`] |
//! | `08_normal` | 法线计算与着色模式 | [`normal`] [`shading`] |
//! | `09_uv` | UV 读写、按插值取面角 UV、简单展开、按 UV 产出切线基 | [`uv`] [`unwrap`] [`tangent`] |
//! | `10_subdiv` | 细分方案（Catmull-Clark / Loop） | [`subdiv`] [`catmull_clark`] [`loop_subdiv`] |
//! | `11_decimate` | 减面（二次误差） | [`quadric`] [`decimate`] |
//! | `12_measure` | 面积 / 体积 / 包围盒 | [`measure`] [`bbox`] |
//! | `13_io` | OBJ 等网格几何序列化（当前仅位置与面） | [`io`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_math`、`l1_geom23_image` 一致；workspace 的
//! `rustfmt.toml` 已关掉 `reorder_modules`，序号不会被格式化打乱）。
//!
//! # 骨架状态（2026-12-26，对应 `网格.md` §13 的落地顺序）
//!
//! | 期 | 模块 | 状态 |
//! | --- | --- | --- |
//! | 一 | [`mesh`] [`primvar`] [`validate`] [`topology`] [`adjacency`] [`manifold`] [`normal`] [`cube`] [`plane`] [`sphere`] [`cylinder`] [`cone`] | 数据模型与校验**已落地**；五种基本体 `build` **已写实**（绕序/法线朝外/极点与封盖共用顶点，单测锁定）；[`topology`] **已写实为真半边**（`origin`/`destination`/`face`/`next`/`prev`/`twin`/`edge` 七张表 + 边界半边成环 + `one_ring` / `is_boundary_vertex` / `face_vertices` / `to_mesh`，非流形同向边如实 `Unsupported`）；[`normal`] **已写实**（Newell 面法线 + Uniform/Area/Angle 三权重顶点法线 + `recompute` 写 `primvars:normals`） |
//! | 二 | [`select`] [`grow`] [`selection_history`] [`transform_op`] [`transform`] | 选择集与历史**已落地**；[`transform`] **已写实**（点线面选择 → 受影响顶点集，`Global` / `Local` / `Normal` 三参考系，改完过 `validate` 不通过整份回滚）；[`grow`] **已写实**（`grow` / `shrink` / `edge_loop` / `face_loop` / `linked`，点线面三模式） |
//! | 三 | [`extrude`] [`inset`] [`merge`] [`fill`] [`delete`] [`flip`] [`smooth`] | [`extrude`]（面挤出 / 边界边挤出）、[`inset`]（逐面内插，`individual=false` 整块区域仍 `Unsupported`）、[`merge`]（按距离合并 + 清退化面）、[`fill`]（边界环 → 耳切 / 扇形 / 四边）、[`delete`]（删点 / 边 / 面 + 清孤立点）、[`flip`]（翻绕序 + 闭合网格按带符号体积修回朝外）、[`smooth`]（拉普拉斯）**已写实** |
//! | 四 | [`bevel`] [`knife`] [`bridge`] [`connect`] [`split`] | [`bevel`]（顶点倒角：单段 / 多段 Bézier 角盖 + 扇面三角化；边倒角：单段直切，角点模型 = 偏移线交点 / 未选边交点 / 未切面串 + 扇区顶点，`segments > 1` 仍 `Unsupported`）、[`bridge`]（两条开链 / 闭环搭面，等长直连 + 不等长弧长拉链，绕序一致性校验）、[`connect`]（顶点两两成对切面，`cut_faces=false` 仍 `Unsupported`）、[`split`]（按选中面拆接缝、可选 `fill` 补盖，`detach=true` 无第二网格出口仍 `Unsupported`）**已写实**；[`knife`] 是**契约缺口**（`KnifeParams` / `Selection` 没有切线几何输入，V2 亦无对应实现）→ 如实 `Unsupported` 并写明原因 |
//! | 五 | [`sculpt`] [`brush`] [`spatial`] [`multires`] | [`sculpt`]（`SculptSession::stroke` 六类笔刷 + 对称镜像 + 空间索引重建 + 衰减曲线）、[`brush`]（笔刷参数 + `is_valid`）、[`spatial`]（均匀网格哈希 `build` / `query_sphere`）、[`multires`]（多分辨率层级栈 `active_mesh_mut` / `set_active_level` / `subdivide_once`，非栈顶再细分截断高层）**已写实** |
//! | 六 | [`uv`] [`unwrap`] [`subdiv`] [`catmull_clark`] [`loop_subdiv`] [`decimate`] [`quadric`] [`measure`] [`bbox`] | 度量（面积 / 体积 / 包围盒）、[`subdiv`]（Catmull-Clark / Loop / Bilinear，>100 万面预算拦截）、[`decimate`]（[`quadric`] 二次误差 + 贪心边塌缩）、[`unwrap`]（Planar / Box / Cylindrical 展开 → faceVarying `primvars:st`）**已写实** |
//! | 七 | [`io`] | OBJ 位置 + 面写出、多网格全局顶点基、面索引 / counts / 面顶点数校验**已写实**；glTF / GLB / FBX 完整写出仍依赖材质、贴图、UV 与 V2 编码模型，明确返回 `Unsupported` |
//!
//! 未接通的入口一律返回 [`error::MeshError::Unsupported`] 并写明所属期，**禁止静默降级**
//! （`网格.md` §9 与 `00_doc/00_契约.md` §7 `usd` 的口径一致）。
//!
//! ```text
//! // 需要 geom23_num 补的 API（十行提醒，建库前暂由 geom23_math 顶替）
//! 1  priv 范围统计：给定顶点下标表，返回 min/max/均值/方差（笔刷衰减要用）
//! 2  priv 并行映射：按区域切块并行改点，最终按块序号归并，确定性可复现
//! 3  priv 稀疏矩阵：拉普拉斯平滑与减面的二次型求解
//! 4  priv 最近邻与半径搜索：雕刻空间索引的底（网格 / KD 树）
//! 5  priv 稠密求解：4×4 对称阵最小特征向量（二次误差塌缩用）
//! 6  priv 采样核：笔刷 falloff 的平滑核、细分权重表
//! 7  priv 归约顺序稳定：百万顶点每帧毫秒级，且结果与线程数无关（`网格.md` §8 性能）
//! 8  priv 统一工作池：并行度由 `contracts::job` 给，库内不自建线程
//! 9  pub 以上能力都放在 `l1_geom23_num`，本 crate 只调用，不重复实现
//! 10 在 `geom23_num` 落地前，本 crate 的数值核一律调用 `geom23_math::*` 并注明替换点
//! ```
//!
//! # 与相邻 crate 的边界（`网格.md` §11）
//!
//! 拾取与 gizmo 显示归 ui_scene / 编辑器；撤销重做由调用方按操作记录实现；材质归
//! `geom23_render`；骨骼蒙皮归 `l1_geom23_anim`；USD 读写归 `l1_geom23_usd`；
//! 外部格式的文件路径、资产加载与格式分派归 `l5_geom23_io`，网格几何序列化归本 crate 的
//! [`io`]；上屏归 `geom23_render`。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "00_base/02_vec3.rs"]
pub(crate) mod vec3;

#[path = "01_data/01_mesh.rs"]
pub mod mesh;
#[path = "01_data/02_primvar.rs"]
pub mod primvar;
#[path = "01_data/03_validate.rs"]
pub mod validate;

#[path = "02_topology/01_halfedge.rs"]
pub mod topology;
#[path = "02_topology/02_adjacency.rs"]
pub mod adjacency;
#[path = "02_topology/03_manifold.rs"]
pub mod manifold;
#[path = "02_topology/04_triangulate.rs"]
pub mod triangulate;

#[path = "03_select/01_set.rs"]
pub mod select;
#[path = "03_select/02_grow.rs"]
pub mod grow;
#[path = "03_select/03_history.rs"]
pub mod selection_history;

#[path = "04_transform/01_op.rs"]
pub mod transform_op;
#[path = "04_transform/02_transform.rs"]
pub mod transform;

#[path = "05_tool/01_tool.rs"]
pub mod tool;
#[path = "05_tool/02_extrude.rs"]
pub mod extrude;
#[path = "05_tool/03_inset.rs"]
pub mod inset;
#[path = "05_tool/04_bevel.rs"]
pub mod bevel;
#[path = "05_tool/05_knife.rs"]
pub mod knife;
#[path = "05_tool/06_bridge.rs"]
pub mod bridge;
#[path = "05_tool/07_connect.rs"]
pub mod connect;
#[path = "05_tool/08_split.rs"]
pub mod split;
#[path = "05_tool/09_merge.rs"]
pub mod merge;
#[path = "05_tool/10_fill.rs"]
pub mod fill;
#[path = "05_tool/11_delete.rs"]
pub mod delete;
#[path = "05_tool/12_flip.rs"]
pub mod flip;
#[path = "05_tool/13_smooth.rs"]
pub mod smooth;

#[path = "06_sculpt/01_session.rs"]
pub mod sculpt;
#[path = "06_sculpt/02_brush.rs"]
pub mod brush;
#[path = "06_sculpt/03_spatial.rs"]
pub mod spatial;
#[path = "06_sculpt/04_multires.rs"]
pub mod multires;

#[path = "07_build/01_cube.rs"]
pub mod cube;
#[path = "07_build/02_plane.rs"]
pub mod plane;
#[path = "07_build/03_sphere.rs"]
pub mod sphere;
#[path = "07_build/04_cylinder.rs"]
pub mod cylinder;
#[path = "07_build/05_cone.rs"]
pub mod cone;

#[path = "07_build/06_textured_cube.rs"]
pub mod textured_cube;

#[path = "08_normal/01_compute.rs"]
pub mod normal;
#[path = "08_normal/02_shading.rs"]
pub mod shading;

#[path = "09_uv/01_uv.rs"]
pub mod uv;
#[path = "09_uv/02_unwrap.rs"]
pub mod unwrap;

#[path = "09_uv/03_tangent.rs"]
pub mod tangent;

#[path = "10_subdiv/01_scheme.rs"]
pub mod subdiv;
#[path = "10_subdiv/02_catmull_clark.rs"]
pub mod catmull_clark;
#[path = "10_subdiv/03_loop.rs"]
pub mod loop_subdiv;
#[path = "10_subdiv/04_grid.rs"]
pub mod grid;

#[path = "11_decimate/01_quadric.rs"]
pub mod quadric;
#[path = "11_decimate/02_collapse.rs"]
pub mod decimate;

#[path = "12_measure/01_area.rs"]
pub mod measure;
#[path = "12_measure/02_bbox.rs"]
pub mod bbox;

#[path = "13_io/01_mesh_export.rs"]
pub mod io;

#[cfg(test)]
mod base_identity {
    //! 依赖口径的编译期证据：通用量只有 `contracts::base` 一份（`00_doc/00_契约.md` §10-12）。

    #[test]
    fn base_types_are_the_contracts_types() {
        let point: geom23_contracts::base::Point3D = geom23_contracts::base::Point3D {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        let mesh = crate::mesh::Mesh {
            points: vec![[point.x, point.y, point.z]],
            ..crate::mesh::Mesh::new()
        };
        assert_eq!(mesh.vertex_count(), 1);
        assert_eq!(mesh.face_count(), 0);
    }
}
