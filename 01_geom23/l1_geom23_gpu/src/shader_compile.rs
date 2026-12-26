// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：着色器编译与反射：把源码串编成后端可用的着色器对象，并给出参数位置（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：compile_shader(src, stage) -> Result<Shader>；reflect_shader(shader) -> Reflect
//! 一般用法：现在着色器是预置源串，本模块是「将来要能现场编译」的入口；参数位置一律从 reflect 拿，不写死。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn compile_shader(src: &str, stage: ShaderStage) -> Result<Shader>
// pub fn compile_ray_tracing_shader(src: &str) -> Result<Shader>
// pub fn bind_material_to_shader(mat: &Material, shader: &mut Shader) -> Result<()>
// pub fn reload_shader(shader: &mut Shader) -> Result<()>
// pub fn get_shader_param_location(shader: &Shader, name: &str) -> Option<u32>
// pub fn set_shader_param(shader: &mut Shader, name: &str, value: &[u8]) -> Result<()>
// pub fn reflect_shader(shader: &Shader) -> Reflect
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A8 `CompileShader` / `CompileRayTracingShader` / `BindMaterialToShader` / `ReloadShader` / `GetShaderParamLocation` / `SetShaderParam` / `ReflectShader`
