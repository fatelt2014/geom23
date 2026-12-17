// USD 符合性待核：未过契约 §21 三闸
//! B 组（提交与能力）的测试案例：提交次数账 + 每帧常量字节账 + 间接绘制前后对照。
//!
//! 对应条目：#5（静态合批）、#6（实例化加间接绘制）、#7、#8、#9–#13、#19（脏区增量上传）、#28。
//! 本案例只出 CPU 侧「提交准备 + 实例通道真写」与「上载字节」两项；GPU 侧的 draw call 耗时与
//! 光栅填充要窗口档，没窗口就写清未测。
//!
//! 跑法：
//! ```text
//! cargo run -p geom23-demo-performancetest --bin pt-b-submit --release
//! $env:GEOM23_INSTANCES=500000   # 实例数，默认 500000
//! $env:GEOM23_FRAMES=660         # 总帧数（含预热 60），默认 660
//! $env:GEOM23_WIDTH=1280
//! $env:GEOM23_HEIGHT=800
//! ```
//!
//! 口径：§7.1（600 帧窗口 / 丢前 60 帧 / 中位 / p99 最近秩 / 卡顿 = 中位 2 倍）；
//! CPU 成本 = 逻辑 + 提交准备 + 实例通道真写，不含等屏。两档同一场景、同一分辨率，只差提交路径。

use geom23_3d::geom::batch::BatchKey;
use geom23_core::math::{Color, Mat4};
use geom23_demo_performancetest as pt;
use geom23_render::indirect::Batch as IndirectBatch;
use geom23_render::pipeline::{SceneItem, SurfaceParams};
use std::mem::size_of;
use std::time::Instant;

fn main() {
    pt::remind_read_ledger('B');

    let instances = pt::env_usize("GEOM23_INSTANCES", 500_000);
    let frames = pt::env_usize("GEOM23_FRAMES", pt::WARMUP_FRAMES + pt::WINDOW_FRAMES);
    let w = pt::env_usize("GEOM23_WIDTH", 1280);
    let h = pt::env_usize("GEOM23_HEIGHT", 800);
    // 30 秒硬门禁（#58）：默认 30 s 到点即收尾出数（快照档），GEOM23_PT_DEADLINE_S=0 才跑满 frames。
    let budget = pt::Budget::new();

    // ── 一、造场景：合批块就是提交单位，块数 = 逐块路径的提交次数 ──
    let mut grid = pt::cube_grid(instances, 2.0);
    let blocks = grid.blocks_len();
    let verts = grid.vertices();
    let tris = grid.triangles();
    let geo_bytes = grid.bytes();
    let index_total: u64 = grid.blocks.iter().map(|b| b.indices.len() as u64).sum();

    // 真实布局字节：矩阵取 `Mat4` 的类型尺寸，桶键取 `BatchKey` 的类型尺寸，不手填常数。
    let matrix_bytes = size_of::<Mat4>() as u64;
    let key_bytes = size_of::<BatchKey>() as u64;
    let per_instance = matrix_bytes + key_bytes;
    let per_instance_us = per_instance as usize;
    let inst_channel_bytes = grid.instances as u64 * per_instance;
    let block_key_bytes = blocks as u64 * key_bytes;

    println!(
        "提交账：实例 {} · 块 {blocks}（每块 {} 实例）· 逐块直接绘制 {blocks} 次（一块一交）· 间接绘制 1 次（命令流一次执行）· 几何上载 {geo_bytes} B（{:.1} MB，一次性）",
        grid.instances,
        pt::CUBES_PER_BLOCK,
        geo_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "几何账（一次性上载，按 Batched 真实布局）：位置 + 法线 {verts} 顶点 × 24 B · 索引 {index_total} × 4 B · 合计 {geo_bytes} B · 面 {tris}",
    );
    println!(
        "常量账（每帧）：逐实例矩阵 {matrix_bytes} B（Mat4）+ 桶键 {key_bytes} B（BatchKey）= {per_instance} B · 实例通道 {inst_channel_bytes} B（{:.1} MB）· 块键合计 {block_key_bytes} B · 合批复用后矩阵与键不逐帧重推（#19 稳态目标 0 B/帧）",
        inst_channel_bytes as f64 / (1024.0 * 1024.0)
    );

    // #8：GLES 现状是逐实例 6 个 uniform 槽位写 + 1 次 draw（ES2 客户端数组）。
    // 计数公式与 gpu::gles::scene::SceneProgram::draw 循环里的真实自增同源；
    // 本案例无 GL 上下文，给的是同口径的 CPU 侧模型数，真机调用计数由窗口档取。
    let gles_calls = geom23_gpu::gles::scene::submit_calls(grid.instances);
    println!(
        "GLES 逐实例提交账（#8 现状）：{} 实例 × 6 uniform 槽位 + 1 draw = {} 次 uniform 写 / {} 次 draw（每帧）；UBO/VAO 未激活，卡点见输出行 #8。",
        grid.instances, gles_calls.uniform_calls, gles_calls.draw_calls
    );

    // 单位阵分量序列（16 f32 = 64 B），直接档每帧把它真写进 staging 缓冲。
    let ident = Mat4::IDENTITY;
    let mut mat_bytes = [0u8; size_of::<Mat4>()];
    let mut k = 0;
    for row in ident.cols.iter() {
        for &v in row.iter() {
            mat_bytes[k..k + 4].copy_from_slice(&v.to_le_bytes());
            k += 1;
        }
    }

    // ── 二、档一：逐块直接绘制（现状路径）──────────────────────────────
    // 每帧真做两件事：① 把逐实例通道（矩阵 64 B + 桶键 4 B）整段写进复用的 staging 缓冲
    // （500000 × 68 B = 34 MB，值真落缓冲，抽样回读进校验和防编译器消掉写入）；
    // ② 逐块构造提交记录（一块一条 `SceneItem`）。这就是现状「一次一块、一块一次 draw」
    // 在提交侧的成本；光栅填充归窗口档，本案例不碰像素缓冲。
    let mut staging: Vec<u8> = vec![0u8; grid.instances * per_instance_us];
    let mut ck_d: u64 = 0;
    let mut r_direct = pt::Report::new(format!(
        "b/submit-direct · 实例 {} · 块 {blocks} · 分辨率 {w}x{h}",
        grid.instances
    ))
    .for_items(&["#6", "#19"]);
    let pb = budget.phase_budget(3);

    for _ in 0..frames {
        if pb.expired() {
            break;
        }
        let t = Instant::now();
        for i in 0..grid.instances {
            let off = i * per_instance_us;
            // 矩阵 64 B 真写到 staging（目的缓冲逐实例不同，写入不可省）。
            staging[off..off + 64].copy_from_slice(&mat_bytes);
            let key = BatchKey::new(i as u32);
            staging[off + 64..off + 68].copy_from_slice(&key.0.to_le_bytes());
            // 抽样回读：真从缓冲读回字节，累加进校验和，防整段写入被优化掉。
            ck_d = ck_d
                .wrapping_add(staging[off] as u64)
                .wrapping_add(key.0 as u64);
        }
        // 逐块遍历：一块一条提交记录（视图借用库内数组、单位模型、默认材质）。
        let mut descs: Vec<SceneItem<'_>> = Vec::with_capacity(blocks);
        for b in &grid.blocks {
            descs.push(SceneItem {
                mesh: b.view(),
                model: Mat4::IDENTITY,
                selected: false,
                surface: SurfaceParams::default(),
            });
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        r_direct.push_cpu_ms(ms as f32);
        if descs.len() != blocks {
            unreachable!("场景为空：先查 GEOM23_INSTANCES");
        }
    }
    r_direct.print();
    println!("{}", pb.note());

    // ── 三、档二：间接绘制 / 合批复用路径 ──────────────────────────────
    // 实例表一块一条（借用块数组，不复制几何）；命令流由库内 `IndirectBatch` 离线建一次，
    // 跨帧复用——帧内只做一次 resolve/派发，不重写实例通道（合批复用，稳态 0 B/帧）。
    let items: Vec<SceneItem<'_>> = grid
        .blocks
        .iter()
        .map(|b| SceneItem {
            mesh: b.view(),
            model: Mat4::IDENTITY,
            selected: false,
            surface: SurfaceParams::default(),
        })
        .collect();
    let bases: Vec<Color> = vec![Color::WHITE; items.len()];
    let batch = IndirectBatch::from_scene(&items, &bases);
    let cmd_count = batch.commands.len();
    let cmd_bytes = batch.bytes().len() as u64;

    let mut ck_i: u64 = 0;
    let mut r_indirect = pt::Report::new(format!(
        "b/submit-indirect · 实例 {} · 块 {blocks} · 命令 {cmd_count} 条 · 分辨率 {w}x{h}",
        grid.instances
    ))
    .for_items(&["#6", "#19"]);
    let pb = budget.phase_budget(2);

    for _ in 0..frames {
        if pb.expired() {
            break;
        }
        let t = Instant::now();
        let mut submitted = 0usize;
        for i in 0..batch.commands.len() {
            let Some((item, base, cmd)) = batch.resolve(i) else {
                continue;
            };
            if cmd.index_count == 0 {
                continue;
            }
            // 命令的 first_index / index_count 就是本次提交的 draw 参数；抽样回读进校验和。
            ck_i = ck_i.wrapping_add(cmd.index_count as u64);
            let _ = (item.mesh, item.model, base, cmd.first_index, cmd.index_count);
            submitted += 1;
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        r_indirect.push_cpu_ms(ms as f32);
        if submitted != cmd_count {
            unreachable!("命令流与实例表对不上");
        }
    }
    r_indirect.print();
    println!("{}", pb.note());

    println!(
        "真写账：直接档每帧真写 {inst_channel_bytes} B（{} 实例 × {per_instance} B，staging 缓冲复用）· 间接档每帧真写 0 B（命令流复用，实例通道不重推，#19 稳态 0 B/帧）",
        grid.instances
    );
    println!(
        "间接命令流：{cmd_count} 条 × {} B/条 = {cmd_bytes} B（一次性进 INDIRECT 缓冲，复用跨帧）",
        size_of::<geom23_render::indirect::DrawCommand>()
    );
    println!("校验和（抽样回读，防写入被消）：直接 {ck_d} · 间接 {ck_i}");

    // ── 四、#19 分块版本增量上传：真实块内容哈希 + 版本账 ──────────────
    // 与 render::gpu::viewport 的 ChunkUploadLedger 是同一份实现（不是另写公式）：
    // 首帧/块长度变化 = 全量；稳态几何不变 = 0；单块内容变 = 只传该块区间。
    use geom23_render::gpu::viewport::{
        chunk_content_hash, ChunkSpan, ChunkUploadDecision, ChunkUploadLedger,
    };
    let build_spans = |g: &pt::CubeGrid| -> Vec<ChunkSpan> {
        let mut vertex_start = 0u32;
        let mut index_start = 0u32;
        g.blocks
            .iter()
            .map(|b| {
                let vertex_count = b.positions.len() as u32;
                let index_count = b.indices.len() as u32;
                let span = ChunkSpan {
                    vertex_start,
                    vertex_count,
                    index_start,
                    index_count,
                    hash: chunk_content_hash(&b.positions, &b.normals, &b.indices),
                };
                vertex_start += vertex_count;
                index_start += index_count;
                span
            })
            .collect()
    };

    let mut spans = build_spans(&grid);
    let mut ledger = ChunkUploadLedger::new();
    let first = ledger.observe(&spans);
    let (full_vertex, full_index) = match first {
        ChunkUploadDecision::Full {
            vertex_bytes,
            index_bytes,
        } => (vertex_bytes, index_bytes),
        other => panic!("首帧应为 Full，实际 {other:?}"),
    };
    let full_bytes = full_vertex + full_index;

    // 稳态：600 帧几何不变，版本账每帧 Unchanged（计划上传 0 B）；计时版本比对本身。
    let mut steady_bytes = 0u64;
    let mut r_chunk = pt::Report::new(format!(
        "b/chunk-steady · 块 {blocks} · 稳态几何不变 · 分辨率 {w}x{h}",
    ))
    .for_items(&["#19"]);
    let pb = budget.phase_budget(1);
    for _ in 0..frames {
        if pb.expired() {
            break;
        }
        let t = Instant::now();
        let decision = ledger.observe(&spans);
        r_chunk.push_cpu_ms((t.elapsed().as_secs_f64() * 1000.0) as f32);
        steady_bytes += match decision {
            ChunkUploadDecision::Full {
                vertex_bytes,
                index_bytes,
            } => vertex_bytes + index_bytes,
            ChunkUploadDecision::Partial(ranges) => {
                ranges.iter().map(|r| r.bytes()).sum::<u64>()
            }
            ChunkUploadDecision::Unchanged => 0,
        };
    }
    r_chunk.print();
    println!("{}", pb.note());

    // 单块内容变更（改一个坐标），顶点/索引长度不变：只该块进 Partial。
    grid.blocks[0].positions[0][0] += 1.0;
    spans = build_spans(&grid);
    let dirty = ledger.observe(&spans);
    let (dirty_bytes, dirty_chunks) = match dirty {
        ChunkUploadDecision::Partial(ranges) => (
            ranges.iter().map(|r| r.bytes()).sum::<u64>(),
            ranges.len(),
        ),
        other => panic!("单块变更应为 Partial，实际 {other:?}"),
    };

    // 布局变更（块 1 增加一个顶点 + 三个索引）：后续偏移平移，回退 Full。
    grid.blocks[1].positions.push([0.0, 0.0, 0.0]);
    grid.blocks[1].normals.push([0.0, 0.0, 1.0]);
    let new_vertex = grid.blocks[1].positions.len() as u32 - 1;
    grid.blocks[1]
        .indices
        .extend_from_slice(&[new_vertex, new_vertex, new_vertex]);
    spans = build_spans(&grid);
    let layout = ledger.observe(&spans);
    let layout_bytes = match layout {
        ChunkUploadDecision::Full {
            vertex_bytes,
            index_bytes,
        } => vertex_bytes + index_bytes,
        other => panic!("块长度变化应为 Full，实际 {other:?}"),
    };

    println!(
        "分块上传账（#19，{blocks} 个真实块）：首帧全量 {full_bytes} B（顶点 {full_vertex} + 索引 {full_index}）；\
         稳态 {frames} 帧版本比对累计计划上传 {steady_bytes} B（每帧 0）；\
         单块内容变更仅 {dirty_bytes} B / {dirty_chunks} 块（其余 {} 块跳过）；\
         块长度变化回退全量 {layout_bytes} B。",
        blocks - dirty_chunks,
    );

    println!(
        "未测：真实 draw call 驱动耗时与 GPU 上载字节要窗口档（`geom23-demo-geometry-pipeline` 跑 perf 场景）；\
         本案例给的是同一场景两条提交路径的 CPU 侧准备成本，光栅填充与 GPU 档数字由窗口档出。"
    );
}
