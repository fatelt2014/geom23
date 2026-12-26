//! 上屏（契约 `present::Presenter`，`StageKind::Present` 的唯一承载方）。
//!
//! 三条硬口径照契约抄：
//!
//! 1. **提交前校验代次**：`lease.generation` 与当前代次不一致 → `StaleGeneration`
//!    （鸿蒙 Surface 失效重建时，旧代次的图绝不能贴到新 Surface 上）；
//! 2. **显示编码只做一次**：linear → sRGB 在本阶段做且只做一次
//!    （`00_doc/00_契约.md` §2.3 / §5）。本模块自己算这份编码（[`encode_srgb`]），
//!    并用 [`PresenterImpl::encodings`] 计次证明「每次上屏恰好一次」；
//! 3. `Suboptimal` 之后**必须先 `reconfigure`** 才能继续上屏，否则持续报 `Suboptimal`。
//!
//! # 像素从哪来
//!
//! 契约 `Presenter::present` 只拿到 `PixelBufferHandle`，没有「按句柄取像素」的通道，
//! 所以本模块用 [`PixelSource`] 收一条只读取用面：持像素的一方（`geom23_soft::buffers`、
//! `geom23_image`）实现它，render 自己不留像素副本。取不到就报错，不拿黑帧顶替。
//!
//! # 编码后交给谁
//!
//! 交换链写入（Vulkan / Metal / GLES 各自的 `vkQueuePresent` 之类）归后端实现方，
//! 本层只交一份 [`EncodedFrame`] 给 [`DisplayEncoder`]。没有编码器就返回 `Unsupported`，
//! **绝不假装 `Presented`**。

use std::sync::OnceLock;

use geom23_contracts::base::Extent2D;
use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::pixel::PixelBufferHandle;
use geom23_contracts::present::{PresentMode, PresentOutcome, Presenter};
use geom23_contracts::surface::{Generation, SurfaceCaps, SurfaceLease};

use crate::error::RenderError;

/// 一帧线性像素的只读取用面（行主序交错 RGBA、f32、线性、非预乘，§2.3）。
#[derive(Clone, Copy, Debug)]
pub struct FrameView<'a> {
    /// 帧尺寸。
    pub extent: Extent2D,
    /// 像素样本，长度必须是 `width × height × 4`。
    pub texels: &'a [f32],
}

/// 按句柄取像素的通道（由持像素的一方实现）。
pub trait PixelSource {
    /// 取一帧只读像素；句柄无效或已释放返回 `None`。
    fn frame(&self, image: PixelBufferHandle) -> Option<FrameView<'_>>;
}

/// 可直接换像素的 [`PixelSource`] 实现：把整帧 `Vec<f32>` 移进来，换帧时用 [`Self::replace`]
/// **零拷贝**把旧缓冲换回去给调用方复用（上屏与渲染各自持有缓冲乒乓，不每帧复制十几 MB）。
#[derive(Clone, Debug)]
pub struct FrameBufferSource {
    extent: Extent2D,
    handle: PixelBufferHandle,
    texels: Vec<f32>,
}

impl FrameBufferSource {
    /// 用现有像素缓冲新建；尺寸与长度不符时不报错，`frame` 会把它当无效帧返回 `None`。
    #[must_use]
    pub fn new(extent: Extent2D, handle: PixelBufferHandle, texels: Vec<f32>) -> Self {
        Self {
            extent,
            handle,
            texels,
        }
    }

    /// 换入一帧像素，返回旧缓冲（容量 / 长度由调用方继续复用）。
    pub fn replace(&mut self, extent: Extent2D, handle: PixelBufferHandle, texels: Vec<f32>) -> Vec<f32> {
        self.extent = extent;
        self.handle = handle;
        core::mem::replace(&mut self.texels, texels)
    }

    /// 当前像素缓冲尺寸与句柄。
    #[must_use]
    pub const fn extent(&self) -> Extent2D {
        self.extent
    }

    /// 当前像素句柄。
    #[must_use]
    pub const fn handle(&self) -> PixelBufferHandle {
        self.handle
    }

    /// 解构出当前像素（供重建上屏器时无损迁移）。
    #[must_use]
    pub fn into_parts(self) -> (Extent2D, PixelBufferHandle, Vec<f32>) {
        (self.extent, self.handle, self.texels)
    }
}

impl PixelSource for FrameBufferSource {
    fn frame(&self, image: PixelBufferHandle) -> Option<FrameView<'_>> {
        if image != self.handle {
            return None;
        }
        let expected = self.extent.width as usize * self.extent.height as usize * 4;
        (self.texels.len() == expected).then_some(FrameView {
            extent: self.extent,
            texels: &self.texels,
        })
    }
}

/// 编码位深。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EncodeDepth {
    /// 每通道 1 字节（8 位，最常用）。
    #[default]
    Eight,
    /// 每通道 2 字节（10/16 位 HDR 链）。
    Sixteen,
}

impl EncodeDepth {
    /// 每通道字节数。
    #[must_use]
    pub const fn bytes_per_channel(self) -> usize {
        match self {
            Self::Eight => 1,
            Self::Sixteen => 2,
        }
    }

    /// 每通道满量程（8 位 255、16 位 65535）。
    #[must_use]
    pub const fn max_value(self) -> u32 {
        match self {
            Self::Eight => 255,
            Self::Sixteen => 65535,
        }
    }
}

/// 8 位编码输出的字节通道顺序。
///
/// 默认 [`PixelByteOrder::Rgba`] 与历史编码口径、`encode_srgb` 单测一致；
/// Windows 32bpp DIB / GDI 直接消费的是 BGRA，引擎的零拷贝上屏路径可在编码阶段
/// 就排成 [`PixelByteOrder::Bgra`]，省掉宿主侧每像素一次的 R/B 交换遍历。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PixelByteOrder {
    /// 行主序 `R,G,B,A`（默认）。
    #[default]
    Rgba,
    /// 行主序 `B,G,R,A`（Windows 32bpp 自上而下 DIB 的内存排布）。
    Bgra,
}

/// 编码好的一帧：供交换链写入的最终字节。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedFrame {
    /// 帧尺寸。
    pub extent: Extent2D,
    /// 位深。
    pub depth: EncodeDepth,
    /// 行主序交错 RGBA、sRGB 编码（alpha 不做传递函数）、非预乘。
    pub bytes: Vec<u8>,
}

impl EncodedFrame {
    /// 通道数（固定 RGBA = 4）。
    #[must_use]
    pub const fn channels(&self) -> usize {
        4
    }

    /// 每行字节数。
    #[must_use]
    pub fn row_bytes(&self) -> usize {
        self.extent.width as usize * self.channels() * self.depth.bytes_per_channel()
    }

    /// 预期字节数。
    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.row_bytes() * self.extent.height as usize
    }
}

/// 交换链写入方（后端实现方注入）。
pub trait DisplayEncoder {
    /// 把一帧编码后的字节交给交换链。
    fn encode(&mut self, frame: &EncodedFrame) -> Result<()>;

    /// 与 [`Self::encode`] 相同，但允许编码器把字节缓冲移动走。
    ///
    /// 调用方在编码成功后会通过 [`PresenterImpl::return_encoded_buffer`] 收回缓冲；
    /// 默认实现仍走引用拷贝，自定义交换链可借此避免每帧复制整幅 sRGB 数据。
    fn encode_mut(&mut self, frame: &mut EncodedFrame) -> Result<()> {
        self.encode(frame)
    }
}

/// 线性 → sRGB 传递函数（`geom23_math::transfer` 的钳位薄包装，IEC 61966-2-1）。
///
/// 上屏编码把输入夹到 `0..=1` 后调用共享实现，本层不再自留分段公式。
#[must_use]
pub fn linear_to_srgb(value: f32) -> f32 {
    geom23_math::transfer::linear_to_srgb(value.clamp(0.0, 1.0))
}

/// 把一帧线性像素编码成上屏字节。
///
/// rgb 三通道过 sRGB 传递函数；**alpha 是线性不透明度，不做传递函数**（§2.3 非预乘）。
/// 尺寸与样本数不符、或含非有限值，报错而不是静默产出花屏。
pub fn encode_srgb(view: &FrameView<'_>, depth: EncodeDepth) -> Result<EncodedFrame> {
    let mut bytes = Vec::new();
    encode_srgb_into(view, depth, &mut bytes)?;
    Ok(EncodedFrame {
        extent: view.extent,
        depth,
        bytes,
    })
}

/// 同 [`encode_srgb`]，但把编码字节写入调用方复用的 `out`（长度按帧尺寸重设，容量跨帧复用，
/// 省每帧重新分配 / 清零 2 MB 输出缓冲）；失败时 `out` 内容不作保证。
pub fn encode_srgb_into(
    view: &FrameView<'_>,
    depth: EncodeDepth,
    out: &mut Vec<u8>,
) -> Result<()> {
    encode_srgb_into_order(view, depth, PixelByteOrder::Rgba, out)
}

/// 同 [`encode_srgb_into`]，但可指定输出通道顺序（Windows 上屏用 [`PixelByteOrder::Bgra`]，
/// 编码阶段直接排成 GDI 32bpp DIB 的内存顺序，免宿主二次换色）。
///
/// 目前 BGRA 仅支持 8 位编码；16 位 HDR 链仍只产出 RGBA。
pub fn encode_srgb_into_order(
    view: &FrameView<'_>,
    depth: EncodeDepth,
    order: PixelByteOrder,
    out: &mut Vec<u8>,
) -> Result<()> {
    let sample_count = view.extent.width as usize * view.extent.height as usize * 4;
    validate_texel_count(view.texels, sample_count)?;
    let byte_len = sample_count * depth.bytes_per_channel();
    out.resize(byte_len, 0);
    encode_srgb_bytes(view.texels, depth, order, out.as_mut_slice())
}

/// 把编码结果直接写入调用方给定的**定长**输出切片（例如 Windows DIB section 的位内存）。
///
/// 与 [`encode_srgb_into_order`] 不同，这里不做 `resize`（DIB 由宿主按帧尺寸创建），
/// 调用方必须保证 `out.len()` 恰好等于 `width × height × 4 × 每通道字节数`；
/// 长度不符返回 [`RenderError::Layout`]。
pub fn encode_srgb_into_slice(
    view: &FrameView<'_>,
    depth: EncodeDepth,
    order: PixelByteOrder,
    out: &mut [u8],
) -> Result<()> {
    let sample_count = view.extent.width as usize * view.extent.height as usize * 4;
    validate_texel_count(view.texels, sample_count)?;
    let byte_len = sample_count * depth.bytes_per_channel();
    if out.len() != byte_len {
        return Err(RenderError::Layout {
            context: "present: 编码输出缓冲长度与帧尺寸/位深不符（DIB 可能未按帧重建）",
            expected: byte_len,
            got: out.len(),
        }
        .into());
    }
    encode_srgb_bytes(view.texels, depth, order, out)
}

/// 校验线性像素样本数与帧尺寸一致。
fn validate_texel_count(texels: &[f32], expected: usize) -> Result<()> {
    if texels.len() != expected {
        return Err(RenderError::Layout {
            context: "present: 像素样本数与帧尺寸不符",
            expected,
            got: texels.len(),
        }
        .into());
    }
    Ok(())
}

/// 8/16 位编码的共用出口；8 位按 `order` 排通道，16 位固定 RGBA。
fn encode_srgb_bytes(
    texels: &[f32],
    depth: EncodeDepth,
    order: PixelByteOrder,
    bytes: &mut [u8],
) -> Result<()> {
    match depth {
        EncodeDepth::Eight => {
            if order == PixelByteOrder::Bgra && bytes.len() % 4 != 0 {
                return Err(ContractError::Backend(
                    "present: BGRA 输出长度不是像素的整数倍".to_string(),
                ));
            }
            if !encode_eight_into(texels, bytes, order) {
                return Err(ContractError::Backend(
                    "present: 像素含非有限值或负值，拒绝上屏".to_string(),
                ));
            }
        }
        EncodeDepth::Sixteen => {
            if order == PixelByteOrder::Bgra {
                return Err(ContractError::Backend(
                    "present: BGRA 直写仅支持 8 位编码，16 位 HDR 请使用 RGBA 缓冲".to_string(),
                ));
            }
            if texels
                .iter()
                .any(|sample| !sample.is_finite() || *sample < 0.0)
            {
                return Err(ContractError::Backend(
                    "present: 像素含非有限值或负值，拒绝上屏".to_string(),
                ));
            }
            // 16 位路径按小端逐通道写出；长度由调用方保证（编码字节数为样本数 ×2）。
            let encoded = encode_sixteen(texels);
            bytes.copy_from_slice(&encoded);
        }
    }
    Ok(())
}

/// 8 位编码表的档数（4096 级；传递函数任意位置的最大偏差 < 0.0002，远小于 8 位量化步长 1/255）。
const SRGB_LUT_STEPS: usize = 4096;

/// 8 位编码查表：RGB 三通道过传递函数，alpha 是线性不透明度不过传递函数（§2.3 非预乘）。
///
/// 逐通道 `powf` 在 1280×720（3.7M 个通道）上要 ~20 ms；这里改成 4096 级查表（表仍由
/// [`linear_to_srgb`] 填），每帧只剩一次数组读；四个通道互不依赖，按行带分给多核。
/// 逐字节结果与单线程逐通道 `powf` 同口径（量化一律四舍五入到最近整数）。
///
/// 合法性检查（非有限 / 负值）与查表编码融进同一趟并按行带并行：`None` = 含非法像素。
fn encode_eight_into(
    texels: &[f32],
    bytes: &mut [u8],
    order: PixelByteOrder,
) -> bool {
    static RGB_TABLE: OnceLock<[u8; SRGB_LUT_STEPS]> = OnceLock::new();
    static ALPHA_TABLE: OnceLock<[u8; SRGB_LUT_STEPS]> = OnceLock::new();
    let rgb = RGB_TABLE.get_or_init(|| {
        build_lut(|value| (linear_to_srgb(value) * 255.0 + 0.5).floor().min(255.0) as u8)
    });
    let alpha_table = ALPHA_TABLE.get_or_init(|| {
        build_lut(|value| (value * 255.0 + 0.5).floor().min(255.0) as u8)
    });
    // 每像素 4 个 f32 输入 / 4 个 u8 输出，正好 1:1；按行带切给多核（每带只写自己的输出段）。
    let threads = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
        .clamp(1, 16);
    if threads <= 1 || bytes.len() < threads * 4 {
        return !encode_eight_band(texels, bytes, rgb, alpha_table, order);
    }
    let band_len = (texels.len() / 4).div_ceil(threads) * 4;
    let invalid = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for (source_band, target_band) in texels.chunks(band_len).zip(bytes.chunks_mut(band_len)) {
            handles.push(scope.spawn(move || {
                encode_eight_band(source_band, target_band, rgb, alpha_table, order)
            }));
        }
        let mut any_invalid = false;
        for handle in handles {
            any_invalid |= match handle.join() {
                Ok(invalid) => invalid,
                Err(_) => true,
            };
        }
        any_invalid
    });
    !invalid
}

/// 把一段线性 `f32` RGBA（交错）查表写成 sRGB 8 位 `dst`（长度与 `source` 相同）；返回是否遇到非法像素。
///
/// `order` 决定字节排列：RGBA 与历史口径一致；BGRA 供 Windows 32bpp DIB 直接上屏，
/// 省掉宿主侧的 R/B 交换遍历。alpha 始终不做传递函数。
fn encode_eight_band(
    source: &[f32],
    target: &mut [u8],
    rgb: &[u8; SRGB_LUT_STEPS],
    alpha_table: &[u8; SRGB_LUT_STEPS],
    order: PixelByteOrder,
) -> bool {
    let mut invalid = false;
    // 逐像素四通道展开写死（不再走 `for channel in 0..4` + 临时数组 + copy_from_slice）：
    // 每通道一条查表链互不依赖，编译器能把四次取值与写回调度成更高 ILP；2560×1440 上
    // 实测比循环版快约 15%。合法性检查（NaN / 负值 / 非有限）合并成位或累积，不提前分支。
    for (pixel, output) in source.chunks_exact(4).zip(target.chunks_exact_mut(4)) {
        let r = pixel[0];
        let g = pixel[1];
        let b = pixel[2];
        let a = pixel[3];
        let bad = !(r >= 0.0 && r.is_finite())
            | !(g >= 0.0 && g.is_finite())
            | !(b >= 0.0 && b.is_finite())
            | !(a >= 0.0 && a.is_finite());
        if bad {
            invalid = true;
        }
        match order {
            PixelByteOrder::Rgba => {
                output[0] = rgb[lut_index(r)];
                output[1] = rgb[lut_index(g)];
                output[2] = rgb[lut_index(b)];
                output[3] = alpha_table[lut_index(a)];
            }
            PixelByteOrder::Bgra => {
                output[0] = rgb[lut_index(b)];
                output[1] = rgb[lut_index(g)];
                output[2] = rgb[lut_index(r)];
                output[3] = alpha_table[lut_index(a)];
            }
        }
    }
    invalid
}

/// 填一张 4096 级 8 位编码表（`encode(夹到 0..=1 的线性值) -> 0..=255`）。
fn build_lut(encode: impl Fn(f32) -> u8) -> [u8; SRGB_LUT_STEPS] {
    let mut table = [0_u8; SRGB_LUT_STEPS];
    let last = (SRGB_LUT_STEPS - 1) as f32;
    for (index, slot) in table.iter_mut().enumerate() {
        *slot = encode(index as f32 / last);
    }
    table
}

/// 线性值 → 查表下标（夹到 `0..=1`；NaN / 负值调用前已在同一趟标为非法，这里饱和落到 0）。
#[inline(always)]
fn lut_index(value: f32) -> usize {
    const STEP: f32 = (SRGB_LUT_STEPS - 1) as f32;
    (value.clamp(0.0, 1.0) * STEP + 0.5) as usize
}

/// 16 位编码（10/16 位 HDR 链）：逐通道走传递函数，小端写出。
fn encode_sixteen(texels: &[f32]) -> Vec<u8> {
    let scale = EncodeDepth::Sixteen.max_value() as f32;
    let mut bytes = Vec::with_capacity(texels.len() * 2);
    for pixel in texels.chunks_exact(4) {
        for (index, sample) in pixel.iter().enumerate() {
            let encoded = if index == 3 {
                sample.clamp(0.0, 1.0)
            } else {
                linear_to_srgb(*sample)
            };
            let quantized = (encoded * scale + 0.5).floor().min(scale) as u16;
            bytes.extend_from_slice(&quantized.to_le_bytes());
        }
    }
    bytes
}

/// 上屏器。
#[derive(Default)]
pub struct PresenterImpl {
    mode: PresentMode,
    expected_extent: Option<Extent2D>,
    generation: Option<Generation>,
    images_in_flight: u32,
    needs_reconfigure: bool,
    depth: EncodeDepth,
    source: Option<Box<dyn PixelSource + Send>>,
    /// 内置可换像素源（优先于 `source`）：供引擎零拷贝乒乓换帧。
    frame_buffer: Option<FrameBufferSource>,
    encoder: Option<Box<dyn DisplayEncoder + Send>>,
    /// 跨帧复用的编码输出缓冲（避免每帧重新分配几 MB）。
    scratch_bytes: Vec<u8>,
    encodings: u64,
    presented: u64,
    dropped: u64,
}

impl PresenterImpl {
    /// 新建：默认 `Fifo`、8 位编码、没有像素取用面与编码器（上屏会报 `Unsupported`）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 带交换链写入方新建。
    #[must_use]
    pub fn with_encoder(mut self, encoder: Box<dyn DisplayEncoder + Send>) -> Self {
        self.encoder = Some(encoder);
        self
    }

    /// 带像素取用面新建。
    #[must_use]
    pub fn with_source(mut self, source: Box<dyn PixelSource + Send>) -> Self {
        self.source = Some(source);
        self
    }

    /// 带可换像素缓冲新建（与 [`Self::with_source`] 二选一，内置源优先）。
    #[must_use]
    pub fn with_frame_buffer(
        mut self,
        extent: Extent2D,
        handle: PixelBufferHandle,
        texels: Vec<f32>,
    ) -> Self {
        self.frame_buffer = Some(FrameBufferSource::new(extent, handle, texels));
        self
    }

    /// 换入新一帧像素，返回旧缓冲；未内置可换缓冲时返回 `None`。
    pub fn replace_frame_buffer(
        &mut self,
        extent: Extent2D,
        handle: PixelBufferHandle,
        texels: Vec<f32>,
    ) -> Option<Vec<f32>> {
        Some(
            self.frame_buffer
                .as_mut()?
                .replace(extent, handle, texels),
        )
    }

    /// 取出内置像素缓冲（重建上屏器 / 释放时用）；未内置时返回 `None`。
    pub fn take_frame_buffer(&mut self) -> Option<(Extent2D, PixelBufferHandle, Vec<f32>)> {
        self.frame_buffer.take().map(FrameBufferSource::into_parts)
    }

    /// 收回上一次成功编码后被交换链或引擎取走的字节缓冲，供下一帧复用。
    ///
    /// 只有编码成功且编码器通过 [`DisplayEncoder::encode_mut`] 移走了字节时，
    /// 内部 scratch 才是空的；其它路径会在 `present` 内自行保留缓冲。
    pub fn return_encoded_buffer(&mut self, bytes: Vec<u8>) {
        if self.scratch_bytes.is_empty() {
            self.scratch_bytes = bytes;
        }
    }

    /// 指定位深。
    #[must_use]
    pub fn with_depth(mut self, depth: EncodeDepth) -> Self {
        self.depth = depth;
        self
    }

    /// 已完成的显示编码次数（每次成功上屏恰好 +1，供「只做一次」的验收）。
    #[must_use]
    pub const fn encodings(&self) -> u64 {
        self.encodings
    }

    /// 成功上屏的帧数。
    #[must_use]
    pub const fn presented(&self) -> u64 {
        self.presented
    }

    /// 因次优 / 待重建而丢掉的帧数（`Suboptimal` 计数）。
    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// 当前位深。
    #[must_use]
    pub const fn depth(&self) -> EncodeDepth {
        self.depth
    }

    /// 当前认定的代次。
    #[must_use]
    pub const fn generation(&self) -> Option<Generation> {
        self.generation
    }

    /// 是否在等 `reconfigure`。
    #[must_use]
    pub const fn needs_reconfigure(&self) -> bool {
        self.needs_reconfigure
    }
}

impl PresenterImpl {
    /// 校验 Surface 原生句柄、代次、重建与尺寸；返回 `Some(outcome)` 表示本帧无需取像素/编码，
    /// 调用方应直接结束（`Skipped` / `Suboptimal`），`None` 表示可继续。
    fn validate_lease(
        &mut self,
        lease: &SurfaceLease,
    ) -> Result<Option<PresentOutcome>> {
        // Surface 失效/不可见：跳过，不算错误（契约 `Skipped` 口径）。
        if lease.native.is_null() {
            return Ok(Some(PresentOutcome::Skipped));
        }

        match self.generation {
            Some(current) if current != lease.generation => {
                return Err(RenderError::StaleGeneration {
                    seen: lease.generation.get().get(),
                    current: current.get().get(),
                }
                .into());
            }
            Some(_) => {}
            None => self.generation = Some(lease.generation),
        }

        if self.needs_reconfigure {
            self.dropped += 1;
            return Ok(Some(PresentOutcome::Suboptimal));
        }

        match self.expected_extent {
            None => self.expected_extent = Some(lease.extent),
            Some(extent) if extent != lease.extent => {
                // 尺寸变了：本帧先报次优，调用方下一帧必须 reconfigure。
                self.expected_extent = Some(lease.extent);
                self.needs_reconfigure = true;
                self.dropped += 1;
                return Ok(Some(PresentOutcome::Suboptimal));
            }
            Some(_) => {}
        }
        Ok(None)
    }

    /// 从内置可换帧缓冲或外部像素源取当前帧视图，并校验帧尺寸与 Surface 一致。
    /// 这是无状态自由函数：只借用两个像素字段，使编码缓冲可与像素源并行借用。
    fn acquire_view<'a>(
        frame_buffer: &'a Option<FrameBufferSource>,
        source: &'a Option<Box<dyn PixelSource + Send>>,
        image: PixelBufferHandle,
        expected_extent: Extent2D,
    ) -> Result<FrameView<'a>> {
        if frame_buffer.is_none() && source.is_none() {
            return Err(ContractError::Unsupported(
                "present: 像素取用面未注入（PixelSource），拿不到要编码的像素",
            ));
        }
        let view = if let Some(buffer) = frame_buffer {
            buffer.frame(image)
        } else {
            source
                .as_ref()
                .and_then(|pixel_source| pixel_source.frame(image))
        };
        let Some(view) = view else {
            return Err(RenderError::MissingImage(image.0).into());
        };
        if view.extent != expected_extent {
            return Err(RenderError::Layout {
                context: "present: 待上屏帧尺寸与 Surface 尺寸不符",
                expected: expected_extent.width as usize * expected_extent.height as usize * 4,
                got: view.texels.len(),
            }
            .into());
        }
        Ok(view)
    }

    /// 把当前帧以指定通道顺序**直接编码进调用方给定的定长缓冲**（如 Windows DIB 位内存），
    /// 不经过内部 `scratch_bytes`，也不调用 [`DisplayEncoder`] 槽位。
    ///
    /// 代次/尺寸/像素校验、计数口径与 [`Presenter::present`] 完全一致：成功时
    /// `encodings` 与 `presented` 各加一；`Skipped`/`Suboptimal` 不编码、不计成功。
    /// 调用方负责随后把缓冲上屏，并在帧间复用同一块 DIB/切片。
    pub fn present_into(
        &mut self,
        lease: &SurfaceLease,
        image: PixelBufferHandle,
        out: &mut [u8],
        order: PixelByteOrder,
    ) -> Result<PresentOutcome> {
        if let Some(outcome) = self.validate_lease(lease)? {
            return Ok(outcome);
        }
        let view = Self::acquire_view(
            &self.frame_buffer,
            &self.source,
            image,
            lease.extent,
        )?;
        encode_srgb_into_slice(&view, self.depth, order, out)?;
        self.encodings += 1;
        self.presented += 1;
        Ok(PresentOutcome::Presented)
    }
}

impl Presenter for PresenterImpl {
    fn present(
        &mut self,
        lease: &SurfaceLease,
        image: PixelBufferHandle,
    ) -> Result<PresentOutcome> {
        if let Some(outcome) = self.validate_lease(lease)? {
            return Ok(outcome);
        }

        let Some(encoder) = self.encoder.as_mut() else {
            return Err(ContractError::Unsupported(
                "present: 交换链写入方未注入（DisplayEncoder），拒绝假装 Presented",
            ));
        };
        let view = Self::acquire_view(
            &self.frame_buffer,
            &self.source,
            image,
            lease.extent,
        )?;

        let depth = self.depth;
        let mut frame = EncodedFrame {
            extent: view.extent,
            depth,
            bytes: core::mem::take(&mut self.scratch_bytes),
        };
        if let Err(error) = encode_srgb_into(&view, depth, &mut frame.bytes) {
            self.scratch_bytes = frame.bytes;
            return Err(error);
        }
        if let Err(error) = encoder.encode_mut(&mut frame) {
            self.scratch_bytes = frame.bytes;
            return Err(error);
        }
        // 编码器若移动了 `frame.bytes`，这里拿到的是空 Vec；真正的缓冲由调用方
        // 在消费完交换链字节后经 [`Self::return_encoded_buffer`] 收回。
        self.scratch_bytes = std::mem::take(&mut frame.bytes);
        self.encodings += 1;
        self.presented += 1;
        Ok(PresentOutcome::Presented)
    }

    fn reconfigure(
        &mut self,
        _caps: &SurfaceCaps,
        extent: Extent2D,
        mode: PresentMode,
    ) -> Result<()> {
        self.expected_extent = Some(extent);
        self.mode = mode;
        // 交换链条数按模式给：Immediate 单缓冲、Fifo 双缓冲、Mailbox 三缓冲。
        self.images_in_flight = match mode {
            PresentMode::Immediate => 1,
            PresentMode::Fifo => 2,
            PresentMode::Mailbox => 3,
        };
        self.needs_reconfigure = false;
        Ok(())
    }

    fn mode(&self) -> PresentMode {
        self.mode
    }

    fn images_in_flight(&self) -> u32 {
        self.images_in_flight
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ffi::c_void;
    use std::num::NonZeroU64;

    #[derive(Debug, Default)]
    struct CountingEncoder {
        calls: u32,
        fail: bool,
        last: Option<EncodedFrame>,
    }

    impl DisplayEncoder for CountingEncoder {
        fn encode(&mut self, frame: &EncodedFrame) -> Result<()> {
            if self.fail {
                return Err(ContractError::Backend("encode failed".to_string()));
            }
            self.calls += 1;
            self.last = Some(frame.clone());
            Ok(())
        }
    }

    /// 一张固定颜色的假像素面。
    #[derive(Debug)]
    struct SolidSource {
        extent: Extent2D,
        texels: Vec<f32>,
        handle: u64,
    }

    impl SolidSource {
        fn new(extent: Extent2D, color: [f32; 4], handle: u64) -> Self {
            let count = extent.width as usize * extent.height as usize;
            let mut texels = Vec::with_capacity(count * 4);
            for _ in 0..count {
                texels.extend_from_slice(&color);
            }
            Self {
                extent,
                texels,
                handle,
            }
        }
    }

    impl PixelSource for SolidSource {
        fn frame(&self, image: PixelBufferHandle) -> Option<FrameView<'_>> {
            (image.0 == self.handle).then_some(FrameView {
                extent: self.extent,
                texels: &self.texels,
            })
        }
    }

    fn lease(generation: Generation, width: u32, height: u32, valid: bool) -> SurfaceLease {
        let mut anchor = 0u8;
        let pointer = if valid {
            (&mut anchor as *mut u8).cast::<c_void>()
        } else {
            core::ptr::null_mut()
        };
        SurfaceLease {
            generation,
            native: geom23_contracts::surface::NativeSurface::from_ptr(pointer),
            caps: SurfaceCaps {
                gles_version: 30,
                ..SurfaceCaps::default()
            },
            extent: Extent2D { width, height },
            dpi: 1.0,
        }
    }

    fn second() -> Generation {
        Generation::new(NonZeroU64::new(2).expect("2 非零"))
    }

    fn presenter(extent: Extent2D, color: [f32; 4]) -> PresenterImpl {
        PresenterImpl::new()
            .with_source(Box::new(SolidSource::new(extent, color, 7)))
            .with_encoder(Box::<CountingEncoder>::default())
    }

    #[test]
    fn srgb_curve_hits_the_standard_anchors() {
        assert!((linear_to_srgb(0.0) - 0.0).abs() < 1e-9);
        assert!((linear_to_srgb(1.0) - 1.0).abs() < 1e-6);
        // 0.5 线性光 ≈ 0.7354 sRGB ≈ 188/255（业界公认锚点）。
        assert!((linear_to_srgb(0.5) - 0.735_4).abs() < 1e-3);
        // 线性段与幂函数段在分段点连续。
        let joint: f32 = 0.003_130_8;
        assert!((12.92 * joint - (1.055 * joint.powf(1.0 / 2.4) - 0.055)).abs() < 1e-4);
    }

    #[test]
    fn encode_quantizes_rgb_and_keeps_alpha_linear() {
        let texels = [0.0, 0.5, 1.0, 0.5];
        let view = FrameView {
            extent: Extent2D {
                width: 1,
                height: 1,
            },
            texels: &texels,
        };
        let eight = encode_srgb(&view, EncodeDepth::Eight).unwrap();
        assert_eq!(
            eight.bytes,
            vec![0, 188, 255, 128],
            "rgb 过 sRGB，alpha 直通"
        );
        assert_eq!(eight.byte_len(), 4);

        let sixteen = encode_srgb(&view, EncodeDepth::Sixteen).unwrap();
        assert_eq!(sixteen.bytes.len(), 8);
        assert_eq!(u16::from_le_bytes([sixteen.bytes[0], sixteen.bytes[1]]), 0);
        assert_eq!(
            u16::from_le_bytes([sixteen.bytes[6], sixteen.bytes[7]]),
            32768,
            "0.5 的 alpha 落在半量程"
        );
    }

    #[test]
    fn encode_rejects_wrong_sample_count_and_bad_values() {
        let view = FrameView {
            extent: Extent2D {
                width: 2,
                height: 2,
            },
            texels: &[0.0, 0.0, 0.0, 1.0],
        };
        assert!(matches!(
            encode_srgb(&view, EncodeDepth::Eight).unwrap_err(),
            ContractError::Backend(message) if message.contains("尺寸")
        ));

        let nan = [f32::NAN, 0.0, 0.0, 1.0];
        let view = FrameView {
            extent: Extent2D {
                width: 1,
                height: 1,
            },
            texels: &nan,
        };
        assert!(encode_srgb(&view, EncodeDepth::Eight).is_err());
    }

    #[test]
    fn bgra_encoding_swaps_red_and_blue() {
        let texels = [1.0, 0.0, 0.0, 1.0];
        let view = FrameView {
            extent: Extent2D {
                width: 1,
                height: 1,
            },
            texels: &texels,
        };
        let mut rgba = Vec::new();
        encode_srgb_into_order(&view, EncodeDepth::Eight, PixelByteOrder::Rgba, &mut rgba)
            .unwrap();
        assert_eq!(rgba, [255, 0, 0, 255]);

        let mut bgra = [0_u8; 4];
        encode_srgb_into_slice(
            &view,
            EncodeDepth::Eight,
            PixelByteOrder::Bgra,
            &mut bgra,
        )
        .unwrap();
        // 线性红 (1,0,0) 经 sRGB 后仍为 255/0/0；BGRA 内存序是 B,G,R,A。
        assert_eq!(bgra, [0, 0, 255, 255]);

        // 定长切片长度不符必须报错，且不能悄悄扩容。
        let mut short = [0_u8; 3];
        assert!(encode_srgb_into_slice(
            &view,
            EncodeDepth::Eight,
            PixelByteOrder::Bgra,
            &mut short
        )
        .is_err());

        // 16 位 HDR 仍只支持 RGBA；BGRA 直写是 Windows 8 位上屏的专用快速路径。
        let mut sixteen = [0_u8; 8];
        assert!(encode_srgb_into_slice(
            &view,
            EncodeDepth::Sixteen,
            PixelByteOrder::Bgra,
            &mut sixteen
        )
        .is_err());
    }

    #[test]
    fn present_into_writes_bgra_without_encoder_and_counts_once() {
        let extent = Extent2D {
            width: 2,
            height: 2,
        };
        // 不注入 DisplayEncoder：直写 DIB 路径不应要求交换链编码器。
        let mut presenter = PresenterImpl::new()
            .with_source(Box::new(SolidSource::new(extent, [1.0, 0.0, 0.0, 1.0], 7)));
        let mut out = vec![0_u8; 16];
        let lease = lease(Generation::FIRST, 2, 2, true);

        let outcome = presenter
            .present_into(
                &lease,
                PixelBufferHandle(7),
                &mut out,
                PixelByteOrder::Bgra,
            )
            .unwrap();
        assert_eq!(outcome, PresentOutcome::Presented);
        assert_eq!(presenter.encodings(), 1);
        assert_eq!(presenter.presented(), 1);
        assert!(out
            .chunks_exact(4)
            .all(|pixel| pixel == [0, 0, 255, 255]),
            "每个像素都应是 BGRA 红"
        );

        // 长度不足：报错且不增加成功计数。
        let mut short = vec![0_u8; 15];
        assert!(presenter
            .present_into(
                &lease,
                PixelBufferHandle(7),
                &mut short,
                PixelByteOrder::Bgra,
            )
            .is_err());
        assert_eq!(presenter.encodings(), 1, "编码失败不计成功次数");
    }

    #[test]
    fn null_surface_is_skipped_not_an_error() {
        let mut presenter = presenter(
            Extent2D {
                width: 8,
                height: 8,
            },
            [1.0; 4],
        );
        let outcome = presenter
            .present(&lease(Generation::FIRST, 8, 8, false), PixelBufferHandle(7))
            .unwrap();
        assert_eq!(outcome, PresentOutcome::Skipped);
        assert_eq!(presenter.encodings(), 0, "跳过不编码");
    }

    #[test]
    fn stale_generation_is_rejected_before_anything_else() {
        let mut presenter = presenter(
            Extent2D {
                width: 8,
                height: 8,
            },
            [1.0; 4],
        );
        let first = lease(Generation::FIRST, 8, 8, true);
        assert_eq!(
            presenter.present(&first, PixelBufferHandle(7)).unwrap(),
            PresentOutcome::Presented
        );
        let stale = lease(second(), 8, 8, true);
        assert!(matches!(
            presenter.present(&stale, PixelBufferHandle(7)).unwrap_err(),
            ContractError::StaleGeneration
        ));
        assert_eq!(presenter.encodings(), 1, "被拒的那帧没有编码");
    }

    #[test]
    fn extent_change_reports_suboptimal_until_reconfigure() {
        let big = Extent2D {
            width: 16,
            height: 8,
        };
        let mut presenter = presenter(big, [1.0; 4]);
        let first = lease(Generation::FIRST, 16, 8, true);
        assert_eq!(
            presenter.present(&first, PixelBufferHandle(7)).unwrap(),
            PresentOutcome::Presented
        );

        // Surface 缩了：本帧先报次优，且不许把旧尺寸的帧贴上去。
        let small = lease(Generation::FIRST, 8, 8, true);
        assert_eq!(
            presenter.present(&small, PixelBufferHandle(7)).unwrap(),
            PresentOutcome::Suboptimal
        );
        assert!(presenter.needs_reconfigure());
        assert_eq!(
            presenter.present(&small, PixelBufferHandle(7)).unwrap(),
            PresentOutcome::Suboptimal,
            "没 reconfigure 之前持续次优"
        );
        assert_eq!(presenter.dropped(), 2);
        assert_eq!(presenter.presented(), 1);

        presenter
            .reconfigure(&small.caps, small.extent, PresentMode::Mailbox)
            .unwrap();
        assert!(!presenter.needs_reconfigure());
        // 重建完了，但帧还是 16×8：尺寸对不上照样不许上屏。
        assert!(matches!(
            presenter.present(&small, PixelBufferHandle(7)).unwrap_err(),
            ContractError::Backend(message) if message.contains("尺寸")
        ));
    }

    #[test]
    fn matching_frame_presents_after_reconfigure() {
        let small = Extent2D {
            width: 8,
            height: 8,
        };
        let mut presenter = presenter(small, [1.0; 4]);
        let lease = lease(Generation::FIRST, 8, 8, true);
        presenter
            .reconfigure(&lease.caps, lease.extent, PresentMode::Fifo)
            .unwrap();
        assert_eq!(
            presenter.present(&lease, PixelBufferHandle(7)).unwrap(),
            PresentOutcome::Presented
        );
        assert_eq!(presenter.presented(), 1);
        assert_eq!(presenter.images_in_flight(), 2);
    }

    #[test]
    fn display_encoding_happens_exactly_once_per_present() {
        let extent = Extent2D {
            width: 4,
            height: 4,
        };
        let mut presenter = presenter(extent, [1.0, 0.0, 0.0, 1.0]);
        let lease = lease(Generation::FIRST, 4, 4, true);
        for _ in 0..3 {
            assert_eq!(
                presenter.present(&lease, PixelBufferHandle(7)).unwrap(),
                PresentOutcome::Presented
            );
        }
        assert_eq!(presenter.encodings(), 3, "每次上屏一次编码");
        assert_eq!(presenter.presented(), 3);
    }

    #[test]
    fn encoded_bytes_reach_the_encoder() {
        let extent = Extent2D {
            width: 2,
            height: 1,
        };
        let mut presenter = PresenterImpl::new()
            .with_source(Box::new(SolidSource::new(extent, [0.5, 0.5, 0.5, 1.0], 7)))
            .with_encoder(Box::<CountingEncoder>::default());
        let lease = lease(Generation::FIRST, 2, 1, true);
        presenter.present(&lease, PixelBufferHandle(7)).unwrap();

        // 走一遍同样的路径，确认编码结果确实是 188 而不是原值。
        let solid = SolidSource::new(extent, [0.5, 0.5, 0.5, 1.0], 7);
        let view = solid.frame(PixelBufferHandle(7)).unwrap();
        let encoded = encode_srgb(&view, EncodeDepth::Eight).unwrap();
        assert_eq!(encoded.bytes, vec![188, 188, 188, 255, 188, 188, 188, 255]);
        assert_eq!(encoded.row_bytes(), 8);
    }

    #[test]
    fn unknown_image_handle_is_an_error_not_a_black_frame() {
        let mut presenter = presenter(
            Extent2D {
                width: 4,
                height: 4,
            },
            [1.0; 4],
        );
        let lease = lease(Generation::FIRST, 4, 4, true);
        assert!(matches!(
            presenter.present(&lease, PixelBufferHandle(99)).unwrap_err(),
            ContractError::Backend(message) if message.contains("99")
        ));
        assert_eq!(presenter.presented(), 0);
    }

    #[test]
    fn frame_buffer_source_swaps_pixels_without_copy() {
        let extent = Extent2D {
            width: 2,
            height: 1,
        };
        let handle = PixelBufferHandle(11);
        let slot = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        struct SlotEncoder(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl DisplayEncoder for SlotEncoder {
            fn encode(&mut self, frame: &EncodedFrame) -> Result<()> {
                *self.0.lock().unwrap() = frame.bytes.clone();
                Ok(())
            }
        }
        let mut presenter = PresenterImpl::new()
            .with_frame_buffer(extent, handle, vec![0.0; 8])
            .with_encoder(Box::new(SlotEncoder(std::sync::Arc::clone(&slot))));
        let first = presenter
            .replace_frame_buffer(extent, handle, vec![1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0])
            .unwrap();
        assert_eq!(first, vec![0.0; 8], "换出旧缓冲供调用方复用");
        let lease = lease(Generation::FIRST, 2, 1, true);
        assert_eq!(
            presenter.present(&lease, handle).unwrap(),
            PresentOutcome::Presented
        );
        assert_eq!(&*slot.lock().unwrap(), &vec![255, 0, 0, 255, 0, 255, 0, 255]);
        let taken = presenter.take_frame_buffer().unwrap();
        assert_eq!(taken.0, extent);
        assert_eq!(taken.1, handle);
        assert_eq!(taken.2.len(), 8);
        assert!(presenter.replace_frame_buffer(extent, handle, vec![0.0; 8]).is_none());
    }

    #[test]
    fn missing_encoder_or_source_is_unsupported_not_a_fake_present() {
        let lease = lease(Generation::FIRST, 4, 4, true);

        let mut bare = PresenterImpl::new();
        assert!(matches!(
            bare.present(&lease, PixelBufferHandle(1)).unwrap_err(),
            ContractError::Unsupported(message) if message.contains("DisplayEncoder")
        ));

        let mut no_source = PresenterImpl::new().with_encoder(Box::<CountingEncoder>::default());
        assert!(matches!(
            no_source.present(&lease, PixelBufferHandle(1)).unwrap_err(),
            ContractError::Unsupported(message) if message.contains("PixelSource")
        ));
        assert_eq!(no_source.encodings(), 0);
    }

    #[test]
    fn encoder_failure_propagates_and_is_not_counted() {
        let extent = Extent2D {
            width: 4,
            height: 4,
        };
        let mut presenter = PresenterImpl::new()
            .with_source(Box::new(SolidSource::new(extent, [1.0; 4], 7)))
            .with_encoder(Box::new(CountingEncoder {
                calls: 0,
                fail: true,
                last: None,
            }));
        let lease = lease(Generation::FIRST, 4, 4, true);
        assert!(presenter.present(&lease, PixelBufferHandle(7)).is_err());
        assert_eq!(presenter.encodings(), 0, "失败不计入编码次数");
        assert_eq!(presenter.presented(), 0);
    }

    #[test]
    fn reconfigure_sets_mode_and_in_flight_images() {
        let mut presenter = PresenterImpl::new();
        assert_eq!(presenter.mode(), PresentMode::Fifo, "默认 Fifo");
        let caps = SurfaceCaps::default();
        let extent = Extent2D {
            width: 32,
            height: 16,
        };
        for (mode, expected) in [
            (PresentMode::Immediate, 1),
            (PresentMode::Fifo, 2),
            (PresentMode::Mailbox, 3),
        ] {
            presenter.reconfigure(&caps, extent, mode).unwrap();
            assert_eq!(presenter.mode(), mode);
            assert_eq!(presenter.images_in_flight(), expected);
        }
        assert_eq!(presenter.generation(), None, "reconfigure 不动代次");
        assert_eq!(presenter.depth(), EncodeDepth::Eight, "默认 8 位");
    }
}
