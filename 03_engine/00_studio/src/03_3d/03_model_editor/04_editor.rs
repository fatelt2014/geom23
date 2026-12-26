// 代码风格鸿蒙化
// USD 未涉及：模型编辑器状态机 + 叠加层 / 面板落笔，只认舞台 Model 的实体网格与视口相机。
//! 是什么：[`ModelEditor`] —— 三维模型编辑器的**状态机与交互**（`Studio::model_editor()` 打开）：
//!   - 状态：模式 [`EditorMode`]（物体 / 编辑）、元素 [`ElementMode`]（点 / 线 / 面）、工具 [`EditTool`]、
//!     编辑中的实体下标与 `geom23_mesh::select::Selection` 选择集、三轴把手拖动会话；
//!   - 面板：左侧 240 pt 按钮面板（[`EditorPanel`]）——`hits_panel` / `panel_action_at` 命中，
//!     `on_panel_action` 执行（切模式 / 切元素 / 切工具 / 一键操作）；
//!   - 编辑模式指针：`edit_pointer_down`（压中 Blender 把手开始拖，否则记候选点击）、`edit_drag`（按初始网格快照 +
//!     射线绝对增量改选中顶点，转调 [`super::edit::apply_xform_delta_to_selection`]）、`edit_pointer_up`（未拖动则点选点 / 线 / 面）；
//!   - 撤销 / 重做：`push_history` / `undo` / `redo`（`Ctrl+Z` / `Ctrl+Shift+Z`），含物体模式把手拖动；
//!   - 落笔：`draw_overlay`（编辑模式线框 + 选中点线面高亮 + 三轴把手）与 `draw_panel`（左侧面板）。
//!
//! 用在：`Studio::model_editor()` → `Runtime3d`（`01_common/02_studio.rs`）每帧调面板 / 叠加层 / 指针方法。

use geom23_contracts::base::Point3D;
use geom23_image::blend::{fill_rect_px, stroke_line_px};
use geom23_image::buffer::ImageBuffer;
use geom23_mesh::mesh::Mesh;
use geom23_mesh::select::{SelectOp, Selection};
use geom23_mesh::topology::HalfedgeMesh;
use geom23_mesh::validate;

use crate::error::StudioError;
use crate::interaction3d::blender_gizmo::{self, GizmoFrame, XformDrag, XformHandle};
use crate::interaction3d::gizmo::{Selection3d, TransformOrientation};
use crate::interaction3d::pick::{self, ViewCamera};
use crate::stage::model::Model;
use crate::style::Rgba;

use super::edit;
use super::panel::{EditorPanel, PanelAction, PanelState, PANEL_WIDTH_PT};
use super::state::{EditOperator, EditTool, EditorMode, ElementMode};

/// 点击判定阈值（逻辑 pt）：按下到抬起位移不超过它才算点选。
const CLICK_SLOP_PT: f64 = 3.0;
/// 线框颜色（灰）。
const WIRE_HEX: u32 = 0x6E_7681;
/// 选中高亮颜色（橙）。
const ACCENT_HEX: u32 = 0xFF_8C_1A;
/// 未选中顶点颜色（浅灰）。
const VERTEX_HEX: u32 = 0xD9_D9_D9;
/// 未选中顶点方块边长（逻辑 pt）。
const VERTEX_SIZE_PT: f64 = 4.6;
/// 选中顶点方块边长（逻辑 pt）。
const VERTEX_SELECTED_SIZE_PT: f64 = 8.4;
/// 线框线宽（物理 px，乘 DPI 密度前的逻辑基准）。
const WIRE_WIDTH: f64 = 1.1;
/// 选中高亮线宽（物理 px 基准）。
const ACCENT_WIDTH: f64 = 2.4;

/// sRGB 十六进制色 → 线性 RGB（落笔原语吃线性色）。
fn linear_rgb(hex: u32) -> [f32; 3] {
    let color = Rgba::from_hex(hex);
    [color.r, color.g, color.b]
}

/// 编辑模式下一次把手拖动会话（起始网格快照 + 射线拖动；逐帧按绝对增量改选中顶点）。
#[derive(Clone, Debug)]
struct EditDrag {
    /// Blender 口径射线拖动会话。
    xform: XformDrag,
    /// 拖动开始时的网格顶点快照（绝对增量基准，避免漂移）。
    snapshot: Vec<[f64; 3]>,
    /// 拖动开始时的选择集（决定哪些顶点受影响）。
    selection: Selection,
    /// 拖动时的相机（按下后视口相机不动）。
    camera: ViewCamera,
}

/// 一份可撤销的实体状态（网格 + 位姿 + 编辑选择）。
#[derive(Clone, Debug)]
struct HistoryEntry {
    entity: usize,
    mesh: Mesh,
    translation: Point3D,
    rotation_deg: f64,
    rotation_edit_deg: f64,
    selection: Selection,
    element: ElementMode,
}

/// 撤销栈最大深度。
const MAX_HISTORY: usize = 64;

/// 三维模型编辑器（一个 3D 运行时一份）。
pub struct ModelEditor {
    /// 当前模式（物体 / 编辑）。
    mode: EditorMode,
    /// 编辑模式的元素类型（点 / 线 / 面）。
    element: ElementMode,
    /// 编辑模式的常驻工具（选择 / 移动 / 旋转 / 缩放）。
    tool: EditTool,
    /// 变换坐标系（全局 / 局部；与 Selection3d 同步）。
    orientation: TransformOrientation,
    /// 编辑中的实体下标（进入编辑模式时取当前选中实体）。
    entity: Option<usize>,
    /// 编辑模式的网格选择集（点 / 边 / 面编号）。
    selection: Selection,
    /// 编辑模式把手拖动会话。
    drag: Option<EditDrag>,
    /// 编辑模式按下时记的候选点击（位置 + 是否按住 Shift）。
    press: Option<([f64; 2], bool)>,
    /// 当前悬停的把手（高亮提示）。
    hover: Option<XformHandle>,
    /// 撤销栈（Blender `Ctrl+Z`）。
    undo: Vec<HistoryEntry>,
    /// 重做栈（Blender `Ctrl+Shift+Z` / `Ctrl+Y`）。
    redo: Vec<HistoryEntry>,
    /// 左侧 240 pt 按钮面板落笔器。
    panel: EditorPanel,
}

impl ModelEditor {
    /// 建模型编辑器（按需建面板落笔器：字体缺失显式报错）。
    pub fn new() -> Result<Self, StudioError> {
        Ok(Self {
            mode: EditorMode::default(),
            element: ElementMode::default(),
            tool: EditTool::default(),
            orientation: TransformOrientation::default(),
            entity: None,
            selection: Selection::new(),
            drag: None,
            press: None,
            hover: None,
            undo: Vec::new(),
            redo: Vec::new(),
            panel: EditorPanel::new()?,
        })
    }

    /// 当前模式。
    #[must_use]
    pub fn mode(&self) -> EditorMode {
        self.mode
    }

    /// 是否在编辑模式。
    #[must_use]
    pub fn is_edit_mode(&self) -> bool {
        self.mode == EditorMode::Edit
    }

    /// 是否正在拖编辑模式的三轴把手。
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// 当前编辑元素类型。
    #[must_use]
    pub fn element(&self) -> ElementMode {
        self.element
    }

    /// 当前编辑工具。
    #[must_use]
    pub fn tool(&self) -> EditTool {
        self.tool
    }

    /// 面板是否吃掉这个指针位置：面板贴左占满高度，逻辑 pt `x ∈ [0, 240)`。
    #[must_use]
    pub fn hits_panel(&self, pos: [f64; 2]) -> bool {
        pos[0] >= 0.0 && pos[0] < f64::from(PANEL_WIDTH_PT) && pos[1] >= 0.0
    }

    /// 面板命中：逻辑 pt 落在上一帧的哪个按钮上。
    #[must_use]
    pub fn panel_action_at(&self, pos: [f64; 2]) -> Option<PanelAction> {
        self.panel.action_at(pos)
    }

    /// 设定 DPI 密度（逻辑 pt → 物理 px），随渲染帧更新。
    pub fn set_scale(&mut self, scale: f32) {
        self.panel.set_scale(scale);
    }

    /// 当前选中的编辑元素总数（面板信息用）。
    #[must_use]
    pub fn selected_count(&self) -> usize {
        self.selection.total()
    }

    /// 记一份当前实体状态进撤销栈（任何会改网格 / 位姿的操作前调用）。
    fn push_history(&mut self, model: &Model) {
        let Some(index) = self.entity.filter(|i| *i < model.entities().len()) else {
            return;
        };
        self.push_entity_history(model, index);
    }

    /// 记指定实体进撤销栈（物体模式拖把手前由 `Runtime3d` 调用）。
    pub fn push_entity_history(&mut self, model: &Model, index: usize) {
        let Some(entity) = model.entities().get(index) else {
            return;
        };
        self.undo.push(HistoryEntry {
            entity: index,
            mesh: entity.mesh.clone(),
            translation: entity.translation(),
            rotation_deg: entity.rotation_deg(),
            rotation_edit_deg: entity.rotation_edit_deg,
            selection: self.selection.clone(),
            element: self.element,
        });
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 撤销一步（`Ctrl+Z`）；返回是否真的还原了状态。
    pub fn undo(&mut self, model: &mut Model) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        let Some(entity) = model.entities_mut().get_mut(previous.entity) else {
            return false;
        };
        self.redo.push(HistoryEntry {
            entity: previous.entity,
            mesh: entity.mesh.clone(),
            translation: entity.translation(),
            rotation_deg: entity.rotation_deg(),
            rotation_edit_deg: entity.rotation_edit_deg,
            selection: self.selection.clone(),
            element: self.element,
        });
        self.restore(entry_to_restore(previous), entity);
        println!("[model_editor] 撤销");
        true
    }

    /// 重做一步（`Ctrl+Shift+Z` / `Ctrl+Y`）；返回是否真的还原了状态。
    pub fn redo(&mut self, model: &mut Model) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let Some(entity) = model.entities_mut().get_mut(next.entity) else {
            return false;
        };
        self.undo.push(HistoryEntry {
            entity: next.entity,
            mesh: entity.mesh.clone(),
            translation: entity.translation(),
            rotation_deg: entity.rotation_deg(),
            rotation_edit_deg: entity.rotation_edit_deg,
            selection: self.selection.clone(),
            element: self.element,
        });
        self.restore(entry_to_restore(next), entity);
        println!("[model_editor] 重做");
        true
    }

    /// 把一份历史状态写回实体与编辑器选择。
    fn restore(
        &mut self,
        state: (Mesh, Point3D, f64, f64, Selection, ElementMode),
        entity: &mut crate::stage::model::Entity,
    ) {
        let (mesh, translation, rotation_deg, rotation_edit_deg, selection, element) = state;
        entity.mesh = mesh;
        entity.translation = translation;
        entity.rotation_deg = rotation_deg;
        entity.rotation_edit_deg = rotation_edit_deg;
        self.selection = selection;
        self.element = element;
        self.drag = None;
        self.press = None;
    }

    /// `Tab`：切换物体 / 编辑模式（Blender 口径）。
    pub fn toggle_mode(&mut self, selection: &mut Selection3d, model: &mut Model) -> bool {
        let target = if self.mode == EditorMode::Object {
            EditorMode::Edit
        } else {
            EditorMode::Object
        };
        self.on_panel_action(PanelAction::SetMode(target), model, selection)
    }

    /// `1/2/3`：编辑模式切换点 / 线 / 面元素。
    pub fn set_element(
        &mut self,
        element: ElementMode,
        model: &mut Model,
        selection: &mut Selection3d,
    ) -> bool {
        self.on_panel_action(PanelAction::SetElement(element), model, selection)
    }

    /// `A`：全选 / `Alt+A` 取消全选当前编辑元素（Blender 口径）。
    pub fn select_all(&mut self, deselect: bool, model: &Model) -> bool {
        if self.mode != EditorMode::Edit {
            return false;
        }
        if deselect {
            self.selection.clear();
        } else {
            let Some(entity) = self.entity.and_then(|i| model.entities().get(i)) else {
                return false;
            };
            let count = match self.element {
                ElementMode::Vertex => entity.mesh.vertex_count(),
                ElementMode::Edge => {
                    HalfedgeMesh::build(&entity.mesh).map_or(0, |h| h.edge_count())
                }
                ElementMode::Face => entity.mesh.face_count(),
            };
            let ids: Vec<u32> = (0..count as u32).collect();
            self.selection
                .apply(self.element.select_mode(), SelectOp::Set, &ids);
        }
        println!(
            "[model_editor] {}（{}）",
            if deselect { "取消全选" } else { "全选" },
            self.element.label()
        );
        true
    }

    /// `X` / `Delete`：删除当前选中的点 / 线 / 面。
    pub fn delete_selection(&mut self, model: &mut Model, selection: &mut Selection3d) -> bool {
        self.on_panel_action(
            PanelAction::RunOperator(EditOperator::Delete),
            model,
            selection,
        )
    }

    /// 执行面板动作；返回 `true` 表示画面需重渲（改了网格，或叠加层 / 面板状态变了要清掉旧叠加层）。
    /// 调用方（`Runtime3d`）看到 `true` 就 `sync_model()` 让渲染器出干净底图、本帧再叠新叠加层。
    pub fn on_panel_action(
        &mut self,
        action: PanelAction,
        model: &mut Model,
        selection: &mut Selection3d,
    ) -> bool {
        match action {
            PanelAction::SetMode(mode) => {
                if mode == self.mode {
                    return false;
                }
                self.drag = None;
                self.press = None;
                match mode {
                    EditorMode::Object => {
                        self.mode = EditorMode::Object;
                        self.selection.clear();
                        self.entity = None;
                        println!("[model_editor] 物体模式");
                        true
                    }
                    EditorMode::Edit => {
                        if selection.entity().is_none() && !model.entities().is_empty() {
                            selection.select(Some(0));
                        }
                        let Some(index) = selection
                            .entity()
                            .filter(|index| *index < model.entities().len())
                        else {
                            println!("[model_editor] 没有可编辑的实体：场景里没有网格");
                            return false;
                        };
                        self.entity = Some(index);
                        self.selection.clear();
                        self.element = ElementMode::Vertex;
                        self.tool = EditTool::Select;
                        self.mode = EditorMode::Edit;
                        let mesh = &mut model.entities[index].mesh;
                        if let Some((before, after)) = edit::weld_for_edit(mesh) {
                            println!(
                                "[model_editor] 编辑前焊接重合顶点：{before} 点 → {after} 点（硬边网格接成连通流形）"
                            );
                        }
                        println!(
                            "[model_editor] 进入编辑模式：实体 #{index}「{}」（{} 点 / {} 面）",
                            model.entities()[index].name(),
                            model.entities()[index].mesh.vertex_count(),
                            model.entities()[index].mesh.face_count()
                        );
                        true
                    }
                }
            }
            PanelAction::SetElement(element) => {
                if self.mode != EditorMode::Edit {
                    return false;
                }
                self.element = element;
                self.selection.clear();
                self.drag = None;
                println!("[model_editor] 选择元素：{}", element.label());
                true
            }
            PanelAction::SetTool(tool) => {
                if self.mode == EditorMode::Edit {
                    self.tool = tool;
                    self.press = None;
                    if let Some(gizmo_mode) = tool.gizmo_mode() {
                        selection.set_mode(gizmo_mode);
                    }
                    println!("[model_editor] 工具：{}", tool.label());
                } else if let Some(gizmo_mode) = tool.gizmo_mode() {
                    selection.set_mode(gizmo_mode);
                    println!("[model_editor] 变换：{}", tool.label());
                } else {
                    return false;
                }
                true
            }
            PanelAction::RunOperator(operator) => self.run_operator(operator, model),
            PanelAction::ToggleOrientation => {
                let next = self.orientation.toggle();
                self.orientation = next;
                selection.set_orientation(next);
                println!("[model_editor] 坐标系：{}", next.label());
                true
            }
        }
    }

    /// 快捷热键（`G` / `T` / `S` / `Tab`）在编辑模式下切工具；返回是否需要重渲（切了工具就返回 `true`）。
    pub fn set_tool(&mut self, tool: EditTool, selection: &mut Selection3d) -> bool {
        if self.mode != EditorMode::Edit || self.tool == tool {
            return false;
        }
        self.tool = tool;
        self.press = None;
        if let Some(gizmo_mode) = tool.gizmo_mode() {
            selection.set_mode(gizmo_mode);
        }
        println!("[model_editor] 工具：{}", tool.label());
        true
    }

    /// 在当前选择上跑一个一键操作；返回是否改了网格。
    fn run_operator(&mut self, operator: EditOperator, model: &mut Model) -> bool {
        let Some(index) = self.entity.filter(|index| *index < model.entities().len()) else {
            println!("[model_editor] {}：先进入编辑模式", operator.label());
            return false;
        };
        self.push_history(model);
        let mesh = &mut model.entities[index].mesh;
        match edit::run_operator(operator, self.element, mesh, &mut self.selection) {
            Ok(message) => {
                println!("[model_editor] {message}");
                true
            }
            Err(message) => {
                self.undo.pop();
                println!("[model_editor] {message}");
                false
            }
        }
    }

    /// 编辑模式选中集的把手标架（枢轴 = 选择中位，轴 = 全局 / 局部）。
    fn gizmo_frame(&self, model: &Model, camera: &ViewCamera) -> Option<GizmoFrame> {
        if self.selection.is_empty() {
            return None;
        }
        let entity = model.entities().get(self.entity?)?;
        let origin = edit::selection_center_world(&entity.mesh, &self.selection, entity)?;
        let axes = match self.orientation {
            TransformOrientation::Global => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            TransformOrientation::Local => {
                let angle = entity.rotation_deg();
                [
                    pick::rotate_y([1.0, 0.0, 0.0], angle),
                    pick::rotate_y([0.0, 1.0, 0.0], angle),
                    pick::rotate_y([0.0, 0.0, 1.0], angle),
                ]
            }
        };
        GizmoFrame::new(camera, origin, axes)
    }

    /// 编辑模式左键按下：压中 Blender 把手就开始拖，否则记候选点击（抬起时点选元素）。
    /// Shift + 按下只记带 Shift 的候选点击（加选 / 反选），不碰把手；拖动超过阈值时由调用方按相机平移处理。
    pub fn edit_pointer_down(
        &mut self,
        model: &Model,
        camera: &ViewCamera,
        pointer: [f64; 2],
        shift: bool,
    ) {
        self.drag = None;
        self.press = None;
        self.hover = None;
        if self.mode != EditorMode::Edit {
            return;
        }
        if shift {
            self.press = Some((pointer, true));
            return;
        }
        if let (Some(mode), Some(index)) = (self.tool.gizmo_mode(), self.entity) {
            if let Some(frame) = self.gizmo_frame(model, camera) {
                if let Some(handle) = blender_gizmo::pick_handle(camera, &frame, mode, pointer) {
                    if let Some(xform) = XformDrag::begin(camera, &frame, mode, handle, pointer) {
                        self.push_history(model);
                        let entity = &model.entities[index];
                        self.drag = Some(EditDrag {
                            xform,
                            snapshot: entity.mesh.points.clone(),
                            selection: self.selection.clone(),
                            camera: *camera,
                        });
                        self.hover = Some(handle);
                        return;
                    }
                }
            }
        }
        self.press = Some((pointer, shift));
    }

    /// 编辑模式悬停把手高亮；返回是否变化。
    pub fn edit_hover_at(&mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2]) -> bool {
        if self.mode != EditorMode::Edit || self.drag.is_some() {
            return false;
        }
        let next = self.tool.gizmo_mode().and_then(|mode| {
            self.gizmo_frame(model, camera)
                .and_then(|frame| blender_gizmo::pick_handle(camera, &frame, mode, pointer))
        });
        if next == self.hover {
            false
        } else {
            self.hover = next;
            true
        }
    }

    /// 拖动编辑模式把手：按初始快照重算选中顶点；返回本次是否改了网格。
    pub fn edit_drag(&mut self, model: &mut Model, pointer: [f64; 2]) -> bool {
        let Some(drag) = self.drag.as_ref() else {
            return false;
        };
        let Some(delta) = drag.xform.delta(&drag.camera, pointer) else {
            return false;
        };
        if delta.is_identity() {
            return false;
        }
        let Some(index) = self.entity.filter(|index| *index < model.entities().len()) else {
            return false;
        };
        let entity = &model.entities[index];
        let Some(points) = edit::apply_xform_delta_to_selection(
            &entity.mesh,
            &drag.snapshot,
            &drag.selection,
            entity,
            &drag.xform.frame,
            &delta,
        ) else {
            return false;
        };
        let before = entity.mesh.revision;
        let mesh = &mut model.entities[index].mesh;
        let snapshot = mesh.points.clone();
        mesh.points = points;
        if validate::validate(mesh).is_err() {
            mesh.points = snapshot;
            return false;
        }
        edit::after_edit(mesh, before);
        true
    }

    /// 编辑模式左键抬起：`click = true` 是正常抬起（结束拖动；没拖过则按点选处理），`false` 是取消
    /// （只清拖动 / 候选点击）；返回是否吃掉了这次抬起。
    pub fn edit_pointer_up(
        &mut self,
        model: &Model,
        camera: &ViewCamera,
        pointer: [f64; 2],
        shift: bool,
        click: bool,
    ) -> bool {
        if self.mode != EditorMode::Edit {
            return false;
        }
        if !click {
            self.drag = None;
            self.press = None;
            return true;
        }
        if self.drag.take().is_some() {
            self.press = None;
            return true;
        }
        let Some((press, press_shift)) = self.press.take() else {
            return false;
        };
        let dx = pointer[0] - press[0];
        let dy = pointer[1] - press[1];
        if (dx * dx + dy * dy).sqrt() > CLICK_SLOP_PT {
            return true;
        }
        self.edit_click(model, camera, pointer, shift || press_shift);
        true
    }

    /// 编辑模式点选：按当前元素类型拾取最近的点 / 边 / 面；Shift = 反选（加选 / 减选），否则替换选择。
    fn edit_click(&mut self, model: &Model, camera: &ViewCamera, pointer: [f64; 2], shift: bool) {
        let Some(index) = self.entity.filter(|index| *index < model.entities().len()) else {
            return;
        };
        let entity = &model.entities[index];
        let picked = match self.element {
            ElementMode::Vertex => edit::pick_vertex(camera, entity, pointer),
            ElementMode::Edge => HalfedgeMesh::build(&entity.mesh)
                .ok()
                .and_then(|hmesh| edit::pick_edge(&hmesh, camera, entity, pointer)),
            ElementMode::Face => edit::pick_face(camera, entity, pointer),
        };
        let mode = self.element.select_mode();
        let op = if shift {
            SelectOp::Toggle
        } else {
            SelectOp::Set
        };
        match picked {
            Some(id) => {
                self.selection.apply(mode, op, &[id]);
                println!(
                    "[model_editor] {} {} #{id}（当前选中 {}）",
                    if shift { "反选" } else { "选中" },
                    self.element.label(),
                    self.selection.total()
                );
            }
            None => {
                if !shift {
                    self.selection.clear();
                    println!("[model_editor] 点空：清空选择");
                }
            }
        }
    }

    /// 把编辑模式叠加层叠到渲染结果上（物理像素口径：相机按物理画幅建，`scale` 用来把线宽 / 方块换成物理 px）：
    /// 全边线框 → 选中边 / 选中面周长橙色加粗 → 顶点方块 → 三轴把手（移动 / 旋转 / 缩放工具）。
    pub fn draw_overlay(
        &mut self,
        target: &mut ImageBuffer,
        camera: &ViewCamera,
        model: &Model,
        scale: f32,
    ) {
        if self.mode != EditorMode::Edit {
            return;
        }
        let Some(entity) = self.entity.and_then(|index| model.entities().get(index)) else {
            return;
        };
        let mesh = &entity.mesh;
        let scale = f64::from(scale);
        let wire = linear_rgb(WIRE_HEX);
        let accent = linear_rgb(ACCENT_HEX);
        let vertex_color = linear_rgb(VERTEX_HEX);
        let project = |local: [f64; 3]| camera.project(pick::entity_point(entity, local));

        // 全部边（线框）+ 选中边（橙色加粗）。
        if let Ok(hmesh) = HalfedgeMesh::build(mesh) {
            let mut draw_edge = |edge: u32, color: [f32; 3], width: f64| {
                let Some((from, to)) = hmesh.edge_vertices(edge) else {
                    return;
                };
                let (Some(&a), Some(&b)) =
                    (mesh.points.get(from as usize), mesh.points.get(to as usize))
                else {
                    return;
                };
                if let (Some(sa), Some(sb)) = (project(a), project(b)) {
                    stroke_line_px(target, sa, sb, color, width);
                }
            };
            for edge in 0..hmesh.edge_count() as u32 {
                draw_edge(edge, wire, WIRE_WIDTH * scale);
            }
            for &edge in self.selection.edges.as_slice() {
                draw_edge(edge, accent, ACCENT_WIDTH * scale);
            }
        }

        // 选中面的周长（橙色加粗）。
        for &face in self.selection.faces.as_slice() {
            let Ok(corners) = mesh.face(face) else {
                continue;
            };
            for slot in 0..corners.len() {
                let Some(&a) = mesh.points.get(corners[slot] as usize) else {
                    continue;
                };
                let Some(&b) = mesh
                    .points
                    .get(corners[(slot + 1) % corners.len()] as usize)
                else {
                    continue;
                };
                if let (Some(sa), Some(sb)) = (project(a), project(b)) {
                    stroke_line_px(target, sa, sb, accent, ACCENT_WIDTH * scale);
                }
            }
        }

        // 顶点方块：点模式画全部顶点（选中橙、未选中浅灰）；线 / 面模式只画选中顶点。
        let show_all = self.element == ElementMode::Vertex;
        for (index, &local) in mesh.points.iter().enumerate() {
            let selected = self.selection.vertices.contains(index as u32);
            if !selected && !show_all {
                continue;
            }
            let Some(screen) = project(local) else {
                continue;
            };
            let half = if selected {
                VERTEX_SELECTED_SIZE_PT
            } else {
                VERTEX_SIZE_PT
            } * 0.5
                * scale;
            let color = if selected { accent } else { vertex_color };
            fill_rect_px(
                target,
                screen[0] - half,
                screen[1] - half,
                screen[0] + half,
                screen[1] + half,
                color,
                1.0,
            );
        }

        // Blender 口径把手（移动 / 旋转 / 缩放工具 + 非空选择）。
        if let Some(mode) = self.tool.gizmo_mode() {
            if let Some(frame) = self.gizmo_frame(model, camera) {
                blender_gizmo::draw_gizmo(
                    target,
                    camera,
                    &frame,
                    mode,
                    self.drag.as_ref().map(|drag| drag.xform.handle),
                    self.hover,
                );
            }
        }
    }

    /// 落笔左侧 240 pt 按钮面板（信息按当前模式 / 选择集 / 实体统计现取）。
    pub fn draw_panel(
        &mut self,
        target: &mut ImageBuffer,
        model: &Model,
        selection: &Selection3d,
        scale: f32,
    ) {
        self.panel.set_scale(scale);
        let entity_index = match self.mode {
            EditorMode::Object => selection.entity(),
            EditorMode::Edit => self.entity,
        };
        let entity = entity_index.and_then(|index| model.entities().get(index));
        let state = PanelState {
            mode: self.mode,
            element: self.element,
            tool: match self.mode {
                EditorMode::Object => EditTool::from_gizmo(selection.mode()),
                EditorMode::Edit => self.tool,
            },
            orientation: selection.orientation(),
            entity: entity.map(|entity| entity.name().to_owned()),
            vertices: entity.map_or(0, |entity| entity.mesh.vertex_count()),
            faces: entity.map_or(0, |entity| entity.mesh.face_count()),
            selected_vertices: self.selection.vertices.len(),
            selected_edges: self.selection.edges.len(),
            selected_faces: self.selection.faces.len(),
        };
        self.panel.paint(target, &state);
    }
}

/// 把历史条目拆成写回实体所需的元组。
fn entry_to_restore(entry: HistoryEntry) -> (Mesh, Point3D, f64, f64, Selection, ElementMode) {
    (
        entry.mesh,
        entry.translation,
        entry.rotation_deg,
        entry.rotation_edit_deg,
        entry.selection,
        entry.element,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interaction3d::ViewCamera;
    use crate::stage::types::{Camera, Color, Geom, Light, Preview, Vec3};
    use crate::stage::Stage;
    use geom23_contracts::base::{Extent2D, Point3D};
    use geom23_image::buffer::{ImageBuffer, ImageDesc};
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;
    use geom23_mesh::validate;
    use geom23_scene3d::orbit::Orbit;

    const WIDTH: u32 = 1280;
    const HEIGHT: u32 = 720;
    const EYE: [f64; 3] = [3.6, 2.8, 4.8];

    fn stage_model() -> Model {
        let stage = Stage::new("Scene");
        let cube = stage.mesh().generate("Cube", Geom::cube(1.2));
        stage.material("Clay", Preview::lambert(Color::new(0.72, 0.74, 0.78)), None);
        cube.material.bind("Clay");
        let key = stage.light("Key", Light::distant(0.53));
        key.edit.translate(3.5, 5.2, 6.0);
        key.edit.look_at(Vec3::ZERO);
        let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 1000.0));
        camera.edit.translate(EYE[0], EYE[1], EYE[2]);
        camera.edit.look_at(Vec3::ZERO);
        stage.build().expect("测试舞台可建")
    }

    fn view_camera() -> ViewCamera {
        let orbit = Orbit::from_eye(
            Point3D {
                x: EYE[0],
                y: EYE[1],
                z: EYE[2],
            },
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            35.0,
        );
        ViewCamera::from_orbit(&orbit, f64::from(WIDTH), f64::from(HEIGHT)).expect("测试相机可建")
    }

    fn canvas() -> ImageBuffer {
        ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: WIDTH,
                height: HEIGHT,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ))
    }

    /// 按按钮文字点面板：先落一帧面板（记录按钮矩形），再按逻辑 pt 中心命中并执行。
    fn click_button(
        editor: &mut ModelEditor,
        model: &mut Model,
        selection: &mut Selection3d,
        label: &str,
    ) -> bool {
        let mut target = canvas();
        editor.draw_panel(&mut target, model, selection, 1.0);
        let button = editor
            .panel
            .buttons()
            .iter()
            .find(|button| button.label == label)
            .unwrap_or_else(|| panic!("面板上应有「{label}」按钮"))
            .clone();
        let [x, y, w, h] = button.rect;
        let center = [f64::from(x + w * 0.5), f64::from(y + h * 0.5)];
        let action = editor.panel_action_at(center).expect("按钮中心应命中");
        assert_eq!(action, button.action);
        editor.on_panel_action(action, model, selection)
    }

    #[test]
    fn panel_buttons_switch_mode_tools_and_run_operators() {
        let mut model = stage_model();
        let mut selection = Selection3d::new();
        let mut editor = ModelEditor::new().expect("编辑器可建");
        let camera = view_camera();

        // 物体模式 → 编辑模式：面板点「编辑模式」，硬边立方体焊成 8 点 / 6 面。
        assert!(editor.hits_panel([100.0, 100.0]));
        assert!(!editor.hits_panel([300.0, 100.0]));
        assert!(click_button(
            &mut editor,
            &mut model,
            &mut selection,
            "编辑模式"
        ));
        assert!(editor.is_edit_mode());
        assert_eq!(model.entities()[0].mesh.vertex_count(), 8);
        assert_eq!(model.entities()[0].mesh.face_count(), 6);
        assert_eq!(
            selection.entity(),
            Some(0),
            "没选中实体时进入编辑模式自动选实体 #0"
        );

        // 切元素「面」→ 视口中心点选：命中朝前的一个面。
        assert!(click_button(&mut editor, &mut model, &mut selection, "面"));
        assert_eq!(editor.element(), ElementMode::Face);
        let center = [f64::from(WIDTH) * 0.5, f64::from(HEIGHT) * 0.5];
        editor.edit_pointer_down(&model, &camera, center, false);
        assert!(editor.edit_pointer_up(&model, &camera, center, false, true));
        assert_eq!(editor.selected_count(), 1, "视口中心应点到 1 个面");

        // 一键操作「挤出」：6 面 → 10 面，产物为新选中的面。
        assert!(click_button(
            &mut editor,
            &mut model,
            &mut selection,
            "挤出"
        ));
        assert_eq!(model.entities()[0].mesh.face_count(), 10);
        assert_eq!(editor.selected_count(), 5, "挤出产物：1 盖面 + 4 侧壁");
        validate::validate(&model.entities()[0].mesh).expect("挤出后网格合法");

        // 工具「移动」：压中 X 轴把手拖动 → 选中顶点沿 +X 移动，修订号前进。
        assert!(click_button(
            &mut editor,
            &mut model,
            &mut selection,
            "移动"
        ));
        assert_eq!(editor.tool(), EditTool::Move);
        let entity = &model.entities()[0];
        let origin = edit::selection_center_world(&entity.mesh, &editor.selection, entity)
            .expect("有选择就有把手原点");
        let frame = GizmoFrame::new(
            &camera,
            origin,
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        )
        .expect("有把手标架");
        let screen_origin = frame.screen_origin;
        let screen_tip = frame.axis_tip_screen(&camera, 0).expect("X 轴臂端可投影");
        let mid = [
            (screen_origin[0] + screen_tip[0]) * 0.5,
            (screen_origin[1] + screen_tip[1]) * 0.5,
        ];
        let before_points = model.entities()[0].mesh.points.clone();
        let before_revision = model.entities()[0].mesh.revision;
        editor.edit_pointer_down(&model, &camera, mid, false);
        assert!(editor.is_dragging(), "压中 X 轴把手应进入拖动");
        let moved = editor.edit_drag(&mut model, [mid[0] + 40.0, mid[1]]);
        editor.edit_pointer_up(&model, &camera, [mid[0] + 40.0, mid[1]], false, true);
        assert!(moved, "拖动应改动选中顶点");
        let mesh = &model.entities()[0].mesh;
        assert!(mesh.revision > before_revision);
        assert_ne!(mesh.points, before_points);
        validate::validate(mesh).expect("拖动后网格合法");

        // 叠加层 + 面板：编辑模式下在底图上落笔不 panic，面板区域确实被画了东西。
        let mut target = canvas();
        editor.draw_overlay(&mut target, &camera, &model, 1.0);
        editor.draw_panel(&mut target, &model, &selection, 1.0);
        let button = editor
            .panel
            .buttons()
            .iter()
            .find(|button| button.label == "挤出")
            .expect("编辑面板有挤出按钮");
        let px = button.rect[0] + button.rect[2] * 0.5;
        let py = button.rect[1] + button.rect[3] * 0.5;
        let pixel = target.pixel(px as u32, py as u32).expect("面板内有像素");
        assert!(
            pixel.iter().any(|value| *value > 0.0),
            "按钮区域应被面板落笔覆盖"
        );

        // 回到物体模式：清编辑选择，面板恢复变换三按钮。
        assert!(click_button(
            &mut editor,
            &mut model,
            &mut selection,
            "物体模式"
        ));
        assert!(!editor.is_edit_mode());
        assert_eq!(editor.selected_count(), 0);
    }

    #[test]
    fn undo_redo_restores_extruded_mesh_and_selection() {
        let mut model = stage_model();
        let mut selection = Selection3d::new();
        let mut editor = ModelEditor::new().expect("编辑器可建");
        assert!(click_button(
            &mut editor,
            &mut model,
            &mut selection,
            "编辑模式"
        ));
        assert!(click_button(&mut editor, &mut model, &mut selection, "面"));
        let center = [f64::from(WIDTH) * 0.5, f64::from(HEIGHT) * 0.5];
        editor.edit_pointer_down(&model, &view_camera(), center, false);
        assert!(editor.edit_pointer_up(&model, &view_camera(), center, false, true));
        assert!(click_button(
            &mut editor,
            &mut model,
            &mut selection,
            "挤出"
        ));
        assert_eq!(model.entities()[0].mesh.face_count(), 10);

        assert!(editor.undo(&mut model));
        assert_eq!(model.entities()[0].mesh.face_count(), 6, "撤销后回到挤面前");
        assert_eq!(editor.selected_count(), 1, "选择集一并还原");
        assert!(editor.redo(&mut model));
        assert_eq!(model.entities()[0].mesh.face_count(), 10, "重做后恢复挤出");
        validate::validate(&model.entities()[0].mesh).expect("撤销重做后网格合法");
    }

    #[test]
    fn shift_click_toggles_element_and_shift_drag_is_not_a_click() {
        let mut model = stage_model();
        let mut selection = Selection3d::new();
        let mut editor = ModelEditor::new().expect("编辑器可建");
        let camera = view_camera();
        assert!(click_button(
            &mut editor,
            &mut model,
            &mut selection,
            "编辑模式"
        ));
        assert!(click_button(&mut editor, &mut model, &mut selection, "面"));
        let center = [f64::from(WIDTH) * 0.5, f64::from(HEIGHT) * 0.5];

        // 普通点击：选中朝前的一个面。
        editor.edit_pointer_down(&model, &camera, center, false);
        assert!(editor.edit_pointer_up(&model, &camera, center, false, true));
        assert_eq!(editor.selected_count(), 1);

        // Shift + 点击已选面：反选取消。
        editor.edit_pointer_down(&model, &camera, center, true);
        assert!(!editor.is_dragging(), "Shift + 按下不碰把手");
        assert!(editor.edit_pointer_up(&model, &camera, center, true, true));
        assert_eq!(editor.selected_count(), 0, "Shift + 点击已选面：反选取消");

        // Shift + 点击空选择：加选。
        editor.edit_pointer_down(&model, &camera, center, true);
        assert!(editor.edit_pointer_up(&model, &camera, center, true, true));
        assert_eq!(editor.selected_count(), 1, "Shift + 点击空选择：加选");

        // Shift + 按住拖动超过点击阈值再抬起：算相机平移，不改选择。
        editor.edit_pointer_down(&model, &camera, center, true);
        assert!(editor.edit_pointer_up(&model, &camera, [center[0] + 20.0, center[1]], true, true));
        assert_eq!(editor.selected_count(), 1, "Shift + 拖动平移相机，不改选择");
    }
}
