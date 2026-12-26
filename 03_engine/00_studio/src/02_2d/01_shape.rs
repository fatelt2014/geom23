// 代码风格鸿蒙化
//! 二维图形生成器：`Shapes.star / rect / circle / polygon / line` 产出声明式 [`Shape`]；
//! 图形参数（几何 / 描边 / 画色 / 填充 / 时间码采样）全在值里，不碰显示树与像素。
//! 落到 `geom23_scene2d::Scene` 的唯一实现见 `crate::backdrop`。

use geom23_contracts::curve::FillRule;
use geom23_contracts::space::AffineTransform;

use crate::style::{Paint, Stroke, Vec2};

/// 星形内外半径比与首顶点朝向归 `geom23_geom2d::poly`（全仓只此一份），这里原样再导出，
/// 供案例声明与 `04_backdrop` 的几何落盘共用。
pub use geom23_geom2d::poly::{FIRST_VERTEX_UP, STAR_INNER_RATIO};

/// 图形几何（设计稿坐标）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Geometry {
    /// 五角星：中心 + 外半径（内半径 = 外半径 × [`STAR_INNER_RATIO`]，首尖朝上）。
    Star {
        /// 中心。
        center: Vec2,
        /// 外半径。
        radius: f64,
    },
    /// 圆角矩形：左上角 + 宽高 + 圆角半径。
    Rect {
        /// 左上角横坐标。
        x: f64,
        /// 左上角纵坐标。
        y: f64,
        /// 宽。
        width: f64,
        /// 高。
        height: f64,
        /// 圆角半径（0 = 直角）。
        corner_radius: f64,
    },
    /// 圆：圆心 + 半径。
    Circle {
        /// 圆心。
        center: Vec2,
        /// 半径。
        radius: f64,
    },
    /// 圆角正多边形：中心 + 外接圆半径 + 边数 + 圆角半径（首顶点朝上）。
    Polygon {
        /// 中心。
        center: Vec2,
        /// 外接圆半径。
        radius: f64,
        /// 边数（≥ 3）。
        sides: usize,
        /// 圆角半径（0 = 尖角）。
        corner_radius: f64,
    },
    /// 直线：起止点。
    Line {
        /// 起点。
        from: Vec2,
        /// 终点。
        to: Vec2,
    },
}

impl Geometry {
    /// 旋转中心（矩形取中心、直线取中点、其余取自身中心）。
    #[must_use]
    pub fn center(&self) -> Vec2 {
        match *self {
            Self::Star { center, .. }
            | Self::Circle { center, .. }
            | Self::Polygon { center, .. } => center,
            Self::Rect {
                x,
                y,
                width,
                height,
                ..
            } => Vec2::new(x + width * 0.5, y + height * 0.5),
            Self::Line { from, to } => Vec2::new((from.x + to.x) * 0.5, (from.y + to.y) * 0.5),
        }
    }
}

/// 一条时间码采样轨道：帧号 → 数值（USD `timeSamples` 口径：先采样、后插值）。
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    /// 采样时刻（舞台帧号，24 fps 下 120 帧 = 5 秒）。
    pub times: Vec<f64>,
    /// 采样值（角度为度、位移为设计稿单位）。
    pub values: Vec<f64>,
}

impl Samples {
    /// 两列按短的一列截断对齐。
    #[must_use]
    fn zip(times: &[f64], values: &[f64]) -> Self {
        let count = times.len().min(values.len());
        Self {
            times: times[..count].to_vec(),
            values: values[..count].to_vec(),
        }
    }
}

/// 图形的时间码采样动画（V2 `ShapeEdit`：`star.edit.rotate_samples(..)` / `translate_y_samples(..)`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeEdit {
    /// 绕图形中心旋转的采样轨道（度，顺时针为正）。
    pub rotate: Option<Samples>,
    /// 纵向位移的采样轨道（设计稿单位，正向下）。
    pub translate_y: Option<Samples>,
}

impl ShapeEdit {
    /// 写旋转采样：`times` 帧号、`degrees` 旋转角（度）；两列等长，不等长按短的一列截断。
    pub fn rotate_samples(&mut self, times: &[f64], degrees: &[f64]) -> &mut Self {
        self.rotate = Some(Samples::zip(times, degrees));
        self
    }

    /// 写纵向位移采样：`times` 帧号、`offsets` 位移（设计稿单位，正向下）。
    pub fn translate_y_samples(&mut self, times: &[f64], offsets: &[f64]) -> &mut Self {
        self.translate_y = Some(Samples::zip(times, offsets));
        self
    }
}

/// 一张二维图形（声明值）：几何 + 描边 + 画色 + 填充 + 采样动画。
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// 几何。
    pub geometry: Geometry,
    /// 描边参数。
    pub stroke: Stroke,
    /// 描边画色（V2 `Shapes.*(.., stroke, paint)` 的 `paint`）。
    pub paint: Paint,
    /// 填充（先填充后描边；`None` 只描边）。
    pub fill: Option<(Paint, FillRule)>,
    /// 时间码采样动画。
    pub edit: ShapeEdit,
    /// 通用二维仿射（参数化几何表达不了的非等比拉伸 / 旋转 / 错切都折在这里；`None` = 单位阵）。
    ///
    /// 落图时写进节点变换（先动画、后本变换），命中 / 包围框共用同一条仿射
    /// （`02_2d/05_interaction2d` 把手拉伸改的就是它，星 / 圆 / 多边形也能逐轴精确缩放）。
    pub transform: Option<AffineTransform>,
}

impl Shape {
    /// 加填充（`paint` + 填充规则），消费自身便于链式声明：
    /// `.filled(Paint::from_hex(0x2255CC), FillRule::NonZero)`。
    #[must_use]
    pub fn filled(mut self, paint: Paint, rule: FillRule) -> Self {
        self.fill = Some((paint, rule));
        self
    }

    /// 设通用仿射（`None` 清回单位阵）；落图与命中 / 包围框共用。
    #[must_use]
    pub fn transformed(mut self, transform: Option<AffineTransform>) -> Self {
        self.transform = transform;
        self
    }
}

/// 二维图形生成器（V2 `Shapes` 同名同参，方法名按 V3 风格蛇形）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Shapes;

impl Shapes {
    /// 五角星（首尖朝上、内半径 = 外半径 × [`STAR_INNER_RATIO`]）。
    #[must_use]
    pub fn star(&self, center: Vec2, radius: f64, stroke: Stroke, paint: Paint) -> Shape {
        Shape {
            geometry: Geometry::Star { center, radius },
            stroke,
            paint,
            fill: None,
            edit: ShapeEdit::default(),
            transform: None,
        }
    }

    /// 圆角矩形（`x, y` 是左上角）。
    // 声明口与 V2 `Shapes.rect(x, y, width, height, corner_radius, stroke, paint)` 逐参同形：
    // 参数多但都是案例侧直接读的几何量，不合并成配置结构（合并反而偏离 V2 声明写法）。
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn rect(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        corner_radius: f64,
        stroke: Stroke,
        paint: Paint,
    ) -> Shape {
        Shape {
            geometry: Geometry::Rect {
                x,
                y,
                width,
                height,
                corner_radius,
            },
            stroke,
            paint,
            fill: None,
            edit: ShapeEdit::default(),
            transform: None,
        }
    }

    /// 圆。
    #[must_use]
    pub fn circle(&self, center: Vec2, radius: f64, stroke: Stroke, paint: Paint) -> Shape {
        Shape {
            geometry: Geometry::Circle { center, radius },
            stroke,
            paint,
            fill: None,
            edit: ShapeEdit::default(),
            transform: None,
        }
    }

    /// 圆角正多边形（`sides` 边、外接圆半径 `radius`、圆角 `corner_radius`、首顶点朝上）。
    #[must_use]
    pub fn polygon(
        &self,
        center: Vec2,
        radius: f64,
        sides: usize,
        corner_radius: f64,
        stroke: Stroke,
        paint: Paint,
    ) -> Shape {
        Shape {
            geometry: Geometry::Polygon {
                center,
                radius,
                sides,
                corner_radius,
            },
            stroke,
            paint,
            fill: None,
            edit: ShapeEdit::default(),
            transform: None,
        }
    }

    /// 直线（`from` → `to`）。
    #[must_use]
    pub fn line(&self, from: Vec2, to: Vec2, stroke: Stroke, paint: Paint) -> Shape {
        Shape {
            geometry: Geometry::Line { from, to },
            stroke,
            paint,
            fill: None,
            edit: ShapeEdit::default(),
            transform: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_carry_geometry_stroke_and_paint() {
        let star = Shapes.star(
            Vec2::new(10.0, 20.0),
            70.0,
            Stroke::new(6.0),
            Paint::from_hex(0xFF_D2_4A),
        );
        assert_eq!(
            star.geometry,
            Geometry::Star {
                center: Vec2::new(10.0, 20.0),
                radius: 70.0
            }
        );
        assert!(star.fill.is_none());
        assert_eq!(star.geometry.center(), Vec2::new(10.0, 20.0));
    }

    #[test]
    fn filled_sets_paint_and_rule() {
        let rect = Shapes
            .rect(0.0, 0.0, 130.0, 80.0, 16.0, Stroke::new(3.0), Paint::WHITE)
            .filled(Paint::from_hex(0x22_55_CC), FillRule::NonZero);
        let (paint, rule) = rect.fill.expect("填充已设置");
        assert_eq!(paint, Paint::from_hex(0x22_55_CC));
        assert_eq!(rule, FillRule::NonZero);
        assert_eq!(rect.geometry.center(), Vec2::new(65.0, 40.0));
    }

    #[test]
    fn samples_truncate_to_the_shorter_column() {
        let mut edit = ShapeEdit::default();
        edit.rotate_samples(&[0.0, 30.0, 60.0], &[0.0, 90.0]);
        let samples = edit.rotate.expect("旋转采样");
        assert_eq!(samples.times, vec![0.0, 30.0]);
        assert_eq!(samples.values, vec![0.0, 90.0]);
        assert!(edit.translate_y.is_none());
    }
}
