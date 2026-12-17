// USD 符合性待核：未过契约 §21 三闸
//! 是什么：材质实例与工作流配套：实例化、贴图槽、金属度↔高光/光泽转换、自定义着色模型注册（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：create_material_instance(base, overrides) -> MaterialInstance；set_material_texture(mat, slot, tex)
//! 一般用法：实例只覆盖参数、不复制纹理；材质永远属于场景，渲染器不得自持。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn create_material_instance(base: &Material, overrides: &[ParamOverride]) -> MaterialInstance
// pub fn set_material_texture(mat: &mut Material, slot: MapSlot, tex: &Texture)
// pub fn convert_metal_rough_to_spec_gloss(mat: &Material, dir: ConvertDir) -> Material
// pub fn register_shading_model(id: &str, shader: &Shader) -> ModelId
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A3 `CreateMaterialInstance` / `SetMaterialTexture` / `ConvertMetalRoughToSpecGloss` / `RegisterShadingModel`
