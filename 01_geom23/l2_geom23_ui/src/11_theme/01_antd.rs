// 代码风格鸿蒙化
// USD 未涉及：纯界面颜色 / 尺寸 token（sRGB 数据，不碰 USD 场景）
//! Ant Design 默认样式表（SDK 界面层主题；迁自 V2 `geom23-ui-sdk::antd` 与 `02_engine/ui/theme/theme_antdesign.rs`）：
//! 浅色（`defaultAlgorithm`）/ 深色（`darkAlgorithm`）两套调色板 + 字号 / 圆角 / 间距 / 控件高度 token，
//! 以及按模式取色函数。颜色保存 sRGB 8 位，落笔前统一转线性 `Color4`。
//!
//! 参数和返回：`LIGHT` / `DARK` 两份 [`Palette`]；`ThemeColorMode::fromEnv()` 从环境变量
//! `GEOM23_UI_THEME=dark|light` / `GEOM23_UI_LIGHT` / `GEOM23_UI_DARK` 读初始模式（默认深色）。
//! 边界：只提供纯数据与取色（sRGB→线性复用 `geom23_image::transfer::srgb_to_linear`）；排版、落笔归上层。

use geom23_contracts::base::Color4;
use geom23_image::transfer::srgb_to_linear;

/// sRGB 8 位颜色（r/g/b/a；`to_color4` 转线性预乘前的直通色）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AntColor {
    /// 红通道（sRGB 0..255）。
    pub r: u8,
    /// 绿通道（sRGB 0..255）。
    pub g: u8,
    /// 蓝通道（sRGB 0..255）。
    pub b: u8,
    /// 透明度（0..255，255 = 不透明）。
    pub a: u8,
}

impl AntColor {
    /// `#RRGGBB` 不透明色。
    #[must_use]
    pub const fn hex(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: 255,
        }
    }

    /// `rgba(r, g, b, a)`（分量按 sRGB 0..255 给）。
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// 换成同色不同透明度。
    #[must_use]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// sRGB → 线性直通 `Color4`（落笔用）。
    #[must_use]
    pub fn to_color4(self) -> Color4 {
        let lin = |c: u8| srgb_to_linear(f32::from(c) / 255.0);
        Color4 {
            r: lin(self.r),
            g: lin(self.g),
            b: lin(self.b),
            a: f32::from(self.a) / 255.0,
        }
    }
}

/// Ant Design 调色板（字段名与 V2 `geom23_ui_sdk::antd::Palette` 逐字一致，只留界面用的子集）。
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    /// 品牌主色 `colorPrimary`。
    pub color_primary: AntColor,
    /// 主色悬停 `colorPrimaryHover`。
    pub color_primary_hover: AntColor,
    /// 主色按下 `colorPrimaryActive`。
    pub color_primary_active: AntColor,
    /// 选中底 `colorPrimaryBg`。
    pub color_primary_bg: AntColor,
    /// 错误色 `colorError`。
    pub color_error: AntColor,
    /// 成功色 `colorSuccess`。
    pub color_success: AntColor,
    /// 警示色 `colorWarning`。
    pub color_warning: AntColor,
    /// 一级文本 `colorText`。
    pub color_text: AntColor,
    /// 二级文本 `colorTextSecondary`。
    pub color_text_secondary: AntColor,
    /// 三级文本 `colorTextTertiary`。
    pub color_text_tertiary: AntColor,
    /// 占位 / 禁用文本 `colorTextQuaternary`。
    pub color_text_quaternary: AntColor,
    /// 强调底上的反色字 `colorTextLightSolid`。
    pub color_text_light_solid: AntColor,
    /// 窗口 / 页面底 `colorBgLayout`。
    pub color_bg_layout: AntColor,
    /// 容器 / 面板底 `colorBgContainer`。
    pub color_bg_container: AntColor,
    /// 浮层底 `colorBgElevated`。
    pub color_bg_elevated: AntColor,
    /// 二级底板（`colorFillTertiary` 实色近似）。
    pub color_bg_secondary: AntColor,
    /// 边框 `colorBorder`。
    pub color_border: AntColor,
    /// 次级分隔线 `colorBorderSecondary`。
    pub color_border_secondary: AntColor,
    /// 分割线 `colorSplit`。
    pub color_split: AntColor,
    /// 文字类悬停底 `colorBgTextHover`。
    pub color_bg_text_hover: AntColor,
    /// 浅底 `colorFillAlter`。
    pub color_fill_alter: AntColor,
    /// 禁用底 `colorFill`。
    pub color_fill: AntColor,
}

/// 浅色主题（`defaultAlgorithm`，bgBase=#fff、textBase=#000）。
pub const LIGHT: Palette = Palette {
    color_primary: AntColor::hex(0x1677FF),
    color_primary_hover: AntColor::hex(0x4096FF),
    color_primary_active: AntColor::hex(0x0958D9),
    color_primary_bg: AntColor::hex(0xE6F4FF),
    color_error: AntColor::hex(0xFF4D4F),
    color_success: AntColor::hex(0x52C41A),
    color_warning: AntColor::hex(0xFAAD14),
    color_text: AntColor::rgba(0, 0, 0, 224),
    color_text_secondary: AntColor::rgba(0, 0, 0, 166),
    color_text_tertiary: AntColor::rgba(0, 0, 0, 115),
    color_text_quaternary: AntColor::rgba(0, 0, 0, 64),
    color_text_light_solid: AntColor::rgba(255, 255, 255, 255),
    color_bg_layout: AntColor::hex(0xF5F5F5),
    color_bg_container: AntColor::hex(0xFFFFFF),
    color_bg_elevated: AntColor::hex(0xFFFFFF),
    color_bg_secondary: AntColor::hex(0xF5F5F5),
    color_border: AntColor::hex(0xD9D9D9),
    color_border_secondary: AntColor::hex(0xF0F0F0),
    color_split: AntColor::rgba(0, 0, 0, 15),
    color_bg_text_hover: AntColor::rgba(0, 0, 0, 15),
    color_fill_alter: AntColor::rgba(0, 0, 0, 5),
    color_fill: AntColor::rgba(0, 0, 0, 38),
};

/// 深色主题（`darkAlgorithm`，bgBase=#000、textBase=#fff）。
pub const DARK: Palette = Palette {
    color_primary: AntColor::hex(0x1668DC),
    color_primary_hover: AntColor::hex(0x3C89E8),
    color_primary_active: AntColor::hex(0x1554AD),
    color_primary_bg: AntColor::hex(0x15325B),
    color_error: AntColor::hex(0xDC4446),
    color_success: AntColor::hex(0x49AA19),
    color_warning: AntColor::hex(0xD89614),
    color_text: AntColor::rgba(255, 255, 255, 217),
    color_text_secondary: AntColor::rgba(255, 255, 255, 166),
    color_text_tertiary: AntColor::rgba(255, 255, 255, 115),
    color_text_quaternary: AntColor::rgba(255, 255, 255, 64),
    color_text_light_solid: AntColor::rgba(255, 255, 255, 255),
    color_bg_layout: AntColor::hex(0x000000),
    color_bg_container: AntColor::hex(0x141414),
    color_bg_elevated: AntColor::hex(0x1F1F1F),
    color_bg_secondary: AntColor::hex(0x262626),
    color_border: AntColor::hex(0x424242),
    color_border_secondary: AntColor::hex(0x303030),
    color_split: AntColor::rgba(253, 253, 253, 31),
    color_bg_text_hover: AntColor::rgba(255, 255, 255, 31),
    color_fill_alter: AntColor::rgba(255, 255, 255, 10),
    color_fill: AntColor::rgba(255, 255, 255, 46),
};

/// 按深浅模式取调色板（`true` = 深色）。
#[must_use]
pub const fn palette(dark: bool) -> &'static Palette {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}

/// 应用深浅色模式（默认深色 / 暗黑模式；`Light` 为白天模式）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeColorMode {
    /// 浅色（白天模式）。
    Light,
    /// 深色（暗黑模式，默认）。
    #[default]
    Dark,
}

impl ThemeColorMode {
    /// 从环境变量读取初始模式：`GEOM23_UI_THEME=light|dark`，或 `GEOM23_UI_LIGHT=1` / `GEOM23_UI_DARK=1`；默认深色。
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var("GEOM23_UI_THEME").ok().as_deref() {
            Some("light") | Some("Light") | Some("LIGHT") => Self::Light,
            Some("dark") | Some("Dark") | Some("DARK") => Self::Dark,
            _ if std::env::var_os("GEOM23_UI_DARK").is_some() => Self::Dark,
            _ if std::env::var_os("GEOM23_UI_LIGHT").is_some() => Self::Light,
            _ => Self::Dark,
        }
    }

    /// 当前模式的调色板。
    #[must_use]
    pub const fn palette(self) -> &'static Palette {
        palette(self.dark())
    }

    /// 是否深色。
    #[must_use]
    pub const fn dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    /// 切换深浅。
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }

    /// 中文短名（`浅色` / `深色`）。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Light => "浅色",
            Self::Dark => "深色",
        }
    }
}

/// 字号阶梯（antd 前六档）：12 / 14 / 16 / 20 / 24 / 30。
pub const FONT_SIZES: [f32; 6] = [12.0, 14.0, 16.0, 20.0, 24.0, 30.0];
/// `fontSizeSM`：12。
pub const FONT_SIZE_SM: f32 = 12.0;
/// `fontSize`：14（正文）。
pub const FONT_SIZE: f32 = 14.0;
/// `fontSizeLG`：16。
pub const FONT_SIZE_LG: f32 = 16.0;
/// `fontSizeXL`：20。
pub const FONT_SIZE_XL: f32 = 20.0;
/// 正文行高（antd `lineHeight` = 22）。
pub const LINE_HEIGHT: f32 = 22.0;
/// 圆角：6（按钮 / 输入框）。
pub const RADIUS: f32 = 6.0;
/// 大圆角：8（卡片 / 面板）。
pub const RADIUS_LG: f32 = 8.0;
/// 小圆角：4。
pub const RADIUS_SM: f32 = 4.0;
/// 间距档：12。
pub const PADDING_SM: f32 = 12.0;
/// 间距档：16。
pub const MARGIN: f32 = 16.0;
/// 间距档：4。
pub const SIZE_XXS: f32 = 4.0;
/// 间距档：8。
pub const SIZE_XS: f32 = 8.0;
/// 控件标准高：32。
pub const CONTROL_HEIGHT: f32 = 32.0;
/// 线宽：1。
pub const LINE_WIDTH: f32 = 1.0;
/// 按钮左右内边距：15。
pub const BUTTON_PADDING_INLINE: f32 = 15.0;
/// 按钮上下内边距：9。
pub const BUTTON_PADDING_BLOCK: f32 = 9.0;
/// 菜单项高度：40。
pub const MENU_ITEM_HEIGHT: f32 = 40.0;
/// 菜单分组标题行高：38（`padding 8px 16px` + 行高 22）。
pub const MENU_GROUP_HEIGHT: f32 = 38.0;
/// 页签高度：46。
pub const TABS_HEIGHT: f32 = 46.0;
/// 页签项间距：32。
pub const TABS_GUTTER: f32 = 32.0;
/// 页签激活墨条高：2。
pub const TABS_INK_BAR: f32 = 2.0;

/// `colorPrimary`。
#[must_use]
pub const fn brand(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_primary
}

/// `colorText`。
#[must_use]
pub const fn font_primary(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_text
}

/// `colorTextSecondary`。
#[must_use]
pub const fn font_secondary(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_text_secondary
}

/// `colorTextTertiary`。
#[must_use]
pub const fn font_tertiary(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_text_tertiary
}

/// `colorBgContainer`。
#[must_use]
pub const fn background_primary(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_bg_container
}

/// `colorBgSecondary`（二级底板）。
#[must_use]
pub const fn background_secondary(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_bg_secondary
}

/// `colorBgLayout`（窗口底）。
#[must_use]
pub const fn background_layout(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_bg_layout
}

/// `colorBorder`。
#[must_use]
pub const fn border(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_border
}

/// `colorBorderSecondary`。
#[must_use]
pub const fn border_secondary(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_border_secondary
}

/// `colorPrimaryBg`。
#[must_use]
pub const fn primary_bg(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_primary_bg
}

/// `colorError`。
#[must_use]
pub const fn error(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_error
}

/// 目录树底色（`colorBgContainer`）。
#[must_use]
pub const fn tree_bg(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_bg_container
}

/// 目录树选中底（`colorPrimaryBg`）。
#[must_use]
pub const fn tree_active_bg(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_primary_bg
}

/// 目录树悬停底（`colorBgSecondary`）。
#[must_use]
pub const fn tree_hover_bg(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_bg_secondary
}

/// 目录树层级引导线（`colorBorderSecondary`）。
#[must_use]
pub const fn tree_guide(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_border_secondary
}

/// 目录树展开箭头（`colorTextTertiary`）。
#[must_use]
pub const fn tree_chevron(mode: ThemeColorMode) -> AntColor {
    mode.palette().color_text_tertiary
}

/// 全透明色。
#[must_use]
pub const fn transparent() -> AntColor {
    AntColor::rgba(0, 0, 0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antd_tokens_match_v2_values() {
        assert_eq!(LIGHT.color_primary, AntColor::hex(0x1677FF));
        assert_eq!(DARK.color_primary, AntColor::hex(0x1668DC));
        assert_eq!(DARK.color_bg_container, AntColor::hex(0x141414));
        assert_eq!(FONT_SIZES, [12.0, 14.0, 16.0, 20.0, 24.0, 30.0]);
        assert_eq!(TABS_HEIGHT, 46.0);
        assert!(ThemeColorMode::default().dark());
        assert_eq!(ThemeColorMode::Dark.toggle(), ThemeColorMode::Light);
    }

    #[test]
    fn color4_converts_srgb_to_linear() {
        let white = AntColor::hex(0xFFFFFF).to_color4();
        assert!((white.r - 1.0).abs() < 1e-6 && (white.a - 1.0).abs() < 1e-6);
        let black = AntColor::hex(0x000000).to_color4();
        assert!(black.r.abs() < 1e-6);
    }
}