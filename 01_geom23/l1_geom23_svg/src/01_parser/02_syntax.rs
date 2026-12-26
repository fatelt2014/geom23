//! 属性、数字与 `transform`（`svg.md` §4 `parser`、§6.1）。
//!
//! 这里的 `mul` / `apply` / `translate` / `scale` / `rotate` / `skewX` / `skewY` 已全部转发
//! SDK：乘法与点映射走契约 `space::AffineTransform`（`multiply` / `apply`），
//! 矩阵构造走 [`geom23_scene2d::transform`]（`translation` / `scaling` / `rotation` / `skewing`），
//! 本文件只剩「SVG 角度制 → 弧度 / 斜率」这一层格式换算，不再自留矩阵公式。

use geom23_contracts::base::Point2D;
use geom23_contracts::space::AffineTransform;
use geom23_math::affine2d;

use crate::error::{Result, SvgError};
use crate::xml::{local_name, XmlNode};

/// 在一串属性里取值：先按原名精确匹配，再按本地名回退（`xlink:href` 能被 `href` 取到）。
pub fn attr_from<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
        .or_else(|| {
            attributes
                .iter()
                .find(|(key, _)| local_name(key) == name)
                .map(|(_, value)| value.as_str())
        })
}

/// 取属性：语义同 [`attr_from`]，作用在 XML 节点上。
pub fn attr<'a>(node: &'a XmlNode, name: &str) -> Option<&'a str> {
    attr_from(&node.attributes, name)
}

/// 取必需属性，缺失就报 [`SvgError::MissingAttribute`]。
pub fn require_attr<'a>(node: &'a XmlNode, name: &'static str) -> Result<&'a str> {
    attr(node, name).ok_or(SvgError::MissingAttribute(name))
}

/// 从字符串开头读一个 SVG 数字（允许前导空白、正负号、小数、指数），返回剩余部分。
pub fn scan_number(text: &str) -> Option<(f64, &str)> {
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    while matches!(bytes.get(pos), Some(byte) if byte.is_ascii_whitespace()) {
        pos += 1;
    }
    let start = pos;
    if matches!(bytes.get(pos), Some(b'+') | Some(b'-')) {
        pos += 1;
    }
    let mut has_digit = false;
    while matches!(bytes.get(pos), Some(byte) if byte.is_ascii_digit()) {
        pos += 1;
        has_digit = true;
    }
    if matches!(bytes.get(pos), Some(b'.')) {
        pos += 1;
        while matches!(bytes.get(pos), Some(byte) if byte.is_ascii_digit()) {
            pos += 1;
            has_digit = true;
        }
    }
    if !has_digit {
        return None;
    }
    if matches!(bytes.get(pos), Some(b'e') | Some(b'E')) {
        let mut exp_end = pos + 1;
        if matches!(bytes.get(exp_end), Some(b'+') | Some(b'-')) {
            exp_end += 1;
        }
        let digits_at = exp_end;
        while matches!(bytes.get(exp_end), Some(byte) if byte.is_ascii_digit()) {
            exp_end += 1;
        }
        if exp_end > digits_at {
            pos = exp_end;
        }
    }
    // 前导空白已吃进 start..pos 区间，parse 能接受前后空白
    let value: f64 = text[start..pos].parse().ok()?;
    Some((value, &text[pos..]))
}

/// 解析单个数字（整串必须只有一个数）。
pub fn parse_number(text: &str) -> Result<f64> {
    let trimmed = text.trim();
    match scan_number(trimmed) {
        Some((value, rest)) if rest.trim().is_empty() => Ok(value),
        _ => Err(SvgError::invalid("number", trimmed)),
    }
}

/// 解析逗号/空白分隔的数字列表。
pub fn parse_number_list(text: &str) -> Result<Vec<f64>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some((value, tail)) = scan_number(rest) {
        out.push(value);
        rest = tail;
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }
    if !rest.trim().is_empty() {
        return Err(SvgError::invalid("number-list", rest.trim()));
    }
    Ok(out)
}

/// 行向量左乘语义下的矩阵乘法：`mul(a, b)` 表示先 `a` 后 `b`（`p' = p * a * b`）。
///
/// 转发契约 `AffineTransform::multiply`（行主序、行向量左乘口径的唯一真值）。
pub fn mul(a: AffineTransform, b: AffineTransform) -> AffineTransform {
    a.multiply(&b)
}

/// 用一个仿射变换作用到平面点（`p' = p * M`）；转发契约 `AffineTransform::apply`。
pub fn apply(matrix: &AffineTransform, point: Point2D) -> Point2D {
    matrix.apply(point)
}

/// 平移（转发 `geom23_scene2d::transform::translation`）。
pub fn translate(tx: f64, ty: f64) -> AffineTransform {
    affine2d::translation(tx, ty)
}

/// 缩放（转发 `geom23_scene2d::transform::scaling`）。
pub fn scale(sx: f64, sy: f64) -> AffineTransform {
    affine2d::scaling(sx, sy)
}

/// 绕原点旋转（角度制；屏幕上看是顺时针，因为 2D 画布 Y 向下）。
///
/// 角度制是 SVG 的口径，弧度换算在这里做；矩阵本身由 `geom23_scene2d::transform::rotation` 造。
pub fn rotate(degrees: f64) -> AffineTransform {
    affine2d::rotation(degrees.to_radians())
}

/// 绕指定点旋转：平移 → 旋转 → 平移回来（与 `2D图形生成器` 的 `rotate_about` 同一组合）。
pub fn rotate_about(degrees: f64, cx: f64, cy: f64) -> AffineTransform {
    let to_origin = mul(translate(-cx, -cy), rotate(degrees));
    mul(to_origin, translate(cx, cy))
}

/// 沿 X 轴斜切（角度制；SVG 的 `skewX(a)` 是斜率 `tan a`）。
pub fn skew_x(degrees: f64) -> AffineTransform {
    affine2d::skewing(degrees.to_radians().tan(), 0.0)
}

/// 沿 Y 轴斜切（角度制；SVG 的 `skewY(a)` 是斜率 `tan a`）。
pub fn skew_y(degrees: f64) -> AffineTransform {
    affine2d::skewing(0.0, degrees.to_radians().tan())
}
/// 解析 `transform` 属性：`matrix / translate / scale / rotate / skewX / skewY` 的组合。
///
/// 列表按文档顺序「左边先作用到元素内容」，也就是行向量语义下 `acc = mul(new, acc)`。
pub fn parse_transform(text: &str) -> Result<AffineTransform> {
    let mut acc = AffineTransform::IDENTITY;
    let mut rest = text.trim();
    while !rest.is_empty() {
        let Some(open) = rest.find('(') else {
            return Err(SvgError::invalid("transform", rest));
        };
        let name = rest[..open].trim();
        let Some(close) = rest[open..].find(')').map(|at| at + open) else {
            return Err(SvgError::invalid("transform", rest));
        };
        let args = parse_number_list(&rest[open + 1..close])?;
        acc = mul(single_transform(name, &args)?, acc);
        rest = rest[close + 1..].trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }
    Ok(acc)
}

fn single_transform(name: &str, args: &[f64]) -> Result<AffineTransform> {
    let matrix = match (name, args) {
        ("matrix", [a, b, c, d, e, f]) => AffineTransform::from_rows([
            [*a, *b, 0.0, 0.0],
            [*c, *d, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [*e, *f, 0.0, 1.0],
        ]),
        ("translate", [tx]) => translate(*tx, 0.0),
        ("translate", [tx, ty]) => translate(*tx, *ty),
        ("scale", [s]) => scale(*s, *s),
        ("scale", [sx, sy]) => scale(*sx, *sy),
        ("rotate", [angle]) => rotate(*angle),
        ("rotate", [angle, cx, cy]) => rotate_about(*angle, *cx, *cy),
        ("skewX", [angle]) => skew_x(*angle),
        ("skewY", [angle]) => skew_y(*angle),
        _ => return Err(SvgError::invalid("transform", format!("{name}({args:?})"))),
    };
    Ok(matrix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn scans_numbers_with_exponents_and_signs() {
        let (value, rest) = scan_number("-1.5e2,3").unwrap();
        assert!((value + 150.0).abs() < 1e-12);
        assert_eq!(rest, ",3");
        assert!(scan_number("abc").is_none());
        assert_eq!(scan_number(".5").map(|(v, _)| v), Some(0.5));
    }

    #[test]
    fn translate_then_scale_applies_to_the_element_first() {
        // translate(100,0) scale(2)：(10,0) → 先缩放 (20,0) → 再平移 (120,0)
        let m = parse_transform("translate(100,0) scale(2)").unwrap();
        let moved = apply(&m, point(10.0, 0.0));
        assert!((moved.x - 120.0).abs() < 1e-9);
    }

    #[test]
    fn rotate_about_center_keeps_center_fixed() {
        let m = parse_transform("rotate(90, 5, 5)").unwrap();
        let center = apply(&m, point(5.0, 5.0));
        assert!((center.x - 5.0).abs() < 1e-9 && (center.y - 5.0).abs() < 1e-9);
        // Y 向下时 90° 把 (6,5) 转到 (5,6)
        let right = apply(&m, point(6.0, 5.0));
        assert!((right.x - 5.0).abs() < 1e-9 && (right.y - 6.0).abs() < 1e-9);
    }

    #[test]
    fn matrix_form_matches_translate() {
        let m = parse_transform("matrix(1,0,0,1,7,8)").unwrap();
        let moved = apply(&m, point(1.0, 2.0));
        assert!((moved.x - 8.0).abs() < 1e-9 && (moved.y - 10.0).abs() < 1e-9);
    }

    #[test]
    fn bad_transform_reports_attribute() {
        assert!(matches!(
            parse_transform("wobble(1)"),
            Err(SvgError::InvalidAttribute {
                name: "transform",
                ..
            })
        ));
    }
}
