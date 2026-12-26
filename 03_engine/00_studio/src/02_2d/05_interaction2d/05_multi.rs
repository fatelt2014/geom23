// 代码风格鸿蒙化
// USD 未涉及：二维多选 / 框选 / 编组，只认二维画布、包围盒与指针。
//! 是什么：二维多选集合 [`SelectionSet`]（Shift 加选、成组移动 / 拉伸）、框选 [`marquee_hits`]
//!   与编组表 [`GroupTable`]（Ctrl+G 成组 / 点击成员选中整组），补 V2 `02_engine/2d` 未迁的多选能力。
//! 参数和返回：`SelectionSet::{new, from_canvas, push, len, is_empty, contains, members, set_frame,
//!   set_world_per_pixel, bounds, active, handle_at, press, press_move, drag, release, draw}`；
//!   `marquee_hits(canvas, frame, rect) -> Vec<ItemId>`；`GroupTable::{group, ungroup, expand, clear}`。
//! 一般用法：单击得到单选集合；Shift + 单击 [`SelectionSet::push`] 加选；空处拖出框选矩形
//!   [`marquee_hits`] 收集成员；多成员时包围框取并集，拖动整组平移 / 绕组框锚点逐轴缩放。

use geom23_contracts::base::Rect2D;
use geom23_contracts::space::AffineTransform;

use crate::canvas::Canvas;
use crate::interaction2d::handle::{self, Handle};
use crate::interaction2d::selection::{self, Selection};
use crate::interaction2d::style;
use crate::shape::Shape;
use crate::style::Vec2;

/// 二维图形定位（层号 + 该层下标）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemId {
    /// 图层号。
    pub layer: u8,
    /// 该层内的图形下标。
    pub index: usize,
}

/// 多选集合中的一个成员。
#[derive(Clone, Debug)]
pub struct Member {
    /// 定位。
    pub id: ItemId,
    /// 单个图形的选中态。
    pub selection: Selection,
}

/// 组拖动快照：按下的把手、起始世界框、各成员起始图形。
#[derive(Clone, Debug)]
struct GroupGrab {
    handle: Handle,
    press: Vec2,
    frame: Rect2D,
    origins: Vec<Shape>,
    world_per_px: f64,
    engaged: bool,
}

/// 二维多选集合：1 个成员时行为与 [`Selection`] 完全一致；多个成员时按并集包围框成组移动 / 拉伸。
#[derive(Clone, Debug, Default)]
pub struct SelectionSet {
    members: Vec<Member>,
    grab: Option<GroupGrab>,
}

impl SelectionSet {
    /// 空集合。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 用画布上的若干图形建立选中集合（不存在的定位跳过）。
    #[must_use]
    pub fn from_canvas(canvas: &Canvas, ids: &[ItemId], frame: f64, world_per_px: f64) -> Self {
        let mut set = Self::new();
        for id in ids {
            if let Some(shape) = canvas.shape(id.layer, id.index) {
                let mut selection = Selection::new(shape.clone());
                selection.set_frame(frame);
                selection.set_world_per_pixel(world_per_px);
                set.members.push(Member { id: *id, selection });
            }
        }
        set
    }

    /// 加入一个图形（已含则跳过）；返回是否新加入。
    pub fn push(&mut self, canvas: &Canvas, id: ItemId, frame: f64, world_per_px: f64) -> bool {
        if self.contains(id) {
            return false;
        }
        let Some(shape) = canvas.shape(id.layer, id.index) else {
            return false;
        };
        let mut selection = Selection::new(shape.clone());
        selection.set_frame(frame);
        selection.set_world_per_pixel(world_per_px);
        self.members.push(Member { id, selection });
        true
    }

    /// 成员数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// 是否包含某图形。
    #[must_use]
    pub fn contains(&self, id: ItemId) -> bool {
        self.members.iter().any(|member| member.id == id)
    }

    /// 全部成员（顺序即加入顺序）。
    #[must_use]
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// 每个成员的最新图形（供回写画布）。
    #[must_use]
    pub fn shapes(&self) -> Vec<(ItemId, Shape)> {
        self.members
            .iter()
            .map(|member| (member.id, member.selection.shape().clone()))
            .collect()
    }

    /// 同步当前帧。
    pub fn set_frame(&mut self, frame: f64) {
        for member in &mut self.members {
            member.selection.set_frame(frame);
        }
    }

    /// 同步「一像素折多少世界单位」。
    pub fn set_world_per_pixel(&mut self, world_per_px: f64) {
        for member in &mut self.members {
            member.selection.set_world_per_pixel(world_per_px);
        }
    }

    /// 选中集合的并集包围框（世界坐标）。
    #[must_use]
    pub fn bounds(&self) -> Option<Rect2D> {
        let mut union: Option<Rect2D> = None;
        for member in &self.members {
            if let Some(frame) = member.selection.bounds() {
                union = Some(match union {
                    None => frame,
                    Some(outer) => union_rect(outer, frame),
                });
            }
        }
        union
    }

    /// 这一刻正按着哪个把手。
    #[must_use]
    pub fn active(&self) -> Option<Handle> {
        self.grab.as_ref().map(|grab| grab.handle)
    }

    /// 指针压在哪：单个成员交给 [`Selection::handle_at`]；多成员按并集框拾取。
    #[must_use]
    pub fn handle_at(&self, pointer: Vec2) -> Option<Handle> {
        if self.members.len() == 1 {
            return self.members[0].selection.handle_at(pointer);
        }
        let frame = self.bounds()?;
        let radius = style::PICK_RADIUS * self.members.first()?.selection.world_per_pixel();
        handle::pick(frame, pointer.to_point(), radius)
    }

    /// 按下：命中把手或框内就抓住并拍起始快照。
    pub fn press(&mut self, pointer: Vec2) -> Option<Handle> {
        if self.members.len() == 1 {
            return self.members[0].selection.press(pointer);
        }
        let frame = self.bounds()?;
        let wpp = self.members.first()?.selection.world_per_pixel();
        let picked = handle::pick(frame, pointer.to_point(), style::PICK_RADIUS * wpp)?;
        self.grab = Some(GroupGrab {
            handle: picked,
            press: pointer,
            frame,
            origins: self
                .members
                .iter()
                .map(|member| member.selection.shape().clone())
                .collect(),
            world_per_px: wpp,
            engaged: false,
        });
        Some(picked)
    }

    /// 只按「移动」开始拖（刚选中的图形 / 组一律先移动）。
    pub fn press_move(&mut self, pointer: Vec2) -> bool {
        if self.members.len() == 1 {
            return self.members[0].selection.press_move(pointer);
        }
        let Some(frame) = self.bounds() else {
            return false;
        };
        if !handle::inside(frame, pointer.to_point()) {
            return false;
        }
        let Some(wpp) = self.members.first().map(|m| m.selection.world_per_pixel()) else {
            return false;
        };
        self.grab = Some(GroupGrab {
            handle: Handle::Move,
            press: pointer,
            frame,
            origins: self
                .members
                .iter()
                .map(|member| member.selection.shape().clone())
                .collect(),
            world_per_px: wpp,
            engaged: false,
        });
        true
    }

    /// 拖动到 `pointer`（世界坐标）：返回本次真的改了的成员图形（空 = 没改）。
    pub fn drag(&mut self, pointer: Vec2) -> Vec<(ItemId, Shape)> {
        if self.members.len() == 1 {
            if self.members[0].selection.drag(pointer) {
                return vec![self.members[0].shapes_one().expect("单个成员选中态有图形")];
            }
            return Vec::new();
        }
        if let Some(grab) = self.grab.as_mut() {
            if !grab.engaged {
                let limit = style::DRAG_THRESHOLD * grab.world_per_px;
                if pointer.distance(grab.press) < limit {
                    return Vec::new();
                }
                grab.engaged = true;
            }
        }
        let Some(grab) = self.grab.as_ref() else {
            return Vec::new();
        };
        let mut edited = Vec::with_capacity(self.members.len());
        if grab.handle == Handle::Move {
            let dx = pointer.x - grab.press.x;
            let dy = pointer.y - grab.press.y;
            for (member, origin) in self.members.iter_mut().zip(&grab.origins) {
                let mut shape = origin.clone();
                shape.geometry = selection::translate_geometry(&origin.geometry, dx, dy);
                member.selection.adopt(shape.clone());
                edited.push((member.id, shape));
            }
            return edited;
        }
        let Some(resize) = handle::resize(
            grab.handle,
            grab.frame,
            grab.press.to_point(),
            pointer.to_point(),
        ) else {
            return Vec::new();
        };
        let scale_about =
            geom23_scene2d::transform::scale_about(resize.anchor, resize.sx, resize.sy);
        for (member, origin) in self.members.iter_mut().zip(&grab.origins) {
            let mut shape = origin.clone();
            let base = shape.transform.unwrap_or(AffineTransform::IDENTITY);
            shape.transform = Some(multiply(&base, &scale_about));
            member.selection.adopt(shape.clone());
            edited.push((member.id, shape));
        }
        edited
    }

    /// 松开：结束这次拖动。
    pub fn release(&mut self) {
        self.grab = None;
        for member in &mut self.members {
            member.selection.release();
        }
    }

    /// 把选中叠加层叠到像素目标上：单成员交给 [`Selection::draw`]；多成员画并集蓝框 + 8 把手。
    pub fn draw(&self, target: &mut geom23_image::buffer::ImageBuffer, view: &AffineTransform) {
        if self.members.len() == 1 {
            self.members[0].selection.draw(target, view);
            return;
        }
        if let Some(frame) = self.bounds() {
            selection::draw_bounds(target, frame, view);
        }
    }
}

impl Member {
    /// 单成员快捷取图形。
    fn shapes_one(&self) -> Option<(ItemId, Shape)> {
        Some((self.id, self.selection.shape().clone()))
    }
}

/// 世界矩形并集：公式归 `geom23_math::vec2::union_rect`（全仓一份）。
#[must_use]
pub fn union_rect(a: Rect2D, b: Rect2D) -> Rect2D {
    geom23_math::vec2::union_rect(Some(a), b)
}

/// 两个世界点规范化成矩形（框选橡皮筋）：公式归 `geom23_math::vec2::rect_of`。
#[must_use]
pub fn rect_from_points(a: Vec2, b: Vec2) -> Rect2D {
    geom23_math::vec2::rect_of(a.to_point(), b.to_point())
}

/// 框选：返回包围框中心落在 `rect` 内的全部图形（层号升序、层内下标升序）。
#[must_use]
pub fn marquee_hits(canvas: &Canvas, frame: f64, rect: Rect2D) -> Vec<ItemId> {
    let mut hits = Vec::new();
    for (&layer, shapes) in canvas.layers() {
        for (index, shape) in shapes.iter().enumerate() {
            let Some(bounds) = crate::interaction2d::hit::shape_bounds(shape, frame) else {
                continue;
            };
            let cx = bounds.x + bounds.width * 0.5;
            let cy = bounds.y + bounds.height * 0.5;
            if cx >= rect.x
                && cx <= rect.x + rect.width
                && cy >= rect.y
                && cy <= rect.y + rect.height
            {
                hits.push(ItemId { layer, index });
            }
        }
    }
    hits
}

/// 编组表：把当前多选成员记成一组；之后点击任一成员即可选中整组。
#[derive(Clone, Debug, Default)]
pub struct GroupTable {
    groups: Vec<Vec<ItemId>>,
}

impl GroupTable {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 把 `items` 编成一组（少于 2 个成员不建组）；若成员已在旧组里会先从旧组移出。
    /// 返回新组号；未成组返回 `None`。
    pub fn group(&mut self, items: &[ItemId]) -> Option<usize> {
        if items.len() < 2 {
            return None;
        }
        for group in &mut self.groups {
            group.retain(|id| !items.contains(id));
        }
        self.groups.retain(|group| group.len() >= 2);
        self.groups.push(items.to_vec());
        Some(self.groups.len() - 1)
    }

    /// 解散包含 `id` 的组；返回被解散的成员列表（没有组则 `None`）。
    pub fn ungroup(&mut self, id: ItemId) -> Option<Vec<ItemId>> {
        let position = self.groups.iter().position(|group| group.contains(&id))?;
        Some(self.groups.remove(position))
    }

    /// 点中 `id` 时应当选中的全部成员：属于某组则返回整组，否则只有它自己。
    #[must_use]
    pub fn expand(&self, id: ItemId) -> Vec<ItemId> {
        for group in &self.groups {
            if group.contains(&id) {
                return group.clone();
            }
        }
        vec![id]
    }

    /// 组数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.groups.len()
    }

    /// 是否没有组。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.groups.clear();
    }
}

/// 组合仿射：先 `a` 后 `b`。
#[must_use]
fn multiply(a: &AffineTransform, b: &AffineTransform) -> AffineTransform {
    geom23_scene2d::transform::multiply(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_shape(x: f64, y: f64) -> Shape {
        crate::shape::Shapes.rect(
            x,
            y,
            10.0,
            10.0,
            0.0,
            crate::style::Stroke::new(1.0),
            crate::style::Paint::from_hex(0xFFFFFF),
        )
    }

    #[test]
    fn group_move_and_scale_edit_every_member() {
        let mut canvas = Canvas::new(100, 100);
        crate::canvas::draw(&mut canvas, &rect_shape(0.0, 0.0), 1);
        crate::canvas::draw(&mut canvas, &rect_shape(30.0, 0.0), 1);
        let ids = [ItemId { layer: 1, index: 0 }, ItemId { layer: 1, index: 1 }];
        let mut set = SelectionSet::from_canvas(&canvas, &ids, 0.0, 1.0);
        assert_eq!(set.len(), 2);
        let union = set.bounds().expect("并集框");
        assert!(
            union.width >= 40.0 && union.width <= 60.0,
            "并集宽 {}",
            union.width
        );
        assert!(set.press_move(Vec2::new(5.0, 5.0)));
        let edited = set.drag(Vec2::new(15.0, 25.0));
        assert_eq!(edited.len(), 2);
        assert!(
            matches!(edited[0].1.geometry, crate::shape::Geometry::Rect { x, y, .. } if (x - 10.0).abs() < 1e-6 && (y - 20.0).abs() < 1e-6)
        );
        set.release();
        // 组框右下角拉到「锚点 + 2 倍框宽高」→ sx=2, sy=2，锚点在原组框左上角。
        let frame = set.bounds().expect("移动后的并集框");
        let corner = Vec2::new(frame.x + frame.width, frame.y + frame.height);
        let target = Vec2::new(frame.x + frame.width * 2.0, frame.y + frame.height * 2.0);
        assert_eq!(set.handle_at(corner), Some(Handle::Se));
        assert_eq!(set.press(corner), Some(Handle::Se));
        let edited = set.drag(target);
        assert_eq!(edited.len(), 2);
        let shape = &edited[0].1;
        let base = shape.transform.expect("组缩放折进图形仿射");
        let anchor = geom23_contracts::base::Point2D {
            x: frame.x,
            y: frame.y,
        };
        let mapped = base.apply(anchor);
        assert!((mapped.x - frame.x).abs() < 1e-6 && (mapped.y - frame.y).abs() < 1e-6);
        let probe = geom23_contracts::base::Point2D {
            x: frame.x + 12.0,
            y: frame.y + 14.0,
        };
        let mapped = base.apply(probe);
        assert!(
            (mapped.x - (frame.x + 24.0)).abs() < 1e-6
                && (mapped.y - (frame.y + 28.0)).abs() < 1e-6
        );
    }

    #[test]
    fn marquee_and_groups_select_expand_and_ungroup() {
        let mut canvas = Canvas::new(100, 100);
        crate::canvas::draw(&mut canvas, &rect_shape(0.0, 0.0), 1);
        crate::canvas::draw(&mut canvas, &rect_shape(30.0, 0.0), 1);
        crate::canvas::draw(&mut canvas, &rect_shape(200.0, 200.0), 2);
        let hits = marquee_hits(
            &canvas,
            0.0,
            rect_from_points(Vec2::new(-5.0, -5.0), Vec2::new(50.0, 50.0)),
        );
        assert_eq!(
            hits,
            vec![ItemId { layer: 1, index: 0 }, ItemId { layer: 1, index: 1 }]
        );
        let mut table = GroupTable::new();
        assert!(table.group(&hits).is_some());
        assert_eq!(table.expand(ItemId { layer: 1, index: 1 }), hits);
        assert_eq!(
            table.expand(ItemId { layer: 2, index: 0 }),
            vec![ItemId { layer: 2, index: 0 }]
        );
        assert!(table.ungroup(ItemId { layer: 1, index: 0 }).is_some());
        assert!(table.is_empty());
    }
}
