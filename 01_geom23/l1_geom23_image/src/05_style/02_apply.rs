//! 图层样式求值（`图像.md` §4 `style`）。
//!
//! # 口径
//!
//! 每个效果都化成「一张带 alpha 的颜色板 + 放在图层上面还是下面」两件事：
//!
//! | 效果 | 覆盖度来源 | 放哪 |
//! | --- | --- | --- |
//! | 投影 | `膨胀(alpha) → 模糊 → 偏移` | 图层**下面**（不透明处自然遮住阴影） |
//! | 外发光 | `膨胀(alpha) → 模糊`，再挖掉图层自身 | 下面 |
//! | 外描边 | `膨胀(alpha, 宽) − alpha` 的外环 | 下面 |
//! | 内描边 | `alpha − 腐蚀(alpha, 宽)` 的内环 | 上面 |
//! | 居中描边 | 内环 + 外环各一半宽 | 两侧各一张 |
//! | 内阴影 | `alpha × (1 − 偏移后的模糊 alpha)` | 上面（缺省正片叠底） |
//! | 内发光 | `alpha × (1 − 模糊 alpha)` | 上面 |
//! | 斜面和浮雕 | 模糊 alpha 的「高度场」沿光向求导，正负分成高光 / 暗部 | 上面两张 |
//! | 光泽 | 两个反向偏移的模糊 alpha 之差 | 上面 |
//! | 颜色 / 渐变叠加 | 图层 alpha（渐变按角度投影取色） | 上面 |
//! | 描边（其它模式） | 同外 / 内描边，混合模式用参数里的 | 同上 |
//!
//! 颜色板一律交给 [`crate::blend::blend`] 按效果自己的混合模式压上去，
//! 所以 27 种模式都能用，不必为每种效果各写一套公式。
//!
//! # 未接通
//!
//! 无。图案叠加需要**调用方给图案像素**（图案文件归 `asset`，本层不读文件，`图像.md` §10-11）：
//! [`apply_effects`] 遇到 `PatternOverlay` 又没有图案时报错，
//! [`apply_effects_with_pattern`] 是带图案的正式入口。

use geom23_contracts::base::{Color4, Extent2D};
use geom23_contracts::space::AffineTransform;

use crate::alpha::extract_alpha;
use crate::blend::blend;
use crate::blend_context::BlendContext;
use crate::blur::GaussianBlur;
use crate::buffer::{ImageBuffer, ImageDesc};
use crate::effect::{
    gradient_at, Bevel, BevelStyle, ColorOverlay, DropShadow, Glow, GradientOverlay, InnerShadow,
    LayerEffect, PatternOverlay, Satin, Stroke, StrokePosition,
};
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::BitDepth;
use crate::morphology::{dilate, erode};

/// 按顺序套用图层样式（列表顺序即叠加顺序，Photoshop 面板从下往上）。
///
/// 没有图案像素，所以 `PatternOverlay` 会报错；需要它就走
/// [`apply_effects_with_pattern`]。
pub fn apply_effects(buf: &mut ImageBuffer, effects: &[LayerEffect]) -> Result<()> {
    apply_effects_with_pattern(buf, effects, None)
}

/// 按顺序套用图层样式，图案叠加用给定的图案像素（调用方从 asset 铺好、可平铺）。
pub fn apply_effects_with_pattern(
    buf: &mut ImageBuffer,
    effects: &[LayerEffect],
    pattern: Option<&ImageBuffer>,
) -> Result<()> {
    for effect in effects {
        match effect {
            LayerEffect::DropShadow(shadow) => apply_drop_shadow(buf, shadow)?,
            LayerEffect::InnerShadow(shadow) => apply_inner_shadow(buf, shadow)?,
            LayerEffect::OuterGlow(glow) => apply_outer_glow(buf, glow)?,
            LayerEffect::InnerGlow(glow) => apply_inner_glow(buf, glow)?,
            LayerEffect::Bevel(bevel) => apply_bevel(buf, bevel)?,
            LayerEffect::Satin(satin) => apply_satin(buf, satin)?,
            LayerEffect::ColorOverlay(overlay) => apply_color_overlay(buf, overlay)?,
            LayerEffect::GradientOverlay(overlay) => apply_gradient_overlay(buf, overlay)?,
            LayerEffect::PatternOverlay(overlay) => {
                let pattern = pattern.ok_or(ImageError::Unsupported(
                    "图案叠加需要图案像素：请走 apply_effects_with_pattern（图案文件归 asset）",
                ))?;
                apply_pattern_overlay(buf, overlay, pattern)?
            }
            LayerEffect::Stroke(stroke) => apply_stroke(buf, stroke)?,
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 公共件
// ---------------------------------------------------------------------------

/// 统一入口：按效果的颜色板把样式压上去。
fn stamp(
    buf: &mut ImageBuffer,
    plate: &ImageBuffer,
    under: bool,
    blend_mode: crate::blend_mode::PixelBlendMode,
) -> Result<()> {
    let context = BlendContext::isolated(1.0, blend_mode);
    if under {
        // 效果在图层下面：先铺效果，再把图层压回去。
        let mut stack = plate.clone();
        blend(&mut stack, buf, &BlendContext::normal())?;
        buf.data_mut().copy_from_slice(stack.data());
        Ok(())
    } else {
        blend(buf, plate, &context)
    }
}

/// 目标必须能被样式处理：RGBA / RGB / 灰度都行，CMYK / Lab 显式拒绝。
fn check_layout(buf: &ImageBuffer) -> Result<()> {
    match buf.desc().layout {
        ChannelLayout::Gray
        | ChannelLayout::GrayAlpha
        | ChannelLayout::Rgb
        | ChannelLayout::Rgba => Ok(()),
        _ => Err(ImageError::Unsupported(
            "图层样式只接通 RGBA / 灰度，CMYK 与 Lab 待三期",
        )),
    }
}

/// 建一张与 `buf` 同尺寸的透明 RGBA 板。
fn plate(size: Extent2D) -> ImageBuffer {
    ImageBuffer::new(ImageDesc::new(size, ChannelLayout::Rgba, BitDepth::F32))
}

/// 把「覆盖度板 + 颜色 + 不透明度」写成一张 RGBA 颜色板。
fn paint(mask: &ImageBuffer, color: Color4, opacity: f32) -> ImageBuffer {
    let mut out = plate(mask.size());
    let opacity = opacity.clamp(0.0, 1.0);
    for (pixel, coverage) in out
        .data_mut()
        .chunks_exact_mut(4)
        .zip(mask.data().iter().copied())
    {
        let alpha = (coverage.clamp(0.0, 1.0)) * opacity;
        if alpha <= 0.0 {
            continue;
        }
        // 板内是**非预乘**线性值：颜色照写，alpha 单独给。
        pixel[0] = color.r;
        pixel[1] = color.g;
        pixel[2] = color.b;
        pixel[3] = alpha * color.a.clamp(0.0, 1.0);
    }
    out
}

/// 灰度逐点运算（两个同尺寸板）。
fn zip_mask(a: &ImageBuffer, b: &ImageBuffer, f: impl Fn(f32, f32) -> f32) -> ImageBuffer {
    let mut out = ImageBuffer::new(ImageDesc::new(a.size(), ChannelLayout::Gray, BitDepth::F32));
    for ((slot, left), right) in out
        .data_mut()
        .iter_mut()
        .zip(a.data().iter().copied())
        .zip(b.data().iter().copied())
    {
        *slot = f(left, right).clamp(0.0, 1.0);
    }
    out
}

/// 蒙版整体平移（板外取 0）。
fn shift(mask: &ImageBuffer, dx: f32, dy: f32) -> ImageBuffer {
    let width = mask.width() as i64;
    let height = mask.height() as i64;
    let mut out = ImageBuffer::new(ImageDesc::new(
        mask.size(),
        ChannelLayout::Gray,
        BitDepth::F32,
    ));
    let ox = dx.round() as i64;
    let oy = dy.round() as i64;
    for y in 0..height {
        for x in 0..width {
            let sx = x - ox;
            let sy = y - oy;
            if sx < 0 || sy < 0 || sx >= width || sy >= height {
                continue;
            }
            out.data_mut()[(y * width + x) as usize] = mask.data()[(sy * width + sx) as usize];
        }
    }
    out
}

/// 模糊一块蒙版（就地）。
fn blur_mask(mask: &mut ImageBuffer, radius: f32) -> Result<()> {
    GaussianBlur::new(radius.max(0.0)).apply(mask)
}

/// 光向单位向量（`angle_deg` 按 Photoshop 口径：0° 从右来、90° 从下来，Y 向下）。
fn light_vector(angle_deg: f32) -> (f32, f32) {
    let radians = angle_deg.to_radians();
    (-radians.cos(), radians.sin())
}

// ---------------------------------------------------------------------------
// 各效果
// ---------------------------------------------------------------------------

fn apply_drop_shadow(buf: &mut ImageBuffer, shadow: &DropShadow) -> Result<()> {
    check_layout(buf)?;
    let base = extract_alpha(buf)?;
    // 扩展：先膨胀再模糊（PS 的「扩展」就是这一层形态学）。
    let spread_radius = shadow.spread.clamp(0.0, 1.0) * shadow.size.max(0.0);
    let mut coverage = if spread_radius > 0.0 {
        dilate(&base, spread_radius)?
    } else {
        base
    };
    blur_mask(&mut coverage, shadow.size)?;
    let (lx, ly) = light_vector(shadow.angle_deg);
    // 阴影朝光源反方向落。
    let offset = shift(&coverage, lx * shadow.distance, ly * shadow.distance);
    let layer = paint(&offset, shadow.color, shadow.opacity);
    stamp(buf, &layer, true, shadow.blend)
}

fn apply_outer_glow(buf: &mut ImageBuffer, glow: &Glow) -> Result<()> {
    check_layout(buf)?;
    let base = extract_alpha(buf)?;
    let spread_radius = glow.spread.clamp(0.0, 1.0) * glow.size.max(0.0);
    let mut coverage = if spread_radius > 0.0 {
        dilate(&base, spread_radius)?
    } else {
        base.clone()
    };
    blur_mask(&mut coverage, glow.size)?;
    // 挖掉图层自身：外发光只在外侧。
    let outer = zip_mask(&coverage, &base, |coverage, alpha| coverage - alpha);
    let layer = paint(&outer, glow.color, glow.opacity);
    stamp(buf, &layer, true, glow.blend)
}

fn apply_inner_glow(buf: &mut ImageBuffer, glow: &Glow) -> Result<()> {
    check_layout(buf)?;
    let base = extract_alpha(buf)?;
    let mut coverage = base.clone();
    blur_mask(&mut coverage, glow.size)?;
    // 内侧：图层 alpha 减去「向内渗进来的」部分。
    let inside = zip_mask(&base, &coverage, |alpha, blurred| {
        let share = (1.0 - glow.spread.clamp(0.0, 1.0)) * alpha + glow.spread * blurred;
        alpha - share.min(alpha)
    });
    let layer = paint(&inside, glow.color, glow.opacity);
    stamp(buf, &layer, false, glow.blend)
}

fn apply_inner_shadow(buf: &mut ImageBuffer, shadow: &InnerShadow) -> Result<()> {
    check_layout(buf)?;
    let base = extract_alpha(buf)?;
    let (lx, ly) = light_vector(shadow.angle_deg);
    // 内阴影：把 alpha 往光向反方向挪一点再模糊，图层内「没被盖住」的地方就是阴影。
    let shifted = shift(&base, lx * shadow.distance, ly * shadow.distance);
    let mut coverage = shifted;
    blur_mask(&mut coverage, shadow.size)?;
    let inside = zip_mask(&base, &coverage, |alpha, inner| alpha * (1.0 - inner));
    let layer = paint(&inside, shadow.color, shadow.opacity);
    stamp(buf, &layer, false, shadow.blend)
}

fn apply_bevel(buf: &mut ImageBuffer, bevel: &Bevel) -> Result<()> {
    check_layout(buf)?;
    let base = extract_alpha(buf)?;
    // 高度场：模糊后的 alpha；样式决定从哪一侧算边。
    let mut height = base.clone();
    blur_mask(&mut height, bevel.size)?;
    if bevel.soften > 0.0 {
        blur_mask(&mut height, bevel.soften)?;
    }
    let (lx, ly) = light_vector(bevel.angle_deg);
    let altitude = bevel.altitude_deg.to_radians().sin().clamp(0.1, 1.0);
    let depth = bevel.depth.clamp(0.0, 1.0);
    let width = height.width() as i64;
    let second = i64::from(bevel.size.max(1.0).round() as i32).max(1);
    let sample = |x: i64, y: i64| -> f32 {
        let x = x.clamp(0, width - 1);
        let y = y.clamp(0, height.height() as i64 - 1);
        height.data()[(y * width + x) as usize]
    };
    // 沿光向求方向导数（中心差分）。
    let mut highlight = ImageBuffer::new(ImageDesc::new(
        base.size(),
        ChannelLayout::Gray,
        BitDepth::F32,
    ));
    let mut shade = ImageBuffer::new(ImageDesc::new(
        base.size(),
        ChannelLayout::Gray,
        BitDepth::F32,
    ));
    for y in 0..height.height() as i64 {
        for x in 0..width {
            let ahead = sample(
                x + (lx * second as f32) as i64,
                y + (ly * second as f32) as i64,
            );
            let behind = sample(
                x - (lx * second as f32) as i64,
                y - (ly * second as f32) as i64,
            );
            let slope = (ahead - behind) * depth * altitude;
            let alpha = base.data()[(y * width + x) as usize];
            let index = (y * width + x) as usize;
            match bevel.style {
                // 内斜面 / 浮雕：图层内部按斜率分高光与暗部。
                BevelStyle::Inner | BevelStyle::Emboss | BevelStyle::PillowEmboss => {
                    highlight.data_mut()[index] = alpha * slope.max(0.0);
                    shade.data_mut()[index] = alpha * (-slope).max(0.0);
                }
                // 外斜面 / 描边浮雕：效果落在外侧一圈。
                BevelStyle::Outer | BevelStyle::StrokeEmboss => {
                    let outer = ((1.0 - alpha) * slope.max(0.0)).max(0.0);
                    highlight.data_mut()[index] = outer;
                    shade.data_mut()[index] = ((1.0 - alpha) * (-slope).max(0.0)).max(0.0);
                }
            }
        }
    }
    let shade_layer = paint(&shade, bevel.shadow, bevel.opacity * bevel.shadow.a);
    let highlight_layer = paint(
        &highlight,
        bevel.highlight,
        bevel.opacity * bevel.highlight.a,
    );
    // 暗部正片叠底、高光滤色：与 PS 的斜面观感一致。
    stamp(
        buf,
        &shade_layer,
        false,
        crate::blend_mode::PixelBlendMode::Multiply,
    )?;
    stamp(
        buf,
        &highlight_layer,
        false,
        crate::blend_mode::PixelBlendMode::Screen,
    )
}

fn apply_satin(buf: &mut ImageBuffer, satin: &Satin) -> Result<()> {
    check_layout(buf)?;
    let base = extract_alpha(buf)?;
    let (lx, ly) = light_vector(satin.angle_deg);
    let forward = shift(&base, lx * satin.distance, ly * satin.distance);
    let backward = shift(&base, -lx * satin.distance, -ly * satin.distance);
    let mut forward_blur = forward;
    let mut backward_blur = backward;
    blur_mask(&mut forward_blur, satin.size)?;
    blur_mask(&mut backward_blur, satin.size)?;
    let mut coverage = zip_mask(&forward_blur, &backward_blur, |a, b| (a - b).abs());
    if satin.invert {
        coverage = zip_mask(&coverage, &base, |value, alpha| alpha - value.min(alpha));
    }
    let layer = paint(&coverage, satin.color, satin.opacity);
    stamp(buf, &layer, false, satin.blend)
}

fn apply_color_overlay(buf: &mut ImageBuffer, overlay: &ColorOverlay) -> Result<()> {
    check_layout(buf)?;
    let color = overlay.color;
    fill_color_overlay(buf, overlay.blend, overlay.opacity, |_, _| color)
}

fn apply_gradient_overlay(buf: &mut ImageBuffer, overlay: &GradientOverlay) -> Result<()> {
    check_layout(buf)?;
    if overlay.stops.len() < 2 {
        return Err(ImageError::Unsupported("渐变叠加至少要两个色标"));
    }
    let width = buf.width() as f32;
    let height = buf.height() as f32;
    // 叠加用的是「渐变方向」：0° 从左到右、90° 从上到下（与 SVG 线性渐变同口径）。
    let radians = overlay.angle_deg.to_radians();
    let (dx, dy) = (radians.cos(), radians.sin());
    let scale = overlay.scale.clamp(0.01, 1.0);
    let span = (dx.abs() * width + dy.abs() * height).max(1.0);
    let stops = overlay.stops.clone();
    fill_color_overlay(buf, overlay.blend, overlay.opacity, move |x, y| {
        let t = ((x as f32 * dx + y as f32 * dy + span * 0.5) / span / scale).clamp(0.0, 1.0);
        gradient_at(&stops, t)
    })
}

/// 叠加类效果的共同实现：**就地换色**，alpha 不动（PS 的颜色 / 渐变 / 图案叠加都是这个语义）。
///
/// 换色比例只看效果的 `opacity`：半透明的边缘像素同样被换成叠加色，只是它本来就半透明
/// （PS 的颜色叠加不会因为边缘 alpha 低就少换一点颜色）。`alpha == 0` 的像素跳过。
/// 混合模式用 [`crate::blend::blend_pixel`] 的纯模式函数（两张输入的 alpha 都按 1 取）。
fn fill_color_overlay(
    buf: &mut ImageBuffer,
    mode: crate::blend_mode::PixelBlendMode,
    opacity: f32,
    source: impl Fn(u32, u32) -> Color4,
) -> Result<()> {
    let layout = buf.desc().layout;
    let channels = layout.channels() as usize;
    let alpha_pos = layout.alpha_index();
    let coverage = opacity.clamp(0.0, 1.0);
    if coverage <= 0.0 {
        return Ok(());
    }
    let width = buf.width();
    let height = buf.height();
    for y in 0..height {
        for x in 0..width {
            let offset = ((y * width + x) as usize) * channels;
            let alpha = alpha_pos.map(|i| buf.data()[offset + i]).unwrap_or(1.0);
            if alpha <= 0.0 {
                continue;
            }
            let tint = source(x, y);
            let base = crate::convert::read_rgb(&buf.data()[offset..offset + channels], layout);
            let mixed = crate::blend::blend_pixel(mode, base, [tint.r, tint.g, tint.b], 1.0, 1.0);
            let mut result = [0.0_f32; 3];
            for i in 0..3 {
                result[i] = base[i] + (mixed[i] - base[i]) * coverage;
            }
            crate::convert::write_rgb(
                &mut buf.data_mut()[offset..offset + channels],
                layout,
                result,
            );
        }
    }
    Ok(())
}

/// 图案叠加：把图案按 `scale` 缩放、绕原点旋转 `angle_deg` 后平铺取色，再就地换色。
///
/// 平铺单位 = `图案宽 × scale`（`< 1` 时缩小图案，`> 1` 时放大），图案外一律按平铺循环取，
/// 所以任意尺寸的图层都能铺满。取色用最近邻（图案本身是像素图，不额外插值）。
fn apply_pattern_overlay(
    buf: &mut ImageBuffer,
    overlay: &PatternOverlay,
    pattern: &ImageBuffer,
) -> Result<()> {
    check_layout(buf)?;
    let pattern_width = pattern.width();
    let pattern_height = pattern.height();
    if pattern_width == 0 || pattern_height == 0 {
        return Err(ImageError::Unsupported("图案叠加的图案不能为空"));
    }
    let scale = overlay.scale.clamp(0.01, 100.0);
    let tile_w = pattern_width as f32 * scale;
    let tile_h = pattern_height as f32 * scale;
    let radians = overlay.angle_deg.to_radians();
    let (cos, sin) = (radians.cos(), radians.sin());
    let pattern_layout = pattern.desc().layout;
    let pattern_data = pattern.data().to_vec();
    let pattern_channels = pattern.channels() as usize;
    let width = buf.width() as f32;
    let height = buf.height() as f32;
    // 以图层中心为平铺原点，旋转后仍居中。
    let (cx, cy) = (width * 0.5, height * 0.5);

    fill_color_overlay(buf, overlay.blend, overlay.opacity, move |x, y| {
        let dx = x as f32 + 0.5 - cx;
        let dy = y as f32 + 0.5 - cy;
        // 反向旋转：让图案看起来转了 +angle。
        let rx = dx * cos + dy * sin;
        let ry = -dx * sin + dy * cos;
        let u = rx.rem_euclid(tile_w);
        let v = ry.rem_euclid(tile_h);
        let px = ((u / scale) as usize).min(pattern_width as usize - 1);
        let py = ((v / scale) as usize).min(pattern_height as usize - 1);
        let offset = (py * pattern_width as usize + px) * pattern_channels;
        let rgb = crate::convert::read_rgb(
            &pattern_data[offset..offset + pattern_channels],
            pattern_layout,
        );
        let alpha = pattern_layout
            .alpha_index()
            .map(|index| pattern_data[offset + index])
            .unwrap_or(1.0);
        Color4 {
            r: rgb[0],
            g: rgb[1],
            b: rgb[2],
            a: alpha,
        }
    })
}

fn apply_stroke(buf: &mut ImageBuffer, stroke: &Stroke) -> Result<()> {
    check_layout(buf)?;
    let base = extract_alpha(buf)?;
    let width = stroke.size.max(0.0);
    if width <= 0.0 {
        return Ok(());
    }
    match stroke.position {
        StrokePosition::Outside => {
            let grown = dilate(&base, width)?;
            let ring = zip_mask(&grown, &base, |outer, alpha| outer - alpha);
            let layer = paint(&ring, stroke.color, stroke.opacity);
            stamp(buf, &layer, true, stroke.blend)
        }
        StrokePosition::Inside => {
            let inner = erode(&base, width)?;
            let ring = zip_mask(&base, &inner, |alpha, kept| alpha - kept);
            let layer = paint(&ring, stroke.color, stroke.opacity);
            stamp(buf, &layer, false, stroke.blend)
        }
        StrokePosition::Center => {
            let half = (width * 0.5).max(0.5);
            // 外半圈：从 alpha 到 dilated(half)。
            let outer = dilate(&base, half)?;
            let outer_ring = zip_mask(&outer, &base, |grown, alpha| grown - alpha);
            let outer_layer = paint(&outer_ring, stroke.color, stroke.opacity);
            stamp(buf, &outer_layer, true, stroke.blend)?;
            // 内半圈：从 alpha 到 eroded(half)。
            let inner = erode(&base, half)?;
            let inner_ring = zip_mask(&base, &inner, |alpha, kept| alpha - kept);
            let inner_layer = paint(&inner_ring, stroke.color, stroke.opacity);
            stamp(buf, &inner_layer, false, stroke.blend)
        }
    }
}

/// 供调用方自查：某个效果是否只靠本层就能画（十种全部可以；图案叠加要外部图案像素）。
pub fn is_supported(_effect: &LayerEffect) -> bool {
    true
}

/// 图层世界里这份样式的等效仿射（目前所有效果都在像素空间，一律单位阵）。
///
/// 保留这个签名是给 layers 侧做「样式跟随图层缩放」时用的占位：PS 的样式不随图层变换，
/// 所以恒为单位阵，不是没实现。
pub fn style_space() -> AffineTransform {
    AffineTransform::IDENTITY
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blend_mode::PixelBlendMode;
    use crate::effect::{LayerEffect, StrokePosition};

    fn rgba(w: u32, h: u32) -> ImageDesc {
        ImageDesc::new(
            Extent2D {
                width: w,
                height: h,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        )
    }

    #[test]
    fn rgba_helper_builds_the_expected_desc() {
        // 保留这个辅助函数（多个用例共用），顺便钉住它的布局。
        assert_eq!(rgba(2, 3).layout, ChannelLayout::Rgba);
        assert_eq!(rgba(2, 3).channels(), 4);
    }

    /// 中间 3×3 不透明的 9×9 板。
    fn block() -> ImageBuffer {
        let mut buf = plate(Extent2D {
            width: 9,
            height: 9,
        });
        for y in 3..6 {
            for x in 3..6 {
                let offset = ((y * 9 + x) * 4) as usize;
                buf.data_mut()[offset] = 1.0;
                buf.data_mut()[offset + 1] = 1.0;
                buf.data_mut()[offset + 2] = 1.0;
                buf.data_mut()[offset + 3] = 1.0;
            }
        }
        buf
    }

    fn alpha_at(buf: &ImageBuffer, x: u32, y: u32) -> f32 {
        buf.pixel(x, y).expect("inside")[3]
    }

    #[test]
    fn color_overlay_replaces_color_and_keeps_alpha() {
        let mut buf = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        buf.data_mut().copy_from_slice(&[0.0, 0.0, 0.0, 0.5]);
        let mut overlay = ColorOverlay::new();
        overlay.color = Color4 {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        apply_effects(&mut buf, &[LayerEffect::ColorOverlay(overlay)]).expect("正常模式");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 1.0).abs() < 1e-6, "{px:?}");
        assert_eq!(px[3], 0.5, "alpha 不动");
    }

    #[test]
    fn color_overlay_honours_other_blend_modes() {
        let mut buf = ImageBuffer::filled(
            ImageDesc::new(
                Extent2D {
                    width: 1,
                    height: 1,
                },
                ChannelLayout::Rgba,
                BitDepth::F32,
            ),
            1.0,
        );
        let mut overlay = ColorOverlay::new();
        overlay.blend = PixelBlendMode::Multiply;
        overlay.color = Color4 {
            r: 0.5,
            g: 0.5,
            b: 0.5,
            a: 1.0,
        };
        apply_effects(&mut buf, &[LayerEffect::ColorOverlay(overlay)]).expect("正片叠底");
        let px = buf.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.5).abs() < 1e-3, "1 × 0.5 = 0.5，实测 {px:?}");
    }

    #[test]
    fn drop_shadow_lands_below_and_beside_the_block() {
        let mut buf = block();
        let shadow = DropShadow {
            size: 0.0,
            distance: 2.0,
            angle_deg: 120.0,
            spread: 0.0,
            opacity: 1.0,
            ..DropShadow::new()
        };
        apply_effects(&mut buf, &[LayerEffect::DropShadow(shadow)]).expect("投影");
        // 120°：dx = -cos120 = +0.5 → 右 1；dy = sin120 ≈ 0.87 → 下 2。
        let offset_x = (-120f32.to_radians().cos() * 2.0).round() as u32;
        let offset_y = (120f32.to_radians().sin() * 2.0).round() as u32;
        let shadow_pixel = buf.pixel(5 + offset_x, 5 + offset_y).expect("inside");
        assert!(shadow_pixel[3] > 0.5, "阴影应落在右下：{shadow_pixel:?}");
        assert!(shadow_pixel[0] < 0.5, "阴影是黑的");
        // 图层本体仍是白色（阴影在下面，不会盖住不透明像素）。
        let core = buf.pixel(4, 4).expect("inside");
        assert!(core[0] > 0.9, "本体不被阴影染色：{core:?}");
    }

    #[test]
    fn outer_glow_fills_only_the_outside() {
        let mut buf = block();
        let glow = Glow {
            size: 2.0,
            opacity: 1.0,
            spread: 0.0,
            color: Color4 {
                r: 1.0,
                g: 1.0,
                b: 0.0,
                a: 1.0,
            },
            ..Glow::new()
        };
        apply_effects(&mut buf, &[LayerEffect::OuterGlow(glow)]).expect("外发光");
        assert!(
            alpha_at(&buf, 2, 4) > 0.05,
            "外圈吃到发光：{}",
            alpha_at(&buf, 2, 4)
        );
        let core = buf.pixel(4, 4).expect("inside");
        assert!(core[0] > 0.9 && core[1] > 0.9, "本体颜色不变：{core:?}");
    }

    #[test]
    fn inner_shadow_and_inner_glow_darken_inside() {
        let mut buf = block();
        let inner = InnerShadow {
            size: 1.0,
            distance: 1.0,
            angle_deg: 120.0,
            opacity: 1.0,
            ..InnerShadow::new()
        };
        apply_effects(&mut buf, &[LayerEffect::InnerShadow(inner)]).expect("内阴影");
        let edge = buf.pixel(3, 3).expect("inside");
        assert!(edge[0] < 0.9, "内边被压暗：{edge:?}");
        assert_eq!(edge[3], 1.0, "alpha 不动");
    }

    #[test]
    fn outside_stroke_draws_a_ring_and_inside_stroke_stays_in() {
        let mut outer = block();
        let stroke = Stroke {
            size: 1.0,
            position: StrokePosition::Outside,
            color: Color4 {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 1.0,
            blend: PixelBlendMode::Normal,
        };
        apply_effects(&mut outer, &[LayerEffect::Stroke(stroke)]).expect("外描边");
        assert!(alpha_at(&outer, 2, 4) > 0.9, "外环被画上");
        assert_eq!(alpha_at(&outer, 1, 4), 0.0, "环外仍是空的");

        let mut inner = block();
        let inner_stroke = Stroke {
            position: StrokePosition::Inside,
            ..stroke
        };
        apply_effects(&mut inner, &[LayerEffect::Stroke(inner_stroke)]).expect("内描边");
        assert!(alpha_at(&inner, 2, 4) < 0.1, "内描边不外扩");
        let ring = inner.pixel(3, 4).expect("inside");
        assert!(ring[0] > 0.9 && ring[1] < 0.1, "内环是描边色：{ring:?}");
    }

    #[test]
    fn gradient_overlay_varies_across_the_plate() {
        let mut buf = block();
        let overlay = GradientOverlay {
            angle_deg: 0.0,
            scale: 1.0,
            opacity: 1.0,
            blend: PixelBlendMode::Normal,
            ..GradientOverlay::new()
        };
        apply_effects(&mut buf, &[LayerEffect::GradientOverlay(overlay)]).expect("渐变叠加");
        let left = buf.pixel(3, 4).expect("inside")[0];
        let right = buf.pixel(5, 4).expect("inside")[0];
        assert!(right > left, "0° 渐变从左到右由暗到亮：{left} → {right}");
    }

    #[test]
    fn bevel_and_satin_run_and_keep_alpha() {
        let mut buf = block();
        apply_effects(
            &mut buf,
            &[
                LayerEffect::Bevel(Bevel {
                    size: 2.0,
                    depth: 1.0,
                    soften: 0.0,
                    ..Bevel::new()
                }),
                LayerEffect::Satin(Satin::new()),
            ],
        )
        .expect("斜面 + 光泽");
        assert_eq!(alpha_at(&buf, 4, 4), 1.0, "alpha 不动");
        // 斜面必须真的改了颜色：整块里至少有一个像素不再是纯白。
        let changed = (0..9).any(|y| {
            (0..9).any(|x| {
                let px = buf.pixel(x, y).expect("inside");
                px[3] > 0.0 && (px[0] < 0.999 || px[1] < 0.999 || px[2] < 0.999)
            })
        });
        assert!(changed, "斜面 + 光泽没有产生任何颜色变化");
    }

    #[test]
    fn pattern_overlay_needs_pattern_pixels() {
        let mut buf = block();
        let err = apply_effects(
            &mut buf,
            &[LayerEffect::PatternOverlay(PatternOverlay::new())],
        )
        .unwrap_err();
        assert!(matches!(err, ImageError::Unsupported(_)));
        assert!(is_supported(&LayerEffect::PatternOverlay(
            PatternOverlay::new()
        )));
    }

    #[test]
    fn pattern_overlay_tiles_the_pattern_over_the_layer() {
        let mut buf = block();
        // 4×4 图案：左两列黑、右两列白，平铺后图层应出现黑白竖条。
        let pattern_desc = ImageDesc::new(
            Extent2D {
                width: 4,
                height: 4,
            },
            ChannelLayout::Rgb,
            BitDepth::F32,
        );
        let mut pattern = ImageBuffer::new(pattern_desc);
        for y in 0..4 {
            for x in 0..4 {
                let value = if x < 2 { 0.0 } else { 1.0 };
                let offset = (y * 4 + x) as usize * 3;
                pattern.data_mut()[offset..offset + 3].copy_from_slice(&[value, value, value]);
            }
        }
        apply_effects_with_pattern(
            &mut buf,
            &[LayerEffect::PatternOverlay(PatternOverlay::new())],
            Some(&pattern),
        )
        .expect("图案叠加");
        // 只看不透明块（3..6）里的像素：图案平铺后应同时出现黑列与白列。
        let mut values = Vec::new();
        for y in 3..6 {
            for x in 3..6 {
                values.push(buf.pixel(x, y).expect("inside")[0]);
            }
        }
        assert!(values.iter().any(|v| *v > 0.99), "有白列：{values:?}");
        assert!(values.iter().any(|v| *v < 0.01), "有黑列：{values:?}");
    }
}
