//! 主题契约（Provisional）。
//!
//! `l2_geom23_ui` 负「主题」，但主题是**应用侧**给的：本模块定义令牌集合，
//! 应用（含 product 侧）只需给数值。暗色 / 亮色两套并列，默认暗色。
//!
//! 口径：颜色一律线性非预乘 [`Color4`]（§2.3），显示编码在上屏阶段统一做；
//! 尺寸一律逻辑单位，与 `SurfaceLease::dpi` 一起换算。

use crate::base::Color4;

/// 色彩方案。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorScheme {
    /// 暗色（默认）。
    #[default]
    Dark,
    /// 亮色。
    Light,
}

/// 颜色令牌角色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorRole {
    /// 窗口底色。
    Background,
    /// 面板 / 卡片底色。
    Surface,
    /// 次级面板底色。
    SurfaceAlt,
    /// 分隔线与边框。
    Border,
    /// 主文本。
    TextPrimary,
    /// 次文本。
    TextSecondary,
    /// 强调色（主按钮、选中态）。
    Accent,
    /// 强调色悬停。
    AccentHover,
    /// 危险色。
    Danger,
    /// 警告色。
    Warning,
    /// 成功色。
    Success,
    /// 遮罩层。
    Overlay,
}

/// 一个颜色令牌。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeColor {
    /// 角色。
    pub role: ColorRole,
    /// 取值，线性非预乘。
    pub color: Color4,
}

/// 排版令牌，逻辑单位。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typography {
    /// 注释字号。
    pub caption: f32,
    /// 正文字号。
    pub body: f32,
    /// 小标题字号。
    pub subtitle: f32,
    /// 标题字号。
    pub title: f32,
    /// 行高倍率，`1.0` 为字体默认。
    pub line_height: f32,
}

/// 形状令牌，逻辑单位。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    /// 小圆角。
    pub radius_sm: f32,
    /// 中圆角。
    pub radius_md: f32,
    /// 大圆角。
    pub radius_lg: f32,
    /// 边框宽度。
    pub border_width: f32,
}

/// 间距令牌，逻辑单位。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spacing {
    /// 最小间距。
    pub xxs: f32,
    /// 小块间距。
    pub xs: f32,
    /// 常规间距。
    pub sm: f32,
    /// 组间距。
    pub md: f32,
    /// 区块间距。
    pub lg: f32,
    /// 页面边距。
    pub xl: f32,
}

/// 一套完整主题。
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// 色彩方案。
    pub scheme: ColorScheme,
    /// 颜色令牌。
    pub colors: Vec<ThemeColor>,
    /// 排版。
    pub typography: Typography,
    /// 形状。
    pub shape: Shape,
    /// 间距。
    pub spacing: Spacing,
}

impl Theme {
    /// 按角色取色；该角色缺失时返回 `None`。
    ///
    /// 查色只认这一个入口：`l2_geom23_ui` 的录制期与 product 的构建期都不许再各自
    /// 线性扫 `colors`，否则同一张查找表会有两份、缺角色时的行为也会有两套。
    /// 缺失怎么兜底由调用方决定——要固定兜底值用 [`Theme::color_or`]。
    pub fn color(&self, role: ColorRole) -> Option<Color4> {
        self.colors
            .iter()
            .find(|token| token.role == role)
            .map(|token| token.color)
    }

    /// 按角色取色，缺失时回报 `fallback`。
    ///
    /// `fallback` 由调用方给而不是契约内定：契约里没有「标准暗色调色板」这种东西
    /// （颜色是应用侧的数据，见模块文档），契约只保证**查找与缺失判定只有一处**。
    pub fn color_or(&self, role: ColorRole, fallback: Color4) -> Color4 {
        self.color(role).unwrap_or(fallback)
    }
}

/// 主题来源：应用侧实现，UI 每帧按需取，不缓存副本。
pub trait ThemeSource {
    /// 取指定方案的主题。
    fn theme(&self, scheme: ColorScheme) -> Theme;

    /// 当前方案。
    fn scheme(&self) -> ColorScheme;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme_with(colors: Vec<ThemeColor>) -> Theme {
        Theme {
            scheme: ColorScheme::Dark,
            colors,
            typography: Typography::default(),
            shape: Shape::default(),
            spacing: Spacing::default(),
        }
    }

    #[test]
    fn color_finds_the_token_by_role() {
        let red = Color4 {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let theme = theme_with(vec![ThemeColor {
            role: ColorRole::Accent,
            color: red,
        }]);
        assert_eq!(theme.color(ColorRole::Accent), Some(red));
    }

    #[test]
    fn color_returns_none_instead_of_guessing() {
        let theme = theme_with(Vec::new());
        // 契约不替应用编颜色：缺就是缺。
        assert_eq!(theme.color(ColorRole::TextPrimary), None);
    }

    #[test]
    fn color_or_only_uses_fallback_when_missing() {
        let blue = Color4 {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 1.0,
        };
        let grey = Color4 {
            r: 0.5,
            g: 0.5,
            b: 0.5,
            a: 1.0,
        };
        let with = theme_with(vec![ThemeColor {
            role: ColorRole::Surface,
            color: blue,
        }]);
        assert_eq!(with.color_or(ColorRole::Surface, grey), blue);
        assert_eq!(with.color_or(ColorRole::Danger, grey), grey);
    }

    #[test]
    fn first_token_wins_when_a_role_repeats() {
        let first = Color4 {
            r: 0.1,
            g: 0.2,
            b: 0.3,
            a: 1.0,
        };
        let second = Color4 {
            r: 0.9,
            g: 0.9,
            b: 0.9,
            a: 1.0,
        };
        let theme = theme_with(vec![
            ThemeColor {
                role: ColorRole::Border,
                color: first,
            },
            ThemeColor {
                role: ColorRole::Border,
                color: second,
            },
        ]);
        // 重复角色取先出现的那条，行为写死在这里，免得两处调用方各猜一种。
        assert_eq!(theme.color(ColorRole::Border), Some(first));
    }
}
