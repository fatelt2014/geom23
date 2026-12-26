// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：调试与验证：调试标记、抓帧、资源泄漏检查、管线状态断言（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：check_resource_leak() -> Vec<Leak>；assert_pipeline_state(expected: &PipelineState) -> ()
//! 一般用法：只在调试构建或带环境变量时启用；定位「谁没释放」「管线状态和采样器对不上」这类问题。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn debug_marker_begin(cb: &mut CommandBuffer, label: &str)
// pub fn debug_marker_end(cb: &mut CommandBuffer)
// pub fn capture_renderdoc_frame(path: &str) -> Result<()>
// pub fn check_resource_leak() -> Vec<Leak>
// pub fn assert_pipeline_state(expected: &PipelineState) -> ()
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A10 `DebugMarkerBegin` / `DebugMarkerEnd` / `CaptureRenderDocFrame` / `CheckResourceLeak` / `AssertPipelineState`
