// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**案例层的名字便利层**——`Obj::Cube` 这种说法 ↔ 场景里那个**号** 的翻译表。
//! 参数和返回：[`Names`]（名字 ↔ 号的对照表）与它上面的几个便利口
//!   （`model_of` / `mesh_of` / `center_of` / `pick_object`）。
//! 一般用法：`let (scene, names) = MiniScene::new();` 然后 `names.id(Obj::Cube)`；
//!   **核心路径不经过这里**，它拿的是 `ObjId`。
//! 用在案例：`demo_mini` 的测试、将来要「面板上写 cube 而不是 2」的地方。
//!
//! # 为什么单独成文件，而不是挂在 `MiniScene` 上
//!
//! `mod.rs` 的文件头写死了边界：场景只做「选什么 + 接进来 + 摊进 `Plan`」，对象表**只认号**。
//! 名字是**使用者**给东西起的称呼（测试里 `Obj::Cube` 比 `ObjId::from_raw(1)` 好读，
//! 日志里 `cube` 比 `2` 好读），不是场景真值的一部分：
//!
//! - 场景里养一张 `names` 表，等于让「一张表」知道自己被谁用、被用来干什么；
//!   加第三件东西时既要在对象表里加一行、又要在名字表里加一行，两处还能写岔。
//! - 换案例、换测试写法时，删掉这个文件不影响场景；反过来名字一旦住进场景，就再也删不掉了。
//!
//! # 为什么表里存**号**而不是「对象表第几行」
//!
//! 上一版存的是行号（`SLOTS: [(Obj, usize)]`），于是名字层依赖「对象表**存储顺序**」——
//! 一个纯粹是构造细节的东西。谁要是在 `parts` 里插一行，名字就整体错位，而且是静默的
//! （`cube` 指向平面，画面看起来只是「点得中却选错了」）。
//!
//! 现在表由 [`MiniScene::new`] **发号那一刻**一起造：`(Obj::Cube, cube_id)`。
//! 依赖的是号——号本来就是场景对外的稳定标识，插行、换序都不影响它。
//! 代价是 `new()` 要多返回一个 [`Names`]（构造时才知道号），但这正是「装配」该干的事。
//!
//! 判据（`00_doc/00_必读/11`）：**场景只认号，名字归调用方**。这条一旦破，
//! 「点得中但取不到名字」「换了个场景名字表没跟着换」这类错就会出现在核心路径上。

use geom23_3d::Mesh;
use geom23_core::math::{Mat4, Vec3};

use super::MiniScene;
use crate::select::ObjId;

/// 可点选的物体：最小场景就这两件（`21` 条 1：一切皆模型，平面也是模型）。
///
/// 它**不进对象表**（`super::Part` 不知道有这回事）：本枚举只是本案例给两件东西起的名字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obj {
    /// 那块地面平面。
    Plane,
    /// 那个立方体。
    Cube,
    /// 透明玻璃小球。
    GlassBall,
    /// 红色塑料小球。
    RedBall,
    /// 铜材质小球。
    CopperBall,
}

impl Obj {
    /// 打印 / 面板上用的名字。
    pub fn label(self) -> &'static str {
        match self {
            Obj::Plane => "plane",
            Obj::Cube => "cube",
            Obj::GlassBall => "glass ball",
            Obj::RedBall => "red ball",
            Obj::CopperBall => "copper ball",
        }
    }
}

/// **名字 ↔ 号**的对照表：只有这一处认名字，也只有这一处把名字翻成号。
///
/// 表由 [`MiniScene::new`] 在发号那一刻建好（`(名字, 号)` 由装配处给出），
/// 场景自己不持有它——场景只认号。
#[derive(Clone, Debug, Default)]
pub struct Names {
    pairs: Vec<(Obj, ObjId)>,
}

impl Names {
    /// 建表：`(名字, 号)` 由装配处（`MiniScene::new`）给，这里是唯一入口。
    pub fn of(pairs: impl IntoIterator<Item = (Obj, ObjId)>) -> Self {
        Self {
            pairs: pairs.into_iter().collect(),
        }
    }

    /// 名字 → 号。
    ///
    /// 查不到就是装配漏登记（表与对象表同一次构造，不该发生），所以 `expect` 报出来，
    /// 而不是让每个调用点各写一遍兜底。
    pub fn id(&self, obj: Obj) -> ObjId {
        match self.pairs.iter().find(|(name, _)| *name == obj) {
            Some((_, id)) => *id,
            None => panic!("名字表里没有 {:?}：`MiniScene::new` 漏登记", obj),
        }
    }

    /// 号 → 名字（不是本案例的号就 `None`）。
    pub fn obj_of(&self, id: ObjId) -> Option<Obj> {
        self.pairs
            .iter()
            .find(|(_, named)| *named == id)
            .map(|(obj, _)| *obj)
    }

    /// 表里有几个名字（对齐检查 / 面板读数用）。
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// 空表（还没登记任何名字）。
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// 这个物体的模型矩阵（摆在哪 / 怎么转）。真值在场景，这里只按名字转发。
    pub fn model_of(&self, scene: &MiniScene, obj: Obj) -> Option<Mat4> {
        scene.model_of(self.id(obj))
    }

    /// 这个物体的网格（拾取要它）。
    pub fn mesh_of<'a>(&self, scene: &'a MiniScene, obj: Obj) -> Option<&'a Mesh> {
        scene.mesh_of(self.id(obj))
    }

    /// 这个物体在世界里的包围盒中心：把手原点就摆这儿。
    pub fn center_of(&self, scene: &MiniScene, obj: Obj) -> Option<Vec3> {
        scene.center_of(self.id(obj))
    }

    /// 屏幕点选（说名字的那一版）：命中的是哪件东西，空白处 `None`。
    ///
    /// 求交不在这里：先问 [`MiniScene::pick_id`] 要号，再翻成名字。
    /// 核心路径用 `pick_id`（给号），这条只给「面板 / 日志要说人话」的地方。
    pub fn pick_object(
        &self,
        scene: &MiniScene,
        cursor_px: (f32, f32),
        viewport_px: (u32, u32),
        aspect: f32,
    ) -> Option<Obj> {
        self.obj_of(scene.pick_id(cursor_px, viewport_px, aspect)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两件东西拿到两个不同的号，且名字换得回来。
    #[test]
    fn every_name_resolves_to_a_distinct_id() {
        let (scene, names) = MiniScene::new();
        assert_eq!(names.len(), scene.parts_len(), "名字表与对象表同一次构造，行数该一致");
        let plane = names.id(Obj::Plane);
        let cube = names.id(Obj::Cube);
        assert_ne!(plane, cube, "两件东西两个号");
        assert_eq!(names.obj_of(plane), Some(Obj::Plane));
        assert_eq!(names.obj_of(cube), Some(Obj::Cube));
        assert!(names.obj_of(ObjId::from_raw(99)).is_none(), "不认识的号给 None");
    }

    /// 便利口与场景说的是同一件事（场景那侧只认号）。
    #[test]
    fn convenience_getters_forward_to_the_scene() {
        let (scene, names) = MiniScene::new();
        let cube = names.id(Obj::Cube);
        assert_eq!(names.model_of(&scene, Obj::Cube), scene.model_of(cube));
        assert_eq!(names.center_of(&scene, Obj::Cube), scene.center_of(cube));
        assert!(names
            .mesh_of(&scene, Obj::Plane)
            .map(|m| m.triangle_count() > 0)
            .unwrap_or(false));
        assert_eq!(Obj::Cube.label(), "cube");
    }
}
