//! 27 种混合模式（`图像.md` §6）。
//!
//! 分组与命名照抄 Adobe 的「图层 → 混合模式」菜单：正常、变暗、变亮、对比、比较、成分。
//! 与契约 `layer::BlendMode` 的关系是一个 `tag`：契约只存名字（`normal` / `plus` /
//! `multiply`），语义在本层（`00_doc/00_契约.md` §6 `layer`）；本层的算子枚举因此叫
//! [`PixelBlendMode`]——**不复用契约的 `BlendMode` 这个名字**，`00_契约.md` §10-12 要求
//! 一个名词只有一处定义，两处 `use` 不许歧义。

use geom23_contracts::layer::BlendMode as ContractBlendMode;

/// 混合模式分组，对齐 Photoshop 菜单里的分隔线。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlendGroup {
    /// 正常组。
    Normal,
    /// 变暗组。
    Darken,
    /// 变亮组。
    Lighten,
    /// 对比组。
    Contrast,
    /// 比较组（差值类）。
    Comparative,
    /// 成分组（色相 / 饱和度 / 颜色 / 明度，非分离）。
    Component,
}

/// 27 种混合模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelBlendMode {
    /// 正常。
    Normal,
    /// 溶解（需要逐像素随机源，本期由 [`crate::blend::blend`] 显式拒绝）。
    Dissolve,
    /// 变暗。
    Darken,
    /// 正片叠底。
    Multiply,
    /// 颜色加深。
    ColorBurn,
    /// 线性加深。
    LinearBurn,
    /// 深色（按亮度取整色）。
    DarkerColor,
    /// 变亮。
    Lighten,
    /// 滤色。
    Screen,
    /// 颜色减淡。
    ColorDodge,
    /// 线性减淡（添加）。
    LinearDodgeAdd,
    /// 浅色（按亮度取整色）。
    LighterColor,
    /// 叠加。
    Overlay,
    /// 柔光。
    SoftLight,
    /// 强光。
    HardLight,
    /// 亮光。
    VividLight,
    /// 线性光。
    LinearLight,
    /// 点光。
    PinLight,
    /// 实色混合。
    HardMix,
    /// 差值。
    Difference,
    /// 排除。
    Exclusion,
    /// 减去。
    Subtract,
    /// 划分。
    Divide,
    /// 色相。
    Hue,
    /// 饱和度。
    Saturation,
    /// 颜色。
    Color,
    /// 明度。
    Luminosity,
}

impl PixelBlendMode {
    /// 全部 27 种，顺序与 `图像.md` §6 的分组一致。
    pub const ALL: [Self; 27] = [
        Self::Normal,
        Self::Dissolve,
        Self::Darken,
        Self::Multiply,
        Self::ColorBurn,
        Self::LinearBurn,
        Self::DarkerColor,
        Self::Lighten,
        Self::Screen,
        Self::ColorDodge,
        Self::LinearDodgeAdd,
        Self::LighterColor,
        Self::Overlay,
        Self::SoftLight,
        Self::HardLight,
        Self::VividLight,
        Self::LinearLight,
        Self::PinLight,
        Self::HardMix,
        Self::Difference,
        Self::Exclusion,
        Self::Subtract,
        Self::Divide,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
    ];

    /// 分组。
    pub const fn group(self) -> BlendGroup {
        match self {
            Self::Normal | Self::Dissolve => BlendGroup::Normal,
            Self::Darken
            | Self::Multiply
            | Self::ColorBurn
            | Self::LinearBurn
            | Self::DarkerColor => BlendGroup::Darken,
            Self::Lighten
            | Self::Screen
            | Self::ColorDodge
            | Self::LinearDodgeAdd
            | Self::LighterColor => BlendGroup::Lighten,
            Self::Overlay
            | Self::SoftLight
            | Self::HardLight
            | Self::VividLight
            | Self::LinearLight
            | Self::PinLight
            | Self::HardMix => BlendGroup::Contrast,
            Self::Difference | Self::Exclusion | Self::Subtract | Self::Divide => {
                BlendGroup::Comparative
            }
            Self::Hue | Self::Saturation | Self::Color | Self::Luminosity => BlendGroup::Component,
        }
    }

    /// 是否非分离模式（要看三个通道的亮度 / 饱和度，不能逐通道独立算）。
    pub const fn is_non_separable(self) -> bool {
        matches!(
            self,
            Self::DarkerColor
                | Self::LighterColor
                | Self::Hue
                | Self::Saturation
                | Self::Color
                | Self::Luminosity
        )
    }

    /// 契约层用的稳定名字（跨 crate 只交换名字，不交换枚举）。
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Dissolve => "dissolve",
            Self::Darken => "darken",
            Self::Multiply => "multiply",
            Self::ColorBurn => "color_burn",
            Self::LinearBurn => "linear_burn",
            Self::DarkerColor => "darker_color",
            Self::Lighten => "lighten",
            Self::Screen => "screen",
            Self::ColorDodge => "color_dodge",
            Self::LinearDodgeAdd => "linear_dodge_add",
            Self::LighterColor => "lighter_color",
            Self::Overlay => "overlay",
            Self::SoftLight => "soft_light",
            Self::HardLight => "hard_light",
            Self::VividLight => "vivid_light",
            Self::LinearLight => "linear_light",
            Self::PinLight => "pin_light",
            Self::HardMix => "hard_mix",
            Self::Difference => "difference",
            Self::Exclusion => "exclusion",
            Self::Subtract => "subtract",
            Self::Divide => "divide",
            Self::Hue => "hue",
            Self::Saturation => "saturation",
            Self::Color => "color",
            Self::Luminosity => "luminosity",
        }
    }

    /// 从名字还原；未知名字返回 `None`（不猜）。
    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.tag() == tag)
    }

    /// 转成契约层的 `layer::PixelBlendMode`（`LayerStyle.blend` 用）。
    pub const fn to_contract(self) -> ContractBlendMode {
        ContractBlendMode(self.tag())
    }

    /// 从契约层还原；未知名字返回 `None`。
    pub fn from_contract(mode: ContractBlendMode) -> Option<Self> {
        Self::from_tag(mode.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tags_are_unique_and_round_trip() {
        let mut tags: Vec<&'static str> = PixelBlendMode::ALL.iter().map(|m| m.tag()).collect();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), 27);
        for mode in PixelBlendMode::ALL {
            assert_eq!(PixelBlendMode::from_tag(mode.tag()), Some(mode));
            assert_eq!(
                PixelBlendMode::from_contract(mode.to_contract()),
                Some(mode)
            );
        }
        assert_eq!(PixelBlendMode::from_tag("nosuch"), None);
    }

    #[test]
    fn groups_cover_all_modes() {
        assert_eq!(PixelBlendMode::Multiply.group(), BlendGroup::Darken);
        assert_eq!(PixelBlendMode::Screen.group(), BlendGroup::Lighten);
        assert_eq!(PixelBlendMode::Overlay.group(), BlendGroup::Contrast);
        assert_eq!(PixelBlendMode::Difference.group(), BlendGroup::Comparative);
        assert_eq!(PixelBlendMode::Luminosity.group(), BlendGroup::Component);
        assert_eq!(PixelBlendMode::Normal.group(), BlendGroup::Normal);
    }

    #[test]
    fn non_separable_set_is_exact() {
        let count = PixelBlendMode::ALL
            .iter()
            .filter(|m| m.is_non_separable())
            .count();
        assert_eq!(count, 6);
        assert!(PixelBlendMode::DarkerColor.is_non_separable());
        assert!(!PixelBlendMode::Multiply.is_non_separable());
    }
}
