//! 样式属性枚举（`svg.md` §4 `style`、§6.3）。
//!
//! 枚举能换成契约类型的就换成契约的（[`FillRule`] / [`CapStyle`] / [`JoinStyle`] 直接复用
//! `geom23_contracts::curve`），本层只补契约里没有的 `visibility`。

pub use geom23_contracts::curve::{CapStyle, FillRule, JoinStyle};

use crate::error::{Result, SvgError};
use crate::length::{Length, LengthContext};
use crate::syntax::parse_number_list;

/// `visibility` 取值（`collapse` 在 SVG 里等同 `hidden`，这里保留区分）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    /// 可见。
    #[default]
    Visible,
    /// 不画，但仍占位。
    Hidden,
    /// 表格语义里的收拢；SVG 图形上等同 `hidden`。
    Collapse,
}

/// 可继承属性名单（`svg.md` §6.3）：这些沿树向下继承，其余一律用默认值。
pub const INHERITED: [&str; 12] = [
    "color",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
];

/// 是否是可继承属性。
pub fn is_inherited(name: &str) -> bool {
    INHERITED.contains(&name)
}

/// 解析 `fill-rule`。
pub fn parse_fill_rule(text: &str) -> Result<FillRule> {
    match text.trim() {
        "nonzero" => Ok(FillRule::NonZero),
        "evenodd" => Ok(FillRule::EvenOdd),
        other => Err(SvgError::invalid("fill-rule", other)),
    }
}

/// 解析 `stroke-linecap`。
pub fn parse_cap(text: &str) -> Result<CapStyle> {
    match text.trim() {
        "butt" => Ok(CapStyle::Butt),
        "round" => Ok(CapStyle::Round),
        "square" => Ok(CapStyle::Square),
        other => Err(SvgError::invalid("stroke-linecap", other)),
    }
}

/// 解析 `stroke-linejoin`。
pub fn parse_join(text: &str) -> Result<JoinStyle> {
    match text.trim() {
        "miter" => Ok(JoinStyle::Miter),
        "round" => Ok(JoinStyle::Round),
        "bevel" => Ok(JoinStyle::Bevel),
        other => Err(SvgError::invalid("stroke-linejoin", other)),
    }
}

/// 解析 `visibility`。
pub fn parse_visibility(text: &str) -> Result<Visibility> {
    match text.trim() {
        "visible" => Ok(Visibility::Visible),
        "hidden" => Ok(Visibility::Hidden),
        "collapse" => Ok(Visibility::Collapse),
        other => Err(SvgError::invalid("visibility", other)),
    }
}

/// 解析 0..=1 的 opacity（支持 `50%`）。
pub fn parse_opacity(text: &str) -> Result<f32> {
    let trimmed = text.trim();
    let value = match trimmed.strip_suffix('%') {
        Some(percent) => crate::syntax::parse_number(percent)? / 100.0,
        None => crate::syntax::parse_number(trimmed)?,
    };
    Ok(value.clamp(0.0, 1.0) as f32)
}

/// 解析长度型属性（`stroke-width`、`stroke-dashoffset`）。
pub fn parse_length_value(text: &str, ctx: &LengthContext) -> Result<f32> {
    Ok(Length::parse(text)?.user_units(ctx)? as f32)
}

/// 解析 `stroke-dasharray`；`none` 给空表。
pub fn parse_dasharray(text: &str, ctx: &LengthContext) -> Result<Vec<f32>> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for value in parse_number_list(trimmed)? {
        if value.is_nan() || value < 0.0 {
            return Err(SvgError::invalid("stroke-dasharray", trimmed));
        }
        out.push(value as f32);
    }
    let _ = ctx;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_match_contract_variants() {
        assert_eq!(parse_fill_rule("evenodd").unwrap(), FillRule::EvenOdd);
        assert_eq!(parse_cap("square").unwrap(), CapStyle::Square);
        assert_eq!(parse_join("bevel").unwrap(), JoinStyle::Bevel);
        assert_eq!(parse_visibility("hidden").unwrap(), Visibility::Hidden);
    }

    #[test]
    fn opacity_accepts_percent_and_clamps() {
        assert!((parse_opacity("50%").unwrap() - 0.5).abs() < 1e-6);
        assert!((parse_opacity("3").unwrap() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn dasharray_none_is_empty() {
        let ctx = LengthContext::default();
        assert!(parse_dasharray("none", &ctx).unwrap().is_empty());
        assert_eq!(parse_dasharray("4 2", &ctx).unwrap(), vec![4.0, 2.0]);
        assert!(parse_dasharray("-1", &ctx).is_err());
    }

    #[test]
    fn inherited_list_covers_paint_properties() {
        assert!(is_inherited("fill"));
        assert!(is_inherited("stroke-width"));
        assert!(!is_inherited("opacity"));
        assert!(!is_inherited("transform"));
    }
}
