//! 多边形映射：把数据集变成显示网格（多边形），并按数值属性着色
//! （`科学数据可视化.md` §4「mapper」/ §6「映射」/ §8 显示类型 / §9 查找表）。
//!
//! 口径：
//!
//! - 显示网格 [`DisplayMesh`]：点 + 面 / 线 / 点单元 + **逐点颜色**（线性 RGBA 非预乘，与点等长）；
//! - 几何整理（等价 `vtkGeometryFilter` 的取外表面）：
//!   `PolyData` 原样；`Image` / `Structured` 取六个外边界（四边形，绕序朝外）；
//!   `Unstructured` 逐单元展开（四面体 → 4 三角形、六面体 → 6 四边形、三棱柱 → 2 三角形 + 3 四边形、
//!   四棱锥 → 1 四边形 + 4 三角形）；
//! - 着色属性由 [`PolyDataMapper`] 指定：按点属性（逐点）或按单元属性（摊到组成点，共用点取先出现的单元）；
//!   值域一律经 [`LookupTable`]：`None` 属性不着色（统一 [`DEFAULT_COLOR`]），颜色表默认 VTK 色相表，
//!   范围默认取该属性当前数据的范围；向量 / 法线按长度着色，`NaN` 用 `nan_color`；
//! - 显示网格只生成一份，多个角色共享（由 `pipeline` 持有）；
//! - [`DisplayMesh::to_mesh`] 按角色的表示方式（面 / 线框 / 点）折成契约 `Mesh` 并写入
//!   `primvars:displayColor`（逐顶点），供 `scene3d` 节点保存。

use std::collections::HashSet;

use geom23_contracts::base::Color4;
use geom23_contracts::mesh::{Interpolation, Mesh, PrimvarData, PrimvarValues};

use crate::actor::Representation;
use crate::dataset::{DataSet, Values};
use crate::error::{Result, VizError};
use crate::lut::LookupTable;

/// 不着色时的统一颜色（线性 RGBA，非预乘）。
pub const DEFAULT_COLOR: [f32; 4] = [0.9, 0.9, 0.9, 1.0];

/// 显示网格上的 primvar 名（逐顶点颜色，对齐 USD 口径）。
pub const DISPLAY_COLOR_PRIMVAR: &str = "primvars:displayColor";

/// 着色属性取自点属性还是单元属性。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScalarSource {
    /// 点属性：逐点着色（案例里的球面高度）。
    #[default]
    Point,
    /// 单元属性：逐单元着色，摊到组成点上。
    Cell,
}

/// 多边形映射配置：取哪个属性、按点还是按单元、用哪张查找表。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PolyDataMapper {
    scalar: Option<String>,
    scalar_source: ScalarSource,
    lut: LookupTable,
}

impl PolyDataMapper {
    /// 不着色的映射（统一 [`DEFAULT_COLOR`]）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 按点属性 `name` 着色。
    #[must_use]
    pub fn with_scalar(name: impl Into<String>) -> Self {
        Self {
            scalar: Some(name.into()),
            scalar_source: ScalarSource::Point,
            lut: LookupTable::default(),
        }
    }

    /// 按单元属性 `name` 着色。
    #[must_use]
    pub fn with_cell_scalar(name: impl Into<String>) -> Self {
        Self {
            scalar: Some(name.into()),
            scalar_source: ScalarSource::Cell,
            lut: LookupTable::default(),
        }
    }

    /// 着色属性名（`None` = 不着色）。
    #[must_use]
    pub fn scalar(&self) -> Option<&str> {
        self.scalar.as_deref()
    }

    /// 着色属性取自点还是单元。
    #[must_use]
    pub fn scalar_source(&self) -> ScalarSource {
        self.scalar_source
    }

    /// 查找表。
    #[must_use]
    pub fn lookup_table(&self) -> &LookupTable {
        &self.lut
    }

    /// 更换着色属性（`None` 关闭着色；来源与查找表保持不变）。
    pub fn set_scalar(&mut self, name: Option<String>) {
        self.scalar = name;
    }

    /// 更换着色来源（点 / 单元）。
    pub fn set_scalar_source(&mut self, source: ScalarSource) {
        self.scalar_source = source;
    }

    /// 更换查找表（颜色表 / 数值范围 / 翻转）。
    pub fn set_lookup_table(&mut self, lut: LookupTable) {
        self.lut = lut;
    }

    /// 映射：数据集 → 显示网格（多边形 + 逐点颜色）。
    pub fn map(&self, data: &DataSet) -> Result<DisplayMesh> {
        data.validate()?;
        let geo = surface_parts(data)?;
        let (colors, scalar_name, scalar_range) = match &self.scalar {
            None => (vec![DEFAULT_COLOR; geo.points.len()], None, None),
            Some(name) => {
                let (colors, range) = self.colorize(data, &geo, name)?;
                (colors, Some(name.clone()), Some(range))
            }
        };
        Ok(DisplayMesh {
            points: geo.points,
            polys: geo.polys,
            lines: geo.lines,
            verts: geo.verts,
            colors,
            scalar_name,
            scalar_range,
        })
    }

    /// 按属性给显示网格的每个点取色，返回（逐点颜色，生效数值范围）。
    fn colorize(
        &self,
        data: &DataSet,
        geo: &GeoParts,
        name: &str,
    ) -> Result<(Vec<[f32; 4]>, [f64; 2])> {
        let array = match self.scalar_source {
            ScalarSource::Point => data.data().point_array(name),
            ScalarSource::Cell => data.data().cell_array(name),
        }
        .ok_or(VizError::BadDomain("mapper: scalar array not found"))?;
        let lut = &self.lut;
        let data_range = array.range().unwrap_or([0.0, 0.0]);
        let resolved = lut.effective_range(data_range)?;
        let colors = match self.scalar_source {
            ScalarSource::Point => {
                let scalars = array.values.as_scalars();
                geo.point_src
                    .iter()
                    .map(|source| lut.map(scalars[*source], data_range))
                    .collect::<Result<Vec<[f32; 4]>>>()?
            }
            ScalarSource::Cell => {
                let cell_colors = lut.map_values(&array.values.as_scalars(), data_range)?;
                cell_colors_to_points(geo, &cell_colors, lut.nan_color)
            }
        };
        Ok((colors, resolved))
    }
}

/// 单元颜色摊到点上：共用点取先出现的单元；没有任何单元用到的点用 `fallback`。
fn cell_colors_to_points(
    geo: &GeoParts,
    cell_colors: &[[f32; 4]],
    fallback: [f32; 4],
) -> Vec<[f32; 4]> {
    let mut per_point: Vec<Option<[f32; 4]>> = vec![None; geo.points.len()];
    let groups = [
        (&geo.verts, &geo.vert_cell),
        (&geo.lines, &geo.line_cell),
        (&geo.polys, &geo.poly_cell),
    ];
    for (cells, cell_ids) in groups {
        for (cell, cell_id) in cells.iter().zip(cell_ids.iter()) {
            let Some(color) = cell_colors.get(*cell_id) else {
                continue;
            };
            for point in cell {
                if let Some(slot) = per_point.get_mut(*point as usize) {
                    if slot.is_none() {
                        *slot = Some(*color);
                    }
                }
            }
        }
    }
    per_point
        .into_iter()
        .map(|color| color.unwrap_or(fallback))
        .collect()
}

/// 显示网格：映射的产物（点 + 单元 + 逐点颜色），可被多个角色共享。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayMesh {
    /// 点坐标。
    pub points: Vec<[f64; 3]>,
    /// 多边形单元。
    pub polys: Vec<Vec<u32>>,
    /// 线单元。
    pub lines: Vec<Vec<u32>>,
    /// 点单元。
    pub verts: Vec<Vec<u32>>,
    /// 逐点颜色（线性 RGBA，非预乘），与 `points` 等长。
    pub colors: Vec<[f32; 4]>,
    /// 着色用的属性名（不着色为 `None`）。
    pub scalar_name: Option<String>,
    /// 生效的数值范围 `[min, max]`（着色时）。
    pub scalar_range: Option<[f64; 2]>,
}

impl DisplayMesh {
    /// 点数。
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.points.len()
    }

    /// 多边形数。
    #[must_use]
    pub fn poly_count(&self) -> usize {
        self.polys.len()
    }

    /// 没有点也没有单元。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
            && self.polys.is_empty()
            && self.lines.is_empty()
            && self.verts.is_empty()
    }

    /// 包围盒 `(min, max)`；没有有限点返回 `None`。
    #[must_use]
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        let mut bounds: Option<([f64; 3], [f64; 3])> = None;
        for p in &self.points {
            if p.iter().any(|v| !v.is_finite()) {
                continue;
            }
            bounds = Some(match bounds {
                None => (*p, *p),
                Some((lo, hi)) => (
                    [lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])],
                    [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])],
                ),
            });
        }
        bounds
    }

    /// 按角色的表示方式折成契约 `Mesh`（`points` + 单元 + `primvars:displayColor` 逐顶点颜色）。
    ///
    /// - `Surface`：多边形；没有多边形时退到线，再退到点；
    /// - `Wireframe`：多边形与折线的边（去重后的两点单元）；
    /// - `Points`：被单元引用到的每个点一个单点单元（没有任何单元时取全部点）。
    #[must_use]
    pub fn to_mesh(&self, representation: Representation) -> Mesh {
        let cells = self.cells_for(representation);
        let mut face_vertex_counts = Vec::with_capacity(cells.len());
        let mut face_vertex_indices = Vec::new();
        for cell in &cells {
            face_vertex_counts.push(cell.len() as u32);
            face_vertex_indices.extend_from_slice(cell);
        }
        let colors = (0..self.points.len())
            .map(|index| {
                let c = self.colors.get(index).copied().unwrap_or(DEFAULT_COLOR);
                Color4::new(c[0], c[1], c[2], c[3])
            })
            .collect();
        Mesh {
            points: self.points.clone(),
            face_vertex_counts,
            face_vertex_indices,
            primvars: vec![PrimvarData {
                name: DISPLAY_COLOR_PRIMVAR.to_string(),
                interpolation: Interpolation::Vertex,
                values: PrimvarValues::Color(colors),
            }],
            ..Mesh::new()
        }
    }

    /// 按表示方式挑出要画的单元。
    fn cells_for(&self, representation: Representation) -> Vec<Vec<u32>> {
        let mut cells: Vec<Vec<u32>> = Vec::new();
        match representation {
            Representation::Surface => {
                if !self.polys.is_empty() {
                    cells.extend(self.polys.iter().cloned());
                } else if !self.lines.is_empty() {
                    cells.extend(self.lines.iter().cloned());
                } else {
                    cells.extend(self.verts.iter().cloned());
                }
            }
            Representation::Wireframe => {
                let mut seen: HashSet<(u32, u32)> = HashSet::new();
                let mut push_edge = |a: u32, b: u32, cells: &mut Vec<Vec<u32>>| {
                    if a == b {
                        return;
                    }
                    let key = if a <= b { (a, b) } else { (b, a) };
                    if seen.insert(key) {
                        cells.push(vec![a, b]);
                    }
                };
                for poly in &self.polys {
                    if poly.len() < 2 {
                        continue;
                    }
                    for (index, &current) in poly.iter().enumerate() {
                        let next = poly[(index + 1) % poly.len()];
                        push_edge(current, next, &mut cells);
                    }
                }
                for line in &self.lines {
                    for pair in line.windows(2) {
                        push_edge(pair[0], pair[1], &mut cells);
                    }
                }
            }
            Representation::Points => {
                let mut used = vec![false; self.points.len()];
                for cell in self.polys.iter().chain(&self.lines).chain(&self.verts) {
                    for index in cell {
                        if let Some(slot) = used.get_mut(*index as usize) {
                            *slot = true;
                        }
                    }
                }
                let any = used.iter().any(|flag| *flag);
                for (index, flag) in used.iter().enumerate() {
                    if *flag || !any {
                        cells.push(vec![index as u32]);
                    }
                }
            }
        }
        cells
    }
}

/// 几何整理结果：显示点 / 单元，以及回指源数据的下标（着色用）。
pub(crate) struct GeoParts {
    /// 显示网格的点。
    pub(crate) points: Vec<[f64; 3]>,
    /// 每个显示点对应的源点下标（`Image` / `Structured` 的边界点才会被收进来）。
    pub(crate) point_src: Vec<usize>,
    /// 多边形单元。
    pub(crate) polys: Vec<Vec<u32>>,
    /// 每个多边形对应的源单元下标（体素 / 单元表 / `PolyData` 的全局单元序号）。
    pub(crate) poly_cell: Vec<usize>,
    /// 线单元。
    pub(crate) lines: Vec<Vec<u32>>,
    /// 每条线对应的源单元下标。
    pub(crate) line_cell: Vec<usize>,
    /// 点单元。
    pub(crate) verts: Vec<Vec<u32>>,
    /// 每个点单元对应的源单元下标。
    pub(crate) vert_cell: Vec<usize>,
}

/// 把任意数据集整理成多边形几何（`PolyData` 原样；规则网格取六个外边界；非结构逐单元展开）。
pub(crate) fn surface_parts(data: &DataSet) -> Result<GeoParts> {
    match data {
        DataSet::PolyData {
            points,
            polys,
            lines,
            verts,
            ..
        } => {
            // 单元顺序与 VTK 一致：点单元 → 线单元 → 多边形单元。
            let base_lines = verts.len();
            let base_polys = verts.len() + lines.len();
            Ok(GeoParts {
                points: points.clone(),
                point_src: (0..points.len()).collect(),
                polys: polys.clone(),
                poly_cell: (0..polys.len()).map(|i| base_polys + i).collect(),
                lines: lines.clone(),
                line_cell: (0..lines.len()).map(|i| base_lines + i).collect(),
                verts: verts.clone(),
                vert_cell: (0..verts.len()).collect(),
            })
        }
        DataSet::Image {
            dims,
            origin,
            spacing,
            ..
        } => grid_surface(*dims, |i, j, k| {
            [
                origin[0] + i as f64 * spacing[0],
                origin[1] + j as f64 * spacing[1],
                origin[2] + k as f64 * spacing[2],
            ]
        }),
        DataSet::Structured { dims, points, .. } => {
            let point_count = dims[0].saturating_mul(dims[1]).saturating_mul(dims[2]);
            if points.len() != point_count {
                return Err(VizError::BadDomain(
                    "mapper: structured point count must equal dims product",
                ));
            }
            grid_surface(*dims, |i, j, k| points[DataSet::grid_index(*dims, i, j, k)])
        }
        DataSet::Unstructured { points, cells, .. } => {
            let mut geo = GeoParts {
                points: points.clone(),
                point_src: (0..points.len()).collect(),
                polys: Vec::new(),
                poly_cell: Vec::new(),
                lines: Vec::new(),
                line_cell: Vec::new(),
                verts: Vec::new(),
                vert_cell: Vec::new(),
            };
            for (cell_id, cell) in cells.iter().enumerate() {
                let p = &cell.points;
                let mut push_poly = |face: Vec<u32>| {
                    geo.polys.push(face);
                    geo.poly_cell.push(cell_id);
                };
                match cell.kind {
                    crate::dataset::Cell::Vertex => {
                        geo.verts.push(p.clone());
                        geo.vert_cell.push(cell_id);
                    }
                    crate::dataset::Cell::Line => {
                        geo.lines.push(p.clone());
                        geo.line_cell.push(cell_id);
                    }
                    crate::dataset::Cell::Triangle
                    | crate::dataset::Cell::Quad
                    | crate::dataset::Cell::Polygon => push_poly(p.clone()),
                    crate::dataset::Cell::Tetra => {
                        // VTK 顶点约定：0/1/2 为底面、3 为对顶点。
                        for [a, b, c] in [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
                            push_poly(vec![p[a], p[b], p[c]]);
                        }
                    }
                    crate::dataset::Cell::Hexahedron => {
                        // 0..=3 底面、4..=7 顶面，对应顶点相连。
                        for face in [
                            [0, 3, 2, 1],
                            [4, 5, 6, 7],
                            [0, 1, 5, 4],
                            [1, 2, 6, 5],
                            [2, 3, 7, 6],
                            [3, 0, 4, 7],
                        ] {
                            push_poly(face.iter().map(|slot| p[*slot]).collect());
                        }
                    }
                    crate::dataset::Cell::Wedge => {
                        // 0/1/2 下三角形、3/4/5 上三角形。
                        push_poly(vec![p[0], p[2], p[1]]);
                        push_poly(vec![p[3], p[4], p[5]]);
                        for face in [[0, 1, 4, 3], [1, 2, 5, 4], [2, 0, 3, 5]] {
                            push_poly(face.iter().map(|slot| p[*slot]).collect());
                        }
                    }
                    crate::dataset::Cell::Pyramid => {
                        // 0..=3 底面、4 为锥顶。
                        push_poly(vec![p[0], p[3], p[2], p[1]]);
                        for face in [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]] {
                            push_poly(face.iter().map(|slot| p[*slot]).collect());
                        }
                    }
                }
            }
            Ok(geo)
        }
    }
}

/// 规则网格（`Image` / `Structured`）取外表面：六个外边界，绕序朝外；只收边界点。
fn grid_surface<F>(dims: [usize; 3], point_of: F) -> Result<GeoParts>
where
    F: Fn(usize, usize, usize) -> [f64; 3],
{
    let [nx, ny, nz] = dims;
    if nx < 2 || ny < 2 || nz < 2 {
        return Err(VizError::BadDomain(
            "mapper: image / structured surface needs dims >= 2 on every axis",
        ));
    }
    let total = nx * ny * nz;
    let mut lookup = vec![u32::MAX; total];
    let mut geo = GeoParts {
        points: Vec::new(),
        point_src: Vec::new(),
        polys: Vec::new(),
        poly_cell: Vec::new(),
        lines: Vec::new(),
        line_cell: Vec::new(),
        verts: Vec::new(),
        vert_cell: Vec::new(),
    };
    let mut vertex = |i: usize, j: usize, k: usize, geo: &mut GeoParts| -> u32 {
        let src = DataSet::grid_index(dims, i, j, k);
        let slot = lookup[src];
        if slot != u32::MAX {
            return slot;
        }
        let index = geo.points.len() as u32;
        lookup[src] = index;
        geo.points.push(point_of(i, j, k));
        geo.point_src.push(src);
        index
    };
    let (vx, vy, vz) = (nx - 1, ny - 1, nz - 1);
    let voxel = |i: usize, j: usize, k: usize| -> usize { i + vx * (j + vy * k) };

    // k = 0（-Z）与 k = nz-1（+Z）
    for j in 0..vy {
        for i in 0..vx {
            let quad = [
                vertex(i, j, 0, &mut geo),
                vertex(i, j + 1, 0, &mut geo),
                vertex(i + 1, j + 1, 0, &mut geo),
                vertex(i + 1, j, 0, &mut geo),
            ];
            geo.polys.push(quad.to_vec());
            geo.poly_cell.push(voxel(i, j, 0));

            let quad = [
                vertex(i, j, vz, &mut geo),
                vertex(i + 1, j, vz, &mut geo),
                vertex(i + 1, j + 1, vz, &mut geo),
                vertex(i, j + 1, vz, &mut geo),
            ];
            geo.polys.push(quad.to_vec());
            geo.poly_cell.push(voxel(i, j, vz - 1));
        }
    }
    // j = 0（-Y）与 j = ny-1（+Y）
    for k in 0..vz {
        for i in 0..vx {
            let quad = [
                vertex(i, 0, k, &mut geo),
                vertex(i + 1, 0, k, &mut geo),
                vertex(i + 1, 0, k + 1, &mut geo),
                vertex(i, 0, k + 1, &mut geo),
            ];
            geo.polys.push(quad.to_vec());
            geo.poly_cell.push(voxel(i, 0, k));

            let quad = [
                vertex(i, vy, k, &mut geo),
                vertex(i, vy, k + 1, &mut geo),
                vertex(i + 1, vy, k + 1, &mut geo),
                vertex(i + 1, vy, k, &mut geo),
            ];
            geo.polys.push(quad.to_vec());
            geo.poly_cell.push(voxel(i, vy - 1, k));
        }
    }
    // i = 0（-X）与 i = nx-1（+X）
    for k in 0..vz {
        for j in 0..vy {
            let quad = [
                vertex(0, j, k, &mut geo),
                vertex(0, j, k + 1, &mut geo),
                vertex(0, j + 1, k + 1, &mut geo),
                vertex(0, j + 1, k, &mut geo),
            ];
            geo.polys.push(quad.to_vec());
            geo.poly_cell.push(voxel(0, j, k));

            let quad = [
                vertex(vx, j, k, &mut geo),
                vertex(vx, j + 1, k, &mut geo),
                vertex(vx, j + 1, k + 1, &mut geo),
                vertex(vx, j, k + 1, &mut geo),
            ];
            geo.polys.push(quad.to_vec());
            geo.poly_cell.push(voxel(vx - 1, j, k));
        }
    }
    Ok(geo)
}

/// 按源下标重排 / 裁剪一条属性数组（`GeometryFilter` 整理点 / 单元属性用）。
pub(crate) fn gather_values(values: &Values, indices: &[usize]) -> Values {
    match values {
        Values::Scalars(source) => Values::Scalars(indices.iter().map(|i| source[*i]).collect()),
        Values::Vectors(source) => Values::Vectors(indices.iter().map(|i| source[*i]).collect()),
        Values::Normals(source) => Values::Normals(indices.iter().map(|i| source[*i]).collect()),
        Values::Indices(source) => Values::Indices(indices.iter().map(|i| source[*i]).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset::{Array, AttributeData, CellRecord};

    fn approx(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-6)
    }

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
    fn poly_data_maps_to_blue_low_and_red_high() {
        let mapper = PolyDataMapper::with_scalar("height");
        let mesh = mapper.map(&quad_with_height()).unwrap();
        assert_eq!(mesh.point_count(), 4);
        assert_eq!(mesh.poly_count(), 1);
        assert_eq!(mesh.scalar_name.as_deref(), Some("height"));
        assert_eq!(mesh.scalar_range, Some([0.0, 1.0]));
        assert!(approx(mesh.colors[0], [0.0, 0.0, 1.0, 1.0]));
        assert!(approx(mesh.colors[1], [0.0, 0.0, 1.0, 1.0]));
        assert!(approx(mesh.colors[2], [1.0, 0.0, 0.0, 1.0]));
        assert!(approx(mesh.colors[3], [1.0, 0.0, 0.0, 1.0]));
        assert_eq!(mesh.bounds(), Some(([0.0, 0.0, 0.0], [1.0, 0.0, 1.0])));
    }

    #[test]
    fn mapper_without_scalar_uses_default_colour() {
        let mesh = PolyDataMapper::new().map(&quad_with_height()).unwrap();
        assert_eq!(mesh.scalar_name, None);
        assert_eq!(mesh.scalar_range, None);
        assert!(mesh.colors.iter().all(|c| *c == DEFAULT_COLOR));
    }

    #[test]
    fn lookup_table_range_and_invert_reach_mapper() {
        let mut mapper = PolyDataMapper::with_scalar("height");
        mapper.set_lookup_table(LookupTable::hue().with_range([0.0, 2.0]).inverted());
        let mesh = mapper.map(&quad_with_height()).unwrap();
        assert_eq!(mesh.scalar_range, Some([0.0, 2.0]));
        // 0 → 翻转后为红，1 → 翻转后为绿
        assert!(approx(mesh.colors[0], [1.0, 0.0, 0.0, 1.0]));
        let green = [0.0, 1.0, 0.0, 1.0];
        assert!((mesh.colors[2][1] - green[1]).abs() < 1e-6);
        assert!(mesh.colors[2][0] < 1e-6);
    }

    #[test]
    fn image_surface_has_six_outward_quads_and_colours_by_point() {
        let dims = [2, 2, 2];
        let data = AttributeData {
            point: vec![Array::scalars(
                "z",
                (0..8).map(|idx| (idx / 4) as f64).collect(),
            )],
            cell: vec![],
        };
        let image = DataSet::image(dims, [0.0; 3], [1.0; 3], data).unwrap();
        let mesh = PolyDataMapper::with_scalar("z").map(&image).unwrap();
        assert_eq!(mesh.point_count(), 8);
        assert_eq!(mesh.poly_count(), 6);
        assert!(mesh.colors.iter().all(|c| c[3] == 1.0));
        // 下半（k=0，源点 0..4）蓝，上半（k=1，源点 4..8）红
        let blue = mesh
            .points
            .iter()
            .zip(&mesh.colors)
            .filter(|(p, _)| p[2] == 0.0)
            .all(|(_, c)| approx(*c, [0.0, 0.0, 1.0, 1.0]));
        let red = mesh
            .points
            .iter()
            .zip(&mesh.colors)
            .filter(|(p, _)| p[2] == 1.0)
            .all(|(_, c)| approx(*c, [1.0, 0.0, 0.0, 1.0]));
        assert!(blue && red);
        assert_eq!(mesh.bounds(), Some(([0.0; 3], [1.0; 3])));
    }

    #[test]
    fn image_surface_face_normals_point_outward() {
        let image =
            DataSet::image([2, 2, 2], [0.0; 3], [1.0; 3], AttributeData::default()).unwrap();
        let mesh = PolyDataMapper::new().map(&image).unwrap();
        let centre = [0.5, 0.5, 0.5];
        for face in &mesh.polys {
            let a = mesh.points[face[0] as usize];
            let b = mesh.points[face[1] as usize];
            let c = mesh.points[face[2] as usize];
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let mid = [
                (a[0] + b[0] + c[0]) / 3.0 - centre[0],
                (a[1] + b[1] + c[1]) / 3.0 - centre[1],
                (a[2] + b[2] + c[2]) / 3.0 - centre[2],
            ];
            let dot = n[0] * mid[0] + n[1] * mid[1] + n[2] * mid[2];
            assert!(dot > 0.0, "face normal should point away from the centre");
        }
    }

    #[test]
    fn structured_surface_uses_given_points() {
        let dims = [2, 2, 2];
        let points: Vec<[f64; 3]> = (0..8)
            .map(|idx| {
                let i = idx % 2;
                let j = (idx / 2) % 2;
                let k = idx / 4;
                [i as f64, j as f64, k as f64 * 2.0]
            })
            .collect();
        let structured = DataSet::Structured {
            dims,
            points,
            data: AttributeData::default(),
        };
        let mesh = PolyDataMapper::new().map(&structured).unwrap();
        assert_eq!(mesh.point_count(), 8);
        assert_eq!(mesh.poly_count(), 6);
        assert_eq!(mesh.bounds(), Some(([0.0, 0.0, 0.0], [1.0, 1.0, 2.0])));
    }

    #[test]
    fn flat_or_thin_grid_surface_is_rejected() {
        let image =
            DataSet::image([2, 2, 1], [0.0; 3], [1.0; 3], AttributeData::default()).unwrap();
        assert!(matches!(
            PolyDataMapper::new().map(&image),
            Err(VizError::BadDomain(_))
        ));
    }

    #[test]
    fn unstructured_cells_expand_to_polygons() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let cells = vec![CellRecord::new(crate::dataset::Cell::Tetra, vec![0, 1, 2, 3]).unwrap()];
        let data = AttributeData::default();
        let tetra = DataSet::Unstructured {
            points,
            cells,
            data,
        };
        let mesh = PolyDataMapper::new().map(&tetra).unwrap();
        assert_eq!(mesh.poly_count(), 4);
        assert!(mesh.polys.iter().all(|face| face.len() == 3));

        // 线 + 点单元
        let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let cells = vec![
            CellRecord::new(crate::dataset::Cell::Line, vec![0, 1]).unwrap(),
            CellRecord::new(crate::dataset::Cell::Vertex, vec![2]).unwrap(),
        ];
        let mesh = PolyDataMapper::new()
            .map(&DataSet::Unstructured {
                points,
                cells,
                data: AttributeData::default(),
            })
            .unwrap();
        assert_eq!(mesh.lines.len(), 1);
        assert_eq!(mesh.verts.len(), 1);
        assert!(mesh.polys.is_empty());
    }

    #[test]
    fn cell_scalars_colour_each_cell() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [2.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
        ];
        let data = AttributeData {
            point: vec![],
            cell: vec![Array::scalars("part", vec![0.0, 1.0])],
        };
        let data_set = DataSet::poly_data(
            points,
            vec![vec![0, 1, 2], vec![3, 4, 5]],
            vec![],
            vec![],
            data,
        );
        let mapper = PolyDataMapper::with_cell_scalar("part");
        assert_eq!(mapper.scalar_source(), ScalarSource::Cell);
        let mesh = mapper.map(&data_set).unwrap();
        assert_eq!(mesh.scalar_range, Some([0.0, 1.0]));
        assert!(mesh.colors[..3]
            .iter()
            .all(|c| approx(*c, [0.0, 0.0, 1.0, 1.0])));
        assert!(mesh.colors[3..]
            .iter()
            .all(|c| approx(*c, [1.0, 0.0, 0.0, 1.0])));
    }

    #[test]
    fn vectors_use_magnitude_and_nan_uses_nan_colour() {
        let points = vec![[0.0, 0.0, 0.0]; 3];
        let data = AttributeData {
            point: vec![Array::vectors(
                "velocity",
                vec![[1.0, 0.0, 0.0], [3.0, 4.0, 0.0], [f64::NAN, 0.0, 0.0]],
            )],
            cell: vec![],
        };
        let data_set = DataSet::poly_data(
            points.clone(),
            vec![],
            vec![],
            vec![vec![0], vec![1], vec![2]],
            data,
        );
        let mesh = PolyDataMapper::with_scalar("velocity")
            .map(&data_set)
            .unwrap();
        assert_eq!(mesh.scalar_range, Some([1.0, 5.0]));
        assert!(approx(mesh.colors[0], [0.0, 0.0, 1.0, 1.0]));
        assert!(approx(mesh.colors[1], [1.0, 0.0, 0.0, 1.0]));
        assert_eq!(mesh.colors[2], LookupTable::default().nan_color);
    }

    #[test]
    fn missing_or_mismatched_scalar_reports_error() {
        let data_set = quad_with_height();
        assert!(matches!(
            PolyDataMapper::with_scalar("nope").map(&data_set),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            PolyDataMapper::with_cell_scalar("height").map(&data_set),
            Err(VizError::BadDomain(_))
        ));
        let mut bad = data_set.clone();
        bad.data_mut().point[0].values = Values::Scalars(vec![0.0]);
        assert!(matches!(
            PolyDataMapper::with_scalar("height").map(&bad),
            Err(VizError::BadDomain(_))
        ));
    }

    #[test]
    fn to_mesh_respects_representation_and_carries_colours() {
        let mesh = PolyDataMapper::with_scalar("height")
            .map(&quad_with_height())
            .unwrap();

        let surface = mesh.to_mesh(Representation::Surface);
        assert_eq!(surface.face_count(), 1);
        assert_eq!(surface.face(0).unwrap(), &[0, 1, 2, 3]);
        assert_eq!(surface.vertex_count(), 4);
        let PrimvarValues::Color(colors) = &surface.primvars[0].values else {
            panic!("displayColor should be a colour primvar");
        };
        assert_eq!(surface.primvars[0].name, DISPLAY_COLOR_PRIMVAR);
        assert_eq!(surface.primvars[0].interpolation, Interpolation::Vertex);
        assert_eq!(colors.len(), 4);
        assert_eq!(colors[0], Color4::new(0.0, 0.0, 1.0, 1.0));
        assert_eq!(colors[2], Color4::new(1.0, 0.0, 0.0, 1.0));

        let wire = mesh.to_mesh(Representation::Wireframe);
        assert_eq!(wire.face_count(), 4);
        assert!(wire.face_vertex_counts.iter().all(|count| *count == 2));

        let points = mesh.to_mesh(Representation::Points);
        assert_eq!(points.face_count(), 4);
        assert!(points.face_vertex_counts.iter().all(|count| *count == 1));
        assert_eq!(points.points.len(), 4);
    }

    #[test]
    fn minimal_case_sphere_coloured_by_height_matches_hue_table() {
        use geom23_mesh::sphere::{self, SphereSpec};

        // 案例数据：一个球面（`geom23_mesh` 现成球），每个点带一个数值（Z 高度）。
        let sphere = sphere::build(&SphereSpec::default()).unwrap();
        let points = sphere.points.clone();
        let polys: Vec<Vec<u32>> = (0..sphere.face_vertex_counts.len())
            .map(|face| sphere.face(face as u32).unwrap().to_vec())
            .collect();
        let heights: Vec<f64> = points.iter().map(|p| p[2]).collect();
        let range = Array::scalars("height", heights.clone()).range().unwrap();
        let data = AttributeData {
            point: vec![Array::scalars("height", heights.clone())],
            cell: vec![],
        };
        let data_set = DataSet::poly_data(points.clone(), polys.clone(), vec![], vec![], data);

        // 映射：按点属性 height 着色（默认 VTK 色相表，范围取数据范围）。
        let display = PolyDataMapper::with_scalar("height")
            .map(&data_set)
            .unwrap();
        assert_eq!(display.point_count(), points.len());
        assert_eq!(display.poly_count(), polys.len());
        assert_eq!(display.scalar_name.as_deref(), Some("height"));
        assert_eq!(display.scalar_range, Some(range));

        let lut = LookupTable::hue();
        for (z, color) in heights.iter().zip(&display.colors) {
            assert!(approx(*color, lut.map(*z, range).unwrap()));
        }
        let lowest = points
            .iter()
            .zip(&display.colors)
            .min_by(|a, b| a.0[2].partial_cmp(&b.0[2]).unwrap())
            .unwrap();
        let highest = points
            .iter()
            .zip(&display.colors)
            .max_by(|a, b| a.0[2].partial_cmp(&b.0[2]).unwrap())
            .unwrap();
        assert_eq!(lowest.1, &[0.0, 0.0, 1.0, 1.0], "最低处为蓝色");
        assert_eq!(highest.1, &[1.0, 0.0, 0.0, 1.0], "最高处为红色");

        // 图例：颜色条带数据名称与数值范围，数值范围与数据一致。
        let bar = lut.color_bar("height", range, 5).unwrap();
        assert_eq!(bar.title, "height");
        assert_eq!(bar.range, range);
        assert_eq!(bar.len(), 5);
        assert_eq!(bar.colors[0], [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(bar.colors[4], [1.0, 0.0, 0.0, 1.0]);

        // 角色放入 3D 场景：面 / 线框 / 点三种表示都能建出节点。
        let mut scene = geom23_scene3d::Scene3d::new();
        for representation in [
            Representation::Surface,
            Representation::Wireframe,
            Representation::Points,
        ] {
            let actor = crate::actor::Actor::new().with_representation(representation);
            crate::scene::add_actor(&mut scene, &display, &actor).unwrap();
        }
        assert_eq!(scene.node_count(), 1 + 3 * 2);
    }

    #[test]
    fn shared_points_in_wireframe_edges_are_not_duplicated() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let data = DataSet::poly_data(
            points,
            vec![vec![0, 1, 2], vec![0, 2, 3]],
            vec![],
            vec![],
            AttributeData::default(),
        );
        let mesh = PolyDataMapper::new().map(&data).unwrap();
        let wire = mesh.to_mesh(Representation::Wireframe);
        // 两个三角形共享边 0-2：共 5 条不同边
        assert_eq!(wire.face_count(), 5);
    }
}
