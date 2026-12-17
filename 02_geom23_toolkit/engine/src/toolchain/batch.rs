// USD 符合性待核：未过契约 §21 三闸
//! 是什么：批处理与脚本：批渲染、转台、Lightmap 预览、渲染 CLI（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：batch_render(jobs) -> Report；run_cli(args) -> i32
//! 一般用法：离线出图走这条路，不经过窗口；`geom23-mcp.exe` 是 AI 入口，不是渲染 CLI。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn batch_render(jobs: &[Job]) -> Report
// pub fn render_turntable(scene: &Scene, frames: u32) -> Report
// pub fn render_lightmap_preview(scene: &Scene) -> Image
// pub fn run_cli(args: &[String]) -> i32
// pub fn parse_cli_args(args: &[String]) -> Cli
// pub fn execute_render_script(path: &str) -> Report
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` B2 `BatchRender` / `RenderTurntable` / `RenderLightmapPreview` / `RunCLI` / `ParseCLIArgs` / `ExecuteRenderScript`
