// USD 符合性待核：未过契约 §21 三闸
//! 是什么：帧图编译：依赖分析、pass 排序、空 pass 剔除与依赖可视化（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：compile_render_graph(graph) -> CompiledGraph
//! 一般用法：现在是线性 pass 表、顺序执行；本模块是「编译」这一步的入口：分析读写依赖、拓扑排序、剔除无效 pass。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn compile_render_graph(graph: &Graph) -> CompiledGraph
// pub fn cull_render_graph_passes(graph: &mut Graph)
// pub fn optimize_render_graph(graph: &mut Graph)
// pub fn visualize_pass_dependency(graph: &Graph) -> Image
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A7 `CompileRenderGraph` / `CullRenderGraphPasses` / `OptimizeRenderGraph` / `VisualizePassDependency`
