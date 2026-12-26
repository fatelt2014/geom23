//! `geom23_render`：渲染后端层（能力层 `l1_`，设计见 `l1_geom23_render/渲染器内核.md`）。
//!
//! # 定位
//!
//! 只回答「这一帧交给哪个后端、按什么顺序画、资源怎么上传与回收、怎么上屏」：
//! 后端协商、RenderGraph、资源管理、2D/3D 管线、光追派发、材质编译、上屏。
//! **不负责**：像素怎么算（`geom23_image` / `geom23_soft`）、场景与图层树
//! （`l2_geom23_scene2d` / `l2_geom23_scene3d`）、帧调度决策（`l3_geom23_kernel`）、
//! 数学（`geom23_math`）、平台窗口与 Surface（`geom23_platform`）。
//!
//! # 依赖口径
//!
//! 只依赖 `geom23_contracts` 与共享数学内核 `geom23_math`，**零第三方**：Vulkan / Metal / GLES /
//! Hydra / rayon 的类型一律不出现在签名里，后端能力只用 `SurfaceCaps` 快照表达
//! （`00_doc/需求与目标/02_安全性保障.md`、`00_doc/00_契约.md` §10-10）；矩形交并与 sRGB 曲线
//! 都调 `geom23_math`，本层不自留公式。
//!
//! 错误口径：`Result` 这一名词只在 `geom23_contracts::error` 定义一次，本库对外用
//! [`error::RenderResult`]；crate 内为省字有一条 `pub(crate) use RenderResult as Result`，
//! 不出 crate（看板 `## geom23_contracts` 的 Result 口径裁定）。
//!
//! # 目录（对应 `渲染器内核.md` 的模块格）
//!
//! `渲染器内核.md` 已按实际代码补齐（§1 定位、§2 模块格十三格、§3 口径、§4 验证），
//! 本文档只留对外入口的摘要，两者冲突时以 `渲染器内核.md` 为准。
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_backend` | 后端协商、载荷 tag 登记 | [`selector`] [`payload`] |
//! | `02_graph` | pass 描述、图编译、按序执行与耗时 | [`pass`] [`graph`] [`graph_exec`] |
//! | `03_resource` | 纹理/缓冲上传（带长度校验）与驱逐、上传布局算式 | [`resource_store`] [`upload_layout`] |
//! | `04_pipeline_2d` | 2D 批次排序、裁剪求交、出 `DrawCall` | [`pipeline_2d`] |
//! | `05_pipeline_3d` | 3D 视图分组、组包围盒、光追组筛选 | [`pipeline_3d`] |
//! | `06_shader` | 材质编译（`MaterialCompiler`）与 14 输入解析 | [`material`] |
//! | `07_raytrace` | 光追瓦片派发、按 in-flight 分波、逐瓦片执行与计时 | [`raytrace`] |
//! | `08_present` | 上屏（`Presenter`）、sRGB 编码、像素源注入 | [`presenter`] |
//! | `09_frame` | 帧阶段登记清单与提交/上屏入口（`StageKind` 口径） | [`frame`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_math` 一致；workspace 的 `rustfmt.toml` 已关掉
//! `reorder_modules`，序号不会被格式化打乱）。
//!
//! # 实现状态（2026-12-25，第二轮「完成所有模块」后）
//!
//! | 模块 | 状态 | 说明 |
//! | --- | --- | --- |
//! | [`selector`] | ✅ | 四档降级、渲染器不隐式更换，5 单测 |
//! | [`payload`] | ✅ | tag 幂等登记 |
//! | [`pass`] [`graph`] [`graph_exec`] | ✅ | 稳定拓扑序、环/重名/缺依赖报错、逐 pass 耗时 |
//! | [`resource_store`] [`upload_layout`] | ✅ | 句柄分配、驻留/驱逐、长度校验（`upload_texture_checked` + `rejected_uploads` 计数） |
//! | [`pipeline_2d`] | ✅ | 批次排序、**组裁剪（自身 `clip` ∩ 祖先组链）**、**图层栈（契约 `LayerPaint` 逐层折像素空间累积裁剪）**、`clip ∩ viewport` 求交、每批出 `DrawCall{scissor,z_order,blend,texture}` |
//! | [`pipeline_3d`] | ✅ | 视图分组、组包围盒（增量并）、光追组筛选、整帧包围盒 |
//! | [`material`] | ✅ | `UsdPreviewSurface` 14 输入全解析（类型/值域/默认值）、纹理输入记名回退 |
//! | [`raytrace`] | ✅ | 蛇形瓦片派发 + 波次 + `TileExecutor` 逐瓦片执行与耗时（采样参数真值在 `geom23_soft`） |
//! | [`presenter`] | ✅ | 代次/尺寸/次优状态机 + 真 sRGB 编码（`PixelSource` 取帧、8/16 位量化） |
//! | [`frame`] | ✅ | 帧阶段登记清单（`StageKind::Render` 提交 / `StageKind::Present` 上屏）+ 两个入口；提交/上屏前用契约 `SurfaceTicket` 校验代次与尺寸、`fence Pending` 整帧丢，调度器仍归内核 |
//! | 后端实现方（Vulkan / Metal / GLES 的 `RenderBackend`） | ⛔ | 归各自后端 crate，本期不摆空槽 |
//!
//! 未接通的入口一律返回 [`error::RenderError::Unsupported`] 并写清口径，**禁止静默降级**。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

/// crate 内简写：对外一律写 [`error::RenderResult`]，`Result` 这一名词的真值在
/// `geom23_contracts::error`，本条只在本 crate 内可见（看板 `## geom23_contracts` 裁定）。
pub(crate) use error::RenderResult as Result;

#[path = "01_backend/01_selector.rs"]
pub mod selector;
#[path = "01_backend/02_payload.rs"]
pub mod payload;

#[path = "02_graph/01_pass.rs"]
pub mod pass;
#[path = "02_graph/02_graph.rs"]
pub mod graph;
#[path = "02_graph/03_exec.rs"]
pub mod graph_exec;

#[path = "03_resource/01_store.rs"]
pub mod resource_store;
#[path = "03_resource/02_layout.rs"]
pub mod upload_layout;

#[path = "04_pipeline_2d/01_pipeline.rs"]
pub mod pipeline_2d;
#[path = "05_pipeline_3d/01_pipeline.rs"]
pub mod pipeline_3d;

#[path = "06_shader/01_material.rs"]
pub mod material;

#[path = "07_raytrace/01_core.rs"]
pub mod raytrace;

#[path = "08_present/01_presenter.rs"]
pub mod presenter;

#[path = "09_frame/01_stage.rs"]
pub mod frame;

#[cfg(test)]
mod contract_wiring {
    //! 契约接线证据：本库对外必须能当契约的实现方用，签名不许各写一套
    //! （`00_doc/00_契约.md` §8 的「契约 → 实现」表）。

    use geom23_contracts::gpu_resource::GpuResources;
    use geom23_contracts::material::MaterialCompiler;
    use geom23_contracts::present::Presenter;
    use geom23_contracts::render::{BackendSelector, PayloadRegistry};

    #[test]
    fn every_owned_trait_has_an_implementation() {
        fn assert_selector<T: BackendSelector>(_value: &T) {}
        fn assert_registry<T: PayloadRegistry>(_value: &T) {}
        fn assert_gpu<T: GpuResources>(_value: &T) {}
        fn assert_compiler<T: MaterialCompiler>(_value: &T) {}
        fn assert_presenter<T: Presenter>(_value: &T) {}

        assert_selector(&crate::selector::Selector::new());
        assert_registry(&crate::payload::TagRegistry::new());
        assert_gpu(&crate::resource_store::ResourceStore::new());
        assert_compiler(&crate::material::MaterialCache::new());
        assert_presenter(&crate::presenter::PresenterImpl::new());
    }
}
