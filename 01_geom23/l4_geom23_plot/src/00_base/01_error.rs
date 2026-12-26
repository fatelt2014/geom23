//! plot 层错误。

use std::fmt;

use geom23_contracts::error::ContractError;

/// plot 层错误。
#[derive(Clone, Debug, PartialEq)]
pub enum PlotError {
    /// 数据域非法（空区间、非有限值、对数域非正等）。
    BadDomain(&'static str),
    /// 目标刻度条数不合法（应在 `2..=100`）。
    BadTickCount(usize),
    /// 图表还没有任何系列。
    NoSeries,
    /// 数据不合法（列越界、非数值列、列字节不足、点数不齐、空数据、含非有限值等）。
    BadData(&'static str),
    /// 画布 / 边距 / 主题尺寸不合法（宽高非正、边距挤出绘图区等）。
    BadLayout(&'static str),
    /// 该能力未实现。
    Unsupported(&'static str),
}

impl fmt::Display for PlotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadDomain(detail) => write!(f, "plot: bad domain: {detail}"),
            Self::BadTickCount(count) => {
                write!(f, "plot: tick count must be in 2..=100, got {count}")
            }
            Self::NoSeries => write!(f, "plot: chart needs at least one series"),
            Self::BadData(detail) => write!(f, "plot: bad data: {detail}"),
            Self::BadLayout(detail) => write!(f, "plot: bad layout: {detail}"),
            Self::Unsupported(detail) => write!(f, "plot: unsupported: {detail}"),
        }
    }
}

impl std::error::Error for PlotError {}

/// 本层结果（对外的唯一名字；`00_契约.md` §10-14：各库不得再定义 `pub type Result`）。
pub type PlotResult<T> = std::result::Result<T, PlotError>;

/// crate 内简写；类型本体即公开的 [`PlotResult`]。
pub(crate) use PlotResult as Result;

impl From<PlotError> for ContractError {
    fn from(error: PlotError) -> Self {
        match error {
            PlotError::Unsupported(detail) => Self::Unsupported(detail),
            other => Self::Backend(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_and_converts() {
        assert_eq!(
            PlotError::BadTickCount(1).to_string(),
            "plot: tick count must be in 2..=100, got 1"
        );
        assert_eq!(
            PlotError::NoSeries.to_string(),
            "plot: chart needs at least one series"
        );
        assert_eq!(PlotError::BadData("x").to_string(), "plot: bad data: x");
        assert_eq!(PlotError::BadLayout("y").to_string(), "plot: bad layout: y");
        assert!(matches!(
            ContractError::from(PlotError::Unsupported("x")),
            ContractError::Unsupported("x")
        ));
        assert!(matches!(
            ContractError::from(PlotError::BadData("x")),
            ContractError::Backend(_)
        ));
    }
}
