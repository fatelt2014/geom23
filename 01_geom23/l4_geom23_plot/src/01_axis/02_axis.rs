//! 坐标轴：轴声明 [`AxisSpec`] 与解析后的轴 [`Axis`]。
//!
//! 轴把「数据域 → 像素域」交给本层 [`crate::scale::ScaleEvaluator`]，本模块只做三件事：
//!
//! 1. 定数据域：调用方指定，或由数据自动求并（线性 / 时间再对齐到刻度端点）；
//! 2. 按轴种类生成刻度：线性 / 时间为 1/2/5×10ⁿ 等距（[`nice_ticks`]），对数为
//!    1/2/5×10ⁿ 或十进位（[`log_ticks`]），分带 / 点每格一根；
//! 3. 固定 `clamp = true`：轴上的值不外推，越界夹到绘图区端点（与契约 `Scale.clamp` 一致）。

use std::cmp::Ordering;

use geom23_contracts::viz::{Scale, ScaleKind, ScaleMap};

use crate::error::{PlotError, Result};
use crate::scale::ScaleEvaluator;
use crate::ticks::{format_tick, log_ticks, nice_ticks, nice_ticks_within, TickSet};

/// 轴声明：调用方对一根轴的描述（种类、数据域、标题、目标刻度数、分类标签）。
#[derive(Clone, Debug, PartialEq)]
pub struct AxisSpec {
    /// 比例尺种类（契约 `ScaleKind`）。
    pub kind: ScaleKind,
    /// 数据域 `(min, max)`；`None` 表示由数据自动求并（线性 / 时间对齐到刻度端点）。
    pub domain: Option<(f64, f64)>,
    /// 轴标题（画在轴旁）。
    pub title: Option<String>,
    /// 目标刻度条数（`2..=100`；分带 / 点轴每格一根，不受此值影响）。
    pub target_ticks: usize,
    /// 自动数据域是否包含 0（只对线性 / 时间轴生效；柱 / 面积系列的 Y 自动域另行包含 0）。
    pub include_zero: bool,
    /// 分带 / 点轴的分类标签（`None` 用数字 0、1、2…）。
    pub categories: Option<Vec<String>>,
}

impl AxisSpec {
    /// 按比例尺种类起一份轴声明（自动数据域、无标题、目标 6 条刻度）。
    #[must_use]
    pub fn new(kind: ScaleKind) -> Self {
        Self {
            kind,
            domain: None,
            title: None,
            target_ticks: 6,
            include_zero: false,
            categories: None,
        }
    }

    /// 线性轴。
    #[must_use]
    pub fn linear() -> Self {
        Self::new(ScaleKind::Linear)
    }

    /// 对数轴（数据域必须全正）。
    #[must_use]
    pub fn log() -> Self {
        Self::new(ScaleKind::Log)
    }

    /// 时间轴（值为秒）。
    #[must_use]
    pub fn time() -> Self {
        Self::new(ScaleKind::Time)
    }

    /// 分带轴（离散格子，值映射到带宽中心）。
    #[must_use]
    pub fn band() -> Self {
        Self::new(ScaleKind::Band)
    }

    /// 点轴（离散取值映射到单点，带宽为 0）。
    #[must_use]
    pub fn point() -> Self {
        Self::new(ScaleKind::Point)
    }

    /// 指定数据域（不再自动求并）。
    #[must_use]
    pub fn domain(mut self, min: f64, max: f64) -> Self {
        self.domain = Some((min, max));
        self
    }

    /// 设轴标题。
    #[must_use]
    pub fn title(mut self, text: impl Into<String>) -> Self {
        self.title = Some(text.into());
        self
    }

    /// 设目标刻度条数（`2..=100`）。
    #[must_use]
    pub fn target_ticks(mut self, count: usize) -> Self {
        self.target_ticks = count;
        self
    }

    /// 自动数据域是否包含 0（只对线性 / 时间轴生效）。
    #[must_use]
    pub fn include_zero(mut self, include: bool) -> Self {
        self.include_zero = include;
        self
    }

    /// 设分带 / 点轴的分类标签（个数必须等于轴格子数）。
    #[must_use]
    pub fn categories(mut self, labels: Vec<String>) -> Self {
        self.categories = Some(labels);
        self
    }
}

/// 解析后的轴：种类、数据域、像素域、比例尺求值体、刻度与标题。
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// 比例尺种类。
    pub kind: ScaleKind,
    /// 实际数据域（线性 / 时间的自动域已对齐到刻度端点；显式指定的域保持原样）。
    pub domain: (f64, f64),
    /// 像素域（Y 轴由调用方反序给出：画布口径 Y 向下）。
    pub range: (f64, f64),
    /// 比例尺求值体（本层 [`ScaleEvaluator`]）。
    pub scale: ScaleEvaluator,
    /// 刻度。
    pub ticks: TickSet,
    /// 轴标题。
    pub title: Option<String>,
}

impl Axis {
    /// 直接建一根轴：`domain` 为数据域，`range` 为像素域，`target_ticks` 为目标刻度条数。
    ///
    /// 等价于 `AxisSpec::new(kind).domain(min, max).target_ticks(n)` 的 [`Axis::resolve`]。
    pub fn new(
        kind: ScaleKind,
        domain: (f64, f64),
        range: (f64, f64),
        target_ticks: usize,
    ) -> Result<Self> {
        let spec = AxisSpec::new(kind)
            .domain(domain.0, domain.1)
            .target_ticks(target_ticks);
        Self::resolve(&spec, None, range)
    }

    /// 解析轴：按声明与自动数据域定下最终域、刻度与比例尺求值体。
    ///
    /// - `spec.domain` 有值用指定域（`auto_domain` 忽略）；否则用 `auto_domain`，也为空报 `BadDomain`；
    /// - 自动域退化（`min == max`）时向两侧撑开：分带 / 点 ±0.5 格，对数乘除半个十进位，线性 / 时间加 ±10% 余量（0 加 ±1）；
    /// - 线性 / 时间：**自动域**对齐到刻度首尾端点（覆盖数据域）；**显式域保持原样**，刻度取域内、不越界
    ///   （步长取最接近目标条数的 `1/2/5 × 10ⁿ` 档，见 [`nice_ticks_within`]）；
    /// - 对数轴保留原域，刻度全在域内；分带 / 点轴按整数格子出刻度（`ceil(min)..=floor(max)`），
    ///   分类标签个数必须与格子数一致。
    pub fn resolve(
        spec: &AxisSpec,
        auto_domain: Option<(f64, f64)>,
        range: (f64, f64),
    ) -> Result<Self> {
        if !(2..=100).contains(&spec.target_ticks) {
            return Err(PlotError::BadTickCount(spec.target_ticks));
        }
        let (raw_min, raw_max, is_auto) = match (spec.domain, auto_domain) {
            (Some((min, max)), _) => (min, max, false),
            (None, Some((min, max))) => (min, max, true),
            (None, None) => {
                return Err(PlotError::BadDomain(
                    "axis domain is required when no data is bound",
                ))
            }
        };
        if !raw_min.is_finite() || !raw_max.is_finite() {
            return Err(PlotError::BadDomain("domain must be finite"));
        }
        let (mut min, mut max) = (raw_min, raw_max);
        if is_auto {
            if spec.include_zero && matches!(spec.kind, ScaleKind::Linear | ScaleKind::Time) {
                min = min.min(0.0);
                max = max.max(0.0);
            }
            if min == max {
                match spec.kind {
                    ScaleKind::Band | ScaleKind::Point => {
                        min -= 0.5;
                        max += 0.5;
                    }
                    ScaleKind::Log => {
                        if min <= 0.0 {
                            return Err(PlotError::BadDomain(
                                "log domain must be strictly positive",
                            ));
                        }
                        let half_decade = 10f64.powf(0.5);
                        min /= half_decade;
                        max *= half_decade;
                    }
                    ScaleKind::Linear | ScaleKind::Time => {
                        let pad = if min == 0.0 { 1.0 } else { min.abs() * 0.1 };
                        min -= pad;
                        max += pad;
                    }
                }
            }
        }
        if min.partial_cmp(&max) != Some(Ordering::Less) {
            return Err(PlotError::BadDomain("domain min must be below max"));
        }
        if spec.kind == ScaleKind::Log && min <= 0.0 {
            return Err(PlotError::BadDomain("log domain must be strictly positive"));
        }

        let ticks = match spec.kind {
            ScaleKind::Linear | ScaleKind::Time => {
                if is_auto {
                    nice_ticks((min, max), spec.target_ticks)?
                } else {
                    nice_ticks_within((min, max), spec.target_ticks)?
                }
            }
            ScaleKind::Log => log_ticks((min, max), spec.target_ticks)?,
            ScaleKind::Band | ScaleKind::Point => {
                cell_ticks((min, max), spec.categories.as_deref())?
            }
        };
        // 线性 / 时间的自动域对齐到刻度首尾端点；显式域保持原样。
        let domain = match spec.kind {
            ScaleKind::Linear | ScaleKind::Time if is_auto => {
                match (ticks.values.first(), ticks.values.last()) {
                    (Some(first), Some(last)) => (*first, *last),
                    _ => (min, max),
                }
            }
            _ => (min, max),
        };
        let scale = ScaleEvaluator::new(Scale {
            kind: spec.kind,
            domain,
            range,
            clamp: true,
        })?;
        Ok(Self {
            kind: spec.kind,
            domain,
            range,
            scale,
            ticks,
            title: spec.title.clone(),
        })
    }

    /// 数据值 → 像素（一律走 `ScaleEvaluator` 的 `ScaleMap` 实现，本模块不重算）。
    #[must_use]
    pub fn map(&self, value: f64) -> f64 {
        self.scale.map(value)
    }

    /// 像素 → 数据值（`ScaleMap::invert` 的转发；鼠标读数 / 十字光标用）。
    ///
    /// 与 [`Axis::map`] 不同，这里不做夹取：绘图区外的像素会得到域外的数据值。
    #[must_use]
    pub fn invert(&self, pixel: f64) -> f64 {
        self.scale.invert(pixel)
    }

    /// 换像素域重建同一根轴（域、刻度、标题不变）。
    pub(crate) fn with_range(&self, range: (f64, f64)) -> Result<Self> {
        let scale = ScaleEvaluator::new(Scale {
            kind: self.kind,
            domain: self.domain,
            range,
            clamp: true,
        })?;
        Ok(Self {
            range,
            scale,
            ..self.clone()
        })
    }
}

/// 分带 / 点轴的格子刻度：`ceil(min)..=floor(max)` 每格一根，值为格子下标。
fn cell_ticks(domain: (f64, f64), categories: Option<&[String]>) -> Result<TickSet> {
    let first = domain.0.ceil();
    let last = domain.1.floor();
    if !first.is_finite() || !last.is_finite() || first > last {
        return Err(PlotError::BadDomain(
            "band axis needs at least one whole cell",
        ));
    }
    if last - first > 1_000_000.0 {
        return Err(PlotError::BadDomain("band axis has too many cells"));
    }
    let count = (last - first) as usize + 1;
    let labels: Vec<String> = match categories {
        Some(names) => {
            if names.len() != count {
                return Err(PlotError::BadData(
                    "category labels do not match the number of axis cells",
                ));
            }
            names.to_vec()
        }
        None => (0..count)
            .map(|index| format_tick(first + index as f64, 0))
            .collect(),
    };
    let values: Vec<f64> = (0..count).map(|index| first + index as f64).collect();
    Ok(TickSet {
        values,
        step: 1.0,
        labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn linear_axis_maps_and_ticks_together() {
        let axis = Axis::new(ScaleKind::Linear, (0.0, 100.0), (0.0, 800.0), 6).unwrap();
        approx(axis.map(50.0), 400.0);
        assert_eq!(axis.domain, (0.0, 100.0));
        assert_eq!(axis.range, (0.0, 800.0));
        assert_eq!(axis.ticks.len(), 6);
        approx(axis.ticks.step, 20.0);
        assert_eq!(axis.ticks.labels.last().map(String::as_str), Some("100"));
    }

    #[test]
    fn explicit_domain_is_kept_and_ticks_stay_inside() {
        // 显式域 3..87、目标 5 条：域保持原样，刻度取域内最接近目标条数的步长 20（20/40/60/80）。
        let axis = Axis::new(ScaleKind::Linear, (3.0, 87.0), (200.0, 100.0), 5).unwrap();
        assert_eq!(axis.domain, (3.0, 87.0));
        assert_eq!(axis.ticks.values, vec![20.0, 40.0, 60.0, 80.0]);
        approx(axis.ticks.step, 20.0);
        approx(axis.map(3.0), 200.0);
        approx(axis.map(87.0), 100.0);
        approx(axis.map(50.0), 200.0 + (47.0 / 84.0) * (100.0 - 200.0));
        // 越界值夹在端点，不外推
        approx(axis.map(200.0), 100.0);
        approx(axis.map(-50.0), 200.0);
        // 反向映射：像素 → 数据值
        approx(axis.invert(200.0), 3.0);
        approx(axis.invert(100.0), 87.0);
    }

    #[test]
    fn auto_domain_snaps_to_tick_endpoints() {
        // 自动域 3..87、目标 5 条 → 步长 50 → 刻度 0/50/100，比例尺域同步对齐到 0..100。
        let spec = AxisSpec::linear().target_ticks(5);
        let axis = Axis::resolve(&spec, Some((3.0, 87.0)), (200.0, 100.0)).unwrap();
        assert_eq!(axis.domain, (0.0, 100.0));
        assert_eq!(axis.ticks.values, vec![0.0, 50.0, 100.0]);
        approx(axis.map(0.0), 200.0);
        approx(axis.map(100.0), 100.0);
        approx(axis.map(50.0), 150.0);
    }

    #[test]
    fn fixed_range_keeps_its_extent() {
        // 固定纵轴范围 -1.5..1.5：域不外扩，步长 0.5 → 7 根刻度都落在域内。
        let spec = AxisSpec::linear().domain(-1.5, 1.5);
        let axis = Axis::resolve(&spec, Some((-0.9, 0.9)), (0.0, 300.0)).unwrap();
        assert_eq!(axis.domain, (-1.5, 1.5));
        assert_eq!(
            axis.ticks.values,
            vec![-1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5]
        );
        for value in &axis.ticks.values {
            let pixel = axis.map(*value);
            assert!((0.0..=300.0).contains(&pixel));
        }
    }

    #[test]
    fn log_axis_keeps_domain_and_uses_decades() {
        let axis = Axis::new(ScaleKind::Log, (1.0, 1000.0), (0.0, 300.0), 6).unwrap();
        assert_eq!(axis.domain, (1.0, 1000.0));
        assert_eq!(axis.ticks.values, vec![1.0, 10.0, 100.0, 1000.0]);
        approx(axis.map(1.0), 0.0);
        approx(axis.map(10.0), 100.0);
        approx(axis.map(1000.0), 300.0);
    }

    #[test]
    fn log_axis_rejects_non_positive_domain() {
        assert!(matches!(
            Axis::new(ScaleKind::Log, (0.0, 10.0), (0.0, 100.0), 5),
            Err(PlotError::BadDomain(_))
        ));
        let spec = AxisSpec::log();
        assert!(matches!(
            Axis::resolve(&spec, None, (0.0, 100.0)),
            Err(PlotError::BadDomain(_))
        ));
    }

    #[test]
    fn band_axis_puts_ticks_at_cell_centres() {
        let axis = Axis::new(ScaleKind::Band, (0.0, 3.0), (0.0, 400.0), 6).unwrap();
        assert_eq!(axis.ticks.values, vec![0.0, 1.0, 2.0, 3.0]);
        assert_eq!(axis.ticks.labels, vec!["0", "1", "2", "3"]);
        assert_eq!(axis.ticks.step, 1.0);
        approx(axis.map(0.0), 50.0);
        approx(axis.map(3.0), 350.0);
        approx(axis.scale.band_width().unwrap_or(0.0), 100.0);
    }

    #[test]
    fn band_axis_uses_category_labels() {
        let spec = AxisSpec::band().categories(vec![
            "甲".to_string(),
            "乙".to_string(),
            "丙".to_string(),
            "丁".to_string(),
        ]);
        let axis = Axis::resolve(&spec, Some((0.0, 3.0)), (0.0, 400.0)).unwrap();
        assert_eq!(axis.ticks.labels, vec!["甲", "乙", "丙", "丁"]);

        let short = AxisSpec::band().categories(vec!["甲".to_string()]);
        assert!(matches!(
            Axis::resolve(&short, Some((0.0, 3.0)), (0.0, 400.0)),
            Err(PlotError::BadData(_))
        ));
    }

    #[test]
    fn band_axis_with_single_cell_centres_it() {
        // 自动域只有一个格子（2..2）→ 撑成 1.5..2.5，格子仍居中且带宽为绘图区一半。
        let spec = AxisSpec::band();
        let axis = Axis::resolve(&spec, Some((2.0, 2.0)), (0.0, 400.0)).unwrap();
        assert_eq!(axis.domain, (1.5, 2.5));
        assert_eq!(axis.ticks.values, vec![2.0]);
        assert_eq!(axis.ticks.labels, vec!["2"]);
        approx(axis.map(2.0), 200.0);
        approx(axis.scale.band_width().unwrap_or(0.0), 200.0);
    }

    #[test]
    fn time_axis_steps_in_seconds() {
        let axis = Axis::new(ScaleKind::Time, (0.0, 60.0), (0.0, 600.0), 7).unwrap();
        assert_eq!(axis.domain, (0.0, 60.0));
        approx(axis.ticks.step, 10.0);
        assert_eq!(axis.ticks.values.len(), 7);
        assert_eq!(axis.ticks.labels.first().map(String::as_str), Some("0"));
        assert_eq!(axis.ticks.labels.last().map(String::as_str), Some("60"));
        approx(axis.map(30.0), 300.0);
    }

    #[test]
    fn auto_domain_handles_zero_and_degenerate_values() {
        // include_zero：自动域 10..20 → 0..20
        let spec = AxisSpec::linear().include_zero(true);
        let axis = Axis::resolve(&spec, Some((10.0, 20.0)), (0.0, 100.0)).unwrap();
        assert_eq!(axis.domain, (0.0, 20.0));
        assert_eq!(axis.ticks.values, vec![0.0, 5.0, 10.0, 15.0, 20.0]);

        // 自动域退化为单值 5 → 两侧加 10% 余量
        let spec = AxisSpec::linear();
        let axis = Axis::resolve(&spec, Some((5.0, 5.0)), (0.0, 100.0)).unwrap();
        assert!(axis.domain.0 < 5.0 && axis.domain.1 > 5.0);

        // 自动域退化为 0 → 撑成 -1..1
        let axis = Axis::resolve(&spec, Some((0.0, 0.0)), (0.0, 100.0)).unwrap();
        assert!(axis.domain.0 < 0.0 && axis.domain.1 > 0.0);
        approx(axis.map(0.0), 50.0);

        // 对数轴退化为单值 10 → 乘除半个十进位，值仍居中
        let log = AxisSpec::log();
        let axis = Axis::resolve(&log, Some((10.0, 10.0)), (0.0, 100.0)).unwrap();
        assert!(axis.domain.0 < 10.0 && axis.domain.1 > 10.0);
        approx(axis.map(10.0), 50.0);
    }

    #[test]
    fn explicit_domain_wins_over_auto_domain() {
        let spec = AxisSpec::linear().domain(0.0, 50.0);
        let axis = Axis::resolve(&spec, Some((10.0, 20.0)), (0.0, 100.0)).unwrap();
        assert_eq!(axis.domain, (0.0, 50.0));
    }

    #[test]
    fn with_range_keeps_domain_and_ticks() {
        let axis = Axis::new(ScaleKind::Linear, (0.0, 10.0), (0.0, 1.0), 6).unwrap();
        let moved = axis.with_range((100.0, 300.0)).unwrap();
        assert_eq!(moved.domain, axis.domain);
        assert_eq!(moved.ticks, axis.ticks);
        assert_eq!(moved.range, (100.0, 300.0));
        approx(moved.map(5.0), 200.0);
    }

    #[test]
    fn bad_axis_inputs_are_rejected() {
        assert!(matches!(
            Axis::resolve(&AxisSpec::linear(), None, (0.0, 100.0)),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            Axis::new(ScaleKind::Linear, (5.0, 5.0), (0.0, 100.0), 5),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            Axis::new(ScaleKind::Linear, (0.0, 10.0), (0.0, 100.0), 1),
            Err(PlotError::BadTickCount(1))
        ));
        assert!(matches!(
            Axis::new(ScaleKind::Linear, (0.0, 10.0), (5.0, 5.0), 5),
            Err(PlotError::BadDomain(_))
        ));
    }
}
