// USD 符合性待核：未过契约 §21 三闸
//! 是什么：其余积分器工厂：路径追踪、混合、体积、splat 四类（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：create_path_tracing_integrator(id) -> Renderer
//! 一般用法：渲染器即插件：每个工厂返回一个实现 `frame()` 的对象；现在只有光栅与光追两个真积分器。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn create_path_tracing_integrator(id: &str) -> Box<dyn Renderer>
// pub fn create_hybrid_integrator(id: &str) -> Box<dyn Renderer>
// pub fn create_volume_integrator(id: &str) -> Box<dyn Renderer>
// pub fn create_gaussian_splat_integrator(id: &str) -> Box<dyn Renderer>
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A5 `CreatePathTracingIntegrator` / `CreateHybridIntegrator` / `CreateVolumeIntegrator` / `CreateGaussianSplatIntegrator`
