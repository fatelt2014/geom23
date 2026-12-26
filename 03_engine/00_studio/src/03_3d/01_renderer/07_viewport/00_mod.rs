// 代码风格鸿蒙化
// USD 未涉及：内置视口渲染器只吃舞台 Model 与相机，不读写 USD。
//! 内置视口渲染器（V3 从 V2 `03_product/renderer/viewport` 收敛的最小落点）：**直接光视口出图**。
//!
//! # 与 V2 的对应
//!
//! V2 内置视口 = 完整场景（网格体 + 把手层）× 三条执行链（CPU / Vulkan / GLES）+ 三种显示模式
//! （光照 / 纹理 / 线框），GPU 交换链归 `geom23-gpu`。V3 当前只有 CPU 基线，因此本渲染器落成：
//!
//! | V2 文件 | V3 文件 | 说明 |
//! | --- | --- | --- |
//! | `viewport/src/render` 直接光着色 | 复用 `../05_raytrace/01_pack.rs` | 与光追 / 光栅共用同一份 `TraceScene` 场景包 |
//! | 视口清屏（灰色背景） | `00_mod.rs` 02 步 | 调 SDK `geom23_soft::shaded::vertex_shaded::clear_with`：内置视口默认灰色背景（线性 `0.11 / 0.12 / 0.14`），与光栅档天空色区分 |
//! | 网格体绘制 | 复用 `geom23_soft::shaded::vertex_shaded::draw` | 投影 + 逐顶点直接光 + 深度测试 + 背面剔除 + 半透明远→近 |
//! | 落图 | `00_mod.rs` 05 步 | 颜色目标 → `ImageBuffer` |
//! | 编辑器叠加（描边遮罩 / 手柄）、GPU 交换链 | —— | V3 缺口：叠加层归 UI 层、上屏归 `WindowsHost`（已记协作看板） |
//!
//! 步骤名：`视口 02 清屏` / `视口 04 光栅化` / `视口 05 落图`（`Renderer` 按执行链加前缀）。

use std::time::Instant;

use geom23_contracts::base::{Color4, Extent2D};
use geom23_image::buffer::ImageBuffer;
use geom23_soft::path::TraceScene;
use geom23_soft::shaded::vertex_shaded::{clear_with, RasterOutcome};

use crate::renderer::aa::{fxaa, msaa, policy, ssaa, taa::TaaState};

use crate::error::StudioError;
use crate::renderer::parameter::Params;
use crate::renderer::{RenderView, StepTime, ViewKey};

use super::raytrace::compile_scene;

/// 内置视口默认背景色（线性非预乘 RGB：中性偏冷的灰色；V2 内置视口默认灰底口径）。
pub const VIEWPORT_BACKGROUND: Color4 = Color4 {
    r: 0.11,
    g: 0.12,
    b: 0.14,
    a: 1.0,
};

/// 内置视口渲染器会话：场景包 + 最近一帧（视图键没变就直接复用）。
pub struct ViewportCpu {
    scene: TraceScene,
    params: Params,
    last_key: Option<ViewKey>,
    last_image: Option<ImageBuffer>,
    outcome: RasterOutcome,
    build_ms: f64,
    taa: TaaState,
}

impl ViewportCpu {
    /// 建会话：折取舞台场景（与光追 / 光栅共用 `compile_scene`），记一次折取耗时。
    pub fn new(model: &crate::stage::Model, params: Params) -> Result<Self, StudioError> {
        let started = Instant::now();
        let scene = compile_scene(model)?;
        let build_ms = started.elapsed().as_secs_f64() * 1e3;
        let outcome = RasterOutcome {
            triangles: scene.surfaces().len() as u64,
            ..RasterOutcome::default()
        };
        Ok(Self {
            scene,
            params,
            last_key: None,
            last_image: None,
            outcome,
            build_ms,
            taa: TaaState::new(crate::renderer::antialias::TAA_CLAMP),
        })
    }

    /// 场景包。
    #[must_use]
    pub fn scene(&self) -> &TraceScene {
        &self.scene
    }

    /// 当前参数。
    #[must_use]
    pub fn params(&self) -> &Params {
        &self.params
    }

    /// 最近一次光栅化统计（三角形 / 绘制 / 片元 / 覆盖像素）。
    #[must_use]
    pub fn outcome(&self) -> RasterOutcome {
        self.outcome
    }

    /// 折取场景耗时（毫秒；建会话时测一次）。
    #[must_use]
    pub const fn build_ms(&self) -> f64 {
        self.build_ms
    }

    /// 出一帧：视图键没变就返回 `None`（复用上一帧）；变了就 视口清屏 → 光栅化 → 落图。
    pub fn step(
        &mut self,
        view: &RenderView,
        extent: Extent2D,
    ) -> Result<(Option<ImageBuffer>, Vec<StepTime>), StudioError> {
        let mut steps: Vec<StepTime> = Vec::new();
        if self.last_key == Some(view.key) && self.last_image.is_some() {
            return Ok((None, steps));
        }
        if self.last_key != Some(view.key) {
            // 相机/视图变化必须清历史，否则旧画面会作为重影拖到新视角上（V2 Invalidate::CameraCut 口径）。
            self.taa.reset();
        }
        let started = Instant::now();
        let (mut color, mut depth) = clear_with(VIEWPORT_BACKGROUND, extent)
            .map_err(|error| StudioError::new(format!("内置视口：清屏失败：{error}")))?;
        steps.push(StepTime {
            name: "视口 02 清屏",
            ms: started.elapsed().as_secs_f64() * 1e3,
        });
        let raster_started = Instant::now();
        let apply_aa = crate::renderer::antialias::config().apply_viewport;
        let plan = policy::current_plan(extent, apply_aa);
        let outcome = if plan.ssaa > 1 {
            ssaa::render_vertex_shaded(
                &self.scene,
                &view.camera,
                extent,
                &mut color,
                &mut depth,
                plan.ssaa,
                apply_aa,
            )
        } else {
            msaa::render(
                &self.scene,
                &view.camera,
                extent,
                &mut color,
                &mut depth,
                plan.msaa,
                apply_aa,
            )
        }
        .map_err(|error| StudioError::new(format!("内置视口：光栅化失败：{error}")))?;
        steps.push(StepTime {
            name: "视口 04 光栅化",
            ms: raster_started.elapsed().as_secs_f64() * 1e3,
        });
        let present_started = Instant::now();
        let mut image = crate::renderer::color_target_to_image(&color, "内置视口")?;
        if plan.fxaa {
            fxaa::apply(&mut image);
        }
        if plan.taa {
            image = self.taa.accumulate(image, plan.taa_history.max(2));
        }
        steps.push(StepTime {
            name: "视口 05 落图",
            ms: present_started.elapsed().as_secs_f64() * 1e3,
        });
        self.outcome = outcome;
        self.last_key = Some(view.key);
        self.last_image = Some(image.clone());
        Ok((Some(image), steps))
    }

    /// 清掉缓存的上一帧（强制下一帧重画）。
    pub fn reset(&mut self) {
        self.last_key = None;
        self.last_image = None;
        self.taa.reset();
    }
}
