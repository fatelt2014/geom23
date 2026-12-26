//! 驱动关系：一个属性驱动另一个属性（`动画.md` §8）。
//!
//! 关系是「源属性 → 函数 → 目标属性」，整体构成有向无环图：
//! 加载时检测环，有环直接拒绝；求值顺序由拓扑排序决定，结果随求值一起输出。
//!
//! 本模块只做纯计算，不碰文档、不碰渲染：调用方把「属性路径 → 值」的表交进来，
//! 这里按拓扑序改写目标属性。

use core::fmt;

use crate::error::{AnimError, Result};
use crate::keyframe::KeyValue;
use crate::property::PropertyPath;

/// 驱动关系的映射函数。
#[derive(Clone, Copy)]
pub enum DrivenMap {
    /// 原样传递。
    Identity,
    /// 按标量缩放；`Float` / `Vec2` / `Vec3` 支持，其余返回 `None`。
    Scale(f64),
    /// 按标量偏移；只对 `Float` 有意义（向量整体偏移没有明确语义）。
    Offset(f64),
    /// 线性重映射：把 `input` 区间映射到 `output` 区间（只对 `Float`），
    /// 例如「旋转 0°..360° → 不透明度 0..1」。结果不夹取，超出输入区间按同一斜率外推。
    Remap {
        /// 输入区间 `[下限, 上限]`。
        input: [f64; 2],
        /// 输出区间 `[下限, 上限]`。
        output: [f64; 2],
    },
    /// 自定义函数；家族内不允许出现第三方闭包类型，所以只收函数指针。
    Custom(fn(&KeyValue) -> Option<KeyValue>),
}

impl DrivenMap {
    /// 按映射算出目标值；类型不匹配返回 `None`（该帧驱动不生效）。
    pub fn apply(&self, value: &KeyValue) -> Option<KeyValue> {
        match self {
            Self::Identity => Some(*value),
            Self::Scale(scale) => match value {
                KeyValue::Float(scalar) => Some(KeyValue::Float(scalar * scale)),
                KeyValue::Vec2(vec) => Some(KeyValue::Vec2([vec[0] * scale, vec[1] * scale])),
                KeyValue::Vec3(vec) => Some(KeyValue::Vec3([
                    vec[0] * scale,
                    vec[1] * scale,
                    vec[2] * scale,
                ])),
                _ => None,
            },
            Self::Offset(offset) => match value {
                KeyValue::Float(scalar) => Some(KeyValue::Float(scalar + offset)),
                _ => None,
            },
            Self::Remap { input, output } => match value {
                KeyValue::Float(scalar) => {
                    let in_span = input[1] - input[0];
                    let out_span = output[1] - output[0];
                    // 输入区间退化成一个点：落在该点两侧都直接给输出下限，避免除零
                    let mapped = if in_span.abs() <= f64::EPSILON {
                        output[0]
                    } else {
                        output[0] + (scalar - input[0]) / in_span * out_span
                    };
                    Some(KeyValue::Float(mapped))
                }
                _ => None,
            },
            Self::Custom(func) => func(value),
        }
    }
}

impl PartialEq for DrivenMap {
    /// 函数指针的相等比较走 [`core::ptr::fn_addr_eq`]：
    /// 直接比地址会被编译器判定为不可预测行为（同址不同函数、同函数不同 codegen 单元）。
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Identity, Self::Identity) => true,
            (Self::Scale(lhs), Self::Scale(rhs)) => lhs == rhs,
            (Self::Offset(lhs), Self::Offset(rhs)) => lhs == rhs,
            (
                Self::Remap {
                    input: lhs_in,
                    output: lhs_out,
                },
                Self::Remap {
                    input: rhs_in,
                    output: rhs_out,
                },
            ) => lhs_in == rhs_in && lhs_out == rhs_out,
            (Self::Custom(lhs), Self::Custom(rhs)) => core::ptr::fn_addr_eq(*lhs, *rhs),
            _ => false,
        }
    }
}

impl fmt::Debug for DrivenMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Identity => f.write_str("Identity"),
            Self::Scale(scale) => write!(f, "Scale({scale})"),
            Self::Offset(offset) => write!(f, "Offset({offset})"),
            Self::Remap { input, output } => {
                write!(f, "Remap({input:?} -> {output:?})")
            }
            // 函数指针没有稳定的调试输出，标出来即可
            Self::Custom(_) => f.write_str("Custom(..)"),
        }
    }
}

/// 一条驱动关系。
#[derive(Clone, Debug, PartialEq)]
pub struct DrivenLink {
    /// 源属性。
    pub source: PropertyPath,
    /// 目标属性。
    pub target: PropertyPath,
    /// 源 → 目标的映射。
    pub map: DrivenMap,
}

impl DrivenLink {
    /// 构造一条关系。
    pub fn new(source: impl Into<PropertyPath>, target: impl Into<PropertyPath>) -> Self {
        Self {
            source: source.into(),
            target: target.into(),
            map: DrivenMap::Identity,
        }
    }

    /// 改映射。
    pub fn with_map(mut self, map: DrivenMap) -> Self {
        self.map = map;
        self
    }
}

/// 驱动关系集合（有向无环图）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrivenGraph {
    links: Vec<DrivenLink>,
}

impl DrivenGraph {
    /// 空图。
    pub fn new() -> Self {
        Self { links: Vec::new() }
    }

    /// 全部关系，按加入顺序。
    pub fn links(&self) -> &[DrivenLink] {
        &self.links
    }

    /// 关系数量。
    pub fn len(&self) -> usize {
        self.links.len()
    }

    /// 是否没有任何关系。
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    /// 加入一条关系；加入后若成环，**回滚并报错**（`动画.md` §8）。
    pub fn push(&mut self, link: DrivenLink) -> Result<()> {
        self.links.push(link);
        match self.order() {
            Ok(_) => Ok(()),
            Err(err) => {
                self.links.pop();
                Err(err)
            }
        }
    }

    /// 拓扑排序：所有属性按「源在前、目标在后」排列。
    ///
    /// 顺序是确定的：节点按首次出现顺序入列，边按加入顺序松弛，
    /// 因此同一份关系集合永远给出同一个顺序（`动画.md` §13-1）。
    pub fn order(&self) -> Result<Vec<PropertyPath>> {
        let mut nodes: Vec<&PropertyPath> = Vec::with_capacity(self.links.len() * 2);
        for link in &self.links {
            if !nodes.contains(&&link.source) {
                nodes.push(&link.source);
            }
            if !nodes.contains(&&link.target) {
                nodes.push(&link.target);
            }
        }

        let position = |path: &PropertyPath| {
            nodes
                .iter()
                .position(|node| *node == path)
                .expect("node collected above")
        };
        let edges: Vec<(usize, usize)> = self
            .links
            .iter()
            .map(|link| (position(&link.source), position(&link.target)))
            .collect();

        let mut indegree = vec![0_usize; nodes.len()];
        for &(_, target) in &edges {
            indegree[target] += 1;
        }

        let mut queue: Vec<usize> = (0..nodes.len())
            .filter(|&node| indegree[node] == 0)
            .collect();
        let mut sorted = Vec::with_capacity(nodes.len());
        let mut cursor = 0;
        while cursor < queue.len() {
            let node = queue[cursor];
            cursor += 1;
            sorted.push(node);
            for &(from, to) in &edges {
                if from == node {
                    indegree[to] -= 1;
                    if indegree[to] == 0 {
                        queue.push(to);
                    }
                }
            }
        }

        if sorted.len() != nodes.len() {
            let mut in_order = vec![false; nodes.len()];
            for &node in &sorted {
                in_order[node] = true;
            }
            let path = nodes
                .iter()
                .enumerate()
                .filter(|(index, _)| !in_order[*index])
                .map(|(_, node)| node.as_str().to_owned())
                .collect();
            return Err(AnimError::CyclicDriven { path });
        }

        Ok(sorted.into_iter().map(|node| nodes[node].clone()).collect())
    }

    /// 按拓扑序把驱动写回值表。
    ///
    /// - 目标属性已在表里就改写，不在就追加；
    /// - 源属性缺失时跳过该关系（该帧驱动不生效）；
    /// - 同一目标有多条关系时，按加入顺序后者覆盖前者。
    pub fn apply(&self, values: &mut Vec<(PropertyPath, KeyValue)>) -> Result<()> {
        let order = self.order()?;
        for node in &order {
            for link in self.links.iter().filter(|link| &link.target == node) {
                let Some(source_value) = values
                    .iter()
                    .find(|(path, _)| &link.source == path)
                    .map(|(_, value)| *value)
                else {
                    continue;
                };
                let Some(new_value) = link.map.apply(&source_value) else {
                    continue;
                };
                match values.iter_mut().find(|(path, _)| path == node) {
                    Some(slot) => slot.1 = new_value,
                    None => values.push((node.clone(), new_value)),
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> PropertyPath {
        PropertyPath::new(text)
    }

    fn identity_map(value: &KeyValue) -> Option<KeyValue> {
        Some(*value)
    }

    fn chain_graph() -> DrivenGraph {
        let mut graph = DrivenGraph::new();
        graph
            .push(DrivenLink::new("/A/x", "/B/y").with_map(DrivenMap::Scale(2.0)))
            .unwrap();
        graph
            .push(DrivenLink::new("/B/y", "/C/z").with_map(DrivenMap::Offset(1.0)))
            .unwrap();
        graph
    }

    #[test]
    fn topological_order_is_stable() {
        let graph = chain_graph();
        let order: Vec<String> = graph
            .order()
            .unwrap()
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect();
        assert_eq!(order, vec!["/A/x", "/B/y", "/C/z"]);
        // 重复调用逐字相同
        assert_eq!(graph.order().unwrap(), graph.order().unwrap());
    }

    #[test]
    fn cycle_is_rejected_and_rolled_back() {
        let mut graph = DrivenGraph::new();
        graph.push(DrivenLink::new("/A/x", "/B/y")).unwrap();
        let before = graph.len();
        let err = graph.push(DrivenLink::new("/B/y", "/A/x")).unwrap_err();
        match err {
            AnimError::CyclicDriven { path } => {
                assert!(path.contains(&"/A/x".to_owned()));
                assert!(path.contains(&"/B/y".to_owned()));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        // 回滚：图与加入前一致
        assert_eq!(graph.len(), before);
        assert!(graph.order().is_ok());
    }

    #[test]
    fn self_link_is_a_cycle() {
        let mut graph = DrivenGraph::new();
        assert!(graph.push(DrivenLink::new("/A/x", "/A/x")).is_err());
        assert!(graph.is_empty());
    }

    #[test]
    fn apply_follows_topological_order() {
        let graph = chain_graph();
        let mut values = vec![
            (path("/A/x"), KeyValue::Float(2.0)),
            (path("/B/y"), KeyValue::Float(0.0)),
        ];
        graph.apply(&mut values).unwrap();
        // /A/x = 2 → /B/y = 4 → /C/z = 5（后者不在表里，追加）
        assert_eq!(values[1].1, KeyValue::Float(4.0));
        assert_eq!(values[2].0, path("/C/z"));
        assert_eq!(values[2].1, KeyValue::Float(5.0));
    }

    #[test]
    fn apply_skips_missing_source() {
        let graph = chain_graph();
        let mut values = vec![(path("/A/x"), KeyValue::Float(1.0))];
        graph.apply(&mut values).unwrap();
        // /B/y 由 /A/x 生成，/C/z 再由 /B/y 生成
        assert_eq!(values.len(), 3);
        assert_eq!(values[2].1, KeyValue::Float(3.0));
    }

    #[test]
    fn scale_and_offset_reject_unsupported_kinds() {
        assert_eq!(
            DrivenMap::Scale(2.0).apply(&KeyValue::Color(Default::default())),
            None
        );
        assert_eq!(
            DrivenMap::Offset(1.0).apply(&KeyValue::Vec3([0.0; 3])),
            None
        );
        assert_eq!(
            DrivenMap::Scale(2.0).apply(&KeyValue::Vec3([1.0, 2.0, 3.0])),
            Some(KeyValue::Vec3([2.0, 4.0, 6.0]))
        );
        assert_eq!(
            DrivenMap::Custom(identity_map).apply(&KeyValue::Float(7.0)),
            Some(KeyValue::Float(7.0))
        );
    }

    #[test]
    fn remap_maps_one_range_onto_another() {
        let map = DrivenMap::Remap {
            input: [0.0, 360.0],
            output: [0.0, 1.0],
        };
        assert_eq!(
            map.apply(&KeyValue::Float(180.0)),
            Some(KeyValue::Float(0.5))
        );
        assert_eq!(map.apply(&KeyValue::Float(0.0)), Some(KeyValue::Float(0.0)));
        assert_eq!(
            map.apply(&KeyValue::Float(720.0)),
            Some(KeyValue::Float(2.0)),
            "超出输入区间按同一斜率外推"
        );
        // 只认标量
        assert_eq!(map.apply(&KeyValue::Vec3([0.0; 3])), None);
        // 输入区间退化：不除零，直接给输出下限
        let degenerate = DrivenMap::Remap {
            input: [5.0, 5.0],
            output: [2.0, 8.0],
        };
        assert_eq!(
            degenerate.apply(&KeyValue::Float(9.0)),
            Some(KeyValue::Float(2.0))
        );
        assert_ne!(map, degenerate);
        assert_eq!(format!("{map:?}"), "Remap([0.0, 360.0] -> [0.0, 1.0])");
    }
}
