// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**光线追踪-V2 对外暴露的全部参数**（一张表，V2 自己的口径，不改 V1 那 77 行）。
//!
//! 参数和返回：`ROWS`（`Row` = key / 标签 / 默认 / min / max / 单位 / 只读）、`GROUPS`（节标题 + 行数）。
//!
//! 一般用法：`plugin.rs` 的 `params()` / `set_param()` / `groups()` 全部读这里；案例不抄这张表
//!   V2 与 V1 是两台渲染器，**各一份**参数集：同名键（`bounces`）语义相同但量程各自定。
//!
//! 只读行（`readonly: true`）是读数不是旋钮：V2 的调试视图切换走 `sub`，不走参数行。
/// 参数行 `(key, 标签, 默认, min, max, 单位, 只读)`。
pub type Row = (&'static str, &'static str, f32, f32, f32, &'static str, bool);
pub const ROWS: &[Row] = &[
    ("bounces", "弹射上限", 8.0, 1.0, 16.0, "", false),
    ("diffuse_max", "漫反射上限", 4.0, 0.0, 8.0, "", false),
    ("specular_max", "镜面上限", 8.0, 0.0, 16.0, "", false),
    ("light_samples", "灯光采样", 4.0, 1.0, 16.0, "", false),
    ("shadow_taps", "软影 taps", 4.0, 1.0, 16.0, "", false),
    ("rr_start", "轮盘赌起点", 3.0, 0.0, 8.0, "", false),
    ("rr_min", "RR 下限", 0.05, 0.01, 0.5, "", false),
    ("rr_max", "RR 上限", 0.95, 0.5, 1.0, "", false),
    ("firefly", "火焰抑制", 8.0, 0.0, 32.0, "", false),
    ("clip", "贡献裁剪", 0.0, 0.0, 1.0, "", false),
    ("mis", "MIS", 1.0, 0.0, 1.0, "开关", false),
    ("nee", "显式光源采样", 1.0, 0.0, 1.0, "开关", false),
    ("diffuse_on", "漫反射", 1.0, 0.0, 1.0, "开关", false),
    ("specular_on", "镜面", 1.0, 0.0, 1.0, "开关", false),
    ("two_sided", "双面", 1.0, 0.0, 1.0, "开关", false),
    ("smooth_normal", "平滑法线", 1.0, 0.0, 1.0, "开关", false),
    ("aperture", "光圈", 0.0, 0.0, 0.3, "", false),
    ("focus_dist", "对焦距离", 5.0, 1.0, 30.0, "m", false),
    ("shutter", "快门", 0.0, 0.0, 1.0, "", false),
    ("spp", "每轮样本", 1.0, 1.0, 16.0, "", false),
    ("target_rounds", "迭代次数", 256.0, 1.0, 4096.0, "", false),
    ("#rounds", "已完成迭代", 0.0, 0.0, 0.0, "只读", true),
    ("#rays", "累计射线", 0.0, 0.0, 0.0, "只读", true),
    ("#covered", "覆盖像素", 0.0, 0.0, 0.0, "只读", true),
];
pub const GROUPS: &[(&str, usize)] = &[
    ("S0.弹射与路径", 9),
    ("S1.采样", 4),
    ("S2.法线与相机", 5),
    ("S3.累积", 3),
    ("99.诊断读数", 3),
];
