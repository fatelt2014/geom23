// 代码风格鸿蒙化
// USD 未涉及：本文件只写舞台声明（网格 / 材质 / 灯 / 相机），USD 导出由引擎 `geom23_studio::stage` 落盘。
//! 是什么：模型编辑器案例的**初始舞台**（仿 Blender 开箱默认场景的简化版）——
//!   - 一个边长 1.2 m 的硬边立方体 `Cube`（`Geom::cube(1.2)`，摆在原点），黏土质感的漫反射材质 `Clay`；
//!   - 暖白平行主光 `Key`（相机同侧上方）+ 冷蓝穹顶灯 `Dome` 补环境；
//!   - 一台 35° 透视相机 `Cam`（活动机位），引擎由它反推初始轨道机位。
//!
//! 进入编辑模式时引擎会先把立方体的重合顶点焊接成连通流形（24 点 → 8 点），点 / 线 / 面才是整块可编辑的。
//!
//! 参数和返回：`build_stage() -> Model`。
//! 一般用法：只由 `main.rs` 的 `.stage(stage::build_stage)` 调一次；改画面改这里，不改编辑与渲染实现。
//! 用在案例：05_example/02_3D/01_model_editor。
//!
//! 边界：本文件**只有美术决定**（网格 / 材质 / 灯 / 相机），不出现任何交互、面板或渲染代码。

use geom23_studio::stage::{Camera, Color, Geom, Light, Model, Preview, Stage, Vec3};

/// 根 Prim 名：这棵树挂在 `/Scene` 下。
const ROOT: &str = "Scene";

/// 立方体边长（米）。
const CUBE_SIZE: f64 = 1.2;

/// ──────────────────────────────────────────────────────────────────────────
/// 场景装配：① 立方体 + 材质 → ② 灯（主光 + 穹顶灯）→ ③ 相机。
/// ──────────────────────────────────────────────────────────────────────────
pub fn build_stage() -> Model {
    let stage = Stage::new(ROOT);

    // ① 立方体：中心在原点、轴对齐、硬边、每面 UV 0..1；黏土材质纯数值基色（不贴图）。
    let cube = stage.mesh().generate("Cube", Geom::cube(CUBE_SIZE));
    stage.material("Clay", Preview::lambert(Color::new(0.72, 0.74, 0.78)), None);
    cube.material.bind("Clay");

    // ② 灯：暖白平行主光在相机同侧上方；穹顶灯当冷蓝天光环境项。
    let key = stage.light(
        "Key",
        Light::distant(0.53)
            .color(Color::new(1.0, 0.95, 0.9))
            .intensity(3.0),
    );
    key.edit.translate(5.2, 5.2, 1.4);
    key.edit.look_at(Vec3::ZERO);
    let _dome = stage.light(
        "Dome",
        Light::dome()
            .color(Color::new(0.62, 0.68, 0.80))
            .intensity(0.9),
    );

    // ③ 相机：35° 透视，机位在立方体右前上方看向原点（稍远，整块立方体落在面板右侧视口里）。
    let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 1000.0));
    camera.edit.translate(3.6, 2.8, 4.8);
    camera.edit.look_at(Vec3::ZERO);
    stage.active_camera("Cam");

    stage.build().expect("01_model_editor 舞台声明应当可建")
}