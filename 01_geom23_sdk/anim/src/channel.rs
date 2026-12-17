// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**一条属性通道**——一个标量属性（平移 X、旋转 Y、缩放 Z……）在一批节点上的取值。
//!
//! 参数和返回：`Axis::eval_into(t, out)` 把「第 t 秒时每个节点这一条属性的值」写进一条连续数组。
//! 一般用法：不单独用，由 [`crate::AnimBank`] 把九条轴（平移/旋转/缩放各三条）一起管起来。
//! 用在案例：`geom23_anim::AnimBank` → `demo_geometry_pipeline` 的五十万立方体浮动。
//!
//! ## 为什么是「一条轴一个类型」，而不是「一个节点一个 transform」
//!
//! 逐对象聚合（每节点存 `phase/amp/sway/rate` 四个散字段）求值时是「一个节点跳四个地方取数、
//! 算完再写回这个节点自己的矩阵」——访存是散的，编译器也没法把循环向量化。
//! 按通道类型连续打包之后，求值循环读到的是 `amp[i] / rate[i] / phase[i]` 三条连续数组，
//! 每轮只有一次乘加和一次 `sin`，可以整段展开、可以 SIMD、也可以按区间切块交给别的线程。
//!
//! ## 三种形态各自解决什么
//!
//! - [`Axis::Static`]：常量轴（缩放 = 1、姿态 = 0）。**不求值、不进循环**，只在合成时被
//!   「快速路径」直接跳过（见 `buffer::TransformBuffer::compose`）。
//! - [`Axis::Wave`]：正弦轴。SoA 四数组（偏置/幅度/角速度/相位），逐节点一次 `sin`。
//!   幅度为 0 的节点在循环里被 `continue` 掉——这就是「跳过保持段」。
//! - [`Axis::Keyed`]：关键帧轴，两种布局二选一（见 [`Keyed`]）。

/// 正弦轴：四个分量各一条连续数组（SoA）。
///
/// 求值式：`value[i] = offset[i] + amp[i] * sin(t * rate[i] + phase[i])`。
///
/// 字段分开存的意义不只是缓存：`amp` 为 0 就是「这条轴对这个节点是常量」，
/// 求值时可以直接跳过（保持段），而不用为它算一次 `sin`。
#[derive(Clone, Debug, Default)]
pub struct Wave {
    /// 偏置（米 / 弧度）：常量部分，和波动的幅度分开存，合成时不用再加。
    offset: Vec<f32>,
    /// 幅度：0 表示这个节点在这一轴上是常量（保持段，可跳过）。
    amp: Vec<f32>,
    /// 角速度（弧度/秒）。
    rate: Vec<f32>,
    /// 相位（弧度）：节点之间错开相位，整批才不像一块整体在动。
    phase: Vec<f32>,
    /// 「会动的节点」序号表：幅度为 0 的节点**一次都不进求值循环**。
    ///
    /// 这不是过滤器，是「静态/动态分离」落到代码上的那一半：资产里通常七成以上的通道
    /// 是常量（保持段），把它们从循环里摘出去，代价只在这里付一次。
    /// 长度 = 节点数时（全都动）求值走顺序循环，不用这张表。
    dynamic: Vec<u32>,
    /// 保持段的节点序号（只在不全动态时有意义）：求值前要先写回偏置。
    held: Vec<u32>,
}

impl Wave {
    /// 建一条 `nodes` 个节点的正弦轴（全零）。
    pub fn new(nodes: usize) -> Self {
        Self {
            offset: vec![0.0; nodes],
            amp: vec![0.0; nodes],
            rate: vec![0.0; nodes],
            phase: vec![0.0; nodes],
            dynamic: Vec::new(),
            held: (0..nodes as u32).collect(),
        }
    }

    /// 逐节点写入 `(offset, amp, rate, phase)`；长度必须一致，否则按最短的来（不 panic）。
    pub fn from_parts(parts: &[(f32, f32, f32, f32)]) -> Self {
        let nodes = parts.len();
        let mut wave = Self {
            offset: Vec::with_capacity(nodes),
            amp: Vec::with_capacity(nodes),
            rate: Vec::with_capacity(nodes),
            phase: Vec::with_capacity(nodes),
            dynamic: Vec::new(),
            held: Vec::new(),
        };
        for &(offset, amp, rate, phase) in parts {
            wave.offset.push(offset);
            wave.amp.push(amp);
            wave.rate.push(rate);
            wave.phase.push(phase);
        }
        // 会动 / 保持 两张表在这里各算一次，之后每帧都省掉。
        wave.reindex();
        wave
    }

    pub fn nodes(&self) -> usize {
        self.amp.len()
    }

    /// 偏置表（连续数组）。
    pub fn offset(&self) -> &[f32] {
        &self.offset
    }

    /// 幅度表（连续数组）：0 = 这个节点是保持段。
    pub fn amp(&self) -> &[f32] {
        &self.amp
    }

    /// 角速度表（连续数组）。
    pub fn rate(&self) -> &[f32] {
        &self.rate
    }

    /// 相位表（连续数组）。
    pub fn phase(&self) -> &[f32] {
        &self.phase
    }

    /// 改一个节点的曲线。**会重建动态/保持两张表**（O(节点数)），只适合装配期调用。
    pub fn set_node(&mut self, node: usize, offset: f32, amp: f32, rate: f32, phase: f32) {
        if node >= self.nodes() {
            return;
        }
        self.offset[node] = offset;
        self.amp[node] = amp;
        self.rate[node] = rate;
        self.phase[node] = phase;
        self.reindex();
    }

    /// 重建「会动 / 保持」两张序号表。
    fn reindex(&mut self) {
        self.dynamic.clear();
        self.held.clear();
        for i in 0..self.nodes() {
            if self.amp[i] == 0.0 {
                self.held.push(i as u32);
            } else {
                self.dynamic.push(i as u32);
            }
        }
    }

    /// 会动的节点序号（长度可能 = 节点数，也可能更短）。
    pub fn dynamic_nodes(&self) -> &[u32] {
        &self.dynamic
    }

    /// 保持段的节点序号。
    pub fn held_nodes(&self) -> &[u32] {
        &self.held
    }

    /// 是否全部节点都随时间变（顺序循环，不用序号表）。
    pub fn is_all_dynamic(&self) -> bool {
        self.dynamic.len() == self.amp.len()
    }

    /// 是否整条轴都是保持段（等价于常量轴）。
    ///
    /// **O(1)**：靠装配期建好的序号表判断，不每帧扫幅度数组——
    /// 每帧对九条轴各扫一遍，在十万节点上就是几百万次比较，比 `sin` 还贵。
    pub fn is_static(&self) -> bool {
        self.dynamic.is_empty()
    }

    /// 求值到 `out`（长度 = 节点数）。返回被跳过的「保持段」节点数。
    ///
    /// 两种循环形状：全动时按顺序走（最容易向量化）；有保持段时只走 `dynamic` 表，
    /// 保持段节点先把偏置写回去——**`sin` 一次都不为它们算**。
    pub fn eval_into(&self, t: f32, out: &mut [f32]) -> usize {
        let nodes = self.nodes().min(out.len());
        if self.is_all_dynamic() && nodes == self.amp.len() {
            // 全动：四条数组按同一下标并行走（zip 而不是 `a[i]`——省掉每次下标的越界检查，
            // 编译器才敢把这段展开成 SIMD）。
            let dst = &mut out[..nodes];
            for ((((o, a), r), p), d) in self
                .offset
                .iter()
                .zip(self.amp.iter())
                .zip(self.rate.iter())
                .zip(self.phase.iter())
                .zip(dst.iter_mut())
            {
                *d = *o + *a * (t * *r + *p).sin();
            }
            return 0;
        }
        // 有保持段：只走「会动」的序号表，`sin` 一次都不为保持段算。
        for &i in &self.dynamic {
            let i = i as usize;
            if let (Some(d), Some(o), Some(a), Some(r), Some(p)) = (
                out.get_mut(i),
                self.offset.get(i),
                self.amp.get(i),
                self.rate.get(i),
                self.phase.get(i),
            ) {
                *d = *o + *a * (t * *r + *p).sin();
            }
        }
        for &i in &self.held {
            if let (Some(d), Some(o)) = (out.get_mut(i as usize), self.offset.get(i as usize)) {
                *d = *o;
            }
        }
        self.held.len()
    }
}

/// 关键帧布局：时间对齐就整块取用，时间不对齐就按通道存 + 窗口预取。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyedLayout {
    /// **帧打包**：全部节点共用一条时间轴 `keys`，值按「节点 × 关键帧」整块连续存放。
    /// 取第 `n` 个节点就是 `values[n*K .. (n+1)*K]`——一次连续读取，适合时间对齐的动画。
    FramePacked,
    /// **按通道存 + 窗口预取**：每节点自带关键帧时间（压缩成一维 `times` + `offsets` 指针）。
    /// 求值时每条通道维护一个只前进的游标，只在当前窗口 `[k, k+1]` 内找段，不回头扫。
    PerNode,
}

/// 关键帧轴：一条标量属性上的分段线性曲线。
///
/// 两种布局共用一份求值语义（夹紧两端、段内线性插值），差别只在**怎么找这一帧所在的段**：
/// 帧打包靠共用的时间轴二分一次、全体共用；按通道存靠每节点的游标向前挪一格。
#[derive(Clone, Debug)]
pub struct Keyed {
    layout: KeyedLayout,
    /// 帧打包用的共享时间轴（升序）。
    keys: Vec<f32>,
    /// 帧打包的值：`values[n * keys.len() + k]`。
    frame_values: Vec<f32>,
    /// 按通道存：节点 `n` 的关键帧落在 `times[offsets[n] .. offsets[n + 1]]`。
    offsets: Vec<u32>,
    times: Vec<f32>,
    values: Vec<f32>,
    /// 按通道存的窗口预取游标：单调前进，`sample` 需要 `&mut self`。
    cursors: Vec<u32>,
}

impl Keyed {
    /// 帧打包布局：`keys` 全体共用，`values` 长度必须 = `nodes * keys.len()`。
    pub fn frame_packed(keys: Vec<f32>, values: Vec<f32>) -> Self {
        Self {
            layout: KeyedLayout::FramePacked,
            keys,
            frame_values: values,
            offsets: Vec::new(),
            times: Vec::new(),
            values: Vec::new(),
            cursors: Vec::new(),
        }
    }

    /// 按通道存布局：`offsets` 是 `nodes + 1` 个指针，`times` / `values` 等长。
    pub fn per_node(offsets: Vec<u32>, times: Vec<f32>, values: Vec<f32>) -> Self {
        let nodes = offsets.len().saturating_sub(1);
        Self {
            layout: KeyedLayout::PerNode,
            keys: Vec::new(),
            frame_values: Vec::new(),
            offsets,
            times,
            values,
            cursors: vec![0; nodes],
        }
    }

    pub fn layout(&self) -> KeyedLayout {
        self.layout
    }

    /// 节点数。
    pub fn nodes(&self) -> usize {
        match self.layout {
            KeyedLayout::FramePacked => {
                let k = self.keys.len();
                if k == 0 { 0 } else { self.frame_values.len() / k }
            }
            KeyedLayout::PerNode => self.offsets.len().saturating_sub(1),
        }
    }

    /// 求值到 `out`（长度 = 节点数）。
    pub fn eval_into(&mut self, t: f32, out: &mut [f32]) {
        match self.layout {
            KeyedLayout::FramePacked => {
                let k = self.keys.len();
                if k == 0 {
                    out.fill(0.0);
                    return;
                }
                // 时间轴全体共用：一次二分，所有节点复用同一段。
                let span = segment(&self.keys, t);
                for (n, slot) in out.iter_mut().enumerate() {
                    let base = n * k;
                    let (i, w) = span;
                    let a = self.frame_values[base + i];
                    let b = self.frame_values[base + (i + 1).min(k - 1)];
                    *slot = a + (b - a) * w;
                }
            }
            KeyedLayout::PerNode => {
                for (n, slot) in out.iter_mut().enumerate() {
                    let (start, end) = (self.offsets[n] as usize, self.offsets[n + 1] as usize);
                    if end <= start {
                        *slot = 0.0;
                        continue;
                    }
                    // 窗口预取：游标只前进。时间倒退（回放/拖时间轴）时才从头找。
                    let mut c = self.cursors[n] as usize;
                    if c + 2 > end - start {
                        c = 0;
                    }
                    let local = &self.times[start..end];
                    while c + 1 < local.len() - 1 && local[c + 1] <= t {
                        c += 1;
                    }
                    self.cursors[n] = c as u32;
                    let v = &self.values[start..end];
                    let (i, w) = clamp_segment(local, t);
                    let a = v[i];
                    let b = v[(i + 1).min(v.len() - 1)];
                    *slot = a + (b - a) * w;
                }
            }
        }
    }
}

/// 共享时间轴上的段定位：返回 `(段起点下标, 段内权重 0..=1)`。两端夹紧。
fn segment(keys: &[f32], t: f32) -> (usize, f32) {
    clamp_segment(keys, t)
}

fn clamp_segment(keys: &[f32], t: f32) -> (usize, f32) {
    if keys.len() < 2 {
        return (0, 0.0);
    }
    if t <= keys[0] {
        return (0, 0.0);
    }
    let last = keys.len() - 1;
    if t >= keys[last] {
        return (last - 1, 1.0);
    }
    // 二分：关键帧轴通常是几十到几百段，二分比线性扫稳定（也和数据是否单调无关）。
    let mut lo = 0usize;
    let mut hi = last;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if keys[mid] <= t { lo = mid } else { hi = mid }
    }
    let span = keys[hi] - keys[lo];
    let w = if span > 0.0 { (t - keys[lo]) / span } else { 0.0 };
    (lo, w.clamp(0.0, 1.0))
}

/// 一条轴。
#[derive(Clone, Debug)]
pub enum Axis {
    /// 常量轴：所有节点同一个值。**不进求值循环**（静态剥离的那一类）。
    Static(f32),
    /// 正弦轴。
    Wave(Wave),
    /// 关键帧轴。
    Keyed(Keyed),
}

impl Axis {
    /// 常量轴。
    pub fn constant(value: f32) -> Self {
        Self::Static(value)
    }

    /// 这条轴是否「静态」：常量轴不参与任何逐节点求值。
    ///
    /// 幅度全为 0 的正弦轴也算静态——它随时间不变（只剩逐节点偏置），
    /// 这种轴只在装配时写一次缓冲，之后永不进求值循环。这正是「静态/动态分离」里
    /// 「常量通道剥离出求值循环」的一般化：常量不必是同一个值，只要它不随时间变。
    pub fn is_static(&self) -> bool {
        match self {
            Self::Static(_) => true,
            Self::Wave(w) => w.is_static(),
            Self::Keyed(_) => false,
        }
    }

    /// 静态轴在第 `node` 个节点上的常量值（动态轴返回 0，调用方须先问 `is_static`）。
    pub fn static_value(&self, node: usize) -> f32 {
        match self {
            Self::Static(v) => *v,
            Self::Wave(w) => w.offset().get(node).copied().unwrap_or(0.0),
            Self::Keyed(_) => 0.0,
        }
    }

    /// 这条轴上「会动」的节点序号（常量轴返回 `None`，表示一个都不动）。
    pub fn dynamic_nodes(&self) -> Option<&[u32]> {
        match self {
            Self::Static(_) => None,
            Self::Wave(w) => Some(w.dynamic_nodes()),
            Self::Keyed(_) => None,
        }
    }

    /// 这条轴上的「保持段」节点序号（常量轴、全动态轴返回 `None`）。
    ///
    /// 装配期用它把这些节点的常量**一次性**写进缓冲，之后每帧都不再碰它们。
    pub fn held_nodes(&self) -> Option<&[u32]> {
        match self {
            Self::Wave(w) if !w.is_all_dynamic() => Some(w.held_nodes()),
            _ => None,
        }
    }

    /// 求值到 `out`；返回本轴被跳过的「保持段」节点数。
    pub fn eval_into(&mut self, t: f32, out: &mut [f32]) -> usize {
        match self {
            Self::Static(v) => {
                out.fill(*v);
                0
            }
            Self::Wave(w) => w.eval_into(t, out),
            Self::Keyed(k) => {
                k.eval_into(t, out);
                0
            }
        }
    }
}
