// 代码风格鸿蒙化
// USD 未涉及：运行态把建好的 Model 交给渲染器（`crate::renderer`）按轨道相机出图，不读写 USD。
//! 三维运行态：[`StageRuntime`] = 已建好的 [`Model`] + 渲染器 [`Renderer`]（`crate::renderer`，
//! 档位 [`Choice`] 见 `.renderer(..)` 声明）+ 轨道相机 [`Orbit`]（由舞台声明的相机反推初始机位，
//! 支持旋转 / 推拉 / 复位）。
//!
//! # 渲染管线（V3 引擎的三维视口：迁自 V2 `03_product/renderer`）
//!
//! - 场景折取（几何三角化 + 材质五通道 + 主光 / 附加平行光 + 平滑法线）在 `renderer::raytrace::pack`；
//! - 光线追踪档：CPU 渐进累积路径追踪（每帧按预算叠轮，相机一动清累积从零叠）；
//! - 光栅化档：CPU 软光栅逐像素着色（全通道贴图 + 阴影 + 近平面裁剪 + 视锥/遮挡剔除 + 光晕）；
//! - 可调参数全部集中在 `renderer::parameter`（中文注释）；
//! - 本文件只管「舞台 → 渲染器」与「轨道相机 → 针孔相机视图」。

use geom23_contracts::base::{Extent2D, Point3D, Vector3};
use geom23_image::buffer::ImageBuffer;
use geom23_soft::path::PinholeCamera;

use crate::error::StudioError;
use crate::renderer::{Chain, Choice, Params, RenderStats, RenderUpdate, RenderView, Renderer};
use crate::stage::model::{CameraItem, Model};

pub use geom23_scene3d::orbit::{
    Orbit, DOLLY_STEP, MAX_DISTANCE, MIN_DISTANCE, PITCH_LIMIT_DEG, ROTATE_DEG_PER_PT,
};

/// 由舞台声明的相机反推初始轨道机位。
fn orbit_from_camera(camera: &CameraItem) -> Orbit {
    Orbit::from_eye(camera.position(), camera.look_at, camera.fov_deg())
}

/// 折成 SDK 针孔相机（看 `target`、+Y 上、水平视场角取 `fov_deg`）。
fn camera_from_orbit(orbit: &Orbit) -> Result<PinholeCamera, StudioError> {
    let origin: Point3D = orbit.position();
    let forward = orbit
        .forward()
        .ok_or_else(|| StudioError::new("三维视口：相机位置与目标点重合，方向无定义"))?;
    let up: Vector3 = Vector3 {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };
    Ok(PinholeCamera::new(origin, forward, up, orbit.fov_deg))
}
/// 三维运行态：模型 + 渲染器 + 轨道相机 + 初始机位（复位用）+ 当前动画帧。
pub struct StageRuntime {
    model: Model,
    renderer: Renderer,
    orbit: Orbit,
    initial_orbit: Orbit,
    frame: f64,
}

impl StageRuntime {
    /// 建运行态（默认档位 [`Choice::Raster`] × 默认执行链 [`Chain::Vulkan`]、参数 [`Params::default`]）。
    pub fn new(model: Model) -> Result<Self, StudioError> {
        Self::with_renderer_chain(
            model,
            Choice::default(),
            Chain::default(),
            Params::default(),
        )
    }

    /// 建运行态：按档位与参数建渲染器会话（默认执行链 [`Chain::default`]），并由舞台相机反推初始轨道机位。
    pub fn with_renderer(
        model: Model,
        choice: Choice,
        params: Params,
    ) -> Result<Self, StudioError> {
        Self::with_renderer_chain(model, choice, Chain::default(), params)
    }

    /// 建运行态：按「渲染器 × 执行链」与参数建渲染器会话，并由舞台相机反推初始轨道机位。
    pub fn with_renderer_chain(
        model: Model,
        choice: Choice,
        chain: Chain,
        params: Params,
    ) -> Result<Self, StudioError> {
        let camera = model
            .camera()
            .ok_or_else(|| StudioError::new("三维视口：Model 里没有相机"))?;
        let orbit = orbit_from_camera(camera);
        let renderer = Renderer::with_chain(&model, choice, chain, params)?;
        let frame = model.animation_range().map_or(0.0, |(start, _)| start);
        Ok(Self {
            model,
            renderer,
            orbit,
            initial_orbit: orbit,
            frame,
        })
    }

    /// 换「渲染器 × 执行链」（运行时热键 / 环境变量）：按当前参数重建渲染器会话（累积 / 缓存清零），
    /// 轨道机位保持不动。
    pub fn switch_renderer(&mut self, choice: Choice, chain: Chain) -> Result<(), StudioError> {
        self.renderer.switch(&self.model, choice, chain)
    }

    /// 建好的模型。
    #[must_use]
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// 可变模型（三维把手拖动改实体平移 / 旋转 / 缩放）：改完必须调 [`sync_model`](Self::sync_model)。
    pub fn model_mut(&mut self) -> &mut Model {
        &mut self.model
    }

    /// 把手改完模型后同步渲染器：重放当前动画帧（叠加编辑角）并重建渲染器场景（累积清零）。
    pub fn sync_model(&mut self) -> Result<(), StudioError> {
        if self.model.has_animation()
            || self
                .model
                .entities()
                .iter()
                .any(|e| e.rotation_deg() != 0.0)
        {
            self.model.apply_frame(self.frame);
        }
        self.renderer.set_model(&self.model)
    }

    /// 舞台有没有旋转关键帧动画。
    #[must_use]
    pub fn has_animation(&self) -> bool {
        self.model.has_animation()
    }

    /// 动画时间范围（帧）；没动画就是 `None`。
    #[must_use]
    pub fn animation_range(&self) -> Option<(f64, f64)> {
        self.model.animation_range()
    }

    /// 当前动画帧。
    #[must_use]
    pub fn frame(&self) -> f64 {
        self.frame
    }

    /// 把舞台摆到 `frame` 帧：按关键帧线性插值改实体绕 Y 轴角度并重建渲染器场景
    /// （累积清零，下一帧从零叠）；帧没变返回 `Ok(false)`，没动画恒 `Ok(false)`。
    pub fn set_frame(&mut self, frame: f64) -> Result<bool, StudioError> {
        if !self.model.has_animation() || frame == self.frame {
            return Ok(false);
        }
        self.model.apply_frame(frame);
        self.renderer.set_model(&self.model)?;
        self.frame = frame;
        Ok(true)
    }

    /// 当前轨道机位。
    #[must_use]
    pub fn orbit(&self) -> &Orbit {
        &self.orbit
    }

    /// 可变的轨道机位（`Studio` 的输入处理用）。
    pub fn orbit_mut(&mut self) -> &mut Orbit {
        &mut self.orbit
    }

    /// 多相机 rig：切到模型里的下一台相机并把轨道机位摆到它的声明位置；返回新相机名。
    /// 只有一台相机（或没有）时返回 `None`（机位不动）。
    pub fn cycle_camera(&mut self) -> Option<String> {
        let index = self.model.cycle_camera()?;
        let camera = self.model.cameras().get(index)?;
        self.orbit = orbit_from_camera(camera);
        Some(camera.name().to_owned())
    }

    /// 机位复位到当前活动相机声明的初始位置。
    pub fn reset_view(&mut self) {
        self.orbit = self
            .model
            .camera()
            .map_or(self.initial_orbit, orbit_from_camera);
    }

    /// 渲染器（读档位 / 参数 / 诊断读数）。
    #[must_use]
    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    /// 可变的渲染器（换参数用）。
    pub fn renderer_mut(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    /// 渲染器当前诊断读数。
    #[must_use]
    pub fn renderer_stats(&self) -> RenderStats {
        *self.renderer.stats()
    }

    /// 按当前机位推进一帧渲染：`extent` 逻辑画幅，`interactive = true` 用交互预览画幅 /
    /// 单样本，`budget_ms` 为光追档本帧累积预算（至少叠 1 轮）。
    ///
    /// 返回的 [`RenderUpdate`] 里 `image = Some(..)` 表示出了新图（画幅见 `stats.extent`）；
    /// `None` 表示这一帧没新图（已收敛 / 光栅档视图没变），调用方复用上一帧。
    pub fn step_render(
        &mut self,
        extent: Extent2D,
        interactive: bool,
        budget_ms: f64,
    ) -> Result<RenderUpdate, StudioError> {
        let camera = camera_from_orbit(&self.orbit)?;
        let view = RenderView::new(extent, camera);
        self.renderer.step(&view, interactive, budget_ms)
    }

    /// 同 [`step_render`](Self::step_render)，但把渲染结果**原地**写进调用方画布（`canvas`）：
    /// 光追档写受影响的脏行；光栅档在画幅匹配时直接复用画布像素缓冲（零拷贝落图）。
    /// 画幅不匹配、预览缩小画幅或画布为空时仍按 `update.image` 返回新缓冲，调用方以
    /// `fresh_viewport = update.image.is_some()` 决定是否替换画布与重绘面板底图。
    pub fn step_render_into(
        &mut self,
        extent: Extent2D,
        interactive: bool,
        budget_ms: f64,
        canvas: &mut Option<ImageBuffer>,
    ) -> Result<RenderUpdate, StudioError> {
        let camera = camera_from_orbit(&self.orbit)?;
        let view = RenderView::new(extent, camera);
        self.renderer
            .step_into(&view, interactive, budget_ms, canvas)
    }

    /// 阻塞渲染到指定每像素样本数（离屏出图 / 单测用）：把目标轮数改成 `ceil(samples / spp)`
    /// 一次跑满，出图后恢复原参数。
    pub fn render_converged(
        &mut self,
        extent: Extent2D,
        samples: u32,
    ) -> Result<ImageBuffer, StudioError> {
        let spp = self.renderer.params().spp.max(1);
        let rounds = samples.div_ceil(spp).max(1);
        let camera = camera_from_orbit(&self.orbit)?;
        let view = RenderView::new(extent, camera);
        let update = self.renderer.step_to(&view, rounds)?;
        update
            .image
            .ok_or_else(|| StudioError::new("三维视口：渲染器没有产出图像"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::parameter;
    use crate::stage::model::Entity;
    use crate::stage::types::{Camera, Color, Geom, Light, LightKind, Preview, Vec3};
    use crate::stage::Stage;

    fn one_ball(material: Preview) -> Model {
        let stage = Stage::new("Scene");
        let ball = stage.mesh().generate("Ball", Geom::sphere(0.6));
        stage.material("M", material, None);
        ball.material.bind("M");
        let key = stage.light(
            "Key",
            Light::distant(0.53)
                .color(Color::new(0.75, 0.95, 1.0))
                .intensity(3.2),
        );
        key.edit.translate(4.5, 6.0, 7.5);
        key.edit.look_at(Vec3::ZERO);
        let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 1000.0));
        camera.edit.translate(0.0, 2.1, 11.3);
        camera.edit.look_at(Vec3::ZERO);
        stage.build().expect("单球舞台可建")
    }

    fn quiet_params() -> Params {
        Params::default()
            .with_bounces(4)
            .with_spp(4)
            .with_target_rounds(1)
    }

    #[test]
    fn orbit_derives_from_declared_camera_and_round_trips() {
        let model = one_ball(Preview::lambert(Color::WHITE));
        let runtime = StageRuntime::new(model).expect("运行态可建");
        let orbit = *runtime.orbit();
        assert!(
            (orbit.distance - 11.5).abs() < 0.02,
            "距离 ≈ 11.5：{orbit:?}"
        );
        assert!((orbit.yaw_deg).abs() < 1e-6, "正前方 yaw = 0：{orbit:?}");
        assert!(
            (orbit.pitch_deg - 10.5).abs() < 0.1,
            "仰角 ≈ 10.5°：{orbit:?}"
        );
        let position = orbit.position();
        assert!((position.x).abs() < 1e-6);
        assert!((position.y - 2.1).abs() < 0.02, "y ≈ 2.1：{position:?}");
        assert!((position.z - 11.3).abs() < 0.02, "z ≈ 11.3：{position:?}");
    }

    #[test]
    fn orbit_rotate_dolly_clamp_and_reset() {
        let model = one_ball(Preview::lambert(Color::WHITE));
        let mut runtime = StageRuntime::new(model).expect("运行态可建");
        let initial = *runtime.orbit();
        runtime.orbit_mut().rotate(30.0, 0.0);
        assert!(
            (runtime.orbit().yaw_deg + 9.0).abs() < 1e-6,
            "右拖 30pt → yaw −9°"
        );
        runtime.orbit_mut().rotate(0.0, 10_000.0);
        assert!(
            (runtime.orbit().pitch_deg - PITCH_LIMIT_DEG).abs() < 1e-6,
            "俯仰封顶"
        );
        assert!(runtime.orbit_mut().dolly(1.0), "向上滚一格推近");
        assert!(runtime.orbit().distance < initial.distance);
        assert!(runtime.orbit_mut().dolly(10_000.0), "一直推近到最近距离");
        assert!((runtime.orbit().distance - MIN_DISTANCE).abs() < 1e-9);
        assert!(!runtime.orbit_mut().dolly(1.0), "到最近距离后滚不动");
        assert!(runtime.orbit_mut().dolly(-10_000.0), "一直拉远到最远距离");
        assert!((runtime.orbit().distance - MAX_DISTANCE).abs() < 1e-9);
        assert!(!runtime.orbit_mut().dolly(-1.0), "到最远距离后滚不动");
        runtime.reset_view();
        assert_eq!(*runtime.orbit(), initial, "复位回到舞台声明的初始机位");
    }

    #[test]
    fn raytrace_puts_a_lit_sphere_in_the_middle_of_the_frame() {
        let model = one_ball(Preview::lambert(Color::WHITE));
        let mut runtime = StageRuntime::with_renderer(model, Choice::Raytrace, quiet_params())
            .expect("运行态可建");
        let extent = Extent2D {
            width: 48,
            height: 36,
        };
        let image = runtime.render_converged(extent, 4).expect("能出图");
        assert_eq!((image.width(), image.height()), (48, 36));
        let center = image.pixel(24, 18).expect("中心像素").to_vec();
        let corner = image.pixel(2, 2).expect("角落像素").to_vec();
        assert!(
            center[0] > 0.25,
            "中心被白球照亮（> 0.25 线性）：{center:?}"
        );
        assert!(
            corner[0] > 0.01 && corner[0] < 0.05,
            "角落是深炭底（约 0.02，不是纯黑也不是亮的）：{corner:?}"
        );
        assert!(center[0] > corner[0] * 5.0);
    }

    #[test]
    fn raytrace_emissive_ball_is_bright_cyan() {
        let model = one_ball(Preview::emissive(Color::new(0.25, 0.85, 1.0)));
        let mut runtime = StageRuntime::with_renderer(model, Choice::Raytrace, quiet_params())
            .expect("运行态可建");
        let extent = Extent2D {
            width: 24,
            height: 18,
        };
        let image = runtime.render_converged(extent, 2).expect("能出图");
        let center = image.pixel(12, 9).expect("中心像素").to_vec();
        assert!(
            center[2] > 0.7 && center[0] < 0.5 && center[1] > 0.6,
            "自发光青球中心应是亮青：{center:?}"
        );
    }

    #[test]
    fn raytrace_accumulates_progressively_and_restarts_when_camera_moves() {
        let model = one_ball(Preview::lambert(Color::WHITE));
        let params = Params::default()
            .with_bounces(1)
            .with_spp(1)
            .with_target_rounds(3);
        let mut runtime =
            StageRuntime::with_renderer(model, Choice::Raytrace, params).expect("运行态可建");
        let extent = Extent2D {
            width: 16,
            height: 4,
        };
        // 画幅 4 行 = 每帧 1 个切片（ROWS_PER_SLICE = 4）刚好叠完 1 个样本层（spp=1 即 1 轮）。
        let first = runtime.step_render(extent, false, 0.0).expect("第 1 步");
        assert!(first.changed, "第 1 个预算步就出图");
        assert_eq!(
            first.stats.rounds, 1,
            "每帧只切 1 片，4 行画幅一片叠满 1 轮"
        );
        let second = runtime.step_render(extent, false, 0.0).expect("第 2 步");
        assert_eq!(second.stats.rounds, 2, "轮数往上涨");
        assert_eq!(second.stats.samples_total, 2, "累计样本跟轮数走");
        // 相机一动：视图键变 → 累积清零，从第 1 轮重新叠。
        runtime.orbit_mut().rotate(10.0, 0.0);
        let after_move = runtime
            .step_render(extent, false, 0.0)
            .expect("动相机后一步");
        assert_eq!(after_move.stats.rounds, 1, "相机动了累积从头开始");
        assert!(after_move.changed);
    }

    #[test]
    fn raster_draws_a_lit_sphere_in_the_middle_of_the_frame() {
        let model = one_ball(Preview::lambert(Color::WHITE));
        let mut runtime =
            StageRuntime::with_renderer(model, Choice::Raster, quiet_params()).expect("运行态可建");
        let extent = Extent2D {
            width: 48,
            height: 36,
        };
        let image = runtime.render_converged(extent, 1).expect("能出图");
        assert_eq!((image.width(), image.height()), (48, 36));
        let center = image.pixel(24, 18).expect("中心像素").to_vec();
        let corner = image.pixel(2, 2).expect("角落像素").to_vec();
        assert!(center[0] > 0.2, "中心被白球照亮（> 0.2 线性）：{center:?}");
        assert!(
            corner[0] > 0.01 && corner[0] < 0.05,
            "角落是深炭底：{corner:?}"
        );
        assert!(center[0] > corner[0] * 5.0);
        let stats = runtime.renderer_stats();
        assert!(stats.triangles > 0, "球被三角化");
        assert!(stats.covered > 0, "有覆盖像素");
        // 同一视图再调：复用上一帧，不出新图。
        let repeat = runtime
            .step_render(extent, false, 12.0)
            .expect("同视图再调");
        assert!(!repeat.changed, "视图没变不重画");
    }

    #[test]
    fn all_three_chains_times_three_renderers_render_a_lit_sphere() {
        let extent = Extent2D {
            width: 32,
            height: 24,
        };
        for chain in Chain::ALL {
            for choice in [Choice::Viewport, Choice::Raster, Choice::Raytrace] {
                let model = one_ball(Preview::lambert(Color::WHITE));
                let mut runtime =
                    StageRuntime::with_renderer_chain(model, choice, chain, quiet_params())
                        .unwrap_or_else(|error| panic!("{chain:?} × {choice:?} 应可建：{error}"));
                let image = runtime.render_converged(extent, 2).expect("能出图");
                assert_eq!((image.width(), image.height()), (32, 24));
                let center = image.pixel(16, 12).expect("中心像素").to_vec();
                let corner = image.pixel(1, 1).expect("角落像素").to_vec();
                assert!(
                    center[0] > 0.2,
                    "{chain:?} × {choice:?} 中心被白球照亮：{center:?}"
                );
                assert!(
                    corner[0] > 0.005 && corner[0] < 0.2,
                    "{chain:?} × {choice:?} 角落是暗底：{corner:?}"
                );
                assert!(center[0] > corner[0] * 2.0);
                let stats = runtime.renderer_stats();
                assert_eq!(stats.chain, chain);
                assert_eq!(stats.choice, choice);
                let line = runtime.renderer().chain_line();
                assert!(line.contains(chain.name()), "执行链文案含链名：{line}");
                assert!(
                    line.contains(choice.reasoner_line()),
                    "执行链文案含渲染器执行体：{line}"
                );
            }
        }
    }

    #[test]
    fn viewport_uses_a_gray_clear_distinct_from_raster_sky() {
        let extent = Extent2D {
            width: 32,
            height: 24,
        };
        let viewport = StageRuntime::with_renderer_chain(
            one_ball(Preview::lambert(Color::WHITE)),
            Choice::Viewport,
            Chain::Cpu,
            quiet_params(),
        )
        .expect("内置视口可建")
        .render_converged(extent, 1)
        .expect("内置视口出图");
        let raster = StageRuntime::with_renderer(
            one_ball(Preview::lambert(Color::WHITE)),
            Choice::Raster,
            quiet_params(),
        )
        .expect("光栅可建")
        .render_converged(extent, 1)
        .expect("光栅出图");
        let vp_corner = viewport.pixel(1, 1).expect("视口角落").to_vec();
        let rs_corner = raster.pixel(1, 1).expect("光栅角落").to_vec();
        assert!(vp_corner[0] > rs_corner[0], "视口灰底亮于光栅深色天空");
    }

    #[test]
    fn switch_renderer_changes_choice_and_chain_without_moving_camera() {
        let model = one_ball(Preview::lambert(Color::WHITE));
        let mut runtime = StageRuntime::new(model).expect("运行态可建");
        let orbit = *runtime.orbit();
        runtime
            .switch_renderer(Choice::Raster, Chain::Gles)
            .expect("切到 GLES × 光栅");
        assert_eq!(runtime.renderer().choice(), Choice::Raster);
        assert_eq!(runtime.renderer().chain(), Chain::Gles);
        assert_eq!(*runtime.orbit(), orbit, "换台不动机位");
        runtime
            .switch_renderer(Choice::Viewport, Chain::Vulkan)
            .expect("切到 Vulkan × 内置视口");
        assert_eq!(runtime.renderer().choice(), Choice::Viewport);
        assert_eq!(runtime.renderer().chain(), Chain::Vulkan);
    }

    #[test]
    fn entity_name_is_kept_on_the_compiled_model() {
        // 具名实体在 Model 里可查（渲染只吃 values，但导出的 prim 名从这里来）。
        let model = one_ball(Preview::lambert(Color::WHITE));
        assert!(matches!(model.entities(), [Entity { name, .. }] if name == "Ball"));
    }

    #[test]
    fn parameter_table_defaults_are_the_renderer_defaults() {
        // 面板参数表与渲染器参数值对象同源：改默认值只改 `01_parameter.rs`。
        let defaults = Params::default();
        assert_eq!(defaults.bounces, parameter::DEFAULT_BOUNCES);
        assert_eq!(defaults.spp, parameter::DEFAULT_SPP);
        assert_eq!(defaults.target_rounds, parameter::DEFAULT_TARGET_ROUNDS);
        assert_eq!(defaults.denoiser, parameter::DEFAULT_DENOISER);
    }

    fn light_only_ball(light: Light) -> Model {
        let stage = Stage::new("Scene");
        let ball = stage.mesh().generate("Ball", Geom::sphere(0.6));
        stage.material("M", Preview::lambert(Color::WHITE), None);
        ball.material.bind("M");
        let lamp = stage.light("Lamp", light);
        if !light.is_dome() {
            lamp.edit.translate(0.0, 2.0, 4.0);
            if light.kind() == LightKind::Cylinder {
                // 柱面灯从侧面径向发光（轴 = 照向方向）：轴若指向球心，可见点全在柱截面内会
                // 按 V2 口径拒采；这里把柱轴摆成竖直，让柱侧面正对白球。
                lamp.edit.look_at(Vec3 {
                    x: 0.0,
                    y: 5.0,
                    z: 4.0,
                });
            } else {
                lamp.edit.look_at(Vec3::ZERO);
            }
        }
        let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 1000.0));
        camera.edit.translate(0.0, 2.1, 11.3);
        camera.edit.look_at(Vec3::ZERO);
        stage.build().expect("单灯舞台可建")
    }

    #[test]
    fn non_directional_lights_are_sampled_as_area_lights() {
        // 引擎侧六灯系统：矩形 / 球 / 圆盘 / 柱面灯按 V2 口径做物理灯采样（1/d² 与面积 pdf），
        // 光栅和光追两条链都要能照亮白球；强度按物理衰减给足（约 4.5 m 距离）。
        for light in [
            Light::sphere(0.4).intensity(50.0),
            Light::rect(1.4, 1.0).intensity(50.0),
            Light::disk(0.5).intensity(50.0),
            Light::cylinder(0.3, 1.0).intensity(50.0),
        ] {
            let model = light_only_ball(light);
            for choice in [Choice::Raster, Choice::Raytrace] {
                // 本测试验 CPU 光栅 / 光追对有限距离物理灯的采样口径；Vulkan / GLES 走原生 GPU 场景管线（另有覆盖）。
                let mut runtime = StageRuntime::with_renderer_chain(
                    model.clone(),
                    choice,
                    Chain::Cpu,
                    quiet_params(),
                )
                .expect("运行态可建");
                let extent = Extent2D {
                    width: 32,
                    height: 24,
                };
                let image = runtime.render_converged(extent, 1).expect("能出图");
                let center = image.pixel(16, 12).expect("中心像素").to_vec();
                assert!(
                    center[0] > 0.15,
                    "{:?} × {choice:?} 应照亮白球：{center:?}",
                    model.lights()[0].kind()
                );
            }
        }
    }
}
