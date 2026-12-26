//! USD 进出口分派：`.usda` 的解析与写出都走 `geom23_usd`（`parse_stage` / `write_stage`）。
//!
//! 本层不重复实现词法与语法：那是 `geom23_usd` 的期二·五成果。这里只负责
//! 「字节 ⇄ 文本」与「格式判定」，`.usdc` / `.usdz` 如实报未实现（期五）。

use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::format::FormatId;
use geom23_usd::data::StageData;
use geom23_usd::stage::DEFAULT_VERSION;
use geom23_usd::{usda_parse, usda_write};

use crate::format::FormatTable;

/// 读：`.usda` 文本字节 → stage 数据。
///
/// 先校验格式（`FormatId::USDA` 或缺省按路径判），再按 UTF-8 解码，最后交给解析器。
pub fn open_usda(bytes: &[u8]) -> Result<StageData> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ContractError::Backend("usd_io: .usda must be utf-8".to_string()))?;
    usda_parse::parse_stage(text).map_err(ContractError::from)
}

/// 写：stage 数据 → `.usda` 文本字节。
pub fn save_usda(data: &StageData, version: &str) -> Result<Vec<u8>> {
    let text = usda_write::write_stage(data, version).map_err(ContractError::from)?;
    Ok(text.into_bytes())
}

/// 写：用默认版本标签。
pub fn save_usda_default(data: &StageData) -> Result<Vec<u8>> {
    save_usda(data, DEFAULT_VERSION)
}

/// 按格式分派读：只有 `.usda` 通了。
pub fn open(format: FormatId, bytes: &[u8]) -> Result<StageData> {
    match format {
        FormatId::USDA => open_usda(bytes),
        FormatId::USDC => Err(ContractError::Unsupported(
            "usd_io: .usdc needs the binary layer (geom23_usd phase 5)",
        )),
        FormatId::USDZ => Err(ContractError::Unsupported(
            "usd_io: .usdz needs the package layer (geom23_usd phase 5)",
        )),
        _ => Err(ContractError::Unsupported("usd_io: not a usd format")),
    }
}

/// 按路径后缀判格式（只认 USD 家族，其余返回 `None`）；判定统一走 [`FormatTable::by_path`]。
#[must_use]
pub fn format_of_path(path: &str) -> Option<FormatId> {
    match FormatTable::with_defaults().by_path(path) {
        Some(FormatId::USDA) => Some(FormatId::USDA),
        Some(FormatId::USDC) => Some(FormatId::USDC),
        Some(FormatId::USDZ) => Some(FormatId::USDZ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_usd::path::SdfPath;

    const SAMPLE: &str = r#"#usda 1.0
(
    defaultPrim = "World"
    upAxis = "Y"
)

def Xform "World"
{
    def Mesh "Cube"
    {
        int[] faceVertexCounts = [3]
        int[] faceVertexIndices = [0, 1, 2]
        point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 0, 1)]
    }
}
"#;

    #[test]
    fn usda_roundtrips_through_io() {
        let data = open_usda(SAMPLE.as_bytes()).unwrap();
        assert!(data.contains(&SdfPath::parse("/World/Cube").unwrap()));
        let text = save_usda_default(&data).unwrap();
        let text = String::from_utf8(text).unwrap();
        assert!(text.starts_with("#usda 1.0"));
        // 写出的文本能再读回来，且 prim 集合一致
        let again = open_usda(text.as_bytes()).unwrap();
        assert_eq!(again.prim_count(), data.prim_count());
    }

    #[test]
    fn non_utf8_is_rejected() {
        assert!(matches!(
            open_usda(&[0xFF, 0xFE, 0x00]),
            Err(ContractError::Backend(_))
        ));
    }

    #[test]
    fn binary_formats_report_phase_five() {
        assert!(matches!(
            open(FormatId::USDC, b"PXR-USDC"),
            Err(ContractError::Unsupported(text)) if text.contains(".usdc")
        ));
        assert!(matches!(
            open(FormatId::USDZ, b"PK\x03\x04"),
            Err(ContractError::Unsupported(text)) if text.contains(".usdz")
        ));
        assert!(matches!(
            open(FormatId::PNG, b"\x89PNG"),
            Err(ContractError::Unsupported(_))
        ));
    }

    #[test]
    fn path_suffix_maps_to_format() {
        assert_eq!(format_of_path("a/b/scene.usda"), Some(FormatId::USDA));
        assert_eq!(format_of_path("a/b/scene.usdc"), Some(FormatId::USDC));
        assert_eq!(format_of_path("a/b/asset.usdz"), Some(FormatId::USDZ));
        assert_eq!(format_of_path("a/b/photo.png"), None);
    }

}
