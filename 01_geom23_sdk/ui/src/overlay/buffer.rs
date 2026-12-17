// USD 符合性待核：未过契约 §21 三闸
//! 是什么：CPU 侧 UI 像素缓冲（预乘 alpha、RGBA8、自上而下）。
//! 参数和返回：[`RgbaBuffer] 持有逐像素字节；[`RgbaBuffer::blend_premultiplied`] 做预乘 over 混合。
//! 一般用法：光栅器逐帧 clear 后按网格落笔；不认识 egui，只消费 `bridge` 自家类型。
//! 用在案例：Windows egui 通路把 [`crate::win::bridge::FrameOutput`] 画进 CPU 缓冲后上屏。

/// 预乘 alpha 的 RGBA8 像素缓冲，行优先，第 0 行是屏幕顶行。
///
/// 通道顺序与内存布局固定为 `[r, g, b, a]`，**均为预乘**：`r/g/b <= a`。
/// 写入方（egui 网格、纹理图集）已经是预乘；混合按「预乘 over 预乘」计算，
/// 不再二次乘 alpha（否则半透明会发灰）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl RgbaBuffer {
    /// 建一块 `width × height` 的缓冲，初始全透明。
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        Self {
            width,
            height,
            pixels: vec![0u8; len],
        }
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    /// 全部填成给定预乘 RGBA。`rgba` 为 `[r, g, b, a]`。
    pub fn clear(&mut self, rgba: [u8; 4]) {
        for px in self.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&rgba);
        }
    }

    /// 裸像素切片（`[r,g,b,a]` 交错，预乘）。
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// 裸像素切片（可变）。
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
    }

    /// 某像素的字节偏移；越界返回 `None`（不 panic）。
    pub fn index(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some((y as usize * self.width as usize + x as usize) * 4)
    }

    /// 读一个像素（预乘 `[r,g,b,a]`）；越界返回 `None`。
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        let i = self.index(x, y)?;
        let px = &self.pixels[i..i + 4];
        Some([px[0], px[1], px[2], px[3]])
    }

    /// 预乘 over 混合一个像素。`src` 是已经预乘的 `[r,g,b,a]`。
    ///
    /// 预乘 over 公式：`out_c = src_c + dst_c * (1 - src_a)`，`out_a = src_a + dst_a * (1 - src_a)`。
    /// 目的端不透明时（`dst_a = 255`）这条退化成普通源覆盖。
    pub fn blend_premultiplied(&mut self, x: u32, y: u32, src: [u8; 4]) {
        let Some(i) = self.index(x, y) else {
            return;
        };
        let dst = [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ];
        let [sr, sg, sb, sa] = src;
        let src_a = sa as f32 / 255.0;
        let one_minus = 1.0 - src_a;
        let dst_a = dst[3] as f32 / 255.0;

        let out_a = sa as f32 + dst[3] as f32 * one_minus;
        let out_r = sr as f32 + dst[0] as f32 * one_minus;
        let out_g = sg as f32 + dst[1] as f32 * one_minus;
        let out_b = sb as f32 + dst[2] as f32 * one_minus;

        let write = |v: f32| -> u8 { (v.round() as i32).clamp(0, 255) as u8 };
        self.pixels[i] = write(out_r);
        self.pixels[i + 1] = write(out_g);
        self.pixels[i + 2] = write(out_b);
        self.pixels[i + 3] = write(out_a);
        let _ = dst_a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_fills_every_pixel() {
        let mut buf = RgbaBuffer::new(2, 2);
        buf.clear([10, 20, 30, 255]);
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(buf.pixel(x, y), Some([10, 20, 30, 255]));
            }
        }
    }

    #[test]
    fn premultiplied_blend_over_opaque_black() {
        // 目的：不透明黑。源：半透明红，预乘后 r = 255*128/255 = 128，a = 128。
        let mut buf = RgbaBuffer::new(1, 1);
        buf.clear([0, 0, 0, 255]);
        buf.blend_premultiplied(0, 0, [128, 0, 0, 128]);
        // out_r = 128 + 0*(1-0.5) = 128；out_a = 128 + 255*0.5 = 255。
        assert_eq!(buf.pixel(0, 0), Some([128, 0, 0, 255]));
    }

    #[test]
    fn opaque_source_replaces_destination() {
        let mut buf = RgbaBuffer::new(1, 1);
        buf.clear([10, 20, 30, 255]);
        buf.blend_premultiplied(0, 0, [200, 210, 220, 255]);
        assert_eq!(buf.pixel(0, 0), Some([200, 210, 220, 255]));
    }

    #[test]
    fn blend_out_of_bounds_is_a_noop() {
        let mut buf = RgbaBuffer::new(1, 1);
        buf.clear([1, 2, 3, 255]);
        buf.blend_premultiplied(5, 5, [9, 9, 9, 255]);
        assert_eq!(buf.pixel(0, 0), Some([1, 2, 3, 255]));
    }
}
