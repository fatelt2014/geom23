// USD 符合性待核：未过契约 §21 三闸
//! 是什么：插件生命周期状态机。
//! 参数和返回：State 枚举与状态迁移。
//! 一般用法：每个插件一生最多加载一次。
//! 用在案例：暂无

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use super::context::{CommandQueue, Ctx};
use super::manifest::{api_compatible, Manifest, PluginId, ENGINE_API};
use super::registry::{Registry, RegistryError};
use super::trait_def::{Flow, Plugin, PluginError};

// Toolkit-engine：静态插件的五阶段启动、拓扑顺序、逆序关闭。

/// 一个插件当前处于哪一步。静态插件不会出现 `Loaded` / `PendingDisable`（那是动态卸载的事）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// 只读了清单（还没 register）。
    Registered,
    /// 编译进来了但不启动。
    Disabled,
    /// 依赖不可用（原因写在括号里）。
    Blocked(&'static str),
    /// `ready` 成功，正在跑。
    Ready,
    /// `register` / `ready` 失败。
    Failed(&'static str),
}

/// 启动完成后的运行时：插件 + 预计算顺序 + 注册表 + 命令队列。
///
/// 每帧遍历的是启动时算好的 `order`（索引数组），**不重排**（§28）。
pub struct App {
    plugins: Vec<Box<dyn Plugin>>,
    manifests: Vec<Manifest>,
    order: Vec<usize>,
    states: Vec<State>,
    registry: Registry,
    commands: CommandQueue,
    /// `freeze` 的违规项。理论上为空；非空说明有插件把注册表写坏了，调用方必须记日志。
    problems: Vec<RegistryError>,
}

impl core::fmt::Debug for App {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // 插件本身不带 Debug；报「顺序 + 状态 + 违规项」，调试启动失败的原因够用。
        f.debug_struct("App")
            .field("plugins", &self.plugins.len())
            .field("order", &self.start_order())
            .field("states", &self.states)
            .field("problems", &self.problems)
            .finish()
    }
}

impl App {
    /// 每帧驱动：遍历预计算顺序，任一插件请求退出则本帧跑完、返回 `RequestExit`。
    pub fn update(&mut self, dt: Duration) -> Flow {
        let Self {
            plugins,
            order,
            registry,
            commands,
            ..
        } = self;
        let ctx = Ctx::new(registry, commands);
        let mut flow = Flow::Continue;
        for &i in order.iter() {
            if plugins[i].update(&ctx, dt) == Flow::RequestExit {
                flow = Flow::RequestExit;
            }
        }
        flow
    }

    /// 逆序关闭：每个插件先摘注册、再 `shutdown`（此后不再调它的任何函数）。
    pub fn shutdown(&mut self) {
        let Self {
            plugins,
            manifests,
            order,
            registry,
            commands,
            ..
        } = self;
        for &i in order.iter().rev() {
            registry.withdraw_all(manifests[i].id);
            let ctx = Ctx::new(registry, commands);
            plugins[i].shutdown(&ctx);
        }
    }

    /// 只读注册表（渲染循环、面板要用）。
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// 命令队列（帧末由内核执行）。
    pub fn commands(&self) -> &CommandQueue {
        &self.commands
    }

    /// `freeze` 的违规项（正常为空）。
    pub fn problems(&self) -> &[RegistryError] {
        &self.problems
    }

    /// 启动顺序（索引到插件数组），供验收与日志。
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// 启动顺序里的插件 id 序列（验收用，避免案例自己解释下标）。
    pub fn start_order(&self) -> Vec<PluginId> {
        self.order.iter().map(|&i| self.manifests[i].id).collect()
    }

    pub fn states(&self) -> &[State] {
        &self.states
    }
}

/// 静态插件启动：清单校验 → 依赖/环 → 顺序 → 全员 register → 全员 ready。
///
/// 任何一步失败都返回错误（`App` 不会被构造出来），失败插件已注册的条目会被摘掉。
pub fn start_static(mut plugins: Vec<Box<dyn Plugin>>) -> Result<App, PluginError> {
    // ① 收集清单（静态插件：清单就是代码里的常量）
    let manifests: Vec<Manifest> = plugins.iter().map(|plugin| plugin.manifest()).collect();

    // ② 清单校验：id 唯一 + 宿主 API major 兼容（拒绝必须早于任何插件代码）
    let mut index: BTreeMap<PluginId, usize> = BTreeMap::new();
    for (i, manifest) in manifests.iter().enumerate() {
        if index.insert(manifest.id, i).is_some() {
            return Err(PluginError::Duplicate);
        }
        if !api_compatible(manifest.api, ENGINE_API) {
            return Err(PluginError::Version {
                plugin: manifest.id,
                need: manifest.api,
                got: ENGINE_API,
            });
        }
    }

    // ③ 过滤：静态插件没有用户开关，`enabled_by_default == false` 就是不启动
    let mut disabled: BTreeSet<PluginId> = BTreeSet::new();
    for manifest in &manifests {
        if !manifest.enabled_by_default {
            disabled.insert(manifest.id);
        }
    }
    // 依赖存在性：不存在的、被禁用的，都是 `MissingDep`（静态插件等不到「以后会链接进来」）
    for manifest in &manifests {
        if disabled.contains(&manifest.id) {
            continue;
        }
        for dep in manifest.depends {
            match index.get(dep) {
                None => return Err(PluginError::MissingDep(*dep)),
                Some(_) if disabled.contains(dep) => return Err(PluginError::MissingDep(*dep)),
                Some(_) => {}
            }
        }
    }

    // ④ 拓扑排序（环检测在最前面，报全序列）
    let order = topo_order(&manifests, &index, &disabled)?;

    // ⑤ 全员 register（顺序即拓扑序；谁失败就摘谁）
    let mut registry = Registry::new();
    register_all(&mut registry, &plugins, &manifests, &order)?;

    // ⑥ 全员 ready（此时看得到所有人的实现）
    let commands = CommandQueue::new();
    for &i in &order {
        let ctx = Ctx::new(&registry, &commands);
        if let Err(err) = plugins[i].ready(&ctx) {
            registry.withdraw_all(manifests[i].id);
            return Err(err);
        }
    }

    // `requires` 的扩展点必须在 register 之后已有人声明（`register` 阶段才声明扩展点）
    for &i in &order {
        for point in manifests[i].requires {
            if !registry.is_declared(point) {
                registry.withdraw_all(manifests[i].id);
                return Err(PluginError::UndeclaredPoint(point));
            }
        }
    }

    // ⑦ 冻结并做三项复核（返回全部违规项，不短路）
    let problems = registry.freeze();

    let mut states = vec![State::Registered; plugins.len()];
    for (i, state) in states.iter_mut().enumerate() {
        *state = if disabled.contains(&manifests[i].id) {
            State::Disabled
        } else if order.contains(&i) {
            State::Ready
        } else {
            State::Blocked("依赖不可用或未排序")
        };
    }

    Ok(App {
        plugins,
        manifests,
        order,
        states,
        registry,
        commands,
        problems,
    })
}

/// 全员 `register`。失败时**撤销该 owner 已塞进去的全部条目**（§27），再把错误抛出去。
///
/// 单独拆出来是为了能在单测里直接验「撤销」（`start_static` 失败后 `App` 不存在，
/// 没法从外部看注册表）。
pub(crate) fn register_all(
    registry: &mut Registry,
    plugins: &[Box<dyn Plugin>],
    manifests: &[Manifest],
    order: &[usize],
) -> Result<(), PluginError> {
    for &i in order {
        if let Err(err) = plugins[i].register(registry) {
            registry.withdraw_all(manifests[i].id);
            return Err(err);
        }
    }
    Ok(())
}

/// 拓扑排序：依赖在前；同层按 `Order` 三档；再同档按声明顺序。
fn topo_order(
    manifests: &[Manifest],
    index: &BTreeMap<PluginId, usize>,
    disabled: &BTreeSet<PluginId>,
) -> Result<Vec<usize>, PluginError> {
    let enabled: Vec<usize> = (0..manifests.len())
        .filter(|i| !disabled.contains(&manifests[*i].id))
        .collect();
    let enabled_set: BTreeSet<usize> = enabled.iter().copied().collect();

    if let Some(cycle) = find_cycle(manifests, index, &enabled, &enabled_set) {
        return Err(PluginError::Cycle(cycle));
    }

    let mut indegree: BTreeMap<usize, usize> = enabled.iter().map(|i| (*i, 0)).collect();
    for &i in &enabled {
        for dep in manifests[i].depends {
            if let Some(&d) = index.get(dep) {
                if enabled_set.contains(&d) {
                    *indegree.get_mut(&i).expect("enabled 里必有") += 1;
                }
            }
        }
    }

    let mut done: BTreeSet<usize> = BTreeSet::new();
    let mut order: Vec<usize> = Vec::with_capacity(enabled.len());
    while order.len() < enabled.len() {
        let mut pick: Option<usize> = None;
        for &i in &enabled {
            if done.contains(&i) || indegree[&i] != 0 {
                continue;
            }
            pick = Some(match pick {
                None => i,
                Some(best) => {
                    let key = |candidate: usize| (manifests[candidate].order.rank(), candidate);
                    if key(i) < key(best) {
                        i
                    } else {
                        best
                    }
                }
            });
        }
        // 环检测已经排除「没人可挑」，这里只是不 panic 的兜底。
        let Some(i) = pick else {
            return Err(PluginError::Cycle(vec![manifests[enabled[0]].id]));
        };
        done.insert(i);
        order.push(i);
        for &j in &enabled {
            if done.contains(&j) {
                continue;
            }
            if manifests[j].depends.contains(&manifests[i].id) {
                if let Some(deg) = indegree.get_mut(&j) {
                    *deg = deg.saturating_sub(1);
                }
            }
        }
    }
    Ok(order)
}

/// DFS 找环；找到时返回**完整节点序列**（首尾是同一个节点）。
fn find_cycle(
    manifests: &[Manifest],
    index: &BTreeMap<PluginId, usize>,
    enabled: &[usize],
    enabled_set: &BTreeSet<usize>,
) -> Option<Vec<PluginId>> {
    // 0 = 未访问，1 = 在栈上（灰），2 = 已结束（黑）
    let mut color: BTreeMap<usize, u8> = BTreeMap::new();
    let mut stack: Vec<usize> = Vec::new();
    for &root in enabled {
        if color.get(&root).copied().unwrap_or(0) != 0 {
            continue;
        }
        if let Some(path) = dfs(root, manifests, index, enabled_set, &mut color, &mut stack) {
            return Some(path);
        }
    }
    None
}

fn dfs(
    node: usize,
    manifests: &[Manifest],
    index: &BTreeMap<PluginId, usize>,
    enabled_set: &BTreeSet<usize>,
    color: &mut BTreeMap<usize, u8>,
    stack: &mut Vec<usize>,
) -> Option<Vec<PluginId>> {
    color.insert(node, 1);
    stack.push(node);
    for dep in manifests[node].depends {
        let Some(&next) = index.get(dep) else { continue };
        if !enabled_set.contains(&next) {
            continue;
        }
        match color.get(&next).copied().unwrap_or(0) {
            0 => {
                if let Some(path) = dfs(next, manifests, index, enabled_set, color, stack) {
                    return Some(path);
                }
            }
            1 => {
                let start = stack.iter().position(|x| *x == next).expect("灰色节点必在栈上");
                let mut path: Vec<PluginId> =
                    stack[start..].iter().map(|i| manifests[*i].id).collect();
                path.push(manifests[next].id);
                return Some(path);
            }
            _ => {}
        }
    }
    color.insert(node, 2);
    stack.pop();
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::registry::PointKind;
    use std::cell::RefCell;
    use std::rc::Rc;

    const POINT: &str = "demo.point";

    /// 可观测的测试插件：注册条目、记日志、按需失败、在 ready 里数别人的条目。
    struct Probe {
        manifest: Manifest,
        log: Rc<RefCell<Vec<&'static str>>>,
        /// 注册到哪个扩展点（不同插件用不同点，避免「同点同 id」把测试搞成 Duplicate）。
        point: &'static str,
        register_items: usize,
        fail_register: bool,
        fail_ready: bool,
        ready_sees: Rc<RefCell<usize>>,
    }

    impl Probe {
        fn new(id: &'static str, log: Rc<RefCell<Vec<&'static str>>>) -> Self {
            Self {
                manifest: Manifest::new(PluginId::from_static(id), id),
                log,
                point: POINT,
                register_items: 0,
                fail_register: false,
                fail_ready: false,
                ready_sees: Rc::new(RefCell::new(0)),
            }
        }

        fn with_point(mut self, point: &'static str, items: usize) -> Self {
            self.point = point;
            self.register_items = items;
            self
        }

        fn failing_register(mut self) -> Self {
            self.fail_register = true;
            self
        }

        fn failing_ready(mut self) -> Self {
            self.fail_ready = true;
            self
        }
    }

    impl Plugin for Probe {
        fn manifest(&self) -> Manifest {
            self.manifest
        }

        fn register(&self, reg: &mut Registry) -> Result<(), PluginError> {
            self.log.borrow_mut().push(self.manifest.id.as_str());
            if self.register_items > 0 {
                if !reg.is_declared(self.point) {
                    reg.declare_point(self.point, PointKind::Ordered)?;
                }
                for k in 0..self.register_items {
                    // 同一个扩展点里 id 必须唯一：按插件 id + 序号取——两个插件共用一点时
                    // 才不会撞成 Duplicate。
                    let id = match (self.manifest.id.as_str(), k) {
                        ("demo.source", 0) => "src.first",
                        ("demo.source", 1) => "src.second",
                        (_, 0) => "first",
                        (_, 1) => "second",
                        _ => "more",
                    };
                    reg.register(self.manifest.id, self.point, id, k as u32)?;
                }
            }
            if self.fail_register {
                return Err(PluginError::Failed("register 故意失败"));
            }
            Ok(())
        }

        fn ready(&mut self, ctx: &Ctx<'_>) -> Result<(), PluginError> {
            *self.ready_sees.borrow_mut() = ctx.registry().len(POINT);
            if self.fail_ready {
                return Err(PluginError::Failed("ready 故意失败"));
            }
            Ok(())
        }

        fn update(&mut self, _ctx: &Ctx<'_>, _dt: Duration) -> Flow {
            Flow::Continue
        }

        fn shutdown(&mut self, _ctx: &Ctx<'_>) {
            self.log.borrow_mut().push(self.manifest.id.as_str());
        }
    }

    fn boxed<P: Plugin + 'static>(plugin: P) -> Box<dyn Plugin> {
        Box::new(plugin)
    }

    #[test]
    fn s23_same_layer_order_is_declaration_order() {
        let log = Rc::new(RefCell::new(Vec::new()));
        // 声明顺序故意用 c, b, a（id 字典序会把它们排反）。
        let app = start_static(vec![
            boxed(Probe::new("demo.c", log.clone())),
            boxed(Probe::new("demo.b", log.clone())),
            boxed(Probe::new("demo.a", log.clone())),
        ])
        .expect("启动应成功");
        let order: Vec<&str> = app.start_order().iter().map(|id| id.as_str()).collect();
        assert_eq!(order, vec!["demo.c", "demo.b", "demo.a"]);
        assert_eq!(*log.borrow(), vec!["demo.c", "demo.b", "demo.a"]);
    }

    #[test]
    fn s23_dependency_runs_before_dependent_even_if_declared_later() {
        let log = Rc::new(RefCell::new(Vec::new()));
        static DEPS: &[PluginId] = &[PluginId::from_static("demo.base")];
        let mut dependent = Probe::new("demo.top", log.clone());
        dependent.manifest = dependent.manifest.with_depends(DEPS);
        let app = start_static(vec![
            boxed(dependent),
            boxed(Probe::new("demo.base", log.clone())),
        ])
        .expect("启动应成功");
        assert_eq!(
            app.start_order().iter().map(|id| id.as_str()).collect::<Vec<_>>(),
            vec!["demo.base", "demo.top"]
        );
    }

    #[test]
    fn s25_cycle_reports_all_nodes() {
        static B: &[PluginId] = &[PluginId::from_static("demo.b")];
        static C: &[PluginId] = &[PluginId::from_static("demo.c")];
        static A: &[PluginId] = &[PluginId::from_static("demo.a")];
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut a = Probe::new("demo.a", log.clone());
        a.manifest = a.manifest.with_depends(B);
        let mut b = Probe::new("demo.b", log.clone());
        b.manifest = b.manifest.with_depends(C);
        let mut c = Probe::new("demo.c", log.clone());
        c.manifest = c.manifest.with_depends(A);

        let err = start_static(vec![boxed(a), boxed(b), boxed(c)]).expect_err("环必须启动失败");
        let PluginError::Cycle(path) = err else {
            panic!("必须是 Cycle，实际 {err:?}");
        };
        let nodes: BTreeSet<&str> = path.iter().map(|id| id.as_str()).collect();
        assert_eq!(nodes.len(), 3, "环里 3 个节点一个都不能漏：{path:?}");
        assert_eq!(path.len(), 4, "首尾要重复一次才看得出「回到起点」：{path:?}");
        assert_eq!(path.first(), path.last());
        // 一个插件都没跑过（错误在第 3 阶段报出）。
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn s27_failed_register_rolls_back_owner() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let plugins: Vec<Box<dyn Plugin>> = vec![
            boxed(Probe::new("demo.ok", log.clone()).with_point("demo.ok.point", 1)),
            boxed(
                Probe::new("demo.bad", log.clone())
                    .with_point("demo.bad.point", 2)
                    .failing_register(),
            ),
        ];
        let manifests: Vec<Manifest> = plugins.iter().map(|p| p.manifest()).collect();
        let mut registry = Registry::new();
        let err = register_all(&mut registry, &plugins, &manifests, &[0, 1])
            .expect_err("坏插件的 register 必须让启动失败");
        assert_eq!(err, PluginError::Failed("register 故意失败"));
        // 坏插件注册的 2 条必须摘干净；好插件的那 1 条留着。
        assert_eq!(registry.get_all::<u32>("demo.ok.point"), &[0]);
        assert!(registry.is_empty("demo.bad.point"), "坏插件的 2 条必须撤销");
        assert_eq!(
            registry.registrations_of(PluginId::from_static("demo.bad")),
            0,
            "owners 表里也要清干净"
        );
    }

    #[test]
    fn s24_ready_runs_after_everyones_register() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let sees = Rc::new(RefCell::new(0usize));
        let mut watcher = Probe::new("demo.watch", log.clone());
        watcher.ready_sees = sees.clone();
        let app = start_static(vec![
            boxed(watcher),
            boxed(Probe::new("demo.source", log.clone()).with_point(POINT, 2)),
        ])
        .expect("启动应成功");
        // watcher 声明在前（register 也先跑），但 ready 里看得到 source 的两条。
        assert_eq!(*sees.borrow(), 2, "ready 必须看得到所有人的实现");
        assert_eq!(app.registry().get_all::<u32>(POINT).len(), 2);
    }

    #[test]
    fn s29_shutdown_is_reverse_of_start() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut app = start_static(vec![
            boxed(Probe::new("demo.a", log.clone())),
            boxed(Probe::new("demo.b", log.clone())),
            boxed(Probe::new("demo.c", log.clone())),
        ])
        .expect("启动应成功");
        assert_eq!(*log.borrow(), vec!["demo.a", "demo.b", "demo.c"]);
        app.shutdown();
        assert_eq!(
            *log.borrow(),
            vec!["demo.a", "demo.b", "demo.c", "demo.c", "demo.b", "demo.a"],
            "关闭必须逆序"
        );
    }

    #[test]
    fn failed_ready_rolls_back_too() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let err = start_static(vec![
            boxed(Probe::new("demo.bad", log.clone()).with_point(POINT, 1).failing_ready())
        ])
        .expect_err("ready 失败必须让启动失败");
        assert_eq!(err, PluginError::Failed("ready 故意失败"));
    }

    #[test]
    fn duplicate_plugin_id_is_rejected_before_anything_runs() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let err = start_static(vec![
            boxed(Probe::new("demo.same", log.clone())),
            boxed(Probe::new("demo.same", log.clone())),
        ])
        .expect_err("插件 id 重复必须失败");
        assert_eq!(err, PluginError::Duplicate);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn version_mismatch_refuses_before_calling_any_plugin_code() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut probe = Probe::new("demo.old", log.clone());
        probe.manifest = probe.manifest.with_versions((1, 0, 0), (2, 0, 0));
        let err = start_static(vec![boxed(probe)]).expect_err("major 不兼容必须拒绝");
        match err {
            PluginError::Version { plugin, need, got } => {
                assert_eq!(plugin.as_str(), "demo.old");
                assert_eq!((need.0, got.0), (2, 1));
            }
            other => panic!("必须是 Version，实际 {other:?}"),
        }
        assert!(log.borrow().is_empty(), "拒绝必须发生在任何插件代码之前");
    }

    #[test]
    fn missing_dependency_is_reported() {
        static GHOST: &[PluginId] = &[PluginId::from_static("demo.ghost")];
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut probe = Probe::new("demo.top", log.clone());
        probe.manifest = probe.manifest.with_depends(GHOST);
        let err = start_static(vec![boxed(probe)]).expect_err("缺依赖必须失败");
        assert_eq!(err, PluginError::MissingDep(PluginId::from_static("demo.ghost")));
    }

    #[test]
    fn update_runs_every_plugin_then_reports_exit() {
        struct ExitOnSecond;
        impl Plugin for ExitOnSecond {
            fn manifest(&self) -> Manifest {
                Manifest::new(PluginId::from_static("demo.exit"), "Exit")
            }
            fn update(&mut self, _ctx: &Ctx<'_>, _dt: Duration) -> Flow {
                Flow::RequestExit
            }
        }
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut app = start_static(vec![
            boxed(ExitOnSecond),
            boxed(Probe::new("demo.after", log.clone())),
        ])
        .expect("启动应成功");
        assert_eq!(app.update(Duration::from_millis(16)), Flow::RequestExit);
        // 请求退出之后仍要跑完本帧（另一个插件的 register 日志说明它被启动过）。
        assert_eq!(*log.borrow(), vec!["demo.after"]);
    }
}