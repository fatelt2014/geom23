// 代码风格鸿蒙化：模块说明、命名与错误口径按鸿蒙 Rust 工程约定维护。
//! 契约纹理采样器 [`TextureSampler`] 的像素域实现（看板 `## geom23_render`「13 贴图位」裁定）。
//!
//! # 为什么在 `geom23_image`
//!
//! 采样属像素域能力（重采样核 + 取路 + 色彩空间解码），由本库实现契约入口；
//! `geom23_render` / `geom23_soft` 只认契约 trait、不依赖本库——由上层（l4 / 产品壳）把
//! [`ImageTextureSampler`] 以 `&dyn TextureSampler` 注入，能力层之间仍零依赖。
//!
//! # 口径
//!
//! - 句柄表：`TextureHandle(u64)` → 已解码的**线性、非预乘**位图（与契约 §2.3 同口径，
//!   与 `geom23_soft::path::ColorTarget` 一致）；未登记 / 已驱逐的句柄返回 `None`；
//! - 采样坐标：`uv ∈ 0..1`，左上原点、v 向下（契约 [`TextureSampler::sample_binding`] 约定），
//!   折成像素坐标 `(u·w − 0.5, v·h − 0.5)`（像素中心在整数格，与 [`Sampler::sample_uv`] 同式）；
//! - 取路：`channel != Rgb` 时把选中通道**复制到 r/g/b 三路**（a 原样保留），标量通道取 `.r`；
//! - 色彩空间：`Srgb` 对 r/g/b 逐路按共享 sRGB 解码 LUT 转线性（a 不解码）；`Raw` / `Linear` 原样透传。

use std::collections::HashMap;

use geom23_contracts::base::Color4;
use geom23_contracts::gpu_resource::TextureHandle;
use geom23_contracts::material::{
    SourceColorSpace, TextureBinding, TextureChannel, TextureSampler,
};

use crate::buffer::ImageBuffer;
use crate::kernel::{EdgeWrap, ResampleMethod};
use crate::sampler::Sampler;
use crate::transfer::srgb_to_linear_lut;

/// 句柄表 + 采样核的 [`TextureSampler`] 实现。
#[derive(Clone, Debug)]
pub struct ImageTextureSampler {
    images: HashMap<u64, ImageBuffer>,
    sampler: Sampler,
}

impl Default for ImageTextureSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageTextureSampler {
    /// 空句柄表 + 默认采样核（双线性、边缘 clamp：纹理坐标越界取边界像素，不循环铺贴）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            images: HashMap::new(),
            sampler: Sampler::new(ResampleMethod::Bilinear, EdgeWrap::Clamp),
        }
    }

    /// 换采样核（最近邻 / 双线性 / 边缘策略由调用方定）。
    #[must_use]
    pub fn with_sampler(mut self, sampler: Sampler) -> Self {
        self.sampler = sampler;
        self
    }

    /// 登记一张位图（线性、非预乘）；返回同句柄旧值（若存在）。
    pub fn insert(&mut self, handle: TextureHandle, image: ImageBuffer) -> Option<ImageBuffer> {
        self.images.insert(handle.0, image)
    }

    /// 驱逐一个句柄（GPU 侧释放后同步调这里；此后采样该句柄返回 `None`）。
    pub fn remove(&mut self, handle: TextureHandle) -> Option<ImageBuffer> {
        self.images.remove(&handle.0)
    }

    /// 已登记的句柄数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.images.len()
    }

    /// 句柄表是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    /// 某句柄当前是否在表内。
    #[must_use]
    pub fn contains(&self, handle: TextureHandle) -> bool {
        self.images.contains_key(&handle.0)
    }
}

/// 取路：选中通道复制到 r/g/b（a 保留）；`Rgb` 原样。
#[inline]
fn apply_channel(color: Color4, channel: TextureChannel) -> Color4 {
    let value = match channel {
        TextureChannel::Rgb => return color,
        TextureChannel::R => color.r,
        TextureChannel::G => color.g,
        TextureChannel::B => color.b,
        TextureChannel::A => color.a,
    };
    Color4 {
        r: value,
        g: value,
        b: value,
        a: color.a,
    }
}

/// 色彩空间：`Srgb` 逐路解码（a 不解码），其余原样。
#[inline]
fn decode_color_space(color: Color4, color_space: SourceColorSpace) -> Color4 {
    match color_space {
        SourceColorSpace::Srgb => Color4 {
            r: srgb_to_linear_lut(color.r),
            g: srgb_to_linear_lut(color.g),
            b: srgb_to_linear_lut(color.b),
            a: color.a,
        },
        SourceColorSpace::Raw | SourceColorSpace::Linear => color,
    }
}

/// RGBA 双线性采样并把 RGB 从 sRGB 解码为线性；Alpha 保持原始线性/数据值。
#[inline]
fn sample_rgba_srgb_bilinear(image: &ImageBuffer, x: f32, y: f32) -> Color4 {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let width_i64 = width as i64;
    let height_i64 = height as i64;
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;

    let cx0 = EdgeWrap::Clamp.fold(x0, width_i64) as usize;
    let cx1 = EdgeWrap::Clamp.fold(x0 + 1, width_i64) as usize;
    let cy0 = EdgeWrap::Clamp.fold(y0, height_i64) as usize;
    let cy1 = EdgeWrap::Clamp.fold(y0 + 1, height_i64) as usize;

    let stride = width * 4;
    let data = image.data();
    let o00 = cy0 * stride + cx0 * 4;
    let o10 = cy0 * stride + cx1 * 4;
    let o01 = cy1 * stride + cx0 * 4;
    let o11 = cy1 * stride + cx1 * 4;
    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    let mut channels = [0.0_f32; 4];
    for c in 0..4 {
        let sampled = data[o00 + c] * w00
            + data[o10 + c] * w10
            + data[o01 + c] * w01
            + data[o11 + c] * w11;
        channels[c] = if c < 3 {
            srgb_to_linear_lut(sampled)
        } else {
            sampled
        };
    }
    Color4 {
        r: channels[0],
        g: channels[1],
        b: channels[2],
        a: channels[3],
    }
}

impl TextureSampler for ImageTextureSampler {
    #[inline]
    fn sample_binding(&self, binding: &TextureBinding, uv: [f32; 2]) -> Option<Color4> {
        let image = self.images.get(&binding.texture.0)?;
        let width = image.width() as f32;
        let height = image.height() as f32;
        if width <= 0.0 || height <= 0.0 || !uv[0].is_finite() || !uv[1].is_finite() {
            return None;
        }

        // 动画 / 着色器最常见路径：RGBA、RGB 通道、sRGB 解码、双线性夹边。
        // 直接按固定四条纹素计算，避免通用采样器的通道循环、`Result` 与动态核分派；
        // 数学顺序与 `sample_into_wrapped` 的 1:1 Bilinear 快路径一致。
        if binding.channel == TextureChannel::Rgb
            && binding.color_space == SourceColorSpace::Srgb
            && image.channels() == 4
            && self.sampler.method() == ResampleMethod::Bilinear
            && self.sampler.wrap() == EdgeWrap::Clamp
        {
            return Some(sample_rgba_srgb_bilinear(
                image,
                uv[0] * width - 0.5,
                uv[1] * height - 0.5,
            ));
        }

        let color = self
            .sampler
            .sample_color(image, uv[0] * width - 0.5, uv[1] * height - 0.5)
            .ok()?;
        // 先取路再解色彩空间：数据图（Srgb 编码的合图很少见）也按同一顺序，口径写死在这里。
        Some(decode_color_space(
            apply_channel(color, binding.channel),
            binding.color_space,
        ))
    }

    fn is_bound(&self, binding: &TextureBinding) -> bool {
        self.images.contains_key(&binding.texture.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;

    fn four_pixels() -> ImageBuffer {
        // 4×1：红(α0.5) / 绿 / 蓝 / 灰(0.5, α0.25)
        let texels: [f32; 16] = [
            1.0, 0.0, 0.0, 0.5, // col 0
            0.0, 1.0, 0.0, 1.0, // col 1
            0.0, 0.0, 1.0, 1.0, // col 2
            0.5, 0.5, 0.5, 0.25, // col 3
        ];
        ImageBuffer::from_texels(
            Extent2D {
                width: 4,
                height: 1,
            },
            4,
            &texels,
        )
        .expect("4×1 四通道位图")
    }

    fn nearest_sampler() -> ImageTextureSampler {
        ImageTextureSampler::new().with_sampler(Sampler::new(
            ResampleMethod::NearestNeighbor,
            EdgeWrap::Clamp,
        ))
    }

    #[test]
    fn channel_extraction_replicates_the_selected_lane() {
        let mut table = nearest_sampler();
        table.insert(TextureHandle(1), four_pixels());
        // 第 1 列（绿，G=1）像素中心 u=(1+0.5)/4=0.375。
        let g = table
            .sample_binding(
                &TextureBinding::raw(TextureHandle(1), TextureChannel::G),
                [0.375, 0.5],
            )
            .expect("句柄 1 已登记");
        assert_eq!((g.r, g.g, g.b), (1.0, 1.0, 1.0), "选中通道复制到三路");
        assert_eq!(g.a, 1.0);

        // 第 0 列（红，α=0.5）：取 A 路得 α 复制三路；取 R 路得 1。
        let a = table
            .sample_binding(
                &TextureBinding::raw(TextureHandle(1), TextureChannel::A),
                [0.125, 0.5],
            )
            .expect("句柄 1 已登记");
        assert_eq!((a.r, a.g, a.b), (0.5, 0.5, 0.5));
        let r = table
            .sample_binding(&TextureBinding::rgb(TextureHandle(1)), [0.125, 0.5])
            .expect("句柄 1 已登记");
        assert_eq!((r.r, r.g, r.b), (1.0, 0.0, 0.0), "Rgb 三路原样");
        assert_eq!(r.a, 0.5, "alpha 不参与取路、也不被解码");
    }

    #[test]
    fn srgb_bindings_are_decoded_to_linear_and_raw_is_not() {
        let mut table = nearest_sampler();
        table.insert(TextureHandle(2), four_pixels());
        // 第 3 列灰 0.5。
        let raw = table
            .sample_binding(
                &TextureBinding::raw(TextureHandle(2), TextureChannel::R),
                [0.875, 0.5],
            )
            .expect("句柄 2 已登记");
        assert_eq!(raw.r, 0.5, "raw 不解码");
        let srgb = table
            .sample_binding(&TextureBinding::rgb(TextureHandle(2)), [0.875, 0.5])
            .expect("句柄 2 已登记");
        assert!((srgb.r - crate::transfer::srgb_to_linear(0.5)).abs() < 1e-6);
        assert!(srgb.r < 0.5, "sRGB 0.5 解码后是线性 ~0.214");
        assert_eq!(srgb.a, 0.25, "alpha 不随 sRGB 解码");
    }

    #[test]
    fn missing_or_evicted_handles_return_none_instead_of_a_constant() {
        let mut table = nearest_sampler();
        let binding = TextureBinding::rgb(TextureHandle(9));
        assert!(!table.is_bound(&binding));
        assert!(
            table.sample_binding(&binding, [0.5, 0.5]).is_none(),
            "未登记句柄不得回退常数"
        );

        table.insert(TextureHandle(9), four_pixels());
        assert!(table.is_bound(&binding));
        assert!(table.sample_binding(&binding, [0.5, 0.5]).is_some());

        table.remove(TextureHandle(9));
        assert!(!table.is_bound(&binding));
        assert!(
            table.sample_binding(&binding, [0.5, 0.5]).is_none(),
            "已驱逐句柄不得回退常数"
        );
        assert!(table.is_empty());
    }

    #[test]
    fn the_image_sampler_is_a_contract_texture_sampler() {
        fn assert_sampler<T: TextureSampler>() {}
        assert_sampler::<ImageTextureSampler>();
    }
}
