//! 载荷注册表（契约 `render::PayloadRegistry`）。
//!
//! 内核与图层只认 `RenderPayload::tag`，不认识具体载荷类型；本模块就是那张
//! 「tag 是否登记过」的表。载荷的构造与生命周期钩子属于各渲染器实现方
//! （2D 管线 / 3D 管线 / 路径追踪），本层只登记名字。
//!
//! 后端的运行实例表（`BackendKind → Box<dyn RenderBackend>`）不在本期：
//! Vulkan / Metal / GLES 三个后端实现方还没建立，先不摆空槽（`工作进度.md` 的 ⛔ 行）。

use geom23_contracts::render::PayloadRegistry;

/// tag 登记表：同类载荷共用一个 `'static` tag。
#[derive(Clone, Debug, Default)]
pub struct TagRegistry {
    tags: Vec<&'static str>,
}

impl TagRegistry {
    /// 空表。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 已登记的 tag 数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.tags.len()
    }

    /// 是否未登记任何 tag。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    /// 按登记顺序取 tag 快照（便于诊断面板列出「本帧认识哪些载荷」）。
    #[must_use]
    pub fn tags(&self) -> &[&'static str] {
        &self.tags
    }
}

impl PayloadRegistry for TagRegistry {
    fn register(&mut self, tag: &'static str) {
        // 重复登记幂等：同类载荷本来就共用一个 tag，重复不算错误。
        if !self.tags.contains(&tag) {
            self.tags.push(tag);
        }
    }

    fn contains(&self, tag: &str) -> bool {
        self.tags.contains(&tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_is_idempotent_and_ordered() {
        let mut registry = TagRegistry::new();
        assert!(registry.is_empty());
        registry.register("2d.batch");
        registry.register("3d.mesh");
        registry.register("2d.batch");
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.tags(), &["2d.batch", "3d.mesh"]);
        assert!(registry.contains("3d.mesh"));
        assert!(!registry.contains("3d.shadow"));
    }
}
