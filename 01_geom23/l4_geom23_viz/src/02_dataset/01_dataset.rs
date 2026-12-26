//! 数据集：VTK 口径的统一数据模型（`科学数据可视化.md` §5）。
//!
//! 四类数据集各存一份「点 + 单元 + 属性」：
//!
//! - [`DataSet::Image`]：规则体数据（`dims` / `origin` / `spacing`，点由规则现算）；
//! - [`DataSet::Structured`]：结构网格（`dims` 定拓扑，`points` 给弯曲后的坐标）；
//! - [`DataSet::Unstructured`]：非结构网格（显式点表 + 单元表）；
//! - [`DataSet::PolyData`]：多边形表面数据（面 / 线 / 点）。
//!
//! 单元数据 `AttributeData::cell` 的元素顺序与 VTK 一致：**点单元 → 线单元 → 多边形单元**
//! （`PolyData` 即 `verts` → `lines` → `polys`；`Image` / `Structured` 是体素单元）。
//!
//! 与文档 §5 的一处出入：文档把非结构单元写成 `cells: Vec<Cell>`（只列类型），连通性按
//! VTK 口径补成 [`CellRecord`]（`kind` + 点下标）；`Cell` 仍是纯类型枚举。

use crate::error::{Result, VizError};

/// 属性数组的值域。
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    /// 标量：每个元素一个 `f64`。
    Scalars(Vec<f64>),
    /// 向量：每个元素三个分量（着色默认取长度）。
    Vectors(Vec<[f64; 3]>),
    /// 法线：每个元素三个分量（着色默认取长度）。
    Normals(Vec<[f64; 3]>),
    /// 下标：无符号整数。
    Indices(Vec<u64>),
}

impl Values {
    /// 元素个数。
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Scalars(values) => values.len(),
            Self::Vectors(values) | Self::Normals(values) => values.len(),
            Self::Indices(values) => values.len(),
        }
    }

    /// 没有元素。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 逐元素数值：标量原样，向量 / 法线取欧氏长度（`科学数据可视化.md` §9「向量默认按长度着色」），
    /// 下标按 `f64` 展开。
    #[must_use]
    pub fn as_scalars(&self) -> Vec<f64> {
        match self {
            Self::Scalars(values) => values.clone(),
            Self::Vectors(values) | Self::Normals(values) => values
                .iter()
                .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
                .collect(),
            Self::Indices(values) => values.iter().map(|v| *v as f64).collect(),
        }
    }
}

/// 一条属性数组：名字 + 值域。
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    /// 属性名（按名字查着色 / 分类属性）。
    pub name: String,
    /// 逐元素值。
    pub values: Values,
}

impl Array {
    /// 标量数组。
    #[must_use]
    pub fn scalars(name: impl Into<String>, values: Vec<f64>) -> Self {
        Self {
            name: name.into(),
            values: Values::Scalars(values),
        }
    }

    /// 向量数组。
    #[must_use]
    pub fn vectors(name: impl Into<String>, values: Vec<[f64; 3]>) -> Self {
        Self {
            name: name.into(),
            values: Values::Vectors(values),
        }
    }

    /// 法线数组。
    #[must_use]
    pub fn normals(name: impl Into<String>, values: Vec<[f64; 3]>) -> Self {
        Self {
            name: name.into(),
            values: Values::Normals(values),
        }
    }

    /// 下标数组。
    #[must_use]
    pub fn indices(name: impl Into<String>, values: Vec<u64>) -> Self {
        Self {
            name: name.into(),
            values: Values::Indices(values),
        }
    }

    /// 元素个数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// 没有元素。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// 数值范围 `[min, max]`：按 [`Values::as_scalars`] 取数，非有限值不参与；
    /// 没有有限值返回 `None`。
    #[must_use]
    pub fn range(&self) -> Option<[f64; 2]> {
        let mut range: Option<[f64; 2]> = None;
        for value in self.values.as_scalars() {
            if !value.is_finite() {
                continue;
            }
            range = Some(match range {
                None => [value, value],
                Some([lo, hi]) => [lo.min(value), hi.max(value)],
            });
        }
        range
    }
}

/// 属性数据：点属性 + 单元属性。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttributeData {
    /// 点属性（长度 = 点数）。
    pub point: Vec<Array>,
    /// 单元属性（长度 = 单元数，顺序见模块文档）。
    pub cell: Vec<Array>,
}

impl AttributeData {
    /// 按名字取点属性。
    #[must_use]
    pub fn point_array(&self, name: &str) -> Option<&Array> {
        self.point.iter().find(|array| array.name == name)
    }

    /// 按名字取单元属性。
    #[must_use]
    pub fn cell_array(&self, name: &str) -> Option<&Array> {
        self.cell.iter().find(|array| array.name == name)
    }
}

/// 单元类型（VTK 口径）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// 线（2 点）。
    Line,
    /// 三角形（3 点）。
    Triangle,
    /// 四边形（4 点）。
    Quad,
    /// 任意多边形（≥ 3 点）。
    Polygon,
    /// 四面体（4 点）。
    Tetra,
    /// 六面体（8 点）。
    Hexahedron,
    /// 三棱柱（6 点）。
    Wedge,
    /// 四棱锥（5 点）。
    Pyramid,
    /// 单点。
    Vertex,
}

impl Cell {
    /// 一个单元的点数；`Polygon` 不固定返回 `None`。
    #[must_use]
    pub fn point_count(self) -> Option<usize> {
        match self {
            Self::Vertex => Some(1),
            Self::Line => Some(2),
            Self::Triangle => Some(3),
            Self::Quad | Self::Tetra => Some(4),
            Self::Pyramid => Some(5),
            Self::Wedge => Some(6),
            Self::Hexahedron => Some(8),
            Self::Polygon => None,
        }
    }

    /// VTK 类名（错误信息与文档用）。
    #[must_use]
    pub fn vtk_name(self) -> &'static str {
        match self {
            Self::Line => "vtkLine",
            Self::Triangle => "vtkTriangle",
            Self::Quad => "vtkQuad",
            Self::Polygon => "vtkPolygon",
            Self::Tetra => "vtkTetra",
            Self::Hexahedron => "vtkHexahedron",
            Self::Wedge => "vtkWedge",
            Self::Pyramid => "vtkPyramid",
            Self::Vertex => "vtkVertex",
        }
    }

    /// 点下标个数是否合法（`Polygon` 至少 3 个）。
    #[must_use]
    pub fn accepts(self, count: usize) -> bool {
        match self.point_count() {
            Some(expected) => count == expected,
            None => count >= 3,
        }
    }
}

/// 非结构网格的一个单元：类型 + 组成点的下标（顺序按 VTK 单元顶点约定）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellRecord {
    /// 单元类型。
    pub kind: Cell,
    /// 组成点的下标（`< 点数`）。
    pub points: Vec<u32>,
}

impl CellRecord {
    /// 构造并校验点数与类型匹配。
    pub fn new(kind: Cell, points: Vec<u32>) -> Result<Self> {
        if !kind.accepts(points.len()) {
            return Err(VizError::BadDomain(
                "dataset: cell point count does not match its kind",
            ));
        }
        Ok(Self { kind, points })
    }
}

/// 数据集（VTK 四类，`科学数据可视化.md` §5）。
#[derive(Clone, Debug, PartialEq)]
pub enum DataSet {
    /// 规则体数据：点由 `origin + (i, j, k) * spacing` 现算（`i` 最快，`k` 最慢）。
    Image {
        /// 三个轴的网格点数（每个 ≥ 1）。
        dims: [usize; 3],
        /// 原点（米）。
        origin: [f64; 3],
        /// 三个轴的间距（米，非零）。
        spacing: [f64; 3],
        /// 点 / 体素属性。
        data: AttributeData,
    },
    /// 结构网格：`dims` 定拓扑，`points` 给弯曲后的坐标（顺序同 `Image` 的规则下标）。
    Structured {
        /// 三个轴的网格点数（每个 ≥ 1）。
        dims: [usize; 3],
        /// 点坐标（长度 = `dims[0] * dims[1] * dims[2]`）。
        points: Vec<[f64; 3]>,
        /// 点 / 单元属性。
        data: AttributeData,
    },
    /// 非结构网格：显式点表 + 单元表。
    Unstructured {
        /// 点坐标。
        points: Vec<[f64; 3]>,
        /// 单元表（连通性见 [`CellRecord`]）。
        cells: Vec<CellRecord>,
        /// 点 / 单元属性。
        data: AttributeData,
    },
    /// 多边形表面数据：点 + 面 / 线 / 点单元。
    PolyData {
        /// 点坐标。
        points: Vec<[f64; 3]>,
        /// 多边形单元（下标指向 `points`）。
        polys: Vec<Vec<u32>>,
        /// 线单元（折线：相邻两点一连）。
        lines: Vec<Vec<u32>>,
        /// 点单元。
        verts: Vec<Vec<u32>>,
        /// 点 / 单元属性（单元顺序 `verts` → `lines` → `polys`）。
        data: AttributeData,
    },
}

impl DataSet {
    /// 规则体数据构造：`dims` 每个 ≥ 1、`origin` 有限、`spacing` 有限且非零。
    pub fn image(
        dims: [usize; 3],
        origin: [f64; 3],
        spacing: [f64; 3],
        data: AttributeData,
    ) -> Result<Self> {
        if dims.contains(&0) {
            return Err(VizError::BadDomain("dataset: image dims must be >= 1"));
        }
        if origin.iter().any(|v| !v.is_finite())
            || spacing.iter().any(|v| !v.is_finite() || *v == 0.0)
        {
            return Err(VizError::BadDomain(
                "dataset: image origin / spacing must be finite and spacing non-zero",
            ));
        }
        if dims
            .iter()
            .try_fold(1usize, |acc, d| acc.checked_mul(*d))
            .is_none()
        {
            return Err(VizError::BadDomain("dataset: image dims overflow"));
        }
        Ok(Self::Image {
            dims,
            origin,
            spacing,
            data,
        })
    }

    /// 多边形表面数据构造（表面数据的点 / 面 / 线 / 点单元直接给）。
    #[must_use]
    pub fn poly_data(
        points: Vec<[f64; 3]>,
        polys: Vec<Vec<u32>>,
        lines: Vec<Vec<u32>>,
        verts: Vec<Vec<u32>>,
        data: AttributeData,
    ) -> Self {
        Self::PolyData {
            points,
            polys,
            lines,
            verts,
            data,
        }
    }

    /// 数据集类型名（VTK 口径）。
    #[must_use]
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Image { .. } => "vtkImageData",
            Self::Structured { .. } => "vtkStructuredGrid",
            Self::Unstructured { .. } => "vtkUnstructuredGrid",
            Self::PolyData { .. } => "vtkPolyData",
        }
    }

    /// 属性数据（只读）。
    #[must_use]
    pub fn data(&self) -> &AttributeData {
        match self {
            Self::Image { data, .. }
            | Self::Structured { data, .. }
            | Self::Unstructured { data, .. }
            | Self::PolyData { data, .. } => data,
        }
    }

    /// 属性数据（可写）。
    pub fn data_mut(&mut self) -> &mut AttributeData {
        match self {
            Self::Image { data, .. }
            | Self::Structured { data, .. }
            | Self::Unstructured { data, .. }
            | Self::PolyData { data, .. } => data,
        }
    }

    /// 点数（`Image` / `Structured` 为 `dims` 乘积）。
    #[must_use]
    pub fn point_count(&self) -> usize {
        match self {
            Self::Image { dims, .. } | Self::Structured { dims, .. } => {
                dims[0].saturating_mul(dims[1]).saturating_mul(dims[2])
            }
            Self::Unstructured { points, .. } | Self::PolyData { points, .. } => points.len(),
        }
    }

    /// 单元数（`Image` / `Structured` 为体素数；`PolyData` 为点单元 + 线单元 + 多边形单元）。
    #[must_use]
    pub fn cell_count(&self) -> usize {
        match self {
            Self::Image { dims, .. } | Self::Structured { dims, .. } => voxel_count(*dims),
            Self::Unstructured { cells, .. } => cells.len(),
            Self::PolyData {
                polys,
                lines,
                verts,
                ..
            } => verts.len() + lines.len() + polys.len(),
        }
    }

    /// 规则网格下标 `(i, j, k)` 对应的一维下标（`i` 最快）。
    #[must_use]
    pub fn grid_index(dims: [usize; 3], i: usize, j: usize, k: usize) -> usize {
        i + dims[0] * (j + dims[1] * k)
    }

    /// 第 `index` 个点的坐标；越界返回 `None`。`Image` 由规则现算。
    #[must_use]
    pub fn point_at(&self, index: usize) -> Option<[f64; 3]> {
        match self {
            Self::Image {
                dims,
                origin,
                spacing,
                ..
            } => {
                let [nx, ny, nz] = *dims;
                if index >= nx.saturating_mul(ny).saturating_mul(nz) {
                    return None;
                }
                let i = index % nx;
                let j = (index / nx) % ny;
                let k = index / (nx * ny);
                Some([
                    origin[0] + i as f64 * spacing[0],
                    origin[1] + j as f64 * spacing[1],
                    origin[2] + k as f64 * spacing[2],
                ])
            }
            Self::Structured { points, .. }
            | Self::Unstructured { points, .. }
            | Self::PolyData { points, .. } => points.get(index).copied(),
        }
    }

    /// 全部点的坐标（`Image` 按规则展开）。
    #[must_use]
    pub fn points(&self) -> Vec<[f64; 3]> {
        match self {
            Self::Image { .. } => (0..self.point_count())
                .filter_map(|index| self.point_at(index))
                .collect(),
            Self::Structured { points, .. }
            | Self::Unstructured { points, .. }
            | Self::PolyData { points, .. } => points.clone(),
        }
    }

    /// 包围盒 `(min, max)`；没有点（或全为非有限坐标）返回 `None`。
    #[must_use]
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        let points = self.points();
        let mut bounds: Option<([f64; 3], [f64; 3])> = None;
        for p in points {
            if p.iter().any(|v| !v.is_finite()) {
                continue;
            }
            bounds = Some(match bounds {
                None => (p, p),
                Some((lo, hi)) => (
                    [lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])],
                    [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])],
                ),
            });
        }
        bounds
    }

    /// 校验：属性数组长度与点数 / 单元数一致，全部单元下标落在点表内，非结构单元点数与类型匹配。
    pub fn validate(&self) -> Result<()> {
        let points = self.point_count();
        let cells = self.cell_count();
        for array in &self.data().point {
            if array.len() != points {
                return Err(VizError::BadDomain(
                    "dataset: point array length must equal the point count",
                ));
            }
        }
        for array in &self.data().cell {
            if array.len() != cells {
                return Err(VizError::BadDomain(
                    "dataset: cell array length must equal the cell count",
                ));
            }
        }
        match self {
            Self::Image { dims, .. } => {
                if dims.contains(&0) {
                    return Err(VizError::BadDomain("dataset: image dims must be >= 1"));
                }
                Ok(())
            }
            Self::Structured { dims, points, .. } => {
                if dims.contains(&0) {
                    return Err(VizError::BadDomain("dataset: structured dims must be >= 1"));
                }
                let expected = dims[0].saturating_mul(dims[1]).saturating_mul(dims[2]);
                if points.len() != expected {
                    return Err(VizError::BadDomain(
                        "dataset: structured point count must equal dims product",
                    ));
                }
                Ok(())
            }
            Self::Unstructured { points, cells, .. } => {
                for cell in cells {
                    if !cell.kind.accepts(cell.points.len()) {
                        return Err(VizError::BadDomain(
                            "dataset: cell point count does not match its kind",
                        ));
                    }
                    check_indices(&cell.points, points.len())?;
                }
                Ok(())
            }
            Self::PolyData {
                points,
                polys,
                lines,
                verts,
                ..
            } => {
                for poly in polys {
                    if poly.len() < 3 {
                        return Err(VizError::BadDomain(
                            "dataset: polygon needs at least three points",
                        ));
                    }
                    check_indices(poly, points.len())?;
                }
                for line in lines {
                    if line.len() < 2 {
                        return Err(VizError::BadDomain(
                            "dataset: line needs at least two points",
                        ));
                    }
                    check_indices(line, points.len())?;
                }
                for vertex in verts {
                    if vertex.len() != 1 {
                        return Err(VizError::BadDomain(
                            "dataset: vertex cell needs exactly one point",
                        ));
                    }
                    check_indices(vertex, points.len())?;
                }
                Ok(())
            }
        }
    }
}

/// 体素单元数：`(nx-1)(ny-1)(nz-1)`（任一轴只有 1 个点时没有体素）。
pub(crate) fn voxel_count(dims: [usize; 3]) -> usize {
    let [nx, ny, nz] = dims;
    if nx < 2 || ny < 2 || nz < 2 {
        return 0;
    }
    (nx - 1) * (ny - 1) * (nz - 1)
}

fn check_indices(indices: &[u32], point_count: usize) -> Result<()> {
    if indices.iter().any(|index| *index as usize >= point_count) {
        return Err(VizError::BadDomain(
            "dataset: cell index out of point range",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad_with_height() -> DataSet {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ];
        let data = AttributeData {
            point: vec![Array::scalars("height", vec![0.0, 0.0, 1.0, 1.0])],
            cell: vec![],
        };
        DataSet::poly_data(points, vec![vec![0, 1, 2, 3]], vec![], vec![], data)
    }

    #[test]
    fn values_report_lengths_and_scalars() {
        let vectors = Values::Vectors(vec![[3.0, 4.0, 0.0], [0.0, 0.0, 1.0]]);
        assert_eq!(vectors.len(), 2);
        assert!(!vectors.is_empty());
        assert_eq!(vectors.as_scalars(), vec![5.0, 1.0]);
        assert!(Values::Indices(vec![7]).as_scalars() == vec![7.0]);
        assert!(Values::Scalars(vec![]).is_empty());
    }

    #[test]
    fn array_range_ignores_non_finite_values() {
        let array = Array::scalars("v", vec![2.0, f64::NAN, -1.0, f64::INFINITY, 4.0]);
        assert_eq!(array.range(), Some([-1.0, 4.0]));
        assert_eq!(Array::scalars("nan", vec![f64::NAN]).range(), None);
    }

    #[test]
    fn poly_data_validates_and_counts() {
        let data = quad_with_height();
        assert_eq!(data.kind_name(), "vtkPolyData");
        assert_eq!(data.point_count(), 4);
        assert_eq!(data.cell_count(), 1);
        data.validate().unwrap();

        let mut broken = data.clone();
        broken.data_mut().point[0].values = Values::Scalars(vec![0.0, 1.0]);
        assert!(matches!(broken.validate(), Err(VizError::BadDomain(_))));

        let mut bad_index = data.clone();
        if let DataSet::PolyData { polys, .. } = &mut bad_index {
            polys[0][2] = 9;
        }
        assert!(matches!(bad_index.validate(), Err(VizError::BadDomain(_))));
    }

    #[test]
    fn image_generates_points_and_bounds() {
        let image = DataSet::image(
            [2, 2, 2],
            [0.0, 0.0, 0.0],
            [1.0, 2.0, 3.0],
            AttributeData::default(),
        )
        .unwrap();
        assert_eq!(image.point_count(), 8);
        assert_eq!(image.cell_count(), 1);
        assert_eq!(image.point_at(0), Some([0.0, 0.0, 0.0]));
        // i 最快：下标 5 = (1, 0, 1)
        assert_eq!(image.point_at(5), Some([1.0, 0.0, 3.0]));
        assert_eq!(image.point_at(8), None);
        assert_eq!(image.bounds(), Some(([0.0, 0.0, 0.0], [1.0, 2.0, 3.0])));
        image.validate().unwrap();

        assert!(matches!(
            DataSet::image([0, 2, 2], [0.0; 3], [1.0; 3], AttributeData::default()),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            DataSet::image(
                [2, 2, 2],
                [0.0; 3],
                [1.0, 0.0, 1.0],
                AttributeData::default()
            ),
            Err(VizError::BadDomain(_))
        ));
    }

    #[test]
    fn structured_validates_point_count() {
        let dims = [2, 2, 1];
        let structured = DataSet::Structured {
            dims,
            points: vec![[0.0; 3]; 4],
            data: AttributeData::default(),
        };
        structured.validate().unwrap();
        assert_eq!(structured.point_count(), 4);
        assert_eq!(structured.cell_count(), 0);
        let wrong = DataSet::Structured {
            dims,
            points: vec![[0.0; 3]; 3],
            data: AttributeData::default(),
        };
        assert!(matches!(wrong.validate(), Err(VizError::BadDomain(_))));
    }

    #[test]
    fn cell_records_check_arity() {
        assert!(CellRecord::new(Cell::Triangle, vec![0, 1, 2]).is_ok());
        assert!(CellRecord::new(Cell::Polygon, vec![0, 1, 2, 3, 4]).is_ok());
        assert!(CellRecord::new(Cell::Triangle, vec![0, 1]).is_err());
        assert!(CellRecord::new(Cell::Polygon, vec![0, 1]).is_err());
        assert_eq!(Cell::Hexahedron.point_count(), Some(8));
        assert_eq!(Cell::Polygon.point_count(), None);
        assert_eq!(Cell::Triangle.vtk_name(), "vtkTriangle");
    }
}
