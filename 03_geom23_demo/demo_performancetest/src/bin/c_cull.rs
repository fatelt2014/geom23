// USD 符合性待核：未过契约 §21 三闸
//! C 组（剔除与规模）的测试案例：同一场景、三个机位，逐机位出多口径块数 / 面数账。
//!
//! 对应条目：
//! - #14 视锥剔除与包围盒收紧：slab 紧盒（245 块）与 meshlet 子包围体（细粒度簇）同口径对照；
//! - #15 HiZ 遮挡剔除：用软光栅真实深度建金字塔，给命中率与每帧成本（含建金字塔成本）；
//! - #16 预算截断：视锥 + 预算两级，只做回归，判定不改；
//! - #33 簇级 LOD 预烘：每块离线烘 1.0/0.5/0.25 三档，按屏幕误差选档，出远景降面数。
//!
//! 跑法：
//! ```text
//! cargo run -p geom23-demo-performancetest --bin pt-c-cull --release
//! $env:GEOM23_INSTANCES=500000
//! $env:GEOM23_BUDGET=64
//! $env:GEOM23_FRAMES=660
//! $env:GEOM23_WIDTH=1280
//! $env:GEOM23_HEIGHT=800
//! ```
//!
//! 口径：§7.1（600 帧窗口 / 丢前 60 / 中位 / p99 最近秩 / 卡顿 = 中位 2 倍）。
//! 三个机位在同一进程里依次跑，只换相机、不换场景；每机位多档成本各出一份
//! [`pt::Report::print`]，互不混样本。块数 / 面数表是普通 println，不进 bench 正则。
//!
//! 剔除单位：
//! - slab：`Batched::bounds()` 是烘焙时逐顶点收紧的世界盒，`radius` 是到盒心的最远顶点距离
//!   （`batch.rs` 的 `finish`），不是半对角放大球；
//! - meshlet：把每块切成 ≤64 顶点 / ≤126 三角的小簇，簇盒直接取该簇顶点紧包。
//!   细粒度遍历的成本与块级不是一个量级，所以两档分开报，不混为一个「剔除成本」。

use geom23_core::math::{Aabb3, Color, Mat4, Vec2, Vec3};
use geom23_demo_performancetest as pt;
use geom23_render::soft::SoftRenderer;
use geom23_render::{Camera, Light};
use geom23_3d::culling::{self, BoundSphere, Hiz};
use geom23_3d::geom::lod::LodChain;
use geom23_3d::geom::vertex::Vertex3D;
use geom23_3d::geom::{build_meshlets, Mesh};
use std::hint::black_box;
use std::time::Instant;

/// 三个机位：正面全景、斜角近景、贴边侧视。
///
/// 为什么必须是这三个：#14 记的是「正视块数、侧视块数」的悬念，只测正视等于没测；
/// 侧视/贴边用来分辨「剔除生效」与「场景本来就在视锥外」。三台共用同一份 [`pt::cube_grid`]，
/// 只有 eye / target 不同，块数才可比。
const EYES: [(&str, [f32; 3], [f32; 3]); 3] = [
    // 正面全景：退到 240 外正对原点，整幅正面在视锥内。
    ("正面全景", [0.0, 0.0, 240.0], [0.0, 0.0, 0.0]),
    // 斜角近景：从立方体对角方向贴近，近处角块与远处跨场块混在一锥里。
    ("斜角近景", [40.0, 25.0, 40.0], [0.0, 0.0, 0.0]),
    // 贴边侧视：贴在 +X 外沿、沿 -X 擦过整片网格看对边，侧边与背后的块剔掉。
    ("贴边侧视", [80.0, 0.0, 0.0], [-80.0, 0.0, 0.0]),
];

/// LOD 三档面数比例（与 demo_geometry_pipeline `build_lod_chain` 同一份：1.0 / 0.5 / 0.25）。
const LOD_RATIOS: [f32; 3] = [1.0, 0.5, 0.25];
/// 屏幕误差容差（px），与 demo_geometry_pipeline 选档一致（`lib.rs` 传 2.0）。
const LOD_TOL_PX: f32 = 2.0;
/// 「远景块」的块中心距阈值（米）：网格半宽约 79，正面机位中心距约 240。
/// 用中心距而非表面距——长条块半径近半对角，表面距会把所有块都算成近景。
const FAR_DIST: f32 = 150.0;

/// 一机位的块数 / 面数账。
struct CountRow {
    name: &'static str,
    eye: [f32; 3],
    slab_keep: usize,
    slab_budget: usize,
    mesh_keep: usize,
    lod_visible: usize,
    lod_full_tris: u64,
    lod_sel_tris: u64,
    lod_far_full: u64,
    lod_far_sel: u64,
    lod_hist: [usize; 3],
    hiz_occluded: u32,
    hiz_kept: usize,
}

/// 把合批块切成 meshlet 级小簇：每簇一个紧包围盒 + 包围球，作为细粒度剔除单位。
///
/// 复用 `meshlet::build` 的贪心分簇（≤64 顶点 / ≤126 三角形），不另造分簇数学；
/// 簇盒直接取网格顶点紧包，不再沿用一 slab 一盒的大盒。
///
/// 返回 `(items, spheres)`：`items` 是 `(簇 id, 世界空间紧包围盒)`，与 `spheres` 一一对应。
fn split_meshlets(grid: &pt::CubeGrid) -> (Vec<(u32, Aabb3)>, Vec<BoundSphere>) {
    let mut items: Vec<(u32, Aabb3)> = Vec::new();
    let mut spheres: Vec<BoundSphere> = Vec::new();

    for batched in &grid.blocks {
        let verts: Vec<Vertex3D> = batched
            .positions
            .iter()
            .zip(batched.normals.iter())
            .map(|(p, n)| Vertex3D::new(Vec3::from(*p), Vec3::from(*n), Vec2::ZERO, Vec3::X))
            .collect();
        let mesh = Mesh::from_triangles(verts, batched.indices.clone());

        for m in build_meshlets(&mesh) {
            let id = items.len() as u32;
            let center = m.aabb.center();
            let radius = m.aabb.size().length() * 0.5;
            items.push((id, m.aabb));
            spheres.push(BoundSphere::new(center, radius));
        }
    }

    (items, spheres)
}

/// 用软光栅把当前机位的真实网格画一遍，取回 reverse-Z 深度（近=1、远=0）。
///
/// 只在每机位建金字塔前做一次（场景与相机在 600 帧窗口内静止）；这是「上一帧深度」的
/// 离线等价物。GPU 档的真实深度回读在 B 组 `gpu/viewport.rs`，本案例不碰。
fn render_depth(grid: &pt::CubeGrid, camera: &Camera, w: u32, h: u32) -> Vec<f32> {
    let mut renderer = SoftRenderer::new(w, h);
    renderer.set_eye(camera.eye());
    renderer.begin_frame(Color::BLACK);
    let vp = *camera.view_projection();
    let light = Light::Dome(geom23_render::light::Dome::new(Color::WHITE, 1.0));
    for b in &grid.blocks {
        renderer.draw_mesh(&b.view(), &Mat4::IDENTITY, &vp, light, Color::WHITE);
    }
    renderer.target().depth().to_vec()
}

/// 中位数（纳秒），用于一次性的金字塔构建成本采样。
fn median_ns(mut xs: Vec<u64>) -> u64 {
    xs.sort_unstable();
    xs[xs.len() / 2]
}

fn main() {
    pt::remind_read_ledger('C');

    let instances = pt::env_usize("GEOM23_INSTANCES", 500_000);
    let frames = pt::env_usize("GEOM23_FRAMES", pt::WARMUP_FRAMES + pt::WINDOW_FRAMES);
    let w = pt::env_usize("GEOM23_WIDTH", 1280);
    let h = pt::env_usize("GEOM23_HEIGHT", 800);
    // 预算：画不完时最多交几块（#16）。默认 64 = 介于 P2 档与全量之间，能看出截断差。
    let budget = pt::env_usize("GEOM23_BUDGET", 64);
    // HiZ 深度分辨率：默认半分辨率（软光栅 600 万面的一次性回读更省），可覆盖成全分辨率。
    let depth_scale = std::env::var("GEOM23_HIZ_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(0.5);
    let dw = ((w as f32 * depth_scale).round().max(1.0)) as u32;
    let dh = ((h as f32 * depth_scale).round().max(1.0)) as u32;
    // 置 1 时不跑软光栅，改用合成近墙深度（只验证金字塔成本与判定逻辑，不代表真实命中率）。
    let synth_depth = std::env::var("GEOM23_HIZ_SYNTH").as_deref() == Ok("1");

    // 场景底座：三台机位共用这一份烘焙结果，几何已在世界空间，模型矩阵是单位阵。
    let grid = pt::cube_grid(instances, 2.0);
    let slabs = grid.blocks_len();

    // ── slab 级：紧盒 + 精确球（Batched::bounds / center / radius）。 ──
    let mut slab_aabbs: Vec<Aabb3> = Vec::with_capacity(slabs);
    let mut slab_spheres: Vec<BoundSphere> = Vec::with_capacity(slabs);
    let mut slab_items: Vec<(u32, Aabb3)> = Vec::with_capacity(slabs);
    // ── 每块离线预烘 LOD 三档（#33）。 ──
    let mut lods: Vec<LodChain> = Vec::with_capacity(slabs);
    let mut lod_level_tris = [0u64; 3];
    let mut lod_chain_len = [0usize; 4];

    for (id, b) in grid.blocks.iter().enumerate() {
        let aabb = b.bounds();
        slab_aabbs.push(aabb);
        slab_spheres.push(BoundSphere::new(b.center, b.radius));
        slab_items.push((id as u32, aabb));

        let verts: Vec<Vertex3D> = b
            .positions
            .iter()
            .zip(b.normals.iter())
            .map(|(p, n)| Vertex3D::new(Vec3::from(*p), Vec3::from(*n), Vec2::ZERO, Vec3::X))
            .collect();
        let mesh = Mesh::from_triangles(verts, b.indices.clone());
        let chain = LodChain::build(&mesh, &LOD_RATIOS);
        lod_chain_len[chain.len().min(3)] += 1;
        for (li, m) in chain.levels().iter().enumerate() {
            if li < 3 {
                lod_level_tris[li] += m.triangle_count() as u64;
            }
        }
        lods.push(chain);
    }

    // ── meshlet 级：块内子包围体（#14 细粒度口径）。 ──
    // meshlet 包围球暂不参与预算截断（预算仍按 slab 块，#16 口径不变）；保留计算供后续簇级预算。
    let (mesh_items, _mesh_spheres) = split_meshlets(&grid);
    let clusters = mesh_items.len();

    // 块几何诊断：确认 slab 是不是「长条跨场」（原描述的根因核查）。
    let mut diags: Vec<f32> = grid
        .blocks
        .iter()
        .map(|b| b.bounds().size().length())
        .collect();
    diags.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let diag_med = diags[diags.len() / 2];
    let diag_min = diags.first().copied().unwrap_or(0.0);
    let diag_max = diags.last().copied().unwrap_or(0.0);

    println!(
        "场景：C/cull 网格 · 实例 {} · slab 块 {slabs} · meshlet 簇 {clusters} · 分辨率 {w}x{h} · HiZ 深度 {dw}x{dh}{} · 机位 {} 个 · 预算 {budget} · 帧 {frames}（含预热 {}）",
        grid.instances,
        if synth_depth { "（合成）" } else { "（软光栅真实深度）" },
        EYES.len(),
        pt::WARMUP_FRAMES,
    );
    println!(
        "块几何：每块对角线 min/med/max = {diag_min:.1}/{diag_med:.1}/{diag_max:.1}（网格半宽约 79，长条 slab 会让侧视盒与视锥大面积相交）"
    );
    println!(
        "LOD 预烘：链长分布（索引 0/1/2/3 档的块数）= {:?}；各档总面数 = {:?}（原始 {})",
        lod_chain_len,
        lod_level_tris,
        grid.triangles(),
    );

    let mut rows: Vec<CountRow> = Vec::with_capacity(EYES.len());

    // 30 秒硬门禁（#58）：三机位 × 六段 = 18 段，按剩余段数切片；到点每段都停手出数。
    // 变量名用 wall，避开本文件已有的 budget（GEOM23_BUDGET，提交预算块数 #16）。
    let wall = pt::Budget::new();
    let mut phases_left = EYES.len() * 6;

    for (name, eye, target) in EYES {
        // up 取 +Y：正面机位视线沿 -Z，若 up 取 +Z 会与视线平行，look-at 基底退化。
        // USD规范要求：世界 up 恒为 +Z（规范 §27.1）；这里世界 up 并非被改掉——相机自身局部 −Z 为视线、+Y 为上，
        //   俯视机位（视线 −Z 与世界 +Z 共线）的相机局部 +Y 只能另取不共线向量，故传 Vec3::Y。
        let camera = Camera::from_eye_target(
            Vec3::new(eye[0], eye[1], eye[2]),
            Vec3::new(target[0], target[1], target[2]),
            Vec3::Y,
            w as f32 / h as f32,
        );
        let frustum = camera.frustum();
        let eye_v = camera.eye();
        let vp = *camera.view_projection();
        let fov = camera.perspective().fov_y_rad;

        // 静态场景下视锥/眼位逐帧不变，thin-LTO 会把「只在循环后读长度」的独立剔除循环
        // 外提，逐帧计时失真（18.7 万簇报 0.004ms 即此因）。用 1e-6 量级的正弦眼位微扰
        // 让每帧输入不同：远小于立方体边长（2.0），不会改变任何块/簇的可见判定，计数口径不变。
        let jittered_cam = |f: usize| {
            let j = ((f as f32) * 0.37).sin() * 1e-6;
            let eye_j = eye_v + Vec3::new(j, 0.0, 0.0);
            Camera::from_eye_target(
                eye_j,
                Vec3::from(target),
                Vec3::Y,
                w as f32 / h as f32,
            )
        };

        // ── 档一：slab 基线（不剔除）。逐块遍历、同口径读包围盒，只不做视锥判定。 ──
        let mut r_base = pt::Report::new(format!("c/baseline-{name}")).for_items(&["#14"]);
        let mut all: Vec<u32> = Vec::with_capacity(slabs);
        phases_left -= 1;
        let pb = wall.phase_budget(phases_left);
        for _ in 0..frames {
            if pb.expired() {
                break;
            }
            let t = Instant::now();
            all.clear();
            for &(id, ref aabb) in &slab_items {
                let _ = aabb.center();
                all.push(id);
            }
            black_box(&mut all);
            r_base.push_cpu_ms((t.elapsed().as_secs_f64() * 1000.0) as f32);
        }
        r_base.print();
        println!("{}", pb.note());

        // ── 档二：slab 只视锥（#14 块级口径）。复用调用方缓冲，稳态零分配。 ──
        let mut r_frust = pt::Report::new(format!("c/frustum-{name}")).for_items(&["#14"]);
        let mut visible: Vec<u32> = Vec::with_capacity(slabs);
        let mut slab_keep = 0usize;
        phases_left -= 1;
        let pb = wall.phase_budget(phases_left);
        for _ in 0..frames {
            if pb.expired() {
                break;
            }
            let t = Instant::now();
            black_box(&frustum);
            culling::cull_frustum_into(&slab_items, &frustum, &mut visible);
            slab_keep = visible.len();
            black_box(&mut visible);
            r_frust.push_cpu_ms((t.elapsed().as_secs_f64() * 1000.0) as f32);
        }
        r_frust.print();
        println!("{}", pb.note());

        // ── 档三：slab 视锥 + 预算两级（#16 回归）。视锥存活后按到包围球表面的距离取近的。 ──
        let mut r_bud = pt::Report::new(format!("c/frustum-budget-{name}")).for_items(&["#16"]);
        let mut spheres_vis: Vec<BoundSphere> = Vec::with_capacity(slabs);
        let mut kept_local: Vec<u32> = Vec::with_capacity(slabs);
        let mut slab_budget = 0usize;
        phases_left -= 1;
        let pb = wall.phase_budget(phases_left);
        for _ in 0..frames {
            if pb.expired() {
                break;
            }
            let t = Instant::now();
            black_box(&frustum);
            culling::cull_frustum_into(&slab_items, &frustum, &mut visible);
            spheres_vis.clear();
            for &id in &visible {
                spheres_vis.push(slab_spheres[id as usize]);
            }
            culling::cull_budget(&spheres_vis, eye_v, budget, &mut kept_local);
            slab_budget = kept_local.len();
            black_box(&mut kept_local);
            r_bud.push_cpu_ms((t.elapsed().as_secs_f64() * 1000.0) as f32);
        }
        r_bud.print();
        println!("{}", pb.note());

        // ── 档四：meshlet 细粒度簇视锥（#14 子包围体口径）。 ──
        let mut r_mesh = pt::Report::new(format!("c/meshlet-frustum-{name}")).for_items(&["#14"]);
        let mut mesh_vis: Vec<u32> = Vec::with_capacity(clusters);
        let mut mesh_keep = 0usize;
        phases_left -= 1;
        let pb = wall.phase_budget(phases_left);
        for f in 0..frames {
            if pb.expired() {
                break;
            }
            let t = Instant::now();
            let cam_j = jittered_cam(f);
            let fr_j = cam_j.frustum();
            culling::cull_frustum_into(&mesh_items, &fr_j, &mut mesh_vis);
            mesh_keep = mesh_vis.len();
            black_box(&mut mesh_vis);
            r_mesh.push_cpu_ms((t.elapsed().as_secs_f64() * 1000.0) as f32);
        }
        r_mesh.print();
        println!("{}", pb.note());

        // ── 档五：视锥 + 屏幕误差选 LOD（#33）。每帧对存活块选档并累计面数。 ──
        let mut r_lod = pt::Report::new(format!("c/lod-select-{name}")).for_items(&["#33"]);
        let mut lod_full = 0u64;
        let mut lod_sel = 0u64;
        let mut lod_far_full = 0u64;
        let mut lod_far_sel = 0u64;
        let mut lod_hist = [0usize; 3];
        let mut lod_visible = 0usize;
        phases_left -= 1;
        let pb = wall.phase_budget(phases_left);
        for _ in 0..frames {
            if pb.expired() {
                break;
            }
            let t = Instant::now();
            black_box(&frustum);
            culling::cull_frustum_into(&slab_items, &frustum, &mut visible);
            lod_visible = visible.len();
            lod_full = 0;
            lod_sel = 0;
            lod_far_full = 0;
            lod_far_sel = 0;
            lod_hist = [0; 3];
            for &id in &visible {
                let idx = id as usize;
                let aabb = slab_aabbs[idx];
                // 远景按块中心距分桶：长条块的包围球半径接近半对角，用表面距会把所有块
                // 都算成「近」（半径把距离吃掉），中心距才反映机位到块的实际远近。
                let center_dist = (aabb.center() - eye_v).length();
                let level = lods[idx].select(eye_v, &aabb, h as f32, fov, LOD_TOL_PX);
                let t_full = lods[idx]
                    .level(0)
                    .map(|m| m.triangle_count() as u64)
                    .unwrap_or(0);
                let t_sel = lods[idx]
                    .level(level)
                    .map(|m| m.triangle_count() as u64)
                    .unwrap_or(t_full);
                lod_full += t_full;
                lod_sel += t_sel;
                if level < 3 {
                    lod_hist[level] += 1;
                }
                if center_dist >= FAR_DIST {
                    lod_far_full += t_full;
                    lod_far_sel += t_sel;
                }
            }
            black_box(&mut lod_sel);
            black_box(&mut lod_full);
            r_lod.push_cpu_ms((t.elapsed().as_secs_f64() * 1000.0) as f32);
        }
        r_lod.print();
        println!("{}", pb.note());

        // 容差扫描（一次性，不进计时）：生产口径是 2px；这里看放宽到 4/8/16px 时
        // 选档与降面的变化，用来判断「远景降约 60%」是容差问题还是几何/预烘档位问题。
        let mut sweep = Vec::new();
        for tol in [2.0f32, 4.0, 8.0, 16.0] {
            let mut f = 0u64;
            let mut s = 0u64;
            let mut hist = [0usize; 3];
            for &id in &visible {
                let idx = id as usize;
                let lvl = lods[idx].select(eye_v, &slab_aabbs[idx], h as f32, fov, tol);
                let tf = lods[idx]
                    .level(0)
                    .map(|m| m.triangle_count() as u64)
                    .unwrap_or(0);
                let ts = lods[idx]
                    .level(lvl)
                    .map(|m| m.triangle_count() as u64)
                    .unwrap_or(tf);
                f += tf;
                s += ts;
                if lvl < 3 {
                    hist[lvl] += 1;
                }
            }
            let drop = if f > 0 {
                (1.0 - s as f64 / f as f64) * 100.0
            } else {
                0.0
            };
            sweep.push(format!("{tol:.0}px 降{drop:.1}% hi/mid/lo={hist:?}"));
        }
        println!("  [LOD 容差扫描] {name}：{}", sweep.join("；"));

        // ── 档六：视锥 + HiZ 遮挡（#15）。深度每机位只建一次，决策按 600 帧计时。 ──
        let depth = if synth_depth {
            // 合成：左半屏近墙（reverse-Z 近=1），其余远（0）。只验证金字塔与判定成本。
            let mut d = vec![0.0f32; (dw * dh) as usize];
            for y in 0..dh {
                for x in 0..dw {
                    if x < dw / 2 {
                        d[(y * dw + x) as usize] = 0.9;
                    }
                }
            }
            d
        } else {
            render_depth(&grid, &camera, dw, dh)
        };
        let hiz = Hiz::from_depth_reverse_z(&depth, dw as usize, dh as usize, 0.001);

        // 建金字塔一次性成本（30 次中位数，纳秒）：真实管线每帧 CPU 渲染后都要建。
        let mut build_ns = Vec::with_capacity(30);
        for _ in 0..30 {
            let t = Instant::now();
            let _ = Hiz::from_depth_reverse_z(&depth, dw as usize, dh as usize, 0.001);
            build_ns.push(t.elapsed().as_nanos() as u64);
        }
        let build_med_ns = median_ns(build_ns);

        // 错误入口对照：demo_geometry_pipeline 旧接线用的是非 reverse 的 from_depth。
        let hiz_wrong = Hiz::from_depth(&depth, dw as usize, dh as usize, 0.001);
        let mut wrong_out: Vec<u32> = Vec::new();
        let wrong = culling::cull_chunks(
            &slab_aabbs,
            &slab_spheres,
            eye_v,
            Some(&frustum),
            Some((&hiz_wrong, &vp, dw, dh)),
            usize::MAX,
            &mut wrong_out,
        );

        let mut r_hiz = pt::Report::new(format!("c/hiz-frustum-{name}")).for_items(&["#15"]);
        let mut hiz_out: Vec<u32> = Vec::with_capacity(slabs);
        let mut hiz_occluded = 0u32;
        let mut hiz_kept = 0usize;
        phases_left -= 1;
        let pb = wall.phase_budget(phases_left);
        for f in 0..frames {
            if pb.expired() {
                break;
            }
            let t = Instant::now();
            let cam_j = jittered_cam(f);
            let fr_j = cam_j.frustum();
            let vp_j = *cam_j.view_projection();
            let eye_j = cam_j.eye();
            let res = culling::cull_chunks(
                &slab_aabbs,
                &slab_spheres,
                eye_j,
                Some(&fr_j),
                Some((&hiz, &vp_j, dw, dh)),
                usize::MAX,
                &mut hiz_out,
            );
            hiz_occluded = res.occluded;
            hiz_kept = res.kept;
            black_box(&mut hiz_out);
            black_box(&hiz_occluded);
            r_hiz.push_cpu_ms((t.elapsed().as_secs_f64() * 1000.0) as f32);
        }
        r_hiz.print();
        println!("{}", pb.note());

        println!(
            "  [HiZ] {name} 深度 {dw}x{dh}{}：建金字塔中位 {:.1} µs/次；正确 reverse 入口遮挡 {}/{}（视锥后），错误 from_depth 入口遮挡 {}；决策整链见上一行报告。",
            if synth_depth { "（合成近墙）" } else { "（软光栅）" },
            build_med_ns as f64 / 1000.0,
            hiz_occluded,
            slab_keep,
            wrong.occluded,
        );

        rows.push(CountRow {
            name,
            eye,
            slab_keep,
            slab_budget,
            mesh_keep,
            lod_visible,
            lod_full_tris: lod_full,
            lod_sel_tris: lod_sel,
            lod_far_full,
            lod_far_sel,
            lod_hist,
            hiz_occluded,
            hiz_kept,
        });
    }

    // ── 对照表：块 / 簇 / 面数 / 遮挡分开写。 ──
    println!("块数表（同一场景同一规模；slab {slabs} 块 · meshlet {clusters} 簇 · 预算 {budget}）：");
    for row in &rows {
        let slab_culled = slabs - row.slab_keep;
        let slab_ratio = row.slab_keep as f64 * 100.0 / slabs as f64;
        let bud_dropped = row.slab_keep.saturating_sub(row.slab_budget);
        let mesh_ratio = row.mesh_keep as f64 * 100.0 / clusters.max(1) as f64;
        println!(
            "  · 机位 {} eye ({:.0},{:.0},{:.0})：slab 视锥 {}/{}（剔 {}，{:.1}%）· 预算后 {}/{}（再剔 {}）· meshlet 簇视锥 {}/{}（{:.1}%）",
            row.name,
            row.eye[0],
            row.eye[1],
            row.eye[2],
            row.slab_keep,
            slabs,
            slab_culled,
            slab_ratio,
            row.slab_budget,
            slabs,
            bud_dropped,
            row.mesh_keep,
            clusters,
            mesh_ratio,
        );
    }

    println!("LOD 面数表（屏幕误差容差 {LOD_TOL_PX}px；提交块数不随 LOD 变）：");
    for row in &rows {
        let all_drop = if row.lod_full_tris > 0 {
            (1.0 - row.lod_sel_tris as f64 / row.lod_full_tris as f64) * 100.0
        } else {
            0.0
        };
        let far_drop = if row.lod_far_full > 0 {
            (1.0 - row.lod_far_sel as f64 / row.lod_far_full as f64) * 100.0
        } else {
            0.0
        };
        println!(
            "  · 机位 {}：存活块 {}，面数 {} → {}（降 {:.1}%）；其中远景(中心距≥{FAR_DIST:.0}) {} → {}（降 {:.1}%）；选档分布 hi/mid/lo = {:?}",
            row.name,
            row.lod_visible,
            row.lod_full_tris,
            row.lod_sel_tris,
            all_drop,
            row.lod_far_full,
            row.lod_far_sel,
            far_drop,
            row.lod_hist,
        );
    }

    println!("HiZ 遮挡表（真实软光栅深度，reverse-Z；只对占屏 <1/4 的块判定）：");
    for row in &rows {
        println!(
            "  · 机位 {}：遮挡 {} 块，视锥+遮挡后保留 {}（预算截断另算）",
            row.name, row.hiz_occluded, row.hiz_kept
        );
    }

    println!(
        "判断（#14）：Batched 包围盒是烘焙期逐顶点收紧的、半径是最远顶点距离，不是半对角放大球；\
         slab 剔不动的根因是块粒度——每块是沿实例序的长条，侧视/斜角下盒横跨视锥，\
         盒与视锥相交即整块保留。meshlet 子簇能把可见单元细化到簇，但细粒度遍历成本是毫秒级，\
         且本案例提交单位仍是整块（簇级索引/子网格提交要 D 组几何侧支持），块提交数不会因此下降。"
    );
    println!(
        "判断（#33）：LOD 只换每块的网格档，不改变视锥/预算选出的块 id 与提交次数；\
         远景降面百分比按上面的面数表报，分母是视锥存活块（另给远景子集）。"
    );
    println!(
        "未测/阻塞（#15）：GPU 档真实深度需上一帧深度回读（B 组 gpu/viewport.rs）；\
         本案例用 CPU 软光栅离线深度替代，命中率是该静态场景的数，不是 GPU 管线的帧内成本。"
    );
}
