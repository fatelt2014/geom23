# geom23

跨平台的图形 SDK 与创作工具包（Rust）。图形核心与平台层不依赖任何第三方库，GPU 以 Vulkan 为主、GLES 兜底，平台首选鸿蒙电脑，兼顾 Windows 与 macOS。

**场景数据标准：USD 语义为唯一真值**（`00_doc/00_必读/01_需求与目标.md` 最高需求指导 → `00_doc/00_必读/03_geom23 USD 规范.md` 唯一规范、方向契约 §27）；**安全底线**（零依赖 / 防制裁 / 国产适配）见 `00_doc/00_必读/02_安全性保障.md`。场景数据层落地为 `01_geom23_sdk/usd`（crate `geom23-usd`，只依赖 core、零三方）：`Stage` 树 + `xformOpOrder` 变换树 + 网格池/材质图/光/相机池，只产出派生装配态 `DrawScene`；三棵树与方向契约一律 USD 原生定义（`xformOp:translate/rotateXYZ/orient/scale`、`!resetXformStack!`、`info:id`、`usd.rs` 词汇表）。原生存储 = `usda` + `xform.geom23.json`（sidecar），不发明第二套场景 JSON。

**当前状态：M1 的 Windows 通路已通（门面 → 引擎 → 平台 → GDI 呈现 + 信息采集）；GPU 通路已从「纯逻辑层」推进到「真上屏」（Vulkan 缓冲 / 计算 / 三角形，GLES ES 3.0 兜底）；服务端两个 bin 只有 CLI，协议未实现。** 工作区 32 个成员（9 个 SDK 库 crate + 7 个 toolkit crate + 12 个案例 crate + 2 个服务端 + `tools/` 下 2 个）+ 根包 `geom23`（门面）共 33 个包；全仓 757 个 `.rs`（各 crate `src` 下 659 个，另 98 个在 `examples/` / `tests/` 等目录，不含 `vendor/`、`target/`、`temporary_files/`）。

门面通路：`cargo run --example hello_sdk` 会开窗、逐帧绘制、按 `GEOM23_FRAMES` 自动退出（按需截图、核对完即删，本仓不存位图）。信息采集：帧耗时分布（`core::time::framestat`）、CPU 型号/核数/使用率（`platform::info::cpu`）、GPU 利用率与专用显存（`platform::info::gpu` + `gpu::info`）由 `engine::stats` 汇总成 `Frame::telemetry()`，再经 `TelemetryView` / `ConsoleLog` 变成面板读数与每秒一条的控制台摘要。平台侧画面里真正缺的四个量也已补齐：`Canvas::measure_metrics`（`ascent`/`descent`，混字号按基线对齐）、`push_clip`/`pop_clip`、`Canvas::refresh_hz`（DWM 合成周期，兜底 `GetDeviceCaps(VREFRESH)`）、`Canvas::is_visible`（最小化不空推帧）；口径见 `00_doc/00_必读/03_geom23 USD 规范.md` 第 9.4 节。

GPU 通路：`gpu::ffi::vulkan` 的 `DeviceFns` 逐条 `resolve`，`buffer` 走完 `vkCreateBuffer → vkAllocateMemory → vkBindBufferMemory → vkMapMemory`（持久映射 + 非一致内存 flush/invalidate），`presenter` / `scene` / `targets` / `triangle` 与 `gles`（ES 3.0 协商、计算用片元着色器模拟）构成上屏路径；实测口径见 `00_doc/00_必读/04_架构与依赖规则.md` §9 的两条 12-12 补记。仍缺：描述符与计算管线的纹理侧（等 `texture` 出 `VkImageView`）、子分配（现在一缓冲一次 `vkAllocateMemory`）。

内核层：`geom23-core` 53 文件**全部落地**，`cargo test -p geom23-core --lib` 294 个单测（`--features profile` 为 297），clippy 零警告。`geom23-platform` 49 文件（窗口·事件·输入·DPI·文件·线程·动态库·对话框·剪贴板·拖放 + `info`/`secure`/`net` + `win`·`mac`·`ohos` 三套后端）。`geom23-render` 23 文件（`camera`/`graph`/`stats`/`aa`/`pipeline`/`soft` 已实现，另有 `gpu` 视口三档 CPU·Vulkan·GLES），`pass`/`target`/`batch`/`pipeline_cache`/`shader_store`/`resource` 仍是骨架。`geom23-ui` 29 文件：主题、视图态、帧判定与 Windows 输入/主题适配已落地，自绘控件栈（`layout`/`paint`/`event`/`widget`）仍是骨架；Windows 上另有 `egui` feature（默认开），关掉后 `backend`/`session` 整模块不编译。

工具包：`3D` 62 文件（24 有实现：纯数学、两族阴影与光照贴图、拾取、gizmo；`loader/{gltf,obj,fbx}` 与 `material`/`light` 多为骨架）、`engine` 101 文件（16 有实现，插件注册表与生命周期约 1200 行是真代码），而 **`2D`（49）/ `audio`（26）/ `video`（30）目前全是骨架**——只有四行注释与 `pub mod`，写进代码会编译失败。逐文件状态以 `00_doc/00_必读/08_API清单.md` 第六章「模块级底账」为准（脚本从源码注释生成，不再手写）。

构建实测：`cargo build --workspace` 通过，余 1 条告警（`geom23-3d` 的 unused `mut`）；`cargo test --workspace` **1050 个测试通过**；上一轮 `tools/build-ohos.ps1 -Arch all` 两个 `.so` 均产出（产物落 `target/<triple>/debug/`；本机 `target/` 已清过，需要时重跑脚本，别把旧结论当现状）。

## 0. 三十秒上手

```rust
use geom23::prelude::*;

fn main() -> Result<()> {
    geom23::app("我的第一个窗口", 900, 560)
        .background(Color::from_hex(0x12141A))
        .on_frame(|frame| {
            let (w, h) = frame.size();
            frame.rect(0.0, 0.0, w, 6.0, Color::from_hex(0x3D7EFF));
            frame.text_centered("hello, sdk", 40.0, Color::WHITE);
            Ok(())
        })
        .run()
}
```

```powershell
cargo run --example hello_sdk              # 手关窗口
$env:GEOM23_FRAMES="20"; cargo run --example hello_sdk   # 20 帧后自动关，CI 友好
```

`hello_sdk` 的验收口径只有一条：**它只用门面 API，代码里不出现 `unsafe` / `win32` / `platform` / `egui`**。写个小窗口如果需要知道底下是 Win32 还是鸿蒙，就说明「开发者易用」没做到。

---

## 1. 环境要求

| 目标 | 需要什么 |
|---|---|
| 任意平台编译 | Rust **1.100.0**（`rust-toolchain.toml` 已钉死这个版本，并声明两个鸿蒙 target；`cd` 进目录后 rustup 会按需补齐） |
| Windows | MSVC 生成工具 + Windows SDK（rustc 链接 MSVC 目标所需） |
| 鸿蒙 | DevEco Studio（本机实测 SDK API 26）+ 环境变量 `OHOS_NDK` 指向 `...\sdk\default\openharmony\native` |
| 依赖 | **不需要联网**：egui 及其锁定闭包已 vendor 进 `vendor/`，`.cargo/config.toml` 写死 source replacement + `[net] offline = true` |

`OHOS_NDK` 没设置时，`tools/ohos-clang-*.cmd` 会退回 DevEco 的默认安装路径。**这是全仓库唯一一处与机器相关的东西**，换机器只需改这个环境变量，代码和配置文件都不用动。

工具链为什么钉死：`stable` 会漂，编译器行为、lint 集合跟着变，「昨天能编、今天不能编」就是这么来的。离线换机时，要先把这一版工具链（含两个 ohos target 的 rust-std）铺进去。

## 2. 目录地图

```
00_doc/
  00_必读/
    00_文档索引.md           文档总入口（唯一入口 + 号段规则 + 引用规则）
    01_需求与目标.md         最高需求指导：需求、目标、验收口径
    02_安全性保障.md         ★ 安全保障：零依赖 / 防制裁与供应链 / 国产适配，门禁一页汇总
    03_geom23 USD 规范.md    ★ 唯一规范（v5.10）：§1–§24 场景数据语义 / §25 安全性（细则在 02_安全性保障）/ §27 方向契约 / §19 验收 / §28 单规范收口记录 / §29 出图路径一致性
    04_架构与依赖规则.md     分层、依赖方向、白名单与移植约定
    05_AI代理规则契约.md     三种角色的边界、SDK 20 条标准、临时文件与打包
    06_egui使用与升级.md     egui 的唯一触点、依赖链四道开关、13 条注意事项、升级八步
    07_Vulkan常量与用途位.md 隐秘错误清单（VkImageUsageFlagBits、sType 错位、常量单测）
    08_API清单.md     API 唯一总账：SDK / Toolkit 两大类 + 模块底账（tools/gen-api-inventory.py 生成，勿手改）
    09_问题清单.md         没做完的东西的唯一总账（新增条目按 `05_AI代理规则契约` 第 12 条）
    10_参数读写规范.md      参数暴露口径：get / set 成对、字段私有、一个数字一个 setter
    11_新增案例规范.md      新增一个案例的流程与六个文件
temporary_files/          AI 临时文件与截图，用完即删，不进 git
src/lib.rs              ★ 门面 crate（根包 geom23）：app()/AppBuilder/prelude，三层 API 的唯一入口
examples/hello_sdk/     ★ 只使用门面 API 的最小案例（验收基准）
01_geom23_sdk/          零依赖内核
  core/                 数学、内存、句柄、容器、时间、帧耗时分布、profiling、错误诊断、密钥逻辑、自研 JSON、视图驱动（53 文件，全部落地）
  platform/             窗口、事件（键盘/鼠标）、输入状态、DPI、文件、线程、动态库、对话框、剪贴板、拖放 + 系统信息采集（info）+ 密钥库（secure）+ 网络传输（net：WinHTTP / OH_Http）+ win/mac/ohos 后端（49 文件）
  gpu/                  Vulkan / GLES 通路：instance→adapter→device→swapchain + ffi 入口表 + presenter/targets/scene 上屏 + gles（ES 3.0）+ 纹理块压缩（compress：BC/ASTC、KTX2 只读）+ 显存与 GPU 信息（37 文件）
  render/               相机、渲染图、pass、target、批处理、管线缓存 + 抗锯齿（aa：MSAA/FXAA/TAA/SSAA 与档位映射）+ 视口渲染器契约（pipeline：ViewportRenderer / Renderers / RenderOutcome）+ 软光栅（soft：SoftRenderer / SoftViewport）+ GPU 视口三档（gpu：GpuViewport / GpuApi / TierChoice）（不依赖 ui，23 文件）
  usd/                  USD 场景数据层（geom23-usd，16 模块）：types（角色类型/Token/ScenePath/Animated/XformOp）、stage（Stage/Node/前向遍历）、geom、material、binding、light、camera、render、diag、limits、eval（DrawScene）、bag（保留清单）、composition、instancing、time（sidecar）、usd（USD 词汇表）；只依赖 core
  ui/                   布局、绘制、事件、主题、动画 + 视图模型与帧阶段（数据/UI 分离）+ widget + 三平台后端（29 文件）
02_geom23_toolkit/      上层工具包
  2D/                   路径、填充、描边、三角化、光栅、文字、SVG、画布与绘制工具（钢笔/铅笔/橡皮/图形）、图像导入导出（PNG/JPEG）——**目前全是骨架**（49 文件，0 有实现）
  3D/                   顶点/边/面/几何体/UV、材质与纹理、五种灯光、相机、场景树、剔除、拾取、阴影贴图与光照贴图两族、模型导入导出（glTF/OBJ/FBX）（62 文件，24 有实现）
  audio/                格式、重采样、混音、效果、时间线 + 编解码（WAV/FLAC 自研，MP3/AAC 转发）+ 三平台输出——**目前全是骨架**（26 文件）
  video/                时间线、轨道、片段、转场、合成、编解码、同步 + 封装（MP4/MOV/MKV/AVI）——**目前全是骨架**（30 文件）
  engine/               应用框架：config、app、runner、调度、资源、插件（注册表 + 生命周期）、工程文档、撤销重做、输入分发、工具系统、网络协作、AI（MCP）接入、画质档位（101 文件，16 有实现）
03_geom23_demo/         按案例分 crate：00_scene / 01_renderer / 02_post / 03_edit / 04_io / 05_geo（含 cases/）/ usd / demo_ui / demo_perf / demo_performancetest / demo_ohos，每个案例自己的 bin（详见 §3.2）
04_geom23_server/       服务端（bin，常驻进程，不依赖 gpu/render/ui）
  collab_server/        geom23-collab：命令定序、会话快照、资产仓库
  mcp_server/           geom23-mcp：stdio JSON-RPC，把 tools/resources 暴露给 AI
vendor/                 egui 及其锁定闭包的源码（唯一三方依赖，入库、离线构建用）
tools/                  鸿蒙交叉编译的链接器包装 + 构建/门禁脚本（check / check-isolation / vendor / build-ohos）+ gpu_probe（Vulkan/GLES 冒烟探针，是 workspace 成员）
```

依赖是**单向无环**的：`core ← platform ← gpu ← render ← {2d, 3d, ui, video}`，`engine ← {gpu, render, ui, 2d, 3d, audio, video}`（全部 optional），门面 `geom23` 只依赖 `core` + `engine`。工具包之间有两条横向依赖，都单向：`3d → 2d`（贴图编解码复用）、`video → audio`（音轨合成复用）。规则细则见 `00_doc/00_必读/04_架构与依赖规则.md`；原按号段分组的 `30s`–`70s` 功能规格篇目已随 2026-12-16 单规范收口整体废止（处置表见 `03_geom23 USD 规范.md` §28），未落地项统一记在 `00_doc/00_必读/09_问题清单.md`。索引见 `00_doc/00_必读/00_文档索引.md`。

## 3. 常用命令

全部在本目录下执行，无需任何前置脚本。平台专属代码（Win32 / Cocoa / OHOS FFI）都已用 `#[cfg(...)]` 门控，Windows 主机上一次 `cargo build --workspace` 即可编过，不必先判断自己在哪个平台；只有出鸿蒙 `.so` 才需要下面的交叉编译脚本。**Linux / macOS 主机走的是 cfg 的兜底分支，已按此修过编译（`dynamic_lib` 的 `c_char`、`engine::app` 的 `dpi_scale` 等），但尚未在真机上实测**——不要在文档里替它背书。

```powershell
.\tools\check.ps1                 # ★ 全仓门禁：egui 隔离 + 离线构建 + 两个鸿蒙目标（红了不许提交）
.\tools\check-isolation.ps1       # 只查隔离：egui 是否仍被关在 ui/src/win/backend.rs
.\tools\vendor.ps1                # 只在改 egui 版本后跑：刷新 vendor/ 并校验完整性

cargo build --workspace           # 编译全部 crate（含门面 geom23），离线
cargo test --workspace            # 1050 个测试（加 --no-fail-fast 一次看完，别被第一个失败截断）
cargo fmt                         # 格式化
cargo clippy --workspace          # 静态检查

cargo run --example hello_sdk     # ★ 门面最小案例（M1 通路）
cargo run --example hello_sdk --no-default-features   # 只留 core+platform+engine，验证 feature 分层

cargo run -p geom23-collab-server --bin geom23-collab -- --help   # 协作服务端 CLI
cargo run -p geom23-mcp-server    --bin geom23-mcp    -- --help   # MCP 服务端 CLI

cargo run -p geom23-demo-light --bin geom23-demo-mini   # ★ 最小专业层案例：白平面 + 立方体（GEOM23_FRAMES=20 自动退出）
cargo run -p gpu_probe -- --stage buffer               # Vulkan/GLES 冒烟：buffer → triangle → compute → gles

# 鸿蒙：交叉编译出 .so，两个架构都验证过能链接
.\tools\build-ohos.ps1                 # 真机 aarch64
.\tools\build-ohos.ps1 -Arch x86_64    # 模拟器 / 预览器
.\tools\build-ohos.ps1 -Arch all -Profile release
```

鸿蒙产物在 `target\<triple>\<profile>\libgeom23_demo_ohos.so`。

## 3.1 三层 API 与 feature 分层

门面 `geom23` 只做一件事：把「像我这样只想开个窗口画点东西」和「我要自己接 GPU / 事件循环」的人分开。同一个 crate，三个入口层：

| 层 | 用谁 | 典型写法 | 代价 |
|---|---|---|---|
| 第一层（应用） | 绝大多数使用者 | `geom23::app(title, w, h).on_frame(...).run()` | 只知道 `Frame`，不知道窗口系统 |
| 第二层（引擎） | 需要自定义循环、资源、插件 | `geom23_engine::{App, EngineConfig, runner}` | 自己管 `Frame` 的生命周期 |
| 第三层（内核） | 写后端、写新平台适配 | `geom23_platform` / `geom23_gpu` / `geom23_render` | 直接用 `Canvas`、句柄、FFI |

feature 决定编译进来什么，默认只开 `2d` + `3d`：

```powershell
cargo build -p geom23                              # 2d + 3d
cargo build -p geom23 --features full               # 全开（含 ui/audio/video）
cargo build -p geom23 --no-default-features         # 只剩 core + platform + engine，无 egui
```

`engine` 的 7 个工具包依赖（`gpu`/`render`/`ui`/`2d`/`3d`/`audio`/`video`）全部是 optional：不开 `ui` 就不会把 egui 拉进来；`ui` 会连带 `render`+`gpu`，`3d` 连带 `2d`，`video` 连带 `audio`+`render`。这条是「零依赖底线」的落地方式——**底线不靠自觉，靠 `cargo tree` 一敲就能验**。

**性能目标表（P1/P2/P3 的唯一口径）**：阈值、台架场景与取数口径只在本表定义；`01_需求与目标.md` 的验收口径、`02_安全性保障.md` §4、`04_架构与依赖规则.md` §7 / §12.12 与 `tools/bench.ps1` 一律**只引用本表**，不另立第二套。

| 档位 | 台架场景（`tools/bench.ps1` 的注册表） | CPU/帧中位 | p99 | 说明 |
|---|---|---|---|---|
| P1 空场景 | `pt/a-measure` 的 `a/empty` / `a/panel`；`pt/e-render` 的 `e/fxaa-off`（均 1280×800） | ≤ 2.0 ms | ≤ 3.0 ms | 开窗 + 面板 + FXAA 都在这一档 |
| P2 白模 | `pt/b-submit` 的 `b/submit-direct` / `b/submit-indirect`；`pt/c-cull` 的 `c/frustum-*` / `c/budget-*` / `c/baseline-` | ≤ 2.0 ms | ≤ 3.0 ms | 50 万实例立方体阵，直接 / 间接提交与剔除两轴 |
| P3 贴图 | `perf/1m_textured`（**尚无案例场景，`gated = $false`**） | ≤ 4.0 ms | ≤ 6.0 ms | 百万面 + 4 张 2K 贴图；场景立起来之前只作靶子 |

取数口径：`pwsh tools/bench.ps1`（默认五个 `pt-*`，660 帧 = 600 采集 + 60 预热，`-Owner A`），读**中位**与 **p99**；p99 上限 = 中位上限 × 1.5。参考机 A 的 CPU / GPU 型号随每次跑分记进 `temporary_files/`，不在本表写死。GPU 提交路径已经通了（`gpu::presenter` / `triangle` / `gles` 均已真上屏），但**上表还没按这个口径跑过一次**，所以它是靶子不是成绩单；超预算不得合入，除非在表里登记带到期日的豁免。

> 两套「P」不是一套：本表的 P1/P2/P3 是**渲染性能验收档**；`.geom23` 工程里 `[scene] tier`（`p1-empty` / `p3-cube-field` …，由 `engine::project::budget` 读，`p3-cube-field` 的 16.7 ms 是 60 fps 的**单场景预算**）是工程内的场景预算，不进这三档门禁，也不许被当成验收阈值引用。

## 3.2 案例（demo）

现状是**按案例分 crate，每个案例自己的 bin**：`03_geom23_demo/` 下按场景、渲染管线、抗锯齿、编辑、IO、几何、USD、性能台架等方向拆成多个 crate，`cargo build --workspace` 会产出多个 exe；不再存在把全部功能塞进同一个窗口的总览入口。共享的渲染器实现（`geom23-pipeline` 的 `raster` / `raytrace_v2` / `generative` / `viewport`）、面板覆盖层（`geom23-demo-ui`）与性能读数卡（`geom23-demo-perf`）以库形式被各案例依赖。
新增「案例」按 `00_doc/00_必读/11_新增案例规范.md` 建独立 crate（或在现有 crate 内加 bin），而不是往某个总览窗口里加一栏面板。

```
examples/                         # ★ 门面案例：只用 geom23::prelude，不许碰底层 crate
  hello_sdk/main.rs               # hello, sdk —— 开窗 + 逐帧绘制 + GEOM23_FRAMES 自动退出
03_geom23_demo/
  00_scene/                       # geom23-demo-light：场景/灯光/相机/模型装配（lib + 两个 bin）
    lib.rs                        # 场景装配与面板数据；00_model…07_handle 为各功能模块
    example/demo_mini/main.rs     # bin geom23-demo-mini：最小场景（白平面 + 立方体）
    00_model/library/example/     # bin geom23-library-showcase：材质球展示场景
  01_renderer/                    # geom23-pipeline（纯 lib，无 bin）：raster / raytrace_v2 / generative / viewport
  02_post/                        # geom23-demo-aa（lib + bin）：抗锯齿
    main.rs                       # bin geom23-demo-aa
  03_edit/                        # geom23-demo-editmod（lib + bin）：编辑模式
    main.rs                       # bin geom23-demo-editmod
  04_io/                          # geom23-demo-model-io（纯 lib）：模型导入导出
  05_geo/                         # geom23-demo-geometry-plan（纯 lib）：几何规划
    cases/                        # geom23-demo-geometry-pipeline（lib + 多个 bin）
      src/main.rs                 # bin geom23-demo-geometry-pipeline
      src/bin/                    # geom23-geom-batched / geom23-geom-cull / geom23-geom-stream 等
  usd/                            # geom23-demo-usd（lib + bin）：USD 场景
    example/demo_usd/main.rs      # bin geom23-demo-usd
  demo_ui/                        # geom23-demo-ui：共用面板覆盖层（窗壳/HUD，案例只交 PanelSpec）
  demo_perf/                      # geom23-demo-perf：可复用性能读数卡（纯 lib）
  demo_performancetest/           # geom23-demo-performancetest（lib + 多个台架 bin）
    src/bin/                      # pt-a-measure / pt-b-submit / pt-c-cull / pt-d-data / pt-e-render
  demo_ohos/                      # geom23-demo-ohos（cdylib，鸿蒙侧，无 main）
    src/lib.rs / src/napi.rs      # NAPI 导出壳（ArkTS 侧尚未接线）
    src/ffi/                      # OH_Drawing / OH_NativeWindow 封装
    src/cases/hello_window/mod.rs # 案例：同一黑底 + 标题的鸿蒙版（性能面板未移植，见文件头原因）
```

运行（每个案例一个 bin：`-p` 给 crate，`--bin` 给可执行文件）：

```powershell
cargo run --example hello_sdk                                      # ★ 门面路径
$env:GEOM23_FRAMES="20"; cargo run -p geom23-demo-light --bin geom23-demo-mini  # 最小案例，20 帧自动退出
cargo test -p geom23-demo-light                                    # 最小案例的无头测试
cargo run -p geom23-demo-aa --bin geom23-demo-aa                   # 抗锯齿
cargo run -p geom23-demo-editmod --bin geom23-demo-editmod         # 编辑模式
cargo run -p geom23-demo-usd --bin geom23-demo-usd                 # USD 场景
cargo run -p geom23-demo-geometry-pipeline --bin geom23-geom-batched  # 几何管线（另有 geom23-geom-instanced / -lod / -cull / -meshlet / -stream）
cargo run -p geom23-demo-performancetest --bin pt-a-measure        # 性能台架（另有 pt-b-submit / pt-c-cull / pt-d-data / pt-e-render）
```

鸿蒙侧没有 `main`，案例以导出函数存在：`geom23_demo_hello_draw(surface_id, width, height)`。

**Windows 侧的带窗口案例按 crate 分开**，每个案例自己的 bin：

| 目录 | crate 与 bin | 现状 |
|---|---|---|
| `00_scene/` | `geom23-demo-light`；bin `geom23-demo-mini`（另有 `geom23-library-showcase`） | 最小场景与灯光装配；`GEOM23_FRAMES=20` 自动退出，`cargo test -p geom23-demo-light` 跑无头测试 |
| `02_post/` | `geom23-demo-aa` | 抗锯齿案例 |
| `03_edit/` | `geom23-demo-editmod` | 编辑模式案例 |
| `05_geo/cases/` | `geom23-demo-geometry-pipeline`；七个 bin：主 bin 与 `geom23-geom-instanced` / `-batched` / `-lod` / `-cull` / `-meshlet` / `-stream` | 几何管线、合批、LOD、剔除与流式 |
| `usd/` | `geom23-demo-usd` | USD 场景案例 |
| `demo_performancetest/` | `geom23-demo-performancetest`；五条台架 bin `pt-a-measure` / `pt-b-submit` / `pt-c-cull` / `pt-d-data` / `pt-e-render` | 性能台架 |
| `01_renderer/`、`04_io/`、`05_geo/`、`demo_perf/` | 纯 lib：`geom23-pipeline`、`geom23-demo-model-io`、`geom23-demo-geometry-plan`、`geom23-demo-perf` | 被案例依赖的共享件，没有自己的 bin，只能 `cargo build -p <crate>` 或当库用 |
| `demo_ui/` | `geom23-demo-ui` | 共用面板覆盖层：窗壳、HUD 与读数面板，案例只交 `PanelSpec` 数据 |
| `demo_ohos/` | `geom23-demo-ohos`（cdylib） | 鸿蒙 `.so`，走 `tools/build-ohos.ps1`；无 `main`，以导出函数存在 |

性能面板构件没有消失，分到了两处：读数卡与面板拼装在 `demo_perf` 与 `demo_ui`（`demo_ui/src/perf.rs`），采集与格式化仍全在 SDK 侧（`engine::stats` 的 `TelemetryView` / `ConsoleLog`），案例只交数据、负责排版与字号。

案例都**不自己算**四件事：帧数上限（`EngineConfig::max_frames` / `AppBuilder::max_frames`，由 `runner` 执行）、字号自适应（`Frame::fit_text_or_skip`，`measure` 实测二分）、像素换算（`Frame::scale` / `logical` / `points` 与 `engine::layout::PageMetrics`）、采集与格式化（`engine::stats`）。页面几何（页边距、面板盒、标题带、居中夹取）在 `engine::layout`，颜色与文案留在案例——这是「样子」与「数字」的分界线。窗口 FFI 只有 `platform::win` 这一份，demo 侧不保留独立的 Win32/GDI 脚手架。口径与「取不到时怎么显示」见 `00_doc/00_必读/03_geom23 USD 规范.md` 第 9 节。

## 3.3 服务端（`04_geom23_server`）

两个 bin crate，都是**常驻进程**，都**不依赖 `ui` / `gpu` / `render` / 工具包**——它们只需要命令字节、哈希和 JSON。这也是它们不能塞进 `engine` 的原因：`engine` 在 Windows 上会拖进 egui。

| 可执行文件 | 职责 | 现状 |
|---|---|---|
| `geom23-collab` | 协作服务端：命令定序、去重、快照、资产仓库、权限 | **骨架**：`--help/--version` 可用，`run` 返回「尚未实现」（退出码 3） |
| `geom23-mcp` | MCP 服务端：stdio JSON-RPC，暴露 tools / resources | **骨架**：同上；`--http` 明确报未实现（退出码 2） |

```powershell
cargo run -p geom23-collab-server --bin geom23-collab -- --port 7800
cargo run -p geom23-mcp-server    --bin geom23-mcp -- --workspace . --allow-write
```

```text
collab_server/  main · lib · config(已实现) · ordering · session · snapshot · assets · permission · protocol
mcp_server/     main · lib · config(已实现) · stdio · lifecycle · dispatch · tools · resources
```

两条纪律值得先记住：

1. **`geom23-mcp` 的 stdout 只有协议帧**，日志一律走 stderr。参数错误的用法说明也走 stderr——一次污染就够让宿主断开。
2. **骨架期不假装在跑**：`run()` 返回 `Error::NotImplemented`、进程以非零码退出并说明「协议实现计划在 M5」。最糟的骨架是「连上但一个响应都没有」，那会让 MCP 客户端一直等到超时，排查方向全错。

## 4. 硬规则（改代码前请先认账）

1. **core / platform / gpu / render 四层不引入 crates.io 上的任何包。** 需要什么就自己写；确有必要引入，先在 `00_doc/00_必读/04_架构与依赖规则.md` §3 的白名单里加一行并说明理由。
2. **`core` 禁止 unsafe**（`#![forbid(unsafe_code)]`）；系统调用一律收敛在 platform。`platform` 是唯一允许写 FFI 的内核层，它的 lint 是 `#![deny(unsafe_op_in_unsafe_fn)]`——**每个 `unsafe` 块都要写 `// SAFETY:`**，写明「为什么这里安全」。
3. **依赖方向不能反向**：render 不许依赖 ui，gpu 不许依赖 2d/3d，core 不许依赖任何人。
4. **egui 只允许出现在 `ui/src/win/backend.rs`**，版本精确锁定为 `=0.38.0`（不支持 `^`），源码在 `vendor/` 里，构建期离线。它是全仓库唯一的三方依赖（含其锁定闭包，以 `Cargo.lock` 为权威），只挂在 `cfg(windows)` 上，鸿蒙与 macOS 构建完全看不到它。**`pub` 签名里也不许出现 egui 类型**——由 `tools/check-isolation.ps1` 自动检查（含跨行签名），注释里提到不算违规。`ui` 另有 `egui` feature（默认开）：`cargo build -p geom23-ui --no-default-features` 在 Windows 上也编得过、依赖树里没有 egui——「删得掉」是隔离唯一可验证的指标。
5. 数学约定：右手系 **Z 向上**（与 Blender 一致：`+X` 右、`+Y` 前、`+Z` 上）、列主序 `cols[列][行]`、深度用 Vulkan 的 `[0,1]` + 反向 Z；方向、角度、绕序、UV 的完整口径见 `00_doc/00_必读/03_geom23 USD 规范.md §27`；时间一律 `u64`，不用 f32 秒。
6. **网络与 JSON 走系统栈 + 自研**：字节走 `geom23-platform::net`（Windows WinHTTP、鸿蒙 `OH_Http`），编解码走 `geom23-core::json`。不引入 HTTP / TLS / serde 类 crate，见 `00_doc/00_必读/03_geom23 USD 规范.md`。
7. **工具链钉死、依赖入库、构建离线**：`rust-toolchain.toml` 是具体版本号不是 `stable`；`.cargo/config.toml` 有 source replacement 与 `[net] offline = true`；`vendor/` 随仓库提交。这三条是「断供也能自己编」的底线，改任何一条都算破坏规则。
8. **服务端不依赖 `ui` / `gpu` / `render` / 工具包，也不依赖门面 `geom23`**。`04_geom23_server` 下两个 bin 只许用 core + platform（collab）/ core + engine（mcp）。违反的代价是无头部署白背 egui 全家桶。
9. **场景数据语义一切以 USD 为准**：三棵树（场景树 / 变换树 / 材质节点树）与方向契约只使用 USD 原生定义与 token，不自造语义；场景内容进 `usda`、偏好进 sidecar、会话状态都不进；场景数据层 `geom23-usd` 只依赖 `core`，**不链接 libusd**、不引入任何第三方 crate，所有解析上限集中在 `limits.rs`。

## 5. 拷走继续开发

整个目录直接复制即可，没有符号链接、没有绝对路径、没有依赖本机 `target/`：

- 要拷：`Cargo.toml`、`Cargo.lock`、`rust-toolchain.toml`、`.cargo/`、`vendor/`、`tools/`、`00_doc/`、`01_geom23_sdk/`、`02_geom23_toolkit/`、`03_geom23_demo/`、`04_geom23_server/`、`src/`、`examples/`
- 不用拷：`target/`（构建产物）、`03_geom23_demo/demo_ohos/ohos/`（DevEco 生成物，若已存在）
- 到了新机器：装 **1.100.0** 工具链（含两个 ohos target）、设置 `OHOS_NDK`（只有做鸿蒙才需要），然后 `cargo build --workspace`
- **必须带上 `vendor/`**（约 50MB）：依赖源码在里面，缺了它 `.cargo/config.toml` 的 source replacement 会直接报错。整个目录拷走后**不需要任何网络**就能构建
- 换到 Linux / macOS 主机做鸿蒙交叉编译：把 `.cargo/config.toml` 里的 `linker` 换成同目录的 `tools/ohos-clang-*.sh`（记得 `chmod +x`），其余不变

已实测：把整个目录复制到一个带空格的新路径、删掉 `target/` 后，`cargo build --workspace` 与两个鸿蒙目标的 `.so` 链接均一次通过。

## 6. 下一步

1. **M1（Windows 通路，收尾中）**：窗口、逐帧呈现、事件、信息采集都已通（`hello_sdk` 走门面，`geom23-demo-mini` 走专业层最小案例；案例按 crate 分开，各自出 bin）。剩下的不是「能不能画」，而是三件收口：把 GDI 画布换成 `gpu` 的常驻呈现（GDI 仍是过渡实现：无 alpha）、清掉 `geom23-3d` 那条 unused `mut` 与 `3D/src/render/shadow.rs` 里没人调的 helper（共用模块老账）、把 §7 的三条性能门禁真跑一次。
2. **门面收口**：`Frame` 现在暴露 `size/size_px/dpi/dpi_scale/scale/logical/points/fill/rect/text/text_centered/fit_text_or_skip/request_close/events/telemetry`——`events()` 与 `telemetry()` 已经在里面了。缺的是 `path/fill(路径)/stroke/transform/image` 这类 2D 图元，要等 `2D` 从骨架变成实现（现在 49 个文件全是 `pub mod`）。
3. **M2（鸿蒙通路）**：鸿蒙侧的 CPU 绘制与窗口缓冲写入已能编译链接（`cases/hello_window`），缺两块——NAPI 包装接线（`src/napi.rs` 有壳）和 DevEco 的 ArkTS 工程（`demo_ohos/ohos/`）。补上后 `hello_sdk` 要在鸿蒙上跑同一个案例。
4. **M5（协作与 AI 接入）**：两个服务端已经有 CLI 与模块边界，接下来按 `04_geom23_server/*/src/lib.rs` 里的启动顺序填协议。验收口径是行为，不是文件：两台客户端经 `geom23-collab` 协同编辑同一工程不产生分叉；`geom23-mcp` 被宿主拉起后能完成 `initialize → tools/list → tools/call` 一轮。
5. 之后才是 2D 图元、3D 材质与 loader、编辑器雏形。顺序刻意的：先把同一条渲染通路在两个平台上验证两次，再堆功能。

**已知欠账（别当已完成）**：`engine/src/app.rs` 有 19 处、`runner.rs` 3 处 `cfg(target_os)`，与 `00_doc/00_必读/04_架构与依赖规则.md` §2 规则 5（「`render` 及以上，`ui` 除外，不出现 `cfg(target_os)`」）冲突——根因是 `Canvas` 只有 Windows 后端，正解是把画布契约提到 `platform`，本轮先记录不改。`2D` / `audio` / `video` 三个 crate 是纯骨架。案例侧告警未清。
