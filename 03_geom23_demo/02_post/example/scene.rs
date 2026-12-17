// USD 符合性待核：未过契约 §21 三闸
//! 是什么：抗锯齿案例的**样板场景**——一块平面 + 五个不同颜色的小球（每个 [`BALL_TRIS`] 面）、
//! 一台轨道相机、一层天光。
//! 它只为 SSAA 服务：球与平面的边缘是斜的、颜色彼此分明，同一个画面在四档倍率下
//! 「边缘锯齿 / 台阶」的差别一眼就能看出来（换成方块对着镜头就没有这个效果）。
//! 参数和返回：`Scene::new()` 开局；`camera(aspect)` / `orbit` / `zoom` / `reset` 管机位；
//! `lights()` / `ambient()` / `sky()` / `sky_tint()` 给渲染器装配点取视图。
//! 一般用法：主循环「取相机 → 拼 `viewport::Plan` → 交给内置视口渲染器」。本模块**不画**。
//! 用在案例：`geom23-demo-aa`（本案例是非抗锯齿代码，按用户要求住在 `example/` 下）。
//!
//! ## 灯从哪来
//!
//! 唯一装配点是 `geom23_demo_light::Lighting`（`00_doc/00_必读/03_geom23 USD 规范.md` §二），本模块只做装配：
//! `light.apply(&mut world)` 一次写完太阳灯 / 天空 / 环境光。案例**不留第二份灯**。

use geom23_core::math::{Color, Mat4, Quat, Vec3};
use geom23_3d::camera::controller::{OrbitController, OrbitLimits};
use geom23_3d::geom::ops::sphere::SphereDesc;
use geom23_3d::geom::primitive;
use geom23_3d::Mesh;
use geom23_demo_light::Lighting;
use geom23_render::sky::{FrameLighting, SkyGradient, SkyLight};
use geom23_render::light::Distant;
use geom23_render::{Camera, Light, Scene as World, Sky};

/// 球的半径（米）。
const BALL_RADIUS: f32 = 0.5;
/// 每个球的三角形数。按**目标面数**反解织法（`SphereDesc::nearest_triangles`），
/// 不手填 `segments/rings`：1000 面能被 `2·segments·(rings−1)` 精确整除（20×26），
/// 手填既对不准也难复跑。
pub const BALL_TRIS: usize = 1000;
/// 五个球摆成的圆环半径（米）：留出空隙，球与球的边界在画面里不粘连。
const RING_RADIUS: f32 = 1.9;
/// 半边给到 40 m、切成 14 格（≈2.9 m 一格）：相机在 4.5 m 高处俯视时，视线与地面的交点
/// 远在 40 m 之外，画面里就只剩「地面 + 地平线」，看不到平面那圈方角（那是布景，不是画面）。
/// 格数按「相机能贴多近」定：软光栅不做近平面裁剪，脚边那一圈格子会被整块丢掉（见 `demo_min/scene.rs`）。
pub const PLANE_HALF: f32 = 40.0;
const PLANE_CELLS: u32 = 14;
/// 枢轴右移量（米）：两扇面板压在左边，把画面重心往右挪一点，五个球才都露得出来。
const PIVOT_SHIFT: f32 = 2.6;
/// 开局机位到枢轴的距离（米）：13 m 让五个球在画面里留出边距，右移之后也不出框。
const VIEW_DISTANCE: f32 = 13.0;

/// 世界坐标 Z 向上（`11` §一），相机 up 恒为 +Z。
pub const UP: Vec3 = Vec3::Z;

/// 五个球的颜色：彼此色相拉开，斜边上「有没有抗」在同一块像素上就能对照。
const PALETTE: [Color; 5] = [
    Color::from_hex(0xE4843A),
    Color::from_hex(0x4FA3D1),
    Color::from_hex(0x8FCB5A),
    Color::from_hex(0xD9C43F),
    Color::from_hex(0xE06A6A),
];

/// 平面基色（与 `demo_perf` 同一块灰，两个案例对着看一致）。
pub const GROUND: Color = Color::from_hex(0x6B7280);

/// 一颗球：世界位置 + 基色。网格只有一份（五个球同半径），画的时候各配一条模型阵。
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub center: Vec3,
    pub base: Color,
}

impl Ball {
    /// 模型阵：只平移，不缩放不旋转（网格本来就按半径建好）。
    pub fn model(&self) -> Mat4 {
        Mat4::from_trs(self.center, Quat::IDENTITY, Vec3::ONE)
    }
}

/// 场景：一块平面 + 五个球 + 一层天空光照 + 一台轨道相机。
pub struct Scene {
    /// 平面（`plane(8.0, 0.0)` 再切 12×12 格）。
    pub plane: Mesh,
    /// 球网格（半径 [`BALL_RADIUS`]、每个 [`BALL_TRIS`] 面，五个球共用一份）。
    pub ball_mesh: Mesh,
    /// 五颗球的位置与颜色。
    pub balls: Vec<Ball>,
    /// 灯光插件：太阳 / 大气 / 环境光的**唯一**装配点。
    light: Lighting,
    /// 场景（`geom23_render::Scene`）：灯 / 环境光 / 天空的**派生视图**，不是真值。
    ///
    /// 真值在 `light` 的 USD 舞台（`/World/Lights`），本字段只由 `Lighting::apply` 从舞台读回；
    /// 案例不往 `lights` / `objects` / `meshes` / `materials` 里写（§13 / §15 / §24.1）。
    world: World,
    /// 本帧求值快照（`FrameLighting`）。
    lighting: FrameLighting,
    rig: OrbitController,
}

impl Scene {
    pub fn new() -> Self {
        let mut light = Lighting::new();
        // 调试台那三盏示例灯不要：本案例只要一层天光（面板是抗锯齿 + 性能，不是灯光面板）。
        light.clear_lamps();
        light.set_sky_light(sky_light());
        // 天光总闸默认开：只留环境光时球暗得看不出球面明暗，也就看不出「边缘怎么被抗掉了」。
        light.set_sky_on(true);
        let mut scene = Self {
            plane: primitive::plane(PLANE_HALF, 0.0).subdivide(PLANE_CELLS),
            ball_mesh: ball_mesh(),
            balls: Vec::new(),
            lighting: light.frame(),
            world: World::empty(),
            light,
            rig: opening_rig(),
        };
        scene.layout();
        scene
    }

    /// 摆五个球：一圈等分，各自一枚颜色。改摆法只有这一处。
    fn layout(&mut self) {
        self.balls.clear();
        for (i, base) in PALETTE.iter().enumerate() {
            let a = i as f32 / PALETTE.len() as f32 * std::f32::consts::TAU;
            self.balls.push(Ball {
                center: Vec3::new(a.cos() * RING_RADIUS, a.sin() * RING_RADIUS, BALL_RADIUS),
                base: *base,
            });
        }
        // 摆完重算一次光照快照：`refresh` 是幂等的，这里只是把快照与本帧场景对齐。
        self.refresh();
    }

    /// 球数（面板「模型数量」那一行读它：平面是场地，不数）。
    pub fn ball_count(&self) -> usize {
        self.balls.len()
    }

    /// 全精度总面数：平面 + 五个球（不剔除、不降 LOD）。
    pub fn total_triangles(&self) -> u64 {
        let ground = self.plane.triangle_count() as u64;
        let balls = self.ball_mesh.triangle_count() as u64 * self.balls.len() as u64;
        ground + balls
    }

    /// 本帧相机。
    pub fn camera(&self, aspect: f32) -> Camera {
        self.rig.camera(aspect, UP)
    }

    pub fn orbit(&mut self, dx: f32, dy: f32, height_pt: f32) {
        self.rig.rotate(dx, dy, height_pt);
    }

    pub fn zoom(&mut self, delta: f32, lines: bool) {
        let steps = if lines { delta } else { delta / 120.0 };
        self.rig.zoom_by((steps * -0.12).exp());
    }

    pub fn reset(&mut self) {
        self.rig = opening_rig();
    }

    /// 天空梯度（背景铺色吃这一份）。
    pub fn sky(&self) -> SkyGradient {
        self.lighting.atmosphere
    }

    /// 环境光方向色（天顶 ↔ 地平），软光栅的 `set_sky_tint` 直接吃它。
    pub fn sky_tint(&self) -> ([f32; 3], [f32; 3]) {
        let g = self.sky();
        (g.zenith, g.horizon)
    }

    /// 场景级环境光（`0..=1`），逐帧读、不缓存。
    pub fn ambient(&self) -> f32 {
        self.world.ambient()
    }

    /// 场景灯表（整表原值）：交给渲染器前走 `Lighting::fold`（折算只有一处）。
    pub fn lights(&self) -> &[Light] {
        &self.world.lights
    }

    /// 场景里那盏太阳灯（没有就是强度 0 的黑灯，不退回 `Light::default()`）。
    pub fn sun(&self) -> Light {
        self.world
            .lights
            .iter()
            .find(|l| matches!(l, Light::Distant(_)))
            .copied()
            .unwrap_or_else(|| Light::Distant(Distant::new(Vec3::Z, Color::from_hex(0x000000), 0.0)))
    }

    /// 按当前 `Lighting` 重算三层并写回场景（改完参数要生效就调这里）。
    pub fn refresh(&mut self) {
        self.lighting = self.light.apply(&mut self.world);
    }
}

/// 球网格：半径 [`BALL_RADIUS`]、目标面数 [`BALL_TRIS`]。
///
/// 走 `SphereDesc::nearest_triangles` 而不是 `primitive::uv_sphere`：后者是固定粗织
/// （8×6 ≈ 80 面），球面轮廓一圈只有十几个折点，SSAA 抗的是「多边形台阶」而不是球本身的斜边；
/// 织到 1000 面之后轮廓足够细，四档之间的差别只剩抗锯齿，不受低模台阶干扰。
fn ball_mesh() -> Mesh {
    SphereDesc {
        center: Vec3::ZERO,
        radius: BALL_RADIUS,
        ..SphereDesc::nearest_triangles(BALL_TRIS)
    }
    .generate()
}

/// 开局机位：俯视五个球，距离 [`VIEW_DISTANCE`]，yaw 0.9 / pitch 0.46 弧度（与 `demo_perf` 同一份口味）。
///
/// 案例口味（`OrbitLimits` 的俯仰与距离区间也归案例）：SDK 不预设这三个数。
///
/// 枢轴往画面右边挪 [`PIVOT_SHIFT`]：鼠标在面板上，球不该在面板后头。
/// 水平视线是 `(-cos yaw, -sin yaw)`，它的右手边是 `(-sin yaw, cos yaw)`；
/// 枢轴往右挪 = 世界里的球相对枢轴落在右边，于是球在画面里跟着右移。
fn opening_rig() -> OrbitController {
    let yaw: f32 = 0.9;
    let right = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
    let pivot = Vec3::new(0.0, 0.0, 0.5) - right * PIVOT_SHIFT;
    OrbitController::from_angles(
        pivot,
        VIEW_DISTANCE,
        yaw,
        0.46,
        OrbitLimits::new(1.4, 3.0, 40.0),
    )
}

/// 开局的三层参数：太阳 45° / 305°，出厂默认由灯光段一处给（`01_light::daylight`）。
///
/// 原来这里自带一份 `from_sun_angles + drive_sun`，和 `demo_mini`、`demo_perf` 各一份——
/// 改一个默认角要改三处，漏一处就成「两个案例看着不一样亮」。
fn sky_light() -> SkyLight {
    geom23_demo_light::daylight(45.0, 305.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 五颗球、五种颜色、互不重合：这是「一眼看出锯齿」的前提。
    #[test]
    fn five_balls_with_distinct_colors() {
        let scene = Scene::new();
        assert_eq!(scene.ball_count(), 5);
        assert_eq!(scene.balls.len(), PALETTE.len());
        for (i, a) in scene.balls.iter().enumerate() {
            for b in &scene.balls[i + 1..] {
                assert_ne!(a.base, b.base, "两颗球同色就看不出边界了");
                let d = a.center.distance(b.center);
                assert!(d > BALL_RADIUS * 2.0, "球与球必须留空：{d}");
            }
        }
    }

    /// 网格真的按 [`BALL_RADIUS`] 建好：三个轴向上都是 ±半径（球心在局部原点）。
    #[test]
    fn ball_mesh_spans_the_radius() {
        let scene = Scene::new();
        let b = scene.ball_mesh.bounds();
        println!("ball bounds min={:?} max={:?}", b.min, b.max);
        let size = b.max - b.min;
        for (axis, v) in [("x", size.x), ("y", size.y), ("z", size.z)] {
            assert!(
                (v - BALL_RADIUS * 2.0).abs() < 0.02,
                "{axis} 直径 {v} 不等于 {}",
                BALL_RADIUS * 2.0
            );
        }
    }

    /// 每个球都是 1000 面（`2·segments·(rings−1)` 精确命中，不是「约等于」）。
    #[test]
    fn every_ball_is_a_thousand_triangles() {
        let scene = Scene::new();
        assert_eq!(scene.ball_mesh.triangle_count(), BALL_TRIS);
        assert_eq!(scene.total_triangles(), scene.plane.triangle_count() as u64 + 5 * 1000);
    }

    /// 总面数 = 平面 + 五份球网格：面板那一行不能是写死的常数。
    #[test]
    fn total_triangles_count_every_ball() {
        let scene = Scene::new();
        let ball = scene.ball_mesh.triangle_count() as u64;
        assert!(ball > 0, "球网格必须有面");
        assert_eq!(
            scene.total_triangles(),
            scene.plane.triangle_count() as u64 + 5 * ball
        );
    }

    /// 天光是开的：场景里必须真的有一盏太阳灯，否则画面只剩环境光。
    #[test]
    fn sky_light_puts_a_sun_into_the_scene() {
        let scene = Scene::new();
        assert!(scene.lights().iter().any(|l| matches!(l, Light::Distant(_))));
        assert!(scene.ambient() > 0.0, "大气给的环境光必须进场景");
    }
}

