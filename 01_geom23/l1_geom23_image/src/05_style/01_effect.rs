//! 图层样式参数（`图像.md` §4 `style`：投影、描边、内发光等，Adobe 口径）。
//!
//! 本模块只有**参数**，不含求值：参数由案例 / 文档层给，求值在
//! [`crate::style::apply_effects`]。颜色的真值类型是契约 `base::Color4`
//!（线性、非预乘），混合模式用本层的 [`PixelBlendMode`]。

use geom23_contracts::base::Color4;

use crate::blend_mode::PixelBlendMode;

/// 渐变的一个色标（唯一类型在 `geom23_math::color::GradientStop`，本层只再导出）。
pub use geom23_math::color::GradientStop;

/// 按位置 `t`（0..=1）在一串色标上求值（公式唯一真值在 `geom23_math::color::sample_gradient`）。
///
/// 图层样式的渐变叠加（[`GradientOverlay`]）与调整层的渐变映射
/// （[`crate::adjust::GradientMap`]）共用这一份求值；空色标返回透明黑，单色标返回该色。
pub fn gradient_at(stops: &[GradientStop], t: f32) -> Color4 {
    geom23_math::color::sample_gradient(stops, f64::from(t))
}

/// 投影。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropShadow {
    /// 颜色。
    pub color: Color4,
    /// 不透明度 0..=1。
    pub opacity: f32,
    /// 光源角度，度（Photoshop 的全局光）。
    pub angle_deg: f32,
    /// 偏移距离，像素。
    pub distance: f32,
    /// 模糊半径，像素。
    pub size: f32,
    /// 扩展 0..=1（先膨胀再模糊）。
    pub spread: f32,
    /// 与下层混合用的模式。
    pub blend: PixelBlendMode,
    /// 是否挖空（投影只出现在图层透明的区域）。
    pub knockout: bool,
}

impl DropShadow {
    /// Photoshop 缺省：75% 黑、120°、5px。
    pub const fn new() -> Self {
        Self {
            color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 0.75,
            angle_deg: 120.0,
            distance: 5.0,
            size: 5.0,
            spread: 0.0,
            blend: PixelBlendMode::Multiply,
            knockout: false,
        }
    }
}

impl Default for DropShadow {
    fn default() -> Self {
        Self::new()
    }
}

/// 内阴影。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InnerShadow {
    /// 颜色。
    pub color: Color4,
    /// 不透明度。
    pub opacity: f32,
    /// 光源角度，度。
    pub angle_deg: f32,
    /// 偏移距离，像素。
    pub distance: f32,
    /// 模糊半径，像素。
    pub size: f32,
    /// 与下层混合用的模式。
    pub blend: PixelBlendMode,
}

impl InnerShadow {
    /// Photoshop 缺省。
    pub const fn new() -> Self {
        Self {
            color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 0.75,
            angle_deg: 120.0,
            distance: 5.0,
            size: 5.0,
            blend: PixelBlendMode::Multiply,
        }
    }
}

impl Default for InnerShadow {
    fn default() -> Self {
        Self::new()
    }
}

/// 发光（外发光与内发光共用一套参数，靠 [`LayerEffect`] 的变体区分内外）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// 颜色。
    pub color: Color4,
    /// 不透明度。
    pub opacity: f32,
    /// 模糊半径，像素。
    pub size: f32,
    /// 扩展 0..=1。
    pub spread: f32,
    /// 混合模式（缺省滤色）。
    pub blend: PixelBlendMode,
}

impl Glow {
    /// Photoshop 缺省：黄色、滤色。
    pub const fn new() -> Self {
        Self {
            color: Color4 {
                r: 1.0,
                g: 0.9,
                b: 0.2,
                a: 1.0,
            },
            opacity: 0.75,
            size: 5.0,
            spread: 0.0,
            blend: PixelBlendMode::Screen,
        }
    }
}

impl Default for Glow {
    fn default() -> Self {
        Self::new()
    }
}

/// 斜面的样式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BevelStyle {
    /// 内斜面。
    Inner,
    /// 外斜面。
    Outer,
    /// 浮雕。
    Emboss,
    /// 枕状浮雕。
    PillowEmboss,
    /// 描边浮雕。
    StrokeEmboss,
}

/// 斜面和浮雕。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bevel {
    /// 样式。
    pub style: BevelStyle,
    /// 深度 0..=1。
    pub depth: f32,
    /// 尺寸，像素。
    pub size: f32,
    /// 柔化，像素。
    pub soften: f32,
    /// 光源角度，度。
    pub angle_deg: f32,
    /// 光源高度角，度。
    pub altitude_deg: f32,
    /// 高光颜色。
    pub highlight: Color4,
    /// 暗部颜色。
    pub shadow: Color4,
    /// 不透明度。
    pub opacity: f32,
}

impl Bevel {
    /// Photoshop 缺省：内斜面、120°/30°。
    pub const fn new() -> Self {
        Self {
            style: BevelStyle::Inner,
            depth: 0.5,
            size: 5.0,
            soften: 0.0,
            angle_deg: 120.0,
            altitude_deg: 30.0,
            highlight: Color4 {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.75,
            },
            shadow: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.75,
            },
            opacity: 1.0,
        }
    }
}

impl Default for Bevel {
    fn default() -> Self {
        Self::new()
    }
}

/// 光泽。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Satin {
    /// 颜色。
    pub color: Color4,
    /// 不透明度。
    pub opacity: f32,
    /// 角度，度。
    pub angle_deg: f32,
    /// 距离，像素。
    pub distance: f32,
    /// 尺寸，像素。
    pub size: f32,
    /// 是否反相。
    pub invert: bool,
    /// 混合模式。
    pub blend: PixelBlendMode,
}

impl Satin {
    /// Photoshop 缺省。
    pub const fn new() -> Self {
        Self {
            color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 0.5,
            angle_deg: 19.0,
            distance: 11.0,
            size: 14.0,
            invert: false,
            blend: PixelBlendMode::Multiply,
        }
    }
}

impl Default for Satin {
    fn default() -> Self {
        Self::new()
    }
}

/// 颜色叠加。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorOverlay {
    /// 叠加色。
    pub color: Color4,
    /// 不透明度。
    pub opacity: f32,
    /// 混合模式。
    pub blend: PixelBlendMode,
}

impl ColorOverlay {
    /// Photoshop 缺省：红色、正常。
    pub const fn new() -> Self {
        Self {
            color: Color4 {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 1.0,
            blend: PixelBlendMode::Normal,
        }
    }
}

impl Default for ColorOverlay {
    fn default() -> Self {
        Self::new()
    }
}

/// 渐变叠加。
#[derive(Clone, Debug, PartialEq)]
pub struct GradientOverlay {
    /// 色标，至少两项，按 `offset` 升序。
    pub stops: Vec<GradientStop>,
    /// 角度，度。
    pub angle_deg: f32,
    /// 缩放 0..=1。
    pub scale: f32,
    /// 不透明度。
    pub opacity: f32,
    /// 混合模式。
    pub blend: PixelBlendMode,
}

impl GradientOverlay {
    /// 黑白渐变、正常模式。
    pub fn new() -> Self {
        Self {
            stops: vec![
                GradientStop::new(
                    0.0,
                    Color4 {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    },
                ),
                GradientStop::new(
                    1.0,
                    Color4 {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    },
                ),
            ],
            angle_deg: 90.0,
            scale: 1.0,
            opacity: 1.0,
            blend: PixelBlendMode::Normal,
        }
    }
}

impl Default for GradientOverlay {
    fn default() -> Self {
        Self::new()
    }
}

/// 描边位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StrokePosition {
    /// 外部。
    Outside,
    /// 内部。
    Inside,
    /// 居中。
    Center,
}

/// 描边。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// 宽度，像素。
    pub size: f32,
    /// 位置。
    pub position: StrokePosition,
    /// 颜色。
    pub color: Color4,
    /// 不透明度。
    pub opacity: f32,
    /// 混合模式。
    pub blend: PixelBlendMode,
}

impl Stroke {
    /// Photoshop 缺省：3px 外部红描边。
    pub const fn new() -> Self {
        Self {
            size: 3.0,
            position: StrokePosition::Outside,
            color: Color4 {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 1.0,
            blend: PixelBlendMode::Normal,
        }
    }
}

impl Default for Stroke {
    fn default() -> Self {
        Self::new()
    }
}

/// 图案叠加（图案源由 asset 侧给，本层只存参数）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternOverlay {
    /// 不透明度。
    pub opacity: f32,
    /// 缩放 0..=1。
    pub scale: f32,
    /// 与图案的连线角度，度。
    pub angle_deg: f32,
    /// 混合模式。
    pub blend: PixelBlendMode,
}

impl PatternOverlay {
    /// Photoshop 缺省。
    pub const fn new() -> Self {
        Self {
            opacity: 1.0,
            scale: 1.0,
            angle_deg: 0.0,
            blend: PixelBlendMode::Normal,
        }
    }
}

impl Default for PatternOverlay {
    fn default() -> Self {
        Self::new()
    }
}

/// 一条图层样式；顺序即叠加顺序（Photoshop 面板里从下往上）。
#[derive(Clone, Debug, PartialEq)]
pub enum LayerEffect {
    /// 投影。
    DropShadow(DropShadow),
    /// 内阴影。
    InnerShadow(InnerShadow),
    /// 外发光。
    OuterGlow(Glow),
    /// 内发光。
    InnerGlow(Glow),
    /// 斜面和浮雕。
    Bevel(Bevel),
    /// 光泽。
    Satin(Satin),
    /// 颜色叠加。
    ColorOverlay(ColorOverlay),
    /// 渐变叠加。
    GradientOverlay(GradientOverlay),
    /// 图案叠加。
    PatternOverlay(PatternOverlay),
    /// 描边。
    Stroke(Stroke),
}

impl LayerEffect {
    /// 稳定名字（诊断、样式清单、PSD 映射都用它）。
    pub const fn tag(&self) -> &'static str {
        match self {
            Self::DropShadow(_) => "drop_shadow",
            Self::InnerShadow(_) => "inner_shadow",
            Self::OuterGlow(_) => "outer_glow",
            Self::InnerGlow(_) => "inner_glow",
            Self::Bevel(_) => "bevel",
            Self::Satin(_) => "satin",
            Self::ColorOverlay(_) => "color_overlay",
            Self::GradientOverlay(_) => "gradient_overlay",
            Self::PatternOverlay(_) => "pattern_overlay",
            Self::Stroke(_) => "stroke",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_unique() {
        let effects = [
            LayerEffect::DropShadow(DropShadow::new()),
            LayerEffect::InnerShadow(InnerShadow::new()),
            LayerEffect::OuterGlow(Glow::new()),
            LayerEffect::InnerGlow(Glow::new()),
            LayerEffect::Bevel(Bevel::new()),
            LayerEffect::Satin(Satin::new()),
            LayerEffect::ColorOverlay(ColorOverlay::new()),
            LayerEffect::GradientOverlay(GradientOverlay::new()),
            LayerEffect::PatternOverlay(PatternOverlay::new()),
            LayerEffect::Stroke(Stroke::new()),
        ];
        let mut tags: Vec<&'static str> = effects.iter().map(|e| e.tag()).collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), effects.len());
    }

    #[test]
    fn defaults_match_photoshop_habits() {
        assert_eq!(DropShadow::default().angle_deg, 120.0);
        assert_eq!(Glow::default().blend, PixelBlendMode::Screen);
        assert_eq!(Bevel::default().altitude_deg, 30.0);
        assert_eq!(Stroke::default().position, StrokePosition::Outside);
    }
}
