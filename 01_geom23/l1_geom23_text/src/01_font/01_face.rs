//! 字体面：族 → 面匹配、面句柄（`文本.md` §4 `font`、§5 `FontFamily` / `FontFaceRef`）。
//!
//! 契约层 `font`（Stable）已经给出 [`FontFace`] / [`FaceId`] / [`FontMetrics`] /
//! [`FontProvider`] / [`FallbackChain`]，本模块只补两件契约里没有的事：
//! 「族内按字重 / 斜体挑最近的面」和「排版期用的面句柄」，不重复定义契约类型。

use geom23_contracts::font::{FaceId, FontFace};

/// 常规字重。
pub const WEIGHT_NORMAL: u16 = 400;
/// 粗体字重。
pub const WEIGHT_BOLD: u16 = 700;

/// 字体族：一个族名下的全部面（`文本.md` §5）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontFamily {
    /// 族名。
    pub name: String,
    /// 该族全部面。
    pub faces: Vec<FontFace>,
}

impl FontFamily {
    /// 建一个空族。
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            faces: Vec::new(),
        }
    }

    /// 追加一个面。
    pub fn push(&mut self, face: FontFace) {
        self.faces.push(face);
    }

    /// 族内按字重 / 斜体挑最近的面。
    pub fn nearest(&self, weight: u16, italic: bool) -> Option<&FontFace> {
        nearest_face(&self.faces, weight, italic)
    }
}

/// 在面表里挑最近的面：先保证斜体一致，不一致时退而求其次；
/// 同斜体下取字重差最小，差相同则**偏粗**（Adobe / CSS 的常用兜底口径）。
pub fn nearest_face(faces: &[FontFace], weight: u16, italic: bool) -> Option<&FontFace> {
    let pick = |italic: bool| {
        faces
            .iter()
            .filter(|face| face.italic == italic)
            .min_by_key(|face| (weight.abs_diff(face.weight), u16::MAX - face.weight))
    };
    pick(italic).or_else(|| pick(!italic))
}

/// 排版期使用的面句柄：只带排版要用到的编号与族名。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFaceRef {
    /// 契约层的面编号。
    pub face: FaceId,
    /// 族名（回退与缺字报告用）。
    pub family: String,
}

impl FontFaceRef {
    /// 由契约面描述构造。
    pub fn from_contract(face: &FontFace) -> Self {
        Self {
            face: face.face,
            family: face.family.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(weight: u16, italic: bool) -> FontFace {
        FontFace {
            family: "HarmonyOS Sans".into(),
            weight,
            italic,
            face: FaceId(weight as u32),
        }
    }

    #[test]
    fn picks_the_closest_weight() {
        let mut family = FontFamily::new("HarmonyOS Sans");
        family.push(face(300, false));
        family.push(face(700, false));
        let picked = family.nearest(600, false).unwrap();
        // 500 与 300/700 等距，按偏粗取 700
        assert_eq!(picked.weight, 700);
        assert_eq!(family.nearest(320, false).unwrap().weight, 300);
    }

    #[test]
    fn falls_back_when_no_italic_face() {
        let mut family = FontFamily::new("Only Regular");
        family.push(face(400, false));
        assert_eq!(family.nearest(400, true).unwrap().weight, 400);
        assert!(FontFamily::new("Empty").nearest(400, false).is_none());
    }

    #[test]
    fn face_ref_carries_id_and_family() {
        let reference = FontFaceRef::from_contract(&face(400, false));
        assert_eq!(reference.face, FaceId(400));
        assert_eq!(reference.family, "HarmonyOS Sans");
    }
}
