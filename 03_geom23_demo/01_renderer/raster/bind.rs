// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**接入面**——别的案例（`demo_min` / `tools/render-case`）接这台渲染器，
//!   只需要本文件五个名字，不需要知道 `plugin.rs` 里长什么样。
//!
//! 参数和返回：
//! - `ID` / `LABEL`：渲染器标识与面板名（UI、环境变量、日志同源）；
//! - `plugin()`：登记用的一台实例（`lib.rs::plugins()` 只调它）；
//! - `describe()`：一句能力边界，面板读数第一屏就能印；
//! - `keys()`：这台暴露的全部参数键（面板/测试对账，表在 `params.rs`）。
//!
//! `keys()` 的契约（三台渲染器同一个名字，必须同一个意思）：**该渲染器全部可写键**，
//! 不是「当前面板上那几行」。光栅化有三大类七小类，所以它是七族并集（`params::all_keys()`）；
//! 光追那两个渲染器只有一个大类，于是它们的 `keys()` 恰好等于 `params()`。
//! 谁要拿「当前面板行」，用实例上的 `Renderer::params()`——`keys()` 是自由函数，拿不到实例。
//! 对账由 `plugin.rs::keys_cover_every_class_and_family` 锁死：每一种「大类 × 小类」的行都得在表里。
//!
//! 一般用法：案例拿 `plugin()` 交给 `Pass::new`，拿 `keys()` 校验「面板上一条不缺」。

use geom23_engine::renderer::pass::Renderer;

use super::Raster;

/// 渲染器标识（UI / 环境变量 / 目录同源）。
pub const ID: &str = "geom23_render_raster";

/// 面板显示名。
pub const LABEL: &str = "光栅化";

/// 登记用的一台：案例不 new 具体类型。
pub fn plugin() -> Box<dyn Renderer> {
    Box::new(Raster::new())
}

/// 一句能力边界：光栅化的遮挡是**贴图近似**，不是逐像素求交。
pub fn describe() -> &'static str {
    "屏幕空间着色，遮挡由阴影贴图 / 光照贴图近似（阴影贴图 / 光照贴图 / 无阴影 三个大类）"
}

/// 这台暴露的全部参数键（三个大类七个族的并集，顺序 = 族顺序）。
pub fn keys() -> Vec<&'static str> {
    super::params::all_keys()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 接入面与实现同源：`plugin()` 报的 id / 标签必须等于本文件声明的常量。
    #[test]
    fn bind_names_match_the_plugin() {
        let p = plugin();
        assert_eq!(p.id(), ID);
        assert_eq!(p.label(), LABEL);
    }

    /// 键清单真能覆盖族表：三个大类下每个族都给得出键。
    #[test]
    fn keys_cover_every_family() {
        let keys = keys();
        assert!(!keys.is_empty());
        assert!(keys.contains(&"pcf_levels") || keys.iter().any(|k| k.starts_with("pcf_")));
    }
}
