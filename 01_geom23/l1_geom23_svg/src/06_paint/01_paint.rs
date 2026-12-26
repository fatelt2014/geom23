//! 绘制方式（`svg.md` §4 `paint`、§5）。
//!
//! `Paint` 四态：`none` / 颜色 / `url(#id)` 引用 / `currentColor`。颜色属性里读到的是
//! **sRGB 编码值**，[`parse_color`] 出口统一转线性 `Color4`（`00_doc/00_契约.md` §2.3），
//! alpha 非预乘。
//!
//! sRGB ↔ 线性与 HSL → RGB 一律走 `geom23_math`（`transfer` / `color`），本层只做
//! CSS 颜色语法解析，不再持有颜色公式。
//!
//! ```text
//! // svg.md §2 声明的 paint 契约在 l0_geom23_contracts 里没有对应模块，
//! //   Paint / Reference 暂由本层私有持有。
//! ```

use geom23_contracts::base::Color4;
use geom23_math::color::hsl_to_rgb as math_hsl_to_rgb;

/// sRGB 编码值 → 线性（转发 `geom23_math::transfer::srgb_to_linear`）。
pub use geom23_math::transfer::{linear_to_srgb, srgb_to_linear};

use crate::error::{Result, SvgError};

/// 指向 `id` 的引用（渐变、图案、蒙版、裁剪、滤镜、标记都走它，`svg.md` §6.5）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// 目标元素的 `id`（不含 `#`）。
    pub id: String,
}

impl Reference {
    /// 由裸 `id` 构造。
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }

    /// 解析 `url(#id)`、`url('#id')`、`#id` 三种写法。
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        if let Some(inner) = trimmed.strip_prefix('#') {
            let id = inner.trim();
            return (!id.is_empty()).then(|| Self::new(id));
        }
        let lower = trimmed.to_ascii_lowercase();
        if !lower.starts_with("url(") || !trimmed.ends_with(')') {
            return None;
        }
        let body = trimmed[4..trimmed.len() - 1]
            .trim()
            .trim_matches(|c| c == '\'' || c == '"');
        let id = body.strip_prefix('#')?.trim();
        (!id.is_empty()).then(|| Self::new(id))
    }

    /// 回写成 `#id`，方便选择器与日志。
    pub fn selector(&self) -> String {
        format!("#{}", self.id)
    }
}

/// 绘制方式。
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    /// `none`：不画。
    None,
    /// 纯色（线性 `Color4`）。
    Color(Color4),
    /// `url(#id)`：渐变 / 图案，引用在 [`crate::gradient`] / [`crate::pattern`] 里解析。
    Url(Reference),
    /// `currentColor`：取 `color` 属性，解析在 [`crate::builder`]。
    CurrentColor,
}

impl Default for Paint {
    /// SVG 默认 `fill` 是黑色，这里给「不画」以便 `None` 表示缺省。
    fn default() -> Self {
        Self::None
    }
}

/// 解析 `fill` / `stroke` 的取值。
pub fn parse_paint(text: &str) -> Result<Paint> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Ok(Paint::None);
    }
    if trimmed.eq_ignore_ascii_case("currentcolor") {
        return Ok(Paint::CurrentColor);
    }
    if trimmed.to_ascii_lowercase().starts_with("url(") {
        let reference =
            Reference::parse(trimmed).ok_or_else(|| SvgError::invalid("paint", trimmed))?;
        return Ok(Paint::Url(reference));
    }
    Ok(Paint::Color(parse_color(trimmed)?))
}

/// 解析颜色：`#rgb` / `#rgba` / `#rrggbb` / `#rrggbbaa`、`rgb()` / `rgba()` / `hsl()` /
/// `hsla()` 与常用命名色。返回值是**线性** `Color4`。
pub fn parse_color(text: &str) -> Result<Color4> {
    let trimmed = text.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        return parse_hex(hex).ok_or_else(|| SvgError::invalid("color", trimmed));
    }
    for name in ["rgba", "rgb"] {
        if let Some(body) = strip_function(trimmed, name) {
            return parse_rgb_function(body).ok_or_else(|| SvgError::invalid("color", trimmed));
        }
    }
    for name in ["hsla", "hsl"] {
        if let Some(body) = strip_function(trimmed, name) {
            return parse_hsl_function(body).ok_or_else(|| SvgError::invalid("color", trimmed));
        }
    }
    named_color(&trimmed.to_ascii_lowercase()).ok_or_else(|| SvgError::invalid("color", trimmed))
}

fn parse_hex(hex: &str) -> Option<Color4> {
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<Vec<u8>>>()?;
    let (r, g, b, a) = match digits.len() {
        3 => (digits[0] * 17, digits[1] * 17, digits[2] * 17, 255),
        4 => (
            digits[0] * 17,
            digits[1] * 17,
            digits[2] * 17,
            digits[3] * 17,
        ),
        6 => (
            digits[0] * 16 + digits[1],
            digits[2] * 16 + digits[3],
            digits[4] * 16 + digits[5],
            255,
        ),
        8 => (
            digits[0] * 16 + digits[1],
            digits[2] * 16 + digits[3],
            digits[4] * 16 + digits[5],
            digits[6] * 16 + digits[7],
        ),
        _ => return None,
    };
    Some(from_srgb_u8(r, g, b, f32::from(a) / 255.0))
}

fn parse_rgb_function(body: &str) -> Option<Color4> {
    let args = split_arguments(body);
    let (r, g, b) = match args.len() {
        3 | 4 => (
            channel(&args[0], 255.0)?,
            channel(&args[1], 255.0)?,
            channel(&args[2], 255.0)?,
        ),
        _ => return None,
    };
    let alpha = match args.get(3) {
        Some(text) => alpha_value(text)?,
        None => 1.0,
    };
    Some(from_srgb_u8(
        r.round() as u8,
        g.round() as u8,
        b.round() as u8,
        alpha,
    ))
}

fn parse_hsl_function(body: &str) -> Option<Color4> {
    let args = split_arguments(body);
    if args.len() != 3 && args.len() != 4 {
        return None;
    }
    let hue = args[0].trim_end_matches("deg").parse::<f64>().ok()?;
    let saturation = fraction(&args[1])?;
    let lightness = fraction(&args[2])?;
    let alpha = match args.get(3) {
        Some(text) => alpha_value(text)?,
        None => 1.0,
    };
    let [r, g, b] = math_hsl_to_rgb([hue, saturation, lightness]);
    Some(from_srgb_u8(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
        alpha,
    ))
}

fn strip_function<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let trimmed = text.trim();
    if trimmed.len() <= name.len() || !trimmed.is_char_boundary(name.len()) {
        return None;
    }
    if !trimmed[..name.len()].eq_ignore_ascii_case(name) {
        return None;
    }
    let rest = &trimmed[name.len()..];
    let inner = rest.strip_prefix('(')?;
    inner.strip_suffix(')').map(str::trim)
}

fn split_arguments(body: &str) -> Vec<String> {
    body.replace('/', " ")
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn channel(text: &str, max: f64) -> Option<f64> {
    let text = text.trim();
    let value = match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok()? / 100.0 * max,
        None => text.parse::<f64>().ok()?,
    };
    Some(value.clamp(0.0, max))
}

fn fraction(text: &str) -> Option<f64> {
    let text = text.trim();
    let value = match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().ok()? / 100.0,
        None => text.parse::<f64>().ok()?,
    };
    Some(value.clamp(0.0, 1.0))
}

fn alpha_value(text: &str) -> Option<f32> {
    fraction(text).map(|value| value as f32)
}

fn from_srgb_u8(r: u8, g: u8, b: u8, a: f32) -> Color4 {
    Color4 {
        r: srgb_to_linear(f32::from(r) / 255.0),
        g: srgb_to_linear(f32::from(g) / 255.0),
        b: srgb_to_linear(f32::from(b) / 255.0),
        a,
    }
}

fn named_color(name: &str) -> Option<Color4> {
    let (r, g, b) = match name {
        "black" => (0, 0, 0),
        "silver" => (192, 192, 192),
        "gray" | "grey" => (128, 128, 128),
        "white" => (255, 255, 255),
        "maroon" => (128, 0, 0),
        "red" => (255, 0, 0),
        "purple" => (128, 0, 128),
        "fuchsia" | "magenta" => (255, 0, 255),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "olive" => (128, 128, 0),
        "yellow" => (255, 255, 0),
        "navy" => (0, 0, 128),
        "blue" => (0, 0, 255),
        "teal" => (0, 128, 128),
        "aqua" | "cyan" => (0, 255, 255),
        "orange" => (255, 165, 0),
        "rebeccapurple" => (102, 51, 153),
        "transparent" => return Some(Color4::default()),
        _ => return None,
    };
    Some(from_srgb_u8(r, g, b, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colors_become_linear() {
        let red = parse_color("#f00").unwrap();
        assert!((red.r - 1.0).abs() < 1e-6);
        assert!((red.g).abs() < 1e-6);
        assert!((red.a - 1.0).abs() < 1e-6);
        let gray = parse_color("#808080").unwrap();
        assert!((gray.r - 0.2158).abs() < 1e-3);
    }

    #[test]
    fn rgb_and_rgba_functions_parse() {
        let blue = parse_color("rgb(0, 0, 255)").unwrap();
        assert!((blue.b - 1.0).abs() < 1e-6);
        let half = parse_color("rgba(0 0 255 / 50%)").unwrap();
        assert!((half.a - 0.5).abs() < 1e-6);
        let percent = parse_color("rgb(100%, 0%, 0%)").unwrap();
        assert!((percent.r - 1.0).abs() < 1e-6);
    }

    #[test]
    fn hsl_lands_on_expected_hue() {
        let green = parse_color("hsl(120, 100%, 50%)").unwrap();
        assert!((green.g - 1.0).abs() < 1e-3);
        assert!(green.r < 1e-3 && green.b < 1e-3);
    }

    #[test]
    fn named_colors_and_transparent() {
        assert_eq!(named_color("nope"), None);
        let transparent = parse_color("transparent").unwrap();
        assert!((transparent.a).abs() < 1e-6);
    }

    #[test]
    fn paint_variants() {
        assert_eq!(parse_paint("none").unwrap(), Paint::None);
        assert_eq!(parse_paint("currentColor").unwrap(), Paint::CurrentColor);
        assert_eq!(
            parse_paint("url(#grad)").unwrap(),
            Paint::Url(Reference::new("grad"))
        );
        assert!(matches!(parse_paint("red").unwrap(), Paint::Color(_)));
        assert!(parse_paint("vermillion").is_err());
    }

    #[test]
    fn reference_accepts_three_spellings() {
        assert_eq!(Reference::parse("url(#a)"), Some(Reference::new("a")));
        assert_eq!(Reference::parse("url('#a')"), Some(Reference::new("a")));
        assert_eq!(Reference::parse("#a"), Some(Reference::new("a")));
        assert_eq!(Reference::parse("url()"), None);
    }

    #[test]
    fn srgb_round_trip_is_stable() {
        for value in [0.0f32, 0.05, 0.5, 0.9, 1.0] {
            let back = linear_to_srgb(srgb_to_linear(value));
            assert!((back - value).abs() < 1e-5, "{value} → {back}");
        }
    }
}
