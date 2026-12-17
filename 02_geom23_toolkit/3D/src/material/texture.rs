// USD 符合性待核：未过契约 §21 三闸
//! 是什么：材质纹理装配描述——尺寸上限、mip 链、像素 / 压缩格式（台账 #29：mip 必开、2K 上限、压缩格式）。
//! 参数和返回：`TextureFormat` / `TextureDesc`；`mip_count(w, h)`；`clamped_dim(w, h)`；`validate(&desc)`。
//! 一般用法：素材进材质链前先过描述校验与尺寸夹取；真正的 mip 生成、压缩编码与显存池在后端 / 资源层。
//! 用在案例：暂无（视口接进来后，PBR 贴图按这份描述装配）
//! 公式：`mip_count = floor(log2(max(w, h))) + 1`（至少 1 级）；尺寸超过 [`MAX_TEXTURE_DIM`] 先夹到 2K。
//! 符号：w/h 像素宽高；mips 是否开 mip 链；format 像素 / 压缩格式
//! 核心思想：纹理链**最小通路**的口径先在素材装配层定死并可单测；底层「怎么编码、怎么进池、怎么
//!   上传 GPU」属资源 / gpu 层，本模块只描述要什么、不替它们实现
//!
//! 台账 #29 的四项最小口径（Mip 必开、2K 上限、三线性、各向异性 4×）由 [`TextureChainPolicy`]
//! 一次给齐：纹理描述走本文件，采样器描述走 `sampler` 模块，装配层只调这一个入口。

use super::sampler::{SamplerDesc, SamplerError};

/// 纹理像素 / 压缩格式（台账 #29：支持压缩格式；编码本体在 `gpu/compress`，不在本模块）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextureFormat {
    /// 未压缩 RGBA8（兜底，任何后端都能接）。
    #[default]
    Rgba8,
    /// BC7（桌面 / Vulkan 常用高质量压缩）。
    Bc7,
    /// ASTC 4×4（移动端 / 鸿蒙常用）。
    Astc4x4,
    /// ETC2 RGBA8（移动端兜底压缩）。
    Etc2Rgba8,
}

impl TextureFormat {
    /// 是否压缩格式。
    pub fn is_compressed(&self) -> bool {
        !matches!(self, TextureFormat::Rgba8)
    }
}

/// 台账 #29 单边像素上限：2K（2048）。
pub const MAX_TEXTURE_DIM: u32 = 2048;

/// 纹理装配描述。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextureDesc {
    /// 宽（像素）。
    pub width: u32,
    /// 高（像素）。
    pub height: u32,
    /// 是否开 mip 链（台账 #29：**必开**，远处才不闪）。
    pub mips: bool,
    /// 像素 / 压缩格式。
    pub format: TextureFormat,
}

impl Default for TextureDesc {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            mips: true,
            format: TextureFormat::default(),
        }
    }
}

/// mip 级数：`floor(log2(max(w, h))) + 1`，至少 1。`mips = false` 时恒为 1。
pub fn mip_count(width: u32, height: u32, mips: bool) -> u32 {
    if !mips {
        return 1;
    }
    let max = width.max(height).max(1);
    let levels = 32 - max.leading_zeros(); // floor(log2) + 1
    levels.max(1)
}

/// 把尺寸夹到 2K 上限内（等比方向不在这里判断，调用方按单边夹）。
pub fn clamped_dim(width: u32, height: u32) -> (u32, u32) {
    (
        width.min(MAX_TEXTURE_DIM),
        height.min(MAX_TEXTURE_DIM),
    )
}

/// 校验失败原因。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextureError {
    /// 宽或高为 0。
    ZeroSize,
    /// 单边超过 2K 上限（装配层应先 [`clamped_dim`] 夹取）。
    TooLarge,
    /// 没开 mip（台账 #29：mip 必开，拒绝裸图）。
    MipsDisabled,
}

impl TextureDesc {
    /// 校验：尺寸非零、不超 2K、mip 必开。通过返回 `Ok(())`，不静默修正。
    pub fn validate(&self) -> Result<(), TextureError> {
        if self.width == 0 || self.height == 0 {
            return Err(TextureError::ZeroSize);
        }
        if self.width > MAX_TEXTURE_DIM || self.height > MAX_TEXTURE_DIM {
            return Err(TextureError::TooLarge);
        }
        if !self.mips {
            return Err(TextureError::MipsDisabled);
        }
        Ok(())
    }

    /// 夹取尺寸后的副本（不改动 mip / format）。
    pub fn clamped(self) -> Self {
        let (w, h) = clamped_dim(self.width, self.height);
        Self { width: w, height: h, ..self }
    }
}

/// 纹理链策略校验失败：纹理侧或采样器侧的具体原因。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChainError {
    /// 纹理描述不合法（零尺寸 / 超 2K / 关 mip）。
    Texture(TextureError),
    /// 采样器描述不合法（各向异性倍数非法 / 三线性口径矛盾）。
    Sampler(SamplerError),
}

impl From<TextureError> for ChainError {
    fn from(e: TextureError) -> Self {
        Self::Texture(e)
    }
}

impl From<SamplerError> for ChainError {
    fn from(e: SamplerError) -> Self {
        Self::Sampler(e)
    }
}

/// 台账 #29 的纹理链最小通路策略：一份纹理描述 + 一份采样器描述。
///
/// 四项口径一次给齐：
/// - Mip 必开（[`TextureDesc::mips`] 恒为 `true`，校验拒绝关闭）；
/// - 单边 2K 上限（构造时先夹取，[`MAX_TEXTURE_DIM`]）；
/// - 三线性过滤（min/mag 双线性 + mip 线性，见 [`SamplerDesc::is_trilinear`]）；
/// - 各向异性 4×（[`super::sampler::ANISOTROPY_DEFAULT`]）。
///
/// 压缩格式（BC7/ASTC/ETC2）与 mip 生成、显存池、GPU 上传仍在 gpu / resource 层，
/// 本结构只负责「素材进链前的口径」，不替后端编码。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextureChainPolicy {
    /// 纹理尺寸 / mip / 格式描述。
    pub texture: TextureDesc,
    /// 过滤 / 寻址 / 各向异性描述。
    pub sampler: SamplerDesc,
}

impl TextureChainPolicy {
    /// PBR 材质默认链：尺寸夹到 2K、mip 必开、RGBA8 兜底格式；采样器三线性 + 4× 各向异性。
    ///
    /// 压缩格式由后端能力探测后在装配时替换（`gpu::compress`），默认不假设设备支持。
    pub fn pbr_default(width: u32, height: u32) -> Self {
        let texture = TextureDesc {
            width,
            height,
            mips: true,
            format: TextureFormat::Rgba8,
        }
        .clamped();
        Self {
            texture,
            sampler: SamplerDesc::default(),
        }
    }

    /// 校验整链：纹理（非零、不超 2K、mip 必开）与采样器（各向异性合法、三线性自洽）。
    pub fn validate(&self) -> Result<(), ChainError> {
        self.texture.validate()?;
        self.sampler.validated()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_to_2k() {
        assert_eq!(clamped_dim(4096, 2048), (2048, 2048));
        assert_eq!(clamped_dim(1024, 768), (1024, 768));
    }

    #[test]
    fn mip_chain_count_is_log2_plus_one() {
        assert_eq!(mip_count(2048, 2048, true), 12);
        assert_eq!(mip_count(1024, 1024, true), 11);
        assert_eq!(mip_count(1, 1, true), 1);
        assert_eq!(mip_count(2048, 2048, false), 1);
    }

    #[test]
    fn validate_rejects_zero_oversize_and_no_mips() {
        let ok = TextureDesc { width: 1024, height: 1024, mips: true, format: TextureFormat::Rgba8 };
        assert!(ok.validate().is_ok());

        let zero = TextureDesc { width: 0, height: 512, ..ok };
        assert_eq!(zero.validate(), Err(TextureError::ZeroSize));

        let big = TextureDesc { width: 4096, height: 4096, ..ok };
        assert_eq!(big.validate(), Err(TextureError::TooLarge));

        let no_mip = TextureDesc { mips: false, ..ok };
        assert_eq!(no_mip.validate(), Err(TextureError::MipsDisabled));
    }

    #[test]
    fn compressed_formats_recognized() {
        assert!(!TextureFormat::Rgba8.is_compressed());
        assert!(TextureFormat::Bc7.is_compressed());
        assert!(TextureFormat::Astc4x4.is_compressed());
        assert!(TextureFormat::Etc2Rgba8.is_compressed());
    }

    #[test]
    fn chain_policy_pbr_default_meets_all_four_requirements() {
        let chain = TextureChainPolicy::pbr_default(4096, 3072);
        // 2K 上限先夹取。
        assert_eq!(chain.texture.width, MAX_TEXTURE_DIM);
        assert_eq!(chain.texture.height, MAX_TEXTURE_DIM);
        // Mip 必开。
        assert!(chain.texture.mips);
        // 三线性 + 4× 各向异性。
        assert!(chain.sampler.is_trilinear());
        assert_eq!(chain.sampler.anisotropy, 4);
        assert!(chain.validate().is_ok());
    }

    #[test]
    fn chain_policy_rejects_disabled_mips() {
        let mut chain = TextureChainPolicy::pbr_default(1024, 1024);
        chain.texture.mips = false;
        assert_eq!(
            chain.validate(),
            Err(ChainError::Texture(TextureError::MipsDisabled))
        );
    }

    #[test]
    fn chain_policy_rejects_bad_anisotropy() {
        let mut chain = TextureChainPolicy::pbr_default(1024, 1024);
        chain.sampler.anisotropy = 3;
        assert_eq!(
            chain.validate(),
            Err(ChainError::Sampler(SamplerError::BadAnisotropy))
        );
    }

    #[test]
    fn chain_policy_rejects_oversize_without_clamp() {
        let mut chain = TextureChainPolicy::pbr_default(1024, 1024);
        chain.texture.width = 4096; // 绕过构造里的夹取，模拟外部直接改描述。
        assert_eq!(
            chain.validate(),
            Err(ChainError::Texture(TextureError::TooLarge))
        );
    }
}
