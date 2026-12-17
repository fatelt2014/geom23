// USD 符合性待核：未过契约 §21 三闸
//! 是什么：高斯 splat 材质：每个 splat 的颜色、不透明度与尺度（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：create_splat_material(desc) -> SplatMaterial；eval_splat_material(mat, dir) -> [f32;3]
//! 一般用法：给 splat 积分器用；与网格材质互不继承，避免两套语义纠缠。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn create_splat_material(desc: SplatDesc) -> SplatMaterial
// pub fn eval_splat_material(mat: &SplatMaterial, dir: Vec3) -> [f32; 3]
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A3 `CreateSplatMaterial`；A4 `EvalSplatMaterial`
