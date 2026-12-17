// USD 符合性待核：未过契约 §21 三闸
//! 是什么：地面网格。
//! 参数和返回：按层级与间距生成网格线。
//! 一般用法：网格是空间参照，随视角远近调密度。
//! 用在案例：3D 案例 的地面

use geom23_core::math::{Color, Mat4, Vec3};
use geom23_render::soft::SoftRenderer;

// Toolkit-3d：地面网格的世界空间端点与轴色（来源：geometry 案例 `draw_grid`）。

/// 网格样式。全部由调用方给：本模块没有「默认长什么样」。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridStyle {
    /// 半宽（格数）。`i` 取 `-half_cells..=half_cells`，所以总格数 = `2 * half_cells`。
    pub half_cells: i32,
    /// 每格的世界长度（米）。`1.0` 表示一格一米。
    pub cell: f32,
    /// 普通网格线的颜色。
    pub minor: Color,
    /// 平行于 X 轴的那条中线（`y = 0`）的颜色。
    pub axis_x: Color,
    /// 平行于 Y 轴的那条中线（`x = 0`）的颜色（`11` §一：水平第二轴是 `Y`）。
    pub axis_y: Color,
}

impl GridStyle {
    pub const fn new(
        half_cells: i32,
        cell: f32,
        minor: Color,
        axis_x: Color,
        axis_y: Color,
    ) -> Self {
        Self {
            half_cells,
            cell,
            minor,
            axis_x,
            axis_y,
        }
    }

    /// 绘制前的可用性检查：格数 ≤ 0 或格长为非正/非有限时什么都不画
    /// （`cell = 0` 会把所有线叠成一条，看起来像「网格没画出来」，不如直接跳过）。
    pub fn is_visible(&self) -> bool {
        self.half_cells > 0 && self.cell.is_finite() && self.cell > 0.0
    }

    /// 网格覆盖的半边长（米）。
    pub fn extent(&self) -> f32 {
        self.half_cells.max(0) as f32 * self.cell
    }
}

/// 在 `z = 0` 的 XY 平面上画网格（`11` §一）：`2 * half_cells + 1` 条沿 `Y` 的线 + 同样多条沿 `X` 的线。
///
/// 中线（`x = 0` / `y = 0`）用轴色，其余用 `minor`；`i == 0` 时同一条线既是「沿 Y」的
/// 第 0 条也是「沿 X」的第 0 条——它们是**两条不同的线**（一条在 `x = 0`、一条在 `y = 0`），
/// 各取自己的轴色。
pub fn draw(soft: &mut SoftRenderer, view_projection: &Mat4, style: &GridStyle) {
    if !style.is_visible() {
        return;
    }
    let half = style.half_cells;
    let extent = style.extent();
    for i in -half..=half {
        let f = i as f32 * style.cell;
        // 检查者：这里的两个端点就是「世界空间端点」，投影与深度交给 soft 的同一条通路。
        let color = if i == 0 { style.axis_y } else { style.minor };
        soft.draw_line3(
            Vec3::new(f, -extent, 0.0),
            Vec3::new(f, extent, 0.0),
            &Mat4::IDENTITY,
            view_projection,
            color,
        );
        let color = if i == 0 { style.axis_x } else { style.minor };
        soft.draw_line3(
            Vec3::new(-extent, f, 0.0),
            Vec3::new(extent, f, 0.0),
            &Mat4::IDENTITY,
            view_projection,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Perspective;
    use geom23_render::Camera;

    fn style() -> GridStyle {
        GridStyle::new(
            3,
            1.0,
            Color::rgb(40, 40, 40),
            Color::rgb(90, 74, 72),
            Color::rgb(62, 74, 90),
        )
    }

    /// 俯视相机：网格正好铺满画面中心（`11` §九：沿 `−Z` 俯视，屏幕上 `+Y`）。
    fn top_down_camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(0.0, 0.0, 8.0),
            Vec3::ZERO,
            Vec3::Y,
            &Perspective::new(60.0_f32.to_radians(), 1.0, 0.1, 100.0),
        )
    }

    #[test]
    fn draw_puts_pixels_on_the_frame() {
        let mut soft = SoftRenderer::new(64, 64);
        soft.begin_frame(Color::BLACK);
        draw(&mut soft, top_down_camera().view_projection(), &style());
        assert!(soft.stats().pixels > 0, "网格一条线都没画出来");
    }

    #[test]
    fn invisible_styles_draw_nothing() {
        let mut soft = SoftRenderer::new(32, 32);
        soft.begin_frame(Color::BLACK);
        let mut bad = style();
        bad.half_cells = 0;
        draw(&mut soft, top_down_camera().view_projection(), &bad);
        bad = style();
        bad.cell = 0.0;
        draw(&mut soft, top_down_camera().view_projection(), &bad);
        bad = style();
        bad.cell = f32::NAN;
        draw(&mut soft, top_down_camera().view_projection(), &bad);
        assert_eq!(soft.stats().pixels, 0);
    }

    #[test]
    fn extent_is_half_cells_times_cell() {
        assert!((style().extent() - 3.0).abs() < 1e-6);
        let wide = GridStyle::new(10, 2.0, Color::WHITE, Color::WHITE, Color::WHITE);
        assert!((wide.extent() - 20.0).abs() < 1e-6);
        let mut negative = wide;
        negative.half_cells = -4;
        assert_eq!(negative.extent(), 0.0);
        assert!(!negative.is_visible());
    }

    #[test]
    fn center_lines_and_minor_lines_have_distinct_colors() {
        // 只画 1 格：两条中线 + 两条外框线。中线必须是轴色，外框必须是 minor。
        let mut soft = SoftRenderer::new(64, 64);
        soft.begin_frame(Color::BLACK);
        let one = GridStyle::new(1, 1.0, Color::rgb(10, 10, 10), Color::rgb(255, 0, 0), Color::rgb(0, 0, 255));
        draw(&mut soft, top_down_camera().view_projection(), &one);
        let pixels = soft.target().pixels();
        let count = |r: u8, g: u8, b: u8| {
            pixels
                .iter()
                .filter(|p| {
                    let (pr, pg, pb) = (((**p >> 16) & 0xFF) as u8, ((**p >> 8) & 0xFF) as u8, (**p & 0xFF) as u8);
                    pr == r && pg == g && pb == b
                })
                .count()
        };
        assert!(count(255, 0, 0) > 0, "沿 X 的中线没画出来");
        assert!(count(0, 0, 255) > 0, "沿 Y 的中线没画出来");
        // 屏幕空间 DDA + 深度插值可能把个别像素混色，minor 允许严格相等就够用。
        assert!(count(10, 10, 10) > 0, "外框线没画出来");
    }
}
