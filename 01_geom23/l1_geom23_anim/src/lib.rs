//! `geom23_anim`：动画层（`01_geom23/l1_geom23_anim/动画.md`）。
//!
//! # 定位
//!
//! **只回答「在 t 时刻值是多少」。**
//! 播放控制界面、把值画出来、把值写回文档、骨骼蒙皮、音频，都不在本 crate。
//!
//! # 设计原则（`动画.md` §2）
//!
//! | 原则 | 落点 |
//! | --- | --- |
//! | 纯函数 | 求值只依赖时间与动画数据，[`eval`] 与 [`curve`] 里没有随机、没有缓存穿透 |
//! | 不读系统时钟 | 时间由外部传入（[`TimeCode`](time::TimeCode)）；唯一时间源是契约 `clock::Clock` |
//! | 数据与求值分离 | [`clip`] / [`track`] / [`curve`] / [`keyframe`] 可序列化，[`eval`] 无状态（缓存是加速件） |
//! | 2D 与 3D 共用一套曲线 | 插值只有 `Linear / Bezier / Hold / Step`（`Hold` 与 `Step` 同义），Adobe 手柄与 USD `linear / cubic / held` 同源 |
//!
//! # 目录与 `动画.md` 的对应
//!
//! `src` 按「`NN_` 序号 + 域」建文件夹，文件夹内再按 `NN_` 序号拆文件；
//! `lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦（与 `l0_geom23_contracts`、`l1_geom23_math` 一致）。
//!
//! | 文件夹 | `动画.md` 章节 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | — 公共底座（错误） | [`error`] |
//! | `01_time` | §7 时间与帧 | [`time`] |
//! | `02_curve` | §5 数据模型（关键帧 / 插值 / 缓动） | [`keyframe`] [`curve`] |
//! | `03_track` | §5 数据模型（属性路径 / 轨道） | [`property`] [`track`] |
//! | `04_clip` | §5 数据模型（片段）、§9 嵌套片段 | [`clip`] [`nested`] |
//! | `05_driven` | §8 驱动 | [`driven`] |
//! | `06_bake` | §9 烘焙与精简 | [`bake`] |
//! | `07_eval` | §6 求值流程 | [`eval`] [`parallel`] |
//! | `08_playback` | §3 `playback` 契约、§7 时间与帧 | [`playback`] |
//!
//! # 落地状态（`动画.md` §14）
//!
//! | 期 | 内容 | 状态 |
//! | --- | --- | --- |
//! | 一 | time + curve + track + clip：基本求值 | 已落地 |
//! | 二 | eval 缓存 + 驱动（含成环检测与拓扑序） | 已落地 |
//! | 三 | bake 烘焙 / 重采样 / 精简 | 已落地（精简为保形 RDP） |
//! | 四 | 与 2D 文档、3D 场景对接验收 | 未开始（需 `l4_geom23_2d` / `l4_geom23_3d`） |
//!
//! 库内补充的落地项（播放状态机、多层 + 嵌套烘焙 + 驱动展开、只读轨道、轨道并行入口、
//! 缓存命中统计、§13 验收）见 crate 根目录 `工作进度.md`，那是一份逐步打勾的清单，
//! 末尾附「`动画.md` 逐条 → 落点 → 证据」的复核表。
//!
//! # 依赖口径
//!
//! - **零第三方依赖**（`00_doc/需求与目标/02_安全性保障.md`）：错误类型手写 `Display` / `Error`。
//! - 只依赖 [`geom23_contracts`]（`anim` / `playback` / `curve` 的交换类型）与 [`geom23_math`]
//!   （缓动、贝塞尔、`slerp` 的算法）。不依赖 kernel、render、layers、scene3d（`动画.md` §10）。
//! - 时间一律秒（`00_doc/00_契约.md` §2.5）；[`time::FrameRate`] 只用于吸附与帧号换算。
//!
//! # 家族约定
//!
//! 四元数 `(w, x, y, z)` Hamilton、颜色线性非预乘（`00_doc/00_契约.md` §2.2 / §2.3）：
//! [`keyframe::KeyValue::Quat`] 与 [`keyframe::KeyValue::Color`] 直接复用 `contracts::base` 的量。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_time/01_time.rs"]
pub mod time;

#[path = "02_curve/01_keyframe.rs"]
pub mod keyframe;

#[path = "02_curve/02_curve.rs"]
pub mod curve;

#[path = "03_track/01_property.rs"]
pub mod property;

#[path = "03_track/02_track.rs"]
pub mod track;

#[path = "04_clip/01_clip.rs"]
pub mod clip;

#[path = "04_clip/02_nested.rs"]
pub mod nested;

#[path = "05_driven/01_driven.rs"]
pub mod driven;

#[path = "06_bake/01_bake.rs"]
pub mod bake;

#[path = "07_eval/01_eval.rs"]
pub mod eval;

#[path = "07_eval/02_parallel.rs"]
pub mod parallel;

#[path = "08_playback/01_playback.rs"]
pub mod playback;
