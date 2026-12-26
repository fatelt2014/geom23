//! `viewBox`、视口与 `preserveAspectRatio`（`svg.md` §4 `units`、§6.1）。
//!
//! 输出的是一个 `AffineTransform`：把用户坐标系里的点映射到视口坐标系。
//! `slice` 会溢出视口，**裁剪本身归 scene2d**，本层只给矩阵与溢出事实（[`fits`]）。

use geom23_contracts::base::Rect2D;
use geom23_contracts::space::AffineTransform;

use crate::error::{Result, SvgError};
use crate::length::{Length, LengthContext};
use crate::syntax::{mul, parse_number_list, scale, translate};

/// `preserveAspectRatio` 的九宫格对齐。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// `none`：不保持比例，拉伸铺满。
    None,
    /// 左上。
    XMinYMin,
    /// 上中。
    XMidYMin,
    /// 右上。
    XMaxYMin,
    /// 左中。
    XMinYMid,
    /// 居中。
    XMidYMid,
    /// 右中。
    XMaxYMid,
    /// 左下。
    XMinYMax,
    /// 下中。
    XMidYMax,
    /// 右下。
    XMaxYMax,
}

impl Align {
    /// X 方向的对齐比例（0 = 左，0.5 = 中，1 = 右）。
    pub fn fraction_x(self) -> f64 {
        match self {
            Self::XMinYMin | Self::XMinYMid | Self::XMinYMax => 0.0,
            Self::XMidYMin | Self::XMidYMid | Self::XMidYMax => 0.5,
            Self::XMaxYMin | Self::XMaxYMid | Self::XMaxYMax => 1.0,
            Self::None => 0.0,
        }
    }

    /// Y 方向的对齐比例（0 = 上，0.5 = 中，1 = 下）。
    pub fn fraction_y(self) -> f64 {
        match self {
            Self::XMinYMin | Self::XMidYMin | Self::XMaxYMin => 0.0,
            Self::XMinYMid | Self::XMidYMid | Self::XMaxYMid => 0.5,
            Self::XMinYMax | Self::XMidYMax | Self::XMaxYMax => 1.0,
            Self::None => 0.0,
        }
    }
}

/// `preserveAspectRatio` 取值。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreserveAspectRatio {
    /// 对齐方式。
    pub align: Align,
    /// 是否 `slice`（默认 `meet`：整幅塞进视口）。
    pub slice: bool,
}

impl Default for PreserveAspectRatio {
    /// SVG 默认 `xMidYMid meet`。
    fn default() -> Self {
        Self {
            align: Align::XMidYMid,
            slice: false,
        }
    }
}

/// 解析 `viewBox`：四个数且宽高为正。
pub fn parse_view_box(text: &str) -> Result<Rect2D> {
    let values = parse_number_list(text)?;
    let [x, y, width, height] = values[..] else {
        return Err(SvgError::invalid("viewBox", text.trim()));
    };
    if width.is_nan() || height.is_nan() || width <= 0.0 || height <= 0.0 {
        return Err(SvgError::invalid("viewBox", text.trim()));
    }
    Ok(Rect2D {
        x,
        y,
        width,
        height,
    })
}

/// 解析 `preserveAspectRatio`（`defer` 前缀按标准忽略）。
pub fn parse_preserve_aspect_ratio(text: &str) -> Result<PreserveAspectRatio> {
    let mut parts = text.split_whitespace();
    let mut first = parts.next().unwrap_or("");
    if first == "defer" {
        first = parts.next().unwrap_or("");
    }
    let align = match first {
        "none" => Align::None,
        "xMinYMin" => Align::XMinYMin,
        "xMidYMin" => Align::XMidYMin,
        "xMaxYMin" => Align::XMaxYMin,
        "xMinYMid" => Align::XMinYMid,
        "xMidYMid" => Align::XMidYMid,
        "xMaxYMid" => Align::XMaxYMid,
        "xMinYMax" => Align::XMinYMax,
        "xMidYMax" => Align::XMidYMax,
        "xMaxYMax" => Align::XMaxYMax,
        other => return Err(SvgError::invalid("preserveAspectRatio", other)),
    };
    let slice = match parts.next() {
        None => false,
        Some("meet") => false,
        Some("slice") => true,
        Some(other) => return Err(SvgError::invalid("preserveAspectRatio", other)),
    };
    Ok(PreserveAspectRatio { align, slice })
}

/// 求「用户坐标系 → 视口坐标系」的矩阵。
pub fn viewport_transform(
    view_box: Rect2D,
    viewport: Rect2D,
    preserve: PreserveAspectRatio,
) -> AffineTransform {
    let sx = viewport.width / view_box.width;
    let sy = viewport.height / view_box.height;
    let (sx, sy) = if preserve.align == Align::None {
        (sx, sy)
    } else {
        let uniform = if preserve.slice {
            sx.max(sy)
        } else {
            sx.min(sy)
        };
        (uniform, uniform)
    };
    let scaled_width = view_box.width * sx;
    let scaled_height = view_box.height * sy;
    let tx = viewport.x + (viewport.width - scaled_width) * preserve.align.fraction_x()
        - view_box.x * sx;
    let ty = viewport.y + (viewport.height - scaled_height) * preserve.align.fraction_y()
        - view_box.y * sy;
    // p' = (p - view_box.min) * scale + align_offset
    let scaled = mul(translate(-view_box.x, -view_box.y), scale(sx, sy));
    mul(scaled, translate(tx, ty))
}

/// `slice` 时内容是否溢出视口（溢出要由 scene2d 裁剪）。
pub fn fits(view_box: Rect2D, viewport: Rect2D, preserve: PreserveAspectRatio) -> bool {
    let sx = viewport.width / view_box.width;
    let sy = viewport.height / view_box.height;
    let uniform = if preserve.slice {
        sx.max(sy)
    } else {
        sx.min(sy)
    };
    let width = view_box.width * uniform;
    let height = view_box.height * uniform;
    width <= viewport.width + 1e-9 && height <= viewport.height + 1e-9
}

/// 把 `width` / `height` 属性解析成视口矩形；缺一个就按 `viewBox` 比例补，两个都缺用父视口。
pub fn resolve_viewport(
    width: Option<Length>,
    height: Option<Length>,
    parent: Rect2D,
    view_box: Option<Rect2D>,
    ctx: &LengthContext,
) -> Result<Rect2D> {
    let width_value = match width {
        Some(length) => Some(length.user_units(ctx)?),
        None => None,
    };
    let height_value = match height {
        Some(length) => Some(length.user_units(ctx)?),
        None => None,
    };
    let (width_value, height_value) = match (width_value, height_value, view_box) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some(box_)) => (w, w * box_.height / box_.width),
        (None, Some(h), Some(box_)) => (h * box_.width / box_.height, h),
        (Some(w), None, None) => (w, w),
        (None, Some(h), None) => (h, h),
        (None, None, Some(box_)) => (box_.width, box_.height),
        (None, None, None) => (parent.width, parent.height),
    };
    if width_value.is_nan() || height_value.is_nan() || width_value <= 0.0 || height_value <= 0.0 {
        return Err(SvgError::Unsupported("viewport 的宽高必须为正"));
    }
    Ok(Rect2D {
        x: parent.x,
        y: parent.y,
        width: width_value,
        height: height_value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn mid_meet_centers_content() {
        // 100×100 的 viewBox 放进 200×100 的视口：等比 1，水平居中
        let matrix = viewport_transform(
            rect(0.0, 0.0, 100.0, 100.0),
            rect(0.0, 0.0, 200.0, 100.0),
            PreserveAspectRatio::default(),
        );
        let origin =
            crate::syntax::apply(&matrix, geom23_contracts::base::Point2D { x: 0.0, y: 0.0 });
        assert!((origin.x - 50.0).abs() < 1e-9);
        assert!((origin.y - 0.0).abs() < 1e-9);
    }

    #[test]
    fn slice_fills_and_overflows() {
        let preserve = parse_preserve_aspect_ratio("xMidYMid slice").unwrap();
        let matrix = viewport_transform(
            rect(0.0, 0.0, 100.0, 50.0),
            rect(0.0, 0.0, 100.0, 100.0),
            preserve,
        );
        let bottom =
            crate::syntax::apply(&matrix, geom23_contracts::base::Point2D { x: 0.0, y: 50.0 });
        assert!((bottom.y - 100.0).abs() < 1e-9);
        assert!(!fits(
            rect(0.0, 0.0, 100.0, 50.0),
            rect(0.0, 0.0, 100.0, 100.0),
            preserve
        ));
    }

    #[test]
    fn none_stretches_independently() {
        let preserve = parse_preserve_aspect_ratio("none").unwrap();
        let matrix = viewport_transform(
            rect(0.0, 0.0, 10.0, 10.0),
            rect(0.0, 0.0, 100.0, 50.0),
            preserve,
        );
        let corner = crate::syntax::apply(
            &matrix,
            geom23_contracts::base::Point2D { x: 10.0, y: 10.0 },
        );
        assert!((corner.x - 100.0).abs() < 1e-9 && (corner.y - 50.0).abs() < 1e-9);
    }

    #[test]
    fn view_box_rejects_non_positive_size() {
        assert!(parse_view_box("0 0 0 10").is_err());
        assert!(parse_view_box("0 0 10").is_err());
    }

    #[test]
    fn missing_height_follows_view_box_ratio() {
        let viewport = resolve_viewport(
            Some(Length::parse("200").unwrap()),
            None,
            rect(0.0, 0.0, 10.0, 10.0),
            Some(rect(0.0, 0.0, 100.0, 50.0)),
            &LengthContext::default(),
        )
        .unwrap();
        assert!((viewport.width - 200.0).abs() < 1e-9);
        assert!((viewport.height - 100.0).abs() < 1e-9);
    }
}
