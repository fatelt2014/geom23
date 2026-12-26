//! RenderGraph 本体：登记 pass、按依赖排出稳定执行序（`渲染器内核.md` §4）。
//!
//! 排序口径写死成一条，避免每帧执行序抖动：
//!
//! 1. 先按 `depends_on` 拓扑（依赖必须先出队）；
//! 2. 同时可跑时**取声明序最靠前的那个**（稳定，不随哈希顺序变）；
//! 3. 成环 / 依赖不存在 / 重名都在 [`Graph::compile`] 报错，不带病执行。
//!
//! 本模块不做资源屏障，也不做 pass 合并——那是后端实现方的事。

use std::collections::BTreeMap;

use crate::error::RenderError;
use crate::pass::PassDesc;
use crate::Result;

/// pass 在图内的下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PassId(pub usize);

/// 一张未编译的 RenderGraph。
#[derive(Clone, Debug, Default)]
pub struct Graph {
    passes: Vec<PassDesc>,
}

impl Graph {
    /// 空图。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 按声明顺序登记一个 pass，返回它的下标。
    ///
    /// 返回值不强制使用：多数调用方只关心「登记了」，需要引用时也按名字查（[`Graph::find`]）。
    pub fn add(&mut self, desc: PassDesc) -> PassId {
        let id = PassId(self.passes.len());
        self.passes.push(desc);
        id
    }

    /// pass 数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.passes.len()
    }

    /// 是否空图。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.passes.is_empty()
    }

    /// 按下标取 pass。
    #[must_use]
    pub fn pass(&self, id: PassId) -> Option<&PassDesc> {
        self.passes.get(id.0)
    }

    /// 按名字取 pass 与其下标。
    #[must_use]
    pub fn find(&self, name: &str) -> Option<(PassId, &PassDesc)> {
        self.passes
            .iter()
            .position(|pass| pass.name == name)
            .map(|index| (PassId(index), &self.passes[index]))
    }

    /// 编译成执行序。
    ///
    /// 重名 → [`RenderError::DuplicatePass`]；依赖不存在 → [`RenderError::MissingPass`]；
    /// 成环 → [`RenderError::GraphCycle`]。
    pub fn compile(&self) -> Result<Vec<PassId>> {
        let mut index_of: BTreeMap<&'static str, usize> = BTreeMap::new();
        for (index, pass) in self.passes.iter().enumerate() {
            if index_of.insert(pass.name, index).is_some() {
                return Err(RenderError::DuplicatePass(pass.name.to_string()));
            }
        }

        let mut dependencies: Vec<Vec<usize>> = Vec::with_capacity(self.passes.len());
        for pass in &self.passes {
            let mut list = Vec::with_capacity(pass.depends_on.len());
            for name in &pass.depends_on {
                match index_of.get(name) {
                    Some(&index) => list.push(index),
                    None => return Err(RenderError::MissingPass((*name).to_string())),
                }
            }
            dependencies.push(list);
        }

        let mut emitted = vec![false; self.passes.len()];
        let mut order = Vec::with_capacity(self.passes.len());
        while order.len() < self.passes.len() {
            // 取「依赖都已出队」里声明序最小的那个：稳定序的来源。
            let next = (0..self.passes.len()).find(|&index| {
                !emitted[index] && dependencies[index].iter().all(|dep| emitted[*dep])
            });
            let Some(index) = next else {
                let stuck = self
                    .passes
                    .iter()
                    .enumerate()
                    .find(|(slot, _)| !emitted[*slot])
                    .map(|(_, pass)| pass.name)
                    .unwrap_or("<empty>");
                return Err(RenderError::GraphCycle(stuck.to_string()));
            };
            emitted[index] = true;
            order.push(PassId(index));
        }
        Ok(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::PassKind;

    #[test]
    fn dependency_order_wins_over_declaration_order() {
        let mut graph = Graph::new();
        // 声明顺序是影子 → 主通道，但主通道依赖影子，编译后影子必须先跑。
        graph.add(PassDesc::new("3d.shadow", PassKind::Geometry));
        graph.add(PassDesc::new("3d.shading", PassKind::Shading).after("3d.shadow"));
        let order = graph.compile().unwrap();
        let names: Vec<&str> = order
            .iter()
            .map(|id| graph.pass(*id).unwrap().name)
            .collect();
        assert_eq!(names, vec!["3d.shadow", "3d.shading"]);
    }

    #[test]
    fn independent_passes_keep_declaration_order() {
        let mut graph = Graph::new();
        graph.add(PassDesc::new("b", PassKind::Composite));
        graph.add(PassDesc::new("a", PassKind::Composite));
        let order = graph.compile().unwrap();
        assert_eq!(order, vec![PassId(0), PassId(1)], "同层按声明序，不按名字");
    }

    #[test]
    fn duplicate_name_is_rejected() {
        let mut graph = Graph::new();
        graph.add(PassDesc::new("gbuffer", PassKind::Geometry));
        graph.add(PassDesc::new("gbuffer", PassKind::Composite));
        assert_eq!(
            graph.compile().unwrap_err(),
            RenderError::DuplicatePass("gbuffer".to_string())
        );
    }

    #[test]
    fn unknown_dependency_is_rejected() {
        let mut graph = Graph::new();
        graph.add(PassDesc::new("gbuffer", PassKind::Geometry).after("missing"));
        assert_eq!(
            graph.compile().unwrap_err(),
            RenderError::MissingPass("missing".to_string())
        );
    }

    #[test]
    fn cycles_are_rejected_with_the_stuck_pass() {
        let mut graph = Graph::new();
        graph.add(PassDesc::new("a", PassKind::Composite).after("b"));
        graph.add(PassDesc::new("b", PassKind::Composite).after("a"));
        assert_eq!(
            graph.compile().unwrap_err(),
            RenderError::GraphCycle("a".to_string())
        );
    }

    #[test]
    fn find_and_len_track_registration() {
        let mut graph = Graph::new();
        assert!(graph.is_empty());
        graph.add(PassDesc::new("2d.geometry", PassKind::Geometry));
        assert_eq!(graph.len(), 1);
        let (id, pass) = graph.find("2d.geometry").unwrap();
        assert_eq!(id, PassId(0));
        assert_eq!(pass.kind, PassKind::Geometry);
        assert!(graph.find("nope").is_none());
        assert!(graph.pass(PassId(9)).is_none());
    }
}
