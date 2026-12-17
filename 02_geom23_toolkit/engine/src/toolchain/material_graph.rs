// USD 符合性待核：未过契约 §21 三闸
//! 是什么：材质与着色器作者工具：节点图、NPR 工具（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：open_material_editor() -> Editor；compile_material_graph(graph) -> Material
//! 一般用法：节点图是编辑器级能力，编译产物仍是普通 Material；NPR 工具只是把 npr 着色族的参数摆出来。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn open_material_editor() -> Editor
// pub fn create_material_graph() -> Graph
// pub fn add_material_node(graph: &mut Graph, kind: &str) -> NodeId
// pub fn connect_material_node(graph: &mut Graph, from: NodeId, to: NodeId)
// pub fn compile_material_graph(graph: &Graph) -> Material
// pub fn preview_material(material: &Material, size: u32) -> Image
// pub fn open_shader_graph() -> Editor
// pub fn add_shader_node(graph: &mut Graph, kind: &str) -> NodeId
// pub fn connect_shader_node(graph: &mut Graph, from: NodeId, to: NodeId)
// pub fn compile_shader_graph(graph: &Graph) -> Shader
// pub fn generate_shader_variant(shader: &Shader, macros: &[(&str, &str)]) -> Shader
// pub fn cross_compile_shader(shader: &Shader, backend: Backend) -> Shader
// pub fn validate_shader(shader: &Shader) -> Vec<Issue>
// pub fn hot_reload_shader(shader: &mut Shader) -> Result<()>
// pub fn debug_shader(shader: &Shader, channel: u32) -> Image
// pub fn export_shader_package(shader: &Shader, path: &str) -> Result<()>
// pub fn open_npr_tool() -> Editor
// pub fn edit_toon_ramp(ramp: &mut Ramp, steps: u32)
// pub fn edit_outline_param(enabled: bool, width: f32, color: [f32; 3])
// pub fn edit_rim_light_param(intensity: f32, power: f32, color: [f32; 3])
// pub fn preview_toon_shading(material: &Material, size: u32) -> Image
// pub fn preview_outline(material: &Material, size: u32) -> Image
// pub fn bake_npr_ramp_texture(ramp: &Ramp, width: u32) -> Texture
// pub fn export_npr_preset(preset: &NprPreset, path: &str) -> Result<()>
// pub fn validate_npr_material(material: &Material) -> Vec<Issue>
// pub fn open_material_preview(material: &Material) -> Editor
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` B2 对应小节（本文件的注释签名逐条对应，改清单时同步改这里）
