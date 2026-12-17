# egui 使用与升级

本文件是 `00_doc/00_必读/04_架构与依赖规则.md` §5 的**操作手册**，回答四个操作问题：**怎么用、哪里涉及、注意什么、升级时按什么顺序动哪里**。egui 隔离的**安全理由与六层规则**已统一移入 `00_doc/00_必读/02_安全性保障.md` §1.7；规则冲突时以 `02_安全性保障.md` §1.7 与 `04_架构与依赖规则.md` §5 为准，本文件不复述规则原文。

全文行号是 2026-12-12 的磁盘快照；改动后请按符号名（`Host::frame`、`to_raw_input` 等）定位，不要按行号跳。

## 1. 定位与分工

egui 在本仓只做一件事：**把控件树画成顶点网格，把输入翻译成它认识的形状**。它不上屏、不建窗、不抓输入、不管 DPI——这四件都归 `platform`。

| 归 egui | 不归 egui |
|---|---|
| 控件布局与外观（`Visuals`）、文字排版、网格化（`tessellate`） | 建窗、消息循环、DPI、输入采集 → `01_geom23_sdk/platform` |
| 事件语义（点击、悬停、拖动、焦点） | 上屏与合成 → `01_geom23_sdk/gpu` + `render` |
| 主题的最终渲染形态 | 主题的**定义**（语义色与间距 token）→ `ui/src/theme.rs` |

三个 crate 的边界一句话：`theme.rs` 定义 token（零 egui），`backend.rs` 把 token 翻成 egui 的 `Visuals`（唯一接触点），`bridge.rs` 把结果还原成自家 `Mesh` / `TextureUpload`（零 egui）。

## 2. 依赖链：谁把它打开

egui 不可能凭空进依赖图，要同时经过四道开关：

| 层 | 声明位置 | 内容 | 默认 |
|---|---|---|---|
| 依赖本体 | `01_geom23_sdk/ui/Cargo.toml` L38–39 | `egui = { version = "=0.38.0", optional = true, default-features = false, features = ["default_fonts"] }`，位于 `[target.'cfg(target_os = "windows")'.dependencies]` | — |
| crate feature | 同上 L8–17 | `default = ["egui"]`、`egui = ["dep:egui"]` | **开** |
| 工具包 | `02_geom23_toolkit/engine/Cargo.toml` | `ui = ["dep:geom23-ui", "render"]`，`geom23-ui` 为 optional | 关（`default = []`） |
| 门面 | 根 `Cargo.toml` | `ui = ["geom23-engine/ui"]`，`default = ["2d", "3d"]` | **关** |

结论：**只有显式写 `features = ["ui"]` 的包才会拖进 egui**。12-15 起 早期案例 已把 `geom23-demo-ui` 依赖删掉、
`geom23-engine` 的 features 收回 `["gpu","render"]`，案例峰值里只剩 `demo_ui` 自己那一个包；`04_geom23_server/*` 一律 `default-features = false`。

三条可验证命令（`00_doc/00_必读/04_架构与依赖规则.md` §5 门禁的同一口径）：

```text
cargo tree -p geom23 --no-default-features          # 子树里不该有三方包
cargo tree -p geom23-ui --target aarch64-unknown-linux-ohos   # 鸿蒙子树里不该有 egui
cargo build -p geom23-ui --no-default-features --offline      # 关掉之后 Windows 也编得过
```

## 3. 用到的地方（触点清单）

### 3.1 声明与供应链

| 文件 | 内容 | 什么时候要动 |
|---|---|---|
| `01_geom23_sdk/ui/Cargo.toml` | `=0.38.0`、`default_fonts`、`optional`、`cfg(windows)` | 升级版本、新版改了 feature 名 |
| `Cargo.toml`（根） | `workspace.package.rust-version = 1.95` | 新 egui 的 MSRV 更高 |
| `rust-toolchain.toml` | 钉 `1.100.0` | 同上；换机离线时要先铺 rust-std |
| `.cargo/config.toml` | source replacement → `vendor`、`[net] offline = true` | 只在重新 vendor 期间临时注释 |
| `Cargo.lock` | 95 个 package（2026-12-12 实测） | 由 cargo 生成，不手改 |
| `vendor/` | 79 个目录、3721 个文件、46.5 MB | 由 `cargo vendor` 生成，不手改 |
| `tools/check-isolation.ps1` | 六项检查 | **升级不用改**：只校验结构（有 `="=`、有 feature、有 optional），不校验具体版本号 |
| `tools/check.ps1` | 离线全仓构建 + 关掉 egui 构建 + 两个鸿蒙目标 | 同上，不用改 |

### 3.2 `ui/src/win/backend.rs`——唯一接触点，按五个分区看

| 分区 | 行区间 | 内容 | 变更后的表现 |
|---|---|---|---|
| 入口与帧循环 | 19–123 | `Host`、`Context::default()`、`run_ui`、`tessellate`、`has_requested_repaint` | 多为编译错；入口改名是升级第一关 |
| 界面原语 `Root` | 125–243 | 17 个方法，一对一映射到 egui 控件 | 编译错为主 |
| 输入翻译 | 249–450 | `RawInput`、`Event` 8 个变体、`Key` 全表、`Modifiers` | 编译错 + 语义错（滚轮 / 指针） |
| 输出翻译 | 456–554 | `FullOutput`、`textures_delta`、`Primitive::Mesh`、`TextureId`、`CursorIcon` | **两处静默错**（见 §5 第 9 条） |
| 主题翻译 | 560–619 | `to_color32`、`corner`、`WidgetVisuals`、`Visuals` 13 个字段 | 编译错为主 |

`Root` 的 17 个原语按稳定性分三档，升级时按档位核对：

| 档位 | 方法 |
|---|---|
| 稳 | `label` `label_weak` `label_colored` `heading` `button` `small_button` `separator` `add_space` `available_size` `horizontal` `vertical` |
| 中 | `selectable`（`selectable_label`）`checkbox` `text_edit`（`text_edit_singleline`） |
| 易变 | `slider`（`Slider::new(..).show_value`）`collapsing`（`CollapsingHeader::new(..).default_open(..).show`）`scroll`（`ScrollArea::vertical().auto_shrink`） |

### 3.3 邻居文件

| 文件 | 与 egui 的关系 |
|---|---|
| `ui/src/win/mod.rs` | `#[cfg(feature = "egui")]` 门控 `backend` / `session` 两个模块；关掉 feature 时整个模块不编译 |
| `ui/src/win/session.rs` | 持有 `Host`、调用 `Host::frame`；**只用自家类型**，一个 egui 标识符都没有 |
| `ui/src/win/bridge.rs` | 边界契约：`FrameInput` / `FrameOutput` / `Mesh` / `Vertex` / `TextureUpload`，零 egui |
| `ui/src/win/input_bridge.rs` | 平台事件 → `FrameInput`，零 egui；egui 只出现在注释里 |
| `ui/src/theme.rs` | 定义 `Theme` 与语义色 token，零 egui；注释里说明这些值会被喂给 `FontId` / 间距 |
| `ui/src/widget/*` | **与 egui 无关**的自绘控件：`slider.rs` 有实现（`Slider` / `SliderTrack` / `SliderDrag`，只算三段矩形与比例、不画，经 `engine::widget::slider` 再导出后被 `panel_parameter` 与 `sence` 使用）；`button` / `label` / `panel` / `scroll` / `text_input` 仍是空骨架。注意别与 `Root::slider` 混淆——那个才是 egui 的 `Slider` |
| `ui/src/overlay/*`（2026-12-13 新增） | **CPU 侧光栅通路，零 egui**：`buffer`（预乘 RGBA8 缓冲 + over 混合）、`registry`（图集上传 / 局部更新 / 释放 / 最近邻夹取采样）、`raster`（消费 `bridge::FrameOutput` 逐三角形落笔，裁剪 ∩ 缓冲边界，图集 × 顶点色调制）。整模块 `cfg(windows)`，只引用 `win::bridge` 自家类型；不认识 egui，也不接 egui 自带后端 |
| `ui/src/panel.rs`（2026-12-13 新增） | **中性面板数据层，零 egui、零 `Frame`**：`PanelRow / PanelChoice / PanelSection / RowKind / HitSlot`，行→控件映射、命中回填、滚动夹取；平台中性，鸿蒙 / Windows 都编得过 |

### 3.4 现在的调用情况（要点）

`win::{backend, session}` 的调用方只有 `03_geom23_demo/demo_ui`（`demo_ui/src/backend/egui.rs` 持 `Session` + `Root` + `Floating`，`overlay.rs` 持 `Root`），**各案例不直接碰 egui**。

早期案例 的两次收口要分开看：
- 2026-12-14：不再自绘面板，`case/ui/` 只交行表与命中回调，`demo_ui` 出像素。
- **2026-12-15：连面板都不要了**——`demo_ui` 那四扇面板（渲染器 / 灯光 / 场景 / 性能）整套删掉，
  `case/ui/` 目录删除，`Cargo.toml` 去掉 `geom23-demo-ui`、`geom23-engine` features 收回 `["gpu","render"]`。
  面板里的读数改由 `src/lib.rs::hud()` 用 `Frame::text` 直接写进 3D 视窗左上角（八行、一块单色背板、
  每帧重画一遍，2560×1600 下约 4 ms；`GEOM23_HUD=0` 可关）。于是 早期案例 又成为「案例自绘文本」的
  唯一例外，这是用户明确口径（「UI 全拆了，只留数字」），不改 `demo_ui` 本身，也不许别的案例学。

本批新增的是 egui 之后那段 **CPU 光栅与数据契约**（`overlay` / `panel`，见 `40` §20）：`FrameOutput → RgbaBuffer` 这条原本缺失的消费者已经落地并带单测；但「案例填数据 → 建 egui 树 → 光栅 → 上屏合成」整链尚未接通，案例仍是旧自绘。接上案例之后，改动范围是否扩大，取决于 `Root` 的方法签名有没有变。

## 4. 怎么用

一个窗口一个 `Session`，三段式走一帧：

```text
let mut session = ui::win::session::Session::new(scale);

// 平台事件原样转进来
session.push_event(&platform_event);

// 1) 判帧：None 表示继续休眠，此时没有丢任何输入
if let Some(input) = session.begin_frame() {
    // 2) 建界面：闭包里的 root 是字段私有的包装，拿不到 egui 类型
    let out = session.paint(input, |root| {
        root.heading("参数");
        let mut v = 0.5_f32;
        if root.slider(&mut v, 0.0, 1.0) { /* 本帧值变了 */ }
        if root.button("确定") { /* 本帧被点了 */ }
    });
    // out.meshes / out.textures / out.cursor → 交给 render
}

// 3) 收尾：true 表示还要再来一帧（动画、拖动中、egui 自己请求）
let again = session.end_frame();
```

两条与 egui 无关但必须一起守的语义：

1. **控件不返回对象，只返回「本帧发生了什么」**。`selected` 是入参不是状态，状态归调用方的 `ViewState`；这是「调用方拿不到 egui 类型」的直接结果。
2. **egui 的「立刻再来一帧」只当一次性脏区**（`session.paint` 内部 `repaint_requested → dirty.mark_all()`），不许打开 `set_continuous`，否则请求过一次就再也睡不着。详见 `00_doc/00_必读/03_geom23 USD 规范.md`。

## 5. 注意事项

1. **只有 `backend.rs` 能出现 egui 标识符**，注释里的提及不算。`check-isolation.ps1` 会扫描全部 `.rs`，包括跨行 `pub` 签名。
2. **`pub` 签名里不许出现 egui 类型**，连 `egui::Color32` 都不行。漏出去一次，删 egui 就从「改一个文件」变成「改所有调用方」。
3. **不引 `eframe` / `egui-winit` / `egui-wgpu`**。它们自带窗口与输入，会绕过 `platform`，整条隔离链当场失效。
4. **颜色两条口径不同**：项目的 `core::math::color::Color` 是 sRGB 非预乘，进 egui 前必须走 `Color32::from_rgba_unmultiplied` 让它自己预乘；`epaint::Vertex` 的 `u32` 已经是预乘 sRGB，`to_packed` 只搬字节、不再乘 alpha。手写 `<< 24` 会让半透明发灰。
5. **`textures_delta` 必须显式 `clear()`**。egui 在 `Drop` 里有 `debug_assert`，只要还有未应用的增量就 panic——表现为窗口一开就崩、堆栈落在 egui 里。这条只在 debug 下暴露，别只测 release。
6. **先 set 后 paint 再 free**。顺序反了会把还在用的字体图集清掉，表现为字花屏。
7. **`PointerCancel` 要补五个键的抬起 + `PointerGone`**，且必须在最后记录的位置抬起。少补一个就是「用户早松手了，界面还在拖」。
8. **失焦帧整帧丢事件，但 `screen_rect` 与 `time` 照给**。否则 Alt+Tab 回来会「没按却一直在动」，且切回来会闪一下。
9. **两处静默点，升级时必须人工核对**：`CursorIcon` 的 `_ => CursorShape::Default` 兜底（新变体只是退化成箭头，不报错）；`if let egui::epaint::Primitive::Mesh(..)`（新变体被静默丢掉，某些控件画不出来）。
10. **认不出的键丢弃，不做近似映射**。近似映射会让快捷键误触发，比丢掉更糟。
11. **区间自校验**：`slider` 收到 `min > max` 时交换，`min == max` 时直接钉值，不让 egui 的区间断言炸在用户手里。
12. **`default-features = false` 必须保留 `features = ["default_fonts"]`**，否则第一次画文字整屏空白（0.3x 起的老坑）。
13. **不手改 `vendor/` 与 `Cargo.lock`**。改 vendor 会让 `.cargo-checksum.json` 失效，等于自己维护一个 fork；改 lock 会在下次 vendoring 时被打回。

## 6. 升级流程

八步，前六步不要跳步合并。每步都有验收动作，红了就停。

| 步 | 动作 | 验收 |
|---|---|---|
| 0 | 留基线：`cargo test -p geom23-ui` + `.\tools\check.ps1` | 全绿。不绿就先修基线，别在红的基线上升级 |
| 1 | **只改版本号**：`ui/Cargo.toml` 的 `=x.y.z`；必要时同步 `rust-version` 与 `rust-toolchain.toml` | 此时编译必然失败，失败点就是改动清单 |
| 2 | 解封网络：注释 `.cargo/config.toml` 的 `[source.crates-io]`、`[source.vendored-sources]` 两节与 `[net] offline` | `cargo update -p egui` 不再报离线错 |
| 3 | 取包：`cargo update -p egui --precise x.y.z` | `Cargo.lock` 里 egui 版本已变 |
| 4 | 重新入库：`cargo vendor` | 生成新版本目录 |
| 5 | **清残留**：`cargo vendor` 不会删除旧版本目录（`vendor/egui-0.38.0` 会和新版并存），手动删掉全部旧 crate 目录 | `vendor/` 子目录数回落到与闭包一致的量级，不是「旧 + 新」 |
| 6 | 恢复 `.cargo/config.toml`，跑 `cargo build --workspace --offline` | 离线能编。这一步是「源码入库」是否真的成立的唯一证据 |
| 7 | 按 §3.2 分区顺序修 `backend.rs`，再跑 `cargo test -p geom23-ui` | 12 条 backend 单测全绿，其中 3 条契约测试（滚轮 `phase`/`source`、`PointerCancel` 五键抬起、失焦丢事件）是专门为升级留的探针 |
| 8 | 门禁 + 文档：`.\tools\check.ps1`，再按 §7 同步文档 | 六项隔离检查、离线全仓构建、`--no-default-features`、两个鸿蒙目标全过 |

三条硬规矩：

- **先改版本号，再读报错，再改代码**。反过来（先读新版 changelog 猜改动）会漏掉 `Root` 这种「名字没变但语义变了」的地方。
- **契约测试红了就核对新版事件结构，不要改测试让它绿**。它是探针，不是障碍。
- **debug 与 release 都要跑一次**。`textures_delta` 的 panic 只在 debug 暴露；release 编过不代表对。

## 7. 升级时的三类变异

| 类 | 典型表现 | 处理方式 |
|---|---|---|
| **A 编译错（安全）** | 结构体字面量缺字段 / 新增必填字段（如 0.38 的 `MouseWheel.phase`、`source`）/ 不可反驳模式变成非穷尽（`ImageData::Color`）/ 方法改名 | 照报错改，改完跑测试 |
| **B 静默语义错（危险）** | `CursorIcon` 新增变体被 `_` 兜底；`Primitive` 新增变体被 `if let` 丢掉；`Visuals` 新增字段取默认值（界面某个角落颜色不对）；`TexturesDelta` 的断言语义变化；滚轮 `phase` 的默认值语义变化 | 编译器不会提醒，**必须人工比对**：升级时逐个核对 `CursorIcon` 变体表、`Primitive` 变体、`Visuals` 字段清单 |
| **C 纯文本** | 版本号、包数、MSRV、`run_ui` 的版本注记 | 按下表同步，别留旧号 |

`Visuals` / `WidgetVisuals` 的字段是变动最密集的地方（0.38 里 `rounding` 刚改名 `corner_radius`，类型也从 `f32` 变 `u8` 的 `CornerRadius`）。这类改错不报错、只是「看起来不对」，改完建议对着 `theme.rs` 的 token 逐个走一遍：面板底色、窗口底色、边框、圆角、选中色、链接色、警示色、错误色、控件四态。

## 8. 文档同步清单

升级完成后逐项核对，一处不改就是一处过时口径：

| 位置 | 要改的内容 |
|---|---|
| 本文件 §2、§3.1、§6 | 版本号、包数、vendor 目录数与体积 |
| `00_doc/00_必读/02_安全性保障.md` §1.3 | 白名单表 `=0.38.0`、「引入后的实际情况」（包数 / MSRV / 文本栈）、六层隔离规则 |
| `00_doc/00_必读/04_架构与依赖规则.md` §3 / §5 | 白名单登记行；egui 隔离规则源（四坑正文仍在本文件） |
| `ui/src/win/backend.rs` | 文件头的“版本锁定 =0.38.0”、`run_ui` 旁的版本注记 |

> 已知漂移：`02_安全性保障.md` §1.3 / `04_架构与依赖规则.md` §3 里的「79 个单测 / 92 个包」是 2026-12-11 的记录，2026-12-12 实测为 **90 个单测 / 95 个包**；本轮未改这一处，升级时一并对齐。

## 9. 明确不做

- 不把 egui 的控件直接暴露给案例（`Root` 是唯一出口；要新控件就在 `Root` 上加方法，不在案例里 `use egui`）。
- 不用 egui 自带的渲染后端（`egui-wgpu` / `egui_glow`），上屏一律走 `render` 的 `Mesh`。
- 不为「看起来更省事」把 `ui` 的 `egui` feature 改成默认关、或把 `engine` 的 `ui` 改成默认开——前者让 Windows 案例静默失去界面，后者让无头部署重新背上 80 余个包。
- 不给 vendor 里的 crate 打补丁。需要改动就 fork 到独立仓库并按 `00_doc/00_必读/04_架构与依赖规则.md` §5 重新登记，不在这里开先例。
