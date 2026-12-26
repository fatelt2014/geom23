//! SVG 矢量序列化：把 [`Element`] 图元序列写成 SVG 文本（[`to_svg`]）。
//!
//! 全仓唯一 `<svg>` 写出器：`geom23_plot` 等上层只把图元转成 [`Element`] 后调用这里，
//! 本层不依赖任何更高层 crate（`l4_geom23_plot` 的适配在它自己的 `svg` 模块）。
//!
//! 口径：
//! - 画布 `width × height` 像素，`viewBox="0 0 width height"`，Y 向下；
//! - 颜色从契约 `Color4`（线性 RGBA、非预乘）写回 sRGB `#RRGGBB`，alpha < 1 写 `fill-opacity` / `stroke-opacity`；
//! - 文字用 `<text>`：`text-anchor` 对应 [`TextAnchor`]（start / middle / end），
//!   `dominant-baseline` 对应 [`TextBaseline`]（hanging / central / alphabetic），字体 `sans-serif`；
//! - 数值最多保留 3 位小数并去尾零；XML 特殊字符 `& < > " '` 转义；
//! - 不写文件：返回 `String`，落盘由调用方走 `fs::FileSystem`。

use std::fmt::Write as _;

use geom23_contracts::base::{Color4, Point2D};
use geom23_math::transfer::linear_to_srgb;

/// 线样式（颜色 + 线宽，单位像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// 颜色（线性 RGBA、非预乘）。
    pub color: Color4,
    /// 线宽（像素）。
    pub width: f64,
}

/// 文本水平锚点：`x` 是文本的左端 / 中点 / 右端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAnchor {
    /// 左对齐（`x` 为左端）。
    Start,
    /// 居中（`x` 为中点）。
    Middle,
    /// 右对齐（`x` 为右端）。
    End,
}

/// 文本垂直锚点：`y` 是文本的顶 / 中 / 底。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextBaseline {
    /// 顶对齐（`y` 为顶部）。
    Top,
    /// 居中（`y` 为中线）。
    Middle,
    /// 底对齐（`y` 为底部）。
    Bottom,
}

/// 一个可序列化为 SVG 的图元（画布像素坐标，Y 向下）。
#[derive(Clone, Debug, PartialEq)]
pub enum Element {
    /// 轴对齐矩形（背景、柱、图例色块）。
    Rect {
        /// 左上角 X。
        x: f64,
        /// 左上角 Y。
        y: f64,
        /// 宽（非负）。
        width: f64,
        /// 高（非负）。
        height: f64,
        /// 填充色。
        fill: Color4,
    },
    /// 直线段（坐标轴、刻度线、网格线）。
    Line {
        /// 起点。
        from: Point2D,
        /// 终点。
        to: Point2D,
        /// 线样式。
        stroke: Stroke,
    },
    /// 折线（折线系列、面积系列上边界）。
    Polyline {
        /// 顶点（按绘制顺序）。
        points: Vec<Point2D>,
        /// 线样式。
        stroke: Stroke,
    },
    /// 填充多边形（面积系列，顶点按顺序围成闭合区域）。
    Polygon {
        /// 顶点（按绘制顺序）。
        points: Vec<Point2D>,
        /// 填充色。
        fill: Color4,
    },
    /// 圆点（散点系列）。
    Circle {
        /// 圆心。
        center: Point2D,
        /// 半径（像素）。
        radius: f64,
        /// 填充色。
        fill: Color4,
    },
    /// 文字（标题、刻度标签、轴标题、图例文字）。
    Text {
        /// 锚点 X。
        x: f64,
        /// 锚点 Y。
        y: f64,
        /// 文本内容。
        text: String,
        /// 字号（像素）。
        size: f64,
        /// 文字颜色。
        color: Color4,
        /// 水平锚点。
        anchor: TextAnchor,
        /// 垂直锚点。
        baseline: TextBaseline,
    },
}

/// 把线性 RGBA 颜色写回 sRGB 十六进制（`#RRGGBB`；alpha 不写进色值）。
#[must_use]
pub fn color_to_hex(color: Color4) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        srgb_byte(color.r),
        srgb_byte(color.g),
        srgb_byte(color.b)
    )
}

fn srgb_byte(channel: f32) -> u8 {
    let encoded = linear_to_srgb(channel.clamp(0.0, 1.0));
    (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// 把图元序列写成 SVG 文本（`width × height` 像素视口）。
#[must_use]
pub fn to_svg(width: f64, height: f64, elements: &[Element]) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
        number(width),
        number(height),
        number(width),
        number(height)
    );
    for element in elements {
        write_element(&mut out, element);
    }
    out.push_str("</svg>\n");
    out
}

fn write_element(out: &mut String, element: &Element) {
    match element {
        Element::Rect {
            x,
            y,
            width,
            height,
            fill,
        } => {
            let _ = writeln!(
                out,
                "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"{}/>",
                number(*x),
                number(*y),
                number(*width),
                number(*height),
                color_to_hex(*fill),
                opacity_attr("fill-opacity", fill.a)
            );
        }
        Element::Line { from, to, stroke } => {
            let _ = writeln!(
                out,
                "  <line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"{}/>",
                number(from.x),
                number(from.y),
                number(to.x),
                number(to.y),
                color_to_hex(stroke.color),
                number(stroke.width),
                opacity_attr("stroke-opacity", stroke.color.a)
            );
        }
        Element::Polyline { points, stroke } => {
            let _ = writeln!(
                out,
                "  <polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{}/>",
                points_attr(points),
                color_to_hex(stroke.color),
                number(stroke.width),
                opacity_attr("stroke-opacity", stroke.color.a)
            );
        }
        Element::Polygon { points, fill } => {
            let _ = writeln!(
                out,
                "  <polygon points=\"{}\" fill=\"{}\"{}/>",
                points_attr(points),
                color_to_hex(*fill),
                opacity_attr("fill-opacity", fill.a)
            );
        }
        Element::Circle {
            center,
            radius,
            fill,
        } => {
            let _ = writeln!(
                out,
                "  <circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"{}/>",
                number(center.x),
                number(center.y),
                number(*radius),
                color_to_hex(*fill),
                opacity_attr("fill-opacity", fill.a)
            );
        }
        Element::Text {
            x,
            y,
            text,
            size,
            color,
            anchor,
            baseline,
        } => {
            let _ = writeln!(
                out,
                "  <text x=\"{}\" y=\"{}\" font-family=\"sans-serif\" font-size=\"{}\" fill=\"{}\"{} text-anchor=\"{}\" dominant-baseline=\"{}\">{}</text>",
                number(*x),
                number(*y),
                number(*size),
                color_to_hex(*color),
                opacity_attr("fill-opacity", color.a),
                anchor_name(*anchor),
                baseline_name(*baseline),
                escape_xml(text)
            );
        }
    }
}

fn opacity_attr(name: &str, alpha: f32) -> String {
    if !alpha.is_finite() || alpha >= 0.999 {
        return String::new();
    }
    format!(" {name}=\"{}\"", number(f64::from(alpha.clamp(0.0, 1.0))))
}

fn points_attr(points: &[Point2D]) -> String {
    points
        .iter()
        .map(|point| format!("{},{}", number(point.x), number(point.y)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn anchor_name(anchor: TextAnchor) -> &'static str {
    match anchor {
        TextAnchor::Start => "start",
        TextAnchor::Middle => "middle",
        TextAnchor::End => "end",
    }
}

fn baseline_name(baseline: TextBaseline) -> &'static str {
    match baseline {
        TextBaseline::Top => "hanging",
        TextBaseline::Middle => "central",
        TextBaseline::Bottom => "alphabetic",
    }
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// 数值文本：最多 3 位小数、去尾零、`-0` 写 `0`；非有限值写 `0`。
fn number(value: f64) -> String {
    if !value.is_finite() {
        return String::from("0");
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    let mut text = format!("{rounded:.3}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" || text.is_empty() {
        return String::from("0");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_math::transfer::srgb_to_linear;

    fn srgb_hex(hex: u32) -> Color4 {
        let channel = |shift: u32| srgb_to_linear((((hex >> shift) & 0xFF) as u8) as f32 / 255.0);
        Color4 {
            r: channel(16),
            g: channel(8),
            b: channel(0),
            a: 1.0,
        }
    }

    #[test]
    fn colour_round_trips_between_srgb_hex_and_linear() {
        for hex in [
            0x0072BD_u32,
            0xD95319,
            0xEDB120,
            0xFFFFFF,
            0x000000,
            0x333333,
        ] {
            let text = color_to_hex(srgb_hex(hex));
            assert_eq!(
                text,
                format!("#{:06X}", hex),
                "hex {hex:06X} round trip: {text}"
            );
        }
    }

    #[test]
    fn serializes_each_shape_kind() {
        let red = Color4::new(1.0, 0.0, 0.0, 1.0);
        let transparent = Color4::new(0.0, 0.0, 1.0, 0.5);
        let shapes = vec![
            Element::Rect {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0,
                fill: red,
            },
            Element::Line {
                from: Point2D { x: 0.0, y: 0.0 },
                to: Point2D { x: 10.5, y: 20.25 },
                stroke: Stroke {
                    color: red,
                    width: 1.5,
                },
            },
            Element::Polyline {
                points: vec![Point2D { x: 0.0, y: 0.0 }, Point2D { x: 1.0, y: 2.0 }],
                stroke: Stroke {
                    color: red,
                    width: 2.0,
                },
            },
            Element::Polygon {
                points: vec![
                    Point2D { x: 0.0, y: 0.0 },
                    Point2D { x: 4.0, y: 0.0 },
                    Point2D { x: 0.0, y: 3.0 },
                ],
                fill: transparent,
            },
            Element::Circle {
                center: Point2D { x: 5.0, y: 6.0 },
                radius: 3.5,
                fill: transparent,
            },
        ];
        let svg = to_svg(100.0, 50.0, &shapes);
        assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
        assert!(svg.contains("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"50\" viewBox=\"0 0 100 50\">"));
        assert!(svg.contains("  <rect x=\"1\" y=\"2\" width=\"3\" height=\"4\" fill=\"#FF0000\"/>"));
        assert!(svg.contains("  <line x1=\"0\" y1=\"0\" x2=\"10.5\" y2=\"20.25\" stroke=\"#FF0000\" stroke-width=\"1.5\"/>"));
        assert!(svg.contains("  <polyline points=\"0,0 1,2\" fill=\"none\" stroke=\"#FF0000\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"));
        assert!(svg
            .contains("  <polygon points=\"0,0 4,0 0,3\" fill=\"#0000FF\" fill-opacity=\"0.5\"/>"));
        assert!(svg.contains(
            "  <circle cx=\"5\" cy=\"6\" r=\"3.5\" fill=\"#0000FF\" fill-opacity=\"0.5\"/>"
        ));
        assert!(svg.ends_with("</svg>\n"));
    }

    #[test]
    fn serializes_text_with_anchor_baseline_and_escaping() {
        let shapes = vec![Element::Text {
            x: 12.0,
            y: 34.5,
            text: "a<b & c>'\"".to_string(),
            size: 12.0,
            color: srgb_hex(0x333333),
            anchor: TextAnchor::End,
            baseline: TextBaseline::Bottom,
        }];
        let svg = to_svg(200.0, 100.0, &shapes);
        assert!(svg.contains("x=\"12\" y=\"34.5\" font-family=\"sans-serif\" font-size=\"12\" fill=\"#333333\" text-anchor=\"end\" dominant-baseline=\"alphabetic\">a&lt;b &amp; c&gt;&apos;&quot;</text>"));

        let shapes = vec![Element::Text {
            x: 0.0,
            y: 0.0,
            text: "x".to_string(),
            size: 10.0,
            color: Color4::WHITE,
            anchor: TextAnchor::Middle,
            baseline: TextBaseline::Top,
        }];
        let svg = to_svg(10.0, 10.0, &shapes);
        assert!(svg.contains("text-anchor=\"middle\" dominant-baseline=\"hanging\""));
    }

    #[test]
    fn numbers_trim_to_three_decimals() {
        assert_eq!(number(1.23456), "1.235");
        assert_eq!(number(12.0), "12");
        assert_eq!(number(-0.0001), "0");
        assert_eq!(number(f64::NAN), "0");
        assert_eq!(number(0.5), "0.5");
    }
}
