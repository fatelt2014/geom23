// USD 符合性待核：未过契约 §21 三闸
//! 是什么：主题与调色板。
//! 参数和返回：WidgetVisual 五态；Palette；Theme 的 dark() 与 light()。
//! 一般用法：整个应用只取一份 Theme，控件按状态取色。
//! 用在案例：3D 案例 与 panel_parameter 的配色

use geom23_core::math::color::Color;

/// 控件的观感状态。
///
/// 判定归控件，配色归主题。`Selected` 与 `Pressed` 分开，是因为「多选中的一个」
/// 与「正在按下的那个」在视觉上必须能区分，否则用户看不出自己点的是哪一个。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WidgetVisual {
    Normal,
    Hovered,
    Pressed,
    Selected,
    Disabled,
}

impl WidgetVisual {
    /// 全部状态，按「从静到动」排列，便于遍历测试与生成文档。
    pub const ALL: [WidgetVisual; 5] = [
        WidgetVisual::Normal,
        WidgetVisual::Hovered,
        WidgetVisual::Pressed,
        WidgetVisual::Selected,
        WidgetVisual::Disabled,
    ];
}

/// 一个状态下控件用的三种颜色。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Palette {
    pub background: Color,
    pub text: Color,
    pub border: Color,
}

/// UI 主题。所有尺寸单位都是**逻辑像素**（`vp`；egui 里叫 point，两者在本仓等价）。
///
/// 引擎开发工程师：不要把这里的数值交给 `platform::dpi::points_to_pixels`——那是排版
/// 「点」（1/72 英寸）的换算。theme token 直喂 egui 的 `FontId` / 间距，egui 再按
/// `pixels_per_point` 乘到物理像素；提前乘一次就是高分屏上的双重缩放。
#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    /// 深色主题标记。后端据此选 egui 的 `Theme::Dark` / `Theme::Light`，
    /// 也用于决定系统窗口边框的明暗。
    pub dark: bool,

    // ---- 语义色 ----
    /// 窗口底色（最底一层）。
    pub background: Color,
    /// 面板 / 卡片底色。
    pub surface: Color,
    /// 交替行、悬停底色等次级底色。
    pub surface_alt: Color,
    pub border: Color,
    pub text: Color,
    /// 次要文字（提示、单位、禁用态）。
    pub text_weak: Color,
    pub accent: Color,
    /// 铺在 `accent` 上的文字色。
    pub accent_text: Color,
    pub danger: Color,
    pub warning: Color,

    // ---- 字号与行高 ----
    pub font_sm: f32,
    pub font_md: f32,
    pub font_lg: f32,
    /// 行高倍数（相对字号），不是绝对值。
    pub line_height: f32,

    // ---- 间距与圆角 ----
    pub radius_sm: f32,
    pub radius_md: f32,
    pub spacing: f32,
    pub spacing_lg: f32,
    pub border_width: f32,

    // ---- 动效 ----
    /// 控件的过渡时长（毫秒）。`0` 表示关闭过渡，动画走即时切换。
    pub anim_ms: u32,
}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Theme {
    /// 深色主题：默认皮肤，与 `hello_sdk` 案例的实测底色一致（本仓不存截图）。
    pub fn dark() -> Self {
        Self {
            dark: true,
            background: Color::from_hex(0x12141A),
            surface: Color::from_hex(0x1A1D24),
            surface_alt: Color::from_hex(0x22262F),
            border: Color::from_hex(0x2E3440),
            text: Color::from_hex(0xE6E9EF),
            text_weak: Color::from_hex(0x98A1B2),
            accent: Color::from_hex(0x3D7EFF),
            accent_text: Color::WHITE,
            danger: Color::from_hex(0xE5484D),
            warning: Color::from_hex(0xE3A008),

            font_sm: 12.0,
            font_md: 14.0,
            font_lg: 18.0,
            line_height: 1.45,

            radius_sm: 3.0,
            radius_md: 6.0,
            spacing: 8.0,
            spacing_lg: 16.0,
            border_width: 1.0,

            anim_ms: 120,
        }
    }

    /// 浅色主题。与深色只有颜色不同，尺寸完全一致——
    /// 尺寸随主题变化会让切换皮肤时整个界面跳一下。
    pub fn light() -> Self {
        Self {
            dark: false,
            background: Color::from_hex(0xF5F6F8),
            surface: Color::WHITE,
            surface_alt: Color::from_hex(0xEDEFF3),
            border: Color::from_hex(0xD6DAE1),
            text: Color::from_hex(0x1B1F27),
            text_weak: Color::from_hex(0x5B6472),
            accent: Color::from_hex(0x2563EB),
            accent_text: Color::WHITE,
            danger: Color::from_hex(0xC62A2F),
            warning: Color::from_hex(0xB45309),
            ..Self::dark()
        }
    }

    /// 换主色，其余不变。用于按产品线 / 品牌色生成一套主题。
    pub fn with_accent(mut self, accent: Color) -> Self {
        self.accent = accent;
        self
    }

    /// 工作台皮肤（设计稿「左边栏」那套）：炭灰底 #262626、控件 #404040、主色 #525BFF。
    ///
    /// 与 [`Theme::dark`] 的区别只有颜色与少量尺寸：底色更中性的灰、控件是「填充块」
    /// 而不是「带边框的框」，所以 `border` 与控件底同色（视觉上无描边），主色偏靛蓝。
    pub fn studio() -> Self {
        Self {
            dark: true,
            background: Color::from_hex(0x262626),
            surface: Color::from_hex(0x404040),
            surface_alt: Color::from_hex(0x4D4C4C),
            border: Color::from_hex(0x3C3C3C),
            text: Color::WHITE,
            text_weak: Color::from_hex(0xA6A6A6),
            accent: Color::from_hex(0x525BFF),
            accent_text: Color::WHITE,
            danger: Color::from_hex(0xE5484D),
            warning: Color::from_hex(0xE3A008),

            font_sm: 12.0,
            font_md: 13.0,
            font_lg: 20.0,
            line_height: 1.4,

            radius_sm: 3.5,
            radius_md: 4.5,
            spacing: 8.0,
            spacing_lg: 13.0,
            border_width: 1.0,

            anim_ms: 90,
        }
    }

    /// 换明暗。等价于「换成相反的那一套皮肤」，自定义过的颜色会被覆盖——
    /// 这是有意的：明暗两套的对比度关系必须成套，单改一半必然是糊的。
    pub fn with_dark(self, dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    /// 状态 → 配色。
    pub fn palette(&self, visual: WidgetVisual) -> Palette {
        match visual {
            WidgetVisual::Normal => Palette {
                background: self.surface,
                text: self.text,
                border: self.border,
            },
            WidgetVisual::Hovered => Palette {
                background: self.surface_alt,
                text: self.text,
                border: self.border,
            },
            WidgetVisual::Pressed => Palette {
                background: self.accent,
                text: self.accent_text,
                border: self.accent,
            },
            WidgetVisual::Selected => Palette {
                background: self.surface_alt,
                text: self.accent,
                border: self.accent,
            },
            WidgetVisual::Disabled => Palette {
                background: self.surface,
                text: self.text_weak,
                border: self.border,
            },
        }
    }

    /// 一行文字占的高度（逻辑像素），布局与滚动容器都要用它。
    pub fn line_box(&self, font_size: f32) -> f32 {
        (font_size * self.line_height).round()
    }

    /// 动效时长，秒。`anim_ms == 0` 时给 0，调用方据此走即时路径。
    pub fn anim_seconds(&self) -> f32 {
        self.anim_ms as f32 / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_differ_only_in_color() {
        let (d, l) = (Theme::dark(), Theme::light());
        assert!(d.dark && !l.dark);
        assert_ne!(d.background, l.background);
        // 尺寸必须一模一样，否则切皮肤时界面会跳。
        assert_eq!(d.font_md, l.font_md);
        assert_eq!(d.spacing, l.spacing);
        assert_eq!(d.radius_md, l.radius_md);
        assert_eq!(d.anim_ms, l.anim_ms);
    }

    #[test]
    fn every_state_has_a_distinct_look() {
        let t = Theme::dark();
        // 常态 / 悬停 / 按下必须两两不同，否则用户看不出自己在点哪里。
        assert_ne!(
            t.palette(WidgetVisual::Normal).background,
            t.palette(WidgetVisual::Hovered).background
        );
        assert_ne!(
            t.palette(WidgetVisual::Hovered).background,
            t.palette(WidgetVisual::Pressed).background
        );
        // 选中态靠边框与文字色区分，不靠底色（底色与悬停一致）。
        let sel = t.palette(WidgetVisual::Selected);
        assert_eq!(sel.border, t.accent);
        assert_eq!(sel.text, t.accent);
        // 禁用态文字用弱色。
        assert_eq!(t.palette(WidgetVisual::Disabled).text, t.text_weak);
    }

    #[test]
    fn accent_reaches_every_state_that_uses_it() {
        let accent = Color::from_hex(0x00C48C);
        let t = Theme::dark().with_accent(accent);
        assert_eq!(t.palette(WidgetVisual::Pressed).background, accent);
        assert_eq!(t.palette(WidgetVisual::Selected).border, accent);
        // 不影响与主色无关的色。
        assert_eq!(t.danger, Theme::dark().danger);
    }

    #[test]
    fn line_box_follows_font_and_line_height() {
        let t = Theme::dark();
        assert_eq!(t.line_box(t.font_md), (t.font_md * t.line_height).round());
        assert!(t.line_box(t.font_lg) > t.line_box(t.font_md));
    }

    #[test]
    fn animation_can_be_disabled() {
        let mut t = Theme::dark();
        assert!(t.anim_seconds() > 0.0);
        t.anim_ms = 0;
        assert_eq!(t.anim_seconds(), 0.0);
    }

    #[test]
    fn with_dark_switches_whole_palette() {
        let t = Theme::dark().with_accent(Color::RED).with_dark(false);
        assert_eq!(t, Theme::light());
    }
}
