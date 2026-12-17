// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**扁平变换缓冲**——求值结果的落点：每条通道一条连续数组 + 一个位图脏标记。
//!
//! 参数和返回：`sample` 阶段写 `pos_*` / `rot` / `scale`，`compose` 阶段只把**脏节点**
//! 合成进 `model`（一份连续的 `Mat4` 数组）；下游按 `Mat4` 顺序批量消费。
//! 一般用法：由 [`crate::AnimBank`] 持有，案例侧只读 `model` 与 `dirty_indices`。
//! 用在案例：`demo_geometry_pipeline` 的 CPU 档把 `model` 直接喂给 `Item::model`。
//!
//! ## 为什么不写回场景图节点
//!
//! 「求值 → 写回每个对象自己的 `transform` 字段」是逐对象聚合的老路：写入是散的（每个节点
//! 一个缓存行），下游还得再遍历一次场景图把它们收集起来。这里改成**求值即写扁平数组**：
//! 下标就是节点序号，下游一次顺序读、一次批量提交，中间没有任何指针跳转。
//!
//! 脏标记的意义也不是省几次加法，而是**省掉「没变的节点」的合成与上传**：暂停时、容量为 0 的
//! 保持段、静态节点，全都可以不进 `compose`，下游也就不会为它们重算矩阵或重传实例数据。

use geom23_core::math::{Mat4, Quat, Vec3};

/// 位图脏标记：本 crate 只借位，实现在 [`geom23_core::dirty`]。
///
/// 为什么不留自己的一份：BVH 的 refit 决策、世界合成的子树标记、可见性的包围体过期
/// 问的是同一个问题（「谁变了」）。三处各写一份就会出现三种「全脏」表示法，跨段交接必错一处。
/// 这里保持 `DirtySet` 这个名字（`crate::DirtySet` 仍然可用），只是定义搬到 core。
pub use geom23_core::dirty::DirtySet;

/// 扁平变换缓冲：求值结果与合成结果各留一份，都不回写场景对象。
#[derive(Clone, Debug, Default)]
pub struct TransformBuffer {
    /// 平移三分量各一条连续数组（SoA）：通道求值直接写这里，不做 AoS 转置。
    pub pos_x: Vec<f32>,
    pub pos_y: Vec<f32>,
    pub pos_z: Vec<f32>,
    /// 姿态与缩放（通常整批是常量：`IDENTITY` / `ONE`）。
    pub rot: Vec<Quat>,
    pub scale: Vec<Vec3>,
    /// 欧拉三分量的求值落点（动态姿态/缩放时用；常量时一直是 0 / 1，不参与循环）。
    pub rot_euler: [Vec<f32>; 3],
    pub scale_euler: [Vec<f32>; 3],
    /// 合成产物：下游批量消费的那一份（连续 `Mat4`）。
    pub model: Vec<Mat4>,
    /// 脏节点位图：只有被标脏的节点会被 `compose` 重算。
    pub dirty: DirtySet,
    /// 上一次合成的节点序号（复用缓冲）。
    pub composed: Vec<u32>,
}

impl TransformBuffer {
    pub fn new(nodes: usize) -> Self {
        Self {
            pos_x: vec![0.0; nodes],
            pos_y: vec![0.0; nodes],
            pos_z: vec![0.0; nodes],
            rot: vec![Quat::IDENTITY; nodes],
            scale: vec![Vec3::ONE; nodes],
            rot_euler: [vec![0.0; nodes], vec![0.0; nodes], vec![0.0; nodes]],
            scale_euler: [vec![1.0; nodes], vec![1.0; nodes], vec![1.0; nodes]],
            model: vec![Mat4::IDENTITY; nodes],
            dirty: DirtySet::new(nodes),
            composed: Vec::new(),
        }
    }

    pub fn nodes(&self) -> usize {
        self.model.len()
    }

    /// 整表重算（改容量、跳时间轴这类「不能靠增量」的场合）。
    pub fn mark_all_dirty(&mut self) {
        self.dirty.mark_all();
    }

    /// 合成：只写脏节点。
    ///
    /// `pure_translation` 为真（姿态与缩放整批都是常量单位值）时走快速路径：
    /// 直接填平移列，**不做四元数→矩阵、也不做三次列乘**。这是「静态通道剥离」落到
    /// 合成阶段的那一半收益——老路径每个节点都按 `from_trs` 走一遍完整 TRS。
    ///
    /// 返回本次合成的节点数。
    pub fn compose(&mut self, pure_translation: bool) -> usize {
        if self.dirty.is_empty() {
            self.composed.clear();
            return 0;
        }
        // 整批脏：直接顺序走一遍，取下标这一步整个省掉（也不产生一次 `Vec<u32>` 写）。
        if self.dirty.is_all() {
            let n = self.nodes();
            if pure_translation {
                let (px, py, pz) = (&self.pos_x, &self.pos_y, &self.pos_z);
                for i in 0..n {
                    self.model[i] = Mat4::translation(Vec3::new(px[i], py[i], pz[i]));
                }
            } else {
                for i in 0..n {
                    let t = Vec3::new(self.pos_x[i], self.pos_y[i], self.pos_z[i]);
                    self.model[i] = Mat4::from_trs(t, self.rot[i], self.scale[i]);
                }
            }
            self.composed.clear();
            let done = self.dirty.count();
            self.dirty.clear();
            return done;
        }
        let mut dirty = std::mem::take(&mut self.composed);
        self.dirty.collect(&mut dirty);
        for &node in &dirty {
            let i = node as usize;
            let t = Vec3::new(self.pos_x[i], self.pos_y[i], self.pos_z[i]);
            self.model[i] = if pure_translation {
                Mat4::translation(t)
            } else {
                Mat4::from_trs(t, self.rot[i], self.scale[i])
            };
        }
        self.dirty.clear();
        self.composed = dirty;
        self.composed.len()
    }
}
