//! 可视化契约（Provisional）。
//!
//! 图表侧的比例尺、编码通道与数据流类型：`l4_geom23_plot` 的 `ScaleEvaluator` 实现
//! [`ScaleMap`]，产品线 crate 之间互不依赖、只认这里的类型；`l1_geom23_num` 的统计结果经
//! [`crate::data_table`] 表达，不引入新的数据容器。

use crate::data_table::DataTableDesc;

/// 比例尺种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleKind {
    /// 线性。
    Linear,
    /// 对数（domain 必须全正）。
    Log,
    /// 时间（秒，§2.5）。
    Time,
    /// 分带（离散取值映射到等宽带）。
    Band,
    /// 点（离散取值映射到单点）。
    Point,
}

/// 一条比例尺：`domain`（数据）→ `range`（像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// 种类。
    pub kind: ScaleKind,
    /// 数据域，`(min, max)`。
    pub domain: (f64, f64),
    /// 像素域，`(min, max)`；Y 方向按 §2.6 画布口径由调用方反序给出。
    pub range: (f64, f64),
    /// 是否截断越界值。
    pub clamp: bool,
}

/// 视觉编码通道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodingChannel {
    /// 横轴位置。
    X,
    /// 纵轴位置。
    Y,
    /// 颜色。
    Color,
    /// 大小。
    Size,
    /// 形状。
    Shape,
    /// 透明度。
    Opacity,
    /// 文本标注。
    Text,
}

/// 一条编码：某列 → 某个视觉通道。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Encoding {
    /// 通道。
    pub channel: EncodingChannel,
    /// 数据表列下标。
    pub field: u32,
    /// 该通道使用的比例尺；`None` 表示原值直用。
    pub scale: Option<Scale>,
    /// 是否在图例中展示。
    pub legend: bool,
}

/// 数据流变换种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformKind {
    /// 聚合（分组求和 / 均值）。
    Aggregate,
    /// 分箱。
    Bin,
    /// 排序。
    Sort,
    /// 截断前 N 条。
    Limit,
    /// 过滤。
    Filter,
}

/// 一条数据流：源表 + 变换链，按顺序执行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFlow {
    /// 源表结构。
    pub table: DataTableDesc,
    /// 变换链。
    pub transforms: Vec<TransformKind>,
}

/// 比例尺求值：实现方在 `geom23_plot::scale::ScaleEvaluator`，调用方不自己算。
pub trait ScaleMap {
    /// 数据值 → 像素。
    fn map(&self, value: f64) -> f64;

    /// 像素 → 数据值。
    fn invert(&self, pixel: f64) -> f64;
}
