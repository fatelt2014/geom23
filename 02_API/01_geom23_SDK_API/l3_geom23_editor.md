# l3_geom23_editor API

模块 11 个 / 函数 119 个 / 类型 26 个 / 常量 6 个 / 再导出 6 个；✅️完成 157 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l3_geom23_editor`](#l3_geom23_editor) | 6 | 6 | 0 | 0 | 0 | 0 | 6 |
| [`l3_geom23_editor::error`](#l3_geom23_editorerror) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l3_geom23_editor::selection`](#l3_geom23_editorselection) | 11 | 11 | 0 | 3 | 8 | 0 | 0 |
| [`l3_geom23_editor::selection_state`](#l3_geom23_editorselection_state) | 14 | 14 | 0 | 1 | 13 | 0 | 0 |
| [`l3_geom23_editor::context`](#l3_geom23_editorcontext) | 17 | 17 | 0 | 3 | 14 | 0 | 0 |
| [`l3_geom23_editor::overlay`](#l3_geom23_editoroverlay) | 24 | 24 | 0 | 6 | 13 | 5 | 0 |
| [`l3_geom23_editor::command`](#l3_geom23_editorcommand) | 18 | 18 | 0 | 4 | 14 | 0 | 0 |
| [`l3_geom23_editor::sync`](#l3_geom23_editorsync) | 15 | 15 | 0 | 3 | 12 | 0 | 0 |
| [`l3_geom23_editor::tool`](#l3_geom23_editortool) | 16 | 16 | 0 | 3 | 13 | 0 | 0 |
| [`l3_geom23_editor::preset`](#l3_geom23_editorpreset) | 6 | 6 | 0 | 1 | 4 | 1 | 0 |
| [`l3_geom23_editor::editor`](#l3_geom23_editoreditor) | 29 | 29 | 0 | 1 | 28 | 0 | 0 |

## `l3_geom23_editor`

文件：`src/lib.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 0 / 常量 0 / 再导出 6）

```rust
pub use command::{CommandStack, ContextApply, ContextUndo, EditorCommand};
```
✅️完成

```rust
pub use context::{ChangeSink, Changed, EditContext};
```
✅️完成

```rust
pub use editor::Editor;
```
✅️完成

```rust
pub use preset::EditorPresets;
```
✅️完成

```rust
pub use sync::{ChangeCursor, ChangeReceiver, ChangeVersions};
```
✅️完成

```rust
pub use tool::{ToolInfo, ToolLifecycle, ToolRegistry};
```
✅️完成

## `l3_geom23_editor::error`

文件：`src/00_base/01_error.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum EditError
```
成员：`WrongMode`, `UnknownTool`, `DuplicateTool`
✅️完成 · 编辑器层的失败。

## `l3_geom23_editor::selection`

文件：`src/01_selection/01_item.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 3 / 函数 8 / 常量 0 / 再导出 0）

```rust
struct NodeRef
```
成员：`document`, `node`
✅️完成 · 中性节点引用：哪份文档里的哪个节点。  `node` 是上层（`scene2d` / `scene3d`）`NodeId` 的序号；`document` 区分多文档， 免得两份文档的同号节点互相顶掉。

```rust
NodeRef::new(document: DocumentId, node: u32) -> Self
```
✅️完成 · 新建。

```rust
enum ElementMode
```
成员：`Object`, `Vertex`, `Edge`, `Face`
✅️完成 · 选择模式：选的是对象，还是某个网格元素（`编辑.md` §5）。  默认 `Object`（§10「3D 初始选择模式 对象」）。

```rust
ElementMode::is_element(self) -> bool
```
✅️完成 · 是否元素级（点 / 线 / 面）。

```rust
ElementMode::as_str(self) -> &'static str
```
✅️完成 · 模式名，用于错误文案与界面显示。

```rust
enum SelectItem
```
成员：`Layer`, `Object`, `Element`
✅️完成 · 选择集中的一项（`编辑.md` §5）。

```rust
SelectItem::node(&self) -> NodeRef
```
✅️完成 · 所属节点。

```rust
SelectItem::is_element(&self) -> bool
```
✅️完成 · 是否为元素级项。

```rust
SelectItem::kind(&self) -> &'static str
```
✅️完成 · 类别名（错误文案与界面显示用）。

```rust
SelectItem::fits(self, mode: ElementMode) -> bool
```
✅️完成 · 是否属于某个模式（`编辑.md` §5：对象模式选对象，点 / 线 / 面模式选元素）。

```rust
SelectItem::contract_id(self, instance: InstanceId) -> SelectId
```
✅️完成 · 折成契约 `SelectId`：对象 / 图层是「整个实例」（`sub == 0`）， 元素用 `sub = index + 1`（契约规定 `0` 留给整个实例，元素号 0 与它相撞）。

## `l3_geom23_editor::selection_state`

文件：`src/01_selection/02_state.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 1 / 函数 13 / 常量 0 / 再导出 0）

```rust
struct SelectionState
```
✅️完成 · 选择集状态（`编辑.md` §5）。

```rust
SelectionState::new() -> Self
```
✅️完成 · 空选择集，模式取默认（`Object`，§10）。

```rust
SelectionState::mode(&self) -> ElementMode
```
✅️完成 · 当前模式。

```rust
SelectionState::set_mode(&mut self, mode: ElementMode) -> usize
```
✅️完成 · 切换模式；模式真的变了就清空选择集（§5「切换后清空选择集」）。  返回被清掉的项数，供界面决定要不要重画高亮。

```rust
SelectionState::select<I>(&mut self, op: SelectionMode, items: I) -> Result<usize, EditError> where I: IntoIterator<Item = SelectItem>,
```
✅️完成 · 按 `op` 改选择集（§5 的四种点击行为），返回操作后的项数。  - `Replace`：先清空再收这一批； - `Add`：已在集合里的跳过，其余追加； - `Remove`：这一批里已有的移掉； - `Toggle`：这一批里逐项反选。  任一项与当前模式不符即整体失败、集合保持原样（不半途改一半）。

```rust
SelectionState::clear(&mut self)
```
✅️完成 · 清空选择集，模式不变。

```rust
SelectionState::items(&self) -> &[SelectItem]
```
✅️完成 · 全部项（按加入顺序）。

```rust
SelectionState::active(&self) -> Option<SelectItem>
```
✅️完成 · 当前项：最后加入的那一项（§5，用于属性面板与对齐）。

```rust
SelectionState::len(&self) -> usize
```
✅️完成 · 项数。

```rust
SelectionState::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
SelectionState::contains(&self, item: SelectItem) -> bool
```
✅️完成 · 是否含某一项。

```rust
SelectionState::nodes(&self) -> Vec<NodeRef>
```
✅️完成 · 选中对象（对象模式下的图层 / 对象节点），按加入顺序。

```rust
SelectionState::elements_of(&self, object: NodeRef) -> Vec<u32>
```
✅️完成 · 某个对象下被选中的元素号（元素模式下给网格工具读）。

```rust
SelectionState::as_contract_set<F>(&self, instance_of: F) -> SelectionSet where F: Fn(NodeRef) -> Option<InstanceId>,
```
✅️完成 · 折成契约 `SelectionSet`（面板高亮 / gizmo 读这份）。  `instance_of` 由上层给：`scene2d` / `scene3d` 每帧分配实例号，本层不持有。 映射不到实例的项（对象当前没实例化）跳过——高亮本来就只对实例生效。

## `l3_geom23_editor::context`

文件：`src/02_context/01_context.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 3 / 函数 14 / 常量 0 / 再导出 0）

```rust
enum Changed
```
成员：`Document`, `Layers`, `Objects`, `Selection`, `Tool`
✅️完成 · 变化类别（`编辑.md` §8「每类变化各有一个版本号」）。

```rust
Changed::as_str(self) -> &'static str
```
✅️完成 · 类别名（错误文案与界面显示用）。

```rust
Changed::index(self) -> usize
```
✅️完成 · 版本数组中的固定下标；顺序必须与 [`Self::as_str`] 一致。

```rust
trait ChangeSink
```
✅️完成 · 变化广播的接收方（三期 `sync` 实现；期一用测试里的收集器验证转发）。

```rust
ChangeSink::mark_changed(&mut self, what: Changed)
```
✅️完成 · 某一类变化发生了一次。

```rust
struct EditContext<'a, D: ?Sized = dyn Document>
```
✅️完成 · 命令与工具的编辑上下文（`编辑.md` §9）。  `D` 是具体文档类型。命令闭包需要访问 2D / 3D 的图层树、场景树等具体能力时， 使用 `EditContext<'_, Document2d>` 或 `EditContext<'_, Document3d>`；只依赖契约的 状态自有命令可以继续实现 [`geom23_contracts::edit::Command`]，不经过具体文档泛型。

```rust
EditContext::new( document: &'a mut D, selection: &'a SelectionState, tool: &'a str, changes: &'a mut dyn ChangeSink, ) -> Self
```
✅️完成 · 由上层（`Editor::commit`、`Editor::undo` 等）装配。

```rust
EditContext::document(&self) -> &D
```
✅️完成 · 当前文档（只读）。

```rust
EditContext::document_mut(&mut self) -> &mut D
```
✅️完成 · 当前文档（读写）。改完数据要自己调 [`Self::mark_changed`]。

```rust
EditContext::document_id(&self) -> DocumentId
```
✅️完成 · 当前文档标识（省得每处都 `document().id()`）。

```rust
EditContext::document_state(&self) -> DocumentState
```
✅️完成 · 当前文档状态（`Clean` / `Dirty` / `ReadOnly` / `Closing`）。

```rust
EditContext::selection(&self) -> &SelectionState
```
✅️完成 · 选择集（只读，§9：命令按它决定作用对象）。

```rust
EditContext::tool(&self) -> &str
```
✅️完成 · 当前工具（只读，§9）。

```rust
EditContext::mark_changed(&mut self, what: Changed)
```
✅️完成 · 标记某类变化（§9「修改文档后调用」）。

```rust
EditContext::push(&mut self, command: Box<dyn Command>) -> geom23_contracts::error::Result<()>
```
✅️完成 · 转发契约 `Document::push`（共享命令栈由 `Editor` 持有，文档只做转发）。

```rust
EditContext::undo(&mut self) -> geom23_contracts::error::Result<bool>
```
✅️完成 · 转发契约 `Document::undo`；无历史返回 `false`。

```rust
EditContext::redo(&mut self) -> geom23_contracts::error::Result<bool>
```
✅️完成 · 转发契约 `Document::redo`；无历史返回 `false`。

## `l3_geom23_editor::overlay`

文件：`src/03_overlay/01_overlay.rs` · 共 24 条（✅️完成 24 / ❌️骨架 0；类型 6 / 函数 13 / 常量 5 / 再导出 0）

```rust
const SELECTION_COLOR: u32 = 0x2D_8CFF
```
✅️完成 · 选中包围框与把手的默认颜色（蓝，sRGB `#2D8CFF`）。

```rust
const SELECTION_BOX_WIDTH: f64 = 1.5
```
✅️完成 · 选中包围框默认线宽（屏幕像素）。

```rust
const HANDLE_SIDE: f64 = 8.0
```
✅️完成 · 选中把手方块默认边长（屏幕像素）。

```rust
const GUIDE_COLOR: u32 = 0x00_AE_EF
```
✅️完成 · 参考线默认颜色（青，sRGB `#00AEEF`）。

```rust
const GUIDE_WIDTH: f64 = 1.0
```
✅️完成 · 参考线默认线宽（屏幕像素）。

```rust
struct OverlayStyle
```
成员：`selection_color`, `box_width`, `handle_side`, `guide_color`, `guide_width`
✅️完成 · 叠加树样式：颜色为 sRGB `#RRGGBB`，尺寸为屏幕像素。

```rust
enum GuideAxis
```
成员：`Vertical`, `Horizontal`
✅️完成 · 参考线方向。

```rust
struct Guide
```
成员：`axis`, `position`, `visible`
✅️完成 · 一条参考线（世界坐标，不随选择集变化）。

```rust
Guide::vertical(x: f64) -> Self
```
✅️完成 · 竖直参考线（默认显示）。

```rust
Guide::horizontal(y: f64) -> Self
```
✅️完成 · 水平参考线（默认显示）。

```rust
Guide::with_visible(mut self, visible: bool) -> Self
```
✅️完成 · 设置是否显示。

```rust
enum OverlayKind
```
成员：`SelectionBorder`, `SelectionHandle`, `Guide`
✅️完成 · 一个叠加项的来源，便于产品侧按类型区分（画法相同，都是实心矩形）。

```rust
struct OverlayItem
```
成员：`kind`, `rect`, `color`
✅️完成 · 屏幕空间叠加项：矩形 + sRGB 颜色；按列表顺序画即为正确层级（参考线在下、把手在上）。

```rust
struct OverlayTree
```
✅️完成 · 2D 编辑辅助叠加树：独立于文档节点树的选中框与参考线集合。

```rust
OverlayTree::new() -> Self
```
✅️完成 · 空叠加树。

```rust
OverlayTree::set_selection(&mut self, frame: Option<Rect2D>)
```
✅️完成 · 设置 / 清除当前选中框（世界坐标）；`None` 表示没有选中项。

```rust
OverlayTree::selection(&self) -> Option<Rect2D>
```
✅️完成 · 当前选中框（世界坐标）。

```rust
OverlayTree::add_guide(&mut self, guide: Guide)
```
✅️完成 · 添加一条参考线。

```rust
OverlayTree::set_guides(&mut self, guides: impl IntoIterator<Item = Guide>)
```
✅️完成 · 替换全部参考线。

```rust
OverlayTree::guides(&self) -> &[Guide]
```
✅️完成 · 当前参考线（声明顺序）。

```rust
OverlayTree::remove_guide(&mut self, axis: GuideAxis, position: f64) -> bool
```
✅️完成 · 移除与给定方向与位置相同的参考线；移除成功返回 `true`。

```rust
OverlayTree::clear_guides(&mut self)
```
✅️完成 · 清空全部参考线。

```rust
OverlayTree::is_empty(&self) -> bool
```
✅️完成 · 是否既无选中框也无参考线。

```rust
OverlayTree::build( &self, view: &AffineTransform, viewport: Rect2D, style: &OverlayStyle, ) -> Vec<OverlayItem>
```
✅️完成 · 按当前视图折算成屏幕空间叠加项。  `view` 是设计稿世界坐标 → 输出像素的仿射矩阵，`viewport` 是输出缓冲的像素范围 （原点左上、y 向下）。参考线贯穿整个 `viewport`；隐藏或非有限位置的参考线跳过。 选中框经 `view` 投影为屏幕轴对齐矩形（与既有产品侧包围框口径一致）。

## `l3_geom23_editor::command`

文件：`src/04_command/01_command.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 4 / 函数 14 / 常量 0 / 再导出 0）

```rust
type ContextApply<D> = Box<dyn for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static>
```
✅️完成 · 上下文命令的执行闭包。

```rust
type ContextUndo<D> = Box<dyn for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static>
```
✅️完成 · 上下文命令的撤销闭包。

```rust
struct EditorCommand<D: ?Sized>
```
✅️完成 · 一条可合并的编辑器命令；apply/undo 都能访问具体文档上下文。

```rust
EditorCommand::new<F, U>(label: impl Into<String>, apply: F, undo: U) -> Self where F: for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static, U: for<'a> FnMut(&mut EditContext<'a, D>) -> ContractResult<()> + 'static,
```
✅️完成 · 新建命令。  `apply` 只在首次提交时执行；之后重做会再次执行全部已合并的 apply 步骤。 `undo` 按合并步骤的逆序执行，因此每条逆向闭包只需要恢复自己那一步的旧值。

```rust
EditorCommand::with_merge_key(mut self, key: impl Into<String>) -> Self
```
✅️完成 · 设置合并键；设置后默认允许同键命令合并。

```rust
EditorCommand::with_merge_policy(mut self, policy: MergePolicy) -> Self
```
✅️完成 · 显式设置契约合并策略。

```rust
EditorCommand::label(&self) -> &str
```
✅️完成 · 命令显示名。

```rust
EditorCommand::merge_key(&self) -> Option<&str>
```
✅️完成 · 合并键。

```rust
EditorCommand::merge_policy(&self) -> MergePolicy
```
✅️完成 · 合并策略。

```rust
struct CommandStack<D: ?Sized>
```
✅️完成 · 共享撤销/重做栈。  每个 2D / 3D 文档只有一个 [`CommandStack`]（由 [`crate::Editor`] 持有）， 不在 `Document2d` / `Document3d` 内另建第二份。

```rust
CommandStack::new(capacity: usize) -> Self
```
✅️完成 · 按给定容量建栈；默认容量见 [`crate::preset::DEFAULT_UNDO_CAPACITY`]。

```rust
CommandStack::undo_count(&self) -> usize
```
✅️完成 · 撤销栈长度。

```rust
CommandStack::redo_count(&self) -> usize
```
✅️完成 · 重做栈长度。

```rust
CommandStack::undo_name(&self) -> Option<&str>
```
✅️完成 · 下一条可撤销命令的显示名。

```rust
CommandStack::redo_name(&self) -> Option<&str>
```
✅️完成 · 下一条可重做命令的显示名。

```rust
CommandStack::clear(&mut self)
```
✅️完成 · 清空撤销与重做栈；打开或新建文档时调用。

```rust
CommandStack::set_capacity(&mut self, capacity: usize)
```
✅️完成 · 修改容量；缩小容量时立即丢弃最早的命令。

```rust
CommandStack::capacity(&self) -> usize
```
✅️完成 · 当前容量。

## `l3_geom23_editor::sync`

文件：`src/05_sync/01_sync.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 3 / 函数 12 / 常量 0 / 再导出 0）

```rust
struct ChangeVersions
```
✅️完成 · 五类编辑变化的版本号集合。

```rust
ChangeVersions::new() -> Self
```
✅️完成 · 新建一组全部为零的版本号。

```rust
ChangeVersions::mark_changed(&mut self, what: Changed)
```
✅️完成 · 某一类变化发生一次，版本号加一。

```rust
ChangeVersions::version(&self, what: Changed) -> u64
```
✅️完成 · 读取某一类的当前版本号。

```rust
ChangeVersions::reset(&mut self)
```
✅️完成 · 全部版本归零；用于打开 / 新建文档后重建同步基线。

```rust
ChangeVersions::cursor(&self) -> ChangeCursor
```
✅️完成 · 生成一个接收方初始游标。

```rust
struct ChangeCursor
```
✅️完成 · 接收方记录的上次版本号。

```rust
ChangeCursor::from_versions(versions: &ChangeVersions) -> Self
```
✅️完成 · 从当前版本集合建立游标。

```rust
ChangeCursor::version(&self, what: Changed) -> u64
```
✅️完成 · 读取游标中某一类的版本号。

```rust
ChangeCursor::update(&mut self, current: &ChangeVersions) -> Vec<Changed>
```
✅️完成 · 比较游标与当前版本，返回需要更新的类别。  正常情况下只有版本号增加的类别会被返回；若当前版本小于游标（换文档或重置）， 所有类别都作为「需要重建」返回。比较后游标前进到当前版本。

```rust
ChangeCursor::changed_since(&self, current: &ChangeVersions) -> Vec<Changed>
```
✅️完成 · 只计算变化类别，不推进游标；用于测试和需要先查看差异的调用方。

```rust
trait ChangeReceiver
```
✅️完成 · 按变化类别增量重算的接收方协议。  场景、图层合成器、UI 面板等实现该 trait；[`Self::poll_changes`] 会先推进游标， 再把本周期变化的类别交给 [`Self::apply_changes`]。

```rust
ChangeReceiver::change_cursor_mut(&mut self) -> &mut ChangeCursor
```
✅️完成 · 接收方保存的版本游标。

```rust
ChangeReceiver::apply_changes(&mut self, changed: &[Changed])
```
✅️完成 · 只处理发生变化的类别。

```rust
ChangeReceiver::poll_changes(&mut self, versions: &ChangeVersions)
```
✅️完成 · 比较版本并派发变化。

## `l3_geom23_editor::tool`

文件：`src/06_tool/01_tool.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 3 / 函数 13 / 常量 0 / 再导出 0）

```rust
struct ToolInfo
```
成员：`id`, `name`, `cursor`, `shortcut`
✅️完成 · 工具的静态展示信息。

```rust
ToolInfo::new(id: impl Into<String>, name: impl Into<String>) -> Self
```
✅️完成 · 新建最小工具信息；光标和快捷键可继续链式设置。

```rust
ToolInfo::with_cursor(mut self, cursor: impl Into<String>) -> Self
```
✅️完成 · 设置光标标识。

```rust
ToolInfo::with_shortcut(mut self, shortcut: impl Into<String>) -> Self
```
✅️完成 · 设置快捷键显示文本。

```rust
trait ToolLifecycle
```
✅️完成 · 工具切换生命周期接收方；由 2D / 3D 工具会话实现。

```rust
ToolLifecycle::on_tool_end(&mut self, old_id: &str)
```
✅️完成 · 旧工具被切换结束；参数是旧工具标识。

```rust
ToolLifecycle::on_tool_start(&mut self, new_id: &str)
```
✅️完成 · 新工具开始；参数是新工具标识。

```rust
struct ToolRegistry
```
✅️完成 · 工具登记表与当前工具标识。

```rust
ToolRegistry::new() -> Self
```
✅️完成 · 新建空登记表，默认没有当前工具。

```rust
ToolRegistry::register(&mut self, info: ToolInfo) -> Result<(), EditError>
```
✅️完成 · 登记一个工具；相同标识重复登记返回错误，不覆盖已有元数据。

```rust
ToolRegistry::set_current(&mut self, id: &str) -> Result<(), EditError>
```
✅️完成 · 切换当前工具；未登记的标识不会改变当前状态。

```rust
ToolRegistry::current(&self) -> &str
```
✅️完成 · 当前工具标识；未设置时返回空字符串，避免上层到处处理 `Option`。

```rust
ToolRegistry::current_info(&self) -> Option<&ToolInfo>
```
✅️完成 · 当前工具的完整信息；未设置或登记信息缺失时返回 `None`。

```rust
ToolRegistry::info(&self, id: &str) -> Option<&ToolInfo>
```
✅️完成 · 按标识取工具信息。

```rust
ToolRegistry::tools(&self) -> &[ToolInfo]
```
✅️完成 · 已登记工具列表（按登记顺序）。

```rust
ToolRegistry::contains(&self, id: &str) -> bool
```
✅️完成 · 是否登记了指定工具。

## `l3_geom23_editor::preset`

文件：`src/07_preset/01_preset.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 4 / 常量 1 / 再导出 0）

```rust
const DEFAULT_UNDO_CAPACITY: usize = 100
```
✅️完成 · 撤销栈默认容量（`编辑.md` §7、§10）。

```rust
struct EditorPresets
```
成员：`undo_capacity`, `initial_3d_selection_mode`, `selection_changes_enter_undo`
✅️完成 · 编辑器预设。

```rust
EditorPresets::new() -> Self
```
✅️完成 · 新建默认预设。

```rust
EditorPresets::with_undo_capacity(mut self, capacity: usize) -> Self
```
✅️完成 · 替换撤销容量；零表示不保留任何历史。

```rust
EditorPresets::with_initial_3d_selection_mode(mut self, mode: ElementMode) -> Self
```
✅️完成 · 替换初始 3D 选择模式。

```rust
EditorPresets::with_selection_undo(mut self, enabled: bool) -> Self
```
✅️完成 · 覆盖「选择集是否入栈」的策略。  当前设计默认且推荐 `false`；该方法主要供受控实验和后续设计变更使用。

## `l3_geom23_editor::editor`

文件：`src/08_editor/01_editor.rs` · 共 29 条（✅️完成 29 / ❌️骨架 0；类型 1 / 函数 28 / 常量 0 / 再导出 0）

```rust
struct Editor<D: ?Sized = dyn Document>
```
✅️完成 · 2D / 3D 共用的编辑器状态与命令栈。

```rust
Editor::new() -> Self
```
✅️完成 · 用默认预设创建编辑器。

```rust
Editor::with_presets(presets: EditorPresets) -> Self
```
✅️完成 · 用指定预设创建编辑器。

```rust
Editor::selection(&self) -> &SelectionState
```
✅️完成 · 当前选择集（只读）。

```rust
Editor::selection_mut(&mut self) -> &mut SelectionState
```
✅️完成 · 当前选择集（可写）；选择变化不进入撤销栈。

```rust
Editor::register_tool(&mut self, info: ToolInfo) -> ContractResult<()>
```
✅️完成 · 登记工具。

```rust
Editor::set_tool_observer(&mut self, observer: Box<dyn ToolLifecycle + 'static>)
```
✅️完成 · 注册工具切换生命周期接收方。

```rust
Editor::set_tool(&mut self, id: &str) -> ContractResult<()>
```
✅️完成 · 切换工具。  未知工具不会触发取消或通知。切换成功会取消上一操作的预览、推进工具版本， 并通知旧工具结束、新工具开始；选择集保持不变。

```rust
Editor::current_tool(&self) -> &str
```
✅️完成 · 当前工具标识；未设置时为空字符串。

```rust
Editor::current_tool_info(&self) -> Option<&ToolInfo>
```
✅️完成 · 当前工具的完整信息。

```rust
Editor::tool_info(&self, id: &str) -> Option<&ToolInfo>
```
✅️完成 · 按标识查询工具信息。

```rust
Editor::tools(&self) -> &[ToolInfo]
```
✅️完成 · 已登记工具。

```rust
Editor::begin_operation(&mut self, merge_key: impl Into<String>)
```
✅️完成 · 开始一个可合并的编辑操作。

```rust
Editor::cancel_operation(&mut self) -> ContractResult<()>
```
✅️完成 · 取消未提交操作：清除活动合并键与工具预览，不写命令栈。

```rust
Editor::set_preview_cleanup(&mut self, cleanup: Box<dyn FnMut() + 'static>)
```
✅️完成 · 登记工具侧的预览清理回调；切换工具或提交/取消时执行一次。

```rust
Editor::clear_history(&mut self) -> ContractResult<()>
```
✅️完成 · 清空撤销/重做栈；打开或新建文档时调用。

```rust
Editor::reset_for_document(&mut self) -> ContractResult<()>
```
✅️完成 · 打开或新建文档后的会话重置：清历史、选择集、版本号；保留已登记工具与当前工具。

```rust
Editor::undo_count(&self) -> usize
```
✅️完成 · 撤销栈长度。

```rust
Editor::redo_count(&self) -> usize
```
✅️完成 · 重做栈长度。

```rust
Editor::undo_name(&self) -> Option<&str>
```
✅️完成 · 下一条撤销命令名。

```rust
Editor::redo_name(&self) -> Option<&str>
```
✅️完成 · 下一条重做命令名。

```rust
Editor::mark_changed(&mut self, what: Changed)
```
✅️完成 · 标记一类数据发生变化。

```rust
Editor::version(&self, what: Changed) -> u64
```
✅️完成 · 读取一类数据的版本号。

```rust
Editor::change_cursor(&self) -> ChangeCursor
```
✅️完成 · 当前版本集合的接收方游标。

```rust
Editor::presets(&self) -> &EditorPresets
```
✅️完成 · 编辑器预设。

```rust
Editor::commit(&mut self, doc: &mut D, mut command: EditorCommand<D>) -> ContractResult<()>
```
✅️完成 · 提交一条带文档上下文的命令。  命令先在文档副本上执行；失败时原文档不变、撤销栈不变。成功后副本替换原文档， 并按合并键和策略入栈。

```rust
Editor::push_contract( &mut self, doc: &mut D, command: Box<dyn Command>, ) -> ContractResult<()>
```
✅️完成 · 提交一条状态自有的契约命令。  合并键来自 [`Editor::begin_operation`]；契约命令自己持有数据或句柄。

```rust
Editor::undo(&mut self, doc: &mut D) -> ContractResult<bool>
```
✅️完成 · 撤销栈顶命令；无历史时返回 `false`。  撤销闭包失败时，文档恢复到执行撤销前的副本，命令仍保留在栈顶。

```rust
Editor::redo(&mut self, doc: &mut D) -> ContractResult<bool>
```
✅️完成 · 重做栈顶命令；无历史时返回 `false`。  重做失败时文档恢复到重做前状态，命令仍保留在重做栈顶。

