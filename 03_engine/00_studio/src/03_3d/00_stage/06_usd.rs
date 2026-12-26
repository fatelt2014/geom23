// 代码风格鸿蒙化
// USD 涉及：把建好的三维舞台（`Model`）按 USD 标准 schema 落成 `.usda` 文本（UsdGeomMesh /
// UsdGeomXformable / UsdGeomCamera / DistantLight / UsdShade Material + UsdPreviewSurface）。
//! USD 导出：[`to_usda`] 把 [`Model`] 写成 USD 文本；[`write_usda`] 落盘到指定路径（父目录自动建）。
//!
//! 写出口径（对齐 V3 `l1_geom23_usd` 的 schema 读写）：
//! - 舞台元数据 `metersPerUnit = 1`（场景单位就是米，Y 上——`StageMetadata` 默认即 Y 上）；
//! - 根 `/根名`（`Xform`）；网格是 `/根名/网格名`（`Mesh`，`points` / `faceVertexCounts` /
//!   `faceVertexIndices`，`xformOp:translate` 放平移，`rel material:binding` 绑 `/根名/Looks/材质名`）；
//! - 材质是 `/根名/Looks/材质名`（`Material`）+ 子节点 `Preview`（`Shader`，`info:id` 为
//!   `UsdPreviewSurface` 或 `.sdr` 定义 id），`UsdPreviewSurface` 的 14 条输入（`diffuseColor /
//!   emissiveColor / specularColor / useSpecularWorkflow / metallic / roughness / clearcoat /
//!   clearcoatRoughness / opacity / opacityThreshold / ior / occlusion / normal / displacement`）
//!   都写具体值；接了贴图的通道再挂 `UsdUVTexture` 子节点（13 个贴图槽、颜色图 `sRGB`、
//!   数据图 `raw`、法线贴图 `scale=(2,2,2,1) / bias=(-1,-1,-1,0)`），按 USD 口径把
//!   `outputs:rgb` / `outputs:r|g` 接到对应 `inputs:<通道>`；
//! - 灯是 `/根名/灯名`（UsdLux 六种：`DistantLight / SphereLight / RectLight / DiskLight /
//!   CylinderLight / DomeLight`，`inputs:intensity / inputs:color / inputs:exposure / inputs:normalize /
//!   inputs:diffuse / inputs:specular` + 各灯型形状属性 + `inputs:shaping:*` 锥形整形）；
//!   位置灯用矩阵变换朝 `look_at`，`DomeLight` 不吃位姿；

use std::path::Path;

use geom23_contracts::base::Vector3;
use geom23_contracts::camera::{CameraParams, Projection};
use geom23_contracts::fs::FileSystem;
use geom23_contracts::space::AffineTransform;
use geom23_platform::fs::SandboxFs;
use geom23_usd::camera as usd_camera;
use geom23_usd::material as usd_material;
use geom23_usd::mesh_schema::UsdMesh;
use geom23_usd::metadata::StageMetadata;
use geom23_usd::path::parse;
use geom23_usd::stage::{Stage, DEFAULT_VERSION};
use geom23_usd::value::Value;
use geom23_usd::xform::{Xformable, OP_ROTATE_XYZ, OP_TRANSLATE};

use crate::error::StudioError;
use crate::stage::model::{Material, Model};
use crate::stage::types::{Color, LightKind, Vec3, Vec3Ops};

/// 把 USD 层错误折成引擎错误（带「哪一步」）。
fn usd_err(what: &str, error: geom23_usd::error::UsdError) -> StudioError {
    StudioError::new(format!("USD 导出：{what}失败：{error}"))
}

/// 线性色 → USD `color3f` 数组。
fn color3(color: Color) -> [f64; 3] {
    [f64::from(color.r), f64::from(color.g), f64::from(color.b)]
}

/// 贴图通道的 USD 输出口径（对齐 `UsdUVTexture` 规范输出）。
enum TexOut {
    /// 颜色图：`outputs:rgb`（`float3`），贴图文件按 sRGB 解释。
    SrgbRgb,
    /// 数据图按单通道：`outputs:r` / `outputs:g`（`float`），`sourceColorSpace = raw`。
    DataScalar(&'static str),
    /// 法线图：`outputs:rgb`（`float3`），`raw`，`scale=(2,2,2,1)`、`bias=(-1,-1,-1,0)`。
    NormalRgb,
    /// 向量图（置换）：`outputs:rgb`（`float3`），`raw`。
    VectorRgb,
}

/// 一个贴图输入：接到哪个 `UsdPreviewSurface` 输入、来自哪个文件、怎么解释。
struct TexInput<'a> {
    input: &'static str,
    file: &'a str,
    out: TexOut,
}

/// 把 `MaterialTextures` 折成按 UsdPreviewSurface 输入名排好的贴图计划（打包图拆通道路由：
/// `metal_rough` 的 r → metallic、g → roughness；`clearcoat` 的 r → clearcoat、g → clearcoatRoughness；
/// `opacity` 的 r → opacity、g → opacityThreshold）。
fn texture_plan(material: &Material) -> Vec<TexInput<'_>> {
    let textures = material.textures();
    let mut plan: Vec<TexInput<'_>> = Vec::new();
    if let Some(file) = textures.base_color.as_deref() {
        plan.push(TexInput {
            input: "diffuseColor",
            file,
            out: TexOut::SrgbRgb,
        });
    }
    if let Some(file) = textures.emissive.as_deref() {
        plan.push(TexInput {
            input: "emissiveColor",
            file,
            out: TexOut::SrgbRgb,
        });
    }
    if let Some(file) = textures.metal_rough.as_deref() {
        plan.push(TexInput {
            input: "metallic",
            file,
            out: TexOut::DataScalar("r"),
        });
        plan.push(TexInput {
            input: "roughness",
            file,
            out: TexOut::DataScalar("g"),
        });
    } else {
        if let Some(file) = textures.metallic.as_deref() {
            plan.push(TexInput {
                input: "metallic",
                file,
                out: TexOut::DataScalar("r"),
            });
        }
        if let Some(file) = textures.roughness.as_deref() {
            plan.push(TexInput {
                input: "roughness",
                file,
                out: TexOut::DataScalar("r"),
            });
        }
    }
    if let Some(file) = textures.clearcoat.as_deref() {
        plan.push(TexInput {
            input: "clearcoat",
            file,
            out: TexOut::DataScalar("r"),
        });
        plan.push(TexInput {
            input: "clearcoatRoughness",
            file,
            out: TexOut::DataScalar("g"),
        });
    } else if let Some(file) = textures.clearcoat_roughness.as_deref() {
        plan.push(TexInput {
            input: "clearcoatRoughness",
            file,
            out: TexOut::DataScalar("r"),
        });
    }
    if let Some(file) = textures.opacity.as_deref() {
        plan.push(TexInput {
            input: "opacity",
            file,
            out: TexOut::DataScalar("r"),
        });
        plan.push(TexInput {
            input: "opacityThreshold",
            file,
            out: TexOut::DataScalar("g"),
        });
    } else if let Some(file) = textures.opacity_threshold.as_deref() {
        plan.push(TexInput {
            input: "opacityThreshold",
            file,
            out: TexOut::DataScalar("r"),
        });
    }
    if let Some(file) = textures.occlusion.as_deref() {
        plan.push(TexInput {
            input: "occlusion",
            file,
            out: TexOut::DataScalar("r"),
        });
    }
    if let Some(file) = textures.normal.as_deref() {
        plan.push(TexInput {
            input: "normal",
            file,
            out: TexOut::NormalRgb,
        });
    }
    if let Some(file) = textures.specular_color.as_deref() {
        plan.push(TexInput {
            input: "specularColor",
            file,
            out: TexOut::SrgbRgb,
        });
    }
    if let Some(file) = textures.ior.as_deref() {
        plan.push(TexInput {
            input: "ior",
            file,
            out: TexOut::DataScalar("r"),
        });
    }
    if let Some(file) = textures.displacement.as_deref() {
        plan.push(TexInput {
            input: "displacement",
            file,
            out: TexOut::VectorRgb,
        });
    }
    plan
}

/// 写一份材质：`Material` 节点 + `Preview` 着色器节点（UsdPreviewSurface 全 14 输入具体值）
/// + 每个接了贴图的通道一个 `UsdUVTexture` 子节点（基色沿用 `/UV` 名，其余 `UV_<输入名>`）。
fn write_material(stage: &mut Stage, path: &str, material: &Material) -> Result<(), StudioError> {
    stage
        .define_prim(path, "Material")
        .map_err(|error| usd_err("建 Material prim", error))?;
    let material_prim = stage
        .prim_at(path)
        .map_err(|error| usd_err("取 Material prim", error))?;
    let shader_path = format!("{path}/Preview");
    let output = parse(&format!("{shader_path}.outputs:surface"))
        .map_err(|error| usd_err("解析 outputs:surface", error))?;
    // `outputs:surface` 是输出属性（`token`）：先声明类型再接输出端（否则序列化出无类型的行，
    // 读回时解析器认不出）。
    material_prim
        .attr(usd_material::SURFACE_OUTPUT)
        .declare("token")
        .map_err(|error| usd_err("声明 outputs:surface", error))?;
    material_prim
        .attr(usd_material::SURFACE_OUTPUT)
        .connect_to(&output)
        .map_err(|error| usd_err("接 outputs:surface", error))?;

    let shader = stage
        .define_prim(&shader_path, "Shader")
        .map_err(|error| usd_err("建 Shader prim", error))?;
    shader
        .attr(usd_material::SHADER_ID_ATTR)
        .set(&Value::Token(material.shader_id.clone()))
        .map_err(|error| usd_err("写 info:id", error))?;
    let values = material.values;
    let vec3 = |[x, y, z]: [f32; 3]| Value::Vec3([f64::from(x), f64::from(y), f64::from(z)]);
    for (name, value) in [
        ("diffuseColor", Value::Color3(color3(values.base_color))),
        ("emissiveColor", Value::Color3(color3(values.emissive))),
        (
            "specularColor",
            Value::Color3(color3(values.specular_color)),
        ),
        (
            "useSpecularWorkflow",
            Value::Int(i32::from(values.use_specular_workflow)),
        ),
        ("metallic", Value::Float(values.metallic)),
        ("roughness", Value::Float(values.roughness)),
        ("clearcoat", Value::Float(values.clearcoat)),
        (
            "clearcoatRoughness",
            Value::Float(values.clearcoat_roughness),
        ),
        ("opacity", Value::Float(values.opacity)),
        ("opacityThreshold", Value::Float(values.opacity_threshold)),
        ("ior", Value::Float(values.ior)),
        ("occlusion", Value::Float(values.occlusion)),
        ("normal", vec3(values.normal)),
        ("displacement", vec3(values.displacement)),
    ] {
        usd_material::set_input(&shader, name, &value)
            .map_err(|error| usd_err("写着色器输入", error))?;
    }
    // 全通道贴图：每个接了贴图的输入挂一个 `UsdUVTexture` 子节点，输出按通道类型
    // （`rgb` 给颜色 / 法线 / 置换，`r|g` 给标量通道）接到对应 `inputs:<输入名>`；
    // UV 取网格 `primvars:st`。
    for tex in texture_plan(material) {
        let node = if tex.input == "diffuseColor" {
            "UV".to_string()
        } else {
            format!("UV_{}", tex.input)
        };
        let uv_path = format!("{path}/{node}");
        let uv = stage
            .define_prim(&uv_path, "Shader")
            .map_err(|error| usd_err("建 UsdUVTexture prim", error))?;
        uv.attr(usd_material::SHADER_ID_ATTR)
            .set(&Value::Token("UsdUVTexture".to_string()))
            .map_err(|error| usd_err("写 UsdUVTexture info:id", error))?;
        uv.attr("inputs:file")
            .set(&Value::Asset(tex.file.to_string()))
            .map_err(|error| usd_err("写贴图 inputs:file", error))?;
        let (output_name, color_space) = match tex.out {
            TexOut::SrgbRgb => ("rgb", "sRGB"),
            TexOut::DataScalar(channel) => (channel, "raw"),
            TexOut::NormalRgb => {
                uv.attr("inputs:scale")
                    .set(&Value::Vec4([2.0, 2.0, 2.0, 1.0]))
                    .map_err(|error| usd_err("写法线贴图 inputs:scale", error))?;
                uv.attr("inputs:bias")
                    .set(&Value::Vec4([-1.0, -1.0, -1.0, 0.0]))
                    .map_err(|error| usd_err("写法线贴图 inputs:bias", error))?;
                ("rgb", "raw")
            }
            TexOut::VectorRgb => ("rgb", "raw"),
        };
        uv.attr("inputs:sourceColorSpace")
            .set(&Value::Token(color_space.to_string()))
            .map_err(|error| usd_err("写贴图 inputs:sourceColorSpace", error))?;
        let output_attr = format!("outputs:{output_name}");
        let output_type = if output_name == "rgb" {
            "float3"
        } else {
            "float"
        };
        uv.attr(&output_attr)
            .declare(output_type)
            .map_err(|error| usd_err("声明贴图输出", error))?;
        let output = parse(&format!("{uv_path}.{output_attr}"))
            .map_err(|error| usd_err("解析贴图输出端", error))?;
        shader
            .attr(&usd_material::input_attr(tex.input))
            .connect_to(&output)
            .map_err(|error| usd_err("接着色器贴图输入", error))?;
    }
    Ok(())
}

/// 看向 `target` 的右手正交基 `(right, up, forward)`：正交基构造归 `geom23_math::projection::camera_basis`，
/// 这里只定 up 提示（视线几乎平行 +Y 时改用 +Z，避免退化）。
fn look_at_basis(position: Vec3, target: Vec3) -> Result<(Vec3, Vec3, Vec3), StudioError> {
    let forward_hint = target
        .sub(position)
        .normalize()
        .ok_or_else(|| StudioError::new("USD 导出：位置与 look_at 重合，朝向无定义"))?;
    let up_hint = if forward_hint.dot(Vec3::new(0.0, 1.0, 0.0)).abs() > 0.999 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let basis = geom23_math::projection::camera_basis(
        position.to_point(),
        target.to_point(),
        up_hint.to_vector(),
    )
    .ok_or_else(|| StudioError::new("USD 导出：朝向退化，算不出相机基"))?;
    Ok((
        Vec3::new(basis.right.x, basis.right.y, basis.right.z),
        Vec3::new(basis.up.x, basis.up.y, basis.up.z),
        Vec3::new(basis.forward.x, basis.forward.y, basis.forward.z),
    ))
}

/// 位置 + 朝向的矩阵变换（行主序、行向量左乘：本地 +X→右、+Y→上、−Z→前向，第 4 行平移；
/// 与 USD 相机 / 灯的本地约定一致）。
fn look_at_matrix(position: Vec3, target: Vec3) -> Result<AffineTransform, StudioError> {
    let (right, up, forward) = look_at_basis(position, target)?;
    Ok(AffineTransform::from_rows([
        [right.x, right.y, right.z, 0.0],
        [up.x, up.y, up.z, 0.0],
        [-forward.x, -forward.y, -forward.z, 0.0],
        [position.x, position.y, position.z, 1.0],
    ]))
}

/// 把模型写成 `.usda` 文本（不落盘）。
pub fn to_usda(model: &Model) -> Result<String, StudioError> {
    let mut stage = Stage::create().map_err(|error| usd_err("建 USD 舞台", error))?;
    let metadata = StageMetadata {
        meters_per_unit: 1.0,
        ..StageMetadata::default()
    };
    stage.set_metadata(metadata);
    if let Some((start, end)) = model.time_range() {
        stage.set_time_range(Some((start, end)));
    }

    let root = format!("/{}", model.root());
    stage
        .define_prim(&root, "Xform")
        .map_err(|error| usd_err("建根 Xform", error))?;
    let looks = format!("{root}/Looks");
    stage
        .define_prim(&looks, "Scope")
        .map_err(|error| usd_err("建 Looks Scope", error))?;
    for material in model.materials() {
        write_material(
            &mut stage,
            &format!("{looks}/{}", material.name()),
            material,
        )?;
    }

    for entity in model.entities() {
        let path = format!("{root}/{}", entity.name());
        let prim = stage
            .define_prim(&path, "Mesh")
            .map_err(|error| usd_err("建 Mesh prim", error))?;
        UsdMesh::new(&prim)
            .write(&entity.mesh)
            .map_err(|error| usd_err("写网格属性", error))?;
        let translation = entity.translation;
        let xform = Xformable::new(&prim);
        xform
            .set_translate(Vector3 {
                x: translation.x,
                y: translation.y,
                z: translation.z,
            })
            .map_err(|error| usd_err("写网格平移", error))?;
        // 旋转关键帧的导出：默认值写首帧角度的 `xformOp:rotateXYZ = (0, 首帧角度, 0)`，
        // 有关键帧时再写 `xformOp:rotateXYZ.timeSamples`（模型时间是帧号，按 timeCodesPerSecond
        // 换成秒交给 USD 层，写出时 USD 层再换回 timecode），并声明 op 顺序（先转后移）。
        if entity.rotation_samples.is_some() || entity.rotation_deg() != 0.0 {
            xform
                .set_rotate_xyz_deg(Vector3 {
                    x: 0.0,
                    y: entity.rotation_deg(),
                    z: 0.0,
                })
                .map_err(|error| usd_err("写网格旋转", error))?;
            if let Some((times, degrees)) = entity.rotation_samples() {
                let tcps = metadata.time_codes_per_second;
                for (frame, degree) in times.iter().zip(degrees.iter()) {
                    geom23_usd::time_sample::set(
                        &prim,
                        "xformOp:rotateXYZ",
                        frame / tcps,
                        &Value::Vec3([0.0, *degree, 0.0]),
                    )
                    .map_err(|error| usd_err("写网格旋转关键帧", error))?;
                }
            }
            xform
                .set_op_order(&[OP_TRANSLATE, OP_ROTATE_XYZ])
                .map_err(|error| usd_err("写网格 op 顺序", error))?;
        }
        let binding = parse(&format!("{looks}/{}", entity.material()))
            .map_err(|error| usd_err("解析材质绑定目标", error))?;
        usd_material::bind_material(&prim, &binding).map_err(|error| usd_err("绑材质", error))?;
    }

    for light in model.lights() {
        let path = format!("{root}/{}", light.name());
        let prim_type = match light.kind() {
            LightKind::Distant => "DistantLight",
            LightKind::Sphere => "SphereLight",
            LightKind::Rect => "RectLight",
            LightKind::Disk => "DiskLight",
            LightKind::Cylinder => "CylinderLight",
            LightKind::Dome => "DomeLight",
        };
        let prim = stage
            .define_prim(&path, prim_type)
            .map_err(|error| usd_err("建灯 prim", error))?;
        if !light.is_dome() {
            let matrix = look_at_matrix(light.position, light.look_at)?;
            Xformable::new(&prim)
                .set_matrix_transform(&matrix)
                .map_err(|error| usd_err("写灯朝向", error))?;
        }
        // 公共输入（UsdLux 六种灯都有）。
        for (name, value) in [
            ("inputs:intensity", Value::Float(light.intensity())),
            ("inputs:color", Value::Color3(color3(light.color()))),
            ("inputs:exposure", Value::Float(light.exposure())),
            ("inputs:normalize", Value::Bool(light.normalize())),
            ("inputs:diffuse", Value::Float(light.diffuse())),
            ("inputs:specular", Value::Float(light.specular())),
        ] {
            prim.attr(name)
                .set(&value)
                .map_err(|error| usd_err("写灯公共输入", error))?;
        }
        // 形状专属输入（USD §10：灯沿局部 −Z 发射，`DistantLight` 的 angle 是角直径）。
        #[allow(clippy::cast_possible_truncation)]
        let float = |value: f64| Value::Float(value as f32);
        let shape_inputs: Vec<(&str, Value)> = match light.kind() {
            LightKind::Distant => vec![("inputs:angle", float(light.angle_deg()))],
            LightKind::Sphere | LightKind::Disk => vec![("inputs:radius", float(light.radius()))],
            LightKind::Rect => vec![
                ("inputs:width", float(light.width())),
                ("inputs:height", float(light.height())),
            ],
            LightKind::Cylinder => vec![
                ("inputs:radius", float(light.radius())),
                ("inputs:height", float(light.height())),
            ],
            LightKind::Dome => Vec::new(),
        };
        for (name, value) in shape_inputs {
            prim.attr(name)
                .set(&value)
                .map_err(|error| usd_err("写灯形状输入", error))?;
        }
        // 锥形整形（USD `Shaping`：任何灯都能挂）。
        if let Some(shaping) = light.shaping() {
            for (name, value) in [
                (
                    "inputs:shaping:coneAngle",
                    Value::Float(shaping.cone_angle_deg),
                ),
                (
                    "inputs:shaping:coneSoftness",
                    Value::Float(shaping.cone_softness),
                ),
            ] {
                prim.attr(name)
                    .set(&value)
                    .map_err(|error| usd_err("写灯 shaping 输入", error))?;
            }
            if let Some(focus) = shaping.focus {
                prim.attr("inputs:shaping:focus")
                    .set(&Value::Float(focus))
                    .map_err(|error| usd_err("写灯 shaping 焦距", error))?;
            }
        }
    }

    for camera in model.cameras() {
        let path = format!("{root}/{}", camera.name());
        let prim = stage
            .define_prim(&path, "Camera")
            .map_err(|error| usd_err("建 Camera prim", error))?;
        let params = CameraParams {
            projection: Projection::Perspective,
            horizontal_fov_deg: camera.fov_deg(),
            clipping_range: (camera.near, camera.far),
            focus_distance: camera.position.sub(camera.look_at).length(),
            f_stop: 0.0,
        };
        usd_camera::write(&prim, &params).map_err(|error| usd_err("写相机参数", error))?;
        let matrix = look_at_matrix(camera.position, camera.look_at)?;
        Xformable::new(&prim)
            .set_matrix_transform(&matrix)
            .map_err(|error| usd_err("写相机朝向", error))?;
    }

    let data = stage.data();
    let bytes = geom23_io::usd_io::save_usda(&data, DEFAULT_VERSION)
        .map_err(|error| StudioError::new(format!("USD 导出：序列化 .usda 失败：{error}")))?;
    String::from_utf8(bytes)
        .map_err(|error| StudioError::new(format!("USD 导出：.usda 不是 UTF-8：{error}")))
}

/// 把模型导出成 `.usda` 文件（父目录不存在就建）。
///
/// **贴图随层落地**（可移植口径，与 V2 `02_import_modle` 一致）：模型引用的贴图（`.sdr` / 导入材质的
/// 全部贴图路径，相对仓库根）原样拷到层旁边的 `<层名>.textures/` 目录（按文件名去重；重名换前缀），
/// 层里的 `inputs:file` 改写为相对本层的 `@./<层名>.textures/<文件名>@`——整份 `.usda` 连同
/// `.textures/` 目录一起搬走，别的软件（Blender / usdview）打开后贴图还在。
pub fn write_usda(model: &Model, path: &Path) -> Result<(), StudioError> {
    let mut fs = SandboxFs::new("")
        .map_err(|error| StudioError::new(format!("USD 导出：文件系统不可用：{error}")))?;
    let mut text = to_usda(model)?;
    let path_text = path.to_string_lossy();
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("scene");
    let tex_dir_rel = format!("./{stem}.textures");
    let base_dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| std::path::PathBuf::from("."), Path::to_path_buf);
    // 先收集模型引用的全部贴图路径（去重、保序）。
    let mut originals: Vec<&str> = Vec::new();
    for material in model.materials() {
        let textures = material.textures();
        for slot in [
            &textures.base_color,
            &textures.emissive,
            &textures.metallic,
            &textures.roughness,
            &textures.metal_rough,
            &textures.occlusion,
            &textures.normal,
            &textures.clearcoat,
            &textures.clearcoat_roughness,
            &textures.opacity,
            &textures.opacity_threshold,
            &textures.specular_color,
            &textures.ior,
            &textures.displacement,
        ] {
            if let Some(original) = slot.as_deref() {
                if !originals.contains(&original) {
                    originals.push(original);
                }
            }
        }
    }
    if !originals.is_empty() {
        let target_dir = base_dir.join(format!("{stem}.textures"));
        let mut used_names: Vec<String> = Vec::new();
        for original in originals {
            let source = crate::stage::resolve_path(original);
            let base_name = Path::new(original)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("texture.png")
                .to_owned();
            let mut file_name = base_name.clone();
            let mut counter = 1usize;
            while used_names.contains(&file_name) {
                let extension = Path::new(&base_name)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("png");
                let file_stem = Path::new(&base_name)
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("texture");
                file_name = format!("{file_stem}_{counter}.{extension}");
                counter += 1;
            }
            used_names.push(file_name.clone());
            let destination = target_dir.join(&file_name);
            let source_text = source.to_string_lossy();
            let bytes = fs.read(&source_text).map_err(|error| {
                StudioError::new(format!("USD 导出：读贴图 {} 失败：{error}", source.display()))
            })?;
            fs.write(&destination.to_string_lossy(), &bytes).map_err(|error| {
                StudioError::new(format!(
                    "USD 导出：写贴图 {} 失败：{error}",
                    destination.display()
                ))
            })?;
            text = text.replace(
                &format!("@{original}@"),
                &format!("@{tex_dir_rel}/{file_name}@"),
            );
        }
    }
    fs.write(&path_text, text.as_bytes())
        .map_err(|error| StudioError::new(format!("USD 导出：写 {} 失败：{error}", path.display())))
        .map_err(|error| StudioError::new(format!("USD 导出：写 {} 失败：{error}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::types::{Camera, Geom, Light, Preview};
    use crate::stage::Stage as StageBuilder;

    fn sample_model() -> Model {
        let stage = StageBuilder::new("Scene");
        let ball = stage.mesh().generate("BallMetal", Geom::sphere(0.6));
        stage.material(
            "Metal",
            Preview::pbr(Color::new(0.86, 0.44, 0.3), 1.0, 0.28),
            None,
        );
        ball.material.bind("Metal");
        ball.edit.translate(-2.8, 0.0, 0.0);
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
        stage.build().expect("样例舞台可建")
    }

    #[test]
    fn usda_round_trips_mesh_material_camera_and_light() {
        let model = sample_model();
        let text = to_usda(&model).expect("能导出 USD 文本");
        assert!(text.contains("metersPerUnit = 1"), "场景单位是米：\n{text}");
        assert!(text.contains("DistantLight"), "有平行光灯：\n{text}");
        assert!(text.contains("UsdPreviewSurface"), "有预览材质：\n{text}");

        let stage = Stage::from_text(&text, "test.usda").expect("自家写的 usda 能读回来");
        // 网格 + 平移 + 材质绑定。
        let ball = stage.prim_at("/Scene/BallMetal").expect("有球 prim");
        let mesh = UsdMesh::new(&ball).read().expect("网格属性可读");
        assert!(mesh.points.len() > 100, "球顶点数：{}", mesh.points.len());
        assert_eq!(
            mesh.face_vertex_counts.len(),
            32 * 14 + 64,
            "32 段 × 16 环 UV 球：14 圈四边形 + 两极 64 个三角形"
        );
        assert_eq!(
            mesh.face_vertex_indices.len(),
            mesh.face_vertex_counts
                .iter()
                .map(|count| *count as usize)
                .sum::<usize>(),
            "面下标总数 = 各面顶点数之和"
        );
        let asked = parse("/Scene/Looks/Metal").unwrap();
        assert_eq!(
            usd_material::material_binding(&ball).expect("绑定可读"),
            Some(asked),
            "rel material:binding 指向 /Scene/Looks/Metal"
        );
        let translate = Xformable::new(&ball).translate().expect("平移可读");
        assert!((translate.x + 2.8).abs() < 1e-9 && translate.y.abs() < 1e-9);
        // 材质参数。
        let shader = stage
            .prim_at("/Scene/Looks/Metal/Preview")
            .expect("有表面着色器");
        assert_eq!(
            usd_material::input(&shader, "metallic").expect("有 metallic"),
            Value::Float(1.0)
        );
        assert_eq!(
            usd_material::input(&shader, "roughness").expect("有 roughness"),
            Value::Float(0.28)
        );
        // 相机视场角（由 focalLength / horizontalAperture 反解回来）。
        let cam = stage.prim_at("/Scene/Cam").expect("有相机 prim");
        let params = usd_camera::read(&cam).expect("相机参数可读");
        assert!(
            (params.horizontal_fov_deg - 35.0).abs() < 1e-3,
            "视场角 ≈ 35°：{params:?}"
        );
        assert_eq!(params.projection, Projection::Perspective);
        // 灯强度。
        let light = stage.prim_at("/Scene/Key").expect("有灯 prim");
        assert_eq!(
            light.attr("inputs:intensity").get().expect("有强度"),
            Value::Float(3.2)
        );
    }

    #[test]
    fn usda_exports_all_six_usdlux_lights_and_shaping() {
        let stage = StageBuilder::new("Scene");
        let cube = stage.mesh().generate("Cube", Geom::cube(0.4));
        stage.material("M", Preview::lambert(Color::WHITE), None);
        cube.material.bind("M");
        let lights = [
            ("Key", Light::distant(0.53).intensity(3.0)),
            (
                "Bulb",
                Light::sphere(0.2)
                    .intensity(5.0)
                    .exposure(1.0)
                    .normalize(false)
                    .diffuse(0.8)
                    .specular(0.5)
                    .shaping(crate::stage::types::Shaping {
                        cone_angle_deg: 32.0,
                        cone_softness: 0.25,
                        focus: Some(50.0),
                    }),
            ),
            ("Softbox", Light::rect(1.4, 1.0).intensity(4.0)),
            ("Disk", Light::disk(0.5).intensity(4.0)),
            ("Tube", Light::cylinder(0.1, 1.2).intensity(4.0)),
            ("Dome", Light::dome().intensity(0.6)),
        ];
        for (name, light) in lights {
            let actor = stage.light(name, light);
            if !light.is_dome() {
                actor.edit.translate(1.5, 2.0, 3.0);
                actor.edit.look_at(Vec3::ZERO);
            }
        }
        let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 100.0));
        camera.edit.translate(0.0, 1.0, 5.0);
        camera.edit.look_at(Vec3::ZERO);
        let model = stage.build().expect("六灯舞台可建");
        let text = to_usda(&model).expect("能导出 USD 文本");
        for prim_type in [
            "DistantLight",
            "SphereLight",
            "RectLight",
            "DiskLight",
            "CylinderLight",
            "DomeLight",
        ] {
            assert!(text.contains(prim_type), "缺 {prim_type}：\n{text}");
        }
        for attr in [
            "inputs:angle",
            "inputs:width",
            "inputs:height",
            "inputs:radius",
            "inputs:normalize",
            "inputs:diffuse",
            "inputs:specular",
            "inputs:shaping:coneAngle",
            "inputs:shaping:coneSoftness",
            "inputs:shaping:focus",
        ] {
            assert!(text.contains(attr), "缺 {attr}：\n{text}");
        }
        let parsed = Stage::from_text(&text, "six.usda").expect("usda 能读回");
        for (name, expected) in [
            ("Key", "DistantLight"),
            ("Bulb", "SphereLight"),
            ("Softbox", "RectLight"),
            ("Disk", "DiskLight"),
            ("Tube", "CylinderLight"),
            ("Dome", "DomeLight"),
        ] {
            let prim = parsed
                .prim_at(&format!("/Scene/{name}"))
                .unwrap_or_else(|_| panic!("缺灯 prim {name}"));
            assert_eq!(
                prim.type_name().expect("USD prim 类型可读"),
                expected,
                "{name} 的 USD 类型"
            );
        }
        let bulb = parsed.prim_at("/Scene/Bulb").expect("Bulb prim");
        assert_eq!(
            usd_material::input(&bulb, "normalize").expect("有 normalize"),
            Value::Bool(false)
        );
        assert_eq!(
            usd_material::input(&bulb, "exposure").expect("有 exposure"),
            Value::Float(1.0)
        );
    }

    #[test]
    fn usda_exports_all_preview_surface_inputs_and_thirteen_texture_channels() {
        use crate::stage::model::{Material, MaterialTextures};
        let material = Material {
            name: "Full".to_string(),
            shader_id: "geom23Full".to_string(),
            values: crate::stage::model::MaterialValues {
                base_color: Color::new(0.25, 0.5, 0.75),
                emissive: Color::new(0.125, 0.25, 0.375),
                metallic: 0.5,
                roughness: 0.25,
                opacity: 0.75,
                occlusion: 0.875,
                clearcoat: 0.5,
                clearcoat_roughness: 0.125,
                opacity_threshold: 0.25,
                specular_color: Color::new(0.25, 0.5, 0.75),
                use_specular_workflow: true,
                ior: 1.25,
                normal: [0.0, 0.5, 0.75],
                displacement: [0.0, 0.0625, 0.0],
            },
            textures: MaterialTextures {
                base_color: Some("t/base.png".to_string()),
                emissive: Some("t/emissive.png".to_string()),
                metallic: Some("t/metal.png".to_string()),
                roughness: Some("t/rough.png".to_string()),
                metal_rough: Some("t/mr.png".to_string()),
                occlusion: Some("t/ao.png".to_string()),
                normal: Some("t/n.png".to_string()),
                clearcoat: Some("t/cc.png".to_string()),
                clearcoat_roughness: None,
                opacity: Some("t/op.png".to_string()),
                opacity_threshold: None,
                specular_color: Some("t/spec.png".to_string()),
                ior: Some("t/ior.png".to_string()),
                displacement: Some("t/disp.png".to_string()),
            },
        };
        let mut stage = Stage::create().expect("空舞台");
        stage.define_prim("/Scene", "Xform").expect("根 prim");
        write_material(&mut stage, "/Scene/Looks/Full", &material).expect("全通道材质可导出");
        let text = stage.to_text(DEFAULT_VERSION).expect("序列化全通道材质");
        let parsed = Stage::from_text(&text, "full.usda").expect("全通道材质 usda 可读回");
        let shader = parsed
            .prim_at("/Scene/Looks/Full/Preview")
            .expect("表面着色器 prim");
        // 14 条输入的常量值都落盘并可读回（接了贴图的输入「值 + 连接」并存，连接优先；
        // 这里直接读属性值，连接关系在下面逐个校验）。
        let value = |name: &str| {
            shader
                .attr(&usd_material::input_attr(name))
                .get()
                .unwrap_or_else(|error| panic!("缺输入 {name}：{error}"))
        };
        assert_eq!(value("specularColor"), Value::Color3([0.25, 0.5, 0.75]));
        assert_eq!(value("useSpecularWorkflow"), Value::Int(1));
        assert_eq!(value("clearcoat"), Value::Float(0.5));
        assert_eq!(value("clearcoatRoughness"), Value::Float(0.125));
        assert_eq!(value("opacityThreshold"), Value::Float(0.25));
        assert_eq!(value("ior"), Value::Float(1.25));
        assert_eq!(value("occlusion"), Value::Float(0.875));
        assert_eq!(value("normal"), Value::Vec3([0.0, 0.5, 0.75]));
        assert_eq!(value("displacement"), Value::Vec3([0.0, 0.0625, 0.0]));
        assert_eq!(value("metallic"), Value::Float(0.5));
        assert_eq!(value("roughness"), Value::Float(0.25));
        assert_eq!(value("opacity"), Value::Float(0.75));
        assert_eq!(value("emissiveColor"), Value::Color3([0.125, 0.25, 0.375]));
        assert_eq!(value("diffuseColor"), Value::Color3([0.25, 0.5, 0.75]));
        // 13 个贴图槽：每个接了的输入都连到对应 UsdUVTexture 输出端。
        let expected: [(&str, &str, &str, &str); 13] = [
            ("diffuseColor", "UV", "outputs:rgb", "t/base.png"),
            (
                "emissiveColor",
                "UV_emissiveColor",
                "outputs:rgb",
                "t/emissive.png",
            ),
            ("metallic", "UV_metallic", "outputs:r", "t/mr.png"),
            ("roughness", "UV_roughness", "outputs:g", "t/mr.png"),
            ("clearcoat", "UV_clearcoat", "outputs:r", "t/cc.png"),
            (
                "clearcoatRoughness",
                "UV_clearcoatRoughness",
                "outputs:g",
                "t/cc.png",
            ),
            ("opacity", "UV_opacity", "outputs:r", "t/op.png"),
            (
                "opacityThreshold",
                "UV_opacityThreshold",
                "outputs:g",
                "t/op.png",
            ),
            ("occlusion", "UV_occlusion", "outputs:r", "t/ao.png"),
            ("normal", "UV_normal", "outputs:rgb", "t/n.png"),
            (
                "specularColor",
                "UV_specularColor",
                "outputs:rgb",
                "t/spec.png",
            ),
            ("ior", "UV_ior", "outputs:r", "t/ior.png"),
            (
                "displacement",
                "UV_displacement",
                "outputs:rgb",
                "t/disp.png",
            ),
        ];
        for (input, node, output, file) in expected {
            let source = usd_material::input_source(&shader, input)
                .unwrap_or_else(|e| panic!("读 {input} 的连接失败：{e}"));
            assert_eq!(
                source,
                Some(parse(&format!("/Scene/Looks/Full/{node}.{output}")).unwrap()),
                "{input} 应连到 {node}.{output}"
            );
            let uv = parsed
                .prim_at(&format!("/Scene/Looks/Full/{node}"))
                .unwrap_or_else(|_| panic!("缺贴图节点 {node}"));
            assert!(usd_material::is_shader_of(&uv, "UsdUVTexture"), "{node}");
            assert_eq!(
                uv.attr("inputs:file").get().unwrap(),
                Value::Asset(file.to_string()),
                "{node} 的文件"
            );
        }
        // 色彩空间与法线解码口径。
        let base = parsed.prim_at("/Scene/Looks/Full/UV").unwrap();
        assert_eq!(
            base.attr("inputs:sourceColorSpace").get().unwrap(),
            Value::Token("sRGB".to_string())
        );
        let normal = parsed.prim_at("/Scene/Looks/Full/UV_normal").unwrap();
        assert_eq!(
            normal.attr("inputs:sourceColorSpace").get().unwrap(),
            Value::Token("raw".to_string())
        );
        assert_eq!(
            normal.attr("inputs:scale").get().unwrap(),
            Value::Vec4([2.0, 2.0, 2.0, 1.0])
        );
        assert_eq!(
            normal.attr("inputs:bias").get().unwrap(),
            Value::Vec4([-1.0, -1.0, -1.0, 0.0])
        );
        let metal = parsed.prim_at("/Scene/Looks/Full/UV_metallic").unwrap();
        assert_eq!(
            metal.attr("inputs:sourceColorSpace").get().unwrap(),
            Value::Token("raw".to_string())
        );
    }

    #[test]
    fn usda_exports_rotation_keyframes_as_time_samples() {
        let stage = StageBuilder::new("Spin");
        let cube = stage.mesh().generate("Cube", Geom::sphere(0.5));
        stage.material(
            "Metal",
            Preview::pbr(Color::new(0.8, 0.8, 0.8), 1.0, 0.3),
            None,
        );
        cube.material.bind("Metal");
        let key = stage.light("Key", Light::distant(0.5));
        key.edit.translate(2.0, 4.0, 3.0);
        key.edit.look_at(Vec3::ZERO);
        let camera = stage.camera("Cam", Camera::perspective(35.0, 0.1, 100.0));
        camera.edit.translate(0.0, 1.0, 5.0);
        camera.edit.look_at(Vec3::ZERO);
        cube.edit
            .rotate_y_samples(&[0.0, 24.0, 72.0], &[0.0, 90.0, 270.0]);
        let model = stage.build().expect("舞台可建");
        let text = to_usda(&model).expect("能导出 USD 文本");
        assert!(
            text.contains("double3 xformOp:rotateXYZ.timeSamples = {"),
            "旋转关键帧应写成 timeSamples：\n{text}"
        );
        let parsed = Stage::from_text(&text, "spin.usda").expect("自家写的 usda 能读回来");
        let prim = parsed.prim_at("/Spin/Cube").expect("有网格 prim");
        let samples =
            geom23_usd::time_sample::values(&prim, "xformOp:rotateXYZ").expect("时间采样可读");
        let times: Vec<f64> = samples.iter().map(|sample| sample.time).collect();
        assert_eq!(
            times,
            vec![0.0, 1.0, 3.0],
            "24 timecode/秒：帧 0/24/72 → 秒 0/1/3"
        );
        assert_eq!(samples[1].value, Value::Vec3([0.0, 90.0, 0.0]));
        assert_eq!(samples[2].value, Value::Vec3([0.0, 270.0, 0.0]));
    }

    #[test]
    fn look_at_matrix_maps_local_negative_z_to_forward() {
        let position = Vec3::new(0.0, 2.1, 11.3);
        let matrix = look_at_matrix(position, Vec3::ZERO).expect("可算矩阵");
        // 行向量左乘 p' = p · M：本地原点 → 相机位置；本地 (0,0,-1) 方向 → 朝目标（−Z 偏下）。
        let rows = matrix.rows();
        assert!((rows[3][0] - 0.0).abs() < 1e-9);
        assert!((rows[3][1] - 2.1).abs() < 1e-9);
        assert!((rows[3][2] - 11.3).abs() < 1e-9);
        let forward_world = Vec3::new(-rows[2][0], -rows[2][1], -rows[2][2]);
        let expect = Vec3::ZERO.sub(position).normalize().unwrap();
        assert!((forward_world.x - expect.x).abs() < 1e-9);
        assert!((forward_world.y - expect.y).abs() < 1e-9);
        assert!((forward_world.z - expect.z).abs() < 1e-9);
    }
}
