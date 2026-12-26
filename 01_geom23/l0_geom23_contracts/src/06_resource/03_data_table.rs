//! 数据表契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。
//!
//! 要点：列名、类型、零拷贝切片。仪表盘与节点检查器共用。

/// 列类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    /// UTF-8 文本。
    Text,
    /// 64 位整数。
    Int,
    /// 64 位浮点。
    Float,
    /// 布尔。
    Bool,
    /// 时间码（§2.5）。
    Time,
    /// 路径（SdfPath 风格）。
    Path,
}

/// 一列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// 列名。
    pub name: String,
    /// 列类型。
    pub kind: ColumnKind,
}

/// 表结构。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataTableDesc {
    /// 列定义。
    pub columns: Vec<Column>,
    /// 行数。
    pub row_count: u32,
}

/// 只读数据表访问。
pub trait DataTable {
    /// 表结构。
    fn desc(&self) -> &DataTableDesc;

    /// 取第 `column` 列的零拷贝字节切片；越界返回空切片。
    fn slice(&self, column: usize) -> &[u8];
}
