// USD 符合性待核：未过契约 §21 三闸
//! 是什么：跨帧渐进累积器：逐像素 sum/count、分批散射、时间预算、CPU 多线程。
//! 参数和返回：V2Accum::{new, set_target_rounds, target_rounds, step, resolve, signature}。
//! 一般用法：每帧 step 按预算推进；resolve 得线性 HDR；种子只由 (x, y, round) 决定，线程数不影响逐位结果。
//! 用在案例：geom23-pipeline 的 raytrace_v2（CPU 档）
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d。
//
// 命名：V2Accum / BatchPlan 为扩展（与 toolkit 既有 Accum 同职责）；
// 公式：逐像素 sum/count 真累积 → 依据 `12` 第三编 §十二；种子含 (x, y, round) → 依据 `12` 第三编 §四；
// 签名 signature(stamp, params, w, h) → 依据 `12` 第三编 §十九；分批（8 环带 × 8×8 交错格，近处优先）与多线程为扩展；
// 缺口：按块方差的自适应停采未实现，目前只有 target_rounds 上限。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use geom23_core::math::{rand::Rand, Vec2};
use geom23_render::Camera;

use crate::render::raytrace::integrator::{trace, CameraV2, TraceParams};
use crate::render::raytrace::scene::SceneV2;

/// 交错格边长（像素）：`x % 8` / `y % 8` 分成 64 组，每组像素隔 8 像素撒开。
const GROUP: usize = 8;
/// 环带数：按画面中心归一化半径量化，0 = 中心（最近/主体），7 = 四角。
const RINGS: usize = 8;
/// 每个并行任务处理的像素数（越小预算切分越细、原子开销略增）。
const CHUNK: usize = 32;
/// 一轮的桶数 = 环带 × 交错格 × 交错格。
const BUCKETS: usize = RINGS * GROUP * GROUP;

/// 一轮内的像素访问计划：`order` 是整幅像素按「近处环带优先 + 交错格」排好的顺序。
struct BatchPlan {
    w: usize,
    order: Vec<u32>,
}

impl BatchPlan {
    /// 建一份访问计划：计数排序（O(像素数)），桶键 = `环带 * 64 + (x%8)*8 + (y%8)`。
    fn new(w: usize, h: usize) -> Self {
        let total = w * h;
        let mut counts = vec![0u32; BUCKETS];
        let bucket_of = |x: usize, y: usize| -> usize {
            // 环带：画面中心 NDC 半径 (0..√2) 均分 8 圈；中心对应相机对焦的主体（近处）。
            let nx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
            let r = (nx * nx + ny * ny).sqrt() / std::f32::consts::SQRT_2;
            let ring = ((r * RINGS as f32) as usize).min(RINGS - 1);
            let locus = (x % GROUP) * GROUP + (y % GROUP);
            ring * GROUP * GROUP + locus
        };
        for y in 0..h {
            for x in 0..w {
                counts[bucket_of(x, y)] += 1;
            }
        }
        let mut starts = vec![0u32; BUCKETS];
        let mut acc = 0u32;
        for (s, c) in starts.iter_mut().zip(&counts) {
            *s = acc;
            acc += *c;
        }
        let mut cursor = starts.clone();
        let mut order = vec![0u32; total];
        for y in 0..h {
            for x in 0..w {
                let b = bucket_of(x, y);
                let at = cursor[b] as usize;
                order[at] = (y * w + x) as u32;
                cursor[b] += 1;
            }
        }
        let _ = h;
        Self { w, order }
    }

    fn pixel(&self, pos: usize) -> (usize, usize) {
        let idx = self.order[pos] as usize;
        (idx % self.w, idx / self.w)
    }
}

/// 工作线程数：环境变量覆盖（测试/排障），否则可用并行度，夹在 `1..=32`。
fn workers() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        if let Ok(text) = std::env::var("GEOM23_V2_THREADS") {
            if let Ok(n) = text.trim().parse::<usize>() {
                return n.clamp(1, 64);
            }
        }
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 32)
    })
}

/// 一个像素一帧的结果（`idx` = 行优先像素下标，`rgb` = 本轮平均，`rays` = 本条路径射线数）。
type PixelOut = (u32, [f32; 3], u64);

/// 一帧累积作业：尺寸 / 签名变了就重置。
pub struct V2Accum {
    pub w: usize,
    pub h: usize,
    sig: u64,
    params: TraceParams,
    /// 分批访问计划（按尺寸建一次）。
    plan: BatchPlan,
    /// 本轮任务数 = ceil(像素数 / CHUNK)。
    tasks: usize,
    /// 逐像素辐射和（线性 HDR）。
    sum: Vec<[f32; 3]>,
    /// 逐像素样本数（一条路径 = 一帧的一条相机射线算一份）。
    count: Vec<u32>,
    /// 已追的轮数（整幅扫完一遍 = 一轮）。
    pub rounds: u32,
    /// 本轮已完成的任务数（0..tasks）。
    cursor: usize,
    /// 累计射线数（统计读数）。
    pub rays: u64,
    /// 目标轮数（到顶停采）。
    pub target_rounds: u32,
    /// 本帧是否拖影（相机在动：低样本预览）。
    pub interactive: bool,
}

impl V2Accum {
    pub fn new(w: usize, h: usize, sig: u64, params: TraceParams, target_rounds: u32) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let n = w * h;
        let plan = BatchPlan::new(w, h);
        Self {
            w,
            h,
            sig,
            params,
            plan,
            tasks: n.div_ceil(CHUNK),
            sum: vec![[0.0; 3]; n],
            count: vec![0; n],
            rounds: 0,
            cursor: 0,
            rays: 0,
            target_rounds: target_rounds.max(1),
            interactive: false,
        }
    }

    pub fn matches(&self, w: usize, h: usize, sig: u64) -> bool {
        self.w == w.max(1) && self.h == h.max(1) && self.sig == sig
    }

    pub fn reset(&mut self) {
        for s in &mut self.sum {
            *s = [0.0; 3];
        }
        for c in &mut self.count {
            *c = 0;
        }
        self.rounds = 0;
        self.cursor = 0;
        self.rays = 0;
    }

    /// 本轮已完成的像素比例（诊断用）。
    pub fn round_progress(&self) -> f32 {
        (self.cursor as f32 / self.tasks.max(1) as f32).clamp(0.0, 1.0)
    }

    pub fn params_mut(&mut self) -> &mut TraceParams {
        &mut self.params
    }
    pub fn params(&self) -> &TraceParams {
        &self.params
    }

    /// 追一帧：按 `budget_ms` 推进，返回是否还有活没干完。
    pub fn step(&mut self, scene: &SceneV2, camera: &Camera, budget_ms: f32, spp: u32) -> bool {
        self.step_threads(scene, camera, budget_ms, spp, workers())
    }

    /// `step` 的线程数可注入版本（测试里比对 1 线程 / N 线程结果逐位一致）。
    fn step_threads(
        &mut self,
        scene: &SceneV2,
        camera: &Camera,
        budget_ms: f32,
        spp: u32,
        threads: usize,
    ) -> bool {
        if self.rounds >= self.target_rounds && !self.interactive {
            return false;
        }
        let threads = threads.clamp(1, 64);
        let deadline = Instant::now() + Duration::from_secs_f32(budget_ms.max(0.0) / 1000.0);
        // 拖动时每像素只追 1 样本（低延迟预览），松手后按 spp 精修。
        let samples = if self.interactive { 1 } else { spp.max(1) };
        let cam = CameraV2 {
            camera,
            aperture: self.params.aperture,
            focus_dist: self.params.focus_dist,
        };
        let inv_w = 1.0 / self.w as f32;
        let inv_h = 1.0 / self.h as f32;
        let mut first_scope = true;
        while self.rounds < self.target_rounds || self.interactive {
            if self.cursor >= self.tasks {
                self.cursor = 0;
                self.rounds += 1;
                if self.rounds >= self.target_rounds && !self.interactive {
                    break;
                }
            }
            // 首个 scope 至少推进一批（保证预算为 0 时也有进展）；之后时间到就收手。
            if !first_scope && Instant::now() >= deadline {
                break;
            }
            first_scope = false;
            let round = self.rounds;
            let start_task = self.cursor;
            let next = AtomicUsize::new(start_task);
            let plan = &self.plan;
            let params = &self.params;
            let tasks = self.tasks;
            let w = self.w;
            let total = self.w * self.h;
            let cam = &cam;
            let next = &next;
            // 逆矩阵**每轮重取**（一个 scope 一份）：抖动按样本进 NDC，矩阵本身不跨轮复用——
            // 以前整段只算一次，抖动永远进不了矩阵，两档同 seed 也就不同源（台账「`inv_vp` 整段只算一次」）。
            let inv_vp = camera.inverse_view_projection();
            let inv_vp = &inv_vp;
            let per_thread: Vec<Vec<PixelOut>> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..threads)
                    .map(|_| {
                        scope.spawn(move || {
                            let mut local: Vec<PixelOut> = Vec::with_capacity(CHUNK);
                            loop {
                                // 至少做完本 scope 的第一批再按截止时间停。
                                if next.load(Ordering::Relaxed) > start_task
                                    && Instant::now() >= deadline
                                {
                                    break;
                                }
                                let task = next.fetch_add(1, Ordering::Relaxed);
                                if task >= tasks {
                                    break;
                                }
                                let from = task * CHUNK;
                                let to = (from + CHUNK).min(total);
                                for pos in from..to {
                                    let (x, y) = plan.pixel(pos);
                                    // 种子只由 (x, y, round) 决定：线程调度不改结果（`12` 第三编 §四 条文1）。
                                    let mut rng = Rand::new(
                                        (y as u64).wrapping_mul(1973)
                                            ^ (x as u64).wrapping_mul(9277)
                                            ^ (round as u64).wrapping_mul(0x9e37_79b9),
                                    );
                                    let mut acc = [0.0f32; 3];
                                    let mut got = 0u32;
                                    let mut rays = 0u64;
                                    for _ in 0..samples {
                                        // 主射线**逐样本抖动**（`rng.unit()`，不再固定 `+0.5`）：与 GPU 同口径，
                                        // 同 seed 两档才可能出同一幅图（台账「两档主射线口径不一致」）。
                                        let ndc = Vec2::new(
                                            (x as f32 + rng.unit()) * inv_w * 2.0 - 1.0,
                                            1.0 - (y as f32 + rng.unit()) * inv_h * 2.0,
                                        );
                                        if let Some(ray) = inv_vp
                                            .as_ref()
                                            .and_then(|m| cam.ray_with_inv(m, ndc, &mut rng))
                                        {
                                            let pr = trace(scene, ray, params, &mut rng);
                                            rays += pr.rays;
                                            acc[0] += pr.rgb[0];
                                            acc[1] += pr.rgb[1];
                                            acc[2] += pr.rgb[2];
                                            got += 1;
                                        }
                                    }
                                    if got > 0 {
                                        let k = 1.0 / got as f32;
                                        local.push((
                                            (y * w + x) as u32,
                                            [acc[0] * k, acc[1] * k, acc[2] * k],
                                            rays,
                                        ));
                                    }
                                }
                            }
                            local
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().expect("V2 工作线程不能 panic"))
                    .collect()
            });
            for local in per_thread {
                for (idx, rgb, rays) in local {
                    let i = idx as usize;
                    self.sum[i][0] += rgb[0];
                    self.sum[i][1] += rgb[1];
                    self.sum[i][2] += rgb[2];
                    self.count[i] += 1;
                    self.rays += rays;
                }
            }
            self.cursor = next.load(Ordering::Relaxed).min(tasks);
            if self.cursor >= tasks {
                self.cursor = 0;
                self.rounds += 1;
            }
        }
        self.rounds < self.target_rounds || self.interactive
    }

    /// 解析出当前累积图（线性 HDR，未做色调映射）。
    pub fn resolve(&self, out: &mut Vec<[f32; 3]>) {
        out.resize(self.w * self.h, [0.0; 3]);
        for (i, dst) in out.iter_mut().enumerate() {
            let n = self.count[i];
            if n > 0 {
                let k = 1.0 / n as f32;
                *dst = [
                    self.sum[i][0] * k,
                    self.sum[i][1] * k,
                    self.sum[i][2] * k,
                ];
            } else {
                *dst = [0.0; 3];
            }
        }
    }

    /// 已覆盖的像素数（`count>0`）。
    pub fn covered(&self) -> usize {
        self.count.iter().filter(|&&c| c > 0).count()
    }

    pub fn progress(&self) -> f32 {
        if self.interactive {
            return 0.0;
        }
        ((self.rounds as f32 + self.round_progress()) / self.target_rounds as f32).clamp(0.0, 1.0)
    }

    /// 同步追完整幅（小案例对比用）：不走预算，一次算到位；同样按分批计划 + 多线程。
    pub fn render_full(&self, scene: &SceneV2, camera: &Camera, spp: u32) -> Vec<[f32; 3]> {
        let total = self.w * self.h;
        let samples = spp.max(1);
        let threads = workers();
        let cam = CameraV2 {
            camera,
            aperture: self.params.aperture,
            focus_dist: self.params.focus_dist,
        };
        let inv_w = 1.0 / self.w as f32;
        let inv_h = 1.0 / self.h as f32;
        let plan = &self.plan;
        let params = &self.params;
        let tasks = self.tasks;
        let w = self.w;
        let cam = &cam;
        let next = AtomicUsize::new(0);
        let next = &next;
        // 单趟渲染：本趟一份逆矩阵（主射线抖动在 NDC 里，矩阵不随样本变）。
        let inv_vp = camera.inverse_view_projection();
        let inv_vp = &inv_vp;
        let parts: Vec<Vec<(u32, [f32; 3])>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(move || {
                        let mut local = Vec::with_capacity(CHUNK);
                        loop {
                            let task = next.fetch_add(1, Ordering::Relaxed);
                            if task >= tasks {
                                break;
                            }
                            let from = task * CHUNK;
                            let to = (from + CHUNK).min(total);
                            for pos in from..to {
                                let (x, y) = plan.pixel(pos);
                                let mut rng = Rand::new(
                                    (y as u64).wrapping_mul(1973)
                                        ^ (x as u64).wrapping_mul(9277)
                                        ^ (samples as u64).wrapping_mul(0x9e37),
                                );
                                let mut sum = [0.0f32; 3];
                                let mut n = 0u32;
                                for _ in 0..samples {
                                    // 主射线逐样本抖动（与 `step_threads` / GPU 同口径）。
                                    let ndc = Vec2::new(
                                        (x as f32 + rng.unit()) * inv_w * 2.0 - 1.0,
                                        1.0 - (y as f32 + rng.unit()) * inv_h * 2.0,
                                    );
                                    if let Some(ray) = inv_vp
                                        .as_ref()
                                        .and_then(|m| cam.ray_with_inv(m, ndc, &mut rng))
                                    {
                                        let pr = trace(scene, ray, params, &mut rng);
                                        sum[0] += pr.rgb[0];
                                        sum[1] += pr.rgb[1];
                                        sum[2] += pr.rgb[2];
                                        n += 1;
                                    }
                                }
                                let k = 1.0 / n.max(1) as f32;
                                local.push((
                                    (y * w + x) as u32,
                                    [sum[0] * k, sum[1] * k, sum[2] * k],
                                ));
                            }
                        }
                        local
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("V2 工作线程不能 panic"))
                .collect()
        });
        let mut out = vec![[0.0f32; 3]; total];
        for part in parts {
            for (idx, rgb) in part {
                out[idx as usize] = rgb;
            }
        }
        out
    }
}

/// 场景签名：stamp + 关键参数 + 尺寸折进 u64（变了就清零重算）。
pub fn signature(stamp: u64, params: &TraceParams, w: usize, h: usize) -> u64 {
    let mut s = stamp ^ 0x9e37_79b9_7f4a_7c15u64;
    s ^= (w as u64).wrapping_mul(0x7f4a_7c15);
    s ^= (h as u64).wrapping_mul(0x85eb_ca6b);
    s ^= (params.max_depth as u64).wrapping_mul(0x27d4_eb2d);
    s ^= ((params.shade as u32) as u64).wrapping_mul(0x1656_67b1);
    s ^= (params.light_samples as u64).wrapping_mul(0x6384_dba9);
    s ^= (params.aperture.to_bits() as u64).wrapping_mul(0xc2b2_ae35);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::{Color, Perspective, Vec3};
    use geom23_render::camera::{DEFAULT_ZFAR, DEFAULT_ZNEAR};
    use std::sync::Arc;

    use crate::render::raytrace::geometry::Sphere;
    use crate::render::raytrace::light::{Environment, Lamp};
    use crate::render::raytrace::material::{Material, Surface};
    use crate::render::raytrace::scene::{Primitive, SceneV2};

    #[test]
    fn signature_changes_with_input() {
        let p = TraceParams::default();
        let a = signature(1, &p, 100, 100);
        assert_ne!(a, signature(2, &p, 100, 100));
        assert_ne!(a, signature(1, &p, 101, 100));
    }

    #[test]
    fn batch_order_is_a_permutation() {
        let plan = BatchPlan::new(37, 23);
        assert_eq!(plan.order.len(), 37 * 23);
        let mut seen = vec![false; 37 * 23];
        for &i in &plan.order {
            let i = i as usize;
            assert!(i < seen.len());
            assert!(!seen[i], "像素 {i} 重复出现");
            seen[i] = true;
        }
    }

    #[test]
    fn near_batches_come_before_far() {
        // 同一画面：前 1/4 批次应落在比后 1/4 更靠近画面中心的位置（近处优先）。
        let (w, h) = (160, 120);
        let plan = BatchPlan::new(w, h);
        let radius = |i: u32| -> f32 {
            let x = (i as usize % w) as f32 + 0.5;
            let y = (i as usize / w) as f32 + 0.5;
            let nx = x / w as f32 * 2.0 - 1.0;
            let ny = y / h as f32 * 2.0 - 1.0;
            (nx * nx + ny * ny).sqrt()
        };
        let q = plan.order.len() / 4;
        let near: f32 = plan.order[..q].iter().map(|&i| radius(i)).sum::<f32>() / q as f32;
        let far: f32 = plan.order[plan.order.len() - q..]
            .iter()
            .map(|&i| radius(i))
            .sum::<f32>()
            / q as f32;
        assert!(near + 0.05 < far, "近处批次应更靠中心：near={near} far={far}");
    }

    fn tiny_scene() -> (SceneV2, Camera) {
        let ground = Arc::new(Surface::new(geom23_render::pbr::Material::new(
            [0.3, 0.3, 0.3],
            0.0,
            0.6,
        ))) as Arc<dyn Material>;
        let red = Arc::new(Surface::new(geom23_render::pbr::Material::new(
            [0.8, 0.2, 0.2],
            0.0,
            0.5,
        ))) as Arc<dyn Material>;
        let sun = geom23_render::light::Light::Distant(geom23_render::light::Distant {
            dir: Vec3::Z,
            color: Color::WHITE,
            intensity: 2.0,
            ..geom23_render::light::Distant::default()
        });
        let scene = SceneV2::new(
            vec![Primitive {
                geom: Box::new(Sphere::new(Vec3::new(0.0, 0.0, 0.8), 0.8)),
                material: 1,
                visible: true,
            }],
            vec![ground, red],
            vec![Arc::new(Lamp::new(sun))],
            Environment::from_sky([0.4, 0.5, 0.6], [0.1, 0.2, 0.4], 0.0, 1.0),
            0.0,
            0,
            true,
        );
        let persp = Perspective::new(40.0_f32.to_radians(), 32.0 / 24.0, DEFAULT_ZNEAR, DEFAULT_ZFAR);
        let camera = Camera::from_look_at(
            Vec3::new(0.0, -4.0, 1.5),
            Vec3::new(0.0, 0.0, 0.7),
            Vec3::Z,
            &persp,
        );
        (scene, camera)
    }

    fn cheap_params() -> TraceParams {
        TraceParams {
            max_depth: 2,
            diffuse_max: 1,
            specular_max: 2,
            light_samples: 1,
            shadow_taps: 1,
            rr_start: 8,
            firefly: 0.0,
            ..TraceParams::default()
        }
    }

    #[test]
    fn one_thread_and_many_threads_are_bitwise_equal() {
        let (scene, camera) = tiny_scene();
        let p = cheap_params();
        let (w, h) = (32, 24);
        let sig = signature(1, &p, w, h);
        let mut single = V2Accum::new(w, h, sig, p.clone(), 3);
        let mut multi = V2Accum::new(w, h, sig, p, 3);
        while single.step_threads(&scene, &camera, 100_000.0, 1, 1) {}
        while multi.step_threads(&scene, &camera, 100_000.0, 1, 4) {}
        assert_eq!(single.rounds, 3);
        assert_eq!(multi.rounds, 3);
        assert_eq!(single.covered(), w * h, "整幅都应覆盖");
        assert_eq!(single.count, multi.count);
        for i in 0..w * h {
            for c in 0..3 {
                assert_eq!(
                    single.sum[i][c].to_bits(),
                    multi.sum[i][c].to_bits(),
                    "像素 {i} 通道 {c} 多线程结果应与单线程逐位一致"
                );
            }
        }
        assert_eq!(single.rays, multi.rays);
    }

    #[test]
    fn budget_advances_partially_then_round_completes() {
        let (scene, camera) = tiny_scene();
        let p = cheap_params();
        let (w, h) = (40, 30);
        let sig = signature(2, &p, w, h);
        let mut a = V2Accum::new(w, h, sig, p, 2);
        // 极小预算：只允许首批推进，计数应 >0 且 < 整幅（或已完成一轮）。
        let keep = a.step_threads(&scene, &camera, 0.0, 1, 2);
        assert!(keep);
        assert!(a.covered() > 0 && a.covered() <= w * h);
        assert!(a.cursor > 0 || a.rounds > 0);
        // 继续追完。
        while a.step_threads(&scene, &camera, 100_000.0, 1, 2) {}
        assert_eq!(a.rounds, 2);
        assert_eq!(a.covered(), w * h);
        assert!(a.count.iter().all(|&c| c == 2));
    }

    #[test]
    fn render_full_covers_every_pixel_with_energy() {
        let (scene, camera) = tiny_scene();
        let p = cheap_params();
        let acc = V2Accum::new(24, 18, 7, p, 1);
        let img = acc.render_full(&scene, &camera, 2);
        assert_eq!(img.len(), 24 * 18);
        assert!(
            img.iter().all(|px| px.iter().all(|v| v.is_finite() && *v >= 0.0)),
            "所有像素有限非负"
        );
        let lit = img.iter().filter(|px| px.iter().sum::<f32>() > 0.02).count();
        assert!(lit > img.len() / 2, "大多数像素应有环境/球体能量：{lit}/{}", img.len());
    }
}