// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**编辑层**——草图（`Sketch`）、拓扑（`PolygonTopology`）、选区（`Sel`）、参数（`Params`）、
//!   操作注册表（`OPS`）。这是 `00_doc/00_必读/03_geom23 USD 规范.md`（几何 §7）的代码落点。
//! 参数和返回：`Sketch::{cube, from_mesh, to_mesh}`；`PolygonTopology::build`；`Sel`；`OPS`。
//! 一般用法：
//! ```text
//! let mut sketch = Sketch::cube(0.7);
//! let topo = PolygonTopology::build(&sketch);
//! let mut sel = Sel::new();
//! sel.set(ElemKind::Face, 0, false);
//! let spec = registry::of(OpKind::Inset);
//! if spec.can_run(&sketch, &sel) {
//!     if let (Some(next), skipped) = (spec.apply)(&sketch, &topo, &sel, &Params::from_specs(spec.params)) {
//!         sketch = next;                       // 换掉草图，`revision` 已经 +1
//!         let topo = PolygonTopology::build(&sketch);   // 拓扑要重建（结构变了）
//!     }
//! }
//! let mesh = sketch.to_mesh();                 // 出渲染副本
//! ```
//! 用在案例：`geom23-demo-editmod`
//!
//! ## 五个对象，一条依赖链
//!
//! ```text
//! Object   ── 场景里的一个东西：草图 + 变换 + 颜色（案例的事，SDK 不管）
//!   Mesh   ── 渲染容器（`geom::mesh`，顶点按面复制、三角形索引）
//!   Sketch ── 编辑真值（本模块，共享顶点 + 多边形面表 CSR）
//! Element  ── 点/边/面（由 `Sel` + `PolygonTopology` 表达，没有独立对象）
//!   Op     ── 一张 `OpSpec`（本模块 registry）
//! ```
//!
//! 依赖方向**只允许向下**：`Op` 只读 `Sketch`/`Sel`/`Params`；`Sketch` 不认识 `Mesh` 之外的
//! 任何东西；`Mesh`/`ops` 那一层**完全不知道** `edit` 存在（`ops` 一行都不用改，这是硬边界）。
//!
//! ## 与 `geom::ops` 的分工（别再混）
//!
//! - `geom::ops`：**渲染容器上的算子**——`subdivide_quads`/`extrude`/`bevel` 都是「给我一个
//!   `Mesh`，还你一个新 `Mesh`」，顶点复制、三角形索引、硬边法线，服务于出图。
//! - `geom::edit`：**编辑视图上的操作**——共享顶点、多边形面、可选择、可撤销，服务于建模。
//!
//! 两者之间**只经 `to_mesh` / `from_mesh`**。想把 `poke` 写成 `ops` 里的一个函数，就必须先
//! 让 `ops` 认识「共享顶点 + 多边形面」，那等于把 `ops` 改成 `edit`——所以明确
//! 否掉这条路：**新操作一律落在 `edit::ops`**。
//!
//! ## 一帧的典型顺序（案例里就是这么写的）
//!
//! ```text
//! 输入 → 拾取（用 topo + 射线）→ 改 Sel → 面板问 can_run → 用户点按钮
//!      → apply（sketch, topo, sel, params）→ 换 sketch、重建 topo、清选区
//!      → to_mesh 出渲染副本 → 画
//! ```
//!
//! 拓扑**每帧最多建一次**，且只在 `sketch.revision()` 变了（或换了对象）时重建；拖动顶点只改
//! `positions_mut()`，不动面表，所以拖动期间拓扑缓存一直有效。

pub mod ops;
pub mod params;
pub mod registry;
pub mod selection;
pub mod sketch;
pub mod topology;

pub use ops::FaceSink;
pub use params::{Counts, ParamSpec, Params, MAX_PARAMS};
pub use registry::{OpKind, OpSpec, OpStatus, OPS};
pub use selection::{Bits, ElemKind, Sel};
pub use sketch::{FaceId, Sketch, WELD_EPS};
pub use topology::{NONE_FACE, PolyEdge, PolygonTopology};
