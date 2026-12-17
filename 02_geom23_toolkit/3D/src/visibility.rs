// USD 符合性待核：未过契约 §21 三闸
//! 是什么：判据编排——把「视锥 / 面数预算 / LOD 选档 / 字节驻留 / 簇裁剪」串成一帧的可见性结论。
//! 参数和返回：`frustum_budget(..)` → `CullPlan`；`lod_pick(..)` → `LodPlan`；
//!   `ClusterPlan::push(..)` 逐簇喂；`resident(..)` → `ResidentPlan`。
//! 一般用法：每帧按「驻留 → 实例筛选 → 选档 → （簇裁剪）」的顺序各调一次，拿到的清单直接交给执行层。
//! 用在案例：`demo_geometry_pipeline` 的 cull / lod / meshlet / stream 四条案例，
//!   以及主案例（50 万立方体）的块级剔除。
//! 核心思想：**判据的「串联方式」和「分项口径」只能是同一份**。
//!
//! ## 为什么这一层必须存在（而不是让每个案例自己 `if` 串一遍）
//!
//! 零件（`culling::cull_frustum`、`culling::cull_budget`、`LodChain::select`）早就在库里了，
//! 但「先剔谁、预算怎么摊、超了算剔除还是算预算、零面的项计不计分项」这些**口径**在案例里，
//! 每个案例抄一遍就会漂。本仓已经漂过一次：`cull` 的「视锥剔 207」与「预算截 593」
//! 曾经被合并成「剔除 800」，面板上再也看不出是哪个判据在动作。
//!
//! ## 与 `culling` 的分工
//!
//! | 模块 | 管什么 |
//! | --- | --- |
//! | [`crate::culling`] | 单点判据：给 AABB 判视锥、给球判预算、Hi-Z 判遮挡 |
//! | 本模块 | 判据**串联**：一批实例走完若干判据，输出「谁留、谁被哪个判据拿走、合计多少面」 |
//!
//! 本模块不重复实现任何单点判据，只调用 `culling` 的。这样「判据本身」仍然只有一份。

use geom23_core::math::{Aabb3, Frustum, Intersect, Mat4, Vec3};

use crate::culling;
use crate::geom::lod::LodChain;
use crate::geom::meshlet::Meshlet;

/// 实例筛选（视锥 + 面数预算）的结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CullPlan {
    /// 通过两项判据的实例 id，**已按到眼距离升序**（近的先画，与预算的取舍顺序一致）。
    pub visible: Vec<u32>,
    /// 只被视锥拿掉的个数。
    pub frustum_culled: usize,
    /// 过了视锥、但面数预算用尽后没画的个数。**与 `frustum_culled` 分开计**，
    /// 合并成一个「剔除」数就再没有诊断价值。
    pub budget_cut: usize,
    /// 实际提交的面数合计。
    pub tris: u64,
}

/// 实例筛选 + 面数预算：视锥剔一遍，剩下的按「到眼距离」由近到远累面数，超预算的记 `budget_cut`。
///
/// 参数：`boxes` 是 `(实例 id, 本帧世界 AABB)`；`tris_per_instance` 是每个实例的面数
/// （同一几何的实例批量画时就是这个数）；`budget_tris` 是本帧允许提交的面数上限。
///
/// 预算的取舍是**先判后加**：累计已达上限的项直接记 `budget_cut`，不再累加。
/// 这样 `budget_cut` 的语义是「本来要画、因为装不下而没画的项数」，不是「超出的面数」。
///
/// 注意 `budget_cut` 只统计，不 `break`——剩下的项全部计入，面板上的数才是完整的账。
pub fn frustum_budget(
    boxes: &[(u32, Aabb3)],
    frustum: &Frustum,
    eye: Vec3,
    tris_per_instance: u64,
    budget_tris: u64,
) -> CullPlan {
    let vis = culling::cull_frustum(boxes, frustum);
    // deepseek发现问题-20261215：问题 17，旧版拿 `visible` 里的**实例 id** 直接当 `boxes` 的下标
    // （`boxes[a as usize]`）——id 不连续时会取错盒（距离排序全错）甚至越界 panic。
    // 现在先把 id 映射回下标：内部一律按 `boxes` 下标走，id 只在最后输出时用。
    let dense = boxes.iter().enumerate().all(|(k, (id, _))| *id as usize == k);
    let mut order: Vec<usize> = if dense {
        vis.visible.iter().map(|&id| id as usize).collect()
    } else {
        index_of_id(boxes, &vis.visible)
    };

    order.sort_unstable_by(|&a, &b| {
        let da = boxes[a].1.center().distance(eye);
        let db = boxes[b].1.center().distance(eye);
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut acc = 0u64;
    let mut plan = CullPlan {
        visible: Vec::with_capacity(order.len()),
        frustum_culled: vis.culled as usize,
        budget_cut: 0,
        tris: 0,
    };
    for &k in &order {
        if acc >= budget_tris {
            plan.budget_cut += 1;
            continue;
        }
        acc += tris_per_instance;
        plan.tris += tris_per_instance;
        plan.visible.push(boxes[k].0);
    }
    plan
}

/// 把「实例 id 列表」映射成「`boxes` 下标列表」（id 可以任意、可重复）。
fn index_of_id(boxes: &[(u32, Aabb3)], ids: &[u32]) -> Vec<usize> {
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        if let Some(k) = boxes.iter().position(|(b, _)| *b == id) {
            out.push(k);
        }
    }
    out
}

/// LOD 选档的结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LodPlan {
    /// `(实例 id, 档号)`，按输入顺序。档号是 `LodChain` 里的真实下标，不是被夹后的格子号。
    pub picks: Vec<(u32, usize)>,
    /// 三档各分到几个（档号 >2 的并入最后一格，只用于面板「0-1-2 分布」）。
    pub levels: [usize; 3],
    /// 本帧面数合计。
    pub tris: u64,
}

/// LOD 选档：给一批实例的**本帧世界 AABB**，逐项问 `LodChain`「这个距离该用哪一档」。
///
/// 参数：`viewport_h` / `fov_y` / `tolerance_px` 一起决定「一档误差在屏幕上占几个像素」，
/// 三者只要有一个变，选档结果就会变——所以它们是显式参数，不从全局读。
///
/// `fallback_tris` 只在链里取不到该档面数时用（防御，正常不会发生）；
/// 传「零档面数」即可，这样万一取不到，账面上也不会凭空多出或少掉面。
pub fn lod_pick(
    instances: &[(u32, Aabb3)],
    chain: &LodChain,
    eye: Vec3,
    viewport_h: f32,
    fov_y: f32,
    tolerance_px: f32,
    fallback_tris: u64,
) -> LodPlan {
    let h = viewport_h.max(1.0);
    let tris_of = chain.triangles();
    let mut plan = LodPlan {
        picks: Vec::with_capacity(instances.len()),
        levels: [0; 3],
        tris: 0,
    };
    for &(id, aabb) in instances {
        let level = chain.select(eye, &aabb, h, fov_y, tolerance_px);
        plan.levels[level.min(2)] += 1;
        // `LodChain::triangles()` 是 `Vec<usize>`，本模块统一按 u64 记账（面数一帧内可超 42 亿）。
        plan.tris += tris_of
            .get(level)
            .map(|&t| t as u64)
            .unwrap_or(fallback_tris);
        plan.picks.push((id, level));
    }
    plan
}

/// 簇级筛选（锥背向 + 视锥）的结果，逐簇累加。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClusterPlan {
    /// 可见簇的下标（输入顺序）。
    pub visible: Vec<u32>,
    /// 被背面锥判据拿掉的个数。
    pub cone_culled: usize,
    /// 被视锥拿掉的个数。
    pub frustum_culled: usize,
    /// 可见簇的面数合计。
    pub tris: u64,
}

impl ClusterPlan {
    pub fn new() -> Self {
        Self::default()
    }

    /// 判一簇：可见返回 `true`（并把下标与面数记进本 plan），不可见返回 `false`。
    ///
    /// 判据顺序是**锥 → 视锥 → 零面**，与「先便宜的、后贵的」一致：
    /// 锥背向只要一次点积，视锥要 6 个平面；零面簇不谈判据，直接不出图。
    /// 零面簇**不计入任何一个分项**——它既没被剔除，也没有可画的东西，
    /// 记进 `frustum_culled` 会让「剔除数」虚高。
    ///
    /// 循环留给调用方：每簇可见之后要配它自己那份网格去提交，判定必然与提交交织，
    /// 硬把循环收进库里只会多一层回调。口径（谁加进哪个计数）在库，循环在调用方。
    pub fn push(
        &mut self,
        index: u32,
        m: &Meshlet,
        model: &Mat4,
        eye: Vec3,
        frustum: &Frustum,
    ) -> bool {
        let aabb = culling::transform_aabb(&m.aabb, model);
        // ⚠ 方向必须是「簇 → 相机」，不是「相机 → 簇」。
        //
        // `Meshlet::backfacing` 的判据是 `dot(axis, view) <= -sin(half)`，**不含绝对值**，
        // 所以这两个向量差一个负号就直接把结论翻过来：正对相机的簇会被判成背向、
        // 只留下背面内壁，画面表现为「球被削掉半边、边缘一层层月牙」。
        //
        // 而读数看不出异常——球面上正面簇数与背面簇数本来就接近，`cone_culled`
        // 无论方向正反都落在一个合理量级。12-14 案例截图暴露了这个错，
        // 单测 `front_faces_are_not_cone_culled` 专门钉死这一条。
        //
        // ⚠ 锥判据还必须在**网格空间**做：`m.cone_axis` 与 `m.aabb` 都是网格空间，
        // 而 `eye` 是世界空间、`aabb.center()` 是变换后的世界中心；旧实现把世界方向
        // 直接点乘网格锥轴，旋转/非等比缩放实例会误剔或漏剔。这里用 `model.inverse()`
        // 把眼位变回网格空间，再减网格空间的簇中心。选逆变换而不是
        // `Mat3::normal_matrix` 把锥轴变到世界空间，是因为锥半角是网格空间的夹角：
        // 非等比缩放会把世界空间的锥角撑歪（法线矩阵只保方向、不保夹角），逆变换眼位
        // 后原 `sin(half)` 阈值仍然精确。模型奇异（不可逆）时无法换空间，跳过锥剔除、
        // 宁多画；视锥仍用上面的世界 AABB，不受影响。
        let cone_culled = match model.inverse() {
            Some(inv) => {
                let eye_mesh = inv.transform_point3(eye);
                let dir = (eye_mesh - m.aabb.center()).normalized_or_zero();
                m.backfacing(dir)
            }
            None => false,
        };
        if cone_culled {
            self.cone_culled += 1;
            return false;
        }
        // 直接问视锥：单盒判定本来就是一个 `test_aabb`，旧版却绕 `cull_frustum(&[(0, aabb)], ..)`
        // ——每条命令起一个 `Vec`、还把结果再装一遍（问题 15）。空盒照旧当可见（宁多画）。
        if !aabb.is_empty() && frustum.test_aabb(&aabb) == Intersect::Out {
            self.frustum_culled += 1;
            return false;
        }        let tris = m.triangle_count() as u64;
        if tris == 0 {
            return false;
        }
        self.visible.push(index);
        self.tris += tris;
        true
    }
}

/// 字节预算驻留（换入/换出）的结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResidentPlan {
    /// 全部实例 id，**按到眼距离升序**（近的先占预算）。
    pub order: Vec<u32>,
    /// `full[k]` 对应 `order[k]`：`true` 用全精度，`false` 走代理。
    pub full: Vec<bool>,
    /// 用上全精度的个数。
    pub resident: usize,
    /// 全精度实际占用的字节数。
    pub bytes: u64,
}

impl ResidentPlan {
    /// 已驻留字节（MB），面板直接打这个。
    pub fn resident_mb(&self) -> f64 {
        self.bytes as f64 / (1024.0 * 1024.0)
    }
}

/// 字节预算换入：按距眼由近到远装，装得下就全精度，装不下换代理。
///
/// 与 [`frustum_budget`] 的区别：那个按**面数**截断（画不完），这个按**字节**换入（装不下）。
/// 两者口径不能互换：面数预算的失败是「这帧少画几个」，字节预算的失败是「远处的东西降成代理」，
/// 前者画面缺物体，后者画面糊一点——读数上必须能分开。
///
/// 判据是 `acc + bytes_per_item <= budget_bytes`（**加之前判**）：恰好装得下的那一份应该装进去，
/// 写成 `acc >= budget` 会白丢一个。
pub fn resident(
    centers: &[Vec3],
    eye: Vec3,
    bytes_per_item: u64,
    budget_bytes: u64,
) -> ResidentPlan {
    let mut order: Vec<u32> = (0..centers.len() as u32).collect();
    order.sort_unstable_by(|&a, &b| {
        let da = centers[a as usize].distance(eye);
        let db = centers[b as usize].distance(eye);
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut plan = ResidentPlan {
        order,
        full: Vec::new(),
        resident: 0,
        bytes: 0,
    };
    plan.full.reserve(plan.order.len());
    for _ in 0..plan.order.len() {
        if plan.bytes + bytes_per_item <= budget_bytes {
            plan.bytes += bytes_per_item;
            plan.resident += 1;
            plan.full.push(true);
        } else {
            plan.full.push(false);
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_render::Camera;

    /// 测试机位：眼在 +Z，看向原点，**up 必须取 Y**。
    ///
    /// 不能取 `Vec3::Z`：视线方向本身就是 −Z，up 与 forward 平行会让相机的基退化、
    /// 视锥整个算歪（这是搭测试机位最容易踩的一脚，案例里 `rig.camera(aspect, Z)` 能用
    /// 是因为它的 yaw/pitch 让视线不在 Z 轴上）。
    fn camera(eye: Vec3) -> Camera {
        Camera::from_eye_target(eye, Vec3::new(0.0, 0.0, 3.0), Vec3::Y, 1.6)
    }

    /// 预算「先判后加」：上限刚好等于 3 个时，第 4 个才被记预算截断。
    #[test]
    fn budget_cuts_after_reaching_limit() {
        let eye = Vec3::new(0.0, 0.0, 12.0);
        let cam = camera(eye);
        let boxes: Vec<(u32, Aabb3)> = (0..6)
            .map(|i| {
                let c = Vec3::new(0.0, 0.0, 3.0 + i as f32 * 0.5);
                (i, Aabb3::new(c - Vec3::splat(0.2), c + Vec3::splat(0.2)))
            })
            .collect();
        let plan = frustum_budget(&boxes, &cam.frustum(), eye, 100, 300);
        assert_eq!(plan.visible.len(), 3, "三个恰好装下");
        assert_eq!(plan.budget_cut, 3, "其余三个记预算截断");
        assert_eq!(plan.tris, 300);
        assert_eq!(plan.frustum_culled, 0, "盒子都在视锥里");
    }

    /// 视锥外的一个都不画，也不占预算。
    #[test]
    fn frustum_culled_items_do_not_consume_budget() {
        let eye = Vec3::new(0.0, 0.0, 12.0);
        let cam = camera(eye);
        let boxes = vec![
            (
                0u32,
                Aabb3::new(Vec3::new(0.0, 0.0, 3.0), Vec3::new(0.4, 0.4, 3.4)),
            ),
            // 相机背后：视锥必剔。
            (
                1u32,
                Aabb3::new(Vec3::new(0.0, 0.0, 40.0), Vec3::new(0.4, 0.4, 40.4)),
            ),
        ];
        let plan = frustum_budget(&boxes, &cam.frustum(), eye, 100, 100);
        assert_eq!(plan.frustum_culled, 1);
        assert_eq!(plan.visible.len(), 1);
        assert_eq!(plan.tris, 100, "被剔的不该吃掉预算");
    }

    /// 一个法线锥朝 **+Z** 的平簇（两个三角形撑满一个小盒子），半角很小。
    ///
    /// 手搓而不用 `meshlet::build`：这个测试要锁的是「方向约定」，
    /// 不该依赖切簇算法的输出（那是另一个测试的事）。
    fn flat_cluster_facing_plus_z() -> crate::geom::meshlet::Meshlet {
        crate::geom::meshlet::Meshlet {
            vertices: vec![0, 1, 2, 3],
            triangles: vec![0, 1, 2, 2, 1, 3],
            aabb: Aabb3::new(Vec3::splat(-0.5), Vec3::splat(0.5)),
            cone_axis: [0.0, 0.0, 1.0],
            cone_cos: 0.99,
            index_start: 0,
        }
    }

    /// 法线锥方向：**正对相机的簇必须留下，背对的必须剔**。
    ///
    /// 这条 bug 12-14 才被画面抓到：`dir` 写成 `center - eye`（相机 → 簇），而判据里没有绝对值，
    /// 于是整天把正面的簇当背面剔掉。读数不会报错（球面正面簇数 ≈ 背面簇数），
    /// 只有截图能看出「球被削掉半边」。
    #[test]
    fn front_faces_are_not_cone_culled() {
        let m = flat_cluster_facing_plus_z();

        // 相机在 +Z：簇正对它 → 必须画。
        let eye_front = Vec3::new(0.0, 0.0, 10.0);
        let cam_front = camera(eye_front);
        let mut front = ClusterPlan::new();
        assert!(
            front.push(0, &m, &Mat4::IDENTITY, eye_front, &cam_front.frustum()),
            "正对相机的簇被剔了：`dir` 方向反了"
        );
        assert_eq!(front.cone_culled, 0);
        assert_eq!(front.tris, 2);

        // 相机在 −Z：簇背对它 → 必须剔。
        let eye_back = Vec3::new(0.0, 0.0, -10.0);
        let cam_back = camera(eye_back);
        let mut back = ClusterPlan::new();
        assert!(
            !back.push(0, &m, &Mat4::IDENTITY, eye_back, &cam_back.frustum()),
            "背对相机的簇没被剔：锥剔除失效了"
        );
        assert_eq!(back.cone_culled, 1);
        assert_eq!(back.tris, 0, "被剔的簇不许计面数");
    }

    /// 旋转实例的锥剔除必须在网格空间算方向：绕 Y 转 180° 后锥轴从 +Z 变到 −Z，
    /// 相机固定在 +Z 时簇背对、应剔；相机在 −Z 时正对、应留。
    ///
    /// 旧实现拿世界空间的 `eye - 世界中心` 直接点乘网格空间的 `cone_axis`，
    /// +Z 眼位下点积仍是 +1，结论整个反过来。
    #[test]
    fn rotated_instance_cone_cull_uses_mesh_space_eye() {
        let m = flat_cluster_facing_plus_z();
        let model = Mat4::rotation_y(std::f32::consts::PI);

        let eye_back = Vec3::new(0.0, 0.0, 10.0);
        let cam_back = camera(eye_back);
        let mut back = ClusterPlan::new();
        assert!(
            !back.push(0, &m, &model, eye_back, &cam_back.frustum()),
            "Y180° 后锥轴朝 −Z，+Z 相机看到背面，应被锥剔"
        );
        assert_eq!(back.cone_culled, 1);
        assert_eq!(back.tris, 0, "被剔的簇不许计面数");

        let eye_front = Vec3::new(0.0, 0.0, -10.0);
        let cam_front = camera(eye_front);
        let mut front = ClusterPlan::new();
        assert!(
            front.push(0, &m, &model, eye_front, &cam_front.frustum()),
            "Y180° 后锥轴朝 −Z，−Z 相机正对簇，不应被剔"
        );
        assert_eq!(front.cone_culled, 0);
        assert_eq!(front.tris, 2);
    }

    /// 非等比缩放叠加旋转时，正对相机的簇不得因世界/网格空间混用被误剔。
    ///
    /// 模型先按 `(0.7, 0.35, 0.9)` 缩放、再绕 Y 转 180°：网格锥轴 +Z 经变换后朝 −Z，
    /// 相机在 −Z 正对它。旧实现把世界方向 −Z 与网格轴 +Z 点乘得 −1，会误剔；
    /// 逆变换眼位后网格空间方向仍是 +Z，判为可见。
    #[test]
    fn non_uniform_scale_instance_keeps_front_facing_cluster() {
        let m = flat_cluster_facing_plus_z();
        let model = Mat4::rotation_y(std::f32::consts::PI)
            * Mat4::scale_non_uniform(Vec3::new(0.7, 0.35, 0.9));

        let eye = Vec3::new(0.0, 0.0, -10.0);
        let cam = camera(eye);
        let mut plan = ClusterPlan::new();
        assert!(
            plan.push(0, &m, &model, eye, &cam.frustum()),
            "非等比缩放+旋转后正对相机的簇被误剔"
        );
        assert_eq!(plan.cone_culled, 0);
        assert_eq!(plan.tris, 2);
    }

    /// 驻留：`acc + bytes <= budget` 是「加之前判」，刚好装满不浪费。
    #[test]
    fn resident_fills_exactly() {
        let eye = Vec3::ZERO;
        let centers: Vec<Vec3> = (0..5).map(|i| Vec3::new(0.0, 0.0, i as f32 + 1.0)).collect();
        let plan = resident(&centers, eye, 100, 300);
        assert_eq!(plan.resident, 3);
        assert_eq!(plan.bytes, 300);
        assert_eq!(plan.full, vec![true, true, true, false, false]);
        assert_eq!(plan.order, vec![0, 1, 2, 3, 4], "近的在前");
    }

    /// 面数预算与字节预算口径**不同**，而且同一组参数下结果就差一项。
    ///
    /// 面数预算（[`frustum_budget`]）用 `acc >= budget` **先判后加**：预算 600、每项 250 时，
    /// 第 3 项进来时累计 500（<600）所以**会被画**，累计到 750 才在下一次判定时拦住第 4 项
    /// —— 允许超出**一项**。
    ///
    /// 字节预算（[`resident`]）用 `acc + bytes <= budget` **加之前判**：750 > 600，
    /// 所以第 3 项就换代理 —— 恰好装得下才装，不允许超。
    ///
    /// 同参数下：面数预算画 3 项，字节预算只装 2 项。**这不是不一致，两者的问题不同**：
    /// 面数超了只是这帧多画一点、下一项不画；字节超了是显存/带宽真的放不下。
    /// 谁想「统一成一套」都会破坏其中一条的语义。
    #[test]
    fn tris_budget_and_byte_budget_differ() {
        let eye = Vec3::new(0.0, 0.0, 12.0);
        let cam = camera(eye);
        let boxes: Vec<(u32, Aabb3)> = (0..4)
            .map(|i| {
                let c = Vec3::new(0.0, 0.0, 3.0 + i as f32 * 0.3);
                (i, Aabb3::new(c - Vec3::splat(0.1), c + Vec3::splat(0.1)))
            })
            .collect();
        let plan = frustum_budget(&boxes, &cam.frustum(), eye, 250, 600);
        assert_eq!(plan.visible.len(), 3, "第 3 项进来时累计 500 < 600，仍要画");
        assert_eq!(plan.budget_cut, 1, "只有第 4 项被预算截");
        assert_eq!(plan.tris, 750, "允许超出预算一项，账面要如实");

        // 同一组数字换字节预算：装不下不是「不画」，是「换代理」，四项都出图。
        let centers: Vec<Vec3> = (0..4).map(|i| Vec3::new(0.0, 0.0, 3.0 + i as f32 * 0.3)).collect();
        let res = resident(&centers, eye, 250, 600);
        assert_eq!(res.order.len(), 4, "字节预算不减少对象数");
        assert_eq!(res.resident, 2, "750 > 600：第 3 项就超了，只有两个装得下");
        assert_eq!(res.bytes, 500);
        let proxies = res.full.iter().filter(|f| !**f).count();
        assert_eq!(proxies, 2, "其余走代理");
    }

    /// deepseek发现问题-20261215：问题 17 的回归——实例 id 不连续。
    ///
    /// 旧版把 id 当 `boxes` 下标（`boxes[id as usize]`）：这里 id 是 100/200/300/400，
    /// 四个都落在 `boxes.len() == 4` 之外，直接越界 panic；就算不 panic 也会按错的盒算距离，
    /// 预算截断截错对象。现在内部按下标走，id 只做输出。
    #[test]
    fn budget_handles_non_contiguous_instance_ids() {
        let eye = Vec3::new(0.0, 0.0, 12.0);
        let cam = camera(eye);
        let boxes: Vec<(u32, Aabb3)> = [100u32, 200, 300, 400]
            .iter()
            .enumerate()
            .map(|(i, &id)| {
                let c = Vec3::new(0.0, 0.0, 3.0 + i as f32 * 0.5);
                (id, Aabb3::new(c - Vec3::splat(0.2), c + Vec3::splat(0.2)))
            })
            .collect();
        let plan = frustum_budget(&boxes, &cam.frustum(), eye, 100, 300);
        assert_eq!(plan.visible, vec![400, 300, 200], "近者先，输出仍是 id");
        assert_eq!(plan.budget_cut, 1);
        assert_eq!(plan.tris, 300);
    }
}
