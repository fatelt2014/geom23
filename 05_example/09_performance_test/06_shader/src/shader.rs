// 代码风格鸿蒙化
// 纯 Rust 声明：本文件不碰 USD、窗口与渲染——只写「这张着色器叫什么、挂哪份定义」。
//! 是什么：本案的**着色器名字声明**——材质「表面」这一格写的两个名字：
//!   - `geom23Glow`：右二那颗青绿半透明球，定义在 `defs/glow.sdr`（`SHADER_ASSET` 指向同名的审阅产物）；
//!   - `geom23Custom`：右一那颗暖紫微发光半透球，定义在 `defs/custom.sdr`。
//!
//! 参数和返回：`SHADER_ID` / `CUSTOM_ID`（定义 id，也是 USD 层 `uniform token info:id`）、
//!   `SHADER_ASSET`（产物路径，相对仓库根；装配层按它找定义，`defs/*.sdr` 的 `sourceAsset` 同名）。
//! 一般用法：由 `stage.rs` 引用；改观感改 `defs/*.sdr` 的数字，不改这里。
//! 用在案例：05_example/09_performance_test/06_shader。
//!
//! 与 V2 的差别：V2 的 `shader.rs` 用 `geom23_shader_lang` 的表达式图写四张模板（`pbr` / `lambert` /
//!   `emissive` / 自定义），`--emit-shader` 再翻成 `shader/*.frag|*.vert`（GLSL ES 3.00）。V3 还没有
//!   着色器语言产品，这里只保留两份名字声明；`shader/` 下六份文件是 V2 产物原样搬来的**审阅参考**，
//!   V3 视口（CPU 路径追踪）不执行 GLSL，观感按 `defs/*.sdr` 的五通道参数折成路径追踪材质。
//!
//! # 十行提醒（V3 缺的 API，已记协作看板）
//!
//! ```text
//! 1  着色器语言产品（V2 `03_product/shader/lang`：表达式图 → GLSL ES 3.00）：V3 无 `geom23_shader_lang`
//! 2  V2 `--emit-shader <dir>`（写 `*.frag` / `*.vert` / 公共 ABI `glow.vert`）：V3 未迁，`shader/` 为 V2 产物
//! 3  V3 视口不执行 GLSL：`shader/*.frag` 只作审阅参考，实际出图走 `geom23_soft::path` 路径追踪
//! 4  V3 路径追踪无边缘光 / 无 bloom 光晕：`geom23Glow` 的「自发光 × 边缘光」折成 emissive 常量 + 随机透明
//! 5  V3 材质只有五通道（base_color / metallic / roughness / opacity / emissive）：无贴图 / 法线输入
//! 6  `defs/*.sdr` 的 `[graph]` 段未实现：引擎 `stage::sdr` 只读顶层 `id` / `sourceAsset` 与 `[inputs]` 五键
//! 7  V2 `Preview::pbr/lambert/emissive` 快速档与着色器档的差别只在 USD `info:id` 与参数表
//! 8  着色器输入名以 `defs/*.sdr` 为准（与 `UsdPreviewSurface` 的 `inputs:*` 同名同义）
//! 9  V2 的砖纹贴图（`07_assets`）不进 V3 画面：路径追踪材质无贴图通道
//! 10 案例 `main` 逐字同形（只有配置数据不同）：`Studio::new → .size → .with_perf_panel → 案例配置 → .boot`
//! ```

/// ─────────────────────────────────────────────────────────────────────────────
/// ① 名字：**这张着色器叫什么**（USD 层里材质「表面」写的就是它）。
/// ─────────────────────────────────────────────────────────────────────────────
/// 同一个名字出现在三处，都从这一行出发：
///   1. 案例侧 `stage.material(material_name, SHADER_ASSET, None)` —— 表面给产物文件；
///   2. 层里 `def Shader` 的 `uniform token info:id = "geom23Glow"`；
///   3. 定义文件 `defs/glow.sdr` 的 `id`（输入表与默认值在那儿）。
///
/// 为什么单独拎出来：三处任一处写错，定义查不到就会在 `Stage::build` 报错（V3 不静默回退缺省）。
pub const SHADER_ID: &str = "geom23Glow";

/// 自定义那张的名字：定义 `defs/custom.sdr` 的 `id`，也是层里 `info:id` 的值。
pub const CUSTOM_ID: &str = "geom23Custom";

/// **产物路径**（相对仓库根）：V2 `--emit-shader` 写过的那一份片元，`defs/glow.sdr` 的 `sourceAsset`
/// 与它同名；引擎 `stage::sdr::find_def` 按「id / sourceAsset / 文件名 / id = 文件主干」任一匹配到定义。
pub const SHADER_ASSET: &str = "05_example/09_performance_test/06_shader/shader/geom23Glow.frag";
