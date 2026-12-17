// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**S1 求值的 GPU 交接包**——把九条通道里「能表达成正弦」的那部分，打包成
//!   一次 compute 派发能吃的扁平 `f32` 数组；通道布局的公式只写在这里。
//!
//! 参数和返回：`AnimBank::pack_eval(t)` → [`EvalPack`]；`EvalPack::data()` 交给 GPU；
//!   `channel_offset(nodes, axis, channel)` 是逐通道起点的唯一来源；`read_axis` 把内核回读的
//!   结果切回三轴。
//! 一般用法：
//! ```no_run
//! # use geom23_anim::AnimBank;
//! let bank = AnimBank::new(1024);
//! if let Some(pack) = bank.pack_eval(1.5) {
//!     let _floats: &[f32] = pack.data(); // 交给 gpu::anim_eval::AnimEvalJob::run
//! }
//! ```
//! 用在：`gpu_probe --stage anim`（与 CPU 求值比对）、GPU 档下 `demo_geometry_pipeline` 的解算通道。
//!
//! ## 布局（唯一口径）
//!
//! ```text
//! data[0] = t（秒）        data[1] = n（节点数，浮点写）
//! 之后 12 条连续数组，每条 n 个 f32，下标 = 2 + (axis*4 + channel)*n + i
//!   channel = 0 偏置 / 1 幅度 / 2 角速度 / 3 相位
//!   axis    = 0 x / 1 y / 2 z
//! ```
//!
//! 「轴优先、通道次之」不是随手定的：求值循环里同一个线程读同一节点的四条通道，
//! 三者相隔 `n` 个元素；换成「通道优先」也一样。真正的理由是**打包是逐轴的**——
//! 一次 `extend_from_slice` 写完一整条轴，四条数组顺序落，写的时候不需要跨轴跳。
//!
//! ## 为什么是 `Option`
//!
//! 只有 `Axis::Wave` 能被 GPU 侧的正弦内核表达。`Axis::Keyed`（关键帧插值）不在这个式子里，
//! 硬塞进去等于「静默换一条曲线」。所以遇到 `Keyed` 返回 `None`，调用方落回 CPU 求值——
//! 这正是 `02` §12.8 纪律 2 要求的「两条路能互换」，而不是「GPU 假装全能」。

use crate::bank::AnimBank;
use crate::channel::Axis;

/// 头部占几个 `f32`：`[t, n]`。
pub const HEADER: usize = 2;
/// 每条轴的通道数：偏置 / 幅度 / 角速度 / 相位。
pub const CHANNELS: usize = 4;
/// 轴数。
pub const AXES: usize = 3;

/// 某个通道数组在打包结果里的起点。
///
/// **公式只有这一处**。GPU 内核（`anim_eval.spv`）里是同一公式的整数版本，
/// 改这里必须重跑 `gen_spirv.py` 并跑 `gpu_probe --stage anim`——那里是跨语言的一致性验收。
pub fn channel_offset(nodes: usize, axis: usize, channel: usize) -> usize {
    HEADER + (axis * CHANNELS + channel) * nodes
}

/// 打包结果该有多少个 `f32`。
pub fn packed_floats(nodes: usize) -> usize {
    HEADER + AXES * CHANNELS * nodes
}

/// 一次求值的输入包（可跨帧复用同一块内存）。
#[derive(Clone, Debug, Default)]
pub struct EvalPack {
    nodes: usize,
    t: f32,
    data: Vec<f32>,
}

impl EvalPack {
    /// 空包（`nodes == 0`）。
    pub fn new(nodes: usize, t: f32) -> Self {
        Self {
            nodes,
            t,
            data: vec![0.0; packed_floats(nodes)],
        }
    }

    pub fn nodes(&self) -> usize {
        self.nodes
    }

    pub fn t(&self) -> f32 {
        self.t
    }

    /// 交给 GPU 的扁平数组（长度恒为 `packed_floats(nodes)`）。
    pub fn data(&self) -> &[f32] {
        &self.data
    }

    /// 头部 `[t, n]` + 全部通道的清零表（内容由 [`AnimBank::pack_eval`] 填）。
    fn clear_for(&mut self, nodes: usize, t: f32) {
        if self.nodes != nodes || self.data.len() != packed_floats(nodes) {
            self.nodes = nodes;
            self.data = vec![0.0; packed_floats(nodes)];
        } else {
            self.data.fill(0.0);
        }
        self.t = t;
        self.data[0] = t;
        self.data[1] = nodes as f32;
    }

    fn set_channel(&mut self, axis: usize, channel: usize, values: &[f32]) {
        let start = channel_offset(self.nodes, axis, channel);
        let n = self.nodes.min(values.len());
        self.data[start..start + n].copy_from_slice(&values[..n]);
    }

    /// 从 GPU 回读的结果里切出某条轴（`pos` 是三轴拼接，长度 `AXES * nodes`）。
    pub fn read_axis<'a>(pos: &'a [f32], nodes: usize, axis: usize) -> Option<&'a [f32]> {
        if pos.len() != AXES * nodes || axis >= AXES {
            return None;
        }
        Some(&pos[axis * nodes..(axis + 1) * nodes])
    }
}

impl AnimBank {
    /// 把「能表达成正弦」的通道打包成 GPU 求值输入；有 `Keyed` 轴时返回 `None`。
    ///
    /// 常量轴按「幅度 0、角速度 0、相位 0、偏置 = 常量值」打包：内核算出的就是那个常量，
    /// 不需要给 GPU 开一条「静态通道跳过」的支路——GPU 上少一次分支比拼一次浮点值钱。
    ///
    /// 结果与 `sample(t)` 逐节点一致（同一组公式），差别只在求值位置。
    pub fn pack_eval(&self, t: f32) -> Option<EvalPack> {
        self.pack_eval_into(EvalPack::default(), t)
    }

    /// 带复用缓冲的版本：每帧调时把上一帧的包传进来，避免重新分配。
    pub fn pack_eval_into(&self, mut pack: EvalPack, t: f32) -> Option<EvalPack> {
        let nodes = self.nodes();
        pack.clear_for(nodes, t);
        for (axis, channel) in self.translation.iter().enumerate() {
            match channel {
                Axis::Wave(wave) => {
                    pack.set_channel(axis, 0, wave.offset());
                    pack.set_channel(axis, 1, wave.amp());
                    pack.set_channel(axis, 2, wave.rate());
                    pack.set_channel(axis, 3, wave.phase());
                }
                Axis::Static(value) => {
                    pack.set_channel(axis, 0, &vec![*value; nodes]);
                }
                // 关键帧不在正弦式子里：交给 CPU，别在这里伪造曲线。
                Axis::Keyed(_) => return None,
            }
        }
        Some(pack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::Wave;

    /// 布局自洽：12 条数组刚好铺满，「轴优先」的下标可算。
    #[test]
    fn layout_is_exact_and_axis_major() {
        let nodes = 5usize;
        assert_eq!(channel_offset(nodes, 0, 0), HEADER);
        assert_eq!(channel_offset(nodes, 0, 3), HEADER + 3 * nodes);
        assert_eq!(channel_offset(nodes, 1, 0), HEADER + 4 * nodes);
        assert_eq!(channel_offset(nodes, 2, 3) + nodes, packed_floats(nodes));
    }

    /// 打包 → 独立重算必须与 `sample(t)` 一致（同一 `t`，逐节点 1e-6）。
    #[test]
    fn packed_values_match_cpu_sampling() {
        let parts = [
            (0.1f32, 0.5, 0.7, 0.0),
            (-0.2, 0.0, 1.1, 1.3),
            (0.3, 0.9, 0.2, 2.1),
        ];
        let mut bank = AnimBank::new(3);
        bank.set_translation_waves(
            &Wave::from_parts(&parts),
            &Wave::new(3),
            &Wave::from_parts(&[(-0.4, 0.6, 0.9, 0.5), (0.0, 0.0, 0.0, 0.0), (0.2, 0.3, 1.0, 0.0)]),
        );
        let t = 2.35f32;
        bank.sample(t);
        bank.compose();

        let pack = bank.pack_eval(t).expect("全正弦通道应能打包");
        assert_eq!(pack.data().len(), packed_floats(3));
        assert_eq!(pack.data()[0], t);
        assert_eq!(pack.data()[1], 3.0);

        // 独立按布局重算：off + amp * sin(t*rate + phase)。
        for axis in 0..AXES {
            let off = &pack.data()[channel_offset(3, axis, 0)..][..3];
            let amp = &pack.data()[channel_offset(3, axis, 1)..][..3];
            let rate = &pack.data()[channel_offset(3, axis, 2)..][..3];
            let phase = &pack.data()[channel_offset(3, axis, 3)..][..3];
            for i in 0..3 {
                let want = off[i] + amp[i] * (t * rate[i] + phase[i]).sin();
                let got = match axis {
                    0 => bank.buffer().pos_x[i],
                    1 => bank.buffer().pos_y[i],
                    _ => bank.buffer().pos_z[i],
                };
                assert!((want - got).abs() < 1e-6, "axis {axis} node {i}: {want} vs {got}");
            }
        }
    }

    /// 常量轴按「幅度 0」打包：GPU 上不必为静态通道写支路。
    #[test]
    fn static_axes_pack_as_zero_amplitude() {
        let mut bank = AnimBank::new(4);
        bank.set_translation_waves(
            &Wave::new(4),
            &Wave::new(4),
            &Wave::from_parts(&[(0.0, 0.4, 0.5, 0.0); 4]),
        );
        let pack = bank.pack_eval(1.0).unwrap();
        // x/y 是常量 0：偏置 0、幅度 0。
        assert!(pack.data()[channel_offset(4, 0, 1)..][..4].iter().all(|v| *v == 0.0));
        assert!(pack.data()[channel_offset(4, 1, 1)..][..4].iter().all(|v| *v == 0.0));
        // z 有幅度。
        assert!(pack.data()[channel_offset(4, 2, 1)..][..4].iter().all(|v| *v == 0.4));
    }

    /// 关键帧轴不许被悄悄当成正弦：直接拒绝，由调用方回 CPU。
    #[test]
    fn keyed_axes_refuse_to_pack() {
        let mut bank = AnimBank::new(2);
        bank.set_translation_keyed(
            crate::channel::Keyed::frame_packed(vec![0.0, 1.0], vec![0.0, 1.0, 2.0, 3.0]),
            crate::channel::Keyed::frame_packed(vec![0.0, 1.0], vec![0.0, 0.0, 0.0, 0.0]),
            crate::channel::Keyed::frame_packed(vec![0.0, 1.0], vec![0.0, 0.0, 0.0, 0.0]),
        );
        assert!(bank.pack_eval(0.5).is_none(), "关键帧不走 GPU 正弦通道");
    }

    /// 复用缓冲：第二次打包不换内存、不留上一帧的脏值。
    #[test]
    fn repacking_reuses_the_same_buffer_and_clears_it() {
        let mut bank = AnimBank::new(3);
        bank.set_translation_waves(
            &Wave::new(3),
            &Wave::new(3),
            &Wave::from_parts(&[(0.0, 0.4, 0.5, 0.0); 3]),
        );
        let first = bank.pack_eval(1.0).unwrap();
        let ptr = first.data().as_ptr();
        let second = bank.pack_eval_into(first, 9.0).unwrap();
        assert_eq!(second.data().as_ptr(), ptr, "长度不变时必须原地复用");
        assert_eq!(second.t(), 9.0);
        assert_eq!(second.data()[0], 9.0);
    }

    /// 回读切轴：三轴刚好铺满，越界给 None。
    #[test]
    fn read_axis_slices_the_three_axes() {
        let pos: Vec<f32> = (0..9).map(|i| i as f32).collect();
        assert_eq!(EvalPack::read_axis(&pos, 3, 0).unwrap(), &[0.0, 1.0, 2.0]);
        assert_eq!(EvalPack::read_axis(&pos, 3, 2).unwrap(), &[6.0, 7.0, 8.0]);
        assert!(EvalPack::read_axis(&pos, 3, 3).is_none());
        assert!(EvalPack::read_axis(&pos[..8], 3, 0).is_none());
    }
}
