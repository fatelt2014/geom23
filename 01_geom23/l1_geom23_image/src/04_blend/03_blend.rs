//! 混合求值：27 种模式的逐像素公式 + 缓冲级入口（`图像.md` §6）。
//!
//! 公式按 PDF 32000-1 §11.3（Adobe 分离模式）与 §11.5（非分离模式）实现，
//! 中间一律用 `f32`，与 `图像.md` §6「中间结果 32 位浮点，避免多次混合掉精度」一致。
//!
//! 合成式（非预乘）：
//!
//! ```text
//! Cr = (1 - ab) · Cs + ab · B(Cb, Cs)
//! Co = (1 - as) · Cb + as · Cr
//! Ao = as + ab · (1 - as)
//! ```

use geom23_contracts::color::ColorSpace;
use geom23_contracts::render::PixelRect;

use crate::blend_context::BlendContext;
use crate::blend_mode::PixelBlendMode;
use crate::buffer::ImageBuffer;
use crate::convert::{read_rgb, write_rgb};
use crate::error::{ImageError, Result};
use crate::layout::ChannelLayout;
use crate::mode::BitDepth;

/// 缓冲级混合：`src` 按 `ctx` 混到 `dst` 上（`dst` 当前内容即 backdrop）。
///
/// 前置条件（不满足一律显式报错，不静默降级）：
/// - 尺寸与通道布局一致；
/// - 布局是 `Gray / GrayAlpha / Rgb / Rgba / Cmyk / Cmyka / Lab / LabAlpha`：
///   CMYK / Lab 先经 [`read_rgb`] / [`write_rgb`] 与线性 RGB 互换（混合公式统一在 RGB 上算，
///   算完写回原布局，所以印刷与 Lab 文档也能直接用）；
/// - 两侧都在**线性**空间（先经 [`crate::convert::convert_color`] 迁过来）；
/// - `Dissolve` 按 `ctx.seed` 的确定性随机源逐像素量化 alpha。
pub fn blend(dst: &mut ImageBuffer, src: &ImageBuffer, ctx: &BlendContext) -> Result<()> {
    let size = dst.size();
    blend_rect(
        dst,
        src,
        ctx,
        PixelRect {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        },
    )
}

/// 缓冲级混合的区域版：只把 `rect` 覆盖的像素混到 `dst` 上，区域外原样不动。
///
/// 语义、校验与 [`blend`] 完全一致（`blend` 就是整幅区域的 [`blend_rect`]）；多出来的只是
/// 「只算这块像素」——隔离组整层里常常只有一小块有内容，按包围盒混合能省掉全幅的读写。
/// `rect` 按像素格解释（`x` / `y` 是列号 / 行号，`width` / `height` 是列数 / 行数），
/// 越出缓冲的部分自动裁掉；裁完为空直接返回成功。
///
/// `Dissolve` 的确定性随机源按「区域内的像素、行优先」逐个推进，所以只混某块区域的
/// 结果只由这块区域决定，与整幅混合后再裁出来不是同一串随机数。
pub fn blend_rect(
    dst: &mut ImageBuffer,
    src: &ImageBuffer,
    ctx: &BlendContext,
    rect: PixelRect,
) -> Result<()> {
    if dst.size() != src.size() {
        return Err(ImageError::ShapeMismatch {
            context: "blend 的宽高",
            expected: dst.desc().samples(),
            got: src.desc().samples(),
        });
    }
    if dst.desc().layout != src.desc().layout {
        return Err(ImageError::Unsupported(
            "混合要求两侧通道布局一致，先经 convert_mode 统一",
        ));
    }

    let layout = dst.desc().layout;

    if dst.desc().color.space != ColorSpace::Linear || src.desc().color.space != ColorSpace::Linear
    {
        return Err(ImageError::Unsupported(
            "混合要求线性空间：先经 convert_color 迁到 Linear",
        ));
    }

    let channels = layout.channels() as usize;
    let alpha_pos = layout.alpha_index();
    let opacity = ctx.effective_opacity();
    let mode = ctx.blend;
    let clamp_output = !dst.desc().depth.is_float();
    let mut rng = if mode == PixelBlendMode::Dissolve {
        Some(DissolveRng::new(ctx.seed))
    } else {
        None
    };

    let (x0, y0, x1, y1) = match clip_rect(rect, dst.size()) {
        Some(range) => range,
        None => return Ok(()),
    };
    let dst_is_f32 = dst.desc().depth == BitDepth::F32;
    let src_is_f32 = src.desc().depth == BitDepth::F32;
    let fast_normal = layout == ChannelLayout::Rgba
        && mode == PixelBlendMode::Normal
        && opacity >= 1.0
        && dst_is_f32
        && src_is_f32;
    let width = dst.width() as usize;
    let dst_data = dst.data_mut();
    let src_data = src.data();

    // 快路径：RGBA / F32、Normal、不透明度 1——隔离组逐层叠加的最常见情形（2D 场景每帧要对
    // 每层做一次全幅 blend，通用循环里逐像素 match 布局 + 通用混合公式是全幅开销的大头）。
    // 公式与通用循环逐位同口径：Normal 下 Cr = Cs，Co = (1 - as)·Cb + as·Cs，Ao = as + ab·(1 - as)；
    // F32 缓冲不夹取（`clamp_output == false`）；源 alpha 为 0 的像素不动目标（通用循环里结果也是原值）。
    // 按行切片后只扫 `x0..x1` 这段：区域外一个像素都不碰。
    if fast_normal {
        let row_len = width * 4;
        for y in y0..y1 {
            let start = y * row_len + x0 * 4;
            let end = y * row_len + x1 * 4;
            let dst_row = &mut dst_data[start..end];
            let src_row = &src_data[start..end];
            for (dst_px, src_px) in dst_row.chunks_exact_mut(4).zip(src_row.chunks_exact(4)) {
                let source_alpha = src_px[3];
                if source_alpha <= 0.0 {
                    continue;
                }
                let keep = 1.0 - source_alpha;
                dst_px[0] = dst_px[0] * keep + src_px[0] * source_alpha;
                dst_px[1] = dst_px[1] * keep + src_px[1] * source_alpha;
                dst_px[2] = dst_px[2] * keep + src_px[2] * source_alpha;
                dst_px[3] = source_alpha + dst_px[3] * keep;
            }
        }
        return Ok(());
    }

    for y in y0..y1 {
        let start = (y * width + x0) * channels;
        let end = (y * width + x1) * channels;
        let dst_row = &mut dst_data[start..end];
        let src_row = &src_data[start..end];
        for (dst_px, src_px) in dst_row
            .chunks_exact_mut(channels)
            .zip(src_row.chunks_exact(channels))
        {
            let backdrop = read_rgb(dst_px, layout);
            let source = read_rgb(src_px, layout);
            let backdrop_alpha = alpha_pos.map(|i| dst_px[i]).unwrap_or(1.0);
            let mut source_alpha = alpha_pos.map(|i| src_px[i]).unwrap_or(1.0) * opacity;

            // 溶解：按随机数把半透明量化成 0 / 1，分布仍等于原 alpha。
            if let Some(rng) = rng.as_mut() {
                source_alpha = if rng.next_f32() < source_alpha {
                    1.0
                } else {
                    0.0
                };
            }

            let out = blend_pixel(mode, backdrop, source, backdrop_alpha, source_alpha);
            write_rgb(dst_px, layout, out);

            if let Some(i) = alpha_pos {
                dst_px[i] = source_alpha + backdrop_alpha * (1.0 - source_alpha);
            }
            if clamp_output {
                for slot in dst_px.iter_mut() {
                    *slot = slot.clamp(0.0, 1.0);
                }
            }
        }
    }

    Ok(())
}

/// 把像素矩形裁到 `size` 内，返回半开区间 `(x0, y0, x1, y1)`；裁完为空返回 `None`。
fn clip_rect(
    rect: PixelRect,
    size: geom23_contracts::base::Extent2D,
) -> Option<(usize, usize, usize, usize)> {
    if rect.width == 0 || rect.height == 0 {
        return None;
    }
    let x0 = u64::from(rect.x).min(u64::from(size.width));
    let y0 = u64::from(rect.y).min(u64::from(size.height));
    let x1 = u64::from(rect.x)
        .saturating_add(u64::from(rect.width))
        .min(u64::from(size.width));
    let y1 = u64::from(rect.y)
        .saturating_add(u64::from(rect.height))
        .min(u64::from(size.height));
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    Some((x0 as usize, y0 as usize, x1 as usize, y1 as usize))
}

/// 溶解用的确定性随机源（xorshift64\*，与 [`crate::noise`] 同一算法，种子 0 会被替换）。
struct DissolveRng {
    state: u64,
}

impl DissolveRng {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    fn next_f32(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        let value = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((value >> 40) as f32) / (1_u32 << 24) as f32
    }
}

/// 单个像素的混合结果（非预乘线性值），不含 alpha 输出。
pub fn blend_pixel(
    mode: PixelBlendMode,
    backdrop: [f32; 3],
    source: [f32; 3],
    backdrop_alpha: f32,
    source_alpha: f32,
) -> [f32; 3] {
    let mixed = if mode.is_non_separable() {
        non_separable(mode, backdrop, source)
    } else {
        [
            separable(mode, backdrop[0], source[0]),
            separable(mode, backdrop[1], source[1]),
            separable(mode, backdrop[2], source[2]),
        ]
    };

    let mut out = [0.0_f32; 3];
    for i in 0..3 {
        let cr = source[i] * (1.0 - backdrop_alpha) + backdrop_alpha * mixed[i];
        out[i] = backdrop[i] * (1.0 - source_alpha) + source_alpha * cr;
    }
    out
}

/// 单像素「源压目标」（Normal、非预乘、线性）：把 `color`（RGB 线性）按 `alpha` 覆盖度原地叠进 `dst` 的 `(x, y)`。
///
/// 写法与 [`blend_pixel`] 的 `Normal` 档同义，差别是直接把 alpha 一起按非预乘源压目标写回缓冲：
/// `A = α + A_dst·(1−α)`，`C = (C_src·α + C_dst·A_dst·(1−α)) / A`。
/// 越界、`alpha <= 0`、非 4 通道或非有限值时不做任何修改并返回 `false`；写回返回 `true`。
pub fn over_pixel(dst: &mut ImageBuffer, x: u32, y: u32, color: [f32; 3], alpha: f32) -> bool {
    if !alpha.is_finite() || alpha <= 0.0 || color.iter().any(|c| !c.is_finite()) {
        return false;
    }
    let Some(pixel) = dst.pixel_mut(x, y) else {
        return false;
    };
    if pixel.len() != 4 {
        return false;
    }
    let alpha = alpha.clamp(0.0, 1.0);
    let dst_alpha = pixel[3].clamp(0.0, 1.0);
    let out_alpha = alpha + dst_alpha * (1.0 - alpha);
    if out_alpha <= f32::EPSILON {
        pixel[3] = 0.0;
        return true;
    }
    let keep = dst_alpha * (1.0 - alpha);
    for index in 0..3 {
        pixel[index] = (color[index] * alpha + pixel[index] * keep) / out_alpha;
    }
    pixel[3] = out_alpha;
    true
}

/// 以 `color`（线性 RGB）按 `alpha` 实心填充浮点像素矩形 `[x0, x1) × [y0, y1)`。
///
/// 像素覆盖率按矩形与像素格 `[x, x+1) × [y, y+1)` 的重叠面积算（连续边缘抗锯齿，不再 floor/ceil
/// 到整像素硬边）；越界像素夹到画幅内，逐像素走 [`over_pixel`]。
/// 参数非有限、`alpha <= 0` 或矩形为空时不动缓冲。用于选中框、把手方块、屏幕叠加层等小面积落笔。
pub fn fill_rect_px(
    dst: &mut ImageBuffer,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    color: [f32; 3],
    alpha: f32,
) {
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite())
        || color.iter().any(|c| !c.is_finite())
        || !alpha.is_finite()
        || alpha <= 0.0
    {
        return;
    }
    let left = x0.min(x1);
    let right = x0.max(x1);
    let top = y0.min(y1);
    let bottom = y0.max(y1);
    let width = f64::from(dst.width());
    let height = f64::from(dst.height());
    let clipped_left = left.clamp(0.0, width);
    let clipped_right = right.clamp(0.0, width);
    let clipped_top = top.clamp(0.0, height);
    let clipped_bottom = bottom.clamp(0.0, height);
    if clipped_right <= clipped_left || clipped_bottom <= clipped_top {
        return;
    }
    let px0 = clipped_left.floor() as u32;
    let px1 = clipped_right.ceil() as u32;
    let py0 = clipped_top.floor() as u32;
    let py1 = clipped_bottom.ceil() as u32;
    for y in py0..py1 {
        let overlap_y = (clipped_bottom.min(f64::from(y) + 1.0) - clipped_top.max(f64::from(y))).max(0.0);
        if overlap_y <= 0.0 {
            continue;
        }
        for x in px0..px1 {
            let overlap_x = (clipped_right.min(f64::from(x) + 1.0) - clipped_left.max(f64::from(x))).max(0.0);
            if overlap_x <= 0.0 {
                continue;
            }
            let coverage = (overlap_x * overlap_y) as f32;
            let _ = over_pixel(dst, x, y, color, alpha * coverage);
        }
    }
}

/// 线段像素笔刷：按线段到像素中心的距离做解析覆盖率（半宽 `thickness / 2`，至少 0.5px），
/// 颜色线性 RGB、`over_pixel` 混色。连续抗锯齿，不会出现阶梯状锯齿；参数非有限时不动缓冲。
pub fn stroke_line_px(
    dst: &mut ImageBuffer,
    a: [f64; 2],
    b: [f64; 2],
    color: [f32; 3],
    thickness: f64,
) {
    if !(a[0].is_finite()
        && a[1].is_finite()
        && b[0].is_finite()
        && b[1].is_finite()
        && thickness.is_finite())
    {
        return;
    }
    let half = (thickness * 0.5).max(0.5);
    let pad = half + 1.0;
    let width = f64::from(dst.width());
    let height = f64::from(dst.height());
    let x0 = (a[0].min(b[0]) - pad).floor().clamp(0.0, width) as u32;
    let x1 = (a[0].max(b[0]) + pad).ceil().clamp(0.0, width) as u32;
    let y0 = (a[1].min(b[1]) - pad).floor().clamp(0.0, height) as u32;
    let y1 = (a[1].max(b[1]) + pad).ceil().clamp(0.0, height) as u32;
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length_sq = dx * dx + dy * dy;
    for y in y0..y1 {
        for x in x0..x1 {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            let t = if length_sq > 0.0 {
                (((px - a[0]) * dx + (py - a[1]) * dy) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let nearest_x = a[0] + dx * t;
            let nearest_y = a[1] + dy * t;
            let distance = ((px - nearest_x).powi(2) + (py - nearest_y).powi(2)).sqrt();
            let coverage = (half + 0.5 - distance).clamp(0.0, 1.0) as f32;
            if coverage <= 0.0 {
                continue;
            }
            let _ = over_pixel(dst, x, y, color, coverage);
        }
    }
}

/// 分离模式：`B(Cb, Cs)`，逐通道独立。
fn separable(mode: PixelBlendMode, cb: f32, cs: f32) -> f32 {
    match mode {
        PixelBlendMode::Normal | PixelBlendMode::Dissolve => cs,
        PixelBlendMode::Darken => cb.min(cs),
        PixelBlendMode::Multiply => cb * cs,
        PixelBlendMode::ColorBurn => color_burn(cb, cs),
        PixelBlendMode::LinearBurn => (cb + cs - 1.0).max(0.0),
        PixelBlendMode::Lighten => cb.max(cs),
        PixelBlendMode::Screen => 1.0 - (1.0 - cb) * (1.0 - cs),
        PixelBlendMode::ColorDodge => color_dodge(cb, cs),
        PixelBlendMode::LinearDodgeAdd => (cb + cs).min(1.0),
        PixelBlendMode::Overlay => hard_light(cs, cb),
        PixelBlendMode::SoftLight => soft_light(cb, cs),
        PixelBlendMode::HardLight => hard_light(cs, cb),
        PixelBlendMode::VividLight => vivid_light(cb, cs),
        PixelBlendMode::LinearLight => (cb + 2.0 * cs - 1.0).clamp(0.0, 1.0),
        PixelBlendMode::PinLight => {
            if cs <= 0.5 {
                cb.min(2.0 * cs)
            } else {
                cb.max(2.0 * (cs - 0.5))
            }
        }
        PixelBlendMode::HardMix => {
            if cb + cs >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        PixelBlendMode::Difference => (cb - cs).abs(),
        PixelBlendMode::Exclusion => cb + cs - 2.0 * cb * cs,
        PixelBlendMode::Subtract => (cb - cs).max(0.0),
        PixelBlendMode::Divide => {
            if cs <= 0.0 {
                1.0
            } else {
                (cb / cs).min(1.0)
            }
        }
        // 非分离模式由 `non_separable` 处理，走到这里说明调用方绕过了 `is_non_separable`。
        _ => cs,
    }
}

/// 颜色加深。
fn color_burn(cb: f32, cs: f32) -> f32 {
    if cs <= 0.0 {
        0.0
    } else if cb >= 1.0 {
        1.0
    } else {
        1.0 - ((1.0 - cb) / cs).min(1.0)
    }
}

/// 颜色减淡。
fn color_dodge(cb: f32, cs: f32) -> f32 {
    if cs >= 1.0 {
        1.0
    } else if cb <= 0.0 {
        0.0
    } else {
        (cb / (1.0 - cs)).min(1.0)
    }
}

/// 强光（`a` 是决定分支的通道）。
fn hard_light(a: f32, b: f32) -> f32 {
    if a <= 0.5 {
        2.0 * a * b
    } else {
        1.0 - 2.0 * (1.0 - a) * (1.0 - b)
    }
}

/// 柔光（PDF 的 `d(cb)` 版本，与 Photoshop 一致）。
fn soft_light(cb: f32, cs: f32) -> f32 {
    let d = if cb <= 0.25 {
        ((16.0 * cb - 12.0) * cb + 4.0) * cb
    } else {
        cb.sqrt()
    };
    if cs <= 0.5 {
        cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
    } else {
        cb + (2.0 * cs - 1.0) * (d - cb)
    }
}

/// 亮光：暗侧走颜色加深、亮侧走颜色减淡。
fn vivid_light(cb: f32, cs: f32) -> f32 {
    if cs <= 0.5 {
        color_burn(cb, 2.0 * cs)
    } else {
        color_dodge(cb, 2.0 * (cs - 0.5))
    }
}

/// 非分离模式：先按整色算 `B(Cb, Cs)`。
fn non_separable(mode: PixelBlendMode, cb: [f32; 3], cs: [f32; 3]) -> [f32; 3] {
    match mode {
        PixelBlendMode::DarkerColor => {
            if lum(cb) <= lum(cs) {
                cb
            } else {
                cs
            }
        }
        PixelBlendMode::LighterColor => {
            if lum(cb) >= lum(cs) {
                cb
            } else {
                cs
            }
        }
        PixelBlendMode::Hue => set_lum(set_sat(cs, sat(cb)), lum(cb)),
        PixelBlendMode::Saturation => set_lum(set_sat(cb, sat(cs)), lum(cb)),
        PixelBlendMode::Color => set_lum(cs, lum(cb)),
        PixelBlendMode::Luminosity => set_lum(cb, lum(cs)),
        _ => cs,
    }
}

/// 亮度（PDF 的 `Lum`，权重 0.3 / 0.59 / 0.11）。
fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// 饱和度（`max - min`）。
fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

/// 把整色挪到指定亮度并夹回可表示范围（PDF `ClipColor` / `SetLum`）。
fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    clip_color([c[0] + d, c[1] + d, c[2] + d])
}

/// 夹回 `0..=1`，保持亮度不变（PDF `ClipColor`）。
fn clip_color(c: [f32; 3]) -> [f32; 3] {
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    let mut out = c;
    if n < 0.0 {
        for slot in out.iter_mut() {
            *slot = l + (*slot - l) * l / (l - n);
        }
    }
    if x > 1.0 {
        for slot in out.iter_mut() {
            *slot = l + (*slot - l) * (1.0 - l) / (x - l);
        }
    }
    out
}

/// 把整色挪到指定饱和度（PDF `SetSat`）。
fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let mut order = [0_usize, 1, 2];
    order.sort_by(|a, b| {
        c[*a]
            .partial_cmp(&c[*b])
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    let (min_i, mid_i, max_i) = (order[0], order[1], order[2]);
    let (c_min, c_mid, c_max) = (c[min_i], c[mid_i], c[max_i]);

    let mut out = c;
    if c_max > c_min {
        out[mid_i] = (c_mid - c_min) * s / (c_max - c_min);
        out[max_i] = s;
    } else {
        out[mid_i] = 0.0;
        out[max_i] = 0.0;
    }
    out[min_i] = 0.0;
    out
}

/// 不透明整数像素矩形的覆盖写快路。
///
/// 仅当 `dst` 是四通道 RGBA、`alpha == 1.0` 且 `[x0, x1] × [y0, y1]` 都落在整数像素边界时生效：
/// 直接把目标区域覆盖成 `[r, g, b, 1]`，返回 `true`；任一条件不满足返回 `false`，
/// 由调用方回落到 [`fill_rect_px`] 的解析面积混合（保留亚像素抗锯齿与半透明）。
pub fn fill_rect_opaque_integer(
    dst: &mut ImageBuffer,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    color: [f32; 3],
    alpha: f32,
) -> bool {
    if dst.channels() != 4
        || alpha != 1.0
        || !(x0.is_finite()
            && y0.is_finite()
            && x1.is_finite()
            && y1.is_finite()
            && color.iter().all(|channel| channel.is_finite()))
        || x0.fract() != 0.0
        || y0.fract() != 0.0
        || x1.fract() != 0.0
        || y1.fract() != 0.0
    {
        return false;
    }
    let width = i64::from(dst.width());
    let height = i64::from(dst.height());
    let left = x0.min(x1).round() as i64;
    let right = x0.max(x1).round() as i64;
    let top = y0.min(y1).round() as i64;
    let bottom = y0.max(y1).round() as i64;
    let cx0 = left.clamp(0, width);
    let cy0 = top.clamp(0, height);
    let cx1 = right.clamp(0, width);
    let cy1 = bottom.clamp(0, height);
    if cx0 >= cx1 || cy0 >= cy1 {
        return true;
    }
    let pixel = [color[0], color[1], color[2], 1.0_f32];
    let stride = dst.width() as usize * 4;
    let data = dst.data_mut();
    for y in cy0..cy1 {
        let start = y as usize * stride + cx0 as usize * 4;
        let end = start + (cx1 - cx0) as usize * 4;
        for channel in data[start..end].chunks_exact_mut(4) {
            channel.copy_from_slice(&pixel);
        }
    }
    true
}

/// 把预乘 RGBA 像素块按 `dst = src + dst · (1 − α)` 叠到不透明目标矩形 `[x0, x0+w) × [y0, y0+h)`。
///
/// `source` 是紧排行主序的 `width × height × 4` 预乘像素（`rgb` 已乘过 alpha），目标 alpha 保持原值；
/// `α <= 0` 的像素跳过。目标不是 RGBA、源切片长度不足或矩形为空时返回 `false`（不动缓冲），
/// 正常叠完返回 `true`。越出目标画幅的部分自动裁掉。
pub fn blit_premultiplied_rgba(
    dst: &mut ImageBuffer,
    x0: u32,
    y0: u32,
    width: u32,
    height: u32,
    source: &[f32],
) -> bool {
    if dst.channels() != 4 || width == 0 || height == 0 {
        return false;
    }
    let required = width as usize * height as usize * 4;
    if source.len() < required {
        return false;
    }
    let copy_w = width.min(dst.width().saturating_sub(x0)) as usize;
    let copy_h = height.min(dst.height().saturating_sub(y0)) as usize;
    if copy_w == 0 || copy_h == 0 {
        return true;
    }
    let stride = dst.width() as usize * 4;
    let data = dst.data_mut();
    for row in 0..copy_h {
        let target_row = (y0 as usize + row) * stride + x0 as usize * 4;
        let source_row = row * width as usize * 4;
        let out = &mut data[target_row..target_row + copy_w * 4];
        let src = &source[source_row..source_row + copy_w * 4];
        for (dst_pixel, src_pixel) in out.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            let alpha = src_pixel[3];
            if alpha <= 0.0 {
                continue;
            }
            let keep = 1.0 - alpha;
            dst_pixel[0] = src_pixel[0] + dst_pixel[0] * keep;
            dst_pixel[1] = src_pixel[1] + dst_pixel[1] * keep;
            dst_pixel[2] = src_pixel[2] + dst_pixel[2] * keep;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc};
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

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

    fn solid(desc: ImageDesc, px: [f32; 4]) -> ImageBuffer {
        let mut buf = ImageBuffer::new(desc);
        for chunk in buf.data_mut().chunks_exact_mut(4) {
            chunk.copy_from_slice(&px);
        }
        buf
    }

    #[test]
    fn multiply_is_product() {
        let mut dst = solid(rgba(1, 1), [1.0, 1.0, 1.0, 1.0]);
        let src = solid(rgba(1, 1), [0.5, 0.25, 0.0, 1.0]);
        blend(
            &mut dst,
            &src,
            &BlendContext::isolated(1.0, PixelBlendMode::Multiply),
        )
        .expect("multiply is wired");
        let px = dst.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.5).abs() < 1e-6);
        assert!((px[1] - 0.25).abs() < 1e-6);
        assert_eq!(px[2], 0.0);
        assert_eq!(px[3], 1.0);
    }

    #[test]
    fn normal_with_half_alpha_is_a_lerp() {
        let mut dst = solid(rgba(1, 1), [1.0, 1.0, 1.0, 1.0]);
        let src = solid(rgba(1, 1), [0.0, 0.0, 0.0, 0.5]);
        blend(&mut dst, &src, &BlendContext::normal()).expect("normal is wired");
        let px = dst.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.5).abs() < 1e-6, "{px:?}");
        assert!((px[3] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn fast_normal_path_skips_transparent_pixels_and_lerps_opaque() {
        // 快路径（RGBA / F32 / Normal / 不透明度 1）口径与通用循环一致：
        // 第 0 像素源半透明 → 按 alpha 插值；第 1 像素源全透明 → 目标原值不动。
        let mut dst = ImageBuffer::new(rgba(2, 1));
        dst.data_mut()
            .copy_from_slice(&[0.2, 0.4, 0.6, 0.5, 0.2, 0.4, 0.6, 0.5]);
        let mut src = ImageBuffer::new(rgba(2, 1));
        src.data_mut()
            .copy_from_slice(&[1.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0]);
        blend(&mut dst, &src, &BlendContext::normal()).expect("normal is wired");
        let first = dst.pixel(0, 0).expect("inside");
        assert!((first[0] - 0.6).abs() < 1e-6, "{first:?}");
        assert!((first[1] - 0.2).abs() < 1e-6, "{first:?}");
        assert!((first[2] - 0.55).abs() < 1e-6, "{first:?}");
        assert!((first[3] - 0.75).abs() < 1e-6, "{first:?}");
        let second = dst.pixel(1, 0).expect("inside");
        assert_eq!(
            [second[0], second[1], second[2], second[3]],
            [0.2, 0.4, 0.6, 0.5],
            "透明源像素不改目标"
        );
    }

    #[test]
    fn opacity_scales_source_alpha() {
        let mut dst = solid(rgba(1, 1), [1.0, 1.0, 1.0, 1.0]);
        let src = solid(rgba(1, 1), [0.0, 0.0, 0.0, 1.0]);
        blend(
            &mut dst,
            &src,
            &BlendContext::isolated(0.25, PixelBlendMode::Normal),
        )
        .expect("normal is wired");
        let px = dst.pixel(0, 0).expect("inside");
        assert!((px[0] - 0.75).abs() < 1e-6, "{px:?}");
    }

    #[test]
    fn pristine_dst_ignores_backdrop_for_screen() {
        // backdrop 全 0 时任何模式都等价于 source 按 alpha 合成。
        let dst = solid(rgba(1, 1), [0.0, 0.0, 0.0, 0.0]);
        let src = solid(rgba(1, 1), [0.5, 0.5, 0.5, 1.0]);
        for mode in PixelBlendMode::ALL {
            if mode == PixelBlendMode::Dissolve {
                continue;
            }
            let mut work = dst.clone();
            blend(&mut work, &src, &BlendContext::isolated(1.0, mode))
                .expect("all but dissolve are wired");
            let px = work.pixel(0, 0).expect("inside");
            if !mode.is_non_separable() {
                assert!((px[0] - 0.5).abs() < 1e-5, "{mode:?} -> {px:?}");
            }
            assert!((px[3] - 1.0).abs() < 1e-6, "{mode:?} alpha");
        }
    }

    #[test]
    fn luminosity_keeps_backdrop_hue() {
        let out = blend_pixel(
            PixelBlendMode::Color,
            [0.2, 0.4, 0.8],
            [0.9, 0.1, 0.1],
            1.0,
            1.0,
        );
        let out_lum = lum(out);
        assert!((out_lum - lum([0.2, 0.4, 0.8])).abs() < 1e-4, "{out:?}");
    }

    #[test]
    fn cmyk_blend_goes_through_rgb() {
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Cmyk,
            BitDepth::F32,
        );
        let mut dst = ImageBuffer::new(desc);
        let mut src = ImageBuffer::new(desc);
        // 纯青、纯洋红（C=1 / M=1），正常模式应得到「青 + 洋红」的 RGB 结果再写回 CMYK。
        dst.data_mut().copy_from_slice(&[1.0, 0.0, 0.0, 0.0]);
        src.data_mut().copy_from_slice(&[0.0, 1.0, 0.0, 0.0]);
        blend(
            &mut dst,
            &src,
            &BlendContext::isolated(1.0, PixelBlendMode::Normal),
        )
        .expect("cmyk 混合");
        let rgb = crate::convert::read_rgb(dst.data(), ChannelLayout::Cmyk);
        assert!(rgb[1] < 0.02, "G 被压掉：{rgb:?}");
        assert!(rgb[0] > 0.98 && rgb[2] > 0.98, "R / B 仍在：{rgb:?}");
    }

    #[test]
    fn dissolve_is_deterministic_and_quantizes_alpha() {
        let dst = solid(rgba(8, 8), [1.0, 1.0, 1.0, 0.0]);
        let src = solid(rgba(8, 8), [0.0, 0.0, 0.0, 0.5]);
        let ctx = BlendContext::isolated(1.0, PixelBlendMode::Dissolve).with_seed(42);
        let mut first = dst.clone();
        let mut second = dst.clone();
        blend(&mut first, &src, &ctx).expect("溶解");
        blend(&mut second, &src, &ctx).expect("溶解");
        assert_eq!(first.data(), second.data(), "同种子必须同结果");
        // alpha 只会是 0 或 1，且两种都出现（8×8 = 64 个像素，0.5 概率）。
        let alphas: Vec<f32> = first.data().chunks_exact(4).map(|px| px[3]).collect();
        assert!(
            alphas
                .iter()
                .all(|a| a.abs() < 1e-6 || (a - 1.0).abs() < 1e-6),
            "{alphas:?}"
        );
        assert!(alphas.iter().any(|a| *a > 0.5), "有像素被保留");
        assert!(alphas.iter().any(|a| *a < 0.5), "有像素被丢掉");
    }

    #[test]
    fn blend_rect_matches_full_blend_inside_and_leaves_outside_untouched() {
        let dst = solid(rgba(8, 8), [1.0, 1.0, 1.0, 1.0]);
        let src = solid(rgba(8, 8), [0.0, 0.0, 0.0, 0.5]);
        let ctx = BlendContext::isolated(1.0, PixelBlendMode::Normal);
        let rect = PixelRect {
            x: 2,
            y: 3,
            width: 3,
            height: 2,
        };
        let mut full = dst.clone();
        blend(&mut full, &src, &ctx).expect("整幅混合");
        let mut regional = dst.clone();
        blend_rect(&mut regional, &src, &ctx, rect).expect("区域混合");
        for y in 0..8u32 {
            for x in 0..8u32 {
                let offset = ((y * 8 + x) * 4) as usize;
                let inside = x >= rect.x
                    && x < rect.x + rect.width
                    && y >= rect.y
                    && y < rect.y + rect.height;
                let expected = if inside {
                    &full.data()[offset..offset + 4]
                } else {
                    &dst.data()[offset..offset + 4]
                };
                assert_eq!(
                    &regional.data()[offset..offset + 4],
                    expected,
                    "({x},{y}) 区域混合应与整幅混合的区域部分逐位一致、区域外保持原值"
                );
            }
        }
    }

    #[test]
    fn fill_rect_opaque_integer_overwrites_only_integral_opaque_rect() {
        let mut dst = solid(rgba(4, 3), [0.25, 0.25, 0.25, 1.0]);
        assert!(fill_rect_opaque_integer(
            &mut dst,
            1.0,
            1.0,
            3.0,
            3.0,
            [1.0, 0.0, 0.0],
            1.0
        ));
        assert_eq!(dst.pixel(0, 0).unwrap(), &[0.25, 0.25, 0.25, 1.0]);
        assert_eq!(dst.pixel(1, 1).unwrap(), &[1.0, 0.0, 0.0, 1.0]);
        assert_eq!(dst.pixel(2, 2).unwrap(), &[1.0, 0.0, 0.0, 1.0]);
        assert_eq!(dst.pixel(3, 1).unwrap(), &[0.25, 0.25, 0.25, 1.0]);
        // 非整数边界或半透明不接快路。
        assert!(!fill_rect_opaque_integer(
            &mut dst,
            0.5,
            0.0,
            2.0,
            1.0,
            [1.0, 1.0, 1.0],
            1.0
        ));
        assert!(!fill_rect_opaque_integer(
            &mut dst,
            0.0,
            0.0,
            2.0,
            1.0,
            [1.0, 1.0, 1.0],
            0.8
        ));
        assert_eq!(dst.pixel(1, 1).unwrap(), &[1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn blit_premultiplied_rgba_sources_over_opaque_target_and_clips() {
        let mut dst = solid(rgba(3, 1), [0.0, 1.0, 0.0, 1.0]);
        // 2×1 源：第一像素半透明红（预乘），第二像素全透明。
        let src = [0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0];
        // 起点 x=2，只容得下 1 列，应当裁掉第二列而不越界。
        assert!(blit_premultiplied_rgba(&mut dst, 2, 0, 2, 1, &src));
        assert_eq!(dst.pixel(0, 0).unwrap(), &[0.0, 1.0, 0.0, 1.0]);
        let out = dst.pixel(2, 0).unwrap();
        assert!((out[0] - 0.5).abs() < 1e-6, "r={}", out[0]);
        assert!((out[1] - 0.5).abs() < 1e-6, "g={}", out[1]);
        assert_eq!(out[3], 1.0);
        // 源长度不足显式拒绝。
        assert!(!blit_premultiplied_rgba(
            &mut dst,
            0,
            0,
            2,
            1,
            &[0.0; 4]
        ));
    }
}
