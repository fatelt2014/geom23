// 代码风格鸿蒙化
// USD 未涉及：本 crate 只保存选择、工具、命令、同步与编辑器预设，不读写 USD 数据。
//! `geom23_editor`：编辑器层（`l3_`）——选择集 / 当前工具 / 命令栈 / 同步 / 上下文 / 默认值。
//!
//! # 定位
//!
//! 编辑控制层（`00_doc/需求与目标/01_设计方案.md` 的「调度与粘合」层、本目录 `编辑.md`）：
//! 只回答「现在选了什么、用的是哪个工具、上一步做了什么、文档哪里变了」，
//! 不实现工具算法、不做界面、不含业务。2D / 3D 两条产品线**共用这一份**。
//!
//! # 落地状态（`编辑.md` §15 五期）
//!
//! | 期 | 模块 | 状态 |
//! | --- | --- | --- |
//! | 一 | `selection`（选择集与元素模式）、`context`（`EditContext` + 变化广播缝） | 已落 |
//! | 一·补 | `overlay`（2D 选中把手 / 参考线叠加树） | 已落 |
//! | 二 | `command`（执行 / 撤销 / 重做 / 合并 / 容量 100） | 已落 |
//! | 三 | `sync`（五类版本号与按版本更新） | 已落 |
//! | 四 | `tool`（工具登记与切换）、`preset`（撤销步数等默认值） | 已落 |
//! | 五 | 合并 / 取消 / 失败处理，与 `geom23_2d` / `geom23_3d` 对接 | 最小接线已落，更多 pipeline 操作待逐项命令化 |
//!
//! 期一的真实现：`selection` 的替换 / 加 / 减 / 切换四种点击语义、
//! 模式切换清空、当前项取最后一项、按节点折契约 `SelectionSet`；
//! `context` 的四项职责（文档读写、选择集只读、工具只读、标记变化）与
//! 「命令结束即失效」的借用表达；泛型 `D` 让 L4 命令能访问具体文档类型。
//! `sync` 提供真实版本号、游标和接收方协议，`command` 与 `editor` 持有共享栈。
//!
//! # 两处命名收敛（以契约为准）
//!
//! | 文档 §5 的名字 | 这里用的名字 | 原因 |
//! | --- | --- | --- |
//! | `SelectionMode { Object, Vertex, Edge, Face }`（选什么） | [`selection::ElementMode`] | 契约 `05_interaction/02_selection.rs` 已占用 `SelectionMode` 表示「替换 / 加 / 减 / 切换」 |
//! | `SelectOp { Replace, Add, Subtract, Toggle }`（怎么改集合） | 契约 `selection::SelectionMode` | 一个名词一处定义，不另立同义枚举 |
//! | `NodeId`（§5 的节点标识） | [`selection::NodeRef`]`(DocumentId, u32)` | 契约层没有节点标识，`scene2d` / `scene3d` 各有一份，而 §11 不许本层依赖它们 |
//!
//! # 目录与模块
//!
//! 物理路径带 `NN_` 序号，`#[path]` 让对外模块名与目录解耦（与 `geom23_mesh` 同做法）。
//!
//! | 目录 | 模块 | 职责 |
//! | --- | --- | --- |
//! | `00_base` | [`error`] | `EditError` 与折 `ContractError` |
//! | `01_selection` | [`selection`] / [`selection_state`] | 选择项与模式 / 选择集状态机 |
//! | `02_context` | [`context`] | `EditContext`、`Changed`、`ChangeSink` |
//! | `03_overlay` | [`overlay`] | 2D 选中框 / 8 把手 / 参考线叠加树与屏幕折算 |
//! | `04_command` | [`command`] | 上下文命令、契约命令适配、合并与撤销/重做栈 |
//! | `05_sync` | [`sync`] | 五类版本号、变化游标、增量接收方协议 |
//! | `06_tool` | [`tool`] | 工具登记、当前工具、切换生命周期 |
//! | `07_preset` | [`preset`] | 撤销容量、3D 初始模式、选择是否入栈 |
//! | `08_editor` | [`editor`] | 装配选择、工具、同步、预设与命令栈的编辑器门面 |
//!
//! ```text
//! // 给上层用的约定（十行提醒）
//! 1  定位已定（01_设计方案.md L3 + 编辑.md §4 六模块）：按 §15 期次铺，不许先自造模块
//! 2  两条产品线（2d / 3d）共用这一份命令栈与选择集
//! 3  commit 失败命令不入栈，文档保持操作前状态（期二）
//! 4  preview 状态不进撤销记录
//! 5  命令实现走 geom23_contracts::edit::Command，撤销栈在本 crate（期二）
//! 6  选择集与当前工具只有一份，界面与工具读同一处
//! 7  mark_changed 只广播变化项，不整体刷新
//! 8  本层不碰文件，落盘一律经 geom23_contracts::fs
//! 9  错误出 crate 一律转 ContractError，Unsupported 不许吞掉
//! 10 不引入第三方 crate（00_契约 §10-12）
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_selection/01_item.rs"]
pub mod selection;

#[path = "01_selection/02_state.rs"]
pub mod selection_state;

#[path = "02_context/01_context.rs"]
pub mod context;

#[path = "03_overlay/01_overlay.rs"]
pub mod overlay;

#[path = "04_command/01_command.rs"]
pub mod command;

#[path = "05_sync/01_sync.rs"]
pub mod sync;

#[path = "06_tool/01_tool.rs"]
pub mod tool;

#[path = "07_preset/01_preset.rs"]
pub mod preset;

#[path = "08_editor/01_editor.rs"]
pub mod editor;

pub use command::{CommandStack, ContextApply, ContextUndo, EditorCommand};
pub use context::{ChangeSink, Changed, EditContext};
pub use editor::Editor;
pub use preset::EditorPresets;
pub use sync::{ChangeCursor, ChangeReceiver, ChangeVersions};
pub use tool::{ToolInfo, ToolLifecycle, ToolRegistry};
