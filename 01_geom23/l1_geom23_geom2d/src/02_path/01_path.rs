//! 路径模型与指令串（`2D图形生成器.md` 二「路径（Path）」）。
//!
//! # 口径
//!
//! - 一条 [`Path`] 是**若干子路径**的集合；每个子路径有自己的起笔点与 `closed`。
//!   契约 `curve::PathDesc` 是「一条子路径 + 一个填充规则 + 一个描边」，故出口按子路径
//!   拆成多个 `PathDesc`（[`Path::to_descs`]），一条子路径一个。
//! - 段一律**绝对端点**，复用契约 [`Segment`]；二次曲线只在 `quad_to` 里保留 `Quad`，
//!   圆弧与样条都直接产 `Cubic`。
//! - 指令串解析只认**绝对**指令 `M L Q C Z`（`A` 要先经 [`crate::arc`] 转三次；
//!   小写相对指令显式 `Unsupported`）。
//! - 包围盒取「端点 + 控制点」的保守盒，够裁剪与命中预筛；精确极值等 `geom23_math`
//!   提供曲线极值后再收（见 `lib.rs` 交接提醒）。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::curve::{FillRule, PathDesc, Segment, StrokeStyle};
use geom23_contracts::space::AffineTransform;
use geom23_math::curve::{bezier_cubic_bounds_2d, bezier_quad_bounds_2d};
use geom23_math::vec2 as math2d;

use crate::error::{Geom2dError, Result};
use crate::vec2;

/// 一条子路径。
#[derive(Clone, Debug, PartialEq)]
pub struct SubPath {
    /// 起笔点（`M` 的落点）。
    pub start: Point2D,
    /// 段序列，绝对端点。
    pub segments: Vec<Segment>,
    /// 是否闭合（`Z`）。
    pub closed: bool,
}

impl SubPath {
    /// 空子路径。
    pub fn new(start: Point2D) -> Self {
        Self {
            start,
            segments: Vec::new(),
            closed: false,
        }
    }

    /// 末点（没有段时就是起笔点）。
    pub fn end(&self) -> Point2D {
        match self.segments.last() {
            Some(Segment::Line { b, .. })
            | Some(Segment::Quad { b, .. })
            | Some(Segment::Cubic { b, .. }) => *b,
            None => self.start,
        }
    }

    /// 段序列里的全部点（含起笔点与控制点）——只用于「点是否有限」的校验；
    /// **不要拿它算包围盒**（控点包络会把曲线没走到的区域算进去），包围盒走
    /// [`Path::bounds`]（转发 SDK 的导数零点口径）。
    pub fn points(&self) -> Vec<Point2D> {
        let mut points = vec![self.start];
        for segment in &self.segments {
            match *segment {
                Segment::Line { a, b } => points.extend([a, b]),
                Segment::Quad { a, c, b } => points.extend([a, c, b]),
                Segment::Cubic { a, c1, c2, b } => points.extend([a, c1, c2, b]),
            }
        }
        points
    }

    /// 逐点做仿射映射。
    pub fn transformed(&self, matrix: &AffineTransform) -> Self {
        let map = |p: Point2D| apply(matrix, p);
        Self {
            start: map(self.start),
            segments: self
                .segments
                .iter()
                .map(|segment| match *segment {
                    Segment::Line { a, b } => Segment::Line {
                        a: map(a),
                        b: map(b),
                    },
                    Segment::Quad { a, c, b } => Segment::Quad {
                        a: map(a),
                        c: map(c),
                        b: map(b),
                    },
                    Segment::Cubic { a, c1, c2, b } => Segment::Cubic {
                        a: map(a),
                        c1: map(c1),
                        c2: map(c2),
                        b: map(b),
                    },
                })
                .collect(),
            closed: self.closed,
        }
    }
}

/// 一条路径（若干子路径 + 填充规则）。
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// 子路径，按绘制顺序。
    pub subpaths: Vec<SubPath>,
    /// 填充规则。
    pub fill: FillRule,
}

impl Default for Path {
    fn default() -> Self {
        Self::new()
    }
}

impl Path {
    /// 空路径（非零绕数）。
    pub fn new() -> Self {
        Self {
            subpaths: Vec::new(),
            fill: FillRule::NonZero,
        }
    }

    /// 指定填充规则的空路径（环形 / 自交图形用 `EvenOdd`）。
    pub fn with_fill(fill: FillRule) -> Self {
        Self {
            subpaths: Vec::new(),
            fill,
        }
    }

    /// 起一条新子路径（`M`）。
    pub fn move_to(&mut self, p: Point2D) -> &mut Self {
        self.subpaths.push(SubPath::new(p));
        self
    }

    /// 直线（`L`）；没有子路径时先以本点起笔。
    pub fn line_to(&mut self, p: Point2D) -> &mut Self {
        let from = self.ensure_current(p);
        if let Some(sub) = self.subpaths.last_mut() {
            sub.segments.push(Segment::Line { a: from, b: p });
        }
        self
    }

    /// 二次贝塞尔（`Q`）。
    pub fn quad_to(&mut self, control: Point2D, p: Point2D) -> &mut Self {
        let from = self.ensure_current(p);
        if let Some(sub) = self.subpaths.last_mut() {
            sub.segments.push(Segment::Quad {
                a: from,
                c: control,
                b: p,
            });
        }
        self
    }

    /// 三次贝塞尔（`C`）。
    pub fn cubic_to(&mut self, c1: Point2D, c2: Point2D, p: Point2D) -> &mut Self {
        let from = self.ensure_current(p);
        if let Some(sub) = self.subpaths.last_mut() {
            sub.segments.push(Segment::Cubic {
                a: from,
                c1,
                c2,
                b: p,
            });
        }
        self
    }

    /// 闭合当前子路径（`Z`）。
    pub fn close(&mut self) -> &mut Self {
        if let Some(sub) = self.subpaths.last_mut() {
            sub.closed = true;
        }
        self
    }

    /// 当前笔位（没有子路径给 `None`）。
    pub fn current_point(&self) -> Option<Point2D> {
        self.subpaths.last().map(SubPath::end)
    }

    /// 是否没有任何段。
    pub fn is_empty(&self) -> bool {
        self.subpaths.iter().all(|sub| sub.segments.is_empty())
    }

    /// 出契约路径：一条子路径一个 [`PathDesc`]，共用同一个填充规则与描边。
    pub fn to_descs(&self, stroke: Option<StrokeStyle>) -> Result<Vec<PathDesc>> {
        for sub in &self.subpaths {
            for p in sub.points() {
                if !vec2::is_finite(p) {
                    return Err(Geom2dError::Invalid("路径点不是有限数"));
                }
            }
        }
        Ok(self
            .subpaths
            .iter()
            .map(|sub| PathDesc {
                segments: sub.segments.clone(),
                closed: sub.closed,
                fill: self.fill,
                stroke,
            })
            .collect())
    }

    /// 从契约路径还原：按「上一段终点 = 下一段起点」切回子路径。
    ///
    /// 契约 [`PathDesc`] 只有一条段序列，多环靠**坐标跳变**分隔（与
    /// `geom23_scene2d::rings` 同一口径），所以这里也按跳变切：接不上就起新子路径，
    /// 环信息不丢。`closed` 是整条路径的属性，对所有切出的子路径生效。
    pub fn from_desc(desc: &PathDesc) -> Result<Self> {
        let mut path = Self::with_fill(desc.fill);
        let mut current: Option<SubPath> = None;
        for segment in &desc.segments {
            let (a, b) = endpoints(segment);
            if !vec2::is_finite(a) || !vec2::is_finite(b) {
                return Err(Geom2dError::Invalid("路径点不是有限数"));
            }
            let continue_current = current
                .as_ref()
                .is_some_and(|sub| nearly_same(sub.end(), a));
            if continue_current {
                if let Some(sub) = current.as_mut() {
                    sub.segments.push(*segment);
                }
                continue;
            }
            if let Some(mut done) = current.take() {
                done.closed = desc.closed;
                path.subpaths.push(done);
            }
            let mut sub = SubPath::new(a);
            sub.segments.push(*segment);
            current = Some(sub);
        }
        if let Some(mut done) = current {
            done.closed = desc.closed;
            if !done.segments.is_empty() {
                path.subpaths.push(done);
            }
        }
        Ok(path)
    }

    /// 追加另一条路径的子路径；填充规则必须一致（不一致会改变绕数语义，直接报错）。
    pub fn extend(&mut self, other: &Self) -> Result<&mut Self> {
        if self.fill != other.fill {
            return Err(Geom2dError::Invalid("合并路径的填充规则不一致"));
        }
        self.subpaths.extend(other.subpaths.iter().cloned());
        Ok(self)
    }

    /// 整体平移（平移矩阵取 `geom23_math::affine2d`，点映射转发契约 `AffineTransform::apply`）。
    pub fn translated(&self, dx: f64, dy: f64) -> Self {
        self.transformed(&geom23_math::affine2d::translation(dx, dy))
    }

    /// 精确包围盒（端点 + 导数零点，不是控制点包络）；没有任何段给 `None`。
    ///
    /// 单段紧盒取 `geom23_math::curve`（`bezier_*_bounds_2d`），累加用 `vec2::union_rect`，
    /// 本库不重写极值与求根。
    pub fn bounds(&self) -> Option<Rect2D> {
        let mut accumulated: Option<Rect2D> = None;
        for sub in &self.subpaths {
            if sub.segments.is_empty() {
                continue;
            }
            for segment in &sub.segments {
                accumulated = Some(math2d::union_rect(accumulated, segment_bounds(segment)));
            }
        }
        accumulated
    }

    /// 整体仿射映射。
    pub fn transformed(&self, matrix: &AffineTransform) -> Self {
        Self {
            subpaths: self
                .subpaths
                .iter()
                .map(|sub| sub.transformed(matrix))
                .collect(),
            fill: self.fill,
        }
    }

    /// 解析指令串 `M L Q C Z`（绝对坐标，空白或逗号分隔，支持指令内隐式重复）。
    pub fn from_commands(text: &str) -> Result<Self> {
        let mut path = Self::new();
        let mut chars = text.char_indices().peekable();
        while let Some((_, ch)) = chars.next() {
            if ch.is_whitespace() || ch == ',' {
                continue;
            }
            if ch.is_ascii_lowercase() {
                return Err(Geom2dError::Unsupported(
                    "相对指令（m/l/q/c）待补：先用绝对指令",
                ));
            }
            if ch == 'Z' {
                path.close();
                continue;
            }
            let mut command = ch;
            let (need, arity) = match command {
                'M' => (2, 2),
                'L' => (2, 2),
                'Q' => (4, 4),
                'C' => (6, 6),
                'A' => {
                    return Err(Geom2dError::Unsupported(
                        "指令 A 请用 `arc` 模块转三次后再落路径",
                    ))
                }
                'H' | 'V' | 'S' | 'T' => {
                    return Err(Geom2dError::Unsupported("H/V/S/T 待补：先展开成 L/C"))
                }
                _ => return Err(Geom2dError::Invalid("未知路径指令")),
            };
            // 读参数 token，直到下一个指令字母。
            let mut tokens: Vec<String> = Vec::new();
            let mut token = String::new();
            while let Some((_, next)) = chars.peek().copied() {
                if next.is_ascii_alphabetic() {
                    break;
                }
                chars.next();
                if next.is_whitespace() || next == ',' {
                    if !token.is_empty() {
                        tokens.push(std::mem::take(&mut token));
                    }
                } else {
                    token.push(next);
                }
            }
            if !token.is_empty() {
                tokens.push(token);
            }
            let mut numbers = Vec::with_capacity(tokens.len());
            for token in &tokens {
                let value = token
                    .parse::<f64>()
                    .map_err(|_| Geom2dError::Invalid("路径参数不是数"))?;
                if !value.is_finite() {
                    return Err(Geom2dError::Invalid("路径参数不是有限数"));
                }
                numbers.push(value);
            }
            if numbers.len() < need {
                return Err(Geom2dError::Invalid("路径指令参数不足"));
            }
            for chunk in numbers.chunks(arity) {
                if chunk.len() < arity {
                    return Err(Geom2dError::Invalid("路径指令参数不足"));
                }
                let point = Point2D {
                    x: chunk[0],
                    y: chunk[1],
                };
                match command {
                    'M' => {
                        path.move_to(point);
                        // 后续隐式重复按 L 处理（与 SVG 一致）。
                        command = 'L';
                    }
                    'L' => {
                        path.line_to(point);
                    }
                    'Q' => {
                        path.quad_to(
                            Point2D {
                                x: chunk[2],
                                y: chunk[3],
                            },
                            point,
                        );
                    }
                    'C' => {
                        path.cubic_to(
                            Point2D {
                                x: chunk[2],
                                y: chunk[3],
                            },
                            Point2D {
                                x: chunk[4],
                                y: chunk[5],
                            },
                            point,
                        );
                    }
                    _ => {}
                }
            }
        }
        Ok(path)
    }

    /// 保证有子路径：没有就以 `fallback` 起笔，返回当前笔位。
    fn ensure_current(&mut self, fallback: Point2D) -> Point2D {
        if self.subpaths.is_empty() {
            self.subpaths.push(SubPath::new(fallback));
        }
        self.current_point().unwrap_or(fallback)
    }
}

/// 仿射点乘，直接转发契约 `AffineTransform::apply`（行向量左乘：`p' = [x, y, 0, 1] · m`）。
pub(crate) fn apply(matrix: &AffineTransform, p: Point2D) -> Point2D {
    matrix.apply(p)
}

/// 单段紧包围盒：直线取两端点，曲线取 `geom23_math::curve` 的导数零点口径。
fn segment_bounds(segment: &Segment) -> Rect2D {
    match *segment {
        Segment::Line { a, b } => math2d::rect_of(a, b),
        Segment::Quad { a, c, b } => bezier_quad_bounds_2d(a, c, b),
        Segment::Cubic { a, c1, c2, b } => bezier_cubic_bounds_2d(a, c1, c2, b),
    }
}

/// 段的起止点。
fn endpoints(segment: &Segment) -> (Point2D, Point2D) {
    match *segment {
        Segment::Line { a, b } => (a, b),
        Segment::Quad { a, b, .. } => (a, b),
        Segment::Cubic { a, b, .. } => (a, b),
    }
}

/// 两点是否重合（切子路径用，容差 1e-9）。
fn nearly_same(a: Point2D, b: Point2D) -> bool {
    (a.x - b.x).abs() <= 1e-9 && (a.y - b.y).abs() <= 1e-9
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2D {
        Point2D { x, y }
    }

    #[test]
    fn builder_chains_segments_and_closes() {
        let mut path = Path::new();
        path.move_to(p(0.0, 0.0))
            .line_to(p(10.0, 0.0))
            .line_to(p(10.0, 10.0))
            .line_to(p(0.0, 10.0))
            .close();
        assert_eq!(path.subpaths.len(), 1);
        assert_eq!(path.subpaths[0].segments.len(), 3);
        assert!(path.subpaths[0].closed);
        let descs = path.to_descs(None).expect("出契约");
        assert_eq!(descs.len(), 1);
        assert_eq!(descs[0].fill, FillRule::NonZero);
        let bounds = path.bounds().expect("包围盒");
        assert!((bounds.width - 10.0).abs() < 1e-12);
        assert!((bounds.height - 10.0).abs() < 1e-12);
    }

    #[test]
    fn bounds_are_exact_not_the_control_hull() {
        // 对称三次曲线：控制点 y = 100，曲线真正最高点 y = 75（t = 0.5）。
        // 控点包络会报 100，SDK 的导数零点口径报 75——用它证明包围盒没在本库留第二份。
        let mut path = Path::new();
        path.move_to(p(0.0, 0.0))
            .cubic_to(p(50.0, 100.0), p(50.0, 100.0), p(100.0, 0.0));
        let bounds = path.bounds().expect("包围盒");
        assert!((bounds.width - 100.0).abs() < 1e-9);
        assert!((bounds.height - 75.0).abs() < 1e-9);
        // 二次曲线同理：控点 y = 10，最高点 y = 5。
        let mut quad = Path::new();
        quad.move_to(p(0.0, 0.0))
            .quad_to(p(5.0, 10.0), p(10.0, 0.0));
        assert!((quad.bounds().expect("包围盒").height - 5.0).abs() < 1e-9);
        assert!(Path::new().bounds().is_none());
    }

    #[test]
    fn commands_parse_absolute_path_data() {
        let path = Path::from_commands("M 0 0 L 10 0 C 10 5 5 10 0 10 Z").expect("解析");
        assert_eq!(path.subpaths[0].segments.len(), 2);
        assert!(matches!(
            path.subpaths[0].segments[1],
            Segment::Cubic { .. }
        ));
        assert!(path.subpaths[0].closed);
        assert!(matches!(
            Path::from_commands("m 0 0 l 1 1"),
            Err(Geom2dError::Unsupported(_))
        ));
        assert!(matches!(
            Path::from_commands("A 1 1 0 0 1 2 2"),
            Err(Geom2dError::Unsupported(_))
        ));
    }

    #[test]
    fn transform_moves_every_point() {
        let mut path = Path::new();
        path.move_to(p(0.0, 0.0)).line_to(p(1.0, 0.0));
        // 行主序平移在 rows[3][0..2]。
        let mut rows = AffineTransform::IDENTITY.rows();
        rows[3][0] = 5.0;
        rows[3][1] = -2.0;
        let moved = path.transformed(&AffineTransform::from_rows(rows));
        let sub = &moved.subpaths[0];
        assert!((sub.start.x - 5.0).abs() < 1e-12 && (sub.start.y + 2.0).abs() < 1e-12);
        assert!((sub.end().x - 6.0).abs() < 1e-12);
    }

    #[test]
    fn non_finite_points_are_rejected() {
        let mut path = Path::new();
        path.move_to(p(f64::NAN, 0.0)).line_to(p(1.0, 1.0));
        assert!(matches!(path.to_descs(None), Err(Geom2dError::Invalid(_))));
    }

    #[test]
    fn from_desc_splits_rings_on_coordinate_jumps() {
        // 两个不相接的环拼在一条段序列里（`scene2d::rings` 的输出口径）。
        let square = |x: f64| {
            let y = 0.0;
            [
                Segment::Line {
                    a: p(x, y),
                    b: p(x + 4.0, y),
                },
                Segment::Line {
                    a: p(x + 4.0, y),
                    b: p(x + 4.0, y + 4.0),
                },
                Segment::Line {
                    a: p(x + 4.0, y + 4.0),
                    b: p(x, y + 4.0),
                },
                Segment::Line {
                    a: p(x, y + 4.0),
                    b: p(x, y),
                },
            ]
        };
        let mut segments = square(0.0).to_vec();
        segments.extend(square(20.0));
        let desc = PathDesc {
            segments,
            closed: true,
            fill: FillRule::EvenOdd,
            stroke: None,
        };
        let path = Path::from_desc(&desc).expect("还原");
        assert_eq!(path.subpaths.len(), 2, "跳变处换子路径，环不丢");
        assert_eq!(path.fill, FillRule::EvenOdd);
        assert!(path.subpaths.iter().all(|sub| sub.closed));
        assert!((path.subpaths[1].start.x - 20.0).abs() < 1e-12);
        // 单环往返不丢段。
        let round = Path::from_desc(&path.to_descs(None).expect("出契约")[1]).expect("再还原");
        assert_eq!(round.subpaths[0].segments.len(), 4);
    }

    #[test]
    fn extend_requires_the_same_fill_rule_and_translate_moves_all() {
        let mut left = Path::new();
        left.move_to(p(0.0, 0.0)).line_to(p(1.0, 0.0));
        let mut right = Path::with_fill(FillRule::EvenOdd);
        right.move_to(p(5.0, 5.0)).line_to(p(6.0, 5.0));
        assert!(matches!(left.extend(&right), Err(Geom2dError::Invalid(_))));
        let moved = left.translated(2.0, 3.0);
        assert!((moved.subpaths[0].start.x - 2.0).abs() < 1e-12);
        assert!((moved.subpaths[0].start.y - 3.0).abs() < 1e-12);
        let copy = left.clone();
        left.extend(&copy).expect("同规则可合并");
        assert_eq!(left.subpaths.len(), 2);
    }
}
