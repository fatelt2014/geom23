// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**几何管线接入**——本案例只回答「摆什么、给多少预算」，
//!   「哪些该画、画多少面」一律交给库：`demo_geometry_plan` 的 `Line` 六选一 + 一次 `run`。
//! 为什么单独一个文件：这属于**非抗锯齿代码**（按用户要求住 `example/`），且它是六条线的唯一编排点；
//!   抗锯齿那一侧（`src/aa.rs`）一行都不认识它。
//! 参数和返回：`Flow::new()` 开局；`line()` / `label()` / `cycle()` 管选线；
//!   `plan(cam, boxes, per_item)` 跑本帧判据并留下 `Outcome`；`out()` / `note()` 取读数。
//! 一般用法（顺序不许跳）：① 算本帧世界盒 → ② `plan` → ③ 按 `out().items` 提交。
//! 用在案例：`geom23-demo-aa` 的绘制入口（接入点②之二）。
//!
//! ## 接的是谁
//!
//! 真值是 `03_geom23_demo/demo_geometry_plan`（六条几何管线的统一入口，`Line` + `World` + `run`）；
//! 六条线各自的完整参照实现在 `03_geom23_demo/demo_geometry_pipeline`（`cases.rs` 的六条分支）——
//! 那是「管线长什么样」的证据，不是依赖：案例装的是入口，不是把参照实现复制一份。
//!
//! ## 为什么本案例的判据是「薄」的
//!
//! 实例数 × 每实例面数 < 10 万、且一屏装得下 —— **判据那一半可以不接**。
//! 本案例是 1 块地面 + 5 颗球（5.4 千面），属于这一档：接它是为了**六条线能被看到、读数能横向比**，
//! 不是为了省下几万个三角形。所以默认 `instanced`（不判据），选 `cull` 才有真剔除。
//! `lod` / `meshlet` / `stream` 要资产（链 / 簇表 / 字节账），本案例没给——`run` 会如实记
//! `refused` 并退回直绘，面板照抄，不假装画了（缺资产是配置问题，不该表现为「模型消失」）。

use geom23_core::math::Aabb3;
use geom23_demo_geometry_plan::{Line, Outcome, World, run};
use geom23_render::Camera;

/// 选线与判据的唯一编排点。
pub struct Flow {
    line: Line,
    out: Outcome,
}

impl Default for Flow {
    fn default() -> Self {
        Self::new()
    }
}

impl Flow {
    pub fn new() -> Self {
        let mut flow = Self {
            line: Line::Instanced,
            out: Outcome::default(),
        };
        flow.set_line(line_from_env());
        flow
    }

    pub fn line(&self) -> Line {
        self.line
    }

    /// 面板那一行：短标签 + 稳定 id（id 是面板 / 日志 / env 三处共用的那一个）。
    pub fn label(&self) -> String {
        format!("{}（{}）", self.line().label(), self.line().id())
    }

    /// 换下一条线：`Instanced → Batched → Cull → Lod → Meshlet → Stream → …`
    pub fn cycle(&mut self) {
        let i = Line::ALL.iter().position(|&l| l == self.line).unwrap_or(0);
        self.line = Line::ALL[(i + 1) % Line::ALL.len()];
    }

    pub fn set_line(&mut self, line: Line) {
        self.line = line;
    }

    /// 本帧判据。「哪些该画」的循环、排序、分项计数全在库里，本函数只递参数。
    ///
    /// `boxes` 的 id 必须就是提交序里的下标（`World::boxes` 的契约）：案例侧一张表管两头，
    /// 判据返回的 id 才能直接当下标用。
    pub fn plan(&mut self, cam: &Camera, boxes: &[(u32, Aabb3)], per_item: u64) {
        let frustum = cam.frustum();
        let world = World::new(boxes, &frustum, cam.eye()).tris(per_item, u64::MAX);
        self.out = run(self.line, &world);
        // 终端那一行分项（读数不能在终端读到，就没法出表）。
        if geom23_demo_ui::env::flag("GEOM23_CASE_TRACE", false) {
            println!("{}", self.out.note());
        }
    }

    pub fn out(&self) -> &Outcome {
        &self.out
    }

    /// 分项一行：面板与终端共用同一句（`Outcome::note` 是唯一真值）。
    pub fn note(&self) -> String {
        self.out.note()
    }
}

/// 开局选线：`GEOM23_CASE_LINE=instanced|batched|cull|lod|meshlet|stream`。
///
/// 走 `demo_ui::env`：案例不许裸读环境变量，变量名统一 `GEOM23_CASE_*`。
fn line_from_env() -> Line {
    geom23_demo_ui::env::text("GEOM23_CASE_LINE")
        .and_then(|t| Line::parse(&t))
        .unwrap_or(Line::Instanced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Vec3;

    /// 轮转走满一圈回到起点：面板 / 键位 / env 认的是同一个 `Line::ALL`。
    #[test]
    fn cycle_walks_all_six_lines() {
        let mut flow = Flow::new();
        flow.set_line(Line::Instanced);
        for _ in 0..Line::ALL.len() {
            flow.cycle();
        }
        assert_eq!(flow.line(), Line::Instanced);
    }

    /// 判据真的在跑：镜头外的盒 `cull` 必须剔掉，`instanced` 必须照提交。
    ///
    /// 用案例自己的开局相机（枢轴 ≈ 原点、13 m、俯视 0.46 rad）当视锥：一颗盒摆在镜头里，
    /// 另一颗戳到 100 m 之外——后者要是还留在 `items` 里，说明判据根本没接上。
    #[test]
    fn cull_drops_the_boxes_behind_the_camera() {
        let mut flow = Flow::new();
        let scene = super::super::scene::Scene::new();
        let cam = scene.camera(1.6);
        let near = Aabb3::new(Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 1.0));
        let far = Aabb3::new(Vec3::new(-1.0, 100.0, 2.0), Vec3::new(1.0, 102.0, 4.0));
        let boxes = vec![(0u32, near), (1u32, far)];

        flow.set_line(Line::Instanced);
        flow.plan(&cam, &boxes, 1000);
        assert_eq!(flow.out().items, vec![0, 1], "直绘不判据，全部提交");

        flow.set_line(Line::Cull);
        flow.plan(&cam, &boxes, 1000);
        assert!(flow.out().contains(0), "镜头里的盒必须留下");
        assert!(!flow.out().contains(1), "镜头外的盒必须被视锥剔掉");
        assert_eq!(flow.out().frustum_culled, 1, "分项要分开记，不合并成一个数");
    }
}
