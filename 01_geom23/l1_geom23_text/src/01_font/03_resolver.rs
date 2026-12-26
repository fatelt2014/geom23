//! 字体解析器：把契约 [`FontProvider`] 包成排版侧的「一次取面 + 度量」
//! （`文本.md` §4 `font`、§6 第 2 步「为每段匹配字体」）。
//!
//! 分工（`00_doc/00_契约.md` §2.6 与 `font` 契约头注释）：枚举系统字体、挑面、
//! 按字号换算度量由 platform 实现 [`FontProvider`]；本 crate 只按
//! [`FallbackChain`] 取面，**不自己扫系统字体目录**。

use geom23_contracts::font::{FaceId, FallbackChain, FontMetrics, FontProvider};

use crate::error::{Result, TextError};
use crate::face::FontFaceRef;

/// 解析结果：面句柄 + 已按字号换算好的度量（逻辑单位）。
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedFace {
    /// 面句柄。
    pub reference: FontFaceRef,
    /// 度量，已按字号换算。
    pub metrics: FontMetrics,
}

/// 契约 [`FontProvider`] 的排版侧封装。
///
/// 只包一次取面流程，不做缓存：字形缓存、按字符串缓存度量是二期的事，
/// 且缓存的键要跟着 platform 的字体列表一起失效，放这里会分叉。
pub struct FontResolver<'a> {
    provider: &'a dyn FontProvider,
}

impl<'a> FontResolver<'a> {
    /// 用平台侧提供者构造。
    pub fn new(provider: &'a dyn FontProvider) -> Self {
        Self { provider }
    }

    /// 按回退链取面，并取回按 `size`（pt）换算的度量。
    pub fn resolve(
        &self,
        chain: &FallbackChain,
        weight: u16,
        italic: bool,
        size: f64,
    ) -> Result<ResolvedFace> {
        if !size.is_finite() || size <= 0.0 {
            return Err(TextError::invalid("字号必须是正的有限数"));
        }
        let face = self
            .provider
            .resolve(chain, weight, italic)
            .ok_or_else(|| TextError::MissingFace(chain.families.join(", ")))?;
        let description = self
            .provider
            .face(face)
            .ok_or_else(|| TextError::MissingFace(format!("面 {}", face.0)))?;
        let metrics = self.metrics(face, size)?;
        Ok(ResolvedFace {
            reference: FontFaceRef::from_contract(&description),
            metrics,
        })
    }

    /// 取某面的度量。
    pub fn metrics(&self, face: FaceId, size: f64) -> Result<FontMetrics> {
        if !size.is_finite() || size <= 0.0 {
            return Err(TextError::invalid("字号必须是正的有限数"));
        }
        self.provider
            .metrics(face, size as f32)
            .ok_or_else(|| TextError::Font(format!("面 {} 没有度量", face.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::font::FontFace;

    struct OnlyTestFace;

    impl FontProvider for OnlyTestFace {
        fn resolve(&self, chain: &FallbackChain, _weight: u16, _italic: bool) -> Option<FaceId> {
            if chain.families.iter().any(|name| name == "Test") {
                Some(FaceId(7))
            } else {
                None
            }
        }

        fn face(&self, face: FaceId) -> Option<FontFace> {
            if face == FaceId(7) {
                Some(FontFace {
                    family: "Test".into(),
                    weight: 400,
                    italic: false,
                    face,
                })
            } else {
                None
            }
        }

        fn metrics(&self, face: FaceId, size: f32) -> Option<FontMetrics> {
            if face == FaceId(7) {
                Some(FontMetrics {
                    ascent: size * 0.8,
                    descent: size * 0.2,
                    line_gap: 0.0,
                    units_per_em: 2048,
                })
            } else {
                None
            }
        }

        fn families(&self) -> Vec<String> {
            vec!["Test".into()]
        }
    }

    #[test]
    fn resolves_face_and_scales_metrics() {
        let provider = OnlyTestFace;
        let resolver = FontResolver::new(&provider);
        let resolved = resolver
            .resolve(&FallbackChain::single("Test"), 400, false, 10.0)
            .unwrap();
        assert_eq!(resolved.reference.family, "Test");
        assert!((resolved.metrics.ascent - 8.0).abs() < 1e-6);
        assert_eq!(resolved.metrics.units_per_em, 2048);
    }

    #[test]
    fn empty_chain_reports_missing_face() {
        let provider = OnlyTestFace;
        let resolver = FontResolver::new(&provider);
        assert!(matches!(
            resolver.resolve(&FallbackChain::default(), 400, false, 10.0),
            Err(TextError::MissingFace(_))
        ));
    }

    #[test]
    fn non_positive_size_is_rejected() {
        let provider = OnlyTestFace;
        let resolver = FontResolver::new(&provider);
        assert!(matches!(
            resolver.resolve(&FallbackChain::single("Test"), 400, false, 0.0),
            Err(TextError::Invalid(_))
        ));
    }
}
