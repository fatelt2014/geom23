//! 处理流程：`数据源 → 过滤器 → 映射 → 角色` 的有向无环图，按版本号按需重算
//! （`科学数据可视化.md` §6 / §10）。
//!
//! 口径：
//!
//! - 节点四类：[`NodeRole::Source`]（数据源）、[`NodeRole::Filter`]（过滤器，单输入）、
//!   [`NodeRole::Mapper`]（映射，产出 [`DisplayMesh`]）、[`NodeRole::Actor`]（角色，引用一个映射）；
//! - 一个输出可以接给多个下游：同一份数据集可接多个过滤器 / 映射，同一份显示网格可接多个角色
//!   （显示网格只生成一份，存在映射节点里）；
//! - 按需重算：每个节点记「自身配置版本」与「上次计算时各输入的输出版本」；两者都没变就跳过，
//!   改了某个节点只有它和它的下游会重算（`update` 返回本次重算的节点清单，`recompute_count` 记次数）；
//! - 输入必须先建（编号小于下游），`update` 按编号顺序一趟算完；
//! - 某节点计算失败（如未接通的过滤器）时 `update` 立即返回该错误，失败节点保持未算状态，
//!   改好配置后再调 `update` 会从它继续。

use crate::actor::Actor;
use crate::dataset::DataSet;
use crate::error::{Result, VizError};
use crate::filter::{self, FilterSpec};
use crate::lut::LookupTable;
use crate::mapper::{DisplayMesh, PolyDataMapper};

/// 流程节点编号（按创建顺序递增）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(
    /// 节点在流程内的下标。
    pub u32,
);

/// 节点种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeRole {
    /// 数据源：持有数据集。
    Source,
    /// 过滤器：单输入，输出新数据集。
    Filter,
    /// 映射：单输入，输出显示网格。
    Mapper,
    /// 角色：引用一个映射，只做外观与变换配置。
    Actor,
}

/// `update` 的结果：本次实际重算的节点（按计算顺序）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateReport {
    /// 本次重算的节点编号。
    pub recomputed: Vec<NodeId>,
}

impl UpdateReport {
    /// 本次重算的节点数。
    #[must_use]
    pub fn count(&self) -> usize {
        self.recomputed.len()
    }

    /// 本次没有任何节点需要重算。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.recomputed.is_empty()
    }

    /// 某节点本次是否被重算。
    #[must_use]
    pub fn contains(&self, node: NodeId) -> bool {
        self.recomputed.contains(&node)
    }
}

/// 单个节点的内部状态。
#[derive(Clone, Debug)]
struct Node {
    role: NodeRole,
    inputs: Vec<NodeId>,
    data: Option<DataSet>,
    filter: Option<FilterSpec>,
    mapper: Option<PolyDataMapper>,
    actor: Option<Actor>,
    config_version: u64,
    seen_config_version: u64,
    input_versions: Vec<u64>,
    output_version: u64,
    recomputed: u32,
    computed: bool,
    out_dataset: Option<DataSet>,
    out_mesh: Option<DisplayMesh>,
}

impl Node {
    fn new(role: NodeRole, inputs: Vec<NodeId>) -> Self {
        Self {
            role,
            inputs,
            data: None,
            filter: None,
            mapper: None,
            actor: None,
            config_version: 1,
            seen_config_version: 0,
            input_versions: Vec::new(),
            output_version: 0,
            recomputed: 0,
            computed: false,
            out_dataset: None,
            out_mesh: None,
        }
    }

    fn bump_config(&mut self) {
        self.config_version += 1;
    }
}

/// 一次计算要产出的东西。
enum NodeOutput {
    Data(DataSet),
    Mesh(DisplayMesh),
    Actor,
}

/// 可视化处理流程（数据源 → 过滤器 → 映射 → 角色）。
#[derive(Clone, Debug, Default)]
pub struct Pipeline {
    nodes: Vec<Node>,
}

impl Pipeline {
    /// 空流程。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 节点数。
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// 加一个数据源节点。
    pub fn add_source(&mut self, data: DataSet) -> NodeId {
        let id = self.push(Node::new(NodeRole::Source, Vec::new()));
        self.nodes[id.0 as usize].data = Some(data);
        id
    }

    /// 在数据集节点（数据源 / 过滤器）后加一个过滤器节点。
    pub fn add_filter(&mut self, input: NodeId, spec: FilterSpec) -> Result<NodeId> {
        let role = self.node(input)?.role;
        if !matches!(role, NodeRole::Source | NodeRole::Filter) {
            return Err(VizError::BadDomain(
                "pipeline: filter input must be a source or filter node",
            ));
        }
        let id = self.push(Node::new(NodeRole::Filter, vec![input]));
        self.nodes[id.0 as usize].filter = Some(spec);
        Ok(id)
    }

    /// 在数据集节点（数据源 / 过滤器）后加一个映射节点。
    pub fn add_mapper(&mut self, input: NodeId, mapper: PolyDataMapper) -> Result<NodeId> {
        let role = self.node(input)?.role;
        if !matches!(role, NodeRole::Source | NodeRole::Filter) {
            return Err(VizError::BadDomain(
                "pipeline: mapper input must be a source or filter node",
            ));
        }
        let id = self.push(Node::new(NodeRole::Mapper, vec![input]));
        self.nodes[id.0 as usize].mapper = Some(mapper);
        Ok(id)
    }

    /// 在映射节点后加一个角色节点（同一映射可接多个角色）。
    pub fn add_actor(&mut self, mapper: NodeId, actor: Actor) -> Result<NodeId> {
        let role = self.node(mapper)?.role;
        if role != NodeRole::Mapper {
            return Err(VizError::BadDomain(
                "pipeline: actor input must be a mapper node",
            ));
        }
        let id = self.push(Node::new(NodeRole::Actor, vec![mapper]));
        self.nodes[id.0 as usize].actor = Some(actor);
        Ok(id)
    }

    /// 替换数据源的数据（把该节点标脏；下游在下次 `update` 按版本号重算）。
    pub fn set_source_data(&mut self, node: NodeId, data: DataSet) -> Result<()> {
        let target = self.node_mut(node)?;
        if target.role != NodeRole::Source {
            return Err(VizError::BadDomain(
                "pipeline: set_source_data expects a source node",
            ));
        }
        target.data = Some(data);
        target.bump_config();
        Ok(())
    }

    /// 替换过滤器的配置。
    pub fn set_filter(&mut self, node: NodeId, spec: FilterSpec) -> Result<()> {
        let target = self.node_mut(node)?;
        if target.role != NodeRole::Filter {
            return Err(VizError::BadDomain(
                "pipeline: set_filter expects a filter node",
            ));
        }
        target.filter = Some(spec);
        target.bump_config();
        Ok(())
    }

    /// 映射节点的配置（只读）。
    pub fn mapper(&self, node: NodeId) -> Result<&PolyDataMapper> {
        let target = self.node(node)?;
        if target.role != NodeRole::Mapper {
            return Err(VizError::BadDomain("pipeline: node is not a mapper"));
        }
        target
            .mapper
            .as_ref()
            .ok_or(VizError::BadDomain("pipeline: mapper node has no mapper"))
    }

    /// 替换映射的配置（着色属性 / 来源 / 查找表都经这里）。
    pub fn set_mapper(&mut self, node: NodeId, mapper: PolyDataMapper) -> Result<()> {
        let target = self.node_mut(node)?;
        if target.role != NodeRole::Mapper {
            return Err(VizError::BadDomain(
                "pipeline: set_mapper expects a mapper node",
            ));
        }
        target.mapper = Some(mapper);
        target.bump_config();
        Ok(())
    }

    /// 只换映射的查找表（保持「改颜色只动映射」这条路径；下游按版本号重算）。
    pub fn set_lookup_table(&mut self, mapper: NodeId, lut: LookupTable) -> Result<()> {
        let mut next = self.mapper(mapper)?.clone();
        next.set_lookup_table(lut);
        self.set_mapper(mapper, next)
    }

    /// 角色节点的配置（只读）。
    pub fn actor(&self, node: NodeId) -> Result<&Actor> {
        let target = self.node(node)?;
        if target.role != NodeRole::Actor {
            return Err(VizError::BadDomain("pipeline: node is not an actor"));
        }
        target
            .actor
            .as_ref()
            .ok_or(VizError::BadDomain("pipeline: actor node has no actor"))
    }

    /// 替换角色的配置。
    pub fn set_actor(&mut self, node: NodeId, actor: Actor) -> Result<()> {
        let target = self.node_mut(node)?;
        if target.role != NodeRole::Actor {
            return Err(VizError::BadDomain(
                "pipeline: set_actor expects an actor node",
            ));
        }
        target.actor = Some(actor);
        target.bump_config();
        Ok(())
    }

    /// 按需重算：只算「配置版本变了」或「输入输出版本变了」的节点，返回本次重算清单。
    pub fn update(&mut self) -> Result<UpdateReport> {
        let mut recomputed = Vec::new();
        for index in 0..self.nodes.len() {
            let input_versions: Vec<u64> = self.nodes[index]
                .inputs
                .iter()
                .map(|id| self.nodes[id.0 as usize].output_version)
                .collect();
            let stale = {
                let node = &self.nodes[index];
                !node.computed
                    || node.seen_config_version != node.config_version
                    || node.input_versions != input_versions
            };
            if !stale {
                continue;
            }
            let output = self.compute(index)?;
            let node = &mut self.nodes[index];
            match output {
                NodeOutput::Data(data) => {
                    node.out_dataset = Some(data);
                    node.out_mesh = None;
                }
                NodeOutput::Mesh(mesh) => {
                    node.out_mesh = Some(mesh);
                    node.out_dataset = None;
                }
                NodeOutput::Actor => {}
            }
            node.seen_config_version = node.config_version;
            node.input_versions = input_versions;
            node.output_version += 1;
            node.recomputed += 1;
            node.computed = true;
            recomputed.push(NodeId(index as u32));
        }
        Ok(UpdateReport { recomputed })
    }

    /// 算一个节点的输出（只读当前节点与已算好的输入节点，不留下半截状态）。
    fn compute(&self, index: usize) -> Result<NodeOutput> {
        let node = &self.nodes[index];
        match node.role {
            NodeRole::Source => {
                let data = node
                    .data
                    .clone()
                    .ok_or(VizError::BadDomain("pipeline: source node has no data"))?;
                data.validate()?;
                Ok(NodeOutput::Data(data))
            }
            NodeRole::Filter => {
                let spec = node
                    .filter
                    .as_ref()
                    .ok_or(VizError::BadDomain("pipeline: filter node has no spec"))?;
                let input = self.input_dataset(index)?;
                filter::apply(spec, input).map(NodeOutput::Data)
            }
            NodeRole::Mapper => {
                let mapper = node
                    .mapper
                    .as_ref()
                    .ok_or(VizError::BadDomain("pipeline: mapper node has no mapper"))?;
                let input = self.input_dataset(index)?;
                mapper.map(input).map(NodeOutput::Mesh)
            }
            NodeRole::Actor => {
                let actor = node
                    .actor
                    .as_ref()
                    .ok_or(VizError::BadDomain("pipeline: actor node has no actor"))?;
                actor.validate()?;
                // 上游映射必须已经算过（输入编号更小，update 一趟按序算完）。
                let mapper = node.inputs.first().copied().ok_or(VizError::BadDomain(
                    "pipeline: actor node has no mapper input",
                ))?;
                if self.nodes[mapper.0 as usize].out_mesh.is_none() {
                    return Err(VizError::BadDomain(
                        "pipeline: actor input mesh has not been computed",
                    ));
                }
                Ok(NodeOutput::Actor)
            }
        }
    }

    /// 第 `index` 个节点的唯一输入数据集（已算好）。
    fn input_dataset(&self, index: usize) -> Result<&DataSet> {
        let first = self.nodes[index]
            .inputs
            .first()
            .copied()
            .ok_or(VizError::BadDomain("pipeline: node has no input"))?;
        let source = self
            .nodes
            .get(first.0 as usize)
            .ok_or(VizError::BadDomain("pipeline: unknown input node"))?;
        source.out_dataset.as_ref().ok_or(VizError::BadDomain(
            "pipeline: input data set has not been computed",
        ))
    }

    /// 节点的输出数据集（数据源 / 过滤器的结果；需先 `update`）。
    pub fn dataset(&self, node: NodeId) -> Result<&DataSet> {
        let target = self.node(node)?;
        target.out_dataset.as_ref().ok_or(VizError::BadDomain(
            "pipeline: node has no data set result; call update first",
        ))
    }

    /// 映射节点的输出显示网格（需先 `update`）。
    pub fn display_mesh(&self, node: NodeId) -> Result<&DisplayMesh> {
        let target = self.node(node)?;
        target.out_mesh.as_ref().ok_or(VizError::BadDomain(
            "pipeline: node has no mesh result; call update first",
        ))
    }

    /// 角色节点的（上游映射的显示网格, 角色配置）——`scene` 装配时一步取齐。
    pub fn actor_mesh(&self, actor: NodeId) -> Result<(&DisplayMesh, &Actor)> {
        let target = self.node(actor)?;
        if target.role != NodeRole::Actor {
            return Err(VizError::BadDomain("pipeline: node is not an actor"));
        }
        let actor_config = target
            .actor
            .as_ref()
            .ok_or(VizError::BadDomain("pipeline: actor node has no actor"))?;
        let mapper_id = target.inputs.first().copied().ok_or(VizError::BadDomain(
            "pipeline: actor node has no mapper input",
        ))?;
        let mapper = self.node(mapper_id)?;
        let mesh = mapper.out_mesh.as_ref().ok_or(VizError::BadDomain(
            "pipeline: actor input mesh has not been computed",
        ))?;
        Ok((mesh, actor_config))
    }

    /// 节点种类。
    pub fn role(&self, node: NodeId) -> Result<NodeRole> {
        Ok(self.node(node)?.role)
    }

    /// 节点的输入编号。
    pub fn inputs(&self, node: NodeId) -> Result<&[NodeId]> {
        Ok(&self.node(node)?.inputs)
    }

    /// 节点累计重算次数（验收口径：数据改变后只有下游加一）。
    pub fn recompute_count(&self, node: NodeId) -> Result<u32> {
        Ok(self.node(node)?.recomputed)
    }

    /// 节点当前的输出版本号（每成功算一次加一；没算过为 0）。
    pub fn output_version(&self, node: NodeId) -> Result<u64> {
        Ok(self.node(node)?.output_version)
    }

    fn push(&mut self, node: Node) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(node);
        id
    }

    fn node(&self, id: NodeId) -> Result<&Node> {
        self.nodes
            .get(id.0 as usize)
            .ok_or(VizError::BadDomain("pipeline: unknown node"))
    }

    fn node_mut(&mut self, id: NodeId) -> Result<&mut Node> {
        self.nodes
            .get_mut(id.0 as usize)
            .ok_or(VizError::BadDomain("pipeline: unknown node"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::Representation;
    use crate::dataset::{Array, AttributeData, CellRecord};
    use crate::lut::LookupTable;

    fn quad(height: f64) -> DataSet {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ];
        let data = AttributeData {
            point: vec![Array::scalars("height", vec![0.0, 0.0, height, height])],
            cell: vec![],
        };
        DataSet::poly_data(points, vec![vec![0, 1, 2, 3]], vec![], vec![], data)
    }

    fn approx(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    #[test]
    fn minimal_flow_recomputes_once_then_stays_idle() {
        let mut flow = Pipeline::new();
        let source = flow.add_source(quad(1.0));
        let mapper = flow
            .add_mapper(source, PolyDataMapper::with_scalar("height"))
            .unwrap();
        let actor = flow.add_actor(mapper, Actor::new()).unwrap();
        assert_eq!(flow.node_count(), 3);
        assert_eq!(flow.role(source).unwrap(), NodeRole::Source);
        assert_eq!(flow.role(mapper).unwrap(), NodeRole::Mapper);
        assert_eq!(flow.role(actor).unwrap(), NodeRole::Actor);
        assert_eq!(flow.inputs(actor).unwrap(), &[mapper]);

        let report = flow.update().unwrap();
        assert_eq!(report.count(), 3);
        for node in [source, mapper, actor] {
            assert!(report.contains(node));
            assert_eq!(flow.recompute_count(node).unwrap(), 1);
            assert_eq!(flow.output_version(node).unwrap(), 1);
        }
        let mesh = flow.display_mesh(mapper).unwrap();
        assert_eq!(mesh.point_count(), 4);
        assert_eq!(mesh.scalar_name.as_deref(), Some("height"));
        assert!(approx(mesh.colors[2], [1.0, 0.0, 0.0, 1.0]));
        let (actor_mesh, actor_config) = flow.actor_mesh(actor).unwrap();
        assert_eq!(actor_mesh, mesh);
        assert_eq!(actor_config, &Actor::new());

        let idle = flow.update().unwrap();
        assert!(idle.is_empty());
        for node in [source, mapper, actor] {
            assert_eq!(flow.recompute_count(node).unwrap(), 1);
        }
    }

    #[test]
    fn changing_a_source_only_recomputes_its_downstream() {
        let mut flow = Pipeline::new();
        let left_source = flow.add_source(quad(1.0));
        let left_mapper = flow
            .add_mapper(left_source, PolyDataMapper::with_scalar("height"))
            .unwrap();
        let left_actor = flow.add_actor(left_mapper, Actor::new()).unwrap();

        let right_source = flow.add_source(quad(2.0));
        let right_mapper = flow
            .add_mapper(right_source, PolyDataMapper::with_scalar("height"))
            .unwrap();

        flow.update().unwrap();

        flow.set_source_data(left_source, quad(5.0)).unwrap();
        let report = flow.update().unwrap();
        assert_eq!(
            report.recomputed,
            vec![left_source, left_mapper, left_actor]
        );
        assert_eq!(flow.recompute_count(left_source).unwrap(), 2);
        assert_eq!(flow.recompute_count(left_mapper).unwrap(), 2);
        assert_eq!(flow.recompute_count(left_actor).unwrap(), 2);
        assert_eq!(flow.recompute_count(right_source).unwrap(), 1);
        assert_eq!(flow.recompute_count(right_mapper).unwrap(), 1);
    }

    #[test]
    fn changing_mapper_config_skips_the_source() {
        let mut flow = Pipeline::new();
        let source = flow.add_source(quad(1.0));
        let mapper = flow
            .add_mapper(source, PolyDataMapper::with_scalar("height"))
            .unwrap();
        let actor = flow.add_actor(mapper, Actor::new()).unwrap();
        flow.update().unwrap();

        flow.set_lookup_table(mapper, LookupTable::hue().inverted())
            .unwrap();
        let report = flow.update().unwrap();
        assert_eq!(report.recomputed, vec![mapper, actor]);
        assert_eq!(flow.recompute_count(source).unwrap(), 1);
        assert_eq!(flow.recompute_count(mapper).unwrap(), 2);
        let colors = &flow.display_mesh(mapper).unwrap().colors;
        assert!(approx(colors[0], [1.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn one_mesh_can_feed_multiple_actors() {
        let mut flow = Pipeline::new();
        let source = flow.add_source(quad(1.0));
        let mapper = flow
            .add_mapper(source, PolyDataMapper::with_scalar("height"))
            .unwrap();
        let surface = flow.add_actor(mapper, Actor::new()).unwrap();
        let wire = flow
            .add_actor(
                mapper,
                Actor::new().with_representation(Representation::Wireframe),
            )
            .unwrap();
        flow.update().unwrap();
        assert_eq!(flow.recompute_count(mapper).unwrap(), 1);
        let (mesh_a, actor_a) = flow.actor_mesh(surface).unwrap();
        let (mesh_b, actor_b) = flow.actor_mesh(wire).unwrap();
        assert!(std::ptr::eq(mesh_a, mesh_b), "显示网格只生成一份");
        assert_eq!(actor_a.representation, Representation::Surface);
        assert_eq!(actor_b.representation, Representation::Wireframe);

        // 改角色只重算该角色，不重算映射
        flow.set_actor(wire, Actor::new().hidden()).unwrap();
        let report = flow.update().unwrap();
        assert_eq!(report.recomputed, vec![wire]);
        assert_eq!(flow.recompute_count(mapper).unwrap(), 1);
    }

    #[test]
    fn filter_chain_runs_in_order_and_reports_unsupported() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let cells = vec![CellRecord::new(crate::dataset::Cell::Tetra, vec![0, 1, 2, 3]).unwrap()];
        let tetra = DataSet::Unstructured {
            points,
            cells,
            data: AttributeData::default(),
        };
        let mut flow = Pipeline::new();
        let source = flow.add_source(tetra);
        let geometry = flow.add_filter(source, FilterSpec::GeometryFilter).unwrap();
        let mapper = flow.add_mapper(geometry, PolyDataMapper::new()).unwrap();
        let report = flow.update().unwrap();
        assert_eq!(report.recomputed, vec![source, geometry, mapper]);
        assert_eq!(flow.dataset(geometry).unwrap().kind_name(), "vtkPolyData");
        assert_eq!(flow.display_mesh(mapper).unwrap().poly_count(), 4);

        // 换成未接通的过滤器：update 报 Unsupported，改回去能从过滤器继续
        let mut flow2 = Pipeline::new();
        let src = flow2.add_source(quad(1.0));
        let filter = flow2
            .add_filter(
                src,
                FilterSpec::ClipPolyData {
                    scalar: "height".into(),
                    threshold: 0.5,
                },
            )
            .unwrap();
        let mapper = flow2.add_mapper(filter, PolyDataMapper::new()).unwrap();
        assert!(matches!(flow2.update(), Err(VizError::Unsupported(_))));
        assert_eq!(flow2.recompute_count(src).unwrap(), 1);
        assert_eq!(flow2.recompute_count(filter).unwrap(), 0);
        flow2
            .set_filter(filter, FilterSpec::GeometryFilter)
            .unwrap();
        let report = flow2.update().unwrap();
        assert_eq!(report.recomputed, vec![filter, mapper]);
        assert_eq!(flow2.recompute_count(filter).unwrap(), 1);
    }

    #[test]
    fn bad_wiring_and_missing_results_are_rejected() {
        let mut flow = Pipeline::new();
        let source = flow.add_source(quad(1.0));
        let mapper = flow.add_mapper(source, PolyDataMapper::new()).unwrap();
        let actor = flow.add_actor(mapper, Actor::new()).unwrap();
        let unknown = NodeId(99);

        assert!(matches!(
            flow.add_filter(mapper, FilterSpec::GeometryFilter),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            flow.add_mapper(actor, PolyDataMapper::new()),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            flow.add_actor(source, Actor::new()),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            flow.set_filter(source, FilterSpec::GeometryFilter),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            flow.set_actor(mapper, Actor::new()),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            flow.set_source_data(unknown, quad(1.0)),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            flow.recompute_count(unknown),
            Err(VizError::BadDomain(_))
        ));
        // 未算之前取结果报错
        assert!(matches!(
            flow.display_mesh(mapper),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(flow.dataset(source), Err(VizError::BadDomain(_))));
        assert!(matches!(
            flow.actor_mesh(actor),
            Err(VizError::BadDomain(_))
        ));

        flow.update().unwrap();
        assert!(matches!(flow.dataset(mapper), Err(VizError::BadDomain(_))));
        assert!(matches!(flow.actor(source), Err(VizError::BadDomain(_))));
        assert!(matches!(flow.mapper(source), Err(VizError::BadDomain(_))));
        assert_eq!(flow.actor(actor).unwrap(), &Actor::new());
        assert_eq!(flow.mapper(mapper).unwrap(), &PolyDataMapper::new());
    }

    #[test]
    fn invalid_actor_fails_update_until_fixed() {
        let mut flow = Pipeline::new();
        let source = flow.add_source(quad(1.0));
        let mapper = flow.add_mapper(source, PolyDataMapper::new()).unwrap();
        let actor = flow
            .add_actor(mapper, Actor::new().with_scale([0.0, 1.0, 1.0]))
            .unwrap();
        assert!(matches!(flow.update(), Err(VizError::BadDomain(_))));
        flow.set_actor(actor, Actor::new()).unwrap();
        let report = flow.update().unwrap();
        // 源与映射在失败前已经算好，只剩角色
        assert_eq!(report.recomputed, vec![actor]);
    }
}
