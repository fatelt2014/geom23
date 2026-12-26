//! 三角形光栅化：重心坐标 + 透视校正 + 深度测试 + 顶点色插值（`软光栅.md` §4「tile 光栅」）。
//!
//! 输入是**已做完透视除法的屏幕空间顶点**（x/y 像素、z 深度、w 原样保留给透视校正），
//! 投影矩阵不在这里（归 `geom23_math`），近平面裁剪也不在这里：跨近平面的三角形必须由上游
//! 裁好再交进来，本模块见到 `w <= 0` 直接报 [`SoftError::BehindCamera`]，不做静默降级。
//!
//! 四条保守口径，都是为了让 CPU 基线可被逐像素比对：
//!
//! 1. 采样点取像素中心 `(x + 0.5, y + 0.5)`；
//! 2. **零面积边上的像素整块跳过**（`edge <= 0` 全跳），宁可少一像素也不重复着色，
//!    避免相邻三角形在共享边上算两次；
//! 3. 属性（深度、颜色）用**透视校正权重**插值：`λᵢ/wᵢ` 归一化，`w` 全为 1 时退化成普通重心插值；
//! 4. 深度 `z` 由校正权重插值得到，测试方式由调用方给（默认 [`DepthTest::LessEqual`]）。

use geom23_contracts::base::{Color4, Rect2D};

use crate::color::ColorTarget;
use crate::depth::{DepthTarget, DepthTest};
use crate::error::SoftError;
use crate::shade;
use crate::Result;

/// 屏幕空间顶点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenVertex {
    /// 齐次坐标 `[x, y, z, w]`；`x/y` 单位像素、原点左上、Y 向下（§2.6），
    /// `z` 是已除过 `w` 的深度，`w` 本身留着做透视校正。
    pub position: [f32; 4],
    /// 顶点颜色（线性、非预乘）。
    pub color: Color4,
}

impl ScreenVertex {
    /// 屏幕坐标（像素）。
    #[must_use]
    pub const fn screen(&self) -> [f32; 2] {
        [self.position[0], self.position[1]]
    }

    /// 深度。
    #[must_use]
    pub const fn depth(&self) -> f32 {
        self.position[2]
    }

    /// 透视校正用的 `w`（视空间深度，投影后恒正）。
    #[must_use]
    pub const fn w(&self) -> f32 {
        self.position[3]
    }
}

/// 一个待光栅化的三角形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    /// 三个顶点，顺序即绕序。
    pub vertices: [ScreenVertex; 3],
}

impl Triangle {
    /// 由三点构造（颜色相同）。
    #[must_use]
    pub fn with_color(points: [[f32; 2]; 3], depth: f32, color: Color4) -> Self {
        let vertex = |point: [f32; 2]| ScreenVertex {
            position: [point[0], point[1], depth, 1.0],
            color,
        };
        Self {
            vertices: [vertex(points[0]), vertex(points[1]), vertex(points[2])],
        }
    }

    /// 屏幕包围盒（未裁剪）：`[min_x, min_y, max_x, max_y]`。
    #[must_use]
    pub fn screen_bounds(&self) -> [f32; 4] {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for vertex in &self.vertices {
            let [x, y] = vertex.screen();
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        [min_x, min_y, max_x, max_y]
    }

    /// 屏幕有向面积的两倍（`顶点 0 → 1 → 2` 的叉积）。
    ///
    /// 屏幕系 Y 向下，所以**契约的 CCW 正面在这里是负值**（见 [`CullMode`]）。
    #[must_use]
    pub fn signed_area(&self) -> f32 {
        let [a, b, c] = [
            self.vertices[0].screen(),
            self.vertices[1].screen(),
            self.vertices[2].screen(),
        ];
        edge(a, b, c)
    }
}

/// 背面剔除模式。
///
/// 契约的正面是**逆时针（CCW）**；屏幕系 Y 向下会把这个绕序翻成顺时针，所以本模块里
/// 「正面」等价于 [`Triangle::signed_area`] **为负**。这个符号不是笔误，改 Y 轴方向就得改它。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CullMode {
    /// 双面都画（2D、UI、调试用）。
    #[default]
    None,
    /// 剔掉背面，只画 CCW 正面。
    BackFace,
}

/// 光栅化选项。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RasterOptions {
    /// 背面剔除。
    pub cull: CullMode,
    /// 裁剪矩形（像素、半开区间）；`None` 表示只按目标尺寸裁。
    pub scissor: Option<Rect2D>,
}

impl RasterOptions {
    /// 只要裁剪，不剔除。
    #[must_use]
    pub const fn with_scissor(scissor: Rect2D) -> Self {
        Self {
            cull: CullMode::None,
            scissor: Some(scissor),
        }
    }

    /// 剔背面 + 裁剪。
    #[must_use]
    pub const fn culling(cull: CullMode) -> Self {
        Self {
            cull,
            scissor: None,
        }
    }
}

/// 一次光栅化的计数（验收与性能面板共用）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RasterStats {
    /// 被三角形覆盖的像素数（过了覆盖测试与裁剪）。
    pub covered: u64,
    /// 真正写进颜色目标的像素数（过了深度测试）。
    pub shaded: u64,
    /// 被背面剔除整块丢掉的三角形（0 或 1，按次计）。
    pub culled: u64,
}

/// 边函数：`a → b` 与点 `p` 的有向面积的两倍。
fn edge(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// 把裁剪矩形的像素范围并进包围盒。
fn clip_bounds(options: &RasterOptions, width: u32, height: u32) -> (i64, i64, i64, i64) {
    let (mut min_x, mut min_y) = (0i64, 0i64);
    let (mut max_x, mut max_y) = (i64::from(width) - 1, i64::from(height) - 1);
    if let Some(scissor) = options.scissor {
        let sx0 = scissor.x.floor() as i64;
        let sy0 = scissor.y.floor() as i64;
        let sx1 = (scissor.x + scissor.width).ceil() as i64 - 1;
        let sy1 = (scissor.y + scissor.height).ceil() as i64 - 1;
        min_x = min_x.max(sx0);
        min_y = min_y.max(sy0);
        max_x = max_x.min(sx1);
        max_y = max_y.min(sy1);
    }
    (min_x, min_y, max_x, max_y)
}

/// 光栅化一个三角形到颜色目标 + 深度目标（双面、不裁剪）。
///
/// 目标尺寸不一致返回 [`SoftError::TargetMismatch`]；退化三角形（面积为 0）不报错，
/// 返回全零计数（这一帧就是什么都没画）。
pub fn rasterize(
    triangle: &Triangle,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    test: DepthTest,
) -> Result<RasterStats> {
    rasterize_with(triangle, color, depth, test, RasterOptions::default())
}

/// 光栅化一个三角形，带剔除与裁剪。
pub fn rasterize_with(
    triangle: &Triangle,
    color: &mut ColorTarget,
    depth: &mut DepthTarget,
    test: DepthTest,
    options: RasterOptions,
) -> Result<RasterStats> {
    if color.width() != depth.width() || color.height() != depth.height() {
        return Err(SoftError::TargetMismatch);
    }
    if triangle.vertices.iter().any(|vertex| vertex.w() <= 0.0) {
        // 跨近平面的三角形必须由上游裁好；这里兜不住，也不假装能兜。
        return Err(SoftError::BehindCamera);
    }

    let mut vertices = triangle.vertices;
    let [p0, p1, p2] = [
        vertices[0].screen(),
        vertices[1].screen(),
        vertices[2].screen(),
    ];
    let signed = edge(p0, p1, p2);
    if options.cull == CullMode::BackFace && signed > 0.0 {
        // 屏幕系 Y 向下：正面（CCW）的有向面积为负，正号即背面。
        return Ok(RasterStats {
            covered: 0,
            shaded: 0,
            culled: 1,
        });
    }
    let mut area = signed;
    if area < 0.0 {
        // 统一成面积为正，后面「全 >= 0 即在内部」才成立。
        vertices.swap(1, 2);
        area = -area;
    }
    if area <= f32::EPSILON {
        return Ok(RasterStats::default());
    }

    let [v0, v1, v2] = vertices;
    let [q0, q1, q2] = [v0.screen(), v1.screen(), v2.screen()];
    let bounds = Triangle { vertices }.screen_bounds();
    let (clip_min_x, clip_min_y, clip_max_x, clip_max_y) =
        clip_bounds(&options, color.width(), color.height());

    // 包围盒裁剪到目标范围（像素中心制）。
    let min_x = (bounds[0].floor() as i64).max(clip_min_x);
    let min_y = (bounds[1].floor() as i64).max(clip_min_y);
    let max_x = (bounds[2].ceil() as i64).min(clip_max_x);
    let max_y = (bounds[3].ceil() as i64).min(clip_max_y);

    // 透视校正的预除常数：λᵢ/wᵢ 归一化。
    let inv_w0 = 1.0 / v0.w();
    let inv_w1 = 1.0 / v1.w();
    let inv_w2 = 1.0 / v2.w();
    let inv_area = 1.0 / area;

    let mut stats = RasterStats::default();
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let point = [x as f32 + 0.5, y as f32 + 0.5];
            let w0 = edge(q1, q2, point);
            let w1 = edge(q2, q0, point);
            let w2 = edge(q0, q1, point);
            if w0 <= 0.0 || w1 <= 0.0 || w2 <= 0.0 {
                continue;
            }
            stats.covered += 1;

            // 重心权重先按面积归一，再做透视校正：aᵢ = (λᵢ/wᵢ) / Σ(λⱼ/wⱼ)。
            // 第三个权重吃掉浮点残差，保证三者之和恒为 1；否则「三个顶点同色」的三角形
            // 也会算出 0.99999994 这种像素值，CPU 基线要能被逐像素快照比对。
            let b0 = w0 * inv_area * inv_w0;
            let b1 = w1 * inv_area * inv_w1;
            let b2 = w2 * inv_area * inv_w2;
            let inv_sum = 1.0 / (b0 + b1 + b2);
            let p0w = b0 * inv_sum;
            let p1w = b1 * inv_sum;
            let weights = [p0w, p1w, 1.0 - p0w - p1w];

            let z = v0.depth() * weights[0] + v1.depth() * weights[1] + v2.depth() * weights[2];
            let (x, y) = (x as u32, y as u32);
            if !depth.test_and_write(x, y, z, test) {
                continue;
            }
            let source = shade::interpolate(v0.color, v1.color, v2.color, weights);
            let destination = color.pixel(x, y).unwrap_or_default();
            color.set_pixel(x, y, shade::blend_over(destination, source))?;
            stats.shaded += 1;
        }
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(r: f32, g: f32, b: f32, a: f32) -> Color4 {
        Color4 { r, g, b, a }
    }

    /// 浮点像素值按 1e-6 比对（权重按面积归一后仍有 ULP 级残差）。
    fn assert_close(actual: f32, expected: f32, what: &str) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "{what}: {actual} != {expected}"
        );
    }

    /// 比对整个像素。
    fn assert_pixel(actual: Option<Color4>, expected: Color4, what: &str) {
        let actual = actual.expect("像素在目标内");
        assert_close(actual.r, expected.r, what);
        assert_close(actual.g, expected.g, what);
        assert_close(actual.b, expected.b, what);
        assert_close(actual.a, expected.a, what);
    }

    /// 盖满整个目标的三角形：目标 4×4，顶点拉到 [-1, 9]。
    fn covering(depth: f32, color: Color4) -> Triangle {
        Triangle::with_color([[-1.0, -1.0], [9.0, -1.0], [-1.0, 9.0]], depth, color)
    }

    #[test]
    fn a_covering_triangle_shades_every_pixel_once() {
        let mut target = ColorTarget::new(4, 4).unwrap();
        let mut depth = DepthTarget::new(4, 4).unwrap();
        let red = color(1.0, 0.0, 0.0, 1.0);
        let stats = rasterize(
            &covering(0.5, red),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
        )
        .unwrap();
        assert_eq!(
            stats,
            RasterStats {
                covered: 16,
                shaded: 16,
                culled: 0
            }
        );
        assert_pixel(target.pixel(0, 0), red, "左上像素");
        assert_pixel(target.pixel(3, 3), red, "右下像素");
        assert_close(depth.get(3, 3).unwrap(), 0.5, "深度被重心插值成同一值");
    }

    #[test]
    fn near_geometry_wins_over_far_geometry() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let far = color(0.0, 0.0, 1.0, 1.0);
        let near = color(0.0, 1.0, 0.0, 1.0);

        rasterize(
            &covering(0.9, far),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
        )
        .unwrap();
        let stats = rasterize(
            &covering(0.1, near),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
        )
        .unwrap();
        assert_eq!(stats.shaded, 4, "近的全写进去");
        assert_pixel(target.pixel(0, 0), near, "近平面胜出");

        let blocked = rasterize(
            &covering(0.5, color(1.0, 0.0, 0.0, 1.0)),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
        )
        .unwrap();
        assert_eq!(blocked.covered, 4);
        assert_eq!(blocked.shaded, 0, "被更近的深度挡下");
        assert_pixel(target.pixel(0, 0), near, "颜色没被覆盖");
    }

    #[test]
    fn degenerate_triangle_draws_nothing_and_does_not_error() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let flat = Triangle::with_color(
            [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]],
            0.5,
            color(1.0, 1.0, 1.0, 1.0),
        );
        let stats = rasterize(&flat, &mut target, &mut depth, DepthTest::LessEqual).unwrap();
        assert_eq!(stats, RasterStats::default());
    }

    #[test]
    fn vertices_outside_the_target_are_clipped_by_the_bounds() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let stats = rasterize(
            &covering(0.5, color(1.0, 1.0, 1.0, 1.0)),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
        )
        .unwrap();
        assert_eq!(stats.covered, 4, "只在目标内的 2×2 像素中心采样");
    }

    #[test]
    fn mismatched_targets_are_rejected() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(3, 2).unwrap();
        assert_eq!(
            rasterize(
                &covering(0.5, color(1.0, 1.0, 1.0, 1.0)),
                &mut target,
                &mut depth,
                DepthTest::LessEqual
            )
            .unwrap_err(),
            SoftError::TargetMismatch
        );
    }

    #[test]
    fn vertex_colors_are_interpolated_across_the_triangle() {
        let mut target = ColorTarget::new(2, 1).unwrap();
        let mut depth = DepthTarget::new(2, 1).unwrap();
        // 左红右蓝的斜边大三角：像素中心权重不同，颜色必须不同。
        let triangle = Triangle {
            vertices: [
                ScreenVertex {
                    position: [-1.0, -1.0, 0.5, 1.0],
                    color: color(1.0, 0.0, 0.0, 1.0),
                },
                ScreenVertex {
                    position: [9.0, -1.0, 0.5, 1.0],
                    color: color(0.0, 0.0, 1.0, 1.0),
                },
                ScreenVertex {
                    position: [-1.0, 9.0, 0.5, 1.0],
                    color: color(0.0, 0.0, 0.0, 1.0),
                },
            ],
        };
        rasterize(&triangle, &mut target, &mut depth, DepthTest::LessEqual).unwrap();
        let left = target.pixel(0, 0).unwrap();
        let right = target.pixel(1, 0).unwrap();
        assert!(right.b > left.b, "越往右越偏蓝");
        assert!(left.r > right.r, "越往左越偏红");
    }

    #[test]
    fn w_of_one_reproduces_plain_barycentric_interpolation() {
        // 同一三角形，w 全 1：像素颜色就是重心权重，和面积归一的结果逐位一致。
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let triangle = Triangle {
            vertices: [
                ScreenVertex {
                    position: [0.0, 0.0, 0.0, 1.0],
                    color: color(1.0, 0.0, 0.0, 1.0),
                },
                ScreenVertex {
                    position: [2.0, 0.0, 0.0, 1.0],
                    color: color(0.0, 1.0, 0.0, 1.0),
                },
                ScreenVertex {
                    position: [0.0, 2.0, 0.0, 1.0],
                    color: color(0.0, 0.0, 1.0, 1.0),
                },
            ],
        };
        rasterize(&triangle, &mut target, &mut depth, DepthTest::LessEqual).unwrap();
        // 像素 (0,0) 中心 (0.5,0.5)：λ = [0.5, 0.25, 0.25]。
        assert_pixel(
            target.pixel(0, 0),
            color(0.5, 0.25, 0.25, 1.0),
            "w=1 的仿射权重",
        );
        // 像素 (0,1) 中心 (0.5,1.5)：λ = [0, 0.25, 0.75] → 该像素被跳过（λ0=0 在边上）。
        assert_pixel(
            target.pixel(0, 1),
            color(0.0, 0.0, 0.0, 0.0),
            "边上像素按口径跳过（仍是目标初值）",
        );
    }

    #[test]
    fn perspective_weights_are_not_barycentric_when_w_differs() {
        // 同几何、不同 w：像素 (0,0) 期望 λ/w 归一 = [8/11, 2/11, 1/11]。
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let triangle = Triangle {
            vertices: [
                ScreenVertex {
                    position: [0.0, 0.0, 0.0, 1.0],
                    color: color(1.0, 0.0, 0.0, 1.0),
                },
                ScreenVertex {
                    position: [2.0, 0.0, 0.0, 2.0],
                    color: color(0.0, 1.0, 0.0, 1.0),
                },
                ScreenVertex {
                    position: [0.0, 2.0, 0.0, 4.0],
                    color: color(0.0, 0.0, 1.0, 1.0),
                },
            ],
        };
        rasterize(&triangle, &mut target, &mut depth, DepthTest::LessEqual).unwrap();
        let pixel = target.pixel(0, 0).expect("像素被覆盖");
        assert_close(pixel.r, 8.0 / 11.0, "近端顶点权重被放大");
        assert_close(pixel.g, 2.0 / 11.0, "中距顶点");
        assert_close(pixel.b, 1.0 / 11.0, "远端顶点");
        assert_close(pixel.a, 1.0, "alpha 也按同一组权重归一");
    }

    #[test]
    fn depth_follows_the_perspective_weights_too() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let triangle = Triangle {
            vertices: [
                ScreenVertex {
                    position: [0.0, 0.0, 0.0, 1.0],
                    color: color(1.0, 1.0, 1.0, 1.0),
                },
                ScreenVertex {
                    position: [2.0, 0.0, 0.2, 2.0],
                    color: color(1.0, 1.0, 1.0, 1.0),
                },
                ScreenVertex {
                    position: [0.0, 2.0, 0.4, 4.0],
                    color: color(1.0, 1.0, 1.0, 1.0),
                },
            ],
        };
        rasterize(&triangle, &mut target, &mut depth, DepthTest::LessEqual).unwrap();
        let expected = 0.0 * (8.0 / 11.0) + 0.2 * (2.0 / 11.0) + 0.4 * (1.0 / 11.0);
        assert_close(depth.get(0, 0).unwrap(), expected, "深度走校正权重");
    }

    #[test]
    fn back_face_culling_keeps_ccw_front_faces_only() {
        let mut target = ColorTarget::new(4, 4).unwrap();
        let mut depth = DepthTarget::new(4, 4).unwrap();
        let white = color(1.0, 1.0, 1.0, 1.0);

        // 屏幕系 Y 向下：[-1,-1],[9,-1],[-1,9] 有向面积为正 → 背面。
        let back = covering(0.5, white);
        assert!(back.signed_area() > 0.0, "这是背面");
        let stats = rasterize_with(
            &back,
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
            RasterOptions::culling(CullMode::BackFace),
        )
        .unwrap();
        assert_eq!(
            stats,
            RasterStats {
                covered: 0,
                shaded: 0,
                culled: 1
            }
        );
        assert_pixel(
            target.pixel(0, 0),
            color(0.0, 0.0, 0.0, 0.0),
            "背面一个像素都不写",
        );

        // 换序即正面：有向面积为负。
        let mut front = back;
        front.vertices.swap(1, 2);
        assert!(front.signed_area() < 0.0, "换序后是正面");
        let stats = rasterize_with(
            &front,
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
            RasterOptions::culling(CullMode::BackFace),
        )
        .unwrap();
        assert_eq!(stats.culled, 0);
        assert_eq!(stats.shaded, 16, "正面照画");
    }

    #[test]
    fn cull_none_draws_both_windings() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let white = color(1.0, 1.0, 1.0, 1.0);
        let stats = rasterize_with(
            &covering(0.5, white),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
            RasterOptions::culling(CullMode::None),
        )
        .unwrap();
        assert_eq!(stats.covered, 4);
        assert_eq!(stats.culled, 0);
    }

    #[test]
    fn scissor_limits_the_shaded_region() {
        let mut target = ColorTarget::new(4, 4).unwrap();
        let mut depth = DepthTarget::new(4, 4).unwrap();
        let white = color(1.0, 1.0, 1.0, 1.0);
        // 左半 2 列。
        let scissor = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 2.0,
            height: 4.0,
        };
        let stats = rasterize_with(
            &covering(0.5, white),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
            RasterOptions::with_scissor(scissor),
        )
        .unwrap();
        assert_eq!(stats.covered, 8, "只有左 2 列被算作覆盖");
        assert_pixel(target.pixel(1, 0), white, "裁剪内照画");
        assert_pixel(
            target.pixel(2, 0),
            color(0.0, 0.0, 0.0, 0.0),
            "裁剪外不落笔",
        );
    }

    #[test]
    fn empty_scissor_draws_nothing() {
        let mut target = ColorTarget::new(4, 4).unwrap();
        let mut depth = DepthTarget::new(4, 4).unwrap();
        let scissor = Rect2D {
            x: 9.0,
            y: 9.0,
            width: 2.0,
            height: 2.0,
        };
        let stats = rasterize_with(
            &covering(0.5, color(1.0, 1.0, 1.0, 1.0)),
            &mut target,
            &mut depth,
            DepthTest::LessEqual,
            RasterOptions::with_scissor(scissor),
        )
        .unwrap();
        assert_eq!(stats, RasterStats::default());
    }

    #[test]
    fn vertex_behind_the_camera_is_reported_not_ignored() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        let mut depth = DepthTarget::new(2, 2).unwrap();
        let mut triangle = covering(0.5, color(1.0, 1.0, 1.0, 1.0));
        triangle.vertices[0].position[3] = 0.0;
        assert_eq!(
            rasterize(&triangle, &mut target, &mut depth, DepthTest::LessEqual).unwrap_err(),
            SoftError::BehindCamera
        );
    }
}
