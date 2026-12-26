//! 图层：增删、排序、编组、属性修改（`2d.md` §4.1 §4.3）。
//!
//! 图层顺序与编组限制只在本模块判定（十行提醒 7）；工具不许自行重排图层。
//! 图层内容（像素 / 路径 / 文字）与合成归 `geom23_scene2d` 与 `geom23_image`；
//! 本模块只持图层树与属性。

use geom23_contracts::layer::{BlendMode, LayerStyle, MaskRef};

use crate::error::{Error2d, Result};

/// 图层编号（槽位下标，删掉的编号不复用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LayerId(u32);

impl LayerId {
    /// 从槽位下标构造。
    pub fn from_index(index: u32) -> Self {
        Self(index)
    }

    /// 槽位下标。
    pub fn index(self) -> u32 {
        self.0
    }
}

/// 图层种类（`2d.md` §4.3 §4.5：像素、矢量、文字、组）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    /// 位图图层（PSD 主体）。
    Raster,
    /// 矢量图层（SVG 元素、钢笔与形状）。
    Vector,
    /// 文字图层（横排 / 竖排）。
    Text,
    /// 图层组。
    Group,
}

impl LayerKind {
    /// 是否是「组」：只有组能挂子图层。
    pub fn is_group(self) -> bool {
        matches!(self, Self::Group)
    }
}

/// 图层属性（`2d.md` §4.3「属性」一行）。
#[derive(Clone, Debug, PartialEq)]
pub struct LayerProps {
    /// 不透明度 0..=1。
    pub opacity: f32,
    /// 混合模式（契约 [`BlendMode`]）。
    pub blend: BlendMode,
    /// 蒙版引用。
    pub mask: Option<MaskRef>,
    /// 是否作为剪贴层跟随下一层。
    pub clip: bool,
    /// 图层样式（投影 / 描边等）。
    pub style: Option<LayerStyle>,
    /// 可见性。
    pub visible: bool,
}

impl Default for LayerProps {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            blend: BlendMode("normal"),
            mask: None,
            clip: false,
            style: None,
            visible: true,
        }
    }
}

impl LayerProps {
    /// 校验：不透明度必须落在 0..=1。
    pub fn validate(&self) -> Result<()> {
        if !(self.opacity.is_finite() && (0.0..=1.0).contains(&self.opacity)) {
            return Err(Error2d::InvalidParam("layer: opacity out of range"));
        }
        Ok(())
    }
}

/// 一个图层。
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// 编号。
    pub id: LayerId,
    /// 名字（同组内可重复，但空名不合法）。
    pub name: String,
    /// 种类。
    pub kind: LayerKind,
    /// 属性。
    pub props: LayerProps,
    /// 父图层（根为 `None`）。
    pub parent: Option<LayerId>,
    /// 子图层（只有组非空）。
    pub children: Vec<LayerId>,
}

/// 图层树：根是隐式的组，文档持有一棵。
#[derive(Clone, Debug, PartialEq)]
pub struct LayerTree {
    root: LayerId,
    slots: Vec<Option<Layer>>,
}

impl Default for LayerTree {
    fn default() -> Self {
        Self::new()
    }
}

impl LayerTree {
    /// 建一棵只有根组的空树。
    pub fn new() -> Self {
        let root = LayerId::from_index(0);
        Self {
            root,
            slots: vec![Some(Layer {
                id: root,
                name: "Root".to_string(),
                kind: LayerKind::Group,
                props: LayerProps::default(),
                parent: None,
                children: Vec::new(),
            })],
        }
    }

    /// 根图层。
    pub fn root(&self) -> LayerId {
        self.root
    }

    /// 取图层。
    pub fn get(&self, id: LayerId) -> Result<&Layer> {
        self.slots
            .get(id.index() as usize)
            .and_then(|slot| slot.as_ref())
            .ok_or(Error2d::NotFound(id))
    }

    /// 取可写图层。
    pub fn get_mut(&mut self, id: LayerId) -> Result<&mut Layer> {
        self.slots
            .get_mut(id.index() as usize)
            .and_then(|slot| slot.as_mut())
            .ok_or(Error2d::NotFound(id))
    }

    /// 活着的图层数（不含根）。
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count() - 1
    }

    /// 只有根组。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 某图层的子图层。
    pub fn children_of(&self, id: LayerId) -> Result<&[LayerId]> {
        Ok(&self.get(id)?.children)
    }

    /// 分配槽位（编号只增不复用）。
    fn allocate(&mut self, layer: Layer) -> LayerId {
        let id = LayerId::from_index(self.slots.len() as u32);
        self.slots.push(Some(Layer { id, ..layer }));
        id
    }

    /// 在组下追加一个子图层（`2d.md` §4.3「新建图层」：文档加图层）。
    pub fn insert(&mut self, parent: LayerId, kind: LayerKind, name: &str) -> Result<LayerId> {
        self.validate_name(name)?;
        if !self.get(parent)?.kind.is_group() {
            return Err(Error2d::InvalidParam("layer: parent is not a group"));
        }
        let id = self.allocate(Layer {
            id: LayerId::from_index(0), // 占位，allocate 会改写
            name: name.to_string(),
            kind,
            props: LayerProps::default(),
            parent: Some(parent),
            children: Vec::new(),
        });
        self.get_mut(parent)?.children.push(id);
        Ok(id)
    }

    /// 把新图层插到 `sibling` 后面（`2d.md` §4.3「复制」：放在原图层上一级）。
    pub fn insert_sibling(
        &mut self,
        sibling: LayerId,
        kind: LayerKind,
        name: &str,
    ) -> Result<LayerId> {
        self.validate_name(name)?;
        if sibling == self.root {
            return Err(Error2d::InvalidParam("layer: root has no sibling slot"));
        }
        let parent = self
            .get(sibling)?
            .parent
            .ok_or(Error2d::InvalidParam("layer: root has no parent"))?;
        let id = self.allocate(Layer {
            id: LayerId::from_index(0),
            name: name.to_string(),
            kind,
            props: LayerProps::default(),
            parent: Some(parent),
            children: Vec::new(),
        });
        let siblings = &mut self.get_mut(parent)?.children;
        let at = siblings
            .iter()
            .position(|candidate| *candidate == sibling)
            .ok_or(Error2d::NotFound(sibling))?;
        siblings.insert(at + 1, id);
        Ok(id)
    }

    /// 删除图层及其子树（`2d.md` §4.3「删除」）。
    pub fn remove(&mut self, id: LayerId) -> Result<()> {
        if id == self.root {
            return Err(Error2d::InvalidParam("layer: root cannot be removed"));
        }
        let parent = self
            .get(id)?
            .parent
            .ok_or(Error2d::InvalidParam("layer: root has no parent"))?;
        let children: Vec<LayerId> = self.get(id)?.children.clone();
        self.get_mut(parent)?
            .children
            .retain(|candidate| *candidate != id);
        for child in children {
            self.remove(child)?;
        }
        self.slots[id.index() as usize] = None;
        Ok(())
    }

    /// 在同一父级内改顺序（`2d.md` §4.3「排序」）。
    pub fn reorder(&mut self, id: LayerId, index: usize) -> Result<()> {
        if id == self.root {
            return Err(Error2d::InvalidParam("layer: root cannot be reordered"));
        }
        let parent = self
            .get(id)?
            .parent
            .ok_or(Error2d::InvalidParam("layer: root has no parent"))?;
        let siblings = &mut self.get_mut(parent)?.children;
        let from = siblings
            .iter()
            .position(|candidate| *candidate == id)
            .ok_or(Error2d::NotFound(id))?;
        if index >= siblings.len() {
            return Err(Error2d::InvalidParam("layer: reorder index out of range"));
        }
        let moved = siblings.remove(from);
        siblings.insert(index, moved);
        Ok(())
    }

    /// 所选图层放入新组，组占据原先最靠前那一层的位置（`2d.md` §4.3「编组」）。
    pub fn group(&mut self, ids: &[LayerId]) -> Result<LayerId> {
        if ids.is_empty() {
            return Err(Error2d::InvalidParam(
                "layer: group needs at least one layer",
            ));
        }
        let mut parent: Option<LayerId> = None;
        for id in ids {
            if *id == self.root {
                return Err(Error2d::InvalidParam("layer: root cannot be grouped"));
            }
            let layer = self.get(*id)?;
            match parent {
                None => parent = layer.parent,
                Some(expected) if Some(expected) != layer.parent => {
                    return Err(Error2d::InvalidParam(
                        "layer: group needs one common parent",
                    ));
                }
                _ => {}
            }
        }
        let parent = parent.ok_or(Error2d::InvalidParam("layer: root cannot be grouped"))?;
        let mut order: Vec<usize> = Vec::with_capacity(ids.len());
        for id in ids {
            let at = self
                .get(parent)?
                .children
                .iter()
                .position(|candidate| candidate == id)
                .ok_or(Error2d::NotFound(*id))?;
            if order.contains(&at) {
                return Err(Error2d::InvalidParam("layer: group has duplicate layer"));
            }
            order.push(at);
        }
        order.sort_unstable();
        let anchor = order[0];
        let group = self.allocate(Layer {
            id: LayerId::from_index(0),
            name: format!("Group{}", self.slots.len()),
            kind: LayerKind::Group,
            props: LayerProps::default(),
            parent: Some(parent),
            children: Vec::new(),
        });
        // 先按原顺序收进组，再从父级摘掉
        for index in &order {
            let moved = self.get(parent)?.children[*index];
            self.get_mut(moved)?.parent = Some(group);
            self.get_mut(group)?.children.push(moved);
        }
        let parent_children = &mut self.get_mut(parent)?.children;
        parent_children.retain(|candidate| !ids.contains(candidate));
        parent_children.insert(anchor, group);
        Ok(group)
    }

    /// 解组：子图层放回原位置（`2d.md` §4.3「解组」）。
    pub fn ungroup(&mut self, group: LayerId) -> Result<Vec<LayerId>> {
        if group == self.root {
            return Err(Error2d::InvalidParam("layer: root cannot be ungrouped"));
        }
        let layer = self.get(group)?;
        if !layer.kind.is_group() {
            return Err(Error2d::InvalidParam("layer: ungroup needs a group"));
        }
        let children = layer.children.clone();
        let parent = layer
            .parent
            .ok_or(Error2d::InvalidParam("layer: root has no parent"))?;
        let siblings = &mut self.get_mut(parent)?.children;
        let at = siblings
            .iter()
            .position(|candidate| *candidate == group)
            .ok_or(Error2d::NotFound(group))?;
        siblings.splice(at..=at, children.iter().copied());
        for child in &children {
            self.get_mut(*child)?.parent = Some(parent);
        }
        self.slots[group.index() as usize] = None;
        Ok(children)
    }

    /// 改属性（`2d.md` §4.3「属性」）。
    pub fn set_props(&mut self, id: LayerId, props: LayerProps) -> Result<()> {
        props.validate()?;
        self.get_mut(id)?.props = props;
        Ok(())
    }

    /// 名字不能为空。
    fn validate_name(&self, name: &str) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error2d::InvalidParam("layer: empty name"));
        }
        Ok(())
    }
}

/// 文档加图层 → 选中新图层（`2d.md` §4.3「新建图层」；选择集在 `geom23_editor`）。
pub fn add(
    doc: &mut crate::document::Document2d,
    parent: LayerId,
    kind: LayerKind,
) -> Result<LayerId> {
    let name = format!("{}{}", kind_name(kind), doc.layers.len() + 1);
    let id = doc.layers.insert(parent, kind, &name)?;
    Ok(id)
}

/// 复制图层内容与属性 → 放在原图层上一级（`2d.md` §4.3「复制」）。
pub fn duplicate(doc: &mut crate::document::Document2d, layer: LayerId) -> Result<LayerId> {
    let source = doc.layers.get(layer)?.clone();
    let id = doc
        .layers
        .insert_sibling(layer, source.kind, &format!("{} copy", source.name))?;
    doc.layers.set_props(id, source.props)?;
    Ok(id)
}

/// 从文档移除（`2d.md` §4.3「删除」）。
pub fn remove(doc: &mut crate::document::Document2d, layer: LayerId) -> Result<()> {
    doc.layers.remove(layer)
}

/// 修改图层顺序（`2d.md` §4.3「排序」）。
pub fn reorder(doc: &mut crate::document::Document2d, layer: LayerId, index: usize) -> Result<()> {
    doc.layers.reorder(layer, index)
}

/// 所选图层放入新组（`2d.md` §4.3「编组」）。
pub fn group(doc: &mut crate::document::Document2d, layers: &[LayerId]) -> Result<LayerId> {
    doc.layers.group(layers)
}

/// 解组后放回原位置（`2d.md` §4.3「解组」）。
pub fn ungroup(doc: &mut crate::document::Document2d, group: LayerId) -> Result<Vec<LayerId>> {
    doc.layers.ungroup(group)
}

/// 改不透明度、混合模式、蒙版、剪贴关系、图层样式（`2d.md` §4.3「属性」）。
pub fn set_props(
    doc: &mut crate::document::Document2d,
    layer: LayerId,
    props: &LayerProps,
) -> Result<()> {
    doc.layers.set_props(layer, props.clone())
}

fn kind_name(kind: LayerKind) -> &'static str {
    match kind {
        LayerKind::Raster => "Raster",
        LayerKind::Vector => "Vector",
        LayerKind::Text => "Text",
        LayerKind::Group => "Group",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{ColorMode, DocumentInfo};

    fn doc() -> crate::document::Document2d {
        crate::document::Document2d::new(DocumentInfo::new(64, 64, 72.0, ColorMode::Rgba8).unwrap())
            .unwrap()
    }

    #[test]
    fn default_props_are_normal_and_visible() {
        let props = LayerProps::default();
        assert_eq!(props.opacity, 1.0);
        assert_eq!(props.blend.0, "normal");
        assert!(props.visible);
        props.validate().unwrap();
    }

    #[test]
    fn opacity_out_of_range_is_rejected() {
        let props = LayerProps {
            opacity: 1.5,
            ..LayerProps::default()
        };
        assert!(matches!(props.validate(), Err(Error2d::InvalidParam(_))));
    }

    #[test]
    fn add_puts_the_layer_under_the_requested_group() {
        let mut d = doc();
        let root = d.layers.root();
        let raster = add(&mut d, root, LayerKind::Raster).unwrap();
        assert_eq!(d.layers.len(), 1);
        assert_eq!(d.layers.children_of(root).unwrap(), &[raster]);
        assert_eq!(d.layers.get(raster).unwrap().parent, Some(root));
    }

    #[test]
    fn add_under_a_non_group_is_rejected() {
        let mut d = doc();
        let root = d.layers.root();
        let raster = add(&mut d, root, LayerKind::Raster).unwrap();
        assert!(matches!(
            add(&mut d, raster, LayerKind::Raster),
            Err(Error2d::InvalidParam(_))
        ));
    }

    #[test]
    fn duplicate_lands_right_after_the_source_and_keeps_props() {
        let mut d = doc();
        let root = d.layers.root();
        let a = add(&mut d, root, LayerKind::Raster).unwrap();
        let b = add(&mut d, root, LayerKind::Vector).unwrap();
        let props = LayerProps {
            opacity: 0.25,
            ..LayerProps::default()
        };
        set_props(&mut d, a, &props).unwrap();
        let copy = duplicate(&mut d, a).unwrap();
        assert_eq!(d.layers.children_of(root).unwrap(), &[a, copy, b]);
        assert_eq!(d.layers.get(copy).unwrap().props.opacity, 0.25);
        assert_eq!(d.layers.get(copy).unwrap().kind, LayerKind::Raster);
    }

    #[test]
    fn remove_takes_the_whole_subtree() {
        let mut d = doc();
        let root = d.layers.root();
        let group = add(&mut d, root, LayerKind::Group).unwrap();
        let child = add(&mut d, group, LayerKind::Raster).unwrap();
        let grand = add(&mut d, group, LayerKind::Group).unwrap();
        remove(&mut d, group).unwrap();
        assert_eq!(d.layers.len(), 0);
        assert!(matches!(d.layers.get(child), Err(Error2d::NotFound(_))));
        assert!(matches!(d.layers.get(grand), Err(Error2d::NotFound(_))));
        assert!(d.layers.children_of(root).unwrap().is_empty());
    }

    #[test]
    fn root_cannot_be_removed_or_reordered_or_grouped() {
        let mut d = doc();
        let root = d.layers.root();
        assert!(matches!(
            remove(&mut d, root),
            Err(Error2d::InvalidParam(_))
        ));
        assert!(matches!(
            reorder(&mut d, root, 0),
            Err(Error2d::InvalidParam(_))
        ));
        assert!(matches!(
            group(&mut d, &[root]),
            Err(Error2d::InvalidParam(_))
        ));
    }

    #[test]
    fn reorder_moves_inside_the_same_parent_only() {
        let mut d = doc();
        let root = d.layers.root();
        let a = add(&mut d, root, LayerKind::Raster).unwrap();
        let b = add(&mut d, root, LayerKind::Vector).unwrap();
        let c = add(&mut d, root, LayerKind::Text).unwrap();
        reorder(&mut d, c, 0).unwrap();
        assert_eq!(d.layers.children_of(root).unwrap(), &[c, a, b]);
        assert!(matches!(
            reorder(&mut d, a, 9),
            Err(Error2d::InvalidParam(_))
        ));
    }

    #[test]
    fn group_and_ungroup_keep_the_order_and_position() {
        let mut d = doc();
        let root = d.layers.root();
        let a = add(&mut d, root, LayerKind::Raster).unwrap();
        let b = add(&mut d, root, LayerKind::Vector).unwrap();
        let c = add(&mut d, root, LayerKind::Text).unwrap();
        let g = group(&mut d, &[b, c]).unwrap();
        assert_eq!(d.layers.children_of(root).unwrap(), &[a, g]);
        assert_eq!(d.layers.children_of(g).unwrap(), &[b, c]);
        let released = ungroup(&mut d, g).unwrap();
        assert_eq!(released, vec![b, c]);
        assert_eq!(d.layers.children_of(root).unwrap(), &[a, b, c]);
        assert_eq!(d.layers.get(b).unwrap().parent, Some(root));
    }

    #[test]
    fn group_requires_one_common_parent() {
        let mut d = doc();
        let root = d.layers.root();
        let g1 = add(&mut d, root, LayerKind::Group).unwrap();
        let inner = add(&mut d, g1, LayerKind::Raster).unwrap();
        let outer = add(&mut d, root, LayerKind::Vector).unwrap();
        assert!(matches!(
            group(&mut d, &[inner, outer]),
            Err(Error2d::InvalidParam(_))
        ));
    }
}
