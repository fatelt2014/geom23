// USD 符合性待核：未过契约 §21 三闸
//! 是什么：体积材质：参与介质（吸收、散射、密度场）（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：create_volume_material(desc) -> VolumeMaterial；eval_volume_material(mat, p) -> [f32;3]
//! 一般用法：给体积积分器用；光栅侧没有体积通路，调用前先看渲染器能力表。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn create_volume_material(desc: VolumeDesc) -> VolumeMaterial
// pub fn eval_volume_material(mat: &VolumeMaterial, p: Vec3) -> [f32; 3]
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A3 `CreateVolumeMaterial`；A4 `EvalVolumeMaterial`
