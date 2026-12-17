// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**接入面**——别的案例接光线追踪渲染器只需要本文件五个名字，不需要知道 `plugin.rs` 里长什么样。
//!
//! 参数和返回：
//! - `ID` / `LABEL`：渲染器标识与面板名（UI、环境变量、日志同源）；
//! - `plugin()`：一台实例，**进** `lib.rs::plugins()`（光追在册的那一台就是它）；
//! - `describe()`：一句能力边界，面板读数第一屏就能印；
//! - `keys()`：这台暴露的全部参数键（表在 `params.rs`）。
//!
//! 一般用法：案例 `let mut rt = raytrace_v2::bind::plugin()?` 不给就用
//!   `RaytraceV2::new()` 拿到具体类型（要调 `set_target_rounds` / `set_denoiser`）。
//!
//! 命名：本模块的 `v2` 是**内核代号**（第二代路径追踪内核），不是「有 V1 与之并存」的意思——
//! V1 已于 2026-12-17 整份删除，产品名只有一个：光线追踪渲染器。

use geom23_engine::renderer::pass::Renderer;

use super::RaytraceV2;

/// 渲染器标识（UI / 环境变量 / 目录同源）。
pub const ID: &str = "geom23_render_raytrace_v2";

/// 面板显示名（产品口径：光追只有这一台，不再带版本后缀）。
pub const LABEL: &str = "光线追踪渲染器";

/// 一台实例（具体类型，案例要设目标轮数 / 换降噪器就用它）。
pub fn new() -> RaytraceV2 {
    RaytraceV2::new()
}

/// 登记形态：想把它交给 `Pass` 的案例用这个（注意后端只有 `cpu` / `vulkan` 两档）。
pub fn plugin() -> Box<dyn Renderer> {
    Box::new(RaytraceV2::new())
}

/// 一句能力边界：完整路径追踪，但只有两条链，且 GPU 档每帧一轮换种子平均。
pub fn describe() -> &'static str {
    "完整路径追踪（NEE + MIS + 多弹射 + RR + 贴图 PBR）：CPU 分批累积 / Vulkan 整幅，GLES 暂无内核"
}

/// 这台暴露的全部参数键（`params::ROWS` 的键，顺序 = 面板顺序）。
pub fn keys() -> Vec<&'static str> {
    super::params::ROWS.iter().map(|r| r.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 接入面与实现同源：id / 标签 / 后端声明都从实现真读一遍。
    #[test]
    fn bind_names_match_the_plugin() {
        let p = plugin();
        assert_eq!(p.id(), ID);
        assert_eq!(p.label(), LABEL);
    }

    /// 键清单 = 参数表：一条不多、一条不少。
    #[test]
    fn keys_are_the_param_table() {
        let p = plugin();
        let from_plugin: Vec<&str> = p.params().iter().map(|x| x.key).collect();
        assert_eq!(keys(), from_plugin);
    }
}
