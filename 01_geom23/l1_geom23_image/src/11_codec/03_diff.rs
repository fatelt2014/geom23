//! 快照存储与逐像素比对（`ImageDiffer` 的唯一实现方）。
//!
//! 「CPU 基线与三端一致」的判据只有这一处：先把参考图和候选图放进
//! [`SnapshotStore`] 拿到 `PixelBufferHandle`，再按容差比。比较在**线性空间**做
//! （缓冲本来就是线性非预乘，`00_doc/00_契约.md` §2.3），报告里给出超差像素数、
//! 最大单通道误差与超差包围盒。
//!
//! 摘要 [`SnapshotStore::digest_of`] 用 FNV-1a 叠在「描述 + 全部样本的位模式」上：
//! 同尺寸同内容的图必同摘要，改一个样本必改摘要（不做近似，避免掩盖差异）。

use std::collections::BTreeMap;

use geom23_contracts::image_diff::{DiffReport, DiffTolerance, ImageDiffer, ImageDigest};
use geom23_contracts::pixel::PixelBufferHandle;

use crate::buffer::ImageBuffer;

/// 快照仓库：句柄 → 像素缓冲。
#[derive(Clone, Debug, Default)]
pub struct SnapshotStore {
    buffers: BTreeMap<u64, ImageBuffer>,
    next: u64,
}

impl SnapshotStore {
    /// 空仓库。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 存一份快照，返回句柄。
    pub fn insert(&mut self, buffer: ImageBuffer) -> PixelBufferHandle {
        self.next += 1;
        let handle = PixelBufferHandle(self.next);
        self.buffers.insert(handle.0, buffer);
        handle
    }

    /// 按句柄取缓冲。
    #[must_use]
    pub fn get(&self, handle: PixelBufferHandle) -> Option<&ImageBuffer> {
        self.buffers.get(&handle.0)
    }

    /// 移除并取回缓冲。
    pub fn remove(&mut self, handle: PixelBufferHandle) -> Option<ImageBuffer> {
        self.buffers.remove(&handle.0)
    }

    /// 当前快照数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.buffers.len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buffers.is_empty()
    }

    /// 一份缓冲的摘要（尺寸 + 布局 + 位深 + 全部样本位模式）。
    #[must_use]
    pub fn digest_of(buffer: &ImageBuffer) -> ImageDigest {
        let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
        let mix = |hash: &mut u64, byte: u8| {
            *hash ^= u64::from(byte);
            *hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        };
        let desc = buffer.desc();
        for byte in desc
            .size
            .width
            .to_le_bytes()
            .iter()
            .chain(desc.size.height.to_le_bytes().iter())
            .chain(core::iter::once(&desc.channels()))
            .chain(core::iter::once(&desc.depth.bytes()))
        {
            mix(&mut hash, *byte);
        }
        for value in buffer.data() {
            for byte in value.to_bits().to_le_bytes() {
                mix(&mut hash, byte);
            }
        }
        ImageDigest(hash)
    }
}

impl ImageDiffer for SnapshotStore {
    fn digest(&self, image: PixelBufferHandle) -> ImageDigest {
        match self.get(image) {
            Some(buffer) => Self::digest_of(buffer),
            // 未知句柄按空图处理：摘要仍是一个确定值，调用方对比时必然不等
            None => ImageDigest(0),
        }
    }

    fn diff(
        &self,
        reference: PixelBufferHandle,
        candidate: PixelBufferHandle,
        tolerance: &DiffTolerance,
    ) -> DiffReport {
        let (Some(left), Some(right)) = (self.get(reference), self.get(candidate)) else {
            return DiffReport {
                passed: false,
                differing_pixels: 0,
                total_pixels: 0,
                max_error: 1.0,
                bounds: None,
            };
        };
        if left.desc() != right.desc() {
            return DiffReport {
                passed: false,
                differing_pixels: left.width() as u64 * left.height() as u64,
                total_pixels: left.width() as u64 * left.height() as u64,
                max_error: 1.0,
                bounds: Some((0, 0, left.width(), left.height())),
            };
        }
        let channels = usize::from(left.channels());
        let width = left.width();
        let height = left.height();
        let mut differing = 0u64;
        let mut max_error = 0.0f32;
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        for y in 0..height {
            for x in 0..width {
                let offset = (y as usize * width as usize + x as usize) * channels;
                let mut worst = 0.0f32;
                for channel in 0..channels {
                    let delta =
                        (left.data()[offset + channel] - right.data()[offset + channel]).abs();
                    worst = worst.max(delta);
                }
                max_error = max_error.max(worst);
                if worst > tolerance.max_channel_error {
                    differing += 1;
                    bounds = Some(match bounds {
                        None => (x, y, x, y),
                        Some((min_x, min_y, max_x, max_y)) => {
                            (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y))
                        }
                    });
                }
            }
        }
        let total = u64::from(width) * u64::from(height);
        let fraction = if total == 0 {
            0.0
        } else {
            differing as f32 / total as f32
        };
        DiffReport {
            passed: fraction <= tolerance.allowed_fraction,
            differing_pixels: differing,
            total_pixels: total,
            max_error,
            bounds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::ImageDesc;
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn buffer(width: u32, height: u32, fill: f32) -> ImageBuffer {
        ImageBuffer::filled(
            ImageDesc::new(
                Extent2D { width, height },
                ChannelLayout::Rgba,
                BitDepth::U8,
            ),
            fill,
        )
    }

    #[test]
    fn identical_buffers_pass_and_share_a_digest() {
        let mut store = SnapshotStore::new();
        let a = store.insert(buffer(3, 2, 0.5));
        let b = store.insert(buffer(3, 2, 0.5));
        assert_eq!(store.digest(a), store.digest(b));
        let report = store.diff(a, b, &DiffTolerance::default());
        assert!(report.passed);
        assert_eq!(report.differing_pixels, 0);
        assert_eq!(report.bounds, None);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn a_changed_pixel_is_located() {
        let mut store = SnapshotStore::new();
        let reference = buffer(4, 3, 0.0);
        let mut candidate = buffer(4, 3, 0.0);
        candidate.data_mut()[(4 + 2) * 4] = 1.0;
        let left = store.insert(reference);
        let right = store.insert(candidate);
        assert_ne!(store.digest(left), store.digest(right));
        let report = store.diff(left, right, &DiffTolerance::default());
        assert!(!report.passed);
        assert_eq!(report.differing_pixels, 1);
        assert_eq!(report.total_pixels, 12);
        assert_eq!(report.bounds, Some((2, 1, 2, 1)));
        assert!((report.max_error - 1.0).abs() < 1e-6);
    }

    #[test]
    fn tolerance_controls_the_verdict() {
        let mut store = SnapshotStore::new();
        let reference = buffer(2, 2, 0.0);
        let mut candidate = buffer(2, 2, 0.0);
        candidate.data_mut()[0] = 0.5;
        let left = store.insert(reference);
        let right = store.insert(candidate);
        let strict = store.diff(left, right, &DiffTolerance::default());
        assert!(!strict.passed);
        let loose = DiffTolerance {
            max_channel_error: 0.6,
            allowed_fraction: 0.0,
        };
        assert!(store.diff(left, right, &loose).passed);
        let fraction = DiffTolerance {
            max_channel_error: 0.1,
            allowed_fraction: 0.3,
        };
        assert!(
            store.diff(left, right, &fraction).passed,
            "1/4 像素超差在 30% 容差内"
        );
    }

    #[test]
    fn unknown_or_mismatched_handles_fail_loudly() {
        let mut store = SnapshotStore::new();
        let small = store.insert(buffer(2, 2, 0.0));
        let big = store.insert(buffer(3, 3, 0.0));
        let report = store.diff(PixelBufferHandle(999), small, &DiffTolerance::default());
        assert!(!report.passed);
        let mismatch = store.diff(small, big, &DiffTolerance::default());
        assert!(!mismatch.passed);
        assert_eq!(mismatch.bounds, Some((0, 0, 2, 2)));
    }
}
