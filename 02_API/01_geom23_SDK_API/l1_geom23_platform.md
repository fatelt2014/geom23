# l1_geom23_platform API

模块 51 个 / 函数 356 个 / 类型 138 个 / 常量 132 个 / 再导出 2 个；✅️完成 628 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_platform::backend`](#l1_geom23_platformbackend) | 50 | 50 | 0 | 21 | 28 | 0 | 1 |
| [`l1_geom23_platform::surface_core`](#l1_geom23_platformsurface_core) | 7 | 7 | 0 | 2 | 5 | 0 | 0 |
| [`l1_geom23_platform::event_queue`](#l1_geom23_platformevent_queue) | 10 | 10 | 0 | 3 | 7 | 0 | 0 |
| [`l1_geom23_platform::normalize`](#l1_geom23_platformnormalize) | 9 | 9 | 0 | 2 | 6 | 0 | 1 |
| [`l1_geom23_platform::job_core`](#l1_geom23_platformjob_core) | 23 | 23 | 0 | 4 | 19 | 0 | 0 |
| [`l1_geom23_platform::diagnostics`](#l1_geom23_platformdiagnostics) | 12 | 12 | 0 | 3 | 9 | 0 | 0 |
| [`l1_geom23_platform::clock`](#l1_geom23_platformclock) | 27 | 27 | 0 | 2 | 19 | 6 | 0 |
| [`l1_geom23_platform::fs`](#l1_geom23_platformfs) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_platform::process`](#l1_geom23_platformprocess) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_platform::fonts`](#l1_geom23_platformfonts) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |
| [`l1_geom23_platform::clipboard`](#l1_geom23_platformclipboard) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_platform::dialogs`](#l1_geom23_platformdialogs) | 2 | 2 | 0 | 0 | 2 | 0 | 0 |
| [`l1_geom23_platform::ohos`](#l1_geom23_platformohos) | 29 | 29 | 0 | 4 | 25 | 0 | 0 |
| [`l1_geom23_platform::ohos::surface`](#l1_geom23_platformohossurface) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`l1_geom23_platform::ohos::window`](#l1_geom23_platformohoswindow) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::ohos::input`](#l1_geom23_platformohosinput) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::ohos::ime`](#l1_geom23_platformohosime) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::ohos::job`](#l1_geom23_platformohosjob) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_platform::ohos::vsync`](#l1_geom23_platformohosvsync) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`l1_geom23_platform::ohos::ndk`](#l1_geom23_platformohosndk) | 32 | 32 | 0 | 10 | 19 | 3 | 0 |
| [`l1_geom23_platform::ohos::ndk::touch`](#l1_geom23_platformohosndktouch) | 4 | 4 | 0 | 0 | 0 | 4 | 0 |
| [`l1_geom23_platform::ohos::ndk::mouse_action`](#l1_geom23_platformohosndkmouse_action) | 4 | 4 | 0 | 0 | 0 | 4 | 0 |
| [`l1_geom23_platform::ohos::ndk::window_opt`](#l1_geom23_platformohosndkwindow_opt) | 1 | 1 | 0 | 0 | 0 | 1 | 0 |
| [`l1_geom23_platform::windows`](#l1_geom23_platformwindows) | 20 | 20 | 0 | 2 | 18 | 0 | 0 |
| [`l1_geom23_platform::windows::surface`](#l1_geom23_platformwindowssurface) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`l1_geom23_platform::windows::window`](#l1_geom23_platformwindowswindow) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_platform::windows::input`](#l1_geom23_platformwindowsinput) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_platform::windows::ime`](#l1_geom23_platformwindowsime) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::windows::job`](#l1_geom23_platformwindowsjob) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_platform::windows::vsync`](#l1_geom23_platformwindowsvsync) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::windows::win32`](#l1_geom23_platformwindowswin32) | 145 | 145 | 0 | 33 | 76 | 36 | 0 |
| [`l1_geom23_platform::windows::win32::swp`](#l1_geom23_platformwindowswin32swp) | 2 | 2 | 0 | 0 | 0 | 2 | 0 |
| [`l1_geom23_platform::windows::win32::wm`](#l1_geom23_platformwindowswin32wm) | 25 | 25 | 0 | 0 | 0 | 25 | 0 |
| [`l1_geom23_platform::windows::dialogs`](#l1_geom23_platformwindowsdialogs) | 1 | 1 | 0 | 0 | 1 | 0 | 0 |
| [`l1_geom23_platform::macos`](#l1_geom23_platformmacos) | 21 | 21 | 0 | 2 | 19 | 0 | 0 |
| [`l1_geom23_platform::macos::surface`](#l1_geom23_platformmacossurface) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`l1_geom23_platform::macos::surface::libc`](#l1_geom23_platformmacossurfacelibc) | 3 | 3 | 0 | 0 | 2 | 1 | 0 |
| [`l1_geom23_platform::macos::window`](#l1_geom23_platformmacoswindow) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_platform::macos::input::flags`](#l1_geom23_platformmacosinputflags) | 5 | 5 | 0 | 0 | 0 | 5 | 0 |
| [`l1_geom23_platform::macos::input`](#l1_geom23_platformmacosinput) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`l1_geom23_platform::macos::ime`](#l1_geom23_platformmacosime) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::macos::job`](#l1_geom23_platformmacosjob) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_platform::macos::vsync`](#l1_geom23_platformmacosvsync) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`l1_geom23_platform::linux`](#l1_geom23_platformlinux) | 19 | 19 | 0 | 2 | 17 | 0 | 0 |
| [`l1_geom23_platform::linux::surface`](#l1_geom23_platformlinuxsurface) | 2 | 2 | 0 | 1 | 1 | 0 | 0 |
| [`l1_geom23_platform::linux::window`](#l1_geom23_platformlinuxwindow) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::linux::input`](#l1_geom23_platformlinuxinput) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::linux::ime`](#l1_geom23_platformlinuxime) | 1 | 1 | 0 | 1 | 0 | 0 | 0 |
| [`l1_geom23_platform::linux::job`](#l1_geom23_platformlinuxjob) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_platform::linux::vsync`](#l1_geom23_platformlinuxvsync) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_platform::linux::x11`](#l1_geom23_platformlinuxx11) | 110 | 110 | 0 | 23 | 42 | 45 | 0 |

## `l1_geom23_platform::backend`

文件：`src/00_common/01_backend.rs` · 共 50 条（✅️完成 50 / ❌️骨架 0；类型 21 / 函数 28 / 常量 0 / 再导出 1）

```rust
enum SurfaceEvent
```
成员：`Created`, `Changed`, `Destroyed`, `Lost`
✅️完成 · Surface 的四种原始事件（§7）。后端只上报，代次与失效判定全在 [`surface_core`](crate::surface_core)。  - `Created`：原生 Surface 就绪（鸿蒙 `onSurfaceCreated`、Windows 首帧 swapchain）。 - `Changed`：尺寸 / DPI 变化（`WM_SIZE`、`viewDidChangeBackingProperties`、`configure`）。 - `Destroyed`：原生 Surface 销毁，租约撤销，`acquire` 挂起。 - `Lost`：设备丢失（Windows/Linux 驱动重置），按 `Changed` 处理。  不派生 `PartialEq`：[`NativeSurface`] 是不透明指针包装，指针相等没有语义。

```rust
struct RawSurface
```
✅️完成 · 待上报的 Surface 事件，句柄以 `usize` 存。  [`SurfaceEvent`] 带着 [`NativeSurface`]，而它刻意不是 `Send`；可后端句柄与宿主之间要靠 共享队列传递事件，所以队列里放这个 `Send` 版本，真正包装成 [`SurfaceEvent`] 的动作放到 取事件的一方（平台主线程）去做。两个后端共用同一份。

```rust
RawSurface::created(native: usize, extent: Extent2D, dpi: f32) -> Self
```
✅️完成 · 新建：原生句柄原值 + 尺寸 + 密度。

```rust
RawSurface::changed(extent: Extent2D, dpi: f32) -> Self
```
✅️完成 · 尺寸 / 密度变化。

```rust
RawSurface::destroyed() -> Self
```
✅️完成 · 销毁。

```rust
RawSurface::lost() -> Self
```
✅️完成 · 丢失。

```rust
RawSurface::into_event(self) -> SurfaceEvent
```
✅️完成 · 还原成契约的原始事件（只能在持有真实句柄语义的主线程调用）。

```rust
struct RawPointer
```
成员：`device`, `pointer`, `kind`, `pos_px`, `pressure`, `tilt`, `button`, `wheel_delta`, `stamp`
✅️完成 · 一条未归一化的指针事件：坐标为物理像素，时间为平台基准。  归一化（→ vp、→ 秒）在 [`normalize`](crate::normalize) 做，后端不做算术（§8）。

```rust
struct RawKey
```
成员：`key`, `modifiers`, `state`, `stamp`
✅️完成 · 一条未归一化的按键事件。

```rust
enum RawInput
```
成员：`Pointer`, `Key`
✅️完成 · 未归一化的输入事件。

```rust
trait SurfaceBackend: Send
```
✅️完成 · Surface 后端：原生窗口句柄、能力、代次来源（§2 `surface`）。

```rust
SurfaceBackend::poll_event(&mut self) -> Option<SurfaceEvent>
```
✅️完成 · 取一条待处理的原生 Surface 事件；无事件返回 `None`。

```rust
SurfaceBackend::caps(&self) -> SurfaceCaps
```
✅️完成 · 能力快照（设备探测后缓存，[`surface_core`](crate::surface_core) 负责持有）。

```rust
trait WindowBackend: Send
```
✅️完成 · 窗口后端：窗口状态、显示器、安全区（§2 `window`）。

```rust
WindowBackend::poll_state(&mut self) -> Option<WindowState>
```
✅️完成 · 取窗口状态变化；无变化返回 `None`。

```rust
WindowBackend::poll_displays(&mut self) -> Option<Vec<DisplayInfo>>
```
✅️完成 · 取显示器集合；无变化返回 `None`。

```rust
WindowBackend::safe_area(&self) -> Insets
```
✅️完成 · 安全区（避让区），逻辑单位；无安全区平台四值全零（§6）。

```rust
deliver_window_events(window: &mut dyn WindowBackend, sink: &mut dyn WindowEvents) -> bool
```
✅️完成 · 把窗口后端的变化交付给契约 [`WindowEvents`]（`平台适配.md` §12-6：暗色模式切换要能经 `WindowEvents` 收到；§13 四期「diagnostics 四端对齐」也走这条口）。  后端只提供 `poll_state` / `poll_displays`（§5 内部接口、拉模式），把「拉」翻成契约的「推」 只在这里写一次：上层每帧传一个 sink 进来，四个后端共用同一段，不必各写一遍。 返回本次是否真的交付了内容（供「有没有变化」的一次判断）。

```rust
trait InputBackend: Send
```
✅️完成 · 输入后端：把原生输入翻成 [`RawInput`]（§2 `input`）。

```rust
InputBackend::poll_input(&mut self) -> Option<RawInput>
```
✅️完成 · 取一条原始输入；无输入返回 `None`。

```rust
trait ImeBackend: Send
```
✅️完成 · 输入法后端（§2 `ime`）。

```rust
ImeBackend::poll_event(&mut self) -> Option<ImeEvent>
```
✅️完成 · 取一条输入法事件；无事件返回 `None`。

```rust
ImeBackend::set_anchor(&mut self, p: Point2D)
```
✅️完成 · 设置候选窗锚点，逻辑单位、Y 向下。

```rust
pub use crate::job_core::JobHandle;
```
✅️完成 · 任务句柄；与 [`job_core::JobHandle`](crate::job_core::JobHandle) 是同一个类型，避免两套账。

```rust
trait JobBackend: Send + Sync
```
✅️完成 · 任务后端：后台任务、取消、进度（§2 `job`）。

```rust
JobBackend::spawn(&self, label: &str, job: Box<dyn Job>, cancel: CancelToken) -> JobHandle
```
✅️完成 · 提交任务；`label` 只用于诊断面板。

```rust
JobBackend::progress(&self, handle: JobHandle) -> Progress
```
✅️完成 · 取进度读数。

```rust
JobBackend::cancel(&self, handle: JobHandle)
```
✅️完成 · 请求取消。

```rust
struct VsyncTick
```
成员：`stamp`, `interval`, `source`
✅️完成 · 一次帧节拍读数。

```rust
trait VsyncBackend: Send
```
✅️完成 · 帧节拍后端（§2 `vsync`、§6 帧节拍一行）。

```rust
VsyncBackend::wait(&mut self) -> VsyncTick
```
✅️完成 · 阻塞到下一个节拍。

```rust
VsyncBackend::set_interval(&mut self, seconds: f64)
```
✅️完成 · 声明期望帧间隔，秒；`0` 表示不按固定间隔唤醒。

```rust
struct WindowOptions
```
成员：`title`, `width`, `height`, `resizable`
✅️完成 · 开窗选项：后端唯一的建窗输入，平台无关。

```rust
enum PumpStatus
```
成员：`Idle`, `Processed`, `Quit`
✅️完成 · 一次消息泵的结果。

```rust
trait Backend: Send + Sync
```
✅️完成 · 后端注册：一个平台一份，六个能力各返回独立句柄。

```rust
Backend::name(&self) -> &'static str
```
✅️完成 · 后端名：`ohos` / `windows` / `macos` / `linux` / `null`。

```rust
Backend::surface(&self) -> Box<dyn SurfaceBackend>
```
✅️完成 · Surface 能力。

```rust
Backend::window(&self) -> Box<dyn WindowBackend>
```
✅️完成 · 窗口能力。

```rust
Backend::input(&self) -> Box<dyn InputBackend>
```
✅️完成 · 输入能力。

```rust
Backend::ime(&self) -> Option<Box<dyn ImeBackend>>
```
✅️完成 · 输入法能力；无输入法的目标返回 `None`。

```rust
Backend::job(&self) -> Box<dyn JobBackend>
```
✅️完成 · 任务能力。

```rust
Backend::vsync(&self) -> Box<dyn VsyncBackend>
```
✅️完成 · 帧节拍能力。

```rust
struct NullBackend
```
✅️完成 · 空后端：没有可用平台后端时的兜底，保证 crate 在任何目标都能编译。  所有 `poll_*` 恒返回 `None`，`ime` 返回 `None`，任务与节拍是未接线状态。 它让上层在「后端缺失」时拿到明确的空实现，而不是 `cfg` 掉整棵调用链。

```rust
NullBackend::new() -> Self
```
✅️完成 · 新建空后端。

```rust
struct NullSurface
```
✅️完成 · 空 Surface 后端。

```rust
struct NullWindow
```
✅️完成 · 空窗口后端。

```rust
struct NullInput
```
✅️完成 · 空输入后端。

```rust
struct NullJob
```
✅️完成 · 空任务后端。

```rust
struct NullVsync
```
✅️完成 · 空节拍后端。

```rust
platform_backend() -> Box<dyn Backend>
```
✅️完成 · 按编译目标选后端；交叉编译时可用 Cargo 特性强制指定（§10）。  顺序即优先级：鸿蒙 → Windows → macOS → Linux → [`NullBackend`]。 用 `cfg!` 而不是 `#[cfg]` 分支，是为了让判据与 `lib.rs` 的 `#[path]` 声明保持同一份写法。

## `l1_geom23_platform::surface_core`

文件：`src/00_common/02_surface_core.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 2 / 函数 5 / 常量 0 / 再导出 0）

```rust
enum SurfacePhase
```
成员：`Vacant`, `Leased`, `Suspended`
✅️完成 · 状态机的阶段视图，给诊断与调试用。

```rust
struct SurfaceCore
```
成员：`phase`, `generation`, `extent`, `dpi`, `caps`, `native`
✅️完成 · 公共层唯一的 Surface 状态机，四平台共用。

```rust
SurfaceCore::new() -> Self
```
✅️完成 · 新建：`Vacant`、代次为 [`Generation::FIRST`]、零尺寸。

```rust
SurfaceCore::on_event(&mut self, event: SurfaceEvent)
```
✅️完成 · 吃进一条后端原始事件，推进状态机。

```rust
SurfaceCore::revoke(&mut self)
```
✅️完成 · 撤销租约：渲染侧提交前失败路径用。

```rust
SurfaceCore::verify(&self, generation: Generation) -> Result<()>
```
✅️完成 · 提交前校验代次：不一致一律 [`ContractError::StaleGeneration`]。

```rust
SurfaceCore::is_ready(&self) -> bool
```
✅️完成 · 是否可提交（有租约且句柄非空）。

## `l1_geom23_platform::event_queue`

文件：`src/00_common/03_event_queue.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 3 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct QuietWindowEvents
```
✅️完成 · 窗口事件空接收器：只把消息泵转起来，不消费窗口状态 / 显示器快照。

```rust
struct EventCollector
```
成员：`pointers`, `keys`
✅️完成 · 一帧内收到的输入事件收集器：实现契约 [`InputSink`]，宿主 `drain` 后直接读两个 `Vec`。  每帧清空一次（[`EventCollector::clear`]），收集到的顺序就是 `InputSource::drain` 的派发顺序。

```rust
EventCollector::clear(&mut self)
```
✅️完成 · 清空本帧事件（下一帧 `drain` 前调）。

```rust
EventCollector::is_empty(&self) -> bool
```
✅️完成 · 本帧是否既没有指针事件也没有键盘事件。

```rust
struct InputEventQueue
```
成员：`raw`, `ctx`, `dropped`
✅️完成 · 无锁输入队列的公共外壳。

```rust
InputEventQueue::new(ctx: NormalizeContext) -> Self
```
✅️完成 · 由归一化上下文新建空队列。

```rust
InputEventQueue::push(&mut self, raw: RawInput)
```
✅️完成 · 入队；平台线程调用，不做任何换算。

```rust
InputEventQueue::len(&self) -> usize
```
✅️完成 · 待抽干条数。

```rust
InputEventQueue::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
InputEventQueue::clear(&mut self)
```
✅️完成 · 丢弃全部待抽干事件（窗口失焦、Surface 重建后清场）。

## `l1_geom23_platform::normalize`

文件：`src/00_common/04_normalize.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 6 / 常量 0 / 再导出 1）

```rust
pub use geom23_contracts::window::Insets;
```
✅️完成 · 安全区（避让区），逻辑单位。  鸿蒙取避让区、macOS 取刘海与底部栏；Windows / Linux 恒为全零（§6）。 类型本体在契约 `window::Insets`（一名词一处定义），这里只再导出， 供平台内部沿用 `Insets` 名。

```rust
struct ScreenMetrics
```
成员：`scale_factor`, `size_px`, `safe_area`, `dark_mode`
✅️完成 · 屏幕度量：一次归一化要用到的全部静态量。

```rust
struct NormalizeContext
```
成员：`metrics`, `time_origin`
✅️完成 · 归一化上下文：屏幕度量 + 时间基准。

```rust
NormalizeContext::px_to_vp(&self, px: f64) -> f64
```
✅️完成 · 物理像素 → 逻辑单位；`scale_factor` 非正时按 1 处理，不产生除零。

```rust
NormalizeContext::vp_to_px(&self, vp: f64) -> f64
```
✅️完成 · 逻辑单位 → 物理像素，与 [`Self::px_to_vp`] 互逆。

```rust
NormalizeContext::seconds(&self, stamp: f64) -> f64
```
✅️完成 · 平台时间戳 → 家族秒。

```rust
NormalizeContext::pointer(&self, raw: &RawPointer) -> PointerEvent
```
✅️完成 · 指针归一化：像素 → vp、时间戳 → 秒。

```rust
NormalizeContext::key(&self, raw: &RawKey) -> KeyEvent
```
✅️完成 · 按键归一化：只换时间单位，修饰键与键码原样透传。

```rust
NormalizeContext::dispatch(&self, raw: RawInput, sink: &mut dyn InputSink)
```
✅️完成 · 分发一条原始事件到 `sink`；`DrainInput` 阶段由队列逐条调用。  不做手势识别、不去重（§8：手势识别归 ui）。

## `l1_geom23_platform::job_core`

文件：`src/00_common/05_job_core.rs` · 共 23 条（✅️完成 23 / ❌️骨架 0；类型 4 / 函数 19 / 常量 0 / 再导出 0）

```rust
struct JobHandle(pub u64)
```
✅️完成 · 任务句柄，进程内唯一。

```rust
struct JobEntry
```
成员：`handle`, `label`, `progress`, `cancel`
✅️完成 · 一条任务记录。

```rust
JobEntry::is_finished(&self) -> bool
```
✅️完成 · 是否已完成；`total == 0` 视为未完成（总数未知）。

```rust
struct JobCore
```
成员：`next_id`, `entries`
✅️完成 · 任务账本。

```rust
JobCore::new() -> Self
```
✅️完成 · 新建空账本。

```rust
JobCore::submit(&mut self, label: impl Into<String>) -> (JobHandle, CancelToken)
```
✅️完成 · 登记一次提交，返回句柄与要交给执行方的取消令牌。

```rust
JobCore::submit_with(&mut self, label: impl Into<String>, cancel: CancelToken) -> JobHandle
```
✅️完成 · 用调用方给的取消令牌登记一次提交；令牌就是取消通道，不另建。

```rust
JobCore::report(&mut self, handle: JobHandle, progress: Progress)
```
✅️完成 · 写入进度读数；未知句柄忽略。

```rust
JobCore::cancel(&mut self, handle: JobHandle)
```
✅️完成 · 请求取消；未知句柄忽略。

```rust
JobCore::retain_unfinished(&mut self) -> usize
```
✅️完成 · 清掉已完成的任务，返回清掉的条数；在帧末调用，避免账本无限增长。

```rust
JobCore::len(&self) -> usize
```
✅️完成 · 在册条数。

```rust
JobCore::is_empty(&self) -> bool
```
✅️完成 · 是否没有在册任务。

```rust
struct ThreadPool
```
✅️完成 · 固定线程数执行器：账本 + 通道 + 工作线程，四平台共用。  `Drop` 时关通道并 join 全部线程；克隆只是共享同一个池。

```rust
ThreadPool::new(threads: usize) -> Self
```
✅️完成 · 建池；线程数夹在 `1..=64`。

```rust
ThreadPool::default_threads() -> usize
```
✅️完成 · 默认线程数：可用并行度 − 2，最少 1（`01_设计方案.md` §8 的口径）。

```rust
ThreadPool::with_threads(threads: usize) -> Self
```
✅️完成 · 指定线程数建池；与 [`ThreadPool::new`] 同一入口，名字写清「线程数由调用方定」。

```rust
ThreadPool::submit(&self, label: &str, job: Box<dyn Job>, cancel: CancelToken) -> JobHandle
```
✅️完成 · 提交并立刻排队执行。

```rust
ThreadPool::submit_and_wait(&self, label: &str, job: Box<dyn Job>, cancel: CancelToken) -> Progress
```
✅️完成 · 提交并**等这条任务跑完**，返回最终进度（逐任务 join）。  与 [`ThreadPool::submit`] 只差「这里等结果」：任一工作线程接单，跑完把最终进度发回来； 池已关闭、没人接单时退化成账本里的当前读数，不会无限阻塞。 占住一个调用线程等一个工作线程，别在池内任务里再调它（线程数不足会自锁）。

```rust
ThreadPool::progress(&self, handle: JobHandle) -> Progress
```
✅️完成 · 进度读数。

```rust
ThreadPool::cancel(&self, handle: JobHandle)
```
✅️完成 · 请求取消。

```rust
ThreadPool::threads(&self) -> usize
```
✅️完成 · 线程数。

```rust
ThreadPool::is_idle(&self) -> bool
```
✅️完成 · 是否所有在册任务都已跑完。

```rust
ThreadPool::retain_unfinished(&self) -> usize
```
✅️完成 · 清掉已完成任务，返回条数。

## `l1_geom23_platform::diagnostics`

文件：`src/00_common/06_diagnostics.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 3 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct DeviceInfo
```
成员：`backend`, `os`, `arch`, `caps`, `displays`
✅️完成 · 设备与能力快照，诊断面板与日志头都读它。

```rust
DeviceInfo::describe(backend: &dyn Backend) -> Self
```
✅️完成 · 从后端取基本信息；能力与显示器由调用方在 `Created` 之后补齐。

```rust
DeviceInfo::with_caps(mut self, caps: SurfaceCaps) -> Self
```
✅️完成 · 补上能力快照。

```rust
DeviceInfo::with_displays(mut self, displays: Vec<DisplayInfo>) -> Self
```
✅️完成 · 补上显示器集合。

```rust
struct DiagRow
```
成员：`counter`, `sample_ms`, `samples`, `calls`, `failures`
✅️完成 · 一行指标：一个 `name` 一个格子，契约三个上报口都落在这同一行上。  `counter` 是瞬时量（同名覆盖），`sample_ms` / `samples` 是耗时（同名累加）， `calls` / `failures` 是成败计数。面板要「耗时 + 成败」两列对齐时，靠的就是同一行。

```rust
DiagRow::mean_ms(&self) -> f64
```
✅️完成 · 平均耗时，毫秒；没采样过返回零。

```rust
struct DiagnosticsTable
```
✅️完成 · 诊断表：契约 [`Diagnostics`] 的平台侧实现（Provisional，`平台适配.md` §13 四期四端对齐）。  平台只负责把表交出去；谁来画面板、谁写 `step_log` 是上层的事。

```rust
DiagnosticsTable::new(info: DeviceInfo) -> Self
```
✅️完成 · 用设备快照建表。

```rust
DiagnosticsTable::device(&self) -> &DeviceInfo
```
✅️完成 · 设备快照。

```rust
DiagnosticsTable::memory_bytes(&self) -> u64
```
✅️完成 · 最近一次上报的内存占用，字节。

```rust
DiagnosticsTable::row(&self, name: &'static str) -> Option<&DiagRow>
```
✅️完成 · 按名字取一行（面板逐行取用）。

```rust
DiagnosticsTable::rows(&self) -> &[(&'static str, DiagRow)]
```
✅️完成 · 全部行，按首次上报顺序（面板顺序稳定）。

## `l1_geom23_platform::clock`

文件：`src/00_common/07_clock.rs` · 共 27 条（✅️完成 27 / ❌️骨架 0；类型 2 / 函数 19 / 常量 6 / 再导出 0）

```rust
const WAKE_INPUT: u8 = 1 << 0
```
✅️完成 · 唤醒原因位：输入到达。

```rust
const WAKE_DIRTY: u8 = 1 << 1
```
✅️完成 · 唤醒原因位：脏标记。

```rust
const WAKE_JOB_DONE: u8 = 1 << 2
```
✅️完成 · 唤醒原因位：异步任务完成。

```rust
const WAKE_TIMER: u8 = 1 << 3
```
✅️完成 · 唤醒原因位：动画 / 计时器到期。

```rust
const WAKE_EXTERNAL: u8 = 1 << 4
```
✅️完成 · 唤醒原因位：外部请求。

```rust
struct SystemClock
```
✅️完成 · 平台时钟：契约 [`Clock`] 的实现（Stable）。

```rust
SystemClock::new() -> Self
```
✅️完成 · 以当前时刻为纪元起点新建。

```rust
SystemClock::with_epoch(epoch: f64) -> Self
```
✅️完成 · 用给定纪元起点新建（挂钟秒，测试或嵌入式时间基准用）。

```rust
SystemClock::step(&mut self, real_delta: f64) -> FrameClock
```
✅️完成 · 按给定的真实间隔推进一帧（不读系统时钟，供测试与垂直同步时间戳直接喂入）。  这是 [`Clock::frame`] 的确定性内核：帧间隔守卫、缩放、序号与快照都在这里。

```rust
SystemClock::take_wake_mask(&mut self) -> u8
```
✅️完成 · 取走并清空全部唤醒原因位（内核在帧末调用）。

```rust
SystemClock::has_wake(&self) -> bool
```
✅️完成 · 当前是否有待取走的唤醒原因。

```rust
SystemClock::is_woken(&self, source: WakeSource) -> bool
```
✅️完成 · 某个唤醒原因是否待取走。

```rust
SystemClock::frame_index(&self) -> u64
```
✅️完成 · 已推进的帧数。

```rust
SystemClock::last_delta(&self) -> f64
```
✅️完成 · 上一帧缩放后的 delta（秒）。

```rust
SystemClock::frame_interval(&self) -> f64
```
✅️完成 · 声明的帧间隔（秒）。

```rust
const DEFAULT_FRAME_INTERVAL: f64 = 1.0 / 60.0
```
✅️完成 · 默认标称帧间隔：60 Hz。

```rust
struct VsyncClock
```
✅️完成 · 垂直同步时钟：契约 [`Clock`] 的第二种实现，`delta` 取显示节拍的时间戳。  用法（内核 `run_frame(&mut dyn Clock)` 之前各来一次）： ```text let tick = vsync.wait();     // 阻塞到下一个节拍 clock.feed(tick);            // 记下时间戳（顺带用 tick.interval 校准标称周期） driver.run_frame(&mut clock) // 内部 clock.frame() 取 now / delta / frame_index ```  口径（看板 2026-12-25 裁定）： - `now` / `delta` / `frame_index` 全取自 [`VsyncTick`] 时间戳；**首帧 `delta` 恒 0**； - `delta` = 本次 `stamp` − 上次 `stamp`，时间戳回拨（变小）**夹 0**，不出负值； - 没喂节拍时退化成按标称刷新率 `period` 推进（`set_frame_interval` 改它），首帧仍 0； - 时间缩放 / 暂停 / 唤醒位 / 帧间隔守卫复用 [`SystemClock`]，两条时间轴口径一致。

```rust
VsyncClock::new(period: f64) -> Self
```
✅️完成 · 用标称帧间隔（秒）新建；非法周期回落 60 Hz。

```rust
VsyncClock::with_epoch(epoch: f64, period: f64) -> Self
```
✅️完成 · 用给定纪元起点与标称帧间隔新建（测试用）。

```rust
VsyncClock::feed(&mut self, tick: VsyncTick)
```
✅️完成 · 收一个节拍：记下时间戳，并用它的 `interval` 校准标称周期（非法间隔忽略）。  同一帧内多次收到只保留最后一个——进帧只看最新那次节拍。

```rust
VsyncClock::period(&self) -> f64
```
✅️完成 · 当前标称帧间隔（秒）。

```rust
VsyncClock::has_pending(&self) -> bool
```
✅️完成 · 是否有还没进帧的节拍。

```rust
VsyncClock::take_wake_mask(&mut self) -> u8
```
✅️完成 · 取走并清空全部唤醒原因位。

```rust
VsyncClock::has_wake(&self) -> bool
```
✅️完成 · 当前是否有待取走的唤醒原因。

```rust
VsyncClock::is_woken(&self, source: WakeSource) -> bool
```
✅️完成 · 某个唤醒原因是否待取走。

```rust
VsyncClock::frame_index(&self) -> u64
```
✅️完成 · 已推进的帧数。

```rust
VsyncClock::last_delta(&self) -> f64
```
✅️完成 · 上一帧缩放后的 delta（秒）。

## `l1_geom23_platform::fs`

文件：`src/00_common/08_fs.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct SandboxFs
```
✅️完成 · 以某个目录为根的沙箱文件系统。

```rust
SandboxFs::new(root: impl AsRef<Path>) -> Result<Self>
```
✅️完成 · 以 `root` 为沙箱根新建；目录不存在或不可规范化时返回 [`ContractError::Io`]。  `root` 为空串表示不限根（仅桌面端允许），此时 `root()` 返回空串。

```rust
SandboxFs::is_unbounded(&self) -> bool
```
✅️完成 · 沙箱是否不限根（桌面端模式）。

## `l1_geom23_platform::process`

文件：`src/00_common/09_process.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
process_cpu_time_ns() -> Option<u64>
```
✅️完成 · 进程遥测：本进程的 CPU 时间与常驻内存（性能面板「CPU / 内存（CPU）」两行的读数来源）。  # 口径  - [`process_cpu_time_ns`]：本进程累计 CPU 时间（user + kernel，纳秒）。调用方按两次采样的 增量 ÷ 墙钟增量折算占用率（单核满载 = 100%，多线程可超过 100%），本模块不存历史。 - [`process_resident_bytes`]：本进程工作集（常驻内存 RSS，字节）。 - 取不到（非 Windows 后端 / 系统调用失败）一律返回 `None`，由面板印 `--`，不拿 0 冒充实测。  # 后端落点  | 平台 | 实现 | 状态 | | --- | --- | --- | | Windows | `01_backend/02_windows/07_win32.rs`：`GetProcessTimes` + `GetProcessMemoryInfo` | ✅ | | 鸿蒙 / macOS / Linux | 暂无（不伪造读数） | 返回 `None`，缺口记协作看板 `geom23_platform` 小节 | 本进程累计 CPU 时间（user + kernel，纳秒）；取不到返回 `None`。  占用率 =（本次 CPU 时间 − 上次 CPU 时间）÷（本次墙钟 − 上次墙钟）× 100%。

```rust
process_resident_bytes() -> Option<u64>
```
✅️完成 · 本进程常驻内存（工作集，字节）；取不到返回 `None`。

## `l1_geom23_platform::fonts`

文件：`src/00_common/10_fonts.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
bundled_ui_font_bytes() -> &'static [u8]
```
✅️完成 · 界面内置字体字节（V2 口径的 HarmonyOS Sans SC Regular）。

```rust
font_candidates(env_name: Option<&str>) -> Vec<PathBuf>
```
✅️完成 · 界面字体候选路径（按优先级）：  1. 环境变量 `env_name` 指定的路径（若给了非空名且变量非空）排最前——用于跑测 / 部署时换字； 2. 平台默认字体目录里的候选文件（Windows：`%WINDIR%\Fonts\` 下 [`WINDOWS_FONT_FILES`]，文件存在才列）； 3. 非 Windows 桌面（开发 / 云主机）列常见系统字体路径（存在才列），没有就返回空表（调用方兜底）。  调用方按顺序尝试读取 + 解析，第一个能解析成功的为准（解析归 `geom23_text::fontdata::FontData`）。

```rust
read_font_bytes(path: &Path) -> Result<Vec<u8>, ContractError>
```
✅️完成 · 读一个字体文件字节（走无根 [`SandboxFs`]，绝对路径允许越出根；桌面端口径）。

## `l1_geom23_platform::clipboard`

文件：`src/00_common/11_clipboard.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
copy_text(text: &str) -> bool
```
✅️完成 · 把文本写入系统剪贴板；返回是否成功。  失败不静默吞：调用方（例如「复制代码」按钮）据 `false` 给用户提示「剪贴板不可用」。

## `l1_geom23_platform::dialogs`

文件：`src/00_common/12_dialogs.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 2 / 常量 0 / 再导出 0）

```rust
save_file(title: &str, default_name: &str, owner: usize) -> Option<PathBuf>
```
✅️完成 · 弹「另存为」对话框：返回用户选中的落盘路径；取消或失败都返回 `None`。  `owner` 是父窗口的原生句柄原值（Windows 是 `HWND` 的 `usize`；`0` = 无父窗）。

```rust
save_file_detailed( title: &str, default_name: &str, owner: usize, ) -> Result<Option<PathBuf>, String>
```
✅️完成 · 同 [`save_file`]，但把失败原因带出来（`Ok(None)` = 用户取消；`Err(原因)` = COM 坏了）。  # Errors  COM 初始化 / 建对话框 / 设置选项失败时返回带 HRESULT 的原因串；非 Windows 平台返回未实现。

## `l1_geom23_platform::ohos`

文件：`src/01_backend/01_ohos/00_mod.rs` · 共 29 条（✅️完成 29 / ❌️骨架 0；类型 4 / 函数 25 / 常量 0 / 再导出 0）

```rust
type AnchorSink = Box<dyn Fn(Point2D) + Send + Sync>
```
✅️完成 · 候选窗锚点回调：napi 胶水把逻辑坐标交给 ArkUI 的输入法候选框。

```rust
struct OhosMetrics
```
成员：`scale_factor`, `dark_mode`, `fullscreen`, `fold`, `safe_area`, `displays`
✅️完成 · 胶水喂上来的系统配置（显示器 / DPI / 安全区 / 暗色模式）。  这些量在鸿蒙只有 ArkTS API，native 侧拿不到也不该猜，所以由 napi 胶水填进来。

```rust
struct OhosHost
```
✅️完成 · 真正持有鸿蒙状态的宿主。

```rust
OhosHost::new() -> Self
```
✅️完成 · 新建（不需要原生句柄；Surface 由 XComponent 回调送进来）。

```rust
OhosHost::attach_xcomponent( &self, component: *mut OH_NativeXComponent, ) -> Result<(), ContractError>
```
✅️完成 · 绑定 XComponent 并注册原生回调。  napi 胶水里的一行：`OH_NativeXComponent_GetXComponentId` 拿到 component 指针后转调这里。  # Safety  `component` 必须是 ArkUI 交下来的、在宿主存活期间有效的 `OH_NativeXComponent *`。

```rust
OhosHost::push_metrics(&self, metrics: OhosMetrics)
```
✅️完成 · 胶水喂一条系统配置；只有真变化才派发一次 `WindowState`。

```rust
OhosHost::push_key( &self, key: geom23_contracts::input::KeyCode, state: geom23_contracts::input::KeyState, )
```
✅️完成 · 胶水喂一条按键。

```rust
OhosHost::push_pointer( &self, kind: geom23_contracts::input::PointerKind, pointer: i32, pos_px: Point2D, force: f32, )
```
✅️完成 · 胶水喂一条指针事件（组件像素坐标，归一化交给 [`normalize`](crate::normalize)）。

```rust
OhosHost::push_wheel(&self, pointer: i32, pos_px: Point2D, delta: f32)
```
✅️完成 · 胶水喂滚轮增量（单位「行」，正为向上）。

```rust
OhosHost::ime_start(&self)
```
✅️完成 · 输入法：开始组词。

```rust
OhosHost::ime_update(&self, text: String, cursor_bytes: u32)
```
✅️完成 · 输入法：组词内容更新（字节偏移为光标）。

```rust
OhosHost::ime_commit(&self, text: String)
```
✅️完成 · 输入法：上屏。

```rust
OhosHost::ime_end(&self)
```
✅️完成 · 输入法：结束组词。

```rust
OhosHost::set_anchor_sink(&self, sink: AnchorSink)
```
✅️完成 · 注册候选窗锚点回调（胶水把坐标交给 ArkUI）。

```rust
OhosHost::pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus
```
✅️完成 · 泵一轮：鸿蒙没有消息循环，这里只是把系统回调攒下的事件送进公共层并派发。

```rust
OhosHost::request_quit(&self)
```
✅️完成 · 请求结束帧循环（应用退出时由胶水调；Surface 销毁**不算**退出，见 [`surface::on_destroyed`]）。

```rust
OhosHost::window_state(&self) -> WindowState
```
✅️完成 · 当前窗口状态。

```rust
OhosHost::safe_area(&self) -> Insets
```
✅️完成 · 安全区（vp）。

```rust
OhosHost::displays(&self) -> Vec<DisplayInfo>
```
✅️完成 · 最近一次显示器枚举结果。

```rust
OhosHost::take_ime_events(&self) -> Vec<ImeEvent>
```
✅️完成 · 取走输入法事件。

```rust
OhosHost::take_wheel_delta(&self) -> f32
```
✅️完成 · 取走累计滚轮增量。

```rust
OhosHost::candidate_anchor(&self) -> Point2D
```
✅️完成 · 候选窗锚点（vp），最近一次 `ImeHost::set_candidate_anchor` 的值。

```rust
OhosHost::native_window(&self) -> *mut OHNativeWindow
```
✅️完成 · 当前原生窗口句柄（`OHNativeWindow *`），交给 render 建 swapchain 用。

```rust
OhosHost::surface_id(&self) -> Option<u64>
```
✅️完成 · 当前 surfaceId（Vulkan / GLES WSI 用）。

```rust
OhosHost::backend(&self) -> OhosBackend
```
✅️完成 · 组装契约 §5 的注册项。

```rust
OhosHost::jobs(&self) -> job::OhosJob
```
✅️完成 · 任务池句柄。

```rust
struct OhosBackend
```
✅️完成 · 鸿蒙后端注册项（§5）：六个能力各返回一份共享同一状态的句柄。

```rust
OhosBackend::new() -> Self
```
✅️完成 · 新建不持有 XComponent 的注册项：能力探测与任务池可用，Surface / 输入要等 [`OhosBackend::attach_xcomponent`] 之后才有事件。  需要窗口状态、输入法、任务进度这些「宿主才有」的能力时，走 [`OhosHost::backend`]，那是同一份状态的权威实例。

```rust
OhosBackend::attach_xcomponent( &self, component: *mut OH_NativeXComponent, ) -> Result<(), ContractError>
```
✅️完成 · 绑定 XComponent 到本注册项的共享状态。  # Safety  `component` 必须是 ArkUI 交下来的、在本注册项存活期间有效的 `OH_NativeXComponent *`。

## `l1_geom23_platform::ohos::surface`

文件：`src/01_backend/01_ohos/01_surface.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct OhosSurface
```
✅️完成 · 鸿蒙 Surface 后端句柄：与宿主共享同一份状态。

```rust
probe_caps() -> SurfaceCaps
```
✅️完成 · 能力探测：真 `dlopen` 加载系统图形库并查入口符号。  - `vulkan_ohos`：`libvulkan.so` 里有 `vkCreateInstance`； - `gles_version`：优先 `libGLESv3.so`（30），退到 `libGLESv2.so`（20）。  `max_texture_dim` 与 `raytrace_compute` 属设备级探测，由 `geom23_render` 拿到 `OHNativeWindow` 建好 device 后回填（`00_doc/00_契约.md` §2：谁探测谁填）。

## `l1_geom23_platform::ohos::window`

文件：`src/01_backend/01_ohos/02_window.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct OhosWindow
```
✅️完成 · 鸿蒙窗口后端句柄。

## `l1_geom23_platform::ohos::input`

文件：`src/01_backend/01_ohos/03_input.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct OhosInput
```
✅️完成 · 鸿蒙输入后端句柄。

## `l1_geom23_platform::ohos::ime`

文件：`src/01_backend/01_ohos/04_ime.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct OhosIme
```
✅️完成 · 鸿蒙输入法后端句柄。

## `l1_geom23_platform::ohos::job`

文件：`src/01_backend/01_ohos/05_job.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct OhosJob
```
✅️完成 · 鸿蒙任务后端句柄：克隆只是共享同一个池。

```rust
OhosJob::new(threads: usize) -> Self
```
✅️完成 · 按线程数建池（夹在 `1..=64`）。

```rust
OhosJob::threads(&self) -> usize
```
✅️完成 · 池内工作线程数。

```rust
OhosJob::is_idle(&self) -> bool
```
✅️完成 · 是否所有任务都已跑完。

```rust
OhosJob::retain_unfinished(&self) -> usize
```
✅️完成 · 清掉已完成任务，返回条数。

## `l1_geom23_platform::ohos::vsync`

文件：`src/01_backend/01_ohos/06_vsync.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct OhosVsync
```
✅️完成 · 鸿蒙帧节拍后端。

```rust
OhosVsync::period(&self) -> f64
```
✅️完成 · 系统刷新周期（秒）；取不到返回 `0`。

## `l1_geom23_platform::ohos::ndk`

文件：`src/01_backend/01_ohos/07_ndk.rs` · 共 32 条（✅️完成 32 / ❌️骨架 0；类型 10 / 函数 19 / 常量 3 / 再导出 0）

```rust
type OHNativeWindow = c_void
```
✅️完成 · 原生窗口（`OHNativeWindow`，即 `struct NativeWindow *`）。

```rust
type OH_NativeXComponent = c_void
```
✅️完成 · XComponent 实例（`OH_NativeXComponent *`）。

```rust
type OH_NativeVSync = c_void
```
✅️完成 · 帧节拍对象（`OH_NativeVSync *`）。

```rust
const MAX_TOUCH_POINTS: usize = 10
```
✅️完成 · XComponent 一次上报的最大触摸点数（`OH_MAX_TOUCH_POINTS_NUMBER`）。

```rust
const CLOCK_MONOTONIC: c_int = 1
```
✅️完成 · 单调时钟 id（`CLOCK_MONOTONIC`）。

```rust
const RTLD_NOW: c_int = 2
```
✅️完成 · `dlopen` 立即解析。

```rust
struct OH_NativeXComponent_TouchPoint
```
成员：`id`, `x`, `y`, `screen_x`, `screen_y`, `kind`, `size`, `force`, `device_id`, `time_stamp`
✅️完成 · 一个触摸点（`OH_NativeXComponent_TouchPoint`）。

```rust
struct OH_NativeXComponent_TouchEvent
```
成员：`id`, `x`, `y`, `screen_x`, `screen_y`, `kind`, `size`, `force`, `device_id`, `time_stamp`, `touch_points`, `num_points`
✅️完成 · 一次触摸事件（`OH_NativeXComponent_TouchEvent`）。

```rust
struct OH_NativeXComponent_MouseEvent
```
成员：`x`, `y`, `screen_x`, `screen_y`, `time_stamp`, `action`, `button`
✅️完成 · 一次鼠标事件（`OH_NativeXComponent_MouseEvent`）。

```rust
struct OH_NativeXComponent_Callback
```
成员：`on_surface_created`, `on_surface_changed`, `on_surface_destroyed`, `dispatch_touch_event`
✅️完成 · XComponent 生命周期与触摸回调（`OH_NativeXComponent_Callback`）。  注意：NDK 的回调结构**没有** `userData` 字段，所以状态靠 `component` 指针在 [`REGISTRY`](self) 里查（见 `mod.rs`）。

```rust
struct OH_NativeXComponent_MouseEvent_Callback
```
成员：`mouse_event`
✅️完成 · 鼠标回调（`OH_NativeXComponent_MouseEvent_Callback`）。

```rust
type OH_NativeVSync_FrameCallback = Option<unsafe extern "C" fn(timestamp: i64, data: *mut c_void)>
```
✅️完成 · 帧节拍回调（`OH_NativeVSync_FrameCallback`）。

```rust
struct Timespec
```
成员：`tv_sec`, `tv_nsec`
✅️完成 · `struct timespec`（64 位 Linux ABI）。

```rust
OH_NativeXComponent_RegisterCallback( component: *mut OH_NativeXComponent, callback: *const OH_NativeXComponent_Callback, ) -> i32
```
✅️完成 · 注册生命周期与触摸回调。

```rust
OH_NativeXComponent_GetXComponentSize( component: *mut OH_NativeXComponent, window: *const c_void, width: *mut u64, height: *mut u64, ) -> i32
```
✅️完成 · 取 XComponent 尺寸（像素）。

```rust
OH_NativeXComponent_GetTouchEvent( component: *mut OH_NativeXComponent, window: *const c_void, event: *mut OH_NativeXComponent_TouchEvent, ) -> i32
```
✅️完成 · 取本帧触摸事件。

```rust
OH_NativeXComponent_RegisterMouseEventCallback( component: *mut OH_NativeXComponent, callback: *const OH_NativeXComponent_MouseEvent_Callback, ) -> i32
```
✅️完成 · 注册鼠标回调。

```rust
OH_NativeXComponent_GetMouseEvent( component: *mut OH_NativeXComponent, window: *const c_void, event: *mut OH_NativeXComponent_MouseEvent, ) -> i32
```
✅️完成 · 取鼠标事件。

```rust
OH_NativeWindow_NativeWindowHandleOpt( window: *mut OHNativeWindow, code: u32, ... ) -> i32
```
✅️完成 · 原生窗口属性读写；`SET_BUFFER_GEOMETRY` 时后面跟 `(uint32_t width, uint32_t height)`。

```rust
OH_NativeWindow_GetSurfaceId(window: *mut OHNativeWindow, surface_id: *mut u64) -> i32
```
✅️完成 · 取 surfaceId（给 Vulkan / GLES 的 WSI 用）。

```rust
OH_NativeVSync_Create(name: *const c_char, length: u32) -> *mut OH_NativeVSync
```
✅️完成 · 创建节拍对象；`name` 不需要 NUL 结尾，长度由 `length` 给出。

```rust
OH_NativeVSync_Destroy(vsync: *mut OH_NativeVSync)
```
✅️完成 · 销毁节拍对象。

```rust
OH_NativeVSync_RequestFrame( vsync: *mut OH_NativeVSync, callback: OH_NativeVSync_FrameCallback, data: *mut c_void, ) -> i32
```
✅️完成 · 请求下一帧回调。

```rust
OH_NativeVSync_GetPeriod(vsync: *mut OH_NativeVSync, period: *mut i64) -> i32
```
✅️完成 · 取当前刷新周期（纳秒）。

```rust
clock_gettime(clock_id: c_int, tp: *mut Timespec) -> c_int
```
✅️完成 · 取单调时钟。

```rust
dlopen(filename: *const c_char, flag: c_int) -> *mut c_void
```
✅️完成 · 载入动态库。

```rust
dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void
```
✅️完成 · 查符号。

```rust
dlclose(handle: *mut c_void) -> c_int
```
✅️完成 · 卸载动态库。

```rust
monotonic_seconds() -> f64
```
✅️完成 · 单调时间（秒，从开机算）。

```rust
nanos_to_seconds(nanos: i64) -> f64
```
✅️完成 · 纳秒时间戳 → 秒。

```rust
library_has_symbol(library: &str, symbol: &str) -> bool
```
✅️完成 · 动态库是否存在且含指定符号（能力探测用）。

```rust
set_buffer_geometry(window: *mut OHNativeWindow, width: u32, height: u32)
```
✅️完成 · 把 `OHNativeWindow` 的缓冲几何设成客户区像素尺寸（Vulkan / GLES 的 WSI 依赖它）。  # Safety  `window` 必须是本进程有效的 `OHNativeWindow *`，且在调用期间不被销毁。

## `l1_geom23_platform::ohos::ndk::touch`

文件：`src/01_backend/01_ohos/07_ndk.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 0 / 常量 4 / 再导出 0）

```rust
const DOWN: u32 = 0
```
✅️完成 · 按下。

```rust
const UP: u32 = 1
```
✅️完成 · 抬起。

```rust
const MOVE: u32 = 2
```
✅️完成 · 移动。

```rust
const CANCEL: u32 = 3
```
✅️完成 · 取消。

## `l1_geom23_platform::ohos::ndk::mouse_action`

文件：`src/01_backend/01_ohos/07_ndk.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 0 / 函数 0 / 常量 4 / 再导出 0）

```rust
const PRESS: u32 = 0
```
✅️完成 · 按下。

```rust
const RELEASE: u32 = 1
```
✅️完成 · 抬起。

```rust
const MOVE: u32 = 2
```
✅️完成 · 移动。

```rust
const CANCEL: u32 = 3
```
✅️完成 · 取消。

## `l1_geom23_platform::ohos::ndk::window_opt`

文件：`src/01_backend/01_ohos/07_ndk.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 0 / 常量 1 / 再导出 0）

```rust
const SET_BUFFER_GEOMETRY: u32 = 0
```
✅️完成 · 设置缓冲几何（宽、高，像素）；`NativeWindowOperation` 的第一个枚举值。

## `l1_geom23_platform::windows`

文件：`src/01_backend/02_windows/00_mod.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 2 / 函数 18 / 常量 0 / 再导出 0）

```rust
struct WindowsHost
```
✅️完成 · 真正拥有窗口与消息循环的宿主。  这是平台层对外入口：实现 [`SurfaceProvider`] / [`InputSource`] / [`ImeHost`]， 把后端原始事件按 §7 / §8 灌进公共层。

```rust
WindowsHost::open(options: WindowOptions) -> Result<Self, ContractError>
```
✅️完成 · 建窗并进入可泵状态。

```rust
WindowsHost::native_handle(&self) -> usize
```
✅️完成 · 原生窗口句柄原值（`HWND` 的 `usize`）：给系统对话框（另存为 / 选文件夹）当 owner 用。

```rust
WindowsHost::pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus
```
✅️完成 · 非阻塞泵一轮：抽干消息队列，把结果派发给 `events`。

```rust
WindowsHost::run(&mut self, events: &mut dyn WindowEvents) -> Result<(), ContractError>
```
✅️完成 · 阻塞消息循环，直到窗口销毁或收到 `WM_QUIT`。

```rust
WindowsHost::request_close(&self)
```
✅️完成 · 请求关窗（等价点右上角 ×）。

```rust
WindowsHost::notify_device_lost(&self)
```
✅️完成 · 上报一次「设备丢失」。  DXGI 在驱动重置 / 拔掉外接 GPU 时返回 `DXGI_ERROR_DEVICE_REMOVED`，那是 `geom23_render` 观测到的，它转调这里；公共层随后按 `Changed` 处理（§7：`Lost` 撤销租约、等重建）。

```rust
WindowsHost::window_state(&self) -> WindowState
```
✅️完成 · 当前窗口状态。

```rust
WindowsHost::displays(&self) -> Vec<DisplayInfo>
```
✅️完成 · 最近一次显示器枚举结果。

```rust
WindowsHost::take_ime_events(&self) -> Vec<ImeEvent>
```
✅️完成 · 取走输入法事件。

```rust
WindowsHost::take_wheel_delta(&self) -> f32
```
✅️完成 · 取走累计滚轮增量（正为向上，单位「行」）。

```rust
WindowsHost::present(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<(), ContractError>
```
✅️完成 · CPU 呈现：把一帧 RGBA 8 位像素（行主序，每像素 4 字节）铺到窗口。  内部转成 BGRA 存为最近一帧并立刻画到窗口设备上下文；之后每次 `WM_PAINT` 都用同一帧重铺。 目标矩形是客户区，帧尺寸与客户区像素尺寸不一致时由 `StretchDIBits` 拉伸。  # 口径  - 平台层原本只管窗口 / 事件，这是 Windows 后端的 CPU 像素呈现通道；引擎已把它接到 `geom23_render` 的 `Presenter` 写入方（`HostDisplayEncoder` → 本函数），Presenter 负责 代次校验 / 尺寸校验 / sRGB 编码一次，本函数只做拉伸铺窗；原生 Vulkan / GLES 交换链后端仍归渲染层待迁； - 像素按 sRGB / 线性原样交给 GDI（GDI 不做色彩管理），调用方给的就是屏幕值； - 返回 `Err` 只约束帧长度；上屏本身失败（`GetDC` 为空）不报错，保留最近一帧等重绘。

```rust
WindowsHost::prepare_bgra_frame( &mut self, width: u32, height: u32, ) -> Result<&mut [u8], ContractError>
```
✅️完成 · 准备一帧 BGRA 直写缓冲：按帧尺寸创建/复用持久 DIB，返回其可写像素切片。  调用方把编码后的 BGRA 字节直接写进返回切片（不再做 RGBA→BGRA 二次遍历与整帧拷贝）， 写完后必须调用 [`Self::blit_prepared`] 上屏。尺寸为 0 或 GDI 资源创建失败时返回错误， 调用方可回退旧的 [`Self::present`] 路径。

```rust
WindowsHost::blit_prepared(&mut self) -> Result<(), ContractError>
```
✅️完成 · 把 [`Self::prepare_bgra_frame`] 写好的 DIB 铺到窗口客户区。  帧与客户区 1:1 时走 `BitBlt`（避免 `StretchDIBits` 的缩放判定与逐行拷贝开销）； 尺寸不一致（窗口缩放 / DPI 变化的过渡帧）时用最近邻 `StretchBlt`。

```rust
WindowsHost::backend(&self) -> WindowsBackend
```
✅️完成 · 组装契约 §5 的注册项，六个句柄共享本宿主的窗口状态。

```rust
WindowsHost::jobs(&self) -> job::WindowsJob
```
✅️完成 · 任务池句柄。

```rust
struct WindowsBackend
```
✅️完成 · Windows 后端注册项（§5）：六个能力各返回一份共享窗口状态的句柄。

```rust
WindowsBackend::new() -> Self
```
✅️完成 · 建一个不持有窗口的注册项：注册与能力探测可用，Surface / 输入要等 [`WindowsHost`] 建窗后才有事件。

```rust
process_cpu_time_ns() -> Option<u64>
```
✅️完成 · 本进程累计 CPU 时间（user + kernel，纳秒）；`GetProcessTimes` 取不到返回 `None`。  供公共层 [`crate::process`] 转出（性能面板 CPU 占用 = 两次采样的 CPU 增量 ÷ 墙钟增量）。

```rust
process_resident_bytes() -> Option<u64>
```
✅️完成 · 本进程常驻内存（工作集，字节）；`GetProcessMemoryInfo` 取不到返回 `None`。

## `l1_geom23_platform::windows::surface`

文件：`src/01_backend/02_windows/01_surface.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct WindowsSurface
```
✅️完成 · Windows Surface 后端句柄：与宿主共享同一份窗口状态。

```rust
probe_caps() -> SurfaceCaps
```
✅️完成 · 平台层能确定的能力快照。  GPU 侧（Vulkan / DXGI 的 `max_texture_dim`、compute 光追）属于 `geom23_render`：它拿到 HWND 后 自己探测并回填，平台层不越界猜（`00_doc/00_契约.md` §2：`SurfaceCaps` 只是快照，谁探测谁填）。

## `l1_geom23_platform::windows::window`

文件：`src/01_backend/02_windows/02_window.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct WindowsWindow
```
✅️完成 · Windows 窗口后端句柄。

```rust
enumerate_displays() -> Vec<DisplayInfo>
```
✅️完成 · 枚举当前所有显示器。枚举顺序由系统给定，`DisplayId` 取设备名的稳定哈希而非序号。

```rust
is_primary(flags: u32) -> bool
```
✅️完成 · 主显示器标志（诊断面板显示「主屏」用）。

```rust
dark_mode() -> bool
```
✅️完成 · 系统当前是否暗色模式；读不到默认亮色。

## `l1_geom23_platform::windows::input`

文件：`src/01_backend/02_windows/03_input.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct WindowsInput
```
✅️完成 · Windows 输入后端句柄。

```rust
modifiers() -> Modifiers
```
✅️完成 · 当前修饰键状态。

```rust
device_of(pointer_type: u32) -> u32
```
✅️完成 · 指针类型 → 设备号，保证同一种设备跨事件稳定。

```rust
WindowsInput::take_wheel_delta(&self) -> f32
```
✅️完成 · 取走累计的滚轮增量（正为向上滚）；增量已随契约 `PointerEvent.wheel_delta` 下发，此口保留兼容。

## `l1_geom23_platform::windows::ime`

文件：`src/01_backend/02_windows/04_ime.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct WindowsIme
```
✅️完成 · Windows 输入法后端句柄。

## `l1_geom23_platform::windows::job`

文件：`src/01_backend/02_windows/05_job.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct WindowsJob
```
✅️完成 · Windows 任务后端句柄：克隆只是共享同一个池。

```rust
WindowsJob::new(threads: usize) -> Self
```
✅️完成 · 按线程数建池（夹在 `1..=64`）。

```rust
WindowsJob::threads(&self) -> usize
```
✅️完成 · 池内工作线程数。

```rust
WindowsJob::is_idle(&self) -> bool
```
✅️完成 · 是否所有任务都已跑完。

```rust
WindowsJob::retain_unfinished(&self) -> usize
```
✅️完成 · 清掉已完成任务，返回条数（帧末调用，账本不无限增长）。

## `l1_geom23_platform::windows::vsync`

文件：`src/01_backend/02_windows/06_vsync.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct WindowsVsync
```
成员：`interval`, `last`, `primed`
✅️完成 · Windows 帧节拍后端。

## `l1_geom23_platform::windows::win32`

文件：`src/01_backend/02_windows/07_win32.rs` · 共 145 条（✅️完成 145 / ❌️骨架 0；类型 33 / 函数 76 / 常量 36 / 再导出 0）

```rust
type HWND = *mut c_void
```
✅️完成 · 窗口句柄。

```rust
type HINSTANCE = *mut c_void
```
✅️完成 · 实例句柄。

```rust
type HICON = *mut c_void
```
✅️完成 · 图标句柄。

```rust
type HCURSOR = *mut c_void
```
✅️完成 · 光标句柄。

```rust
type HBRUSH = *mut c_void
```
✅️完成 · 画刷句柄。

```rust
type HBITMAP = *mut c_void
```
✅️完成 · 位图句柄（DIB section）。

```rust
type HGDIOBJ = *mut c_void
```
✅️完成 · GDI 对象句柄（`SelectObject` 的入参/返回）。

```rust
type HMONITOR = *mut c_void
```
✅️完成 · 显示器句柄。

```rust
type HDC = *mut c_void
```
✅️完成 · 设备上下文句柄。

```rust
type HIMC = *mut c_void
```
✅️完成 · 输入法上下文句柄。

```rust
type HANDLE = *mut c_void
```
✅️完成 · 通用内核句柄。

```rust
type HMENU = *mut c_void
```
✅️完成 · 菜单句柄。

```rust
type WPARAM = usize
```
✅️完成 · 消息参数（指针宽度）。

```rust
type LPARAM = isize
```
✅️完成 · 消息参数（有符号指针宽度）。

```rust
type LRESULT = isize
```
✅️完成 · 消息返回值。

```rust
type LPCWSTR = *const u16
```
✅️完成 · 宽字符串指针。

```rust
type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>
```
✅️完成 · 窗口过程。

```rust
type MONITORENUMPROC = Option<unsafe extern "system" fn(HMONITOR, HDC, *mut RECT, LPARAM) -> i32>
```
✅️完成 · 显示器枚举回调。

```rust
struct POINT
```
成员：`x`, `y`
✅️完成 · 二维整点（像素）。

```rust
struct RECT
```
成员：`left`, `top`, `right`, `bottom`
✅️完成 · 矩形（像素，右下为开区间）。

```rust
RECT::width(self) -> i32
```
✅️完成 · 宽（负值夹到 0）。

```rust
RECT::height(self) -> i32
```
✅️完成 · 高（负值夹到 0）。

```rust
struct MSG
```
成员：`hwnd`, `message`, `w_param`, `l_param`, `time`, `pt`
✅️完成 · 消息结构。

```rust
struct WNDCLASSEXW
```
成员：`cb_size`, `style`, `wnd_proc`, `cls_extra`, `wnd_extra`, `instance`, `icon`, `cursor`, `background`, `menu_name`, `class_name`, `icon_small`
✅️完成 · 窗口类描述（`WNDCLASSEXW`）。

```rust
struct CREATESTRUCTW
```
成员：`create_params`, `instance`, `menu`, `parent`, `cy`, `cx`, `y`, `x`, `style`, `name`, `class`, `ex_style`
✅️完成 · 创建结构（`WM_NCCREATE` 的 `l_param` 前 8 字节）。

```rust
struct MONITORINFOEXW
```
成员：`cb_size`, `monitor`, `work`, `flags`, `device`
✅️完成 · 显示器信息（`MONITORINFOEXW`）。

```rust
struct POINTER_INFO
```
成员：`pointer_type`, `pointer_id`, `frame_id`, `pointer_flags`, `source_device`, `target`, `pixel_location`, `himetric_location`, `pixel_location_raw`, `himetric_location_raw`, `time`, `history_count`, `input_state`, `key_states`, `performance_count`, `button_change`
✅️完成 · 指针信息（`POINTER_INFO`）。

```rust
struct POINTER_PEN_INFO
```
成员：`pointer`, `pen_mask`, `pressure`, `rotation`, `tilt_x`, `tilt_y`
✅️完成 · 笔指针信息（`POINTER_PEN_INFO`）。

```rust
struct CANDIDATEFORM
```
成员：`index`, `style`, `current`, `area`
✅️完成 · 候选窗定位（`CANDIDATEFORM`）。

```rust
struct COMPOSITIONFORM
```
成员：`style`, `current`, `area`
✅️完成 · 组词窗定位（`COMPOSITIONFORM`）。

```rust
const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000
```
✅️完成 · 可缩放主窗口风格。

```rust
const WS_FIXEDWINDOW: u32 = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000
```
✅️完成 · 固定尺寸主窗口风格。

```rust
const WS_VISIBLE: u32 = 0x1000_0000
```
✅️完成 · 可见。

```rust
const WS_POPUP: u32 = 0x8000_0000
```
✅️完成 · 无边框（全屏判断用）。

```rust
const CS_HREDRAW_VREDRAW: u32 = 0x0003
```
✅️完成 · 类风格：水平 + 垂直重绘。

```rust
const SW_SHOW: i32 = 5
```
✅️完成 · 显示窗口。

```rust
const PM_REMOVE: u32 = 0x0001
```
✅️完成 · `PeekMessage` 取走消息。

```rust
const GWLP_USERDATA: i32 = -21
```
✅️完成 · 窗口自定义数据槽。

```rust
const GWL_STYLE: i32 = -16
```
✅️完成 · 窗口风格槽。

```rust
const IDC_ARROW: LPCWSTR = 32512usize as LPCWSTR
```
✅️完成 · 默认箭头光标。

```rust
const IDI_APPLICATION: LPCWSTR = 32512usize as LPCWSTR
```
✅️完成 · 默认应用图标。

```rust
const MONITOR_DEFAULTTONEAREST: u32 = 2
```
✅️完成 · `MonitorFromWindow`：最近显示器。

```rust
const MONITORINFOF_PRIMARY: u32 = 1
```
✅️完成 · 主显示器标志。

```rust
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4
```
✅️完成 · 每屏 DPI 感知 v2。

```rust
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20
```
✅️完成 · 标题栏暗色模式属性号。

```rust
const MDT_EFFECTIVE_DPI: i32 = 0
```
✅️完成 · `GetDpiForMonitor` 的有效 DPI。

```rust
const RRF_RT_REG_DWORD: u32 = 0x0000_0010
```
✅️完成 · `RegGetValueW` 只读 DWORD。

```rust
const HKEY_CURRENT_USER: usize = 0x8000_0001
```
✅️完成 · `HKEY_CURRENT_USER`。

```rust
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32
```
✅️完成 · 未指定窗口 / 父级。

```rust
const PT_TOUCH: u32 = 0x0000_0002
```
✅️完成 · 指针类型：触摸。

```rust
const PT_PEN: u32 = 0x0000_0003
```
✅️完成 · 指针类型：笔。

```rust
const PT_MOUSE: u32 = 0x0000_0004
```
✅️完成 · 指针类型：鼠标。

```rust
const GCS_COMPSTR: u32 = 0x0008
```
✅️完成 · 输入法组词串。

```rust
const GCS_RESULTSTR: u32 = 0x0800
```
✅️完成 · 输入法上屏串。

```rust
const GCS_CURSORPOS: u32 = 0x0100
```
✅️完成 · 输入法组词光标位置（按字符计，不需要缓冲）。

```rust
const CFS_CANDIDATEPOS: u32 = 0x0040
```
✅️完成 · 候选窗钉在点上。

```rust
const CFS_POINT: u32 = 0x0002
```
✅️完成 · 组词窗钉在点上。

```rust
const VK_SHIFT: i32 = 0x10
```
✅️完成 · 虚拟键：Shift。

```rust
const VK_CONTROL: i32 = 0x11
```
✅️完成 · 虚拟键：Control。

```rust
const VK_MENU: i32 = 0x12
```
✅️完成 · 虚拟键：Alt。

```rust
const VK_LWIN: i32 = 0x5B
```
✅️完成 · 虚拟键：左 Win。

```rust
const VK_CAPITAL: i32 = 0x14
```
✅️完成 · 虚拟键：Caps Lock。

```rust
struct BITMAPINFOHEADER
```
成员：`size`, `width`, `height`, `planes`, `bit_count`, `compression`, `size_image`, `x_pels_per_meter`, `y_pels_per_meter`, `clr_used`, `clr_important`
✅️完成 · 位图信息头（`BITMAPINFOHEADER`，40 字节；32bpp `BI_RGB` 不需要调色板）。

```rust
struct PAINTSTRUCT
```
成员：`hdc`, `erase`, `paint`, `restore`, `inc_update`, `reserved`
✅️完成 · 绘制结构（`PAINTSTRUCT`）。

```rust
const BI_RGB: u32 = 0
```
✅️完成 · `BITMAPINFOHEADER` 的压缩方式：无压缩。

```rust
const DIB_RGB_COLORS: u32 = 0
```
✅️完成 · `StretchDIBits` / `CreateDIBSection` 的颜色表类型：RGB。

```rust
const SRCCOPY: u32 = 0x00CC_0020
```
✅️完成 · 光栅操作码：源拷贝。

```rust
const COLORONCOLOR: i32 = 3
```
✅️完成 · `SetStretchBltMode`：最近邻（颜色位图按像素拷贝，不做布尔与/或混合）。

```rust
struct BITMAPINFO
```
成员：`header`, `colors`
✅️完成 · `BITMAPINFO`：位图信息头后随颜色表；32bpp `BI_RGB` 无颜色表，保留一个槽位满足 C 布局。

```rust
pointer_id(w_param: WPARAM) -> u32
```
✅️完成 · 从 `WM_POINTER*` 的 `w_param` 取指针 id。

```rust
low_word(value: isize) -> u32
```
✅️完成 · 从 `WM_SIZE` / `WM_DPICHANGED` 的 `l_param` / `w_param` 取低 16 位。

```rust
high_word(value: usize) -> u32
```
✅️完成 · 从 32 位值取高 16 位。

```rust
RegisterClassExW(class: *const WNDCLASSEXW) -> u16
```
✅️完成 · 注册窗口类。

```rust
CreateWindowExW( ex_style: u32, class_name: LPCWSTR, window_name: LPCWSTR, style: u32, x: i32, y: i32, width: i32, height: i32, parent: HWND, menu: HMENU, instance: HINSTANCE, param: *mut c_void, ) -> HWND
```
✅️完成 · 创建窗口。

```rust
DefWindowProcW(hwnd: HWND, message: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT
```
✅️完成 · 默认窗口过程。

```rust
DestroyWindow(hwnd: HWND) -> i32
```
✅️完成 · 销毁窗口。

```rust
ShowWindow(hwnd: HWND, cmd: i32) -> i32
```
✅️完成 · 显示窗口。

```rust
UpdateWindow(hwnd: HWND) -> i32
```
✅️完成 · 立即处理重绘。

```rust
GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32
```
✅️完成 · 阻塞取消息。

```rust
PeekMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32, remove: u32) -> i32
```
✅️完成 · 非阻塞取消息。

```rust
TranslateMessage(msg: *const MSG) -> i32
```
✅️完成 · 翻译消息（输入法、快捷键）。

```rust
DispatchMessageW(msg: *const MSG) -> LRESULT
```
✅️完成 · 派发消息。

```rust
PostQuitMessage(code: i32)
```
✅️完成 · 投递退出。

```rust
PostMessageW(hwnd: HWND, message: u32, w_param: WPARAM, l_param: LPARAM) -> i32
```
✅️完成 · 投递消息。

```rust
SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize
```
✅️完成 · 写窗口自定义槽（64 位）。

```rust
GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize
```
✅️完成 · 读窗口自定义槽（64 位）。

```rust
GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32
```
✅️完成 · 客户区矩形。

```rust
GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32
```
✅️完成 · 整窗矩形。

```rust
AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: i32, ex_style: u32) -> i32
```
✅️完成 · 由客户区尺寸反推整窗矩形。

```rust
LoadCursorW(instance: HINSTANCE, name: LPCWSTR) -> HCURSOR
```
✅️完成 · 载入光标。

```rust
LoadIconW(instance: HINSTANCE, name: LPCWSTR) -> HICON
```
✅️完成 · 载入图标。

```rust
GetDpiForWindow(hwnd: HWND) -> u32
```
✅️完成 · 窗口 DPI。

```rust
GetDpiForSystem() -> u32
```
✅️完成 · 系统 DPI（建窗前换算逻辑尺寸用）。

```rust
SetProcessDpiAwarenessContext(context: isize) -> i32
```
✅️完成 · 声明 DPI 感知。

```rust
MonitorFromWindow(hwnd: HWND, flags: u32) -> HMONITOR
```
✅️完成 · 最近显示器。

```rust
GetMonitorInfoW(monitor: HMONITOR, info: *mut MONITORINFOEXW) -> i32
```
✅️完成 · 显示器信息。

```rust
EnumDisplayMonitors( dc: HDC, clip: *const RECT, callback: MONITORENUMPROC, param: LPARAM, ) -> i32
```
✅️完成 · 枚举显示器。

```rust
GetKeyState(key: i32) -> i16
```
✅️完成 · 按键状态。

```rust
SetCapture(hwnd: HWND) -> HWND
```
✅️完成 · 捕获指针。

```rust
ReleaseCapture() -> i32
```
✅️完成 · 释放捕获。

```rust
SetCursor(cursor: HCURSOR) -> HCURSOR
```
✅️完成 · 设置光标。

```rust
GetPointerInfo(id: u32, info: *mut POINTER_INFO) -> i32
```
✅️完成 · 指针信息。

```rust
GetPointerPenInfo(id: u32, info: *mut POINTER_PEN_INFO) -> i32
```
✅️完成 · 笔指针信息。

```rust
GetPointerType(id: u32, pointer_type: *mut u32) -> i32
```
✅️完成 · 指针类型。

```rust
EnableMouseInPointer(enable: i32) -> i32
```
✅️完成 · 让鼠标也走 `WM_POINTER`（Win8+）。

```rust
SetWindowTextW(hwnd: HWND, text: LPCWSTR) -> i32
```
✅️完成 · 设置标题。

```rust
SetWindowPos( hwnd: HWND, insert_after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32, ) -> i32
```
✅️完成 · 屏幕坐标转客户区。

```rust
ScreenToClient(hwnd: HWND, point: *mut POINT) -> i32
```
✅️完成

```rust
GetDC(hwnd: HWND) -> HDC
```
✅️完成 · 取窗口设备上下文。

```rust
ReleaseDC(hwnd: HWND, hdc: HDC) -> i32
```
✅️完成 · 归还 `GetDC` 取到的设备上下文。

```rust
BeginPaint(hwnd: HWND, paint: *mut PAINTSTRUCT) -> HDC
```
✅️完成 · 开始绘制（应答 `WM_PAINT`）。

```rust
EndPaint(hwnd: HWND, paint: *const PAINTSTRUCT) -> i32
```
✅️完成 · 结束绘制（应答 `WM_PAINT`）。

```rust
StretchDIBits( hdc: HDC, x_dest: i32, y_dest: i32, w_dest: i32, h_dest: i32, x_src: i32, y_src: i32, w_src: i32, h_src: i32, bits: *const c_void, bitmap: *const BITMAPINFOHEADER, usage: u32, rop: u32, ) -> i32
```
✅️完成 · 把 DIB 像素拷贝（必要时缩放）到设备上下文；`bitmap` 指向一个 `BITMAPINFOHEADER` （32bpp `BI_RGB` 无调色板，单头即可）。

```rust
CreateDIBSection( hdc: HDC, bitmap: *const BITMAPINFO, usage: u32, bits: *mut *mut c_void, section: HANDLE, offset: u32, ) -> HBITMAP
```
✅️完成 · 创建一块由应用直接写入像素内存的 DIB 位图（`ppv_bits` 拿到位指针）。

```rust
CreateCompatibleDC(hdc: HDC) -> HDC
```
✅️完成 · 创建与给定 DC 兼容的内存 DC（DIB 选入后可 `BitBlt`）。

```rust
DeleteDC(hdc: HDC) -> i32
```
✅️完成 · 删除内存 DC。

```rust
DeleteObject(obj: HGDIOBJ) -> i32
```
✅️完成 · 删除 GDI 对象（位图 / 画刷等）。

```rust
SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ
```
✅️完成 · 把 GDI 对象选入 DC，返回被替换的旧对象。

```rust
BitBlt( hdc_dest: HDC, x_dest: i32, y_dest: i32, width: i32, height: i32, hdc_src: HDC, x_src: i32, y_src: i32, rop: u32, ) -> i32
```
✅️完成 · 1:1 位块传送（源与目标同尺寸时的最快路径）。

```rust
StretchBlt( hdc_dest: HDC, x_dest: i32, y_dest: i32, w_dest: i32, h_dest: i32, hdc_src: HDC, x_src: i32, y_src: i32, w_src: i32, h_src: i32, rop: u32, ) -> i32
```
✅️完成 · 带缩放的位块传送（帧尺寸与客户区不一致时使用）。

```rust
SetStretchBltMode(hdc: HDC, mode: i32) -> i32
```
✅️完成 · 设置 DC 的缩放模式（`COLORONCOLOR` = 最近邻）。

```rust
GetModuleHandleW(name: LPCWSTR) -> HINSTANCE
```
✅️完成 · 模块句柄。

```rust
QueryPerformanceCounter(counter: *mut i64) -> i32
```
✅️完成 · 高精度计数器。

```rust
QueryPerformanceFrequency(frequency: *mut i64) -> i32
```
✅️完成 · 高精度计数器频率。

```rust
GetLastError() -> u32
```
✅️完成 · 最近错误码。

```rust
GetCurrentProcess() -> HANDLE
```
✅️完成 · 当前进程伪句柄（恒为 -1，不需要关闭）。

```rust
GetProcessTimes( process: HANDLE, creation: *mut FILETIME, exit: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME, ) -> i32
```
✅️完成 · 进程时间：创建 / 退出 / 内核 / 用户（FILETIME 100ns 片）。

```rust
struct FILETIME
```
成员：`low`, `high`
✅️完成 · `FILETIME`：两个 32 位字段拼成 64 位 100ns 计数。

```rust
FILETIME::to_ns(self) -> u64
```
✅️完成 · 100ns 计数 → 纳秒（×100）。

```rust
struct PROCESS_MEMORY_COUNTERS
```
成员：`cb`, `page_fault_count`, `peak_working_set_size`, `working_set_size`, `quota_peak_paged_pool_usage`, `quota_paged_pool_usage`, `quota_peak_non_paged_pool_usage`, `quota_non_paged_pool_usage`, `pagefile_usage`, `peak_pagefile_usage`
✅️完成 · `PROCESS_MEMORY_COUNTERS`（`psapi.h`，64 位布局：首两个 `DWORD` 后全是 `SIZE_T`）。

```rust
GetProcessMemoryInfo( process: HANDLE, counters: *mut PROCESS_MEMORY_COUNTERS, cb: u32, ) -> i32
```
✅️完成 · 进程内存计数（工作集取 `working_set_size`）。

```rust
process_cpu_time_ns() -> Option<u64>
```
✅️完成 · 本进程累计 CPU 时间（user + kernel，纳秒）；取不到返回 `None`。

```rust
process_resident_bytes() -> Option<u64>
```
✅️完成 · 本进程常驻内存（工作集，字节）；取不到返回 `None`。

```rust
RegGetValueW( key: HANDLE, sub_key: LPCWSTR, value: LPCWSTR, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32, ) -> i32
```
✅️完成 · 读注册表值。

```rust
DwmFlush() -> i32
```
✅️完成 · 阻塞到下一帧合成。

```rust
DwmSetWindowAttribute( hwnd: HWND, attribute: u32, value: *const c_void, size: u32, ) -> i32
```
✅️完成 · 设置窗口属性（暗色标题栏等）。

```rust
ImmGetContext(hwnd: HWND) -> HIMC
```
✅️完成 · 取输入法上下文。

```rust
ImmReleaseContext(hwnd: HWND, imc: HIMC) -> i32
```
✅️完成 · 释放输入法上下文。

```rust
ImmSetCandidateWindow(imc: HIMC, form: *const CANDIDATEFORM) -> i32
```
✅️完成 · 设置候选窗位置。

```rust
ImmSetCompositionWindow(imc: HIMC, form: *const COMPOSITIONFORM) -> i32
```
✅️完成 · 设置组词窗位置。

```rust
ImmGetCompositionStringW(imc: HIMC, index: u32, buffer: *mut c_void, bytes: u32) -> i32
```
✅️完成 · 读组词 / 上屏串，返回字节数。

```rust
GetDpiForMonitor(monitor: HMONITOR, kind: i32, dpi_x: *mut u32, dpi_y: *mut u32) -> i32
```
✅️完成 · 显示器 DPI。

```rust
wide(text: &str) -> Vec<u16>
```
✅️完成 · 当前进程把字符串写成 NUL 结尾的 `Vec<u16>`。

```rust
from_wide(buffer: &[u16]) -> String
```
✅️完成 · UTF-16 缓冲转 `String`，坏字用替换符。

```rust
qpc_seconds() -> f64
```
✅️完成 · 高精度时间（秒，进程内单调）。频率只查一次。

## `l1_geom23_platform::windows::win32::swp`

文件：`src/01_backend/02_windows/07_win32.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 0 / 函数 0 / 常量 2 / 再导出 0）

```rust
const NOZORDER: u32 = 0x0004
```
✅️完成 · 不改 Z 序。

```rust
const NOACTIVATE: u32 = 0x0010
```
✅️完成 · 不激活窗口。

## `l1_geom23_platform::windows::win32::wm`

文件：`src/01_backend/02_windows/07_win32.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 0 / 函数 0 / 常量 25 / 再导出 0）

```rust
const NCCREATE: u32 = 0x0081
```
✅️完成 · 创建前（`l_param` 是 `CREATESTRUCTW`）。

```rust
const DESTROY: u32 = 0x0002
```
✅️完成 · 销毁。

```rust
const SIZE: u32 = 0x0005
```
✅️完成 · 尺寸变化。

```rust
const PAINT: u32 = 0x000F
```
✅️完成 · 重绘请求。

```rust
const ERASEBKGND: u32 = 0x0014
```
✅️完成 · 擦背景。

```rust
const CLOSE: u32 = 0x0010
```
✅️完成 · 关闭请求。

```rust
const QUIT: u32 = 0x0012
```
✅️完成 · 退出。

```rust
const SETTINGCHANGE: u32 = 0x001A
```
✅️完成 · 系统设置变化（主题、颜色）。

```rust
const SETCURSOR: u32 = 0x0020
```
✅️完成 · 重设光标。

```rust
const DISPLAYCHANGE: u32 = 0x007E
```
✅️完成 · 显示器分辨率 / 拓扑变化。

```rust
const KEYDOWN: u32 = 0x0100
```
✅️完成 · 按键按下。

```rust
const KEYUP: u32 = 0x0101
```
✅️完成 · 按键抬起。

```rust
const SYSKEYDOWN: u32 = 0x0104
```
✅️完成 · 系统键按下。

```rust
const SYSKEYUP: u32 = 0x0105
```
✅️完成 · 系统键抬起。

```rust
const IME_STARTCOMPOSITION: u32 = 0x010D
```
✅️完成 · 输入法开始组词。

```rust
const IME_ENDCOMPOSITION: u32 = 0x010E
```
✅️完成 · 输入法结束组词。

```rust
const IME_COMPOSITION: u32 = 0x010F
```
✅️完成 · 输入法组词 / 上屏内容。

```rust
const DPICHANGED: u32 = 0x02E0
```
✅️完成 · DPI 变化。

```rust
const POINTERUPDATE: u32 = 0x0245
```
✅️完成 · 指针更新。

```rust
const POINTERDOWN: u32 = 0x0246
```
✅️完成 · 指针按下。

```rust
const POINTERUP: u32 = 0x0247
```
✅️完成 · 指针抬起。

```rust
const POINTERENTER: u32 = 0x0249
```
✅️完成 · 指针进入。

```rust
const POINTERLEAVE: u32 = 0x024A
```
✅️完成 · 指针离开。

```rust
const POINTERCAPTURECHANGED: u32 = 0x024C
```
✅️完成 · 指针被系统接管后释放。

```rust
const POINTERWHEEL: u32 = 0x024E
```
✅️完成 · 指针滚轮。

## `l1_geom23_platform::windows::dialogs`

文件：`src/01_backend/02_windows/08_dialogs.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 0 / 函数 1 / 常量 0 / 再导出 0）

```rust
save_file_detailed( title: &str, default_name: &str, owner: HWND, ) -> Result<Option<PathBuf>, String>
```
✅️完成 · 弹「另存为」对话框：`title` 是对话框标题、`default_name` 是预填文件名（可为空）、 `owner` 是父窗口句柄（0 = 无父窗）。  返回 `Ok(Some(路径))` = 用户选了落点；`Ok(None)` = 用户取消；`Err(原因)` = COM 失败（带 HRESULT）。

## `l1_geom23_platform::macos`

文件：`src/01_backend/03_macos/00_mod.rs` · 共 21 条（✅️完成 21 / ❌️骨架 0；类型 2 / 函数 19 / 常量 0 / 再导出 0）

```rust
struct MacosHost
```
✅️完成 · 真正持有 macOS 状态的宿主。

```rust
MacosHost::open(options: WindowOptions) -> Result<Self, ContractError>
```
✅️完成 · 建窗并进入可泵状态。必须在主线程调用。

```rust
MacosHost::pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus
```
✅️完成 · 泵一轮：抽干 `NSApp` 事件队列，再把窗口状态 / 显示器变化补报。

```rust
MacosHost::run(&mut self, events: &mut dyn WindowEvents)
```
✅️完成 · 阻塞跑帧循环，直到窗口关闭。

```rust
MacosHost::request_close(&self)
```
✅️完成 · 请求关闭窗口（走 AppKit 的正常关闭路径）。

```rust
MacosHost::window_state(&self) -> WindowState
```
✅️完成 · 当前窗口状态。

```rust
MacosHost::safe_area(&self) -> Insets
```
✅️完成 · 安全区（逻辑单位）。

```rust
MacosHost::displays(&self) -> Vec<DisplayInfo>
```
✅️完成 · 最近一次显示器枚举结果。

```rust
MacosHost::take_ime_events(&self) -> Vec<ImeEvent>
```
✅️完成 · 取走输入法事件。

```rust
MacosHost::candidate_anchor(&self) -> Point2D
```
✅️完成 · 候选窗锚点（逻辑单位）。

```rust
MacosHost::native_view(&self) -> ObjcId
```
✅️完成 · 原生视图句柄（`NSView *`）：render 的 swapchain 落在它的 `CAMetalLayer` 上。

```rust
MacosHost::native_layer(&self) -> ObjcId
```
✅️完成 · 原生层句柄（`CAMetalLayer *`）。

```rust
MacosHost::native_window(&self) -> ObjcId
```
✅️完成 · 原生窗口句柄（`NSWindow *`）。

```rust
MacosHost::device_info(&self) -> DeviceInfo
```
✅️完成 · 设备快照（诊断面板 / 日志头用）：后端名 + 能力 + 显示器。

```rust
MacosHost::window_geometry(&self) -> (f64, f64, f64, f64)
```
✅️完成 · 窗口与屏幕的逻辑几何 `(窗口宽, 窗口高, 屏幕宽, 屏幕高)`，点为单位（诊断用）。

```rust
MacosHost::ime_diagnostics(&self) -> (u64, u64, bool, bool)
```
✅️完成 · 输入法诊断 `(组词单元数, 光标单元数, 是否组词中, 协议是否可用)`。

```rust
MacosHost::window_diagnostics(&self) -> (i64, bool, String, bool)
```
✅️完成 · 窗口诊断 `(层级, 是否 key window, 标题, 能否成为第一响应者)`。

```rust
MacosHost::backend(&self) -> MacosBackend
```
✅️完成 · 组装契约 §5 的注册项。

```rust
MacosHost::jobs(&self) -> job::MacosJob
```
✅️完成 · 任务池句柄。

```rust
struct MacosBackend
```
✅️完成 · macOS 后端注册项（§5）：六个能力各返回一份共享同一状态的句柄。

```rust
MacosBackend::new() -> Self
```
✅️完成 · 新建不持有窗口的注册项：能力探测与任务池可用，Surface / 输入要等 [`MacosHost::open`] 之后才有事件。  需要窗口状态、输入法这些「宿主才有」的能力时走 [`MacosHost::backend`]。

## `l1_geom23_platform::macos::surface`

文件：`src/01_backend/03_macos/01_surface.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct MacosSurface
```
✅️完成 · macOS Surface 后端句柄：与宿主共享同一份状态。

```rust
probe_caps() -> SurfaceCaps
```
✅️完成 · 能力探测：Metal 真查设备（`MTLCreateSystemDefaultDevice`）；Vulkan 由 MoltenVK 提供， 用 `dlopen` 看动态库在不在。  `max_texture_dim` 与 compute 光追属设备级探测，由 `geom23_render` 建好 device 后回填 （`00_doc/00_契约.md` §2：谁探测谁填）。

## `l1_geom23_platform::macos::surface::libc`

文件：`src/01_backend/03_macos/01_surface.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 2 / 常量 1 / 再导出 0）

```rust
const RTLD_LAZY: c_int = 0x1
```
✅️完成 · 惰性解析符号。

```rust
dlopen(path: *const c_char, mode: c_int) -> *mut c_void
```
✅️完成 · 打开动态库。

```rust
dlclose(handle: *mut c_void) -> c_int
```
✅️完成 · 关闭动态库。

## `l1_geom23_platform::macos::window`

文件：`src/01_backend/03_macos/02_window.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct MacosWindow
```
✅️完成 · macOS 窗口后端句柄。

```rust
enumerate_displays() -> Vec<DisplayInfo>
```
✅️完成 · 枚举当前所有显示器：`NSScreen` 给逻辑尺寸与缩放，CoreGraphics 给物理像素。  `DisplayId` 用 `CGDirectDisplayID`（跨枚举稳定，插拔不漂移）。

```rust
dark_mode() -> bool
```
✅️完成 · 系统当前是否暗色模式。

## `l1_geom23_platform::macos::input::flags`

文件：`src/01_backend/03_macos/03_input.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 0 / 函数 0 / 常量 5 / 再导出 0）

```rust
const CAPS_LOCK: u64 = 1 << 16
```
✅️完成 · Caps Lock。

```rust
const SHIFT: u64 = 1 << 17
```
✅️完成 · Shift。

```rust
const CONTROL: u64 = 1 << 18
```
✅️完成 · Control。

```rust
const OPTION: u64 = 1 << 19
```
✅️完成 · Option / Alt。

```rust
const COMMAND: u64 = 1 << 20
```
✅️完成 · Command。

## `l1_geom23_platform::macos::input`

文件：`src/01_backend/03_macos/03_input.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct MacosInput
```
✅️完成 · macOS 输入后端句柄。

```rust
event_class() -> usize
```
✅️完成 · 类对象（`NSEvent`），诊断用。

## `l1_geom23_platform::macos::ime`

文件：`src/01_backend/03_macos/04_ime.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct MacosIme
```
✅️完成 · macOS 输入法后端句柄。

## `l1_geom23_platform::macos::job`

文件：`src/01_backend/03_macos/05_job.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct MacosJob
```
✅️完成 · macOS 任务后端句柄：克隆只是共享同一个池。

```rust
MacosJob::new(threads: usize) -> Self
```
✅️完成 · 按线程数建池（夹在 `1..=64`）。

```rust
MacosJob::threads(&self) -> usize
```
✅️完成 · 池内工作线程数。

```rust
MacosJob::is_idle(&self) -> bool
```
✅️完成 · 是否所有任务都跑完了。

```rust
MacosJob::retain_unfinished(&self) -> usize
```
✅️完成 · 清掉已完成任务，返回条数。

## `l1_geom23_platform::macos::vsync`

文件：`src/01_backend/03_macos/06_vsync.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct MacosVsync
```
✅️完成 · macOS 帧节拍后端。

```rust
MacosVsync::period(&self) -> f64
```
✅️完成 · 显示器标称刷新周期（秒）；取不到返回 `0`。

## `l1_geom23_platform::linux`

文件：`src/01_backend/04_linux/00_mod.rs` · 共 19 条（✅️完成 19 / ❌️骨架 0；类型 2 / 函数 17 / 常量 0 / 再导出 0）

```rust
struct LinuxHost
```
✅️完成 · 真正持有 Linux 状态的宿主。

```rust
LinuxHost::open(options: WindowOptions) -> Result<Self, ContractError>
```
✅️完成 · 建窗并进入可泵状态。必须在主线程调用。

```rust
LinuxHost::pump(&mut self, events: &mut dyn WindowEvents) -> PumpStatus
```
✅️完成 · 泵一轮事件。

```rust
LinuxHost::run(&mut self, events: &mut dyn WindowEvents)
```
✅️完成 · 阻塞跑帧循环，直到窗口关闭。

```rust
LinuxHost::request_close(&self)
```
✅️完成 · 请求关闭窗口（销毁原生窗口，泵下一轮会报 `Destroyed` 并退出）。

```rust
LinuxHost::window_state(&self) -> WindowState
```
✅️完成 · 当前窗口状态。

```rust
LinuxHost::safe_area(&self) -> Insets
```
✅️完成 · 安全区（X11 恒为零）。

```rust
LinuxHost::displays(&self) -> Vec<DisplayInfo>
```
✅️完成 · 最近一次显示器枚举结果。

```rust
LinuxHost::refresh_period(&self) -> f64
```
✅️完成 · 主屏标称刷新周期（秒）；`0` 表示读不到。

```rust
LinuxHost::take_ime_events(&self) -> Vec<ImeEvent>
```
✅️完成 · 取走输入法事件。

```rust
LinuxHost::candidate_anchor(&self) -> Point2D
```
✅️完成 · 候选窗锚点（逻辑单位）。

```rust
LinuxHost::native_window(&self) -> Window
```
✅️完成 · 原生窗口句柄（X11 `Window`）：render 用它 + `Display*` 建 `VkSurfaceKHR`。

```rust
LinuxHost::native_display(&self) -> *mut Display
```
✅️完成 · 原生显示句柄（`Display *`）。

```rust
LinuxHost::device_info(&self) -> DeviceInfo
```
✅️完成 · 设备快照（诊断面板 / 日志头用）。

```rust
LinuxHost::ime_diagnostics(&self) -> (usize, u32, bool, bool)
```
✅️完成 · 输入法诊断 `(组词字符数, 光标字符数, 是否组词中, 是否有 XIC)`。

```rust
LinuxHost::backend(&self) -> LinuxBackend
```
✅️完成 · 组装契约 §5 的注册项。

```rust
LinuxHost::jobs(&self) -> job::LinuxJob
```
✅️完成 · 任务池句柄。

```rust
struct LinuxBackend
```
✅️完成 · Linux 后端注册项（§5）：六个能力各返回一份共享同一状态的句柄。

```rust
LinuxBackend::new() -> Self
```
✅️完成 · 新建不持有窗口的注册项：能力探测与任务池可用，Surface / 输入要等 [`LinuxHost::open`] 之后才有事件。需要窗口状态、输入法这些「宿主才有」的能力时走 [`LinuxHost::backend`]。

## `l1_geom23_platform::linux::surface`

文件：`src/01_backend/04_linux/01_surface.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 1 / 函数 1 / 常量 0 / 再导出 0）

```rust
struct LinuxSurface
```
✅️完成 · Linux Surface 后端句柄：与宿主共享同一份窗口状态。

```rust
probe_caps() -> SurfaceCaps
```
✅️完成 · 平台层能确定的能力快照。  GPU 侧（Vulkan / GLES 的 `max_texture_dim`、compute 光追）属于 `geom23_render`：它拿到 `(Display*, Window)` 后自己探测并回填，平台层不越界猜（契约 §2：`SurfaceCaps` 只是快照， 谁探测谁填）。X11 本身不携带任何 GPU 事实，所以这里全零，与 Windows 同口径。

## `l1_geom23_platform::linux::window`

文件：`src/01_backend/04_linux/02_window.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct LinuxWindow
```
✅️完成 · Linux 窗口后端句柄：与宿主共享同一份窗口状态。

## `l1_geom23_platform::linux::input`

文件：`src/01_backend/04_linux/03_input.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct LinuxInput
```
✅️完成 · Linux 输入后端句柄：与宿主共享同一份窗口状态。

## `l1_geom23_platform::linux::ime`

文件：`src/01_backend/04_linux/04_ime.rs` · 共 1 条（✅️完成 1 / ❌️骨架 0；类型 1 / 函数 0 / 常量 0 / 再导出 0）

```rust
struct LinuxIme
```
✅️完成 · Linux 输入法后端句柄：与宿主共享同一份窗口状态。

## `l1_geom23_platform::linux::job`

文件：`src/01_backend/04_linux/05_job.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct LinuxJob
```
✅️完成 · Linux 任务后端句柄：克隆只是共享同一个池。

```rust
LinuxJob::new(threads: usize) -> Self
```
✅️完成 · 按线程数建池（夹在 `1..=64`）。

```rust
LinuxJob::threads(&self) -> usize
```
✅️完成 · 池内工作线程数。

```rust
LinuxJob::is_idle(&self) -> bool
```
✅️完成 · 是否所有任务都跑完了。

```rust
LinuxJob::retain_unfinished(&self) -> usize
```
✅️完成 · 清掉已完成任务，返回条数。

## `l1_geom23_platform::linux::vsync`

文件：`src/01_backend/04_linux/06_vsync.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct LinuxVsync
```
✅️完成 · Linux 帧节拍后端。

```rust
LinuxVsync::new(period: f64) -> Self
```
✅️完成 · 用标称刷新周期（秒）建节拍源。

```rust
LinuxVsync::period(&self) -> f64
```
✅️完成 · 标称刷新周期（秒）；`0` 表示读不到。

```rust
LinuxVsync::set_period(&mut self, period: f64)
```
✅️完成 · 换一个标称周期（显示器换了 / 切了刷新率）。

## `l1_geom23_platform::linux::x11`

文件：`src/01_backend/04_linux/07_x11.rs` · 共 110 条（✅️完成 110 / ❌️骨架 0；类型 23 / 函数 42 / 常量 45 / 再导出 0）

```rust
type Display = c_void
```
✅️完成 · `Display *`。

```rust
type Window = c_ulong
```
✅️完成 · `XID` / `Window`。

```rust
type Atom = c_ulong
```
✅️完成 · `Atom`。

```rust
type Time = c_ulong
```
✅️完成 · `Time`。

```rust
type KeySym = c_ulong
```
✅️完成 · `KeySym`。

```rust
type Xim = *mut c_void
```
✅️完成 · `XIM`。

```rust
type Xic = *mut c_void
```
✅️完成 · `XIC`。

```rust
type XPointer = *mut c_void
```
✅️完成 · `XPointer`。

```rust
const KEY_PRESS: c_int = 2
```
✅️完成 · `KeyPress`。

```rust
const KEY_RELEASE: c_int = 3
```
✅️完成 · `KeyRelease`。

```rust
const BUTTON_PRESS: c_int = 4
```
✅️完成 · `ButtonPress`。

```rust
const BUTTON_RELEASE: c_int = 5
```
✅️完成 · `ButtonRelease`。

```rust
const MOTION_NOTIFY: c_int = 6
```
✅️完成 · `MotionNotify`。

```rust
const FOCUS_IN: c_int = 9
```
✅️完成 · `FocusIn`。

```rust
const FOCUS_OUT: c_int = 10
```
✅️完成 · `FocusOut`。

```rust
const DESTROY_NOTIFY: c_int = 17
```
✅️完成 · `DestroyNotify`。

```rust
const CONFIGURE_NOTIFY: c_int = 22
```
✅️完成 · `ConfigureNotify`。

```rust
const CLIENT_MESSAGE: c_int = 33
```
✅️完成 · `ClientMessage`。

```rust
const KEY_PRESS_MASK: c_long = 1 << 0
```
✅️完成 · `KeyPressMask`。

```rust
const KEY_RELEASE_MASK: c_long = 1 << 1
```
✅️完成 · `KeyReleaseMask`。

```rust
const BUTTON_PRESS_MASK: c_long = 1 << 2
```
✅️完成 · `ButtonPressMask`。

```rust
const BUTTON_RELEASE_MASK: c_long = 1 << 3
```
✅️完成 · `ButtonReleaseMask`。

```rust
const ENTER_WINDOW_MASK: c_long = 1 << 4
```
✅️完成 · `EnterWindowMask`。

```rust
const LEAVE_WINDOW_MASK: c_long = 1 << 5
```
✅️完成 · `LeaveWindowMask`。

```rust
const POINTER_MOTION_MASK: c_long = 1 << 6
```
✅️完成 · `PointerMotionMask`。

```rust
const EXPOSURE_MASK: c_long = 1 << 15
```
✅️完成 · `ExposureMask`。

```rust
const STRUCTURE_NOTIFY_MASK: c_long = 1 << 17
```
✅️完成 · `StructureNotifyMask`。

```rust
const FOCUS_CHANGE_MASK: c_long = 1 << 21
```
✅️完成 · `FocusChangeMask`。

```rust
const PROPERTY_CHANGE_MASK: c_long = 1 << 22
```
✅️完成 · `PropertyChangeMask`。

```rust
const SHIFT_MASK: c_uint = 1 << 0
```
✅️完成 · `ShiftMask`。

```rust
const LOCK_MASK: c_uint = 1 << 1
```
✅️完成 · `LockMask`（CapsLock）。

```rust
const CONTROL_MASK: c_uint = 1 << 2
```
✅️完成 · `ControlMask`。

```rust
const MOD1_MASK: c_uint = 1 << 3
```
✅️完成 · `Mod1Mask`（Alt）。

```rust
const MOD4_MASK: c_uint = 1 << 6
```
✅️完成 · `Mod4Mask`（Super / Command）。

```rust
const XIM_PREEDIT_CALLBACKS: c_ulong = 0x0002
```
✅️完成 · `XIMPreeditCallbacks`。

```rust
const XIM_STATUS_CALLBACKS: c_ulong = 0x0200
```
✅️完成 · `XIMStatusCallbacks`。

```rust
const X_LOOKUP_CHARS: c_int = 2
```
✅️完成 · `XLookupChars`。

```rust
const X_LOOKUP_BOTH: c_int = 4
```
✅️完成 · `XLookupBoth`。

```rust
const XEVENT_SIZE: usize = 192
```
✅️完成 · `LP64` 上 `XEvent` 的字节数（24 个 `long`）。

```rust
struct XAnyEvent
```
成员：`kind`, `_pad0`, `serial`, `send_event`, `_pad1`, `display`, `window`
✅️完成 · 事件公共头（7 个字段，所有事件同形；测试与 ABI 对照用）。

```rust
struct XInputEvent
```
成员：`kind`, `_pad0`, `serial`, `send_event`, `_pad1`, `display`, `window`, `root`, `subwindow`, `time`, `x`, `y`, `x_root`, `y_root`, `state`, `button`, `same_screen`
✅️完成 · 按键 / 按钮 / 运动事件（三者前段同形）。

```rust
struct XConfigureEvent
```
成员：`kind`, `_pad0`, `serial`, `send_event`, `_pad1`, `display`, `event`, `window`, `x`, `y`, `width`, `height`, `border_width`, `above`, `override_redirect`
✅️完成 · `XConfigureEvent`。

```rust
struct XClientMessageEvent
```
成员：`kind`, `_pad0`, `serial`, `send_event`, `_pad1`, `display`, `window`, `message_type`, `format`, `_pad2`, `data`
✅️完成 · `XClientMessageEvent`。

```rust
struct XEvent
```
成员：`raw`
✅️完成 · `XEvent` 的字节缓冲：按具体事件类型强制转换后再读。

```rust
XEvent::zeroed() -> Self
```
✅️完成 · 新建一个空事件。

```rust
XEvent::kind(&self) -> c_int
```
✅️完成 · 事件类型。

```rust
XEvent::any(&self) -> XAnyEvent
```
✅️完成 · 当成公共头读（ABI 对照用）。  # Safety  事件类型必须是含公共头的 X11 事件。

```rust
XEvent::input(&self) -> XInputEvent
```
✅️完成 · 当成按键 / 按钮 / 运动事件读。  # Safety  事件类型必须是 `KeyPress` / `KeyRelease` / `ButtonPress` / `ButtonRelease` / `MotionNotify`。

```rust
XEvent::configure(&self) -> XConfigureEvent
```
✅️完成 · 当成 `ConfigureNotify` 读。  # Safety  事件类型必须是 `ConfigureNotify`。

```rust
XEvent::client_message(&self) -> XClientMessageEvent
```
✅️完成 · 当成 `ClientMessage` 读。  # Safety  事件类型必须是 `ClientMessage`。

```rust
struct XrrScreenResources
```
成员：`timestamp`, `config_timestamp`, `ncrtc`, `crtcs`, `noutput`, `outputs`, `nmode`, `modes`
✅️完成 · `XRRScreenResources`。

```rust
struct XrrModeInfo
```
成员：`id`, `width`, `height`, `dot_clock`, `h_sync_start`, `h_sync_end`, `h_total`, `h_skew`, `v_sync_start`, `v_sync_end`, `v_total`, `name_len`, `name`, `mode_flags`
✅️完成 · `XRRModeInfo`。

```rust
struct XrrOutputInfo
```
成员：`timestamp`, `crtc`, `name`, `name_len`, `mm_width`, `mm_height`, `connection`, `subpixel_order`, `ncrtc`, `crtcs`, `nclone`, `clones`, `nmode`, `npreferred`, `modes`
✅️完成 · `XRROutputInfo`。

```rust
struct XrrCrtcInfo
```
成员：`timestamp`, `x`, `y`, `width`, `height`, `mode`, `rotation`, `noutput`, `outputs`, `rotations`, `npossible`, `possible`
✅️完成 · `XRRCrtcInfo`。

```rust
type XimProc = Option<unsafe extern "C" fn(Xim, XPointer, XPointer) -> c_int>
```
✅️完成 · `XIMProc`：输入法回调（Xlib 声明为 `void`，实际实现都按 `int` 返回，ABI 上一致）。

```rust
struct XimCallback
```
成员：`callback`, `client_data`
✅️完成 · `XIMCallback`。

```rust
struct XimText
```
成员：`length`, `_pad`, `feedback`, `encoding_is_wchar`, `_pad2`, `string`
✅️完成 · `XIMText`。

```rust
struct XimPreeditDraw
```
成员：`caret`, `chg_first`, `chg_length`, `text`
✅️完成 · `XIMPreeditDrawCallbackStruct`。

```rust
struct XimPreeditCaret
```
成员：`position`, `direction`, `style`
✅️完成 · `XIMPreeditCaretCallbackStruct`。

```rust
struct XPoint
```
成员：`x`, `y`
✅️完成 · `XPoint`。

```rust
const XIM_ABSOLUTE_POSITION: c_int = 10
```
✅️完成 · `XIMCaretDirection::XIMAbsolutePosition`。

```rust
const XIM_DONT_CHANGE: c_int = 11
```
✅️完成 · `XIMCaretDirection::XIMDontChange`。

```rust
const XN_INPUT_STYLE: &core::ffi::CStr = c"inputStyle"
```
✅️完成 · `XNInputStyle`。

```rust
const XN_CLIENT_WINDOW: &core::ffi::CStr = c"clientWindow"
```
✅️完成 · `XNClientWindow`。

```rust
const XN_FOCUS_WINDOW: &core::ffi::CStr = c"focusWindow"
```
✅️完成 · `XNFocusWindow`。

```rust
const XN_FILTER_EVENTS: &core::ffi::CStr = c"filterEvents"
```
✅️完成 · `XNFilterEvents`。

```rust
const XN_PREEDIT_START_CALLBACK: &core::ffi::CStr = c"preeditStartCallback"
```
✅️完成 · `XNPreeditStartCallback`。

```rust
const XN_PREEDIT_DONE_CALLBACK: &core::ffi::CStr = c"preeditDoneCallback"
```
✅️完成 · `XNPreeditDoneCallback`。

```rust
const XN_PREEDIT_DRAW_CALLBACK: &core::ffi::CStr = c"preeditDrawCallback"
```
✅️完成 · `XNPreeditDrawCallback`。

```rust
const XN_PREEDIT_CARET_CALLBACK: &core::ffi::CStr = c"preeditCaretCallback"
```
✅️完成 · `XNPreeditCaretCallback`。

```rust
const XN_STATUS_START_CALLBACK: &core::ffi::CStr = c"statusStartCallback"
```
✅️完成 · `XNStatusStartCallback`。

```rust
const XN_STATUS_DONE_CALLBACK: &core::ffi::CStr = c"statusDoneCallback"
```
✅️完成 · `XNStatusDoneCallback`。

```rust
const XN_PREEDIT_ATTRIBUTES: &core::ffi::CStr = c"preeditAttributes"
```
✅️完成 · `XNPreeditAttributes`。

```rust
const XN_SPOT_LOCATION: &core::ffi::CStr = c"spotLocation"
```
✅️完成 · `XNSpotLocation`。

```rust
XOpenDisplay(name: *const c_char) -> *mut Display
```
✅️完成 · 打开显示。

```rust
XCloseDisplay(display: *mut Display) -> c_int
```
✅️完成 · 关闭显示。

```rust
XDefaultScreen(display: *mut Display) -> c_int
```
✅️完成 · 默认屏号。

```rust
XRootWindow(display: *mut Display, screen: c_int) -> Window
```
✅️完成 · 根窗口。

```rust
XCreateSimpleWindow( display: *mut Display, parent: Window, x: c_int, y: c_int, width: c_uint, height: c_uint, border_width: c_uint, border: c_ulong, background: c_ulong, ) -> Window
```
✅️完成 · 建窗口（简单属性版）。

```rust
XDestroyWindow(display: *mut Display, window: Window) -> c_int
```
✅️完成 · 销毁窗口。

```rust
XMapWindow(display: *mut Display, window: Window) -> c_int
```
✅️完成 · 显示窗口。

```rust
XFlush(display: *mut Display) -> c_int
```
✅️完成 · 送出一批请求。

```rust
XStoreName(display: *mut Display, window: Window, name: *const c_char) -> c_int
```
✅️完成 · 设置窗口名。

```rust
XInternAtom(display: *mut Display, name: *const c_char, only_if_exists: c_int) -> Atom
```
✅️完成 · 取原子。

```rust
XSetWMProtocols( display: *mut Display, window: Window, protocols: *mut Atom, count: c_int, ) -> c_int
```
✅️完成 · 声明 WM 协议。

```rust
XSelectInput(display: *mut Display, window: Window, mask: c_long) -> c_int
```
✅️完成 · 选择要收的事件。

```rust
XPending(display: *mut Display) -> c_int
```
✅️完成 · 队列里还有几条。

```rust
XNextEvent(display: *mut Display, event: *mut XEvent) -> c_int
```
✅️完成 · 取下一条事件。

```rust
XGetGeometry( display: *mut Display, drawable: Window, root: *mut Window, x: *mut c_int, y: *mut c_int, width: *mut c_uint, height: *mut c_uint, border_width: *mut c_uint, depth: *mut c_uint, ) -> c_int
```
✅️完成 · 取几何。

```rust
XGetWindowProperty( display: *mut Display, window: Window, property: Atom, long_offset: c_long, long_length: c_long, delete: c_int, req_type: Atom, actual_type: *mut Atom, actual_format: *mut c_int, nitems: *mut c_ulong, bytes_after: *mut c_ulong, prop: *mut *mut u8, ) -> c_int
```
✅️完成 · 读窗口属性。

```rust
XFree(data: *mut c_void) -> c_int
```
✅️完成 · 释放 Xlib 返回的内存。

```rust
XLookupKeysym(event: *mut XInputEvent, index: c_int) -> KeySym
```
✅️完成 · 键码 → keysym（Xlib 内部的 XKB keymap）。

```rust
XFilterEvent(event: *mut XEvent, window: Window) -> c_int
```
✅️完成 · 过滤事件（输入法要先过一道）。

```rust
XSetLocaleModifiers(modifiers: *const c_char) -> *mut c_char
```
✅️完成 · 设置本地化修饰（输入法需要）。

```rust
XOpenIM( display: *mut Display, rdb: *mut c_void, res_name: *mut c_char, res_class: *mut c_char, ) -> Xim
```
✅️完成 · 打开输入法。

```rust
XCloseIM(im: Xim) -> c_int
```
✅️完成 · 关闭输入法。

```rust
XCreateIC(im: Xim, ...) -> Xic
```
✅️完成 · 建输入上下文（变参：名字 / 值成对，`NULL` 结尾）。

```rust
XDestroyIC(ic: Xic) -> c_int
```
✅️完成 · 销毁输入上下文。

```rust
XSetICValues(ic: Xic, ...) -> *mut c_char
```
✅️完成 · 设置输入上下文属性（变参）。

```rust
XSetICFocus(ic: Xic)
```
✅️完成 · 给输入上下文焦点。

```rust
XUnsetICFocus(ic: Xic)
```
✅️完成 · 撤输入上下文焦点。

```rust
Xutf8LookupString( ic: Xic, event: *mut XInputEvent, buffer: *mut c_char, bytes: c_int, keysym: *mut KeySym, status: *mut c_int, ) -> c_int
```
✅️完成 · 取输入法提交的 UTF-8 文本。

```rust
XRRQueryExtension( display: *mut Display, event_base: *mut c_int, error_base: *mut c_int, ) -> c_int
```
✅️完成 · 查询扩展是否存在。

```rust
XRRGetScreenResourcesCurrent( display: *mut Display, window: Window, ) -> *mut XrrScreenResources
```
✅️完成 · 取屏幕资源。

```rust
XRRFreeScreenResources(resources: *mut XrrScreenResources)
```
✅️完成 · 释放屏幕资源。

```rust
XRRGetOutputInfo( display: *mut Display, resources: *mut XrrScreenResources, output: c_ulong, ) -> *mut XrrOutputInfo
```
✅️完成 · 取输出信息。

```rust
XRRFreeOutputInfo(info: *mut XrrOutputInfo)
```
✅️完成 · 释放输出信息。

```rust
XRRGetCrtcInfo( display: *mut Display, resources: *mut XrrScreenResources, crtc: c_ulong, ) -> *mut XrrCrtcInfo
```
✅️完成 · 取 CRTC 信息。

```rust
XRRFreeCrtcInfo(info: *mut XrrCrtcInfo)
```
✅️完成 · 释放 CRTC 信息。

```rust
XRRGetOutputPrimary(display: *mut Display, window: Window) -> c_ulong
```
✅️完成 · 主输出。

