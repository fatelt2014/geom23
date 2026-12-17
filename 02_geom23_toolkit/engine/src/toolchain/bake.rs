// USD 符合性待核：未过契约 §21 三闸
//! 是什么：烘焙与材质转换：IBL 烘焙、Lightmap 烘焙、材质工作流转换与资产导入导出（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：bake_brdf_lut(size) -> Texture；bake_lightmap(scene, size) -> Lightmap
//! 一般用法：烘焙是「离线把结果存成贴图」，运行期只查表；`render::ibl` 是运行期查表的那一半。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn open_lighting_tool(scene: &mut Scene) -> Editor
// pub fn bake_material_to_texture(mat: &Material, size: u32) -> Texture
// pub fn convert_material_workflow(mat: &Material, to: Workflow) -> Material
// pub fn validate_material(mat: &Material) -> Vec<Issue>
// pub fn export_material(mat: &Material, path: &str) -> Result<()>
// pub fn import_material(path: &str) -> Result<Material>
// pub fn bake_irradiance_map(env: &Texture, size: u32) -> Texture
// pub fn bake_prefiltered_env_map(env: &Texture, mips: u32) -> Texture
// pub fn bake_brdf_lut(size: u32) -> Texture
// pub fn bake_lightmap(scene: &Scene, size: u32) -> Lightmap
// pub fn bake_reflection_probe(scene: &Scene, pos: Vec3) -> Texture
// pub fn bake_sh(env: &Texture) -> [f32; 9]
// pub fn validate_lightmap_uv(mesh: &Mesh) -> Vec<Issue>
// pub fn export_lighting_data(scene: &Scene, path: &str) -> Result<()>
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` B2 对应小节（本文件的注释签名逐条对应，改清单时同步改这里）
