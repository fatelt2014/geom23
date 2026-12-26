// 代码风格鸿蒙化
// USD 未涉及：数据绘图展示只把 `geom23_plot` 的图表声明光栅化上屏，不碰 USD 场景。
//! 数据绘图展示（引擎侧封装，案例侧只写声明）：[`ChartShow`] → [`ChartCase`] → [`ChartView`]。
//!
//! 案例只交声明（[`ChartShow::new`] / [`ChartCase::new`] / [`ChartView::new`]，图表用 `geom23_plot` 的
//! `Chart` 值），开窗 / 输入 / 光栅化 / 上屏 / 读数 / 导出全在这里：
//!
//! - **运行时**：按客户区物理像素 `Chart::render_sized` 重排 → 光栅化（形状走 `geom23_scene2d::paint`
//!   抗锯齿填充、折线走 `geom23_scene2d::stroke::outline` 转轮廓、文字走 `geom23_text` 排版 +
//!   `GlyphAtlas` 字形图集）→ 底部 28 px 状态条 → `PresentBridge` 上屏；
//! - **键位**：`1..=9` / `[` `]` 切案例；`空格` / `←` `→` 轮换当前案例的视图（图表类型 / 坐标轴变体）；
//!   `E` 导出当前视图 SVG（保留缩放 / 平移 / 图例显隐状态）；`Esc` 关窗；启用读数的视图鼠标悬停显示最近数据点 `(x, y)`；
//! - **二维交互**（单图与综合图每个二维面板都支持）：滚轮以指针为锚缩放当前坐标区（连续轴；双纵轴左右同步），
//!   鼠标按住拖动平移当前坐标区，点击图例色块显示 / 隐藏该条曲线（至少保留一条可见）；交互只改运行时副本，
//!   声明本身不变（切视图 / 切案例后状态独立保存）；
//! - **环境变量**：`GEOM23_FRAMES=N` 画满 N 帧关窗、`GEOM23_SNAPSHOT=<路径>` 退出时落最后一帧 PNG、
//!   `GEOM23_CHART_CASE=1..N` 指定起始案例、`GEOM23_STEP_LOG=1` 逐帧向 stderr 打步骤耗时行
//!   （交 `04_tools/05_step_log --file` 聚合）、`GEOM23_FRAME_PORT=<端口>` 每帧上屏后发一个 UDP 帧标记
//!   （交 `04_tools/04_perf_monitor --port` 统计 FPS / 帧耗时）；
//! - **导出**：声明 `.export(目录)` 时开窗后把每个视图导出为 `<目录>/<file>.svg`（文件名取
//!   `ChartView::file`，未给则 `案例号_视图号`），并在同目录写纯文本耗时日志
//!   `charts_export_log.txt`（逐视图「渲染 + 序列化 + 落盘」耗时 ms、每个案例小计、合计；
//!   `E` 单视图导出时把该视图耗时追加到日志末尾）。
//!
//! 公开再导出 `geom23_plot` 的声明用类型：案例只需依赖 `geom23_studio`，不直接吃 SDK。

#[path = "01_decl.rs"]
pub mod decl;

#[path = "02_paint.rs"]
mod paint;

#[path = "03_runtime.rs"]
mod runtime;

#[path = "04_composite.rs"]
mod composite;

pub use decl::{
    ChartCase, ChartShow, ChartView, ChartViewContent, CompositeFigure, CompositePanel, Curve3d,
};
pub(crate) use runtime::ChartsRuntime;

/// 是否逐帧向 stderr 打原始步骤耗时行（`GEOM23_STEP_LOG=1` / `true` / `on`，
/// 交 `03_engine/00_studio/04_tools/05_step_log` 聚合出每步中位数）。
pub(crate) fn step_log_enabled() -> bool {
    std::env::var("GEOM23_STEP_LOG").ok().is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on"
        )
    })
}

/// 打一条步骤耗时原始行 `step_log<TAB>名字<TAB>毫秒<TAB>ok`（与 Runtime2d / Runtime3d 同格式）；
/// 没开 `GEOM23_STEP_LOG` 时静默。
pub(crate) fn emit_step(name: &str, ms: f64) {
    if step_log_enabled() {
        eprintln!("step_log\t{name}\t{ms:.3}\tok");
    }
}

pub use geom23_plot::{
    Annotation, AxisSide, AxisSpec, Chart, ChartOptions, ChartScene, Color4, DataReadout, Figure,
    FigureOptions, FigureScene, LineStyle, Marker, PlotError, PlotResult, Point2D, Rect2D,
    ScaleKind, SeriesBinding, SeriesData, SeriesKind, SeriesSpec, Shape, TextAnchor, TextBaseline,
    Theme, srgb_hex,
};
