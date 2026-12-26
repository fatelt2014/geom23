//! 混合上下文（`图像.md` §6：不透明度、填充不透明度、组合范围）。

use crate::blend_mode::PixelBlendMode;

/// 组合范围：图层组是隔离出自己的板子再合成，还是直接穿透到下层板子。
///
/// `PassThrough` 需要 [`crate::composite`] 先把下层展平当作 backdrop 传进来；
/// [`crate::blend::blend`] 只实现隔离语义（backdrop = 目标缓冲当前内容）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlendScope {
    /// 穿透：不与本组先合成，直接和更下层混合。
    PassThrough,
    /// 隔离：先在本组内合成，再把结果整体混到下层（默认）。
    #[default]
    Isolated,
}

/// 一次混合的参数：不透明度 × 填充不透明度 × 模式。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlendContext {
    /// 图层不透明度 0..=1（影响图层样式与混合结果）。
    pub opacity: f32,
    /// 填充不透明度 0..=1（只影响像素，不影响图层样式）。
    pub fill_opacity: f32,
    /// 混合模式。
    pub blend: PixelBlendMode,
    /// 组合范围。
    pub scope: BlendScope,
    /// 随机种子：只有 `Dissolve` 用得到（同种子同结果，保证重放一致）。
    pub seed: u64,
}

impl BlendContext {
    /// 正常模式、全不透明、隔离。
    pub const fn normal() -> Self {
        Self {
            opacity: 1.0,
            fill_opacity: 1.0,
            blend: PixelBlendMode::Normal,
            scope: BlendScope::Isolated,
            seed: 0,
        }
    }

    /// 隔离组内、指定不透明度与模式。
    pub const fn isolated(opacity: f32, blend: PixelBlendMode) -> Self {
        Self {
            opacity,
            fill_opacity: 1.0,
            blend,
            scope: BlendScope::Isolated,
            seed: 0,
        }
    }

    /// 换一个随机种子（builder 风格），只影响 `Dissolve`。
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// 实际生效的源不透明度 = `opacity × fill_opacity`，夹到 `0..=1`（PSD 口径）。
    pub fn effective_opacity(&self) -> f32 {
        (self.opacity * self.fill_opacity).clamp(0.0, 1.0)
    }
}

impl Default for BlendContext {
    fn default() -> Self {
        Self::normal()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_opacity_multiplies_and_clamps() {
        let mut ctx = BlendContext::isolated(0.5, PixelBlendMode::Multiply);
        ctx.fill_opacity = 0.5;
        assert!((ctx.effective_opacity() - 0.25).abs() < 1e-6);
        ctx.fill_opacity = 4.0;
        assert_eq!(ctx.effective_opacity(), 1.0);
        assert_eq!(ctx.scope, BlendScope::Isolated);
        assert_eq!(BlendContext::default(), BlendContext::normal());
    }
}
