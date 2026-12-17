// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**USD 规范小案例**的场景真值 —— 整个场景就是一份 `geom23_usd::Stage`：
//!
//! | prim | 类型 | 在规范里的位置 | 本案例给了什么 |
//! |---|---|---|---|
//! | `/World` | `Xform` | §3 / §13 场景根（`defaultPrim`，`upAxis="Z"`，`metersPerUnit=1`） | 根组 |
//! | `/World/Looks/Mat_Logo` | `Material` | §8 材质（`UsdPreviewSurface` 16 个输入齐备） | 立方体：`diffuseColor` = 贴图图 `logotexture.png`（sRGB），`metallic = 0`，`roughness = 0.55` |
//! | `/World/Looks/Mat_Horse` | `Material` | 同上 | 小球：`diffuseColor` = 贴图图 `horse.png`（sRGB），`metallic = 0`，`roughness = 0.55` |
//! | `/World/Assets/Cube` | `Mesh` | §7 几何（`points` / `normals` / `primvars:st` / 拓扑 / `extent`）+ §5 变换 | 立方体 6 个面各铺满 0..1 的 UV，绑 `Mat_Logo` |
//! | `/World/Assets/Sphere` | `Mesh` | 同上 | 经纬球，绑 `Mat_Horse` |
//! | `/World/Cameras/Cam` | `Camera` | §11 相机（局部 −Z 视线、+Y 上、+X 右；焦距 + 片基） | 位姿 / 焦距由 `02_camera::Rig` 单向写入 |
//! | `/World/Render` + 舞台级 `rel camera` / `resolution` | `RenderSettings` | §12 出图 | 相机关系 + 当前视口分辨率 |
//!
//! 渲染侧全部是**派生**（§15 装配态 / §16 求值顺序）：`Stage::evaluate` → `DrawScene` → `Item`；
//! 灯 / 天光只走 `01_light::Lighting`，机位只走 `02_camera::Rig`，天空走 `04_sky::Sky`，
//! 渲染器只走 `01_renderer` 默认内置视口——本文件一份都不留第二份。
//!
//! 参数和返回：`DemoScene::new()`；`items()` 本轮要画的实例（从舞台求值派生）；
//!   `camera(aspect)` 交机位；`folded_lights()` 折算后的灯表；`sky()` 天空模型；
//!   `plan(...)` **唯一**拼装 `Plan` 的地方；`export_usda(path, size)` 把舞台写成 `.usda`；
//!   `import_usda(path)` 把 `.usda` 读回成舞台真值并重建派生缓存。
//! 一般用法：`cargo run -p geom23-demo-usd --bin geom23-demo-usd --release`（壳在 `shell.rs`，本文件不画）。
//! 用在案例：`03_geom23_demo/usd/example/demo_usd` 自身。
//!
//! # 接入了哪些东西（链路全貌）
//!
//! | 来自 | 接了什么 | 在本案例干什么 |
//! |---|---|---|
//! | `01_geom23_sdk/usd` | `Stage` / `Node` / `Xform` / `XformOp` / `MeshAsset` / `Topology` / `Primvar` / `MaterialAsset` / `Surface` / `Source` / `TextureAsset` / `ImageRef` / `CameraAsset` / `Lens` / `RenderSettings` / `Binding` / `Diagnostics` | 场景唯一真值、校验与求值 |
//! | `01_geom23_sdk/usd_io` | `file::{save, load}` | 把舞台写成可读回的 `.usda`（导出）/ 读回成舞台（导入） |
//! | `00_scene/00_model` | `Material::{new, diffuse_color, render_surface}` | 接入点③：材质 → 渲染器字段的唯一转换点 |
//! | `00_scene/01_light` | `Lighting::{new, clear_lamps, set_sky_light, set_sky_on, apply, fold}`、`daylight` | 接入点①：灯与天光的唯一装配点 |
//! | `00_scene/02_camera` | `Rig::{new, camera, shot, begin, drag_to, wheel, end, reset, params, fov_y_deg}`、`Shot` | 接入点②：机位与视窗操作（唯一一份导航 / 限位） |
//! | `00_scene/04_sky` | `Sky::{of, gradient, tint, sample}` | 接入点④：天空与背景（把 `world.sky` 包成梯度交 `Plan.sky` / `Plan.sky_tint`） |
//! | `00_scene/05_input` | `Input::{pump, cursor_pt, just_pressed, …}` | 接入点⑦：全仓唯一的事件入口 |
//! | `03_geom23_demo/01_renderer` | `viewport::{BuiltinViewport, Kind, Item, Plan}` | 接入点⑥：`Plan` 的字段形状；内置视口渲染器 |
//! | `02_geom23_toolkit/3D` | `Mesh` / `Vertex3D` / `SphereDesc`、`loader::texture_from_rgba8` | USD 网格 → 渲染网格、sRGB8 → 线性贴图 |
//! | `02_geom23_toolkit/2D` | `image::decode` | PNG 解码（随后翻成 USD 的 V=0 在前行序） |
//! | `01_geom23_sdk/render` | `Camera` / `Light` / `Scene as World` / `material::texture::Image` / `pipeline::SurfaceParams` | 灯 / 天空的**派生视图**（真值在本案自己的 USD 舞台）与渲染侧数据类型 |
//! | `01_geom23_sdk/core` | `math::{Color, Mat4, Vec2, Vec3}` | 矩阵 / 颜色 / 向量 |
//!
//! **刻意没接的**（免得读者以为是漏了）：
//!
//! - `06_select`（选中集）与 `07_handle`（把手层）：本案例演示的是「USD 场景 → 贴图 → 相机 / 天空 / 渲染器」，
//!   不做点选与拖拽写入；没有选中集，也就没有号牌与名字表（`names.rs`）。
//! - `04_io`（模型读写）：贴图解码走 toolkit 的 `image::decode`，USD 文档读写走 `geom23_usd_io`。
//! - `02_post`（后期链）：画到内置视口就上屏，不叠 AA / 曝光 / 色调。

mod formats;
mod io_panel;
mod keys;
mod shell;

pub use shell::run;

use std::path::{Path, PathBuf};

use geom23_2d::image;
use geom23_3d::{Mesh, SphereDesc};
use geom23_core::math::{Mat4, Vec3};
use geom23_demo_light::camera::{Rig, Shot};
use geom23_demo_light::light::{self, Lighting};
use geom23_demo_light::model::Material;
use geom23_demo_light::sky::Sky;
use geom23_pipeline::viewport::{Item, Plan};
use geom23_render::Camera;
use geom23_render::light::Light;
use geom23_render::material::texture::Image as TextureImage;
use geom23_render::Scene as World;
use geom23_usd::camera::DEFAULT_V_APERTURE as V_APERTURE;
use geom23_usd::{
    Animated, AssetPath, Binding, CameraAsset, CameraId, Channel, ColorLinear, ColorSpace,
    Diagnostics, ImageRef, Interpolation, Lens, Limits, MaterialAsset, MaterialId, MeshAsset,
    MeshId, Node, NodeKind, Normal3, Point3, Primvar, PrimvarValues, Projection, Purpose,
    RenderSettings, Role, ScenePath, Severity, Source, Stage, Surface, TexCoord2, TextureAsset,
    TextureId, Token, Topology, UvTransform, WrapMode, Xform, XformOp,
};

// ── 场景选择（数字只允许两类：场景选择 + 常量上限；`10_新增案例规范` §七）──────────

/// 立方体边长的一半（米）：1 m × 1 m × 1 m。
pub const CUBE_HALF: f32 = 0.5;
/// 立方体中心的世界位置（米）：摆在原点左侧，底面贴 z = 0。
pub const CUBE_POS: [f32; 3] = [-0.62, 0.0, CUBE_HALF];
/// 立方体绕世界 +Z 的转角（度）：`rotateXYZ` 里只给 Z，六个面斜一点才看得出是转过的。
pub const CUBE_YAW_DEG: f32 = 18.0;
/// 小球半径（米）。
pub const SPHERE_RADIUS: f32 = 0.42;
/// 小球中心的世界位置（米）。
pub const SPHERE_POS: [f32; 3] = [0.66, 0.0, 0.44];
/// 经纬球织法：经线格数 × 纬线环数（24 × 16 = 720 三角，够圆又不至于把面数堆上去）。
pub const SPHERE_SEGMENTS: u32 = 24;
/// 经纬球织法：纬线环数（含两极各一行）。
pub const SPHERE_RINGS: u32 = 16;
/// 材质 `inputs:metallic`（§8：正常取值 0..1，0 = 电介质）。
pub const MATERIAL_METALLIC: f32 = 0.0;
/// 材质 `inputs:roughness`（§8：GGX 的 α = roughness²；0.55 是不反光的缎面塑料）。
pub const MATERIAL_ROUGHNESS: f32 = 0.55;
/// 默认太阳的高度角（度）。
pub const SUN_ELEVATION_DEG: f32 = 42.0;
/// 默认太阳的方位角（度）。
pub const SUN_AZIMUTH_DEG: f32 = 305.0;
/// 默认开窗尺寸下的出图分辨率（宽, 高）：文档里的 `resolution` 起手值，导出时改写成当前视口。
pub const START_SIZE: (u32, u32) = (1280, 800);
/// 导出的 `.usda` 相对 `<crate>`（`03_geom23_demo/usd/`）的落点：与 crate 同层，`03_geom23_demo/usd/demo_usd.usda`。
///
/// 落点选在 `usd/`（而不是再往上一层）是因为贴图就在 `usd/example/assets/logotexture.png`：
/// 文档与贴图同在 crate 根这棵树下，资产路径才是一条**不含 `..`** 的合法相对路径（§25.5.7）。
pub const EXPORT_NAME: &str = "demo_usd.usda";
/// 立方体的贴图：USD 文档里的资产路径（相对导出的 `.usda` 所在层 = crate 根 `03_geom23_demo/usd/`），
/// 也是运行时相对 crate 根读盘的同一串——文档里写什么，运行时就读什么。
pub const CUBE_TEXTURE_ASSET: &str = "example/assets/logotexture.png";
/// 小球的贴图：同一套路径规则（`03_geom23_demo/usd/example/assets/horse.png`）。
pub const SPHERE_TEXTURE_ASSET: &str = "example/assets/horse.png";
/// 贴图无常数因子：`diffuseColor` 就是贴图本身（要染色走 USD 图里的 `Source::Mul`，不在这里乘）。
const TINT_NO_FACTOR: [f32; 3] = [1.0, 1.0, 1.0];

/// 一个常量路径 → `ScenePath`（字面量写错只可能是代码 bug，这里直接 `expect`）。
fn path(s: &str) -> ScenePath {
    ScenePath::parse(s).expect("本文件里的 prim 路径都是常量字面量")
}

/// 运行时贴图位置：先按 crate 根（`03_geom23_demo/usd/`）拼资产路径 `rel`（如
/// `example/assets/horse.png`），再按进程 cwd 的两档常见落点找。找不到返回 `None`
/// （由 `load_texture` 报一句原因，对应材质退化成纯色）。
fn texture_file(rel: &str) -> Option<PathBuf> {
    [
        Path::new(env!("CARGO_MANIFEST_DIR")).join(rel),
        Path::new("03_geom23_demo/usd").join(rel),
        PathBuf::from(rel),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// 默认导出落点：`GEOM23_USD_OUT` 优先，否则 `<crate>/demo_usd.usda`（= `03_geom23_demo/usd/demo_usd.usda`）。
pub fn default_export_path() -> PathBuf {
    if let Ok(p) = std::env::var("GEOM23_USD_OUT") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join(EXPORT_NAME)
}

/// 读一张贴图（`rel` = `CUBE_TEXTURE_ASSET` / `SPHERE_TEXTURE_ASSET`）解码成 USD `ImageRef`：
/// `px[0]` = V=0 的底行（§8.4 的唯一约定；翻行只发生在解码处，§16.4）。
/// 渲染器要的线性 `TextureImage` 不在这里另做一份——由 `geom23_3d::render::assemble::texture_of(&stage.textures[i])` 统一派生。
fn load_texture(rel: &str) -> Result<ImageRef, String> {
    let file = texture_file(rel).ok_or_else(|| {
        format!("找不到 {rel}（应位于 03_geom23_demo/usd/example/assets/）")
    })?;
    let bytes = std::fs::read(&file).map_err(|e| format!("读 {} 失败：{e}", file.display()))?;
    let decoded = image::decode(&bytes).map_err(|e| format!("解码 {} 失败：{e}", file.display()))?;
    let (w, h) = (decoded.width, decoded.height);
    let stride = w * 4;
    let mut bottom_up = vec![0u8; decoded.rgba.len()];
    for y in 0..h {
        let src = y * stride;
        let dst = (h - 1 - y) * stride;
        bottom_up[dst..dst + stride].copy_from_slice(&decoded.rgba[src..src + stride]);
    }
    Ok(ImageRef::new(w as u32, h as u32, bottom_up))
}

/// 盒图元 → USD `MeshAsset`：顶点摊成 `points` / `normals` / `primvars:st` 三条 `vertex` 插值 primvar（§7），
/// 面表全三角（`faceVertexCounts = 3…`），包围盒 `extent` 由 `MeshAsset::new` 算（J9）。
fn mesh_asset(path_str: &str, mesh: &Mesh) -> MeshAsset {
    let verts = mesh.vertices();
    let points: Vec<Point3> = verts
        .iter()
        .map(|v| Point3::new(v.position[0], v.position[1], v.position[2]))
        .collect();
    let normals: Vec<Normal3> = verts
        .iter()
        .map(|v| Normal3::new(v.normal[0], v.normal[1], v.normal[2]))
        .collect();
    let st: Vec<TexCoord2> = verts
        .iter()
        .map(|v| TexCoord2::new(v.uv0[0], v.uv0[1]))
        .collect();
    let indices = mesh.indices();
    assert_eq!(indices.len() % 3, 0, "图元只产出三角面表");
    let topology = Topology::new(vec![3u32; indices.len() / 3], indices.to_vec())
        .expect("三角面表的 counts 与 indices 一一对应");
    let primvars = vec![
        Primvar {
            name: Token::intern("points"),
            role: Role::Point,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::Point(points),
            indices: None,
        },
        Primvar {
            name: Token::intern("normals"),
            role: Role::Normal,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::Normal(normals),
            indices: None,
        },
        Primvar {
            name: Token::intern("st"),
            role: Role::TexCoord,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::TexCoord(st),
            indices: None,
        },
    ];
    MeshAsset::new(path(path_str), topology, primvars)
}

/// USD `MeshAsset` → 渲染网格：**转换在工具包装配层**（`geom23_3d::render::assemble::mesh_of`），
/// 案例只把结果存进缓存（§15：渲染只吃由舞台派生出来的东西；§7.3 条 3：装配点唯一）。

/// 按 `.usda` 里的资产路径读一张贴图，返回 `ImageRef`（V=0 在前，与 `load_texture` 同一约定）。
///
/// **为什么导入必须走这一步**：`.usda` 是纯文本格式，贴图那一行只记**路径**
/// （`asset inputs:file = @example/assets/horse.png@`），**不带像素**。
/// `usda::import` 因此只能造出一个 0×0 的空图（`usda/convert.rs` 的 `build_texture`）。
/// 不回磁盘补像素，导入回来的贴图就是一张 1×1 纯黑图 —— 立方体和小球会一起变黑。
///
/// 路径怎么解析（§8.4.2）：USD 的资产路径相对**文档所在目录**。
/// 本案例的 `.usda` 落在 crate 根 `03_geom23_demo/usd/`，资产路径 `example/assets/horse.png`
/// 相对它就是 `03_geom23_demo/usd/example/assets/horse.png` —— 与建场景时读的是同一张图。
///
/// 兜底：文档目录找不到时，再按 crate 根找一次（`texture_file`）。这样**导到别处**的
/// `.usda`（比如 `GEOM23_USD_OUT` 指到临时目录）再导入，贴图照样接得上。
///
/// 找不到时返回 `None`：由调用方决定是「这张贴图退化」还是「整次导入失败」。
fn load_texture_for(doc_path: &Path, asset: &str) -> Option<ImageRef> {
    let dir = doc_path.parent().unwrap_or_else(|| Path::new("."));
    let candidates = [dir.join(asset), PathBuf::from(asset)];
    for file in candidates {
        let Ok(bytes) = std::fs::read(&file) else { continue };
        let Ok(decoded) = image::decode(&bytes) else { continue };
        let (w, h) = (decoded.width, decoded.height);
        let stride = w * 4;
        // 解码器给的是「顶行在前」，翻成 USD 约定的「V=0 在前」（§8.4.1，与 `load_texture` 同一处翻法）。
        let mut bottom_up = vec![0u8; decoded.rgba.len()];
        for y in 0..h {
            let src = y * stride;
            let dst = (h - 1 - y) * stride;
            bottom_up[dst..dst + stride].copy_from_slice(&decoded.rgba[src..src + stride]);
        }
        return Some(ImageRef::new(w as u32, h as u32, bottom_up));
    }
    // crate 根兜底：导出落点与资产目录不同层时（`GEOM23_USD_OUT` 指到别处）仍接得上。
    let file = texture_file(asset)?;
    let bytes = std::fs::read(&file).ok()?;
    let decoded = image::decode(&bytes).ok()?;
    let (w, h) = (decoded.width, decoded.height);
    let stride = w * 4;
    let mut bottom_up = vec![0u8; decoded.rgba.len()];
    for y in 0..h {
        let src = y * stride;
        let dst = (h - 1 - y) * stride;
        bottom_up[dst..dst + stride].copy_from_slice(&decoded.rgba[src..src + stride]);
    }
    Some(ImageRef::new(w as u32, h as u32, bottom_up))
}

/// 往贴图池放一张贴图（`Some` 才放；缺图返回 `None`，对应材质退化成常量基色）。
/// 资产路径由 `AssetPath::new` 严格校验（不含 `..`、不以 `/` 开头，§25.5.7）。
fn push_texture(pool: &mut Vec<TextureAsset>, asset: &str, image: Option<ImageRef>) -> Option<TextureId> {
    let image = image?;
    let asset_path = AssetPath::new(asset).expect("贴图资产路径必须是合法的相对路径");
    let mut tex = TextureAsset::new(asset_path, image, ColorSpace::Srgb);
    tex.wrap = [WrapMode::Repeat, WrapMode::Repeat];
    pool.push(tex);
    Some(TextureId((pool.len() - 1) as u32))
}

/// 往材质池放一份贴图基色的 `UsdPreviewSurface`（16 输入齐备，其余取规范默认）：
/// `diffuseColor = Source::Tex`（无图退化常量基色），`metallic` / `roughness` 取案例常量。
fn push_material(pool: &mut Vec<MaterialAsset>, prim: &str, texture: Option<TextureId>) -> MaterialId {
    let diffuse = match texture {
        Some(t) => Source::Tex {
            texture: t,
            // 恒等 UV 变换：第 0 套 UV（`primvars:st`），不平铺 / 不偏移 / 不旋转（§8.4）。
            uv: UvTransform::default(),
            channel: Channel::Rgb,
            // 基色贴图按 sRGB 解码进线性空间再参与着色（§2 / M15）。
            space: ColorSpace::Srgb,
        },
        // 贴图缺失时的退路：纯色常量基色（案例仍能开窗，不是只剩黑屏）。
        None => Source::ConstColor(ColorLinear([0.82, 0.84, 0.88])),
    };
    let surface = Surface {
        diffuse_color: diffuse,
        metallic: Source::Const(MATERIAL_METALLIC),
        roughness: Source::Const(MATERIAL_ROUGHNESS),
        ..Surface::default()
    };
    pool.push(MaterialAsset::new(path(prim), surface));
    MaterialId((pool.len() - 1) as u32)
}

/// 组装整个 USD 舞台：只建数据，不碰窗口 / 渲染器 / 灯（灯归 `01_light`）。
///
/// `cube_image` / `sphere_image` 各是读盘解出来的 `ImageRef`；`None` = 该贴图缺失，
/// 对应材质退化成常量基色，舞台其余部分照建。
fn build_stage(cube_image: Option<ImageRef>, sphere_image: Option<ImageRef>) -> Stage {
    // 舞台元数据取规范默认：`upAxis = Z`、`metersPerUnit = 1.0`、`defaultPrim = /World`（§3 / §27.1）。
    let mut stage = Stage::new();

    // ── 贴图池（§8.4 `UsdUVTexture`）：立方体一张 logo、小球一张 horse，各写各的 `asset inputs:file` ──
    let cube_tex = push_texture(&mut stage.textures, CUBE_TEXTURE_ASSET, cube_image);
    let sphere_tex = push_texture(&mut stage.textures, SPHERE_TEXTURE_ASSET, sphere_image);

    // ── 材质池（§8）：一个 Mesh 一份 `UsdPreviewSurface`，各指自己那张贴图 ─────────────
    let cube_mat = push_material(&mut stage.materials, "/World/Looks/Mat_Logo", cube_tex);
    let sphere_mat = push_material(&mut stage.materials, "/World/Looks/Mat_Horse", sphere_tex);

    // ── 网格池（§7）：两个现成图元摊成 USD 属性 ───────────────────────────────
    let cube_mesh = geom23_3d::cube(CUBE_HALF);
    let sphere_mesh = SphereDesc {
        segments: SPHERE_SEGMENTS,
        rings: SPHERE_RINGS,
        radius: SPHERE_RADIUS,
        center: Vec3::ZERO,
    }
    .generate();
    stage.meshes.push(mesh_asset("/World/Assets/Cube", &cube_mesh));
    stage.meshes.push(mesh_asset("/World/Assets/Sphere", &sphere_mesh));

    // ── 相机池（§11）：镜头真相是焦距 + 片基，FOV 是派生量；位姿先空着，由 `sync_document` 按 `Rig` 写 ──
    let mut cam = CameraAsset::new(path("/World/Cameras/Cam"), Xform::identity());
    cam.lens = Lens {
        v_aperture: V_APERTURE,
        h_aperture: V_APERTURE * START_SIZE.0 as f32 / START_SIZE.1 as f32,
        ..Lens::default()
    };
    cam.projection = Projection::Perspective;
    stage.cameras.push(cam);

    // ── 出图（§12）：`rel camera` + `resolution`（宽高比的唯一来源）────────────────
    stage.render = RenderSettings {
        camera: Some(CameraId(0)),
        resolution: START_SIZE,
    };

    // ── 节点树（§4 / §5 / §13）：`nodes` 必须拓扑序（parent < self，J1）──────────────
    let mut cube = Node::with_payload(
        path("/World/Assets/Cube"),
        Some(2),
        Xform::trs(
            Vec3::new(CUBE_POS[0], CUBE_POS[1], CUBE_POS[2]),
            Vec3::new(0.0, 0.0, CUBE_YAW_DEG),
            Vec3::new(1.0, 1.0, 1.0),
        ),
        NodeKind::Mesh(MeshId(0)),
    );
    let mut sphere = Node::with_payload(
        path("/World/Assets/Sphere"),
        Some(2),
        Xform::trs(
            Vec3::new(SPHERE_POS[0], SPHERE_POS[1], SPHERE_POS[2]),
            Vec3::ZERO,
            Vec3::new(1.0, 1.0, 1.0),
        ),
        NodeKind::Mesh(MeshId(1)),
    );
    // 绑定（§9）：关系不是字段；`weakerThanDescendants`（默认强度 0）——立方体绑 `Mat_Logo`、
    // 小球绑 `Mat_Horse`：两份材质各写一次、两张贴图各存一张，Mesh 自己不拷贝贴图。
    cube.bindings.push(Binding::weaker(cube_mat, Purpose::Default));
    sphere.bindings.push(Binding::weaker(sphere_mat, Purpose::Default));

    stage.nodes = vec![
        Node::group(path("/World"), None),
        Node::group(path("/World/Looks"), Some(0)),
        Node::group(path("/World/Assets"), Some(0)),
        cube,
        sphere,
        Node::group(path("/World/Cameras"), Some(0)),
        Node::with_payload(
            path("/World/Cameras/Cam"),
            Some(5),
            Xform::identity(),
            NodeKind::Camera(CameraId(0)),
        ),
        Node::group(path("/World/Render"), Some(0)),
    ];
    stage
}

/// 一次导入的读数（`import_usda` 的返回值；面板状态行与测试按它断言）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportReport {
    /// 舞台节点数（`stage.nodes`）。
    pub nodes: usize,
    /// 网格池大小（`stage.meshes`）。
    pub meshes: usize,
    /// 材质池大小（`stage.materials`）。
    pub materials: usize,
    /// 贴图池大小（`stage.textures`）。
    pub textures: usize,
    /// 相机池大小（`stage.cameras`）。
    pub cameras: usize,
    /// 全部网格的三角形总数（重建后的渲染网格）。
    pub triangles: u64,
}

impl ImportReport {
    /// 一行读数：面板 / 日志共用一份文字。
    pub fn summary(&self) -> String {
        format!(
            "{} 个 prim · {} 个 Mesh · {} 份材质 · {} 张贴图 · {} 台相机 · {} 个三角形",
            self.nodes, self.meshes, self.materials, self.textures, self.cameras, self.triangles
        )
    }
}

/// USD 规范小案例的场景：一份 `Stage` 真值 + 全从它派生的渲染缓存 + 三个段（灯 / 机位 / 天空）。
pub struct DemoScene {
    /// 场景唯一真值：USD 舞台（§13）。
    stage: Stage,
    /// 按 `MeshId` 下标：`stage.meshes` 摊成的渲染网格（`Item.mesh` 只借 `MeshView`）。
    meshes: Vec<Mesh>,
    /// 按 `TextureId` 下标：`stage.textures` 的线性贴图（`Image::sample` 行序 = V=0 在前）。
    textures: Vec<TextureImage>,
    /// 按 `MaterialId` 下标：`stage.materials` 折出来的 `00_model::Material`（接入点③）。
    materials: Vec<Material>,
    /// 机位与视窗操作：由相机段（`02_camera::Rig`）持有并操作，本文件不自己拼 eye / target。
    pub rig: Rig,
    /// 灯光插件：太阳 / 大气 / 环境光的**唯一**装配点（`01_light`，接入点①）。
    light: Lighting,
    /// 灯 / 天光 / 环境光的真值容器（`Lighting::apply` 写进来；`sky()` 从这里读两色）。
    world: World,
    /// 资源缺失备忘（如贴图找不到）；正常为 `None`，`shell::start` 会把它打一句出来。
    note: Option<String>,
}

impl DemoScene {
    /// 场景的唯一起点：贴图 → 舞台 → 派生缓存 → 机位 → 灯与天光。
    pub fn new() -> Self {
        // 1) 贴图：PNG → USD `ImageRef`（V=0 在前），立方体一张 logo、小球一张 horse。
        // 缺图不 panic：哪张缺就只让那份材质退化成纯色，另一张与舞台照常。
        let (cube_image, sphere_image, note) = {
            let mut notes: Vec<String> = Vec::new();
            let cube = load_texture(CUBE_TEXTURE_ASSET).map_err(|e| notes.push(e)).ok();
            let sphere = load_texture(SPHERE_TEXTURE_ASSET).map_err(|e| notes.push(e)).ok();
            let note = (!notes.is_empty()).then(|| notes.join("；"));
            (cube, sphere, note)
        };

        // ⚠⚠ 接入点①·灯与天光：全仓唯一的装配点是 `01_light::Lighting`，案例只有使用权。
        // ⚠⚠ 只准这样接：`Lighting::new()` → `clear_lamps()`（清示例灯）→ `set_sky_light(daylight(仰角, 方位))`
        // ⚠⚠   → `set_sky_on(true)` → `apply(&mut scene)`（即 `refresh()`）。五步就是全部。
        // ⚠⚠ 不许：自己 `SkyLight::from_sun_angles(..)` 再补 `drive_sun`，或往 `scene.lights` 里 push。
        // ⚠⚠ 后果：每多一个案例就多一份「开场天空」，默认白天散成 N 处，改角度要改 N 个文件。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §七（太阳只由曲线写）+ `00_必读/11`（一个数字一个 setter）。
        let mut light = Lighting::new();
        light.clear_lamps();
        light.set_sky_light(light::daylight(SUN_ELEVATION_DEG, SUN_AZIMUTH_DEG));
        light.set_sky_on(true);

        // 2) 场景真值：整份 USD 舞台（几何 / 材质 / 贴图 / 相机 / 出图）。
        let stage = build_stage(cube_image, sphere_image);

        // 3) 派生缓存：全部按池下标对齐，只从 `stage` 派生，不另存真值（§15）。
        // 贴图也按 `stage.textures` 顺序派生（`assemble::texture_of`，与导入同一条路）——池下标 = 贴图下标。
        let meshes: Vec<Mesh> = stage.meshes.iter().map(geom23_3d::render::assemble::mesh_of).collect();
        let textures: Vec<TextureImage> = stage.textures.iter().map(geom23_3d::render::assemble::texture_of).collect();
        let materials: Vec<Material> = stage.materials.iter().map(|a| Material::from_surface(a.surface.clone(), 0.0)).collect();

        let mut scene = Self {
            stage,
            meshes,
            textures,
            materials,
            // ⚠⚠ 接入点②·机位：`02_camera::Rig` 是唯一一份导航、限位与方向。
            // ⚠⚠ 只准这样接：给 `Rig::new(枢轴, 距离, yaw, pitch, 限位)`，其余全问 `Rig`。
            // ⚠⚠ 不许：本文件自带 `yaw / pitch / distance` 三件套，或在壳里再夹一次限位。
            // ⚠⚠ 后果：两份机位 = 「面板说 ±85°，画面还能翻过去」；方向与手感也各走一套。
            // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §7.11（视窗操作归相机段一份）+ `00_必读/11`。
            rig: Rig::new(
                Vec3::new(0.0, 0.0, 0.46),
                3.4,
                -58.0,
                22.0,
                geom23_3d::camera::controller::OrbitLimits::new(85.0_f32.to_radians(), 1.2, 12.0),
            ),
            light,
            // 起手先给一份空场景：灯 / 天光 / 环境光下面 `refresh()` 一次写完，这里不预填假值。
            world: World::empty(),
            note,
        };
        // 灯 / 天光 / 环境光一次写完（`Lighting::apply` 幂等，改完参数再调一次即可）。
        scene.refresh();
        // 舞台的相机节点位姿 / 镜头 / 出图分辨率与起手机位对齐（Rig → 文档，单向）。
        scene.sync_document(START_SIZE);
        scene
    }

    /// 把 `Rig` 的当前机位 / 视口尺寸写进舞台文档（**单向**：Rig → 舞台，`evaluate` 不回写）。
    ///
    /// 干什么：`/World/Cameras/Cam` 的 `xformOpOrder` 写成 `translate + orient`（USD 相机局部轴：
    /// 视线 −Z、上 +Y、右 +X，§11）；镜头焦距由 `Rig` 的 fov 反算、片基按视口宽高比；
    /// `stage.render.resolution` 写成当前视口像素（宽高比的唯一来源，§12 / §11.2）。
    fn sync_document(&mut self, size: (u32, u32)) {
        let (w, h) = (size.0.max(1), size.1.max(1));
        let aspect = w as f32 / h as f32;
        let shot: Shot = self.rig.shot();

        // 正交基：局部 +Z = 视线反向（`eye − target`）、+X = up × Z、+Y = Z × X。
        let back = (shot.eye - shot.target).normalized_or_zero();
        let right = shot.up.cross(back).normalized_or_zero();
        let up = back.cross(right);
        let world = Mat4::from_cols(
            [right.x, right.y, right.z, 0.0],
            [up.x, up.y, up.z, 0.0],
            [back.x, back.y, back.z, 0.0],
            [shot.eye.x, shot.eye.y, shot.eye.z, 1.0],
        );
        let (t, q, _scale) = world.decompose();
        let xform = Xform::from_ops(vec![
            XformOp::translate(t),
            // USD `quatf` 顺序 `(w, x, y, z)`，与 `Quat` 字段顺序不同，这里显式按 USD 序排。
            XformOp::Orient(Animated::Const([q.w, q.x, q.y, q.z])),
        ]);
        for node in &mut self.stage.nodes {
            if matches!(node.payload, NodeKind::Camera(_)) {
                node.xform = xform.clone();
            }
        }

        let fov_y = self.rig.fov_y_deg().to_radians();
        if let Some(cam) = self.stage.cameras.first_mut() {
            cam.lens = Lens {
                focal_length: Lens::focal_from_fov_y(V_APERTURE, fov_y),
                h_aperture: V_APERTURE * aspect,
                v_aperture: V_APERTURE,
                h_offset: 0.0,
                v_offset: 0.0,
            };
        }
        self.stage.render.resolution = (w, h);
    }

    /// 把当前舞台写成 `.usda`：先把 `Rig` 的机位 / 视口写进文档（`sync_document`），
    /// 再走 `usd_io::file::save`（单层单文件、确定性输出）。返回写出字节数。
    pub fn export_usda(&mut self, path: &Path, size: (u32, u32)) -> Result<usize, String> {
        self.sync_document(size);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("建目录 {} 失败：{e}", parent.display()))?;
            }
        }
        let saved = geom23_usd_io::file::save(path, &self.stage, None)
            .map_err(|e| format!("写 {} 失败：{e}", path.display()))?;
        Ok(saved.bytes)
    }

    /// 导入 `.usda`：`file::load` 读回舞台真值，再按**与建场景同一条派生路**重建
    /// 网格 / 贴图 / 材质三份缓存（`assemble::mesh_of` / `assemble::texture_of` / `Material::from_surface`）。
    ///
    /// **先建后换**：任何一步不成立（读不了 / 未过校验 / 非拓扑序 / 网格或贴图坏）都返回 `Err`，
    /// 旧场景一个字段都不动——导入失败不许把正在看的画面弄没。
    ///
    /// 边界：只换「舞台说了算」的那部分（几何 / 材质 / 贴图 / 节点与相机 prim / 出图设置）。
    /// 灯与天光仍归 `01_light::Lighting`，机位导航仍归 `02_camera::Rig`：文档里的灯 / 相机 prim
    /// 原样留在 `stage` 里（再导出时照写），但不改这两段的状态。
    pub fn import_usda(&mut self, path: &Path) -> Result<ImportReport, String> {
        let loaded = geom23_usd_io::file::load(path, &Limits::DEFAULT)
            .map_err(|e| format!("读 {} 失败：{e}", path.display()))?;
        let mut stage = loaded.stage;

        // 贴图资产**就地补像素**：`.usda` 只记路径、不带像素（§8.4.2），`usda::import` 造出来的是
        // 0×0 空图，直接用会得到一张 1×1 纯黑图（立方体和小球一起变黑）。
        for (i, asset) in stage.textures.iter_mut().enumerate() {
            if asset.image.width == 0 || asset.image.height == 0 {
                match load_texture_for(path, asset.path.as_str()) {
                    Some(image) => asset.image = image,
                    None => {
                        // 补不上（文件不在旁边）：放一张 1×1 **白**占位 —— 下标必须占住，
                        // 而白色至少不像「贴图丢了变黑块」。整次导入**不失败**：一份文档里
                        // 缺一张图，不该把整份文档都丢掉。
                        let _ = i;
                        asset.image = ImageRef::new(1, 1, vec![255, 255, 255, 255]);
                    }
                }
            }
        }

        // 校验 + 派生 + 换进 `self`：与「obj / glTF / FBX 装进舞台」走同一处（`adopt_stage`）。
        self.adopt_stage(stage)
    }

    /// 接管一份舞台：校验 → 按**与建场景同一条派生路**重建三份缓存 → 全部成立才换进 `self`。
    ///
    /// **唯一一份「舞台 → 运行态」**：`.usda` 读回来的、obj / glTF / FBX 装配出来的，都从这里进场景。
    ///
    /// **先建后换**：任何一步不成立（未过校验 / 非拓扑序 / 网格或贴图坏）都返回 `Err`，
    /// 旧场景一个字段都不动——导入失败不许把正在看的画面弄没。
    pub(crate) fn adopt_stage(&mut self, stage: Stage) -> Result<ImportReport, String> {
        let mut diags = Diagnostics::default();
        if !stage.validate(&mut diags) {
            let first = diags
                .items()
                .iter()
                .find(|d| d.severity == Severity::Fatal)
                .or_else(|| diags.items().first())
                .map(|d| d.code)
                .unwrap_or("usd.err.validate");
            return Err(format!("舞台未通过校验（{}；共 {} 条诊断）", first, diags.len()));
        }
        if !stage.is_topo_ordered() {
            return Err("节点表不是拓扑序（parent < self）".to_owned());
        }

        // 贴图池**与 `stage.textures` 严格同下标**（`TextureId` 按下标索引）：少一个就全错位。
        let mut textures: Vec<TextureImage> = Vec::with_capacity(stage.textures.len());
        for (i, asset) in stage.textures.iter().enumerate() {
            if !asset.image.is_valid() {
                return Err(format!(
                    "第 {} 张贴图无效：像素数与 {}×{} 不符",
                    i, asset.image.width, asset.image.height
                ));
            }
            textures.push(geom23_3d::render::assemble::texture_of(asset));
        }
        let meshes: Vec<Mesh> = stage.meshes.iter().map(geom23_3d::render::assemble::mesh_of).collect();
        let materials: Vec<Material> = stage.materials.iter().map(|a| Material::from_surface(a.surface.clone(), 0.0)).collect();
        for (i, asset) in stage.meshes.iter().enumerate() {
            let indices = &asset.topology.face_vertex_indices;
            if indices.len() % 3 != 0 {
                return Err(format!("第 {} 个网格的面索引数 {} 不是 3 的倍数", i, indices.len()));
            }
            let points = meshes.get(i).map_or(0, |m| m.vertices().len());
            if points == 0 || indices.iter().any(|&v| v as usize >= points) {
                return Err(format!("第 {} 个网格无效：空点表或面索引越界", i));
            }
        }

        let triangles: u64 = meshes.iter().map(|m| m.triangle_count() as u64).sum();
        let report = ImportReport {
            nodes: stage.nodes.len(),
            meshes: meshes.len(),
            materials: materials.len(),
            textures: textures.len(),
            cameras: stage.cameras.len(),
            triangles,
        };
        self.stage = stage;
        self.meshes = meshes;
        self.textures = textures;
        self.materials = materials;
        // 导入的文档自带贴图（或本来就无贴图）：旧的「缺图备忘」不再成立。
        self.note = None;
        Ok(report)
    }

    /// 场景舞台（只读）：壳打印读数、测试核对规范不变量用。
    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// 派生缓存里的网格（下标 = 舞台网格池下标）：导出到 obj / glTF / FBX 时取顶点用。
    ///
    /// **不是第二份真值**：这份缓存本身就从 `stage.meshes` 派生（`assemble::mesh_of`），
    /// 这里只是把已经算好的那份借出来，避免导出时再派生一遍。
    pub fn derived_mesh(&self, id: MeshId) -> Option<&Mesh> {
        self.meshes.get(id.index())
    }

    /// 贴图 / 资源缺失的备忘（`None` = 都接上了）。
    pub fn resource_note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// 本轮要画的实例：从 `Stage::evaluate` 派生的 `DrawScene` 折出来（§15 / §16）。
    ///
    /// 本文件**不另列对象表**：画哪些 Mesh、世界矩阵是什么、绑了哪份材质，全由舞台求值说了算。
    pub fn items(&self) -> Vec<Item<'_>> {
        let mut diags = Diagnostics::default();
        let Some(derived) = self.stage.evaluate(0.0, &mut diags) else {
            return Vec::new();
        };
        derived
            .draws
            .iter()
            .filter_map(|draw| self.item_of(draw))
            .collect()
    }

    /// 一条绘制项 → 一个 `Item`。
    fn item_of<'a>(&'a self, draw: &geom23_usd::DrawItem) -> Option<Item<'a>> {
        let mesh = self.meshes.get(draw.mesh.index())?;
        let mid = draw.material?;
        let material = self.materials.get(mid.index())?;
        let usd_material = self.stage.materials.get(mid.index())?;
        // 贴图通路：材质图里 `diffuseColor = Source::Tex { texture, .. }` → 取那张 USD 贴图对应的线性贴图。
        // 没有贴地图（纯常量材质）时 `texture = None`，渲染器走无贴图的基色通路。
        let texture = match &usd_material.surface.diffuse_color {
            Source::Tex { texture, .. } => self.textures.get(texture.index()),
            _ => None,
        };
        // ⚠⚠ 接入点③·材质：材质真值是 USD `UsdPreviewSurface`（`Material::surface()`）；
        // ⚠⚠ → 渲染器字段只走 `diffuse_color()` 与 `render_surface()` 这一个转换点。
        // ⚠⚠ 不许：这里另写 `SurfaceParams::new(metallic, roughness)`，或在壳里再乘一次系数。
        // ⚠⚠ 后果：同一份材质两条折算路，面板调完画面不跟——那就是第二个假旋钮。
        // ⚠⚠ 依据：`00_scene/00_model`（`render_surface()` 唯一出口）+ `00_必读/11`。
        Some(Item {
            mesh: mesh.view(),
            model: draw.world,
            base: material.diffuse_color(),
            surface: material.render_surface(),
            texture,
            // 贴图已经是基色本身，不再预乘常数因子（要染色走 USD 图里的 `Source::Mul`）。
            tint: TINT_NO_FACTOR,
        })
    }

    /// 机位：交相机段持有并操作（世界 `+Z` 恒为 up，§27.1）。
    pub fn camera(&self, aspect: f32) -> Camera {
        self.rig.camera(aspect)
    }

    /// 静态机位快照：导出 / 测试要的是「这一刻的机位」，不带导航状态。
    pub fn shot(&self) -> Shot {
        self.rig.shot()
    }

    /// 场景灯表（整表原值）：交给渲染器前走 `Lighting::fold`（折算只有一处）。
    pub fn lights(&self) -> &[Light] {
        &self.world.lights
    }

    /// 折算后的灯表（渲染器直接吃的那一份）。
    pub fn folded_lights(&self) -> Vec<Light> {
        Lighting::fold(self.lights())
    }

    /// 天空模型（接入点④，见下）。
    pub fn sky(&self) -> Sky {
        // ⚠⚠ 接入点④·天空：天空与背景的唯一模型是 `00_scene/04_sky::Sky`，只从 `world.sky` 派生。
        // ⚠⚠ 只准这样接：`Sky::of(&self.world, light::SKY_TINT_NEUTRAL)` → `.gradient()` / `.tint()` / `.sample(dir)`。
        // ⚠⚠ 不许：在案例里拆 `world.sky.zenith / horizon` 拼数组，也不许自己写一条天空插值曲线。
        // ⚠⚠ 后果：背景色与环境光方向色各算一份，画面与 `plan` 对不上（`04_sky` 也就白建了）。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §七 + `03_geom23_demo/00_scene/04_sky/mod.rs`。
        Sky::of(&self.world, light::SKY_TINT_NEUTRAL)
    }

    /// 天空环境开没开（`Plan.skylight` 直接读它：关掉就真的不铺，不是「铺了但调暗」）。
    pub fn sky_on(&self) -> bool {
        self.light.sky_on()
    }

    /// 全精度总面数（舞台网格池里所有网格之和；读数与测试共用）。
    pub fn total_triangles(&self) -> u64 {
        self.meshes.iter().map(|m| m.triangle_count() as u64).sum()
    }

    /// 舞台里有几个 Mesh 节点（读数卡的「模型数量」）。
    pub fn model_count(&self) -> usize {
        self.stage
            .nodes
            .iter()
            .filter(|n| matches!(n.payload, NodeKind::Mesh(_)))
            .count()
    }

    /// 拼一张 `Plan`：**唯一**一处把场景真值摊进渲染器字段的地方（壳与测试都调它）。
    ///
    /// 只做转手：不乘系数、不筛灯、不改任何值；`sky` / `sky_tint` / `skylight` 三样都从
    /// [`DemoScene::sky`] 与 `Lighting::sky_on()` 读，不另造包装。
    pub fn plan<'a>(
        &'a self,
        items: &'a [Item<'a>],
        lights: &'a [Light],
        cam: &'a Camera,
        size: (u32, u32),
    ) -> Plan<'a> {
        let sky = self.sky();
        // ⚠⚠ 接入点⑥·Plan：`Plan` 的字段形状归 `01_renderer`（`viewport::Plan`），案例只**填**不**改**。
        // ⚠⚠ 只准这样接：`DemoScene::plan(&items, &lights, &cam, (vw, vh))` 一个出口。
        // ⚠⚠ 不许：在壳里再手搓一份 `Plan`，也不许改字段含义去凑某台渲染器的口味。
        // ⚠⚠ 后果：拼装点变成两处，换渲染器时一边新一边旧，「改了 A 台、B 台不认」。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §7.3 条 3（装配点唯一）+ `00_必读/11`。
        Plan {
            cam,
            render: size,
            view: None,
            viewport: size,
            items,
            // 背景梯度与环境方向色都来自 `04_sky::Sky`（形状转换归 `SkyGradient::tint()`）。
            sky: sky.gradient(),
            sky_tint: Some(sky.tint()),
            // 天空铺不铺读场景真值：关掉天空还铺一层，就是第二个假旋钮。
            skylight: self.sky_on(),
            lights,
            cull: None,
            // 本案例不接把手层（`07_handle`）：终图只有场景，没有编辑期标注。
            handles: None,
            handles_on_top: true,
        }
    }

    /// 按当前 `Lighting` 重算三层并写回场景（改完灯 / 天空参数要生效就调这里）。
    ///
    /// `apply` 的返回值是本帧求值快照；案例**不存**它——要读数就 `light.frame()` 现算，
    /// 存成字段只会多一份和 `world` 走岔的状态。
    pub fn refresh(&mut self) {
        let _ = self.light.apply(&mut self.world);
    }
}

impl Default for DemoScene {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_dcc::DccAdapter;
    use geom23_render::sky::SkyGradient;
    use geom23_usd::Limits;

    /// 测试用的临时落点：系统临时目录在部分机器上不可写（PermissionDenied），
    /// 统一落在案例目录下的 `_tmp/`（与 `.gitignore` 里的 `/_tmp/` 对应）。
    fn tmp_dir() -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("_tmp");
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    #[test]
    fn stage_follows_the_usd_stage_rules() {
        let scene = DemoScene::new();
        let stage = scene.stage();
        let mut diags = Diagnostics::default();

        assert!(stage.validate(&mut diags), "舞台必须过 J1 / J2 / J16 / 池下标校验");
        assert!(stage.is_topo_ordered(), "nodes 必须拓扑序（parent < self）");
        assert_eq!(stage.meta.up.usd_token(), "Z", "upAxis 恒为 Z（§27.1）");
        assert_eq!(stage.meta.meters_per_unit, 1.0, "metersPerUnit 恒为 1.0（§3）");
        assert_eq!(stage.meta.default_prim.as_str(), "/World", "defaultPrim 恒为 /World（§13）");
        assert_eq!(stage.nodes[0].path.as_str(), "/World");
        assert!(stage.nodes[0].parent.is_none(), "根节点没有父");
    }

    #[test]
    fn each_mesh_prim_has_its_own_textured_preview_surface() {
        let scene = DemoScene::new();
        let stage = scene.stage();

        assert_eq!(stage.meshes.len(), 2, "立方体 + 小球各一份网格资产");
        assert_eq!(stage.materials.len(), 2, "立方体绑 Mat_Logo、小球绑 Mat_Horse");
        assert_eq!(stage.textures.len(), 2, "两张贴图都要在：缺图会退化成纯色材质");

        let mesh_nodes: Vec<&Node> = stage
            .nodes
            .iter()
            .filter(|n| matches!(n.payload, NodeKind::Mesh(_)))
            .collect();
        assert_eq!(mesh_nodes.len(), 2);
        for node in &mesh_nodes {
            assert_eq!(node.bindings.len(), 1, "每个 Mesh 只绑一份材质（§9）");
            assert_eq!(node.bindings[0].purpose, Purpose::Default);
        }
        // 绑定按 prim 名字对号：Cube → Mat_Logo(0)，Sphere → Mat_Horse(1)。
        let bound = |prim: &str| {
            mesh_nodes
                .iter()
                .find(|n| n.path.as_str() == prim)
                .map(|n| n.bindings[0].material)
                .unwrap_or_else(|| panic!("缺 {prim}"))
        };
        assert_eq!(bound("/World/Assets/Cube"), MaterialId(0));
        assert_eq!(bound("/World/Assets/Sphere"), MaterialId(1));

        for (i, (mat_name, tex_id)) in [
            ("/World/Looks/Mat_Logo", TextureId(0)),
            ("/World/Looks/Mat_Horse", TextureId(1)),
        ]
        .into_iter()
        .enumerate()
        {
            let mat = &stage.materials[i];
            assert_eq!(mat.path.as_str(), mat_name);
            match &mat.surface.diffuse_color {
                Source::Tex {
                    texture,
                    uv,
                    channel,
                    space,
                } => {
                    assert_eq!(*texture, tex_id, "{mat_name} 要指自己那张贴图");
                    assert_eq!(*channel, Channel::Rgb);
                    assert_eq!(*space, ColorSpace::Srgb, "基色贴图按 sRGB 解码（§2）");
                    assert_eq!(*uv, UvTransform::default(), "恒等 UV：第 0 套 st、不平铺");
                }
                other => panic!("{mat_name} 的 diffuseColor 必须是贴图图，实际 {other:?}"),
            }
            assert_eq!(mat.surface.metallic.const_scalar(), Some(MATERIAL_METALLIC));
            assert_eq!(mat.surface.roughness.const_scalar(), Some(MATERIAL_ROUGHNESS));
            assert!(mat.surface.validate(32, 4096), "图深度 / 节点数在 J13 上限内");
        }

        // 贴图池：0 = 立方体的 logotexture.png（1024×1024），1 = 小球的 horse.png（1045×1583）。
        for (tex, name, (w, h)) in [
            (&stage.textures[0], "logotexture.png", (1024u32, 1024u32)),
            (&stage.textures[1], "horse.png", (1045, 1583)),
        ] {
            assert!(tex.path.as_str().ends_with(name), "{} 应指向 {name}", tex.path.as_str());
            assert!(tex.path.is_valid_relative(), "资产路径必须是相对层路径（§24）");
            assert_eq!(tex.space, ColorSpace::Srgb);
            assert!(tex.image.is_valid(), "像素数 = 宽 × 高 × 4");
            assert_eq!((tex.image.width, tex.image.height), (w, h));
        }

        let mut diags = Diagnostics::default();
        for node in &mesh_nodes {
            if let NodeKind::Mesh(id) = node.payload {
                let asset = &stage.meshes[id.index()];
                for name in ["points", "normals", "st"] {
                    assert!(asset.primvar(name).is_some(), "{} 缺 primvar {name}", node.path.as_str());
                }
                assert!(asset.validate(&mut diags), "{} 必须过 J3 / J4 / J5 / J9", node.path.as_str());
            }
        }
    }

    #[test]
    fn evaluation_derives_two_textured_items() {
        let scene = DemoScene::new();
        let mut diags = Diagnostics::default();
        let derived = scene.stage().evaluate(0.0, &mut diags).expect("求值成功");

        assert_eq!(derived.draws.len(), 2, "两个 Mesh prim 各一条绘制项（§16）");
        assert!(
            derived.draws.iter().all(|d| d.surface.is_none()),
            "贴图材质的 `diffuseColor` 不是常量，无贴图快路径不命中（§8.4.4）"
        );

        let items = scene.items();
        assert_eq!(items.len(), 2, "渲染清单只由舞台求值派生");
        for item in &items {
            assert!(item.texture.is_some(), "两条绘制项都带基色贴图");
            assert!(!item.mesh.uvs.is_empty(), "渲染网格要带 UV（贴图通路吃它）");
            assert_eq!(item.tint, TINT_NO_FACTOR);
            assert_eq!(
                item.base,
                geom23_core::math::Color::WHITE,
                "基色因子走 `Material::diffuse_color()`"
            );
            assert_eq!(item.surface.metallic, MATERIAL_METALLIC);
            assert_eq!(item.surface.roughness, MATERIAL_ROUGHNESS);
        }
        // 两张贴图各归各的 Mesh：立方体 1024×1024、小球 1045×1583（不是同一张贴图）。
        let mut dims: Vec<(usize, usize)> = items
            .iter()
            .map(|item| {
                let tex = item.texture.expect("两条都该带贴图");
                (tex.w, tex.h)
            })
            .collect();
        dims.sort_unstable();
        assert_eq!(dims, vec![(1024, 1024), (1045, 1583)], "立方体与小球各用自己那张贴图");
        // 12（立方体）+ 2 × 24 × (16 − 1)（经纬球）
        assert_eq!(scene.total_triangles(), 12 + 2 * 24 * 15);
        assert_eq!(scene.model_count(), 2);
    }

    #[test]
    fn camera_prim_uses_usd_axes_and_the_rig_fov() {
        let mut scene = DemoScene::new();
        scene.sync_document(START_SIZE);
        let stage = scene.stage();
        let shot = scene.shot();

        let cam_node = stage
            .nodes
            .iter()
            .find(|n| matches!(n.payload, NodeKind::Camera(_)))
            .expect("舞台里要有相机节点");
        assert_eq!(cam_node.path.as_str(), "/World/Cameras/Cam");
        let world = cam_node.xform.matrix();
        let forward = world.transform_dir3(Vec3::new(0.0, 0.0, -1.0)).normalized_or_zero();
        let want = (shot.target - shot.eye).normalized_or_zero();
        assert!(forward.dot(want) > 0.999, "相机局部 −Z 就是视线（§11）：{forward:?} vs {want:?}");
        let up = world.transform_dir3(Vec3::Y).normalized_or_zero();
        assert!(up.z > 0.0, "相机局部 +Y 朝上（±Z 世界 up）：{up:?}");

        let cam = &stage.cameras[0];
        assert!((cam.lens.fov_y_rad() - scene.rig.fov_y_deg().to_radians()).abs() < 1e-4);
        let aspect = stage.render.aspect();
        assert!(
            (cam.lens.h_aperture / cam.lens.v_aperture - aspect).abs() < 1e-4,
            "片基比例与 resolution 一致（§11.2 不该裁切）"
        );
        assert_eq!(stage.render.camera, Some(CameraId(0)), "§12：出图设置指向这台相机");

        let mut diags = Diagnostics::default();
        let _ = stage.evaluate(0.0, &mut diags);
        assert!(!diags.has_code("usd.warn.aspect.mismatch"));
    }

    /// 端到端闭环（§11.1）：rig 焦距是镜头真值 → `sync_document` 写进舞台 USD
    /// 相机 → 渲染相机走 `rig.camera(aspect)` 时吃回同一份焦距/片基，
    /// FOV 与手算公式一致。不是两边各自折算一遍凑巧相等。
    #[test]
    fn rig_focal_length_flows_to_stage_and_render_camera() {
        let mut scene = DemoScene::new();
        let aspect = START_SIZE.0 as f32 / START_SIZE.1 as f32;

        // 把 rig 焦距设成 35mm（垂直片基仍是 USD 默认 15.29）。
        scene.rig.set_focal_length(35.0);
        scene.sync_document(START_SIZE);

        // 舞台相机：sync_document 由 rig 的 fov 反算焦距写进 `Lens`，应回到 35。
        let stage_cam = &scene.stage().cameras[0];
        assert!(
            (stage_cam.lens.focal_length - 35.0).abs() < 1e-4,
            "舞台相机焦距={}，应为 35mm",
            stage_cam.lens.focal_length
        );
        assert!(
            (stage_cam.lens.v_aperture - V_APERTURE).abs() < 1e-4,
            "sync 不许改垂直片基：{}",
            stage_cam.lens.v_aperture
        );

        // 渲染相机：`DemoScene::camera` → `rig.camera(aspect)` 那条路，
        // 焦距/片基由 rig 盖回，FOV 等于手算 2·atan(15.29/(2·35))。
        let render_cam = scene.camera(aspect);
        let expected_fov = 2.0 * (V_APERTURE / (2.0 * 35.0)).atan();
        assert!(
            (render_cam.fov_y_rad() - expected_fov).abs() < 1e-4,
            "渲染相机 fov={}，手算={expected_fov}",
            render_cam.fov_y_rad()
        );
        assert!(
            (render_cam.lens().focal_length - 35.0).abs() < 1e-4,
            "渲染相机焦距={}，应为 35mm",
            render_cam.lens().focal_length
        );
        assert!(
            (render_cam.lens().v_aperture - V_APERTURE).abs() < 1e-4,
            "渲染相机垂直片基={}，应为 {V_APERTURE}",
            render_cam.lens().v_aperture
        );
        // 投影矩阵 m11 与手算 fov 一致。
        let m11 = render_cam.projection().cols[1][1];
        assert!(
            (m11 - 1.0 / (expected_fov * 0.5).tan()).abs() < 1e-5,
            "渲染投影 m11={m11}"
        );
    }

    #[test]
    fn usda_export_roundtrips_through_the_usd_io_reader() {
        let mut scene = DemoScene::new();
        let out = tmp_dir().join(format!("geom23_demo_usd_{}.usda", std::process::id()));
        let bytes = scene.export_usda(&out, START_SIZE).expect("写 usda 成功");
        assert!(bytes > 0);

        let text = std::fs::read_to_string(&out).expect("读回 usda 文本");
        for needle in [
            "#usda 1.0",
            "upAxis = \"Z\"",
            "metersPerUnit = 1",
            "def Mesh",
            "UsdPreviewSurface",
            "UsdUVTexture",
            "asset inputs:file = @example/assets/logotexture.png@",
            "asset inputs:file = @example/assets/horse.png@",
            "primvars:st",
            "rel material:binding",
            "def Camera",
        ] {
            assert!(text.contains(needle), "导出的 .usda 缺 `{needle}`");
        }

        let loaded = geom23_usd_io::file::load(&out, &Limits::DEFAULT).expect("usd_io 读回");
        assert_eq!(loaded.stage.nodes.len(), scene.stage().nodes.len());
        assert_eq!(loaded.stage.meshes.len(), 2);
        assert_eq!(loaded.stage.materials.len(), 2);
        assert_eq!(loaded.stage.textures.len(), 2);
        assert_eq!(loaded.stage.cameras.len(), 1);
        assert_eq!(loaded.stage.meta.up.usd_token(), "Z");

        // Blender 口径体检：DCC 适配层（02_geom23_toolkit/dcc）钉住
        // 「绑定元数据 / Shader 输出 / 输入类型」这些会让 Blender 拒绝加载的写法。
        let report = geom23_dcc::blender::Blender
            .validate_usda(&text)
            .expect("Blender 适配器已落地");
        assert!(report.is_ready(), "导出文件过不了 Blender 体检：{:#?}", report.findings);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn import_rebuilds_the_scene_from_the_file() {
        let mut scene = DemoScene::new();
        let out = tmp_dir().join(format!("geom23_demo_usd_import_{}.usda", std::process::id()));
        let _ = std::fs::remove_file(&out);

        // 先导出，改文件里的一个常数（Mat_Logo 的 metallic 0 → 0.8），再导入：
        // 舞台真值必须变成文件里的那一份（不是导入后还留着内存里的旧舞台）。
        scene.export_usda(&out, START_SIZE).expect("写 usda 成功");
        let mut edited = geom23_usd_io::file::load(&out, &Limits::DEFAULT).expect("usd_io 读回");
        edited.stage.materials[0].surface.metallic = Source::Const(0.8);
        geom23_usd_io::file::save(&out, &edited.stage, None).expect("改写后的舞台写盘");

        let report = scene.import_usda(&out).expect("导入成功");
        assert_eq!(
            report,
            ImportReport {
                nodes: 8,
                meshes: 2,
                materials: 2,
                textures: 2,
                cameras: 1,
                triangles: 12 + 2 * 24 * 15,
            }
        );
        assert_eq!(scene.stage().materials[0].surface.metallic.const_scalar(), Some(0.8));
        assert_eq!(
            scene.stage().materials[1].surface.metallic.const_scalar(),
            Some(MATERIAL_METALLIC),
            "没改的那份材质保持原值"
        );
        let items = scene.items();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.texture.is_some()), "导入后两张贴图都还在");
        assert_eq!(scene.total_triangles(), 732);
        let _ = std::fs::remove_file(&out);
    }

    /// 导入必须把**贴图像素**带回来：`.usda` 只记路径、不带像素（§8.4.2），
    /// 所以导入时要按资产路径回磁盘补一遍。
    ///
    /// 这条钉的是真 bug：`.usda` 往返一次之后，两张贴图曾变成 1×1 纯黑图 ——
    /// `usda::import` 造的是 0×0 空图，而 `ImageRef::is_valid()` 对空图返回 `true`
    /// （`0 == 0×0×4`），于是空图被当成有效贴图收下，画面上立方体和小球一起变黑。
    #[test]
    fn import_restores_the_texture_pixels_from_the_asset_paths() {
        let mut scene = DemoScene::new();
        let out = tmp_dir().join(format!("geom23_demo_usd_pixels_{}.usda", std::process::id()));
        let _ = std::fs::remove_file(&out);

        // 导入前：两张贴图各有真实尺寸。
        let before: Vec<(usize, usize)> = scene
            .items()
            .iter()
            .map(|i| {
                let t = i.texture.expect("建场景时贴图都在");
                (t.w, t.h)
            })
            .collect();
        assert_eq!(before.len(), 2, "立方体 + 小球各一张");
        assert!(before.iter().all(|(w, h)| *w > 1 && *h > 1), "贴图不是占位图");

        scene.export_usda(&out, START_SIZE).expect("写 usda 成功");
        let report = scene.import_usda(&out).expect("导入成功");
        assert_eq!(report.textures, 2, "两张贴图都还在池里");

        // 导入后：**尺寸必须与导入前逐字相同**（像素补回来了，不是 1×1 黑图）。
        let after: Vec<(usize, usize)> = scene
            .items()
            .iter()
            .map(|i| {
                let t = i.texture.expect("导入后贴图仍在");
                (t.w, t.h)
            })
            .collect();
        assert_eq!(
            after, before,
            "导入往返后贴图尺寸必须一致：丢了像素就会退化成 1×1 黑图"
        );

        // 舞台里的贴图资产也要有像素（导出再导出时不能又变成空图）。
        for (i, asset) in scene.stage().textures.iter().enumerate() {
            assert!(
                asset.image.width > 1 && asset.image.height > 1,
                "第 {i} 张贴图（{}）在舞台里也必须有真实像素",
                asset.path.as_str()
            );
        }
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn a_broken_import_leaves_the_scene_untouched() {
        let mut scene = DemoScene::new();
        let bad = tmp_dir().join(format!("geom23_demo_usd_bad_{}.usda", std::process::id()));
        std::fs::write(&bad, "这不是一份 USD 文档").expect("写坏文件");

        let before = scene.stage().clone();
        assert!(scene.import_usda(&bad).is_err(), "坏文件必须报错");
        assert_eq!(scene.model_count(), 2);
        assert_eq!(scene.total_triangles(), 732);
        assert_eq!(scene.stage().nodes.len(), before.nodes.len());
        assert_eq!(scene.stage().meshes.len(), before.meshes.len());
        assert_eq!(
            scene.stage().materials[0].surface.metallic.const_scalar(),
            Some(MATERIAL_METALLIC),
            "导入失败时旧舞台一个字段都不许动"
        );

        // 文件不存在也只报错、不动场景。
        let missing = tmp_dir().join("geom23_demo_usd_does_not_exist_0000.usda");
        let _ = std::fs::remove_file(&missing);
        assert!(scene.import_usda(&missing).is_err());
        assert_eq!(scene.model_count(), 2);
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn sky_access_point_goes_through_the_sky_section() {
        let scene = DemoScene::new();
        let sky = scene.sky();
        assert_eq!(
            sky.gradient(),
            SkyGradient::from_scene(scene.world.sky(), light::SKY_TINT_NEUTRAL),
            "梯度只能从 world.sky() 经 `04_sky::Sky::of` 派生"
        );
        assert_eq!(sky.tint(), (scene.world.sky().zenith, scene.world.sky().horizon));

        let items = scene.items();
        let lights = scene.folded_lights();
        let cam = scene.camera(START_SIZE.0 as f32 / START_SIZE.1 as f32);
        let plan = scene.plan(&items, &lights, &cam, START_SIZE);
        assert!(plan.skylight, "默认开天光");
        assert_eq!(plan.sky, sky.gradient(), "背景梯度来自 04_sky::Sky");
        assert_eq!(plan.sky_tint, Some(sky.tint()), "环境方向色来自同一份 Sky");
        assert!(plan.handles.is_none(), "本案例不接把手层");
        assert_eq!(plan.lights.len(), lights.len());
        assert_eq!(plan.viewport, START_SIZE);
    }
}
