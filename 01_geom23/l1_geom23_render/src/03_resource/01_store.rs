//! 资源上传与驱逐（契约 `gpu_resource::GpuResources`，`渲染器内核.md` §5「资源管理」）。
//!
//! 口径：**句柄由本层分配、跨 crate 只传递**（契约原话）。CPU 兜底档要求任何一张纹理都
//! 能退回内存读，所以本实现把上传的字节留在自己手里：GPU 后端接进来之后，这份字节就是
//! 驱逐后重新上传的源。
//!
//! 驱逐语义照契约：`evict_texture` 只对「当前驻留」的纹理返回 `true`，重复驱逐返回 `false`；
//! 被驱逐的纹理仍能被 `residency` 查到（返回 [`Residency::Evicted`]），不算「不认识这个句柄」。
//!
//! # 上传长度校验
//!
//! 契约的 `upload_texture` 没有错误通道（返回句柄，不返回 `Result`），所以本层给两条口子：
//!
//! - [`ResourceStore::upload_texture_checked`]：长度与 [`crate::upload_layout`] 的算式对不上就报
//!   `Layout` 错，**不给句柄**——本 crate 内部与测试走这条；
//! - 契约的 `upload_texture`：调上面那条，失败时不静默吞掉——句柄照发（契约要求），但**不驻留**
//!   （`residency == Evicted`、不占字节），并计入 [`ResourceStore::rejected_uploads`]。
//!   这样「传错了」在状态与计数上都看得见，磁盘/显存里不会出现一张长度不对的纹理。

use std::collections::BTreeMap;

use geom23_contracts::gpu_resource::{BufferHandle, GpuResources, Residency, TextureHandle};
use geom23_contracts::pixel::PixelBufferDesc;

use crate::error::RenderError;
use crate::upload_layout;

/// 一条纹理记录的只读视图。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextureEntry {
    /// 上传时的像素描述。
    pub desc: PixelBufferDesc,
    /// 驻留状态。
    pub residency: Residency,
    /// 字节数（被驱逐后为 0，字节已释放）。
    pub byte_len: usize,
}

#[derive(Clone, Debug)]
struct TextureSlot {
    desc: PixelBufferDesc,
    bytes: Vec<u8>,
    residency: Residency,
}

/// 资源表：纹理 + 缓冲。
#[derive(Clone, Debug, Default)]
pub struct ResourceStore {
    next_handle: u64,
    textures: BTreeMap<u64, TextureSlot>,
    buffers: BTreeMap<u64, Vec<u8>>,
    rejected_uploads: u64,
}

impl ResourceStore {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 纹理条数（含已驱逐）。
    #[must_use]
    pub fn texture_count(&self) -> usize {
        self.textures.len()
    }

    /// 缓冲条数。
    #[must_use]
    pub fn buffer_count(&self) -> usize {
        self.buffers.len()
    }

    /// 当前驻留的纹理字节总数（驱逐后归零）。
    #[must_use]
    pub fn resident_bytes(&self) -> usize {
        self.textures
            .values()
            .filter(|slot| slot.residency == Residency::Resident)
            .map(|slot| slot.bytes.len())
            .sum()
    }

    /// 纹理的只读记录。
    #[must_use]
    pub fn texture(&self, handle: TextureHandle) -> Option<TextureEntry> {
        self.textures.get(&handle.0).map(|slot| TextureEntry {
            desc: slot.desc,
            residency: slot.residency,
            byte_len: slot.bytes.len(),
        })
    }

    /// 驻留纹理的字节（GPU 后端重建或 CPU 兜底读回的入口）。
    #[must_use]
    pub fn texture_bytes(&self, handle: TextureHandle) -> Option<&[u8]> {
        self.textures
            .get(&handle.0)
            .filter(|slot| slot.residency == Residency::Resident)
            .map(|slot| slot.bytes.as_slice())
    }

    /// 缓冲字节。
    #[must_use]
    pub fn buffer_bytes(&self, handle: BufferHandle) -> Option<&[u8]> {
        self.buffers.get(&handle.0).map(Vec::as_slice)
    }

    /// 下一个将要分配的句柄值（诊断与快照测试用）。
    #[must_use]
    pub const fn next_handle(&self) -> u64 {
        self.next_handle
    }

    /// 因字节数与描述对不上而被拒的纹理上传次数。
    #[must_use]
    pub const fn rejected_uploads(&self) -> u64 {
        self.rejected_uploads
    }

    /// 带长度校验的纹理上传：字节数必须等于 [`upload_layout::texture_byte_len`]。
    ///
    /// 失败**不分配句柄**，调用方拿到错误后自己决定要不要补字节重传。
    pub fn upload_texture_checked(
        &mut self,
        desc: PixelBufferDesc,
        bytes: &[u8],
    ) -> Result<TextureHandle, RenderError> {
        let expected = upload_layout::texture_byte_len(&desc);
        if bytes.len() != expected {
            return Err(RenderError::Layout {
                context: "resource: 纹理字节数与描述不符",
                expected,
                got: bytes.len(),
            });
        }
        let handle = self.next_handle;
        self.next_handle += 1;
        self.textures.insert(
            handle,
            TextureSlot {
                desc,
                bytes: bytes.to_vec(),
                residency: Residency::Resident,
            },
        );
        Ok(TextureHandle(handle))
    }
}

impl GpuResources for ResourceStore {
    fn upload_texture(&mut self, desc: PixelBufferDesc, bytes: &[u8]) -> TextureHandle {
        match self.upload_texture_checked(desc, bytes) {
            Ok(handle) => handle,
            Err(_) => {
                // 契约没有错误通道：句柄照发，但不驻留、不占字节，并计入拒绝次数。
                self.rejected_uploads += 1;
                let handle = self.next_handle;
                self.next_handle += 1;
                self.textures.insert(
                    handle,
                    TextureSlot {
                        desc,
                        bytes: Vec::new(),
                        residency: Residency::Evicted,
                    },
                );
                TextureHandle(handle)
            }
        }
    }

    fn upload_buffer(&mut self, bytes: &[u8]) -> BufferHandle {
        let handle = self.next_handle;
        self.next_handle += 1;
        self.buffers.insert(handle, bytes.to_vec());
        BufferHandle(handle)
    }

    fn evict_texture(&mut self, handle: TextureHandle) -> bool {
        match self.textures.get_mut(&handle.0) {
            Some(slot) if slot.residency == Residency::Resident => {
                slot.residency = Residency::Evicted;
                slot.bytes = Vec::new();
                true
            }
            _ => false,
        }
    }

    fn residency(&self, handle: TextureHandle) -> Option<Residency> {
        self.textures.get(&handle.0).map(|slot| slot.residency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_contracts::color::{ColorSpace, PixelColor};

    fn desc() -> PixelBufferDesc {
        PixelBufferDesc {
            size: Extent2D {
                width: 2,
                height: 2,
            },
            channels: 4,
            bit_depth: 8,
            color: PixelColor {
                space: ColorSpace::Linear,
                premultiplied: false,
            },
            stride: 0,
        }
    }

    #[test]
    fn handles_are_unique_across_textures_and_buffers() {
        let mut store = ResourceStore::new();
        let texture = store.upload_texture(desc(), &[0u8; 16]);
        let buffer = store.upload_buffer(&[1u8; 8]);
        assert_ne!(texture.0, buffer.0, "句柄空间共用，不许撞号");
        assert_eq!(store.next_handle(), 2);
        assert_eq!(store.texture_count(), 1);
        assert_eq!(store.buffer_count(), 1);
    }

    #[test]
    fn evict_releases_bytes_and_is_idempotent() {
        let mut store = ResourceStore::new();
        let texture = store.upload_texture(desc(), &[7u8; 16]);
        assert_eq!(store.resident_bytes(), 16);
        assert_eq!(store.texture_bytes(texture).map(<[u8]>::len), Some(16));

        assert!(store.evict_texture(texture), "首次驱逐成立");
        assert!(!store.evict_texture(texture), "重复驱逐返回 false");
        assert_eq!(store.resident_bytes(), 0);
        assert_eq!(store.texture_bytes(texture), None, "驱逐后不再交字节");
        assert_eq!(
            store.residency(texture),
            Some(Residency::Evicted),
            "被驱逐仍认这个句柄"
        );
    }

    #[test]
    fn unknown_handles_are_reported_as_unknown() {
        let store = ResourceStore::new();
        assert_eq!(store.residency(TextureHandle(42)), None);
        assert_eq!(store.texture(TextureHandle(42)), None);
        assert_eq!(store.buffer_bytes(BufferHandle(42)), None);
        assert!(!store.clone().evict_texture(TextureHandle(42)));
    }

    #[test]
    fn entry_keeps_the_uploaded_description() {
        let mut store = ResourceStore::new();
        let texture = store.upload_texture(desc(), &[0u8; 16]);
        let entry = store.texture(texture).unwrap();
        assert_eq!(entry.desc.size.width, 2);
        assert_eq!(entry.residency, Residency::Resident);
        assert_eq!(entry.byte_len, 16);
    }

    #[test]
    fn checked_upload_rejects_wrong_length_without_allocating() {
        let mut store = ResourceStore::new();
        let error = store
            .upload_texture_checked(desc(), &[0u8; 15])
            .unwrap_err();
        assert!(matches!(
            error,
            RenderError::Layout {
                expected: 16,
                got: 15,
                ..
            }
        ));
        assert_eq!(store.next_handle(), 0, "被拒的上传不占句柄");
        assert_eq!(store.texture_count(), 0);
        assert_eq!(store.rejected_uploads(), 0);

        let handle = store.upload_texture_checked(desc(), &[0u8; 16]).unwrap();
        assert_eq!(store.residency(handle), Some(Residency::Resident));
    }

    #[test]
    fn contract_upload_with_wrong_length_does_not_reside() {
        // 契约 `upload_texture` 没有错误通道，所以这里验的是「不静默驻留」。
        let mut store = ResourceStore::new();
        let handle = store.upload_texture(desc(), &[0u8; 3]);
        assert_eq!(store.rejected_uploads(), 1);
        assert_eq!(store.residency(handle), Some(Residency::Evicted));
        assert_eq!(store.resident_bytes(), 0, "长度不对的纹理不占字节");
        assert_eq!(store.texture_bytes(handle), None);
        assert!(!store.evict_texture(handle), "本来就没驻留过");
    }
}
