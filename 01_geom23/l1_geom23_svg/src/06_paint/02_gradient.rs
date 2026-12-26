//! 渐变（`svg.md` §4 `paint`）。
//!
//! 只做**描述**：几何（两个点或两个圆）+ 色标 + 单位 + 传播方式。把 `url(#id)` 求值成
//! 像素是 `geom23_image` 的事（`svg.md` §9），本层不给任何已渲染结果。
//!
//! `href` 继承（`xlink:href="#base"`）本层只记录 id，不在这里展开；合并与成环检查
//! 在 [`crate::refs`]，因为那里同时管 `use` / 蒙版 / 裁剪。

use geom23_contracts::base::Color4;
use geom23_contracts::space::AffineTransform;

use crate::error::{Result, SvgError};
use crate::length::{parse_units, Length, Unit, Units};
use crate::paint::parse_color;
use crate::syntax::{attr, parse_number, parse_transform};
use crate::xml::XmlNode;

/// 一个色标。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// 位置，0..=1（`offset="50%"` 会转成 0.5）。
    pub offset: f64,
    /// 颜色，线性 `Color4`。
    pub color: Color4,
    /// `stop-opacity`，0..=1。
    pub opacity: f32,
}

/// 渐变在边界之外的填充方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadMethod {
    /// 夹住端点颜色（默认）。
    Pad,
    /// 镜像重复。
    Reflect,
    /// 直接重复。
    Repeat,
}

impl Default for SpreadMethod {
    /// SVG 默认 `pad`。
    fn default() -> Self {
        Self::Pad
    }
}

/// 线性渐变。
#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    /// 元素 `id`。
    pub id: String,
    /// `gradientUnits`。
    pub units: Units,
    /// `gradientTransform`。
    pub transform: AffineTransform,
    /// 起点 X。
    pub x1: Length,
    /// 起点 Y。
    pub y1: Length,
    /// 终点 X。
    pub x2: Length,
    /// 终点 Y。
    pub y2: Length,
    /// `spreadMethod`。
    pub spread: SpreadMethod,
    /// `href` 指向的基底渐变 id（继承色标与几何）。
    pub href: Option<String>,
    /// 色标，按 offset 非降序。
    pub stops: Vec<Stop>,
}

/// 径向渐变。
#[derive(Clone, Debug, PartialEq)]
pub struct RadialGradient {
    /// 元素 `id`。
    pub id: String,
    /// `gradientUnits`。
    pub units: Units,
    /// `gradientTransform`。
    pub transform: AffineTransform,
    /// 外圆圆心 X。
    pub cx: Length,
    /// 外圆圆心 Y。
    pub cy: Length,
    /// 外圆半径。
    pub r: Length,
    /// 焦点 X。
    pub fx: Length,
    /// 焦点 Y。
    pub fy: Length,
    /// 焦点半径。
    pub fr: Length,
    /// `spreadMethod`。
    pub spread: SpreadMethod,
    /// `href` 指向的基底渐变 id。
    pub href: Option<String>,
    /// 色标，按 offset 非降序。
    pub stops: Vec<Stop>,
}

/// 解析 `<linearGradient>`。
pub fn parse_linear(node: &XmlNode, id: impl Into<String>) -> Result<LinearGradient> {
    let units = match attr(node, "gradientUnits") {
        Some(text) => parse_units(text)?,
        None => Units::default(),
    };
    let transform = match attr(node, "gradientTransform") {
        Some(text) => parse_transform(text)?,
        None => AffineTransform::IDENTITY,
    };
    Ok(LinearGradient {
        id: id.into(),
        units,
        transform,
        x1: length_or(node, "x1", 0.0)?,
        y1: length_or(node, "y1", 0.0)?,
        x2: length_or(node, "x2", 100.0)?,
        y2: length_or(node, "y2", 0.0)?,
        spread: parse_spread(node)?,
        href: parse_href(node),
        stops: parse_stops(node)?,
    })
}

/// 解析 `<radialGradient>`。
pub fn parse_radial(node: &XmlNode, id: impl Into<String>) -> Result<RadialGradient> {
    let units = match attr(node, "gradientUnits") {
        Some(text) => parse_units(text)?,
        None => Units::default(),
    };
    let transform = match attr(node, "gradientTransform") {
        Some(text) => parse_transform(text)?,
        None => AffineTransform::IDENTITY,
    };
    let cx = length_or(node, "cx", 50.0)?;
    let cy = length_or(node, "cy", 50.0)?;
    Ok(RadialGradient {
        id: id.into(),
        units,
        transform,
        cx,
        cy,
        r: length_or(node, "r", 50.0)?,
        fx: length_or(node, "fx", cx.value)?,
        fy: length_or(node, "fy", cy.value)?,
        fr: length_or(node, "fr", 0.0)?,
        spread: parse_spread(node)?,
        href: parse_href(node),
        stops: parse_stops(node)?,
    })
}

/// 解析 `<stop>` 子元素；offset 夹到 0..=1 并按标准修正成非降序。
pub fn parse_stops(node: &XmlNode) -> Result<Vec<Stop>> {
    let mut stops = Vec::new();
    for child in &node.children {
        if child.name != "stop" {
            continue;
        }
        let offset = match property(child, "offset") {
            Some(text) => parse_offset(&text)?,
            None => 0.0,
        };
        let color = match property(child, "stop-color") {
            Some(text) => parse_color(&text)?,
            None => Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        };
        let opacity = match property(child, "stop-opacity") {
            Some(text) => parse_opacity(&text)?,
            None => 1.0,
        };
        stops.push(Stop {
            offset,
            color,
            opacity,
        });
    }
    normalize_stops(&mut stops);
    Ok(stops)
}

/// 把色标按 offset 排序并把回落值抬到前一个色标之上（SVG 1.1 的规定）。
///
/// 注意与 `geom23_geom2d::gradient::normalize_stops` 的分工：那一条是**渲染档位**的整理
/// （夹 0..=1、至少两档、校验颜色），本函数是 **SVG 格式规则**（允许 0/1 档、按 1.1 抬回落值）。
/// SVG 的 [`Stop`] 保留独立的 `stop-opacity` 通道，故不合并成渲染档位类型；
/// 需要交给渲染侧时用 [`to_gradient_stops`] 折叠。
pub fn normalize_stops(stops: &mut [Stop]) {
    stops.sort_by(|lhs, rhs| lhs.offset.total_cmp(&rhs.offset));
    let mut previous = 0.0;
    for stop in stops.iter_mut() {
        if stop.offset < previous {
            stop.offset = previous;
        }
        previous = stop.offset;
    }
}

/// 折叠成 SDK 渲染档位：`stop-opacity` 乘进 `Color4` 的 alpha。
///
/// 档位插值与校验只有 `geom23_geom2d::gradient` 一份实现，本层只做格式 → 渲染的转写。
#[must_use]
pub fn to_gradient_stops(stops: &[Stop]) -> Vec<geom23_geom2d::gradient::GradientStop> {
    stops
        .iter()
        .map(|stop| {
            let mut color = stop.color;
            color.a *= stop.opacity;
            geom23_geom2d::gradient::GradientStop::new(stop.offset, color)
        })
        .collect()
}

fn parse_offset(text: &str) -> Result<f64> {
    let trimmed = text.trim();
    let value = match trimmed.strip_suffix('%') {
        Some(percent) => parse_number(percent)? / 100.0,
        None => parse_number(trimmed)?,
    };
    Ok(value.clamp(0.0, 1.0))
}

fn parse_opacity(text: &str) -> Result<f32> {
    let trimmed = text.trim();
    let value = match trimmed.strip_suffix('%') {
        Some(percent) => parse_number(percent)? / 100.0,
        None => parse_number(trimmed)?,
    };
    Ok(value.clamp(0.0, 1.0) as f32)
}

fn parse_spread(node: &XmlNode) -> Result<SpreadMethod> {
    match attr(node, "spreadMethod") {
        None => Ok(SpreadMethod::default()),
        Some("pad") => Ok(SpreadMethod::Pad),
        Some("reflect") => Ok(SpreadMethod::Reflect),
        Some("repeat") => Ok(SpreadMethod::Repeat),
        Some(other) => Err(SvgError::invalid("spreadMethod", other)),
    }
}

fn parse_href(node: &XmlNode) -> Option<String> {
    attr(node, "href")
        .and_then(|text| text.trim().strip_prefix('#'))
        .map(str::to_string)
}

/// 渐变几何默认值是百分比，缺省与显式两种写法共用这条路径。
fn length_or(node: &XmlNode, name: &'static str, default: f64) -> Result<Length> {
    match attr(node, name) {
        Some(text) => Length::parse(text),
        None => Ok(Length::new(default, Unit::Percent)),
    }
}

/// 取 `<stop>` 上的属性：先看同名属性，再看 `style=""` 里的声明。
fn property(node: &XmlNode, name: &str) -> Option<String> {
    if let Some(value) = attr(node, name) {
        return Some(value.to_string());
    }
    let style = attr(node, "style")?;
    crate::cascade::inline_declarations(style)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml;

    fn parse_root(source: &str) -> XmlNode {
        xml::parse(source).unwrap().children.remove(0)
    }

    #[test]
    fn linear_gradient_reads_geometry_and_stops() {
        let node = parse_root(
            r##"<linearGradient id="g" x2="10" gradientTransform="translate(1,2)">
                 <stop offset="0" stop-color="#000"/>
                 <stop offset="100%" stop-color="white" stop-opacity="0.5"/>
               </linearGradient>"##,
        );
        let gradient = parse_linear(&node, "g").unwrap();
        assert_eq!(gradient.units, Units::ObjectBoundingBox);
        assert!((gradient.x2.value - 10.0).abs() < 1e-9);
        assert_eq!(gradient.stops.len(), 2);
        assert!((gradient.stops[1].offset - 1.0).abs() < 1e-9);
        assert!((gradient.stops[1].opacity - 0.5).abs() < 1e-6);
    }

    #[test]
    fn radial_gradient_defaults_focus_to_center() {
        let node = parse_root(r#"<radialGradient id="r" cx="30" cy="40"/>"#);
        let gradient = parse_radial(&node, "r").unwrap();
        assert!((gradient.fx.value - 30.0).abs() < 1e-9);
        assert!((gradient.fy.value - 40.0).abs() < 1e-9);
        assert!(gradient.stops.is_empty());
    }

    #[test]
    fn stop_properties_fall_back_to_inline_style() {
        let node = parse_root(
            r##"<linearGradient id="g">
                 <stop offset="0" style="stop-color:#ff0000;stop-opacity:0.25"/>
               </linearGradient>"##,
        );
        let gradient = parse_linear(&node, "g").unwrap();
        assert!((gradient.stops[0].color.r - 1.0).abs() < 1e-6);
        assert!((gradient.stops[0].opacity - 0.25).abs() < 1e-6);
    }

    #[test]
    fn stops_are_sorted_and_monotonic() {
        let mut stops = vec![
            Stop {
                offset: 0.8,
                color: Color4::default(),
                opacity: 1.0,
            },
            Stop {
                offset: 0.2,
                color: Color4::default(),
                opacity: 1.0,
            },
            Stop {
                offset: 0.5,
                color: Color4::default(),
                opacity: 1.0,
            },
        ];
        normalize_stops(&mut stops);
        let offsets: Vec<f64> = stops.iter().map(|stop| stop.offset).collect();
        assert_eq!(offsets, vec![0.2, 0.5, 0.8]);
    }

    #[test]
    fn stops_fold_into_the_sdk_gradient_stops() {
        let stops = vec![
            Stop {
                offset: 0.0,
                color: Color4 {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                opacity: 0.25,
            },
            Stop {
                offset: 1.0,
                color: Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 1.0,
                    a: 1.0,
                },
                opacity: 0.5,
            },
        ];
        let folded = to_gradient_stops(&stops);
        assert_eq!(folded.len(), 2);
        assert!(
            (folded[0].color.a - 0.25).abs() < 1e-6,
            "stop-opacity 乘进 alpha"
        );
        assert!((folded[1].offset - 1.0).abs() < 1e-9);
        // 插值与校验走 SDK 唯一实现。
        let mid = geom23_geom2d::gradient::sample_stops(&folded, 0.5).unwrap();
        assert!((mid.r - 0.5).abs() < 1e-6);
    }
}
