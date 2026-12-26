//! 字体数据：一份字体文件 + 解析好的表，整形与轮廓都从它取（`文本.md` §4 `font`）。
//!
//! 为什么要有这一层：契约 `FontProvider` 只给 [`geom23_contracts::font::FaceId`] 与度量，
//! **没有一个出口能拿到字体字节**，所以 `text` 层自己持有一份已解析的字形数据，
//! 由平台侧把文件字节交进来（接线待契约补出口，见协作看板 `geom23_text` 小节）。
//!
//! 解析一次建好：`unitsPerEm`、`numGlyphs`、`cmap`、`hhea`/`hmtx`、`loca` 项宽。
//! 轮廓按需解析（每次查 `glyf`，不常驻全部字形）。
//!
//! 容器：单字体文件（TrueType / OTTO / `true`）与 **TTC 合集**（`ttcf`，如 Windows 的
//! `msyh.ttc` / `simsun.ttc`）都认；[`FontData::parse`] 取合集第 0 个面，
//! [`FontData::parse_face`] 按面序号挑。
//!
//! 没接通的部分（显式报错，不静默降级）：
//! - `CFF `（OTTO）轮廓：Type2 charstring 解释器未写；
//! - `GSUB` / `GPOS`：连字、字距、组合符号定位未做，`shape` 只做 `cmap` + `hmtx` 推进；
//! - 可变字体的 `fvar` / `gvar`：按默认实例（设计网格原值）处理。

use crate::error::Result;

use super::cmap::CharMap;
use super::glyf::{self, GlyphOutline};
use super::metrics::{self, HorizontalMetrics};
use super::sfnt::{SfntFont, SfntKind};

/// 一份已解析的字体。
#[derive(Clone, Debug)]
pub struct FontData {
    bytes: Vec<u8>,
    /// TTC 合集里的面序号（单字体文件恒为 0）。
    face_index: usize,
    units_per_em: u16,
    glyph_count: u16,
    char_map: CharMap,
    metrics: HorizontalMetrics,
    cff: bool,
}

impl FontData {
    /// 从字体文件字节建；结构不合规直接报错（不猜）。TTC 合集取第 0 个面。
    pub fn parse(bytes: Vec<u8>) -> Result<Self> {
        Self::parse_face(bytes, 0)
    }

    /// 从字体文件字节建，TTC 合集按 `face_index` 选面（0 起；单字体文件只接受 `0`）。
    pub fn parse_face(bytes: Vec<u8>, face_index: usize) -> Result<Self> {
        let (units_per_em, glyph_count, cff) = {
            let font = SfntFont::parse_collection(&bytes, face_index)?;
            (
                font.units_per_em()?,
                font.glyph_count()?,
                font.kind == SfntKind::OpenTypeCff,
            )
        };
        let (char_map, metrics) = {
            let font = SfntFont::parse_collection(&bytes, face_index)?;
            (super::cmap::parse(&font)?, metrics::parse(&font)?)
        };
        Ok(Self {
            bytes,
            face_index,
            units_per_em,
            glyph_count,
            char_map,
            metrics,
            cff,
        })
    }

    /// 这份字体在 TTC 合集里的面序号（单字体文件为 0）。
    pub fn face_index(&self) -> usize {
        self.face_index
    }

    /// TTC 合集的面数；单字体文件返回 `None`。
    pub fn collection_len(bytes: &[u8]) -> Option<usize> {
        SfntFont::collection_len(bytes)
    }

    /// 设计网格（em）单位数。
    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    /// 字形数量。
    pub fn glyph_count(&self) -> u16 {
        self.glyph_count
    }

    /// 是否是 CFF 轮廓（OTTO）。
    pub fn is_cff(&self) -> bool {
        self.cff
    }

    /// 字符映射表。
    pub fn char_map(&self) -> &CharMap {
        &self.char_map
    }

    /// 横向度量（原始设计网格单位）。
    pub fn horizontal_metrics(&self) -> &HorizontalMetrics {
        &self.metrics
    }

    /// 字符 → 字形编号；缺字返回 `None`。
    pub fn glyph_index(&self, ch: char) -> Option<u32> {
        self.char_map.glyph(ch)
    }

    /// 字号 `size`（pt）下某字形的推进量（pt）。
    pub fn advance(&self, glyph_id: u32, size: f64) -> f64 {
        f64::from(self.metrics.advance(glyph_id)) * self.scale(size)
    }

    /// 字号 `size`（pt）下的 `(ascender, descender, line_gap)`，单位 pt；
    /// `descender` 保持字体表里的符号（负值在基线以下）。
    pub fn scaled_metrics(&self, size: f64) -> (f64, f64, f64) {
        let scale = self.scale(size);
        (
            f64::from(self.metrics.ascender) * scale,
            f64::from(self.metrics.descender) * scale,
            f64::from(self.metrics.line_gap) * scale,
        )
    }

    /// 设计网格 → pt 的换算系数。
    pub fn scale(&self, size: f64) -> f64 {
        size / f64::from(self.units_per_em)
    }

    /// 某字形的轮廓点（设计网格，Y 向上）。
    pub fn outline(&self, glyph_id: u32) -> Result<GlyphOutline> {
        let font = SfntFont::parse_collection(&self.bytes, self.face_index)?;
        glyf::parse_outline(&font, glyph_id)
    }

    /// 原始字节（平台侧回写、缓存比对用）。
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::TextError;

    #[test]
    fn parses_units_glyphs_and_metrics() {
        let font = crate::tests_support::tiny_font();
        assert_eq!(font.units_per_em(), 100);
        assert_eq!(font.glyph_count(), 2);
        assert!(!font.is_cff());
        assert_eq!(font.glyph_index('A'), Some(1));
        assert_eq!(font.glyph_index('B'), None);
        // 10pt、unitsPerEm 100 → scale 0.1：前进量 60 → 6pt。
        assert!((font.advance(1, 10.0) - 6.0).abs() < 1e-9);
        let (ascent, descent, gap) = font.scaled_metrics(10.0);
        assert!((ascent - 8.0).abs() < 1e-9);
        assert!((descent + 2.0).abs() < 1e-9);
        assert!((gap - 0.0).abs() < 1e-9);
    }

    #[test]
    fn cff_container_reports_outline_unsupported() {
        let font =
            FontData::parse(crate::tests_support::tiny_cff_font_bytes()).expect("OTTO 可解析");
        assert!(font.is_cff());
        assert!(matches!(font.outline(1), Err(TextError::Unsupported(_))));
    }

    #[test]
    fn bad_bytes_are_rejected() {
        assert!(matches!(
            FontData::parse(vec![0u8; 4]),
            Err(TextError::Font(_))
        ));
    }

    /// 把一份单字体字节包成最小的 TTC 合集（1 个面；目录里表偏移改为绝对偏移）。
    fn wrap_ttc(font: &[u8]) -> Vec<u8> {
        let header_len = 16u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"ttcf");
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(&header_len.to_be_bytes());
        out.extend_from_slice(font);
        let dir = header_len as usize;
        let num_tables = u16::from_be_bytes([out[dir + 4], out[dir + 5]]) as usize;
        for index in 0..num_tables {
            let at = dir + 12 + index * 16 + 8;
            let offset = u32::from_be_bytes([out[at], out[at + 1], out[at + 2], out[at + 3]]);
            let abs = (offset + header_len).to_be_bytes();
            out[at..at + 4].copy_from_slice(&abs);
        }
        out
    }

    #[test]
    fn parses_first_face_of_ttc_collection() {
        let ttc = wrap_ttc(&crate::tests_support::tiny_font_bytes());
        assert_eq!(FontData::collection_len(&ttc), Some(1));
        let font = FontData::parse(ttc.clone()).expect("TTC 第 0 个面应能解析");
        assert_eq!(font.face_index(), 0);
        assert_eq!(font.glyph_index('A'), Some(1));
        assert_eq!(font.glyph_count(), 2);
        assert!(font.outline(1).is_ok(), "TTC 面里也能取到 glyf 轮廓");
        // 面序号越界要显式报错，不静默取第 0 个。
        assert!(matches!(
            FontData::parse_face(ttc, 1),
            Err(TextError::Font(_))
        ));
        // 单字体文件没有合集面数。
        assert_eq!(
            FontData::collection_len(&crate::tests_support::tiny_font_bytes()),
            None
        );
    }

    #[test]
    fn parses_real_windows_ttc_when_available() {
        let path = std::path::Path::new(r"C:\Windows\Fonts\msyh.ttc");
        if !path.exists() {
            return;
        }
        let bytes = std::fs::read(path).expect("读 msyh.ttc");
        assert!(FontData::collection_len(&bytes).is_some_and(|count| count >= 1));
        let font = FontData::parse(bytes).expect("msyh.ttc 应能解析");
        assert!(font.units_per_em() >= 256);
        assert!(font.glyph_count() > 1000);
        assert!(font.glyph_index('测').is_some());
        assert!(font.glyph_index('A').is_some());
        let (ascent, descent, _) = font.scaled_metrics(12.0);
        assert!(ascent > 0.0 && descent < 0.0);
        assert!(font.outline(1).is_ok());
    }
}
