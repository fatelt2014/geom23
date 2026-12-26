//! geom23 SDK 的 **2D 几何内核**：路径模型 / 图元 / 圆弧与样条 / 渐变档位的唯一真值。
//!
//! # 为什么有这个库
//!
//! `2D图形生成器.md` 与 `svg.md` 都各自需要「矩形 / 圆 / 椭圆 / 多边形 / 圆弧转三次 /
//! Catmull-Rom / B 样条 / 路径指令串」这些**纯几何**能力，早先在
//! `03_engine/01_generation/2d`（product）与 `l1_geom23_svg`（格式前端）各存一份，
//! 违反「一个名词一处定义」。本库把它们收成一份：product 与 `geom23_svg` 都依赖本库，
//! 自己不再留第二份公式。
//!
//! # 边界
//!
//! - 只做**几何**：不持样式（`Paint` / `Effect`）、不持图层、不碰像素与字体。
//! - 单位与坐标系照契约：`Point2D`（Y 向下）、`AffineTransform`（行向量左乘）、
//!   路径段复用契约 `curve::Segment`，填充规则复用 `curve::FillRule`。
//! - 圆转三次贝塞尔的 `KAPPA`、弧分段、样条差分表都在本库定义一次。
//! - 环形 / 扇形 / 弓形（[`arc_shape`]，`donut` 为单轮廓 keyhole 造洞）与渐变档位
//!   （[`gradient`]：`GradientStop` + `normalize_stops` / `check_stops` / `sample_stops`）
//!   同样只有这一份：product 与 `geom23_svg` 一律再导出，不自留同类实现。
//! - 只做本层几何模型与构造：弧长 / 布尔 / 描边 / 包围盒等场景求值归 `geom23_scene2d`，
//!   本库不向上依赖场景层，也不在层内重复实现。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;
#[path = "01_math/01_vec.rs"]
pub mod vec2;
#[path = "01_math/02_fit.rs"]
pub mod fit;

#[path = "02_path/02_arc.rs"]
pub mod arc;
#[path = "02_path/04_bezier.rs"]
pub mod bezier;
#[path = "02_path/01_path.rs"]
pub mod path;
#[path = "02_path/03_spline.rs"]
pub mod spline;

#[path = "03_shape/01_basic.rs"]
pub mod basic;
#[path = "03_shape/02_conic.rs"]
pub mod conic;
#[path = "03_shape/03_poly.rs"]
pub mod poly;
#[path = "03_shape/04_arc_shape.rs"]
pub mod arc_shape;
#[path = "03_shape/05_grid.rs"]
pub mod grid;
#[path = "03_shape/06_handle.rs"]
pub mod handle;
#[path = "03_shape/07_spatial.rs"]
pub mod spatial;

#[path = "04_gradient/01_stops.rs"]
pub mod gradient;

pub use arc::{Arc, Cubic};
pub use arc_shape::{chord_shape, donut, sector};
pub use error::{Geom2dError, Geom2dResult};
pub use gradient::{check_stops, normalize_stops, sample_stops, GradientStop};
pub use path::{Path, SubPath};

/// 三次贝塞尔逼近四分之一圆的控制点系数：`4/3 · tan(π/8)`。
///
/// 全仓只在这里定义一次（product 侧不再自留常量）。
pub const KAPPA: f64 = 0.552_284_749_830_793_4;
