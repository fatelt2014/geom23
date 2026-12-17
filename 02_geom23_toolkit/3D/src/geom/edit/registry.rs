// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**操作注册表 `OPS`**——一张 `OpSpec` 静态表，案例面板、快捷键、测试都只认这张表。
//! 参数和返回：`OPS: &[OpSpec]`；`OpSpec{kind, key, label, domains, params, status, available,
//!   counts, apply}`；`OpKind`/`OpStatus`；`find(key)`。
//! 一般用法：`for spec in OPS { if (spec.available)(&sketch, &sel) { ... } }`——面板就长这样。
//! 用在案例：`geom23-demo-editmod` 的操作按钮区（一个 `Row::Choices`，一格一个操作）
//!
//! ## 加一个操作 = 改两处
//!
//! 1. `ops/新操作.rs`（四个函数，形状见 `edit::ops`）；
//! 2. 本文件的 `OPS` 表里加一行 + `OpKind` 加一个变体。
//!
//! 案例代码**一行都不用改**：面板逐项读 `OPS`，可点性问 `available`，显示问 `label`。
//! 这就是「易扩展」那条约定的可验证形态。
//!
//! ## `status` 为什么必须在表里
//!
//! 用户要求「没实现的操作按钮要**置灰**、不许点了没反应」。如果只在案例里写死一份
//! 「未实现清单」，SDK 加了操作案例不知道，案例改了 SDK 又不知道。所以「实没实现」
//! 是操作自己的属性：`OpStatus::Planned` 的项 `available` 恒假、`apply` 恒返回 `None`，
//! 面板自然置灰，等实现落地时只把 `Planned` 改成 `Ready` 一行。
//!
//! ## `available` 与 `apply` 的关系
//!
//! `available == false` 时**不许**调 `apply`（调了也得返回 `None`）。这是 UI 与操作之间的
//! 唯一契约：按钮灰着，就代表点下去一定没有效果——不存在「点了才知道不行」。

use crate::geom::ops::extrude::Skipped;
use crate::geom::ops::topology::Supports;

use super::ops;
use super::params::{Counts, ParamSpec, Params};
use super::selection::Sel;
use super::sketch::Sketch;
use super::topology::PolygonTopology;

/// 操作身份：稳定的枚举，案例里存它（不要存 `OPS` 下标——表会长）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpKind {
    Poke,
    Triangulate,
    EdgeFaceAdd,
    SubdivideFace,
    Inset,
    ExtrudeRegion,
    LoopCut,
    Weld,
    Bridge,
    Knife,
    Bisect,
}

impl OpKind {
    /// 稳定的字符串键（日志、面板键后缀用），一经发布不许改。
    pub const fn key(self) -> &'static str {
        match self {
            OpKind::Poke => "poke",
            OpKind::Triangulate => "triangulate",
            OpKind::EdgeFaceAdd => "edge_face_add",
            OpKind::SubdivideFace => "subdivide_face",
            OpKind::Inset => "inset",
            OpKind::ExtrudeRegion => "extrude_region",
            OpKind::LoopCut => "loop_cut",
            OpKind::Weld => "weld",
            OpKind::Bridge => "bridge",
            OpKind::Knife => "knife",
            OpKind::Bisect => "bisect",
        }
    }
}

/// 实现状态：`Ready` 才能点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpStatus {
    Ready,
    Planned,
}

pub type AvailFn = fn(&Sketch, &Sel) -> bool;
pub type CountsFn = fn(&Sketch, &PolygonTopology, &Sel, &Params) -> Counts;
pub type ApplyFn = fn(&Sketch, &PolygonTopology, &Sel, &Params) -> (Option<Sketch>, Skipped);

/// 一条操作的完整规格。
#[derive(Clone, Copy, Debug)]
pub struct OpSpec {
    pub kind: OpKind,
    /// 稳定键 = `kind.key()`（冗余存一份，面板拼键省一次函数调用；单测钉住两者一致）。
    pub key: &'static str,
    /// 面板显示名。
    pub label: &'static str,
    /// 吃哪一域（点/边/面）。
    pub domains: Supports,
    /// 参数表（面板按它生成滑条）。
    pub params: &'static [ParamSpec],
    pub status: OpStatus,
    pub available: AvailFn,
    pub counts: CountsFn,
    pub apply: ApplyFn,
}

impl OpSpec {
    pub fn is_ready(&self) -> bool {
        self.status == OpStatus::Ready
    }

    /// 「现在能不能点」= 已实现 **且** 选区满足前置条件。
    pub fn can_run(&self, sketch: &Sketch, sel: &Sel) -> bool {
        self.is_ready() && (self.available)(sketch, sel)
    }
}

fn unavailable(_sketch: &Sketch, _sel: &Sel) -> bool {
    false
}

fn planned_counts(sketch: &Sketch, topo: &PolygonTopology, _sel: &Sel, _params: &Params) -> Counts {
    Counts::new(sketch.vertex_count(), sketch.face_count(), topo.edge_count())
}

fn planned_apply(
    _sketch: &Sketch,
    _topo: &PolygonTopology,
    _sel: &Sel,
    _params: &Params,
) -> (Option<Sketch>, Skipped) {
    (None, Skipped::default())
}

/// 组装一行 `OpSpec`（表里 11 行都走它，参数一样多所以统一在这里 allow）。
#[allow(clippy::too_many_arguments)]
const fn spec(
    kind: OpKind,
    label: &'static str,
    domains: Supports,
    params: &'static [ParamSpec],
    status: OpStatus,
    available: AvailFn,
    counts: CountsFn,
    apply: ApplyFn,
) -> OpSpec {    OpSpec {
        kind,
        key: kind.key(),
        label,
        domains,
        params,
        status,
        available,
        counts,
        apply,
    }
}

/// 全部操作。顺序 = 面板顺序 = 文档 §4.1 的行序。
pub const OPS: &[OpSpec] = &[
    spec(
        OpKind::Poke,
        "刺面",
        ops::poke::DOMAINS,
        ops::poke::PARAMS,
        OpStatus::Ready,
        ops::poke::available,
        ops::poke::counts,
        ops::poke::apply,
    ),
    spec(
        OpKind::Triangulate,
        "三角化",
        ops::triangulate::DOMAINS,
        ops::triangulate::PARAMS,
        OpStatus::Ready,
        ops::triangulate::available,
        ops::triangulate::counts,
        ops::triangulate::apply,
    ),
    spec(
        OpKind::EdgeFaceAdd,
        "由点成面",
        ops::edge_face_add::DOMAINS,
        ops::edge_face_add::PARAMS,
        OpStatus::Ready,
        ops::edge_face_add::available,
        ops::edge_face_add::counts,
        ops::edge_face_add::apply,
    ),
    spec(
        OpKind::SubdivideFace,
        "面内细分",
        ops::subdivide_face::DOMAINS,
        ops::subdivide_face::PARAMS,
        OpStatus::Ready,
        ops::subdivide_face::available,
        ops::subdivide_face::counts,
        ops::subdivide_face::apply,
    ),
    spec(
        OpKind::Inset,
        "内插",
        ops::inset::DOMAINS,
        ops::inset::PARAMS,
        OpStatus::Ready,
        ops::inset::available,
        ops::inset::counts,
        ops::inset::apply,
    ),
    spec(
        OpKind::ExtrudeRegion,
        "挤出区域",
        ops::extrude_region::DOMAINS,
        ops::extrude_region::PARAMS,
        OpStatus::Ready,
        ops::extrude_region::available,
        ops::extrude_region::counts,
        ops::extrude_region::apply,
    ),
    // —— 以下只在表里占位：`Planned`，面板置灰——
    spec(
        OpKind::LoopCut,
        "环切",
        Supports::new(false, true, false),
        &[],
        OpStatus::Planned,
        unavailable,
        planned_counts,
        planned_apply,
    ),
    spec(
        OpKind::Weld,
        "合并点",
        Supports::new(true, false, false),
        &[],
        OpStatus::Planned,
        unavailable,
        planned_counts,
        planned_apply,
    ),
    spec(
        OpKind::Bridge,
        "桥接边",
        Supports::new(false, true, false),
        &[],
        OpStatus::Planned,
        unavailable,
        planned_counts,
        planned_apply,
    ),
    spec(
        OpKind::Knife,
        "刻刀",
        Supports::new(false, true, false),
        &[],
        OpStatus::Planned,
        unavailable,
        planned_counts,
        planned_apply,
    ),
    spec(
        OpKind::Bisect,
        "剖切",
        Supports::new(false, false, true),
        &[],
        OpStatus::Planned,
        unavailable,
        planned_counts,
        planned_apply,
    ),
];

/// 按键找操作（日志回放、测试用）。
pub fn find(key: &str) -> Option<&'static OpSpec> {
    OPS.iter().find(|spec| spec.key == key)
}

/// 按身份找操作。
pub fn of(kind: OpKind) -> &'static OpSpec {
    OPS.iter()
        .find(|spec| spec.kind == kind)
        .expect("OPS 必须包含每一个 OpKind 变体")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::edit::selection::ElemKind;

    #[test]
    fn keys_are_unique_and_match_their_kind() {
        for (i, spec) in OPS.iter().enumerate() {
            assert_eq!(spec.key, spec.kind.key());
            for other in &OPS[i + 1..] {
                assert_ne!(spec.key, other.key, "操作键重复");
                assert_ne!(spec.kind, other.kind, "操作身份重复");
            }
        }
    }

    #[test]
    fn every_kind_has_exactly_one_row() {
        for kind in [
            OpKind::Poke,
            OpKind::Triangulate,
            OpKind::EdgeFaceAdd,
            OpKind::SubdivideFace,
            OpKind::Inset,
            OpKind::ExtrudeRegion,
            OpKind::LoopCut,
            OpKind::Weld,
            OpKind::Bridge,
            OpKind::Knife,
            OpKind::Bisect,
        ] {
            assert!(OPS.iter().filter(|s| s.kind == kind).count() == 1);
            assert_eq!(of(kind).kind, kind);
        }
    }

    #[test]
    fn planned_ops_are_never_available() {
        let sketch = Sketch::cube(0.5);
        let mut sel = Sel::new();
        sel.set(ElemKind::Face, 0, false);
        for spec in OPS.iter().filter(|s| !s.is_ready()) {
            assert!(!spec.can_run(&sketch, &sel), "{} 还没实现，不许能点", spec.key);
            let topo = PolygonTopology::build(&sketch);
            let (out, _) = (spec.apply)(&sketch, &topo, &sel, &Params::default());
            assert!(out.is_none());
        }
    }

    #[test]
    fn empty_selection_disables_every_ready_op() {
        let sketch = Sketch::cube(0.5);
        let sel = Sel::new();
        for spec in OPS.iter().filter(|s| s.is_ready()) {
            assert!(!spec.can_run(&sketch, &sel), "{} 空选区不该能点", spec.key);
        }
    }

    /// 核心不变量：**`counts` 是预算，必须和 `apply` 的实际结果逐项相等**。
    ///
    /// 这条一破，「一次 apply 扩容 0 次」就无从谈起，面板上的预览数字也会骗人。
    #[test]
    fn counts_predict_the_real_result_for_every_ready_op() {
        let sketch = Sketch::cube(0.5);
        let topo = PolygonTopology::build(&sketch);
        for spec in OPS.iter().filter(|s| s.is_ready()) {
            let mut sel = Sel::new();
            if spec.domains.has(crate::geom::ops::topology::Domain::Face) {
                sel.set(ElemKind::Face, 0, false);
            } else {
                // 三个点连成一个三角形：立方体上没有这块面，`edge_face_add` 才做得成。
                sel.set(ElemKind::Vertex, 0, false);
                sel.set(ElemKind::Vertex, 1, true);
                sel.set(ElemKind::Vertex, 2, true);
            }
            let params = Params::from_specs(spec.params);
            if !spec.can_run(&sketch, &sel) {
                continue;
            }
            let predicted = (spec.counts)(&sketch, &topo, &sel, &params);
            let (out, _) = (spec.apply)(&sketch, &topo, &sel, &params);
            let out = out.unwrap_or_else(|| panic!("{} 声称能点却没结果", spec.key));
            let real = PolygonTopology::build(&out);
            assert_eq!(
                predicted,
                Counts::new(out.vertex_count(), out.face_count(), real.edge_count()),
                "{} 的预算和实际结果对不上",
                spec.key
            );
        }
    }
}
