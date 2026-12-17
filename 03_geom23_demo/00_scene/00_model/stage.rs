// USD 符合性待核：未过契约 §21 三闸
//! 是什么：`00_model` 的**场景真值**——一份 `geom23_usd::Stage`（`/World` 下 `Looks` / `Assets` 两支），
//!   加上从它派生的两份渲染缓存（按 `MeshId` / `MaterialId` 下标的网格与材质），以及 `.usda` 的导出 / 导入。
//!
//! | prim | 类型 | 在规范里的位置 | 本层给什么 |
//! |---|---|---|---|
//! | `/World` | `Xform` | §13 场景根（`defaultPrim`、`upAxis="Z"`、`metersPerUnit=1`） | 根组 |
//! | `/World/Looks` | `Xform` | §8 材质的宿主范围 | 材质池的宿主 + 透射权重的落点（见下）|
//! | `/World/Looks/<look>` | `Material` | §8 `UsdPreviewSurface` | 一份 `MaterialAsset`（16 输入齐备）|
//! | `/World/Assets` | `Xform` | §7 几何的宿主范围 | 模型 prim 的父节点 |
//! | `/World/Assets/<name>` | `Mesh` | §7 几何 + §5 变换 + §9 绑定 | `points` / `normals` / `primvars:st` + `rel material:binding` |
//! | `/World/Lights` | `Xform` | §10 灯光宿主 | `write_lights(&Lighting)` 把 `01_light` 的灯舞台并进本组 |
//! | `/World/Cameras` | `Xform` | §11 相机宿主 | `write_camera(&Rig, aspect)` 把当前机位写成 `Cam` |
//! | `/World/Render` | `Xform` | §12 渲染设置 | **空组**：渲染设置由 `Stage.render` 承载，本层不另写 prim |
//!
//! 参数和返回：`ModelStage::new()` 空舞台（五支分组）；`from_stage(stage)` 校验 + 派生（导入走它）；
//!   `push_mesh(...)` **唯一**的「模型 → 舞台」写入点；`write_lights` / `write_camera` 是灯与相机
//!   进舞台的唯一入口（案例不裸改 `stage_mut()`）；`models()` / `draws()` / `model(path)`
//!   按 prim 取视图（`Model<'a>`）；`model_count()` / `total_triangles()` 读数；
//!   `set_display_name` / `display_name` 管用户标签；`export_usda` / `import_usda` 走 `geom23_usd_io`。
//! 一般用法：
//! ```ignore
//! let mut stage = ModelStage::new();
//! stage.push_mesh("ball", "gold", &preset.material(), &sphere_mesh, xform, true);
//! for m in stage.draws() { /* m.path() / m.mesh() / m.material() */ }
//! stage.export_usda(Path::new("showcase.usda"))?;
//! ```
//! 用在案例：`library/example/showcase`（石膏地台 + 13 颗材质球 + 4 个形状）与自己组装模型的任何装配层。
//!
//! # 为什么真值只有一份 `Stage`
//!
//! 旧写法里「对象表」是 `Vec<Model>`：号、摆放、可见性、材质、网格五件各存一份。那是**第二份真值**——
//! USD 文档一旦导出再导入，两份就要对账；对上算运气，对不上就是「画面与文件说的不是一回事」。
//! 现在真值只有 `Stage`（§13）：摆放是节点的 `xformOp`、可见性是 `visibility`、材质是 `Looks` 里的一份
//! `UsdPreviewSurface` 加一条 `rel material:binding`、几何是 `Assets` 里的一条 `Mesh`。
//! 其余全部**派生**（§15 / §16）：`meshes` / `materials` 两份缓存按池下标对齐，`Model<'a>` 是借出去的视图。
//!
//! 池化只在内存里成立：`.usda` 的每个 `Mesh` prim 各写一份 `points`（USD 没有「共享网格资产」这层），
//! 所以 `import_usda` 之后 `rebuild()` 会先按内容把池**并一次**（`repool_meshes`）：
//! 十三颗同半径的球读回来仍是「一份几何、十三个 prim」，与 `push_mesh` 建出来的形状一致。
//!
//! # 身份是 prim 路径，名字只是标签
//!
//! USD 的稳定身份就是路径（§4.3）：`/World/Assets/gold` 是那颗金球，改名（`displayName`）不改路径。
//! 所以本层没有自造的号段：`ObjId` 是**选中集**（`06_select`）的号，只有需要选中集的案例才发；
//! 展示场景按路径问（`model(path)`），改名不动任何一处判定（`00_必读/06` 条 19）。
//!
//! # 透射权重记在哪（USD 装不下的那一项）
//!
//! `UsdPreviewSurface` 没有透射输入，§8 又禁止拿 `inputs:opacity` 冒充。玻璃的折射界面权重是
//! **渲染器私有量**，只能走 §20 的未建模属性通道：它记在 `/World/Looks` 这个组 prim 的
//! `geom23:refraction:<材质名>` 上（`float`，默认不写 = 0）。为什么落在组上而不是材质 prim 上：
//! 材质 prim 的 `meta` 读写在 `usd_io` 里没有通道，写在节点上才能原样导出再读回；
//! 一个材质一条属性，十三个材质也不会出现「同一份材质两份权重」。
//! 材质本体仍是标准 `UsdPreviewSurface`——外面拿 Blender / usdview 打开是一份干净文件。

use std::path::Path;

use geom23_3d::{Mesh, Vertex3D};
use geom23_core::math::{Mat4, Vec2, Vec3};
use geom23_usd::bag::{Bag, UnknownAttr, UnknownValue};
use geom23_usd::stage::{
    GROUP_ASSETS, GROUP_CAMERAS, GROUP_LIGHTS, GROUP_LOOKS, GROUP_RENDER, ROOT_PRIM,
};
use geom23_usd::{
    Animated, Binding, CameraId, Diagnostics, ForwardCache, Interpolation, Limits, LightId,
    MaterialAsset, MaterialId, MeshAsset, MeshId, Node, NodeKind, Normal3, Point3, Primvar,
    PrimvarValues, Purpose, resolve_binding, Role, ScenePath, Severity, Stage, TexCoord2, Token,
    Topology, Visibility, Xform,
};

use crate::camera::Rig;
use crate::light::Lighting;

use super::Material;

/// 折射界面权重在 USD 里的属性名前缀：`geom23:refraction:<材质名>`，值类型 `float`。
const REFRACTION_PREFIX: &str = "geom23:refraction:";

/// 一个常量路径 → `ScenePath`（字面量写错只可能是代码 bug，这里直接 `expect`）。
fn path(s: &str) -> ScenePath {
    ScenePath::parse(s).expect("本文件里的 prim 路径都是常量字面量")
}

/// `/World/<分组>`（分组名只在 `geom23_usd::stage` 里定义一次，本文件不抄字符串）。
fn group(name: &str) -> ScenePath {
    path(&format!("{ROOT_PRIM}/{name}"))
}

/// 把用户给的名字洗成合法路径段（`^[A-Za-z_][A-Za-z0-9_]*$`，§1.4）。
///
/// 非法字符换 `_`；数字开头补 `m_`；空名给 `m`。名字只为可读，
/// 洗过之后仍然唯一（`unique_child` 负责撞名时加序号），所以「叫什么」不影响身份。
///
/// `pub(crate)`：`01_light` 写灯 prim 时复用同一份清洗规则，不另立第二套。
pub(crate) fn sanitize(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else if !out.is_empty() {
            out.push('_');
        }
    }
    if out.is_empty() {
        return "m".to_owned();
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert_str(0, "m_");
    }
    out
}

/// 一个 prim 的包（`displayName` / 未建模属性）。没有就建一条空包——包是 §20 的保留清单。
fn bag_mut<'a>(stage: &'a mut Stage, path: &ScenePath) -> &'a mut Bag {
    let i = match stage.bag.iter().position(|(p, _)| p == path) {
        Some(i) => i,
        None => {
            stage.bag.push((path.clone(), Bag::new()));
            stage.bag.len() - 1
        }
    };
    &mut stage.bag[i].1
}

/// 一次导入的读数（`import_usda` 的返回值；面板状态行与测试按它断言）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportReport {
    /// 舞台节点数（`stage.nodes`）。
    pub nodes: usize,
    /// 网格池大小（`stage.meshes`）。
    pub meshes: usize,
    /// 材质池大小（`stage.materials`）。
    pub materials: usize,
    /// Mesh prim 个数。
    pub models: usize,
    /// 全部 Mesh prim 的三角形总数（按 prim 数，共用一份网格的每颗各算一次）。
    pub triangles: u64,
}

impl ImportReport {
    /// 一行读数：面板 / 日志共用一份文字。
    pub fn summary(&self) -> String {
        format!(
            "{} 个 prim · {} 个 Mesh · {} 份材质 · {} 个模型 · {} 个三角形",
            self.nodes, self.meshes, self.materials, self.models, self.triangles
        )
    }
}

/// 一个模型的只读视图：路径 + 世界矩阵 + 网格 + 材质，**全部借自舞台**。
///
/// 它是视图不是记录：场景里改一处（`push_mesh` / 导入）之后重新问一次就是新值，不存在「视图没跟上真值」。
#[derive(Clone, Copy, Debug)]
pub struct Model<'a> {
    path: &'a ScenePath,
    name: Option<&'a str>,
    world: Mat4,
    visible: bool,
    purpose: Purpose,
    mesh: &'a Mesh,
    material: Option<&'a Material>,
}

impl<'a> Model<'a> {
    /// prim 路径（USD 的稳定身份，§4.3）。
    pub fn path(&self) -> &'a ScenePath {
        self.path
    }

    /// 用户标签（USD `displayName`）：没写过就是 `None`。
    ///
    /// 名字**不是**身份：改它不动路径、不动几何、不动像素（`00_必读/06` 条 19）。
    pub fn name(&self) -> Option<&'a str> {
        self.name
    }

    /// 世界矩阵（`p_world = world · p_local`，§5.3 一次前向遍历的结果）。
    pub fn world(&self) -> Mat4 {
        self.world
    }

    /// 摆放位置（世界矩阵作用在局部原点上）：生成器把形状的包围盒中心放在这里。
    pub fn position(&self) -> Vec3 {
        self.world.transform_point3(Vec3::ZERO)
    }

    /// 世界缩放（从世界矩阵分解出来，供「半径 × 缩放」这类读数用）。
    pub fn scale(&self) -> Vec3 {
        let (_, _, scale) = self.world.decompose();
        scale
    }

    /// 有效可见性（父链求与之后的：§6.1）。
    pub fn visible(&self) -> bool {
        self.visible
    }

    /// 有效用途（§6.2）：`default` / `render` 参与渲染。
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// 派生出来的渲染网格（`UV` / 法线都在顶点里，不另存一份）。
    pub fn mesh(&self) -> &'a Mesh {
        self.mesh
    }

    /// 绑定的材质（`rel material:binding` 解析出来的那份）；没绑就是 `None`。
    pub fn material(&self) -> Option<&'a Material> {
        self.material
    }
}

/// 模型段的场景真值：一份 `Stage` + 两份派生缓存。
///
/// 缓存的**下标就是池下标**（`meshes[i]` 是 `stage.meshes[i]` 的渲染网格），
/// 所以缓存永远不决定「有谁」，只决定「长什么样」——多一个少一个都以舞台为准。
pub struct ModelStage {
    /// 唯一真值：USD 舞台（§13）。
    stage: Stage,
    /// 按 `MeshId` 下标：`stage.meshes` 摊成的渲染网格。
    meshes: Vec<Mesh>,
    /// 按 `MaterialId` 下标：`stage.materials` 折出来的材质（`00_model::Material`）。
    materials: Vec<Material>,
}

impl ModelStage {
    /// 空舞台：`/World` 下建齐五支分组（§13.1），`Looks` / `Assets` 里还没有东西。
    pub fn new() -> Self {
        let mut stage = Stage::new();
        // 节点表必须是拓扑序（parent < self，J1）：根在前，其余五支都挂在 0 号上。
        stage.nodes = vec![
            Node::group(path(ROOT_PRIM), None),
            Node::group(group(GROUP_LOOKS), Some(0)),
            Node::group(group(GROUP_ASSETS), Some(0)),
            Node::group(group(GROUP_LIGHTS), Some(0)),
            Node::group(group(GROUP_CAMERAS), Some(0)),
            Node::group(group(GROUP_RENDER), Some(0)),
        ];
        Self {
            stage,
            meshes: Vec::new(),
            materials: Vec::new(),
        }
    }

    /// 从一份现成舞台起手（**导入**走这里）：先校验，再派生缓存。
    ///
    /// 任何一步不成立都返回 `Err` 且**不改任何东西**——调用方拿到的是「失败」，不是「半个场景」。
    pub fn from_stage(stage: Stage) -> Result<Self, String> {
        let mut diags = Diagnostics::default();
        if !stage.validate(&mut diags) {
            let first = diags
                .items()
                .iter()
                .find(|d| d.severity == Severity::Fatal)
                .or_else(|| diags.items().first())
                .map(|d| d.code)
                .unwrap_or("usd.err.validate");
            return Err(format!(
                "舞台未通过校验（{}；共 {} 条诊断）",
                first,
                diags.len()
            ));
        }
        if !stage.is_topo_ordered() {
            return Err("节点表不是拓扑序（parent < self）".to_owned());
        }
        let mut me = Self {
            stage,
            meshes: Vec::new(),
            materials: Vec::new(),
        };
        me.rebuild()?;
        Ok(me)
    }

    /// 场景真值（只读）：壳打印读数、测试核对规范不变量用。
    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// 按舞台重算两份派生缓存（舞台被外部改过之后调它）。
    ///
    /// 校验「网格非空、面索引不越界」：坏网格在这里就挡住，不进渲染器（§7 J3）。
    pub fn rebuild(&mut self) -> Result<(), String> {
        // 文件里每个 Mesh prim 各写一份 `points`（USD 没有「共享网格资产」这一层），
        // 读回来先按内容归并一次：内存池只是派生优化，同几何只留一份（§13）。
        self.repool_meshes();
        let meshes: Vec<Mesh> = self.stage.meshes.iter().map(unpack_mesh).collect();
        for (i, asset) in self.stage.meshes.iter().enumerate() {
            let indices = &asset.topology.face_vertex_indices;
            let points = meshes.get(i).map_or(0, |m| m.vertices().len());
            if points == 0 || indices.len() % 3 != 0 || indices.iter().any(|&v| v as usize >= points)
            {
                return Err(format!("第 {i} 个网格无效：空点表或面索引越界"));
            }
        }
        let refract = self.refractions();
        let materials: Vec<Material> = self
            .stage
            .materials
            .iter()
            .map(|asset| {
                let name = asset.path.name().map(|t| t.as_string()).unwrap_or_default();
                material_of(asset, refract_of(&refract, &name))
            })
            .collect();
        self.meshes = meshes;
        self.materials = materials;
        Ok(())
    }

    /// 把池里内容相同的网格并成一份，并把节点的 `NodeKind::Mesh` 改指到并完的下标。
    ///
    /// 只在**从文件导入**之后有意义：`.usda` 按 prim 写 `points`，十三颗同半径的球读回来是十三份
    /// 一样的数组；并一次之后内存里回到「一份几何、十三个 prim」，与 `push_mesh` 建出来的同形。
    /// 并的是**池**，不动任何 prim：路径、绑定、摆放一个不改。
    fn repool_meshes(&mut self) {
        let n = self.stage.meshes.len();
        let mut keep: Vec<usize> = Vec::with_capacity(n);
        let mut remap: Vec<u32> = vec![0; n];
        for old in 0..n {
            let dup = keep
                .iter()
                .position(|&k| same_geometry(&self.stage.meshes[k], &self.stage.meshes[old]));
            remap[old] = match dup {
                Some(new) => new as u32,
                None => {
                    keep.push(old);
                    (keep.len() - 1) as u32
                }
            };
        }
        if keep.len() == n {
            return; // 没有可并的：池子原样，连节点都不用摸。
        }
        for node in &mut self.stage.nodes {
            if let NodeKind::Mesh(id) = node.payload {
                node.payload = NodeKind::Mesh(MeshId(remap[id.index()]));
            }
        }
        let old = std::mem::take(&mut self.stage.meshes);
        self.stage.meshes = old
            .into_iter()
            .enumerate()
            .filter(|(i, _)| keep.contains(i))
            .map(|(_, asset)| asset)
            .collect();
    }

    /// 舞台里登记过的全部透射权重（材质名 → 权重）。
    fn refractions(&self) -> Vec<(String, f32)> {
        let looks = group(GROUP_LOOKS);
        self.stage
            .bag
            .iter()
            .find(|(p, _)| p == &looks)
            .map(|(_, b)| {
                b.meta
                    .attrs
                    .iter()
                    .filter_map(|a| {
                        let full = a.name.as_string();
                        let name = full.strip_prefix(REFRACTION_PREFIX)?;
                        match &a.value {
                            Animated::Const(UnknownValue::Float(v)) => {
                                Some((name.to_owned(), *v))
                            }
                            _ => None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// **唯一**的「往舞台里加一个模型」写入点：网格进池、材质进 `Looks`、节点按拓扑序追加。
    ///
    /// - 网格按内容去重：13 颗同半径的球共用一份 `Mesh` 资产（§13 池化的本意），节点各引用各的；
    /// - 材质按名字去重（`/World/Looks/<look>`）：同名同内容就地更新，不复制第二份；
    /// - 名字撞车时自动加序号（`gold_2`），identity 仍是路径。
    ///
    /// 参数不可用（空网格）返回 `None` 且**不动舞台**——与生成器的「不给号」同一个原则。
    pub fn push_mesh(
        &mut self,
        name: &str,
        look: &str,
        material: &Material,
        mesh: &Mesh,
        xform: Xform,
        visible: bool,
    ) -> Option<ScenePath> {
        if mesh.is_empty() {
            return None;
        }
        let assets = group(GROUP_ASSETS);
        let parent = self.stage.find_node(&assets)?.index() as u32;
        let path = self.unique_child(&assets, name)?;

        // ① 网格池（§7）：内容相同就复用，否则摊成 USD 属性入池，缓存同步跟上。
        let asset = pack_mesh(&path, mesh);
        let mesh_id = match self
            .stage
            .meshes
            .iter()
            .position(|a| same_geometry(a, &asset))
        {
            Some(i) => MeshId(i as u32),
            None => {
                self.stage.meshes.push(asset);
                self.meshes.push(mesh.clone());
                MeshId((self.stage.meshes.len() - 1) as u32)
            }
        };

        // ② 材质池（§8）+ 透射权重（§20 通道）。
        let material_id = self.push_material(look, material);

        // ③ 节点（§4.3 / §5 / §6 / §9）：可见性写 `visibility`，绑定写关系，不写字段。
        let mut node = Node::with_payload(path.clone(), Some(parent), xform, NodeKind::Mesh(mesh_id));
        if !visible {
            node.visible = Animated::Const(Visibility::Invisible);
        }
        node.bindings.push(Binding::weaker(material_id, Purpose::Default));
        self.stage.nodes.push(node);

        // ④ 用户标签进 `displayName`（元数据，不是身份）。
        self.set_display_name(&path, name);
        Some(path)
    }

    /// 往材质池放一份 `UsdPreviewSurface`（同名就地覆盖），返回材质下标。
    ///
    /// 材质 → 渲染器只走 `Material` 这一层：池里存 USD 表面，缓存里存由它折回来的 `Material`，
    /// 两边同源（`material_of` 是唯一转换点），不出现「USD 一个数、渲染器另一个数」。
    pub fn push_material(&mut self, name: &str, material: &Material) -> MaterialId {
        let look = sanitize(name);
        let path = group(GROUP_LOOKS)
            .child(&look)
            .expect("group() 给出的是绝对路径，child 只会因段名非法失败");
        let asset = MaterialAsset::new(path.clone(), material.surface().clone());
        let cached = material_of(&asset, material.refraction().clamp(0.0, 1.0));
        let id = match self.stage.materials.iter().position(|a| a.path == path) {
            Some(i) => {
                self.stage.materials[i] = asset;
                self.materials[i] = cached;
                MaterialId(i as u32)
            }
            None => {
                self.stage.materials.push(asset);
                self.materials.push(cached);
                MaterialId((self.stage.materials.len() - 1) as u32)
            }
        };
        write_refraction(&mut self.stage, &look, material.refraction());
        id
    }

    /// 舞台里所有 Mesh prim 的视图（含隐藏的）：读数与测试用，画之前先过 [`ModelStage::draws`]。
    pub fn models(&self) -> Vec<Model<'_>> {
        let fwd = self.forward();
        (0..self.stage.nodes.len())
            .filter(|&i| matches!(self.stage.nodes[i].payload, NodeKind::Mesh(_)))
            .filter_map(|i| self.view(&fwd, i, false))
            .collect()
    }

    /// 本轮要画的模型：可见 + 参与渲染（§6.1 / §6.2），绑定已解析。
    ///
    /// 这是装配层的第 2–4 步（§16.3）：筛可见、筛用途、解析绑定**必须**在这里做完，
    /// 渲染器不许再碰舞台。顺序 = 节点表顺序（父先于子，天然稳定）。
    pub fn draws(&self) -> Vec<Model<'_>> {
        let fwd = self.forward();
        (0..self.stage.nodes.len())
            .filter(|&i| matches!(self.stage.nodes[i].payload, NodeKind::Mesh(_)))
            .filter_map(|i| self.view(&fwd, i, true))
            .collect()
    }

    /// 按 prim 路径取一个模型的视图（唯一的查法：名字不参与定位）。
    pub fn model(&self, path: &ScenePath) -> Option<Model<'_>> {
        let fwd = self.forward();
        let i = self.stage.find_node(path)?.index();
        self.view(&fwd, i, false)
    }

    /// Mesh prim 个数（读数卡的「模型数量」）。
    pub fn model_count(&self) -> usize {
        self.stage
            .nodes
            .iter()
            .filter(|n| matches!(n.payload, NodeKind::Mesh(_)))
            .count()
    }

    /// 全精度总面数：按 **prim** 数，共用一份网格的每颗各算一次（读数与测试共用）。
    pub fn total_triangles(&self) -> u64 {
        self.models()
            .iter()
            .map(|m| m.mesh().triangle_count() as u64)
            .sum()
    }

    /// 改用户标签（USD `displayName`）：找不到路径返回 `false`。
    ///
    /// 名字是用户层面的事——不校验唯一、不改路径、不改像素（`00_必读/06` 条 19）。
    pub fn set_display_name(&mut self, path: &ScenePath, name: &str) -> bool {
        if self.stage.find_node(path).is_none() {
            return false;
        }
        bag_mut(&mut self.stage, path).meta.display_name = Some(name.into());
        true
    }

    /// 读用户标签（没写过就是 `None`）。
    pub fn display_name(&self, path: &ScenePath) -> Option<&str> {
        self.stage
            .bag
            .iter()
            .find(|(p, _)| p == path)
            .and_then(|(_, b)| b.meta.display_name.as_deref())
    }

    /// 把 `Lighting` 自己的灯舞台并进本舞台的 `/World/Lights`（导出前调用）。
    ///
    /// 整体替换灯子树：先摘掉本舞台所有 `NodeKind::Light` 节点并清空灯池（被删节点之后的
    /// 父下标按旧→新映射重写），再按源舞台拓扑序把太阳 / 穹顶 / 各盏灯追加回来。重复调用
    /// 结果不变（幂等）：灯池与灯节点数都不涨。网格 / 材质池按各自的 `MeshId` / `MaterialId`
    /// 下标，不随节点增删变化。
    pub fn write_lights(&mut self, light: &Lighting) {
        let src = light.stage();
        let lights_group = group(GROUP_LIGHTS);

        // 1) 摘除旧灯节点，建旧下标 → 新下标（灯是叶子，没有节点以灯为父；通用重映射兜底）。
        let mut old_to_new: Vec<Option<u32>> = vec![None; self.stage.nodes.len()];
        let mut kept: Vec<Node> = Vec::with_capacity(self.stage.nodes.len());
        for (old, node) in self.stage.nodes.drain(..).enumerate() {
            if matches!(node.payload, NodeKind::Light(_)) {
                old_to_new[old] = None;
            } else {
                old_to_new[old] = Some(kept.len() as u32);
                kept.push(node);
            }
        }
        for node in &mut kept {
            if let Some(parent) = node.parent {
                node.parent = old_to_new[parent as usize];
            }
        }
        self.stage.nodes = kept;
        self.stage.lights.clear();

        // 2) 目标 Lights 组的新下标（正常建场时它就在；导入的旧文件缺组则补建）。
        let parent = match self
            .stage
            .nodes
            .iter()
            .position(|n| n.path == lights_group)
        {
            Some(i) => i as u32,
            None => {
                let idx = self.stage.nodes.len() as u32;
                self.stage
                    .nodes
                    .push(Node::group(lights_group.clone(), Some(0)));
                idx
            }
        };

        // 3) 按源舞台顺序复制灯资产 + 节点，父统一指向本舞台 Lights 组。
        for src_node in &src.nodes {
            let NodeKind::Light(src_id) = &src_node.payload else {
                continue;
            };
            let Some(asset) = src.lights.get(src_id.index()) else {
                continue;
            };
            let mut asset = asset.clone();
            let path = src_node.path.clone();
            asset.path = path.clone();
            let xform = src_node.xform.clone();
            let id = LightId(self.stage.lights.len() as u32);
            self.stage.lights.push(asset);
            self.stage.nodes.push(Node::with_payload(
                path,
                Some(parent),
                xform,
                NodeKind::Light(id),
            ));
        }
    }

    /// 把 `Rig` 当前机位写成 `/World/Cameras/Cam`（导出前调用）。
    ///
    /// 已存在同名相机节点时原地更新变换与镜头（幂等）；否则在 Cameras 组下追加。
    /// 焦距 / 片基 / 投影 / 裁剪面口径与 `demo_usd::sync_document` 一致（见 [`Rig::camera_asset`]）。
    pub fn write_camera(&mut self, rig: &Rig, aspect: f32) {
        let cameras_group = group(GROUP_CAMERAS);
        let cam_path = cameras_group
            .child("Cam")
            .expect("Cam 是合法路径段");
        let asset = rig.camera_asset(cam_path.clone(), aspect);
        let xform = asset.xform.clone();

        let parent = match self
            .stage
            .nodes
            .iter()
            .position(|n| n.path == cameras_group)
        {
            Some(i) => i as u32,
            None => {
                let idx = self.stage.nodes.len() as u32;
                self.stage
                    .nodes
                    .push(Node::group(cameras_group.clone(), Some(0)));
                idx
            }
        };

        let existing = self
            .stage
            .nodes
            .iter()
            .position(|n| n.path == cam_path);
        if let Some(idx) = existing {
            let cid = match &self.stage.nodes[idx].payload {
                NodeKind::Camera(cid) => Some(*cid),
                _ => None,
            };
            self.stage.nodes[idx].xform = xform;
            if let Some(cid) = cid {
                if let Some(slot) = self.stage.cameras.get_mut(cid.index()) {
                    *slot = asset;
                }
            }
        } else {
            let id = CameraId(self.stage.cameras.len() as u32);
            self.stage.cameras.push(asset);
            self.stage.nodes.push(Node::with_payload(
                cam_path,
                Some(parent),
                xform,
                NodeKind::Camera(id),
            ));
        }
    }

    /// 把当前舞台写成 `.usda`（单层单文件、确定性输出），返回写出字节数。
    pub fn export_usda(&self, path: &Path) -> Result<usize, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("建目录 {} 失败：{e}", parent.display()))?;
            }
        }
        let saved = geom23_usd_io::file::save(path, &self.stage, None)
            .map_err(|e| format!("写 {} 失败：{e}", path.display()))?;
        Ok(saved.bytes)
    }

    /// 导入 `.usda`：读回舞台，再按**与建场景同一条派生路**重建网格与材质两份缓存。
    ///
    /// **先建后换**：读不了 / 未过校验 / 非拓扑序 / 网格坏，都返回 `Err` 且旧舞台一个字段都不动——
    /// 导入失败不许把正在看的画面弄没。
    pub fn import_usda(&mut self, path: &Path) -> Result<ImportReport, String> {
        let loaded = geom23_usd_io::file::load(path, &Limits::DEFAULT)
            .map_err(|e| format!("读 {} 失败：{e}", path.display()))?;
        let next = Self::from_stage(loaded.stage)?;
        let report = ImportReport {
            nodes: next.stage.nodes.len(),
            meshes: next.stage.meshes.len(),
            materials: next.stage.materials.len(),
            models: next.model_count(),
            triangles: next.total_triangles(),
        };
        self.stage = next.stage;
        self.meshes = next.meshes;
        self.materials = next.materials;
        Ok(report)
    }

    /// 一次前向遍历（§16.1：世界矩阵 / 可见性 / 用途一次算完，禁止三次遍历）。
    ///
    /// 每次查询现算：本层节点数是十几个，比维护一份失效缓存便宜，也不会出现「缓存没跟上」。
    fn forward(&self) -> ForwardCache {
        let mut fwd = ForwardCache::new(self.stage.nodes.len());
        fwd.update(&self.stage.nodes, 0.0);
        fwd
    }

    /// 一条节点 → 一个视图（`renderable_only` = 装配层的筛法）。
    fn view<'a>(&'a self, fwd: &ForwardCache, i: usize, renderable_only: bool) -> Option<Model<'a>> {
        let node = self.stage.nodes.get(i)?;
        let NodeKind::Mesh(mesh_id) = node.payload else {
            return None;
        };
        let mesh = self.meshes.get(mesh_id.index())?;
        let resolved = fwd.resolved(i);
        if renderable_only && (!resolved.visible || !resolved.purpose.is_renderable()) {
            return None;
        }
        // 绑定解析（B5）：子集 > 本节点 > 祖链；只认与有效用途相同的那一支。
        let material = resolve_binding(node, None, &self.stage, resolved.purpose)
            .and_then(|id| self.materials.get(id.index()));
        let name = self.display_name(&node.path);
        Some(Model {
            path: &node.path,
            name,
            world: fwd.xform.world(u32::try_from(i).ok()?),
            visible: resolved.visible,
            purpose: resolved.purpose,
            mesh,
            material,
        })
    }

    /// 在 `parent` 下取一个没被占用的子路径（撞名加序号，不覆盖已有 prim）。
    fn unique_child(&self, parent: &ScenePath, name: &str) -> Option<ScenePath> {
        let base = sanitize(name);
        for k in 0..1000 {
            let seg = if k == 0 {
                base.clone()
            } else {
                format!("{base}_{}", k + 1)
            };
            let candidate = parent.join(&[&seg])?;
            if self.stage.find_node(&candidate).is_none() {
                return Some(candidate);
            }
        }
        None
    }
}

impl Default for ModelStage {
    fn default() -> Self {
        Self::new()
    }
}

/// 两条网格资产是否**同一份几何**（拓扑 + 属性逐项相等；路径只是资产身份，不参与比较）。
///
/// 用于池化：13 颗同半径的球摊出来是同一条 `Mesh`，池里只该有一份。
fn same_geometry(a: &MeshAsset, b: &MeshAsset) -> bool {
    a.topology == b.topology && a.primvars == b.primvars
}

/// 工具包网格 → USD `MeshAsset`（§7）：顶点摊成 `points` / `normals` / `primvars:st` 三条
/// `vertex` 插值的 primvar，面表全三角，包围盒 `extent` 由 `MeshAsset::new` 算（J9）。
///
/// USD规范要求：这是「网格进舞台」的唯一一条映射路；案例自己的副本（`demo_usd`）属于叶子样例，
/// 不许被依赖，也不许把它搬进 SDK（SDK 只读）。
pub fn pack_mesh(asset_path: &ScenePath, mesh: &Mesh) -> MeshAsset {
    let verts = mesh.vertices();
    let points: Vec<Point3> = verts
        .iter()
        .map(|v| Point3::new(v.position[0], v.position[1], v.position[2]))
        .collect();
    let normals: Vec<Normal3> = verts
        .iter()
        .map(|v| Normal3::new(v.normal[0], v.normal[1], v.normal[2]))
        .collect();
    let st: Vec<TexCoord2> = verts
        .iter()
        .map(|v| TexCoord2::new(v.uv0[0], v.uv0[1]))
        .collect();
    let indices = mesh.indices();
    assert_eq!(indices.len() % 3, 0, "图元只产出三角面表");
    let topology = Topology::new(vec![3u32; indices.len() / 3], indices.to_vec())
        .expect("三角面表的 counts 与 indices 一一对应");
    let primvars = vec![
        Primvar {
            name: Token::intern("points"),
            role: Role::Point,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::Point(points),
            indices: None,
        },
        Primvar {
            name: Token::intern("normals"),
            role: Role::Normal,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::Normal(normals),
            indices: None,
        },
        Primvar {
            name: Token::intern("st"),
            role: Role::TexCoord,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::TexCoord(st),
            indices: None,
        },
    ];
    MeshAsset::new(asset_path.clone(), topology, primvars)
}

/// USD `MeshAsset` → 工具包网格（§15：渲染只吃由舞台派生的东西）。
///
/// 切线位不建（本层的材质没有 `normal` 贴图）：`Vertex3D` 的四项里给单位 `+X` 填满。
pub fn unpack_mesh(asset: &MeshAsset) -> Mesh {
    let points = match asset.primvar("points").map(|p| &p.values) {
        Some(PrimvarValues::Point(v)) => v.as_slice(),
        _ => &[],
    };
    let normals = match asset.primvar("normals").map(|p| &p.values) {
        Some(PrimvarValues::Normal(v)) => v.as_slice(),
        _ => &[],
    };
    let st = match asset.primvar("st").map(|p| &p.values) {
        Some(PrimvarValues::TexCoord(v)) => v.as_slice(),
        _ => &[],
    };
    let verts: Vec<Vertex3D> = (0..points.len())
        .map(|i| {
            let p = points[i].0;
            let n = normals.get(i).map(|n| n.0).unwrap_or(Vec3::Z);
            let uv = st
                .get(i)
                .map(|t| Vec2::new(t.0[0], t.0[1]))
                .unwrap_or(Vec2::ZERO);
            Vertex3D::new(p, n, uv, Vec3::X)
        })
        .collect();
    Mesh::from_triangles(verts, asset.topology.face_vertex_indices.clone())
}

/// USD 材质 → `00_model::Material`（材质 → 消费者的唯一转换点）。
///
/// 表面原样搬进 `Material::from_surface`，透射权重从舞台的 `§20` 通道补回来；
/// 索引器 / 粗糙度这些「再折一次」的活归 `Material::folded()` / `render_surface()`，这里不重复。
pub fn material_of(asset: &MaterialAsset, refraction: f32) -> Material {
    Material::from_surface(asset.surface.clone(), refraction)
}

/// 读一条透射权重（材质名 → 权重；没登记就是 0）。
fn refract_of(table: &[(String, f32)], name: &str) -> f32 {
    table
        .iter()
        .find(|(n, _)| n == name)
        .map_or(0.0, |(_, v)| *v)
}

/// 写一条透射权重：`0` 就是「没这项」，把属性删掉（导出文件里不留噪声）。
fn write_refraction(stage: &mut Stage, look: &str, value: f32) {
    let attr_name = format!("{REFRACTION_PREFIX}{look}");
    let bag = bag_mut(stage, &group(GROUP_LOOKS));
    bag.meta.attrs.retain(|a| a.name.as_string() != attr_name);
    if value > 0.0 {
        bag.meta.attrs.push(UnknownAttr::new(
            &attr_name,
            "float",
            Animated::Const(UnknownValue::Float(value)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_3d::camera::controller::OrbitLimits;
    use geom23_3d::SphereDesc;
    use geom23_core::math::Quat;
    use geom23_render::Scene;
    use geom23_usd::{LightAsset, Limits};

    /// 落点用案例目录下的 `_tmp/`：系统临时目录在部分机器上不可写（PermissionDenied）。
    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("_tmp");
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir.join(format!(
            "geom23_model_stage_{name}_{}.usda",
            std::process::id()
        ))
    }

    fn sphere(radius: f32) -> Mesh {
        SphereDesc {
            segments: 16,
            rings: 8,
            radius,
            center: Vec3::ZERO,
        }
        .generate()
    }

    fn xform_at(x: f32, z: f32) -> Xform {
        let q = Quat::IDENTITY;
        Xform::from_ops(vec![
            geom23_usd::XformOp::translate(Vec3::new(x, 0.0, z)),
            geom23_usd::XformOp::Orient(Animated::Const([q.w, q.x, q.y, q.z])),
        ])
    }

    /// 空舞台就是 §13 的五支分组，且过 J1 / J2 校验。
    #[test]
    fn a_new_stage_has_the_five_groups_in_topo_order() {
        let stage = ModelStage::new();
        let s = stage.stage();
        let mut diags = Diagnostics::default();
        assert!(s.validate(&mut diags), "空舞台也要过校验");
        assert!(s.is_topo_ordered());
        assert_eq!(s.meta.up.usd_token(), "Z", "upAxis 恒为 Z（§27.1）");
        assert_eq!(s.meta.meters_per_unit, 1.0, "metersPerUnit 恒为 1.0（§3）");
        assert_eq!(s.meta.default_prim.as_str(), "/World");
        let paths: Vec<&str> = s.nodes.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "/World",
                "/World/Looks",
                "/World/Assets",
                "/World/Lights",
                "/World/Cameras",
                "/World/Render"
            ]
        );
        assert_eq!(s.nodes[0].parent, None, "根节点没有父");
        assert!(stage.models().is_empty());
    }

    /// 加一个模型：网格进池、材质进 Looks、节点带绑定与 `displayName`，且身份是路径。
    #[test]
    fn pushing_a_model_writes_mesh_material_and_binding() {
        let mut stage = ModelStage::new();
        let gold = super::super::Preset::Gold.material();
        let p = stage
            .push_mesh("gold", "gold", &gold, &sphere(0.35), xform_at(1.0, 0.35), true)
            .expect("半径合法");
        assert_eq!(p.as_str(), "/World/Assets/gold");

        let s = stage.stage();
        assert_eq!(s.meshes.len(), 1);
        assert_eq!(s.materials.len(), 1);
        assert_eq!(s.materials[0].path.as_str(), "/World/Looks/gold");
        let node = &s.nodes[s.find_node(&p).expect("节点在").index()];
        assert_eq!(node.bindings.len(), 1, "一个 Mesh 一份绑定（§9）");
        assert_eq!(node.bindings[0].purpose, Purpose::Default);
        assert!(stage.display_name(&p) == Some("gold"), "名字进 displayName");

        let m = stage.model(&p).expect("按路径取得到");
        assert_eq!(m.name(), Some("gold"));
        assert!((m.position().x - 1.0).abs() < 1e-6, "摆放读世界矩阵");
        assert_eq!(m.material().map(|x| x.metallic()), Some(1.0), "金是金属");
        assert_eq!(stage.model_count(), 1);
        assert_eq!(stage.total_triangles(), m.mesh().triangle_count() as u64);
    }

    /// 同几何去重：两颗同半径的球共用一份网格资产，节点各引用各的。
    #[test]
    fn identical_geometry_is_pooled_but_every_prim_stays() {
        let mut stage = ModelStage::new();
        let plaster = super::super::Preset::Plaster.material();
        let a = stage
            .push_mesh("a", "plaster", &plaster, &sphere(0.35), xform_at(-1.0, 0.35), true)
            .expect("合法");
        let b = stage
            .push_mesh("b", "plaster", &plaster, &sphere(0.35), xform_at(1.0, 0.35), true)
            .expect("合法");
        assert_eq!(stage.stage().meshes.len(), 1, "同一条几何只该有一份");
        assert_eq!(stage.stage().materials.len(), 1, "同一份石膏只该有一份材质");
        assert_eq!(stage.model_count(), 2, "两个 prim 各是各的模型");
        assert_eq!(stage.models().len(), 2);
        // 面数按 prim 数：两颗球 = 两倍（不是「池里一份所以只算一次」）。
        let once = stage.model(&a).expect("在").mesh().triangle_count() as u64;
        assert_eq!(stage.total_triangles(), once * 2);
        assert_ne!(a, b);
    }

    /// 撞名不覆盖：同名两次给 `_2`，已有 prim 原样保留。
    #[test]
    fn a_name_collision_does_not_overwrite_the_existing_prim() {
        let mut stage = ModelStage::new();
        let m = super::super::Material::WHITE_ROUGH;
        let a = stage
            .push_mesh("ball", "mat", &m, &sphere(0.5), xform_at(0.0, 0.5), true)
            .expect("合法");
        let b = stage
            .push_mesh("ball", "mat", &m, &sphere(0.25), xform_at(2.0, 0.25), true)
            .expect("合法");
        assert_eq!(a.as_str(), "/World/Assets/ball");
        assert_eq!(b.as_str(), "/World/Assets/ball_2");
        assert_eq!(stage.models().len(), 2);
        assert_eq!(
            stage.models()[0].mesh().bounds().size().x,
            1.0f32,
            "先加的那颗半径 0.5 没被后来的覆盖"
        );
    }

    /// 隐藏的模型留在舞台里、进得了 `models()`，但**不进** `draws()`（§6.1）。
    #[test]
    fn an_invisible_model_stays_in_the_stage_but_not_in_the_draw_list() {
        let mut stage = ModelStage::new();
        stage
            .push_mesh("ghost", "mat", &super::super::Material::WHITE_ROUGH, &sphere(0.5), xform_at(0.0, 0.5), false)
            .expect("合法");
        assert_eq!(stage.models().len(), 1);
        assert!(stage.draws().is_empty(), "不可见的模型不许进绘制清单");
        assert!(!stage.models()[0].visible());
    }

    /// 改名不动身份：路径、几何、材质、绘制清单一条都不变。
    #[test]
    fn renaming_only_touches_the_display_name() {
        let mut stage = ModelStage::new();
        let gold = super::super::Preset::Gold.material();
        let p = stage
            .push_mesh("gold", "gold", &gold, &sphere(0.35), xform_at(0.0, 0.35), true)
            .expect("合法");
        let before = stage.model(&p).expect("在").mesh().triangle_count();

        assert!(stage.set_display_name(&p, "叫什么都行"));
        let m = stage.model(&p).expect("按路径照旧取得到");
        assert_eq!(m.name(), Some("叫什么都行"));
        assert_eq!(m.path().as_str(), "/World/Assets/gold", "改名不换路径");
        assert_eq!(m.mesh().triangle_count(), before);
        assert_eq!(stage.draws().len(), 1);
        // 不存在的路径：拒绝，且不建空包。
        assert!(!stage.set_display_name(&path("/World/Assets/missing"), "x"));
    }

    /// 导出 → 读回：prim / 网格 / 材质 / 名字 / 透射权重全都回得来。
    #[test]
    fn usda_roundtrips_through_the_reader() {
        let out = temp("roundtrip");
        let _ = std::fs::remove_file(&out);

        let mut stage = ModelStage::new();
        let gold = super::super::Preset::Gold.material();
        let glass = super::super::Preset::Glass.material();
        let p = stage
            .push_mesh("gold", "gold", &gold, &sphere(0.35), xform_at(0.0, 0.35), true)
            .expect("合法");
        stage
            .push_mesh("glass", "glass", &glass, &sphere(0.2), xform_at(1.0, 0.2), true)
            .expect("合法");

        let bytes = stage.export_usda(&out).expect("写 usda 成功");
        assert!(bytes > 0);
        let text = std::fs::read_to_string(&out).expect("读回文本");
        for needle in [
            "#usda 1.0",
            "upAxis = \"Z\"",
            "def Mesh",
            "UsdPreviewSurface",
            "primvars:st",
            "rel material:binding",
        ] {
            assert!(text.contains(needle), "导出的 .usda 缺 `{needle}`");
        }

        // 读回到一份**新**的舞台：真值来自文件，不是内存里那份。
        let mut fresh = ModelStage::new();
        let report = fresh.import_usda(&out).expect("导入成功");
        assert_eq!(report.nodes, stage.stage().nodes.len());
        assert_eq!(
            report.meshes, 2,
            "两颗球半径不同（0.35 / 0.2）→ 池里两份，导入后也不许糊成一份"
        );
        assert_eq!(report.materials, 2);
        assert_eq!(report.models, 2);
        assert!(report.summary().contains("2 个模型"));

        let gm = fresh.model(&p).expect("导入后按同一路径取得到");
        assert_eq!(gm.name(), Some("gold"), "displayName 要跟着回来");
        assert_eq!(gm.material().map(|m| m.metallic()), Some(1.0));
        // 透射权重走 §20 通道：玻璃导回来仍是玻璃，其余材质仍是 0。
        let glass_path = path("/World/Assets/glass");
        assert_eq!(
            fresh.model(&glass_path).and_then(|m| m.material()).map(|m| m.refraction()),
            Some(super::super::GLASS_REFRACTION),
            "玻璃的折射权重必须过一趟文件还在"
        );
        assert_eq!(gm.material().map(|m| m.refraction()), Some(0.0));
        let _ = std::fs::remove_file(&out);
    }

    /// 导出的 `.usda` 里 `/World/Lights` 下有太阳与点/面光，`/World/Cameras/Cam` 是 Camera。
    #[test]
    fn exported_usda_has_lights_and_camera_under_host_groups() {
        let out = temp("lights_camera");
        let _ = std::fs::remove_file(&out);

        let mut light = Lighting::new();
        let mut world = Scene::empty();
        light.apply(&mut world);

        let mut stage = ModelStage::new();
        stage.write_lights(&light);
        let rig = Rig::new(
            Vec3::new(0.0, 0.3, 0.45),
            9.5,
            -75.0,
            20.0,
            OrbitLimits::new(85.0_f32.to_radians(), 1.5, 40.0),
        );
        stage.write_camera(&rig, 16.0 / 9.0);

        let bytes = stage.export_usda(&out).expect("导出 usda 成功");
        assert!(bytes > 0, "导出字节数应为正");
        let text = std::fs::read_to_string(&out).expect("读回导出文本");

        // 文本层：太阳（DistantLight）+ 至少一盏点/面光；相机 prim 名为 Cam、透视投影。
        assert!(text.contains("DistantLight"), "导出文本缺 DistantLight（太阳）");
        assert!(
            text.contains("SphereLight") || text.contains("RectLight"),
            "导出文本至少要有一盏 SphereLight 或 RectLight"
        );
        assert!(text.contains("def Camera"), "导出文本缺 Camera prim");
        assert!(text.contains("\"Cam\""), "相机 prim 名应为 Cam");
        assert!(text.contains("perspective"), "相机投影应为 perspective");

        // 结构层：灯路径都在 /World/Lights 下，且 /World/Cameras/Cam 是 Camera 节点。
        let mut fresh = ModelStage::new();
        fresh.import_usda(&out).expect("导入成功");
        let light_paths: Vec<&str> = fresh
            .stage()
            .nodes
            .iter()
            .filter_map(|n| match &n.payload {
                NodeKind::Light(_) => Some(n.path.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            light_paths.iter().any(|p| p.starts_with("/World/Lights/")),
            "灯必须挂在 /World/Lights 下，实际：{light_paths:?}"
        );
        assert!(
            light_paths.iter().any(|p| p.contains("Sun")),
            "应有太阳节点，实际：{light_paths:?}"
        );

        let cam_node = fresh
            .stage()
            .nodes
            .iter()
            .find(|n| n.path.as_str() == "/World/Cameras/Cam")
            .expect("必须有 /World/Cameras/Cam");
        assert!(
            matches!(cam_node.payload, NodeKind::Camera(_)),
            "/World/Cameras/Cam 必须是 Camera prim"
        );
        let cam = fresh.stage().cameras.first().expect("相机资产存在");
        assert_eq!(
            cam.projection,
            geom23_usd::Projection::Perspective,
            "相机应为透视投影"
        );
        assert!(cam.lens.focal_length > 0.0, "焦距应由 fov 反算为正值");
        let expect_h = cam.lens.v_aperture * (16.0 / 9.0);
        assert!(
            (cam.lens.h_aperture - expect_h).abs() < 1e-4,
            "水平片基应按宽高比 {expect_h} 写，实得 {}",
            cam.lens.h_aperture
        );

        let _ = std::fs::remove_file(&out);
    }

    /// 写出再读回，每盏灯的 kind/color/intensity/exposure/normalize/params/shaping 逐字段相等。
    #[test]
    fn exported_lights_roundtrip_field_by_field() {
        let out = temp("light_roundtrip");
        let _ = std::fs::remove_file(&out);

        let mut light = Lighting::new();
        let mut world = Scene::empty();
        light.apply(&mut world);

        let mut stage = ModelStage::new();
        stage.write_lights(&light);
        let original: Vec<LightAsset> = stage.stage().lights.clone();
        assert!(!original.is_empty(), "默认场景至少有太阳与示例灯");

        stage.export_usda(&out).expect("导出成功");

        let mut fresh = ModelStage::new();
        fresh.import_usda(&out).expect("导入成功");
        let imported = &fresh.stage().lights;
        assert_eq!(
            imported.len(),
            original.len(),
            "灯数量导出再读回必须一致"
        );

        for (i, (o, g)) in original.iter().zip(imported.iter()).enumerate() {
            assert_eq!(o.path, g.path, "第 {i} 盏路径不一致");
            assert_eq!(o.kind, g.kind, "第 {i} 盏 kind 不一致");
            assert_eq!(
                o.color.eval(0.0),
                g.color.eval(0.0),
                "第 {i} 盏 color 不一致"
            );
            assert_eq!(
                o.intensity.eval(0.0),
                g.intensity.eval(0.0),
                "第 {i} 盏 intensity 不一致"
            );
            assert_eq!(o.exposure, g.exposure, "第 {i} 盏 exposure 不一致");
            assert_eq!(o.normalize, g.normalize, "第 {i} 盏 normalize 不一致");
            assert_eq!(o.params, g.params, "第 {i} 盏 params 不一致");
            assert_eq!(o.shaping, g.shaping, "第 {i} 盏 shaping 不一致");
        }

        let _ = std::fs::remove_file(&out);
    }

    /// 导入失败不动旧场景（坏文件 / 不存在都算）。
    #[test]
    fn a_broken_import_leaves_the_stage_untouched() {
        let mut stage = ModelStage::new();
        stage
            .push_mesh("gold", "gold", &super::super::Preset::Gold.material(), &sphere(0.35), xform_at(0.0, 0.35), true)
            .expect("合法");
        let (nodes, tris) = (stage.stage().nodes.len(), stage.total_triangles());

        let bad = temp("bad");
        std::fs::write(&bad, "这不是一份 USD 文档").expect("写坏文件");
        assert!(stage.import_usda(&bad).is_err());
        assert_eq!(stage.stage().nodes.len(), nodes, "失败时节点表一个不动");
        assert_eq!(stage.total_triangles(), tris);

        let missing = std::env::temp_dir().join("geom23_model_stage_missing_0000.usda");
        let _ = std::fs::remove_file(&missing);
        assert!(stage.import_usda(&missing).is_err());
        assert_eq!(stage.model_count(), 1);
        let _ = std::fs::remove_file(&bad);
    }

    /// 污染舞台（面索引越界）要在派生时就被挡住，不进渲染器（§7 J3）。
    #[test]
    fn a_mesh_with_out_of_range_indices_is_rejected() {
        let mut stage = ModelStage::new();
        stage
            .push_mesh("gold", "gold", &super::super::Material::WHITE_ROUGH, &sphere(0.5), xform_at(0.0, 0.5), true)
            .expect("合法");
        let mut broken = stage.stage().clone();
        broken.meshes[0].topology.face_vertex_indices[0] = 99_999;
        assert!(ModelStage::from_stage(broken).is_err(), "越界面索引必须报错");
        assert!(ModelStage::from_stage(stage.stage().clone()).is_ok());
    }

    /// `pack_mesh` / `unpack_mesh` 往返：点数、面数、UV、包围盒一致。
    #[test]
    fn pack_and_unpack_keep_the_same_geometry() {
        let mesh = sphere(0.5);
        let asset = pack_mesh(&path("/World/Assets/s"), &mesh);
        assert!(asset.primvar("points").is_some());
        assert!(asset.primvar("normals").is_some());
        assert!(asset.primvar("st").is_some());
        let mut diags = Diagnostics::default();
        assert!(asset.validate(&mut diags), "§7 J3 / J4 / J5 / J9");

        let back = unpack_mesh(&asset);
        assert_eq!(back.vertices().len(), mesh.vertices().len());
        assert_eq!(back.triangle_count(), mesh.triangle_count());
        assert!((back.bounds().size() - mesh.bounds().size()).length() < 1e-6);
        let _ = Limits::DEFAULT;
    }
}
