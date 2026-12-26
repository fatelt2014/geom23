//! 像素采样器与图案铺贴（`图像.md` §7，`geom23_generator_2d` 依赖面核查的交接口）。
//!
//! # 为什么在这里
//!
//! 「按浮点坐标取一个像素」是重采样的同一套机器：核（[`ResampleMethod`]）+ 边缘策略
//! （[`EdgeWrap`]）。本模块把 [`crate::resample`] 里私有的取像素路径提升成对外
//! **采样器**，并在此之上给出「瓦片按矩形重复铺贴」（`TilePattern`），供填充 / 图案
//! 叠加 / 纹理读取共用。**不**新增 `sampler` 顶层目录——采样属 `resample` 的职责
//!（`图像.md` §4 没有独立 sampler 模块，§7 只有「缩放插值、旋转、仿射、透视」）。
//!
//! # 坐标口径
//!
//! 与 [`crate::resample`] 一致：**像素 `i` 的中心在整数 `i`**，边界在 `±0.5`
//!（`fx = (x + 0.5) · scale - 0.5`）。所以 `sample(0.0, 0.0)` 取左上角像素中心，
//! `sample(0.5, 0.0)` 落在第 0 / 1 列交界，双线性下是两者各半。
//!
//! 画布侧（`[u, v]` 归一化）走 [`Sampler::sample_uv`]：`u = x / width`，`v = y / height`，
//! 与纹理坐标的「左上原点、Y 向下」一致。
//!
//! # 图案铺贴
//!
//! [`TilePattern`] = 一块瓦片 + 一个画布锚点 + 一个旋转角。取样时先把画布点变到
//! 「瓦片未旋转坐标系」（逆旋转 + 逆平移），再交给采样器按 [`EdgeWrap`] 折回瓦片内。
//! 旋转绕**瓦片锚点**（左上角），不是绕瓦片中心：这样锚点固定，改角度不会让图案整体漂移。

use geom23_contracts::base::Color4;

use crate::buffer::{ImageBuffer, ImageDesc};
use crate::error::{ImageError, Result};
use crate::kernel::{EdgeWrap, ResampleMethod};
use crate::resample::{sample_into_wrapped, SampleSpec};

/// 采样器：一种核 + 一种边缘策略。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sampler {
    method: ResampleMethod,
    wrap: EdgeWrap,
}

impl Sampler {
    /// 指定核与边缘策略。
    pub const fn new(method: ResampleMethod, wrap: EdgeWrap) -> Self {
        Self { method, wrap }
    }

    /// 图案铺贴的默认档：双线性 + 环绕（接缝无断带）。
    pub const fn tiled() -> Self {
        Self::new(ResampleMethod::Bilinear, EdgeWrap::Repeat)
    }

    /// 纹理读取的默认档：双线性 + 夹边（不重复，防止边缘串色）。
    pub const fn clamped() -> Self {
        Self::new(ResampleMethod::Bilinear, EdgeWrap::Clamp)
    }

    /// 当前核。
    pub const fn method(self) -> ResampleMethod {
        self.method
    }

    /// 当前边缘策略。
    pub const fn wrap(self) -> EdgeWrap {
        self.wrap
    }

    /// 1:1 取像素的规格（核 + 边缘策略，展宽比 1）。
    pub(crate) const fn spec(self) -> SampleSpec {
        SampleSpec {
            method: self.method,
            wrap: self.wrap,
            scale: [1.0, 1.0],
        }
    }

    /// 换核（builder 风格）。
    pub const fn with_method(mut self, method: ResampleMethod) -> Self {
        self.method = method;
        self
    }

    /// 换边缘策略（builder 风格）。
    pub const fn with_wrap(mut self, wrap: EdgeWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// 在连续像素坐标 `(x, y)` 处取一个像素（通道数 = 源通道数，`0..=1`，可能越界）。
    ///
    /// 边缘行为由 [`Sampler::wrap`] 决定；源为空时报 `Unsupported`（不返回全 0 冒充）。
    pub fn sample(&self, src: &ImageBuffer, x: f32, y: f32) -> Result<Vec<f32>> {
        if src.width() == 0 || src.height() == 0 {
            return Err(ImageError::Unsupported("采样器: 源缓冲为空"));
        }
        if !x.is_finite() || !y.is_finite() {
            return Err(ImageError::Unsupported("采样器: 采样坐标必须是有限数"));
        }
        let mut out = vec![0.0_f32; usize::from(src.channels())];
        sample_into_wrapped(src, x, y, self.spec(), &mut out);
        Ok(out)
    }

    /// 在归一化坐标 `(u, v)` 处取样（`0..=1` 覆盖整幅，Y 向下）。
    pub fn sample_uv(&self, src: &ImageBuffer, u: f32, v: f32) -> Result<Vec<f32>> {
        let x = u * src.width() as f32 - 0.5;
        let y = v * src.height() as f32 - 0.5;
        self.sample(src, x, y)
    }

    /// 取一个颜色：通道 0–2 → RGB，通道 3 → alpha；不足 4 通道按布局补齐。
    ///
    /// - 1 / 2 通道（灰度）：`rgb = 灰度值`，alpha 取通道 1 或 1.0；
    /// - 3 通道：alpha = 1.0；
    /// - 4 通道及以上：前 4 个通道。
    ///
    /// 返回值是**非预乘线性**（与 `00_doc/00_契约.md` §2.3 一致）。
    pub fn sample_color(&self, src: &ImageBuffer, x: f32, y: f32) -> Result<Color4> {
        if src.width() == 0 || src.height() == 0 {
            return Err(ImageError::Unsupported("采样器: 源缓冲为空"));
        }
        if !x.is_finite() || !y.is_finite() {
            return Err(ImageError::Unsupported("采样器: 采样坐标必须是有限数"));
        }
        let channels = usize::from(src.channels());
        // 热路径零堆分配：1..=4 通道走栈上定长缓冲（纹理逐像素采样每帧百万级调用）。
        if (1..=4).contains(&channels) {
            let mut texel = [0.0_f32; 4];
            sample_into_wrapped(src, x, y, self.spec(), &mut texel[..channels]);
            let (r, g, b, a) = match channels {
                1 => (texel[0], texel[0], texel[0], 1.0),
                2 => (texel[0], texel[0], texel[0], texel[1]),
                3 => (texel[0], texel[1], texel[2], 1.0),
                _ => (texel[0], texel[1], texel[2], texel[3]),
            };
            return Ok(Color4 { r, g, b, a });
        }
        let texel = self.sample(src, x, y)?;
        let take = |index: usize, fallback: f32| texel.get(index).copied().unwrap_or(fallback);
        let (r, g, b, a) = (texel[0], texel[1], texel[2], take(3, 1.0));
        Ok(Color4 { r, g, b, a })
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::tiled()
    }
}

/// 瓦片图案：一块位图按矩形重复铺贴（填充 / 图案叠加 / 纹理读取的共同件）。
///
/// 字段口径：
/// - `tile`：瓦片像素，通道数决定输出通道数；
/// - `origin`：瓦片左上角在画布上的位置（像素，Y 向下）；
/// - `rotation`：**弧度**，绕 `origin` 逆时针（画布 Y 向下时视觉上是顺时针，与
///   `scene2d` / `generator_2d` 的正角方向一致，不另立一套）；
/// - `sampler`：瓦片内如何取样（默认双线性 + 环绕）。
#[derive(Clone, Debug, PartialEq)]
pub struct TilePattern {
    tile: ImageBuffer,
    origin: [f32; 2],
    rotation: f32,
    sampler: Sampler,
}

impl TilePattern {
    /// 新建：锚点 `(0, 0)`、无旋转、双线性 + 环绕。
    ///
    /// 瓦片为空（宽或高为 0）时报 `Unsupported`——空图案铺出来是黑块，属于静默降级。
    pub fn new(tile: ImageBuffer) -> Result<Self> {
        if tile.width() == 0 || tile.height() == 0 {
            return Err(ImageError::Unsupported("图案: 瓦片尺寸不能为 0"));
        }
        Ok(Self {
            tile,
            origin: [0.0, 0.0],
            rotation: 0.0,
            sampler: Sampler::tiled(),
        })
    }

    /// 改锚点（builder 风格）。
    pub fn with_origin(mut self, x: f32, y: f32) -> Result<Self> {
        if !x.is_finite() || !y.is_finite() {
            return Err(ImageError::Unsupported("图案: 锚点必须是有限数"));
        }
        self.origin = [x, y];
        Ok(self)
    }

    /// 改旋转（弧度，builder 风格）。
    pub fn with_rotation(mut self, radians: f32) -> Result<Self> {
        if !radians.is_finite() {
            return Err(ImageError::Unsupported("图案: 旋转角必须是有限数"));
        }
        self.rotation = radians;
        Ok(self)
    }

    /// 换采样器（builder 风格）。
    pub fn with_sampler(mut self, sampler: Sampler) -> Self {
        self.sampler = sampler;
        self
    }

    /// 瓦片像素。
    pub fn tile(&self) -> &ImageBuffer {
        &self.tile
    }

    /// 锚点。
    pub fn origin(&self) -> [f32; 2] {
        self.origin
    }

    /// 旋转（弧度）。
    pub fn rotation(&self) -> f32 {
        self.rotation
    }

    /// 采样器。
    pub fn sampler(&self) -> Sampler {
        self.sampler
    }

    /// 把画布坐标 `(x, y)` 变到瓦片坐标（逆旋转 + 逆平移）。
    pub fn to_tile_space(&self, x: f32, y: f32) -> [f32; 2] {
        let dx = x - self.origin[0];
        let dy = y - self.origin[1];
        if self.rotation == 0.0 {
            return [dx, dy];
        }
        let (sin, cos) = self.rotation.sin_cos();
        // 逆旋转：R(-θ) · (dx, dy)
        [dx * cos + dy * sin, -dx * sin + dy * cos]
    }

    /// 在画布坐标 `(x, y)` 处取一个像素（通道数 = 瓦片通道数）。
    pub fn sample_at(&self, x: f32, y: f32) -> Result<Vec<f32>> {
        let [tx, ty] = self.to_tile_space(x, y);
        self.sampler.sample(&self.tile, tx, ty)
    }

    /// 在画布坐标 `(x, y)` 处取一个颜色（非预乘线性）。
    pub fn color_at(&self, x: f32, y: f32) -> Result<Color4> {
        let [tx, ty] = self.to_tile_space(x, y);
        self.sampler.sample_color(&self.tile, tx, ty)
    }

    /// 把图案铺满 `target`（按目标每个像素中心取样，覆盖写入）。
    ///
    /// 通道数必须与瓦片一致，否则报 `ShapeMismatch`（不截断、不补通道）。
    pub fn fill_into(&self, target: &mut ImageBuffer) -> Result<()> {
        let target_channels = usize::from(target.channels());
        let tile_channels = usize::from(self.tile.channels());
        if target_channels != tile_channels {
            return Err(ImageError::ShapeMismatch {
                context: "TilePattern::fill_into",
                expected: tile_channels,
                got: target_channels,
            });
        }
        if target.width() == 0 || target.height() == 0 {
            return Ok(());
        }
        let width = target.width() as usize;
        let height = target.height() as usize;
        let data = target.data_mut();
        let mut texel = vec![0.0_f32; tile_channels];
        for y in 0..height {
            for x in 0..width {
                let [tx, ty] = self.to_tile_space(x as f32, y as f32);
                sample_into_wrapped(&self.tile, tx, ty, self.sampler.spec(), &mut texel);
                let at = (y * width + x) * tile_channels;
                data[at..at + tile_channels].copy_from_slice(&texel);
            }
        }
        Ok(())
    }

    /// 生成一块铺满的位图（`size` 为新图尺寸，通道 = 瓦片通道）。
    pub fn render(&self, width: u32, height: u32) -> Result<ImageBuffer> {
        if width == 0 || height == 0 {
            return Err(ImageError::Unsupported("图案: 输出尺寸不能为 0"));
        }
        let desc = ImageDesc::new(
            geom23_contracts::base::Extent2D { width, height },
            self.tile.desc().layout,
            self.tile.desc().depth,
        )
        .with_space(self.tile.desc().color.space);
        let mut out = ImageBuffer::new(desc);
        self.fill_into(&mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn gray(values: &[f32], width: u32, height: u32) -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D { width, height },
            ChannelLayout::Gray,
            BitDepth::F32,
        );
        ImageBuffer::from_pixels(desc, values.to_vec()).expect("gray")
    }

    fn rgba() -> ImageBuffer {
        // 2×1：红不透明、绿半透明
        let desc = ImageDesc::new(
            Extent2D {
                width: 2,
                height: 1,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        ImageBuffer::from_pixels(desc, vec![1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.5]).expect("rgba")
    }

    #[test]
    fn nearest_reads_the_pixel_center() {
        let src = gray(&[0.0, 1.0, 1.0, 0.0], 2, 2);
        let sampler = Sampler::new(ResampleMethod::NearestNeighbor, EdgeWrap::Clamp);
        assert_eq!(sampler.sample(&src, 0.0, 0.0).expect("a"), vec![0.0]);
        assert_eq!(sampler.sample(&src, 1.0, 0.0).expect("b"), vec![1.0]);
        assert_eq!(sampler.sample(&src, 1.0, 1.0).expect("c"), vec![0.0]);
        // 0.4 更靠近 0 号中心
        assert_eq!(sampler.sample(&src, 0.4, 0.0).expect("d"), vec![0.0]);
        assert_eq!(sampler.sample(&src, 0.6, 0.0).expect("e"), vec![1.0]);
    }

    #[test]
    fn wrap_modes_change_the_border_behaviour() {
        // 1×3 纵条：0, 0.5, 1；在 y = -1 处取样
        let src = gray(&[0.0, 0.5, 1.0], 1, 3);
        let nearest = ResampleMethod::NearestNeighbor;
        let clamp = Sampler::new(nearest, EdgeWrap::Clamp);
        let repeat = Sampler::new(nearest, EdgeWrap::Repeat);
        let mirror = Sampler::new(nearest, EdgeWrap::Mirror);
        assert_eq!(clamp.sample(&src, 0.0, -1.0).expect("clamp")[0], 0.0);
        assert_eq!(repeat.sample(&src, 0.0, -1.0).expect("repeat")[0], 1.0);
        assert_eq!(mirror.sample(&src, 0.0, -1.0).expect("mirror")[0], 0.0);
        // 3 → Repeat 折到 0（值 0）；Mirror 周期 6 映射 0,1,2,2,1,0 → 3 落到 2（值 1）
        assert_eq!(repeat.sample(&src, 0.0, 3.0).expect("repeat3")[0], 0.0);
        assert_eq!(mirror.sample(&src, 0.0, 3.0).expect("mirror3")[0], 1.0);
    }

    #[test]
    fn bilinear_blends_across_the_seam_with_repeat() {
        // 2×1：[0, 1]；在 x = -0.5（左边界外半格）取双线性
        // Clamp：两侧都夹到 0 号像素 → 0；Repeat：左侧环绕到 1 号像素 → 0.5
        let src = gray(&[0.0, 1.0], 2, 1);
        let repeat = Sampler::tiled();
        let value = repeat.sample(&src, -0.5, 0.0).expect("repeat")[0];
        assert!((value - 0.5).abs() < 1e-6, "{value}");
        let clamp = Sampler::clamped();
        let value = clamp.sample(&src, -0.5, 0.0).expect("clamp")[0];
        assert!((value - 0.0).abs() < 1e-6, "{value}");
    }

    #[test]
    fn sample_uv_maps_the_full_image() {
        let src = gray(&[0.0, 1.0, 1.0, 0.0], 2, 2);
        let sampler = Sampler::new(ResampleMethod::NearestNeighbor, EdgeWrap::Clamp);
        assert_eq!(sampler.sample_uv(&src, 0.25, 0.25).expect("tl")[0], 0.0);
        assert_eq!(sampler.sample_uv(&src, 0.75, 0.25).expect("tr")[0], 1.0);
    }

    #[test]
    fn sample_color_fills_channels_by_layout() {
        let sampler = Sampler::new(ResampleMethod::NearestNeighbor, EdgeWrap::Clamp);
        let color = sampler.sample_color(&rgba(), 1.0, 0.0).expect("rgba");
        assert_eq!(
            color,
            Color4 {
                r: 0.0,
                g: 1.0,
                b: 0.0,
                a: 0.5
            }
        );
        let gray_color = sampler
            .sample_color(&gray(&[0.25], 1, 1), 0.0, 0.0)
            .expect("gray");
        assert_eq!(gray_color.r, 0.25);
        assert_eq!(gray_color.a, 1.0);
    }

    #[test]
    fn empty_sources_and_bad_coordinates_are_rejected() {
        let empty = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 0,
                height: 0,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        ));
        let sampler = Sampler::tiled();
        assert!(matches!(
            sampler.sample(&empty, 0.0, 0.0),
            Err(ImageError::Unsupported(_))
        ));
        let src = gray(&[1.0], 1, 1);
        assert!(matches!(
            sampler.sample(&src, f32::NAN, 0.0),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn tile_pattern_repeats_with_period_of_one_tile() {
        // 2×2 瓦片：[[0,1],[1,0]] → 4×4 铺贴后应与周期 2 一致
        let tile = gray(&[0.0, 1.0, 1.0, 0.0], 2, 2);
        let pattern = TilePattern::new(tile)
            .expect("tile")
            .with_sampler(Sampler::new(
                ResampleMethod::NearestNeighbor,
                EdgeWrap::Repeat,
            ));
        let out = pattern.render(4, 4).expect("render");
        let data = out.data();
        assert_eq!(out.width(), 4);
        for y in 0..4 {
            for x in 0..4 {
                let expected = if (x + y) % 2 == 0 { 0.0 } else { 1.0 };
                let got = data[y * 4 + x];
                assert!((got - expected).abs() < 1e-6, "({x},{y}) = {got}");
            }
        }
    }

    #[test]
    fn tile_origin_shifts_the_pattern() {
        // 2×1 瓦片 [1, 2]：锚点右移 1 后，画布 x=0 落在瓦片 -1（Repeat → 1，值 2）
        let tile = gray(&[1.0, 2.0], 2, 1);
        let pattern = TilePattern::new(tile)
            .expect("tile")
            .with_origin(1.0, 0.0)
            .expect("origin")
            .with_sampler(Sampler::new(
                ResampleMethod::NearestNeighbor,
                EdgeWrap::Repeat,
            ));
        let out = pattern.render(4, 1).expect("render");
        assert_eq!(out.data(), &[2.0, 1.0, 2.0, 1.0]);
    }

    #[test]
    fn rotation_swaps_the_axes() {
        // 2×1 瓦片 [0, 1]，逆时针转 90° 后 x 方向的变化应转到 y 上
        let tile = gray(&[0.0, 1.0], 2, 1);
        let pattern = TilePattern::new(tile)
            .expect("tile")
            .with_rotation(core::f32::consts::FRAC_PI_2)
            .expect("rotation")
            .with_sampler(Sampler::new(
                ResampleMethod::NearestNeighbor,
                EdgeWrap::Repeat,
            ));
        // 未转时 (1, 0) → 瓦片 (1, 0) = 1；转 90° 后画布 (0, 1) 才对上瓦片 (1, 0)
        assert_eq!(pattern.sample_at(1.0, 0.0).expect("before")[0], 0.0);
        assert_eq!(pattern.sample_at(0.0, 1.0).expect("after")[0], 1.0);
    }

    #[test]
    fn pattern_channel_mismatch_is_reported() {
        let tile = gray(&[0.0, 1.0, 1.0, 0.0], 2, 2);
        let pattern = TilePattern::new(tile).expect("tile");
        let mut target = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 2,
                height: 2,
            },
            ChannelLayout::Rgb,
            BitDepth::F32,
        ));
        assert!(matches!(
            pattern.fill_into(&mut target),
            Err(ImageError::ShapeMismatch { .. })
        ));
    }
}
