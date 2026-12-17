// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**属性动画的通道组**——九条轴（平移 / 旋转 / 缩放各三条）管一批节点，
//!   求值一次写满扁平变换缓冲，再只合成脏节点。
//!
//! 参数和返回：`AnimBank::new(nodes)` 建组；`sample(t)` 采样到缓冲并把变化的节点标脏；
//! `compose()` 只把脏节点合成成 `Mat4`；`buffer()` 给下游批量消费；`report()` 给面板读数。
//! 一般用法：案例每帧 `sample(t) + compose()`，然后按下标取 `buffer().model[i]`。
//! 用在案例：`demo_geometry_pipeline`（`scene.rs` 建组，`lib.rs` 的 CPU 档取矩阵）。
//!
//! ## 四条要点落在哪
//!
//! 1. **按通道类型分离存储**：`translation` / `rotation` / `scale` 三组、每组三条 `Axis`，
//!    一条 `Axis` 内部再拆成四条连续数组（`offset / amp / rate / phase`）。没有「节点结构体」。
//! 2. **关键帧布局二选一**：`Axis::Keyed` 有 `FramePacked`（共享时间轴整块取用）与
//!    `PerNode`（每节点时间轴 + 窗口预取游标）两种布局。
//! 3. **静态/动态分层**：常量轴（旋转 = 0、缩放 = 1）`is_static()` 为真，直接不进循环；
//!    正弦轴里幅度为 0 的节点按「保持段」跳过。
//! 4. **输出到扁平变换缓冲**：`TransformBuffer` 的 `pos_*` 是连续 SoA、`model` 是连续 `Mat4`
//!    + 位图脏标记；只合成脏节点，下游一次顺序读。

use geom23_core::math::{Mat4, Quat, Vec3};

use crate::buffer::TransformBuffer;
use crate::channel::{Axis, Keyed, Wave};

/// 一次采样 / 合成的读数：面板「动画」那几行的数据源。
#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    /// 节点数。
    pub nodes: usize,
    /// 常量轴条数（被静态剥离、完全不进求值循环）。
    pub static_axes: u8,
    /// 动态轴条数（每帧要逐节点求值）。
    pub dynamic_axes: u8,
    /// 本帧被「保持段」跳过的 (轴, 节点) 次数。
    pub held: usize,
    /// 本帧被标脏的节点数（= 需要重合成、需要上传的节点数）。
    pub dirty: usize,
    /// 本帧实际合成的节点数。
    pub composed: usize,
}

/// 九轴通道组。
pub struct AnimBank {
    nodes: usize,
    /// 平移：X / Y / Z 三条独立通道（不是三个 `Vec3`——那又回到逐对象聚合了）。
    pub translation: [Axis; 3],
    /// 旋转：欧拉三分量，静态时整批 `Quat::IDENTITY`。
    pub rotation: [Axis; 3],
    /// 缩放：静态时整批 `Vec3::ONE`。
    pub scale: [Axis; 3],
    buffer: TransformBuffer,
    /// 可能移动的节点序号（空 = 全部节点都可能动）。
    ///
    /// 装配时算一次：有保持段时，判脏循环只走这张表，不再扫全表。
    movers: Vec<u32>,
    /// 旋转 / 缩放是否整批常量（合成快速路径的判据）。
    rigid: bool,
    report: Report,
    /// 上一次采样的时间：同一个 t 再来一次不算脏（暂停 / 同一帧重复采样）。
    last_t: Option<f32>,
}

impl AnimBank {
    /// 建 `nodes` 个节点的通道组：九轴全常量（平移 0、旋转 0、缩放 1）。
    pub fn new(nodes: usize) -> Self {
        let mut bank = Self {
            nodes,
            translation: [
                Axis::constant(0.0),
                Axis::constant(0.0),
                Axis::constant(0.0),
            ],
            rotation: [
                Axis::constant(0.0),
                Axis::constant(0.0),
                Axis::constant(0.0),
            ],
            scale: [Axis::constant(1.0), Axis::constant(1.0), Axis::constant(1.0)],
            buffer: TransformBuffer::new(nodes),
            movers: Vec::new(),
            rigid: true,
            report: Report {
                nodes,
                static_axes: 9,
                dynamic_axes: 0,
                held: 0,
                dirty: 0,
                composed: 0,
            },
            last_t: None,
        };
        bank.refresh_report();
        bank
    }
    pub fn nodes(&self) -> usize {
        self.nodes
    }

    /// 整组换成正弦平移（`translation` 三轴），旋转 / 缩放保持常量。
    ///
    /// 参数是三条轴各自的 `(偏置, 幅度, 角速度, 相位)` 逐节点表。长度按 `nodes` 截断。
    pub fn set_translation_waves(&mut self, x: &Wave, y: &Wave, z: &Wave) {
        self.translation = [Axis::Wave(x.clone()), Axis::Wave(y.clone()), Axis::Wave(z.clone())];
        self.last_t = None;
        self.movers = self.union_movers();
        self.sync_static();
        self.refresh_report();
    }

    /// 三条平移轴「可能移动」的节点并集（空 = 全部节点都可能动）。
    ///
    /// 只在装配时算一次：判脏循环靠它避开保持段。三条轴全都全动时返回空表，
    /// 让循环退回顺序扫描（顺序比走序号表快）。
    fn union_movers(&self) -> Vec<u32> {
        let mut all = true;
        let mut masks: Vec<u8> = vec![0; self.nodes];
        for axis in &self.translation {
            match axis.dynamic_nodes() {
                Some(list) => {
                    if list.len() != self.nodes {
                        all = false;
                    }
                    for &i in list {
                        if let Some(slot) = masks.get_mut(i as usize) {
                            *slot = 1;
                        }
                    }
                }
                // 常量轴对「谁在动」没有贡献。
                None => {}
            }
        }
        if all {
            return Vec::new();
        }
        masks
            .iter()
            .enumerate()
            .filter(|(_, m)| **m == 1)
            .map(|(i, _)| i as u32)
            .collect()
    }

    /// 换成关键帧平移（三轴共用一种布局）。
    pub fn set_translation_keyed(&mut self, x: Keyed, y: Keyed, z: Keyed) {
        self.translation = [Axis::Keyed(x), Axis::Keyed(y), Axis::Keyed(z)];
        self.last_t = None;
        self.sync_static();
        self.refresh_report();
    }

    /// 把「这段时间不会变的取值」**一次性**写进扁平缓冲：写完就与求值循环无关了。
    ///
    /// 两类节点：整条轴是常量的（`Static`），以及动态轴里的**保持段**（幅度 0）。
    /// 只有装配（换曲线 / 改容量）时才调用；每帧不做，这才叫「剥离」。
    fn sync_static(&mut self) {
        for axis_index in 0..3 {
            let axis = &self.translation[axis_index];
            let out = match axis_index {
                0 => &mut self.buffer.pos_x,
                1 => &mut self.buffer.pos_y,
                _ => &mut self.buffer.pos_z,
            };
            if axis.is_static() {
                for (i, slot) in out.iter_mut().enumerate() {
                    *slot = axis.static_value(i);
                }
            } else if let Some(held) = axis.held_nodes() {
                // 保持段：这些节点在这一轴上永远等于偏置，写一次就够。
                for &node in held {
                    let i = node as usize;
                    if let Some(slot) = out.get_mut(i) {
                        *slot = axis.static_value(i);
                    }
                }
            }
        }
        if self.rotation.iter().all(Axis::is_static) {
            for i in 0..self.nodes {
                let (rx, ry, rz) = (
                    self.rotation[0].static_value(i),
                    self.rotation[1].static_value(i),
                    self.rotation[2].static_value(i),
                );
                self.buffer.rot[i] = Quat::from_axis_angle(Vec3::X, rx)
                    * Quat::from_axis_angle(Vec3::Y, ry)
                    * Quat::from_axis_angle(Vec3::Z, rz);
            }
        }
        if self.scale.iter().all(Axis::is_static) {
            for i in 0..self.nodes {
                self.buffer.scale[i] = Vec3::new(
                    self.scale[0].static_value(i),
                    self.scale[1].static_value(i),
                    self.scale[2].static_value(i),
                );
            }
        }
    }

    /// 平移 X 轴（只换一条，测试与增量改曲线用）。
    pub fn translation_axis_mut(&mut self, axis: usize) -> &mut Axis {
        &mut self.translation[axis.min(2)]
    }

    /// 统计静态轴条数，并判断能否走「纯平移」快速合成路径。
    fn refresh_report(&mut self) {
        let mut static_axes = 0u8;
        for axis in self
            .translation
            .iter()
            .chain(self.rotation.iter())
            .chain(self.scale.iter())
        {
            if axis.is_static() {
                static_axes += 1;
            }
        }
        self.report.nodes = self.nodes;
        self.report.static_axes = static_axes;
        self.report.dynamic_axes = 9 - static_axes;
        // 旋转/缩放只要有一条不是常量，就不能当纯平移处理。
        self.rigid = self.rotation.iter().all(Axis::is_static) && self.scale.iter().all(Axis::is_static);
    }

    /// 采样：把九条轴在 `t` 秒的取值**直接**写进扁平缓冲，并把会动的节点标脏。
    ///
    /// 三件事刻意不做：
    ///
    /// 1. **不做中间缓冲**：求值结果直接落 `pos_x / pos_y / pos_z`。多一层暂存就多两趟
    ///    内存流（十万节点上是 0.8 MB 的白写），第一版就是这么写的，实测比逐对象聚合还慢。
    /// 2. **不逐节点比对**：正弦通道的节点每帧都在变，保持段在装配时就写好了常量——
    ///    「这一帧到底变没变」不需要再比一遍。
    /// 3. **常量轴不进循环**：`is_static()` 是 O(1)（装配期建好的序号表），三轴全静态时
    ///    这整段只剩一次 `mark_all`。
    ///
    /// 返回本次标脏的节点数。
    pub fn sample(&mut self, t: f32) -> usize {
        if self.last_t == Some(t) {
            // 同一时刻再采一次：没有任何节点会变，直接 0 脏。
            self.report.dirty = 0;
            self.report.held = 0;
            return 0;
        }
        let nodes = self.nodes;
        let mut held = 0usize;

        // 平移三轴：逐轴写进自己的那条连续数组。
        for axis_index in 0..3 {
            if self.translation[axis_index].is_static() {
                continue;
            }
            let out = match axis_index {
                0 => &mut self.buffer.pos_x,
                1 => &mut self.buffer.pos_y,
                _ => &mut self.buffer.pos_z,
            };
            held += self.translation[axis_index].eval_into(t, out);
        }

        // 旋转 / 缩放：静态轴在装配期就写好了，这里只处理动态轴。
        let mut rot_moved = false;
        for axis_index in 0..3 {
            if self.rotation[axis_index].is_static() {
                continue;
            }
            held += self.rotation[axis_index].eval_into(t, &mut self.buffer.rot_euler[axis_index]);
            rot_moved = true;
        }
        if rot_moved {
            for i in 0..nodes {
                let (rx, ry, rz) = (
                    self.buffer.rot_euler[0][i],
                    self.buffer.rot_euler[1][i],
                    self.buffer.rot_euler[2][i],
                );
                self.buffer.rot[i] = Quat::from_axis_angle(Vec3::X, rx)
                    * Quat::from_axis_angle(Vec3::Y, ry)
                    * Quat::from_axis_angle(Vec3::Z, rz);
            }
            // 旋转动了，后面 `compose` 就不能再走纯平移快速路径。
            self.rigid = false;
        }

        let mut scale_moved = false;
        for axis_index in 0..3 {
            if self.scale[axis_index].is_static() {
                continue;
            }
            held += self.scale[axis_index].eval_into(t, &mut self.buffer.scale_euler[axis_index]);
            scale_moved = true;
        }
        if scale_moved {
            for i in 0..nodes {
                self.buffer.scale[i] = Vec3::new(
                    self.buffer.scale_euler[0][i],
                    self.buffer.scale_euler[1][i],
                    self.buffer.scale_euler[2][i],
                );
            }
            self.rigid = false;
        }

        // 标脏：保持段永远不会变，只标「会动」的那些节点；全动时一个标志就够。
        if self.report.dynamic_axes == 0 {
            // 九条轴全是常量：这一帧没有任何节点需要重合成。
        } else if self.movers.is_empty() {
            self.buffer.dirty.mark_all();
        } else {
            for &node in &self.movers {
                self.buffer.dirty.mark(node as usize);
            }
        }

        self.last_t = Some(t);
        let dirty = self.buffer.dirty.count();
        self.report.held = held;
        self.report.dirty = dirty;
        dirty
    }

    /// 只合成脏节点（写 `buffer().model`），返回合成个数。
    pub fn compose(&mut self) -> usize {
        let composed = self.buffer.compose(self.rigid);
        self.report.composed = composed;
        composed
    }

    /// 整表重合成（容量变化、需要立即拿全量矩阵时用）。
    pub fn compose_all(&mut self) -> usize {
        self.buffer.mark_all_dirty();
        self.compose()
    }

    pub fn buffer(&self) -> &TransformBuffer {
        &self.buffer
    }

    pub fn report(&self) -> Report {
        self.report
    }

    /// 取第 `node` 个节点当前合成好的模型矩阵。
    pub fn model(&self, node: usize) -> Mat4 {
        self.buffer.model[node]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::KeyedLayout;

    /// 平移列就是第 4 列（列主序）。
    fn translation_of(m: Mat4) -> Vec3 {
        Vec3::new(m.cols[3][0], m.cols[3][1], m.cols[3][2])
    }

    /// 静态剥离：九条轴里六条（旋转三 + 缩放三）是常量，必须一条都不进求值循环；
    /// 三轴全静态的组连脏都不该有。
    #[test]
    fn static_axes_are_peeled_out() {
        let mut bank = AnimBank::new(4);
        let stats = bank.report();
        assert_eq!(stats.static_axes, 9);
        assert_eq!(stats.dynamic_axes, 0);
        // 全静态：采一次样也没有节点被动过，合成数为 0。
        assert_eq!(bank.sample(3.0), 0);
        assert_eq!(bank.compose(), 0);

        let z = Wave::from_parts(&[(0.0, 0.4, 0.5, 0.0); 4]);
        bank.set_translation_waves(&Wave::new(4), &Wave::new(4), &z);
        let stats = bank.report();
        // 旋转 + 缩放六条轴是常量，平移 X/Y 两条幅度为 0 的轴也随时间不变：一共剥离 8 条。
        assert_eq!(stats.static_axes, 8, "旋转 + 缩放六条常量轴该被剥离");
        assert_eq!(stats.dynamic_axes, 1);
        assert_eq!(bank.sample(1.0), 4);
        assert_eq!(bank.compose(), 4);
    }

    /// 通道化的采样必须和「逐节点套公式」逐节点一致（包括相位/角速度不同频）。
    #[test]
    fn bank_matches_scalar_formula() {
        let parts: Vec<(f32, f32, f32, f32)> = (0..5)
            .map(|i| (0.0, 0.1 + 0.05 * i as f32, 0.3 + 0.07 * i as f32, 0.37 * i as f32))
            .collect();
        let mut bank = AnimBank::new(5);
        let wave = Wave::from_parts(&parts);
        bank.set_translation_waves(&Wave::new(5), &Wave::new(5), &wave);
        for t in [0.0f32, 0.7, 3.3, 12.0] {
            bank.sample(t);
            bank.compose();
            for (i, &(_, amp, rate, phase)) in parts.iter().enumerate() {
                let want = amp * (t * rate + phase).sin();
                let got = translation_of(bank.model(i)).z;
                assert!((want - got).abs() < 1e-6, "t={t} i={i}: {want} vs {got}");
            }
        }
    }

    /// 两种关键帧布局必须同解：时间对齐用帧打包，时间不对齐用按通道存，结果要一致。
    #[test]
    fn keyed_layouts_agree() {
        let keys = vec![0.0f32, 1.0, 2.5, 4.0];
        // 节点 0：0 / 1 / 0 / -1；节点 1：全 2。
        let packed_values = vec![0.0, 1.0, 0.0, -1.0, 2.0, 2.0, 2.0, 2.0];
        // 按通道存：两条各自的时间轴（故意与共享轴不完全对齐），但采样点等价。
        let offsets = vec![0u32, 4, 8];
        let times = vec![0.0, 1.0, 2.5, 4.0, 0.0, 1.0, 2.5, 4.0];
        let values = packed_values.clone();

        let mut packed = Keyed::frame_packed(keys.clone(), packed_values);
        let mut per_node = Keyed::per_node(offsets, times, values);
        assert_eq!(packed.layout(), KeyedLayout::FramePacked);
        assert_eq!(per_node.layout(), KeyedLayout::PerNode);

        for t in [0.0f32, 0.5, 1.0, 1.75, 2.5, 3.9, 9.0] {
            let mut a = [0.0f32; 2];
            let mut b = [0.0f32; 2];
            packed.eval_into(t, &mut a);
            per_node.eval_into(t, &mut b);
            for i in 0..2 {
                assert!((a[i] - b[i]).abs() < 1e-6, "t={t} i={i}: {a:?} vs {b:?}");
            }
        }
    }

    /// 窗口预取游标只前进：时间单调推进时不许回到头重扫，且取值仍正确。
    #[test]
    fn per_node_cursor_only_moves_forward() {
        let offsets = vec![0u32, 5];
        let times = vec![0.0, 1.0, 2.0, 3.0, 4.0];
        let values = vec![0.0, 10.0, 20.0, 30.0, 40.0];
        let mut keyed = Keyed::per_node(offsets, times, values);
        let mut out = [0.0f32; 1];
        let mut last = 0.0f32;
        for t in [0.0f32, 1.5, 2.5, 3.5, 4.0] {
            keyed.eval_into(t, &mut out);
            assert!(out[0] >= last - 1e-6, "单调推进时间上取值必须单调（t={t}）");
            last = out[0];
        }
        // 回放（时间倒退）时游标从头找，不能算错。
        keyed.eval_into(0.5, &mut out);
        assert!((out[0] - 5.0).abs() < 1e-5, "倒退后必须重算出 5.0，实数 {}", out[0]);
    }

    /// 「保持段」跳过：幅度为 0 的节点被计入 `held`，不为它算 sin，取值恒为偏置。
    #[test]
    fn hold_segments_are_skipped() {
        let wave = Wave::from_parts(&[
            (1.0, 0.0, 1.0, 0.0),
            (1.0, 0.5, 1.0, 0.0),
            (1.0, 0.0, 1.0, 0.0),
            (1.0, 0.5, 1.0, 0.0),
        ]);
        let mut bank = AnimBank::new(4);
        bank.set_translation_waves(&wave, &Wave::new(4), &Wave::new(4));
        bank.sample(1.0);
        assert_eq!(bank.report().held, 2, "两个保持段节点该被跳过");
        assert_eq!(bank.buffer().pos_x[0], 1.0);
        assert_eq!(bank.buffer().pos_x[2], 1.0);
        assert!((bank.buffer().pos_x[1] - (1.0 + 0.5 * 1.0f32.sin())).abs() < 1e-6);
    }

    /// 脏标记：同一时刻再采一次 = 0 脏、0 合成；时间变了才重新合成。
    #[test]
    fn dirty_only_when_time_changes() {
        let mut bank = AnimBank::new(8);
        let z = Wave::from_parts(&[(0.0, 0.4, 0.5, 0.0); 8]);
        bank.set_translation_waves(&Wave::new(8), &Wave::new(8), &z);
        assert_eq!(bank.sample(2.0), 8);
        assert_eq!(bank.compose(), 8);
        // 同一个 t：没有任何节点会变。
        assert_eq!(bank.sample(2.0), 0);
        assert_eq!(bank.compose(), 0);
        // 换一个 t：又全是脏的。
        assert_eq!(bank.sample(2.5), 8);
    }

    /// 纯平移快速路径必须和完整 TRS 同解；非刚体（旋转也在动）时必须走完整 TRS。    #[test]
    fn fast_path_equals_full_trs() {
        let parts = vec![(0.3f32, 0.4, 0.5, 0.2), (-0.7, 0.2, 0.9, 1.1)];
        let wave = Wave::from_parts(&parts);

        let mut fast = AnimBank::new(2);
        fast.set_translation_waves(&Wave::new(2), &Wave::new(2), &wave);
        fast.sample(1.3);
        fast.compose();
        for (i, &(offset, amp, rate, phase)) in parts.iter().enumerate() {
            let want = Mat4::translation(Vec3::new(0.0, 0.0, offset + amp * (1.3 * rate + phase).sin()));
            for c in 0..4 {
                for r in 0..4 {
                    let (a, b) = (fast.model(i).cols[c][r], want.cols[c][r]);
                    assert!((a - b).abs() < 1e-6, "i={i} c={c} r={r}: {a} vs {b}");
                }
            }
        }

        // 旋转也在动 → 不能当纯平移：合成必须落回完整 TRS。
        let mut full = AnimBank::new(2);
        full.set_translation_waves(&Wave::new(2), &Wave::new(2), &wave);
        let spin = Wave::from_parts(&[(0.0, 0.3, 0.4, 0.0), (0.0, 0.3, 0.4, 0.5)]);
        full.rotation[1] = Axis::Wave(spin.clone());
        full.refresh_report();
        full.sample(1.3);
        full.compose();
        for i in 0..2 {
            let (offset, amp, rate, phase) = parts[i];
            let ry = 0.3 * (1.3f32 * 0.4 + spin.phase()[i]).sin();
            let want = Mat4::from_trs(
                Vec3::new(0.0, 0.0, offset + amp * (1.3 * rate + phase).sin()),
                Quat::from_axis_angle(Vec3::Y, ry),
                Vec3::ONE,
            );
            for c in 0..4 {
                for r in 0..4 {
                    let (a, b) = (full.model(i).cols[c][r], want.cols[c][r]);
                    assert!((a - b).abs() < 1e-6, "full i={i} c={c} r={r}: {a} vs {b}");
                }
            }
        }
    }

    /// 规模对照（手动跑）：
    /// `cargo test --release -p geom23-anim --offline -- --ignored --nocapture bench_100k`
    ///
    /// 十万节点、三轴正弦，比较「逐对象聚合（每节点算一个 `Mat4`）」与「通道化 SoA +
    /// 扁平缓冲」。两个实现算的是同一批数字，差别只在数据组织。
    #[test]
    #[ignore]
    fn bench_100k() {
        use std::time::Instant;
        let nodes = 100_000usize;
        let parts: Vec<(f32, f32, f32, f32)> = (0..nodes)
            .map(|i| {
                let f = i as f32 * 0.0001;
                (0.0, 0.18 + 0.24 * (f * 7.1).sin().abs(), 0.30 + 0.25 * (f * 3.3).cos().abs(), f * 2.399)
            })
            .collect();

        // A：逐对象聚合——每个节点三个散字段，算完写回自己的矩阵。
        let old_loop = |parts: &[(f32, f32, f32, f32)], frames: usize| -> f64 {
            let mut out: Vec<Mat4> = vec![Mat4::IDENTITY; parts.len()];
            let start = Instant::now();
            for step in 0..frames {
                let t = 1.7 + step as f32 * 0.016;
                for (i, &(offset, amp, rate, phase)) in parts.iter().enumerate() {
                    let y = if amp == 0.0 {
                        offset
                    } else {
                        offset + amp * (t * rate + phase).sin()
                    };
                    out[i] = Mat4::translation(Vec3::new(0.0, 0.0, y));
                }
            }
            std::hint::black_box(&out);
            start.elapsed().as_secs_f64() * 1000.0 / frames as f64
        };

        let new_loop = |wave: &Wave, frames: usize| -> f64 {
            let mut bank = AnimBank::new(nodes);
            bank.set_translation_waves(&Wave::new(nodes), &Wave::new(nodes), wave);
            let mut t_sample = 0.0f64;
            let mut t_compose = 0.0f64;
            let start = Instant::now();
            for step in 0..frames {
                let t = 1.7 + step as f32 * 0.016;
                let a = Instant::now();
                bank.sample(t);
                t_sample += a.elapsed().as_secs_f64();
                let b = Instant::now();
                bank.compose();
                t_compose += b.elapsed().as_secs_f64();
            }
            let total = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
            println!(
                "    通道化内部：采样 {:.3} ms + 合成 {:.3} ms",
                t_sample * 1000.0 / frames as f64,
                t_compose * 1000.0 / frames as f64
            );
            std::hint::black_box(bank.buffer());
            total
        };

        let wave = Wave::from_parts(&parts);

        // 标定：单看 `sin` 与单看矩阵写入各要多少（用来判断下面两个实现的差值是不是真的）。
        {
            let mut acc = vec![0.0f32; nodes];
            let s = Instant::now();
            for frame in 0..50 {
                let t = 1.7 + frame as f32 * 0.016;
                for (i, slot) in acc.iter_mut().enumerate() {
                    *slot = (t * 0.5 + i as f32 * 0.001).sin();
                }
            }
            std::hint::black_box(&acc);
            println!("  标定：纯 sin 10 万节点 {:.3} ms/帧", s.elapsed().as_secs_f64() * 1000.0 / 50.0);
        }
        {
            let mut out = vec![Mat4::IDENTITY; nodes];
            let s = Instant::now();
            for _ in 0..50 {
                for (i, slot) in out.iter_mut().enumerate() {
                    *slot = Mat4::translation(Vec3::new(0.0, 0.0, i as f32));
                }
            }
            std::hint::black_box(&out);
            println!("  标定：纯矩阵写 10 万节点 {:.3} ms/帧", s.elapsed().as_secs_f64() * 1000.0 / 50.0);
        }

        {
            // 标定：SoA 四数组的 sin 循环（不动任何其它结构，只看数据布局本身贵不贵）。
            let mut out = vec![0.0f32; nodes];
            let (o, a, r, p) = (wave.offset(), wave.amp(), wave.rate(), wave.phase());
            let s = Instant::now();
            for frame in 0..50 {
                let t = 1.7 + frame as f32 * 0.016;
                for i in 0..nodes {
                    out[i] = o[i] + a[i] * (t * r[i] + p[i]).sin();
                }
            }
            std::hint::black_box(&out);
            println!("  标定：SoA 4 数组 sin 10 万节点 {:.3} ms/帧", s.elapsed().as_secs_f64() * 1000.0 / 50.0);
        }

        let aos_ms = old_loop(&parts, 50);
        let soa_ms = new_loop(&wave, 50);
        println!(
            "全动 10 万节点/帧：逐对象聚合 {aos_ms:.3} ms → 通道化 {soa_ms:.3} ms（{:.2}×）",
            aos_ms / soa_ms
        );

        // B：只有 1% 的节点在动（真实资产常态：七成以上通道是保持段）。
        let mut sparse = parts.clone();
        for (i, part) in sparse.iter_mut().enumerate() {
            if i % 100 != 0 {
                part.1 = 0.0;
            }
        }
        let sparse_wave = Wave::from_parts(&sparse);
        let aos_sparse = old_loop(&sparse, 50);
        let soa_sparse = new_loop(&sparse_wave, 50);
        println!(
            "1% 动态 10 万节点/帧：逐对象聚合 {aos_sparse:.3} ms → 通道化 {soa_sparse:.3} ms（{:.1}×）",
            aos_sparse / soa_sparse
        );

        // 结果必须逐节点一致（否则快得没意义）。
        let mut bank = AnimBank::new(nodes);
        bank.set_translation_waves(&Wave::new(nodes), &Wave::new(nodes), &sparse_wave);
        let t = 1.7 + 49.0 * 0.016;
        bank.sample(t);
        bank.compose();
        for i in [0usize, 1, 777, nodes - 1] {
            let (offset, amp, rate, phase) = sparse[i];
            let want = offset + amp * (t * rate + phase).sin();
            let got = bank.buffer().model[i].cols[3][2];
            assert!((want - got).abs() < 1e-4, "i={i}: {want} vs {got}");
        }
    }
}

