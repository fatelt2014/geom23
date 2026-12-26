//! 层、层栈与组合（`usd.md` §5 `compose`：层的编辑目标与组合语义）。
//!
//! - 层用定位串标识（[`Layer`]）；stage 数据记录层栈与当前编辑目标。
//! - [`compose_layers`] 按 LIVRPS 把根层 + 子层 + 引用 / payload / 变体 / 继承
//!   组合成一份扁平 [`StageData`]（弱 → 强：Specialize → Payload → Reference →
//!   Variant → Inherit → Local）。
//! - 同一层里 `references` / `payloads` / `inherits` / `specializes` 的作者顺序
//!   按「后者更强」处理；`subLayers` 与 USD 一致按「前者更强」处理。

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::data::{PrimData, PrimKind, ReferenceArc, StageData, SubLayerRef};
use crate::error::{Result, UsdError};
use crate::path::{parse, SdfPath};
use crate::stage::Stage;

/// 层句柄：只有标识串。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Layer {
    identifier: String,
}

impl Layer {
    /// 由定位串构造。
    #[must_use]
    pub fn new(identifier: impl Into<String>) -> Self {
        Self {
            identifier: identifier.into(),
        }
    }

    /// 定位串。
    #[must_use]
    pub fn identifier(&self) -> &str {
        &self.identifier
    }
}

thread_local! {
    /// `Layer` 是纯标识句柄，子层关系按标识登记（进程内）；解析 / `add_sub_layer` 时写入。
    static SUB_LAYERS: RefCell<BTreeMap<String, Vec<String>>> = const { RefCell::new(BTreeMap::new()) };
}

fn register_sublayers(layer: &str, sublayers: &[SubLayerRef]) {
    if layer.is_empty() {
        return;
    }
    let names: Vec<String> = sublayers
        .iter()
        .map(|sub| resolve_asset_path(layer, &sub.asset))
        .collect();
    SUB_LAYERS.with(|table| {
        table.borrow_mut().insert(layer.to_string(), names);
    });
}

/// stage 的层栈（根层在前，强 → 弱）。
pub fn layers(stage: &Stage) -> Result<Vec<Layer>> {
    let data = stage.shared_data().borrow();
    let mut out = Vec::new();
    if !data.layer_stack.is_empty() {
        for id in &data.layer_stack {
            out.push(Layer::new(id.clone()));
        }
        return Ok(out);
    }
    let root = if data.identifier.is_empty() {
        stage.locator().to_string()
    } else {
        data.identifier.clone()
    };
    if !root.is_empty() {
        out.push(Layer::new(root.clone()));
    }
    for sub in &data.sub_layers {
        let id = resolve_asset_path(&root, &sub.asset);
        if !out.iter().any(|layer| layer.identifier == id) {
            out.push(Layer::new(id));
        }
    }
    Ok(out)
}

/// 当前编辑目标层（未设置时为根层）。
pub fn edit_target(stage: &Stage) -> Result<Layer> {
    let data = stage.shared_data().borrow();
    if let Some(target) = &data.edit_target {
        return Ok(Layer::new(target.clone()));
    }
    let root = if data.identifier.is_empty() {
        stage.locator().to_string()
    } else {
        data.identifier.clone()
    };
    Ok(Layer::new(root))
}

/// 切换编辑目标；目标必须是当前层栈里的层。
pub fn set_edit_target(stage: &Stage, layer: &Layer) -> Result<()> {
    let stack = layers(stage)?;
    if !stack.iter().any(|item| item == layer) {
        return Err(UsdError::Compose("edit target layer is not in the layer stack"));
    }
    stage.get_mut_data().borrow_mut().edit_target = Some(layer.identifier.clone());
    Ok(())
}

/// 某层的直接子层（未登记的层返回空表）。
pub fn sub_layers(layer: &Layer) -> Result<Vec<Layer>> {
    SUB_LAYERS.with(|table| {
        Ok(table
            .borrow()
            .get(layer.identifier())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(Layer::new)
            .collect())
    })
}

/// 给 stage 的根层加一个子层（追加到最弱端；已存在则不重复）。
pub fn add_sub_layer(stage: &Stage, identifier: &str) -> Result<()> {
    if identifier.is_empty() {
        return Err(UsdError::InvalidValue("子层定位串不能为空"));
    }
    let root = {
        let data = stage.shared_data().borrow();
        if data.identifier.is_empty() {
            stage.locator().to_string()
        } else {
            data.identifier.clone()
        }
    };
    let data_rc = stage.shared_data().clone();
    let mut data = data_rc.borrow_mut();
    if !data.sub_layers.iter().any(|sub| sub.asset == identifier) {
        data.sub_layers.push(SubLayerRef::new(identifier));
    }
    register_sublayers(&root, &data.sub_layers);
    Ok(())
}

/// 单独保存某一层到其定位串（当前只支持根层 / 编辑目标自身的落盘）。
pub fn save_layer(stage: &Stage, layer: &Layer) -> Result<()> {
    let root = edit_target(stage)?.identifier;
    let layer_root = {
        let data = stage.shared_data().borrow();
        if data.identifier.is_empty() {
            stage.locator().to_string()
        } else {
            data.identifier.clone()
        }
    };
    if layer.identifier != layer_root && layer.identifier != root {
        return Err(UsdError::Compose(
            "only the root layer can be saved (sublayer authoring is not retained in memory)",
        ));
    }
    let fs = stage
        .fs_ref()
        .ok_or(UsdError::Detached("compose::save_layer（未注入 FileSystem）"))?;
    let text = crate::usda_write::write_stage(&stage.shared_data().borrow(), crate::stage::DEFAULT_VERSION)?;
    fs.borrow_mut()
        .write(layer.identifier(), text.as_bytes())
        .map_err(|error| UsdError::Io {
            locator: layer.identifier.clone(),
            detail: error.to_string(),
        })?;
    Ok(())
}

/// 解析 `asset` 相对于 `current_layer` 所在目录的路径（去掉 `.` / 折叠 `..`）。
#[must_use]
pub fn resolve_asset_path(current_layer: &str, asset: &str) -> String {
    if asset.starts_with('/') || current_layer.is_empty() {
        return normalize(asset);
    }
    let dir = match current_layer.rsplit_once('/') {
        Some((dir, _)) => dir,
        None => "",
    };
    if dir.is_empty() {
        normalize(asset)
    } else {
        normalize(&format!("{dir}/{asset}"))
    }
}

fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if matches!(parts.last(), Some(last) if *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else {
        joined
    }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn find_layer<'a>(
    registry: &'a BTreeMap<String, &'a StageData>,
    current: &str,
    asset: &str,
) -> Result<(&'a StageData, String)> {
    let resolved = resolve_asset_path(current, asset);
    let lookup = |key: &str| -> Option<&'a StageData> {
        registry
            .get(key)
            .copied()
            .or_else(|| registry.get(&normalize(key)).copied())
    };
    if let Some(found) = lookup(&resolved).or_else(|| lookup(asset)) {
        let id = canonical_id(registry, found, &resolved);
        return Ok((found, id));
    }
    let base = basename(&resolved);
    let matches: Vec<&StageData> = registry
        .values()
        .copied()
        .filter(|layer| basename(&layer.identifier) == base)
        .collect();
    if matches.len() == 1 {
        let found = matches[0];
        let id = canonical_id(registry, found, &resolved);
        return Ok((found, id));
    }
    Err(UsdError::Compose(
        "referenced layer is not in the supplied layer set",
    ))
}

fn canonical_id(registry: &BTreeMap<String, &StageData>, layer: &StageData, fallback: &str) -> String {
    if !layer.identifier.is_empty() {
        return layer.identifier.clone();
    }
    registry
        .iter()
        .find(|(_, value)| std::ptr::eq(**value, layer))
        .map(|(key, _)| key.clone())
        .unwrap_or_else(|| fallback.to_string())
}

/// 组合一份根层与它的依赖层（`layers[0]` 是根层，其余按 `identifier` 登记）。
///
/// `subLayers` 按声明顺序由强到弱展开；外部 `references` / `payload` 从其余层里按
/// `identifier`（或唯一的 basename）查找。组合结果是扁平的 [`StageData`]。
pub fn compose_layers(layers: &[StageData]) -> Result<StageData> {
    let root = layers
        .first()
        .ok_or(UsdError::Compose("layer stack is empty"))?;
    let mut registry: BTreeMap<String, &StageData> = BTreeMap::new();
    for (index, layer) in layers.iter().enumerate() {
        if index == 0 {
            continue;
        }
        let id = if layer.identifier.is_empty() {
            format!("__layer_{index}")
        } else {
            layer.identifier.clone()
        };
        registry.insert(id, layer);
        registry.insert(basename(&layer.identifier).to_string(), layer);
    }
    let root_id = if root.identifier.is_empty() {
        "__root__".to_string()
    } else {
        root.identifier.clone()
    };
    registry.insert(root_id.clone(), root);
    registry.insert(basename(&root_id).to_string(), root);

    let mut order: Vec<String> = Vec::new();
    let mut visiting: BTreeSet<String> = BTreeSet::new();
    collect_stack(root, &root_id, &registry, &mut order, &mut visiting)?;

    let mut resolved_layers: Vec<(String, BTreeMap<SdfPath, PrimData>)> = Vec::new();
    for id in &order {
        let layer = registry
            .get(id)
            .copied()
            .or_else(|| {
                registry
                    .iter()
                    .find(|(_, layer)| layer.identifier == *id)
                    .map(|(_, layer)| *layer)
            })
            .ok_or(UsdError::Compose("layer stack references an unknown layer"))?;
        register_sublayers(id, &layer.sub_layers);
        resolved_layers.push((id.clone(), resolve_layer_layer(layer, &registry)?));
    }

    let mut result = StageData {
        identifier: root.identifier.clone(),
        sub_layers: root.sub_layers.clone(),
        layer_stack: order.clone(),
        edit_target: root.edit_target.clone(),
        metadata: root.metadata,
        time_range: root.time_range,
        start_time_code: root.start_time_code,
        end_time_code: root.end_time_code,
        default_prim: root.default_prim.clone(),
        extra_metadata: root.extra_metadata.clone(),
        ..StageData::new()
    };
    // 弱 → 强叠加：order 是强 → 弱，反向遍历。
    for (_, layer_prims) in resolved_layers.iter().rev() {
        for (path, prim) in layer_prims {
            merge_node(&mut result.prims, path, prim.clone());
        }
    }
    // 没有任何更弱层定义承接的 `over` 子树不进入组合结果（USD 语义：覆盖不创建 prim）。
    let orphans: Vec<SdfPath> = result
        .prims
        .iter()
        .filter(|(path, _)| {
            let mut cursor = Some((*path).clone());
            while let Some(current) = cursor {
                if current.is_root() {
                    break;
                }
                if result
                    .prims
                    .get(&current)
                    .is_some_and(|prim| prim.kind == PrimKind::Over)
                {
                    return true;
                }
                cursor = current.parent();
            }
            false
        })
        .map(|(path, _)| path.clone())
        .collect();
    for path in orphans {
        result.prims.remove(&path);
    }
    Ok(result)
}

fn collect_stack(
    layer: &StageData,
    id: &str,
    registry: &BTreeMap<String, &StageData>,
    order: &mut Vec<String>,
    visiting: &mut BTreeSet<String>,
) -> Result<()> {
    if !visiting.insert(id.to_string()) {
        return Err(UsdError::Compose("sublayer cycle detected"));
    }
    order.push(id.to_string());
    for sub in &layer.sub_layers {
        let (child, child_id) = find_layer(registry, id, &sub.asset)?;
        collect_stack(child, &child_id, registry, order, visiting)?;
    }
    Ok(())
}

fn layer_id(layer: &StageData, fallback: &str) -> String {
    if layer.identifier.is_empty() {
        fallback.to_string()
    } else {
        layer.identifier.clone()
    }
}

fn resolve_layer_layer(
    layer: &StageData,
    registry: &BTreeMap<String, &StageData>,
) -> Result<BTreeMap<SdfPath, PrimData>> {
    // 顶层节点：父路径不在本层 prims 里的（或父为根）。
    let top: Vec<SdfPath> = layer
        .prims
        .keys()
        .filter(|path| match path.parent() {
            Some(parent) => parent.is_root() || !layer.prims.contains_key(&parent),
            None => true,
        })
        .cloned()
        .collect();
    let mut out = BTreeMap::new();
    let mut stack = Vec::new();
    for path in top {
        let local = layer.prims.get(&path).expect("top level prim exists");
        if local.kind == PrimKind::Class {
            continue; // class 只通过 inherits / specializes 进入组合结果
        }
        let contribution = resolve_prim(
            layer,
            &layer_id(layer, "__layer__"),
            registry,
            &path,
            &path,
            0,
            &mut stack,
        )?;
        for (dst, prim) in contribution {
            merge_node(&mut out, &dst, prim);
        }
    }
    Ok(out)
}

fn remap_path(src_root: &SdfPath, dst_root: &SdfPath, path: &SdfPath) -> Result<SdfPath> {
    if path == src_root {
        return Ok(dst_root.clone());
    }
    if !src_root.is_ancestor_of(path) {
        return Err(UsdError::Compose("arc override path is outside its owning prim"));
    }
    let src_segments: Vec<&str> = src_root.segments().collect();
    let mut mapped = dst_root.clone();
    for segment in path.segments().skip(src_segments.len()) {
        mapped = crate::path::append_child(&mapped, segment)?;
    }
    Ok(mapped)
}

fn has_owner_content(prim: &PrimData) -> bool {
    !prim.type_name.is_empty()
        || prim.has_active
        || !prim.attrs.is_empty()
        || !prim.relations.is_empty()
        || !prim.extra_metadata.is_empty()
}

#[allow(clippy::too_many_arguments)]
fn resolve_prim(
    layer: &StageData,
    current_id: &str,
    registry: &BTreeMap<String, &StageData>,
    src: &SdfPath,
    dst: &SdfPath,
    depth: usize,
    stack: &mut Vec<(String, SdfPath, SdfPath)>,
) -> Result<BTreeMap<SdfPath, PrimData>> {
    if depth > 64 {
        return Err(UsdError::Compose("composition depth limit exceeded (cycle?)"));
    }
    let key = (current_id.to_string(), src.clone(), dst.clone());
    if stack.contains(&key) {
        return Err(UsdError::Compose("composition arc cycle detected"));
    }
    let local_root = layer
        .prims
        .get(src)
        .ok_or(UsdError::Compose("composition target prim missing"))?;
    stack.push(key.clone());
    let mut acc: BTreeMap<SdfPath, PrimData> = BTreeMap::new();

    // 1. specializes（最弱）
    for class in &local_root.specializes {
        let contribution = resolve_same_layer_class(layer, current_id, registry, class, dst, depth, stack)?;
        merge_contribution(&mut acc, contribution, dst);
    }
    // 2. payload
    for arc in &local_root.payloads {
        let contribution = resolve_external_arc(layer, current_id, registry, arc, dst, depth, stack)?;
        merge_contribution(&mut acc, contribution, dst);
    }
    // 3. references
    for arc in &local_root.references {
        let contribution = resolve_external_arc(layer, current_id, registry, arc, dst, depth, stack)?;
        merge_contribution(&mut acc, contribution, dst);
    }
    // 4. variants
    for (set_name, selected) in &local_root.variant_selections {
        let set = local_root
            .variant_sets
            .get(set_name)
            .ok_or(UsdError::Compose("variant set missing"))?;
        let content = set
            .variants
            .get(selected)
            .ok_or(UsdError::Compose("variant missing"))?;
        if has_owner_content(&content.owner) {
            merge_node(&mut acc, dst, content.owner.clone());
        }
        for (override_path, prim) in &content.overrides {
            if override_path == src {
                // 属主自身内容由 `content.owner` 承载（或已是最弱/本地块）。
                continue;
            }
            let mapped = remap_path(src, dst, override_path)?;
            if prim.kind == PrimKind::Over && !acc.contains_key(&mapped) {
                continue;
            }
            merge_node(&mut acc, &mapped, prim.clone());
        }
    }
    // 5. inherits
    for class in &local_root.inherits {
        let contribution = resolve_same_layer_class(layer, current_id, registry, class, dst, depth, stack)?;
        merge_contribution(&mut acc, contribution, dst);
    }
    // 6. local（最强）：根节点自身的数据，再递归展开每个本地直接子节点
    //    （子节点也可能带自己的引用 / 继承 / 变体）。
    let mut root_local = local_root.clone();
    if root_local.kind == PrimKind::Class {
        root_local.kind = PrimKind::Def;
    }
    merge_node(&mut acc, dst, root_local);
    let direct_children: Vec<SdfPath> = layer
        .prims
        .keys()
        .filter(|path| path.parent().as_ref() == Some(src))
        .cloned()
        .collect();
    for child in direct_children {
        let mapped = remap_path(src, dst, &child)?;
        let contribution = resolve_prim(
            layer,
            current_id,
            registry,
            &child,
            &mapped,
            depth + 1,
            stack,
        )?;
        merge_contribution(&mut acc, contribution, &mapped);
    }

    stack.pop();
    Ok(acc)
}

fn resolve_same_layer_class(
    layer: &StageData,
    current_id: &str,
    registry: &BTreeMap<String, &StageData>,
    class: &SdfPath,
    dst: &SdfPath,
    depth: usize,
    stack: &mut Vec<(String, SdfPath, SdfPath)>,
) -> Result<BTreeMap<SdfPath, PrimData>> {
    if !layer.prims.contains_key(class) {
        return Err(UsdError::Compose("inherited class prim missing"));
    }
    resolve_prim(layer, current_id, registry, class, dst, depth + 1, stack)
}

fn resolve_external_arc(
    _layer: &StageData,
    current_id: &str,
    registry: &BTreeMap<String, &StageData>,
    arc: &ReferenceArc,
    dst: &SdfPath,
    depth: usize,
    stack: &mut Vec<(String, SdfPath, SdfPath)>,
) -> Result<BTreeMap<SdfPath, PrimData>> {
    let (target_layer, target_id) = find_layer(registry, current_id, &arc.asset)?;
    let target = match &arc.prim_path {
        Some(path) => path.clone(),
        None => default_prim_of(target_layer)?,
    };
    if !target_layer.prims.contains_key(&target) {
        return Err(UsdError::Compose("referenced prim not found in external layer"));
    }
    resolve_prim(target_layer, &target_id, registry, &target, dst, depth + 1, stack)
}

fn default_prim_of(layer: &StageData) -> Result<SdfPath> {
    if let Some(name) = &layer.default_prim {
        let path = parse(&format!("/{name}"))?;
        if layer.prims.contains_key(&path) {
            return Ok(path);
        }
    }
    layer
        .prims
        .iter()
        .find(|(path, prim)| {
            path.parent().is_some_and(|parent| parent.is_root()) && prim.kind == PrimKind::Def
        })
        .map(|(path, _)| path.clone())
        .ok_or(UsdError::Compose("referenced layer has no default prim"))
}

fn ensure_ancestors(prims: &mut BTreeMap<SdfPath, PrimData>, path: &SdfPath) {
    let mut missing = Vec::new();
    let mut cursor = path.parent();
    while let Some(parent) = cursor {
        if parent.is_root() || prims.contains_key(&parent) {
            break;
        }
        missing.push(parent.clone());
        cursor = parent.parent();
    }
    for parent in missing.into_iter().rev() {
        prims.insert(parent, PrimData::default());
    }
}

/// 把 `stronger` 合并进已存在的 `base`（强覆盖弱；弱层已有值保留在强层未写处）。
fn merge_node(prims: &mut BTreeMap<SdfPath, PrimData>, path: &SdfPath, stronger: PrimData) {
    ensure_ancestors(prims, path);
    match prims.get_mut(path) {
        Some(base) => apply_prim_stronger(base, &stronger),
        None => {
            let mut prim = stronger;
            if prim.kind == PrimKind::Class {
                prim.kind = PrimKind::Def;
            }
            // `over` 即使暂时没有基座也先保留：跨层 / 跨弧叠加时它可能落在更弱层的
            // 同路径 prim 上；最终组合结束再清理没有任何基座的孤儿 `over`。
            prims.insert(path.clone(), prim);
        }
    }
}

fn merge_contribution(
    acc: &mut BTreeMap<SdfPath, PrimData>,
    contribution: BTreeMap<SdfPath, PrimData>,
    _dst_root: &SdfPath,
) {
    for (path, prim) in contribution {
        merge_node(acc, &path, prim);
    }
}

fn merge_attr(stronger: &crate::data::AttrData, weaker: &crate::data::AttrData) -> crate::data::AttrData {
    let mut merged = weaker.clone();
    if !stronger.type_name.is_empty() {
        merged.type_name = stronger.type_name.clone();
    }
    if stronger.value.is_some() {
        merged.value = stronger.value.clone();
    }
    if !stronger.connections.is_empty() {
        merged.connections = stronger.connections.clone();
    }
    if !stronger.time_samples.is_empty() {
        merged.time_samples = stronger.time_samples.clone();
    }
    if stronger.interpolation.is_some() {
        merged.interpolation = stronger.interpolation;
    }
    merged.custom = stronger.custom || merged.custom;
    merged.uniform = stronger.uniform || merged.uniform;
    for line in &stronger.extra_metadata {
        if !merged.extra_metadata.contains(line) {
            merged.extra_metadata.push(line.clone());
        }
    }
    merged
}

fn apply_prim_stronger(base: &mut PrimData, stronger: &PrimData) {
    if !stronger.type_name.is_empty() {
        base.type_name = stronger.type_name.clone();
    }
    if stronger.kind != PrimKind::Over {
        base.kind = stronger.kind;
    }
    if stronger.has_active {
        base.active = stronger.active;
        base.has_active = true;
    }
    for (name, attr) in &stronger.attrs {
        let merged = match base.attrs.get(name) {
            Some(weaker) => merge_attr(attr, weaker),
            None => attr.clone(),
        };
        base.attrs.insert(name.clone(), merged);
    }
    for (name, targets) in &stronger.relations {
        base.relations.insert(name.clone(), targets.clone());
    }
    if !stronger.references.is_empty() {
        base.references = stronger.references.clone();
    }
    if !stronger.payloads.is_empty() {
        base.payloads = stronger.payloads.clone();
    }
    if !stronger.inherits.is_empty() {
        base.inherits = stronger.inherits.clone();
    }
    if !stronger.specializes.is_empty() {
        base.specializes = stronger.specializes.clone();
    }
    for (set, definition) in &stronger.variant_sets {
        base.variant_sets.insert(set.clone(), definition.clone());
    }
    for (set, selected) in &stronger.variant_selections {
        base.variant_selections
            .insert(set.clone(), selected.clone());
    }
    for line in &stronger.extra_metadata {
        if !base.extra_metadata.contains(line) {
            base.extra_metadata.push(line.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_keeps_its_identifier() {
        let layer = Layer::new("sub.usda");
        assert_eq!(layer.identifier(), "sub.usda");
        assert_eq!(layer, Layer::new("sub.usda"));
    }

    #[test]
    fn stage_layer_and_edit_target_apis_work() {
        let stage = Stage::create().unwrap();
        add_sub_layer(&stage, "sub.usda").unwrap();
        let stack = layers(&stage).unwrap();
        assert!(stack.iter().any(|layer| layer.identifier() == "sub.usda"));
        let target = stack[0].clone();
        set_edit_target(&stage, &target).unwrap();
        assert_eq!(edit_target(&stage).unwrap(), target);
        assert!(matches!(
            set_edit_target(&stage, &Layer::new("other.usda")),
            Err(UsdError::Compose(_))
        ));
        let subs = sub_layers(&target).unwrap();
        assert!(subs.is_empty());
    }

    #[test]
    fn asset_paths_resolve_relative_to_the_current_layer() {
        assert_eq!(resolve_asset_path("scenes/main.usda", "./sub.usda"), "scenes/sub.usda");
        assert_eq!(resolve_asset_path("scenes/main.usda", "../lib/a.usda"), "lib/a.usda");
        assert_eq!(resolve_asset_path("main.usda", "a.usda"), "a.usda");
        assert_eq!(resolve_asset_path("scenes/main.usda", "/abs/a.usda"), "/abs/a.usda");
    }

    #[test]
    fn layer_stack_merges_sublayers_strong_first() {
        let mut root = StageData::new();
        root.identifier = "root.usda".to_string();
        root.sub_layers.push(SubLayerRef::new("base.usda"));
        let mut base = StageData::new();
        base.identifier = "base.usda".to_string();
        let cube = parse("/World/Cube").unwrap();
        let world = parse("/World").unwrap();
        base.define(&cube, "Mesh");
        base.set_attr(&cube, "size", &crate::value::Value::Double(2.0)).unwrap();
        base.set_attr(&cube, "color", &crate::value::Value::Token("red".into())).unwrap();
        root.define(&world, "Xform");
        root.define(&cube, "Xform");
        root.set_attr(&cube, "size", &crate::value::Value::Double(4.0)).unwrap();

        let composed = compose_layers(&[root, base]).unwrap();
        assert_eq!(composed.prim(&cube).unwrap().type_name, "Xform");
        assert_eq!(
            composed.attr(&cube, "size").unwrap().value,
            Some(crate::value::Value::Double(4.0))
        );
        assert_eq!(
            composed.attr(&cube, "color").unwrap().value,
            Some(crate::value::Value::Token("red".into())),
            "stronger layer missing opinion keeps weaker value"
        );
        assert_eq!(composed.layer_stack, vec!["root.usda", "base.usda"]);
    }

    #[test]
    fn reference_copies_subtree_and_local_override_wins() {
        let mut root = StageData::new();
        root.identifier = "root.usda".to_string();
        let inst = parse("/World/Inst").unwrap();
        root.define(&inst, "Xform");
        root.set_attr(
            &inst,
            "note",
            &crate::value::Value::Token("from-root".into()),
        )
        .unwrap();
        root.prims.get_mut(&inst).unwrap().references.push(
            crate::data::ReferenceArc {
                asset: "asset.usda".to_string(),
                prim_path: Some(parse("/Asset").unwrap()),
            },
        );

        let mut asset = StageData::new();
        asset.identifier = "asset.usda".to_string();
        let asset_root = parse("/Asset").unwrap();
        let child = parse("/Asset/Mesh").unwrap();
        asset.define(&asset_root, "Xform");
        asset.define(&child, "Mesh");
        asset.set_attr(&child, "value", &crate::value::Value::Int(7)).unwrap();

        let composed = compose_layers(&[root, asset]).unwrap();
        assert_eq!(composed.prim(&inst).unwrap().type_name, "Xform");
        let child_inst = parse("/World/Inst/Mesh").unwrap();
        assert_eq!(composed.prim(&child_inst).unwrap().type_name, "Mesh");
        assert_eq!(
            composed.attr(&child_inst, "value").unwrap().value,
            Some(crate::value::Value::Int(7))
        );
    }

    #[test]
    fn inherit_and_specialize_pull_class_opinions() {
        let mut root = StageData::new();
        let class = parse("/_class_Base").unwrap();
        let special = parse("/_class_Special").unwrap();
        let cube = parse("/World/Cube").unwrap();
        root.define(&class, "Xform");
        root.define(&cube, "Xform");
        root.define(&special, "Xform");

        root.prims.get_mut(&class).unwrap().attrs.insert(
            "a".into(),
            crate::data::AttrData {
                type_name: "int".into(),
                value: Some(crate::value::Value::Int(1)),
                ..crate::data::AttrData::default()
            },
        );
        root.prims.get_mut(&special).unwrap().attrs.insert(
            "b".into(),
            crate::data::AttrData {
                type_name: "int".into(),
                value: Some(crate::value::Value::Int(2)),
                ..crate::data::AttrData::default()
            },
        );
        root.prims.get_mut(&cube).unwrap().inherits.push(class.clone());
        root.prims.get_mut(&cube).unwrap().specializes.push(special.clone());
        let composed = compose_layers(&[root]).unwrap();
        assert_eq!(
            composed.attr(&cube, "a").unwrap().value,
            Some(crate::value::Value::Int(1))
        );
        assert_eq!(
            composed.attr(&cube, "b").unwrap().value,
            Some(crate::value::Value::Int(2))
        );
    }

    #[test]
    fn variant_selection_picks_override() {
        let mut root = StageData::new();
        let cube = parse("/World/Cube").unwrap();
        root.define(&cube, "Mesh");
        // 给 blue 候选放一个子节点覆盖
        let blue_child = parse("/World/Cube/Paint").unwrap();
        {
            let node = root.prims.get_mut(&cube).unwrap();
            node.variant_sets
                .entry("look".into())
                .or_default()
                .variants
                .entry("blue".into())
                .or_default()
                .overrides
                .insert(blue_child.clone(), PrimData::new(PrimKind::Def, "Mesh"));
            node.variant_sets
                .entry("look".into())
                .or_default()
                .variants
                .entry("red".into())
                .or_default();
            node.variant_selections
                .insert("look".into(), "blue".into());
        }
        let composed = compose_layers(&[root]).unwrap();
        assert!(composed.contains(&parse("/World/Cube/Paint").unwrap()));
    }
}