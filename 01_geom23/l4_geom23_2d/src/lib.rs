// 代码风格鸿蒙化
// USD 未涉及：本 crate 是 2D 文档、图层、流水线与位图导出层，不负责 USD 场景序列化。
//! `geom23_2d`：2D 编辑层（产品线 `l4_`，设计见 `l4_geom23_2d/2d.md`）。
//!
//! # 定位
//!
//! 只组织「用户做一次 2D 编辑操作时，各模块按什么顺序配合」（`2d.md` §1 §3）。
//! **不实现**底层算法、图层合成、视图操作、命令与撤销的实现、界面布局、业务语义
//! （`2d.md` §7）；像素归 `geom23_image`、路径归 `geom23_svg`、文字归 `geom23_text`、
//! 场景组织归 `geom23_scene2d`、撤销与选择集归 `geom23_editor`、视图与坐标换算归
//! `geom23_ui_scene`、帧调度归 `geom23_kernel`（`2d.md` §6）。
//!
//! # 依赖口径（`2d.md` §4.2）
//!
//! | 层级 | crate | 骨架期状态 |
//! | --- | --- | --- |
//! | L0 | `geom23_contracts` | 已声明：`FormatId` / `Rect2D` / `BlendMode`、错误类型折算 |
//! | L0 | `geom23_math` / `geom23_num` | 未声明：本层没有直接调用点；`geom23_num` 尚未建包 |
//! | L1 | `geom23_image` | 已接通：`PsdCodec` 读合并合成图、写 8 位原始压缩 PSD，`PngCodec` 写 PNG；JPG 等编码器仍缺 |
//! | L1 | `geom23_svg` | 已声明：`open_svg` 用 `SvgDocument::parse` 建矢量图层 |
//! | L1 | `geom23_text` | 未声明：文字工具落数据时要排版，期三接通时再加 |
//! | L2 | `geom23_scene2d` | 已声明：文档持有一棵 2D 场景，导出走 `export::export` |
//! | L2 | `geom23_ui` | 未声明：面板与控件不进本层 |
//! | L3 | `geom23_kernel` / `geom23_ui_scene` / `geom23_editor` | 未声明：`geom23_editor` 目前是空壳（定位待定），同步与撤销先按约定走上层 |
//!
//! # 数据与流程口径
//!
//! - 一次操作六步（`2d.md` §3）：按下 → `begin_operation` → 拖动只出预览 → 松开出结果
//!   → `commit` 记一条撤销并写文档 → `mark_changed` 只更新变化部分。
//! - 预览不进文档；Esc 走 `cancel_operation` 清预览、文档不变；`commit` 失败命令不入栈、
//!   文档保持操作前状态（`2d.md` §3，对应 §8 验收 1、2）。
//! - `begin_operation` / `commit` / `cancel_operation` / `mark_changed` 由 `geom23_editor`
//!   提供，本层只按顺序调用。
//!
//! # 目录（对应 `2d.md` §4.1 的四个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_document` | 新建、打开与保存 PSD / SVG、导出图片 | [`document`] |
//! | `02_layer` | 图层增删、排序、编组、属性修改 | [`layer`] |
//! | `03_tool` | 各 2D 工具的流程 | [`tool`] |
//! | `04_pipeline` | 规定各类操作依次调用哪些模块 | [`pipeline`] |
//!
//! # 落地状态
//!
//! 按 `2d.md` §9 五期推进，四个模块都已可用，未通的尾巴逐条写清了阻塞点（并进协作看板）：
//!
//! | 模块 | 已通 | 卡住（如实 `Unsupported`） |
//! | --- | --- | --- |
//! | `document` | 新建、打开 SVG（元素 → 矢量图层）、打开 PSD（合成图 → 单层像素并挂入场景）、合成导出位图 `export_buffer`、PNG/PSD 导出与 PSD 像素往返 | PSD 图层树、DPI/ICC/图像资源、多图层、矢量/文字/组、非默认图层属性及 CMYK 保存尚不能保真；当前会显式 `Unsupported`，JPG 等无编码器格式同样不静默成功 |
//! | `layer` | 增删、复制、排序、编组 / 解组、属性（含编组限制与编号不复用） | — |
//! | `tool` | 七类 29 个工具、`begin → drag → finish / cancel` 状态机、落点包围盒 | 像素 / 路径 / 文字算法在期三接下层 |
//! | `pipeline` | 文档与图层操作的真派发（唯一入口）、工具结果分流；PSD 打开后的单层像素已绑定场景 | 选区落 `geom23_editor`，除 PSD 合成图层外的编辑结果与 `scene2d` 节点绑定仍待接 |
//!
//! ```text
//! // 后续给上层用的约定（十行提醒）
//! 1  本层不实现算法：像素、路径、文字、网格一律调用下层 crate
//! 2  预览只显示不落文档；Esc 必须调用 cancel_operation
//! 3  commit 失败命令不入栈，文档保持操作前状态
//! 4  撤销 / 选择集 / 当前工具都在 geom23_editor，本层不自建一份
//! 5  一次操作只走 pipeline 里登记的那条顺序，不临时插步骤
//! 6  文档尺寸、分辨率、色彩模式在建档时定下，后续改动走属性命令
//! 7  图层顺序与编组限制在同一处判定（layer 模块），工具不许自行重排
//! 8  导出由 scene2d 组合、image 编码，本层只传递区域 / 格式 / 分辨率
//! 9  错误出 crate 一律转 ContractError，Unsupported 不许吞掉
//! 10 不引入第三方 crate（00_契约 §10-12）
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_document/01_document.rs"]
pub mod document;

#[path = "02_layer/01_layer.rs"]
pub mod layer;

#[path = "03_tool/01_tool.rs"]
pub mod tool;

#[path = "04_pipeline/01_pipeline.rs"]
pub mod pipeline;

pub use document::{ColorMode, Document2d, DocumentInfo};
pub use error::{Doc2dResult, Error2d};
pub use layer::{Layer, LayerId, LayerKind, LayerProps, LayerTree};
pub use pipeline::{apply_outcome, flow_for, Operation, RunOutput, Step};
pub use tool::{SelectKind, ToolGroup, ToolKind, ToolPhase, ToolResult, ToolSession};
