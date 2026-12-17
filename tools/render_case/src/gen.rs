// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**资产生成器**——程序化网格与 PBR 贴图落盘成 `demo_render/assets/` 里的真实文件。
//!
//! 为什么在 `tools/` 而不在渲染器里：渲染器只需要**读**这些资产（`assets::embedded_textures`
//! 编译期嵌入），「怎么造出来」是内容生产，与「怎么算画面」无关。生成器住在渲染器里，等于让
//! 一个跑 GPU 内核的 crate 附带一套造贴图的代码。
//!
//! 命名/格式：PPM P6 直读写与 `assets/` 目录布局为自写扩展；色彩编码规则 → 依据 `10` §一；
//! 数据图不编码 → 自写（依 `10` §二）。
//!
//! 色彩口径（`00_doc/00_必读/03_geom23 USD 规范.md`）：
//! - **diffuse_color 是颜色图**：内存里是线性，写 PPM 走 `Rgba::to_srgb8`（线性→sRGB 唯一出口）。
//! - **metalrough / normal / ao 是数据图**：字节 = 数值 ×255，不碰 sRGB 传递函数，
//!   否则法线 / 金属度会被 gamma 曲线扭成错的数。

use std::path::Path;

use geom23_core::math::Rgba;
use geom23_render::material::texture::{Image, MaterialKind};
use geom23_render::mesh::{self, MeshData};

/// 贴图通道 → `(文件名后缀, 是否颜色图)`。
const CHANNELS: [(&str, bool); 4] = [
    ("diffuse_color", true),
    ("metalrough", false),
    ("normal", false),
    ("ao", false),
];

/// 把线性值量化成写盘字节：颜色图走 sRGB 编码，数据图走直乘。
fn quantize(c: f32, color: bool) -> u8 {
    if color {
        Rgba::new(c.clamp(0.0, 1.0), c.clamp(0.0, 1.0), c.clamp(0.0, 1.0), 1.0)
            .to_srgb8()
            .r
    } else {
        (c.clamp(0.0, 1.0) * 255.0).round() as u8
    }
}

/// 写一张 PPM P6。
fn write_ppm(path: &Path, img: &Image, color: bool) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(out, "P6\n{} {}\n255\n", img.w, img.h)?;
    for p in &img.px {
        let rgb = [p[0], p[1], p[2]];
        for c in rgb {
            out.write_all(&[quantize(c, color)])?;
        }
    }
    out.flush()
}

/// 生成全部资产到 `dir`。返回写出的文件数。
///
/// - `sphere_10000.mesh`：10000 面 UV 球（案例的球阵网格）。
/// - `<kind>_<channel>.ppm`：四种材质 × 四通道（基础色/金属度粗糙度/法线/AO）。
pub fn generate_all(dir: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(dir)?;
    let mut n = 0;
    let sphere: MeshData = mesh::sphere(10000);
    std::fs::write(dir.join("sphere_10000.mesh"), sphere.to_bytes())?;
    n += 1;
    for kind in MaterialKind::ALL {
        let t = kind.textures();
        let slug = match kind {
            MaterialKind::Wood => "wood",
            MaterialKind::Stone => "stone",
            MaterialKind::Rust => "rust",
            MaterialKind::Verdigris => "verdigris",
        };
        for ((ch, color), img) in CHANNELS
            .iter()
            .zip([&t.diffuse_color, &t.metal_rough, &t.normal, &t.occlusion])
        {
            let name = format!("{slug}_{ch}.ppm");
            write_ppm(&dir.join(name), img, *color)?;
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 颜色图 0.5 走 sRGB 编码再解回，误差只允许一个量化级。
    #[test]
    fn basecolor_quantize_matches_srgb() {
        let q = quantize(0.5, true);
        let want = Rgba::new(0.5, 0.5, 0.5, 1.0).to_srgb8().r;
        assert_eq!(q, want);
        assert!(q > 127, "线性 0.5 的 sRGB 字节应在 127 以上，绕过了传递函数就会更低");
    }

    /// 数据图 0.5 直存 128，不过 gamma。
    #[test]
    fn data_channels_do_not_use_srgb() {
        assert_eq!(quantize(0.5, false), 128);
    }
}
