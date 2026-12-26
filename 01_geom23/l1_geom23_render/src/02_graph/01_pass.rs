//! RenderGraph 的 pass 描述（`渲染器内核.md` §4「RenderGraph」）。
//!
//! 一张图由若干 pass 组成，pass 之间只有两种关系：**按名字依赖**与**读写同一份资源**。
//! 本层只描述「谁先谁后、碰哪些资源」，不描述「怎么画」——后者的入口由
//! [`crate::graph_exec::PassExecutor`] 交给各渲染器实现。

/// pass 种类。
///
/// 口径说明：设计文档尚未给出 pass 分类表（`渲染器内核.md` 是空文件，缺口已登记看板），
/// 这里只保留最小集合，避免自造；新增分类必须一次带口径。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassKind {
    /// 几何（顶点处理、光栅化本体的输入整理）。
    Geometry,
    /// 着色（材质求值、光照）。
    Shading,
    /// 合成（图层、后处理）。
    Composite,
    /// 路径追踪（光追核心派发）。
    RayTrace,
    /// 其它（实现方自定，名字写进 `PassDesc.name`）。
    Custom,
}

/// 一次资源使用方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassUse {
    /// 只读。
    Read,
    /// 写（内容由本 pass 产生，之前内容作废）。
    Write,
    /// 清屏。
    Clear,
    /// 读写（读改写）。
    ReadWrite,
}

/// 一份被读写目标的标识（图内的名字，不跨 crate）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResourceId(pub &'static str);

/// 一个 pass 的描述。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassDesc {
    /// pass 名，图内唯一（重名在 [`crate::graph::Graph::compile`] 报 `DuplicatePass`）。
    pub name: &'static str,
    /// pass 种类。
    pub kind: PassKind,
    /// 本 pass 用到的资源与方式；顺序即声明顺序，不参与排序。
    pub uses: Vec<(ResourceId, PassUse)>,
    /// 必须先跑完的 pass 名。
    pub depends_on: Vec<&'static str>,
}

impl PassKind {
    /// 默认 pass 种类（`Geometry`），便于 `Default` 派生。
    #[must_use]
    pub const fn default_kind() -> Self {
        Self::Geometry
    }
}

impl Default for PassKind {
    fn default() -> Self {
        Self::default_kind()
    }
}

impl PassDesc {
    /// 新建一个只带名字与种类的 pass。
    #[must_use]
    pub fn new(name: &'static str, kind: PassKind) -> Self {
        Self {
            name,
            kind,
            uses: Vec::new(),
            depends_on: Vec::new(),
        }
    }

    /// 追加一次资源使用。
    #[must_use]
    pub fn using(mut self, resource: &'static str, use_kind: PassUse) -> Self {
        self.uses.push((ResourceId(resource), use_kind));
        self
    }

    /// 追加一条「跑在谁之后」。
    #[must_use]
    pub fn after(mut self, pass: &'static str) -> Self {
        self.depends_on.push(pass);
        self
    }

    /// 本 pass 是否用到该资源。
    #[must_use]
    pub fn uses_resource(&self, resource: &str) -> Option<PassUse> {
        self.uses
            .iter()
            .find(|(id, _)| id.0 == resource)
            .map(|(_, use_kind)| *use_kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_keeps_declaration_order() {
        let pass = PassDesc::new("3d.opaque", PassKind::Geometry)
            .using("gbuffer", PassUse::Write)
            .using("depth", PassUse::Clear)
            .after("3d.shadow");
        assert_eq!(pass.name, "3d.opaque");
        assert_eq!(pass.uses.len(), 2);
        assert_eq!(pass.uses[0].0, ResourceId("gbuffer"));
        assert_eq!(pass.uses_resource("depth"), Some(PassUse::Clear));
        assert_eq!(pass.uses_resource("velocity"), None);
        assert_eq!(pass.depends_on, vec!["3d.shadow"]);
    }

    #[test]
    fn default_kind_is_geometry() {
        assert_eq!(PassKind::default(), PassKind::Geometry);
        assert_eq!(PassDesc::default().kind, PassKind::Geometry);
    }
}
