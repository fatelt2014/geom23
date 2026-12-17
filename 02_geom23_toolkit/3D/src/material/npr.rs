// USD 符合性待核：未过契约 §21 三闸
//! 是什么：NPR 着色族：色阶化、Ramp、描边、边缘光、自定义模型（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：eval_npr_toon_step(ndl, steps) -> f32；eval_npr_rim_light(n, v, power) -> f32
//! 一般用法：NPR 与 PBR 共用同一套几何与灯光，只在 BRDF 求值处换分支；注意 `render::outline` 是选中描边，不是 NPR 描边。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn eval_npr_toon_step(ndl: f32, steps: u32) -> f32
// pub fn eval_npr_ramp(ndl: f32, ramp: &Texture) -> [f32; 3]
// pub fn eval_npr_outline(mesh: &Mesh, mvp: Mat4, width: f32)
// pub fn eval_npr_rim_light(n: Vec3, v: Vec3, power: f32) -> f32
// pub fn eval_npr_custom(model: ModelId, ctx: &ShadeCtx) -> [f32; 3]
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A4 `EvalNPRToonStep` / `EvalNPRRamp` / `EvalNPROutline` / `EvalNPRRimLight` / `EvalNPRCustom`
