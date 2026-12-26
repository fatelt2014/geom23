//! 格式注册表与探测（契约 [`FormatRegistry`] 的实现体）。
//!
//! 注册表全家族只有这一份：剪贴板、拖放、命令行、插件都问它要扩展名 / MIME / 魔数。
//! 探测顺序固定为**魔数优先、扩展名兜底**（契约原文），两条都不中返回 `None`，
//! 不猜、不按文件名后缀硬塞。

use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::format::{FormatDescriptor, FormatDirection, FormatId, FormatRegistry};

/// 标准格式清单（16 种 `FormatId` 全在，顺序即 `ids()` 的返回顺序）。
///
/// 方向口径：家族格式（`geom23/*`）与 `.usda/.usdc/.usdz` 读写双向；图片能读能写
/// （JPG / PSD 的编解码实现还卡在 `geom23_image`，但方向上是双向）；导出专用格式
/// （FIGMA / SVG）只写；FBX 只读不写（`00_契约.md` §8：FBX 导入可行，导出不承诺）。
#[must_use]
pub fn default_descriptors() -> Vec<FormatDescriptor> {
    vec![
        FormatDescriptor {
            id: FormatId::PNG,
            extensions: &["png"],
            mime: "image/png",
            magic: &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::SVG,
            extensions: &["svg"],
            mime: "image/svg+xml",
            magic: b"<svg",
            direction: FormatDirection::Export,
        },
        FormatDescriptor {
            id: FormatId::JPG,
            extensions: &["jpg", "jpeg"],
            mime: "image/jpeg",
            magic: &[0xFF, 0xD8, 0xFF],
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::PSD,
            extensions: &["psd", "psb"],
            mime: "image/vnd.adobe.photoshop",
            magic: b"8BPS",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::USDA,
            extensions: &["usda"],
            mime: "usd/usda",
            magic: b"#usda ",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::USDC,
            extensions: &["usdc"],
            mime: "usd/usdc",
            magic: b"PXR-USDC",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::USDZ,
            extensions: &["usdz"],
            mime: "usd/usdz",
            magic: b"PK\x03\x04",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::OBJ,
            extensions: &["obj"],
            mime: "model/obj",
            magic: b"",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::FBX,
            extensions: &["fbx"],
            mime: "model/fbx",
            magic: b"Kaydara FBX Binary",
            direction: FormatDirection::Import,
        },
        FormatDescriptor {
            id: FormatId::GLTF,
            extensions: &["gltf"],
            mime: "model/gltf+json",
            magic: b"",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::GLB,
            extensions: &["glb"],
            mime: "model/gltf-binary",
            magic: b"glTF",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::LAYERS,
            extensions: &["g23layers"],
            mime: "geom23/layers",
            magic: b"G23LAYRS",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::SELECTION,
            extensions: &["g23sel"],
            mime: "geom23/selection",
            magic: b"G23SELEC",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::G23X,
            extensions: &["g23x"],
            mime: "geom23/g23x",
            magic: b"G23XPKG",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::TEXT,
            extensions: &["txt"],
            mime: "text/plain",
            magic: b"",
            direction: FormatDirection::Both,
        },
        FormatDescriptor {
            id: FormatId::FIGMA,
            extensions: &["fig"],
            mime: "application/vnd.figma",
            magic: b"fig-kiwi",
            direction: FormatDirection::Export,
        },
    ]
}

/// 格式注册表（按登记顺序保存描述）。
#[derive(Clone, Debug, Default)]
pub struct FormatTable {
    entries: Vec<FormatDescriptor>,
}

impl FormatTable {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 带标准格式清单的表。
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut table = Self::new();
        for descriptor in default_descriptors() {
            // 自带清单内部保证不冲突，这里失败即清单写错
            let _ = table.register(descriptor);
        }
        table
    }

    /// 按扩展名找格式（大小写不敏感，点可有可无）。
    #[must_use]
    pub fn by_extension(&self, extension: &str) -> Option<FormatId> {
        let wanted = extension.trim_start_matches('.').to_ascii_lowercase();
        self.entries
            .iter()
            .find(|descriptor| {
                descriptor
                    .extensions
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(&wanted))
            })
            .map(|descriptor| descriptor.id)
    }

    /// 从文件路径里取扩展名再查（路径不带扩展名时返回 `None`）。
    #[must_use]
    pub fn by_path(&self, path: &str) -> Option<FormatId> {
        let tail = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let (_, extension) = tail.rsplit_once('.')?;
        self.by_extension(extension)
    }

    /// 这个格式允许的方向。
    #[must_use]
    pub fn direction(&self, id: FormatId) -> Option<FormatDirection> {
        self.descriptor(id).map(|descriptor| descriptor.direction)
    }

    /// 这个格式能不能写。
    #[must_use]
    pub fn can_export(&self, id: FormatId) -> bool {
        matches!(
            self.direction(id),
            Some(FormatDirection::Export | FormatDirection::Both)
        )
    }

    /// 这个格式能不能读。
    #[must_use]
    pub fn can_import(&self, id: FormatId) -> bool {
        matches!(
            self.direction(id),
            Some(FormatDirection::Import | FormatDirection::Both)
        )
    }

    /// 魔数探测：返回第一个魔数匹配且非空的格式。
    #[must_use]
    pub fn probe_magic(&self, bytes: &[u8]) -> Option<FormatId> {
        self.entries
            .iter()
            .find(|descriptor| !descriptor.magic.is_empty() && bytes.starts_with(descriptor.magic))
            .map(|descriptor| descriptor.id)
    }
}

impl FormatRegistry for FormatTable {
    fn register(&mut self, descriptor: FormatDescriptor) -> Result<()> {
        if self.entries.iter().any(|known| known.id == descriptor.id) {
            return Err(ContractError::Unsupported(
                "format: duplicate FormatId registration",
            ));
        }
        for known in &self.entries {
            for extension in descriptor.extensions {
                if known
                    .extensions
                    .iter()
                    .any(|other| other.eq_ignore_ascii_case(extension))
                {
                    return Err(ContractError::Unsupported(
                        "format: extension already registered by another FormatId",
                    ));
                }
            }
        }
        self.entries.push(descriptor);
        Ok(())
    }

    fn descriptor(&self, id: FormatId) -> Option<&FormatDescriptor> {
        self.entries.iter().find(|descriptor| descriptor.id == id)
    }

    fn probe(&self, bytes: &[u8], extension: Option<&str>) -> Option<FormatId> {
        if let Some(id) = self.probe_magic(bytes) {
            return Some(id);
        }
        extension.and_then(|extension| self.by_extension(extension))
    }

    fn ids(&self) -> Vec<FormatId> {
        self.entries
            .iter()
            .map(|descriptor| descriptor.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> FormatTable {
        FormatTable::with_defaults()
    }

    #[test]
    fn defaults_cover_every_format_id_once() {
        let table = table();
        assert_eq!(table.ids().len(), default_descriptors().len());
        for id in [
            FormatId::PNG,
            FormatId::SVG,
            FormatId::JPG,
            FormatId::PSD,
            FormatId::USDA,
            FormatId::USDC,
            FormatId::USDZ,
            FormatId::OBJ,
            FormatId::FBX,
            FormatId::GLTF,
            FormatId::GLB,
            FormatId::LAYERS,
            FormatId::SELECTION,
            FormatId::G23X,
            FormatId::TEXT,
            FormatId::FIGMA,
        ] {
            assert!(table.descriptor(id).is_some(), "缺少格式 {id:?}");
        }
    }

    #[test]
    fn duplicate_id_and_extension_are_rejected() {
        let mut table = table();
        let png = table.descriptor(FormatId::PNG).copied().unwrap();
        assert!(matches!(
            table.register(png),
            Err(ContractError::Unsupported(_))
        ));
        let clash = FormatDescriptor {
            id: FormatId("test/clash"),
            extensions: &["PNG"],
            mime: "test/clash",
            magic: b"",
            direction: FormatDirection::Both,
        };
        assert!(matches!(
            table.register(clash),
            Err(ContractError::Unsupported(_))
        ));
    }

    #[test]
    fn probe_prefers_magic_over_extension() {
        let table = table();
        let png_bytes = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];
        assert_eq!(table.probe(&png_bytes, Some("jpg")), Some(FormatId::PNG));
        assert_eq!(
            table.probe(b"#usda 1.0\n", Some("txt")),
            Some(FormatId::USDA)
        );
    }

    #[test]
    fn probe_falls_back_to_extension_and_then_none() {
        let table = table();
        assert_eq!(table.probe(b"v 0 0 0\n", Some("obj")), Some(FormatId::OBJ));
        assert_eq!(table.probe(b"v 0 0 0\n", Some(".OBJ")), Some(FormatId::OBJ));
        assert_eq!(table.probe(b"v 0 0 0\n", None), None);
        assert_eq!(table.probe(b"v 0 0 0\n", Some("xyz")), None);
    }

    #[test]
    fn path_and_direction_helpers() {
        let table = table();
        assert_eq!(table.by_path("D:/a/b/scene.usda"), Some(FormatId::USDA));
        assert_eq!(table.by_path("C:\\a\\b\\photo.JPEG"), Some(FormatId::JPG));
        assert_eq!(table.by_path("noext"), None);
        assert!(table.can_export(FormatId::GLB));
        assert!(table.can_import(FormatId::GLB));
        assert!(table.can_import(FormatId::GLTF));
        assert!(!table.can_export(FormatId::FBX));
        assert!(table.can_import(FormatId::FBX));
    }
}
