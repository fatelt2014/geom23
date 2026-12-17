// USD 符合性待核：未过契约 §21 三闸
//! 是什么：体积与高斯 splat 整链：步进积分、高斯排序/投影/泼溅（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：integrate_volume(ray, depth) -> [f32;3]；splat_gaussians(target, projected)
//! 一般用法：体积走 raymarch，splat 走「投影→按深度排序→按不透明度混合」；两者都是独立积分器，不塞进现有路径追踪里。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn integrate_volume(ray: Ray, depth: u32) -> [f32; 3]
// pub fn raymarch_volume(ray: Ray, step: f32) -> [f32; 3]
// pub fn integrate_splat(ray: Ray, gaussians: &[Gaussian]) -> [f32; 3]
// pub fn sort_gaussians(gaussians: &mut [Gaussian], view: Mat4)
// pub fn project_gaussians(gaussians: &[Gaussian], view_proj: Mat4) -> Vec<Projected>
// pub fn splat_gaussians(target: &mut Target, projected: &[Projected])
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A5 `IntegrateVolume` / `RaymarchVolume` / `IntegrateSplat` / `SortGaussians` / `ProjectGaussians` / `SplatGaussians`
