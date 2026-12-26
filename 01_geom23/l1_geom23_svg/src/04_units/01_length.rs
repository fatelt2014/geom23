//! 长度与单位（`svg.md` §4 `units`、§6.1）。
//!
//! 一律 f64 用户单位；`px` 是基准（CSS 96 dpi），所以
//! `1in = 96px`、`1pt = 4/3px`、`1pc = 16px`、`1cm = 96/2.54px`、`1mm = 96/25.4px`。
//! `em` / `ex` 取 [`LengthContext`] 里的字号与 x 高；百分比必须有参考长度，否则报错而不是猜。

use crate::error::{Result, SvgError};

/// 长度单位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// 无单位（用户单位）。
    None,
    /// CSS 像素（基准）。
    Px,
    /// 点。
    Pt,
    /// 派卡。
    Pc,
    /// 英寸。
    In,
    /// 厘米。
    Cm,
    /// 毫米。
    Mm,
    /// 相对字号。
    Em,
    /// 相对 x 高。
    Ex,
    /// 百分比。
    Percent,
}

impl Unit {
    /// 是否为绝对单位（与上下文无关）。
    pub fn is_absolute(self) -> bool {
        matches!(
            self,
            Self::None | Self::Px | Self::Pt | Self::Pc | Self::In | Self::Cm | Self::Mm
        )
    }
}

/// 带单位的长度。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    /// 数值部分。
    pub value: f64,
    /// 单位。
    pub unit: Unit,
}

impl Length {
    /// 用数值与单位构造。
    pub fn new(value: f64, unit: Unit) -> Self {
        Self { value, unit }
    }

    /// 零长度。
    pub fn zero() -> Self {
        Self::new(0.0, Unit::None)
    }

    /// 解析 `"12"`、`"1.5em"`、`"50%"`、`"2cm"` 这类写法。
    pub fn parse(text: &str) -> Result<Self> {
        let trimmed = text.trim();
        let (value, rest) = crate::syntax::scan_number(trimmed)
            .ok_or_else(|| SvgError::invalid("length", trimmed))?;
        let suffix = rest.trim().to_ascii_lowercase();
        let unit = match suffix.as_str() {
            "" => Unit::None,
            "px" => Unit::Px,
            "pt" => Unit::Pt,
            "pc" => Unit::Pc,
            "in" => Unit::In,
            "cm" => Unit::Cm,
            "mm" => Unit::Mm,
            "em" => Unit::Em,
            "ex" => Unit::Ex,
            "%" => Unit::Percent,
            _ => return Err(SvgError::invalid("length", trimmed)),
        };
        Ok(Self { value, unit })
    }

    /// 换算成用户单位；百分比缺参考长度时报错。
    pub fn user_units(&self, ctx: &LengthContext) -> Result<f64> {
        let scaled = match self.unit {
            Unit::None | Unit::Px => self.value,
            Unit::Pt => self.value * 96.0 / 72.0,
            Unit::Pc => self.value * 16.0,
            Unit::In => self.value * 96.0,
            Unit::Cm => self.value * 96.0 / 2.54,
            Unit::Mm => self.value * 96.0 / 25.4,
            Unit::Em => self.value * ctx.font_size,
            Unit::Ex => self.value * ctx.ex_height,
            Unit::Percent => {
                let base = ctx.percent_base.ok_or(SvgError::Unsupported(
                    "percentage length needs a reference length",
                ))?;
                self.value / 100.0 * base
            }
        };
        Ok(scaled)
    }
}

/// 单位换算上下文：字号、x 高、百分比参考长度。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LengthContext {
    /// 当前字号（用户单位），`em` 与 `font-size` 用。
    pub font_size: f64,
    /// 当前 x 高（用户单位），`ex` 用。
    pub ex_height: f64,
    /// 百分比参考长度；没有参考时百分比一律报错。
    pub percent_base: Option<f64>,
}

impl Default for LengthContext {
    /// SVG 默认字号 16px、x 高取字号一半。
    fn default() -> Self {
        Self {
            font_size: 16.0,
            ex_height: 8.0,
            percent_base: None,
        }
    }
}

impl LengthContext {
    /// 换一份百分比参考长度（宽、高、对角线各用各的）。
    pub fn with_base(mut self, base: f64) -> Self {
        self.percent_base = Some(base);
        self
    }

    /// 换一份字号。
    pub fn with_font_size(mut self, font_size: f64) -> Self {
        self.font_size = font_size;
        self.ex_height = font_size * 0.5;
        self
    }
}

/// 坐标单位口径（`gradientUnits` / `patternUnits` / `maskUnits` 共用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    /// 用户坐标系。
    UserSpaceOnUse,
    /// 引用元素包围盒的 0..1 比例。
    ObjectBoundingBox,
}

impl Default for Units {
    /// SVG 默认是 `objectBoundingBox`。
    fn default() -> Self {
        Self::ObjectBoundingBox
    }
}

/// 解析 `userSpaceOnUse` / `objectBoundingBox`。
pub fn parse_units(text: &str) -> Result<Units> {
    match text.trim() {
        "userSpaceOnUse" => Ok(Units::UserSpaceOnUse),
        "objectBoundingBox" => Ok(Units::ObjectBoundingBox),
        other => Err(SvgError::invalid("units", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_units_convert_to_px() {
        let ctx = LengthContext::default();
        assert!((Length::parse("2cm").unwrap().user_units(&ctx).unwrap() - 75.59055).abs() < 1e-4);
        assert!((Length::parse("12pt").unwrap().user_units(&ctx).unwrap() - 16.0).abs() < 1e-9);
        assert!((Length::parse("1pc").unwrap().user_units(&ctx).unwrap() - 16.0).abs() < 1e-9);
        assert!((Length::parse("1in").unwrap().user_units(&ctx).unwrap() - 96.0).abs() < 1e-9);
    }

    #[test]
    fn relative_units_follow_context() {
        let ctx = LengthContext::default().with_font_size(20.0);
        assert!((Length::parse("1.5em").unwrap().user_units(&ctx).unwrap() - 30.0).abs() < 1e-9);
        assert!((Length::parse("2ex").unwrap().user_units(&ctx).unwrap() - 20.0).abs() < 1e-9);
    }

    #[test]
    fn percentage_needs_a_base() {
        let parsed = Length::parse("50%").unwrap();
        assert!(parsed.user_units(&LengthContext::default()).is_err());
        let with_base = LengthContext::default().with_base(200.0);
        assert!((parsed.user_units(&with_base).unwrap() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_unknown_unit() {
        assert!(matches!(
            Length::parse("10furlong"),
            Err(SvgError::InvalidAttribute { name: "length", .. })
        ));
    }
}
