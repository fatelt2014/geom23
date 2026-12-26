//! 过滤器：配置与执行（`科学数据可视化.md` §7）。
//!
//! 口径：
//!
//! - 种类名与含义对齐 VTK 过滤器；本模块只保存配置并执行**本层能算的部分**，
//!   网格 / 数值的重算法仍归 `geom23_mesh` / `geom23_num`（尚未建包）；
//! - 已接通：`GeometryFilter`（抽外表面）、`ExtractEdges`（抽边线）、
//!   `ImageReslice`（轴向平面切片，线性插值点属性）；
//! - 其余（截取 / 盒裁剪 / 多边形裁剪 / 子网格 / 等值 / 简化 / 平滑 / 法线 / 梯度 / 流线）
//!   目前是配置骨架，执行时明确返回 `Unsupported`，不静默降级；
//! - 输出一律是新数据集（不改输入）；`ExtractEdges` 与 `ImageReslice` 产生新单元，单元属性不保留
//!   （`ExtractEdges` 输出无单元属性；`ImageReslice` 输出无单元属性），点属性按点映射 / 插值保留。

use std::collections::HashSet;

use crate::dataset::{Array, AttributeData, DataSet, Values};
use crate::error::{Result, VizError};
use crate::mapper::{gather_values, surface_parts};

/// 过滤器配置（变体名即 VTK 过滤器名，参数随种类给）。
#[derive(Clone, Debug, PartialEq)]
pub enum FilterSpec {
    /// `vtkImageDataToUniformGrid`：规则体数据截取（未实现）。
    ImageDataToUniformGrid {
        /// 三个轴的下标闭区间 `[start, end]`。
        bounds: [[usize; 2]; 3],
    },
    /// `vtkImageReslice`：轴向平面切片（已通：输出四边形面片，点属性线性插值）。
    ImageReslice {
        /// 切片法向轴：`0 = X`、`1 = Y`、`2 = Z`。
        axis: u8,
        /// 切片平面在数据空间里的坐标（米；落在该轴的点坐标范围内）。
        position: f64,
    },
    /// `vtkBoxClipDataSet`：盒裁剪（未实现）。
    BoxClipDataSet {
        /// 三个轴的裁剪范围 `[min, max]`（数据空间，米）。
        bounds: [[f64; 2]; 3],
    },
    /// `vtkClipPolyData`：按标量阈值裁剪（未实现）。
    ClipPolyData {
        /// 用作判据的标量属性名。
        scalar: String,
        /// 阈值（保留 `value >= threshold` 的一侧）。
        threshold: f64,
    },
    /// `vtkExtractGrid`：结构网格抽子网格（未实现）。
    ExtractGrid {
        /// 三个轴的下标闭区间 `[start, end]`。
        bounds: [[usize; 2]; 3],
    },
    /// `vtkExtractEdges`：抽边线（已通：多边形与折线的边去重后输出线单元；丢弃单元属性）。
    ExtractEdges,
    /// `vtkGeometryFilter`：抽外表面（已通：PolyData 原样；Image / Structured 取六个外边界；
    /// Unstructured 逐单元展开）。
    GeometryFilter,
    /// `vtkContourFilter`：等值线 / 等值面（未实现）。
    Contour {
        /// 用作判据的标量属性名。
        scalar: String,
        /// 等值列表。
        isovalues: Vec<f64>,
    },
    /// `vtkMarchingCubes`：等值面（未实现）。
    MarchingCubes {
        /// 用作判据的标量属性名。
        scalar: String,
        /// 等值。
        isovalue: f64,
    },
    /// `vtkDecimatePro`：网格简化（未实现）。
    DecimatePro {
        /// 目标缩减比例（`0..=1`）。
        target_reduction: f64,
    },
    /// `vtkQuadricDecimation`：二次误差简化（未实现）。
    QuadricDecimation {
        /// 目标缩减比例（`0..=1`）。
        target_reduction: f64,
    },
    /// `vtkSmoothPolyDataFilter`：表面平滑（未实现）。
    SmoothPolyData {
        /// 迭代次数。
        iterations: u32,
        /// 松弛系数（`0..=1`）。
        relaxation: f64,
    },
    /// `vtkPolyDataNormals`：法线生成（未实现）。
    PolyDataNormals,
    /// `vtkGradientFilter`：梯度（未实现）。
    Gradient {
        /// 求梯度的标量属性名。
        scalar: String,
    },
    /// `vtkStreamTracer`：流线（未实现）。
    StreamTracer {
        /// 速度向量属性名。
        vectors: String,
        /// 种子点。
        seeds: Vec<[f64; 3]>,
    },
}

impl FilterSpec {
    /// VTK 过滤器名。
    #[must_use]
    pub fn vtk_name(&self) -> &'static str {
        match self {
            Self::ImageDataToUniformGrid { .. } => "vtkImageDataToUniformGrid",
            Self::ImageReslice { .. } => "vtkImageReslice",
            Self::BoxClipDataSet { .. } => "vtkBoxClipDataSet",
            Self::ClipPolyData { .. } => "vtkClipPolyData",
            Self::ExtractGrid { .. } => "vtkExtractGrid",
            Self::ExtractEdges => "vtkExtractEdges",
            Self::GeometryFilter => "vtkGeometryFilter",
            Self::Contour { .. } => "vtkContourFilter",
            Self::MarchingCubes { .. } => "vtkMarchingCubes",
            Self::DecimatePro { .. } => "vtkDecimatePro",
            Self::QuadricDecimation { .. } => "vtkQuadricDecimation",
            Self::SmoothPolyData { .. } => "vtkSmoothPolyDataFilter",
            Self::PolyDataNormals => "vtkPolyDataNormals",
            Self::Gradient { .. } => "vtkGradientFilter",
            Self::StreamTracer { .. } => "vtkStreamTracer",
        }
    }

    /// 是否已接通（`false` = 执行时返回 `Unsupported`）。
    #[must_use]
    pub fn is_wired(&self) -> bool {
        matches!(
            self,
            Self::GeometryFilter | Self::ExtractEdges | Self::ImageReslice { .. }
        )
    }

    /// 未接通过滤器的 `Unsupported` 说明（已接通时也给出名字，供调用方决定是否用）。
    fn unsupported_detail(&self) -> &'static str {
        match self {
            Self::ImageDataToUniformGrid { .. } => {
                "filter: vtkImageDataToUniformGrid is not wired yet"
            }
            Self::BoxClipDataSet { .. } => "filter: vtkBoxClipDataSet is not wired yet",
            Self::ClipPolyData { .. } => "filter: vtkClipPolyData is not wired yet",
            Self::ExtractGrid { .. } => "filter: vtkExtractGrid is not wired yet",
            Self::Contour { .. } => "filter: vtkContourFilter is not wired yet",
            Self::MarchingCubes { .. } => "filter: vtkMarchingCubes is not wired yet",
            Self::DecimatePro { .. } => "filter: vtkDecimatePro is not wired yet",
            Self::QuadricDecimation { .. } => "filter: vtkQuadricDecimation is not wired yet",
            Self::SmoothPolyData { .. } => "filter: vtkSmoothPolyDataFilter is not wired yet",
            Self::PolyDataNormals => "filter: vtkPolyDataNormals is not wired yet",
            Self::Gradient { .. } => "filter: vtkGradientFilter is not wired yet",
            Self::StreamTracer { .. } => "filter: vtkStreamTracer is not wired yet",
            Self::ImageReslice { .. } => "filter: vtkImageReslice is wired",
            Self::ExtractEdges => "filter: vtkExtractEdges is wired",
            Self::GeometryFilter => "filter: vtkGeometryFilter is wired",
        }
    }
}

/// 执行一条过滤器：输入数据集 → 输出新数据集。未接通的种类明确返回 `Unsupported`。
pub fn apply(spec: &FilterSpec, input: &DataSet) -> Result<DataSet> {
    if !spec.is_wired() {
        return Err(VizError::Unsupported(spec.unsupported_detail()));
    }
    input.validate()?;
    match spec {
        FilterSpec::GeometryFilter => geometry_filter(input),
        FilterSpec::ExtractEdges => extract_edges(input),
        FilterSpec::ImageReslice { axis, position } => image_reslice(input, *axis, *position),
        other => Err(VizError::Unsupported(other.unsupported_detail())),
    }
}

/// `vtkGeometryFilter`：整理成多边形表面（点属性按边界点重排，单元属性按新单元顺序重排）。
fn geometry_filter(input: &DataSet) -> Result<DataSet> {
    let geo = surface_parts(input)?;
    let source = input.data();
    let point = source
        .point
        .iter()
        .map(|array| Array {
            name: array.name.clone(),
            values: gather_values(&array.values, &geo.point_src),
        })
        .collect();
    let cell_order: Vec<usize> = geo
        .vert_cell
        .iter()
        .chain(&geo.line_cell)
        .chain(&geo.poly_cell)
        .copied()
        .collect();
    let cell = source
        .cell
        .iter()
        .map(|array| Array {
            name: array.name.clone(),
            values: gather_values(&array.values, &cell_order),
        })
        .collect();
    Ok(DataSet::PolyData {
        points: geo.points,
        polys: geo.polys,
        lines: geo.lines,
        verts: geo.verts,
        data: AttributeData { point, cell },
    })
}

/// `vtkExtractEdges`：多边形与折线的边去重后输出线单元；点属性按用到的点保留，单元属性丢弃。
fn extract_edges(input: &DataSet) -> Result<DataSet> {
    let geo = surface_parts(input)?;
    let source = input.data();
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut lines: Vec<Vec<u32>> = Vec::new();
    let mut push_edge = |a: u32, b: u32, lines: &mut Vec<Vec<u32>>| {
        if a == b {
            return;
        }
        let key = if a <= b { (a, b) } else { (b, a) };
        if seen.insert(key) {
            lines.push(vec![a, b]);
        }
    };
    for poly in &geo.polys {
        if poly.len() < 2 {
            continue;
        }
        for (index, &current) in poly.iter().enumerate() {
            let next = poly[(index + 1) % poly.len()];
            push_edge(current, next, &mut lines);
        }
    }
    for line in &geo.lines {
        for pair in line.windows(2) {
            push_edge(pair[0], pair[1], &mut lines);
        }
    }
    let point = source
        .point
        .iter()
        .map(|array| Array {
            name: array.name.clone(),
            values: gather_values(&array.values, &geo.point_src),
        })
        .collect();
    Ok(DataSet::PolyData {
        points: geo.points,
        polys: Vec::new(),
        lines,
        verts: Vec::new(),
        data: AttributeData {
            point,
            cell: Vec::new(),
        },
    })
}

/// `vtkImageReslice`（轴向切片）：平面上的点按相邻两层线性插值。
fn image_reslice(input: &DataSet, axis: u8, position: f64) -> Result<DataSet> {
    let DataSet::Image {
        dims,
        origin,
        spacing,
        data,
    } = input
    else {
        return Err(VizError::BadDomain(
            "filter: image reslice expects an image data set",
        ));
    };
    let axis = axis as usize;
    if axis > 2 {
        return Err(VizError::BadDomain("filter: slice axis must be 0, 1 or 2"));
    }
    if !position.is_finite() {
        return Err(VizError::BadDomain("filter: slice position must be finite"));
    }
    let dims = *dims;
    let origin = *origin;
    let spacing = *spacing;
    let n_axis = dims[axis];
    let end = origin[axis] + spacing[axis] * (n_axis as f64 - 1.0);
    let (min_c, max_c) = if origin[axis] <= end {
        (origin[axis], end)
    } else {
        (end, origin[axis])
    };
    if position < min_c || position > max_c {
        return Err(VizError::BadDomain(
            "filter: slice position lies outside the image",
        ));
    }
    let f = ((position - origin[axis]) / spacing[axis]).clamp(0.0, n_axis as f64 - 1.0);
    let low = (f.floor() as usize).min(n_axis - 1);
    let high = (low + 1).min(n_axis - 1);
    let weight = f - low as f64;

    // 另外两个轴（升序）
    let mut others = [0usize; 2];
    let mut slot = 0;
    for candidate in 0..3 {
        if candidate != axis {
            others[slot] = candidate;
            slot += 1;
        }
    }
    let [u_axis, v_axis] = others;
    let (nu, nv) = (dims[u_axis], dims[v_axis]);

    let mut points = Vec::with_capacity(nu * nv);
    let mut low_indices = Vec::with_capacity(nu * nv);
    let mut high_indices = Vec::with_capacity(nu * nv);
    for v in 0..nv {
        for u in 0..nu {
            let mut coord = [0usize; 3];
            coord[u_axis] = u;
            coord[v_axis] = v;
            coord[axis] = low;
            low_indices.push(DataSet::grid_index(dims, coord[0], coord[1], coord[2]));
            coord[axis] = high;
            high_indices.push(DataSet::grid_index(dims, coord[0], coord[1], coord[2]));
            coord[axis] = low;
            let mut point = [0.0; 3];
            for a in 0..3 {
                let step = coord[a] as f64 + if a == axis { weight } else { 0.0 };
                point[a] = origin[a] + step * spacing[a];
            }
            points.push(point);
        }
    }
    let mut polys = Vec::with_capacity((nu - 1) * (nv - 1));
    for v in 0..nv - 1 {
        for u in 0..nu - 1 {
            let i00 = (v * nu + u) as u32;
            let i10 = (v * nu + u + 1) as u32;
            let i11 = ((v + 1) * nu + u + 1) as u32;
            let i01 = ((v + 1) * nu + u) as u32;
            polys.push(vec![i00, i10, i11, i01]);
        }
    }
    let mut point = Vec::with_capacity(data.point.len());
    for array in &data.point {
        let values = interpolate_values(&array.values, &low_indices, &high_indices, weight)?;
        point.push(Array {
            name: array.name.clone(),
            values,
        });
    }
    Ok(DataSet::PolyData {
        points,
        polys,
        lines: Vec::new(),
        verts: Vec::new(),
        data: AttributeData {
            point,
            cell: Vec::new(),
        },
    })
}

/// 线性插值一条点属性（下标属性无法插值 → `Unsupported`）。
fn interpolate_values(
    values: &Values,
    low: &[usize],
    high: &[usize],
    weight: f64,
) -> Result<Values> {
    let keep = 1.0 - weight;
    let lerp = |a: f64, b: f64| a * keep + b * weight;
    match values {
        Values::Scalars(source) => Ok(Values::Scalars(
            low.iter()
                .zip(high)
                .map(|(l, h)| lerp(source[*l], source[*h]))
                .collect(),
        )),
        Values::Vectors(source) => Ok(Values::Vectors(
            low.iter()
                .zip(high)
                .map(|(l, h)| {
                    [
                        lerp(source[*l][0], source[*h][0]),
                        lerp(source[*l][1], source[*h][1]),
                        lerp(source[*l][2], source[*h][2]),
                    ]
                })
                .collect(),
        )),
        Values::Normals(source) => Ok(Values::Normals(
            low.iter()
                .zip(high)
                .map(|(l, h)| {
                    [
                        lerp(source[*l][0], source[*h][0]),
                        lerp(source[*l][1], source[*h][1]),
                        lerp(source[*l][2], source[*h][2]),
                    ]
                })
                .collect(),
        )),
        Values::Indices(_) => Err(VizError::Unsupported(
            "filter: image reslice cannot interpolate index attributes",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image_with_height() -> DataSet {
        // 点属性高度 = k；体素属性 5.0
        let data = AttributeData {
            point: vec![Array::scalars(
                "height",
                (0..8).map(|idx| (idx / 4) as f64).collect(),
            )],
            cell: vec![Array::scalars("voxel", vec![5.0])],
        };
        DataSet::image([2, 2, 2], [0.0; 3], [1.0; 3], data).unwrap()
    }

    #[test]
    fn geometry_filter_keeps_polydata_and_attributes() {
        let points = vec![[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        let data = AttributeData {
            point: vec![Array::scalars("h", vec![0.0, 1.0, 2.0, 3.0])],
            cell: vec![Array::scalars("c", vec![7.0])],
        };
        let input = DataSet::poly_data(points, vec![vec![0, 1, 2, 3]], vec![], vec![], data);
        let output = apply(&FilterSpec::GeometryFilter, &input).unwrap();
        assert_eq!(output.kind_name(), "vtkPolyData");
        assert_eq!(output.point_count(), 4);
        assert_eq!(output.cell_count(), 1);
        output.validate().unwrap();
        assert_eq!(
            output.data().point_array("h").unwrap().values,
            Values::Scalars(vec![0.0, 1.0, 2.0, 3.0])
        );
        assert_eq!(
            output.data().cell_array("c").unwrap().values,
            Values::Scalars(vec![7.0])
        );
    }

    #[test]
    fn geometry_filter_turns_image_into_six_quads_with_remapped_point_data() {
        let image = image_with_height();
        let surface = apply(&FilterSpec::GeometryFilter, &image).unwrap();
        assert_eq!(surface.kind_name(), "vtkPolyData");
        assert_eq!(surface.point_count(), 8);
        assert_eq!(surface.cell_count(), 6);
        surface.validate().unwrap();
        let DataSet::PolyData { polys, data, .. } = &surface else {
            panic!("geometry filter should output polydata");
        };
        assert!(polys.iter().all(|face| face.len() == 4));
        // 点属性随边界点重排，与点的 z 坐标一致（height == z）
        let heights = data.point_array("height").unwrap();
        for (index, point) in surface.points().iter().enumerate() {
            assert_eq!(heights.values.as_scalars()[index], point[2]);
        }
        // 每个外表面都是边界体素（只有 1 个体素，值 5.0），单元属性按 6 个面复制
        let voxels = data.cell_array("voxel").unwrap();
        assert_eq!(voxels.len(), 6);
        assert!(voxels.values.as_scalars().iter().all(|v| *v == 5.0));
    }

    #[test]
    fn extract_edges_dedups_shared_edges() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let data = AttributeData {
            point: vec![Array::scalars("h", vec![0.0, 1.0, 2.0, 3.0])],
            cell: vec![Array::scalars("c", vec![1.0, 2.0])],
        };
        let input = DataSet::poly_data(
            points,
            vec![vec![0, 1, 2], vec![0, 2, 3]],
            vec![],
            vec![],
            data,
        );
        let output = apply(&FilterSpec::ExtractEdges, &input).unwrap();
        let DataSet::PolyData { lines, data, .. } = &output else {
            panic!("extract edges should output polydata");
        };
        assert_eq!(lines.len(), 5);
        assert!(lines.iter().all(|line| line.len() == 2));
        assert_eq!(output.point_count(), 4);
        assert_eq!(data.point_array("h").unwrap().len(), 4);
        assert!(data.cell.is_empty());
        output.validate().unwrap();
    }

    #[test]
    fn image_reslice_at_grid_plane_keeps_slice_values() {
        let image = image_with_height();
        let slice = apply(
            &FilterSpec::ImageReslice {
                axis: 2,
                position: 0.0,
            },
            &image,
        )
        .unwrap();
        assert_eq!(slice.point_count(), 4);
        assert_eq!(slice.cell_count(), 1);
        assert!(slice.points().iter().all(|p| p[2] == 0.0));
        let heights = slice.data().point_array("height").unwrap();
        assert!(heights.values.as_scalars().iter().all(|v| *v == 0.0));
        slice.validate().unwrap();
    }

    #[test]
    fn image_reslice_between_planes_interpolates_linearly() {
        let image = image_with_height();
        let slice = apply(
            &FilterSpec::ImageReslice {
                axis: 2,
                position: 0.5,
            },
            &image,
        )
        .unwrap();
        assert_eq!(slice.point_count(), 4);
        assert!(slice.points().iter().all(|p| (p[2] - 0.5).abs() < 1e-12));
        let heights = slice.data().point_array("height").unwrap();
        assert!(heights
            .values
            .as_scalars()
            .iter()
            .all(|v| (*v - 0.5).abs() < 1e-12));
        let DataSet::PolyData { polys, .. } = &slice else {
            panic!("slice should be polydata");
        };
        assert_eq!(polys[0].len(), 4);
    }

    #[test]
    fn image_reslice_samples_other_axes_with_weight() {
        let image = image_with_height();
        let slice = apply(
            &FilterSpec::ImageReslice {
                axis: 0,
                position: 0.25,
            },
            &image,
        )
        .unwrap();
        assert_eq!(slice.point_count(), 4);
        assert!(slice.points().iter().all(|p| (p[0] - 0.25).abs() < 1e-12));
        let heights = slice.data().point_array("height").unwrap();
        // 平面上 k = 0 两点、k = 1 两点
        let scalars = heights.values.as_scalars();
        assert_eq!(scalars.iter().filter(|v| **v == 0.0).count(), 2);
        assert_eq!(scalars.iter().filter(|v| **v == 1.0).count(), 2);
    }

    #[test]
    fn image_reslice_rejects_bad_inputs() {
        let image = image_with_height();
        let quad = DataSet::poly_data(vec![], vec![], vec![], vec![], AttributeData::default());
        assert!(matches!(
            apply(
                &FilterSpec::ImageReslice {
                    axis: 2,
                    position: 0.5
                },
                &quad
            ),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            apply(
                &FilterSpec::ImageReslice {
                    axis: 3,
                    position: 0.5
                },
                &image
            ),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            apply(
                &FilterSpec::ImageReslice {
                    axis: 2,
                    position: 9.0
                },
                &image
            ),
            Err(VizError::BadDomain(_))
        ));
    }

    #[test]
    fn unwired_filters_return_unsupported() {
        let image = image_with_height();
        let specs = [
            FilterSpec::ImageDataToUniformGrid {
                bounds: [[0, 0]; 3],
            },
            FilterSpec::BoxClipDataSet {
                bounds: [[0.0, 1.0]; 3],
            },
            FilterSpec::ClipPolyData {
                scalar: "height".into(),
                threshold: 0.5,
            },
            FilterSpec::ExtractGrid {
                bounds: [[0, 0]; 3],
            },
            FilterSpec::Contour {
                scalar: "height".into(),
                isovalues: vec![0.5],
            },
            FilterSpec::MarchingCubes {
                scalar: "height".into(),
                isovalue: 0.5,
            },
            FilterSpec::DecimatePro {
                target_reduction: 0.5,
            },
            FilterSpec::QuadricDecimation {
                target_reduction: 0.5,
            },
            FilterSpec::SmoothPolyData {
                iterations: 10,
                relaxation: 0.1,
            },
            FilterSpec::PolyDataNormals,
            FilterSpec::Gradient {
                scalar: "height".into(),
            },
            FilterSpec::StreamTracer {
                vectors: "velocity".into(),
                seeds: Vec::new(),
            },
        ];
        for spec in &specs {
            assert!(!spec.is_wired(), "{} should be unwired", spec.vtk_name());
            assert!(matches!(apply(spec, &image), Err(VizError::Unsupported(_))));
        }
        assert!(FilterSpec::GeometryFilter.is_wired());
        assert_eq!(FilterSpec::GeometryFilter.vtk_name(), "vtkGeometryFilter");
        assert_eq!(FilterSpec::ExtractEdges.vtk_name(), "vtkExtractEdges");
        assert_eq!(
            FilterSpec::ImageReslice {
                axis: 0,
                position: 0.0
            }
            .vtk_name(),
            "vtkImageReslice"
        );
    }
}
