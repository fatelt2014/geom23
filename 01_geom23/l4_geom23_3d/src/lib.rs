// 代码风格鸿蒙化
// USD 涉及：本文件声明 3D 层全部模块，其中包含 USD 读写接线；本次更新网格导出与雕刻状态。
//! `geom23_3d`：3D 编辑层（产品线 `l4_`，设计见 `l4_geom23_2d/2d.md` §5）。
//!
//! # 定位
//!
//! 只组织「用户做一次 3D 编辑操作时，各模块按什么顺序配合」；操作行为以 Blender 为准、
//! 数据以 OpenUSD 为准（`3d.md`/`2d.md` §1）。**不实现**网格算法、场景组织、渲染、
//! 材质编辑、命令与撤销的实现、界面布局、业务语义（`2d.md` §7）。
//! 网格归 `geom23_mesh`、USD 归 `geom23_usd`、场景树归 `geom23_scene3d`、
//! 动画与骨骼归 `geom23_anim`、撤销与选择集归 `geom23_editor`、视图与拾取归
//! `geom23_ui_scene`、帧调度归 `geom23_kernel`（`2d.md` §6）。
//!
//! # 依赖口径（`2d.md` §5.2）
//!
//! | 层级 | crate | 现状 |
//! | --- | --- | --- |
//! | L0 | `geom23_contracts` | 已声明：错误折算、`FormatId`、`Mesh` / `Quat` / `CameraParams` |
//! | L0 | `geom23_math` / `geom23_num` | 未声明：本层没有自己算矩阵的调用点；`geom23_num` 尚未建包 |
//! | L1 | `geom23_mesh` | 已声明：原始体、建模工具、雕刻会话与 OBJ 几何写出 |
//! | L1 | `geom23_usd` | 已声明：prim 路径用 `SdfPath` |
//! | L1 | `geom23_anim` | 未声明：期四接骨骼与动画时再加 |
//! | L2 | `geom23_scene3d` | 已声明：场景树、`XformOps`、拾取、USD 桥 |
//! | L2 | `geom23_ui` | 未声明：面板与控件不进本层 |
//! | L3 | `geom23_kernel` / `geom23_ui_scene` / `geom23_editor` | 未声明：`geom23_editor` 目前是空壳（定位待定）
//!
//! # 数据与流程口径
//!
//! - 一次操作六步（`2d.md` §3，两条产品线共用）：按下 → `begin_operation` → 拖动只出预览
//!   → 松开出结果 → `commit` 记撤销并写文档 → `mark_changed` 只更新变化部分。
//! - 预览不进文档；Esc 走 `cancel_operation`；`commit` 失败命令不入栈、文档保持操作前状态。
//! - 选择模式分对象 / 点 / 线 / 面四级，当前模式与选择集由 `geom23_editor` 保存
//!   （`2d.md` §5.4）。
//! - 删除 USD 节点时只做删除标记（`2d.md` §5.3）；保存 USD 时「不支持的内容原样保留」
//!   （§5.5）。
//!
//! # 目录（对应 `2d.md` §5.1 的四个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_document` | 新建、打开与保存 USD、导出网格 | [`document`] |
//! | `02_object` | 对象增删、改名、父子、变换、显示隐藏 | [`object`] |
//! | `03_tool` | 各 3D 工具的流程 | [`tool`] |
//! | `04_pipeline` | 规定各类操作依次调用哪些模块 | [`pipeline`] |
//! | `05_delegate` | 把脏节点同步给渲染委托（契约 `HydraDelegate` 的实现体） | [`hydra`] |
//!
//! # 落地状态
//!
//! | 能力 | 状态 | 卡在哪一层 |
//! | --- | --- | --- |
//! | 新建文档、对象树增删改查、改名、改父子、变换、显隐 | 已通 | — |
//! | 复制对象（网格深拷贝） | 已通 | — |
//! | 节点树 ⇄ USD 描述（`save_usd_specs` / `open_usd_specs`） | 已通 | — |
//! | 屏幕点选、按类型选 | 已通 | 需要相机（`geom23_ui_scene` 提供相机与视口） |
//! | 工具会话（按下 / 拖动 / 松开 / Esc） | 已通 | — |
//! | 原始体新建（立方体 / 平面 / 球 / 圆柱 / 圆锥） | 已通 | — （`geom23_mesh` 五种基本体 `build` 已写实） |
//! | 建模工具、雕刻落笔 | 部分接通 | 常规建模与 `SculptSession::stroke` 已接入；未实现的具体建模分支仍由 `geom23_mesh` 返回明确错误 |
//! | 打开 / 保存 `.usda` | 已通 | 含 `xformOp:transform`（`matrix4d` 整矩阵）读写 |
//! | 导出网格（OBJ） | 已通 | L4 按选中节点组装 `NamedMesh`，序列化在 `geom23_mesh::io`；glTF/GLB/FBX 完整写出仍未迁移 |
//!
//! 以上仍有下层能力缺口（如部分建模分支、glTF/FBX 完整导出）。本层不静默降级、
//! 不伪造成功：下层明确返回的 `Unsupported` 或参数错误按原错误类别上抛。
//!
//! ```text
//! // 后续给上层用的约定（十行提醒）
//! 1  本层不实现算法：网格、USD、动画、渲染一律调用下层 crate
//! 2  预览只显示不落文档；Esc 必须调用 cancel_operation
//! 3  commit 失败命令不入栈，文档保持操作前状态
//! 4  撤销 / 选择集 / 当前工具 / 选择模式都在 geom23_editor，本层不自建一份
//! 5  一次操作只走 pipeline 里登记的那条顺序，不临时插步骤
//! 6  对象增删只动场景树；USD 侧「不支持的内容原样保留」，删除只打标记
//! 7  建模 / 雕刻的结果替换节点网格，不旁路改写顶点缓冲
//! 8  导出网格按选中对象与格式调用 geom23_mesh::io 写出，本层只选定对象、组装名称并保持只读
//! 9  错误出 crate 一律转 ContractError，Unsupported 不许吞掉
//! 10 不引入第三方 crate（00_契约 §10-12）
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_document/01_document.rs"]
pub mod document;

#[path = "02_object/01_object.rs"]
pub mod object;

#[path = "03_tool/01_tool.rs"]
pub mod tool;

#[path = "04_pipeline/01_pipeline.rs"]
pub mod pipeline;

#[path = "05_delegate/01_hydra.rs"]
pub mod hydra;

pub use document::{Document3d, DocumentSource};
pub use error::{Doc3dResult, Error3d};
pub use hydra::{SceneDelegate, SyncRecord, SyncSink};
pub use object::{PrimitiveKind, SceneObject};
pub use pipeline::{flow_for, run, Operation, RunOutput, Step};
pub use tool::{ModelingOp, SelectMode, ToolGroup, ToolKind, ToolPhase, ToolResult, ToolSession};
