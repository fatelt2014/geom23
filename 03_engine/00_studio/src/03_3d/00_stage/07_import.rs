// 代码风格鸿蒙化
// USD 涉及：本文件只把导入件装配进舞台声明（网格 / 材质 / 贴图路径），USD 导出在 `06_usd.rs`。
//! 外部模型导入装配：`Stage::import(kind, asset, extent)`——迁自 V2 `02_engine/3d/stage/import.rs`
//! 的「一句导入」，按 V3 声明式舞台落地。
//!
//! 一次做完的事：
//! 1. 读模型：`geom23_io::gltf::load`（l5 格式中枢；几何 + 材质 + 贴图像素）；
//! 2. 归一化：全部件平移到包围盒中心在原点、最大边折成 `extent` 米（**烘进顶点**；法线不变）；
//! 3. 贴图派生：每件材质的贴图解码像素按引擎槽位写 PNG 到 [`TEXTURE_CACHE_DIR`]（相对仓库根）——
//!    颜色图原样 sRGB；glTF 的金属粗糙打包图（R 遮蔽 / G 粗糙 / B 金属）按实测通道拆分：
//!    至少两路有起伏就逐路拆成灰度图（`_metal` / `_rough` / `_ao`），否则重排成引擎口径
//!    `r = 金属、g = 粗糙` 的 `_metal_rough.png`；
//! 4. 登记：每件一个实体 `PartNN` + 一份材质 `PartNN`（`UsdPreviewSurface` 数值 + 多通道贴图路径）。
//!
//! 返回 [`Imported`]：归一化缩放 `fit`、导入件最低点 `bottom_y`（地台抬到这个高度就贴地）、件数。
//! 读不到 / 解析失败只打一行警告、场景照开（只是没有网格）——与 V2 同口径。

use geom23_contracts::base::Extent2D;
use geom23_contracts::fs::FileSystem;
use geom23_io::gltf::{GltfImage, GltfMaterial, GltfModel};
use geom23_platform::fs::SandboxFs;

use crate::stage::builder::{MeshDecl, Stage};
use crate::stage::model::{MaterialTextures, MaterialValues};
use crate::stage::types::{Color, ModelKind, Vec3};

/// 缺省归一化目标（米）：导入件最大边折成 2 m（「桌面级道具」口径，与 V2 `DEFAULT_EXTENT` 同值）。
pub const DEFAULT_EXTENT: f64 = 2.0;

/// 导入贴图派生缓存目录（相对仓库根）：导入件的 JPG / PNG 贴图解码后按槽位写成 PNG。
pub const TEXTURE_CACHE_DIR: &str = "geom23_cache/02_import_model/textures";

/// 一次 `stage.import(..)` 交回的数（案例随后要用的两个数 + 件数）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imported {
    /// 归一化缩放：最大边折成目标边长用的倍数（已烘进顶点）。
    pub fit: f64,
    /// 导入件最低点 y（已乘 `fit`，米）：`Geom::plane` 地台 `edit.translate(0, bottom_y, 0)` 贴地。
    pub bottom_y: f64,
    /// 件数（按三角形 primitive 切；日志与自检用）。
    pub parts: usize,
}

impl Stage {
    /// 导入一件模型：`kind` 是模型类型，`asset` 是相对仓库根的资产地址（glTF 指到目录里那个 `.gltf`，
    /// 不能指目录本身），`extent` 是归一化目标最大边（米）。
    ///
    /// 读不到 / 解析失败只打一行警告、场景照开（只是没有网格）。
    pub fn import(&self, kind: ModelKind, asset: &str, extent: f64) -> Imported {
        match kind {
            ModelKind::Gltf => self.import_gltf(asset, extent),
        }
    }

    /// 同 [`import`](Self::import)，归一化目标用缺省 [`DEFAULT_EXTENT`]（2 m）。
    pub fn import_default(&self, kind: ModelKind, asset: &str) -> Imported {
        self.import(kind, asset, DEFAULT_EXTENT)
    }

    /// glTF 2.0 装配：归一化 → 贴图派生 → 登记实体与材质。
    fn import_gltf(&self, asset: &str, extent: f64) -> Imported {
        let path = crate::stage::resolve_path(asset);
        let mut fs = match SandboxFs::new("") {
            Ok(fs) => fs,
            Err(error) => {
                eprintln!("警告：导入 {asset} 失败（文件系统不可用：{error}）；场景照开，只是没有网格。");
                return Imported {
                    fit: 1.0,
                    bottom_y: 0.0,
                    parts: 0,
                };
            }
        };
        let mut model = match geom23_io::gltf::load(&fs, &path.to_string_lossy()) {
            Ok(model) => model,
            Err(error) => {
                eprintln!("警告：导入 {asset} 失败（{error}）；场景照开，只是没有网格。");
                return Imported {
                    fit: 1.0,
                    bottom_y: 0.0,
                    parts: 0,
                };
            }
        };
        if model.is_empty() {
            eprintln!("警告：模型里没读到任何可画的网格件。");
            return Imported {
                fit: 1.0,
                bottom_y: 0.0,
                parts: 0,
            };
        }

        // ① 归一化：包围盒中心收到原点、最大边折成 extent（烘进顶点；法线不变）。
        let (fit, bottom_y) = centre_and_fit(&mut model, extent);

        // ② 贴图派生目录：解码像素按槽位写成 PNG（渲染器与 USD 导出都按路径经 FileSystem 读盘）。
        let tex_dir = crate::stage::resolve_path(TEXTURE_CACHE_DIR);
        let tex_dir_text = tex_dir.to_string_lossy().into_owned();

        // ③ 逐件登记：实体 `PartNN` + 材质 `PartNN`（同名，绑在 `/根/Looks/PartNN` 与 `/根/PartNN`）。
        let parts = model.parts.len();
        for index in 0..parts {
            let material_index = model.parts[index].material;
            let material = &model.materials[material_index];
            let textures = match write_part_textures(&mut fs, &tex_dir_text, index, material) {
                Ok(textures) => textures,
                Err(error) => {
                    eprintln!("警告：{error}；该件材质退回纯数值。");
                    MaterialTextures::default()
                }
            };
            let name = format!("Part{index:02}");
            self.material_imported(&name, material_values(material), textures);
            let mesh = model.parts[index].mesh.clone();
            let mut data = self.inner.borrow_mut();
            data.meshes.push(MeshDecl {
                name: name.clone(),
                mesh,
                translation: Vec3::ZERO,
                material: Some(name),
                rotation: None,
            });
        }

        Imported {
            fit,
            bottom_y,
            parts,
        }
    }
}

/// 把全部件平移到包围盒中心在原点并按最大边缩放 `extent`；返回 `(fit, bottom_y)`。
fn centre_and_fit(model: &mut GltfModel, extent: f64) -> (f64, f64) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for part in &model.parts {
        for point in &part.mesh.points {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(point[axis]);
                hi[axis] = hi[axis].max(point[axis]);
            }
        }
    }
    if !lo[0].is_finite() {
        return (1.0, 0.0);
    }
    let centre = [
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    ];
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let max_edge = size[0].max(size[1]).max(size[2]);
    let fit = if max_edge > 0.0 && extent > 0.0 {
        extent / max_edge
    } else {
        1.0
    };
    for part in &mut model.parts {
        for point in &mut part.mesh.points {
            for axis in 0..3 {
                point[axis] = (point[axis] - centre[axis]) * fit;
            }
        }
    }
    (fit, (lo[1] - centre[1]) * fit)
}

/// 一份导入材质 → 舞台材质数值（线性色；glTF 因子直接就是线性值）。
fn material_values(material: &GltfMaterial) -> MaterialValues {
    let base = material.base_color;
    let emissive = material.emissive_color;
    let strength = material.emissive_strength;
    MaterialValues {
        base_color: Color::new(base[0], base[1], base[2]),
        emissive: Color::new(
            emissive[0] * strength,
            emissive[1] * strength,
            emissive[2] * strength,
        ),
        metallic: material.metallic.clamp(0.0, 1.0),
        roughness: material.roughness.clamp(0.0, 1.0),
        opacity: base[3].clamp(0.0, 1.0),
        occlusion: 1.0,
        clearcoat: material.clearcoat.clamp(0.0, 1.0),
        clearcoat_roughness: material.clearcoat_roughness.clamp(0.0, 1.0),
        opacity_threshold: 0.0,
        specular_color: Color::new(
            material.specular_color_factor[0],
            material.specular_color_factor[1],
            material.specular_color_factor[2],
        ),
        use_specular_workflow: false,
        ior: 1.5,
        normal: [0.0, 0.0, 1.0],
        displacement: [0.0, 0.0, 0.0],
    }
}

/// 贴图槽位写盘结果：给 `MaterialTextures` 的是**相对仓库根**的路径串。
fn write_part_textures(
    fs: &mut dyn FileSystem,
    dir: &str,
    part: usize,
    material: &GltfMaterial,
) -> Result<MaterialTextures, String> {
    let mut out = MaterialTextures::default();
    let textures = &material.textures;
    let mut write_rgb =
        |usage: &str, pixels: Vec<[u8; 3]>, width: u32, height: u32| -> Result<String, String> {
            let file = format!("part{part:02}_{usage}.png");
            let path = format!("{dir}/{file}");
            encode_rgb_png(fs, &path, width, height, &pixels)?;
            Ok(format!("{TEXTURE_CACHE_DIR}/{file}"))
        };
    if let Some(image) = &textures.base_color {
        let pixels = to_rgb(image);
        out.base_color = Some(write_rgb("diff", pixels, image.width, image.height)?);
    }
    if let Some(image) = &textures.normal {
        let pixels = to_rgb(image);
        out.normal = Some(write_rgb("normal", pixels, image.width, image.height)?);
    }
    // 金属粗糙打包图（glTF：R 遮蔽 / G 粗糙 / B 金属）：按实测通道拆件或重排成引擎口径（r 金属、g 粗糙）。
    if let Some(image) = &textures.metal_rough {
        let bands = data_channels(image);
        let active = bands.iter().filter(|on| **on).count();
        if active >= 2 {
            let metal = channel_gray(image, 2);
            out.metallic = Some(write_rgb("metal", metal, image.width, image.height)?);
            let rough = channel_gray(image, 1);
            out.roughness = Some(write_rgb("rough", rough, image.width, image.height)?);
            if bands[0] {
                let ao = channel_gray(image, 0);
                out.occlusion = Some(write_rgb("ao", ao, image.width, image.height)?);
            }
        } else {
            let repacked: Vec<[u8; 3]> = image
                .rgba
                .chunks_exact(4)
                .map(|px| [px[2], px[1], 0])
                .collect();
            out.metal_rough = Some(write_rgb(
                "metal_rough",
                repacked,
                image.width,
                image.height,
            )?);
        }
    }
    if let Some(image) = &textures.occlusion {
        let pixels = to_rgb(image);
        out.occlusion = Some(write_rgb("occlusion", pixels, image.width, image.height)?);
    }
    if let Some(image) = &textures.emissive {
        let pixels = to_rgb(image);
        out.emissive = Some(write_rgb("emissive", pixels, image.width, image.height)?);
    }
    // 清漆：引擎 `clearcoat_map` 是打包图（r 清漆、g 清漆粗糙度）；glTF 两张图各带一路。
    if let Some(clearcoat) = &textures.clearcoat {
        let width = clearcoat.width;
        let height = clearcoat.height;
        let roughness = textures.clearcoat_roughness.as_deref();
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for index in 0..(width * height) as usize {
            let c = clearcoat.rgba[index * 4];
            let r = roughness
                .filter(|image| image.width == width && image.height == height)
                .map_or(0, |image| image.rgba[index * 4 + 1]);
            pixels.push([c, r, 0]);
        }
        out.clearcoat = Some(write_rgb("clearcoat", pixels, width, height)?);
    } else if let Some(clearcoat) = &textures.clearcoat_roughness {
        let pixels: Vec<[u8; 3]> = clearcoat
            .rgba
            .chunks_exact(4)
            .map(|px| [0, px[1], 0])
            .collect();
        out.clearcoat = Some(write_rgb(
            "clearcoat",
            pixels,
            clearcoat.width,
            clearcoat.height,
        )?);
    }
    if let Some(image) = &textures.specular {
        let pixels = to_rgb(image);
        out.specular_color = Some(write_rgb("specular", pixels, image.width, image.height)?);
    }
    Ok(out)
}

/// RGBA8 → RGB8（丢 alpha）。
fn to_rgb(image: &GltfImage) -> Vec<[u8; 3]> {
    image
        .rgba
        .chunks_exact(4)
        .map(|px| [px[0], px[1], px[2]])
        .collect()
}

/// 取一路通道铺成灰度图（R = G = B = 该通道，A = 255）。
fn channel_gray(image: &GltfImage, channel: usize) -> Vec<[u8; 3]> {
    image
        .rgba
        .chunks_exact(4)
        .map(|px| [px[channel], px[channel], px[channel]])
        .collect()
}

/// 实测三路通道是否「有起伏」（值域 > 3/255；与 V2 `texture_io::dataChannels` 同判据）。
fn data_channels(image: &GltfImage) -> [bool; 3] {
    let mut lo = [255u8; 3];
    let mut hi = [0u8; 3];
    for px in image.rgba.chunks_exact(4) {
        for k in 0..3 {
            lo[k] = lo[k].min(px[k]);
            hi[k] = hi[k].max(px[k]);
        }
    }
    [
        hi[0].saturating_sub(lo[0]) > 3,
        hi[1].saturating_sub(lo[1]) > 3,
        hi[2].saturating_sub(lo[2]) > 3,
    ]
}

/// 把 sRGB RGB8 像素经 l5 图片进出口编码成 8 位 PNG 并落盘（不绕过 `geom23_io::image_io`）。
fn encode_rgb_png(
    fs: &mut dyn FileSystem,
    path: &str,
    width: u32,
    height: u32,
    pixels: &[[u8; 3]],
) -> Result<(), String> {
    let expected = width as usize * height as usize;
    if pixels.len() != expected {
        return Err(format!(
            "贴图像素数与尺寸不符（{} 个像素，宽 {width} × 高 {height}）",
            pixels.len()
        ));
    }
    let mut data = Vec::with_capacity(expected * 3);
    for rgb in pixels {
        data.extend_from_slice(&[
            f32::from(rgb[0]) / 255.0,
            f32::from(rgb[1]) / 255.0,
            f32::from(rgb[2]) / 255.0,
        ]);
    }
    let desc = geom23_image::buffer::ImageDesc::new(
        Extent2D { width, height },
        geom23_image::layout::ChannelLayout::Rgb,
        geom23_image::mode::BitDepth::U8,
    )
    .with_space(geom23_contracts::color::ColorSpace::Srgb);
    let buffer = geom23_image::buffer::ImageBuffer::from_pixels(desc, data)
        .map_err(|error| format!("组装贴图缓冲 {path} 失败：{error}"))?;
    geom23_io::image_io::write_png(fs, path, &buffer)
        .map_err(|error| format!("写贴图 {path} 失败：{error}"))?;
    Ok(())
}
