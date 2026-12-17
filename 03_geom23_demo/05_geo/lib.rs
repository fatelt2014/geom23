// USD 符合性待核：未过契约 §21 三闸
//! 几何管线统一入口（demo 层）：**一个 `Line` + 一次 `run`**。
//!
//! 是什么：把六条几何管线收敛成一个入口。任何带 3D 模型的案例只做三件事——
//! 给本帧世界盒 → 选一条线 → 按 `Outcome::items` 提交。「哪些该画、画多少面、装不装得下」
//! 全部来自 `geom23_3d::visibility`，本模块**一行判据公式都不写**。
//!
//! 为什么枚举住在这里而不进 SDK / TOOLKIT：`Pipeline` 这种「六选一」
//! 属于案例的展示意图，库只提供零件。所以「选哪条线」的权利留在 demo 层，
//! 库那边仍然只有四个判据入口（`frustum_budget` / `lod_pick` / `ClusterPlan` / `resident`）。
//!
//! 参数和返回：`run(line, &World)` 不吃全局状态、不读环境变量，
//! 返回 `Outcome`（要画的 id 表 + 分项读数）。同一输入同一输出，便于单测与复跑。
//!
//! 一般用法（案例侧三步，顺序不许跳）：
//!
//! ```ignore
//! // ① 本帧世界盒：一帧只算一次
//! let boxes: Vec<(u32, Aabb3)> = items.iter().enumerate()
//!     .map(|(i, it)| (i as u32, culling::transform_aabb(&it.mesh.bounds(), &it.model)))
//!     .collect();
//!
//! // ② 选线 + 判据（案例自己的规模与预算都在这里显式给）
//! let line = Line::parse(&env::text("GEOM23_CASE_LINE", "instanced")).unwrap_or(Line::Instanced);
//! let out = run(line, &World::new(&boxes, &frustum, eye).tris(tris_per_item, BUDGET));
//!
//! // ③ 按 id 表提交，分项读数进终端与 `Perf`
//! for &i in &out.items { draw.push(items[i as usize].clone()); }
//! trace(out.note());
//! ```
//!
//! 退化解（重要）：`Lod` 要 `LodChain`、`Meshlet` 要簇表。案例没给资产时**不退化成空画面**，
//! 而是记 `refused` 并退回 `Instanced`——缺资产是案例配置问题，不该表现为「模型消失」。
//!
//! 用在案例：`demo_min` / `demo_light` / `demo_perf` / `demo_editmod`
//! 的绘制入口；六条线各自的完整实现见 `demo_geometry_pipeline`（那是参照实现，读数是它的面板）。

use geom23_core::math::{Aabb3, Frustum, Mat4, Vec3};
use geom23_3d::geom::lod::LodChain;
use geom23_3d::geom::meshlet::Meshlet;
use geom23_3d::visibility::{self, ClusterPlan};

/// 六条几何管线。**枚举在 demo 层**，SDK / TOOLKIT 不认识它。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Line {
    /// 逐实例直绘：不判据，全部提交。小场景的默认档。
    #[default]
    Instanced,
    /// 静态合批：不判据，全部提交，但只有一条命令（提交侧的事，判据与 `Instanced` 同）。
    Batched,
    /// 视锥 + 面数预算：`visibility::frustum_budget`。
    Cull,
    /// 屏幕误差选档：`visibility::lod_pick`（要 `LodChain`）。
    Lod,
    /// 簇级锥背向 + 视锥：`visibility::ClusterPlan`（要簇表）。
    Meshlet,
    /// 字节预算换入：`visibility::resident`（近的全精度，远的降代理）。
    Stream,
}

impl Line {
    /// 全部六条，面板与自检按这个顺序遍历。
    pub const ALL: [Line; 6] = [
        Line::Instanced,
        Line::Batched,
        Line::Cull,
        Line::Lod,
        Line::Meshlet,
        Line::Stream,
    ];

    /// 稳定 id（面板、日志、env 值共用；改这个等于改对外契约）。
    pub fn id(self) -> &'static str {
        match self {
            Line::Instanced => "instanced",
            Line::Batched => "batched",
            Line::Cull => "cull",
            Line::Lod => "lod",
            Line::Meshlet => "meshlet",
            Line::Stream => "stream",
        }
    }

    /// 面板标签（短，两三个字）。
    pub fn label(self) -> &'static str {
        match self {
            Line::Instanced => "直绘",
            Line::Batched => "合批",
            Line::Cull => "剔除",
            Line::Lod => "选档",
            Line::Meshlet => "簇",
            Line::Stream => "换入",
        }
    }

    /// 这条线是否需要额外资产（链 / 簇表）。面板据此把不可现选的档标灰。
    pub fn needs(self) -> Option<&'static str> {
        match self {
            Line::Lod => Some("LodChain"),
            Line::Meshlet => Some("簇表"),
            _ => None,
        }
    }

    /// 解析 env / 面板文本。大小写不敏感；不认识的返回 `None`，由调用方定兜底。
    pub fn parse(text: &str) -> Option<Line> {
        let t = text.trim().to_ascii_lowercase();
        Line::ALL.into_iter().find(|l| l.id() == t)
    }
}

/// 一次判据的输入：**本帧**世界盒 + 相机 + 这一帧允许花多少。
///
/// 全部字段显式给，不从全局读：同一组参数必须得同一份 `Outcome`，否则读数不可复跑
pub struct World<'a> {
    /// `(实例 id, 本帧世界 AABB)`。id 是调用方的下标，判据原样返回它。
    pub boxes: &'a [(u32, Aabb3)],
    pub eye: Vec3,
    pub frustum: &'a Frustum,
    /// 每实例面数（同一几何批量画时就是这个数）。
    pub tris_per_item: u64,
    /// 面数预算；`u64::MAX` = 不截断（只剔不砍）。
    pub budget_tris: u64,
    /// 渲染分辨率高度（SSAA 放大过就传放大后的值）。
    pub viewport_h: f32,
    pub fov_y: f32,
    /// LOD 容差像素。
    pub tol_px: f32,
    /// `Lod` 线要的链；别的线不看。
    pub chain: Option<&'a LodChain>,
    /// `Meshlet` 线要的簇表（每簇带自己的模型矩阵）。
    pub clusters: Option<&'a [(Meshlet, Mat4)]>,
    /// `Stream` 线的每项全精度字节数。
    pub bytes_per_item: u64,
    /// `Stream` 线的字节预算。
    pub budget_bytes: u64,
}

impl<'a> World<'a> {
    /// 只给盒、相机、视锥：其余按「不判据」的保守默认（预算无限、容差 2 px）。
    pub fn new(boxes: &'a [(u32, Aabb3)], frustum: &'a Frustum, eye: Vec3) -> Self {
        Self {
            boxes,
            eye,
            frustum,
            tris_per_item: 0,
            budget_tris: u64::MAX,
            viewport_h: 1080.0,
            fov_y: 1.0,
            tol_px: 2.0,
            chain: None,
            clusters: None,
            bytes_per_item: 0,
            budget_bytes: u64::MAX,
        }
    }

    /// 面数预算（`Cull` 用；给 `Instanced` / `Batched` 只是记账）。
    pub fn tris(mut self, per_item: u64, budget_tris: u64) -> Self {
        self.tris_per_item = per_item;
        self.budget_tris = budget_tris;
        self
    }

    /// LOD 四件套：链 + 渲染分辨率高度 + FOV + 容差像素。
    pub fn lod(mut self, chain: &'a LodChain, viewport_h: f32, fov_y: f32, tol_px: f32) -> Self {
        self.chain = Some(chain);
        self.viewport_h = viewport_h;
        self.fov_y = fov_y;
        self.tol_px = tol_px;
        self
    }

    /// 簇表（每簇带模型矩阵）。
    pub fn clusters(mut self, clusters: &'a [(Meshlet, Mat4)]) -> Self {
        self.clusters = Some(clusters);
        self
    }

    /// 字节预算（`Stream` 用）。
    pub fn bytes(mut self, per_item: u64, budget_bytes: u64) -> Self {
        self.bytes_per_item = per_item;
        self.budget_bytes = budget_bytes;
        self
    }
}

/// 一次判据的输出。分项**分开记**，合并成一个「剔除」数就再没有诊断价值。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub line: Line,
    /// 要提交的实例 id，顺序即提交顺序（`Cull` 是近→远）。
    pub items: Vec<u32>,
    /// `Lod` 线：实例 id → 档号；别的线为空。
    pub levels: Vec<(u32, usize)>,
    /// 本帧面数合计。
    pub tris: u64,
    pub frustum_culled: usize,
    pub budget_cut: usize,
    pub cone_culled: usize,
    /// `Stream` 线：全精度驻留个数与字节数。
    pub resident: usize,
    pub bytes: u64,
    /// 该线缺资产而退回 `Instanced` 的原因（`None` = 正常）。
    pub refused: Option<String>,
}

impl Outcome {
    fn passthrough(line: Line, w: &World<'_>) -> Self {
        let items: Vec<u32> = w.boxes.iter().map(|&(id, _)| id).collect();
        Self {
            line,
            tris: w.tris_per_item.saturating_mul(items.len() as u64),
            items,
            ..Self::default()
        }
    }

    /// 这一项要不要提交。案例侧过滤一律走它，不许自己再写一份比较。
    pub fn contains(&self, id: u32) -> bool {
        self.items.contains(&id)
    }

    /// LOD 档号（`Lod` 线之外恒 `0`）。
    pub fn level_of(&self, id: u32) -> usize {
        self.levels
            .iter()
            .find(|&&(i, _)| i == id)
            .map(|&(_, l)| l)
            .unwrap_or(0)
    }

    /// 分项一行（终端与 `Perf.extra` 共用同一句）。
    pub fn note(&self) -> String {
        let lv = if self.levels.is_empty() {
            String::new()
        } else {
            let mut c = [0usize; 3];
            for &(_, l) in &self.levels {
                c[l.min(2)] += 1;
            }
            format!(" · LOD {}/{}/{}", c[0], c[1], c[2])
        };
        let rs = if self.line == Line::Stream {
            format!(
                " · 驻留 {} ({:.1} MB)",
                self.resident,
                self.bytes as f64 / (1024.0 * 1024.0)
            )
        } else {
            String::new()
        };
        let rf = match &self.refused {
            Some(why) => format!(" · 退回直绘（{why}）"),
            None => String::new(),
        };
        format!(
            "分项：{} · 提交 {} 条 · {} 面 · 视锥剔 {} · 预算截 {} · 锥剔 {}{}{}{}",
            self.line.id(),
            self.items.len(),
            self.tris,
            self.frustum_culled,
            self.budget_cut,
            self.cone_culled,
            lv,
            rs,
            rf
        )
    }
}

/// 跑一条线。**唯一入口**：案例不许按线各写一份映射。
pub fn run(line: Line, w: &World<'_>) -> Outcome {
    match line {
        Line::Instanced | Line::Batched => Outcome::passthrough(line, w),
        Line::Cull => {
            let plan = visibility::frustum_budget(
                w.boxes,
                w.frustum,
                w.eye,
                w.tris_per_item,
                w.budget_tris,
            );
            Outcome {
                line,
                items: plan.visible,
                tris: plan.tris,
                frustum_culled: plan.frustum_culled,
                budget_cut: plan.budget_cut,
                ..Outcome::default()
            }
        }
        Line::Lod => match w.chain {
            Some(chain) => {
                let zero = chain.triangles().first().copied().unwrap_or(0) as u64;
                let plan = visibility::lod_pick(
                    w.boxes,
                    chain,
                    w.eye,
                    w.viewport_h,
                    w.fov_y,
                    w.tol_px,
                    zero,
                );
                let items: Vec<u32> = plan.picks.iter().map(|&(i, _)| i).collect();
                Outcome {
                    line,
                    items,
                    levels: plan.picks,
                    tris: plan.tris,
                    ..Outcome::default()
                }
            }
            None => refused(w, "没给 LodChain"),
        },
        Line::Meshlet => match w.clusters {
            Some(clusters) => {
                let mut cp = ClusterPlan::new();
                for (i, (m, model)) in clusters.iter().enumerate() {
                    cp.push(i as u32, m, model, w.eye, w.frustum);
                }
                Outcome {
                    line,
                    items: cp.visible,
                    tris: cp.tris,
                    cone_culled: cp.cone_culled,
                    frustum_culled: cp.frustum_culled,
                    ..Outcome::default()
                }
            }
            None => refused(w, "没给簇表"),
        },
        Line::Stream => {
            let centers: Vec<Vec3> = w.boxes.iter().map(|(_, b)| b.center()).collect();
            let plan = visibility::resident(&centers, w.eye, w.bytes_per_item, w.budget_bytes);
            let items: Vec<u32> = plan.order.iter().map(|&k| w.boxes[k as usize].0).collect();
            let tris = w.tris_per_item.saturating_mul(items.len() as u64);
            Outcome {
                line,
                items,
                tris,
                resident: plan.resident,
                bytes: plan.bytes,
                ..Outcome::default()
            }
        }
    }
}

/// 缺资产：记原因，画面退回直绘（不许让模型凭空消失）。
fn refused(w: &World<'_>, why: &str) -> Outcome {
    let mut out = Outcome::passthrough(Line::Instanced, w);
    out.refused = Some(why.to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Aabb3;

    fn box_at(c: Vec3, r: f32) -> Aabb3 {
        Aabb3::from_sphere(c, r)
    }

    /// 视锥：eye 在 +Z 看原点，近处全在视锥内，远处 z 超远平面被剔。
    ///
    /// USD规范要求：世界 up 恒为 +Z（规范 §27.1）；这里俯视（视线 −Z 与 +Z 共线），
    /// 相机自身局部 +Y 只能取不共线的 +Y，故 up 传 `Vec3::Y`——相机轴不等于世界 up。
    fn frustum() -> Frustum {
        use geom23_render::Camera;

        Camera::from_eye_target(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, Vec3::Y, 1.4).frustum()
    }

    #[test]
    fn instanced_keeps_every_item() {
        let boxes = [(0u32, box_at(Vec3::ZERO, 0.5)), (1, box_at(Vec3::X, 0.5))];
        let f = frustum();
        let out = run(Line::Instanced, &World::new(&boxes, &f, Vec3::new(0.0, 0.0, 6.0)));
        assert_eq!(out.items, vec![0, 1]);
        assert!(out.refused.is_none());
    }

    #[test]
    fn cull_separates_frustum_from_budget() {
        // 三项都在视锥里；预算只够一项 → 另两项记 budget_cut，而不是 frustum_culled。
        let boxes = [
            (0u32, box_at(Vec3::ZERO, 0.4)),
            (1, box_at(Vec3::X * 0.6, 0.4)),
            (2, box_at(-Vec3::X * 0.6, 0.4)),
        ];
        let f = frustum();
        let out = run(
            Line::Cull,
            &World::new(&boxes, &f, Vec3::new(0.0, 0.0, 6.0)).tris(100, 100),
        );
        assert_eq!(out.items.len(), 1, "预算只够一项");
        assert_eq!(out.budget_cut, 2);
        assert_eq!(out.frustum_culled, 0);
        assert_eq!(out.tris, 100);
    }

    #[test]
    fn missing_chain_falls_back_instead_of_blank() {
        let boxes = [(0u32, box_at(Vec3::ZERO, 0.5))];
        let f = frustum();
        let out = run(Line::Lod, &World::new(&boxes, &f, Vec3::new(0.0, 0.0, 6.0)));
        assert_eq!(out.items, vec![0], "缺链也要出图");
        assert!(out.refused.is_some());
        assert!(out.note().contains("退回直绘"));
    }

    #[test]
    fn note_lists_every_branch() {
        let boxes = [(0u32, box_at(Vec3::ZERO, 0.5))];
        let f = frustum();
        let out = run(
            Line::Cull,
            &World::new(&boxes, &f, Vec3::new(0.0, 0.0, 6.0)).tris(64, 64),
        );
        let note = out.note();
        for key in ["提交", "面", "视锥剔", "预算截", "锥剔"] {
            assert!(note.contains(key), "分项缺 {key}：{note}");
        }
    }

    #[test]
    fn line_parse_round_trips_ids() {
        for l in Line::ALL {
            assert_eq!(Line::parse(l.id()), Some(l));
            assert_eq!(Line::parse(&l.id().to_uppercase()), Some(l));
        }
        assert_eq!(Line::parse("六条"), None);
    }
}
