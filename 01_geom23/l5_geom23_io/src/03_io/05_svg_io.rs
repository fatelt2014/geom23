//! SVG 进出口分派：格式判定走 [`FormatTable`]，字节由上层 `geom23_plot` / `geom23_svg` 生成，
//! 本层只校验注册表识别结果并经受控 [`FileSystem`] 落盘（不自己看后缀、不直接碰 `std::fs`）。

use std::path::Path;

use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::format::{FormatId, FormatRegistry};
use geom23_contracts::fs::FileSystem;

use crate::format::FormatTable;

/// 把上层生成的 SVG 文本经 [`FileSystem::write`] 落盘，返回写入字节数。
///
/// 文本必须被 [`FormatTable`] 认成 [`FormatId::SVG`]（魔数 `<svg` 或 `.svg` 扩展名兜底）；
/// 认不出按 `Unsupported` 拒绝，不静默写出。空文本允许写出 0 字节但不推荐。
pub fn write_svg<F: FileSystem + ?Sized>(
    fs: &mut F,
    path: &str,
    svg: &str,
) -> Result<usize> {
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str());
    if FormatTable::with_defaults().probe(svg.as_bytes(), extension) != Some(FormatId::SVG) {
        return Err(ContractError::Unsupported(
            "svg_io: 注册表未把目标内容识别为 SVG",
        ));
    }
    let bytes = svg.as_bytes();
    fs.write(path, bytes)?;
    Ok(bytes.len())
}
