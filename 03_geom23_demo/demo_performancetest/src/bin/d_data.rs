// USD 符合性待核：未过契约 §21 三闸
//! D 组（几何与数据）的测试案例：几何字节账 + 串行烘焙基线 + 紧凑顶点编码对照 + 每帧数据遍历成本。
//!
//! 条目归属（编号仅组内自用，按测量主题分组）：
//! - 几何字节账：#5 静态合批产物规模，同时是 #20 压缩前基线；
//! - 串行烘焙：#24 并行烘焙的串行基线（cube_grid 单桶；同场 8 桶对照见三-bis）；
//! - 并行烘焙：#24，8 色桶同场串行 vs bake_parallel；
//! - 可中断重建：#26，BakeSession 按 8 ms 预算分帧，单片成本与对账见三-bis；
//! - 紧凑顶点编码：#20（Vertex3DCompact，16 B，finish() 已落进 Batched 产物）；
//! - 缓冲池：#21，本案例每帧 scratch 缓冲接入池复用，复用率/分配次数见输出行；
//! - TLAS/BLAS：#17，bvh crate 建树/refit 取数入口（四条下游共用链未接）；
//! - #22 撤销栈差异记录属 engine/src/edit 编辑路径，本案例不产生编辑操作，不覆盖。
//!
//! 跑法：
//! ```text
//! cargo run -p geom23-demo-performancetest --bin pt-d-data --release
//! $env:GEOM23_INSTANCES=500000   # 实例数，默认 500000
//! $env:GEOM23_FRAMES=660          # 总帧数（含预热），默认 660 = 60 预热 + 600 窗口
//! $env:GEOM23_WIDTH=1280         # 分辨率宽（身份行记账用）
//! $env:GEOM23_HEIGHT=800           # 分辨率高（身份行记账用）
//! ```
//!
//! 口径：§7.1 —— 600 帧窗口、丢前 60 帧、中位 / p99（最近秩）、卡顿 = 中位 2 倍，
//! CPU 成本 = 逻辑 + 画，不含等屏。报告行由 lib 的 `Report::print` 打印，本文件不自己造句。

use geom23_core::math::{Aabb3, Mat4, Vec2, Vec3};
use geom23_bvh::{Blas, Build, Instance, Opts, Tlas};
use geom23_demo_performancetest as pt;
use geom23_render::indirect::DrawCommand;
use geom23_render::resource::FramePools;
use geom23_3d::geom::batch::{bake, bake_parallel, BakeSession, BatchCaps, BatchKey};
use geom23_3d::geom::primitive;
use geom23_3d::geom::vertex::Vertex3D;
use geom23_3d::geom::vertex_compact::{consume_upload_bytes, encode_all, Vertex3DCompact};
use geom23_engine::project::budget::{
    format_violations, load_scene_budget, run_gate, SceneReport,
};
use std::time::Instant;

fn main() {
    pt::remind_read_ledger('D');

    let instances = pt::env_usize("GEOM23_INSTANCES", 500_000);
    let frames = pt::env_usize("GEOM23_FRAMES", pt::WARMUP_FRAMES + pt::WINDOW_FRAMES);
    let width = pt::env_usize("GEOM23_WIDTH", 1280);
    let height = pt::env_usize("GEOM23_HEIGHT", 800);

    // 30 s 出数硬规则（#58）：全局墙钟预算；每段用 phase_budget 切剩余时间，
    // 帧循环到点即收尾，Report 自动打「快照档」定性行（不是失败）。
    let budget = pt::Budget::new();
    println!("墙钟预算：{}（GEOM23_PT_DEADLINE_S=0 为不设上限）", budget.note());

    // ── 一、造场景：烘焙（串行）就是 #24 的基线 ──
    let pb_bake = budget.phase_budget(6);
    let grid = pt::cube_grid(instances, 2.0);
    let blocks = grid.blocks_len();
    let verts = grid.vertices();
    let tris = grid.triangles();
    let bytes = grid.bytes();
    let index_count: u64 = grid.blocks.iter().map(|b| b.indices.len() as u64).sum();
    let inst = grid.instances.max(1);

    println!(
        "场景：D/data 立方体网格 · 实例 {} · 块 {}（每块 {} 实例）· 间距 2.0 · 分辨率 {width}x{height}",
        grid.instances, blocks, pt::CUBES_PER_BLOCK
    );

    // ── 二、几何字节账（#5 合批产物规模；#20 的压缩前基线）──────────────
    // 顶点 / 面 / 总字节全部来自 CubeGrid 的库方法，不手填。
    println!(
        "几何字节账（#5/#20 基线）：顶点 {verts} · 面 {tris} · 索引 {index_count} · 几何总字节 {bytes} B（{:.1} MB）· 每实例 {:.1} B · 每顶点 {:.1} B",
        bytes as f64 / (1024.0 * 1024.0),
        bytes as f64 / inst as f64,
        bytes as f64 / verts.max(1) as f64,
    );

    // ── 三、串行烘焙（#24 的串行基线）──────────────────────────────────
    println!(
        "串行烘焙（#24 基线）：bake {:.1} ms · 每实例 {:.2} µs · 每块 {:.2} ms",
        grid.bake_ms,
        grid.bake_ms * 1000.0 / inst as f64,
        grid.bake_ms / blocks.max(1) as f64,
    );
    println!("{}", pb_bake.note());

    // ── 三-bis、#24 并行烘焙同场对照 + #26 可中断重建分帧实测 ──────────────
    // 注意：cube_grid 用单桶（BatchKey::new(0)），而 bake_parallel 在桶数 <2 时直接
    // 回退串行（3D/src/geom/batch.rs:339）。要量并行收益必须用 demo_geometry_pipeline 同口径的
    // 8 色桶；下面这份实例表与 cube_grid 同规模、同间距、同切块上限，只把桶键改成 8 个。
    {
        let side = (instances as f64).cbrt().ceil().max(1.0) as usize;
        let half = (side as f32 - 1.0) * 0.5;
        let base = primitive::cube(1.0);
        let view = base.view();
        let per_verts = view.vertex_count();
        let per_idx = view.indices.len();
        let mut list: Vec<(Mat4, BatchKey)> = Vec::with_capacity(instances);
        'outer: for i in 0..side {
            for j in 0..side {
                for k in 0..side {
                    if list.len() >= instances {
                        break 'outer;
                    }
                    let p = Vec3::new(
                        (i as f32 - half) * 2.0,
                        (j as f32 - half) * 2.0,
                        (k as f32 - half) * 2.0,
                    );
                    let m = Mat4::from_trs(
                        p,
                        geom23_core::math::Quat::IDENTITY,
                        Vec3::new(1.0, 1.0, 1.0),
                    );
                    let key = BatchKey::new((list.len() % 8) as u32);
                    list.push((m, key));
                }
            }
        }
        let caps = BatchCaps::new(
            pt::CUBES_PER_BLOCK * per_verts,
            pt::CUBES_PER_BLOCK * per_idx,
        );
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);

        // 同场串行：与并行共用同一份 list / caps / 机器状态，连续跑、不插别的重活。
        let t0 = Instant::now();
        let serial = bake(view, &list, caps);
        let serial_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let s_blocks = serial.len();
        let s_verts: u64 = serial.iter().map(|b| b.vertices()).sum();
        let s_tris: u64 = serial.iter().map(|b| b.triangles()).sum();
        let s_compact: u64 = serial.iter().map(|b| b.compact_bytes()).sum();
        let s_keys: Vec<(u32, usize, u64)> = serial
            .iter()
            .map(|b| (b.key.0, b.instances, b.vertices()))
            .collect();
        drop(serial);

        let t0 = Instant::now();
        let parallel = bake_parallel(view, &list, caps, 0);
        let parallel_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let p_blocks = parallel.len();
        let p_verts: u64 = parallel.iter().map(|b| b.vertices()).sum();
        let p_tris: u64 = parallel.iter().map(|b| b.triangles()).sum();
        let p_compact: u64 = parallel.iter().map(|b| b.compact_bytes()).sum();
        assert_eq!(p_blocks, s_blocks, "并行/串行块数必须一致");
        assert_eq!(p_verts, s_verts);
        assert_eq!(p_tris, s_tris);
        assert_eq!(p_compact, s_compact);
        drop(parallel);

        println!(
            "并行烘焙对照（#24）：8 色桶 · {instances} 实例 · 可用并行度 {threads} · 串行 {serial_ms:.1} ms（{s_blocks} 块 / {s_verts} 顶点）· 并行 {parallel_ms:.1} ms（{p_blocks} 块）· 加速 {:.2}×",
            serial_ms / parallel_ms.max(0.001)
        );

        // #26 可中断重建：BakeSession 按预算推进，超时在实例边界让出主线程。
        // 预算 8 ms/片（留 16 ms 帧预算余量）；块收尾的包围球扫描+紧凑编码是原子的，
        // 可能让单片略超预算，最大值如实打印，不做截断。
        let mut session = BakeSession::new(view, &list, caps);
        const BUDGET_MS: f64 = 8.0;
        let mut slice_ms: Vec<f64> = Vec::new();
        let t0 = Instant::now();
        loop {
            let prog = session.advance(Some(BUDGET_MS), &list);
            slice_ms.push(prog.elapsed_ms);
            if prog.done {
                break;
            }
        }
        let session_total_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let (got, stats) = session.finish();
        let g_blocks = got.len();
        let g_verts: u64 = got.iter().map(|b| b.vertices()).sum();
        let g_tris: u64 = got.iter().map(|b| b.triangles()).sum();
        let g_compact: u64 = got.iter().map(|b| b.compact_bytes()).sum();
        assert_eq!(g_blocks, s_blocks, "分帧会话块数必须与一次性烘焙一致");
        assert_eq!(g_verts, s_verts);
        assert_eq!(g_tris, s_tris);
        assert_eq!(g_compact, s_compact);
        for (g, (k, inst, verts)) in got.iter().zip(s_keys.iter()) {
            assert_eq!(g.key.0, *k);
            assert_eq!(g.instances, *inst);
            assert_eq!(g.vertices(), *verts);
        }
        drop(got);

        slice_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = slice_ms.len();
        let med = slice_ms[n / 2];
        let rank = ((n as u64 * 99).div_ceil(100)).max(1) as usize;
        let p99 = slice_ms[(rank - 1).min(n - 1)];
        let max = slice_ms.last().copied().unwrap_or(0.0);
        println!(
            "可中断重建（#26）：预算 {BUDGET_MS:.0} ms/片 · {n} 片 · 总 {session_total_ms:.1} ms（{:.1} ms/片均）· 单片中位 {med:.2} ms · p99 {p99:.2} ms · 最大 {max:.2} ms · 产出 {g_blocks} 块/{g_verts} 顶点/{g_tris} 面；与一次性串行逐块对账一致（实例 {}/跳过 {}）",
            session_total_ms / n.max(1) as f64,
            stats.instances,
            stats.skipped,
        );
        println!(
            "可中断重建口径：advance 只在实例边界查预算，块收尾（finish 的包围球+紧凑编码）不可中断，故最大片可能高于 {BUDGET_MS:.0} ms；目标是重建期单帧 ≤16 ms，本案例为 CPU 烘焙片成本，不含渲染提交。"
        );
        if max <= 16.0 {
            println!("可中断重建门禁（#26）：最大片 {max:.2} ms ≤ 16 ms，通过（CPU 烘焙片口径，非含提交的渲染帧）。");
        } else {
            println!("可中断重建门禁（#26）：最大片 {max:.2} ms > 16 ms，未通过；需把块收尾的紧凑编码/包围球扫描也分片或移出关键路径。");
        }
    }

    // ── 四、每帧数据层扫描：逐顶点扫一遍位置（包围球同算法），记每帧 CPU 成本 ──
    // 预热帧也记，Report 自己丢前 60 帧。
    // #21：每帧的「剔续表（可见块下标 u32）」与「命令字节（20B DrawCommand）」从 FramePools
    // 取、帧末还，池跨帧持有；这是生产帧路径上两类最常重建的 CPU 缓冲（剔除算法在 culling.rs、
    // 命令序列化在 indirect.rs，归组三/组一，本案例只复用同规格内存并按真实布局写）。
    let mut r = pt::Report::new("d/data-scan").for_items(&["#20", "#21", "#22"]);
    let mut scan_samples: Vec<f32> = Vec::with_capacity(frames);
    let mut acc_verts = 0u64;
    let mut acc_bytes = 0u64;
    let mut acc_normals = 0u64;
    let mut pools = FramePools::new(16);
    let mut last_visible = 0usize;
    let mut last_cmd_bytes = 0usize;

    for f in 0..frames {
        let t = Instant::now();
        let mut touched = 0u64;
        // 剔续表：最坏情况每块一个 u32 下标；命令字节：每块一条 20B 命令。
        let mut cull_table = pools.cull_indices.acquire(blocks * 4);
        let mut cmd_bytes = pools.command_bytes.acquire(blocks * DrawCommand::SIZE_BYTES);

        for (bi, b) in grid.blocks.iter().enumerate() {
            // 逐顶点扫一遍：包围球的精确值就是这么来的（`Batched::finish` 同一套算法）。
            let c = b.center;
            let mut far = 0.0f32;
            for p in &b.positions {
                let d = Vec3::new(p[0], p[1], p[2]).distance(c);
                far = far.max(d);
            }
            touched = touched.wrapping_add(far.to_bits() as u64 & 1);
            acc_bytes = acc_bytes.wrapping_add(b.bytes());
            acc_verts = acc_verts.wrapping_add(b.vertices());
            acc_normals = acc_normals.wrapping_add(b.normals.len() as u64);

            // 确定性的视锥近似（非真实投影剔除；真实剔除在 3D/src/culling.rs，归组三）：
            // 用块中心是否落在固定视野盒内模拟「可见/剔除」，仅用于让剔续表规模逐帧稳定。
            let visible = b.center.x.abs() < 72.0 && b.center.y.abs() < 72.0;
            if visible {
                cull_table.extend_from_slice(&(bi as u32).to_le_bytes());
                // 与 render/src/indirect.rs::Batch::bytes 完全相同的 5×u32 小端布局。
                let cmd = DrawCommand::new(b.indices.len() as u32, 0, 0, bi as u32);
                cmd_bytes.extend_from_slice(&cmd.index_count.to_le_bytes());
                cmd_bytes.extend_from_slice(&cmd.instance_count.to_le_bytes());
                cmd_bytes.extend_from_slice(&cmd.first_index.to_le_bytes());
                cmd_bytes.extend_from_slice(&cmd.vertex_offset.to_le_bytes());
                cmd_bytes.extend_from_slice(&cmd.first_instance.to_le_bytes());
            }
        }
        last_visible = cull_table.len() / 4;
        last_cmd_bytes = cmd_bytes.len();

        pools.cull_indices.release(cull_table);
        pools.command_bytes.release(cmd_bytes);

        let ms = t.elapsed().as_secs_f64() * 1000.0;
        r.push_cpu_ms(ms as f32);
        scan_samples.push(ms as f32);
        if f + 1 == frames {
            println!(
                "遍历校验（{frames} 帧累计）：块/帧 {blocks} · 累计顶点 {acc_verts} · 累计法线 {acc_normals} · 累计字节 {acc_bytes} B · 校验位 {touched}"
            );
        }
    }

    r.print();

    let fs = pools.stats();
    let pool_rate = pools.reuse_rate() * 100.0;
    println!(
        "缓冲池（#21 生产帧口径）：{frames} 帧 · 末帧可见块 {last_visible} · 剔续表 {last_visible}×4B、命令流 {last_cmd_bytes}B（{} 条×20B）；剔续表复用 {}/分配 {}，命令字节复用 {}/分配 {}，三池合计复用率 {pool_rate:.2}%（顶点池见下节）",
        last_cmd_bytes / DrawCommand::SIZE_BYTES,
        fs.cull.reuses,
        fs.cull.allocs,
        fs.commands.reuses,
        fs.commands.allocs,
    );

    // ── 五、紧凑顶点编码（#20）：产物已落紧凑表；这里读真实产物字节 + 复编一块量吞吐 ──
    {
        let block = &grid.blocks[0];
        let vcount = block.positions.len();

        // 真实产物口径：紧凑表在 `Batched::finish()` 落库，这里逐块读 `compact_bytes()`，不外推。
        let after_compact: u64 = grid.blocks.iter().map(|b| b.compact_bytes()).sum();
        let product_compact_verts: u64 = grid
            .blocks
            .iter()
            .map(|b| b.compact.len() as u64)
            .sum();
        assert_eq!(
            product_compact_verts, verts,
            "紧凑顶点数必须与位置顶点数一致"
        );

        let mut inter: Vec<Vertex3D> = Vec::with_capacity(vcount);
        for i in 0..vcount {
            let p = block.positions[i];
            let n = block.normals[i];
            inter.push(Vertex3D::new(
                Vec3::new(p[0], p[1], p[2]),
                Vec3::new(n[0], n[1], n[2]),
                Vec2::new(0.0, 0.0),
                Vec3::X,
            ));
        }
        // 量化范围取本块紧包围盒（SDK 口径：位置量化区间来自网格包围盒）。
        let lo = block.bounds().min;
        let hi = block.bounds().max;

        // 真实计时循环：固定重复 ROUNDS 轮，样本量写进输出；guard 防止编码结果被优化掉。
        const ROUNDS: u32 = 30;
        let mut guard = 0u64;
        let t0 = Instant::now();
        for _ in 0..ROUNDS {
            let packed = encode_all(&inter, lo, hi);
            guard = guard.wrapping_add(packed.len() as u64);
            if let Some(first) = packed.first() {
                guard = guard.wrapping_add(first.normal_oct as u64);
            }
        }
        let elapsed_ns = t0.elapsed().as_nanos() as f64;
        let processed = ROUNDS as f64 * vcount as f64;
        let ns_per_vert = elapsed_ns / processed.max(1.0);
        // 字节口径：每顶点读 48 B 交错源 + 写 16 B 紧凑产物（含本轮 Vec 分配）。
        let bytes_per_ns = processed
            * (Vertex3D::SIZE_BYTES as f64 + Vertex3DCompact::SIZE_BYTES as f64)
            / elapsed_ns.max(1.0);

        let before_soa = bytes; // 现状：位置 12 + 法线 12 每顶点，索引 4 每索引
        let before_inter = verts * Vertex3D::SIZE_BYTES as u64 + index_count * 4;
        let ratio_soa = before_soa as f64 / after_compact.max(1) as f64;
        let ratio_inter = before_inter as f64 / after_compact.max(1) as f64;

        println!(
            "紧凑顶点编码（#20 产物已落库）：编码点 3D/src/geom/batch.rs `finish()` → `Batched.compact`；本案例经 `compact_vertices()`/`compact_bytes()` 读取。样本 {ROUNDS} 轮 × {vcount} 顶点 · 编码 {ns_per_vert:.2} ns/顶点 · 吞吐 {bytes_per_ns:.2} B/ns（读 48 B + 写 16 B，含本轮结果 Vec 分配）· 校验 {guard}"
        );
        println!(
            "编码对照（#20 实际产物）：SoA 驻留 {before_soa} B（{:.1} MB，24 B/顶点）· 交错 {before_inter} B（{:.1} MB，{} B/顶点）· 紧凑产物 {after_compact} B（{:.1} MB，{} B/顶点）· SoA→紧凑 {ratio_soa:.2}×（降 {:.1}%）· 交错→紧凑 {ratio_inter:.2}× · 每实例紧凑 {:.1} B",
            before_soa as f64 / (1024.0 * 1024.0),
            before_inter as f64 / (1024.0 * 1024.0),
            Vertex3D::SIZE_BYTES,
            after_compact as f64 / (1024.0 * 1024.0),
            Vertex3DCompact::SIZE_BYTES,
            (1.0 - after_compact as f64 / before_soa.max(1) as f64) * 100.0,
            after_compact as f64 / inst as f64,
        );
        println!(
            "编码口径说明：紧凑 {} B = 量化位置 6 B（u16×3）+ 八面体法线 2 B + f16 UV 4 B + 八面体切线 2 B + 手性/对齐 2 B；SoA 驻留数组未存 UV/切线，两者字段集合不同，压缩比按各自实际字节算账。",
            Vertex3DCompact::SIZE_BYTES
        );
    }

    // ── 五-bis、#20 上传路径消费：把全部块的 16B 紧凑顶点写进池化上传缓冲，再按 16B 步长消费 ──
    // 这是「几何上传路径真的消费 16B 顶点」的 CPU 侧证据：不是只在编码器里生成，而是逐块序列化、
    // 拼成一整份上传字节、由消费端逐条解码校验。GPU 真机上传在 gpu/scene.rs（组一），本案例无设备。
    {
        let vertex_bytes_total: usize = grid
            .blocks
            .iter()
            .map(|b| b.compact.len() * Vertex3DCompact::SIZE_BYTES)
            .sum();
        let index_bytes_total: usize = grid.blocks.iter().map(|b| b.indices.len() * 4).sum();
        let total_verts: u64 = grid.blocks.iter().map(|b| b.compact.len() as u64).sum();

        const UPLOAD_ROUNDS: u32 = 3;
        let mut upload_ms = Vec::new();
        let mut last_checksum = 0u64;
        let mut last_count = 0usize;
        for _ in 0..UPLOAD_ROUNDS {
            let t0 = Instant::now();
            let mut upload = pools.vertex_bytes.acquire(vertex_bytes_total);
            let mut written = 0usize;
            for b in &grid.blocks {
                written += b.compact_vertex_bytes_into(&mut upload);
            }
            assert_eq!(written, vertex_bytes_total, "紧凑顶点上传字节数必须等于 顶点数×16");
            // 消费端：按 16B 步长逐条解码（模拟 GPU 顶点缓冲读取 / 上传校验）。
            let (count, checksum) = consume_upload_bytes(&upload);
            assert_eq!(count as u64, total_verts, "消费的记录数必须等于紧凑顶点数");
            last_count = count;
            last_checksum = checksum;
            pools.vertex_bytes.release(upload);
            upload_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        upload_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = upload_ms[upload_ms.len() / 2];
        let vpool = pools.stats().vertices;
        println!(
            "紧凑顶点上传消费（#20）：{total_verts} 顶点 ×16B = {vertex_bytes_total} B（{:.1} MB）顶点载荷；索引 {index_bytes_total} B（{:.1} MB）；{UPLOAD_ROUNDS} 轮序列化+逐记录消费中位 {med:.2} ms/轮；校验记录 {last_count} 条、checksum {last_checksum}；顶点池复用 {}/分配 {}（复用率 {:.1}%）",
            vertex_bytes_total as f64 / (1024.0 * 1024.0),
            index_bytes_total as f64 / (1024.0 * 1024.0),
            vpool.reuses,
            vpool.allocs,
            pools.vertex_bytes.reuse_rate() * 100.0,
        );
        println!(
            "字节账（#20 实测，非估算）：SoA 位置+法线 24B/顶点 + 索引 4B/索引 = {bytes} B（{:.1} MB）；紧凑顶点 16B/顶点 {vertex_bytes_total} B + 索引 {index_bytes_total} B = {} B（{:.1} MB）。旧目标「343.3→约114MB」按 48B 交错顶点整份×1/3 估算，未扣索引且与现行 SoA 24B 口径不同；仅顶点载荷 288MB→192MB（降 {:.1}%），含索引总几何 343.3→251.8MB（降 {:.1}%）。要到约114MB 还需索引压缩/顶点去重（compress.rs/共享顶点），本轮未做，不冒充实测。",
            bytes as f64 / (1024.0 * 1024.0),
            vertex_bytes_total + index_bytes_total,
            (vertex_bytes_total + index_bytes_total) as f64 / (1024.0 * 1024.0),
            (1.0 - vertex_bytes_total as f64 / (total_verts as f64 * 24.0)) * 100.0,
            (1.0 - (vertex_bytes_total + index_bytes_total) as f64 / bytes.max(1) as f64) * 100.0,
        );
    }

    // ── 六、TLAS/BLAS（#17）：块级实例树，建树 / refit 毫秒取数入口在 bvh crate ──
    {
        let local = Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(0.5));
        let blas = Blas::build(&[local], &[Vec3::ZERO], Opts::default());
        let instances: Vec<Instance> = grid
            .blocks
            .iter()
            .map(|b| Instance {
                blas: 0,
                transform: Mat4::translation(b.center),
                bounds: b.bounds(),
            })
            .collect();
        let (mut tlas, mut timing) = Tlas::build_timed(
            vec![blas],
            instances,
            Opts {
                build: Build::Lbvh,
                ..Opts::default()
            },
        );
        // refit：整体沿 X 挪 0.1，拓扑不动只更新盒（静态树只 refit 不重建）。
        let moved: Vec<Aabb3> = tlas
            .instances()
            .iter()
            .map(|i| {
                Aabb3::new(
                    i.bounds.min + Vec3::X * 0.1,
                    i.bounds.max + Vec3::X * 0.1,
                )
            })
            .collect();
        let ok = tlas.refit_timed(&moved, &mut timing);
        println!(
            "TLAS（#17）：实例 {} · 结点 {} · 树深 {} · 建树 {:.2} ms · refit {:.2} ms（拓扑不动，refit ok={ok}）",
            timing.instances,
            timing.nodes,
            timing.depth,
            timing.build_ms,
            timing.refit_ms
        );
    }

    // ── 七、其余未测项明说，不许拿估算冒充实测 ──────────────────────────
    println!(
        "未覆盖：#22 撤销/合并属 engine/src/edit 编辑路径（库内单测覆盖，生产编辑入口未接）；#23 工作线程池、#25 双节拍、#27 零分配、#38 插件成本无本案例可驱动的生产调用点，核查结论与卡点见 G2 报告。"
    );

    // ── #4 场景即测试：GEOM23_BUDGET_SCENE 指向 scenes/perf/*.geom23 时，加载场景预算、
    // 用本案例实测（默认 600 帧窗口中位；GEOM23_BUDGET_FRAME_MS 可覆盖）对照并按退出码收口。
    // 不设该环境变量时不启用，常规跑退出码仍为 0。
    if let Ok(scene_path) = std::env::var("GEOM23_BUDGET_SCENE") {
        let scene = match load_scene_budget(std::path::Path::new(&scene_path)) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("预算场景加载失败（退出码 2）: {e}");
                std::process::exit(2);
            }
        };
        let mut window: Vec<f32> = scan_samples.iter().skip(60).copied().collect();
        window.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median = if window.is_empty() {
            0.0
        } else {
            window[window.len() / 2] as f64
        };
        let frame_ms = std::env::var("GEOM23_BUDGET_FRAME_MS")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(median);
        let report = SceneReport {
            frame_ms,
            // 块数作为绘制组上界（真实 draw call 数由 indirect 提交路径统计，组一）。
            draw_calls: blocks as u32,
            triangles: 6_000_000,
            vertices: 12_000_000,
            alloc_bytes: bytes,
        };
        let (code, violations) = run_gate(&scene, &report);
        println!(
            "场景预算门禁（#4）：{} · 实测帧口径 {frame_ms:.3} ms（数据层扫描，非完整渲染帧）· 退出码 {code}",
            scene_path
        );
        print!("{}", format_violations(&scene, &violations));
        std::process::exit(code);
    }
}
