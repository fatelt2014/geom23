//! 查找表：颜色表、数值范围与颜色条图例（`科学数据可视化.md` §9）。
//!
//! 口径（对齐 VTK 的 `vtkLookupTable`）：
//!
//! - 默认颜色表是 VTK 色相表：蓝 → 青 → 绿 → 黄 → 红（HSV 色相从 `2/3` 线性走到 `0`，
//!   饱和度与明度恒为 `1`）；另有黑 → 白灰度表；颜色一律线性 RGBA、非预乘；
//! - `range` 为 `None` 时取当前数据的范围（[`LookupTable::effective_range`]）；显式给定时以它为准；
//! - 超出范围：小于最小值用第一个颜色，大于最大值用最后一个颜色；`NaN` 用 `nan_color`；
//! - `invert` 把归一化位置翻转（`t → 1 − t`），颜色条随之翻转；
//! - 分类编号 `map_index` 直接按编号查表，不参与数值范围；
//! - 图例 [`ColorBar`] 只给「数据名称 + 数值范围 + 等间隔色块」，怎么排字归界面层。

use geom23_contracts::base::Color4;

use crate::error::{Result, VizError};

/// 颜色表编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableId {
    /// VTK 默认色相表：蓝 → 青 → 绿 → 黄 → 红。
    Hue,
    /// 灰度表：黑 → 白。
    Grayscale,
}

impl TableId {
    /// 默认（VTK 色相表）。
    #[must_use]
    pub fn default_table() -> Self {
        Self::Hue
    }

    /// 表名。
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Hue => "vtkLookupTable(Hue)",
            Self::Grayscale => "vtkLookupTable(Grayscale)",
        }
    }

    /// 表在归一化位置 `t`（`0..=1`）处的颜色（线性 RGBA，非预乘）。
    #[must_use]
    pub fn color_at(self, t: f64) -> [f32; 4] {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (r, g, b) = match self {
            Self::Hue => {
                // HSV 色相从 2/3（蓝）线性走到 0（红）；几何公式走 geom23_math::color。
                let hue = (2.0 / 3.0) * (1.0 - t);
                let rgb = geom23_math::color::hsv_to_rgb([hue * 360.0, 1.0, 1.0]);
                (rgb[0] as f32, rgb[1] as f32, rgb[2] as f32)
            }
            Self::Grayscale => (t as f32, t as f32, t as f32),
        };
        [r, g, b, 1.0]
    }
}

/// 查找表（`科学数据可视化.md` §9 的数据模型）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookupTable {
    /// 颜色表。
    pub table: TableId,
    /// 数值范围 `[min, max]`；`None` 表示取当前数据的范围。
    pub range: Option<[f64; 2]>,
    /// 是否翻转颜色顺序。
    pub invert: bool,
    /// `NaN`（及无法给出数值的元素）用的颜色，线性 RGBA 非预乘。
    pub nan_color: [f32; 4],
}

impl Default for LookupTable {
    /// VTK 默认：色相表、范围取数据、不翻转、`NaN` 用中性灰。
    fn default() -> Self {
        Self {
            table: TableId::Hue,
            range: None,
            invert: false,
            nan_color: [0.5, 0.5, 0.5, 1.0],
        }
    }
}

impl LookupTable {
    /// 默认查找表（色相表、范围取数据）。
    #[must_use]
    pub fn hue() -> Self {
        Self::default()
    }

    /// 指定颜色表的查找表。
    #[must_use]
    pub fn new(table: TableId) -> Self {
        Self {
            table,
            ..Self::default()
        }
    }

    /// 显式指定数值范围（链式写法）。
    #[must_use]
    pub fn with_range(mut self, range: [f64; 2]) -> Self {
        self.range = Some(range);
        self
    }

    /// 翻转颜色顺序（链式写法）。
    #[must_use]
    pub fn inverted(mut self) -> Self {
        self.invert = true;
        self
    }

    /// 生效范围：显式 `range` 优先；否则取传入的数据范围。两端必须有限且 `min <= max`。
    pub fn effective_range(&self, data_range: [f64; 2]) -> Result<[f64; 2]> {
        let range = self.range.unwrap_or(data_range);
        if !range[0].is_finite() || !range[1].is_finite() || range[0] > range[1] {
            return Err(VizError::BadDomain(
                "lut: range must be finite with min <= max",
            ));
        }
        Ok(range)
    }

    /// 数值 → 归一化位置（`0..=1`，未翻转）：`NaN` 返回 `None`（交给 `nan_color`）。
    fn position(&self, value: f64, range: [f64; 2]) -> Option<f64> {
        if value.is_nan() {
            return None;
        }
        let span = range[1] - range[0];
        let t = if span <= 0.0 {
            0.0
        } else {
            (value - range[0]) / span
        };
        Some(t.clamp(0.0, 1.0))
    }

    /// 单值映射：`data_range` 是当前数据的范围（`range` 为 `None` 时用它）。
    ///
    /// `NaN` → `nan_color`；小于最小值取第一个颜色；大于最大值取最后一个颜色；
    /// `invert` 翻转颜色顺序。
    pub fn map(&self, value: f64, data_range: [f64; 2]) -> Result<[f32; 4]> {
        let range = self.effective_range(data_range)?;
        Ok(self.map_with_range(value, range))
    }

    /// 已解析范围后的单值映射（批量映射走这里，避免逐个重复校验）。
    fn map_with_range(&self, value: f64, range: [f64; 2]) -> [f32; 4] {
        match self.position(value, range) {
            None => self.nan_color,
            Some(t) => {
                let t = if self.invert { 1.0 - t } else { t };
                self.table.color_at(t)
            }
        }
    }

    /// 一组数值的映射（保持顺序）。
    pub fn map_values(&self, values: &[f64], data_range: [f64; 2]) -> Result<Vec<[f32; 4]>> {
        let range = self.effective_range(data_range)?;
        Ok(values
            .iter()
            .map(|value| self.map_with_range(*value, range))
            .collect())
    }

    /// 分类编号取色：按编号直接查表（不参与数值范围）：`256` 档色表上第 `index % 256` 档。
    #[must_use]
    pub fn map_index(&self, index: u64) -> [f32; 4] {
        let entries = 256u64;
        let slot = index % entries;
        let t = slot as f64 / (entries - 1) as f64;
        let t = if self.invert { 1.0 - t } else { t };
        self.table.color_at(t)
    }

    /// 图例（颜色条）：数据名称 + 生效数值范围 + `steps` 个等间隔刻度值与颜色。
    ///
    /// `steps` 必须在 `2..=256`，否则 `BadDomain`；刻度值升序（含两端），
    /// 颜色按当前 `invert` 取样，与图上颜色一致。
    pub fn color_bar(
        &self,
        title: impl Into<String>,
        data_range: [f64; 2],
        steps: usize,
    ) -> Result<ColorBar> {
        if !(2..=256).contains(&steps) {
            return Err(VizError::BadDomain(
                "lut: color bar steps must be in 2..=256",
            ));
        }
        let range = self.effective_range(data_range)?;
        let mut values = Vec::with_capacity(steps);
        let mut colors = Vec::with_capacity(steps);
        for index in 0..steps {
            let t = index as f64 / (steps - 1) as f64;
            let value = range[0] + (range[1] - range[0]) * t;
            values.push(value);
            colors.push(self.map_with_range(value, range));
        }
        Ok(ColorBar {
            title: title.into(),
            range,
            values,
            colors,
            invert: self.invert,
        })
    }

    /// `nan_color` 的契约色形式。
    #[must_use]
    pub fn nan_color4(&self) -> Color4 {
        to_color4(self.nan_color)
    }
}

/// 颜色条图例：数据名称、数值范围、等间隔刻度值与颜色（只描述，不排字）。
#[derive(Clone, Debug, PartialEq)]
pub struct ColorBar {
    /// 数据名称（图例标题）。
    pub title: String,
    /// 生效数值范围 `[min, max]`。
    pub range: [f64; 2],
    /// 等间隔刻度值（升序，含两端）。
    pub values: Vec<f64>,
    /// 每个刻度值处的颜色（线性 RGBA，非预乘）。
    pub colors: Vec<[f32; 4]>,
    /// 颜色是否翻转。
    pub invert: bool,
}

impl ColorBar {
    /// 刻度条数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// 是否没有刻度（正常构造不会出现）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// `[f32; 4]` → 契约 `Color4`（线性、非预乘）。
#[must_use]
pub fn to_color4(color: [f32; 4]) -> Color4 {
    Color4::new(color[0], color[1], color[2], color[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    #[test]
    fn default_hue_table_runs_blue_cyan_green_yellow_red() {
        let lut = LookupTable::hue();
        let data = [0.0, 1.0];
        let blue = [0.0, 0.0, 1.0, 1.0];
        let cyan = [0.0, 1.0, 1.0, 1.0];
        let green = [0.0, 1.0, 0.0, 1.0];
        let yellow = [1.0, 1.0, 0.0, 1.0];
        let red = [1.0, 0.0, 0.0, 1.0];
        assert!(approx(lut.map(0.0, data).unwrap(), blue));
        assert!(approx(lut.map(0.25, data).unwrap(), cyan));
        assert!(approx(lut.map(0.5, data).unwrap(), green));
        assert!(approx(lut.map(0.75, data).unwrap(), yellow));
        assert!(approx(lut.map(1.0, data).unwrap(), red));
    }

    #[test]
    fn out_of_range_clamps_to_first_and_last_colour() {
        let lut = LookupTable::hue();
        let data = [10.0, 20.0];
        assert!(approx(lut.map(-5.0, data).unwrap(), [0.0, 0.0, 1.0, 1.0]));
        assert!(approx(lut.map(99.0, data).unwrap(), [1.0, 0.0, 0.0, 1.0]));
        assert!(approx(
            lut.map(f64::INFINITY, data).unwrap(),
            [1.0, 0.0, 0.0, 1.0]
        ));
    }

    #[test]
    fn nan_uses_nan_colour_and_invert_flips() {
        let mut lut = LookupTable::hue();
        assert_eq!(lut.map(f64::NAN, [0.0, 1.0]).unwrap(), lut.nan_color);
        lut.nan_color = [0.25, 0.25, 0.25, 0.0];
        assert_eq!(
            lut.map(f64::NAN, [0.0, 1.0]).unwrap(),
            [0.25, 0.25, 0.25, 0.0]
        );

        let flipped = LookupTable::hue().inverted();
        assert!(approx(
            flipped.map(0.0, [0.0, 1.0]).unwrap(),
            [1.0, 0.0, 0.0, 1.0]
        ));
        assert!(approx(
            flipped.map(1.0, [0.0, 1.0]).unwrap(),
            [0.0, 0.0, 1.0, 1.0]
        ));
    }

    #[test]
    fn explicit_range_wins_over_data_range() {
        let lut = LookupTable::hue().with_range([0.0, 10.0]);
        let colour = lut.map(5.0, [0.0, 1.0]).unwrap();
        assert!(approx(colour, [0.0, 1.0, 0.0, 1.0]));
        assert_eq!(lut.effective_range([0.0, 1.0]).unwrap(), [0.0, 10.0]);
    }

    #[test]
    fn degenerate_range_and_bad_lut_range_are_rejected() {
        let lut = LookupTable::hue();
        // 数据全等：全部映到第一个颜色
        assert!(approx(
            lut.map(3.0, [3.0, 3.0]).unwrap(),
            [0.0, 0.0, 1.0, 1.0]
        ));
        assert!(matches!(
            lut.map(0.0, [2.0, 1.0]),
            Err(VizError::BadDomain(_))
        ));
        let bad = LookupTable::hue().with_range([0.0, f64::NAN]);
        assert!(matches!(
            bad.effective_range([0.0, 1.0]),
            Err(VizError::BadDomain(_))
        ));
    }

    #[test]
    fn grayscale_table_and_index_lookup() {
        let gray = LookupTable::new(TableId::Grayscale);
        assert!(approx(
            gray.map(0.5, [0.0, 1.0]).unwrap(),
            [0.5, 0.5, 0.5, 1.0]
        ));
        let hue = LookupTable::hue();
        assert!(approx(hue.map_index(0), [0.0, 0.0, 1.0, 1.0]));
        assert!(approx(hue.map_index(255), [1.0, 0.0, 0.0, 1.0]));
        // 按编号取色不参与数值范围
        assert!(approx(hue.map_index(256), hue.map_index(0)));
        assert_eq!(TableId::Grayscale.name(), "vtkLookupTable(Grayscale)");
    }

    #[test]
    fn color_bar_reports_title_range_and_colours() {
        let lut = LookupTable::hue();
        let bar = lut.color_bar("height", [-1.0, 1.0], 3).unwrap();
        assert_eq!(bar.title, "height");
        assert_eq!(bar.range, [-1.0, 1.0]);
        assert_eq!(bar.values, vec![-1.0, 0.0, 1.0]);
        assert!(approx(bar.colors[0], [0.0, 0.0, 1.0, 1.0]));
        assert!(approx(bar.colors[1], [0.0, 1.0, 0.0, 1.0]));
        assert!(approx(bar.colors[2], [1.0, 0.0, 0.0, 1.0]));
        assert!(!bar.invert);
        assert_eq!(bar.len(), 3);

        let flipped = LookupTable::hue()
            .inverted()
            .color_bar("h", [0.0, 1.0], 2)
            .unwrap();
        assert!(flipped.invert);
        assert!(approx(flipped.colors[0], [1.0, 0.0, 0.0, 1.0]));
        assert!(matches!(
            lut.color_bar("h", [0.0, 1.0], 1),
            Err(VizError::BadDomain(_))
        ));
    }

    #[test]
    fn nan_colour_converts_to_contract_colour() {
        let c = LookupTable::hue().nan_color4();
        assert_eq!(c, Color4::new(0.5, 0.5, 0.5, 1.0));
    }
}
