// 代码风格鸿蒙化
// USD 未涉及：本文件只写舞台声明（网格 / 材质 / 灯 / 相机），USD 导出由引擎 `geom23_studio::stage` 落盘。
//! 是什么：案例的**美术决定**——五个程序生成的球（半径 0.6 m，一字排开）、五张材质、
//!   两盏平行光（主光 + 补光）、一台 35 mm 相机。
//!   五张材质正好走完「表面」这一格的全部写法：三个快速档（`Preview::pbr` / `Preview::lambert` /
//!   `Preview::emissive`）+ 两个着色器（产物文件路径 / 定义 id）。其中 ④ Glow 的
//!   `defs/glow.sdr` 挂 10 张程序生成贴图（基础色 / 自发光 / 法线 / 金属粗糙度 / 遮蔽 / 清漆 /
//!   不透明度 / 镜面色 / 折射率 / 置换，资产在 `07_assets/glow_*.png`），覆盖全部 13 个贴图槽，
//!   端到端演示材质多贴图通道（置换在折取时烘进顶点几何）。
//! 参数和返回：`build_stage() -> Model`（引擎装配层折一次，交回 USD 真值）。
//! 一般用法：只由 `main.rs` 的 `.stage(stage::build_stage)` 调一次；改画面改这里，不改渲染与落盘。
//! 用在案例：05_example/09_performance_test/06_shader。
//!
//! 边界：本文件**只有美术决定**，不出现任何 USD 装配动作（网格 / 材质 Prim 与 `xformOp` 顺序全由
//!   引擎 `geom23_studio::stage` 收口）；也不写任何渲染实现。
//!
//! 坐标口径（V3 契约）：**+Y 上、右手**，相机在 +Z 看向原点。V2 舞台是 Z 上（相机 `(0, -11.3, 2.1)`），
//!   迁过来按 `(x, y, z)_V2 → (x, z, −y)_V3` 换轴：相机 `(0, 2.1, 11.3)`、主光 `(4.5, 6.0, 7.5)`、
//!   补光 `(-3.0, 2.0, 7.0)`；五球沿世界 X 轴排开，位置不变。
//!
//! 写法：**一件一件顺着写**——建网格 → 建材质 → 绑材质 → 摆位，五件重复五遍，
//!   不压成表、不放进循环。五种档在这里是五段看得见的决定，不是一条数据的五行取值。

use geom23_studio::stage::{Camera, Color, Geom, Light, Model, Preview, Stage, Vec3};

use crate::shader::{CUSTOM_ID, SHADER_ASSET};

/// 根 Prim 名：这棵树挂在 `/Scene` 下。
const ROOT: &str = "Scene";

/// 球的半径（m）：五件同一个生成器、同一个尺寸，差别只允许来自材质。
const RADIUS: f64 = 0.6;

/// ──────────────────────────────────────────────────────────────────────────
/// 场景装配：① 五件「网格 + 材质」→ ② 灯 → ③ 相机。
/// ──────────────────────────────────────────────────────────────────────────
pub fn build_stage() -> Model {
    let stage = Stage::new(ROOT);

    // ── ① 左一：快速选 pbr（基色 / 金属度 / 粗糙度）────────────────────────────────
    let ball_metal = stage.mesh().generate("BallMetal", Geom::sphere(RADIUS));
    stage.material(
        "Metal",
        Preview::pbr(Color::new(0.86, 0.44, 0.30), 1.0, 0.28),
        None,
    );
    ball_metal.material.bind("Metal");
    ball_metal.edit.translate(-2.8, 0.0, 0.0);

    // ── ② 左二：快速选 lambert（只给基色，金属度 0 / 粗糙度 1 由构造器补齐）──────────
    let ball_chalk = stage.mesh().generate("BallChalk", Geom::sphere(RADIUS));
    stage.material(
        "Chalk",
        Preview::lambert(Color::new(0.78, 0.75, 0.70)),
        None,
    );
    ball_chalk.material.bind("Chalk");
    ball_chalk.edit.translate(-1.4, 0.0, 0.0);

    // ── ③ 正中：快速选自发光（基色黑，只给发光色）──────────────────────────────────
    let ball_neon = stage.mesh().generate("BallNeon", Geom::sphere(RADIUS));
    stage.material(
        "Neon",
        Preview::emissive(Color::new(0.25, 0.85, 1.00)),
        None,
    );
    ball_neon.material.bind("Neon");
    ball_neon.edit.translate(0.0, 0.0, 0.0);

    // ── ④ 右二：加载 shader（给产物文件；defs/glow.sdr 按 sourceAsset 匹配）──────────
    //    `defs/glow.sdr` 声明 10 张程序生成贴图（`07_assets/glow_*.png`）：基础色 / 自发光 / 法线 /
    //    金属粗糙度打包 / 遮蔽 / 清漆打包 / 不透明度打包 / 镜面色 / 折射率 / 置换，实图覆盖 13 个贴图槽。
    let ball_glow = stage.mesh().generate("BallGlow", Geom::sphere(RADIUS));
    stage.material("Glow", SHADER_ASSET, None);
    ball_glow.material.bind("Glow");
    ball_glow.edit.translate(1.4, 0.0, 0.0);

    // ── ⑤ 右一：加载 shader（只给定义 id，实现由 defs/custom.sdr 提供）──────────────
    //    和 ④ 是同一句话，只差字符串内容——判据只看「像不像路径」，不像就当定义名。
    let ball_custom = stage.mesh().generate("BallCustom", Geom::sphere(RADIUS));
    stage.material("Custom", CUSTOM_ID, None);
    ball_custom.material.bind("Custom");
    ball_custom.edit.translate(2.8, 0.0, 0.0);

    // ── ⑥ 灯：主光在相机同侧上方，才照得亮朝向相机那半边。─────────────────────────────
    //    **不放穹顶灯**：V3 路径追踪背景是深炭底（引擎 `stage::view::BACKGROUND`），
    //    中间那颗自发光球在亮底上不成话；没有穹顶才有对比。
    let key = stage.light(
        "Key",
        Light::distant(0.53)
            .color(Color::new(0.75, 0.95, 1.0))
            .intensity(3.2),
    );
    key.edit.translate(4.5, 6.0, 7.5);
    key.edit.look_at(Vec3::ZERO);

    // ── ⑦ 补光：一盏球光（UsdLux `SphereLight`，半径 0.35 m），从相机侧偏左打上来，
    //    把背光面抬到「看得见轮廓」。引擎把它作为物理灯交给 SDK NEE 采样：发光球心处按点光
    //    1/d² 衰减（距原点 |(-3,2,7)| ≈ 7.87 m → d² ≈ 61.9），不再折等效平行光；
    //    强度取 90 使 90 × 0.3 / 61.9 ≈ 0.44，与原来 0.55 的补光同亮。同时演示球光把手。
    let fill = stage.light(
        "Fill",
        Light::sphere(0.35)
            .color(Color::new(0.62, 0.70, 0.85))
            .intensity(90.0),
    );
    fill.edit.translate(-3.0, 2.0, 7.0);
    fill.edit.look_at(Vec3::ZERO);

    // ── ⑧ 相机：35 mm 等效（水平视场 35°）、0.1..1000 m。──────────────────────────
    //    机位 (0, 2.1, 11.3)、看向原点 ≈11.5 m：五球沿世界 X 轴**水平排开**，
    //    横向画面宽约 7.9 m，6.8 m 的球列两侧各留 0.5 m（不留就会被画面左右边切掉球冠）。
    let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 1000.0));
    camera.edit.translate(0.0, 2.1, 11.3);
    camera.edit.look_at(Vec3::ZERO);

    // ⑨ 动画：没有。本案是单帧出图（相机与物体都不动）；机位交互由引擎轨道相机接管。
    stage.build().expect("06_shader 舞台声明应当可建")
}
