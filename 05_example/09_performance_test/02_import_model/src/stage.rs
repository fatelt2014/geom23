// 代码风格鸿蒙化
// USD 涉及：本文件只写舞台声明（导入件 / 地台 / 三盏灯 / 相机），USD 导出由引擎 `geom23_studio::stage` 落盘。
//! 是什么：案例的**场景装配**——迁自 V2 `03_product/example/02_import_modle/src/stage.rs`（Z-up → V3 契约 Y-up）：
//!   - 导入件：`stage.import(ModelKind::Gltf, asset, 2.0)` 一句装完（glTF 2.0 读盘、归一化最大边 2 m、
//!     贴图派生、按材质切件 `PartNN` + 材质 `PartNN`，归引擎 `07_import.rs`）；
//!   - 石膏地台：`Geom::plane(8.0, 32)`（16 m 见方、每格 0.5 m，法线 +Y），抬到导入件最低点 `bottom_y`；
//!     石膏 = 基色 0.72/0.71/0.68 线性、金属 0、粗糙 0.92（粗糙度低于 0.7 就会在面上照出灯的镜面片）；
//!   - 灯：`Key` 暖白平行光（角直径 0.53°，强度 2.4）+ `Dome` 冷灰蓝穹顶（1.5，天空由 USD 表达）+
//!     `Softbox` 1.4 m × 1.0 m 暖白矩形面光（强度 8.0，从主光对面打向原点）——V2 的强度
//!     `1.0 / 0.9 / 5.6` 是 V2 能量刻度，按 V3 的 `LIGHT_GAIN = 0.3` 刻度换算后放大到本组数值；
//!   - 相机：`Cam` 水平视场角 41°（= V2 的 28 mm 镜头 / 20.955 mm 片基）、裁剪 0.1..1000，活动机位；
//!     初始摆位 `(2.92, 1.24, 2.44)` 看向原点（V2 的 `(2.92, −2.44, 1.24)` 按
//!     `(x, y, z)_V2 → (x, z, −y)_V3` 换轴；之后由引擎轨道相机接管）。
//!
//! 参数和返回：`build_stage_default() -> Model`（按 [`asset`] 读模型）；`build_stage(asset) -> Model`。
//! 一般用法：只由 `main.rs` 的 `.stage(stage::build_stage_default)` 调一次；改画面改这里，不改渲染与落盘。
//! 用在案例：05_example/09_performance_test/02_import_model。
//!
//! 边界：本文件**不写任何渲染实现**（不造第二份灯 / 天空 / 材质常数），也不碰窗口与像素。
//!
//! 坐标口径（V3 契约）：**+Y 上、右手、米**。glTF 本身 Y-up，导入不做轴交换；灯 / 相机 / 地台由 V2 的
//!   Z-up 换轴 `(x, y, z)_V2 → (x, z, −y)_V3`：`Key (4.5, −5.5, 7.0) → (4.5, 7.0, 5.5)`、
//!   `Softbox (−1.9, −1.5, 1.9) → (−1.9, 1.9, 1.5)`、机位 `(2.92, −2.44, 1.24) → (2.92, 1.24, 2.44)`。

use geom23_studio::stage::{Camera, Color, Geom, Light, Model, ModelKind, Preview, Stage, Vec3};

/// 模型资产（相对仓库根，`07_assets` 下的 glTF 目录）：
/// `portable_generator_1k.gltf/` 是**一个目录**：里面是 `.gltf` 本体 + `.bin` + `textures/`，
/// glTF 的外链贴图按「相对 `.gltf` 文件」解析，所以这里必须指到目录里那个 `.gltf`，不能指目录。
pub(crate) const DEFAULT_MODEL: &str =
    "05_example/09_performance_test/02_import_model/07_assets/assets/portable_generator_1k.gltf/portable_generator_1k.gltf";

/// 归一化目标（米）：导入件最大边折成 2 m（「桌面级道具」口径：相机在 4 m 外、28° 视场，四周留白正好）。
pub(crate) const MODEL_EXTENT: f64 = 2.0;

/// 根 Prim 名：这棵树挂在 `/Scene` 下（一个案例一棵树一个名字）。
const ROOT: &str = "Scene";

/// 相机 Prim 名（落在 `/Scene/Cam`）：挂上并 `active_camera` 即声明为活动相机。
pub(crate) const CAMERA_NAME: &str = "Cam";

/// 相机初始摆位（米，V3 契约 Y 上）：V2 的 `(2.92, −2.44, 1.24)` 换轴而来；距离原点 4 m。
const EYE: Vec3 = Vec3 {
    x: 2.92,
    y: 1.24,
    z: 2.44,
};

/// 地台半边长（米）：`Geom::plane` 给的是半边，8.0 就是 16 m 见方。
///
/// 为什么这么大：相机在 4 m 外俯视 18°，视锥边缘落在 6～7 m 处；边长不够就能看见地块边缘悬空。
pub(crate) const FLOOR_HALF: f64 = 8.0;

/// 地台细分格数（16 m 见方切 32×32 = 每格 0.5 m）。
pub(crate) const FLOOR_CELLS: u32 = 32;

/// 模型路径：`GEOM23_MODEL=<相对仓根的 .gltf>` 优先，缺省 [`DEFAULT_MODEL`]。
///
/// 读环境变量这件事收在场景侧（配置数据），案例 `main` 只剩 `.stage(stage::build_stage_default)`。
pub(crate) fn asset() -> String {
    std::env::var("GEOM23_MODEL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_MODEL.to_string())
}

/// 缺省装配：按 [`asset`] 读到的模型建一份 Stage（`main` 的 `.stage(..)` 用这一条）。
pub fn build_stage_default() -> Model {
    build_stage(&asset())
}

/// 按给定资产地址装配舞台：导入件 → 石膏地台 → 三盏灯 → 相机。
pub fn build_stage(asset: &str) -> Model {
    let stage = Stage::new(ROOT);

    // ① 导入件：模型类型 + 地址交给引擎装配（glTF 读盘 / 归一化 / 贴图派生 / 材质 / 实体 PartNN 一次装完）；
    //    拿回归一化缩放与已乘 fit 的最低点 y（地台抬到这个高度就贴地）。
    let imported = stage.import(ModelKind::Gltf, asset, MODEL_EXTENT);

    // ② 石膏地台：`Geom::plane(8.0, 32)` 生成（16 m 见方，法线 +Y），抬到导入件最低点。
    //    石膏：基色 0.72 线性、金属 0、粗糙 0.92（粗糙度低于 0.7 会在面上照出灯的镜面片）。
    let floor = stage
        .mesh()
        .generate("Floor", Geom::plane(FLOOR_HALF, FLOOR_CELLS));
    stage.material(
        "Plaster",
        Preview::pbr(Color::new(0.72, 0.71, 0.68), 0.0, 0.92),
        None,
    );
    floor.material.bind("Plaster");
    floor.edit.translate(0.0, imported.bottom_y, 0.0);

    // ③ 灯：暖白平行主光（角直径 0.53° 只定软影）+ 冷灰蓝穹顶（天空由 USD 表达）+ 矩形柔光板补主光对面。
    //    强度按 V3 能量刻度（`LIGHT_GAIN = 0.3`：面板约定的「光强 ≈ 3 接近全亮」）从 V2 数值换算：
    //    V2 的 `Key 1.0 / Dome 0.9 / Softbox 5.6` 在 V2 引擎里是另一套刻度，直接照搬会整体欠曝。
    let key = stage.light(
        "Key",
        Light::distant(0.53)
            .color(Color::new(1.0, 0.96, 0.9))
            .intensity(2.4),
    );
    key.edit.translate(4.5, 7.0, 5.5);
    key.edit.look_at(Vec3::ZERO);

    let _dome = stage.light(
        "Dome",
        Light::dome()
            .color(Color::new(0.62, 0.68, 0.8))
            .intensity(1.5),
    );

    // 平面光：1.4 m × 1.0 m 柔光板，从主光对面（−X 上方）打向原点。
    let softbox = stage.light(
        "Softbox",
        Light::rect(1.4, 1.0)
            .color(Color::new(1.0, 0.97, 0.92))
            .intensity(8.0),
    );
    softbox.edit.translate(-1.9, 1.9, 1.5);
    softbox.edit.look_at(Vec3::ZERO);

    // ④ 相机：V2 的 28 mm 镜头（片基 20.955 × 15.716 mm）→ 水平视场角 2·atan(20.955 / 2 / 28) ≈ 41°；
    //    V3 的 `Camera::perspective` 第一参是水平视场角（度），不是焦距毫米数。裁剪 0.1..1000；挂上即活动机位。
    let camera = stage.camera(CAMERA_NAME, Camera::perspective(41.0, 0.1, 1000.0));
    camera.edit.translate(EYE.x, EYE.y, EYE.z);
    camera.edit.look_at(Vec3::ZERO);
    stage.active_camera(CAMERA_NAME);

    stage.build().expect("02_import_model 舞台声明应当可建")
}
