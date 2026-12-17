// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视锥剔除与遮挡剔除——两级「不画」的判定，输出可见 id 列表。
//! 参数和返回：`cull_frustum(items, frustum)` → `CullResult { visible, culled }`；`Hiz::from_depth(..)` + `occluded(rect, near_depth)`；
//!   `cull_budget(spheres, eye, budget, out)` → 预算截断（画不完时按到球表面的距离取舍）。
//! 一般用法：每帧先视锥剔（必做、极便宜），再对剩下的大物体做 HiZ 遮挡剔（可选，需上一帧深度）。
//! 用在案例：早期案例 提交前对象级视锥 + Hi-Z（`cull_instances`）；`demo_geometry_pipeline` 块级剔除链（`cull_chunks`：视锥 → Hi-Z → 预算）。
//! 公式：遮挡判据 max_covered_cell_depth < 物体最近深度 → 整块被挡；HiZ 每层取 4 个子格的最大深度
//! 核心思想：**剔除必须保守**——错剔一个物体是画面缺东西，多剔一个只是慢一点，代价完全不对称

use geom23_core::math::{Aabb3, Color, Frustum, Intersect, Mat4, Vec3, Vec4};
use geom23_render::pipeline::SurfaceParams;
use geom23_render::{Camera, SceneItem};

use crate::geom::chunk::Chunk;

/// 剔除结果：`visible` 是保留下来的 id（保持输入顺序），`culled` 是被剔掉的个数。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CullResult {
    pub visible: Vec<u32>,
    pub culled: u32,
}

impl CullResult {
    /// 通过率 0..=1（统计面板用）。
    pub fn keep_ratio(&self, total: usize) -> f32 {
        if total == 0 {
            return 1.0;
        }
        self.visible.len() as f32 / total as f32
    }
}

/// 包围球：预算剔除的输入单元（中心 + 半径，世界空间）。
///
/// 为什么给球不给盒：按「到表面的距离」排序时球只需一次点距，盒要算 6 个面的最小距离；
/// 而合批产物本来就带精确包围球（`geom::batch::Batched::radius`）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoundSphere {
    pub center: Vec3,
    pub radius: f32,
}

impl BoundSphere {
    pub fn new(center: Vec3, radius: f32) -> Self {
        Self { center, radius }
    }

    /// 由包围盒取球：中心取盒心，半径取半对角（保守，绝不会漏包）。
    pub fn from_aabb(aabb: &Aabb3) -> Self {
        if aabb.is_empty() {
            return Self::default();
        }
        let half = aabb.extents();
        Self {
            center: aabb.center(),
            radius: half.length(),
        }
    }

    /// 眼睛到**球表面**的距离（球心距减半径，最小 0）。
    ///
    /// 为什么减半径：大球即使球心远，也可能先进入视野；直接按球心距排会把它排到后面。
    pub fn distance_to(&self, eye: Vec3) -> f32 {
        (self.center.distance(eye) - self.radius).max(0.0)
    }
}

/// **预算截断**：从 `spheres` 里挑出最近的 `budget` 个，写进 `out`（下标，近者在先）。
///
/// 用途：CPU 执行链（或任何有硬预算的链路）「这一帧只画得动这么多」。这不是可见性判定，
/// 而是**画不完时的取舍规则**——所以它排在视锥剔除之后、提交之前，只应作用在「已经是实例」的
/// 那些东西上，别作用在面片 / 阴影覆盖层上（那些是整帧的底，少了就是画面残缺）。
///
/// 三条口径：
/// - `budget >= spheres.len()`：原序全给（顺序有意义：提交顺序影响共面重叠的绘制结果）；
/// - `budget == 0`：一个不给（`out` 清空，返回 0）；
/// - 排序键是**到球表面的距离**，相等时按下标升序（保证结果可复现，不随排序实现抖动）。
///
/// `out` 既是输出也是排序缓冲：稳态零分配（`out` 的容量被复用）。
pub fn cull_budget(spheres: &[BoundSphere], eye: Vec3, budget: usize, out: &mut Vec<u32>) -> usize {
    out.clear();
    if spheres.is_empty() || budget == 0 {
        return 0;
    }
    if budget >= spheres.len() {
        out.extend(0..spheres.len() as u32);
        return out.len();
    }
    out.extend(0..spheres.len() as u32);
    out.sort_unstable_by(|&a, &b| {
        let (sa, sb) = (&spheres[a as usize], &spheres[b as usize]);
        sa.distance_to(eye)
            .partial_cmp(&sb.distance_to(eye))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    out.truncate(budget);
    out.len()
}

/// 把网格空间的包围盒变换到世界（8 角点变换后重新取 min/max）。
///
/// 只对 AABB 做「8 角点 → 新 AABB」会**略大**（旋转后的盒子被包住），这正是保守要的方向。
pub fn transform_aabb(aabb: &Aabb3, model: &Mat4) -> Aabb3 {
    let mut out = Aabb3::EMPTY;
    for i in 0..8 {
        let p = Vec3::new(
            if i & 1 == 0 { aabb.min.x } else { aabb.max.x },
            if i & 2 == 0 { aabb.min.y } else { aabb.max.y },
            if i & 4 == 0 { aabb.min.z } else { aabb.max.z },
        );
        let w = model.mul_vec4(Vec4::new(p.x, p.y, p.z, 1.0));
        if w.w.abs() > 1e-9 {
            out.expand(Vec3::new(w.x / w.w, w.y / w.w, w.z / w.w));
        } else {
            out.expand(p);
        }
    }
    out
}

/// 对象级视锥剔除：`items` 是 `(id, 世界空间 AABB)`。
pub fn cull_frustum(items: &[(u32, Aabb3)], frustum: &Frustum) -> CullResult {
    let mut out = CullResult {
        visible: Vec::with_capacity(items.len()),
        culled: 0,
    };
    out.culled = cull_frustum_into(items, frustum, &mut out.visible);
    out
}

/// 同上，但把可见 id **写进调用方给的缓冲**（先 `clear`，容量留着）：逐帧调用不再分配。
///
/// 返回被剔掉的个数。这是「零分配帧」的入口，`cull_frustum` 只是给它包了个 `CullResult`。
pub fn cull_frustum_into(items: &[(u32, Aabb3)], frustum: &Frustum, visible: &mut Vec<u32>) -> u32 {
    visible.clear();
    if visible.capacity() < items.len() {
        visible.reserve(items.len() - visible.capacity());
    }
    let mut culled = 0u32;
    for &(id, ref aabb) in items {
        // 空盒（没算过包围盒）一律当可见：宁可多画，不能因为数据缺失就消失。
        if aabb.is_empty() || frustum.test_aabb(aabb) != Intersect::Out {
            visible.push(id);
        } else {
            culled += 1;
        }
    }
    culled
}

/// 块级视锥剔除（**网格空间**入参）：`chunks` 的盒在网格空间，`model` 是物体变换。
///
/// 与后面的 [`cull_chunks`] 不是两套算法，而是**两种入参形态**：这里吃「网格空间块 + 模型阵」，
/// 适合「一份网格被拆成块、按它自己的变换摆一次」；那边吃「世界空间盒 + 包围球 + 上一帧深度」，
/// 适合「合批后的世界块，连遮挡与预算截断一起做」。名字分开是为了不让调用方猜
/// 「我手上这份盒是世界空间还是网格空间」——传错不报错，只会静默少画或多画。
pub fn cull_chunks_mesh_space(chunks: &[Chunk], model: &Mat4, frustum: &Frustum) -> Vec<u32> {
    let mut out = Vec::with_capacity(chunks.len());
    cull_chunks_mesh_into(chunks, model, frustum, &mut out);
    out
}

/// 同上，但复用调用方的缓冲（先 `clear`）：中间那张 `items` 表也不再每次新建。
pub fn cull_chunks_mesh_into(chunks: &[Chunk], model: &Mat4, frustum: &Frustum, out: &mut Vec<u32>) {
    out.clear();
    for (i, c) in chunks.iter().enumerate() {
        let world = transform_aabb(&c.aabb, model);
        // 空盒当可见：与 `cull_frustum_into` 同口径（数据缺失不等于剔掉）。
        if world.is_empty() || frustum.test_aabb(&world) != Intersect::Out {
            out.push(i as u32);
        }
    }
}

/// 屏幕矩形，归一化坐标 `0..1`（左上原点，与深度图一致）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl ScreenRect {
    /// 构造并按 `0..1` 夹紧（投影到屏幕外的部分裁掉）。
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self {
            x0: x0.clamp(0.0, 1.0),
            y0: y0.clamp(0.0, 1.0),
            x1: x1.clamp(0.0, 1.0),
            y1: y1.clamp(0.0, 1.0),
        }
    }

    /// 面积（归一化单位）。
    pub fn area(&self) -> f32 {
        ((self.x1 - self.x0).max(0.0)) * ((self.y1 - self.y0).max(0.0))
    }
}

/// 层级深度金字塔（Hi-Z）：每层是上一层的 4 格取**最大深度**（远的那个）。
///
/// 约定：**深度值越大越远**（OpenGL 风格 `0..1`）。Reverse-Z 后端传 `1 - z` 后再建。
#[derive(Clone, Debug)]
pub struct Hiz {
    w: usize,
    h: usize,
    levels: Vec<Vec<f32>>,
    sizes: Vec<(usize, usize)>,
    bias: f32,
}

impl Hiz {
    /// 从深度图建金字塔；`bias` 是安全余量（0.002 量级，抵掉浮点与半像素误差）。
    pub fn from_depth(depth: &[f32], w: usize, h: usize, bias: f32) -> Self {
        Self::build(depth, w, h, bias, false)
    }

    /// 同上，但输入是**reverse-Z**（`1` 最近、`0` 最远，软光栅口径）：内部先取 `1 − z` 再建。
    ///
    /// 为什么单独开一个入口：把「翻转」藏在调用方，十条调用点里迟早有一条忘掉，
    /// 忘了的表现是「远处物体整片消失」而不是报错。
    pub fn from_depth_reverse_z(depth: &[f32], w: usize, h: usize, bias: f32) -> Self {
        Self::build(depth, w, h, bias, true)
    }

    fn build(depth: &[f32], w: usize, h: usize, bias: f32, reverse: bool) -> Self {
        let mut levels = Vec::new();
        let mut sizes = Vec::new();
        let (mut cw, mut ch) = (w.max(1), h.max(1));
        // 第 0 层就是原深度图（缺的按最远 1.0 补，保守）。
        let mut base = vec![1.0f32; cw * ch];
        for y in 0..ch {
            for x in 0..cw {
                if let Some(&d) = depth.get(y * w + x) {
                    // reverse-Z 先翻成「远者为大」；NaN / 非有限一律当最远（保守）。
                    let v = if reverse { 1.0 - d } else { d };
                    base[y * cw + x] = if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
                }
            }
        }
        levels.push(base);
        sizes.push((cw, ch));
        while cw > 1 || ch > 1 {
            let (nw, nh) = (cw.div_ceil(2), ch.div_ceil(2));
            let prev = levels.last().unwrap();
            let mut next = vec![0.0f32; nw * nh];
            for y in 0..nh {
                for x in 0..nw {
                    let mut m = 0.0f32;
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let (sx, sy) = (x * 2 + dx, y * 2 + dy);
                            if sx < cw && sy < ch {
                                m = m.max(prev[sy * cw + sx]);
                            }
                        }
                    }
                    next[y * nw + x] = m;
                }
            }
            levels.push(next);
            sizes.push((nw, nh));
            cw = nw;
            ch = nh;
        }
        Self {
            w,
            h,
            levels,
            sizes,
            bias,
        }
    }

    /// 层数。
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// 遮挡判据：矩形覆盖区域的**最远已画深度**比物体最近点还近 → 整块被挡。
    ///
    /// 采样层按矩形大小挑（矩形越大越往上走），但**最多只取到 3×3 个格子**，
    /// 保证代价与物体尺寸无关。
    pub fn occluded(&self, rect: ScreenRect, nearest_depth: f32) -> bool {
        if rect.area() <= 0.0 || self.levels.is_empty() {
            return false;
        }
        // 选层：让覆盖格数 ≤ 3×3。
        let mut level = 0usize;
        while level + 1 < self.levels.len() {
            let (lw, lh) = self.sizes[level];
            let cells_x = rect.area().sqrt() * lw as f32;
            if cells_x <= 3.0 {
                break;
            }
            let _ = lh;
            level += 1;
        }
        let (lw, lh) = self.sizes[level];
        let x0 = (rect.x0 * lw as f32).floor().max(0.0) as usize;
        let y0 = (rect.y0 * lh as f32).floor().max(0.0) as usize;
        let x1 = ((rect.x1 * lw as f32).ceil() as usize)
            .saturating_sub(1)
            .min(lw.saturating_sub(1));
        let y1 = ((rect.y1 * lh as f32).ceil() as usize)
            .saturating_sub(1)
            .min(lh.saturating_sub(1));
        let mut farthest = 0.0f32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                farthest = farthest.max(self.levels[level][y * lw + x]);
            }
        }
        // `bias` 越大越保守（越不容易剔）。
        farthest + self.bias < nearest_depth
    }

    /// 深度图尺寸。
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }
}

// ── 实例段（`SceneItem`）的排序与对象级剔除 ───────────────────────────────────
//
// 这一组原来长在案例里（`早期案例/case/gfx/render.rs`），是「装配点里唯一的算法」。
// 下沉到这里的理由：**算法不该由案例持有**——案例只该决定「用不用、开不开」。
// 口径没变，逐行对齐 `11` §三的方向约定。

/// 画家排序的深度键：实例原点（`model` 的平移列）到相机眼点的距离平方（越远越大）。
///
/// 距离是标量，与轴向上无关；眼点取 [`Camera::eye`]，模型原点取 `model` 的平移列。
pub fn depth_key(camera: &Camera, model: &Mat4) -> f32 {
    let center = model.transform_point3(Vec3::ZERO);
    let d = center - camera.eye();
    d.x * d.x + d.y * d.y + d.z * d.z
}

/// 把实例按**远 → 近**排好（画家算法），三条平行列表同步换序。
///
/// 为什么必须有：GPU 场景管线只有一张颜色附件、没有深度附件（见 `01_geom23_sdk/gpu/src/scene.rs`
/// 文件头「没有深度缓冲，靠背面剔除」）——凸单体靠背面剔除不出错，**多个物体之间谁后提交谁盖谁**。
/// 所以顺序必须由调用方按远→近给出；否则近处的球会被远处的球盖掉（实测 5 球前后颠倒）。
///
/// deepseek发现问题-20261215：问题 15，旧版每次调用新建 4 个 `Vec`（下标表 + 三张排好的副本）
/// 再做三遍 `Vec` 覆盖；5 个球每帧 4 次分配、10 万块时是 4 × 400 KB 的搬运。现在：
/// 下标表与深度键都从线程本地暂存里复用，换序走**环置换**（`swap` 就地转），一张表都不复制。
pub fn sort_far_first(
    camera: &Camera,
    items: &mut [SceneItem<'_>],
    bases: &mut [Color],
    shadings: &mut [SurfaceParams],
) {
    let n = items.len();
    if n < 2 {
        return;
    }
    SORT_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        let scratch = &mut *scratch;
        let SortScratch { order, keys, .. } = scratch;
        keys.clear();
        keys.extend(items.iter().map(|it| depth_key(camera, &it.model)));
        order.clear();
        order.extend(0..n);
        // 远 → 近：键大的在前（`depth_key` 是距离平方，越大越远）。
        order.sort_unstable_by(|&a, &b| keys[b].total_cmp(&keys[a]).then(a.cmp(&b)));
        // 环置换：`order[i]` 是「该搬到第 i 格的原下标」。每环只 `swap`，不复制数组。
        // `seen` 必须有：`order` 在换序过程中不会变，光靠 `order[start] == start` 判不出「这一环已经转完」，
        // 会从环中间再进去一遍，把刚排好的顺序又转回去（实测 [0,-5,5] 原样不动）。
        let seen = &mut scratch.seen;
        seen.clear();
        seen.resize(n, false);
        let mut start = 0usize;
        while start < n {
            if seen[start] {
                start += 1;
                continue;
            }
            if order[start] == start {
                seen[start] = true;
                start += 1;
                continue;
            }
            let mut i = start;
            loop {
                seen[i] = true;
                let j = order[i];
                if j == start {
                    break;
                }
                items.swap(i, j);
                bases.swap(i, j);
                // 材质必须与基色同步换序，否则金属度会落到别的球上。
                shadings.swap(i, j);
                i = j;
            }
            start += 1;
        }
    });
}

/// 画家排序的线程本地暂存（下标表 + 深度键 + 环路标记），跨帧复用、稳态零分配。
struct SortScratch {
    order: Vec<usize>,
    keys: Vec<f32>,
    seen: Vec<bool>,
}

thread_local! {
    static SORT_SCRATCH: std::cell::RefCell<SortScratch> = const {
        std::cell::RefCell::new(SortScratch {
            order: Vec::new(),
            keys: Vec::new(),
            seen: Vec::new(),
        })
    };
}

/// 对象级剔除的统计（视锥 + Hi-Z 遮挡分开记，面板与日志共用）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CullStats {
    /// 参与剔除的实例数（不含底层承接面）。
    pub total: usize,
    /// 通过两道剔除、真正提交的实例数。
    pub kept: usize,
    /// 其中被 Hi-Z 遮挡剔掉的个数（已含在 `total - kept` 里）。
    pub occluded: usize,
}

impl CullStats {
    /// 被剔掉的个数。
    pub fn culled(&self) -> usize {
        self.total.saturating_sub(self.kept)
    }

    /// 一句话说明（面板用）。
    pub fn note(&self) -> String {
        if self.total == 0 {
            return "剔除 0/0".to_string();
        }
        if self.occluded == 0 {
            return format!("剔除 {}/{}", self.culled(), self.total);
        }
        format!(
            "剔除 {}/{}（遮挡 {}）",
            self.culled(),
            self.total,
            self.occluded
        )
    }
}

/// 缓存条目：盒子 + 算它时的几何版本。
///
/// deepseek发现问题-20261215：问题 17，旧条目存的是「首末顶点」当验尸依据——原地改中间某个顶点时
/// 首末都没变，盒被当成有效继续用，物体被误剔。首末顶点根本证明不了「整段没变」；
/// 能证明的只有提供方给的版本号，所以这里改存 `rev`。
#[derive(Clone, Copy, Debug)]
struct CachedAabb {
    aabb: Aabb3,
    rev: u64,
}

/// 网格空间包围盒的缓存（键 = 顶点指针 + 长度 + 几何版本）。
///
/// 为什么要缓存：每帧对每个实例遍历一遍顶点会把「剔除」本身变成负担。
/// 为什么必须带 `rev`：原地改 `Vec` 里的数值时指针与长度都不变，只看这两样永远看不出变化；
/// `rev == 0` 表示「调用方不知道版本」，此时**不缓存、每次重算**——宁慢不错。
#[derive(Default)]
pub struct AabbCache {
    map: std::collections::HashMap<(usize, usize), CachedAabb>,
}

impl AabbCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 取某个顶点数组的网格空间包围盒。
    ///
    /// `rev` 是这组顶点的几何版本（[`geom23_render::soft::MeshView::rev`]）：
    /// `>0` 时按「指针 + 长度 + 版本」命中；`0` 时**每次重算**，绝不返回可能过期的盒子。
    pub fn aabb(&mut self, positions: &[[f32; 3]], rev: u64) -> Aabb3 {
        if positions.is_empty() {
            return Aabb3::EMPTY;
        }
        let key = (positions.as_ptr() as usize, positions.len());
        if rev != 0
            && let Some(c) = self.map.get(&key)
            && c.rev == rev
        {
            return c.aabb;
        }
        let mut aabb = Aabb3::EMPTY;
        for p in positions {
            aabb.expand(Vec3::new(p[0], p[1], p[2]));
        }
        if rev != 0 {
            self.map.insert(key, CachedAabb { aabb, rev });
        }
        aabb
    }

    /// 清空缓存（换场景时调；平时不必）。
    pub fn clear(&mut self) {
        self.map.clear();
    }
}

/// 把世界包围盒投到屏幕：返回归一化矩形与「物体最近点」的深度（`1 − reverse-Z`）。
///
/// 任一角点在相机背后（`project` 返 `None`）就返回 `None`：这时矩形是无意义的，
/// 按「不剔」处理——遮挡剔除的收益不值得冒一次「整块消失」的险。
pub fn screen_rect(world: &Aabb3, vp: &Mat4, w: u32, h: u32) -> Option<(ScreenRect, f32)> {
    let (mut x0, mut y0) = (f32::INFINITY, f32::INFINITY);
    let (mut x1, mut y1) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    let mut nearest_rev = 0.0f32;
    for i in 0..8 {
        let p = Vec3::new(
            if i & 1 == 0 { world.min.x } else { world.max.x },
            if i & 2 == 0 { world.min.y } else { world.max.y },
            if i & 4 == 0 { world.min.z } else { world.max.z },
        );
        let Some(v) = geom23_render::soft::project(*vp, p, w, h) else {
            return None;
        };
        x0 = x0.min(v.x);
        y0 = y0.min(v.y);
        x1 = x1.max(v.x);
        y1 = y1.max(v.y);
        nearest_rev = nearest_rev.max(v.z);
    }
    let (fw, fh) = (w.max(1) as f32, h.max(1) as f32);
    let rect = ScreenRect::new(x0 / fw, y0 / fh, x1 / fw, y1 / fh);
    if rect.area() <= 0.0 {
        return None;
    }
    Some((rect, 1.0 - nearest_rev))
}

/// 对**实例段**（`skip` 之后）做对象级剔除：视锥 →（可选）Hi-Z 遮挡，三条平行列表同步过滤。
///
/// 为什么只剔实例段：承接面 / 阴影覆盖层是渲染器给的背景，剔掉会让地面消失（它是整帧底）。
/// 为什么遮挡剔只剔小物体：占屏面积超过 1/4 的物体自己是「遮挡源」，剔它既省不了多少又容易抖。
///
/// **零分配**：三条列表原地压缩（读下标 `i` → 写下标 `w`，`w ≤ i` 永远成立），
/// 只 `truncate`，不新建 `Vec`。早先这里每帧 `Vec::with_capacity` 三条再整份搬过去，
/// 50 万实例就是每帧三次大块 `malloc/free`——分配本身比剔除判定还贵。
#[allow(clippy::too_many_arguments)]
pub fn cull_instances(
    cache: &mut AabbCache,
    frustum: &Frustum,
    occluder: Option<(&Hiz, &Mat4, u32, u32)>,
    skip: usize,
    items: &mut Vec<SceneItem<'_>>,
    bases: &mut Vec<Color>,
    shadings: &mut Vec<SurfaceParams>,
) -> CullStats {
    let total = items.len().saturating_sub(skip);
    if total == 0 {
        return CullStats::default();
    }
    let mut occluded = 0usize;
    let mut w = skip;
    for i in skip..items.len() {
        // `SceneItem` 是 `Copy`（只含 `&Mesh` + 矩阵），逐元素取值不复制几何。
        let item = items[i];
        // 版本号 = `MeshView::rev`（问题 17）：`0` 时缓存不参与，宁可每帧重算包围盒。
        let local = cache.aabb(item.mesh.positions, item.mesh.rev);
        let world = transform_aabb(&local, &item.model);
        // 空盒当可见：宁可多画，也不能因为数据缺失就凭空少一个物体（与 `cull_frustum` 同口径）。
        if !world.is_empty() && frustum.test_aabb(&world) == Intersect::Out {
            continue;
        }
        if let Some((hiz, vp, w_px, h_px)) = occluder
            && let Some((rect, nearest)) = screen_rect(&world, vp, w_px, h_px)
            && rect.area() < 0.25
            && hiz.occluded(rect, nearest)
        {
            occluded += 1;
            continue;
        }
        if w != i {
            items[w] = item;
            bases[w] = bases[i];
            shadings[w] = shadings[i];
        }
        w += 1;
    }
    items.truncate(w);
    bases.truncate(w);
    shadings.truncate(w);
    CullStats {
        total,
        kept: w - skip,
        occluded,
    }
}

/// 块级剔除结果：通过的块下标留在**调用方的 `out`** 里，这里只记数。
///
/// deepseek发现问题-20261215：问题 15，旧版结构体里还存一份 `kept: Vec<u32>`，
/// 由 `out.clone()` 得来——每次剔除都把整张下标表再分配一遍，而调用方手里本来就有那份。
/// 现在只留 `kept` 个数；要下标就读自己传进去的 `out`（同一个顺序，同一个长度）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkCull {
    /// 保留下来的块数（等于调用方 `out` 剔除后的长度）。
    pub kept: usize,
    /// 参与视锥 / 遮挡判定的块数（不含预算截断剔掉的）。
    pub total: usize,
    /// 被视锥剔掉的块数。
    pub frustum_culled: u32,
    /// 被 Hi-Z 遮挡剔掉的块数。
    pub occluded: u32,
}

impl ChunkCull {
    /// 视锥 + 遮挡剔掉的合计。
    pub fn culled(&self) -> usize {
        self.total.saturating_sub(self.kept)
    }

    /// 一句话说明（面板用）。
    pub fn note(&self) -> String {
        if self.total == 0 {
            return "剔除 0/0".to_string();
        }
        if self.occluded == 0 {
            format!("剔除 {}/{}", self.culled(), self.total)
        } else {
            format!("剔除 {}/{}（遮挡 {}）", self.culled(), self.total, self.occluded)
        }
    }
}

/// 对合批块做对象级剔除：先视锥，再对占屏 < 1/4 的块做 Hi-Z 遮挡，最后按到包围球表面的距离做预算截断。
///
/// 口径与 [`cull_instances`] 一致：空盒当可见；遮挡只剔小物体；预算只作用在已经可提交的块上，
/// 不作用于承接面 / 阴影覆盖层。`aabbs` / `spheres` 与全部块一一对应；`out` 复用调用方缓冲（稳态零分配）。
///
/// 两道剔除的顺序：视锥是必做、极便宜的第一道；遮挡是第二层收益，需要上一帧深度。
/// 预算截断排在最后——它不是可见性判定，而是「画不完时先减远景、不降近景」的取舍规则。
#[allow(clippy::too_many_arguments)]
pub fn cull_chunks(
    aabbs: &[Aabb3],
    spheres: &[BoundSphere],
    eye: Vec3,
    frustum: Option<&Frustum>,
    occluder: Option<(&Hiz, &Mat4, u32, u32)>,
    budget: usize,
    out: &mut Vec<u32>,
) -> ChunkCull {
    out.clear();
    let total = aabbs.len();
    let mut frustum_culled = 0u32;
    let mut occluded = 0u32;
    for i in 0..total {
        let aabb = &aabbs[i];
        // 空盒当可见：宁可多画，不能因为数据缺失就凭空少一块（与 `cull_frustum` 同口径）。
        if let Some(frustum) = frustum
            && !aabb.is_empty()
            && frustum.test_aabb(aabb) == Intersect::Out
        {
            frustum_culled += 1;
            continue;
        }
        if let Some((hiz, vp, w, h)) = occluder
            && let Some((rect, nearest)) = screen_rect(aabb, vp, w, h)
            && rect.area() < 0.25
            && hiz.occluded(rect, nearest)
        {
            occluded += 1;
            continue;
        }
        out.push(i as u32);
    }
    // 预算截断：存活数 ≤ 预算时原序全给（提交顺序影响共面重叠的绘制结果，不能重排）；
    // 超出时按「到球表面的距离」取近的，远的先丢。
    if budget < out.len() {
        out.sort_unstable_by(|&a, &b| {
            let sa = &spheres[a as usize];
            let sb = &spheres[b as usize];
            sa.distance_to(eye)
                .partial_cmp(&sb.distance_to(eye))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        out.truncate(budget);
    }
    ChunkCull {
        kept: out.len(),
        total,
        frustum_culled,
        occluded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Perspective;

    fn proj(zfar: f32) -> Mat4 {
        Perspective::new(1.0, 1.0, 0.1, zfar).to_mat4()
    }

    #[test]
    fn box_behind_camera_is_culled() {
        let vp = proj(100.0);
        let frustum = Frustum::from_view_projection(&vp);
        let front = Aabb3::from_center_extents(Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.1, 0.1, 0.1));
        let behind = Aabb3::from_center_extents(Vec3::new(0.0, 0.0, 50.0), Vec3::new(0.1, 0.1, 0.1));
        let r = cull_frustum(&[(1, front), (2, behind)], &frustum);
        assert!(r.visible.contains(&1), "相机前方必须保留");
        assert!(!r.visible.contains(&2), "相机背后必须剔掉");
        assert_eq!(r.culled, 1);
        assert!((r.keep_ratio(2) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn empty_aabb_is_never_culled() {
        let vp = proj(100.0);
        let frustum = Frustum::from_view_projection(&vp);
        let r = cull_frustum(&[(9, Aabb3::EMPTY)], &frustum);
        assert_eq!(r.visible, vec![9], "空盒当可见，不能凭空消失");
    }

    #[test]
    fn transform_aabb_contains_original_points() {
        let a = Aabb3::from_center_extents(Vec3::ZERO, Vec3::ONE);
        let m = Mat4::look_at_rh(Vec3::new(3.0, 4.0, 5.0), Vec3::ZERO, Vec3::Y);
        let t = transform_aabb(&a, &m);
        assert!(!t.is_empty());
        assert!(t.volume() >= a.volume() * 0.99);
    }

    #[test]
    fn hiz_culls_rect_behind_near_occluder() {
        // 左半屏近（0.2），右半屏远（0.9）。
        let (w, h) = (64, 64);
        let mut depth = vec![0.9f32; w * h];
        for y in 0..h {
            for x in 0..w / 2 {
                depth[y * w + x] = 0.2;
            }
        }
        let hz = Hiz::from_depth(&depth, w, h, 0.001);
        assert!(hz.len() > 1, "金字塔要有多层");
        let left = ScreenRect::new(0.05, 0.05, 0.45, 0.45);
        let right = ScreenRect::new(0.55, 0.05, 0.95, 0.45);
        assert!(hz.occluded(left, 0.8), "近遮挡后面的物体应被剔");
        assert!(!hz.occluded(right, 0.5), "远区域挡不住更近的物体");
    }

    #[test]
    fn hiz_is_conservative_for_empty_rect() {
        let hz = Hiz::from_depth(&[0.1, 0.1, 0.1, 0.1], 2, 2, 0.0);
        let empty = ScreenRect::new(0.5, 0.5, 0.5, 0.5);
        assert!(!hz.occluded(empty, 1.0), "零面积矩形不能判遮挡");
    }

    #[test]
    fn hiz_outputs_are_bounded() {
        let hz = Hiz::from_depth(&[f32::NAN, 0.3, 0.4, 0.5], 2, 2, 0.01);
        assert_eq!(hz.size(), (2, 2));
        assert_eq!(hz.levels[0][0], 1.0, "NaN 按最远处理，保守");
    }

    #[test]
    fn reverse_z_entry_flips_the_meaning() {
        // reverse-Z：1 = 贴脸、0 = 无穷远；翻过来应是 0 = 贴脸、1 = 无穷远。
        let hz = Hiz::from_depth_reverse_z(&[1.0, 0.5, 0.5, 0.0], 2, 2, 0.0);
        assert_eq!(hz.levels[0][0], 0.0, "近处翻成远处口径的 0");
        assert_eq!(hz.levels[0][3], 1.0, "无穷远翻成 1");
        // 近处挡住后面：矩形盖住左半（翻后是 0/0.5），物体最近深度 0.9（远者口径）。
        let near = ScreenRect::new(0.0, 0.0, 0.45, 1.0);
        assert!(hz.occluded(near, 0.9));
    }

    #[test]
    fn chunk_cull_keeps_visible_subset() {
        use crate::geom::chunk::chunk;
        use crate::geom::ops::sphere::uv_sphere_with as uv_sphere;
        let m = uv_sphere(24, 16);
        let (_, chunks) = chunk(&m, 4);
        let vp = proj(50.0);
        let frustum = Frustum::from_view_projection(&vp);
        let keep = cull_chunks_mesh_space(&chunks, &Mat4::IDENTITY, &frustum);
        assert!(keep.len() <= chunks.len());
        assert!(!keep.is_empty(), "球在原点，视锥内总有块可见");
    }

    // ── 实例段（下沉自 `早期案例/case/gfx/render.rs` 的两条算法） ──

    fn cam() -> Camera {
        Camera::from_eye_target(
            Vec3::new(0.0, -8.0, 1.0),
            Vec3::ZERO,
            Vec3::Z,
            1.0,
        )
    }

    fn item<'a>(positions: &'a [[f32; 3]], z: f32) -> SceneItem<'a> {
        let indices: &'a [u32] = &[];
        SceneItem {
            mesh: geom23_render::soft::MeshView::new(positions, positions, indices),
            model: Mat4::from_trs(
                Vec3::new(0.0, 0.0, z),
                geom23_core::math::Quat::IDENTITY,
                Vec3::ONE,
            ),
            selected: false,
            surface: SurfaceParams::default(),
        }
    }

    /// deepseek发现问题-20261215：问题 15 的回归——换序改成「环置换 + 线程本地暂存」后，
    /// 结果必须与旧的「三张副本重排」逐项一致：多元素、含并列深度，且一条都不能丢或重复。
    #[test]
    fn sort_far_first_permutes_many_items_without_losing_or_duplicating() {
        let verts: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        // 37 条，z 取模 5 制造并列深度；基色就是「我是第几条」的标签。
        let n = 37usize;
        let mut items: Vec<_> = (0..n).map(|i| item(&verts, (i % 5) as f32)).collect();
        let mut bases: Vec<Color> = (0..n)
            .map(|i| Color::from_hex((i as u32) << 8))
            .collect();
        let mut shadings = vec![SurfaceParams::default(); n];
        let camera = cam();
        sort_far_first(&camera, &mut items, &mut bases, &mut shadings);

        // ① 键单调不增（远 → 近）。
        let keys: Vec<f32> = items.iter().map(|it| depth_key(&camera, &it.model)).collect();
        assert!(
            keys.windows(2).all(|w| w[0] >= w[1]),
            "排序后键必须单调不增：{keys:?}"
        );
        // ② 基色与实例仍一一对应（同一份置换，没串行）：基色的 g 通道存的是「第几条」。
        for (item, base) in items.iter().zip(bases.iter()) {
            let idx = base.g as usize;
            let origin = item.model.transform_point3(Vec3::ZERO);
            assert!(
                (origin.z - (idx % 5) as f32).abs() < 1e-6,
                "第 {idx} 条的基色落到了 z={} 的实例上",
                origin.z
            );
        }
    }

    /// 远的排在前：画家算法里先画的才不会被近的盖掉。
    #[test]
    fn sort_far_first_puts_far_items_first_and_keeps_triples_aligned() {
        let verts: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mut items = vec![item(&verts, 0.0), item(&verts, -5.0), item(&verts, 5.0)];
        let mut bases = vec![
            Color::from_hex(0x00FF00),
            Color::from_hex(0x0000FF),
            Color::from_hex(0xFF0000),
        ];
        let mut shadings = vec![SurfaceParams::default(); 3];
        let camera = cam();
        sort_far_first(&camera, &mut items, &mut bases, &mut shadings);
        // 眼点在 (0,-8,1)：到 z=-5 的实例距离 10.0（最远）、z=5 是 8.94、z=0 是 8.06（最近）。
        let zs: Vec<f32> = items.iter().map(|i| i.model.transform_point3(Vec3::ZERO).z).collect();
        assert_eq!(zs, vec![-5.0, 5.0, 0.0]);
        assert_eq!(bases[0], Color::from_hex(0x0000FF), "基色跟着换序");
    }

    /// 缓存：同一份顶点、同一个版本第二次复用；内容变了必须重算（问题 17）。
    #[test]
    fn aabb_cache_recomputes_when_the_buffer_content_changes() {
        let mut cache = AabbCache::new();
        let mut v = vec![[0.0f32, 0.0, 0.0], [1.0, 1.0, 1.0]];
        let a = cache.aabb(&v, 0);
        assert_eq!(a.max, Vec3::ONE);
        v[1] = [4.0, 4.0, 4.0];
        let b = cache.aabb(&v, 0);
        assert_eq!(b.max, Vec3::new(4.0, 4.0, 4.0), "末顶点变了，盒必须重算");
        assert!(cache.aabb(&[], 0) == Aabb3::EMPTY, "空顶点数组给空盒");
    }

    /// deepseek发现问题-20261215：问题 17 的回归——**原地改中间顶点**、首末不动、指针与长度不变。
    ///
    /// 旧实现（首末顶点验尸）会在这条用例上返回旧盒：`v[1]` 改成远处的点，盒却还是 0..0 那片，
    /// 于是包围球里根本没有几何，物体被「视锥外」剔掉。现在 `rev == 0` 一律重算，必然看见新点。
    #[test]
    fn aabb_cache_never_serves_a_stale_box_for_unversioned_arrays() {
        let mut cache = AabbCache::new();
        let mut v = vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let before = cache.aabb(&v, 0);
        assert_eq!(before.max, Vec3::new(1.0, 1.0, 0.0));
        // 只改中间那个：首末顶点一模一样，旧实现看不出变化。
        v[1] = [9.0, 0.0, 0.0];
        let after = cache.aabb(&v, 0);
        assert_eq!(after.max, Vec3::new(9.0, 1.0, 0.0), "中间顶点改了，盒必须跟着变");
        let first = v[0];
        let last = *v.last().unwrap();
        assert_eq!((first, last), (v[0], *v.last().unwrap()), "首末确实没动，这正是旧实现漏掉的情形");
    }

    /// 有版本号时按版本命中：版本一变就重算，版本不变不重算。
    #[test]
    fn aabb_cache_keys_on_revision_when_the_caller_has_one() {
        let mut cache = AabbCache::new();
        let mut v = vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0]];
        assert_eq!(cache.aabb(&v, 7).max, Vec3::new(1.0, 0.0, 0.0));
        v[1] = [5.0, 0.0, 0.0];
        assert_eq!(
            cache.aabb(&v, 7).max,
            Vec3::new(1.0, 0.0, 0.0),
            "版本没变 → 按缓存返回（这是调用方的承诺，不是自动检测）"
        );
        assert_eq!(
            cache.aabb(&v, 8).max,
            Vec3::new(5.0, 0.0, 0.0),
            "版本变了 → 必须重算"
        );
    }

    /// 剔除只动实例段：`skip` 之前的底层一条都不许少。
    #[test]
    fn cull_instances_keeps_everything_before_skip() {
        let verts: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let vp = proj(50.0);
        let frustum = Frustum::from_view_projection(&vp);
        let mut cache = AabbCache::new();
        let mut items = vec![item(&verts, 0.0), item(&verts, 0.0)];
        let mut bases = vec![Color::WHITE; 2];
        let mut shadings = vec![SurfaceParams::default(); 2];
        let stats = cull_instances(
            &mut cache,
            &frustum,
            None,
            1,
            &mut items,
            &mut bases,
            &mut shadings,
        );
        assert_eq!(stats.total, 1, "底层不计入统计");
        assert!(items.len() >= 1, "底层永远保留");
        assert_eq!(stats.note().is_empty(), false);
    }

    /// 原地压缩：三条平行列表同步收拢、顺序不变、容量不缩（下一帧不再分配）。
    #[test]
    fn cull_instances_compacts_in_place_and_keeps_triples_aligned() {
        let verts: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let vp = proj(50.0);
        let frustum = Frustum::from_view_projection(&vp);
        let mut cache = AabbCache::new();
        // 第 0 条是底层；实例段：近（留）、远到视锥外（剔）、近（留）。
        let mut items = vec![
            item(&verts, 0.0),
            item(&verts, -2.0),
            item(&verts, 400.0),
            item(&verts, -3.0),
        ];
        let mut bases = vec![
            Color::from_hex(0x010101),
            Color::from_hex(0x111111),
            Color::from_hex(0x222222),
            Color::from_hex(0x333333),
        ];
        let mut shadings = vec![
            SurfaceParams::new(0.1, 0.1),
            SurfaceParams::new(0.2, 0.2),
            SurfaceParams::new(0.3, 0.3),
            SurfaceParams::new(0.4, 0.4),
        ];
        let cap = items.capacity();
        let stats = cull_instances(
            &mut cache,
            &frustum,
            None,
            1,
            &mut items,
            &mut bases,
            &mut shadings,
        );
        assert_eq!(stats.total, 3, "实例段 3 条参与剔除");
        assert_eq!(stats.kept, 2, "视锥外那条剔掉");
        assert_eq!(items.len(), 3, "底层 + 两条实例");
        assert_eq!(items.capacity(), cap, "容量不缩：下一帧零分配");
        assert_eq!(bases[0], Color::from_hex(0x010101), "底层基色不动");
        assert_eq!(bases[1], Color::from_hex(0x111111), "近的留下且保序");
        assert_eq!(bases[2], Color::from_hex(0x333333), "后一条近的补位");
        assert_eq!(shadings[2], SurfaceParams::new(0.4, 0.4), "材质与实例同序");
    }

    /// 复用缓冲入口：与返回新 `Vec` 的老入口结果逐项一致。
    #[test]
    fn cull_frustum_into_matches_cull_frustum() {
        let vp = proj(100.0);
        let frustum = Frustum::from_view_projection(&vp);
        let front = Aabb3::from_center_extents(Vec3::new(0.0, 0.0, -1.0), Vec3::ONE);
        let behind = Aabb3::from_center_extents(Vec3::new(0.0, 0.0, 50.0), Vec3::ONE);
        let items = [(1u32, front), (2, behind)];
        let mut buf = Vec::new();
        let culled = cull_frustum_into(&items, &frustum, &mut buf);
        let r = cull_frustum(&items, &frustum);
        assert_eq!(buf, r.visible);
        assert_eq!(culled, r.culled);
        // 再跑一次：先 clear，不会把上一帧的 id 叠进来。
        cull_frustum_into(&items, &frustum, &mut buf);
        assert_eq!(buf, r.visible);
    }

    /// 预算够就原序全给：提交顺序影响共面重叠的绘制结果，不能因为「不用剔」就重排。
    #[test]
    fn budget_above_total_keeps_input_order() {
        let spheres: Vec<BoundSphere> = (0..5)
            .map(|i| BoundSphere::new(Vec3::new(0.0, 0.0, i as f32 * 10.0), 1.0))
            .collect();
        let mut out = Vec::new();
        let kept = cull_budget(&spheres, Vec3::ZERO, 99, &mut out);
        assert_eq!(kept, 5);
        assert_eq!(out, vec![0, 1, 2, 3, 4]);
    }

    /// 预算不足时按「到球表面的距离」取近的，远的（下标大的）被丢掉。
    #[test]
    fn budget_keeps_the_nearest_ones() {
        let spheres: Vec<BoundSphere> = (0..6)
            .map(|i| BoundSphere::new(Vec3::new(0.0, 0.0, (i as f32 + 1.0) * 10.0), 1.0))
            .collect();
        let mut out = Vec::new();
        let kept = cull_budget(&spheres, Vec3::ZERO, 2, &mut out);
        assert_eq!(kept, 2);
        assert_eq!(out, vec![0, 1], "最近的应当排在最前");
    }

    /// 半径参与排序：球心更远但球更大的块，可能比球心近的小块更早进入视野。
    #[test]
    fn budget_ranks_by_surface_distance_not_centre() {
        let big = BoundSphere::new(Vec3::new(0.0, 0.0, 100.0), 95.0); // 表面距 5
        let small = BoundSphere::new(Vec3::new(0.0, 0.0, 20.0), 1.0); // 表面距 19
        let mut out = Vec::new();
        cull_budget(&[small, big], Vec3::ZERO, 1, &mut out);
        assert_eq!(out, vec![1], "大球按表面距更近，必须先被留下");
    }

    /// 边界：`budget == 0` 一个不给，空表不 panic，缓冲每帧被清干净（不叠上一帧的 id）。
    #[test]
    fn budget_zero_and_empty_are_safe() {
        let spheres = [BoundSphere::new(Vec3::ZERO, 1.0)];
        let mut out = vec![7, 8, 9];
        assert_eq!(cull_budget(&spheres, Vec3::ZERO, 0, &mut out), 0);
        assert!(out.is_empty());
        assert_eq!(cull_budget(&[], Vec3::ZERO, 4, &mut out), 0);
        assert!(out.is_empty());
    }

    // ── 块级剔除（`cull_chunks`）：视锥 / 遮挡 / 预算截断 ──

    fn chunk_aabb(z: f32) -> Aabb3 {
        Aabb3::from_center_extents(Vec3::new(0.0, 0.0, z), Vec3::new(0.1, 0.1, 0.1))
    }

    /// 视锥：相机前方的块保留，背后的块剔掉；空盒当可见。
    #[test]
    fn chunks_frustum_keeps_front_and_drops_behind() {
        let vp = proj(100.0);
        let frustum = Frustum::from_view_projection(&vp);
        let aabbs = vec![chunk_aabb(-1.0), chunk_aabb(50.0), Aabb3::EMPTY];
        let spheres: Vec<BoundSphere> = aabbs.iter().map(BoundSphere::from_aabb).collect();
        let mut out = Vec::new();
        let r = cull_chunks(
            &aabbs,
            &spheres,
            Vec3::ZERO,
            Some(&frustum),
            None,
            usize::MAX,
            &mut out,
        );
        assert_eq!(out, vec![0, 2], "前方块与空盒保留");
        assert_eq!(r.kept, 2);
        assert_eq!(r.frustum_culled, 1, "背后块剔掉");
        assert_eq!(r.occluded, 0);
    }

    /// 视锥关（`None`）：背后的块也保留——剔除开关只控制剔除，不改场景内容。
    #[test]
    fn chunks_frustum_disabled_keeps_behind_chunk() {
        let aabbs = vec![chunk_aabb(50.0)];
        let spheres = aabbs.iter().map(BoundSphere::from_aabb).collect::<Vec<_>>();
        let mut out = Vec::new();
        let r = cull_chunks(
            &aabbs,
            &spheres,
            Vec3::ZERO,
            None,
            None,
            usize::MAX,
            &mut out,
        );
        assert_eq!(out, vec![0]);
        assert_eq!(r.kept, 1);
        assert_eq!(r.frustum_culled, 0);
    }

    /// 预算截断：存活块里只留最近的，远的先丢；视锥外的块不参与预算排序。
    #[test]
    fn chunks_budget_keeps_nearest_visible() {
        let vp = proj(100.0);
        let frustum = Frustum::from_view_projection(&vp);
        let near = chunk_aabb(-1.0);
        let far = chunk_aabb(-20.0);
        let behind = chunk_aabb(50.0);
        let aabbs = vec![near, far, behind];
        let spheres = aabbs.iter().map(BoundSphere::from_aabb).collect::<Vec<_>>();
        let mut out = Vec::new();
        let r = cull_chunks(
            &aabbs,
            &spheres,
            Vec3::ZERO,
            Some(&frustum),
            None,
            1,
            &mut out,
        );
        assert_eq!(out, vec![0], "最近的可见块保留");
        assert_eq!(r.kept, 1);
        assert_eq!(r.culled(), 2);
    }

    /// 遮挡：整屏近深度（0.2）挡住远处（最近 0.8）的块，小块被 Hi-Z 剔掉。
    #[test]
    fn chunks_hiz_skips_the_occluded_chunk() {
        let (w, h) = (64, 64);
        let depth = vec![0.2f32; w * h];
        let hiz = Hiz::from_depth(&depth, w, h, 0.001);
        let vp = proj(100.0);
        let frustum = Frustum::from_view_projection(&vp);
        // 远处的块：最近深度落在 0.8，被整屏近深度挡住。
        let aabbs = vec![chunk_aabb(-20.0)];
        let spheres = aabbs.iter().map(BoundSphere::from_aabb).collect::<Vec<_>>();
        let mut out = Vec::new();
        let r = cull_chunks(
            &aabbs,
            &spheres,
            Vec3::ZERO,
            Some(&frustum),
            Some((&hiz, &vp, w as u32, h as u32)),
            usize::MAX,
            &mut out,
        );
        assert_eq!(r.kept, 0, "被遮挡的块不提交");
        assert!(out.is_empty());
        assert_eq!(r.occluded, 1);
    }

    /// 预算 ≥ 存活数：原序全给，不做距离重排（共面重叠的绘制结果依赖提交顺序）。
    #[test]
    fn chunks_budget_above_total_keeps_input_order() {
        let vp = proj(100.0);
        let frustum = Frustum::from_view_projection(&vp);
        let aabbs = vec![chunk_aabb(-20.0), chunk_aabb(-1.0), chunk_aabb(-5.0)];
        let spheres = aabbs.iter().map(BoundSphere::from_aabb).collect::<Vec<_>>();
        let mut out = Vec::new();
        let r = cull_chunks(
            &aabbs,
            &spheres,
            Vec3::ZERO,
            Some(&frustum),
            None,
            99,
            &mut out,
        );
        assert_eq!(out, vec![0, 1, 2], "预算够时保持输入顺序");
        assert_eq!(r.kept, 3);
    }
}
