//! 图片句柄的像素来源（`ui.md` §9：图片解码后的像素由 `geom23_image` 提供）。
//!
//! [`ImageRef`] 只是句柄编号，真正的像素缓冲由本模块的 [`ImageStore`] 保管：
//! - 组件树 / [`crate::op::DrawOp::Image`] 只传句柄，不复制大块像素；
//! - 布局量图片固有尺寸时可以按句柄查像素宽高；
//! - 渲染 / 合成方按句柄取回 [`ImageBuffer`]（线性、非预乘的 `f32` RGBA），
//!   解码、采样与混合仍归 `geom23_image` / `geom23_render`。
//!
//! 本模块不自建编解码：外部解码成 [`ImageBuffer`] 后用 [`ImageStore::add`]
//! 或 [`ImageStore::insert`] 登记，[`ImageRef`] 由登记处统一分配或显式指定。

use std::collections::HashMap;

use geom23_contracts::base::Extent2D;
use geom23_image::buffer::ImageBuffer;

use crate::geom::Size;
use crate::op::ImageRef;

/// 图片句柄 → 像素缓冲表。
///
/// 句柄在该表内唯一；[`ImageStore::add`] 自动分配从 1 开始的空闲编号，
/// [`ImageStore::insert`] 可写入调用方指定的句柄。缓冲由表持有，取出像素走
/// [`ImageStore::pixels`] / [`ImageStore::get`]，不在树上复制。
#[derive(Clone, Debug)]
pub struct ImageStore {
    next_id: u64,
    images: HashMap<ImageRef, ImageBuffer>,
}

impl Default for ImageStore {
    fn default() -> Self {
        Self {
            next_id: 1,
            images: HashMap::new(),
        }
    }
}

impl ImageStore {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一张图片并分配新句柄（从 1 起跳过已占用编号）。
    pub fn add(&mut self, image: ImageBuffer) -> ImageRef {
        let mut raw = self.next_id.max(1);
        while self.images.contains_key(&ImageRef(raw)) {
            raw = raw.wrapping_add(1).max(1);
        }
        self.next_id = raw.wrapping_add(1).max(1);
        let reference = ImageRef(raw);
        self.images.insert(reference, image);
        reference
    }

    /// 按指定句柄登记图片；返回同句柄被覆盖的旧缓冲。
    pub fn insert(&mut self, reference: ImageRef, image: ImageBuffer) -> Option<ImageBuffer> {
        self.images.insert(reference, image)
    }

    /// 取句柄对应的像素缓冲。
    #[must_use]
    pub fn get(&self, reference: ImageRef) -> Option<&ImageBuffer> {
        self.images.get(&reference)
    }

    /// 取句柄对应的像素数据（行主序、线性非预乘、通道交错）。
    #[must_use]
    pub fn pixels(&self, reference: ImageRef) -> Option<&[f32]> {
        self.get(reference).map(ImageBuffer::data)
    }

    /// 取句柄对应的像素尺寸。
    #[must_use]
    pub fn extent(&self, reference: ImageRef) -> Option<Extent2D> {
        let image = self.get(reference)?;
        Some(Extent2D {
            width: image.width(),
            height: image.height(),
        })
    }

    /// 取句柄对应的固有尺寸（布局测量用，逻辑单位与像素 1:1）。
    #[must_use]
    pub fn intrinsic_size(&self, reference: ImageRef) -> Option<Size> {
        let extent = self.extent(reference)?;
        Some(Size::new(extent.width as f32, extent.height as f32))
    }

    /// 是否登记过该句柄。
    #[must_use]
    pub fn contains(&self, reference: ImageRef) -> bool {
        self.images.contains_key(&reference)
    }

    /// 移除并返回句柄对应的缓冲。
    pub fn remove(&mut self, reference: ImageRef) -> Option<ImageBuffer> {
        self.images.remove(&reference)
    }

    /// 已登记图片数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.images.len()
    }

    /// 是否为空表。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    /// 清空全部图片。
    pub fn clear(&mut self) {
        self.images.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;

    fn solid(width: u32, height: u32) -> ImageBuffer {
        let desc = geom23_image::buffer::ImageDesc::new(
            Extent2D { width, height },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        let mut image = ImageBuffer::new(desc);
        for (index, pixel) in image.data_mut().chunks_exact_mut(4).enumerate() {
            let value = index as f32 / (width * height).max(1) as f32;
            pixel.copy_from_slice(&[value, 0.0, 0.0, 1.0]);
        }
        image
    }

    #[test]
    fn add_assigns_unique_handles_and_pixels_round_trip() {
        let mut store = ImageStore::new();
        assert!(store.is_empty());
        let first = store.add(solid(4, 2));
        let second = store.add(solid(3, 5));
        assert_ne!(first, second);
        assert_eq!(first, ImageRef(1));
        assert_eq!(second, ImageRef(2));
        assert_eq!(store.len(), 2);
        assert!(store.contains(first));
        assert_eq!(
            store.extent(first),
            Some(Extent2D {
                width: 4,
                height: 2
            })
        );
        assert_eq!(store.intrinsic_size(second), Some(Size::new(3.0, 5.0)));
        let pixels = store.pixels(first).expect("有像素");
        assert_eq!(pixels.len(), 4 * 2 * 4);
        assert!(store.remove(first).is_some());
        assert!(store.get(first).is_none());
        assert_eq!(store.len(), 1);
        store.clear();
        assert!(store.is_empty());
    }

    #[test]
    fn insert_replaces_existing_handle_and_reports_old_pixels() {
        let mut store = ImageStore::new();
        let reference = ImageRef(42);
        assert!(store.insert(reference, solid(2, 2)).is_none());
        let old = store.insert(reference, solid(6, 3)).expect("覆盖旧缓冲");
        assert_eq!((old.width(), old.height()), (2, 2));
        assert_eq!(
            store.extent(reference),
            Some(Extent2D {
                width: 6,
                height: 3
            })
        );
    }
}