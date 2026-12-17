// USD 符合性待核：未过契约 §21 三闸
//! 是什么：检查类工具：加速结构与帧图可视化、抓帧回放、draw call 与资源用量（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：capture_frame() -> Frame；replay_frame(frame) -> ()
//! 一般用法：全部是「只读诊断」入口：不改渲染结果，只把内部状态画出来或存下来。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn open_ray_tracing_debugger(scene: &Scene, pixel: (u32, u32)) -> Editor
// pub fn visualize_bvh(bvh: &Bvh) -> Image
// pub fn visualize_tlas(tlas: &Accel) -> Image
// pub fn inspect_mis_weight(pdf_a: f32, pdf_b: f32) -> Image
// pub fn open_render_graph_viewer(graph: &Graph) -> Editor
// pub fn inspect_pass_resource(graph: &Graph, id: NodeId) -> Report
// pub fn profile_pass(graph: &Graph, id: NodeId) -> Report
// pub fn reorder_render_pass(graph: &mut Graph, id: NodeId, to: usize)
// pub fn validate_render_graph(graph: &Graph) -> Vec<Issue>
// pub fn export_render_graph(graph: &Graph, path: &str) -> Result<()>
// pub fn import_render_graph(path: &str) -> Result<Graph>
// pub fn capture_frame() -> Frame
// pub fn replay_frame(frame: &Frame)
// pub fn inspect_draw_call(list: &DrawList, i: usize) -> Report
// pub fn inspect_pipeline_state() -> Report
// pub fn inspect_resource_usage() -> Report
// pub fn export_profile_trace(path: &str) -> Result<()>
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` B2 对应小节（本文件的注释签名逐条对应，改清单时同步改这里）
