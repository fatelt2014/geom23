// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §3 舞台、§4 场景树、§5 变换树、§6 可见性与用途、§13 场景根。
//! 参数和返回：`StageMeta` / `Stage` / `Node` / `NodeKind`；`XformCache`（世界矩阵缓存）、
//! `ForwardCache`（一次前向遍历同时求世界矩阵、有效可见性、有效用途）。
//! 一般用法：`nodes` 必须拓扑序（`parent < self`）；世界矩阵只由 `XformCache` 派生，不存两份真值。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§3（StageMeta）、§4（NodeKind / Node / 4.3.1–4.3.5）、
//! §5（T1–T9 / 5.3.1–5.3.4）、§6（V1–V5 / 6.1–6.3）、§13（13.1–13.3）、§17 J1/J2/J10/J11/J12/J16。

use crate::binding::Binding;
use crate::diag::Diagnostics;
use crate::types::{
    Animated, CameraId, LightId, MeshId, NodeId, Purpose, ScenePath, Token, Visibility, Xform,
};
use geom23_core::math::{Mat4, Vec2};
use crate::bag::Bag;
use crate::instancing::{Collection, Instancer};
use crate::time::BakePolicy;

/// 根布局约定（§13.1）：五个分组名只在这里写一遍。
pub const ROOT_PRIM: &str = "/World";
pub const GROUP_LOOKS: &str = "Looks";
pub const GROUP_ASSETS: &str = "Assets";
pub const GROUP_LIGHTS: &str = "Lights";
pub const GROUP_CAMERAS: &str = "Cameras";
pub const GROUP_RENDER: &str = "Render";

/// 舞台级元数据。所有长度、时间、上轴的唯一声明处（§3）。
#[derive(Clone, Debug, PartialEq)]
pub struct StageMeta {
    /// 世界上方向。恒为 `Z`。USD: `upAxis = "Z"`。
    pub up: super::types::UpAxis,
    /// 一个场景单位等于多少米。恒为 `1.0`。USD 回退值是 0.01，不写会把物体缩成 1/100。
    pub meters_per_unit: f32,
    /// 时间码密度（每秒多少时间码）。按文件值读，禁止假设 24。
    pub time_codes_per_second: f64,
    /// 帧率。USD: `framesPerSecond`；与 `timeCodesPerSecond` 通常相等（§18）。
    pub frames_per_second: f64,
    /// 场景起始时间码。缺省取最早采样。
    pub start_time_code: f64,
    /// 场景结束时间码。缺省取最晚采样。
    pub end_time_code: f64,
    /// 打开文件的入口节点。恒为 `/World`。USD: `defaultPrim = "World"`。
    pub default_prim: ScenePath,
}

impl Default for StageMeta {
    fn default() -> Self {
        Self {
            up: super::types::UpAxis::Z,
            meters_per_unit: 1.0,
            time_codes_per_second: 24.0,
            frames_per_second: 24.0,
            start_time_code: 0.0,
            end_time_code: 0.0,
            default_prim: ScenePath::parse(ROOT_PRIM).expect("ROOT_PRIM is a valid path"),
        }
    }
}

/// 节点内容种类。未知 `typeName` 原样保留，保证往返不丢信息（§4.3）。
#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    /// 空组，只提供层级与变换。
    Group,
    /// 三角/多边形网格，引用网格池。
    Mesh(MeshId),
    /// 球。`radius` 单位米。USD: `UsdGeomSphere.radius`。
    Sphere { radius: f32 },
    /// 立方体。`half` 是半边长（米）；USD 的 `size` 是全长，导出 `size = 2·half`。
    Cube { half: f32 },
    /// 平面。`half` 是两条半边（米）；局部法线恒 +Z，导出必须写 `axis="Z"`。
    Plane { half: Vec2 },
    /// 圆柱。轴恒 +Z。USD: `UsdGeomCylinder{radius, height, axis="Z"}`。
    Cylinder { radius: f32, height: f32 },
    /// 圆锥。轴恒 +Z，底面在下。USD: `UsdGeomCone{radius, height, axis="Z"}`。
    Cone { radius: f32, height: f32 },
    /// 胶囊。轴恒 +Z。USD: `UsdGeomCapsule{radius, height, axis="Z"}`。
    Capsule { radius: f32, height: f32 },
    /// 灯，引用灯池。
    Light(LightId),
    /// 相机，引用相机池。
    Camera(CameraId),
    /// 未知 schema。`Token` 保留原名，写出时原样回写。
    Unknown(Token),
}

/// 场景树的一项（§4.3）。
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// 稳定身份路径；全舞台唯一。
    pub path: ScenePath,
    /// 父节点下标。不变式：`parent < self`（J1）。
    pub parent: Option<u32>,
    /// 局部变换（相对父）。USD `Xformable`：`xformOpOrder` 就是 `xform.op_order`（§5）。
    /// 世界矩阵由求值得到，不在此存储（§5.3.3）。
    pub xform: Xform,
    /// 可见性。
    pub visible: Animated<Visibility>,
    /// 用途。USD: `purpose`（inheritable）：`None` = 未 authored（继承父链最近 authored 值）。
    pub purpose: Option<Purpose>,
    /// 装配体/构件/组。只在有明确值时写 USD `kind`。
    pub kind: Option<super::types::Kind>,
    /// USD `active`：false 的子树整棵不参与求值（§4.1 N5 / 4.3.3）。默认 true。
    pub active: bool,
    /// 内容。
    pub payload: NodeKind,
    /// 材质绑定（关系，不是字段）。空 = 继承或默认材质。
    pub bindings: Vec<Binding>,
}

impl Node {
    /// 一个空组节点。
    pub fn group(path: ScenePath, parent: Option<u32>) -> Self {
        Self {
            path,
            parent,
            xform: Xform::identity(),
            visible: Animated::Const(Visibility::Inherited),
            purpose: None,
            kind: None,
            active: true,
            payload: NodeKind::Group,
            bindings: Vec::new(),
        }
    }

    /// 带内容与变换的节点。
    pub fn with_payload(
        path: ScenePath,
        parent: Option<u32>,
        xform: Xform,
        payload: NodeKind,
    ) -> Self {
        Self {
            path,
            parent,
            xform,
            visible: Animated::Const(Visibility::Inherited),
            purpose: None,
            kind: None,
            active: true,
            payload,
            bindings: Vec::new(),
        }
    }
}

/// 整个场景。树 + 池：节点表达层级，资产集中存放并被引用（§13）。
///
/// 说明：规范 §13 列的 `light_sets` 已按 §22.17 废弃，统一用
/// `collections` 里 `name == "lightLink"` 的 `Collection` 表达。
#[derive(Clone, Debug, Default)]
pub struct Stage {
    /// 元数据。
    pub meta: StageMeta,
    /// 节点表。不变式：拓扑序，`parent < self`（J1）。
    pub nodes: Vec<Node>,
    /// 网格池。插入顺序 = 文件首次出现顺序，保证导出幂等。
    pub meshes: Vec<crate::geom::MeshAsset>,
    /// 材质池，按内容哈希去重。
    pub materials: Vec<crate::material::MaterialAsset>,
    /// 贴图池，按图像内容哈希去重。
    pub textures: Vec<crate::material::TextureAsset>,
    /// 灯池。
    pub lights: Vec<crate::light::LightAsset>,
    /// 相机池。
    pub cameras: Vec<crate::camera::CameraAsset>,
    /// 出图设置。
    pub render: crate::render::RenderSettings,

    // ---- §21 Stage 增量字段（全部可选、默认为空） ----
    /// 来源层记录（读入后、导出前存在；是来源记录，不是真值）。
    pub layers: Vec<crate::composition::Layer>,
    /// 集合（`CollectionAPI`）：灯链接、可见集等（§22）。
    pub collections: Vec<(NodeId, Collection)>,
    /// 点实例器（§22）。
    pub instancers: Vec<Instancer>,
    /// 不认识的舞台级 / prim 级数据：`(prim 路径, Bag)`（§20）。
    pub bag: Vec<(ScenePath, Bag)>,
    /// 导出前的烘焙策略；**不进文件**（§23）。
    pub bake: Option<BakePolicy>,
}

impl Stage {
    /// 空舞台，元数据取规范默认（`up = Z`、`metersPerUnit = 1.0`、`defaultPrim = /World`）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 舞台内所有层是否已有记录。
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    /// 按路径查节点下标（线性扫描，顺序稳定；节点数上限 2e6 由 Limits 约束）。
    pub fn find_node(&self, path: &ScenePath) -> Option<NodeId> {
        self.nodes
            .iter()
            .position(|n| &n.path == path)
            .map(|i| NodeId(i as u32))
    }

    /// 校验结构不变式：J1（拓扑序）、J2（路径唯一且段合法）、J16（绑定目标存在）、
    /// 以及节点引用的池下标是否越界。违规时写诊断并返回 `false`。
    pub fn validate(&self, diags: &mut Diagnostics) -> bool {
        let mut ok = true;
        let mut seen: Vec<&ScenePath> = Vec::with_capacity(self.nodes.len());
        for (i, n) in self.nodes.iter().enumerate() {
            // J1: parent < self
            if let Some(p) = n.parent {
                if p as usize >= i {
                    ok = false;
                    diags.fatal(
                        "usd.err.tree.order",
                        n.path.as_str(),
                        format!("parent index {p} must be < self index {i}"),
                    );
                    continue;
                }
            }
            // J2: 路径合法且唯一
            for seg in n.path.segments() {
                if !crate::types::is_valid_segment(&seg.name()) {
                    ok = false;
                    diags.fatal(
                        "usd.err.path.invalid",
                        n.path.as_str(),
                        "path segment is not [A-Za-z_][A-Za-z0-9_]*",
                    );
                }
            }
            if seen.iter().any(|p| *p == &n.path) {
                ok = false;
                diags.fatal(
                    "usd.err.path.duplicate",
                    n.path.as_str(),
                    "duplicate path in stage",
                );
            }
            seen.push(&n.path);
            // 路径必须与父节点的路径形成直接父子关系（若父存在）
            if let Some(p) = n.parent {
                if let Some(pp) = &self.nodes.get(p as usize) {
                    match n.path.parent() {
                        Some(par) if par == pp.path => {}
                        _ => {
                            ok = false;
                            diags.fatal(
                                "usd.err.tree.parent_path",
                                n.path.as_str(),
                                format!("parent path mismatch with {}", pp.path),
                            );
                        }
                    }
                }
            }
            // J16: 绑定目标材质存在
            for b in &n.bindings {
                if self.materials.get(b.material.index()).is_none() {
                    ok = false;
                    diags.fatal(
                        "usd.err.binding.material_missing",
                        n.path.as_str(),
                        format!("binding targets missing material {}", b.material.0),
                    );
                }
            }
            // 池引用存在性
            match &n.payload {
                NodeKind::Mesh(id) if self.meshes.get(id.index()).is_none() => {
                    ok = false;
                    diags.fatal(
                        "usd.err.index.oob",
                        n.path.as_str(),
                        format!("mesh id {} out of range", id.0),
                    );
                }
                NodeKind::Light(id) if self.lights.get(id.index()).is_none() => {
                    ok = false;
                    diags.fatal(
                        "usd.err.index.oob",
                        n.path.as_str(),
                        format!("light id {} out of range", id.0),
                    );
                }
                NodeKind::Camera(id) if self.cameras.get(id.index()).is_none() => {
                    ok = false;
                    diags.fatal(
                        "usd.err.index.oob",
                        n.path.as_str(),
                        format!("camera id {} out of range", id.0),
                    );
                }
                NodeKind::Sphere { radius } if !(*radius > 0.0) => {
                    ok = false;
                    diags.recoverable(
                        "usd.err.geom.radius",
                        n.path.as_str(),
                        "sphere radius must be > 0",
                    );
                }
                _ => {}
            }
        }
        ok
    }

    /// 节点表是否拓扑序（`parent < self`）——O(N)。
    pub fn is_topo_ordered(&self) -> bool {
        self.nodes
            .iter()
            .enumerate()
            .all(|(i, n)| n.parent.is_none_or(|p| (p as usize) < i))
    }
}

/// 世界矩阵缓存。与 `nodes` 同长，一次前向遍历填满；失效只重算后缀（§5.3）。
#[derive(Clone, Debug)]
pub struct XformCache {
    world: Vec<Mat4>,
    /// 最小脏下标；`None` = 全干净。
    dirty_from: Option<usize>,
}

impl XformCache {
    /// 建空缓存；`n` 为节点数。
    pub fn new(n: usize) -> Self {
        Self {
            world: vec![Mat4::IDENTITY; n],
            dirty_from: Some(0),
        }
    }

    pub fn len(&self) -> usize {
        self.world.len()
    }

    pub fn is_empty(&self) -> bool {
        self.world.is_empty()
    }

    /// 标记从 `index` 起失效（增量求值用）。
    pub fn invalidate_from(&mut self, index: usize) {
        self.dirty_from = Some(match self.dirty_from {
            Some(d) => d.min(index),
            None => index,
        });
    }

    /// `W[i] = W[parent(i)] · L(i)`；父必须先于子（§5.1 T1 / 5.3.1 禁止递归）。
    pub fn update(&mut self, nodes: &[Node], time: f64) {
        if self.world.len() != nodes.len() {
            self.world.resize(nodes.len(), Mat4::IDENTITY);
            self.dirty_from = Some(0);
        }
        let start = self.dirty_from.unwrap_or(nodes.len()).min(nodes.len());
        for i in start..nodes.len() {
            let node = &nodes[i];
            let local = node.xform.matrix_at(time);
            let parent_world = match node.parent {
                Some(p) if (p as usize) < i => {
                    if node.xform.reset_xform_stack {
                        // T4 / 5.3.2：!resetXformStack! 命中时父矩阵按单位阵算，父关系仍保留。
                        Mat4::IDENTITY
                    } else {
                        self.world[p as usize]
                    }
                }
                _ => Mat4::IDENTITY,
            };
            self.world[i] = parent_world * local;
        }
        self.dirty_from = None;
    }

    /// 取世界矩阵；越界返回单位阵（不 panic，§5.3）。
    pub fn world(&self, i: u32) -> Mat4 {
        self.world
            .get(i as usize)
            .copied()
            .unwrap_or(Mat4::IDENTITY)
    }
}

/// 沿父链求出的有效可见性与用途（§6）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// 有效可见性：父链任一 `Invisible` 即为 `Invisible`。
    pub visible: bool,
    /// 有效用途：最近一个 authored 的值，未 authored 时继承。
    pub purpose: Purpose,
}

/// 一次前向遍历同时求世界矩阵、有效可见性、有效用途（§16 条 16.1）。
#[derive(Clone, Debug)]
pub struct ForwardCache {
    pub xform: XformCache,
    pub visible: Vec<bool>,
    pub purpose: Vec<Purpose>,
}

impl ForwardCache {
    pub fn new(n: usize) -> Self {
        Self {
            xform: XformCache::new(n),
            visible: vec![true; n],
            purpose: vec![Purpose::Default; n],
        }
    }

    /// 一次前向遍历（父先于子）；禁止三次遍历（§16.1）。
    pub fn update(&mut self, nodes: &[Node], time: f64) {
        let n = nodes.len();
        if self.xform.world.len() != n {
            self.xform.world.resize(n, Mat4::IDENTITY);
        }
        self.visible.resize(n, true);
        self.purpose.resize(n, Purpose::Default);
        for i in 0..n {
            let node = &nodes[i];
            let local = node.xform.matrix_at(time);
            let (parent_world, parent_visible, parent_purpose) = match node.parent {
                Some(p) if (p as usize) < i => (
                    if node.xform.reset_xform_stack {
                        Mat4::IDENTITY
                    } else {
                        self.xform.world[p as usize]
                    },
                    self.visible[p as usize],
                    self.purpose[p as usize],
                ),
                _ => (Mat4::IDENTITY, true, Purpose::Default),
            };
            self.xform.world[i] = parent_world * local;
            // V1 / 6.1：有效可见性 = 父链与；active=false 的子树整棵不参与（§4.3.3）。
            let self_visible =
                node.active && node.visible.eval(time) != Visibility::Invisible;
            self.visible[i] = parent_visible && self_visible;
            // V2 / 6.2：最近 authored 的 purpose 覆盖；None = 未 authored（§4.3 / USD purpose）。
            self.purpose[i] = node.purpose.unwrap_or(parent_purpose);
        }
        self.xform.dirty_from = None;
    }

    /// 取第 i 个节点的解析结果。
    pub fn resolved(&self, i: usize) -> Resolved {
        Resolved {
            visible: *self.visible.get(i).unwrap_or(&false),
            purpose: self.purpose.get(i).copied().unwrap_or(Purpose::Default),
        }
    }
}
