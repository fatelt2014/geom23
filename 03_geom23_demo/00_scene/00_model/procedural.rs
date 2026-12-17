// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**程序化几何体生成器**——按参数出五种形状（球 / 立方体 / 圆柱 / 圆锥 / 平面）的网格，
//!   并把它写成一个 USD prim（`/World/Assets/<name>`，带 `xformOpOrder` / `visibility` /
//!   `rel material:binding`）。
//! 参数和返回：[`Shape`]（形状 + 尺寸 + 密度）→ `Shape::{mesh, triangles, is_valid, key}`；
//!   [`Generator`]（形状 + 摆放 + 材质）→ `Generator::{mesh, triangles, xform, push}`；
//!   `push` 返回 prim 路径（USD 的稳定身份），不是自造的号。
//! 一般用法：
//! ```ignore
//! let mut stage = ModelStage::new();
//! let ball = Generator::sphere(0.5).at(Vec3::new(0.0, 0.0, 0.5))
//!     .material(Preset::Gold.material())
//!     .push(&mut stage, "gold", Preset::Gold.key());
//! ```
//! 用在案例：`00_scene/00_model/library/example/showcase`（材质球与形状的展示场景）
//! 公式：球 `p = (r·sinφ·cosθ, r·sinφ·sinθ, r·cosφ)`；柱 `(r·cosθ, r·sinθ, ±h)`；
//!   锥 底圈 `(r·cosθ, r·sinθ, −h)` → 尖 `(0, 0, +h)`；立方体 `(±e/2, ±e/2, ±e/2)`；
//!   平面 `(±h, ±h, 0)`（z 恒 0，抬高由 `transform` 给）
//! 符号：r 半径；h 半高（= 高 / 2）；e 边长；n 分段数（球 `segments`、柱/锥 `sides`）；
//!   θ 方位角；φ 极角；平面的 h 是半边长
//! 核心思想：**本文件不写一条顶点公式**。形状归 `02_geom23_toolkit/3D`（`geom::primitive` 给
//!   「是颗球 / 是根柱」，`geom::ops` 给「圆到什么程度」），这里只做三件事：
//!   ① 给形状配默认密度；② 把「形状 + 摆放 + 材质」写成一个 prim；③ 把 `transform` 翻成
//!   `xformOpOrder`（§5）、把可见性翻成 `visibility`（§6）、把材质翻成绑定关系（§9）。
//!   `00_scene/BOUNDARY.md` 第二节第 3 条把「几何运算」划给了 `05_geo` 与工具包——本文件守住这条：
//!   **只持有别人算完的 `Mesh`**，写完就交给舞台。
//!
//! ## 为什么形状在局部原点，位置进 `transform`
//!
//! 判据是 `p_world = T·R·S·p_local`：形状只描述「长什么样」，摆在哪归 `transform`。
//! 所以五种形状**一律以自身包围盒中心为局部原点**（球心、立方体中心、柱/锥的中点、平面的 z = 0），
//! 于是 `Generator::at(p)` 的那一点就是**包围盒中心**，不是底面、不是球心以外的任何点。
//! 一处口径四家共用，案例里就不会出现「圆柱浮空半米」这种各写各的底面原点。
//!
//! ## 为什么 UV 不单独存一份
//!
//! UV 是顶点属性（`Vertex3D::uv0`），随网格一起走，进舞台时摊成 `primvars:st`（§7）。
//! 再往生成器上挂一张 UV 表，等于让「同一份 UV」有两个真值：改网格不改正表、改正表不改网格，
//! 两面都会静默错（`00_必读/11`）。
//!
//! ## 为什么没有「号」
//!
//! 旧写法从 `ObjIds` 发号，号与 prim 是两套身份，导出再导入就要对账。现在身份就是 prim 路径
//! （§4.3）：`push` 返回 `/World/Assets/gold`，改名只改 `displayName`，不动身份
//! （`00_必读/06` 条 19）。需要选中集的案例（`06_select`）自己发 `ObjId`，
//! 那是它的业务，不是模型的真值。
//!
//! ## 密度只有一个旋钮
//!
//! `segments(n)` 是「绕轴一圈切几刀」，球读成经线数、柱/锥读成侧面数——同一个概念一个词
//! （`11` §一）。球的环数由 `segments / 2` 派生（下限 3），不另开一个 `rings()`：
//! 想精确控面数的场合用 `SphereDesc::nearest_triangles`，那是「按目标面数反解」的活，
//! 不该塞进这里变成第二个密度入口。立方体没有这个概念——它永远是 6 面（`CUBE_FACES`）。

use geom23_3d::geom::ops::{cone_counts, cone_with, cylinder_counts, cylinder_with};
use geom23_3d::{Mesh, SphereDesc, cube, plane};
use geom23_core::math::{Quat, Transform, Vec3};
use geom23_usd::{Animated, ScenePath, Xform, XformOp};

use super::Material;
use super::stage::ModelStage;

/// 默认分段数：绕轴一圈 32 刀（球即 32 条经线 × 16 条纬线）。
pub const DEFAULT_SEGMENTS: u32 = 32;

/// 分段数下限。低于它的回转体不是「更粗」，是退化成一条线，所以直接判不可用。
pub const MIN_SEGMENTS: u32 = 3;

/// 立方体的面数：恒为 6，与密度无关（放在这里是为了和「默认面数」的说法对齐）。
pub const CUBE_FACES: usize = 6;

/// 形状：什么 + 多大 + 多密。**不含位置**——位置归 [`Generator`] 的 `transform`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// 球：半径 `radius`，经线数 `segments`。
    Sphere { radius: f32, segments: u32 },
    /// 立方体：边长 `edge`（恒 6 面）。
    Cube { edge: f32 },
    /// 圆柱：底面半径 `radius`、高 `height`、侧面数 `sides`。
    Cylinder {
        radius: f32,
        height: f32,
        sides: u32,
    },
    /// 圆锥：底面半径 `radius`、高 `height`、侧面数 `sides`；锥尖朝 `+Z`。
    Cone {
        radius: f32,
        height: f32,
        sides: u32,
    },
    /// 平面：半边长为 `half` 的 XY 正方形（z 恒 0，法线 `+Z`），两个三角形。
    ///
    /// 它没有密度旋钮——一块四边形再切也不会更像一块地。抬高到 `z = h` 是
    /// `at(Vec3::new(x, y, h))` 的活，与球/柱同一个口径（形状只说「长什么样」）。
    Plane { half: f32 },
}

impl Shape {
    /// 参数是否可用：尺寸有限且为正、分段数 `>= 3`。不可用时**不夹取**、直接判死
    /// （与 `SphereDesc::is_valid` / `cylinder_counts` 同一口径：宁可返回空，不出一个「大致对」的形状）。
    pub fn is_valid(&self) -> bool {
        match *self {
            Self::Sphere { radius, segments } => {
                radius.is_finite() && radius > 0.0 && segments >= MIN_SEGMENTS
            }
            Self::Cube { edge } => edge.is_finite() && edge > 0.0,
            Self::Plane { half } => half.is_finite() && half > 0.0,
            Self::Cylinder {
                radius,
                height,
                sides,
            }
            | Self::Cone {
                radius,
                height,
                sides,
            } => {
                radius.is_finite()
                    && radius > 0.0
                    && height.is_finite()
                    && height > 0.0
                    && sides >= MIN_SEGMENTS
            }
        }
    }

    /// 形状的默认称呼：`sphere` / `cube` / `cylinder` / `cone` / `plane`。
    ///
    /// 它同时是默认 prim 名与默认 `displayName`——两者都只是标签，换掉不动身份。
    pub fn key(&self) -> &'static str {
        match self {
            Self::Sphere { .. } => "sphere",
            Self::Cube { .. } => "cube",
            Self::Cylinder { .. } => "cylinder",
            Self::Cone { .. } => "cone",
            Self::Plane { .. } => "plane",
        }
    }

    /// 织出网格（局部坐标系，包围盒中心在原点）。参数不可用时返回空网格。
    pub fn mesh(&self) -> Mesh {
        if !self.is_valid() {
            return Mesh::empty();
        }
        match *self {
            Self::Sphere { radius, segments } => SphereDesc {
                segments,
                rings: rings_for(segments),
                radius,
                center: Vec3::ZERO,
            }
            .generate(),
            // 图元与操作都吃「半高 / 半边长」，对外只暴露「边长 / 高」——用户量的是整体。
            Self::Cube { edge } => cube(edge * 0.5),
            Self::Cylinder {
                radius,
                height,
                sides,
            } => cylinder_with(radius, height * 0.5, sides),
            Self::Cone {
                radius,
                height,
                sides,
            } => cone_with(radius, height * 0.5, sides),
            Self::Plane { half } => plane(half, 0.0),
        }
    }

    /// 三角形数预览（不建网格就能回答「这参数出多少面」）。参数不可用时为 0。
    pub fn triangles(&self) -> usize {
        if !self.is_valid() {
            return 0;
        }
        match *self {
            Self::Sphere { radius, segments } => {
                SphereDesc {
                    segments,
                    rings: rings_for(segments),
                    radius,
                    center: Vec3::ZERO,
                }
                .counts()
                .triangles
            }
            Self::Cube { .. } => CUBE_FACES * 2,
            Self::Cylinder { sides, .. } => cylinder_counts(sides).1,
            Self::Cone { sides, .. } => cone_counts(sides).1,
            // 一块四边形 = 两个三角形，与密度无关（和立方体的 `CUBE_FACES * 2` 同一个说法）。
            Self::Plane { .. } => 2,
        }
    }
}

/// 球的环数由经线数派生：`segments / 2`，下限 [`MIN_SEGMENTS`]。
///
/// 32 条经线配 16 条纬线是球面网格的常见取值；想要「面数正好等于 N」的场合用
/// `SphereDesc::nearest_triangles` 反解，不在这里开第二个密度旋钮。
fn rings_for(segments: u32) -> u32 {
    (segments / 2).max(MIN_SEGMENTS)
}

/// `Transform`（`p_world = T·R·S·p_local`）→ USD `xformOpOrder`（§5）。
///
/// 顺序即数据（§5.1 T5）：`[translate, orient, scale]` 恰是 `M = T·R·S`，
/// 与 `Transform::to_mat4` 同一个乘序；旋转用 `Orient`（四元数）而不是 `rotateXYZ`，
/// 免得把四元数折成欧拉角再折回来（那一折就是第二个真值）。
pub fn xform_of(transform: &Transform) -> Xform {
    let q: Quat = transform.rotation;
    Xform::from_ops(vec![
        XformOp::translate(transform.translation),
        XformOp::Orient(Animated::Const([q.w, q.x, q.y, q.z])),
        XformOp::scale(transform.scale),
    ])
}

/// 生成器：形状 + 摆放 + 材质。**不持有号、不持有场景**——写完就交给 [`ModelStage`]。
///
/// 不是 `Copy`：材质真值是 `geom23_usd::Surface`（`Source` 树不是 `Copy`），克隆走 `Clone`。
#[derive(Clone, Debug, PartialEq)]
pub struct Generator {
    shape: Shape,
    transform: Transform,
    visible: bool,
    material: Material,
    name: Option<&'static str>,
}

impl Generator {
    /// 由形状起手。
    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            transform: Transform::IDENTITY,
            visible: true,
            material: Material::WHITE_ROUGH,
            name: None,
        }
    }

    /// 球：半径 `radius`，经线数默认 [`DEFAULT_SEGMENTS`]。
    pub fn sphere(radius: f32) -> Self {
        Self::new(Shape::Sphere {
            radius,
            segments: DEFAULT_SEGMENTS,
        })
    }

    /// 立方体：边长 `edge`。
    pub fn cube(edge: f32) -> Self {
        Self::new(Shape::Cube { edge })
    }

    /// 圆柱：底面半径 `radius`、高 `height`，侧面数默认 [`DEFAULT_SEGMENTS`]。
    pub fn cylinder(radius: f32, height: f32) -> Self {
        Self::new(Shape::Cylinder {
            radius,
            height,
            sides: DEFAULT_SEGMENTS,
        })
    }

    /// 圆锥：底面半径 `radius`、高 `height`、锥尖朝 `+Z`，侧面数默认 [`DEFAULT_SEGMENTS`]。
    pub fn cone(radius: f32, height: f32) -> Self {
        Self::new(Shape::Cone {
            radius,
            height,
            sides: DEFAULT_SEGMENTS,
        })
    }

    /// 平面：半边长为 `half` 的 XY 正方形（z = 0）。摆放（含抬到某个高度）归 `at`。
    pub fn plane(half: f32) -> Self {
        Self::new(Shape::Plane { half })
    }

    /// 绕轴一圈切几刀（球 → 经线数，柱 / 锥 → 侧面数；立方体忽略）。
    pub fn segments(mut self, n: u32) -> Self {
        self.shape = match self.shape {
            Shape::Sphere { radius, .. } => Shape::Sphere {
                radius,
                segments: n,
            },
            Shape::Cube { edge } => Shape::Cube { edge },
            // 平面没有「几刀」可言：原样返回，不然这个 `match` 不穷尽（`E0004`）。
            Shape::Plane { half } => Shape::Plane { half },
            Shape::Cylinder { radius, height, .. } => Shape::Cylinder {
                radius,
                height,
                sides: n,
            },
            Shape::Cone { radius, height, .. } => Shape::Cone {
                radius,
                height,
                sides: n,
            },
        };
        self
    }

    /// 摆放位置 = **包围盒中心**（`T`）。只改平移，不动旋转与缩放。
    pub fn at(mut self, position: Vec3) -> Self {
        self.transform.translation = position;
        self
    }

    /// 朝向（`R`，列主序右乘）。只改旋转；写进 USD 时是 `xformOp:orient`。
    pub fn rotate(mut self, rotation: Quat) -> Self {
        self.transform.rotation = rotation;
        self
    }

    /// 缩放（`S`）。注意：这里缩放的是**已织好的网格**，不是参数——
    /// 想要「半径 2 的球」用 `sphere(2.0)`，别用 `scaled()` 去糊一颗半径 1 的球。
    pub fn scaled(mut self, scale: Vec3) -> Self {
        self.transform.scale = scale;
        self
    }

    /// 可见性：写进 USD `visibility`（`true` = `inherited`，`false` = `invisible`，§6）。
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// 材质（`00_model::Material`；真值是 `geom23_usd::Surface`，进渲染器走 `render_surface()`）。
    pub fn material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    /// 覆盖默认称呼（默认取 `Shape::key()`）。
    pub fn named(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    /// 当前的形状。
    pub fn shape(&self) -> Shape {
        self.shape
    }

    /// 摆放三件套（位置 / 旋转 / 缩放）。
    pub fn transform(&self) -> &Transform {
        &self.transform
    }

    /// 摆放翻成 USD `xformOpOrder`（§5）：写舞台前唯一的一次翻译。
    pub fn xform(&self) -> Xform {
        xform_of(&self.transform)
    }

    /// 材质（借出，不复制；真值是 `geom23_usd::Surface`）。
    pub fn material_value(&self) -> &Material {
        &self.material
    }

    /// 只出几何：局部坐标系、包围盒中心在原点、不带材质。参数不可用时返回空网格。
    pub fn mesh(&self) -> Mesh {
        self.shape.mesh()
    }

    /// 三角形数预览（不建网格）。
    pub fn triangles(&self) -> usize {
        self.shape.triangles()
    }

    /// 把这个模型写进舞台：`/World/Assets/<name>` 一个 `Mesh` prim，返回它的路径。
    ///
    /// `name` 是 prim 名（撞名自动加序号），`look` 是材质名（`/World/Looks/<look>`）。
    /// 两者都只是标签：同一份材质写给十三个 prim，池里仍只有一份（[`ModelStage::push_mesh`]）。
    ///
    /// 参数不可用时返回 `None` 且**不动舞台**——空网格如果也建了 prim，场景里就会出现
    /// 「点不中、删不掉」的幽灵对象，导出文件里也会多一条空 `def Mesh`。
    pub fn push(&self, stage: &mut ModelStage, name: &str, look: &str) -> Option<ScenePath> {
        if !self.shape.is_valid() {
            return None;
        }
        let mesh = self.shape.mesh();
        if mesh.is_empty() {
            return None;
        }
        stage.push_mesh(name, look, &self.material, &mesh, self.xform(), self.visible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModelStage, Preset};
    use geom23_core::math::{Mat4, Vec2};

    /// 四种形状的包围盒都等于自己的尺寸参数，且**中心在原点**（位置只由 `transform` 给）。
    #[test]
    fn every_shape_is_centered_on_its_own_size() {
        let cases: [(Shape, Vec3, Vec3); 4] = [
            (
                Shape::Sphere {
                    radius: 0.75,
                    segments: 24,
                },
                Vec3::new(-0.75, -0.75, -0.75),
                Vec3::new(0.75, 0.75, 0.75),
            ),
            (
                Shape::Cube { edge: 2.0 },
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(1.0, 1.0, 1.0),
            ),
            (
                Shape::Cylinder {
                    radius: 0.5,
                    height: 3.0,
                    sides: 12,
                },
                Vec3::new(-0.5, -0.5, -1.5),
                Vec3::new(0.5, 0.5, 1.5),
            ),
            (
                Shape::Cone {
                    radius: 0.4,
                    height: 1.0,
                    sides: 12,
                },
                Vec3::new(-0.4, -0.4, -0.5),
                Vec3::new(0.4, 0.4, 0.5),
            ),
        ];
        for (shape, min, max) in cases {
            let b = shape.mesh().bounds();
            assert!(
                (b.min - min).length() < 1e-5,
                "{} 下界 {:?}",
                shape.key(),
                b.min
            );
            assert!(
                (b.max - max).length() < 1e-5,
                "{} 上界 {:?}",
                shape.key(),
                b.max
            );
            // 中心在原点：包围盒中心不是一个额外的摆放量，而是形状自身的中点。
            assert!(
                b.center().length() < 1e-6,
                "{} 中心 {:?}",
                shape.key(),
                b.center()
            );
        }
    }

    /// 面数预览必须等于真织出来的面数（同一个数不许有两个答案）。
    #[test]
    fn triangle_preview_matches_the_real_mesh() {
        let shapes = [
            Shape::Sphere {
                radius: 1.0,
                segments: DEFAULT_SEGMENTS,
            },
            Shape::Cube { edge: 1.0 },
            Shape::Cylinder {
                radius: 1.0,
                height: 1.0,
                sides: DEFAULT_SEGMENTS,
            },
            Shape::Cone {
                radius: 1.0,
                height: 1.0,
                sides: DEFAULT_SEGMENTS,
            },
        ];
        for shape in shapes {
            assert_eq!(
                shape.triangles(),
                shape.mesh().triangle_count(),
                "{} 预览与实体不一致",
                shape.key()
            );
        }
        // 默认 32 段：柱 = 侧 64 + 盖 64；锥 = 侧 32 + 底 32；立方体恒 12。
        assert_eq!(
            Shape::Cylinder {
                radius: 1.0,
                height: 1.0,
                sides: DEFAULT_SEGMENTS
            }
            .triangles(),
            128
        );
        assert_eq!(
            Shape::Cone {
                radius: 1.0,
                height: 1.0,
                sides: DEFAULT_SEGMENTS
            }
            .triangles(),
            64
        );
        assert_eq!(Shape::Cube { edge: 1.0 }.triangles(), CUBE_FACES * 2);
    }

    /// UV 全在 `0..1`、法线是单位向量——四种形状都不许破这两条（`11` §七）。
    #[test]
    fn uv_and_normals_stay_in_range() {
        let meshes = [
            Generator::sphere(1.0).mesh(),
            Generator::cube(1.0).mesh(),
            Generator::cylinder(1.0, 2.0).mesh(),
            Generator::cone(1.0, 2.0).mesh(),
        ];
        for mesh in meshes {
            assert!(!mesh.is_empty());
            let mut uv_min = Vec2::new(f32::INFINITY, f32::INFINITY);
            let mut uv_max = Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
            for v in mesh.vertices() {
                let uv = v.uv0();
                assert!(uv.x.is_finite() && uv.y.is_finite(), "uv 非有限：{uv:?}");
                uv_min.x = uv_min.x.min(uv.x);
                uv_min.y = uv_min.y.min(uv.y);
                uv_max.x = uv_max.x.max(uv.x);
                uv_max.y = uv_max.y.max(uv.y);
                let n = v.normal().length();
                assert!((n - 1.0).abs() < 1e-4, "法线不是单位长：{n}");
            }
            assert!(uv_min.x >= 0.0 && uv_min.y >= 0.0, "uv 越界：{uv_min:?}");
            assert!(uv_max.x <= 1.0 && uv_max.y <= 1.0, "uv 越界：{uv_max:?}");
        }
    }

    /// 参数不可用：网格空、`push` 给 `None`，而且**舞台一个 prim 都不多**。
    #[test]
    fn bad_parameters_write_nothing_into_the_stage() {
        let bad = [
            Generator::sphere(0.0),
            Generator::sphere(-1.0),
            Generator::sphere(f32::NAN),
            Generator::sphere(1.0).segments(2),
            Generator::cube(0.0),
            Generator::plane(0.0),
            Generator::cylinder(1.0, 0.0),
            Generator::cone(f32::INFINITY, 1.0),
        ];
        let mut stage = ModelStage::new();
        for g in bad {
            assert!(!g.shape().is_valid(), "{:?} 不该判可用", g.shape());
            assert!(g.mesh().is_empty(), "{:?} 该给空网格", g.shape());
            assert_eq!(g.triangles(), 0);
            assert!(g.push(&mut stage, "bad", "mat").is_none(), "{:?} 该拒绝", g.shape());
        }
        assert_eq!(stage.stage().nodes.len(), 6, "拒绝的构建不许往树里加 prim");
        assert_eq!(stage.stage().meshes.len(), 0, "拒绝的构建不许往网格池里加东西");
        assert_eq!(stage.stage().materials.len(), 0, "也不许加材质");
    }

    /// 平面：两个三角形、z 恒 0、法线朝 `+Z`，包围盒就是 `±half` 的正方形。
    ///
    /// 它没有密度旋钮（`segments` 对它无效）——「一块四边形再切也不会更像一块地」。
    #[test]
    fn the_plane_is_flat_two_triangles_with_plus_z_normals() {
        let g = Generator::plane(2.5);
        let mesh = g.mesh();
        assert_eq!(g.triangles(), 2);
        assert_eq!(mesh.triangle_count(), 2, "预览与真网格必须同一个数");

        let b = mesh.bounds();
        assert!(
            (b.min.z).abs() < 1e-6 && (b.max.z).abs() < 1e-6,
            "平面 z 恒 0"
        );
        assert!((b.size().x - 5.0).abs() < 1e-6 && (b.size().y - 5.0).abs() < 1e-6);
        assert!(
            b.center().length() < 1e-6,
            "包围盒中心在原点（与其余形状同口径）"
        );

        for v in mesh.vertices() {
            assert!(v.position().z.abs() < 1e-6, "顶点不许离面");
            assert!(
                (v.normal().z - 1.0).abs() < 1e-6,
                "法线朝 +Z：{:?}",
                v.normal()
            );
        }
        // 密度对它无效：`segments` 不给平面加刀。
        assert_eq!(Generator::plane(2.5).segments(96).triangles(), 2);
    }

    /// 摆放在舞台里是 `xformOpOrder`：`[translate, orient, scale]` ⇒ `M = T·R·S`，
    /// 且与 `Transform::to_mat4()` 求出来的矩阵逐项一致（同一份摆放不许有两个答案）。
    #[test]
    fn the_transform_becomes_xform_ops_with_the_same_matrix() {
        let t = Transform {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::from_axis_angle(Vec3::Z, 0.7),
            scale: Vec3::new(2.0, 2.0, 2.0),
        };
        let xform = xform_of(&t);
        assert_eq!(xform.xform_op_order().len(), 3, "三个 op 一条不落");
        let ours: Mat4 = xform.matrix_at(0.0);
        let theirs: Mat4 = t.to_mat4();
        let (a, b) = (ours.to_array(), theirs.to_array());
        for i in 0..4 {
            for j in 0..4 {
                assert!(
                    (a[i][j] - b[i][j]).abs() < 1e-5,
                    "矩阵第 {i} 列第 {j} 项不一致：{} vs {}",
                    a[i][j],
                    b[i][j]
                );
            }
        }
    }

    /// 物体属性的默认值：可见、白糙、单位变换；`at` 只动平移，网格仍在局部原点。
    #[test]
    fn object_attributes_have_one_default() {
        let mut stage = ModelStage::new();
        let ball = Generator::sphere(1.0)
            .push(&mut stage, "ball", "plaster")
            .expect("半径合法");
        let m = stage.model(&ball).expect("按路径取得到");
        assert!(m.visible());
        assert_eq!(m.material(), Some(&Material::WHITE_ROUGH));
        assert_eq!(m.name(), Some("ball"), "displayName = 建时给的名字");
        assert_eq!(m.position(), Vec3::ZERO);
        assert_eq!(m.world(), Mat4::IDENTITY);
        assert!(m.mesh().bounds().center().length() < 1e-6, "网格没被搬走");

        let moved = Generator::sphere(1.0)
            .at(Vec3::new(1.0, 2.0, 3.0))
            .named("浮雕")
            .push(&mut stage, "浮雕", "plaster")
            .expect("半径合法");
        let m = stage.model(&moved).expect("按路径取得到");
        assert_eq!(m.position(), Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(m.name(), Some("浮雕"));
        assert!(m.mesh().bounds().center().length() < 1e-6);
    }

    /// 材质走同一份：同名材质写两个 prim，池里只有一份（§13 池化）。
    #[test]
    fn the_same_look_is_written_once() {
        let mut stage = ModelStage::new();
        let gold = Preset::Gold.material();
        for (name, x) in [("a", -1.0), ("b", 1.0)] {
            Generator::sphere(0.3)
                .at(Vec3::new(x, 0.0, 0.3))
                .material(gold.clone())
                .push(&mut stage, name, Preset::Gold.key())
                .expect("半径合法");
        }
        assert_eq!(stage.stage().materials.len(), 1);
        assert_eq!(stage.models().len(), 2);
        for m in stage.models() {
            assert_eq!(m.material().map(|m| m.metallic()), Some(1.0));
        }
    }

    /// 密度旋钮真的只改「圆到什么程度」，不改尺寸。
    #[test]
    fn segments_change_density_not_size() {
        let coarse = Generator::sphere(1.0).segments(8);
        let fine = Generator::sphere(1.0).segments(64);
        assert!(fine.triangles() > coarse.triangles());
        let (a, b) = (coarse.mesh().bounds(), fine.mesh().bounds());
        assert!((a.max.x - b.max.x).abs() < 1e-6, "密度不该改半径");
        assert!((a.min.z - b.min.z).abs() < 1e-6);

        // 立方体不吃这个旋钮：6 面恒不变。
        assert_eq!(
            Generator::cube(1.0).segments(64).triangles(),
            CUBE_FACES * 2
        );
    }
}
