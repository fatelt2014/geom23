// USD 符合性待核：未过契约 §21 三闸
//! 是什么：格式转换、LOD 与资产验证，以及脚本绑定（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：convert_texture_format(tex, fmt) -> Texture；validate_scene(scene) -> Vec<Issue>
//! 一般用法：转换只改封装不改内容；验证统一返回 Issue 列表，由界面汇总成告警，不 panic。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn import_mesh(path: &str) -> Result<Mesh>
// pub fn import_texture(path: &str) -> Result<Texture>
// pub fn convert_texture_format(tex: &Texture, fmt: Format) -> Texture
// pub fn convert_mesh_format(mesh: &Mesh, fmt: Format) -> Mesh
// pub fn generate_lod(mesh: &Mesh, levels: u32) -> Vec<Mesh>
// pub fn generate_mip_chain(tex: &Texture) -> Texture
// pub fn validate_texture(tex: &Texture) -> Vec<Issue>
// pub fn validate_mesh(mesh: &Mesh) -> Vec<Issue>
// pub fn validate_scene(scene: &Scene) -> Vec<Issue>
// pub fn export_scene(scene: &Scene, path: &str) -> Result<()>
// pub fn export_render_bundle(scene: &Scene, path: &str) -> Result<()>
// pub fn bind_sdk_to_python() -> Result<()>
// pub fn bind_toolkit_to_python() -> Result<()>
// pub fn register_script_command(name: &str, arity: u32) -> Result<()>
// pub fn execute_script(path: &str) -> Result<Script>
// pub fn expose_render_api() -> Result<()>
// pub fn expose_material_api() -> Result<()>
// pub fn expose_lighting_api() -> Result<()>
// pub fn expose_profiler_api() -> Result<()>
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` B2 对应小节（本文件的注释签名逐条对应，改清单时同步改这里）
