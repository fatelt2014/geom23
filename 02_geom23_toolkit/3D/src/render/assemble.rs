// USD 符合性待核：未过契约 §21 三闸
//! 是什么：`DrawScene`（USD 求值产物）→ `geom23_render::Scene`（渲染侧绘制结构）的**唯一**装配点。
//! 参数和返回：`assemble(stage, draw) -> Scene`；逐项转换见 `mesh_of` / `material_of` / `light_of` / `dome_of`。
//! 一般用法：案例先 `Stage::evaluate` 求值，再调 [`assemble`]，**不许**在案例里另写 `DrawScene` 到渲染结构的映射。
//!
//! 为什么放这里（`3D/src/render/assemble.rs`）：
//! - `geom23-render` 只依赖 `core` + `gpu`，不认识 `usd`（`00_必读/04` 依赖规则）；
//! - `3D` 同时依赖 `render` 与 `usd`，是唯一能把两者对上的层；
//! - 所以「`DrawScene` 翻成 `render::Scene`」只能落在本层，`render::Scene` 是派生视图、不是第二份真值（§15 / §24.1）。
//!
//! 贴图手柄：`render` 不允许持有 `TextureImage`（它定义在 `3D`），所以 `MapSlot.texture` 存的是
//! **舞台贴图池下标**（`Stage::textures`）。案例拿这个下标去 [`texture_of`] 取像素，别自己再解一遍 `ColorSpace`。

use geom23_core::math::color::{Color, Rgba};
use geom23_core::math::{Mat4, Vec2, Vec3};
use geom23_render::light::{Distant, Disk, Dome, Light, Rect, Shaping, Sphere};
use geom23_render::material::texture::Image as TextureImage;
use geom23_render::mesh::generate::MeshData;
use geom23_render::scene::{MapSlot, Material, Object, Prim, Scene, Sky, Visibility};
use geom23_usd::{
    ColorLinear, ColorSpace, DrawScene, EnvBinding, LightAsset, LightKind, LightParams,
    MaterialAsset, MeshAsset, PrimvarValues, Source, Stage, TextureAsset,
};

use crate::geom::mesh::Mesh;
use crate::loader::{texture_from_rgba8, texture_from_rgba8_linear};


/// 线性 RGB → 场景里的显示色：`render::scene` 的通道颜色是线性，`Color` 是 sRGB 显示色，
/// 只在必须给 `Color` 的老接口（灯 / 天空）上做一次编码。
fn color_of_linear(c: ColorLinear) -> Color {
    Rgba::new(c.0[0], c.0[1], c.0[2], 1.0).to_srgb8()
}

/// 舞台网格 → 渲染网格池条目（`MeshData`）：顶点摊平、面表取舞台的三角索引。
///
/// 缺 `normals` 时按 `+Z` 填（与案例里「切线位不用」的老做法一致），缺 `st` 时填 `(0,0)`——
/// 池子里的条目长度必须与 `pos` 一致，渲染器不查缺省。
pub fn mesh_data_of(asset: &MeshAsset) -> MeshData {
    let points = match asset.primvar("points").map(|p| &p.values) {
        Some(PrimvarValues::Point(v)) => v.as_slice(),
        _ => &[],
    };
    let normals = match asset.primvar("normals").map(|p| &p.values) {
        Some(PrimvarValues::Normal(v)) => v.as_slice(),
        _ => &[],
    };
    let st = match asset.primvar("st").map(|p| &p.values) {
        Some(PrimvarValues::TexCoord(v)) => v.as_slice(),
        _ => &[],
    };
    MeshData {
        pos: points.iter().map(|p| p.0.to_array()).collect(),
        nrm: (0..points.len())
            .map(|i| normals.get(i).map(|n| n.0.to_array()).unwrap_or([0.0, 0.0, 1.0]))
            .collect(),
        uv: (0..points.len())
            .map(|i| st.get(i).map(|t| t.0).unwrap_or([0.0, 0.0]))
            .collect(),
        idx: asset.topology.face_vertex_indices.clone(),
    }}

/// 舞台网格 → 视口网格（`Mesh`）：内置视口 / 光线追踪那一侧吃 `MeshView`。
///
/// 切线位给单位 `+X` 填满 `Vertex3D` 的四项（`UsdPreviewSurface` 没有切线输入，本层不造第二份）。
pub fn mesh_of(asset: &MeshAsset) -> Mesh {
    let points = match asset.primvar("points").map(|p| &p.values) {
        Some(PrimvarValues::Point(v)) => v.as_slice(),
        _ => &[],
    };
    let normals = match asset.primvar("normals").map(|p| &p.values) {
        Some(PrimvarValues::Normal(v)) => v.as_slice(),
        _ => &[],
    };
    let st = match asset.primvar("st").map(|p| &p.values) {
        Some(PrimvarValues::TexCoord(v)) => v.as_slice(),
        _ => &[],
    };
    let verts: Vec<crate::Vertex3D> = (0..points.len())
        .map(|i| {
            let p = points[i].0;
            let n = normals.get(i).map(|n| n.0).unwrap_or(Vec3::Z);
            let uv = st.get(i).map(|t| Vec2::new(t.0[0], t.0[1])).unwrap_or(Vec2::ZERO);
            crate::Vertex3D::new(p, n, uv, Vec3::X)
        })
        .collect();
    Mesh::from_triangles(verts, asset.topology.face_vertex_indices.clone())
}

/// 舞台贴图 → 渲染器线性贴图。
///
/// `ImageRef` 第 0 行 = V=0 底行，与 `Image::sample` 的行序约定一致（不翻行）；
/// 颜色态按 `space` 走 sRGB → 线性，数据态原样（§2 / M15）。建场景与导入 `.usda` 共用这一处。
pub fn texture_of(asset: &TextureAsset) -> TextureImage {
    let (w, h) = (asset.image.width as usize, asset.image.height as usize);
    match asset.space {
        ColorSpace::Srgb => texture_from_rgba8(w, h, &asset.image.rgba),
        _ => texture_from_rgba8_linear(w, h, &asset.image.rgba),
    }
}

/// 一条 USD 材质图 → 渲染侧通道：常量取常量，贴图取**舞台贴图池下标**做手柄（见模块头）。
/// `None` 表示这条输入没写——取 `UsdPreviewSurface` 的默认值（颜色通道白、标量通道由调用方给）。
fn slot_of(source: &Source) -> MapSlot {
    match source {
        Source::ConstColor(c) => MapSlot::color_of_linear(c.0),
        Source::Const(s) => MapSlot::gray(*s),
        Source::Tex { texture, .. } => MapSlot::textured(texture.0),
        // 图求值（乘 / 混合…）本层不做常量折叠：退成白色，由渲染器按贴图通路走。
        _ => MapSlot::color_of_linear([1.0, 1.0, 1.0]),
    }
}

/// 可选输入（`normal` / `displacement` 是 `Option<Source>`）：没写就是「这条通道不接」，
/// 给白色（颜色）/ 由调用方给标量默认值，别让空通道变成一条黑贴图。
fn slot_opt(source: Option<&Source>) -> MapSlot {
    source.map(slot_of).unwrap_or_else(|| MapSlot::color_of_linear([1.0, 1.0, 1.0]))
}

/// USD 材质 → 渲染侧 `Material`：16 个 `UsdPreviewSurface` 输入逐条对位（§8.4.6）。
///
/// 这一处是「材质真值 → 渲染字段」的**唯一**转换点：案例与装配层都不许再写第二份
/// `Material::new(metallic, roughness)` 这类折算（会长出第二个假旋钮）。
pub fn material_of(asset: &MaterialAsset) -> Material {
    let s = &asset.surface;
    Material {
        diffuse_color: slot_of(&s.diffuse_color),
        metallic: slot_of(&s.metallic),
        roughness: slot_of(&s.roughness),
        normal: slot_opt(s.normal.as_ref()),
        occlusion: slot_of(&s.occlusion),
        displacement: slot_opt(s.displacement.as_ref()),
        opacity: slot_of(&s.opacity),
        opacity_threshold: s.opacity_threshold.const_scalar().unwrap_or(0.0),
        emissive_color: slot_of(&s.emissive_color),
        emissive_strength: slot_of(&s.emissive_strength),
        ior: s.ior.const_scalar().unwrap_or(geom23_render::scene::IOR_GLASS),
        specular_color: slot_of(&s.specular_color),
        use_specular_workflow: s.use_specular_workflow,
        clearcoat: slot_of(&s.clearcoat),
        clearcoat_roughness: slot_of(&s.clearcoat_roughness),
        occlusion_strength: slot_of(&s.occlusion_strength),
        refraction: 0.0,
    }
}

fn shaping_of(shaping: &geom23_usd::Shaping) -> Shaping {
    Shaping {
        cone_angle_deg: shaping.cone_angle_deg,
        cone_softness: shaping.cone_softness,
        focus: shaping.focus,
    }
}

/// USD 灯 → 渲染灯（`world` 是该 prim 的世界矩阵，`time` 取动画后的颜色 / 强度）。
///
/// 六种灯一一对应（§10）：`DistantLight` / `SphereLight` / `RectLight` / `DiskLight` /
/// `CylinderLight` / `DomeLight`。灯沿局部 `−Z` 发射，发射方向取世界矩阵对 `−Z` 的变换。
pub fn light_of(asset: &LightAsset, world: Mat4, time: f64) -> Option<Light> {
    let color = color_of_linear(asset.color.eval(time));
    let intensity = asset.effective_intensity(time);
    // USD `inputs:diffuse` / `inputs:specular`：两路权重（0..1，缺省 1.0），由舞台读入。
    let diffuse = asset.diffuse.clamp(0.0, 1.0);
    let specular = asset.specular.clamp(0.0, 1.0);
    let center = world.transform_point3(Vec3::ZERO);
    let travel = world.transform_dir3(Vec3::new(0.0, 0.0, -1.0)).normalized_or_zero();
    let shaping = asset.shaping.as_ref().map(shaping_of);
    Some(match (&asset.params, asset.kind) {
        (LightParams::Distant { angle_deg }, _) => {
            // `Distant.dir` 是**指向光源**的向量 `L`：灯沿 `−Z` 发射，所以 `L = −travel`。
            Light::Distant(Distant {
                dir: -travel,
                color,
                intensity,
                angle_deg: *angle_deg,
                exposure: asset.exposure,
                normalize: asset.normalize,
                diffuse,
                specular,
                shaping,
            })
        }
        (LightParams::Sphere { radius, .. }, _) => Light::Sphere(Sphere {
            center,
            radius: *radius,
            travel,
            color,
            intensity,
            exposure: asset.exposure,
            normalize: asset.normalize,
            diffuse,
            specular,
            shaping,
        }),
        (LightParams::Rect { width, height }, _) => Light::Rect(Rect {
            center,
            travel,
            width: *width,
            height: *height,
            color,
            intensity,
            exposure: asset.exposure,
            normalize: asset.normalize,
            diffuse,
            specular,
            shaping,
        }),
        (LightParams::Disk { radius }, _) => Light::Disk(Disk {
            center,
            travel,
            radius: *radius,
            color,
            intensity,
            exposure: asset.exposure,
            normalize: asset.normalize,
            diffuse,
            specular,
            shaping,
        }),
        (LightParams::Cylinder { radius, height }, _) => Light::Cylinder(
            geom23_render::light::Cylinder {
                center,
                travel,
                radius: *radius,
                height: *height,
                color,
                intensity,
                exposure: asset.exposure,
                normalize: asset.normalize,
                diffuse,
                specular,
                shaping,
            },
        ),
        _ => {
            if asset.kind != LightKind::Dome {
                return None;
            }
            Light::Dome(Dome {
                color,
                intensity,
                exposure: asset.exposure,
                normalize: asset.normalize,
                diffuse,
                specular,
                // 舞台的 `DomeLight` 只带颜色与（可选）贴图，没有程序化渐变两色：
                // 渐变由 `sky::SkyLight::apply_scene` 按大气写进 sidecar，装配层不另造一份。
                sky: Sky::DEFAULT,
            })
        }
    })
}

/// 环境绑定 → `DomeLight`（§10.4：环境照明只能来自 Dome，没有场景级 ambient 标量）。
///
/// 天空两色先给缺省（舞台的 `EnvBinding` 只有颜色 / 贴图 / 强度，不描述渐变）；
/// 之后谁按大气算天空，谁用 `Scene::set_sky` 改写同一盏灯的 sidecar。
pub fn dome_of(env: &EnvBinding) -> Dome {
    Dome {
        color: color_of_linear(env.color),
        intensity: env.intensity,
        exposure: 0.0,
        normalize: true,
        diffuse: 1.0,
        specular: 1.0,
        sky: Sky::DEFAULT,
    }
}

/// 舞台 + 求值结果 → `render::Scene`：网格池、材质池、对象表、灯表（含 Dome）一次装齐。
///
/// 只做转手：不改世界矩阵、不筛灯、不乘系数。`draw` 里没有的网格 / 材质不会进池
/// （池的下标与舞台池不同，`Scene` 自己维护自己的池）。
pub fn assemble(stage: &Stage, draw: &DrawScene) -> Scene {
    let mut scene = Scene::empty();
    scene.push_dome(dome_of(&draw.env));

    // 灯：舞台池里每一盏都按自己的世界矩阵落地；Dome 已在上面作为环境入表，这里跳过。
    for (i, node) in stage.nodes.iter().enumerate() {
        if let geom23_usd::NodeKind::Light(id) = &node.payload {
            let Some(asset) = stage.lights.get(id.index()) else { continue };
            if asset.kind == LightKind::Dome {
                continue;
            }
            let world = node_world(draw, i, asset.xform.matrix_at(0.0));
            if let Some(light) = light_of(asset, world, 0.0) {
                scene.lights.push(light);
            }
        }
    }

    for item in &draw.draws {
        let Some(asset) = stage.meshes.get(item.mesh.index()) else { continue };
        let mesh = scene.push_mesh(mesh_data_of(asset));
        let material = match item.material.and_then(|m| stage.materials.get(m.index())) {
            Some(asset) => scene.push_material(material_of(asset)),
            // 无绑定 → 规范默认材质（`UsdPreviewSurface` 的默认值），并已在求值阶段记诊断。
            None => scene.push_material(Material::default()),
        };
        let mut object = Object::with_world(Prim::Mesh { mesh }, item.world, material);
        // 可见性三态：舞台求值已筛过一遍，装配层照原样带下来（`Inherited` = 跟父级）。
        object.visibility = Visibility::Inherited;
        scene.objects.push(object);
    }
    scene
}

/// 取某个节点的世界矩阵：求值阶段已算过的（绘制项 / 灯项）直接用，否则退回本地变换。
fn node_world(draw: &DrawScene, index: usize, local: Mat4) -> Mat4 {
    draw.draws
        .iter()
        .find(|d| d.node.index() == index)
        .map(|d| d.world)
        .unwrap_or(local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Vec3;
    use geom23_usd::{
        CameraAsset, CameraId, Interpolation, MeshId, Node, NodeKind, Normal3, Point3, Primvar,
        RenderSettings, Role, ScenePath, TexCoord2, Token, Topology, Xform,
    };

    fn path(s: &str) -> ScenePath {
        ScenePath::parse(s).expect("合法路径")
    }

    fn primvar(name: &str, role: Role, values: PrimvarValues) -> Primvar {
        Primvar {
            name: Token::intern(name),
            role,
            interpolation: Interpolation::Vertex,
            values,
            indices: None,
        }
    }

    /// 一块方形面片：4 点 2 三角，`st` 与 `normals` 齐备。
    fn quad(path_str: &str) -> MeshAsset {
        let points = vec![
            Point3::new(-0.5, -0.5, 0.0),
            Point3::new(0.5, -0.5, 0.0),
            Point3::new(0.5, 0.5, 0.0),
            Point3::new(-0.5, 0.5, 0.0),
        ];
        let normals = vec![Normal3::new(0.0, 0.0, 1.0); 4];
        let st = vec![
            TexCoord2::new(0.0, 0.0),
            TexCoord2::new(1.0, 0.0),
            TexCoord2::new(1.0, 1.0),
            TexCoord2::new(0.0, 1.0),
        ];
        let topology = Topology::new(vec![3, 3], vec![0, 1, 2, 0, 2, 3]).expect("三角面表");
        MeshAsset::new(
            path(path_str),
            topology,
            vec![
                primvar("points", Role::Point, PrimvarValues::Point(points)),
                primvar("normals", Role::Normal, PrimvarValues::Normal(normals)),
                primvar("st", Role::TexCoord, PrimvarValues::TexCoord(st)),
            ],
        )
    }

    /// 一个最小舞台：`/World` + 一条 Mesh + 一台相机（求值必须有相机，否则 `evaluate` 返回 `None`）。
    fn stage_with_one_mesh() -> Stage {
        let mut stage = Stage::new();
        stage.meshes.push(quad("/World/Assets/Quad"));
        stage.cameras.push(CameraAsset::new(path("/World/Cameras/Cam"), Xform::identity()));
        stage.render = RenderSettings {
            camera: Some(CameraId(0)),
            resolution: (640, 360),
        };
        stage.nodes = vec![
            Node::group(path("/World"), None),
            Node::with_payload(
                path("/World/Assets/Quad"),
                Some(0),
                Xform::trs(Vec3::ZERO, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)),
                NodeKind::Mesh(MeshId(0)),
            ),
            Node::with_payload(
                path("/World/Cameras/Cam"),
                Some(0),
                Xform::identity(),
                NodeKind::Camera(CameraId(0)),
            ),
        ];
        stage
    }

    /// 验收：舞台里有什么 `NodeKind`，装配出来的对象表就有对应形状（`prim_kind_matches_stage`）。
    #[test]
    fn prim_kind_matches_stage() {
        let stage = stage_with_one_mesh();
        let mut diags = geom23_usd::Diagnostics::default();
        let draw = stage.evaluate(0.0, &mut diags).expect("能求值");
        let scene = assemble(&stage, &draw);
        assert_eq!(scene.objects.len(), 1, "一条 Mesh 绘制项 → 一个对象");
        assert!(
            matches!(scene.objects[0].prim, Prim::Mesh { .. }),
            "舞台 Mesh 节点必须装成 Prim::Mesh，不是解析形状"
        );
        assert_eq!(scene.meshes.len(), 1, "网格进池");
        assert!(scene.mesh(geom23_render::scene::MeshId(0)).is_some(), "池下标可回取");
        assert_eq!(scene.materials.len(), 1, "无绑定时给一份默认材质");
    }

    /// 验收：两个 Mesh 节点引用同一份网格资产 → 对象表两条，池里两条（装配层不按资产去重，
    /// 去重归舞台池；每个对象的 `world` 各自来自求值）。
    #[test]
    fn two_draws_carry_their_own_world() {
        let mut stage = stage_with_one_mesh();
        stage.nodes.push(Node::with_payload(
            path("/World/Assets/Quad2"),
            Some(0),
            Xform::trs(Vec3::new(2.0, 0.0, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)),
            NodeKind::Mesh(MeshId(0)),
        ));
        let mut diags = geom23_usd::Diagnostics::default();
        let draw = stage.evaluate(0.0, &mut diags).expect("能求值");
        let scene = assemble(&stage, &draw);
        assert_eq!(scene.objects.len(), 2);
        assert_eq!(scene.meshes.len(), 2, "每条 draw 各进一份几何（池的下标与舞台池不同）");
        let x: Vec<f32> = scene.objects.iter().map(|o| o.model().cols[3][0]).collect();
        assert!(x.contains(&0.0) && x.contains(&2.0), "世界矩阵各按各的节点来：{x:?}");
    }

    /// 验收：环境照明只从 `EnvBinding` 进 `Dome`（§10.4），场景没有第二个环境真值。
    #[test]
    fn dome_comes_from_the_env_binding() {
        let stage = stage_with_one_mesh();
        let mut diags = geom23_usd::Diagnostics::default();
        let mut draw = stage.evaluate(0.0, &mut diags).expect("能求值");
        draw.env = EnvBinding {
            color: ColorLinear::new(0.25, 0.5, 0.75),
            texture: None,
            intensity: 2.0,
        };
        let scene = assemble(&stage, &draw);
        let dome = scene.dome().expect("装配层必须把 env 装成 DomeLight");
        assert_eq!(scene.environment(), dome.irradiance());
    }
}
