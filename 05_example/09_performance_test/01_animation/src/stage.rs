// 代码风格鸿蒙化
// USD 未涉及：本文件只写舞台声明（网格 / 材质 / 灯 / 相机 / 旋转关键帧 / 时间范围），USD 导出由引擎
// `geom23_studio::stage` 落盘。
//! 是什么：案例的**美术决定**——迁自 V2 `03_product/example/01_animation`：
//!   - 一个边长 1 m 的立方体（`Geom::cube(1.0)`，每面独立法线与 UV 0..1），每面切 65×65 格
//!     （`ops.subdivide(65)`，12 × 65² = 50,700 三角）；
//!   - 一张着色器材质 `Logo`（定义 `geom23Logo` 在 `defs/logo.sdr`：数值基色白 + 基色贴图
//!     `05_example/09_performance_test/01_animation/07_assets/logotexture.png`）；
//!   - 主光（平行光，暖白，强度 3）在相机同侧上方 + 穹顶灯（冷蓝天光，强度 0.9）补环境；
//!   - 两台相机：`Cam`（28° 主视机位，活动）与 `Close`（50° 近景备用）；
//!   - 动画：绕 +Y 轴旋转关键帧（0/72/144/216/288 帧 → 0/90/180/270/360°，24 fps = 12 s 一圈），
//!     舞台时间范围 0..288 帧；引擎按墙钟循环回放并逐帧重渲（`GEOM23_HOLD_TIME=1` 停在起始帧出图）。
//!
//! 参数和返回：`build_stage() -> Model`（引擎装配层折一次，交回 USD 真值）。
//! 一般用法：只由 `main.rs` 的 `.stage(stage::build_stage)` 调一次；改画面改这里，不改渲染与落盘。
//! 用在案例：05_example/09_performance_test/01_animation。
//!
//! 边界：本文件**只有美术决定**，不出现任何 USD 装配动作（网格 / 材质 Prim 与 `xformOp` 顺序全由
//!   引擎 `geom23_studio::stage` 收口）；也不写任何渲染实现。
//!
//! 坐标口径（V3 契约）：**+Y 上、右手**。V2 舞台是 Z 上，迁过来按 `(x, y, z)_V2 → (x, z, −y)_V3`
//!   换轴：主光 `(4.5, 9.0, 7.5)`、`Cam` `(3.6, 3.4, 6.6)`、`Close` `(1.2, 1.8, 2.4)`。
//!
//! 与 V2 的取舍：V2 源码里在被细分后的立方体上又叠了三次 `subdivide(2)`（压力测试口径 3.24M 面），
//!   V3 CPU 路径追踪下不可交互，迁移只保留 65 格（50,700 三角，与 V2 常量 `CUBE_CELLS = 65` 一致）。

use geom23_studio::stage::{Camera, Color, Geom, Light, Model, Stage, Vec3};

/// 根 Prim 名：这棵树挂在 `/Scene` 下。
const ROOT: &str = "Scene";

/// 着色器定义 id（`defs/logo.sdr` 的 `id`）：贴图路径挂在 `.sdr` 的 `base_color_map` 上，
/// 案例侧只给定义名。
pub const LOGO_SHADER: &str = "geom23Logo";

/// 立方体每面细分格数：6 面 × 65² 格 → 12 × 65² = 50,700 三角（与 V2 `CUBE_CELLS` 同值）。
const CUBE_CELLS: u32 = 65;

/// 一圈自转帧数（24 fps × 12 s = 288 帧）。
const TURN_FRAMES: f64 = 288.0;

/// 旋转关键帧时间码（帧）与对应角度（度，右手定则绕 +Y）。
const ROTATE_TIMES: [f64; 5] = [0.0, 72.0, 144.0, 216.0, 288.0];
const ROTATE_DEGREES: [f64; 5] = [0.0, 90.0, 180.0, 270.0, 360.0];

/// ──────────────────────────────────────────────────────────────────────────
/// 场景装配：① 立方体 + 材质 → ② 灯（主光 + 穹顶灯）→ ③ 相机（主 / 近景）→ ④ 旋转关键帧 + 时间范围。
/// ──────────────────────────────────────────────────────────────────────────
pub fn build_stage() -> Model {
    let stage = Stage::new(ROOT);

    // ── ① 立方体：硬边 UV 立方体（24 顶点 / 6 四边面），每面切 65×65 格；材质用定义 id ─────────
    let cube = stage.mesh().generate("Cube", Geom::cube(1.0));
    cube.ops.subdivide(CUBE_CELLS);
    stage.material("Logo", LOGO_SHADER, None);
    cube.material.bind("Logo");
    // 立方体就摆在原点（世界平移为零，不调用 edit.translate）。

    // ── ② 灯：暖白平行主光在相机同侧上方；穹顶灯当冷蓝天光环境项（不需要位置 / 朝向）──────────
    let key = stage.light(
        "Key",
        Light::distant(0.53)
            .color(Color::new(1.0, 0.95, 0.9))
            .intensity(3.0),
    );
    key.edit.translate(4.5, 9.0, 7.5);
    key.edit.look_at(Vec3::ZERO);
    let _dome = stage.light(
        "Dome",
        Light::dome()
            .color(Color::new(0.62, 0.68, 0.80))
            .intensity(0.9),
    );

    // ── ③ 相机：主视 28°（活动机位）+ 近景 50°（备用；引擎当前取 active_camera 指定的机位）──
    let camera = stage.camera("Cam", Camera::perspective(28.0, 0.1, 1000.0));
    camera.edit.translate(3.6, 3.4, 6.6);
    camera.edit.look_at(Vec3::ZERO);
    let close = stage.camera("Close", Camera::perspective(50.0, 0.1, 1000.0));
    close.edit.translate(1.2, 1.8, 2.4);
    close.edit.look_at(Vec3::ZERO);
    stage.active_camera("Cam");

    // ── ④ 动画：绕 +Y 轴 288 帧转一圈（24 fps 循环回放），舞台时间范围 0..288 帧 ───────────────
    cube.edit.rotate_y_samples(&ROTATE_TIMES, &ROTATE_DEGREES);
    stage.time_range(0.0, TURN_FRAMES);

    stage.build().expect("01_animation 舞台声明应当可建")
}
