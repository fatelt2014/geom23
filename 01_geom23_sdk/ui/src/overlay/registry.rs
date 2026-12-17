// USD 符合性待核：未过契约 §21 三闸
//! 是什么：CPU 侧纹理注册表：图集 / 用户纹理的上传、局部更新、释放与最近邻采样。
//! 参数和返回：[`TextureRegistry`]；`sample` 按边界夹取做最近邻采样，越界贴图返回 `None`。
//! 一般用法：光栅器每帧先 `apply` 本帧的 `TextureUpload`，画网格时按顶点 UV 采样。
//! 用在案例：字体图集（`user: false`）由 egui 通路上传，本层不认识 egui。

use std::collections::HashMap;

use crate::win::bridge::{TextureId, TextureUpload};

/// 一张已上传的 RGBA8（预乘）纹理。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextureEntry {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

impl TextureEntry {
    pub(crate) fn sample(&self, u: f32, v: f32) -> [u8; 4] {
        let w = self.width.max(1);
        let h = self.height.max(1);
        // 边界夹取：UV 超出 [0,1] 时贴到边缘，不回绕、不做镜像。
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let x = (u * (w - 1) as f32).round() as u32;
        let y = (v * (h - 1) as f32).round() as u32;
        let x = x.min(w - 1);
        let y = y.min(h - 1);
        let i = (y as usize * w as usize + x as usize) * 4;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

/// 纹理注册表：键是 [`TextureId`]，值是预乘 RGBA8 像素。
#[derive(Clone, Debug, Default)]
pub struct TextureRegistry {
    entries: HashMap<TextureId, TextureEntry>,
}

impl TextureRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 应用一次上传：`offset: None` 整张替换；`Some` 从该偏移写局部更新。
    ///
    /// 局部更新命中尚不存在的纹理时，先按目标尺寸分配一块全透明纹理再写。
    pub fn apply(&mut self, upload: &TextureUpload) {
        let w = upload.size[0].max(1);
        let h = upload.size[1].max(1);
        let entry = match upload.offset {
            None => {
                let rgba = upload.rgba.clone();
                TextureEntry {
                    width: w,
                    height: h,
                    rgba,
                }
            }
            Some([ox, oy]) => {
                let entry = self
                    .entries
                    .entry(upload.id)
                    .or_insert_with(|| TextureEntry {
                        width: w,
                        height: h,
                        rgba: vec![0u8; (w as usize) * (h as usize) * 4],
                    });
                let pw = upload.size[0];
                let ph = upload.size[1];
                for row in 0..ph {
                    let dy = oy + row;
                    if dy >= entry.height {
                        continue;
                    }
                    for col in 0..pw {
                        let dx = ox + col;
                        if dx >= entry.width {
                            continue;
                        }
                        let src = (row as usize * pw as usize + col as usize) * 4;
                        let dst = (dy as usize * entry.width as usize + dx as usize) * 4;
                        entry.rgba[dst..dst + 4].copy_from_slice(&upload.rgba[src..src + 4]);
                    }
                }
                return;
            }
        };
        self.entries.insert(upload.id, entry);
    }

    /// 释放一张纹理。释放不存在的 id 是无害空操作。
    pub fn free(&mut self, id: TextureId) {
        self.entries.remove(&id);
    }

    /// 采样一张纹理；贴图不存在或尺寸为 0 返回 `None`。
    pub fn sample(&self, id: TextureId, u: f32, v: f32) -> Option<[u8; 4]> {
        self.entries.get(&id).map(|e| e.sample(u, v))
    }

    /// 取一张纹理本体（光栅器**每个网格解析一次**，不要每像素查哈希表）。
    pub(crate) fn entry(&self, id: TextureId) -> Option<&TextureEntry> {
        self.entries.get(&id)
    }

    /// 注册表内纹理数量（测试与排障用）。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload_full(id: TextureId, w: u32, h: u32, rgba: Vec<u8>) -> TextureUpload {
        TextureUpload {
            id,
            size: [w, h],
            offset: None,
            rgba,
        }
    }

    #[test]
    fn full_upload_then_sample_corners() {
        let mut reg = TextureRegistry::new();
        // 2×2：左上红、右上绿、左下蓝、右下白（预乘 = 原色）。
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let id = TextureId {
            user: false,
            value: 0,
        };
        reg.apply(&upload_full(id, 2, 2, rgba));

        assert_eq!(reg.sample(id, 0.0, 0.0), Some([255, 0, 0, 255]));
        assert_eq!(reg.sample(id, 1.0, 0.0), Some([0, 255, 0, 255]));
        assert_eq!(reg.sample(id, 0.0, 1.0), Some([0, 0, 255, 255]));
        assert_eq!(reg.sample(id, 1.0, 1.0), Some([255, 255, 255, 255]));
    }

    #[test]
    fn uv_outside_clamps_to_edge() {
        let mut reg = TextureRegistry::new();
        let rgba = vec![255, 0, 0, 255, 0, 255, 0, 255];
        let id = TextureId {
            user: true,
            value: 7,
        };
        reg.apply(&upload_full(id, 2, 1, rgba));

        // u < 0 / u > 1 都贴到左 / 右边缘，不回绕。
        assert_eq!(reg.sample(id, -0.5, 0.0), Some([255, 0, 0, 255]));
        assert_eq!(reg.sample(id, 1.5, 0.0), Some([0, 255, 0, 255]));
    }

    #[test]
    fn partial_update_writes_only_target_region() {
        let mut reg = TextureRegistry::new();
        let id = TextureId {
            user: false,
            value: 3,
        };
        // 先铺一张 2×2 全红。
        let base = vec![
            255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
        ];
        reg.apply(&upload_full(id, 2, 2, base));
        // 局部更新：在 (1,0) 写一个绿点。
        reg.apply(&TextureUpload {
            id,
            size: [1, 1],
            offset: Some([1, 0]),
            rgba: vec![0, 255, 0, 255],
        });
        assert_eq!(reg.sample(id, 1.0, 0.0), Some([0, 255, 0, 255]));
        // 其余三个点保持红。
        assert_eq!(reg.sample(id, 0.0, 0.0), Some([255, 0, 0, 255]));
        assert_eq!(reg.sample(id, 0.0, 1.0), Some([255, 0, 0, 255]));
        assert_eq!(reg.sample(id, 1.0, 1.0), Some([255, 0, 0, 255]));
    }

    #[test]
    fn free_removes_entry() {
        let mut reg = TextureRegistry::new();
        let id = TextureId {
            user: false,
            value: 1,
        };
        reg.apply(&upload_full(id, 1, 1, vec![1, 2, 3, 255]));
        assert_eq!(reg.len(), 1);
        reg.free(id);
        assert!(reg.is_empty());
        assert_eq!(reg.sample(id, 0.0, 0.0), None);
    }
}
