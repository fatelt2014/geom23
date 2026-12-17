// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**本案例的贴图资产读取**——把 `assets/textures/` 里的 16 个 PPM 读成 `TextureSet`，
//!   编译期 `include_bytes!` 嵌入，运行时不依赖工作目录。
//!
//! 为什么在 `tools/` 而不在渲染器里：贴图是**案例的素材**，不是渲染器的代码。渲染器只声明
//!   「我能收 `Vec<TextureSet>`」这一格接口（`RaytraceV2::with_textures`），
//!   素材有几套、哪几套、什么内容，由案例决定。渲染器目录里不放任何二进制资产。
//!
//! 参数和返回：`embedded() -> Vec<TextureSet>`（顺序 = `MaterialKind::ALL`：木/石/铁锈/铜锈）、
//!   `read_ppm(bytes, color) -> Option<Image>`（读 PPM P6）。
//!
//! 生成器：`tools/render_case/src/gen.rs`（`cargo run -p geom23-render-case --bin gen_assets`）。
//!
//! 色彩口径（`00_doc/00_必读/03_geom23 USD 规范.md`）：diffuse_color 是颜色图（sRGB 编解码唯一出入口），
//!   metalrough / normal / ao 是数据图（字节 = 数值 ×255，不过传递函数）。

use std::sync::Arc;

use geom23_core::math::{Color, Rgba};

use geom23_render::material::texture::{Image, TextureSet};

/// 把读盘字节解成线性值：颜色图走 sRGB 解码，数据图走直除。
fn dequantize(b: u8, color: bool) -> f32 {
    if color {
        Rgba::from_srgb8(Color { r: b, g: b, b, a: 255 }).r
    } else {
        b as f32 / 255.0
    }
}

/// 从案例 `assets/textures/` 编译期嵌入四套贴图（顺序同 `MaterialKind::ALL`：木/石/铁锈/铜锈）。
pub fn embedded() -> Vec<Arc<TextureSet>> {
    macro_rules! load_tex {
        ($slug:literal) => {{
            let base = read_ppm(
                include_bytes!(concat!("../assets/textures/", $slug, "_basecolor.ppm")),
                true,
            )
            .expect(concat!($slug, "_basecolor.ppm 损坏"));
            let mr = read_ppm(
                include_bytes!(concat!("../assets/textures/", $slug, "_metalrough.ppm")),
                false,
            )
            .expect(concat!($slug, "_metalrough.ppm 损坏"));
            let normal = read_ppm(
                include_bytes!(concat!("../assets/textures/", $slug, "_normal.ppm")),
                false,
            )
            .expect(concat!($slug, "_normal.ppm 损坏"));
            let ao = read_ppm(
                include_bytes!(concat!("../assets/textures/", $slug, "_ao.ppm")),
                false,
            )
            .expect(concat!($slug, "_ao.ppm 损坏"));
            TextureSet {
                diffuse_color: base,
                metal_rough: mr,
                normal,
                occlusion: ao,
            }
        }};
    }
    vec![
        Arc::new(load_tex!("wood")),
        Arc::new(load_tex!("stone")),
        Arc::new(load_tex!("rust")),
        Arc::new(load_tex!("verdigris")),
    ]
}

/// 读回 PPM P6（仅本仓生成器产出的格式：无注释、maxval=255）。
/// `color=true` 时把 RGB 当 sRGB 解成线性；`false` 时当数据图直读。
pub fn read_ppm(bytes: &[u8], color: bool) -> Option<Image> {
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while tokens.len() < 4 && i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        tokens.push(&bytes[start..i]);
    }
    if tokens.len() < 4 || tokens[0] != b"P6" {
        return None;
    }
    let num = |t: &[u8]| -> Option<usize> { std::str::from_utf8(t).ok()?.parse().ok() };
    let w = num(tokens[1])?;
    let h = num(tokens[2])?;
    if num(tokens[3])? != 255 || w == 0 || h == 0 {
        return None;
    }
    // 头与像素数据之间恰好隔一个空白（P6 规则）；CRLF 视作一个分隔。
    if i < bytes.len() && bytes[i].is_ascii_whitespace() {
        let crlf = bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n';
        i += if crlf { 2 } else { 1 };
    }
    if bytes.len() < i + w * h * 3 {
        return None;
    }
    let mut img = Image::new(w, h);
    // 三字节一组解一个像素：解包与写入同一循环，比按下标再取快。
    for (p, rgb) in img.px.iter_mut().zip(bytes[i..i + w * h * 3].chunks_exact(3)) {
        *p = [
            dequantize(rgb[0], color),
            dequantize(rgb[1], color),
            dequantize(rgb[2], color),
            1.0,
        ];
    }
    Some(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 读回来的颜色图是**线性**的：sRGB 字节 188 应解成 ~0.5，不是 0.74。
    #[test]
    fn basecolor_reads_back_linear() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"P6\n1 1\n255\n");
        buf.extend_from_slice(&[188, 188, 188]);
        let img = read_ppm(&buf, true).expect("P6 头应能解析");
        assert!(
            (img.px[0][0] - 0.5).abs() < 0.02,
            "sRGB 188 应解成线性 ~0.5，实际 {}",
            img.px[0][0]
        );
    }

    /// 数据图 0.5 直存直读，仍是 0.5（若误走 sRGB 会变 ~0.21）。
    #[test]
    fn data_channels_do_not_use_srgb() {
        let back = dequantize((0.5f32 * 255.0).round() as u8, false);
        assert!((back - 0.5).abs() < 0.01, "数据图不该过 gamma: {back}");
    }

    /// 四套贴图都能嵌入：数量与通道尺寸一致，缺一个文件就是编译错。
    #[test]
    fn four_texture_sets_are_embedded() {
        let sets = embedded();
        assert_eq!(sets.len(), 4, "木/石/铁锈/铜锈四套");
        for s in &sets {
            assert!(s.diffuse_color.w > 0 && s.diffuse_color.h > 0);
            assert_eq!(s.diffuse_color.w, s.metal_rough.w);
            assert_eq!(s.diffuse_color.h, s.occlusion.h);
        }
    }

    /// 贴图只住 `tools/`：渲染器目录里不许再有 `assets/`（资产属于案例）。
    #[test]
    fn renderer_crate_holds_no_assets() {
        let renderer_assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../03_geom23_demo/demo_render/assets");
        assert!(
            !renderer_assets.exists(),
            "渲染器目录不该再有 assets/：{}",
            renderer_assets.display()
        );
    }
}
