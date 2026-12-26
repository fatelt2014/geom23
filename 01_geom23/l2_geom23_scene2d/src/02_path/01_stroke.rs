//! 描边口径与描边转填充（`2d场景.md` §7 第 2、4 行）。
//!
//! 填充规则与线宽 / 端点 / 连接沿用契约 `curve`；本层补三件事：**对齐**（内 / 居中 / 外）、
//! **虚线**、**描边转填充轮廓**（需要时才做，布尔与上屏都吃轮廓）。

use geom23_contracts::base::Point2D;
use geom23_contracts::curve::{CapStyle, FillRule, JoinStyle, PathDesc, StrokeStyle};

use crate::error::{Result, SceneError};
use crate::rings::{from_rings, nearly_equal, rings};

/// 描边对齐方式（`2d场景.md` §7「描边选项」）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StrokeAlign {
    /// 内描边：轮廓往路径内侧让。
    Inside,
    /// 居中描边（默认，契约 `StrokeStyle` 的本义）。
    #[default]
    Center,
    /// 外描边：轮廓往路径外侧让。
    Outside,
}

/// 一次描边的完整参数：契约线型 + 对齐 + 虚线段 + 虚线相位。
#[derive(Clone, Debug, PartialEq)]
pub struct StrokeOptions {
    /// 线宽 / 端点 / 连接 / 角限制（契约）。
    pub style: StrokeStyle,
    /// 对齐。
    pub align: StrokeAlign,
    /// 虚线段长（空表示实线；`[画, 空, …]` 循环，单位与坐标一致）。
    pub dash: Vec<f32>,
    /// 虚线相位：图案在起点处的偏移量（`0` 是「从画段起笔」，正值前移图案）。
    ///
    /// 动画 / 滚动虚线不需要整条重画——只改相位即可。虚线仍是**几何切段**，
    /// 不是描边属性，故契约 `StrokeStyle` 不加该字段（协作看板 2026-12-25 裁定）。
    pub dash_offset: f32,
}

impl StrokeOptions {
    /// 居中实线描边（契约 `StrokeStyle` 没有 `Default`，这里显式给齐四项）。
    pub fn solid(width: f32) -> Self {
        Self {
            style: StrokeStyle {
                width,
                cap: CapStyle::Butt,
                join: JoinStyle::Miter,
                miter_limit: 4.0,
            },
            align: StrokeAlign::Center,
            dash: Vec::new(),
            dash_offset: 0.0,
        }
    }

    /// 改对齐。
    pub fn with_align(mut self, align: StrokeAlign) -> Self {
        self.align = align;
        self
    }

    /// 改虚线。
    pub fn with_dash(mut self, dash: Vec<f32>) -> Self {
        self.dash = dash;
        self
    }

    /// 改虚线相位（单位与坐标一致；按周期取模，负值等价左移）。
    pub fn with_dash_offset(mut self, dash_offset: f32) -> Self {
        self.dash_offset = dash_offset;
        self
    }

    /// 是否是虚线。
    pub fn is_dashed(&self) -> bool {
        !self.dash.is_empty()
    }

    /// 一侧让出的宽度：内 / 外描边要整条宽，居中只让一半（§7「描边对齐」）。
    pub fn offset(&self) -> f32 {
        match self.align {
            StrokeAlign::Center => self.style.width * 0.5,
            StrokeAlign::Inside | StrokeAlign::Outside => self.style.width,
        }
    }

    /// 虚线一个循环的总长；实线返回 0。
    pub fn dash_period(&self) -> f32 {
        self.dash.iter().filter(|len| **len > 0.0).sum()
    }

    /// 参数自检：线宽、角限制、虚线段都不能为负或全零。
    pub fn validate(&self) -> Result<()> {
        if self.style.width.is_nan() || self.style.width <= 0.0 {
            return Err(SceneError::Invalid("描边线宽必须为正"));
        }
        if self.style.miter_limit < 1.0 {
            return Err(SceneError::Invalid("角限制不得小于 1"));
        }
        if self.is_dashed() && self.dash_period() <= 0.0 {
            return Err(SceneError::Invalid("虚线段总长必须为正"));
        }
        if self.dash.iter().any(|len| *len < 0.0) {
            return Err(SceneError::Invalid("虚线段不得为负"));
        }
        if self.dash_offset.is_nan() || self.dash_offset.is_infinite() {
            return Err(SceneError::Invalid("虚线相位必须是有限数"));
        }
        Ok(())
    }
}

impl Default for StrokeOptions {
    fn default() -> Self {
        Self::solid(1.0)
    }
}

/// 曲线展平与圆弧采样的段数。
pub const STROKE_STEPS: usize = 16;

/// 描边转填充轮廓（§7「描边需要时转填充」）。
///
/// 做法：先把路径展平成折线，再按「一侧偏移 + 连接 + 端点 + 虚线切段」生成带环
/// （闭合路径给外 / 内两条环，开放路径给一条绕过两端的环），最后输出 `NonZero` 多环路径。
///
/// 三个已知边界，都写进返回值语义里而不静默降级：
/// - 内 / 外描边只对闭合路径成立，开放路径返回 `Invalid`（Photoshop 同样要求闭合路径）；
/// - 锐角内侧的自交不做布尔清理（会留少量重叠，`NonZero` 填充下影响很小）；
/// - 圆弧按 [`STROKE_STEPS`] 采样，半径越大误差越大。
pub fn outline(path: &PathDesc, options: &StrokeOptions) -> Result<PathDesc> {
    options.validate()?;
    if path.segments.is_empty() {
        return Err(SceneError::Invalid("空路径无法描边"));
    }
    if options.align != StrokeAlign::Center && !path.closed {
        return Err(SceneError::Invalid("开放路径不支持内 / 外描边"));
    }
    let polylines = rings(path, STROKE_STEPS);
    if polylines.is_empty() {
        return Err(SceneError::Invalid("路径展平后没有可描边的折线"));
    }
    let half = options.style.width as f64 * 0.5;
    let shift = match options.align {
        StrokeAlign::Center => 0.0,
        StrokeAlign::Inside => half,
        StrokeAlign::Outside => -half,
    };
    let mut result: Vec<Vec<Point2D>> = Vec::new();
    for polyline in &polylines {
        let points = if path.closed && shift != 0.0 {
            offset_chain(polyline, shift, true, options)
        } else {
            polyline.clone()
        };
        if points.len() < 2 {
            continue;
        }
        if options.is_dashed() {
            for piece in dash_split(
                &points,
                path.closed,
                &options.dash,
                options.dash_offset as f64,
            ) {
                if piece.len() >= 2 {
                    result.push(stroke_open(&piece, half, options));
                }
            }
        } else if path.closed && points.len() >= 3 {
            result.push(offset_chain(&points, -half, true, options));
            let mut inner = offset_chain(&points, half, true, options);
            inner.reverse();
            result.push(inner);
        } else {
            result.push(stroke_open(&points, half, options));
        }
    }
    let result: Vec<Vec<Point2D>> = result
        .into_iter()
        .map(clean_ring)
        .filter(|ring| ring.len() >= 3)
        .collect();
    if result.is_empty() {
        return Err(SceneError::Invalid("描边轮廓为空"));
    }
    Ok(from_rings(&result, true, FillRule::NonZero, None))
}

/// 去掉相邻重复点。
fn clean_ring(ring: Vec<Point2D>) -> Vec<Point2D> {
    let mut out: Vec<Point2D> = Vec::with_capacity(ring.len());
    for point in ring {
        if out.last().is_none_or(|last| !nearly_equal(*last, point)) {
            out.push(point);
        }
    }
    while out.len() > 2 && nearly_equal(out[0], out[out.len() - 1]) {
        out.pop();
    }
    out
}

/// 单位左法向（Y 向下时，正向环的左侧即内侧）。
fn left_normal(a: Point2D, b: Point2D) -> (f64, f64) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let length = (dx * dx + dy * dy).sqrt();
    if length <= 1e-12 {
        return (0.0, 0.0);
    }
    (-dy / length, dx / length)
}

/// 沿法向偏移折线：`distance` 为沿左法向的量（正值往内侧），
/// 顶点处按连接方式补 miter / bevel / round。
fn offset_chain(
    points: &[Point2D],
    distance: f64,
    closed: bool,
    options: &StrokeOptions,
) -> Vec<Point2D> {
    let count = points.len();
    let mut out: Vec<Point2D> = Vec::with_capacity(count + 4);
    for index in 0..count {
        let point = points[index];
        let prev_normal = if index > 0 {
            left_normal(points[index - 1], point)
        } else if closed {
            left_normal(points[count - 1], points[0])
        } else {
            left_normal(points[0], points[1])
        };
        let next_normal = if index + 1 < count {
            left_normal(point, points[index + 1])
        } else if closed {
            left_normal(points[count - 1], points[0])
        } else {
            left_normal(points[count - 2], points[count - 1])
        };
        let offset_prev = Point2D {
            x: point.x + prev_normal.0 * distance,
            y: point.y + prev_normal.1 * distance,
        };
        let offset_next = Point2D {
            x: point.x + next_normal.0 * distance,
            y: point.y + next_normal.1 * distance,
        };
        let first_open_end = !closed && index == 0;
        let last_open_end = !closed && index + 1 == count;
        if first_open_end || last_open_end {
            out.push(if first_open_end {
                offset_next
            } else {
                offset_prev
            });
            continue;
        }
        let cross = prev_normal.0 * next_normal.1 - prev_normal.1 * next_normal.0;
        if cross.abs() <= 1e-9 {
            out.push(offset_prev);
            continue;
        }
        // 拐向 × 偏移侧：< 0 是外拐（两条偏移线张开，需要补角），> 0 是内拐（偏移点自己就重叠）。
        let prev_point = points[prev_index(index, count, closed)];
        let next_point = points[next_index(index, count, closed)];
        let dir_in = (point.x - prev_point.x, point.y - prev_point.y);
        let dir_out = (next_point.x - point.x, next_point.y - point.y);
        let turn = dir_in.0 * dir_out.1 - dir_in.1 * dir_out.0;
        let outer = turn * distance < 0.0;
        match options.style.join {
            JoinStyle::Bevel => {
                out.push(offset_prev);
                out.push(offset_next);
            }
            JoinStyle::Round => {
                out.push(offset_prev);
                if outer {
                    out.extend(arc_between(point, offset_prev, offset_next, distance.abs()));
                }
                out.push(offset_next);
            }
            JoinStyle::Miter => {
                if !outer {
                    // 内拐：两条偏移线在前进方向相交，尖角没有意义，两点都给（重叠由填充规则吃掉）。
                    out.push(offset_prev);
                    out.push(offset_next);
                    continue;
                }
                let miter = line_intersection(offset_prev, dir_in, offset_next, dir_out);
                match miter {
                    Some(vertex) if distance.abs() > 0.0 => {
                        let reach =
                            ((vertex.x - point.x).powi(2) + (vertex.y - point.y).powi(2)).sqrt();
                        if reach / distance.abs() <= options.style.miter_limit as f64 {
                            out.push(vertex);
                        } else {
                            out.push(offset_prev);
                            out.push(offset_next);
                        }
                    }
                    _ => {
                        out.push(offset_prev);
                        out.push(offset_next);
                    }
                }
            }
        }
    }
    out
}

fn prev_index(index: usize, count: usize, closed: bool) -> usize {
    if index == 0 {
        if closed {
            count - 1
        } else {
            0
        }
    } else {
        index - 1
    }
}

fn next_index(index: usize, count: usize, closed: bool) -> usize {
    if index + 1 == count {
        if closed {
            0
        } else {
            count - 1
        }
    } else {
        index + 1
    }
}

fn line_intersection(p1: Point2D, d1: (f64, f64), p2: Point2D, d2: (f64, f64)) -> Option<Point2D> {
    let denominator = d1.0 * d2.1 - d1.1 * d2.0;
    if denominator.abs() <= 1e-12 {
        return None;
    }
    let delta = (p2.x - p1.x, p2.y - p1.y);
    let t = (delta.0 * d2.1 - delta.1 * d2.0) / denominator;
    let candidate = Point2D {
        x: p1.x + d1.0 * t,
        y: p1.y + d1.1 * t,
    };
    // 圆角 / 尖角都只在「往外拐」时需要，往回拐的那个解要点在两点之间，取近的那个。
    Some(candidate)
}

/// 圆心 `center`、从 `from` 到 `to` 的圆弧采样点（不含两端，按短弧走）。
fn arc_between(center: Point2D, from: Point2D, to: Point2D, radius: f64) -> Vec<Point2D> {
    arc_points(center, from, to, radius, false)
}

fn arc_points(
    center: Point2D,
    from: Point2D,
    to: Point2D,
    radius: f64,
    full_ends: bool,
) -> Vec<Point2D> {
    let a0 = (from.y - center.y).atan2(from.x - center.x);
    let a1 = (to.y - center.y).atan2(to.x - center.x);
    let mut delta = a1 - a0;
    while delta > core::f64::consts::PI {
        delta -= core::f64::consts::TAU;
    }
    while delta < -core::f64::consts::PI {
        delta += core::f64::consts::TAU;
    }
    let steps = ((delta.abs() / (core::f64::consts::PI / 8.0)).ceil() as usize).max(1);
    let mut out = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        if !full_ends && (step == 0 || step == steps) {
            continue;
        }
        let angle = a0 + delta * step as f64 / steps as f64;
        out.push(Point2D {
            x: center.x + radius * angle.cos(),
            y: center.y + radius * angle.sin(),
        });
    }
    out
}

/// 开放折线的描边：左侧正走 + 末端帽 + 右侧倒走 + 起端帽，收成一条环。
fn stroke_open(points: &[Point2D], half: f64, options: &StrokeOptions) -> Vec<Point2D> {
    let count = points.len();
    let mut ring: Vec<Point2D> = Vec::new();
    ring.extend(offset_chain(points, half, false, options));

    let end_normal = left_normal(points[count - 2], points[count - 1]);
    let start_normal = left_normal(points[0], points[1]);
    let end_direction = (
        points[count - 1].x - points[count - 2].x,
        points[count - 1].y - points[count - 2].y,
    );
    ring.extend(cap_points(
        points[count - 1],
        end_normal,
        end_direction,
        half,
        options.style.cap,
    ));

    let mut right = offset_chain(points, -half, false, options);
    right.reverse();
    ring.extend(right);

    let start_direction = (points[0].x - points[1].x, points[0].y - points[1].y);
    ring.extend(cap_points(
        points[0],
        start_normal,
        start_direction,
        half,
        options.style.cap,
    ));
    ring
}

/// 端点帽：从左侧偏移点绕过端点回到右侧偏移点（不含两端）。
fn cap_points(
    center: Point2D,
    normal: (f64, f64),
    outward: (f64, f64),
    half: f64,
    cap: CapStyle,
) -> Vec<Point2D> {
    let left = Point2D {
        x: center.x + normal.0 * half,
        y: center.y + normal.1 * half,
    };
    let right = Point2D {
        x: center.x - normal.0 * half,
        y: center.y - normal.1 * half,
    };
    let length = (outward.0 * outward.0 + outward.1 * outward.1).sqrt();
    if length <= 1e-12 {
        return Vec::new();
    }
    let unit = (outward.0 / length, outward.1 / length);
    match cap {
        CapStyle::Butt => Vec::new(),
        CapStyle::Square => vec![
            Point2D {
                x: left.x + unit.0 * half,
                y: left.y + unit.1 * half,
            },
            Point2D {
                x: right.x + unit.0 * half,
                y: right.y + unit.1 * half,
            },
        ],
        CapStyle::Round => {
            // 取绕到「外法向」那一侧的半圆。
            let mut best: Vec<Point2D> = Vec::new();
            let mut best_score = f64::NEG_INFINITY;
            for sign in [1.0_f64, -1.0] {
                let points = arc_half(center, left, right, half, sign);
                let middle = points[points.len() / 2];
                let score = (middle.x - center.x) * unit.0 + (middle.y - center.y) * unit.1;
                if score > best_score {
                    best_score = score;
                    best = points;
                }
            }
            best
        }
    }
}

/// 半圆弧（不含两端），`sign` 决定绕行方向。
fn arc_half(center: Point2D, from: Point2D, to: Point2D, radius: f64, sign: f64) -> Vec<Point2D> {
    let a0 = (from.y - center.y).atan2(from.x - center.x);
    let steps = STROKE_STEPS.max(4);
    let mut out = Vec::with_capacity(steps);
    for step in 1..steps {
        let angle = a0 + sign * core::f64::consts::PI * step as f64 / steps as f64;
        out.push(Point2D {
            x: center.x + radius * angle.cos(),
            y: center.y + radius * angle.sin(),
        });
    }
    let _ = to;
    out
}

/// 按虚线段把折线切成若干段（`[画, 空, …]` 循环，闭合折线按整圈走）。
///
/// `offset` 是相位：先对周期取模，再在图案里推进到该处起笔——
/// `offset == 0` 时与「从第一个画段起笔」逐位一致。闭合折线沿整圈推进后
/// 尾件的起点与首件之间会自然形成一段空档，符合「一圈即一周期」的直觉。
fn dash_split(points: &[Point2D], closed: bool, dash: &[f32], offset: f64) -> Vec<Vec<Point2D>> {
    let pattern: Vec<f64> = dash.iter().map(|len| *len as f64).collect();
    if pattern.is_empty() {
        return vec![points.to_vec()];
    }
    let period: f64 = pattern.iter().filter(|len| **len > 0.0).sum();
    if period <= 0.0 {
        return vec![points.to_vec()];
    }
    let mut pieces: Vec<Vec<Point2D>> = Vec::new();
    let mut current: Vec<Point2D> = Vec::new();
    let mut pattern_index = 0usize;
    let mut remaining = pattern[0];
    // 相位推进：最多绕两圈（零长段全是 0 时也要能退出）。
    let mut phase = offset.rem_euclid(period);
    let mut guard = 0usize;
    while phase > 0.0 && guard < pattern.len() * 2 + 2 {
        let length = pattern[pattern_index];
        if phase < length {
            remaining = length - phase;
            break;
        }
        phase -= length;
        pattern_index = (pattern_index + 1) % pattern.len();
        remaining = pattern[pattern_index];
        guard += 1;
    }
    let mut pen_down = pattern_index % 2 == 0;
    let total = points.len();
    if pen_down {
        current.push(points[0]);
    }

    let mut walk = |from: Point2D, to: Point2D, current: &mut Vec<Point2D>| {
        let mut start = from;
        loop {
            if remaining <= 0.0 {
                pattern_index = (pattern_index + 1) % pattern.len();
                remaining = pattern[pattern_index];
                pen_down = pattern_index % 2 == 0;
                if pen_down {
                    current.push(start);
                } else if current.len() >= 2 {
                    pieces.push(core::mem::take(current));
                } else {
                    current.clear();
                }
                continue;
            }
            let dx = to.x - start.x;
            let dy = to.y - start.y;
            let length = (dx * dx + dy * dy).sqrt();
            if length <= 1e-12 {
                return;
            }
            if length <= remaining {
                remaining -= length;
                if pen_down {
                    current.push(to);
                }
                return;
            }
            let t = remaining / length;
            let cut = Point2D {
                x: start.x + dx * t,
                y: start.y + dy * t,
            };
            if pen_down {
                current.push(cut);
            }
            start = cut;
            remaining = 0.0;
        }
    };

    for index in 0..total.saturating_sub(1) {
        walk(points[index], points[index + 1], &mut current);
    }
    if closed && total >= 3 {
        walk(points[total - 1], points[0], &mut current);
    }
    if current.len() >= 2 {
        pieces.push(current);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point2D;
    use geom23_contracts::curve::{CapStyle, FillRule, JoinStyle, Segment};

    fn line_path() -> PathDesc {
        PathDesc {
            segments: vec![Segment::Line {
                a: Point2D { x: 0.0, y: 0.0 },
                b: Point2D { x: 10.0, y: 0.0 },
            }],
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    fn empty_path() -> PathDesc {
        PathDesc {
            segments: Vec::new(),
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    #[test]
    fn offset_follows_alignment() {
        let mut options = StrokeOptions::solid(4.0);
        assert!((options.offset() - 2.0).abs() < 1e-6);
        options = options.with_align(StrokeAlign::Inside);
        assert!((options.offset() - 4.0).abs() < 1e-6);
        options = options.with_align(StrokeAlign::Outside);
        assert!((options.offset() - 4.0).abs() < 1e-6);
    }

    #[test]
    fn dash_period_sums_positive_segments() {
        let options = StrokeOptions::solid(1.0).with_dash(vec![4.0, 2.0, 0.0]);
        assert!(options.is_dashed());
        assert!((options.dash_period() - 6.0).abs() < 1e-6);
        assert!(!StrokeOptions::solid(1.0).is_dashed());
    }

    #[test]
    fn validate_rejects_bad_numbers() {
        let zero_width = StrokeOptions::solid(0.0);
        assert!(matches!(
            zero_width.validate(),
            Err(SceneError::Invalid("描边线宽必须为正"))
        ));

        let mut small_miter = StrokeOptions::solid(1.0);
        small_miter.style.cap = CapStyle::Round;
        small_miter.style.join = JoinStyle::Miter;
        small_miter.style.miter_limit = 0.5;
        assert!(small_miter.validate().is_err());

        let empty_dash = StrokeOptions::solid(1.0).with_dash(vec![0.0]);
        assert!(empty_dash.validate().is_err());
        assert!(StrokeOptions::solid(1.0).validate().is_ok());
    }

    fn square_path(size: f64) -> PathDesc {
        let a = Point2D { x: 0.0, y: 0.0 };
        let b = Point2D { x: size, y: 0.0 };
        let c = Point2D { x: size, y: size };
        let d = Point2D { x: 0.0, y: size };
        PathDesc {
            segments: vec![
                Segment::Line { a, b },
                Segment::Line { a: b, b: c },
                Segment::Line { a: c, b: d },
                Segment::Line { a: d, b: a },
            ],
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    fn hit(path: &PathDesc, x: f64, y: f64) -> bool {
        let rings = crate::rings::rings(path, 8);
        crate::rings::inside(Point2D { x, y }, &rings, FillRule::NonZero)
    }

    fn area(path: &PathDesc) -> f64 {
        crate::rings::total_area(&crate::rings::rings(path, 8))
    }

    fn outline_path(path: &PathDesc, options: &StrokeOptions) -> PathDesc {
        outline(path, options).expect("描边轮廓")
    }

    #[test]
    fn center_stroke_of_a_line_is_a_band() {
        let outline = outline(&line_path(), &StrokeOptions::solid(2.0)).expect("描边");
        assert!((area(&outline) - 20.0).abs() < 0.5, "10 × 2 的带");
        assert!(hit(&outline, 5.0, 0.5), "带内");
        assert!(hit(&outline, 5.0, -0.5), "带内（两侧对称）");
        assert!(!hit(&outline, 5.0, 1.5), "带宽就是线宽");
        assert!(!hit(&outline, 10.5, 0.0), "butt 端不越过端点");
    }

    #[test]
    fn square_cap_and_round_cap_extend_beyond_the_end() {
        let mut options = StrokeOptions::solid(2.0);
        options.style.cap = CapStyle::Square;
        let squared = outline(&line_path(), &options).expect("方帽");
        assert!(hit(&squared, 10.5, 0.0), "方帽外延半个线宽");
        assert!(!hit(&squared, 11.5, 0.0));

        options.style.cap = CapStyle::Round;
        let rounded = outline(&line_path(), &options).expect("圆帽");
        assert!(hit(&rounded, 10.7, 0.0), "圆帽在半径内");
        assert!(!hit(&rounded, 11.2, 0.0), "圆帽在半径外");
        assert!(!hit(&rounded, 10.7, 0.9), "圆帽是弧不是方块");
    }

    #[test]
    fn closed_square_stroke_leaves_a_hole() {
        let outline = outline(&square_path(10.0), &StrokeOptions::solid(2.0)).expect("描边");
        assert_eq!(crate::rings::rings(&outline, 8).len(), 2, "外环 + 内环");
        assert!(hit(&outline, 0.5, 5.0), "骑在边上");
        assert!(hit(&outline, -0.9, 5.0), "居中描边内外各半");
        assert!(!hit(&outline, 1.5, 5.0), "内侧不超过半宽");
        assert!(!hit(&outline, 5.0, 5.0), "中间是洞");
    }

    #[test]
    fn alignment_moves_the_band_to_one_side() {
        let inside = outline(
            &square_path(10.0),
            &StrokeOptions::solid(2.0).with_align(StrokeAlign::Inside),
        )
        .expect("内描边");
        assert!(hit(&inside, 0.9, 5.0));
        assert!(!hit(&inside, -0.1, 5.0), "内描边不越出路径");
        assert!(!hit(&inside, 2.5, 5.0));

        let outside = outline(
            &square_path(10.0),
            &StrokeOptions::solid(2.0).with_align(StrokeAlign::Outside),
        )
        .expect("外描边");
        assert!(hit(&outside, -0.9, 5.0));
        assert!(!hit(&outside, 0.5, 5.0), "外描边全在路径外");
        assert!(!hit(&outside, -2.5, 5.0));
    }

    #[test]
    fn dashed_stroke_splits_into_separate_pieces() {
        let options = StrokeOptions::solid(2.0).with_dash(vec![2.0, 2.0]);
        let outline = outline(&line_path(), &options).expect("虚线");
        assert_eq!(
            crate::rings::rings(&outline, 8).len(),
            3,
            "[0,2] [4,6] [8,10]"
        );
        assert!(hit(&outline, 1.0, 0.0));
        assert!(!hit(&outline, 3.0, 0.0), "空档处没有描边");
        assert!(hit(&outline, 9.0, 0.0));
    }

    #[test]
    fn dash_offset_zero_keeps_the_old_pattern() {
        let plain = StrokeOptions::solid(2.0).with_dash(vec![2.0, 2.0]);
        let explicit = plain.clone().with_dash_offset(0.0);
        assert_eq!(plain.dash_offset, 0.0);
        let a = outline(&line_path(), &plain).expect("无相位");
        let b = outline(&line_path(), &explicit).expect("相位 0");
        assert_eq!(a, b, "offset = 0 必须与无相位逐位一致");
    }

    #[test]
    fn dash_offset_shifts_the_pattern_by_a_phase() {
        // 周期 4；相位 2 让起点落进空档：画段变成 [2,4] [6,8]。
        let options = StrokeOptions::solid(2.0)
            .with_dash(vec![2.0, 2.0])
            .with_dash_offset(2.0);
        let outline = outline(&line_path(), &options).expect("相位虚线");
        assert_eq!(crate::rings::rings(&outline, 8).len(), 2, "[2,4] [6,8]");
        assert!(!hit(&outline, 1.0, 0.0), "起点成了空档");
        assert!(hit(&outline, 3.0, 0.0), "原空档处成了画段");
        assert!(!hit(&outline, 5.0, 0.0));

        // 相位按周期取模：6 ≡ 2。
        let wrapped = StrokeOptions::solid(2.0)
            .with_dash(vec![2.0, 2.0])
            .with_dash_offset(6.0);
        assert_eq!(
            outline,
            outline_path(&line_path(), &wrapped),
            "相位 6 与相位 2 等价"
        );
        // 负相位走 rem_euclid：-2 ≡ 2。
        let negative = StrokeOptions::solid(2.0)
            .with_dash(vec![2.0, 2.0])
            .with_dash_offset(-2.0);
        assert_eq!(outline, outline_path(&line_path(), &negative));
    }

    #[test]
    fn closed_dash_offset_keeps_one_full_turn() {
        // 闭合方框周长 40，周期 4 → 恰好 10 个周期；相位 0 与相位 4 等价。
        let base = StrokeOptions::solid(1.0).with_dash(vec![2.0, 2.0]);
        let shifted = base.clone().with_dash_offset(4.0);
        let a = outline_path(&square_path(10.0), &base);
        let b = outline_path(&square_path(10.0), &shifted);
        assert_eq!(a, b, "整周期平移回到自身");
        let far = outline(&square_path(10.0), &base).expect("闭合虚线可出轮廓");
        assert!(
            crate::rings::rings(&far, 8).len() >= 10,
            "闭合一圈应切出多段"
        );
    }

    #[test]
    fn dash_offset_must_be_finite() {
        assert!(StrokeOptions::solid(1.0)
            .with_dash(vec![2.0, 2.0])
            .with_dash_offset(f32::NAN)
            .validate()
            .is_err());
        assert!(StrokeOptions::solid(1.0)
            .with_dash(vec![2.0, 2.0])
            .with_dash_offset(f32::INFINITY)
            .validate()
            .is_err());
        assert!(StrokeOptions::solid(1.0)
            .with_dash(vec![2.0, 2.0])
            .with_dash_offset(-3.5)
            .validate()
            .is_ok());
    }

    #[test]
    fn miter_reaches_farther_than_bevel() {
        let sharp = PathDesc {
            segments: vec![
                Segment::Line {
                    a: Point2D { x: 0.0, y: 0.0 },
                    b: Point2D { x: 10.0, y: 0.0 },
                },
                Segment::Line {
                    a: Point2D { x: 10.0, y: 0.0 },
                    b: Point2D { x: 0.0, y: 1.0 },
                },
            ],
            closed: false,
            fill: FillRule::NonZero,
            stroke: None,
        };
        let mut miter = StrokeOptions::solid(2.0);
        miter.style.join = JoinStyle::Miter;
        miter.style.miter_limit = 50.0;
        let mut bevel = miter.clone();
        bevel.style.join = JoinStyle::Bevel;
        let miter_area = area(&outline(&sharp, &miter).expect("尖角"));
        let bevel_area = area(&outline(&sharp, &bevel).expect("斜接"));
        assert!(
            miter_area > bevel_area,
            "miter {miter_area} 应大于 bevel {bevel_area}"
        );
    }

    #[test]
    fn open_path_rejects_inside_and_outside_alignment() {
        let result = outline(
            &line_path(),
            &StrokeOptions::solid(2.0).with_align(StrokeAlign::Inside),
        );
        assert!(matches!(result, Err(SceneError::Invalid(_))));

        let empty = outline(&empty_path(), &StrokeOptions::solid(1.0));
        assert!(matches!(empty, Err(SceneError::Invalid(_))));
        let zero = outline(&line_path(), &StrokeOptions::solid(0.0));
        assert!(matches!(zero, Err(SceneError::Invalid(_))));
    }
}
