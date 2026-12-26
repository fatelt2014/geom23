//! 系列数据与绑定：[`SeriesData`]（数据空间点集，可直接给两列，也可从契约 `data_table` 的数值列读出）
//! 与 [`SeriesBinding`]（系列声明 + 数据）。
//!
//! `data_table` 的列按契约是「零拷贝字节切片」，这里按本机小端（x86_64 / aarch64）解释定长数值：
//! `Float` / `Time` 为 `f64`（8 字节）、`Int` 为 `i64`（8 字节）、`Bool` 为 1 字节（非 0 记 1）；
//! `Text` / `Path` 不能当数值列画图，明确报 `Unsupported`。

use geom23_contracts::base::Point2D;
use geom23_contracts::data_table::{ColumnKind, DataTable};

use crate::error::{PlotError, Result};
use crate::series::SeriesSpec;

/// 一条系列的数据点集（数据空间坐标，`(x, y)` 成对，全部有限且至少一个点）。
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesData {
    points: Vec<Point2D>,
}

impl SeriesData {
    /// 由点集建立；空点集或含非有限值（NaN / ±∞）拒绝。
    pub fn new(points: Vec<Point2D>) -> Result<Self> {
        if points.is_empty() {
            return Err(PlotError::BadData("series has no points"));
        }
        if points
            .iter()
            .any(|point| !point.x.is_finite() || !point.y.is_finite())
        {
            return Err(PlotError::BadData("series contains non-finite coordinates"));
        }
        Ok(Self { points })
    }

    /// 由 X、Y 两列等长切片建立。
    pub fn from_xy(xs: &[f64], ys: &[f64]) -> Result<Self> {
        if xs.len() != ys.len() {
            return Err(PlotError::BadData(
                "x and y columns must have the same length",
            ));
        }
        let points = xs
            .iter()
            .zip(ys.iter())
            .map(|(x, y)| Point2D { x: *x, y: *y })
            .collect();
        Self::new(points)
    }

    /// 从契约 `data_table` 的 `x_field` / `y_field` 两列读出点集（数值列：Float / Int / Time / Bool）。
    pub fn from_table(table: &dyn DataTable, x_field: u32, y_field: u32) -> Result<Self> {
        let rows = table.desc().row_count as usize;
        let xs = numeric_column(table, x_field, rows)?;
        let ys = numeric_column(table, y_field, rows)?;
        let points = xs
            .into_iter()
            .zip(ys)
            .map(|(x, y)| Point2D { x, y })
            .collect();
        Self::new(points)
    }

    /// 点集（数据空间）。
    #[must_use]
    pub fn points(&self) -> &[Point2D] {
        &self.points
    }

    /// 点数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// 是否没有点（合法的 [`SeriesData`] 至少一个点，故恒为 `false`；保留以配对 `len`）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// X 的 `(最小值, 最大值)`。
    #[must_use]
    pub fn x_range(&self) -> (f64, f64) {
        range_of(self.points.iter().map(|point| point.x))
    }

    /// Y 的 `(最小值, 最大值)`。
    #[must_use]
    pub fn y_range(&self) -> (f64, f64) {
        range_of(self.points.iter().map(|point| point.y))
    }
}

/// 系列绑定：一条声明（[`SeriesSpec`]）+ 它要画的数据（[`SeriesData`]）。
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesBinding {
    /// 系列声明。
    pub spec: SeriesSpec,
    /// 系列数据。
    pub data: SeriesData,
}

impl SeriesBinding {
    /// 声明与数据直接配对。
    #[must_use]
    pub fn new(spec: SeriesSpec, data: SeriesData) -> Self {
        Self { spec, data }
    }

    /// 按声明的 `x_field` / `y_field` 从 `data_table` 取列，配成绑定。
    pub fn from_table(spec: SeriesSpec, table: &dyn DataTable) -> Result<Self> {
        let data = SeriesData::from_table(table, spec.x_field, spec.y_field)?;
        Ok(Self { spec, data })
    }
}

/// 从表的某一数值列读出 `rows` 个 `f64`。
fn numeric_column(table: &dyn DataTable, field: u32, rows: usize) -> Result<Vec<f64>> {
    let desc = table.desc();
    let column = desc
        .columns
        .get(field as usize)
        .ok_or(PlotError::BadData("column index out of range"))?;
    let bytes = table.slice(field as usize);
    let mut values = Vec::with_capacity(rows);
    match column.kind {
        ColumnKind::Float | ColumnKind::Time => {
            let need = rows
                .checked_mul(8)
                .ok_or(PlotError::BadData("column byte length overflows"))?;
            if bytes.len() < need {
                return Err(PlotError::BadData("column slice is shorter than row_count"));
            }
            for index in 0..rows {
                let start = index * 8;
                let mut word = [0u8; 8];
                word.copy_from_slice(&bytes[start..start + 8]);
                values.push(f64::from_le_bytes(word));
            }
        }
        ColumnKind::Int => {
            let need = rows
                .checked_mul(8)
                .ok_or(PlotError::BadData("column byte length overflows"))?;
            if bytes.len() < need {
                return Err(PlotError::BadData("column slice is shorter than row_count"));
            }
            for index in 0..rows {
                let start = index * 8;
                let mut word = [0u8; 8];
                word.copy_from_slice(&bytes[start..start + 8]);
                values.push(i64::from_le_bytes(word) as f64);
            }
        }
        ColumnKind::Bool => {
            if bytes.len() < rows {
                return Err(PlotError::BadData("column slice is shorter than row_count"));
            }
            for byte in &bytes[..rows] {
                values.push(if *byte == 0 { 0.0 } else { 1.0 });
            }
        }
        ColumnKind::Text | ColumnKind::Path => {
            return Err(PlotError::Unsupported(
                "plot accepts numeric data_table columns only (Float / Int / Time / Bool)",
            ));
        }
    }
    Ok(values)
}

fn range_of(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for value in values {
        min = min.min(value);
        max = max.max(value);
    }
    (min, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::data_table::{Column, DataTableDesc};

    struct TestTable {
        desc: DataTableDesc,
        columns: Vec<Vec<u8>>,
    }

    impl DataTable for TestTable {
        fn desc(&self) -> &DataTableDesc {
            &self.desc
        }

        fn slice(&self, column: usize) -> &[u8] {
            self.columns.get(column).map(Vec::as_slice).unwrap_or(&[])
        }
    }

    fn f64_column(values: &[f64]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn i64_column(values: &[i64]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    }

    fn table(columns: Vec<(&str, ColumnKind, Vec<u8>)>, row_count: u32) -> TestTable {
        TestTable {
            desc: DataTableDesc {
                columns: columns
                    .iter()
                    .map(|(name, kind, _)| Column {
                        name: (*name).to_string(),
                        kind: *kind,
                    })
                    .collect(),
                row_count,
            },
            columns: columns.into_iter().map(|(_, _, bytes)| bytes).collect(),
        }
    }

    #[test]
    fn from_xy_builds_points_and_ranges() {
        let data = SeriesData::from_xy(&[1.0, 3.0, 2.0], &[10.0, 30.0, 20.0]).unwrap();
        assert_eq!(data.len(), 3);
        assert!(!data.is_empty());
        assert_eq!(data.x_range(), (1.0, 3.0));
        assert_eq!(data.y_range(), (10.0, 30.0));
        assert_eq!(data.points()[1], Point2D { x: 3.0, y: 30.0 });
    }

    #[test]
    fn invalid_data_is_rejected() {
        assert!(matches!(
            SeriesData::from_xy(&[1.0], &[1.0, 2.0]),
            Err(PlotError::BadData(_))
        ));
        assert!(matches!(
            SeriesData::new(Vec::new()),
            Err(PlotError::BadData(_))
        ));
        assert!(matches!(
            SeriesData::from_xy(&[f64::NAN], &[1.0]),
            Err(PlotError::BadData(_))
        ));
        assert!(matches!(
            SeriesData::from_xy(&[1.0], &[f64::INFINITY]),
            Err(PlotError::BadData(_))
        ));
    }

    #[test]
    fn reads_numeric_columns_from_data_table() {
        let source = table(
            vec![
                ("x", ColumnKind::Int, i64_column(&[10, 20, 30])),
                ("y", ColumnKind::Float, f64_column(&[1.5, 2.5, 3.5])),
                ("t", ColumnKind::Time, f64_column(&[0.0, 60.0, 120.0])),
                ("flag", ColumnKind::Bool, vec![0, 1, 1]),
            ],
            3,
        );
        let data = SeriesData::from_table(&source, 0, 1).unwrap();
        assert_eq!(data.x_range(), (10.0, 30.0));
        assert_eq!(data.y_range(), (1.5, 3.5));

        let timed = SeriesData::from_table(&source, 2, 3).unwrap();
        assert_eq!(timed.x_range(), (0.0, 120.0));
        assert_eq!(timed.y_range(), (0.0, 1.0));
    }

    #[test]
    fn data_table_errors_are_explicit() {
        let text = table(
            vec![
                ("name", ColumnKind::Text, b"abc".to_vec()),
                ("y", ColumnKind::Float, f64_column(&[1.0, 2.0, 3.0])),
            ],
            3,
        );
        assert!(matches!(
            SeriesData::from_table(&text, 0, 1),
            Err(PlotError::Unsupported(_))
        ));
        assert!(matches!(
            SeriesData::from_table(&text, 1, 9),
            Err(PlotError::BadData(_))
        ));

        // 列字节短于 row_count
        let short = table(
            vec![
                ("x", ColumnKind::Float, f64_column(&[1.0])),
                ("y", ColumnKind::Float, f64_column(&[1.0, 2.0, 3.0])),
            ],
            3,
        );
        assert!(matches!(
            SeriesData::from_table(&short, 0, 1),
            Err(PlotError::BadData(_))
        ));

        // 零行
        let empty = table(
            vec![
                ("x", ColumnKind::Float, Vec::new()),
                ("y", ColumnKind::Float, Vec::new()),
            ],
            0,
        );
        assert!(matches!(
            SeriesData::from_table(&empty, 0, 1),
            Err(PlotError::BadData(_))
        ));
    }

    #[test]
    fn binding_pulls_the_declared_columns() {
        let source = table(
            vec![
                ("x", ColumnKind::Float, f64_column(&[0.0, 1.0, 2.0])),
                ("y", ColumnKind::Float, f64_column(&[4.0, 5.0, 6.0])),
            ],
            3,
        );
        let spec = SeriesSpec::new("销量", crate::series::SeriesKind::Line, 0, 1).unwrap();
        let binding = SeriesBinding::from_table(spec, &source).unwrap();
        assert_eq!(binding.spec.name, "销量");
        assert_eq!(binding.data.len(), 3);
        assert_eq!(binding.data.points()[2], Point2D { x: 2.0, y: 6.0 });
    }
}
