//! 路径几何（`svg.md` §4 `geometry`、§5）。
//!
//! 模型按**子路径**组织：`Path = Vec<SubPath>`，每个 `SubPath` 由 `start` + 段序列 + `closed`
//! 组成；段类型直接复用契约 `curve::Segment`（绝对端点，直线/二次/三次）。本层约定：
//!
//! - 二次贝塞尔在 [`Path::quad_to`] 里统一升成三次，`Segment::Quad` 只作对外回写用；
//! - 弧线在这里先用 [`crate::arc`] 转成三次，再逐段落进子路径；
//! - `bbox` 取「端点 + 控制点」包围盒，够视口裁剪与命中预筛；精确极值（导数零点）待
//!   `geom23_math` 提供曲线极值时再补，见 `lib.rs` 的交接提醒。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::curve::{FillRule, PathDesc, Segment, StrokeStyle};
use geom23_contracts::space::AffineTransform;

use geom23_math::curve::{bezier_cubic_bounds_2d, bezier_quad_bounds_2d};
use geom23_math::vec2 as math2d;

use crate::arc::{arc_to_cubics, Arc};
use crate::error::Result;
use crate::pathdata::{CommandKind, PathCommand};
use crate::syntax::apply;

/// 一条子路径。
#[derive(Clone, Debug, PartialEq)]
pub struct SubPath {
    /// 起点（`M` 的落点）。
    pub start: Point2D,
    /// 段序列，绝对端点。
    pub segments: Vec<Segment>,
    /// 是否闭合（`Z`）。
    pub closed: bool,
}

impl SubPath {
    /// 造一条以 `start` 起笔的空子路径。
    pub fn new(start: Point2D) -> Self {
        Self {
            start,
            segments: Vec::new(),
            closed: false,
        }
    }

    /// 子路径终点：没有段时就是起点。
    pub fn end(&self) -> Point2D {
        match self.segments.last() {
            Some(Segment::Line { b, .. })
            | Some(Segment::Quad { b, .. })
            | Some(Segment::Cubic { b, .. }) => *b,
            None => self.start,
        }
    }

    /// 导出成契约的单条路径描述（`PathDesc` 只描述一条子路径）。
    pub fn to_desc(&self, fill: FillRule, stroke: Option<StrokeStyle>) -> PathDesc {
        PathDesc {
            segments: self.segments.clone(),
            closed: self.closed,
            fill,
            stroke,
        }
    }
}

/// 一条完整路径（含多条子路径，例如带洞的图形）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    /// 子路径序列，按 `M` 出现的顺序。
    pub subpaths: Vec<SubPath>,
}

impl Path {
    /// 空路径。
    pub fn new() -> Self {
        Self {
            subpaths: Vec::new(),
        }
    }

    /// 是否没有任何子路径。
    pub fn is_empty(&self) -> bool {
        self.subpaths.is_empty()
    }

    /// 段总数（跨子路径）。
    pub fn segment_count(&self) -> usize {
        self.subpaths.iter().map(|sub| sub.segments.len()).sum()
    }

    /// 起笔：开一条新子路径。
    pub fn move_to(&mut self, point: Point2D) {
        self.subpaths.push(SubPath::new(point));
    }

    /// 画直线到 `point`；当前子路径已闭合时就另起一条。
    pub fn line_to(&mut self, point: Point2D) {
        let from = self.last_end().unwrap_or(point);
        self.ensure_open(from);
        if let Some(sub) = self.subpaths.last_mut() {
            sub.segments.push(Segment::Line { a: from, b: point });
        }
    }

    /// 画三次贝塞尔到 `to`。
    pub fn cubic_to(&mut self, c1: Point2D, c2: Point2D, to: Point2D) {
        let from = self.last_end().unwrap_or(to);
        self.ensure_open(from);
        if let Some(sub) = self.subpaths.last_mut() {
            sub.segments.push(Segment::Cubic {
                a: from,
                c1,
                c2,
                b: to,
            });
        }
    }

    /// 画二次贝塞尔到 `to`（内部升成三次，契约段里不会出现 `Quad`）。
    pub fn quad_to(&mut self, control: Point2D, to: Point2D) {
        let from = self.last_end().unwrap_or(to);
        let (c1, c2) = geom23_geom2d::bezier::quad_to_cubic(from, control, to);
        self.cubic_to(c1, c2, to);
    }

    /// 闭合当前子路径（补一条回起点的直线，已重合就不补）。
    pub fn close(&mut self) {
        let Some(sub) = self.subpaths.last_mut() else {
            return;
        };
        if sub.closed {
            return;
        }
        let from = sub.end();
        if (from.x - sub.start.x).abs() > 1e-12 || (from.y - sub.start.y).abs() > 1e-12 {
            let start = sub.start;
            sub.segments.push(Segment::Line { a: from, b: start });
        }
        sub.closed = true;
    }

    /// 紧包围盒（端点 + 每段导数零点）；空路径返回 `None`。
    ///
    /// 单段紧盒转发 `geom23_math::curve`（`bezier_*_bounds_2d`），累加用 `vec2::union_rect`，
    /// 本层不再自留「控制点包络」的保守盒。
    pub fn bbox(&self) -> Option<Rect2D> {
        let mut accumulated: Option<Rect2D> = None;
        for sub in &self.subpaths {
            accumulated = Some(math2d::union_rect(
                accumulated,
                math2d::rect_of(sub.start, sub.start),
            ));
            for segment in &sub.segments {
                accumulated = Some(math2d::union_rect(accumulated, segment_bounds(segment)));
            }
        }
        accumulated
    }

    /// 从 SDK 的 2D 几何内核（`geom23_geom2d::path::Path`）取几何：逐子路径搬运段。
    ///
    /// 本层不重算几何，只换模型（SVG 侧 `Path` 多带指令解析与 `Z` 闭口语义）。
    pub fn from_geom2d(source: &geom23_geom2d::path::Path) -> Self {
        let mut path = Self::new();
        for sub in &source.subpaths {
            let mut mapped = SubPath::new(sub.start);
            mapped.segments = sub.segments.clone();
            mapped.closed = sub.closed;
            path.subpaths.push(mapped);
        }
        path
    }

    /// 用一个仿射变换作用到整条路径。
    pub fn transformed(&self, matrix: &AffineTransform) -> Self {
        let map = |point: Point2D| apply(matrix, point);
        let mut out = Self::new();
        for sub in &self.subpaths {
            let mut mapped = SubPath::new(map(sub.start));
            mapped.closed = sub.closed;
            mapped.segments = sub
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
                .collect();
            out.subpaths.push(mapped);
        }
        out
    }

    fn last_end(&self) -> Option<Point2D> {
        self.subpaths.last().map(SubPath::end)
    }

    fn ensure_open(&mut self, at: Point2D) {
        let needs_new = match self.subpaths.last() {
            Some(sub) => sub.closed,
            None => true,
        };
        if needs_new {
            self.subpaths.push(SubPath::new(at));
        }
    }

    /// 把 `d` 命令序列展开成路径：相对转绝对、`S`/`T` 反射、`H`/`V` 补坐标、`A` 转三次。
    pub fn from_commands(commands: &[PathCommand]) -> Result<Self> {
        let mut path = Path::new();
        let mut current = Point2D::default();
        let mut subpath_start = current;
        let mut last_cubic: Option<Point2D> = None;
        let mut last_quad: Option<Point2D> = None;

        for command in commands {
            let absolute = command.absolute;
            let args = &command.args;
            match command.kind {
                CommandKind::MoveTo => {
                    let point = resolve(args, absolute, current, 0);
                    path.move_to(point);
                    current = point;
                    subpath_start = point;
                    last_cubic = None;
                    last_quad = None;
                }
                CommandKind::LineTo => {
                    let point = resolve(args, absolute, current, 0);
                    path.line_to(point);
                    current = point;
                    last_cubic = None;
                    last_quad = None;
                }
                CommandKind::HorizontalTo => {
                    let point = Point2D {
                        x: if absolute {
                            args[0]
                        } else {
                            current.x + args[0]
                        },
                        y: current.y,
                    };
                    path.line_to(point);
                    current = point;
                    last_cubic = None;
                    last_quad = None;
                }
                CommandKind::VerticalTo => {
                    let point = Point2D {
                        x: current.x,
                        y: if absolute {
                            args[0]
                        } else {
                            current.y + args[0]
                        },
                    };
                    path.line_to(point);
                    current = point;
                    last_cubic = None;
                    last_quad = None;
                }
                CommandKind::CubicTo => {
                    let c1 = resolve(args, absolute, current, 0);
                    let c2 = resolve(args, absolute, current, 2);
                    let to = resolve(args, absolute, current, 4);
                    path.cubic_to(c1, c2, to);
                    current = to;
                    last_cubic = Some(c2);
                    last_quad = None;
                }
                CommandKind::SmoothCubicTo => {
                    let c1 = last_cubic.map_or(current, |prev| mirror(prev, current));
                    let c2 = resolve(args, absolute, current, 0);
                    let to = resolve(args, absolute, current, 2);
                    path.cubic_to(c1, c2, to);
                    current = to;
                    last_cubic = Some(c2);
                    last_quad = None;
                }
                CommandKind::QuadTo => {
                    let control = resolve(args, absolute, current, 0);
                    let to = resolve(args, absolute, current, 2);
                    path.quad_to(control, to);
                    current = to;
                    last_quad = Some(control);
                    last_cubic = None;
                }
                CommandKind::SmoothQuadTo => {
                    let control = last_quad.map_or(current, |prev| mirror(prev, current));
                    let to = resolve(args, absolute, current, 0);
                    path.quad_to(control, to);
                    current = to;
                    last_quad = Some(control);
                    last_cubic = None;
                }
                CommandKind::ArcTo => {
                    let to = resolve(args, absolute, current, 5);
                    let arc = Arc {
                        from: current,
                        to,
                        radii: (args[0], args[1]),
                        rotation_deg: args[2],
                        large_arc: args[3] != 0.0,
                        sweep: args[4] != 0.0,
                    };
                    let cubics = arc_to_cubics(&arc);
                    if cubics.is_empty() {
                        path.line_to(to);
                    } else {
                        for [_, c1, c2, end] in cubics {
                            path.cubic_to(c1, c2, end);
                        }
                    }
                    current = to;
                    last_cubic = None;
                    last_quad = None;
                }
                CommandKind::Close => {
                    path.close();
                    current = subpath_start;
                    last_cubic = None;
                    last_quad = None;
                }
            }
        }
        Ok(path)
    }
}

fn resolve(args: &[f64], absolute: bool, base: Point2D, index: usize) -> Point2D {
    let (x, y) = (args[index], args[index + 1]);
    if absolute {
        Point2D { x, y }
    } else {
        Point2D {
            x: base.x + x,
            y: base.y + y,
        }
    }
}

fn mirror(control: Point2D, about: Point2D) -> Point2D {
    Point2D {
        x: 2.0 * about.x - control.x,
        y: 2.0 * about.y - control.y,
    }
}

/// 单段紧盒：直线取两端点，曲线取 `geom23_math::curve` 的导数零点口径。
fn segment_bounds(segment: &Segment) -> Rect2D {
    match *segment {
        Segment::Line { a, b } => math2d::rect_of(a, b),
        Segment::Quad { a, c, b } => bezier_quad_bounds_2d(a, c, b),
        Segment::Cubic { a, c1, c2, b } => bezier_cubic_bounds_2d(a, c1, c2, b),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathdata::parse_d;

    fn build(text: &str) -> Path {
        Path::from_commands(&parse_d(text).unwrap()).unwrap()
    }

    #[test]
    fn triangle_is_one_closed_subpath() {
        let path = build("M0 0 L10 0 L10 10 Z");
        assert_eq!(path.subpaths.len(), 1);
        assert!(path.subpaths[0].closed);
        assert_eq!(path.segment_count(), 3);
    }

    #[test]
    fn relative_commands_accumulate_from_current_point() {
        let path = build("m10 10 l5 0 l0 5");
        let sub = &path.subpaths[0];
        assert_eq!(sub.end(), Point2D { x: 15.0, y: 15.0 });
    }

    #[test]
    fn horizontal_and_vertical_keep_other_axis() {
        let path = build("M5 5 H20 V30");
        assert_eq!(path.subpaths[0].end(), Point2D { x: 20.0, y: 30.0 });
    }

    #[test]
    fn smooth_cubic_reflects_previous_control_point() {
        let path = build("M0 0 C0 10 10 10 10 0 S20 -10 20 0");
        let third = &path.subpaths[0].segments[1];
        match *third {
            Segment::Cubic { a, c1, .. } => {
                assert_eq!(a, Point2D { x: 10.0, y: 0.0 });
                assert!((c1.x - 10.0).abs() < 1e-9 && (c1.y + 10.0).abs() < 1e-9);
            }
            ref other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn quadratic_is_promoted_to_cubic() {
        let path = build("M0 0 Q10 10 20 0");
        assert!(matches!(
            path.subpaths[0].segments[0],
            Segment::Cubic { .. }
        ));
        assert!(!path
            .subpaths
            .iter()
            .flat_map(|sub| sub.segments.iter())
            .any(|segment| matches!(segment, Segment::Quad { .. })));
    }

    #[test]
    fn arc_becomes_cubics() {
        let path = build("M0 0 A50 50 0 0 1 100 0");
        assert_eq!(path.segment_count(), 2);
        let end = path.subpaths[0].end();
        assert!((end.x - 100.0).abs() < 1e-9 && (end.y - 0.0).abs() < 1e-9);
    }

    #[test]
    fn drawing_after_close_starts_new_subpath() {
        let path = build("M0 0 L10 0 Z L20 20");
        assert_eq!(path.subpaths.len(), 2);
        assert!(path.subpaths[0].closed);
        assert!(!path.subpaths[1].closed);
    }

    #[test]
    fn bbox_is_tight_not_control_point_envelope() {
        // (0,0) c1(0,20) c2(10,20) (10,0)：曲线最高只到 3/4·20 = 15，控点包络会误报 20。
        let path = build("M0 0 C0 20 10 20 10 0");
        let bbox = path.bbox().unwrap();
        assert!((bbox.y - 0.0).abs() < 1e-9);
        assert!(
            (bbox.height - 15.0).abs() < 1e-9,
            "height = {}",
            bbox.height
        );
    }

    #[test]
    fn transform_maps_every_point() {
        let path = build("M0 0 L10 0");
        let moved = path.transformed(&crate::syntax::translate(5.0, 7.0));
        assert_eq!(moved.subpaths[0].end(), Point2D { x: 15.0, y: 7.0 });
    }
}
