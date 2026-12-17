// USD 符合性待核：未过契约 §21 三闸
//! 是什么：插件清单。
//! 参数和返回：Manifest 的键值对解析。
//! 一般用法：清单用 key = value，不引入 JSON 依赖。
//! 用在案例：暂无

use std::fmt;

use super::cost::CostBudget;

/// 宿主（engine）当前的插件 API 版本。插件 `Manifest.api` 的 major 必须与之相同。
pub const ENGINE_API: (u32, u32, u32) = (1, 0, 0);

/// 插件 id：`<组织>.<领域>.<具体>` 的字符串常量。
///
/// 为什么不用枚举：插件可以在下游项目里定义，枚举要求改本 crate 才能加插件，
/// 那就不是插件系统了。代价是拼错要到运行时才发现——所以依赖校验必须在跑任何
/// 插件代码之前做（`lifecycle::start_static` 第 3 步）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginId(&'static str);

impl PluginId {
    /// 只有 `'static` 字面量能当 id：运行期拼出来的字符串会在插件卸载后悬垂
    /// （注册表与 `owners` 表都要长期持有它）。
    pub const fn from_static(id: &'static str) -> Self {
        Self(id)
    }

    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// 同层顺序：三档，不是任意权重（任意权重会让「谁该在谁前面」变成无休止调参）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Order {
    /// 输入、时间。
    Early,
    /// 大多数。
    Normal,
    /// 渲染、UI。
    Late,
}

impl Order {
    /// 排序用的小整数（`BTreeMap` 的键不允许，所以显式给 rank）。
    pub const fn rank(self) -> u8 {
        match self {
            Self::Early => 0,
            Self::Normal => 1,
            Self::Late => 2,
        }
    }
}

/// 插件清单：纯数据，`manifest()` 不许有副作用。
///
/// 字段全 `'static`：静态插件编译期就定下来，注册表与 `owners` 表会长期持有其中的
/// 扩展点名与 id。
#[derive(Clone, Copy, Debug)]
pub struct Manifest {
    pub id: PluginId,
    /// 界面上的名字（可以带空格、中文）。
    pub name: &'static str,
    /// 插件自己的版本。
    pub version: (u32, u32, u32),
    /// 插件编译时依赖的宿主 API 版本；兼容只看 major。
    pub api: (u32, u32, u32),
    /// 必须存在的插件（插件级依赖）。
    pub depends: &'static [PluginId],
    /// 必须有实现的扩展点（能力级依赖；谁提供都行）。
    ///
    /// 是**扩展点名**（`&'static str`），不是插件 id：`requires` 关心的是「这个点上有没有东西」，
    /// 不关心是谁注册的（§38：`depends` 才是插件级焊死）。
    pub requires: &'static [&'static str],
    /// 我会往这些扩展点注册（只是声明，注册失败不算清单错误）。
    pub provides: &'static [&'static str],
    /// 同层顺序。
    pub order: Order,
    /// 静态插件没有用户开关；`false` 表示「编译进来了但不启动」（§16 的例外）。
    pub enabled_by_default: bool,
    /// 申报的开销预算（#38）；不申报即 [`CostBudget::unlimited`]。
    pub budget: CostBudget,
}

impl Manifest {
    /// 最小清单：版本 1.0.0、宿主 API 1.0.0、无依赖、`Normal`、默认启用。
    pub const fn new(id: PluginId, name: &'static str) -> Self {
        Self {
            id,
            name,
            version: (1, 0, 0),
            api: ENGINE_API,
            depends: &[],
            requires: &[],
            provides: &[],
            order: Order::Normal,
            enabled_by_default: true,
            budget: CostBudget::unlimited(),
        }
    }

    pub const fn with_versions(mut self, version: (u32, u32, u32), api: (u32, u32, u32)) -> Self {
        self.version = version;
        self.api = api;
        self
    }

    pub const fn with_depends(mut self, depends: &'static [PluginId]) -> Self {
        self.depends = depends;
        self
    }

    pub const fn with_requires(mut self, requires: &'static [&'static str]) -> Self {
        self.requires = requires;
        self
    }

    pub const fn with_provides(mut self, provides: &'static [&'static str]) -> Self {
        self.provides = provides;
        self
    }

    pub const fn with_order(mut self, order: Order) -> Self {
        self.order = order;
        self
    }

    /// 编译进来了但不启动（静态插件没有用户开关，这是唯一的「预置关闭」）。
    pub const fn disabled_by_default(mut self) -> Self {
        self.enabled_by_default = false;
        self
    }

    /// 申报开销预算（#38）：不调就是不设限。
    pub const fn with_budget(mut self, budget: CostBudget) -> Self {
        self.budget = budget;
        self
    }
}

/// 版本兼容：**只看 major**。`(1,9,0)` 的宿主能跑 `(1,2,3)` 的插件——尾部追加的能力，
/// 旧插件少读几个字段不致命；major 不同则拒绝，且拒绝必须发生在调用任何插件函数之前。
pub const fn api_compatible(plugin: (u32, u32, u32), host: (u32, u32, u32)) -> bool {
    plugin.0 == host.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_manifest_is_normal_and_enabled() {
        let m = Manifest::new(PluginId::from_static("demo.plugin"), "Demo");
        assert_eq!(m.version, (1, 0, 0));
        assert_eq!(m.api, ENGINE_API);
        assert!(m.depends.is_empty() && m.requires.is_empty() && m.provides.is_empty());
        assert_eq!(m.order, Order::Normal);
        assert!(m.enabled_by_default);
    }

    #[test]
    fn major_version_is_the_only_compatibility_gate() {
        assert!(api_compatible((1, 9, 0), (1, 0, 0)));
        assert!(api_compatible((1, 0, 0), (1, 9, 9)));
        assert!(!api_compatible((2, 0, 0), (1, 0, 0)));
        assert!(!api_compatible((0, 9, 9), (1, 0, 0)));
    }

    #[test]
    fn order_ranks_are_early_then_normal_then_late() {
        assert!(Order::Early.rank() < Order::Normal.rank());
        assert!(Order::Normal.rank() < Order::Late.rank());
        assert_eq!(Order::Late.rank(), 2);
    }
}