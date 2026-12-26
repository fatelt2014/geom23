//! SVG 矢量导出适配：把图表 [`Shape`] 转成 `geom23_svg::write::Element`，
//! 真正的 `<svg>` 序列化统一由 `geom23_svg` 完成（全仓唯一写出器）。
//!
//! 本模块只做图表图元 → SVG 图元的字段搬运，不再持有 XML / 数值格式 / 颜色编码逻辑。

use geom23_svg::write::Element;

use crate::scene::Shape;

pub use geom23_svg::write::color_to_hex;

/// 把图表图元写成 SVG 文本（经 `geom23_svg::write::to_svg`）。
#[must_use]
pub fn to_svg(width: f64, height: f64, shapes: &[Shape]) -> String {
    let elements: Vec<Element> = shapes.iter().map(to_element).collect();
    geom23_svg::write::to_svg(width, height, &elements)
}

fn to_element(shape: &Shape) -> Element {
    match shape {
        Shape::Rect {
            x,
            y,
            width,
            height,
            fill,
        } => Element::Rect {
            x: *x,
            y: *y,
            width: *width,
            height: *height,
            fill: *fill,
        },
        Shape::Line { from, to, stroke } => Element::Line {
            from: *from,
            to: *to,
            stroke: *stroke,
        },
        Shape::Polyline { points, stroke } => Element::Polyline {
            points: points.clone(),
            stroke: *stroke,
        },
        Shape::Polygon { points, fill } => Element::Polygon {
            points: points.clone(),
            fill: *fill,
        },
        Shape::Circle {
            center,
            radius,
            fill,
        } => Element::Circle {
            center: *center,
            radius: *radius,
            fill: *fill,
        },
        Shape::Text {
            x,
            y,
            text,
            size,
            color,
            anchor,
            baseline,
        } => Element::Text {
            x: *x,
            y: *y,
            text: text.clone(),
            size: *size,
            color: *color,
            anchor: *anchor,
            baseline: *baseline,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{LineStyle, TextAnchor, TextBaseline};
    use crate::theme::srgb_hex;
    use geom23_contracts::base::{Color4, Point2D};

    #[test]
    fn chart_shapes_round_trip_through_geom23_svg_writer() {
        for hex in [
            0x0072BD_u32,
            0xD95319,
            0xEDB120,
            0xFFFFFF,
            0x000000,
            0x333333,
        ] {
            let text = color_to_hex(srgb_hex(hex));
            assert_eq!(text, format!("#{:06X}", hex), "hex {hex:06X}");
        }

        let red = srgb_hex(0xFF0000);
        let shapes = vec![
            Shape::Rect {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0,
                fill: red,
            },
            Shape::Line {
                from: Point2D { x: 0.0, y: 0.0 },
                to: Point2D { x: 10.5, y: 20.25 },
                stroke: LineStyle {
                    color: red,
                    width: 1.5,
                },
            },
            Shape::Polyline {
                points: vec![Point2D { x: 0.0, y: 0.0 }, Point2D { x: 1.0, y: 2.0 }],
                stroke: LineStyle {
                    color: red,
                    width: 2.0,
                },
            },
            Shape::Polygon {
                points: vec![
                    Point2D { x: 0.0, y: 0.0 },
                    Point2D { x: 4.0, y: 0.0 },
                    Point2D { x: 0.0, y: 3.0 },
                ],
                fill: Color4::new(0.0, 0.0, 1.0, 0.5),
            },
            Shape::Circle {
                center: Point2D { x: 5.0, y: 6.0 },
                radius: 3.5,
                fill: Color4::WHITE,
            },
            Shape::Text {
                x: 12.0,
                y: 34.5,
                text: "a<b & c>'\"".to_string(),
                size: 12.0,
                color: srgb_hex(0x333333),
                anchor: TextAnchor::End,
                baseline: TextBaseline::Bottom,
            },
        ];
        let svg = to_svg(100.0, 50.0, &shapes);
        assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"));
        assert!(svg.contains("width=\"100\" height=\"50\" viewBox=\"0 0 100 50\""));
        assert!(svg.contains("<rect x=\"1\" y=\"2\" width=\"3\" height=\"4\" fill=\"#FF0000\"/>"));
        assert!(svg.contains("<line x1=\"0\" y1=\"0\" x2=\"10.5\" y2=\"20.25\""));
        assert!(svg.contains("<polyline points=\"0,0 1,2\""));
        assert!(
            svg.contains("<polygon points=\"0,0 4,0 0,3\" fill=\"#0000FF\" fill-opacity=\"0.5\"/>")
        );
        assert!(svg.contains("<circle cx=\"5\" cy=\"6\" r=\"3.5\" fill=\"#FFFFFF\"/>"));
        assert!(svg.contains("text-anchor=\"end\" dominant-baseline=\"alphabetic\">a&lt;b &amp; c&gt;&apos;&quot;</text>"));
        assert!(svg.ends_with("</svg>\n"));
    }
}
