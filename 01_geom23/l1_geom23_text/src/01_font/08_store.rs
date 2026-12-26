//! 字体仓库：面编号 → 已解析字体（`文本.md` §4 `font`、§7.3 缺字回退的依据）。
//!
//! 存在的理由只有一个：**排版结果里只有 `FaceId`**，要把字形画出来就得有一个
//! 「面编号 → 字体数据」的查找处。契约 `FontProvider` 只给度量、不给字节，
//! 所以字节由平台侧读文件后交给 [`crate::fontdata::FontData`]，再进本仓库
//! （契约缺口见协作看板 `geom23_text` 小节）。
//!
//! 口径：`HashMap` 存（`FaceId` 只派生了 `Eq + Hash`，没有 `Ord`），
//! 对外遍历一律先排序，顺序才是稳定的；同一 `FaceId` 重复插入 **替换**（后者为准），
//! 因为字体文件换了要能换过来。

use std::collections::HashMap;

use geom23_contracts::font::{FaceId, FontFace};

use crate::error::{Result, TextError};
use crate::face::FontFaceRef;
use crate::fontdata::FontData;

/// 面编号 → 字体数据。
#[derive(Clone, Debug, Default)]
pub struct FontStore {
    fonts: HashMap<FaceId, FontData>,
}

impl FontStore {
    /// 空仓库。
    pub fn new() -> Self {
        Self::default()
    }

    /// 放一份字体；同一面编号覆盖旧的。
    pub fn insert(&mut self, face: FaceId, font: FontData) -> Option<FontData> {
        self.fonts.insert(face, font)
    }

    /// 按契约面描述放一份字体。
    pub fn insert_face(&mut self, face: &FontFace, font: FontData) -> Option<FontData> {
        self.insert(face.face, font)
    }

    /// 取字体；没有返回 `None`。
    pub fn get(&self, face: FaceId) -> Option<&FontData> {
        self.fonts.get(&face)
    }

    /// 取字体；没有就报「缺这个面的字体」（不静默画空）。
    pub fn require(&self, face: FaceId) -> Result<&FontData> {
        self.fonts
            .get(&face)
            .ok_or_else(|| TextError::Font(format!("字体仓库里没有面 {}", face.0)))
    }

    /// 按排版期的面句柄取字体。
    pub fn require_ref(&self, reference: &FontFaceRef) -> Result<&FontData> {
        self.require(reference.face)
    }

    /// 是否已有某个面。
    pub fn contains(&self, face: FaceId) -> bool {
        self.fonts.contains_key(&face)
    }

    /// 面数量。
    pub fn len(&self) -> usize {
        self.fonts.len()
    }

    /// 是否空。
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }

    /// 移除一个面。
    pub fn remove(&mut self, face: FaceId) -> Option<FontData> {
        self.fonts.remove(&face)
    }

    /// 已登记的面编号（按编号升序）。
    pub fn faces(&self) -> Vec<FaceId> {
        let mut faces: Vec<FaceId> = self.fonts.keys().copied().collect();
        faces.sort_by_key(|face| face.0);
        faces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u32) -> FaceId {
        FaceId(value)
    }

    #[test]
    fn insert_get_and_replace() {
        let mut store = FontStore::new();
        assert!(store.is_empty());
        store.insert(id(1), crate::tests_support::tiny_font());
        assert!(store.contains(id(1)));
        assert_eq!(store.len(), 1);
        // 再插一次是替换，不是累加。
        assert!(store
            .insert(id(1), crate::tests_support::tiny_font())
            .is_some());
        assert_eq!(store.len(), 1);
        assert_eq!(store.faces(), vec![id(1)]);
    }

    #[test]
    fn missing_face_reports_which_one() {
        let store = FontStore::new();
        match store.require(id(9)) {
            Err(TextError::Font(message)) => assert!(message.contains('9')),
            other => panic!("应为缺字体错误：{other:?}"),
        }
    }

    #[test]
    fn remove_drops_the_face() {
        let mut store = FontStore::new();
        store.insert(id(2), crate::tests_support::tiny_font());
        assert!(store.remove(id(2)).is_some());
        assert!(store.get(id(2)).is_none());
    }
}
