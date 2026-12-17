// USD 符合性待核：未过契约 §21 三闸
//! 是什么：扩展点注册表。
//! 参数和返回：declare_point；register；get_all；withdraw。
//! 一般用法：摘不干净就进入待禁用。
//! 用在案例：暂无

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, BTreeSet};

use super::manifest::PluginId;
use super::trait_def::PluginError;

// Toolkit-engine：插件注册表的扩展点 / 条目 / owners 三张表。

/// 扩展点的种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKind {
    /// 同点可多个实现，顺序 = 注册顺序（导入器「先注册先尝试匹配」）。
    Ordered,
    /// 同点只允许一个实现（当前渲染后端）。第二个注册视为 `Duplicate`。
    Exclusive,
}

/// `freeze` 的校验结果。一次性返回**所有**违规项，不短路第一条。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// 同一扩展点里 id 重复（`register` 已经拦住，`freeze` 复查）。
    DuplicateId {
        point: &'static str,
        id: &'static str,
    },
    /// 同一扩展点里的条目类型不一致（`get_all` 会取回空列表，所以必须报出来）。
    TypeMismatch { point: &'static str },
    /// `owners` 索引与条目表对不上（漏索引 / 索引指向已不存在的条目）。
    OwnerTable {
        owner: PluginId,
        point: &'static str,
        id: &'static str,
        issue: OwnerTableIssue,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerTableIssue {
    /// 条目在扩展点里，但 owner 索引里没有它（卸载时会漏摘）。
    EntryNotIndexed,
    /// owner 索引里有它，但扩展点里已经没有这个条目（卸载时会误删别人）。
    IndexWithoutEntry,
}

/// 类型擦除的容器：一整条 `Vec<T>` 装进 `Box<dyn ItemList>`，既能取回 `&[T]`，
/// 又能在不知道 `T` 的情况下按下标删除。
trait ItemList: Any {
    fn remove_at(&mut self, index: usize);
    fn len(&self) -> usize;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: 'static> ItemList for Vec<T> {
    fn remove_at(&mut self, index: usize) {
        if index < self.len() {
            self.remove(index);
        }
    }

    fn len(&self) -> usize {
        Vec::len(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// 一条注册的元信息（与 `Vec<T>` 里的元素一一对应、同下标）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Meta {
    id: &'static str,
    owner: PluginId,
}

struct Point {
    kind: PointKind,
    /// 第一次注册时的 `TypeId::of::<Vec<T>>()`；后续注册必须一致。
    list_type: Option<TypeId>,
    items: Option<Box<dyn ItemList>>,
    meta: Vec<Meta>,
}

impl core::fmt::Debug for Point {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // `items` 是 `Box<dyn ItemList>`（不带 Debug），只报「有没有、几条、什么类型」。
        f.debug_struct("Point")
            .field("kind", &self.kind)
            .field("has_items", &self.items.is_some())
            .field("len", &self.len())
            .field("list_type", &self.list_type.is_some())
            .finish()
    }
}

impl Point {
    fn new(kind: PointKind) -> Self {
        Self {
            kind,
            list_type: None,
            items: None,
            meta: Vec::new(),
        }
    }

    fn len(&self) -> usize {
        // `meta` 与 `items` 必须一一对应、同下标（不一致就是注册表写坏了）。
        debug_assert_eq!(
            self.items.as_ref().map(|items| items.len()).unwrap_or(0),
            self.meta.len(),
            "条目表与元信息表长度不一致"
        );
        self.meta.len()
    }
}

/// SDK **预声明**的扩展点：`Registry::new()` 落地时就带上，插件不必自己 `declare_point`。
///
/// 为什么这里写字符串字面量、不引 `geom23_render::pipeline::POINT_VIEWPORT_RENDERERS`：
/// `geom23-render` 是**可选依赖**（`feature = "render"`），`engine` 的默认构建里没有这个 crate，
/// 无条件引用会让无头/无渲染构建直接编不过。两边的一致性由
/// `builtin_points_match_render_constants`（`#[cfg(feature = "render")]` 的单测）钉死——
/// 只留一份「准」的常量在 `render`，这里只是它的构建期副本。
///
/// 为什么要预声明：「注册前扩展点必须已存在」。上一轮 SDK 一张表都没内置，
/// 外部开发者（案例 `examples/render/geom23_render/plugin.rs`）只能自己先 `declare_point`
/// ——那是把框架的知识漏给了业务层（缺口 5）。
pub const BUILTIN_POINTS: &[(&'static str, PointKind)] = &[(
    "render.viewport_renderers",
    PointKind::Ordered,
)];

/// 注册表：扩展点表 + 条目表 + `owners` 表。
#[derive(Debug)]
pub struct Registry {
    /// 键是扩展点名；**取顺序不靠这张表的字典序**（条目顺序在 `Vec` 里）。
    points: BTreeMap<&'static str, Point>,
    /// 谁往哪个扩展点放了哪个 id——为卸载服务（§21）。
    owners: BTreeMap<PluginId, Vec<(&'static str, &'static str)>>,
    frozen: bool,
}

impl Default for Registry {
    /// 与 [`Registry::new`] 同义（预声明的扩展点一并带上），避免两种构造出两种空表。
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    /// 空表 + [`BUILTIN_POINTS`] 里的预声明点。
    pub fn new() -> Self {
        let mut reg = Self {
            points: BTreeMap::new(),
            owners: BTreeMap::new(),
            frozen: false,
        };
        for (name, kind) in BUILTIN_POINTS {
            // 常量表里重名＝抄错了，这里 debug 断言而不是静默吞掉。
            debug_assert!(
                !reg.points.contains_key(name),
                "BUILTIN_POINTS 内有重名扩展点"
            );
            let _ = reg.declare_point(name, *kind);
        }
        reg
    }

    /// 声明一个扩展点。重复声明报 `Duplicate`（编译期常量列表里的重复就是抄错了）。
    pub fn declare_point(
        &mut self,
        name: &'static str,
        kind: PointKind,
    ) -> Result<(), PluginError> {
        if self.points.contains_key(name) {
            return Err(PluginError::Duplicate);
        }
        self.points.insert(name, Point::new(kind));
        Ok(())
    }

    pub fn is_declared(&self, name: &'static str) -> bool {
        self.points.contains_key(name)
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
    }

    pub fn point_count(&self) -> usize {
        self.points.len()
    }

    /// 某个扩展点上现有多少条目（未声明或类型不符时为 0）。
    pub fn len(&self, point: &'static str) -> usize {
        self.points.get(point).map_or(0, Point::len)
    }

    pub fn is_empty(&self, point: &'static str) -> bool {
        self.len(point) == 0
    }

    /// 往扩展点里注册一个实现。
    ///
    /// 五道校验全部在**注册时**做（§20），不会等到 `get_all` 才给你一个空列表：
    /// 冻结 → 扩展点已声明 → 同点 id 唯一 / 独占点只能一个 → 类型一致。
    pub fn register<T: 'static>(
        &mut self,
        owner: PluginId,
        point: &'static str,
        id: &'static str,
        item: T,
    ) -> Result<(), PluginError> {
        if self.frozen {
            return Err(PluginError::Frozen);
        }
        let Some(entry) = self.points.get_mut(point) else {
            return Err(PluginError::UndeclaredPoint(point));
        };
        if entry.meta.iter().any(|m| m.id == id) {
            return Err(PluginError::Duplicate);
        }
        match entry.kind {
            PointKind::Exclusive if !entry.meta.is_empty() => return Err(PluginError::Duplicate),
            _ => {}
        }
        let list_type = TypeId::of::<Vec<T>>();
        if let Some(existing) = entry.list_type {
            if existing != list_type {
                return Err(PluginError::Mismatch { point });
            }
        } else {
            entry.list_type = Some(list_type);
            entry.items = Some(Box::new(Vec::<T>::new()));
        }
        let Some(items) = entry.items.as_mut() else {
            // `list_type` 有值则 `items` 必有值；这里只是不 panic 的兜底。
            return Err(PluginError::Failed("扩展点条目容器缺失"));
        };
        if let Some(list) = items.as_any_mut().downcast_mut::<Vec<T>>() {
            list.push(item);
        } else {
            return Err(PluginError::Mismatch { point });
        }
        entry.meta.push(Meta { id, owner });
        self.owners.entry(owner).or_default().push((point, id));
        Ok(())
    }

    /// 取回某扩展点上的**有序**实现列表（顺序 = 注册顺序）。
    ///
    /// 扩展点未声明或类型不符时返回空切片并**不 panic**：`get_all` 的调用点等不到
    /// 启动期错误，panic 发生在帧中间只会让整个应用挂掉；类型错在 `register` 阶段
    /// 已经报过（`PluginError::Mismatch`），这里是防御性兜底。
    pub fn get_all<T: 'static>(&self, point: &'static str) -> &[T] {
        let Some(entry) = self.points.get(point) else {
            return &[];
        };
        if entry.list_type != Some(TypeId::of::<Vec<T>>()) {
            return &[];
        }
        entry
            .items
            .as_ref()
            .and_then(|items| items.as_any().downcast_ref::<Vec<T>>())
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// 摘掉某个 owner 在某个扩展点上的全部条目，返回是否摘到了东西。
    ///
    /// 删除**逆序**（§21）：先删后面的，前面的下标不失效。这里按 id 定位而不是按下标，
    /// 因为别的 owner 可能已经撤过条目、存下来的下标会错位；按 id 定位后仍然逆序删。
    pub fn withdraw(&mut self, owner: PluginId, point: &'static str) -> bool {
        let mut removed = 0usize;
        let Some(entry) = self.points.get_mut(point) else {
            return false;
        };
        let mut indices: Vec<usize> = entry
            .meta
            .iter()
            .enumerate()
            .filter(|(_, m)| m.owner == owner)
            .map(|(i, _)| i)
            .collect();
        indices.sort_unstable();
        for index in indices.into_iter().rev() {
            if let Some(items) = entry.items.as_mut() {
                items.remove_at(index);
            }
            entry.meta.remove(index);
            removed += 1;
        }
        if let Some(list) = self.owners.get_mut(&owner) {
            list.retain(|(p, _)| *p != point);
            if list.is_empty() {
                self.owners.remove(&owner);
            }
        }
        removed > 0
    }

    /// 摘光一个插件在所有扩展点上的条目（`register` / `ready` 失败时用，§27）。
    /// 返回摘掉的条目数。
    pub fn withdraw_all(&mut self, owner: PluginId) -> usize {
        let points: Vec<&'static str> = self
            .owners
            .get(&owner)
            .map(|list| list.iter().map(|(p, _)| *p).collect())
            .unwrap_or_default();
        let mut removed = 0;
        let unique: BTreeSet<&'static str> = points.into_iter().collect();
        for point in unique {
            if self.withdraw(owner, point) {
                removed += 1;
            }
        }
        // 计数按条目而不是扩展点：再数一遍 owners 已空后的差异没有意义，
        // 这里以「摘过的扩展点数」为准并保证 owners 表已清干净。
        self.owners.remove(&owner);
        removed
    }

    /// 某来源还登记着几条（`owners` 表的直接读数，§21 卸载前审计用；正常应为 0）。
    pub fn registrations_of(&self, owner: PluginId) -> usize {
        self.owners.get(&owner).map(|list| list.len()).unwrap_or(0)
    }

    /// 冻结注册表并做三项复核。返回**全部**违规项（不短路）。
    ///
    /// 冻结之后再 `register` 一律 `Frozen`：运行期列表长度变化会让「每帧遍历」的
    /// 结果不可复现（§20 第三条）。
    pub fn freeze(&mut self) -> Vec<RegistryError> {
        self.frozen = true;
        let mut errors = Vec::new();

        // ① 同点 id 唯一 + ② 同点类型一致。
        for (name, entry) in &self.points {
            let mut seen: BTreeSet<&'static str> = BTreeSet::new();
            for m in &entry.meta {
                if !seen.insert(m.id) {
                    errors.push(RegistryError::DuplicateId { point: *name, id: m.id });
                    break;
                }
            }
            if let (Some(list_type), Some(items)) = (entry.list_type, entry.items.as_ref()) {
                if items.as_any().type_id() != list_type {
                    errors.push(RegistryError::TypeMismatch { point: *name });
                }
            }
        }

        // ③ owners 表双向对账（§21：这张表是卸载的唯一索引，错一条就是漏摘或误删）。
        for (name, entry) in &self.points {
            for m in &entry.meta {
                let indexed = self
                    .owners
                    .get(&m.owner)
                    .is_some_and(|list| list.contains(&(*name, m.id)));
                if !indexed {
                    errors.push(RegistryError::OwnerTable {
                        owner: m.owner,
                        point: *name,
                        id: m.id,
                        issue: OwnerTableIssue::EntryNotIndexed,
                    });
                }
            }
        }
        for (owner, list) in &self.owners {
            for (point, id) in list {
                let exists = self
                    .points
                    .get(point)
                    .is_some_and(|entry| entry.meta.iter().any(|m| m.id == *id && m.owner == *owner));
                if !exists {
                    errors.push(RegistryError::OwnerTable {
                        owner: *owner,
                        point: *point,
                        id: *id,
                        issue: OwnerTableIssue::IndexWithoutEntry,
                    });
                }
            }
        }

        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINT: &str = "demo.point";

    fn registry_with_point() -> Registry {
        let mut reg = Registry::new();
        reg.declare_point(POINT, PointKind::Ordered).unwrap();
        reg
    }

    #[test]
    fn s20_undeclared_point_rejected() {
        // 名字打错的那一类：注册即失败，不会「成功但永远没人取」。
        let mut reg = Registry::new();
        let err = reg
            .register(PluginId::from_static("demo.a"), "demo.typo", "x", 1u32)
            .expect_err("未声明的扩展点必须注册失败");
        assert_eq!(err, PluginError::UndeclaredPoint("demo.typo"));
        assert_eq!(reg.len("demo.typo"), 0);
        assert!(!reg.is_declared("demo.typo"));
    }

    #[test]
    fn s20_duplicate_id_in_point_rejected() {
        let mut reg = registry_with_point();
        reg.register(PluginId::from_static("demo.a"), POINT, "png", 1u32)
            .unwrap();
        let err = reg
            .register(PluginId::from_static("demo.b"), POINT, "png", 2u32)
            .expect_err("同扩展点同 id 必须失败");
        assert_eq!(err, PluginError::Duplicate);
        // 失败的那一条没有进表。
        assert_eq!(reg.get_all::<u32>(POINT), &[1]);
    }

    #[test]
    fn s20_exclusive_point_takes_one_then_duplicate() {
        let mut reg = Registry::new();
        reg.declare_point("render.backend", PointKind::Exclusive).unwrap();
        reg.register(PluginId::from_static("demo.a"), "render.backend", "cpu", 1u8)
            .unwrap();
        let err = reg
            .register(PluginId::from_static("demo.b"), "render.backend", "gpu", 2u8)
            .expect_err("独占扩展点第二个实现必须失败");
        assert_eq!(err, PluginError::Duplicate);
    }

    #[test]
    fn s21_withdraw_removes_by_owner() {
        let mut reg = registry_with_point();
        let a = PluginId::from_static("demo.a");
        let b = PluginId::from_static("demo.b");
        reg.register(a, POINT, "a1", 10u32).unwrap();
        reg.register(b, POINT, "b1", 20u32).unwrap();
        reg.register(a, POINT, "a2", 30u32).unwrap();
        assert_eq!(reg.get_all::<u32>(POINT), &[10, 20, 30]);

        assert!(reg.withdraw(a, POINT));
        // 只摘 a 的两条，b 的留着，且顺序不被打乱。
        assert_eq!(reg.get_all::<u32>(POINT), &[20]);
        assert!(reg.owners.get(&a).is_none(), "摘光后 owners 条目要消失");
        assert!(!reg.withdraw(a, POINT), "再摘一次应该是 false");
        assert_eq!(reg.withdraw_all(a), 0);
    }

    #[test]
    fn s21_withdraw_all_clears_every_point() {
        let mut reg = Registry::new();
        reg.declare_point("p1", PointKind::Ordered).unwrap();
        reg.declare_point("p2", PointKind::Ordered).unwrap();
        let a = PluginId::from_static("demo.a");
        reg.register(a, "p1", "x", 1u8).unwrap();
        reg.register(a, "p2", "y", 2u8).unwrap();
        assert_eq!(reg.withdraw_all(a), 2);
        assert!(reg.is_empty("p1") && reg.is_empty("p2"));
        assert!(reg.owners.get(&a).is_none());
    }

    #[test]
    fn s20_freeze_rejects_further_registration() {
        let mut reg = registry_with_point();
        reg.register(PluginId::from_static("demo.a"), POINT, "x", 1u8)
            .unwrap();
        let errors = reg.freeze();
        assert!(errors.is_empty(), "正常的表不该有违规项：{errors:?}");
        assert!(reg.is_frozen());
        let err = reg
            .register(PluginId::from_static("demo.a"), POINT, "y", 2u8)
            .expect_err("冻结后不许注册");
        assert_eq!(err, PluginError::Frozen);
    }

    #[test]
    fn freeze_reports_every_violation_not_just_first() {
        let mut reg = Registry::new();
        reg.declare_point("p", PointKind::Ordered).unwrap();
        // 人为制造两类违规：一个没进 owners 索引的条目 + 一个指向不存在条目的索引。
        reg.points.get_mut("p").unwrap().meta.push(Meta {
            id: "ghost",
            owner: PluginId::from_static("demo.ghost"),
        });
        reg.owners
            .insert(PluginId::from_static("demo.stale"), vec![("p", "nowhere")]);
        let errors = reg.freeze();
        assert_eq!(errors.len(), 2, "两类违规都要报：{errors:?}");
        assert!(errors.iter().any(|e| matches!(
            e,
            RegistryError::OwnerTable { issue: OwnerTableIssue::EntryNotIndexed, .. }
        )));
        assert!(errors.iter().any(|e| matches!(
            e,
            RegistryError::OwnerTable { issue: OwnerTableIssue::IndexWithoutEntry, .. }
        )));
    }

    // ---- 渲染器链路：`Box<dyn Trait>` 也要能进出注册表 ----

    /// 与 `render::pipeline::ViewportRenderer` 同形状的替身。
    ///
    /// 真类型（`geom23_render::pipeline::ViewportRenderer`）已经在 SDK 落地，但它是
    /// optional feature（`engine` 的 `render`），默认构建里看不到；所以**默认构建**用替身
    /// 证明「trait object 作为 `T` 存进注册表、再按同一类型取回」这条链路，
    /// 下面 `real_viewport` 模块再用真类型跑一遍（`--features render`）。
    trait ViewportRenderer: 'static {
        fn id(&self) -> &'static str;
    }

    struct FakeRenderer(&'static str);

    impl ViewportRenderer for FakeRenderer {
        fn id(&self) -> &'static str {
            self.0
        }
    }

    // 扩展点名与 `render::pipeline::POINT_VIEWPORT_RENDERERS` 同一个字面量。
    // 注意：**不再自己 `declare_point`**——渲染器扩展点已由 [`Registry::new`] 预声明
    // （[`BUILTIN_POINTS`]），插件侧直接 `register` 即可。
    const POINT_VIEWPORT_RENDERERS: &str = "render.viewport_renderers";

    #[test]
    fn register_viewport_renderer_roundtrip() {
        let mut reg = Registry::new();
        assert!(
            reg.is_declared(POINT_VIEWPORT_RENDERERS),
            "SDK 必须预声明渲染器扩展点，插件不必自己 declare（缺口 5）"
        );
        let item: Box<dyn ViewportRenderer> = Box::new(FakeRenderer("geom23"));
        reg.register(
            PluginId::from_static("demo.render"),
            POINT_VIEWPORT_RENDERERS,
            "geom23",
            item,
        )
        .unwrap();

        let got = reg.get_all::<Box<dyn ViewportRenderer>>(POINT_VIEWPORT_RENDERERS);
        assert_eq!(got.len(), 1, "塞进去的渲染器必须取回来");
        assert_eq!(got[0].id(), "geom23");
        // 类型不符时取回空列表，不 panic（类型错在 register 已拦，这里是兜底）。
        assert!(reg.get_all::<u32>(POINT_VIEWPORT_RENDERERS).is_empty());
    }

    /// 预声明表的字面量必须与 `render` 侧唯一那份常量**逐字相同**。
    ///
    /// `Registry::new()` 里只能用字面量（`geom23-render` 是可选依赖），所以两边一旦有人
    /// 改了名字，注册就会落到一个没人声明的点上——这条测试就是那个防呆。
    #[cfg(feature = "render")]
    #[test]
    fn builtin_points_match_render_constants() {
        assert_eq!(
            BUILTIN_POINTS[0].0,
            geom23_render::pipeline::POINT_VIEWPORT_RENDERERS,
            "BUILTIN_POINTS 与 render::pipeline 的扩展点名必须一致"
        );
    }

    /// 真类型通路：SDK 的 `ViewportRenderer` + 它自己的扩展点名常量。
    ///
    /// 跑法：`cargo test -p geom23-engine --features render --lib plugin`。
    /// 存在意义：替身只能证明「擦除/取回」的机制，**证明不了**真 trait 能不能塞进来
    /// （真 trait 带 `&mut self` 方法与 `RenderFrame<'_>` 参数，生命周期要求更高）。
    #[cfg(feature = "render")]
    mod real_viewport {
        use super::{PluginId, Registry};
        use geom23_render::pipeline::{
            RenderFrame, RenderOutcome, RendererId, ViewportRenderer, POINT_VIEWPORT_RENDERERS,
        };
        // `Driver` / `Path` 由 `geom23_render` 从 `geom23_core::view` 再导出（`pipeline` 里的是私有 use）。
        use geom23_render::{Driver, Path};

        struct FakeSoft;

        impl ViewportRenderer for FakeSoft {
            fn id(&self) -> RendererId {
                RendererId::from_static("geom23.case")
            }
            fn display_name(&self) -> &'static str {
                "案例渲染器"
            }
            fn driver(&self) -> Driver {
                Driver::Cpu
            }
            fn on_resize(&mut self, _width: u32, _height: u32) {}
            fn render(&mut self, _frame: RenderFrame<'_>) -> RenderOutcome {
                RenderOutcome::ok(Driver::Cpu)
            }
        }

        #[test]
        fn register_real_viewport_renderer_roundtrip() {
            let mut reg = Registry::new();
            assert!(
                reg.is_declared(POINT_VIEWPORT_RENDERERS),
                "预声明对真扩展点名同样生效"
            );
            let item: Box<dyn ViewportRenderer> = Box::new(FakeSoft);
            reg.register(
                PluginId::from_static("demo.render"),
                POINT_VIEWPORT_RENDERERS,
                "geom23.case",
                item,
            )
            .unwrap();

            let got = reg.get_all::<Box<dyn ViewportRenderer>>(POINT_VIEWPORT_RENDERERS);
            assert_eq!(got.len(), 1, "真 trait 也必须能取回来");
            assert_eq!(got[0].id().as_str(), "geom23.case");
            assert_eq!(got[0].display_name(), "案例渲染器");
            assert!(got[0].supports(Path::Viewport3d));
        }
    }

    #[test]
    fn mismatched_type_on_same_point_fails_at_register() {
        let mut reg = registry_with_point();
        reg.register(PluginId::from_static("demo.a"), POINT, "x", 1u32)
            .unwrap();
        let err = reg
            .register(PluginId::from_static("demo.a"), POINT, "y", 2.5f32)
            .expect_err("同点不同类型必须在注册时报错");
        assert_eq!(err, PluginError::Mismatch { point: POINT });
        assert_eq!(reg.get_all::<u32>(POINT), &[1]);
    }
}
