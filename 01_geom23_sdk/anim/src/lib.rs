// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**属性动画 SDK**——把「逐对象聚合」的变换动画改成「按通道类型连续打包 + 静态动态
//!   分层 + 扁平输出」的一套数据结构。
//!
//! 参数和返回：见 [`AnimBank`]：`sample(t)` 采样、`compose()` 只合成脏节点、`buffer()` 给下游。
//! 一般用法：
//! ```no_run
//! use geom23_anim::{AnimBank, Wave};
//! let mut bank = AnimBank::new(2);
//! let z = Wave::from_parts(&[(0.0, 0.4, 0.5, 0.0), (0.0, 0.2, 0.3, 1.7)]);
//! bank.set_translation_waves(&Wave::new(2), &Wave::new(2), &z);
//! bank.sample(1.5);
//! bank.compose();
//! let m = bank.model(0);
//! ```
//! 用在案例：`demo_geometry_pipeline`（五十万立方体的缓慢浮动：CPU 档走本 crate，GPU 档走顶点着色器）。
//!
//! ## 四条要点
//!
//! 1. **按通道类型分离存储**：`position` / `rotation` / `scale` 各一组，组内每条轴再拆成
//!    四条连续数组（偏置 / 幅度 / 角速度 / 相位）。求值循环读到的是连续数组，可以向量化；
//!    换成「每节点一个 `{phase, amp, rate}` 结构体」就是散访存，也是老路径慢在哪。
//! 2. **关键帧布局二选一**：时间对齐的走 [`KeyedLayout::FramePacked`]（共享时间轴，整块取用）；
//!    时间不对齐的走 [`KeyedLayout::PerNode`]（每节点时间轴 + 只前进的窗口预取游标）。
//! 3. **静态/动态分离**：常量轴（旋转 = 0、缩放 = 1）被 [`Axis::is_static`] 剥出求值循环；
//!    正弦轴里幅度为 0 的节点按「保持段」跳过；合成阶段还能整批走纯平移快速路径。
//! 4. **输出到扁平变换缓冲**：[`TransformBuffer`] 里是连续 SoA 位置 + 连续 `Mat4` + 位图脏标记，
//!    不写回场景图节点；下游按下标批量消费，只有脏节点会被重合成。
//!
//! ## 一句话
//!
//! 把「逐对象聚合」改成「按通道类型连续打包 + 静态动态分层 + 扁平输出」。

#![forbid(unsafe_code)]

pub mod bank;
pub mod buffer;
pub mod channel;
pub mod eval;

pub use bank::{AnimBank, Report};
pub use buffer::{DirtySet, TransformBuffer};
pub use channel::{Axis, Keyed, KeyedLayout, Wave};
pub use eval::EvalPack;
