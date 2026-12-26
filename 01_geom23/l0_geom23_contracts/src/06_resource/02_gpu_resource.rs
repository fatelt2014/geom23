//! GPU 资源契约（Provisional，`00_doc/00_契约.md` §6 数据与资源）。
//!
//! 要点：纹理 / 缓冲句柄、上传、驻留与驱逐。句柄由实现方分配，跨 crate 只传递。

use crate::error::{ContractError, Result};
use crate::pixel::PixelBufferDesc;

/// 纹理句柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureHandle(pub u64);

/// 缓冲句柄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BufferHandle(pub u64);

/// 驻留状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Residency {
    /// 在显存中。
    Resident,
    /// 已驱逐，再次使用需重新上传。
    Evicted,
}

/// 资源上传与驱逐。
pub trait GpuResources {
    /// 上传纹理，字节按 `desc` 解释。
    fn upload_texture(&mut self, desc: PixelBufferDesc, bytes: &[u8]) -> TextureHandle;

    /// 上传缓冲。
    fn upload_buffer(&mut self, bytes: &[u8]) -> BufferHandle;

    /// 点名驱逐纹理；返回是否真的驱逐（已驻留才算）。
    fn evict_texture(&mut self, handle: TextureHandle) -> bool;

    /// 当前驻留状态。
    fn residency(&self, handle: TextureHandle) -> Option<Residency>;

    /// 带错误通道的上传：字节长度与 `desc` 对不上就报错、不占句柄。
    ///
    /// 默认实现只做长度校验（§10-3 契约不实现上传算法）：`desc` 自述的每行字节数 × 行数
    /// 必须能被 `bytes` 覆盖；不符时返回 [`ContractError::Backend`] 且**不得**分配句柄——
    /// 实现方覆写本方法时也必须守住这一条（真实后端错误同样走 `Backend`）。
    ///
    /// 为什么与 [`Self::upload_texture`] 并存：前者无错误通道、已在用；直接把它改成 `Result`
    /// 是破坏式演进，故做加法，新代码用本方法。
    fn upload_texture_checked(
        &mut self,
        desc: PixelBufferDesc,
        bytes: &[u8],
    ) -> Result<TextureHandle> {
        let row_bytes = u64::from(desc.size.width)
            * u64::from(desc.channels)
            * u64::from(desc.bit_depth).div_ceil(8);
        let stride = if desc.stride == 0 {
            row_bytes
        } else {
            u64::from(desc.stride)
        };
        let height = u64::from(desc.size.height);
        if row_bytes == 0 || height == 0 {
            return Err(ContractError::Backend(
                "gpu: 纹理描述的宽/高/通道/位深不全为正".to_string(),
            ));
        }
        if stride < row_bytes {
            return Err(ContractError::Backend(
                "gpu: 行跨度小于一行像素所需的字节数".to_string(),
            ));
        }
        let required = stride * height;
        if (bytes.len() as u64) < required {
            return Err(ContractError::Backend(format!(
                "gpu: 字节数 {} 不足以覆盖 {}×{} 的描述（需要 {required}）",
                bytes.len(),
                desc.size.width,
                desc.size.height
            )));
        }
        Ok(self.upload_texture(desc, bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::Extent2D;
    use crate::color::{ColorSpace, PixelColor};

    /// 最小实现：只数上传次数，句柄按模 100 递增。
    #[derive(Default)]
    struct Counter {
        uploads: u64,
    }

    impl GpuResources for Counter {
        fn upload_texture(&mut self, _desc: PixelBufferDesc, _bytes: &[u8]) -> TextureHandle {
            self.uploads += 1;
            TextureHandle(self.uploads)
        }

        fn upload_buffer(&mut self, bytes: &[u8]) -> BufferHandle {
            BufferHandle(bytes.len() as u64)
        }

        fn evict_texture(&mut self, _handle: TextureHandle) -> bool {
            true
        }

        fn residency(&self, _handle: TextureHandle) -> Option<Residency> {
            None
        }
    }

    fn desc(width: u32, height: u32, channels: u8, bit_depth: u8, stride: u32) -> PixelBufferDesc {
        PixelBufferDesc {
            size: Extent2D { width, height },
            channels,
            bit_depth,
            color: PixelColor {
                space: ColorSpace::Srgb,
                premultiplied: false,
            },
            stride,
        }
    }

    #[test]
    fn checked_upload_accepts_exact_payload() {
        let mut gpu = Counter::default();
        let bytes = [0u8; 16];
        let handle = gpu
            .upload_texture_checked(desc(2, 2, 4, 8, 0), &bytes)
            .expect("16 字节刚好覆盖 2×2 RGBA8");
        assert_eq!(handle, TextureHandle(1));
        assert_eq!(gpu.uploads, 1);
    }

    #[test]
    fn checked_upload_rejects_short_payload_without_taking_a_handle() {
        let mut gpu = Counter::default();
        let bytes = [0u8; 15];
        let err = gpu
            .upload_texture_checked(desc(2, 2, 4, 8, 0), &bytes)
            .unwrap_err();
        assert!(matches!(err, ContractError::Backend(_)));
        // 关键：被拒的纹理不占句柄——上传根本没发生。
        assert_eq!(gpu.uploads, 0);
    }

    #[test]
    fn checked_upload_rejects_degenerate_desc_and_small_stride() {
        let mut gpu = Counter::default();
        let bytes = [0u8; 64];
        assert!(gpu
            .upload_texture_checked(desc(0, 4, 4, 8, 0), &bytes)
            .is_err());
        assert!(gpu
            .upload_texture_checked(desc(4, 0, 4, 8, 0), &bytes)
            .is_err());
        // 每行需要 16 字节，stride 给 8 就是自相矛盾。
        assert!(gpu
            .upload_texture_checked(desc(4, 4, 4, 8, 8), &bytes)
            .is_err());
        assert_eq!(gpu.uploads, 0);
    }
}
