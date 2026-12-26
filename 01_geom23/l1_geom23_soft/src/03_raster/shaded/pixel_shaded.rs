// 代码风格鸿蒙化
// USD 未涉及：本文件只消费已折好的 `TraceScene` 与契约 `TextureSampler`，不读写 USD。
//! 逐像素着色软光栅（V2 `03_product/renderer/raster/render/cpu` 的 V3 契约落点）：
//!
//! 与 [`crate::shaded::vertex_shaded`]（逐顶点着色 + 顶点色插值）并列，补齐 V2 光栅链的六项缺口：
//!
//! 1. **近平面裁剪**：视空间按 `z > near` 做 Sutherland-Hodgman 裁剪，跨近平面三角形不再整块丢弃；
//! 2. **贴图采样**：逐像素调用材质 `resolve_at`（13 槽纹理绑定 + 法线切线基），材质通道全覆盖；
//! 3. **逐像素材质**：`base_color / metallic / roughness / occlusion / emissive / clearcoat / opacity`；
//! 4. **阴影**：每盏方向光向 [`TraceScene::occluded`] 打一条阴影射线（可关）；
//! 5. **视锥剔除**：屏幕包围盒与画幅不相交的三角形直接跳过；
//! 6. **遮挡剔除**：不透明按距离近→远提交，像素包围盒内已有深度全近于三角形最小深度时整块跳过
//!    （结果计入 [`RasterOutcome::occluded`]）。
//!
//! 穹顶灯由折场景阶段折进 `Lighting::ambient` / `Lighting::background`：清屏用背景色，着色环境项用
//! 环境光（与路径追踪同一口径，不再另写一份环境公式）。
//!
//! 分层口径沿用 V2：不透明三角形先画并写深度；半透明（`opacity < 1` 或接了不透明度贴图）远→近后画，
//! 只对当前不透明深度做测试、不写深度；alpha 测试（`opacity < opacity_threshold`）直接丢弃片元。

use geom23_contracts::base::{Color4, Extent2D, Point3D, Ray3D, Vector3};
use geom23_contracts::material::TextureSampler;
use geom23_math::mat::{dot, normalize};

use crate::color::ColorTarget;
use crate::depth::DepthTarget;
use crate::error::{SoftError, SoftResult};
use crate::path::{Lighting, PinholeCamera, Surface, SurfaceMaterial, TraceScene};
use crate::shade::blend_over;
use crate::shaded::common::{edge2, screen_from_view, view_space};
use crate::shaded::vertex_shaded::{RasterOutcome, NEAR_Z};

/// 逐像素软光栅选项。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadedOptions {
    /// 近平面距离（视空间 z，必须 > 0）。
    pub near: f64,
    /// 是否给方向光打阴影射线。
    pub shadows: bool,
}

impl Default for ShadedOptions {
    fn default() -> Self {
        Self {
            near: NEAR_Z,
            shadows: true,
        }
    }
}

/// 光栅计算线程数。
///
/// 目标机型为 8 个物理核 / 16 个逻辑核。片元着色包含纹理采样、阴影射线和较多标量运算，
/// 阴影遍历与内存等待可由超线程掩盖；实测 16 线程稳态光栅化中位耗时低于 8 线程，因此上限为 16。
fn raster_threads() -> usize {
    std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
        .clamp(1, 16)
}

/// 行带装箱：每个三角形只进入其屏幕包围盒覆盖的行带，避免每条带扫描全部三角形。
#[derive(Default)]
struct TriangleBins {
    counts: Vec<usize>,
    offsets: Vec<usize>,
    cursor: Vec<usize>,
    indices: Vec<u32>,
}

impl TriangleBins {
    const fn new() -> Self {
        Self {
            counts: Vec::new(),
            offsets: Vec::new(),
            cursor: Vec::new(),
            indices: Vec::new(),
        }
    }

    /// 按已排序的三角形下标重建 CSR 式行带索引；`order` 决定每条带内的提交顺序。
    fn rebuild(
        &mut self,
        triangles: &[ShadedTriangle],
        order: &[u32],
        band_rows: usize,
        height: usize,
    ) {
        let band_count = height.div_ceil(band_rows.max(1)).max(1);
        self.counts.resize(band_count, 0);
        self.counts.fill(0);
        self.offsets.resize(band_count + 1, 0);
        self.cursor.resize(band_count, 0);

        let mut total = 0_usize;
        for &index in order {
            let tri = &triangles[index as usize];
            let y0 = (tri.bbox[1].max(0) as usize).min(height.saturating_sub(1));
            let y1 = (tri.bbox[3].max(0) as usize).min(height.saturating_sub(1));
            let first_band = y0 / band_rows.max(1);
            let last_band = y1 / band_rows.max(1);
            for band in first_band..=last_band {
                self.counts[band] += 1;
                total += 1;
            }
        }

        self.offsets[0] = 0;
        for band in 0..band_count {
            self.offsets[band + 1] = self.offsets[band] + self.counts[band];
            self.cursor[band] = self.offsets[band];
        }
        self.indices.resize(total, 0);

        for &index in order {
            let tri = &triangles[index as usize];
            let y0 = (tri.bbox[1].max(0) as usize).min(height.saturating_sub(1));
            let y1 = (tri.bbox[3].max(0) as usize).min(height.saturating_sub(1));
            let first_band = y0 / band_rows.max(1);
            let last_band = y1 / band_rows.max(1);
            for band in first_band..=last_band {
                let position = self.cursor[band];
                self.indices[position] = index;
                self.cursor[band] = position + 1;
            }
        }
    }

    /// 某行带的三角形下标切片。
    fn band_indices(&self, band: usize) -> &[u32] {
        let start = self.offsets[band];
        let end = self.offsets[band + 1];
        &self.indices[start..end]
    }
}

/// 不透明 / 半透明两套行带索引的跨帧复用缓冲。
#[derive(Default)]
struct TriangleBinScratch {
    opaque: TriangleBins,
    transparent: TriangleBins,
}

impl TriangleBinScratch {
    const fn new() -> Self {
        Self {
            opaque: TriangleBins::new(),
            transparent: TriangleBins::new(),
        }
    }
}

// 行带装箱缓冲跨帧复用；软光栅通常由单一渲染线程调用，全局锁只保护缓冲扩容/复用。
static TRIANGLE_BINS: std::sync::Mutex<TriangleBinScratch> =
    std::sync::Mutex::new(TriangleBinScratch::new());

/// 收集阶段跨帧复用的缓冲：`parts` 为每线程分块的临时三角形表，`opaque` / `transparent`
/// 为合并后的有序表。与 `TRIANGLE_BINS` 同口径，锁只保护跨帧复用与扩容——避免每帧重新
/// 申请 / 释放约「三角形数 × 400 B」的大块内存而反复触发缺页与清零。
#[derive(Default)]
struct ShadedScratch {
    parts: Vec<PartBuffers>,
    opaque: Vec<ShadedTriangle>,
    transparent: Vec<ShadedTriangle>,
}

/// 一个收集分块的独占输出缓冲（跨帧保留容量）。
#[derive(Default)]
struct PartBuffers {
    opaque: Vec<ShadedTriangle>,
    transparent: Vec<ShadedTriangle>,
}

static SHADED_SCRATCH: std::sync::Mutex<ShadedScratch> = std::sync::Mutex::new(ShadedScratch {
    parts: Vec::new(),
    opaque: Vec::new(),
    transparent: Vec::new(),
});

/// 阴影查询用的紧凑三角形：先在 f64 下求边，再收窄为 f32，口径与 `TraceScene` 的
/// 内部 `ShadowTri` 相同。
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct ShadowGeo {
    a: [f32; 3],
    edge1: [f32; 3],
    edge2: [f32; 3],
    depth_min: f64,
    depth_max: f64,
}

impl ShadowGeo {
    fn from_surface(surface: &Surface, dir: Vector3) -> Self {
        let e1 = Vector3 {
            x: surface.b.x - surface.a.x,
            y: surface.b.y - surface.a.y,
            z: surface.b.z - surface.a.z,
        };
        let e2 = Vector3 {
            x: surface.c.x - surface.a.x,
            y: surface.c.y - surface.a.y,
            z: surface.c.z - surface.a.z,
        };
        let depths = [
            pdot(surface.a, dir),
            pdot(surface.b, dir),
            pdot(surface.c, dir),
        ];
        Self {
            a: [
                surface.a.x as f32,
                surface.a.y as f32,
                surface.a.z as f32,
            ],
            edge1: [e1.x as f32, e1.y as f32, e1.z as f32],
            edge2: [e2.x as f32, e2.y as f32, e2.z as f32],
            depth_min: depths[0].min(depths[1]).min(depths[2]),
            depth_max: depths[0].max(depths[1]).max(depths[2]),
        }
    }

    /// 与 `TraceScene::occluded_until` 的 f32 快速路径逐式一致：
    /// Möller–Trumbore、`det` 退化阈值、自交 `t > 1e-9`、`t_min/t_max` 区间判定。
    #[inline]
    fn blocks(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        t_min: f32,
        t_max: f32,
    ) -> bool {
        let d = direction;
        let e1 = self.edge1;
        let e2 = self.edge2;
        let px = d[1] * e2[2] - d[2] * e2[1];
        let py = d[2] * e2[0] - d[0] * e2[2];
        let pz = d[0] * e2[1] - d[1] * e2[0];
        let det = e1[0] * px + e1[1] * py + e1[2] * pz;
        if det.abs() < 1e-12 {
            return false;
        }
        let inv_det = 1.0 / det;
        let tx = origin[0] - self.a[0];
        let ty = origin[1] - self.a[1];
        let tz = origin[2] - self.a[2];
        let u = (tx * px + ty * py + tz * pz) * inv_det;
        if u < 0.0 || u > 1.0 {
            return false;
        }
        let qx = ty * e1[2] - tz * e1[1];
        let qy = tz * e1[0] - tx * e1[2];
        let qz = tx * e1[1] - ty * e1[0];
        let v = (d[0] * qx + d[1] * qy + d[2] * qz) * inv_det;
        if v < 0.0 || u + v > 1.0 {
            return false;
        }
        let t = (e2[0] * qx + e2[1] * qy + e2[2] * qz) * inv_det;
        t > 1e-9 && t > t_min && t <= t_max
    }
}

/// 单盏方向光的光空间 2D 三角形网格。
///
/// 网格只做保守候选裁剪：候选集包含投影包围盒覆盖的全部格子、深度区间相交的三角形，
/// 以及跨格数超过上限的大三角形。最终是否遮挡仍由精确 ray-triangle 求交决定，因此不会
/// 因网格粒度或深度裁剪产生假阴性。
struct DirectionalShadowGrid {
    right: Vector3,
    up: Vector3,
    direction: Vector3,
    min_u: f64,
    min_v: f64,
    cell_u: f64,
    cell_v: f64,
    dim_u: usize,
    dim_v: usize,
    offsets: Vec<u32>,
    indices: Vec<u32>,
    overflow: Vec<u32>,
    geometry: Vec<ShadowGeo>,
}

/// 一个三角形投影进的光空间格子范围（`overflow = true` 时进溢出表，不入格）。
/// 网格单轴边长上限 512，格号用 `u16` 收窄即可，整条记录 12 字节。
#[derive(Clone, Copy)]
struct CellRange {
    iu0: u16,
    iu1: u16,
    iv0: u16,
    iv1: u16,
    overflow: bool,
}

impl DirectionalShadowGrid {
    /// 单格目标三角形数上限对应的网格边长下限（极小场景不建太多空格子）。
    const MIN_DIM: usize = 8;
    /// 网格单轴边长上限（防大场景网格过大，超出的三角形走 `overflow` 精确兜底）。
    const MAX_DIM: usize = 512;
    /// 单个三角形最多投影进的格子数；超过则进 `overflow` 列表，每次查询都精确测。
    const MAX_CELLS_PER_TRIANGLE: usize = 128;
    const DEPTH_EPSILON: f64 = 1e-3;

    fn build(surfaces: &[Surface], direction: Vector3) -> Option<Self> {
        if surfaces.is_empty() {
            return None;
        }
        let reference = if direction.y.abs() < 0.9 {
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            }
        } else {
            Vector3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            }
        };
        let right = Vector3 {
            x: direction.y * reference.z - direction.z * reference.y,
            y: direction.z * reference.x - direction.x * reference.z,
            z: direction.x * reference.y - direction.y * reference.x,
        };
        let right_len = (right.x * right.x + right.y * right.y + right.z * right.z).sqrt();
        if right_len <= 1e-12 {
            return None;
        }
        let right = Vector3 {
            x: right.x / right_len,
            y: right.y / right_len,
            z: right.z / right_len,
        };
        let up = Vector3 {
            x: right.y * direction.z - right.z * direction.y,
            y: right.z * direction.x - right.x * direction.z,
            z: right.x * direction.y - right.y * direction.x,
        };

        let mut min_u = f64::INFINITY;
        let mut max_u = f64::NEG_INFINITY;
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;
        let mut geometry = Vec::with_capacity(surfaces.len());
        // 第一趟同时记下每个三角形的光空间 (u0,u1,v0,v1) 包围盒：第二趟装箱直接复用，
        // 不再重复做一遍顶点投影。
        let mut bounds: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(surfaces.len());
        for surface in surfaces {
            geometry.push(ShadowGeo::from_surface(surface, direction));
            let mut u0 = f64::INFINITY;
            let mut u1 = f64::NEG_INFINITY;
            let mut v0 = f64::INFINITY;
            let mut v1 = f64::NEG_INFINITY;
            for point in [surface.a, surface.b, surface.c] {
                let u = pdot(point, right);
                let v = pdot(point, up);
                u0 = u0.min(u);
                u1 = u1.max(u);
                v0 = v0.min(v);
                v1 = v1.max(v);
            }
            bounds.push((u0, u1, v0, v1));
            min_u = min_u.min(u0);
            max_u = max_u.max(u1);
            min_v = min_v.min(v0);
            max_v = max_v.max(v1);
        }
        // 网格分辨率按三角形数自适应（每轴约 √N 格，夹在 [MIN_DIM, MAX_DIM]）：固定 64 格在
        // 高密度网格（如 5 万三角的细分立方体）上会把大量小三角形挤进同一格，阴影射线一次要
        // 测上万候选；按 N 取格后每格只落几个三角形，单条射线的候选数只与局部重叠深度成正比。
        let span_u = (max_u - min_u).max(1e-6);
        let span_v = (max_v - min_v).max(1e-6);
        let span_max = span_u.max(span_v);
        let side = (surfaces.len() as f64).sqrt().ceil() as usize;
        let side = side.clamp(Self::MIN_DIM, Self::MAX_DIM) as f64;
        let dim_u = ((span_u / span_max * side).ceil() as usize).clamp(1, Self::MAX_DIM);
        let dim_v = ((span_v / span_max * side).ceil() as usize).clamp(1, Self::MAX_DIM);
        let cell_u = span_u / dim_u as f64;
        let cell_v = span_v / dim_v as f64;
        let cell_count = dim_u * dim_v;

        let mut counts = vec![0_u32; cell_count];
        let mut overflow = Vec::new();
        let mut cell_ranges: Vec<CellRange> = Vec::with_capacity(surfaces.len());
        for (index, &(u0, u1, v0, v1)) in bounds.iter().enumerate() {
            let iu0 = cell_index(u0, min_u, cell_u, dim_u);
            let iu1 = cell_index(u1, min_u, cell_u, dim_u);
            let iv0 = cell_index(v0, min_v, cell_v, dim_v);
            let iv1 = cell_index(v1, min_v, cell_v, dim_v);
            let cells = (iu1 - iu0 + 1) * (iv1 - iv0 + 1);
            let is_overflow = cells > Self::MAX_CELLS_PER_TRIANGLE;
            cell_ranges.push(CellRange {
                iu0: iu0 as u16,
                iu1: iu1 as u16,
                iv0: iv0 as u16,
                iv1: iv1 as u16,
                overflow: is_overflow,
            });
            if is_overflow {
                overflow.push(index as u32);
            } else {
                for iv in iv0..=iv1 {
                    let row = iv * dim_u;
                    for iu in iu0..=iu1 {
                        counts[row + iu] += 1;
                    }
                }
            }
        }

        let mut offsets = vec![0_u32; cell_count + 1];
        let mut running = 0_u32;
        for (slot, &count) in offsets.iter_mut().skip(1).zip(counts.iter()) {
            running += count;
            *slot = running;
        }
        let mut cursor = offsets[..cell_count].to_vec();
        let mut indices = vec![0_u32; offsets[cell_count] as usize];
        for (index, range) in cell_ranges.into_iter().enumerate() {
            if range.overflow {
                continue;
            }
            for iv in range.iv0..=range.iv1 {
                let row = iv as usize * dim_u;
                for iu in range.iu0..=range.iu1 {
                    let cell = row + iu as usize;
                    let slot = cursor[cell];
                    indices[slot as usize] = index as u32;
                    cursor[cell] = slot + 1;
                }
            }
        }

        Some(Self {
            right,
            up,
            direction,
            min_u,
            min_v,
            cell_u,
            cell_v,
            dim_u,
            dim_v,
            offsets,
            indices,
            overflow,
            geometry,
        })
    }

    /// 仅在与 `TraceScene::occluded_until` 的 f32 快速路径相同时返回 `Some`。
    /// 极小偏置、超远有限灯距或非法区间返回 `None`，由调用方回退原实现。
    #[inline]
    fn occluded_fast(
        &self,
        origin: Point3D,
        t_min: f64,
        t_max: f64,
    ) -> Option<bool> {
        if t_min < 1e-5
            || (t_max.is_finite() && t_max > 1e3)
            || t_max <= t_min
            || t_max.is_nan()
        {
            return None;
        }
        let u = pdot(origin, self.right);
        let v = pdot(origin, self.up);
        let depth = pdot(origin, self.direction);
        let z_lo = depth + t_min;
        let z_hi = if t_max.is_infinite() {
            f64::INFINITY
        } else {
            depth + t_max
        };

        let (iu0, iu1) = cell_neighborhood(u, self.min_u, self.cell_u, self.dim_u);
        let (iv0, iv1) = cell_neighborhood(v, self.min_v, self.cell_v, self.dim_v);

        let origin_f32 = [origin.x as f32, origin.y as f32, origin.z as f32];
        let direction_f32 = [
            self.direction.x as f32,
            self.direction.y as f32,
            self.direction.z as f32,
        ];
        let t_min_f32 = t_min as f32;
        let t_max_f32 = t_max as f32;

        let test_index = |index: u32| -> bool {
            let geo = &self.geometry[index as usize];
            if geo.depth_max < z_lo - Self::DEPTH_EPSILON
                || geo.depth_min > z_hi + Self::DEPTH_EPSILON
            {
                return false;
            }
            geo.blocks(
                origin_f32,
                direction_f32,
                t_min_f32,
                t_max_f32,
            )
        };

        for iv in iv0..=iv1 {
            for iu in iu0..=iu1 {
                let cell = iv * self.dim_u + iu;
                let start = self.offsets[cell] as usize;
                let end = self.offsets[cell + 1] as usize;
                for &index in &self.indices[start..end] {
                    if test_index(index) {
                        return Some(true);
                    }
                }
            }
        }
        for &index in &self.overflow {
            if test_index(index) {
                return Some(true);
            }
        }
        Some(false)
    }
}

#[inline]
fn pdot(point: Point3D, vector: Vector3) -> f64 {
    point.x * vector.x + point.y * vector.y + point.z * vector.z
}

#[inline]
fn cell_index(value: f64, min: f64, cell: f64, dim: usize) -> usize {
    let index = ((value - min) / cell).floor();
    if index <= 0.0 {
        0
    } else if index >= dim as f64 {
        dim - 1
    } else {
        index as usize
    }
}

/// 射线点 (u, v) 的候选格范围 `[low, high]`：常态只取所在 1 格；只有当点几乎压在格子
/// 边界上时才并入相邻格——`blocks` 走 f32 求交，f64 投影点到 f32 的收窄误差只可能让点
/// 跨过紧挨着的那一条边，这样既保全遮挡判定的正确性，又把每条射线的候选数从固定 9 格
/// 降到 1 格（密集网格下少测约 9 倍三角形）。
#[inline]
fn cell_neighborhood(value: f64, min: f64, cell: f64, dim: usize) -> (usize, usize) {
    const EDGE: f64 = 1.0e-5;
    let pos = (value - min) / cell;
    let floored = pos.floor();
    let frac = pos - floored;
    let index = if pos <= 0.0 {
        0
    } else if pos >= (dim - 1) as f64 {
        dim - 1
    } else {
        floored as usize
    };
    let low = if frac < EDGE {
        index.saturating_sub(1)
    } else {
        index
    };
    let high = if frac > 1.0 - EDGE {
        (index + 1).min(dim - 1)
    } else {
        index
    };
    (low, high)
}

/// 裁剪 / 投影后的三角形顶点（世界属性 + 屏幕属性）。
#[derive(Clone, Copy)]
struct ShadedVertex {
    screen: [f64; 3],
    view_w: f64,
    point: Point3D,
    normal: Vector3,
    uv: Option<[f32; 2]>,
    tangent: Option<[f32; 4]>,
    /// 逐顶点颜色（线性 RGB，乘到材质基色上）；`None` = 该面不用顶点色。
    color: Option<[f32; 3]>,
}

/// 一个待光栅化的裁剪后三角形（`surface_index` 指回 `TraceScene::surfaces()`：材质等大字段不随三角形复制）。
#[derive(Clone, Copy)]
struct ShadedTriangle {
    vertices: [ShadedVertex; 3],
    inv_area: f64,
    min_depth: f64,
    distance: f64,
    bbox: [i64; 4],
    opaque: bool,
    surface_index: u32,
}

/// 进入光栅队列前的裁剪顶点（尚未投影）。
#[derive(Clone, Copy)]
struct ClipVertex {
    view: [f64; 3],
    point: Point3D,
    normal: Vector3,
    uv: Option<[f32; 2]>,
    tangent: Option<[f32; 4]>,
    /// 逐顶点颜色（线性 RGB，乘到材质基色上）；`None` = 该面不用顶点色。
    color: Option<[f32; 3]>,
}

/// 自发光掩码（V2 `07_glow.rs` 的 `bloom` / `cover` 同口径）：光栅链每写进一个可见自发光片元，
/// 就在对应像素记下线性自发光色并把该像素标为光晕层覆盖（后处理光晕不叠回这些像素）。
#[derive(Clone, Debug, PartialEq)]
pub struct EmissiveMask {
    width: u32,
    height: u32,
    seed: Vec<f32>,
    cover: Vec<u8>,
}

impl EmissiveMask {
    /// 按画幅新建全空掩码（`seed` 全 0、`cover` 全 0）。
    #[must_use]
    pub fn new(extent: Extent2D) -> Self {
        let pixels = extent.width as usize * extent.height as usize;
        Self {
            width: extent.width,
            height: extent.height,
            seed: vec![0.0; pixels * 3],
            cover: vec![0; pixels],
        }
    }

    /// 掩码画幅。
    #[must_use]
    pub const fn extent(&self) -> Extent2D {
        Extent2D {
            width: self.width,
            height: self.height,
        }
    }

    /// 逐像素线性自发光种子（行主序 `w*h*3`，非自发光像素为 0）。
    #[must_use]
    pub fn seed(&self) -> &[f32] {
        &self.seed
    }

    /// 逐像素光晕层覆盖标记（行主序 `w*h`，1 = 该像素被可见自发光片元覆盖）。
    #[must_use]
    pub fn cover(&self) -> &[u8] {
        &self.cover
    }

    /// 清空（每帧光栅化前调用）。
    pub fn clear(&mut self) {
        self.seed.fill(0.0);
        self.cover.fill(0);
    }

    /// 记录一个可见自发光片元：种子逐通道取最大、覆盖标记置 1（越界忽略）。
    pub fn record(&mut self, x: u32, y: u32, emissive: [f32; 3]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let index = y as usize * self.width as usize + x as usize;
        let base = index * 3;
        for channel in 0..3 {
            if emissive[channel] > self.seed[base + channel] {
                self.seed[base + channel] = emissive[channel];
            }
        }
        self.cover[index] = 1;
    }

    /// 按倍率 `factor` 盒式降采样（超采样链用）：种子取块均值，覆盖取块内任意子样本。
    #[must_use]
    pub fn downsampled(&self, factor: u32) -> Self {
        let k = factor.max(1) as usize;
        if k <= 1 {
            return self.clone();
        }
        let width = (self.width as usize).div_ceil(k).max(1);
        let height = (self.height as usize).div_ceil(k).max(1);
        let mut out = Self::new(Extent2D {
            width: width as u32,
            height: height as u32,
        });
        if self.width == 0 || self.height == 0 {
            return out;
        }
        let src_w = self.width as usize;
        let src_h = self.height as usize;
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0.0_f64; 3];
                let mut covered = false;
                let mut count = 0_u32;
                for oy in 0..k {
                    let sy = (y * k + oy).min(src_h - 1);
                    for ox in 0..k {
                        let sx = (x * k + ox).min(src_w - 1);
                        let index = sy * src_w + sx;
                        for channel in 0..3 {
                            sum[channel] += f64::from(self.seed[index * 3 + channel]);
                        }
                        covered |= self.cover[index] != 0;
                        count += 1;
                    }
                }
                if covered {
                    let inv = 1.0 / f64::from(count.max(1));
                    out.record(
                        x as u32,
                        y as u32,
                        [
                            (sum[0] * inv) as f32,
                            (sum[1] * inv) as f32,
                            (sum[2] * inv) as f32,
                        ],
                    );
                }
            }
        }
        out
    }
}

/// 逐像素着色光栅化：清屏由调用方负责（[`crate::shaded::vertex_shaded::clear`]），本函数只做投影 / 裁剪 / 着色 / 深度混合。
///
/// `sampler` 为 `None` 时只吃常量材质；场景里有带贴图材质会显式报
/// [`SoftError::Unsupported`]（不静默降级）。返回写回 `color` / `depth` 与统计。
pub fn draw(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    sampler: Option<&dyn TextureSampler>,
    options: ShadedOptions,
) -> SoftResult<RasterOutcome> {
    draw_impl(scene, camera, extent, color, depth, sampler, options, None)
}

/// 同 [`draw`]，同时采集 V2 口径的 [`EmissiveMask`]（线性自发光种子 + 覆盖标记），
/// 供引擎光晕后处理按自发光掩码扩散光晕（而非按整幅画面的高光阈值猜种子）。
#[allow(clippy::too_many_arguments)]
pub fn draw_with_mask(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    sampler: Option<&dyn TextureSampler>,
    options: ShadedOptions,
    mask: &mut EmissiveMask,
) -> SoftResult<RasterOutcome> {
    draw_impl(
        scene,
        camera,
        extent,
        color,
        depth,
        sampler,
        options,
        Some(mask),
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_impl(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    sampler: Option<&dyn TextureSampler>,
    options: ShadedOptions,
    mut mask: Option<&mut EmissiveMask>,
) -> SoftResult<RasterOutcome> {
    if color.width() != depth.width() || color.height() != depth.height() {
        return Err(SoftError::TargetMismatch);
    }
    if color.width() != extent.width || color.height() != extent.height {
        return Err(SoftError::TargetMismatch);
    }
    if let Some(existing) = mask.as_ref() {
        if existing.extent() != extent {
            return Err(SoftError::TargetMismatch);
        }
    }
    if let Some(existing) = mask.as_mut() {
        existing.clear();
    }
    if !options.near.is_finite() || options.near <= 0.0 {
        return Err(SoftError::Unsupported(
            "soft: 近平面距离必须是有限正数（不静默改值）",
        ));
    }
    validate_textures(scene, sampler)?;
    let width = f64::from(extent.width.max(1));
    let height = f64::from(extent.height.max(1));
    let tan_half = (camera.horizontal_fov_deg.to_radians() * 0.5).tan();
    if !tan_half.is_finite() || tan_half <= 0.0 {
        return Err(SoftError::Unsupported("soft: 相机水平视场角非法"));
    }
    let aspect = width / height;
    let threads = raster_threads();
    let surfaces = scene.surfaces();
    // 单个表面 → 0~N 个裁剪后三角形（全程只读共享数据，输出写进调用方提供的复用缓冲）。
    let collect = |range: core::ops::Range<usize>,
                   local_opaque: &mut Vec<ShadedTriangle>,
                   local_transparent: &mut Vec<ShadedTriangle>|
     -> (u64, u64) {
        local_opaque.clear();
        local_transparent.clear();
        let mut local_triangles = 0_u64;
        let mut local_drawn = 0_u64;
        for surface_index in range {
            let surface = &surfaces[surface_index];
            let Some(geometric) = surface.normal() else {
                continue;
            };
            local_triangles += 1;
            let base = [
                ClipVertex {
                    view: view_space(surface.a, camera),
                    point: surface.a,
                    normal: surface_normal(surface, geometric, 0),
                    uv: surface.uvs.map(|uvs| uvs[0]),
                    tangent: surface.tangents.map(|t| t[0]),
                    color: surface.vertex_colors.map(|colors| colors[0]),
                },
                ClipVertex {
                    view: view_space(surface.b, camera),
                    point: surface.b,
                    normal: surface_normal(surface, geometric, 1),
                    uv: surface.uvs.map(|uvs| uvs[1]),
                    tangent: surface.tangents.map(|t| t[1]),
                    color: surface.vertex_colors.map(|colors| colors[1]),
                },
                ClipVertex {
                    view: view_space(surface.c, camera),
                    point: surface.c,
                    normal: surface_normal(surface, geometric, 2),
                    uv: surface.uvs.map(|uvs| uvs[2]),
                    tangent: surface.tangents.map(|t| t[2]),
                    color: surface.vertex_colors.map(|colors| colors[2]),
                },
            ];
            let opaque_surface = !surface_is_transparent(surface);
            let surface_index = surface_index as u32;
            // 快速路径：三个顶点都在近平面内（绝大多数三角形）不裁剪、不分配多边形缓冲。
            if base[0].view[2] > options.near
                && base[1].view[2] > options.near
                && base[2].view[2] > options.near
            {
                if let Some(projected) = project_clipped(
                    base,
                    surface_index,
                    width,
                    height,
                    tan_half,
                    aspect,
                    options.near,
                    opaque_surface,
                    extent,
                ) {
                    local_drawn += 1;
                    if opaque_surface {
                        local_opaque.push(projected);
                    } else {
                        local_transparent.push(projected);
                    }
                }
                continue;
            }
            let clipped = clip_near(&base, options.near);
            if clipped.len() < 3 {
                continue;
            }
            for i in 1..clipped.len() - 1 {
                let tri = [clipped[0], clipped[i], clipped[i + 1]];
                let Some(projected) = project_clipped(
                    tri,
                    surface_index,
                    width,
                    height,
                    tan_half,
                    aspect,
                    options.near,
                    opaque_surface,
                    extent,
                ) else {
                    continue;
                };
                local_drawn += 1;
                if opaque_surface {
                    local_opaque.push(projected);
                } else {
                    local_transparent.push(projected);
                }
            }
        }
        (local_triangles, local_drawn)
    };
    // 收集阶段按三角形下标连续分块并行；分块结果按下标顺序拼接，保持原提交顺序（稳定排序前提）。
    // 三类缓冲跨帧复用（`SHADED_SCRATCH`）：容量留在池里，稳态每帧不再申请 / 释放大块内存。
    let (mut opaque, mut transparent, mut parts) = {
        let mut scratch = SHADED_SCRATCH
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            std::mem::take(&mut scratch.opaque),
            std::mem::take(&mut scratch.transparent),
            std::mem::take(&mut scratch.parts),
        )
    };
    opaque.clear();
    transparent.clear();
    let mut triangles = 0_u64;
    let mut drawn = 0_u64;
    let collect_chunk = surfaces.len().div_ceil(threads).max(1);
    if threads <= 1 || surfaces.len() < 1024 {
        let (part_triangles, part_drawn) = collect(0..surfaces.len(), &mut opaque, &mut transparent);
        triangles += part_triangles;
        drawn += part_drawn;
    } else {
        let ranges: Vec<core::ops::Range<usize>> = (0..surfaces.len())
            .step_by(collect_chunk)
            .map(|start| start..(start + collect_chunk).min(surfaces.len()))
            .collect();
        parts.resize_with(ranges.len(), PartBuffers::default);
        let collect_ref = &collect;
        let joined: SoftResult<Vec<(u64, u64)>> = std::thread::scope(|scope| {
            let handles: Vec<_> = ranges
                .iter()
                .zip(parts.iter_mut())
                .map(|(range, slot)| {
                    let range = range.clone();
                    scope.spawn(move || {
                        let PartBuffers { opaque, transparent } = slot;
                        collect_ref(range, opaque, transparent)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle.join().map_err(|_| {
                        SoftError::Unsupported("soft: 收集阶段线程 panic")
                    })
                })
                .collect()
        });
        let counts = joined?;
        let total: usize = counts.iter().map(|&(count, _)| count as usize).sum();
        opaque.reserve(total);
        for (slot, &(part_triangles, part_drawn)) in parts.iter_mut().zip(counts.iter()) {
            triangles += part_triangles;
            drawn += part_drawn;
            opaque.extend(slot.opaque.drain(..));
            transparent.extend(slot.transparent.drain(..));
        }
    }
    // 排序只交换 u32 下标（比较器只读相邻 f64 距离），不再复制整条约 180 字节的三角形；
    // 稳定排序保留等距三角形的原始提交顺序，随后行带装箱按排序后的下标顺序写入。
    fn sort_indices(
        triangles: &[ShadedTriangle],
        indices: &mut [u32],
        front_to_back: bool,
    ) {
        if indices.len() < 2 {
            return;
        }
        indices.sort_by(|left, right| {
            let left_distance = triangles[*left as usize].distance;
            let right_distance = triangles[*right as usize].distance;
            let ordering = left_distance
                .partial_cmp(&right_distance)
                .unwrap_or(core::cmp::Ordering::Equal);
            if front_to_back {
                ordering
            } else {
                ordering.reverse()
            }
        });
    }
    let mut opaque_order: Vec<u32> = (0..opaque.len() as u32).collect();
    let mut transparent_order: Vec<u32> = (0..transparent.len() as u32).collect();
    sort_indices(&opaque, &mut opaque_order, true);
    sort_indices(&transparent, &mut transparent_order, false);
    let lighting = scene.lighting();
    // 方向光（主光 + 额外灯）的归一化方向与颜色只算一次：逐像素着色热路径不再重复
    // normalize 每盏灯，直接顺序读打包好的 (单位方向, 线性 RGB)。
    let mut prepared_lights: Vec<(Vector3, [f64; 3])> =
        Vec::with_capacity(1 + lighting.extra_lights.len());
    for (direction, light_color) in core::iter::once((lighting.direction, lighting.color)).chain(
        lighting
            .extra_lights
            .iter()
            .map(|extra| (extra.direction, extra.color)),
    ) {
        if let Some(unit) = normalize(direction) {
            prepared_lights.push((
                unit,
                [
                    f64::from(light_color.r),
                    f64::from(light_color.g),
                    f64::from(light_color.b),
                ],
            ));
        }
    }
    let directional_grids: Vec<Option<DirectionalShadowGrid>> = if options.shadows {
        prepared_lights
            .iter()
            .map(|(direction, _)| DirectionalShadowGrid::build(surfaces, *direction))
            .collect()
    } else {
        Vec::new()
    };
    let mut fragments = 0_u64;
    let mut occluded = 0_u64;
    let mut covered = 0_u64;
    // 并行口径：按更细的行带切分，每带直接借用颜色 / 深度 / 掩码的独占切片（不再新建目标并整带
    // 拷贝进出），线程从共享队列动态取带（空白带立即归还，几何集中的中段也能吃满所有核），
    // 带内仍按「不透明近→远、半透明远→近」顺序处理，带间无共享写区，输出与单线程逐像素一致。
    let threads = raster_threads();
    let width = extent.width as usize;
    let total_height = extent.height as usize;
    // 目标：每线程约 4 条带（动态调度平衡「几何只占屏幕中段」的负载不均）。
    let band_rows = if threads <= 1 || total_height < 16 {
        total_height
    } else {
        total_height
            .div_ceil(threads * 4)
            .max(4)
            .min(total_height)
    };
    let band_count = total_height.div_ceil(band_rows);

    // 行带装箱：三角形只进入其包围盒实际覆盖的行带。排序下标顺序同时作为每条带的提交顺序。
    let mut bin_scratch = TRIANGLE_BINS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    bin_scratch.opaque.rebuild(&opaque, &opaque_order, band_rows, total_height);
    bin_scratch
        .transparent
        .rebuild(&transparent, &transparent_order, band_rows, total_height);
    let has_mask = mask.is_some();
    let mut color_bands = color.texels_mut().chunks_mut(band_rows * width * 4);
    let mut depth_bands = depth.values_mut().chunks_mut(band_rows * width);
    let (mut seed_bands, mut cover_bands) = match mask.as_deref_mut() {
        Some(m) => (
            Some(m.seed.chunks_mut(band_rows * width * 3)),
            Some(m.cover.chunks_mut(band_rows * width)),
        ),
        None => (None, None),
    };
    let mut jobs: Vec<BandJob<'_>> = Vec::with_capacity(band_count);
    for band_index in 0..band_count {
        let y_start = band_index * band_rows;
        let y_end = (y_start + band_rows).min(total_height);
        jobs.push(BandJob {
            y_start: y_start as u32,
            y_end: y_end as u32,
            opaque_indices: bin_scratch.opaque.band_indices(band_index),
            transparent_indices: bin_scratch.transparent.band_indices(band_index),
            band: BandTarget {
                width,
                rows: y_end - y_start,
                texels: color_bands.next().expect("颜色行带数应与带数一致"),
                depth: depth_bands.next().expect("深度行带数应与带数一致"),
                seed: seed_bands.as_mut().and_then(|iter| iter.next()),
                cover: cover_bands.as_mut().and_then(|iter| iter.next()),
                has_mask,
            },
        });
    }
    drop(color_bands);
    drop(depth_bands);
    drop(seed_bands);
    drop(cover_bands);

    if band_count <= 1 {
        if let Some(mut job) = jobs.pop() {
            let (band_fragments, band_occluded, band_covered) = render_pixel_band(
                &opaque,
                job.opaque_indices,
                &transparent,
                job.transparent_indices,
                scene,
                camera,
                lighting,
                &prepared_lights,
                &directional_grids,
                sampler,
                options.shadows,
                &mut job.band,
                job.y_start,
                job.y_end,
            )?;
            fragments += band_fragments;
            occluded += band_occluded;
            covered += band_covered;
        }
    } else {
        let queue = std::sync::Mutex::new(jobs);
        let workers = threads.min(band_count).max(1);
        let results: Vec<SoftResult<(u64, u64, u64)>> = std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                let queue_ref = &queue;
                let opaque_ref = &opaque;
                let transparent_ref = &transparent;
                let lights_ref = &prepared_lights;
                let grids_ref = &directional_grids;
                handles.push(scope.spawn(move || -> SoftResult<(u64, u64, u64)> {
                    let mut total = (0_u64, 0_u64, 0_u64);
                    loop {
                        let next = queue_ref
                            .lock()
                            .map_err(|_| SoftError::Unsupported("soft: 行带队列锁失效"))?
                            .pop();
                        let Some(mut job) = next else {
                            break;
                        };
                        let (band_fragments, band_occluded, band_covered) =
                            render_pixel_band(
                                opaque_ref,
                                job.opaque_indices,
                                transparent_ref,
                                job.transparent_indices,
                                scene,
                                camera,
                                lighting,
                                lights_ref,
                                grids_ref,
                                sampler,
                                options.shadows,
                                &mut job.band,
                                job.y_start,
                                job.y_end,
                            )?;
                        total.0 += band_fragments;
                        total.1 += band_occluded;
                        total.2 += band_covered;
                    }
                    Ok(total)
                }));
            }
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err(SoftError::Unsupported("soft: 行带线程 panic")))
                })
                .collect()
        });
        for result in results {
            let (band_fragments, band_occluded, band_covered) = result?;
            fragments += band_fragments;
            occluded += band_occluded;
            covered += band_covered;
        }
    }
    // 收集缓冲归还复用池：下一帧直接复用容量，不再重新申请大块内存。
    if let Ok(mut scratch) = SHADED_SCRATCH.lock() {
        scratch.opaque = opaque;
        scratch.transparent = transparent;
        scratch.parts = parts;
    }
    Ok(RasterOutcome {
        triangles,
        drawn,
        fragments,
        covered,
        occluded,
    })
}

/// 一条行带的独占可写切片视图（颜色 / 深度 / 自发光掩码）。
struct BandTarget<'a> {
    width: usize,
    rows: usize,
    texels: &'a mut [f32],
    depth: &'a mut [f32],
    seed: Option<&'a mut [f32]>,
    cover: Option<&'a mut [u8]>,
    has_mask: bool,
}

impl BandTarget<'_> {
    /// 记录一个可见自发光片元（与 [`EmissiveMask::record`] 同口径；像素必已在画幅内）。
    #[inline]
    fn record_mask(&mut self, x: usize, y: usize, emissive: [f32; 3]) {
        if !self.has_mask {
            return;
        }
        let (Some(seed), Some(cover)) = (self.seed.as_deref_mut(), self.cover.as_deref_mut())
        else {
            return;
        };
        let index = y * self.width + x;
        let base = index * 3;
        for channel in 0..3 {
            let value = emissive[channel];
            if value > seed[base + channel] {
                seed[base + channel] = value;
            }
        }
        cover[index] = 1;
    }
}

/// 一个待处理行带任务（动态队列元素）。
struct BandJob<'a> {
    y_start: u32,
    y_end: u32,
    opaque_indices: &'a [u32],
    transparent_indices: &'a [u32],
    band: BandTarget<'a>,
}

/// 渲染一个横向行带：`y_start..y_end` 是屏幕行号（同时也是本地行带坐标的偏移）；
/// `band` 直接借用全局目标的对应行带切片。
#[allow(clippy::too_many_arguments)]
fn render_pixel_band(
    opaque: &[ShadedTriangle],
    opaque_indices: &[u32],
    transparent: &[ShadedTriangle],
    transparent_indices: &[u32],
    scene: &TraceScene,
    camera: &PinholeCamera,
    lighting: &Lighting,
    lights: &[(Vector3, [f64; 3])],
    directional_grids: &[Option<DirectionalShadowGrid>],
    sampler: Option<&dyn TextureSampler>,
    shadows: bool,
    band: &mut BandTarget<'_>,
    y_start: u32,
    y_end: u32,
) -> SoftResult<(u64, u64, u64)> {
    let mut fragments = 0_u64;
    let mut occluded = 0_u64;
    let mut covered = 0_u64;
    // 不透明：近→远，启用包围盒深度预测试（遮挡剔除），深度测试通过才着色。
    for &index in opaque_indices {
        let tri = &opaque[index as usize];
        if bbox_occluded_band(tri, band, y_start) {
            occluded += 1;
            continue;
        }
        let (written, first_covered) = rasterize_shaded_triangle(
            tri,
            scene,
            camera,
            lighting,
            lights,
            directional_grids,
            sampler,
            shadows,
            y_start,
            y_end,
            band,
        )?;
        fragments += written;
        covered += first_covered;
    }
    // 半透明：远→近，只测不透明深度、不写深度。
    for &index in transparent_indices {
        let tri = &transparent[index as usize];
        let (written, first_covered) = rasterize_shaded_triangle(
            tri,
            scene,
            camera,
            lighting,
            lights,
            directional_grids,
            sampler,
            shadows,
            y_start,
            y_end,
            band,
        )?;
        fragments += written;
        covered += first_covered;
    }
    Ok((fragments, occluded, covered))
}

/// 入口校验：带贴图材质必须有采样器、UV；法线贴图还必须有逐顶点切线基。
fn validate_textures(
    scene: &TraceScene,
    sampler: Option<&dyn TextureSampler>,
) -> SoftResult<()> {
    for surface in scene.surfaces() {
        let material = &surface.material;
        if material.has_textures() && sampler.is_none() {
            return Err(SoftError::Unsupported(
                "soft: 光栅材质带贴图，需经 draw 注入 &dyn TextureSampler（缺注入显式报错）",
            ));
        }
        if material.has_textures() && surface.uvs.is_none() {
            return Err(SoftError::Unsupported(
                "soft: 光栅带贴图材质的面缺少逐顶点 UV（不伪造 UV）",
            ));
        }
        if material.textures[9].is_some() && surface.tangents.is_none() {
            return Err(SoftError::Unsupported(
                "soft: 光栅法线贴图需要逐顶点切线基，该面没有 tangents（不伪造切线基）",
            ));
        }
    }
    Ok(())
}

/// 顶点法线：有逐顶点法线取它，否则用几何面法线；统一归一化。
fn surface_normal(surface: &Surface, geometric: Vector3, slot: usize) -> Vector3 {
    let raw = match &surface.normals {
        Some(normals) => Vector3 {
            x: f64::from(normals[slot][0]),
            y: f64::from(normals[slot][1]),
            z: f64::from(normals[slot][2]),
        },
        None => geometric,
    };
    normalize(raw).unwrap_or(geometric)
}

/// 视空间近平面裁剪（`z > near`）：返回裁剪后的凸多边形（3 或 4 个顶点）。
fn clip_near(vertices: &[ClipVertex; 3], near: f64) -> Vec<ClipVertex> {
    let mut out: Vec<ClipVertex> = Vec::with_capacity(4);
    for i in 0..3 {
        let current = vertices[i];
        let previous = vertices[(i + 2) % 3];
        let current_in = current.view[2] > near;
        let previous_in = previous.view[2] > near;
        if current_in != previous_in {
            let denominator = current.view[2] - previous.view[2];
            let t = if denominator.abs() > 1.0e-15 {
                (near - previous.view[2]) / denominator
            } else {
                0.0
            };
            // 交点精确落在近平面上：插值出来的 z 可能比 near 小一个 ulp（或大一个 ulp），
            // 小一点点会在 `project_clipped` 的 `z <= near` 判断里被当成出界整块丢掉。
            let mut intersection = lerp_clip(previous, current, t);
            intersection.view[2] = near;
            out.push(intersection);
        }
        if current_in {
            out.push(current);
        }
    }
    out
}

/// 裁剪边上线性插值全部顶点属性。
fn lerp_clip(a: ClipVertex, b: ClipVertex, t: f64) -> ClipVertex {
    let lerp = |x: f64, y: f64| x + (y - x) * t;
    ClipVertex {
        view: [
            lerp(a.view[0], b.view[0]),
            lerp(a.view[1], b.view[1]),
            lerp(a.view[2], b.view[2]),
        ],
        point: Point3D {
            x: lerp(a.point.x, b.point.x),
            y: lerp(a.point.y, b.point.y),
            z: lerp(a.point.z, b.point.z),
        },
        normal: normalize(Vector3 {
            x: lerp(a.normal.x, b.normal.x),
            y: lerp(a.normal.y, b.normal.y),
            z: lerp(a.normal.z, b.normal.z),
        })
        .unwrap_or(a.normal),
        uv: match (a.uv, b.uv) {
            (Some(ua), Some(ub)) => Some([
                ua[0] + (ub[0] - ua[0]) * t as f32,
                ua[1] + (ub[1] - ua[1]) * t as f32,
            ]),
            _ => None,
        },
        tangent: match (a.tangent, b.tangent) {
            (Some(ta), Some(tb)) => Some([
                ta[0] + (tb[0] - ta[0]) * t as f32,
                ta[1] + (tb[1] - ta[1]) * t as f32,
                ta[2] + (tb[2] - ta[2]) * t as f32,
                ta[3],
            ]),
            _ => None,
        },
        color: match (a.color, b.color) {
            (Some(ca), Some(cb)) => Some([
                ca[0] + (cb[0] - ca[0]) * t as f32,
                ca[1] + (cb[1] - ca[1]) * t as f32,
                ca[2] + (cb[2] - ca[2]) * t as f32,
            ]),
            _ => None,
        },
    }
}

/// 三角形是否走半透明层：常量 opacity < 1、接了 opacity/opacityThreshold 贴图。
fn surface_is_transparent(surface: &Surface) -> bool {
    let material = &surface.material;
    material.opacity.clamp(0.0, 1.0) < 1.0
        || material.textures[6].is_some()
        || material.textures[7].is_some()
}

/// 裁剪后的三角形 → 屏幕空间 + 深度 + 包围盒（背面剔除失败 / 视锥外返回 `None`）。
#[allow(clippy::too_many_arguments)]
fn project_clipped(
    triangle: [ClipVertex; 3],
    surface_index: u32,
    width: f64,
    height: f64,
    tan_half: f64,
    aspect: f64,
    near: f64,
    opaque: bool,
    extent: Extent2D,
) -> Option<ShadedTriangle> {
    let mut vertices = [ShadedVertex {
        screen: [0.0; 3],
        view_w: 1.0,
        point: Point3D::default(),
        normal: Vector3::default(),
        uv: None,
        tangent: None,
        color: None,
    }; 3];
    let mut distance = 0.0_f64;
    let mut min_depth = f64::INFINITY;
    for (slot, vertex) in triangle.iter().enumerate() {
        let z = vertex.view[2];
        // 近平面裁剪出来的交点 `z == near`（精确落在近平面上的顶点是合法的），只有严格更近的才出界。
        if z < near {
            return None;
        }
        let (sx, sy) = screen_from_view(vertex.view, width, height, tan_half, aspect);
        let depth_ndc = 1.0 - near / z;
        min_depth = min_depth.min(depth_ndc);
        distance += z;
        vertices[slot] = ShadedVertex {
            screen: [sx, sy, depth_ndc],
            view_w: z,
            point: vertex.point,
            normal: vertex.normal,
            uv: vertex.uv,
            tangent: vertex.tangent,
            color: vertex.color,
        };
    }
    let mut signed = edge2(vertices[0].screen, vertices[1].screen, vertices[2].screen);
    // 屏幕系 Y 向下：CCW 正面有向面积为负；>= 0 剔除背面。
    if signed >= 0.0 || signed.abs() <= 1.0e-12 {
        return None;
    }
    // 统一成面积为正（交换顶点 1 / 2），后面 `w0/w1/w2 全 > 0 即在内部` 才成立。
    vertices.swap(1, 2);
    signed = -signed;
    let mut min_x = vertices[0].screen[0];
    let mut min_y = vertices[0].screen[1];
    let mut max_x = min_x;
    let mut max_y = min_y;
    for v in &vertices[1..] {
        min_x = min_x.min(v.screen[0]);
        min_y = min_y.min(v.screen[1]);
        max_x = max_x.max(v.screen[0]);
        max_y = max_y.max(v.screen[1]);
    }
    // 视锥剔除：屏幕包围盒与画幅不相交直接跳过。
    if max_x < 0.0 || max_y < 0.0 || min_x > width || min_y > height {
        return None;
    }
    let x0 = (min_x.floor() as i64).max(0);
    let y0 = (min_y.floor() as i64).max(0);
    let x1 = (max_x.ceil() as i64).min(i64::from(extent.width) - 1);
    let y1 = (max_y.ceil() as i64).min(i64::from(extent.height) - 1);
    if x0 > x1 || y0 > y1 {
        return None;
    }
    Some(ShadedTriangle {
        vertices,
        inv_area: 1.0 / signed,
        min_depth,
        distance: distance / 3.0,
        bbox: [x0, y0, x1, y1],
        opaque,
        surface_index,
    })
}

/// 包围盒深度预测试（行带版）：若与行带相交的包围盒内每个像素的当前深度都严格不晚于
/// 三角形最近深度，整块被遮挡。`depth` 为本地行带目标，`y_offset` 把屏幕 y 换算成本地 y。
fn bbox_occluded_band(tri: &ShadedTriangle, band: &BandTarget<'_>, scene_y_start: u32) -> bool {
    let [_x0, y0, _x1, y1] = tri.bbox;
    let start = y0.max(i64::from(scene_y_start));
    let end = y1.min(i64::from(scene_y_start) + band.rows as i64 - 1);
    if start > end {
        return true;
    }
    let width = band.width as i64;
    let x0 = tri.bbox[0].clamp(0, width - 1);
    let x1 = tri.bbox[2].clamp(0, width - 1);
    for y in start..=end {
        let row = (y as usize - scene_y_start as usize) * band.width;
        for x in x0..=x1 {
            let current = band.depth[row + x as usize];
            if f64::from(current) > tri.min_depth {
                return false;
            }
        }
    }
    true
}

/// 逐像素光栅化一个三角形并着色；返回（实际混合写入数，首次写入深度的唯一覆盖像素数）。
#[allow(clippy::too_many_arguments)]
fn rasterize_shaded_triangle(
    tri: &ShadedTriangle,
    scene: &TraceScene,
    camera: &PinholeCamera,
    lighting: &Lighting,
    lights: &[(Vector3, [f64; 3])],
    directional_grids: &[Option<DirectionalShadowGrid>],
    sampler: Option<&dyn TextureSampler>,
    shadows: bool,
    scene_y_start: u32,
    scene_y_end: u32,
    band: &mut BandTarget<'_>,
) -> SoftResult<(u64, u64)> {
    let [v0, v1, v2] = tri.vertices;
    let q0 = [v0.screen[0], v0.screen[1]];
    let q1 = [v1.screen[0], v1.screen[1]];
    let q2 = [v2.screen[0], v2.screen[1]];
    let inv_w0 = 1.0 / v0.view_w;
    let inv_w1 = 1.0 / v1.view_w;
    let inv_w2 = 1.0 / v2.view_w;
    let [x0, y0, x1, y1] = tri.bbox;
    let y0 = y0.max(i64::from(scene_y_start));
    let y1 = y1.min(i64::from(scene_y_end) - 1);
    if y0 > y1 {
        return Ok((0, 0));
    }
    let width = band.width;
    let x0 = x0.clamp(0, width as i64 - 1);
    let x1 = x1.clamp(0, width as i64 - 1);
    let surface = &scene.surfaces()[tri.surface_index as usize];
    let mut written = 0_u64;
    let mut first_covered = 0_u64;
    for y in y0..=y1 {
        let local_y = (y - i64::from(scene_y_start)) as usize;
        let row_index = local_y * width;
        for x in x0..=x1 {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            let w0 = edge_px(q1, q2, px, py);
            let w1 = edge_px(q2, q0, px, py);
            let w2 = edge_px(q0, q1, px, py);
            if w0 <= 0.0 || w1 <= 0.0 || w2 <= 0.0 {
                continue;
            }
            let b0 = w0 * tri.inv_area * inv_w0;
            let b1 = w1 * tri.inv_area * inv_w1;
            let b2 = w2 * tri.inv_area * inv_w2;
            let sum = b0 + b1 + b2;
            if !sum.is_finite() || sum <= 0.0 {
                continue;
            }
            let i0 = b0 / sum;
            let i1 = b1 / sum;
            let i2 = (1.0 - i0 - i1).max(0.0);
            let z = v0.screen[2] * i0 + v1.screen[2] * i1 + v2.screen[2] * i2;
            let pixel_index = row_index + x as usize;
            let zf = z as f32;
            if tri.opaque {
                // DepthTest::Less：新值严格更近才写（与 DepthTarget::test_and_write 等价）。
                let previous_depth = band.depth[pixel_index];
                if !(zf < previous_depth) {
                    continue;
                }
                // 清屏深度为 1.0；只有首次通过深度测试的像素计入唯一覆盖数，后续更近片元不重复计数。
                if previous_depth >= 1.0 {
                    first_covered += 1;
                }
                band.depth[pixel_index] = zf;
            } else if z >= f64::from(band.depth[pixel_index]) {
                continue;
            }

            let mut point = Point3D {
                x: v0.point.x * i0 + v1.point.x * i1 + v2.point.x * i2,
                y: v0.point.y * i0 + v1.point.y * i1 + v2.point.y * i2,
                z: v0.point.z * i0 + v1.point.z * i1 + v2.point.z * i2,
            };
            let mut normal = normalize(Vector3 {
                x: v0.normal.x * i0 + v1.normal.x * i1 + v2.normal.x * i2,
                y: v0.normal.y * i0 + v1.normal.y * i1 + v2.normal.y * i2,
                z: v0.normal.z * i0 + v1.normal.z * i1 + v2.normal.z * i2,
            })
            .or_else(|| surface.normal())
            .unwrap_or(v0.normal);
            let mut to_eye = Vector3 {
                x: camera.origin.x - point.x,
                y: camera.origin.y - point.y,
                z: camera.origin.z - point.z,
            };
            if dot(normal, to_eye) < 0.0 {
                normal = Vector3 {
                    x: -normal.x,
                    y: -normal.y,
                    z: -normal.z,
                };
            }

            // 材质复制提前：UV / 切线只在对应贴图确实存在时插值，常量材质不再算未使用属性。
            let mut material = surface.material;
            let needs_uv = material.has_textures();
            let uv = if needs_uv {
                match (v0.uv, v1.uv, v2.uv) {
                    (Some(a), Some(b), Some(c)) => Some([
                        (a[0] as f64 * i0 + b[0] as f64 * i1 + c[0] as f64 * i2) as f32,
                        (a[1] as f64 * i0 + b[1] as f64 * i1 + c[1] as f64 * i2) as f32,
                    ]),
                    _ => None,
                }
            } else {
                None
            };
            let needs_tangent = material.textures[9].is_some();
            let tangent = if needs_tangent {
                match (v0.tangent, v1.tangent, v2.tangent) {
                    (Some(a), Some(b), Some(c)) => Some(Vector3 {
                        x: a[0] as f64 * i0 + b[0] as f64 * i1 + c[0] as f64 * i2,
                        y: a[1] as f64 * i0 + b[1] as f64 * i1 + c[1] as f64 * i2,
                        z: a[2] as f64 * i0 + b[2] as f64 * i1 + c[2] as f64 * i2,
                    }),
                    _ => None,
                }
            } else {
                None
            };
            if needs_uv {
                let Some(injected) = sampler else {
                    return Err(SoftError::Unsupported(
                        "soft: 光栅带贴图材质缺 TextureSampler 注入",
                    ));
                };
                let Some(uv) = uv else {
                    return Err(SoftError::Unsupported(
                        "soft: 光栅带贴图材质面缺少 UV（不伪造 UV）",
                    ));
                };
                material.resolve_in_place(normal, tangent, uv, injected)?;
                if let Some(resolved) = material.normal {
                    normal = normalize(resolved).unwrap_or(normal);
                }
            }
            // 顶点色（如可视化映射出的标量色）：按透视校正重心插值后乘到基色上（材质基色白 = 原样出顶点色）。
            if let (Some(c0), Some(c1), Some(c2)) = (v0.color, v1.color, v2.color) {
                for channel in 0..3 {
                    let value = c0[channel] as f64 * i0
                        + c1[channel] as f64 * i1
                        + c2[channel] as f64 * i2;
                    let factor = value.clamp(0.0, 1.0) as f32;
                    match channel {
                        0 => material.base_color.r *= factor,
                        1 => material.base_color.g *= factor,
                        _ => material.base_color.b *= factor,
                    }
                }
            }
            if material.opacity < material.opacity_threshold {
                continue;
            }
            // 置换：片元点按材质位移向量平移（常量 + 置换贴图解码已在采样里叠加），视角随新点重算。
            let displacement = material.displacement;
            if displacement != [0.0; 3] {
                point = Point3D {
                    x: point.x + f64::from(displacement[0]),
                    y: point.y + f64::from(displacement[1]),
                    z: point.z + f64::from(displacement[2]),
                };
                to_eye = Vector3 {
                    x: camera.origin.x - point.x,
                    y: camera.origin.y - point.y,
                    z: camera.origin.z - point.z,
                };
            }
            if band.has_mask {
                let emissive = [
                    material.emissive.r,
                    material.emissive.g,
                    material.emissive.b,
                ];
                if emissive[0] > 0.0 || emissive[1] > 0.0 || emissive[2] > 0.0 {
                    band.record_mask(x as usize, local_y, emissive);
                }
            }
            let view = normalize(to_eye).unwrap_or(Vector3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            });
            let source = shade_surface(
                &material,
                normal,
                view,
                point,
                lighting,
                lights,
                directional_grids,
                scene,
                shadows,
            );
            let base = pixel_index * 4;
            let destination = Color4 {
                r: band.texels[base],
                g: band.texels[base + 1],
                b: band.texels[base + 2],
                a: band.texels[base + 3],
            };
            let blended = blend_over(destination, source);
            band.texels[base] = blended.r;
            band.texels[base + 1] = blended.g;
            band.texels[base + 2] = blended.b;
            band.texels[base + 3] = blended.a;
            written += 1;
        }
    }
    Ok((written, first_covered))
}

/// 边函数（像素坐标连续值）。
fn edge_px(a: [f64; 2], b: [f64; 2], px: f64, py: f64) -> f64 {
    (b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])
}

/// 逐像素 PBR 直接光着色（Lambert 漫反射 + Blinn-Phong 近似高光 + 阴影 + 环境项 + 自发光）。
#[allow(clippy::too_many_arguments)]
fn shade_surface(
    material: &SurfaceMaterial,
    normal: Vector3,
    view: Vector3,
    point: Point3D,
    lighting: &Lighting,
    lights: &[(Vector3, [f64; 3])],
    directional_grids: &[Option<DirectionalShadowGrid>],
    scene: &TraceScene,
    shadows: bool,
) -> Color4 {
    let roughness = f64::from(material.roughness.clamp(0.04, 1.0));
    let occlusion = f64::from(material.occlusion.clamp(0.0, 1.0));
    let diffuse_weight = material.diffuse_weight();
    let base = [
        f64::from(material.base_color.r),
        f64::from(material.base_color.g),
        f64::from(material.base_color.b),
    ];
    let mut rgb = [
        f64::from(material.emissive.r),
        f64::from(material.emissive.g),
        f64::from(material.emissive.b),
    ];
    // 环境项：穹顶灯已折进 lighting.ambient（与路径追踪同一口径）；AO 压漫反射环境。
    let ambient = f64::from(lighting.ambient);
    for channel in 0..3 {
        rgb[channel] += ambient * base[channel] * diffuse_weight * occlusion;
    }
    // 清漆透射率（简化：按 N·V 菲涅耳压低基底能量，与 path.rs 同式）。
    let n_dot_v = dot(normal, view).clamp(0.0, 1.0);
    let coat = f64::from(material.clearcoat.clamp(0.0, 1.0));
    let fresnel = 0.04 + 0.96 * (1.0 - n_dot_v).powi(5);
    let transmission = (1.0 - coat * fresnel).clamp(0.0, 1.0);
    let f0 = material.f0();
    let alpha = roughness * roughness;
    let exponent = (2.0 / (alpha * alpha).max(1.0e-4) - 2.0).clamp(1.0, 256.0);
    let spec_norm = (exponent + 2.0) / 8.0;
    let offset = Point3D {
        x: point.x + normal.x * 1.0e-3,
        y: point.y + normal.y * 1.0e-3,
        z: point.z + normal.z * 1.0e-3,
    };
    // 逐像素热路径：方向光用调用方预先归一化好的 (单位方向, 线性 RGB) 列表，逐像素零 normalize、零分配。
    for (light_index, &(light_dir, light)) in lights.iter().enumerate() {
        let n_dot_l = dot(normal, light_dir);
        if n_dot_l <= 0.0 {
            continue;
        }
        if shadows {
            let shadow_ray = Ray3D {
                origin: offset,
                direction: light_dir,
            };
            let blocked = directional_grids
                .get(light_index)
                .and_then(|grid| grid.as_ref())
                .and_then(|grid| grid.occluded_fast(offset, 1.0e-4, f64::INFINITY))
                .unwrap_or_else(|| scene.occluded(&shadow_ray, 1.0e-4));
            if blocked {
                continue;
            }
        }
        let half = normalize(Vector3 {
            x: light_dir.x + view.x,
            y: light_dir.y + view.y,
            z: light_dir.z + view.z,
        });
        let spec = match half {
            Some(h) => {
                let n_dot_h = dot(normal, h).clamp(0.0, 1.0);
                n_dot_h.powf(exponent) * spec_norm * n_dot_l
            }
            None => 0.0,
        };
        for channel in 0..3 {
            let diffuse = base[channel] * diffuse_weight * n_dot_l * occlusion * transmission;
            let glossy = f0[channel] * spec;
            rgb[channel] += (diffuse + glossy) * light[channel];
        }
    }
    // 物理灯（迁自 V2 `light.rs`）：每盏取确定性代表样本（矩形面心 / 圆盘盘心 /
    // 柱面最近侧点 / 球光球心），按与 NEE 同一套 `L_e / pdf`（球光 1/d²）衰减与两瓣权重
    // 直接光；阴影射线只测到灯距离 `dist − 1e-3` 之前（越灯面不算遮挡）。
    for light in scene.area_lights() {
        let Some(sample) = light.representative(point) else {
            continue;
        };
        let light_dir = sample.direction;
        let n_dot_l = dot(normal, light_dir);
        if n_dot_l <= 0.0 {
            continue;
        }
        if shadows {
            let t_max = sample.distance - 1.0e-3;
            if t_max <= 1.0e-4 {
                continue;
            }
            let shadow_ray = Ray3D {
                origin: offset,
                direction: light_dir,
            };
            if scene.occluded_until(&shadow_ray, 1.0e-4, t_max) {
                continue;
            }
        }
        let half = normalize(Vector3 {
            x: light_dir.x + view.x,
            y: light_dir.y + view.y,
            z: light_dir.z + view.z,
        });
        let spec = match half {
            Some(h) => {
                let n_dot_h = dot(normal, h).clamp(0.0, 1.0);
                n_dot_h.powf(exponent) * spec_norm * n_dot_l
            }
            None => 0.0,
        };
        let divisor = if sample.delta {
            1.0
        } else {
            sample.pdf.max(1.0e-9)
        };
        for channel in 0..3 {
            let diffuse = base[channel]
                * diffuse_weight
                * n_dot_l
                * occlusion
                * transmission
                * light.diffuse;
            let glossy = f0[channel] * spec * light.specular;
            rgb[channel] += (diffuse + glossy) * (sample.radiance[channel] / divisor);
        }
    }
    let clamp_unit = |value: f64| value.clamp(0.0, 1.0) as f32;
    Color4 {
        r: clamp_unit(rgb[0]),
        g: clamp_unit(rgb[1]),
        b: clamp_unit(rgb[2]),
        a: material.opacity.clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle_scene() -> (TraceScene, PinholeCamera, Extent2D) {
        let a = Point3D { x: -0.5, y: -0.5, z: 0.0 };
        let b = Point3D { x: 0.5, y: -0.5, z: 0.0 };
        let c = Point3D { x: -0.5, y: 0.5, z: 0.0 };
        let scene = TraceScene::new(
            vec![Surface::new(
                a,
                b,
                c,
                SurfaceMaterial::diffuse(Color4 { r: 0.8, g: 0.8, b: 0.8, a: 1.0 }),
            )],
            Lighting::default(),
        );
        let camera = PinholeCamera::new(
            Point3D { x: 0.0, y: 0.0, z: 2.0 },
            Vector3 { x: 0.0, y: 0.0, z: -1.0 },
            Vector3 { x: 0.0, y: 1.0, z: 0.0 },
            60.0,
        );
        (scene, camera, Extent2D { width: 32, height: 32 })
    }

    #[test]
    fn shaded_draw_covers_pixels() {
        let (scene, camera, extent) = triangle_scene();
        let (mut color, mut depth) = crate::shaded::vertex_shaded::clear(&scene, extent).unwrap();
        let outcome = draw(
            &scene,
            &camera,
            extent,
            &mut color,
            &mut depth,
            None,
            ShadedOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.triangles, 1);
        assert_eq!(outcome.drawn, 1, "正面三角形通过剔除：{outcome:?}");
        assert!(outcome.fragments > 0, "应有片元写入：{outcome:?}");
    }

    struct SolidSampler(Color4);

    impl TextureSampler for SolidSampler {
        fn sample_binding(
            &self,
            _binding: &geom23_contracts::material::TextureBinding,
            _uv: [f32; 2],
        ) -> Option<Color4> {
            Some(self.0)
        }

        fn is_bound(&self, _binding: &geom23_contracts::material::TextureBinding) -> bool {
            true
        }
    }

    fn textured_triangle_scene() -> (TraceScene, PinholeCamera, Extent2D) {
        let a = Point3D { x: -0.5, y: -0.5, z: 0.0 };
        let b = Point3D { x: 0.5, y: -0.5, z: 0.0 };
        let c = Point3D { x: -0.5, y: 0.5, z: 0.0 };
        let mut material = SurfaceMaterial::diffuse(Color4 { r: 0.9, g: 0.9, b: 0.9, a: 1.0 });
        material.textures[0] = Some(geom23_contracts::material::TextureBinding::rgb(
            geom23_contracts::gpu_resource::TextureHandle(1),
        ));
        let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let scene = TraceScene::new(
            vec![Surface::new(a, b, c, material).with_uvs(uv)],
            Lighting {
                ambient: 0.5,
                ..Lighting::default()
            },
        );
        let camera = PinholeCamera::new(
            Point3D { x: 0.0, y: 0.0, z: 2.0 },
            Vector3 { x: 0.0, y: 0.0, z: -1.0 },
            Vector3 { x: 0.0, y: 1.0, z: 0.0 },
            60.0,
        );
        (scene, camera, Extent2D { width: 32, height: 32 })
    }

    #[test]
    fn textured_triangle_samples_the_injected_sampler_per_pixel() {
        let (scene, camera, extent) = textured_triangle_scene();
        let (mut color, mut depth) = crate::shaded::vertex_shaded::clear(&scene, extent).unwrap();
        let sampler = SolidSampler(Color4 { r: 1.0, g: 0.0, b: 0.0, a: 1.0 });
        let outcome = draw(
            &scene,
            &camera,
            extent,
            &mut color,
            &mut depth,
            Some(&sampler),
            ShadedOptions::default(),
        )
        .expect("带贴图可光栅化");
        assert!(outcome.fragments > 0);
        let (mut max_r, mut max_g) = (0.0_f32, 0.0_f32);
        for texel in color.texels().chunks_exact(4) {
            max_r = max_r.max(texel[0]);
            max_g = max_g.max(texel[1]);
        }
        assert!(
            max_r > 0.3 && max_r > max_g * 2.0,
            "采样到红色基色贴图：r={max_r}, g={max_g}"
        );
    }

    #[test]
    fn missing_sampler_with_textures_is_rejected_not_silently_ignored() {
        let (scene, camera, extent) = textured_triangle_scene();
        let (mut color, mut depth) = crate::shaded::vertex_shaded::clear(&scene, extent).unwrap();
        let error = draw(
            &scene,
            &camera,
            extent,
            &mut color,
            &mut depth,
            None,
            ShadedOptions::default(),
        )
        .expect_err("缺采样器要显式报错");
        assert!(matches!(error, SoftError::Unsupported(_)));
    }

    #[test]
    fn shadow_ray_dims_the_direct_term_when_an_occluder_blocks_the_light() {
        let a = Point3D { x: -0.5, y: -0.5, z: 0.0 };
        let b = Point3D { x: 0.5, y: -0.5, z: 0.0 };
        let c = Point3D { x: -0.5, y: 0.5, z: 0.0 };
        let material = SurfaceMaterial::diffuse(Color4 { r: 0.9, g: 0.9, b: 0.9, a: 1.0 });
        let lighting = Lighting {
            direction: Vector3 { x: 0.0, y: 0.0, z: 1.0 },
            color: Color4 { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            extra_lights: Vec::new(),
            ambient: 0.0,
            background: Color4 { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
        };
        let occluder = Surface::new(
            Point3D { x: -0.25, y: -0.25, z: 0.5 },
            Point3D { x: -0.25, y: 0.25, z: 0.5 },
            Point3D { x: 0.25, y: -0.25, z: 0.5 },
            material,
        );
        let camera = PinholeCamera::new(
            Point3D { x: 0.0, y: 0.0, z: 2.0 },
            Vector3 { x: 0.0, y: 0.0, z: -1.0 },
            Vector3 { x: 0.0, y: 1.0, z: 0.0 },
            60.0,
        );
        let extent = Extent2D { width: 32, height: 32 };
        let mean_luma = |surfaces: Vec<Surface>, shadows: bool| {
            let scene = TraceScene::new(surfaces, lighting.clone());
            let (mut color, mut depth) = crate::shaded::vertex_shaded::clear(&scene, extent).unwrap();
            draw(
                &scene,
                &camera,
                extent,
                &mut color,
                &mut depth,
                None,
                ShadedOptions { shadows, ..ShadedOptions::default() },
            )
            .unwrap();
            let texels = color.texels();
            let sum: f32 = texels
                .chunks_exact(4)
                .map(|texel| {
                    geom23_math::color::linear_luminance([
                        f64::from(texel[0]),
                        f64::from(texel[1]),
                        f64::from(texel[2]),
                    ]) as f32
                })
                .sum();
            sum / (texels.len() / 4) as f32
        };
        let unshadowed = mean_luma(vec![Surface::new(a, b, c, material)], true);
        let shadowed = mean_luma(vec![Surface::new(a, b, c, material), occluder], true);
        let without_shadow_toggle = mean_luma(
            vec![Surface::new(a, b, c, material), occluder],
            false,
        );
        assert!(unshadowed > 0.05, "无遮挡时被照亮：{unshadowed}");
        assert!(
            shadowed < unshadowed * 0.9,
            "遮挡物把直接光压暗：shadowed={shadowed}, unshadowed={unshadowed}"
        );
        assert!(
            without_shadow_toggle > shadowed,
            "关阴影后恢复亮度：{without_shadow_toggle} vs {shadowed}"
        );
    }

    #[test]
    fn directional_shadow_grid_matches_scene_occlusion() {
        let material = SurfaceMaterial::diffuse(Color4 {
            r: 0.8,
            g: 0.8,
            b: 0.8,
            a: 1.0,
        });
        let mut surfaces = Vec::new();
        let mut seed = 0x1234_5678_9abc_def0_u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / u32::MAX as f64
        };
        for _ in 0..96 {
            let mut point = || Point3D {
                x: (next() - 0.5) * 3.0,
                y: (next() - 0.5) * 3.0,
                z: (next() - 0.5) * 3.0,
            };
            surfaces.push(Surface::new(point(), point(), point(), material));
        }
        let scene = TraceScene::new(surfaces, Lighting::default());
        let direction = normalize(Vector3 {
            x: 0.37,
            y: -0.81,
            z: 0.45,
        })
        .expect("测试方向应非零");
        let grid = DirectionalShadowGrid::build(scene.surfaces(), direction)
            .expect("非空场景应能建立光空间网格");

        for ray_index in 0..2_000_u32 {
            let origin = Point3D {
                x: (next() - 0.5) * 4.0,
                y: (next() - 0.5) * 4.0,
                z: (next() - 0.5) * 4.0,
            };
            let expected = scene.occluded(
                &Ray3D {
                    origin,
                    direction,
                },
                1.0e-4,
            );
            let actual = grid
                .occluded_fast(origin, 1.0e-4, f64::INFINITY)
                .expect("合法定向光区间应走 f32 快速路径");
            assert_eq!(
                expected, actual,
                "第 {ray_index} 条阴影射线结果不一致：origin={origin:?}, dir={direction:?}"
            );
        }
    }

    #[test]
    fn near_clip_keeps_inside_triangle_and_clips_crossing_triangle() {
        let inside = [
            ClipVertex {
                view: [0.0, 0.0, 1.0],
                point: Point3D::default(),
                normal: Vector3 { x: 0.0, y: 0.0, z: 1.0 },
                uv: None,
                tangent: None,
                color: None,
            },
            ClipVertex {
                view: [1.0, 0.0, 1.0],
                point: Point3D::default(),
                normal: Vector3 { x: 0.0, y: 0.0, z: 1.0 },
                uv: None,
                tangent: None,
                color: None,
            },
            ClipVertex {
                view: [0.0, 1.0, 1.0],
                point: Point3D::default(),
                normal: Vector3 { x: 0.0, y: 0.0, z: 1.0 },
                uv: None,
                tangent: None,
                color: None,
            },
        ];
        assert_eq!(clip_near(&inside, 0.5).len(), 3);
        let crossing = [
            ClipVertex { view: [0.0, 0.0, -1.0], ..inside[0] },
            ClipVertex { view: [1.0, 0.0, 1.0], ..inside[0] },
            ClipVertex { view: [0.0, 1.0, 1.0], ..inside[0] },
        ];
        let clipped = clip_near(&crossing, 0.5);
        assert_eq!(clipped.len(), 4, "一顶点出界 → 四边形（两个交点 + 两个内点）");
        assert!(clipped.iter().all(|v| v.view[2] >= 0.5 - 1.0e-12));
    }

    #[test]
    fn emissive_mask_records_seed_and_cover_only_for_emissive_fragments() {
        let (mut scene, camera, extent) = triangle_scene();
        let (mut color, mut depth) = crate::shaded::vertex_shaded::clear(&scene, extent).unwrap();
        let mut mask = EmissiveMask::new(extent);
        // 非自发光灰三角形：有片元写入，但掩码必须为空（不再靠亮度阈值猜种子）。
        draw_with_mask(
            &scene,
            &camera,
            extent,
            &mut color,
            &mut depth,
            None,
            ShadedOptions::default(),
            &mut mask,
        )
        .unwrap();
        assert!(
            mask.cover().iter().all(|flag| *flag == 0),
            "非自发光片元不应进光晕掩码"
        );

        // 自发光三角：写入种子（逐通道最大）并标覆盖。
        let a = Point3D { x: -0.5, y: -0.5, z: 0.0 };
        let b = Point3D { x: 0.5, y: -0.5, z: 0.0 };
        let c = Point3D { x: -0.5, y: 0.5, z: 0.0 };
        let mut emissive = SurfaceMaterial::diffuse(Color4 { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
        emissive.emissive = Color4 { r: 0.2, g: 0.8, b: 1.0, a: 1.0 };
        scene = TraceScene::new(vec![Surface::new(a, b, c, emissive)], Lighting::default());
        let (mut color, mut depth) = crate::shaded::vertex_shaded::clear(&scene, extent).unwrap();
        draw_with_mask(
            &scene,
            &camera,
            extent,
            &mut color,
            &mut depth,
            None,
            ShadedOptions::default(),
            &mut mask,
        )
        .unwrap();
        let covered = mask.cover().iter().filter(|flag| **flag == 1).count();
        assert!(covered > 0, "自发光三角应写入覆盖标记");
        let mut peak = [0.0_f32; 3];
        for (pixel, flags) in mask.cover().iter().enumerate() {
            if *flags == 0 {
                continue;
            }
            for (channel, slot) in peak.iter_mut().enumerate() {
                *slot = slot.max(mask.seed()[pixel * 3 + channel]);
            }
        }
        assert!(
            (peak[0] - 0.2).abs() < 1.0e-4
                && (peak[1] - 0.8).abs() < 1.0e-4
                && (peak[2] - 1.0).abs() < 1.0e-4,
            "自发光种子取材质 emissive：{peak:?}"
        );
    }

    #[test]
    fn emissive_mask_downsample_averages_seed_and_ors_cover() {
        let mut mask = EmissiveMask::new(Extent2D { width: 4, height: 4 });
        mask.record(1, 1, [0.4, 0.8, 0.2]);
        let half = mask.downsampled(2);
        assert_eq!(half.extent(), Extent2D { width: 2, height: 2 });
        assert_eq!(half.cover()[0], 1, "块内任一子样本自发光即覆盖");
        assert_eq!(half.cover()[1], 0);
        for (got, want) in half.seed()[0..3].iter().zip([0.1_f32, 0.2, 0.05]) {
            assert!((got - want).abs() < 1.0e-6, "块均值：{got} vs {want}");
        }
    }

    #[test]
    fn near_clipped_large_floor_is_not_dropped_after_clipping() {
        // 回归：相机站在 16 m 大平面之上俯视时，平面三角形跨近平面被裁剪——
        // 交点必须精确落在近平面上（z == near），否则 `project_clipped` 会把整块扇形丢成背景色。
        let material = SurfaceMaterial::diffuse(Color4 { r: 0.72, g: 0.71, b: 0.68, a: 1.0 });
        let y = -0.705_f64;
        let (s, e) = (-8.0_f64, 8.0_f64);
        let a = Point3D { x: s, y, z: s };
        let b = Point3D { x: e, y, z: s };
        let c = Point3D { x: e, y, z: e };
        let d = Point3D { x: s, y, z: e };
        let surfaces = vec![Surface::new(a, d, c, material), Surface::new(a, c, b, material)];
        let lighting = Lighting {
            direction: normalize(Vector3 { x: 4.5, y: 7.0, z: 5.5 }).unwrap(),
            color: Color4 { r: 0.3, g: 0.288, b: 0.27, a: 1.0 },
            extra_lights: Vec::new(),
            ambient: 0.03,
            background: Color4 { r: 0.02, g: 0.02, b: 0.024, a: 1.0 },
        };
        let scene = TraceScene::new(surfaces, lighting);
        let eye = Point3D { x: 2.92, y: 1.24, z: 2.44 };
        let forward = normalize(Vector3 { x: -eye.x, y: -eye.y, z: -eye.z }).unwrap();
        let camera = PinholeCamera::new(eye, forward, Vector3 { x: 0.0, y: 1.0, z: 0.0 }, 41.0);
        let extent = Extent2D { width: 320, height: 180 };
        let (mut color, mut depth) = crate::shaded::vertex_shaded::clear(&scene, extent).unwrap();
        draw(&scene, &camera, extent, &mut color, &mut depth, None, ShadedOptions::default())
            .unwrap();
        let texels = color.texels();
        let lit = texels
            .chunks_exact(4)
            .filter(|texel| texel[1] > 0.1)
            .count();
        let lower_half = 320 * 90;
        assert!(
            lit > lower_half,
            "下半屏应被照亮的地面覆盖（实际 {lit} / {lower_half} 像素）"
        );
    }
}
