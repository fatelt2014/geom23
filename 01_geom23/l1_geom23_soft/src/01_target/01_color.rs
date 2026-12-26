//! 颜色目标：CPU 基线唯一的可写像素面（`软光栅.md` §3「颜色目标」）。
//!
//! 口径照家族约定（`00_doc/00_契约.md` §2.3 / §2.6）：
//!
//! - **行主序交错 RGBA、f32、值域 `0..=1`、线性、非预乘**；sRGB 编码只在 Present 阶段
//!   （`geom23_render::presenter` 的注入点）做一次，本模块不做任何传递函数变换；
//! - 坐标 **Y 向下、左上原点**，遍历一律 `y` 在外、`x` 在内，保证同一视口任何线程切片
//!   方式得到同一结果（CPU 基线要能被快照比对）。

use geom23_contracts::base::{Color4, Extent2D};

use crate::error::SoftError;
use crate::Result;

/// 每像素通道数（RGBA）。
pub const CHANNELS: usize = 4;

/// 线性 RGBA 颜色目标。
#[derive(Clone, Debug, PartialEq)]
pub struct ColorTarget {
    width: u32,
    height: u32,
    texels: Vec<f32>,
}

impl ColorTarget {
    /// 新建全零（透明黑）目标；任一边为 0 返回 [`SoftError::ZeroExtent`]。
    pub fn new(width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(SoftError::ZeroExtent);
        }
        Ok(Self {
            width,
            height,
            texels: vec![0.0; width as usize * height as usize * CHANNELS],
        })
    }

    /// 按尺寸描述新建。
    pub fn from_extent(extent: Extent2D) -> Result<Self> {
        Self::new(extent.width, extent.height)
    }

    /// 宽（像素）。
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// 高（像素）。
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// 尺寸描述。
    #[must_use]
    pub const fn extent(&self) -> Extent2D {
        Extent2D {
            width: self.width,
            height: self.height,
        }
    }

    /// 全部像素（行主序交错）。
    #[must_use]
    pub fn texels(&self) -> &[f32] {
        &self.texels
    }

    /// 全部像素的可写视图。
    #[must_use]
    pub fn texels_mut(&mut self) -> &mut [f32] {
        &mut self.texels
    }

    /// 第 `y` 行（`width × 4` 个样本）。
    #[must_use]
    pub fn row(&self, y: u32) -> Option<&[f32]> {
        if y >= self.height {
            return None;
        }
        let start = y as usize * self.width as usize * CHANNELS;
        Some(&self.texels[start..start + self.width as usize * CHANNELS])
    }

    /// 按行切分的可写视图（并行分带时每带独占自己的行）。
    pub fn rows_mut(&mut self) -> core::slice::ChunksMut<'_, f32> {
        self.texels.chunks_mut(self.width as usize * CHANNELS)
    }

    /// 整屏填一个颜色（不透明度按 `a` 原样写，非预乘）。
    pub fn clear(&mut self, color: Color4) {
        for texel in self.texels.chunks_exact_mut(CHANNELS) {
            texel[0] = color.r;
            texel[1] = color.g;
            texel[2] = color.b;
            texel[3] = color.a;
        }
    }

    /// 读一个像素。
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<Color4> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) * CHANNELS;
        Some(Color4 {
            r: self.texels[index],
            g: self.texels[index + 1],
            b: self.texels[index + 2],
            a: self.texels[index + 3],
        })
    }

    /// 写一个像素；越界返回 [`SoftError::OutOfBounds`]。
    pub fn set_pixel(&mut self, x: u32, y: u32, color: Color4) -> Result<()> {
        if x >= self.width || y >= self.height {
            return Err(SoftError::OutOfBounds { x, y });
        }
        let index = (y as usize * self.width as usize + x as usize) * CHANNELS;
        self.texels[index] = color.r;
        self.texels[index + 1] = color.g;
        self.texels[index + 2] = color.b;
        self.texels[index + 3] = color.a;
        Ok(())
    }

    /// 用一串行数据整体替换（并行分带回填用）：行数必须等于高度。
    pub fn replace_rows(&mut self, rows: &[f32]) -> Result<()> {
        if rows.len() != self.texels.len() {
            return Err(SoftError::Unsupported(
                "soft: replace_rows 的样本数与目标尺寸不符",
            ));
        }
        self.texels.copy_from_slice(rows);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(r: f32, g: f32, b: f32, a: f32) -> Color4 {
        Color4 { r, g, b, a }
    }

    #[test]
    fn new_rejects_zero_edges() {
        assert_eq!(ColorTarget::new(0, 4).unwrap_err(), SoftError::ZeroExtent);
        assert_eq!(ColorTarget::new(4, 0).unwrap_err(), SoftError::ZeroExtent);
        let target = ColorTarget::new(3, 2).unwrap();
        assert_eq!(target.extent().width, 3);
        assert_eq!(target.texels().len(), 3 * 2 * CHANNELS);
    }

    #[test]
    fn clear_fills_every_texel_without_premultiplying() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        target.clear(color(0.2, 0.4, 0.6, 0.5));
        for texel in target.texels().chunks_exact(CHANNELS) {
            assert_eq!(texel, &[0.2, 0.4, 0.6, 0.5], "alpha 不被乘进 rgb");
        }
        assert_eq!(target.pixel(1, 1), Some(color(0.2, 0.4, 0.6, 0.5)));
    }

    #[test]
    fn pixel_read_write_round_trips_and_bounds_are_checked() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        target.set_pixel(1, 0, color(1.0, 0.0, 0.0, 1.0)).unwrap();
        assert_eq!(target.pixel(1, 0), Some(color(1.0, 0.0, 0.0, 1.0)));
        assert_eq!(
            target.set_pixel(2, 0, Color4::default()).unwrap_err(),
            SoftError::OutOfBounds { x: 2, y: 0 }
        );
        assert_eq!(target.pixel(2, 0), None);
        assert!(target.row(2).is_none());
    }

    #[test]
    fn rows_are_written_y_major() {
        let mut target = ColorTarget::new(2, 2).unwrap();
        target.set_pixel(1, 1, color(0.0, 0.0, 1.0, 1.0)).unwrap();
        let rows: Vec<&mut [f32]> = target.rows_mut().collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][3], 0.0, "第一行 alpha 仍是 0");
        assert_eq!(rows[1][7], 1.0, "第二行右像素 alpha 为 1");
    }

    #[test]
    fn replace_rows_requires_matching_length() {
        let mut target = ColorTarget::new(1, 1).unwrap();
        assert!(target.replace_rows(&[0.0; 4]).is_ok());
        assert!(target.replace_rows(&[0.0; 3]).is_err());
    }

    #[test]
    fn texels_export_is_the_row_major_rgba_slice_for_image_buffer() {
        // 看板「`ColorTarget` → `ImageBuffer`」裁定：由调用方把本切片交给
        // `geom23_image::ImageBuffer::from_texels(size, channels, texels)`。
        // 这里锁定那份交接的字节形状：长度 = w×h×4、行主序交错、非预乘。
        let mut target = ColorTarget::new(3, 2).unwrap();
        target.set_pixel(2, 1, color(0.1, 0.2, 0.3, 0.4)).unwrap();
        let texels = target.texels();
        assert_eq!(texels.len(), 3 * 2 * 4, "长度必须是宽×高×通道数");
        // (y=1, x=2) → (y×w + x)×4 = (3 + 2)×4
        let at = (3 + 2) * 4;
        assert_eq!(
            &texels[at..at + 4],
            &[0.1, 0.2, 0.3, 0.4],
            "(x=2, y=1) 必须落在 (y×w + x)×4 处"
        );
        assert!(
            texels[..at].iter().all(|value| *value == 0.0),
            "其余像素仍是初始的透明黑"
        );
    }
}
