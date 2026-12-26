//! 组合期要用到的外部资源（`2d场景.md` §5 / §8 第 2、3 步的数据供给）。
//!
//! 显示树只存**引用**（`MaskRef` / [`crate::node::LayerStyleRef`] / 节点号），
//! 蒙版像素、样式参数、调整参数都由调用方（document / layers / 案例侧）放在这里，
//! 组合时按引用查。这样 §9 的缓存才能只按「节点版本」失效，
//! 不必因为「蒙版换了个像素」把整棵树重新算一遍——换像素时调用方 [`crate::scene::Scene::touch`]。
//!
//! 缺资源的口径：**显式报错**，不猜默认值（缺蒙版就报缺蒙版，不当作无蒙版）。

use std::collections::BTreeMap;
use std::sync::Arc;

use geom23_contracts::base::Color4;
use geom23_contracts::layer::MaskRef;
use geom23_image::adjust::{BlackWhite, ColorBalance, GradientMap, HslAdjust, Threshold};
use geom23_image::buffer::ImageBuffer;
use geom23_image::effect::LayerEffect;
use geom23_image::mask::LayerMask;
use geom23_image::tone::{Levels, ToneCurve};
use geom23_text::store::FontStore;

use crate::content::AdjustmentKind;
use crate::error::{Result, SceneError};
use crate::id::NodeId;
use crate::node::LayerStyleRef;

/// 调整图层的参数（`2d场景.md` §5 `Content::Adjustment` 的具体参数）。
///
/// 种类由节点的 [`AdjustmentKind`] 决定，参数在这里；两者不一致时按种类报错，
/// 免得「曲线参数套到色阶上」这种错配被悄悄画出来。
#[derive(Clone, Debug, PartialEq)]
pub enum AdjustmentParams {
    /// 曲线。
    Curves(ToneCurve),
    /// 色阶。
    Levels(Levels),
    /// 色相 / 饱和度 / 明度。
    HueSaturation(HslAdjust),
    /// 阈值。
    Threshold(Threshold),
    /// 色彩平衡（`image` 侧待三期，求值会显式 `Unsupported`）。
    ColorBalance(ColorBalance),
    /// 黑白（同上）。
    BlackAndWhite(BlackWhite),
    /// 渐变映射（同上）。
    GradientMap(GradientMap),
}

impl AdjustmentParams {
    /// 该参数对应的种类。
    pub fn kind(&self) -> AdjustmentKind {
        match self {
            Self::Curves(_) => AdjustmentKind::Curves,
            Self::Levels(_) => AdjustmentKind::Levels,
            Self::HueSaturation(_) => AdjustmentKind::HueSaturation,
            Self::Threshold(_) => AdjustmentKind::Threshold,
            Self::ColorBalance(_) => AdjustmentKind::ColorBalance,
            Self::BlackAndWhite(_) => AdjustmentKind::BlackAndWhite,
            Self::GradientMap(_) => AdjustmentKind::GradientMap,
        }
    }

    /// 对一块缓冲就地求值（alpha 由 `image::adjust` 自己保证不动）。
    pub fn apply(&self, buffer: &mut ImageBuffer) -> Result<()> {
        match self {
            Self::Curves(curve) => curve.apply(buffer)?,
            Self::Levels(levels) => levels.apply(buffer)?,
            Self::HueSaturation(adjust) => adjust.apply(buffer)?,
            Self::Threshold(threshold) => threshold.apply(buffer)?,
            Self::ColorBalance(balance) => balance.apply(buffer)?,
            Self::BlackAndWhite(mono) => mono.apply(buffer)?,
            Self::GradientMap(map) => map.apply(buffer)?,
        }
        Ok(())
    }
}

/// 组合期的资源表：蒙版、图层样式、调整参数、文字层要的字体与颜色。
#[derive(Clone, Debug, Default)]
pub struct SceneResources {
    masks: BTreeMap<u64, LayerMask>,
    styles: BTreeMap<u64, Vec<LayerEffect>>,
    adjustments: BTreeMap<NodeId, AdjustmentParams>,
    fonts: Option<Arc<FontStore>>,
    text_colors: BTreeMap<NodeId, Color4>,
}

impl SceneResources {
    /// 空资源表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 放一块蒙版。
    pub fn insert_mask(&mut self, reference: MaskRef, mask: LayerMask) {
        self.masks.insert(reference.0, mask);
    }

    /// 放一份图层样式（列表顺序即叠加顺序）。
    pub fn insert_style(&mut self, reference: LayerStyleRef, effects: Vec<LayerEffect>) {
        self.styles.insert(reference.0, effects);
    }

    /// 放一份调整参数（按节点号，一个节点一份）。
    pub fn insert_adjustment(&mut self, node: NodeId, params: AdjustmentParams) {
        self.adjustments.insert(node, params);
    }

    /// 放字体仓库（文字层取字形轮廓要用；多节点共享一份）。
    pub fn set_fonts(&mut self, fonts: Arc<FontStore>) {
        self.fonts = Some(fonts);
    }

    /// 放文字层颜色（一层一种纯色；契约无 `paint`，见 `lib.rs` 交接提醒第 2 条）。
    pub fn insert_text_color(&mut self, node: NodeId, color: Color4) {
        self.text_colors.insert(node, color);
    }

    /// 查字体仓库。
    pub fn fonts(&self) -> Option<&FontStore> {
        self.fonts.as_deref()
    }

    /// 查文字层颜色。
    pub fn text_color(&self, node: NodeId) -> Option<Color4> {
        self.text_colors.get(&node).copied()
    }

    /// 必需字体仓库：缺了报错（不画空白）。
    pub fn require_fonts(&self) -> Result<&FontStore> {
        self.fonts().ok_or(SceneError::MissingResource(
            "字体仓库（SceneResources::set_fonts）",
        ))
    }

    /// 必需文字层颜色：缺了报错（不猜黑白）。
    pub fn require_text_color(&self, node: NodeId) -> Result<Color4> {
        self.text_color(node).ok_or(SceneError::MissingResource(
            "文字层颜色（insert_text_color）",
        ))
    }

    /// 查蒙版。
    pub fn mask(&self, reference: MaskRef) -> Option<&LayerMask> {
        self.masks.get(&reference.0)
    }

    /// 查样式。
    pub fn style(&self, reference: LayerStyleRef) -> Option<&[LayerEffect]> {
        self.styles.get(&reference.0).map(Vec::as_slice)
    }

    /// 查调整参数。
    pub fn adjustment(&self, node: NodeId) -> Option<&AdjustmentParams> {
        self.adjustments.get(&node)
    }

    /// 必需蒙版：缺了报错（不当作「无蒙版」）。
    pub fn require_mask(&self, reference: MaskRef) -> Result<&LayerMask> {
        self.mask(reference)
            .ok_or(SceneError::MissingResource("蒙版"))
    }

    /// 必需样式：缺了报错。
    pub fn require_style(&self, reference: LayerStyleRef) -> Result<&[LayerEffect]> {
        self.style(reference)
            .ok_or(SceneError::MissingResource("图层样式"))
    }

    /// 必需调整参数：缺了或种类对不上都报错。
    pub fn require_adjustment(
        &self,
        node: NodeId,
        kind: AdjustmentKind,
    ) -> Result<&AdjustmentParams> {
        let params = self
            .adjustment(node)
            .ok_or(SceneError::MissingResource("调整图层参数"))?;
        if params.kind() != kind {
            return Err(SceneError::Invalid(
                "调整图层的种类与参数不一致（曲线参数套到色阶上之类）",
            ));
        }
        Ok(params)
    }

    /// 蒙版数量。
    pub fn mask_count(&self) -> usize {
        self.masks.len()
    }

    /// 样式数量。
    pub fn style_count(&self) -> usize {
        self.styles.len()
    }

    /// 调整参数数量。
    pub fn adjustment_count(&self) -> usize {
        self.adjustments.len()
    }

    /// 文字层颜色数量。
    pub fn text_color_count(&self) -> usize {
        self.text_colors.len()
    }

    /// 是否已有字体仓库。
    pub fn has_fonts(&self) -> bool {
        self.fonts.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Extent2D;
    use geom23_image::buffer::ImageDesc;
    use geom23_image::layout::ChannelLayout;
    use geom23_image::mode::BitDepth;
    use geom23_image::tone::CurvePoint;

    fn gray_mask() -> LayerMask {
        LayerMask::new(ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        )))
    }

    #[test]
    fn masks_and_styles_are_looked_up_by_reference() {
        let mut resources = SceneResources::new();
        resources.insert_mask(MaskRef(3), gray_mask());
        resources.insert_style(
            LayerStyleRef::new(2),
            vec![LayerEffect::ColorOverlay(
                geom23_image::effect::ColorOverlay::default(),
            )],
        );
        assert!(resources.require_mask(MaskRef(3)).is_ok());
        assert!(resources.require_style(LayerStyleRef::new(2)).is_ok());
        assert!(matches!(
            resources.require_mask(MaskRef(4)),
            Err(SceneError::MissingResource(_))
        ));
        assert_eq!(resources.mask_count(), 1);
        assert_eq!(resources.style_count(), 1);
    }

    #[test]
    fn adjustment_kind_must_match_params() {
        let mut resources = SceneResources::new();
        resources.insert_adjustment(
            NodeId(5),
            AdjustmentParams::Curves(
                ToneCurve::from_points(vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 0.5)])
                    .expect("单调"),
            ),
        );
        assert!(resources
            .require_adjustment(NodeId(5), AdjustmentKind::Curves)
            .is_ok());
        assert!(matches!(
            resources.require_adjustment(NodeId(5), AdjustmentKind::Levels),
            Err(SceneError::Invalid(_))
        ));
        assert!(matches!(
            resources.require_adjustment(NodeId(6), AdjustmentKind::Curves),
            Err(SceneError::MissingResource(_))
        ));
    }

    #[test]
    fn curve_params_apply_to_pixels() {
        let mut buffer = ImageBuffer::filled(
            ImageDesc::new(
                Extent2D {
                    width: 1,
                    height: 1,
                },
                ChannelLayout::Rgba,
                BitDepth::F32,
            ),
            0.5,
        );
        let params = AdjustmentParams::Curves(
            ToneCurve::from_points(vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(1.0, 1.0)])
                .expect("单调"),
        );
        params.apply(&mut buffer).expect("恒等曲线");
        assert!((buffer.pixel(0, 0).expect("像素")[0] - 0.5).abs() < 1e-6);
    }
}
