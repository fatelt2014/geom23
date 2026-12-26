//! 比例尺求值：契约 [`ScaleMap`] 的实现体（五档：线性 / 对数 / 时间 / 分带 / 点）。
//!
//! 口径：
//!
//! - 一切求值都先算 `fraction`（数据域内的归一化位置，`0..=1`），再由 `range` 换成像素；
//! - `clamp = true` 把 fraction 夹到 `0..=1`；`clamp = false` 允许外推（越界不静默夹端点）；
//! - 对数域的构造期就要求 `0 < min < max`，不留到求值时报错；
//! - 分带的域按**整数格子**解释（`min..=max` 每格一个带），`map` 给带中心；
//!   点标尺同样给中心，但没有带宽；
//! - Y 轴反序由调用方给 `range`（契约原文），本层不替上层翻方向。

use geom23_contracts::viz::{Scale, ScaleKind, ScaleMap};

use crate::error::{PlotError, Result};

/// 比例尺求值器。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleEvaluator {
    scale: Scale,
    /// 分带 / 点标尺的格子数（其它种类为 `None`）。
    bands: Option<usize>,
}

impl ScaleEvaluator {
    /// 构造并按种类校验域。
    pub fn new(scale: Scale) -> Result<Self> {
        let (min, max) = scale.domain;
        if !min.is_finite() || !max.is_finite() {
            return Err(PlotError::BadDomain("domain must be finite"));
        }
        if min.partial_cmp(&max) != Some(std::cmp::Ordering::Less) {
            return Err(PlotError::BadDomain("domain min must be below max"));
        }
        if scale.range.0 == scale.range.1 {
            return Err(PlotError::BadDomain("scale range has zero span"));
        }
        if scale.kind == ScaleKind::Log && min <= 0.0 {
            return Err(PlotError::BadDomain("log domain must be strictly positive"));
        }
        let bands = match scale.kind {
            ScaleKind::Band | ScaleKind::Point => {
                let span = max - min;
                if !span.is_finite() || span > 1_000_000.0 {
                    return Err(PlotError::BadDomain("band domain has too many cells"));
                }
                let count = span.round() as usize + 1;
                if count < 2 {
                    return Err(PlotError::BadDomain("band scale needs at least two cells"));
                }
                Some(count)
            }
            _ => None,
        };
        Ok(Self { scale, bands })
    }

    /// 原始比例尺描述。
    #[must_use]
    pub fn scale(&self) -> Scale {
        self.scale
    }

    /// 分带的带宽（像素）；点标尺与连续标尺返回 `None`。
    #[must_use]
    pub fn band_width(&self) -> Option<f64> {
        if self.scale.kind != ScaleKind::Band {
            return None;
        }
        self.bands
            .map(|count| (self.scale.range.1 - self.scale.range.0) / count as f64)
    }

    /// 数据域内的归一化位置（未夹取）。
    fn fraction(&self, value: f64) -> f64 {
        let (min, max) = self.scale.domain;
        match self.scale.kind {
            ScaleKind::Log => {
                if value <= 0.0 {
                    // 对数标尺上的非正值落到域的下端（夹取与否交给 clamp）
                    if self.scale.clamp {
                        return 0.0;
                    }
                    return f64::NEG_INFINITY;
                }
                (value.ln() - min.ln()) / (max.ln() - min.ln())
            }
            ScaleKind::Band | ScaleKind::Point => {
                let count = self.bands.unwrap_or(1);
                let count = count as f64;
                // 值 → 格子中心：格子 i 的中心落在 (i + 0.5) / count
                let index = value - min;
                (index + 0.5) / count
            }
            ScaleKind::Linear | ScaleKind::Time => (value - min) / (max - min),
        }
    }

    /// fraction → 像素。
    fn to_pixel(self, fraction: f64) -> f64 {
        let fraction = if self.scale.clamp {
            fraction.clamp(0.0, 1.0)
        } else {
            fraction
        };
        let (from, to) = self.scale.range;
        from + fraction * (to - from)
    }

    /// 像素 → fraction（未夹取）。
    fn to_fraction(self, pixel: f64) -> f64 {
        let (from, to) = self.scale.range;
        (pixel - from) / (to - from)
    }
}

impl ScaleMap for ScaleEvaluator {
    fn map(&self, value: f64) -> f64 {
        self.to_pixel(self.fraction(value))
    }

    fn invert(&self, pixel: f64) -> f64 {
        let fraction = self.to_fraction(pixel);
        let (min, max) = self.scale.domain;
        match self.scale.kind {
            ScaleKind::Log => min * (max / min).powf(fraction),
            ScaleKind::Band | ScaleKind::Point => {
                let count = self.bands.unwrap_or(1) as f64;
                min + fraction * count - 0.5
            }
            ScaleKind::Linear | ScaleKind::Time => min + fraction * (max - min),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear() -> ScaleEvaluator {
        ScaleEvaluator::new(Scale {
            kind: ScaleKind::Linear,
            domain: (0.0, 10.0),
            range: (100.0, 200.0),
            clamp: false,
        })
        .unwrap()
    }

    #[test]
    fn linear_maps_endpoints_and_midpoint() {
        let scale = linear();
        assert!((scale.map(0.0) - 100.0).abs() < 1e-12);
        assert!((scale.map(5.0) - 150.0).abs() < 1e-12);
        assert!((scale.map(10.0) - 200.0).abs() < 1e-12);
        assert!((scale.invert(150.0) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn reversed_range_flips_without_touching_the_data() {
        let scale = ScaleEvaluator::new(Scale {
            kind: ScaleKind::Linear,
            domain: (0.0, 10.0),
            range: (200.0, 100.0),
            clamp: false,
        })
        .unwrap();
        assert!((scale.map(0.0) - 200.0).abs() < 1e-12);
        assert!((scale.map(10.0) - 100.0).abs() < 1e-12);
    }

    #[test]
    fn clamp_versus_extrapolate() {
        let mut scale = linear();
        assert!((scale.map(20.0) - 300.0).abs() < 1e-12, "不夹取时外推");
        scale = ScaleEvaluator::new(Scale {
            clamp: true,
            ..scale.scale()
        })
        .unwrap();
        assert!((scale.map(20.0) - 200.0).abs() < 1e-12, "夹取时停在端点");
        assert!((scale.map(-5.0) - 100.0).abs() < 1e-12);
    }

    #[test]
    fn log_maps_decades_evenly() {
        let scale = ScaleEvaluator::new(Scale {
            kind: ScaleKind::Log,
            domain: (1.0, 1000.0),
            range: (0.0, 3.0),
            clamp: true,
        })
        .unwrap();
        assert!((scale.map(1.0) - 0.0).abs() < 1e-12);
        assert!((scale.map(10.0) - 1.0).abs() < 1e-12);
        assert!((scale.map(100.0) - 2.0).abs() < 1e-12);
        assert!((scale.invert(2.0) - 100.0).abs() < 1e-9);
        // 非正值夹到域下端
        assert!((scale.map(0.0) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn band_maps_cell_centres_and_reports_width() {
        let scale = ScaleEvaluator::new(Scale {
            kind: ScaleKind::Band,
            domain: (0.0, 3.0),
            range: (0.0, 400.0),
            clamp: true,
        })
        .unwrap();
        assert_eq!(scale.band_width(), Some(100.0));
        assert!((scale.map(0.0) - 50.0).abs() < 1e-12);
        assert!((scale.map(3.0) - 350.0).abs() < 1e-12);
        assert!((scale.invert(350.0) - 3.0).abs() < 1e-12);
    }

    #[test]
    fn point_scale_has_no_band_width() {
        let scale = ScaleEvaluator::new(Scale {
            kind: ScaleKind::Point,
            domain: (0.0, 1.0),
            range: (0.0, 20.0),
            clamp: true,
        })
        .unwrap();
        assert_eq!(scale.band_width(), None);
        assert!((scale.map(0.0) - 5.0).abs() < 1e-12);
        assert!((scale.map(1.0) - 15.0).abs() < 1e-12);
        assert!((scale.invert(5.0) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn time_behaves_like_linear_seconds() {
        let scale = ScaleEvaluator::new(Scale {
            kind: ScaleKind::Time,
            domain: (0.0, 60.0),
            range: (0.0, 600.0),
            clamp: false,
        })
        .unwrap();
        assert!((scale.map(30.0) - 300.0).abs() < 1e-12);
        assert!((scale.invert(600.0) - 60.0).abs() < 1e-12);
    }

    #[test]
    fn bad_domains_are_rejected_at_construction() {
        let base = Scale {
            kind: ScaleKind::Linear,
            domain: (0.0, 10.0),
            range: (0.0, 100.0),
            clamp: false,
        };
        assert!(matches!(
            ScaleEvaluator::new(Scale {
                domain: (10.0, 10.0),
                ..base
            }),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            ScaleEvaluator::new(Scale {
                domain: (f64::NAN, 10.0),
                ..base
            }),
            Err(PlotError::BadDomain(_))
        ));
        assert!(matches!(
            ScaleEvaluator::new(Scale {
                range: (5.0, 5.0),
                ..base
            }),
            Err(PlotError::BadDomain("scale range has zero span"))
        ));
        assert!(matches!(
            ScaleEvaluator::new(Scale {
                kind: ScaleKind::Log,
                domain: (0.0, 10.0),
                ..base
            }),
            Err(PlotError::BadDomain(_))
        ));
    }
}
