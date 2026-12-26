// 代码风格鸿蒙化
// USD 未涉及：软光栅场景通道只消费场景包并写颜色 / 深度目标。
//! 逐顶点着色软光栅（`shaded::vertex_shaded`，Gouraud 口径）：
//! 清屏 → 场景表面投影 + 逐顶点直接光着色 → 三角形光栅化（不透明先画、半透明远→近）。
//! 与逐像素着色链 [`crate::shaded::pixel_shaded`] 并列，入口为 [`draw`] / [`draw_supersampled`]。
//!
//! 口径：
//!
//! 1. **清屏**：颜色铺场景天空色，深度清 `1.0`；
//! 2. **投影**：按 [`PinholeCamera`] 针孔映射投到像素坐标（原点左上、Y 向下），视空间深度 `z`
//!    写进 `w` 做透视校正，`z_ndc = 1 − near / z` 写进深度（越小越近，与 [`DepthTest::Less`] 同向）；
//! 3. **近平面跳过**：任一顶点 `z <= NEAR_Z` 的三角形整块跳过（不做近平面裁剪）；
//! 4. **背面剔除**：`CullMode::BackFace`（屏幕系 Y 向下 → 正面有向面积为负）；
//! 5. **分层**：`opacity >= 1` 的不透明件先画；`opacity < 1` 的半透明件按到相机平均距离远→近后画。

use geom23_contracts::base::{Color4, Extent2D, Point3D, Vector3};
use geom23_math::mat::{dot, normalize};

use crate::color::ColorTarget;
use crate::depth::{DepthTarget, DepthTest};
use crate::error::SoftResult;
use crate::path::{PinholeCamera, Surface, TraceScene};
use crate::shade::{blend_over, interpolate, shade_vertex, VertexInput};
use crate::shaded::common::{edge2, screen_from_view, view_space};
use crate::triangle::{rasterize_with, CullMode, RasterOptions, ScreenVertex, Triangle};

/// 近平面距离（米）：任一顶点视空间深度不大于它的三角形整块跳过。
pub const NEAR_Z: f64 = 1.0e-3;

/// 一次场景光栅化的统计。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RasterOutcome {
    /// 场景三角形总数。
    pub triangles: u64,
    /// 真正提交给光栅化的三角形数（过了近平面跳过与背面剔除）。
    pub drawn: u64,
    /// 过了深度测试写进颜色目标的片元数。
    pub fragments: u64,
    /// 被至少一个不透明片元覆盖的像素数。
    pub covered: u64,
    /// 被遮挡剔除（包围盒深度预测试）跳过的三角形数。
    pub occluded: u64,
}

/// 投影后的一个三角形（已过背面剔除，颜色已逐顶点算好）。
#[derive(Clone, Copy)]
struct Projected {
    vertices: [ScreenVertex; 3],
    /// 到相机的平均距离（半透明件排序用）。
    distance: f64,
}

/// 按指定背景色清屏：返回 `(颜色目标, 深度目标)`（颜色铺 `background`，深度清 `1.0`）。
pub fn clear_with(
    background: Color4,
    extent: Extent2D,
) -> SoftResult<(ColorTarget, DepthTarget)> {
    let mut color = ColorTarget::from_extent(extent)?;
    color.clear(background);
    let mut depth = DepthTarget::new(extent.width, extent.height)?;
    depth.clear(1.0);
    Ok((color, depth))
}

/// 清屏：返回 `(颜色目标, 深度目标)`，颜色取场景天空色。
pub fn clear(scene: &TraceScene, extent: Extent2D) -> SoftResult<(ColorTarget, DepthTarget)> {
    clear_with(scene.lighting().background, extent)
}

/// 并行清屏已有目标：颜色铺 `background`、深度清 `1.0`（与 [`clear_with`] 逐像素一致）。
///
/// 按行带切分颜色 / 深度切片，每带独占写区、多线程动态抢带；宽高不一致返回
/// [`crate::error::SoftError::TargetMismatch`]。
///
/// # Errors
///
/// 颜色与深度目标画幅不一致，或分配行带切片失败。
pub fn clear_targets(
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    background: Color4,
) -> SoftResult<()> {
    if color.width() != depth.width() || color.height() != depth.height() {
        return Err(crate::error::SoftError::TargetMismatch);
    }
    let width = color.width() as usize;
    let height = color.height() as usize;
    if width == 0 || height == 0 {
        return Ok(());
    }
    let row_floats = width * 4;
    let mut pattern = Vec::with_capacity(row_floats);
    for _ in 0..width {
        pattern.extend_from_slice(&[background.r, background.g, background.b, background.a]);
    }
    let threads = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1)
        .clamp(1, 16);
    let band_rows = if threads <= 1 || height < 16 {
        height
    } else {
        height.div_ceil(threads).max(1)
    };
    let color_band = band_rows * row_floats;
    let depth_band = band_rows * width;
    let color_bands: Vec<&mut [f32]> = color.texels_mut().chunks_mut(color_band).collect();
    let depth_bands: Vec<&mut [f32]> = depth.values_mut().chunks_mut(depth_band).collect();
    let jobs: Vec<(&mut [f32], &mut [f32])> =
        color_bands.into_iter().zip(depth_bands).collect();
    if threads <= 1 || jobs.len() <= 1 {
        for (color_band, depth_band) in jobs {
            for row in color_band.chunks_mut(row_floats) {
                row.copy_from_slice(&pattern);
            }
            depth_band.fill(1.0);
        }
        return Ok(());
    }
    let queue = std::sync::Mutex::new(jobs);
    let workers = threads.min(queue.lock().map(|q| q.len()).unwrap_or(1)).max(1);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let queue_ref = &queue;
            let pattern_ref = &pattern;
            scope.spawn(move || loop {
                let next = queue_ref.lock().ok().and_then(|mut queue| queue.pop());
                let Some((color_band, depth_band)) = next else {
                    break;
                };
                for row in color_band.chunks_mut(row_floats) {
                    row.copy_from_slice(pattern_ref);
                }
                depth_band.fill(1.0);
            });
        }
    });
    Ok(())
}

/// 把场景全部表面投影 + 着色 + 光栅化进 `color` / `depth`（1× 采样，不做抗锯齿）。
pub fn draw(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
) -> SoftResult<RasterOutcome> {
    draw_supersampled(scene, camera, extent, color, depth, 1)
}

/// 把场景全部表面按自适应边缘超采样写回 `color` / `depth`。
///
/// 口径：
/// - `aa_scale <= 1` 与 [`draw`] 逐像素等价；
/// - `aa_scale > 1` 时先按 1× 画完整场景得到底图，再从相邻像素颜色 / 深度差识别轮廓与面色边界像素，
///   只对这些边缘像素用 `aa_scale × aa_scale` 子样本重新解析着色（不透明取最近深度，半透明按远→近
///   叠加并做深度测试），把子样本覆盖颜色按 alpha 加权求平均得到覆盖率与前景色，再用与单分辨率
///   相同的 [`crate::shade::blend_over`] 叠回备份背景；内部平滑像素保持 1× 结果，避免全画幅超采样
///   按 `aa_scale²` 放大填充量；
/// - 返回的 `covered` 是输出目标里被覆盖的像素数，`fragments` 是 1× 底图片元数。
pub fn draw_supersampled(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    aa_scale: u32,
) -> SoftResult<RasterOutcome> {
    if color.width() != depth.width() || color.height() != depth.height() {
        return Err(crate::error::SoftError::TargetMismatch);
    }
    if color.width() != extent.width || color.height() != extent.height {
        return Err(crate::error::SoftError::TargetMismatch);
    }
    let scale = aa_scale.max(1);
    if scale == 1 {
        return draw_direct(scene, camera, extent, color, depth);
    }
    let batch = collect_projected(scene, camera, extent)?;
    if batch.opaque.is_empty() && batch.transparent.is_empty() {
        return draw_direct(scene, camera, extent, color, depth);
    }
    // 不透明 + 半透明统一走「1× 底图 + 只对边缘像素重采样」：边缘像素按 `scale × scale`
    // 子样本做解析重心覆盖、最近不透明深度与远→近半透明混合，再汇总 alpha 覆盖率叠回背景。
    draw_adaptive(
        &batch.opaque,
        &batch.transparent,
        batch.triangles,
        batch.drawn,
        extent,
        color,
        depth,
        scale,
    )
}

/// 1× 底图 + 边缘像素 `scale × scale` 子样本重采样（不透明与半透明都在此路径统一处理）。
///
/// 做法：
/// 1. 先备份调用方背景颜色 / 深度，再按 1× 画完整场景；
/// 2. 比较相邻像素（右、下、右下、左下）颜色 / 深度差，凡跨过轮廓或面色边界的像素记入边缘掩码；
/// 3. 边缘像素把 `scale × scale` 个子样本各自对候选三角形做解析重心覆盖 + 最近不透明深度着色，
///    半透明按远→近叠加并做当前深度测试；再汇总 alpha 覆盖率叠回备份背景；内部像素保持 1× 结果。
fn draw_adaptive(
    opaque: &[Projected],
    transparent: &[Projected],
    triangles: u64,
    drawn: u64,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    scale: u32,
) -> SoftResult<RasterOutcome> {
    let width = extent.width as usize;
    let height = extent.height as usize;
    let background_color = color.texels().to_vec();
    let background_depth = depth.values().to_vec();
    let fragments = draw_projected(opaque, transparent, color, depth)?;
    let mut outcome = RasterOutcome {
        triangles,
        drawn,
        fragments,
        covered: 0,
        occluded: 0,
    };
    // 边缘检测：高对比颜色差或深度跳变都算边界（背景远平面 1.0 与几何深度必有跳变）。
    const COLOR_EDGE: f32 = 0.012;
    const DEPTH_EDGE: f32 = 1.0e-4;
    let texels = color.texels();
    let depths = depth.values();
    let mut edge = vec![false; width * height];
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            let a = &texels[index * 4..index * 4 + 4];
            let da = depths[index];
            let neighbors: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (-1, 1)];
            for (dx, dy) in neighbors {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= width as isize || ny >= height as isize {
                    continue;
                }
                let nindex = ny as usize * width + nx as usize;
                let b = &texels[nindex * 4..nindex * 4 + 4];
                let differs = (da - depths[nindex]).abs() > DEPTH_EDGE
                    || (0..4).any(|channel| (a[channel] - b[channel]).abs() > COLOR_EDGE);
                if differs {
                    edge[index] = true;
                    edge[nindex] = true;
                }
            }
        }
    }
    // 4×4 像素瓦片 → 候选三角形索引：瓦片越小边缘像素的候选列表越短，重采样近似只碰本像素附近三角形。
    const TILE: usize = 4;
    let tiles_x = width.div_ceil(TILE);
    let tiles_y = height.div_ceil(TILE);
    let opaque_tiles = build_tiles(opaque, width, height, tiles_x, tiles_y, TILE);
    let transparent_tiles = build_tiles(transparent, width, height, tiles_x, tiles_y, TILE);
    let sample_axis = scale.max(1) as usize;
    let total_samples = (sample_axis * sample_axis) as f32;
    let step = 1.0 / sample_axis as f64;
    for y in 0..height {
        for x in 0..width {
            let index = y * width + x;
            if !edge[index] {
                continue;
            }
            let tile_index = (y / TILE) * tiles_x + x / TILE;
            let opaque_candidates = &opaque_tiles[tile_index];
            let transparent_candidates = &transparent_tiles[tile_index];
            if opaque_candidates.is_empty() && transparent_candidates.is_empty() {
                continue;
            }
            let mut sum_a = 0.0_f32;
            let mut sum_r = 0.0_f32;
            let mut sum_g = 0.0_f32;
            let mut sum_b = 0.0_f32;
            let mut min_depth = f32::INFINITY;
            for sy in 0..sample_axis {
                let py = y as f64 + (sy as f64 + 0.5) * step;
                for sx in 0..sample_axis {
                    let px = x as f64 + (sx as f64 + 0.5) * step;
                    let mut nearest_depth = f32::INFINITY;
                    let mut nearest = Color4::default();
                    for &candidate in opaque_candidates {
                        if let Some((sample_depth, sample_color)) =
                            sample_triangle(&opaque[candidate], px, py)
                        {
                            if sample_depth < nearest_depth {
                                nearest_depth = sample_depth;
                                nearest = sample_color;
                            }
                        }
                    }
                    let mut hit = nearest_depth.is_finite();
                    let mut sample_color = if hit { nearest } else { Color4::default() };
                    let mut sample_depth = nearest_depth;
                    // 半透明已按平均距离远→近排好；只接受比当前最近深度更近的片元，
                    // 被不透明挡在后面的半透明会被 `sample_depth` 淘汰。
                    for &candidate in transparent_candidates {
                        if let Some((depth, color)) = sample_triangle(&transparent[candidate], px, py)
                        {
                            if depth < sample_depth {
                                sample_color = blend_over(sample_color, color);
                                sample_depth = depth;
                                hit = true;
                            }
                        }
                    }
                    if hit {
                        let alpha = sample_color.a.clamp(0.0, 1.0);
                        sum_a += alpha;
                        sum_r += sample_color.r * alpha;
                        sum_g += sample_color.g * alpha;
                        sum_b += sample_color.b * alpha;
                        min_depth = min_depth.min(sample_depth);
                    }
                }
            }
            if sum_a <= 0.0 {
                // 1× 命中的细碎像素但所有子样本都没覆盖到：保留 1× 结果，避免把物体擦掉。
                continue;
            }
            let source = Color4 {
                r: sum_r / sum_a,
                g: sum_g / sum_a,
                b: sum_b / sum_a,
                a: (sum_a / total_samples).clamp(0.0, 1.0),
            };
            let bg = index * 4;
            let destination = Color4 {
                r: background_color[bg],
                g: background_color[bg + 1],
                b: background_color[bg + 2],
                a: background_color[bg + 3],
            };
            color.set_pixel(
                x as u32,
                y as u32,
                blend_over(destination, source),
            )?;
            if min_depth < background_depth[index] {
                depth.values_mut()[index] = min_depth;
            } else {
                depth.values_mut()[index] = background_depth[index];
            }
        }
    }
    outcome.covered = count_covered_pixels(depth);
    Ok(outcome)
}

/// 对单个不透明投影三角形在屏幕点 `(px, py)` 做重心覆盖 + 透视校正插值。
///
/// 点不在三角形内（含边界容差）返回 `None`；返回 `(深度, 插值颜色)`。
fn sample_triangle(triangle: &Projected, px: f64, py: f64) -> Option<(f32, Color4)> {
    let [v0, v1, v2] = triangle.vertices;
    let edge = |a: [f32; 4], b: [f32; 4], cx: f64, cy: f64| -> f64 {
        let ax = f64::from(a[0]);
        let ay = f64::from(a[1]);
        let bx = f64::from(b[0]);
        let by = f64::from(b[1]);
        (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
    };
    let area = edge(v0.position, v1.position, f64::from(v2.position[0]), f64::from(v2.position[1]));
    if area.abs() <= 1.0e-12 {
        return None;
    }
    let w0 = edge(v1.position, v2.position, px, py) / area;
    let w1 = edge(v2.position, v0.position, px, py) / area;
    let w2 = 1.0 - w0 - w1;
    if w0 < -1.0e-7 || w1 < -1.0e-7 || w2 < -1.0e-7 {
        return None;
    }
    let inv0 = 1.0 / f64::from(v0.position[3].max(1.0e-12));
    let inv1 = 1.0 / f64::from(v1.position[3].max(1.0e-12));
    let inv2 = 1.0 / f64::from(v2.position[3].max(1.0e-12));
    let denom = w0 * inv0 + w1 * inv1 + w2 * inv2;
    if denom.abs() <= 1.0e-12 {
        return None;
    }
    let b0 = w0 * inv0 / denom;
    let b1 = w1 * inv1 / denom;
    let b2 = (w2 * inv2 / denom).max(0.0);
    let sum = (b0 + b1 + b2).max(1.0e-12);
    let weights = [(b0 / sum) as f32, (b1 / sum) as f32, (b2 / sum) as f32];
    let depth = (b0 * f64::from(v0.position[2])
        + b1 * f64::from(v1.position[2])
        + b2 * f64::from(v2.position[2])) as f32;
    let color = interpolate(v0.color, v1.color, v2.color, weights);
    Some((depth, color))
}

/// 把一组投影三角形按屏幕包围盒登记到 `tile × tile` 像素瓦片网格（只登记与画幅相交的）。
fn build_tiles(
    triangles: &[Projected],
    width: usize,
    height: usize,
    tiles_x: usize,
    tiles_y: usize,
    tile: usize,
) -> Vec<Vec<usize>> {
    let mut tiles: Vec<Vec<usize>> = vec![Vec::new(); tiles_x * tiles_y];
    if tiles_x == 0 || tiles_y == 0 {
        return tiles;
    }
    for (triangle_index, triangle) in triangles.iter().enumerate() {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for vertex in &triangle.vertices {
            min_x = min_x.min(vertex.position[0]);
            min_y = min_y.min(vertex.position[1]);
            max_x = max_x.max(vertex.position[0]);
            max_y = max_y.max(vertex.position[1]);
        }
        if !(min_x.is_finite() && min_y.is_finite() && max_x.is_finite() && max_y.is_finite()) {
            continue;
        }
        if min_x > width as f32 || min_y > height as f32 || max_x < 0.0 || max_y < 0.0 {
            continue;
        }
        let tx0 = (min_x.floor().max(0.0) as usize / tile).min(tiles_x - 1);
        let ty0 = (min_y.floor().max(0.0) as usize / tile).min(tiles_y - 1);
        let tx1 = (max_x.ceil().max(0.0) as usize / tile).min(tiles_x - 1);
        let ty1 = (max_y.ceil().max(0.0) as usize / tile).min(tiles_y - 1);
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                tiles[ty * tiles_x + tx].push(triangle_index);
            }
        }
    }
    tiles
}

/// 一次投影后的批次：不透明在前、半透明按距离远→近排好。
struct ProjectionBatch {
    triangles: u64,
    drawn: u64,
    opaque: Vec<Projected>,
    transparent: Vec<Projected>,
}

/// 单分辨率直接光栅化（不做超采样）：[`draw_supersampled`] 的内部实现。
fn draw_direct(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
) -> SoftResult<RasterOutcome> {
    let batch = collect_projected(scene, camera, extent)?;
    let fragments = draw_projected(&batch.opaque, &batch.transparent, color, depth)?;
    let mut outcome = RasterOutcome {
        triangles: batch.triangles,
        drawn: batch.drawn,
        fragments,
        covered: 0,
        occluded: 0,
    };
    outcome.covered = count_covered_pixels(depth);
    Ok(outcome)
}

/// 按画幅投影场景全部表面并着色分层：不透明进 `opaque`、半透明按平均距离远→近进 `transparent`。
fn collect_projected(
    scene: &TraceScene,
    camera: &PinholeCamera,
    extent: Extent2D,
) -> SoftResult<ProjectionBatch> {
    let width = f64::from(extent.width.max(1));
    let height = f64::from(extent.height.max(1));
    let tan_half = (camera.horizontal_fov_deg.to_radians() * 0.5).tan();
    let aspect = width / height;
    let mut drawn = 0_u64;
    let mut opaque: Vec<Projected> = Vec::with_capacity(scene.surfaces().len());
    let mut transparent: Vec<Projected> = Vec::new();
    for surface in scene.surfaces() {
        let Some(projected) =
            project_surface(surface, scene, camera, width, height, tan_half, aspect)
        else {
            continue;
        };
        drawn += 1;
        if surface.material.opacity >= 1.0 {
            opaque.push(projected);
        } else {
            transparent.push(projected);
        }
    }
    transparent.sort_by(|a, b| {
        b.distance
            .partial_cmp(&a.distance)
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    Ok(ProjectionBatch {
        triangles: scene.surfaces().len() as u64,
        drawn,
        opaque,
        transparent,
    })
}

/// 把已投影批次逐三角形提交给软光栅，返回写入片元数（顺序：不透明先画、半透明远→近）。
fn draw_projected(
    opaque: &[Projected],
    transparent: &[Projected],
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
) -> SoftResult<u64> {
    let mut fragments = 0_u64;
    let options = RasterOptions::culling(CullMode::BackFace);
    for triangle in opaque.iter().chain(transparent.iter()) {
        let stats = rasterize_with(
            &Triangle {
                vertices: triangle.vertices,
            },
            color,
            depth,
            DepthTest::Less,
            options,
        )?;
        fragments += stats.shaded;
    }
    Ok(fragments)
}

/// 覆盖像素：深度目标里小于远平面 `1.0` 的像素数。
fn count_covered_pixels(depth: &DepthTarget) -> u64 {
    depth.values().iter().filter(|value| **value < 1.0).count() as u64
}

/// 单个表面 → 投影后的三角形：逐顶点着色 + 投影，过不了近平面或背面剔除返回 `None`。
fn project_surface(
    surface: &Surface,
    scene: &TraceScene,
    camera: &PinholeCamera,
    width: f64,
    height: f64,
    tan_half: f64,
    aspect: f64,
) -> Option<Projected> {
    let points = [surface.a, surface.b, surface.c];
    let geometric = surface.normal()?;
    let mut vertices: [ScreenVertex; 3] = [ScreenVertex {
        position: [0.0; 4],
        color: Color4::default(),
    }; 3];
    let mut distance = 0.0_f64;
    for (slot, &point) in points.iter().enumerate() {
        let view = view_space(point, camera);
        let z = view[2];
        if z <= NEAR_Z {
            return None;
        }
        let (sx, sy) = screen_from_view(view, width, height, tan_half, aspect);
        let depth_ndc = 1.0 - NEAR_Z / z;
        let mut normal = match &surface.normals {
            Some(normals) => Vector3 {
                x: f64::from(normals[slot][0]),
                y: f64::from(normals[slot][1]),
                z: f64::from(normals[slot][2]),
            },
            None => geometric,
        };
        normal = normalize(normal)?;
        let to_eye = Vector3 {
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
        let color = shade_vertex(
            &VertexInput {
                normal,
                material: surface.material,
            },
            scene.lighting(),
        );
        vertices[slot] = ScreenVertex {
            position: [sx as f32, sy as f32, depth_ndc as f32, z as f32],
            color,
        };
        distance += z;
    }
    if signed_area(&vertices) >= 0.0 {
        return None;
    }
    Some(Projected {
        vertices,
        distance: distance / 3.0,
    })
}

/// 屏幕有向面积的两倍；边函数共用 `shaded::common::edge2`，这里只做 `f32×4 → f64×3` 折返。
fn signed_area(vertices: &[ScreenVertex; 3]) -> f64 {
    let to_edge = |position: [f32; 4]| [f64::from(position[0]), f64::from(position[1]), 0.0];
    edge2(
        to_edge(vertices[0].position),
        to_edge(vertices[1].position),
        to_edge(vertices[2].position),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::{Lighting, SurfaceMaterial};
    use geom23_contracts::base::Color4;

    fn triangle_facing_camera(material: SurfaceMaterial) -> TraceScene {
        let a = Point3D {
            x: -0.5,
            y: -0.5,
            z: 0.0,
        };
        let b = Point3D {
            x: 0.5,
            y: -0.5,
            z: 0.0,
        };
        let c = Point3D {
            x: -0.5,
            y: 0.5,
            z: 0.0,
        };
        TraceScene::new(vec![Surface::new(a, b, c, material)], Lighting::default())
    }

    #[test]
    fn clear_fills_sky_color_and_far_depth() {
        let scene = triangle_facing_camera(SurfaceMaterial::diffuse(Color4::default()));
        let extent = Extent2D {
            width: 8,
            height: 6,
        };
        let (color, depth) = clear(&scene, extent).expect("清屏可建目标");
        assert_eq!(color.extent(), extent);
        assert!(depth.values().iter().all(|value| *value == 1.0));
    }

    #[test]
    fn front_facing_triangle_covers_pixels() {
        let scene = triangle_facing_camera(SurfaceMaterial::diffuse(Color4 {
            r: 0.8,
            g: 0.8,
            b: 0.8,
            a: 1.0,
        }));
        let extent = Extent2D {
            width: 32,
            height: 32,
        };
        let (mut color, mut depth) = clear(&scene, extent).expect("清屏");
        let camera = PinholeCamera::new(
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 2.0,
            },
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            60.0,
        );
        let outcome = draw(&scene, &camera, extent, &mut color, &mut depth).expect("光栅化");
        assert_eq!(outcome.triangles, 1);
        assert_eq!(outcome.drawn, 1, "正面三角形应通过背面剔除");
        assert!(outcome.covered > 0, "应有覆盖像素");
        assert!(outcome.fragments > 0, "应有片元写入");
    }

    #[test]
    fn supersampling_produces_intermediate_edge_coverage() {
        let scene = TraceScene::new(
            vec![Surface::new(
                Point3D { x: -0.5, y: -0.5, z: 0.0 },
                Point3D { x: 0.5, y: -0.5, z: 0.0 },
                Point3D { x: -0.5, y: 0.5, z: 0.0 },
                SurfaceMaterial::emissive(Color4 {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                }),
            )],
            Lighting {
                background: Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                ..Lighting::default()
            },
        );
        let extent = Extent2D {
            width: 32,
            height: 32,
        };
        let camera = PinholeCamera::new(
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 2.0,
            },
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: -1.0,
            },
            Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            60.0,
        );
        let (mut plain_color, mut plain_depth) = clear(&scene, extent).expect("清屏");
        draw(&scene, &camera, extent, &mut plain_color, &mut plain_depth).expect("1× 光栅化");
        let max_r = plain_color
            .texels()
            .chunks_exact(4)
            .map(|texel| texel[0])
            .fold(0.0_f32, f32::max);
        assert!(max_r > 0.1, "前景色应明显亮于背景");
        let plain_has_partial = plain_color
            .texels()
            .chunks_exact(4)
            .any(|texel| texel[0] > 1.0e-4 && texel[0] < max_r - 1.0e-4);
        assert!(!plain_has_partial, "1× 采样只有硬边二值覆盖");

        let (mut aa_color, mut aa_depth) = clear(&scene, extent).expect("清屏");
        let outcome =
            draw_supersampled(&scene, &camera, extent, &mut aa_color, &mut aa_depth, 2)
                .expect("2× 超采样光栅化");
        assert!(outcome.covered > 0);
        let aa_partial = aa_color
            .texels()
            .chunks_exact(4)
            .filter(|texel| texel[0] > 1.0e-4 && texel[0] < max_r - 1.0e-4)
            .count();
        assert!(aa_partial >= 8, "2× 超采样应在斜边上产生连续覆盖率，实际 {aa_partial}");
        assert!(aa_depth.values().iter().any(|depth| *depth < 1.0));
    }

    #[test]
    fn clear_targets_matches_sequential_color_and_depth_clear() {
        let extent = Extent2D {
            width: 37,
            height: 41,
        };
        let background = Color4 {
            r: 0.125,
            g: 0.25,
            b: 0.5,
            a: 1.0,
        };
        let (mut parallel_color, mut parallel_depth) = clear_with(background, extent).unwrap();
        // 先弄脏再清，确保确实覆盖而不是依赖初始值。
        parallel_color.clear(Color4::default());
        parallel_depth.clear(0.25);
        clear_targets(&mut parallel_color, &mut parallel_depth, background).unwrap();
        let (mut sequential_color, mut sequential_depth) = clear_with(background, extent).unwrap();
        sequential_color.clear(background);
        sequential_depth.clear(1.0);
        assert_eq!(parallel_color.texels(), sequential_color.texels());
        assert_eq!(parallel_depth.values(), sequential_depth.values());

        let mut wrong_shape = DepthTarget::new(37, 40).unwrap();
        assert_eq!(
            clear_targets(&mut parallel_color, &mut wrong_shape, background).unwrap_err(),
            crate::error::SoftError::TargetMismatch
        );
    }
}
