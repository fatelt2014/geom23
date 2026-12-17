// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**渲染器货架**——三台渲染器（内置视口 / 光栅化 / 光线追踪）与它们对外
//!   开放的那一套接口。**本 crate 不含案例**：没有球阵、没有窗口壳、没有模型与贴图生成器，
//!   案例住在 `tools/render_case`（球阵）与 `03_geom23_demo/*`（各案例）。
//!
//! 参数和返回：
//! - `viewport::BuiltinViewport`：内置视口渲染器（三模式 `lit` / `tex` / `wire`，三档执行链）；
//! - `raster::Raster`：光栅化渲染器（阴影贴图 / 光照贴图两个大类）；
//! - `raytrace_v2::plugin::RaytraceV2`：光线追踪渲染器（完整路径追踪，CPU / Vulkan 两档）；
//!   **光追只有这一台**：历史上并存的「光线追踪-V1（解析球 + 直接光）」已于 2026-12-17 整份删除。
//! - `plugins()`：登记表（案例交给 `Pass::new`，自己不 new 具体类型）；
//! - `pick::Choice`：案例可选哪三台（内置视口 / 光栅化 / 光线追踪）；
//! - `shortcut::{Switch, Keymap, Shortcut}`：数字键 `1`–`6` 的**快捷键与切换**（`1/2/3` 执行链、
//!   `4/5/6` 渲染器），读数卡的「当前渲染器」与提示行也从 [`shortcut::Switch`] 要（键位可配置）；
//! - `panel::{Host, sections, apply}`：性能面板的数据接口（**面板由 `demo_ui` 画，本 crate 不画像素**）。
//!
//! 一般用法：
//! ```ignore
//! let mut pass = Pass::new(geom23_pipeline::plugins());
//! spec.sections.extend(geom23_pipeline::panel::sections(&self.gfx));
//! geom23_pipeline::panel::apply(&mut self.gfx, &acts);
//! ```
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`、`00_doc/00_必读/03_geom23 USD 规范.md`、
//!   `00_doc/00_必读/03_geom23 USD 规范.md`。
//!
//! # 九类接口（案例与本 crate 的分界线）
//!
//! 案例要连一台渲染器，只有这九条缝；缝的**形状**由本 crate（或它依赖的 SDK）给，案例只填值。
//!
//! | 接口 | 形状在哪 | 谁填 |
//! | --- | --- | --- |
//! | 接入模型 | `viewport::Item { mesh, model, base, surface }`、`pass::Input::bodies` | 案例 |
//! | 几何管线 | `geom23_render::mesh::{MeshData, MeshView}`（提交链见 `demo_geometry_pipeline`） | 案例 |
//! | 材质参数 | `geom23_render::pipeline::SurfaceParams { metallic, roughness }`（随实例进渲染层） | 场景对象 |
//! | 纹理贴图 | 属于**模型里的材质**：`pass::Input::textures`（场景的贴图表）+ `Occluder::tex`（材质下标）、`viewport::Item::texture`；形状是 `material::texture::{TextureSet, Image}` | 案例 |
//! | 灯光系统 | `geom23_render::light::{Light, Distant}`（已折算的整表），折算点 `demo_light::Lighting::fold` | 灯光插件 |
//! | 摄像机 | `geom23_render::Camera`（`viewport::Plan::cam` / `pass::Input::camera`） | 案例视图 |
//! | 抗锯齿 | **不在本 crate**：SSAA / FXAA 由 SDK 后处理链在成图之后做 | 案例的 AA 装配 |
//! | 降噪 | `geom23_3d::render::raytrace::denoise::{Denoiser, NoDenoise}`，`RaytraceV2::set_denoiser` | 案例装配 |
//! | 性能面板 | `panel::{Host, sections, apply}`，版式与控件归 `demo_ui`（`perf`） | 案例 |
//!
//! # 参数集：一台渲染器，一份表
//!
//! 每台渲染器只交**自己**的参数：`raster` / `raytrace_v2` 各有一份 `ROWS`
//! + `GROUPS`，由 `params()` / `groups()` / `set_param()` 交出；内置视口那台没有滑条，
//! 它的可调项是**维度**（`Mode` / `Kind`），由 `set_mode` / `set_kind` 落地。
//! 案例不另写一份滑条表——那份表就是搬到案例里的渲染器知识。
//!
//! 为什么渲染器不在 SDK、也不在各案例里：
//! - **不在 SDK**：渲染器是「怎么画面」的策略，SDK 只给光栅原语与视口契约。
//! - **不在案例里**：两个案例各抄一份，就会出现「demo_min 的光追和 早期案例 的光追不是同一个东西」。
//!
//! 目录分区：`viewport` / `raster` / `raytrace_v2` 三台实现，每台目录同一套四件——
//! `mod.rs`（门面）、`plugin.rs`（渲染器代码）、`params.rs`（暴露参数）、`bind.rs`（接入其他 demo），
//! 外加各自的算法文件（`map` / `lightmap` / `accum` / `vk`）。
//! `panel`（面板数据接口）、`pick`（可选清单）与其平级；**本 crate 不带任何资产文件**，贴图住在案例里（`tools/render_case/assets/textures/`）。

pub mod panel;
pub mod pick;
pub mod raster;
pub mod raytrace_v2;
pub mod shortcut;
pub mod viewport;

pub use raster::Raster;
pub use viewport::{BuiltinViewport, CpuReason, Kind, Mode};

/// 渲染器登记表：**本 crate 里唯一一处**点名具体实现，顺序 = 面板按钮顺序。
///
/// 案例拿到它就交给 `Pass::new`，自己不 new 任何具体类型——换实现只改这一行。
///
/// 两台在册：`Raster`（三档全通）与 `RaytraceV2`（CPU / Vulkan 两档）。
/// 光追这一台**只有 CPU / Vulkan**：GLES 没有 ES3.0 内核算不出来，所以它声明两档而不是三档
/// （「声明即兑现」——宁少一档，不谎报一档）。GLES 档的缺口记在
/// `00_doc/00_必读/09_问题清单.md`，补内核时改 `raytrace_v2::plugin::RaytraceV2::kinds`。
pub fn plugins() -> Vec<Box<dyn geom23_engine::renderer::pass::Renderer>> {
    vec![raster::bind::plugin(), raytrace_v2::bind::plugin()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_engine::renderer::pass::Kind as Backend;

    /// 登记表本身的自洽：id 前缀、id 唯一、至少声明 CPU 一档、大类表非空且当前大类在表里。
    ///
    /// 为什么不再要求「三档全通」：光追这台只有 CPU / Vulkan（GLES 无内核），
    /// 只要它**如实**少报一档就是合规的；谎报三档才是违规。
    #[test]
    fn registry_is_self_consistent() {
        let plugins = plugins();
        let mut ids: Vec<&'static str> = plugins.iter().map(|p| p.id()).collect();
        for p in &plugins {
            assert!(p.id().starts_with("geom23_render_"), "{} 少了前缀", p.id());
            let kinds = p.kinds();
            assert!(kinds.contains(&Backend::Cpu), "{} 没声明 CPU 档", p.id());
            for k in &kinds {
                assert!(Backend::ALL.contains(k), "{} 声明了不存在的档位", p.id());
            }
            let classes = p.classes();
            assert!(!classes.is_empty(), "{} 没有大类", p.id());
            assert!(
                classes.iter().any(|c| c.key == p.class()),
                "{} 的当前大类不在表里",
                p.id()
            );
        }
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total, "渲染器 id 重复");
    }

    /// 每台渲染器各有**自己**的一份参数表：不许两台共用一张、也不许某台一张不交。
    ///
    /// 判据是「键集合互不逐字相同」——同一台渲染器的两个大类共享一张表是允许的
    /// （`raster` 的 map / lightmap 两族共享一套键名），跨渲染器抄一份就是案例/货架边界破了。
    #[test]
    fn each_renderer_owns_one_param_set() {
        use geom23_engine::renderer::pass::Renderer;

        fn keys(r: &dyn Renderer) -> Vec<String> {
            r.params().iter().map(|p| p.key.to_owned()).collect()
        }
        fn assert_groups_fit(name: &str, r: &dyn Renderer) {
            let n = r.params().len();
            let g: usize = r.groups().iter().map(|x| x.1).sum();
            assert!(
                r.groups().is_empty() || g == n,
                "{name} 的分组行数 {g} 与参数条数 {n} 对不上（面板会整表平铺）"
            );
        }

        let raster = Raster::new();
        let rt = raytrace_v2::plugin::RaytraceV2::new();

        for (name, r) in [
            ("raster", &raster as &dyn Renderer),
            ("raytrace", &rt as &dyn Renderer),
        ] {
            assert!(!r.params().is_empty(), "{name} 一行参数都没交");
            assert_groups_fit(name, r);
        }

        let (kr, kt) = (keys(&raster), keys(&rt));
        assert_ne!(kr, kt, "光栅化与光追不许共用一张参数表");
    }

    /// 内置视口渲染器的三条模式是自己声明的，且「转一圈回到起点」。
    #[test]
    fn viewport_modes_are_declared_locally() {
        let ids: Vec<&str> = Mode::ALL.iter().map(|m| m.id()).collect();
        assert_eq!(ids, vec!["lit", "tex", "wire"]);
        let mut m = Mode::Lit;
        for _ in 0..3 {
            m = m.next();
        }
        assert_eq!(m, Mode::Lit, "三态轮转必须回到起点");
    }
}
