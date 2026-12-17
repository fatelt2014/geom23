// USD 符合性待核：未过契约 §21 三闸
//! 是什么：插件上下文（只读）。
//! 参数和返回：Ctx 与 Caps 的只读视图。
//! 一般用法：修改走命令队列，不提供可变入口。
//! 用在案例：暂无

use std::cell::RefCell;

use super::registry::Registry;

// Toolkit-engine：插件上下文的只读能力 + 只写命令队列。

/// 一条文档修改命令（最小形状，见模块头「迁移点」）。
pub trait EditCommand: 'static {
    /// 显示在撤销菜单/历史面板上的名字（"移动 立方体"）。
    fn name(&self) -> &'static str;
}

/// 命令队列：插件只能往里提交，帧末由内核统一执行（§30）。
///
/// `push` 取 `&self`（内部 `RefCell`）：`update` 拿的是 `&Ctx`，多个插件同一帧共用
/// 一个上下文；不给它们 `&mut` 是刻意的——可写点只有这一个。
#[derive(Default)]
pub struct CommandQueue {
    queued: RefCell<Vec<Box<dyn EditCommand>>>,
}

impl core::fmt::Debug for CommandQueue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // 队列里装的是 `dyn EditCommand`（trait object 不带 Debug），只报长度与名字。
        f.debug_struct("CommandQueue")
            .field("len", &self.len())
            .field(
                "names",
                &self
                    .queued
                    .borrow()
                    .iter()
                    .map(|command| command.name())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl CommandQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, command: Box<dyn EditCommand>) {
        self.queued.borrow_mut().push(command);
    }

    pub fn len(&self) -> usize {
        self.queued.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.queued.borrow().is_empty()
    }

    /// 帧末取走全部命令（执行由 `edit` 那条线负责，本模块不执行）。
    pub fn drain(&self) -> Vec<Box<dyn EditCommand>> {
        core::mem::take(&mut *self.queued.borrow_mut())
    }
}

/// 能力分组：**字段**式注入，不是 `get::<T>()` 服务定位器（§31）。
///
/// 字段能被 grep 到：想知道某个插件用了什么能力，看它从 `ctx.caps()` 取了哪个字段。
#[derive(Clone, Copy, Debug)]
pub struct Caps<'a> {
    /// 已注册的扩展点（只读）。插件在 `ready` 之后才看得到别人的实现。
    pub registry: &'a Registry,
    /// 命令队列（只写：只能 `push` / 读长度，不能直接改文档）。
    pub commands: &'a CommandQueue,
}

/// 插件上下文：能力 + 延迟命令。
///
/// 没有 `&mut` 字段、没有 `&mut Registry` 的入口：想改世界只能提交命令。
#[derive(Clone, Copy, Debug)]
pub struct Ctx<'a> {
    caps: Caps<'a>,
}

impl<'a> Ctx<'a> {
    pub fn new(registry: &'a Registry, commands: &'a CommandQueue) -> Self {
        Self {
            caps: Caps { registry, commands },
        }
    }

    pub fn caps(&self) -> Caps<'a> {
        self.caps
    }

    /// 只读扩展点列表。返回 `&'a Registry`（与 `Ctx` 同寿）：插件可以把它存进
    /// 自己的字段，但不能通过它注册——`Registry::register` 要 `&mut self`。
    pub fn registry(&self) -> &'a Registry {
        self.caps.registry
    }

    /// 命令队列（唯一的写入口）。
    pub fn commands(&self) -> &'a CommandQueue {
        self.caps.commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::manifest::PluginId;
    use crate::plugin::registry::PointKind;

    struct MoveCube;

    impl EditCommand for MoveCube {
        fn name(&self) -> &'static str {
            "移动 立方体"
        }
    }

    #[test]
    fn s30_ctx_is_read_only_for_docs() {
        let mut reg = Registry::new();
        reg.declare_point("demo.point", PointKind::Ordered).unwrap();
        reg.register(PluginId::from_static("demo.a"), "demo.point", "x", 7u32)
            .unwrap();
        let queue = CommandQueue::new();
        let ctx = Ctx::new(&reg, &queue);

        // 读得到（只读借用，`&Registry`）。
        assert_eq!(ctx.registry().get_all::<u32>("demo.point"), &[7]);
        // 改不了：`Ctx` 里没有任何 `&mut`，`Registry::register` 需要 `&mut self`，
        // 借用检查器在编译期就拦住——这条「证明」是类型层面的，不是运行期断言。
        // 唯一能改世界的方式：
        ctx.commands().push(Box::new(MoveCube));
        assert_eq!(ctx.commands().len(), 1);
        assert_eq!(ctx.commands().drain()[0].name(), "移动 立方体");
        assert!(ctx.commands().is_empty());
        // 提交命令没有改变注册表（改文档只能发生在帧末执行命令时）。
        assert_eq!(ctx.registry().get_all::<u32>("demo.point"), &[7]);
    }

    #[test]
    fn caps_fields_are_grouped_not_service_lookup() {
        let reg = Registry::new();
        let queue = CommandQueue::new();
        let ctx = Ctx::new(&reg, &queue);
        let caps = ctx.caps();
        // 预声明点（`BUILTIN_POINTS`）让空表也至少有一点；这里只要求「没有业务点」。
        assert_eq!(caps.registry.point_count(), crate::plugin::registry::BUILTIN_POINTS.len());
        assert_eq!(caps.commands.len(), 0);
    }
}