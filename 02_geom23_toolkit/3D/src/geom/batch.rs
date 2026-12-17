// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**静态合批**——把「同一份基础网格 + 一堆实例变换 + 一个分桶键」烘成若干份可直接提交的
//!   大网格（SoA：位置数组 / 法线数组 / 索引数组），每份带精确包围球。
//! 参数和返回：`bake(base: MeshView, instances: &[(Mat4, BatchKey)], caps: BatchCaps) -> Vec<Batched>`；
//!   `bake_into(..) -> BakeStats` 版复用外部 `Vec`。`Batched` 给 `view()` / `triangles()` /
//!   `vertices()` / `bytes()` / `bounds()` / `center` / `radius`。
//! 一般用法：先按「这份网格要跟谁一起画」定桶键（基色 / 材质槽 / 图集页），凑够一桶再合批；
//!   合批产物是**静态**的——烘进去的实例不能单独移动（要动单个就上实例化渲染）。
//! 用在案例：`03_geom23_demo/demo_geometry_pipeline`（50 万个立方体 → 244 块，按 8 个色桶切）

use std::collections::BTreeMap;

use geom23_core::math::{Aabb3, Mat4, Vec2, Vec3};
use geom23_render::soft::MeshView;

use super::vertex::Vertex3D;
use super::vertex_compact::{encode_all, Vertex3DCompact};

// 上面两条导入在 `finish()` 落紧凑顶点表时使用（#20），不再是死导入。

/// 分桶键：合成什么样的实例才进同一份合批。
///
/// 为什么是 `u32` 而不是 `Color` / 材质引用：合批层不该认识材质系统（`material` 模块在它之上），
/// 桶键只需要**可比、可排序、可由调用方映射回自己的东西**。案例里它就是调色板下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BatchKey(pub u32);

impl BatchKey {
    pub const fn new(key: u32) -> Self {
        Self(key)
    }
}

impl From<u32> for BatchKey {
    fn from(key: u32) -> Self {
        Self(key)
    }
}

/// 一份合批的上限：顶点数 / 索引数。超了就切下一份，**不丢几何**。
///
/// 上限的意义不在显存，而在**相位与剔除的粒度**：一份合批是最小提交单位，
/// 只能整份画或整份不画。块太大 ⇒ 剔除切不细、动画没层次；块太小 ⇒ 绘制调用数上去。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchCaps {
    pub max_vertices: usize,
    pub max_indices: usize,
}

impl BatchCaps {
    pub const fn new(max_vertices: usize, max_indices: usize) -> Self {
        Self {
            max_vertices,
            max_indices,
        }
    }

    /// 不设上限：全部实例进同一份（适合「只有一件东西」或由调用方自己分组的情形）。
    pub const fn unlimited() -> Self {
        Self {
            max_vertices: usize::MAX,
            max_indices: usize::MAX,
        }
    }

    /// 再加一个「顶点 `vertices` / 索引 `indices`」的实例会不会超。
    fn fits(&self, vertices: usize, indices: usize, add_vertices: usize, add_indices: usize) -> bool {
        vertices.saturating_add(add_vertices) <= self.max_vertices
            && indices.saturating_add(add_indices) <= self.max_indices
    }
}

impl Default for BatchCaps {
    fn default() -> Self {
        Self::unlimited()
    }
}

/// 一份合批：SoA 顶点 + 索引 + 桶键 + 包围球。
///
/// 为什么存 SoA（`Vec<[f32;3]>` ×2）而不是 [`Mesh`](super::mesh::Mesh)（交错的 48 字节顶点）：
/// 五十万实例就是千万级顶点，交错布局在 CPU 侧白占一倍内存（切线 / UV 这些合批用不上的字段），
/// 而渲染侧要的本来就是「位置数组 + 法线数组」（`MeshView` 就是这三条切片）。
#[derive(Clone, Debug)]
pub struct Batched {
    pub key: BatchKey,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// 烘进来几个实例（面板对账用：块内实例数 × 基础网格面数 = 本块面数）。
    pub instances: usize,
    /// 包围球中心（世界空间，取包围盒中心）。
    pub center: Vec3,
    /// 包围球半径（世界空间，**精确值**：到中心最远的那个顶点）。
    pub radius: f32,
    bounds: Aabb3,
    /// 紧凑顶点表（16 B/顶点，#20 GPU 上传口径）；`finish()` 按本块紧包围盒量化编码。
    pub compact: Vec<Vertex3DCompact>,
}

impl Batched {
    fn new(key: BatchKey) -> Self {
        Self {
            key,
            positions: Vec::new(),
            normals: Vec::new(),
            indices: Vec::new(),
            instances: 0,
            center: Vec3::ZERO,
            radius: 0.0,
            bounds: Aabb3::EMPTY,
            compact: Vec::new(),
        }
    }

    /// 渲染侧借用：三条切片，零拷贝。
    pub fn view(&self) -> MeshView<'_> {
        MeshView::new(&self.positions, &self.normals, &self.indices)
    }

    pub fn triangles(&self) -> u64 {
        self.indices.len() as u64 / 3
    }

    pub fn vertices(&self) -> u64 {
        self.positions.len() as u64
    }

    /// 近似字节数（位置 12 + 法线 12 每顶点，索引 4 每索引）。
    pub fn bytes(&self) -> u64 {
        self.vertices() * 24 + self.indices.len() as u64 * 4
    }

    /// 紧凑顶点表（16 B/顶点，#20）；消费方是 GPU 上传路径，遍历/剔除仍走 `positions`/`normals`。
    pub fn compact_vertices(&self) -> &[Vertex3DCompact] {
        &self.compact
    }

    /// 紧凑格式字节：16 B/顶点 + 4 B/索引（GPU 上传口径，#20）。
    pub fn compact_bytes(&self) -> u64 {
        self.compact.len() as u64 * Vertex3DCompact::SIZE_BYTES as u64
            + self.indices.len() as u64 * 4
    }

    /// 把紧凑顶点（16 B/条）按小端写进调用方的上传字节缓冲（#20 上传路径）。
    ///
    /// 调用方用 [`geom23_render::resource::FramePools::vertex_bytes`] 复用这块内存，
    /// 帧末归还；本方法不分配新 `Vec`，只追加。返回写入字节数。
    pub fn compact_vertex_bytes_into(&self, out: &mut Vec<u8>) -> usize {
        let before = out.len();
        for c in &self.compact {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.len() - before
    }

    /// 把 u32 索引按小端写进调用方的索引上传缓冲（4 B/条）。
    pub fn index_bytes_into(&self, out: &mut Vec<u8>) -> usize {
        let before = out.len();
        for i in &self.indices {
            out.extend_from_slice(&i.to_le_bytes());
        }
        out.len() - before
    }

    /// 世界空间包围盒（烘进来所有顶点的紧包围盒）。
    pub fn bounds(&self) -> Aabb3 {
        self.bounds
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// 收尾：包围盒 → 中心；再扫一遍顶点取最远距离当半径。
    ///
    /// 半径**不**用包围盒半对角：半对角会把细长块放大成球（保守但剔除就形同虚设），
    /// 而这里多扫一遍顶点的代价是合批期一次性的，剔除期每次都要用它。
    fn finish(&mut self) {
        if self.positions.is_empty() {
            self.center = Vec3::ZERO;
            self.radius = 0.0;
            self.compact.clear();
            return;
        }
        self.center = self.bounds.center();
        let mut far = 0.0f32;
        for p in &self.positions {
            let d = Vec3::new(p[0], p[1], p[2]).distance(self.center);
            far = far.max(d);
        }
        self.radius = far;

        // #20：烘焙产物同时落一份紧凑顶点表（16 B/顶点），供 GPU 上传路径直接消费；
        // 位置量化区间取本块紧包围盒，法线走八面体编码。UV/切线合批用不上，按缺省值编码。
        let verts: Vec<Vertex3D> = self
            .positions
            .iter()
            .zip(&self.normals)
            .map(|(p, n)| {
                Vertex3D::new(Vec3::from(*p), Vec3::from(*n), Vec2::ZERO, Vec3::X)
            })
            .collect();
        self.compact = encode_all(&verts, self.bounds.min, self.bounds.max);
    }
}

/// 合批统计：调用方对账用（实例数一个不能少，面数一个不能多）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BakeStats {
    /// 实际烘进去的实例数。
    pub instances: usize,
    /// 被跳过的实例数（矩阵含 `NaN` / `inf`：烘进去只会污染整块的包围球）。
    pub skipped: usize,
    /// 产出的块数。
    pub batches: usize,
    pub vertices: u64,
    pub triangles: u64,
}

/// 把实例烘成合批网格。
///
/// 输入：
/// - `base`：基础网格（`Mesh::view()` 或任何三条切片），**会被原样复制 `instances.len()` 次**；
/// - `instances`：`(模型矩阵, 桶键)`；矩阵可以含旋转与（非剪切）缩放；
/// - `caps`：单块上限，超了就切下一块，**不丢实例**。
///
/// 输出顺序：桶键升序（`BatchKey` 有序，结果可复现），同桶内按实例输入顺序。
///
/// 法线按矩阵的 3×3 部分变换后归一化；**非等比缩放 + 剪切**会让法线失真，
/// 那种情形调用方该自己传「已修正法线」的矩阵（本函数不做逆转置，省一遍矩阵求逆）。
pub fn bake(base: MeshView<'_>, instances: &[(Mat4, BatchKey)], caps: BatchCaps) -> Vec<Batched> {
    let mut out = Vec::new();
    bake_into(base, instances, caps, &mut out);
    out
}

/// 同 [`bake`]，但复用调用方给的 `out`（稳态零分配）。
pub fn bake_into(
    base: MeshView<'_>,
    instances: &[(Mat4, BatchKey)],
    caps: BatchCaps,
    out: &mut Vec<Batched>,
) -> BakeStats {
    out.clear();
    let mut stats = BakeStats::default();
    let base_verts = base.vertex_count();
    let base_indices = base.indices.len() - base.indices.len() % 3;
    if base_verts == 0 || base_indices == 0 || instances.is_empty() {
        return stats;
    }

    // 先分组：桶键升序 ⇒ 输出顺序与实例输入顺序无关，可复现。
    let mut groups: BTreeMap<BatchKey, Vec<usize>> = BTreeMap::new();
    for (i, &(model, key)) in instances.iter().enumerate() {
        if !matrix_is_finite(&model) {
            stats.skipped += 1;
            continue;
        }
        groups.entry(key).or_default().push(i);
    }

    for (key, members) in groups {
        let mut cur = Batched::new(key);
        cur.positions.reserve(base_verts * members.len().min(4096));
        cur.normals.reserve(base_verts * members.len().min(4096));
        cur.indices.reserve(base_indices * members.len().min(4096));
        for &i in &members {
            let model = instances[i].0;
            // 装不下就封块：**一个实例绝不被拆开**（拆了索引就要跨块重映射，得不偿失）。
            if !cur.positions.is_empty() && !caps.fits(cur.positions.len(), cur.indices.len(), base_verts, base_indices) {
                let mut done = std::mem::replace(&mut cur, Batched::new(key));
                done.finish();
                stats.vertices += done.vertices();
                stats.triangles += done.triangles();
                out.push(done);
            }
            push_instance(&mut cur, base, &model, base_indices);
            cur.instances += 1;
            stats.instances += 1;
        }
        if !cur.positions.is_empty() {
            let mut done = cur;
            done.finish();
            stats.vertices += done.vertices();
            stats.triangles += done.triangles();
            out.push(done);
        }
    }
    stats.batches = out.len();
    stats
}

/// 烘一个桶：成员下标按输入顺序进块，超 caps 切块，返回该桶的全部合批。
fn bake_group(
    base: MeshView<'_>,
    key: BatchKey,
    members: &[usize],
    instances: &[(Mat4, BatchKey)],
    caps: BatchCaps,
) -> Vec<Batched> {
    let mut out: Vec<Batched> = Vec::new();
    let base_verts = base.vertex_count();
    let base_indices = base.indices.len() - base.indices.len() % 3;
    if base_verts == 0 || base_indices == 0 || members.is_empty() {
        return out;
    }
    let mut cur = Batched::new(key);
    cur.positions.reserve(base_verts * members.len().min(4096));
    cur.normals.reserve(base_verts * members.len().min(4096));
    cur.indices.reserve(base_indices * members.len().min(4096));
    for &i in members {
        let model = instances[i].0;
        if !cur.positions.is_empty()
            && !caps.fits(cur.positions.len(), cur.indices.len(), base_verts, base_indices)
        {
            let mut done = std::mem::replace(&mut cur, Batched::new(key));
            done.finish();
            out.push(done);
        }
        push_instance(&mut cur, base, &model, base_indices);
        cur.instances += 1;
    }
    if !cur.positions.is_empty() {
        cur.finish();
        out.push(cur);
    }
    out
}

/// 并行烘焙（#24）：桶与桶之间并行（`std::thread::scope`），桶内仍按输入顺序；主线程只按桶键
/// 顺序合并各桶产物。实例一个不拆、一桶不丢，结果与 [`bake`] 逐块一致。
///
/// `threads` 为 0 按硬件并行度；桶数少于线程数时多余的桶不起线程。
pub fn bake_parallel(
    base: MeshView<'_>,
    instances: &[(Mat4, BatchKey)],
    caps: BatchCaps,
    threads: usize,
) -> Vec<Batched> {
    let base_verts = base.vertex_count();
    let base_indices = base.indices.len() - base.indices.len() % 3;
    if base_verts == 0 || base_indices == 0 || instances.is_empty() {
        return Vec::new();
    }

    let mut groups: BTreeMap<BatchKey, Vec<usize>> = BTreeMap::new();
    for (i, &(model, key)) in instances.iter().enumerate() {
        if !matrix_is_finite(&model) {
            continue;
        }
        groups.entry(key).or_default().push(i);
    }

    let want = if threads == 0 {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
    } else {
        threads
    }
    .max(1);
    if groups.len() < 2 || want < 2 {
        return bake(base, instances, caps);
    }

    // 每桶一份产物；闭包只写自己的 Vec，桶间无共享可变状态。
    let mut results: Vec<(BatchKey, Vec<Batched>)> = Vec::with_capacity(groups.len());
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(groups.len());
        for (key, members) in groups {
            let base = base;
            let instances = &instances;
            handles.push(scope.spawn(move || {
                let baked = bake_group(base, key, &members, instances, caps);
                (key, baked)
            }));
        }
        for handle in handles {
            // `join` 返回 `Result`：桶内烘焙是纯函数，panic 只能是 bug，直接把它抬上来
            // （吞掉会让产物少桶却看起来「成功」，比崩更难查）。
            results.push(handle.join().expect("合批线程 panic"));
        }
    });
    // 合并回桶键升序（`results` 来自完成顺序，必须重排保证可复现）。
    results.sort_by_key(|(k, _)| *k);
    let mut out = Vec::new();
    for (_, baked) in results {
        out.extend(baked);
    }
    out
}

/// 可中断烘焙会话（#26）：重建按预算分帧推进，每次 [`advance`](BakeSession::advance) 只做
/// 到预算用完就让出主线程，下一轮接着烘；拓扑 / 输入不变时结果与一次性 [`bake`] 一致。
pub struct BakeSession<'a> {
    base: MeshView<'a>,
    caps: BatchCaps,
    /// 桶键升序的成员表（分组在 `new` 一次做完，分帧阶段不再碰 BTreeMap）。
    groups: Vec<(BatchKey, Vec<usize>)>,
    /// 当前桶下标与成员游标。
    group: usize,
    member: usize,
    current: Option<Batched>,
    out: Vec<Batched>,
    instances_baked: usize,
    skipped: usize,
}

/// 一次 `advance` 的进度读数（面板 / 分帧调度用）。
///
/// 不带 `Eq`：`elapsed_ms` 是 `f64`，浮点没有全序（`NaN`），derive `Eq` 编不过。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BakeProgress {
    /// 是否全部烘完。
    pub done: bool,
    /// 本轮已烘实例累计数。
    pub instances_baked: usize,
    /// 已产出块数。
    pub batches: usize,
    /// 本轮耗时毫秒（预算对照用）。
    pub elapsed_ms: f64,
}

impl<'a> BakeSession<'a> {
    /// 开一个会话：先分组（廉价的下标归集），几何一个都还没烘。
    pub fn new(base: MeshView<'a>, instances: &[(Mat4, BatchKey)], caps: BatchCaps) -> Self {
        let mut groups: BTreeMap<BatchKey, Vec<usize>> = BTreeMap::new();
        let mut skipped = 0;
        for (i, &(model, key)) in instances.iter().enumerate() {
            if !matrix_is_finite(&model) {
                skipped += 1;
                continue;
            }
            groups.entry(key).or_default().push(i);
        }
        let groups: Vec<(BatchKey, Vec<usize>)> = groups.into_iter().collect();
        Self {
            base,
            caps,
            groups,
            group: 0,
            member: 0,
            current: None,
            out: Vec::new(),
            instances_baked: 0,
            skipped,
        }
    }

    /// 推进烘焙：`budget` 为 `Some(ms)` 时做完一个实例就核对预算，超时立即返回（让出主线程）；
    /// `None` 表示一次性烘完。返回本轮进度。
    pub fn advance(&mut self, budget: Option<f64>, instances: &[(Mat4, BatchKey)]) -> BakeProgress {
        let start = std::time::Instant::now();
        let base_verts = self.base.vertex_count();
        let base_indices = self.base.indices.len() - self.base.indices.len() % 3;
        let budget_ms = budget.unwrap_or(f64::INFINITY);

        while self.group < self.groups.len() {
            let (key, members) = &self.groups[self.group];
            if self.member >= members.len() {
                if let Some(mut done) = self.current.take() {
                    done.finish();
                    self.out.push(done);
                }
                self.group += 1;
                self.member = 0;
                continue;
            }
            if self.current.is_none() {
                self.current = Some(Batched::new(*key));
            }
            let cur = self.current.as_mut().unwrap();
            let i = members[self.member];
            let model = instances[i].0;
            if !cur.positions.is_empty()
                && !self.caps.fits(cur.positions.len(), cur.indices.len(), base_verts, base_indices)
            {
                let mut done = std::mem::replace(cur, Batched::new(*key));
                done.finish();
                self.out.push(done);
            }
            push_instance(cur, self.base, &model, base_indices);
            cur.instances += 1;
            self.member += 1;
            self.instances_baked += 1;

            if start.elapsed().as_secs_f64() * 1000.0 >= budget_ms {
                break;
            }
        }

        let done = self.group >= self.groups.len();
        BakeProgress {
            done,
            instances_baked: self.instances_baked,
            batches: self.out.len(),
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        }
    }

    /// 收尾：交出全部合批与统计。会话不再复用。
    pub fn finish(mut self) -> (Vec<Batched>, BakeStats) {
        if let Some(mut done) = self.current.take() {
            done.finish();
            self.out.push(done);
        }
        let stats = BakeStats {
            instances: self.instances_baked,
            skipped: self.skipped,
            batches: self.out.len(),
            vertices: self.out.iter().map(|b| b.vertices()).sum(),
            triangles: self.out.iter().map(|b| b.triangles()).sum(),
        };
        (self.out, stats)
    }
}

/// 把一个实例追加进块：顶点全部按矩阵变换，索引整体平移到本块的新顶点基址。
fn push_instance(chunk: &mut Batched, base: MeshView<'_>, model: &Mat4, base_indices: usize) {
    let vertex_base = chunk.positions.len() as u32;
    for i in 0..base.vertex_count() {
        let p = Vec3::new(
            base.positions[i][0],
            base.positions[i][1],
            base.positions[i][2],
        );
        let world = model.transform_point3(p);
        chunk.bounds.expand(world);
        chunk.positions.push(world.to_array());

        // 法线走方向变换（不吃平移），再归一化；零法线保持零（不伪造 +Z，免得假装朝向）。
        let n = Vec3::new(
            base.normals[i][0],
            base.normals[i][1],
            base.normals[i][2],
        );
        let world_n = model.transform_dir3(n);
        chunk
            .normals
            .push(world_n.try_normalized().unwrap_or(world_n).to_array());
    }
    for &idx in &base.indices[..base_indices] {
        chunk.indices.push(vertex_base + idx);
    }
}

/// 矩阵能不能烘：`WRITE` 里的 12 个数都得是有限值（`NaN` 顶点会污染整块包围球，
/// 让剔除把这一块永远当成「巨大物体」）。
fn matrix_is_finite(m: &Mat4) -> bool {
    m.cols.iter().flatten().all(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::primitive::cube;

    fn unit_cube() -> crate::geom::mesh::Mesh {
        cube(1.0)
    }

    /// 实例一个不能少：100 个立方体烘完，面数与顶点数必须是 100 份基础网格的和。
    #[test]
    fn every_instance_lands_in_exactly_one_batch() {
        let base = unit_cube();
        let instances: Vec<(Mat4, BatchKey)> = (0..100)
            .map(|i| {
                (
                    Mat4::translation(Vec3::new(i as f32 * 3.0, 0.0, 0.0)),
                    BatchKey::new(0),
                )
            })
            .collect();
        let batches = bake(base.view(), &instances, BatchCaps::unlimited());
        assert_eq!(batches.len(), 1, "不设上限就该只产出一块");
        let tris: u64 = batches.iter().map(|b| b.triangles()).sum();
        let verts: u64 = batches.iter().map(|b| b.vertices()).sum();
        assert_eq!(tris, base.triangle_count() as u64 * 100);
        assert_eq!(verts, base.vertices().len() as u64 * 100);
        assert_eq!(batches[0].instances, 100);
    }

    /// 上限真的会切块，且**每块都没超上限**、没有一个实例被拆成两半。
    #[test]
    fn caps_split_without_tearing_instances() {
        let base = unit_cube();
        let per_verts = base.vertices().len();
        let per_idx = base.indices().len();
        let instances: Vec<(Mat4, BatchKey)> = (0..50)
            .map(|i| (Mat4::translation(Vec3::new(0.0, i as f32, 0.0)), BatchKey::new(9)))
            .collect();
        // 每块只装得下 7 个实例。
        let caps = BatchCaps::new(per_verts * 7, per_idx * 7);
        let batches = bake(base.view(), &instances, caps);
        assert_eq!(batches.len(), 8, "50 / 7 → 8 块");
        for b in &batches {
            assert!(b.positions.len() <= per_verts * 7, "块超了顶点上限");
            assert!(b.indices.len() <= per_idx * 7, "块超了索引上限");
            assert_eq!(b.indices.len() % per_idx, 0, "实例被拆开了");
            assert_eq!(b.normals.len(), b.positions.len());
        }
        let total: usize = batches.iter().map(|b| b.instances).sum();
        assert_eq!(total, 50);
    }

    /// 单实例就超上限时也得留下（宁可超，绝不丢几何）。
    #[test]
    fn oversized_single_instance_is_kept() {
        let base = unit_cube();
        let instances = vec![(Mat4::translation(Vec3::new(1.0, 2.0, 3.0)), BatchKey::new(0))];
        let caps = BatchCaps::new(1, 1);
        let batches = bake(base.view(), &instances, caps);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].instances, 1);
        assert_eq!(batches[0].triangles(), base.triangle_count() as u64);
    }

    /// 桶键决定分组，且输出按桶键升序（可复现，与实例输入顺序无关）。
    #[test]
    fn keys_group_and_come_out_sorted() {
        let base = unit_cube();
        let instances = vec![
            (Mat4::translation(Vec3::X), BatchKey::new(2)),
            (Mat4::translation(Vec3::Y), BatchKey::new(0)),
            (Mat4::translation(Vec3::Z), BatchKey::new(2)),
        ];
        let batches = bake(base.view(), &instances, BatchCaps::unlimited());
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].key, BatchKey::new(0));
        assert_eq!(batches[1].key, BatchKey::new(2));
        assert_eq!(batches[1].instances, 2);
    }

    /// 包围球必须真的包住所有顶点（半径偏小 ⇒ 剔除会提前剔掉可见物体）。
    #[test]
    fn sphere_contains_every_vertex() {
        let base = unit_cube();
        let instances: Vec<(Mat4, BatchKey)> = (0..40)
            .map(|i| {
                // 撒成一大片：包围球不会退化成小点。
                (
                    Mat4::translation(Vec3::new(i as f32 * 2.0 - 40.0, (i % 5) as f32, 0.0)),
                    BatchKey::new(0),
                )
            })
            .collect();
        let batches = bake(base.view(), &instances, BatchCaps::unlimited());
        let b = &batches[0];
        for p in &b.positions {
            let d = Vec3::new(p[0], p[1], p[2]).distance(b.center);
            assert!(d <= b.radius + 1e-3, "顶点在包围球外：{d} > {}", b.radius);
        }
        assert!(b.radius > 1.0, "40 个实例摊开 80 m，半径不该这么小");
    }

    /// 同一批输入烘两遍必须逐字节一致（截图对账、种子可复现都依赖它）。
    #[test]
    fn bake_is_deterministic() {
        let base = unit_cube();
        let instances: Vec<(Mat4, BatchKey)> = (0..32)
            .map(|i| {
                (
                    Mat4::translation(Vec3::new(i as f32, 0.5, -1.0)),
                    BatchKey::new((i % 3) as u32),
                )
            })
            .collect();
        let a = bake(base.view(), &instances, BatchCaps::unlimited());
        let b = bake(base.view(), &instances, BatchCaps::unlimited());
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert_eq!(x.positions, y.positions);
            assert_eq!(x.indices, y.indices);
            assert_eq!(x.key, y.key);
        }
    }

    /// `NaN` 矩阵的实例被跳过并计数：宁可少一件，也不能让整块包围球变成「无穷大」。
    #[test]
    fn non_finite_matrices_are_skipped_and_counted() {
        let base = unit_cube();
        let mut bad = Mat4::translation(Vec3::ZERO);
        bad.cols[3][0] = f32::NAN;
        let instances = vec![
            (bad, BatchKey::new(0)),
            (Mat4::translation(Vec3::X), BatchKey::new(0)),
        ];
        let mut out = Vec::new();
        let stats = bake_into(base.view(), &instances, BatchCaps::unlimited(), &mut out);
        assert_eq!(stats.instances, 1);
        assert_eq!(stats.skipped, 1);
        assert_eq!(out.len(), 1);
        assert!(out[0].center.is_finite() && out[0].radius.is_finite());
    }

    /// 并行烘焙与串行结果逐块一致（#24 正确性）。
    #[test]
    fn parallel_bake_matches_serial() {
        let base = unit_cube();
        let instances: Vec<(Mat4, BatchKey)> = (0..200)
            .map(|i| {
                (
                    Mat4::translation(Vec3::new((i % 20) as f32 * 2.0 - 20.0, (i / 20) as f32, 0.0)),
                    BatchKey::new((i % 3) as u32),
                )
            })
            .collect();
        let serial = bake(base.view(), &instances, BatchCaps::unlimited());
        let parallel = bake_parallel(base.view(), &instances, BatchCaps::unlimited(), 0);
        assert_eq!(parallel.len(), serial.len());
        for (p, s) in parallel.iter().zip(serial.iter()) {
            assert_eq!(p.key, s.key);
            assert_eq!(p.instances, s.instances);
            assert_eq!(p.positions, s.positions);
            assert_eq!(p.indices, s.indices);
        }
    }

    /// 分帧会话：每次只烘一个实例，直到烘完，结果与一次性烘焙一致（#26 正确性）。
    #[test]
    fn split_session_matches_full_bake() {
        let base = unit_cube();
        let instances: Vec<(Mat4, BatchKey)> = (0..120)
            .map(|i| {
                (
                    Mat4::translation(Vec3::new(i as f32 * 1.5 - 90.0, (i % 4) as f32, 0.0)),
                    BatchKey::new((i % 2) as u32),
                )
            })
            .collect();
        let want = bake(base.view(), &instances, BatchCaps::unlimited());

        let mut session = BakeSession::new(base.view(), &instances, BatchCaps::unlimited());
        let mut rounds = 0;
        loop {
            let progress = session.advance(Some(0.0), &instances);
            rounds += 1;
            if progress.done {
                break;
            }
            assert!(rounds < 10_000, "分帧会话不该空转");
        }
        let (got, stats) = session.finish();
        assert_eq!(got.len(), want.len());
        assert_eq!(stats.instances, 120);
        for (g, w) in got.iter().zip(want.iter()) {
            assert_eq!(g.key, w.key);
            assert_eq!(g.positions, w.positions);
            assert_eq!(g.indices, w.indices);
        }
    }

    /// 串行 vs 并行烘焙耗时对照（#24 取数）；负载为 2 万个立方体，release 下跑。
    #[test]
    fn parallel_bake_timing() {
        let base = unit_cube();
        const N: usize = 20_000;
        let instances: Vec<(Mat4, BatchKey)> = (0..N)
            .map(|i| {
                (
                    Mat4::translation(Vec3::new((i % 100) as f32, (i / 100) as f32, (i / 10_000) as f32)),
                    BatchKey::new((i % 8) as u32),
                )
            })
            .collect();

        let start = std::time::Instant::now();
        let serial = bake(base.view(), &instances, BatchCaps::unlimited());
        let serial_ms = start.elapsed().as_secs_f64() * 1000.0;

        let start = std::time::Instant::now();
        let parallel = bake_parallel(base.view(), &instances, BatchCaps::unlimited(), 0);
        let parallel_ms = start.elapsed().as_secs_f64() * 1000.0;

        eprintln!(
            "烘焙 {N} 立方体：串行 {serial_ms:.2} ms，并行 {parallel_ms:.2} ms，块数 {} vs {}",
            serial.len(),
            parallel.len()
        );
        assert_eq!(parallel.len(), serial.len());
    }

    /// 空输入不许产出一块空网格（渲染侧会把它当一件东西提交）。
    #[test]
    fn empty_inputs_produce_nothing() {
        let base = unit_cube();
        assert!(bake(base.view(), &[], BatchCaps::default()).is_empty());
        let instances = vec![(Mat4::translation(Vec3::ZERO), BatchKey::new(0))];
        let empty = crate::geom::mesh::Mesh::empty();
        assert!(bake(empty.view(), &instances, BatchCaps::default()).is_empty());
    }
}
