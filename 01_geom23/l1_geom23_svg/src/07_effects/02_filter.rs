//! 滤镜原语（`svg.md` §4 `effects`、§7）。
//!
//! 结构与参数在本层解析；**实际像素计算归 `geom23_image`**，所以 [`Filter::evaluate_pixels`]
//! 一律 `Unsupported`，不在这里偷偷实现一份再和 image 打架。
//!
//! 认得的原语：`feGaussianBlur` / `feColorMatrix` / `feBlend` / `feOffset` / `feFlood` /
//! `feComposite` / `feMerge`；其余记成 [`Primitive::Unknown`]（标准要求忽略不认识的图元）。

use geom23_contracts::base::Color4;
use geom23_contracts::space::AffineTransform;

use crate::error::{Result, SvgError};
use crate::length::{parse_units, Length, Unit, Units};
use crate::paint::parse_color;
use crate::property::parse_opacity;
use crate::syntax::{attr, parse_number, parse_number_list, parse_transform};
use crate::xml::XmlNode;

/// 滤镜区域（`x` / `y` / `width` / `height`，默认各溢出 10%）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    /// 左上角 X。
    pub x: Length,
    /// 左上角 Y。
    pub y: Length,
    /// 宽。
    pub width: Length,
    /// 高。
    pub height: Length,
}

impl Default for Region {
    /// SVG 默认 `-10% -10% 120% 120%`。
    fn default() -> Self {
        Self {
            x: Length::new(-10.0, Unit::Percent),
            y: Length::new(-10.0, Unit::Percent),
            width: Length::new(120.0, Unit::Percent),
            height: Length::new(120.0, Unit::Percent),
        }
    }
}

impl Region {
    /// 从携带 `x` / `y` / `width` / `height` 的元素上读区域（`filter` / `mask` 共用）。
    pub fn parse(node: &XmlNode) -> Result<Self> {
        let fallback = Self::default();
        Ok(Self {
            x: length_or(node, "x", fallback.x)?,
            y: length_or(node, "y", fallback.y)?,
            width: length_or(node, "width", fallback.width)?,
            height: length_or(node, "height", fallback.height)?,
        })
    }
}

/// `feColorMatrix` 的四种形态。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorMatrixKind {
    /// 4×5 矩阵。
    Matrix([f64; 20]),
    /// 饱和度。
    Saturate(f64),
    /// 色相旋转（角度制）。
    HueRotate(f64),
    /// 亮度转 alpha。
    LuminanceToAlpha,
}

/// 一个滤镜原语。
#[derive(Clone, Debug, PartialEq)]
pub enum Primitive {
    /// 高斯模糊，`(σx, σy)`。
    GaussianBlur {
        /// 两个方向的标准差。
        sigma: (f64, f64),
    },
    /// 颜色矩阵。
    ColorMatrix {
        /// 矩阵形态。
        kind: ColorMatrixKind,
    },
    /// 混合，`mode` 取值按 PDF 32000-1 命名（与 `geom23_image::blend_mode` 同一套）。
    Blend {
        /// 混合模式名。
        mode: String,
    },
    /// 平移。
    Offset {
        /// X 位移。
        dx: f64,
        /// Y 位移。
        dy: f64,
    },
    /// 铺一层纯色。
    Flood {
        /// 颜色（线性）。
        color: Color4,
        /// 不透明度。
        opacity: f32,
    },
    /// 合成算子（`over` / `in` / `out` / `atop` / `xor` / `arithmetic`）。
    Composite {
        /// 算子名。
        operator: String,
    },
    /// 合并多路输入。
    Merge {
        /// 输入名序列（`SourceGraphic` / 上游 `result`）。
        inputs: Vec<String>,
    },
    /// 本层不认识的图元（按标准忽略）。
    Unknown {
        /// 原始标签名。
        tag: String,
    },
}

/// 一个 `<filter>`。
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// 元素 `id`。
    pub id: String,
    /// `filterUnits`。
    pub units: Units,
    /// `primitiveUnits`。
    pub primitive_units: Units,
    /// 滤镜区域。
    pub region: Region,
    /// `filterRes` 之类的变换入口。
    pub transform: AffineTransform,
    /// 原语序列。
    pub primitives: Vec<Primitive>,
}

impl Filter {
    /// 解析 `<filter>`。
    pub fn parse(node: &XmlNode, id: impl Into<String>) -> Result<Self> {
        let units = match attr(node, "filterUnits") {
            Some(text) => parse_units(text)?,
            None => Units::ObjectBoundingBox,
        };
        let primitive_units = match attr(node, "primitiveUnits") {
            Some(text) => parse_units(text)?,
            None => Units::UserSpaceOnUse,
        };
        let mut primitives = Vec::new();
        for child in &node.children {
            primitives.push(parse_primitive(child)?);
        }
        Ok(Self {
            id: id.into(),
            units,
            primitive_units,
            region: Region::parse(node)?,
            transform: match attr(node, "filterTransform") {
                Some(text) => parse_transform(text)?,
                None => AffineTransform::IDENTITY,
            },
            primitives,
        })
    }

    /// 像素求值：归 `geom23_image`，本层不做。
    pub fn evaluate_pixels(&self) -> Result<()> {
        Err(SvgError::Unsupported(
            "filter pixel evaluation belongs to geom23_image (svg.md §7)",
        ))
    }
}

fn parse_primitive(node: &XmlNode) -> Result<Primitive> {
    Ok(match node.name.as_str() {
        "feGaussianBlur" => {
            let values = match attr(node, "stdDeviation") {
                Some(text) => parse_number_list(text)?,
                None => vec![0.0],
            };
            let sigma_x = values.first().copied().unwrap_or(0.0);
            let sigma_y = values.get(1).copied().unwrap_or(sigma_x);
            Primitive::GaussianBlur {
                sigma: (sigma_x, sigma_y),
            }
        }
        "feColorMatrix" => Primitive::ColorMatrix {
            kind: parse_color_matrix(node)?,
        },
        "feBlend" => Primitive::Blend {
            mode: attr(node, "mode").unwrap_or("normal").to_string(),
        },
        "feOffset" => Primitive::Offset {
            dx: attr(node, "dx")
                .map(parse_number)
                .transpose()?
                .unwrap_or(0.0),
            dy: attr(node, "dy")
                .map(parse_number)
                .transpose()?
                .unwrap_or(0.0),
        },
        "feFlood" => Primitive::Flood {
            color: match attr(node, "flood-color") {
                Some(text) => parse_color(text)?,
                None => Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            },
            opacity: match attr(node, "flood-opacity") {
                Some(text) => parse_opacity(text)?,
                None => 1.0,
            },
        },
        "feComposite" => Primitive::Composite {
            operator: attr(node, "operator").unwrap_or("over").to_string(),
        },
        "feMerge" => Primitive::Merge {
            inputs: node
                .children
                .iter()
                .filter(|child| child.name == "feMergeNode")
                .map(|child| attr(child, "in").unwrap_or("SourceGraphic").to_string())
                .collect(),
        },
        other => Primitive::Unknown {
            tag: other.to_string(),
        },
    })
}

fn parse_color_matrix(node: &XmlNode) -> Result<ColorMatrixKind> {
    match attr(node, "type").unwrap_or("matrix") {
        "matrix" => {
            let values = match attr(node, "values") {
                Some(text) => parse_number_list(text)?,
                None => vec![0.0; 20],
            };
            if values.len() != 20 {
                return Err(SvgError::invalid(
                    "values",
                    format!("{} 个数", values.len()),
                ));
            }
            let mut matrix = [0.0f64; 20];
            matrix.copy_from_slice(&values);
            Ok(ColorMatrixKind::Matrix(matrix))
        }
        "saturate" => Ok(ColorMatrixKind::Saturate(
            attr(node, "values")
                .map(parse_number)
                .transpose()?
                .unwrap_or(1.0),
        )),
        "hueRotate" => Ok(ColorMatrixKind::HueRotate(
            attr(node, "values")
                .map(parse_number)
                .transpose()?
                .unwrap_or(0.0),
        )),
        "luminanceToAlpha" => Ok(ColorMatrixKind::LuminanceToAlpha),
        other => Err(SvgError::invalid("type", other)),
    }
}

fn length_or(node: &XmlNode, name: &str, fallback: Length) -> Result<Length> {
    match attr(node, name) {
        Some(text) => Length::parse(text),
        None => Ok(fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    fn parse_root(source: &str) -> XmlNode {
        xml::parse(source).unwrap().children.remove(0)
    }

    #[test]
    fn parses_common_primitives() {
        let node = parse_root(
            r##"<filter id="f">
                 <feGaussianBlur stdDeviation="2 3"/>
                 <feColorMatrix type="saturate" values="0.5"/>
                 <feBlend mode="multiply"/>
                 <feMerge><feMergeNode in="SourceGraphic"/></feMerge>
               </filter>"##,
        );
        let filter = Filter::parse(&node, "f").unwrap();
        assert_eq!(filter.primitives.len(), 4);
        assert_eq!(
            filter.primitives[0],
            Primitive::GaussianBlur { sigma: (2.0, 3.0) }
        );
        assert_eq!(
            filter.primitives[1],
            Primitive::ColorMatrix {
                kind: ColorMatrixKind::Saturate(0.5)
            }
        );
        match &filter.primitives[3] {
            Primitive::Merge { inputs } => assert_eq!(inputs, &vec!["SourceGraphic".to_string()]),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn region_defaults_to_ten_percent_overflow() {
        let node = parse_root(r#"<filter id="f"/>"#);
        let filter = Filter::parse(&node, "f").unwrap();
        assert!((filter.region.width.value - 120.0).abs() < 1e-9);
        assert_eq!(filter.region.width.unit, Unit::Percent);
    }

    #[test]
    fn pixel_evaluation_is_explicitly_unsupported() {
        let node = parse_root(r#"<filter id="f"/>"#);
        let filter = Filter::parse(&node, "f").unwrap();
        assert!(matches!(
            filter.evaluate_pixels(),
            Err(SvgError::Unsupported(_))
        ));
    }

    #[test]
    fn unknown_primitives_are_kept_for_observability() {
        let node = parse_root(r#"<filter id="f"><feTurbulence baseFrequency="0.05"/></filter>"#);
        let filter = Filter::parse(&node, "f").unwrap();
        assert_eq!(
            filter.primitives[0],
            Primitive::Unknown {
                tag: "feTurbulence".to_string()
            }
        );
    }
}
