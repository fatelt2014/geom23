//! 上传布局：把契约里的描述折成「这份字节应该有多长」（`渲染器内核.md` §5「资源管理」）。
//!
//! 契约只给描述（`PixelBufferDesc` / `MeshLayout`）与句柄，不规定字节排布；本模块给出
//! 全家族唯一一份算式，上传前用它校验，避免「长度对不上却照传」。
//!
//! 口径：
//! - 像素缓冲**紧排**，行主序，`stride == 0` 表示紧排（契约 `pixel` 原话）；
//! - `bit_depth` 按 8 / 16 / 32 三档量化，字节数按 `bit_depth / 8` 向上取整；
//! - 顶点缓冲按 `vertex_stride × vertex_count`；实例化不额外占顶点字节。

use geom23_contracts::mesh::MeshLayout;
use geom23_contracts::pixel::PixelBufferDesc;

/// 单像素字节数。
#[must_use]
pub fn bytes_per_pixel(desc: &PixelBufferDesc) -> u32 {
    let depth = u32::from(desc.bit_depth.max(1));
    u32::from(desc.channels) * depth.div_ceil(8)
}

/// 一行字节数（`stride == 0` 时等于「宽 × 单像素字节」）。
#[must_use]
pub fn row_bytes(desc: &PixelBufferDesc) -> u32 {
    if desc.stride == 0 {
        desc.size.width * bytes_per_pixel(desc)
    } else {
        desc.stride
    }
}

/// 一张纹理的期望字节数。
#[must_use]
pub fn texture_byte_len(desc: &PixelBufferDesc) -> usize {
    row_bytes(desc) as usize * desc.size.height as usize
}

/// 顶点缓冲的期望字节数。
#[must_use]
pub fn vertex_byte_len(layout: &MeshLayout) -> usize {
    layout.vertex_stride as usize * layout.vertex_count as usize
}

/// 索引缓冲的期望字节数；无索引（顺序顶点）返回 0。
#[must_use]
pub fn index_byte_len(layout: &MeshLayout) -> usize {
    let width = match layout.indices {
        Some(geom23_contracts::mesh::IndexFormat::U16) => 2,
        Some(geom23_contracts::mesh::IndexFormat::U32) => 4,
        None => return 0,
    };
    // 契约没有单独给索引数：三角形拓扑按「顶点数」上限估，够用来拦长度不足的上传。
    layout.vertex_count as usize * width
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::RenderError;
    use geom23_contracts::base::Extent2D;
    use geom23_contracts::color::{ColorSpace, PixelColor};
    use geom23_contracts::mesh::{IndexFormat, Topology};

    fn desc(width: u32, height: u32, channels: u8, bit_depth: u8, stride: u32) -> PixelBufferDesc {
        PixelBufferDesc {
            size: Extent2D { width, height },
            channels,
            bit_depth,
            color: PixelColor {
                space: ColorSpace::Linear,
                premultiplied: false,
            },
            stride,
        }
    }

    #[test]
    fn tight_rows_multiply_out() {
        let rgba8 = desc(4, 3, 4, 8, 0);
        assert_eq!(bytes_per_pixel(&rgba8), 4);
        assert_eq!(row_bytes(&rgba8), 16);
        assert_eq!(texture_byte_len(&rgba8), 48);
    }

    #[test]
    fn explicit_stride_wins_over_tight_rows() {
        let padded = desc(3, 2, 4, 8, 16);
        assert_eq!(row_bytes(&padded), 16, "行按 16 字节对齐");
        assert_eq!(texture_byte_len(&padded), 32);
    }

    #[test]
    fn odd_bit_depths_round_up_to_whole_bytes() {
        let twelve_bit = desc(2, 1, 3, 12, 0);
        assert_eq!(bytes_per_pixel(&twelve_bit), 6, "12 位按 2 字节算");
        assert_eq!(texture_byte_len(&twelve_bit), 12);
    }

    #[test]
    fn mesh_lengths_follow_the_layout() {
        let layout = MeshLayout {
            attributes: Vec::new(),
            vertex_stride: 32,
            vertex_count: 10,
            topology: Topology::Triangles,
            indices: Some(IndexFormat::U32),
            subdiv_level: 0,
            instance_count: 1,
        };
        assert_eq!(vertex_byte_len(&layout), 320);
        assert_eq!(index_byte_len(&layout), 40);
        let sequential = MeshLayout {
            indices: None,
            ..layout
        };
        assert_eq!(index_byte_len(&sequential), 0, "无索引缓冲不占字节");
    }

    #[test]
    fn layout_error_carries_context() {
        let error = RenderError::Layout {
            context: "upload_texture",
            expected: 48,
            got: 47,
        };
        assert!(error.to_string().contains("upload_texture"));
    }
}
