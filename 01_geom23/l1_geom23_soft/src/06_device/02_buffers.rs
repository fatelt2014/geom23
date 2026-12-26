//! 像素缓冲表：把 [`ColorTarget`] 登记成契约句柄（契约 `pixel::PixelBufferHandle`）。
//!
//! 契约原话：「像素缓冲句柄，**由实现方分配**，跨 crate 只传递与比较」。CPU 基线就是
//! 那个实现方：渲染结果落在这里，句柄交给上屏（`geom23_render::presenter`）。
//!
//! 缺口（已登记看板）：契约没有「按句柄取像素字节」的通道，所以跨 crate 只能传句柄、
//! 拿不到内容；显示编码因此只能由持像素的一方（本库 / `geom23_image`）注入完成。

use std::collections::BTreeMap;

use geom23_contracts::pixel::{PixelBufferDesc, PixelBufferHandle};

use crate::color::ColorTarget;

/// 句柄 → 颜色目标。
#[derive(Clone, Debug, Default)]
pub struct PixelBufferStore {
    next_handle: u64,
    buffers: BTreeMap<u64, ColorTarget>,
}

impl PixelBufferStore {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一张颜色目标，返回句柄。
    pub fn insert(&mut self, target: ColorTarget) -> PixelBufferHandle {
        let handle = self.next_handle;
        self.next_handle += 1;
        self.buffers.insert(handle, target);
        PixelBufferHandle(handle)
    }

    /// 按句柄取。
    #[must_use]
    pub fn get(&self, handle: PixelBufferHandle) -> Option<&ColorTarget> {
        self.buffers.get(&handle.0)
    }

    /// 按句柄取（可写）。
    #[must_use]
    pub fn get_mut(&mut self, handle: PixelBufferHandle) -> Option<&mut ColorTarget> {
        self.buffers.get_mut(&handle.0)
    }

    /// 移除并交回目标。
    pub fn remove(&mut self, handle: PixelBufferHandle) -> Option<ColorTarget> {
        self.buffers.remove(&handle.0)
    }

    /// 表里还有几张。
    #[must_use]
    pub fn len(&self) -> usize {
        self.buffers.len()
    }

    /// 是否空表。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buffers.is_empty()
    }

    /// 按契约描述导出（像素描述 + 线性 f32 字节），供 io / 比对侧使用。
    ///
    /// `desc` 由调用方给：契约要求「字节按 `desc` 解释」，本模块不猜格式。
    /// 目前只支持 `f32` × 4 通道（CPU 基线的原生口径），别的档返回 `None`，不静默转格式。
    #[must_use]
    pub fn export(&self, handle: PixelBufferHandle, desc: &PixelBufferDesc) -> Option<Vec<u8>> {
        if desc.channels != 4 || desc.bit_depth != 32 {
            return None;
        }
        let target = self.buffers.get(&handle.0)?;
        if desc.size.width != target.width() || desc.size.height != target.height() {
            return None;
        }
        let mut bytes = Vec::with_capacity(target.texels().len() * 4);
        for value in target.texels() {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_contracts::color::{ColorSpace, PixelColor};

    fn target() -> ColorTarget {
        ColorTarget::new(2, 1).unwrap()
    }

    fn desc(width: u32, channels: u8, bit_depth: u8) -> PixelBufferDesc {
        PixelBufferDesc {
            size: Extent2D { width, height: 1 },
            channels,
            bit_depth,
            color: PixelColor {
                space: ColorSpace::Linear,
                premultiplied: false,
            },
            stride: 0,
        }
    }

    #[test]
    fn handles_are_unique_and_resolvable() {
        let mut store = PixelBufferStore::new();
        let first = store.insert(target());
        let second = store.insert(target());
        assert_ne!(first, second);
        assert_eq!(store.len(), 2);
        assert_eq!(store.get(first).map(ColorTarget::width), Some(2));
        assert!(store.get_mut(second).is_some());
        assert!(store.remove(first).is_some());
        assert!(store.get(first).is_none());
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn export_matches_the_requested_description() {
        let mut store = PixelBufferStore::new();
        let mut image = target();
        image
            .set_pixel(
                1,
                0,
                geom23_contracts::base::Color4 {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            )
            .unwrap();
        let handle = store.insert(image);

        let bytes = store.export(handle, &desc(2, 4, 32)).unwrap();
        assert_eq!(bytes.len(), 2 * 4 * 4, "2 像素 × RGBA × f32");
        let last = f32::from_le_bytes(bytes[16..20].try_into().unwrap());
        assert_eq!(last, 1.0, "第二像素的 alpha 为 1");

        assert!(
            store.export(handle, &desc(2, 3, 8)).is_none(),
            "非原生格式不静默转"
        );
        assert!(
            store.export(handle, &desc(3, 4, 32)).is_none(),
            "尺寸不符不给字节"
        );
        assert!(store
            .export(PixelBufferHandle(9), &desc(2, 4, 32))
            .is_none());
    }

    #[test]
    fn empty_store_reports_empty() {
        let store = PixelBufferStore::new();
        assert!(store.is_empty());
        assert_eq!(store.len(), 0);
    }
}
