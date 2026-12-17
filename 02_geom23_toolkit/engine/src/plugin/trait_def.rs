// USD 符合性待核：未过契约 §21 三闸
//! 是什么：插件契约。
//! 参数和返回：trait Plugin 的 manifest/register/ready/update/shutdown。
//! 一般用法：register 与 ready 必须分开。
//! 用在案例：暂无

use std::error::Error;
use std::fmt;
use std::time::Duration;

use super::manifest::{Manifest, PluginId};
use super::registry::Registry;

/// 每帧 `update` 的返回值：是否请求退出。
///
/// 聚合规则：任一插件返回 `RequestExit`，本帧剩余插件**仍然执行完**，下一帧再走退出流程。
/// 中途打断会让另一半插件处于半更新状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    RequestExit,
}

/// 插件生命周期的所有失败面。
///
/// 变体刻意拆细：启动失败要能一眼看出是「清单写错」还是「代码里注册错」。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginError {
    /// 找不到这个插件（依赖缺失或按 id 查不到）。
    NotFound,
    /// 插件 id 重复，或同一扩展点里 id 重复，或独占扩展点已有实现。
    Duplicate,
    /// 注册到未声明的扩展点——名字打错，注册「成功」但永远没人取，是最隐蔽的一类错误。
    UndeclaredPoint(&'static str),
    /// 依赖的插件不存在（未链接进来或被禁用）。
    MissingDep(PluginId),
    /// 依赖环。带上环的**完整节点序列**（首尾重复），不挑一个断开。
    Cycle(Vec<PluginId>),
    /// 宿主 API major 不兼容。拒绝必须发生在调用任何插件函数之前。
    Version {
        plugin: PluginId,
        need: (u32, u32, u32),
        got: (u32, u32, u32),
    },
    /// 插件自己的 `register` / `ready` 返回了失败（原因由插件给）。
    Failed(&'static str),
    /// 注册表已 `freeze`，不再接受注册。
    Frozen,
    /// 同一扩展点上注册了另一种类型（`get_all` 会取回空列表，所以必须在这里炸）。
    Mismatch { point: &'static str },
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("插件不存在"),
            Self::Duplicate => f.write_str("插件或扩展点条目重复"),
            Self::UndeclaredPoint(point) => write!(f, "扩展点未声明：{point}"),
            Self::MissingDep(dep) => write!(f, "依赖的插件不存在：{dep}"),
            Self::Cycle(path) => {
                f.write_str("依赖环：")?;
                for (i, id) in path.iter().enumerate() {
                    if i > 0 {
                        f.write_str("→")?;
                    }
                    write!(f, "{id}")?;
                }
                Ok(())
            }
            Self::Version { plugin, need, got } => write!(
                f,
                "插件 {plugin} 需要宿主 API {}.{}.{}，当前是 {}.{}.{}",
                need.0, need.1, need.2, got.0, got.1, got.2
            ),
            Self::Failed(why) => write!(f, "插件失败：{why}"),
            Self::Frozen => f.write_str("注册表已冻结，禁止再注册"),
            Self::Mismatch { point } => write!(f, "扩展点 {point} 上出现了不同类型的实现"),
        }
    }
}

impl Error for PluginError {}

/// 一个插件：清单 + 四个生命周期钩子 + 关闭。
///
/// 插件的状态归自己；所有跨插件可见的东西必须通过 `Ctx`（资源句柄、文档、选择集、
/// 命令队列）。直接持有另一个插件的 `&mut` 是不可能的——借用检查器会拒绝，
/// 所以这条不是纪律要求，是类型系统的强制。
pub trait Plugin: 'static {
    /// 纯数据，无副作用。启动第 1 步就把所有插件的清单收集完，任何代码都还没跑。
    fn manifest(&self) -> Manifest;

    /// 全员注册期：只往扩展点里塞实现，**不许取别人的**（那时别人还没注册完）。
    ///
    /// 失败必须由启动方整体撤销这个 owner 已塞进去的条目（§27），插件自己不用管。
    fn register(&self, _reg: &mut Registry) -> Result<(), PluginError> {
        Ok(())
    }

    /// 全员 `register` 完成之后调：此时看得到所有人的实现，可以分配资源、建立引用。
    fn ready(&mut self, _ctx: &super::context::Ctx<'_>) -> Result<(), PluginError> {
        Ok(())
    }

    /// 每帧。返回 `Flow` 而不是 `Result`：每帧都返回错误的插件应该在 `ready` 阶段就失败掉；
    /// 偶发失败走通知（`notify`）与故障（`fault`），不中断帧。
    ///
    /// `dt` 是**逻辑步长**，不是真实耗时（可能是 0，暂停时）。
    fn update(&mut self, _ctx: &super::context::Ctx<'_>, _dt: Duration) -> Flow {
        Flow::Continue
    }

    /// 退出时调一次，按启动顺序**逆序**。此后不再调这个插件的任何函数。
    fn shutdown(&mut self, _ctx: &super::context::Ctx<'_>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Silent;

    impl Plugin for Silent {
        fn manifest(&self) -> Manifest {
            Manifest::new(PluginId::from_static("demo.silent"), "Silent")
        }
    }

    #[test]
    fn default_hooks_are_noops_and_update_continues() {
        let mut plugin = Silent;
        assert!(plugin.register(&mut Registry::new()).is_ok());
        let commands = super::super::context::CommandQueue::new();
        let registry = Registry::new();
        let ctx = super::super::context::Ctx::new(&registry, &commands);
        assert!(plugin.ready(&ctx).is_ok());
        assert_eq!(plugin.update(&ctx, Duration::ZERO), Flow::Continue);
        plugin.shutdown(&ctx);
        assert_eq!(plugin.manifest().id.as_str(), "demo.silent");
    }

    #[test]
    fn cycle_error_prints_the_whole_sequence() {
        let err = PluginError::Cycle(vec![
            PluginId::from_static("a"),
            PluginId::from_static("b"),
            PluginId::from_static("c"),
            PluginId::from_static("a"),
        ]);
        assert_eq!(err.to_string(), "依赖环：a→b→c→a");
    }
}