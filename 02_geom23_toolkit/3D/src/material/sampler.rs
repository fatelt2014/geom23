// USD 符合性待核：未过契约 §21 三闸
//! 是什么：采样器描述——过滤模式、寻址模式、各向异性档位（台账 #29：三线性过滤、各向异性 4×）。
//! 参数和返回：`Wrap` / `Filter` / `MipFilter` / `SamplerDesc`；`validated() -> Result<Self, SamplerError>`。
//! 一般用法：同一 `SamplerDesc` 可共用一个采样器对象；描述只定口径，真正的采样器对象在后端侧建。
//! 用在案例：暂无（材质装配到视口后接入）
//! 公式：三线性 = min/mag 双线性 + mip 之间线性插值；各向异性档位只取 1 / 2 / 4 / 8 / 16。
//! 符号：min 缩小过滤；mag 放大过滤；mip 米ip过滤；wrap_u/v 寻址；anisotropy 各向异性倍数
//! 核心思想：采样口径先在素材装配层定死并校验，后端（Vulkan / GLES / 软光栅）按同一份描述建采样器，
//!   不许各后端各选一套过滤模式

/// 寻址模式（超出 0..1 纹理坐标时怎么办）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Wrap {
    /// 夹到边界（默认）。
    #[default]
    Clamp,
    /// 平铺重复。
    Repeat,
    /// 镜像重复。
    Mirror,
}

/// 单级过滤。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Filter {
    /// 最近邻（像素化）。
    Nearest,
    /// 双线性（默认）。
    #[default]
    Linear,
}

/// 米ip 过滤（跨 mip 层级怎么插值）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MipFilter {
    /// 不用 mip（远处闪）。
    None,
    /// 取最近一级 mip。
    Nearest,
    /// 两级 mip 之间线性插值（默认，配合双线性即三线性）。
    #[default]
    Linear,
}

/// 允许的各向异性倍数（`50` 图形与媒体节）。
pub const ANISOTROPY_LEVELS: [u8; 5] = [1, 2, 4, 8, 16];

/// 台账 #29 默认各向异性：4×。
pub const ANISOTROPY_DEFAULT: u8 = 4;

/// 采样器描述。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SamplerDesc {
    /// 缩小过滤。
    pub min: Filter,
    /// 放大过滤。
    pub mag: Filter,
    /// 米ip 过滤。
    pub mip: MipFilter,
    /// 横向寻址。
    pub wrap_u: Wrap,
    /// 纵向寻址。
    pub wrap_v: Wrap,
    /// 各向异性倍数（1 = 关）。
    pub anisotropy: u8,
}

impl Default for SamplerDesc {
    fn default() -> Self {
        Self {
            min: Filter::Linear,
            mag: Filter::Linear,
            mip: MipFilter::Linear,
            wrap_u: Wrap::Clamp,
            wrap_v: Wrap::Clamp,
            anisotropy: ANISOTROPY_DEFAULT,
        }
    }
}

/// 采样描述校验失败原因。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SamplerError {
    /// 各向异性倍数不在允许集合里。
    BadAnisotropy,
    /// 跨 mip 线性插值要求 min 过滤也是线性（否则口径自相矛盾）。
    MipLinearNeedsLinearMin,
}

impl SamplerDesc {
    /// 是否三线性：min/mag 双线性 + mip 线性。
    pub fn is_trilinear(&self) -> bool {
        matches!(self.min, Filter::Linear)
            && matches!(self.mag, Filter::Linear)
            && matches!(self.mip, MipFilter::Linear)
    }

    /// 校验通过返回 `Ok(self)`；否则返回具体原因，不做静默修正。
    pub fn validated(self) -> Result<Self, SamplerError> {
        if !ANISOTROPY_LEVELS.contains(&self.anisotropy) {
            return Err(SamplerError::BadAnisotropy);
        }
        if matches!(self.mip, MipFilter::Linear) && !matches!(self.min, Filter::Linear) {
            return Err(SamplerError::MipLinearNeedsLinearMin);
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_trilinear_with_4x_aniso() {
        let s = SamplerDesc::default();
        assert!(s.is_trilinear());
        assert_eq!(s.anisotropy, 4);
        assert!(s.validated().is_ok());
    }

    #[test]
    fn rejects_bad_anisotropy() {
        let mut s = SamplerDesc::default();
        s.anisotropy = 3;
        assert_eq!(s.validated(), Err(SamplerError::BadAnisotropy));
    }

    #[test]
    fn mip_linear_requires_linear_min() {
        let mut s = SamplerDesc::default();
        s.min = Filter::Nearest;
        assert_eq!(s.validated(), Err(SamplerError::MipLinearNeedsLinearMin));
    }

    #[test]
    fn anisotropy_levels_are_standard() {
        assert!(ANISOTROPY_LEVELS.contains(&1));
        assert!(ANISOTROPY_LEVELS.contains(&4));
        assert!(ANISOTROPY_LEVELS.contains(&16));
    }
}
