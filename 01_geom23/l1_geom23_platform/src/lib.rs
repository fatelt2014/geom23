//! `geom23_platform`：平台适配层（鸿蒙 / Windows / macOS / Linux）。
//!
//! # 定位
//!
//! 把四端原生能力翻译成契约里的 Stable 接口，供 kernel / ui / scene2d / scene3d 使用。
//! 一句话：**只做翻译，不做策略、不做渲染、不含业务**（`平台适配.md` §1）。
//! 渲染后端属 `geom23_render`，调度策略属 `geom23_kernel`，手势识别属 `geom23_ui`（§11）。
//!
//! # 目录（`平台适配.md` §4「模块划分」逐格对应）
//!
//! | 文件夹 | 层 | §4 模块 | 职责 | 对外模块 |
//! | --- | --- | --- | --- | --- |
//! | `00_common/01_backend.rs` | 公共 | `backend` | 后端 trait 与注册 | [`backend`] |
//! | `00_common/02_surface_core.rs` | 公共 | `surface_core` | 租约状态机、Generation、能力缓存 | [`surface_core`] |
//! | `00_common/03_event_queue.rs` | 公共 | `event_queue` | 输入事件缓冲、去重、归一化 | [`event_queue`] |
//! | `00_common/04_normalize.rs` | 公共 | `normalize` | DPI、安全区、时间单位换算 | [`normalize`] |
//! | `00_common/05_job_core.rs` | 公共 | `job_core` | 任务调度、取消、进度；`submit_and_wait` 逐任务 join，线程数「核心 − 2、最少 1」 | [`job_core`] |
//! | `00_common/06_diagnostics.rs` | 公共 | `diagnostics` | 设备快照 + 契约 `diagnostics::Diagnostics` 唯一实现（一行一指标） | [`diagnostics`] |
//! | `00_common/07_clock.rs` | 公共 | `clock` | 契约 `clock::Clock` 两种实现：`SystemClock`（单调秒）/ `VsyncClock`（帧时间取 vsync 时间戳） | [`clock`] |
//! | `00_common/08_fs.rs` | 公共 | `fs` | 契约 `fs::FileSystem` 实现（root 沙箱、拉取式监视） | [`fs`] |
//! | `00_common/09_process.rs` | 公共 | `process` | 进程遥测：累计 CPU 时间 + 常驻内存（性能面板读数；Windows 后端手写 FFI） | [`process`] |
//! | `01_backend/01_ohos` | 后端 | `ohos` | XComponent · NativeWindow · OH_NativeVSync（Choreographer） · napi | `ohos` |
//! | `01_backend/02_windows` | 后端 | `windows` | Win32 · DXGI · DirectWrite 输入法 | `windows` |
//! | `01_backend/03_macos` | 后端 | `macos` | NSWindow/NSView · CAMetalLayer · IOKit HID | `macos` |
//! | `01_backend/04_linux` | 后端 | `linux` | Wayland/X11 · Vulkan WSI · XIM（Wayland text-input） | `linux` |
//!
//! 每个后端目录内按 §5 的 `Backend` 能力位再拆 6 个文件：
//! `01_surface` / `02_window` / `03_input` / `04_ime` / `05_job` / `06_vsync`。
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_math` 一致；workspace 的 `rustfmt.toml` 已关掉
//! `reorder_modules`，序号不会被格式化打乱）。
//!
//! 两个跨后端只有一份写法的口，都在公共层：
//! - 窗口状态 / 显示器 → 契约 `WindowEvents`：`backend::deliver_window_events`
//!   （§12-6「暗色模式切换能通过 `WindowEvents` 收到」；后端只拉，推的动作只此一处）；
//! - 计数 / 耗时 / 成败 / 内存 → 契约 `diagnostics::Diagnostics`：
//!   [`diagnostics::DiagnosticsTable`]（同名指标落同一行，面板直接按行读）。
//!
//! # 线程模型（§9）
//!
//! | 线程 | 职责 |
//! | --- | --- |
//! | 平台主线程 | 系统 UI 事件、输入法、窗口回调（macOS / Wayland 必须在此线程） |
//! | 渲染线程 | kernel 帧循环，全平台一致 |
//! | 任务线程池 | `job` 执行 |
//!
//! 公共层（[`surface_core`] / [`event_queue`] / [`job_core`]）不做线程假设；
//! 加锁、投递、回主线程全在各后端内部完成，出 crate 只看契约类型（§9 末段）。
//!
//! # 依赖口径
//!
//! 只依赖 `geom23_contracts`，后端手写 FFI，**不引入任何第三方 crate**
//! （`00_doc/需求与目标/02_安全性保障.md`；`01_设计方案.md`：能力层只依赖 contracts、
//! 彼此零依赖，原 `geom23_math` 无调用点已摘掉）。平台特有类型（napi / HWND / NSView / wl_surface）
//! 只在各自后端目录内出现，不出 crate 边界（§10）。
//!
//! # 实现状态（2026-12-25）
//!
//! | 后端 | 状态 | 说明 |
//! | --- | --- | --- |
//! | 公共层 | 完成 | 八个模块 + 单测；`ThreadPool` 是四平台共用执行器（`submit_and_wait` 逐任务 join）；`clock` 的 `SystemClock` / `VsyncClock`、`fs` 是契约 Stable 的落地实现 |
//! | `ohos` | 完成 | `07_ndk.rs` 手写 NDK 绑定；XComponent / NativeWindow / OH_NativeVSync 真调用；显示器、DPI、安全区、暗色、按键、输入法按 §6 的 napi 通道由胶水喂入 |
//! | `windows` | 完成 | `07_win32.rs` 手写 Win32 / DWM / IMM32 / shcore 绑定；真窗口、真消息泵、DWM 节拍、IMM32 候选窗 |
//! | `macos` | 完成 | `07_objc.rs` 手写 objc / AppKit / CoreGraphics / CoreVideo / QuartzCore 绑定；`NSView` 子类经 `class_addMethod` 挂覆写，`CAMetalLayer` 交 render，`CVDisplayLink` 做节拍，`NSTextInputClient` 做输入法 |
//! | `linux` | 完成（X11） | `07_x11.rs` 手写 Xlib / XRandR / XIM 绑定；真窗口 + 真消息泵、XRandR 显示器与刷新率、XIM 组词（`XNSpotLocation` 定位候选窗）；Wayland 路线见协作看板 |
//! | a11y | 待第四期 | §2 标 Provisional、§4 未给模块格；`diagnostics` 的上报口本层已落（[`diagnostics::DiagnosticsTable`]），画面板与写 `step_log` 归上层 |
//!
//! 验证口径：
//! - Windows：真机（本机交互桌面）跑单测 + `clippy`；
//! - 鸿蒙：`cargo check/clippy --target aarch64-unknown-linux-ohos`（`x86_64-unknown-linux-ohos` 也过），
//!   运行验证需要真机（NDK 头文件据此版本手写，见 `01_backend/01_ohos/07_ndk.rs` 开头）；
//! - macOS：`cargo check/clippy --target aarch64-apple-darwin`，运行验证需要 macOS 机器；
//! - Linux：`cargo check/clippy --target x86_64-unknown-linux-gnu`，运行验证需要 X11 桌面
//!   （`07_x11.rs` 用单测断言结构体 LP64 布局，在 Linux 上跑 `cargo test -p geom23_platform` 即可校验）。

#![warn(missing_docs)]

#[path = "00_common/01_backend.rs"]
pub mod backend;
#[path = "00_common/02_surface_core.rs"]
pub mod surface_core;
#[path = "00_common/03_event_queue.rs"]
pub mod event_queue;
#[path = "00_common/10_fonts.rs"]
pub mod fonts;
#[path = "00_common/04_normalize.rs"]
pub mod normalize;
#[path = "00_common/05_job_core.rs"]
pub mod job_core;
#[path = "00_common/06_diagnostics.rs"]
pub mod diagnostics;
#[path = "00_common/07_clock.rs"]
pub mod clock;
#[path = "00_common/08_fs.rs"]
pub mod fs;
#[path = "00_common/09_process.rs"]
pub mod process;
#[path = "00_common/11_clipboard.rs"]
pub mod clipboard;
#[path = "00_common/12_dialogs.rs"]
pub mod dialogs;

// FFI 范围声明：只有四个后端模块允许 unsafe（Win32 / OHOS NDK / AppKit / Xlib 手写绑定），
// 见 `Cargo.toml` 的 `[lints.rust] unsafe_code = "deny"` 说明。
#[allow(unsafe_code)]
#[path = "01_backend/01_ohos/00_mod.rs"]
#[cfg(any(target_env = "ohos", feature = "ohos"))]
pub mod ohos;
#[allow(unsafe_code)]
#[path = "01_backend/02_windows/00_mod.rs"]
#[cfg(any(target_os = "windows", feature = "windows"))]
pub mod windows;
#[allow(unsafe_code)]
#[path = "01_backend/03_macos/00_mod.rs"]
#[cfg(any(target_os = "macos", feature = "macos"))]
pub mod macos;
#[allow(unsafe_code)]
#[path = "01_backend/04_linux/00_mod.rs"]
#[cfg(any(all(target_os = "linux", not(target_env = "ohos")), feature = "linux"))]
pub mod linux;
