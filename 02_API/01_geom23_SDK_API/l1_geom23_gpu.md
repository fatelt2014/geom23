# l1_geom23_gpu API

模块 42 个 / 函数 544 个 / 类型 235 个 / 常量 358 个 / 再导出 3 个；✅️完成 1139 条 / ❌️骨架 1 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_gpu`](#l1_geom23_gpu) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_gpu::adapter`](#l1_geom23_gpuadapter) | 14 | 14 | 0 | 3 | 11 | 0 | 0 |
| [`l1_geom23_gpu::allocator`](#l1_geom23_gpuallocator) | 31 | 31 | 0 | 7 | 21 | 2 | 1 |
| [`l1_geom23_gpu::anim_eval`](#l1_geom23_gpuanim_eval) | 12 | 12 | 0 | 1 | 7 | 4 | 0 |
| [`l1_geom23_gpu::backend`](#l1_geom23_gpubackend) | 14 | 14 | 0 | 4 | 10 | 0 | 0 |
| [`l1_geom23_gpu::buffer`](#l1_geom23_gpubuffer) | 53 | 52 | 1 | 8 | 38 | 7 | 0 |
| [`l1_geom23_gpu::canvas2d::gles`](#l1_geom23_gpucanvas2dgles) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l1_geom23_gpu::canvas2d`](#l1_geom23_gpucanvas2d) | 16 | 16 | 0 | 3 | 12 | 1 | 0 |
| [`l1_geom23_gpu::canvas2d::vk`](#l1_geom23_gpucanvas2dvk) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_gpu::caps`](#l1_geom23_gpucaps) | 51 | 51 | 0 | 4 | 40 | 7 | 0 |
| [`l1_geom23_gpu::command`](#l1_geom23_gpucommand) | 28 | 28 | 0 | 2 | 26 | 0 | 0 |
| [`l1_geom23_gpu::compress::format`](#l1_geom23_gpucompressformat) | 17 | 17 | 0 | 4 | 11 | 2 | 0 |
| [`l1_geom23_gpu::compress::ktx2`](#l1_geom23_gpucompressktx2) | 25 | 25 | 0 | 7 | 12 | 6 | 0 |
| [`l1_geom23_gpu::compress::support`](#l1_geom23_gpucompresssupport) | 10 | 10 | 0 | 3 | 7 | 0 | 0 |
| [`l1_geom23_gpu::compute`](#l1_geom23_gpucompute) | 16 | 16 | 0 | 2 | 13 | 1 | 0 |
| [`l1_geom23_gpu::descriptor`](#l1_geom23_gpudescriptor) | 22 | 22 | 0 | 5 | 17 | 0 | 0 |
| [`l1_geom23_gpu::device`](#l1_geom23_gpudevice) | 14 | 14 | 0 | 2 | 12 | 0 | 0 |
| [`l1_geom23_gpu::diag`](#l1_geom23_gpudiag) | 9 | 9 | 0 | 3 | 6 | 0 | 0 |
| [`l1_geom23_gpu::dynamic_lib`](#l1_geom23_gpudynamic_lib) | 6 | 6 | 0 | 1 | 5 | 0 | 0 |
| [`l1_geom23_gpu::ffi::vulkan`](#l1_geom23_gpuffivulkan) | 300 | 300 | 0 | 85 | 18 | 197 | 0 |
| [`l1_geom23_gpu::gles::bloom`](#l1_geom23_gpuglesbloom) | 9 | 9 | 0 | 2 | 7 | 0 | 0 |
| [`l1_geom23_gpu::gles::compute`](#l1_geom23_gpuglescompute) | 7 | 7 | 0 | 2 | 5 | 0 | 0 |
| [`l1_geom23_gpu::gles::ffi`](#l1_geom23_gpuglesffi) | 107 | 107 | 0 | 16 | 2 | 89 | 0 |
| [`l1_geom23_gpu::gles::image`](#l1_geom23_gpuglesimage) | 11 | 11 | 0 | 2 | 8 | 1 | 0 |
| [`l1_geom23_gpu::gles`](#l1_geom23_gpugles) | 46 | 46 | 0 | 3 | 41 | 1 | 1 |
| [`l1_geom23_gpu::gles::scene`](#l1_geom23_gpuglesscene) | 28 | 28 | 0 | 5 | 18 | 5 | 0 |
| [`l1_geom23_gpu::gpu_info`](#l1_geom23_gpugpu_info) | 8 | 8 | 0 | 3 | 4 | 1 | 0 |
| [`l1_geom23_gpu::headless`](#l1_geom23_gpuheadless) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_gpu::info`](#l1_geom23_gpuinfo) | 17 | 17 | 0 | 5 | 12 | 0 | 0 |
| [`l1_geom23_gpu::instance`](#l1_geom23_gpuinstance) | 8 | 8 | 0 | 1 | 6 | 1 | 0 |
| [`l1_geom23_gpu::mem`](#l1_geom23_gpumem) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_gpu::native`](#l1_geom23_gpunative) | 9 | 9 | 0 | 2 | 6 | 0 | 1 |
| [`l1_geom23_gpu::native_hidden`](#l1_geom23_gpunative_hidden) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_gpu::pipeline`](#l1_geom23_gpupipeline) | 30 | 30 | 0 | 11 | 19 | 0 | 0 |
| [`l1_geom23_gpu::presenter`](#l1_geom23_gpupresenter) | 31 | 31 | 0 | 2 | 29 | 0 | 0 |
| [`l1_geom23_gpu::query`](#l1_geom23_gpuquery) | 12 | 12 | 0 | 3 | 8 | 1 | 0 |
| [`l1_geom23_gpu::scene`](#l1_geom23_gpuscene) | 43 | 43 | 0 | 10 | 22 | 11 | 0 |
| [`l1_geom23_gpu::shader`](#l1_geom23_gpushader) | 20 | 20 | 0 | 2 | 4 | 14 | 0 |
| [`l1_geom23_gpu::surface`](#l1_geom23_gpusurface) | 8 | 8 | 0 | 2 | 6 | 0 | 0 |
| [`l1_geom23_gpu::swapchain`](#l1_geom23_gpuswapchain) | 12 | 12 | 0 | 2 | 10 | 0 | 0 |
| [`l1_geom23_gpu::sync`](#l1_geom23_gpusync) | 12 | 12 | 0 | 2 | 8 | 2 | 0 |
| [`l1_geom23_gpu::texture`](#l1_geom23_gputexture) | 54 | 54 | 0 | 10 | 39 | 5 | 0 |

## `l1_geom23_gpu`

文件：`src/lib.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum GpuError
```
成员：`NoRuntime`, `Vk`, `Unsupported`
✅️完成 · GPU 层的统一错误。  是什么：三层后端（Vulkan / GLES / 将来的自研）共同的失败口径——**只回答「哪一类失败」**， 具体码原样留在 [`GpuError::Vk`] 里，不翻译成文字（翻错一次就等于把真因藏起来）。 参数：无（枚举）。 返回：值本身。`Vk(i32)` 的 `i32` 就是 `ffi::vulkan::VkResult`（同一类型别名，不是另起一套命名）。 用在哪：`Instance::new` / `enumerate_adapters` / `create_device` / `Surface::from_handle` 的返回；上层的降级原因（`RenderOutcome::fallback`）由装配点从 [`GpuError::describe`] 取词。

```rust
GpuError::code(&self) -> Option<i32>
```
✅️完成

```rust
GpuError::describe(&self) -> &'static str
```
✅️完成

## `l1_geom23_gpu::adapter`

文件：`src/adapter.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 3 / 函数 11 / 常量 0 / 再导出 0）

```rust
enum DeviceKind
```
成员：`Discrete`, `Integrated`, `Virtual`, `Cpu`, `Other`
✅️完成 · 设备类别：面板上一眼能读的四种 + 兜底。  与 `info::GpuStatic::is_discrete` 的关系：这里是**驱动自己说的**（Vulkan 权威）， `info` 那套是注册表推断（Vulkan 之前的兜底）。两者不一致时以这里为准。

```rust
DeviceKind::fromVk(deviceType: i32) -> Self
```
✅️完成

```rust
DeviceKind::label(self) -> &'static str
```
✅️完成

```rust
struct AdapterInfo
```
成员：`name`, `kind`, `apiVersion`, `vendorId`, `deviceId`, `driverVersion`
✅️完成 · 一块物理设备的静态信息（枚举时一次读完，之后不再问驱动）。

```rust
struct Adapter
```
✅️完成 · 一块物理设备。

```rust
Adapter::name(&self) -> &str
```
✅️完成

```rust
Adapter::kind(&self) -> DeviceKind
```
✅️完成

```rust
Adapter::apiVersion(&self) -> (u32, u32, u32)
```
✅️完成

```rust
Adapter::vendorId(&self) -> u32
```
✅️完成

```rust
Adapter::deviceId(&self) -> u32
```
✅️完成

```rust
Adapter::info(&self) -> &AdapterInfo
```
✅️完成

```rust
Adapter::extensions(&self) -> Result<Vec<String>, GpuError>
```
✅️完成

```rust
Adapter::supportsExtension(&self, name: &str) -> bool
```
✅️完成

```rust
Adapter::createDevice(&self) -> Result<crate::device::Device, GpuError>
```
✅️完成

## `l1_geom23_gpu::allocator`

文件：`src/allocator.rs` · 共 31 条（✅️完成 31 / ❌️骨架 0；类型 7 / 函数 21 / 常量 2 / 再导出 1）

```rust
pub use crate::buffer::MemoryUsage;
```
✅️完成

```rust
struct AllocDesc
```
成员：`size`, `alignment`, `usage`
✅️完成 · 分配请求。

```rust
AllocDesc::new(size: u64, alignment: u64, usage: MemoryUsage) -> Self
```
✅️完成

```rust
struct Allocation
```
成员：`block`, `offset`, `size`, `generation`
✅️完成 · 一次分配的结果。`block` 是内部大块的下标，`offset` 是块内偏移，`generation` 是本次分配的代际。

```rust
Allocation::range(&self) -> core::ops::Range<u64>
```
✅️完成

```rust
enum AllocError
```
成员：`BadRequest`, `OutOfMemory`, `TooManyBlocks`, `InvalidAllocation`
✅️完成 · 分配失败的原因。

```rust
struct AllocStats
```
成员：`blocks`, `blockSize`, `reserved`, `live`, `pending`, `dedicated`
✅️完成 · 统计信息，用于定位「显存持续增长」。

```rust
AllocStats::free(&self) -> u64
```
✅️完成

```rust
AllocStats::freeRatio(&self) -> f32
```
✅️完成

```rust
enum AllocDiagnosis
```
成员：`Healthy`, `Fragmented`, `SuspectedLeak`
✅️完成 · 显存占用判据结论（碎片与泄漏分开判）。  本枚举只给**诊断方向**，不做自动搬迁 / 自动扩容。

```rust
struct AllocTracker
```
✅️完成 · 碎片 / 泄漏判据的观察窗口。  纯数据工具：每帧把 [`Allocator::stats`] 取到的 [`AllocStats`] 喂进来，`diagnosis()` 给出结论。**不改既有 `alloc` / `free` / `flush_pending` / `stats` 的语义与签名** 判据是 1 Hz 节流的诊断冷路径，不在帧热循环里分配。  规则：  - **Fragmented**：当前空闲占比 ≥ `fragmented_free_ratio`，且本帧内有过分配失败 （`note_alloc_failure`）。空闲很多却要不到块，是碎片不是泄漏。 - **SuspectedLeak**：最近 `leak_window` 帧 `live` 单调不降，且末帧相对首帧 有净增。 - 样本不足（历史帧数 < `leak_window`）一律返回 [`AllocDiagnosis::Healthy`]，不靠猜。

```rust
const DEFAULT_LEAK_WINDOW: u32 = 5
```
✅️完成 · 默认泄漏窗口：5 帧。  理由：延迟释放默认 2 帧（`DEFAULT_RETIRE_FRAMES`，等于 `MAX_FRAMES_IN_FLIGHT`）， 单帧回落与释放队列必须被窗口覆盖；5 = 2 帧延迟窗口 + 3 帧余量，既不会把队列里的正常释放误判成泄漏，也不会让持续上涨的占用要等很久才报警。

```rust
const DEFAULT_FRAGMENTED_FREE_RATIO: f32 = 0.5
```
✅️完成 · 默认碎片阈值：空闲占比 ≥ 0.5 且分配失败，判为碎片。

```rust
AllocTracker::new(leakWindow: u32, fragmentedFreeRatio: f32) -> Self
```
✅️完成

```rust
AllocTracker::observe(&mut self, stats: AllocStats)
```
✅️完成

```rust
AllocTracker::noteAllocFailure(&mut self)
```
✅️完成

```rust
AllocTracker::diagnosis(&self) -> AllocDiagnosis
```
✅️完成

```rust
struct Allocator
```
✅️完成

```rust
Allocator::new() -> Self
```
✅️完成

```rust
Allocator::withConfig(blockSize: u64, maxBlocks: u32) -> Self
```
✅️完成

```rust
Allocator::setRetireFrames(&mut self, frames: u64)
```
✅️完成

```rust
Allocator::retireFrames(&self) -> u64
```
✅️完成

```rust
Allocator::advanceFrame(&mut self, released: &mut Vec<Allocation>)
```
✅️完成

```rust
Allocator::alloc(&mut self, desc: AllocDesc) -> Result<Allocation, AllocError>
```
✅️完成

```rust
Allocator::free(&mut self, alloc: Allocation) -> Result<(), AllocError>
```
✅️完成

```rust
Allocator::flushPending(&mut self, released: &mut Vec<Allocation>)
```
✅️完成

```rust
Allocator::stats(&self) -> AllocStats
```
✅️完成

```rust
Allocator::frame(&self) -> u64
```
✅️完成

```rust
Allocator::pendingCount(&self) -> usize
```
✅️完成

```rust
Allocator::freeRegionCount(&self) -> usize
```
✅️完成

```rust
Allocator::live(&self) -> u64
```
✅️完成

## `l1_geom23_gpu::anim_eval`

文件：`src/anim_eval.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 1 / 函数 7 / 常量 4 / 再导出 0）

```rust
const HEADER: usize = 2
```
✅️完成 · 输入数组头部占几个 `f32`：`[t, n]`。

```rust
const CHANNELS_PER_AXIS: usize = 4
```
✅️完成 · 每条轴占几条通道数组：偏置 / 幅度 / 角速度 / 相位。

```rust
const AXES: usize = 3
```
✅️完成 · 轴数。

```rust
const LOCAL_SIZE: u32 = 64
```
✅️完成 · 本地工作组大小（与 `anim_eval.spv` 的 `LocalSize` 必须一致）。

```rust
struct AnimEvalJob
```
✅️完成 · GPU 求值作业（持有一份 `ComputeJob`，尺寸固定，可逐帧复用）。

```rust
AnimEvalJob::inputFloats(nodes: usize) -> usize
```
✅️完成

```rust
AnimEvalJob::outputFloats(nodes: usize) -> usize
```
✅️完成

```rust
AnimEvalJob::new(device: &Device, nodes: usize) -> core::result::Result<Self, GpuError>
```
✅️完成

```rust
AnimEvalJob::nodes(&self) -> usize
```
✅️完成

```rust
AnimEvalJob::run(&mut self, device: &Device, packed: &[f32]) -> core::result::Result<Vec<f32>, GpuError>
```
✅️完成

```rust
AnimEvalJob::destroy(self)
```
✅️完成

```rust
unpackAxis(pos: &[f32], nodes: usize, axis: usize) -> Option<&[f32]>
```
✅️完成

## `l1_geom23_gpu::backend`

文件：`src/backend.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 4 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum Backend
```
成员：`Vulkan`, `Gles`
✅️完成 · 图形后端。

```rust
Backend::as_str(self) -> &'static str
```
✅️完成

```rust
Backend::parse(name: &str) -> Option<Self>
```
✅️完成

```rust
Backend::minimumVersion(self) -> (u32, u32, u32)
```
✅️完成

```rust
struct BackendCaps
```
成员：`backend`, `apiVersion`, `supportsCompute`, `supportsTimestamp`, `maxTexture2d`, `maxSamplers`
✅️完成 · 一个可用后端的能力摘要。字段刻意保持扁平：这些是选后端时唯一需要看的量。

```rust
BackendCaps::new(backend: Backend, apiVersion: (u32, u32, u32), maxTexture2d: u32, maxSamplers: u32) -> Self
```
✅️完成

```rust
BackendCaps::withCompute(mut self, on: bool) -> Self
```
✅️完成

```rust
BackendCaps::withTimestamp(mut self, on: bool) -> Self
```
✅️完成

```rust
BackendCaps::versionOk(&self) -> bool
```
✅️完成

```rust
struct Requirements
```
成员：`minTexture2d`, `minSamplers`, `needCompute`, `needTimestamp`
✅️完成 · 应用对后端的最低要求。默认值 = 只要能画：1 张纹理、1 个采样器。

```rust
Requirements::fromCaps(caps: &Caps) -> Self
```
✅️完成

```rust
Requirements::firstUnmet(&self, caps: &BackendCaps) -> Option<&'static str>
```
✅️完成

```rust
enum SelectError
```
成员：`PreferUnavailable`, `MissingCapability`, `NoUsableBackend`
✅️完成 · 选择失败的原因。

```rust
selectFrom( available: &[BackendCaps], prefer: Option<Backend>, requirements: &Requirements, ) -> Result<Backend, SelectError>
```
✅️完成

## `l1_geom23_gpu::buffer`

文件：`src/buffer.rs` · 共 53 条（✅️完成 52 / ❌️骨架 1；类型 8 / 函数 38 / 常量 7 / 再导出 0）

```rust
struct BufferUsage(u32)
```
✅️完成 · 缓冲用途。**可组合**（一个缓冲常常既是 `TRANSFER_DST` 又是 `VERTEX`）， 所以用位集而不是计划里的单一枚举。

```rust
const VERTEX: Self = Self(1 << 0)
```
✅️完成

```rust
const INDEX: Self = Self(1 << 1)
```
✅️完成

```rust
const UNIFORM: Self = Self(1 << 2)
```
✅️完成

```rust
const STORAGE: Self = Self(1 << 3)
```
✅️完成

```rust
const INDIRECT: Self = Self(1 << 4)
```
✅️完成

```rust
const TRANSFER_SRC: Self = Self(1 << 5)
```
✅️完成

```rust
const TRANSFER_DST: Self = Self(1 << 6)
```
✅️完成

```rust
BufferUsage::empty() -> Self
```
✅️完成

```rust
BufferUsage::union(self, other: Self) -> Self
```
✅️完成

```rust
BufferUsage::contains(self, other: Self) -> bool
```
✅️完成

```rust
BufferUsage::is_empty(self) -> bool
```
✅️完成

```rust
enum MemoryUsage
```
成员：`GpuOnly`, `CpuToGpu`, `GpuToCpu`
✅️完成 · 内存驻留方式。决定选哪种显存类型。

```rust
MemoryUsage::cpuWritable(self) -> bool
```
✅️完成

```rust
MemoryUsage::needsFlush(self) -> bool
```
✅️完成

```rust
struct BufferDesc
```
成员：`size`, `usage`, `memory`, `label`
✅️完成 · 创建缓冲的描述。

```rust
BufferDesc::new(size: u64, usage: BufferUsage, memory: MemoryUsage) -> Self
```
✅️完成

```rust
BufferDesc::withLabel(mut self, label: &'static str) -> Self
```
✅️完成

```rust
BufferDesc::validate(&self) -> Result<(), BufferError>
```
✅️完成

```rust
BufferDesc::isValidSizeFor(&self, usage: BufferUsage) -> bool
```
✅️完成

```rust
enum BufferError
```
成员：`Empty`, `NoUsage`
✅️完成 · 缓冲参数错误。

```rust
BufferError::text(self) -> &'static str
```
✅️完成

```rust
struct WriteRange
```
成员：`offset`, `len`
✅️完成 · 一次写入的偏移与长度（`write` 的真实参数，见模块文档）。

```rust
WriteRange::fits(&self, bufferSize: u64) -> bool
```
✅️完成

```rust
WriteRange::aligned(&self, alignment: u64) -> bool
```
✅️完成

```rust
struct Buffer
```
✅️完成 · 一块显存上的缓冲（顶点 / 索引 / UBO / SSBO / 间接参数 / 回读）。  是什么：`VkBuffer` + 它独占的 `VkDeviceMemory` + 可选持久映射，三件一起才是一个可用缓冲。 参数：由 [`Buffer::create`] 建；不要直接构造。 返回：无（对象）。 用在哪：`command` 的绑定与拷贝、`descriptor` 的 buffer info、案例里的上传/回读。  生命周期：**没有 `Drop`**，显式 [`Buffer::destroy`]，与 `Device` 同口径—— 销毁顺序必须在调用方手里，否则「设备先没了，缓冲还活着」是未定义行为。

```rust
Buffer::create(device: &Device, desc: BufferDesc) -> Result<Buffer, GpuError>
```
✅️完成

```rust
Buffer::size(&self) -> u64
```
✅️完成

```rust
Buffer::allocationSize(&self) -> u64
```
✅️完成

```rust
Buffer::usage(&self) -> BufferUsage
```
✅️完成

```rust
Buffer::memoryUsage(&self) -> MemoryUsage
```
✅️完成

```rust
Buffer::label(&self) -> Option<&'static str>
```
✅️完成

```rust
Buffer::handle(&self) -> VkBuffer
```
✅️完成

```rust
Buffer::isMapped(&self) -> bool
```
✅️完成

```rust
Buffer::write<T: Pod>(&mut self, offset: u64, data: &[T]) -> Result<(), GpuError>
```
✅️完成

```rust
Buffer::read<T: Pod>(&self, offset: u64, out: &mut [T]) -> Result<(), GpuError>
```
✅️完成

```rust
Buffer::destroy(self)
```
✅️完成

```rust
struct ArenaSlice(crate::allocator::Allocation)
```
✅️完成 · 一块大缓冲里切出来的一段。  只带区间不带缓冲句柄：段本身没有所有权，缓冲由 [`BufferArena`] 持有。 这样「段比缓冲活得久」这种情况在类型上就写不出来。

```rust
ArenaSlice::offset(&self) -> u64
```
✅️完成

```rust
ArenaSlice::size(&self) -> u64
```
✅️完成

```rust
ArenaSlice::range(&self) -> core::ops::Range<u64>
```
✅️完成

```rust
struct BufferArena
```
✅️完成 · 一块真实缓冲 + 一个区间分配器：把「多次小分配」压成「一次大分配」。  用法： 1. `BufferArena::new(device, 容量, 用途, 内存方式)`； 2. `alloc(大小, 对齐)` 拿 `ArenaSlice`，用 `arena.write(slice, data)` 灌数据； 3. 绑定时用 `arena.handle()` + `slice.offset()`； 4. 不用了 `free(slice)` 还回去（区间会与相邻空闲块合并）。  注意：`write` 要求这块缓冲的内存是 CPU 可写的（`CpuToGpu` / `GpuToCpu`）。 `GpuOnly` 的段只能靠 `vkCmdCopyBuffer` 灌，`write` 会返回错。

```rust
BufferArena::new(device: &Device, capacity: u64, usage: BufferUsage, memory: MemoryUsage) -> Result<Self, GpuError>
```
✅️完成

```rust
BufferArena::alloc(&mut self, size: u64, alignment: u64) -> Option<ArenaSlice>
```
✅️完成

```rust
BufferArena::free(&mut self, slice: ArenaSlice)
```
❌️骨架

```rust
BufferArena::write<T: Pod>(&mut self, slice: ArenaSlice, data: &[T]) -> Result<(), GpuError>
```
✅️完成

```rust
BufferArena::writeAt<T: Pod>(&mut self, slice: ArenaSlice, offsetInSlice: u64, data: &[T]) -> Result<(), GpuError>
```
✅️完成

```rust
BufferArena::handle(&self) -> VkBuffer
```
✅️完成

```rust
BufferArena::buffer(&self) -> &Buffer
```
✅️完成

```rust
BufferArena::capacity(&self) -> u64
```
✅️完成

```rust
BufferArena::used(&self) -> u64
```
✅️完成

```rust
BufferArena::remaining(&self) -> u64
```
✅️完成

```rust
BufferArena::destroy(self)
```
✅️完成

## `l1_geom23_gpu::canvas2d::gles`

文件：`src/canvas2d/gles.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct GlesCanvas
```
✅️完成 · 是什么：一块 GLES 离屏二维画布（隐藏窗口 + EGL/GLES3 上下文 + 超采样 FBO + 解析 FBO）。

```rust
GlesCanvas::open(width: u32, height: u32) -> Result<Self, String>
```
✅️完成

```rust
GlesCanvas::render( &mut self, clear: [f32; 4], verts: &[Vertex2d], region: super::Region, out: &mut [u8], ) -> Result<(), String>
```
✅️完成

```rust
GlesCanvas::adapter(&self) -> &str
```
✅️完成

```rust
GlesCanvas::vramBytes(&self) -> u64
```
✅️完成

```rust
GlesCanvas::destroy(mut self)
```
✅️完成

## `l1_geom23_gpu::canvas2d`

文件：`src/canvas2d/mod.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 3 / 函数 12 / 常量 1 / 再导出 0）

```rust
struct Vertex2d
```
成员：`pos`, `color`
✅️完成 · 是什么：二维 GPU 档的顶点（`#[repr(C)]`，24 字节 = 与 Vulkan / GLES 的步长常量一致）。 `pos`：NDC 坐标（x −1 左 → +1 右；y −1 上 → +1 下，CPU 侧折好）；`color`：线性直通 RGBA。

```rust
struct Region
```
成员：`x`, `y`, `w`, `h`
✅️完成 · 是什么：本帧要清屏并重绘的像素矩形（左上角原点、y 向下、已裁到画幅内）。 与 CPU 档的「脏矩形」同一思路：GPU 只清/画/解析/回读这块区域，区域外像素沿用上一帧结果 （调用方保证区域外应当仍是同一底色；底色变了就传整幅）。

```rust
Region::full(width: u32, height: u32) -> Self
```
✅️完成

```rust
const EMPTY: Self = Self { x: 0, y: 0, w: 0, h: 0 }
```
✅️完成 · 空区域（没有像素需要重绘）。

```rust
Region::isEmpty(&self) -> bool
```
✅️完成

```rust
Region::byteLen(&self) -> usize
```
✅️完成 · 回读字节数 = `w × h × 4`。

```rust
enum Canvas2d
```
成员：`Vk`, `Gles`
✅️完成 · 是什么：一块已打开的二维离屏 GPU 画布（Vulkan 或 GLES）。

```rust
Canvas2d::open(api: &str, width: u32, height: u32) -> Result<Self, String>
```
✅️完成 · 是什么：按 `api` 打开画布。 参数：`api`：`"vulkan"` 只试 Vulkan、`"gles"` 只试 GLES、其他（含 `""` / `"auto"`）按 Vulkan → GLES 顺序试； `width`/`height` 像素。 返回：`Ok(画布)`；两个后端都不可用时给合并后的原因。

```rust
Canvas2d::backend(&self) -> &'static str
```
✅️完成 · 后端名：`"Vulkan"` / `"GLES"`。

```rust
Canvas2d::adapter(&self) -> &str
```
✅️完成 · 适配器/渲染器名。

```rust
Canvas2d::vramBytes(&self) -> u64
```
✅️完成 · 估算显存占用（字节）。

```rust
Canvas2d::render(&mut self, clear: [f32; 4], verts: &[Vertex2d], region: Region, out: &mut [u8]) -> Result<(), String>
```
✅️完成

```rust
Canvas2d::supportsAsync(&self) -> bool
```
✅️完成 · 是否支持「提交 / 隔帧回读」异步流水（目前只有 Vulkan 后端支持；GLES / CPU 走同步）。

```rust
Canvas2d::submitAsync(&mut self, clear: [f32; 4], verts: &[Vertex2d], region: Region) -> Result<(), String>
```
✅️完成 · 只提交一帧，不等 GPU、不回读（Vulkan 异步流水用；调用方在下一次帧开头调 [`Self::collectAsync`]）。

```rust
Canvas2d::collectAsync(&mut self, out: &mut [u8]) -> Result<Option<Region>, String>
```
✅️完成 · 取回上一次 [`Self::submitAsync`] 提交的区域像素（没有待取回帧返回 `Ok(None)`）。

```rust
Canvas2d::destroy(self)
```
✅️完成 · 显式释放。

## `l1_geom23_gpu::canvas2d::vk`

文件：`src/canvas2d/vk.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct VkCanvas
```
✅️完成 · 是什么：一块带 4× MSAA 的 Vulkan 离屏二维画布（无窗口，靠 `Headless` 建图形设备）。

```rust
VkCanvas::open(width: u32, height: u32) -> Result<Self, String>
```
✅️完成

```rust
VkCanvas::submit(&mut self, clear: [f32; 4], verts: &[super::Vertex2d], region: Region) -> Result<(), String>
```
✅️完成 · 只提交一帧（上传顶点 + 录制 + `vkQueueSubmit`），**不等围栏、不回读**： 下一次帧开头调 [`Self::collect`] 再等围栏并取回像素，于是 GPU 在帧间空闲期跑完， 帧内的围栏等待消失（返回的是上一帧像素，动画滞后 1 帧）。

```rust
VkCanvas::collect(&mut self, out: &mut [u8]) -> Result<Option<Region>, String>
```
✅️完成 · 等上一帧围栏并回读它的区域像素（异步流水第二半）。没有待回读帧返回 `Ok(None)`。 返回的像素是**上次 `submit` 的那一帧**；`out` 至少要有该区域 `byteLen()` 字节。

```rust
VkCanvas::render(&mut self, clear: [f32; 4], verts: &[super::Vertex2d], region: Region, out: &mut [u8]) -> Result<(), String>
```
✅️完成 · 同步画一帧：提交后立刻等围栏并读回 `region` 到 `out`（测试 / 首帧 / 整幅回读用）。

```rust
VkCanvas::adapter(&self) -> &str
```
✅️完成

```rust
VkCanvas::vramBytes(&self) -> u64
```
✅️完成

```rust
VkCanvas::destroy(mut self)
```
✅️完成

## `l1_geom23_gpu::caps`

文件：`src/caps.rs` · 共 51 条（✅️完成 51 / ❌️骨架 0；类型 4 / 函数 40 / 常量 7 / 再导出 0）

```rust
const DEFAULT_MIN_OFFSET_ALIGNMENT: u32 = 256
```
✅️完成 · 没有设备时的 UBO / SSBO 偏移对齐下限（对应 Vulkan `VkPhysicalDeviceLimits::minUniformBufferOffsetAlignment`）。  依据：Vulkan 规范只要求该值是 2 的幂（下限可为 1）；这里取 256，与 D3D12 常量缓冲区 256 字节对齐惯例、桌面 Vulkan 驱动常见值一致。取偏大只会多占几字节填充， 取偏小会在部分设备上被描述符布局校验拒掉——所以保守值必须偏大。

```rust
const DEFAULT_OPTIMAL_ROW_PITCH_ALIGNMENT: u32 = 256
```
✅️完成 · 没有设备时的纹理行 pitch 对齐下限（对应 Vulkan `VkPhysicalDeviceLimits::optimalBufferCopyRowPitchAlignment`）。  依据：Vulkan 规范下限为 1；这里取 256，整除现有全部未压缩与块压缩格式的 texel block size（4 / 8 / 16 字节）。

```rust
const DEFAULT_BUFFER_IMAGE_GRANULARITY: u32 = 4096
```
✅️完成 · 没有设备时「线性资源与图像资源相邻放置」的粒度（对应 Vulkan `VkPhysicalDeviceLimits::bufferImageGranularity`）。  依据：这是 Vulkan 对「同一段显存既被当缓冲、又被当图像」时规定的分隔粒度，桌面驱动 常见值 1 KiB / 4 KiB；取 4096 覆盖常见上限。`render` 的别名槽位就按它排布—— 用 `min_uniform_offset_alignment()` 顶替会得到 256，槽位可能被两种资源以不同对齐解读。

```rust
struct FormatFeatures(u8)
```
✅️完成 · 单个格式上的四项能力。**不要合成一个布尔**：只支持最近邻过滤的 块压缩格式在缩小时会出现硬块，那是能观测到的问题。

```rust
const SAMPLED: Self = Self(1 << 0)
```
✅️完成 · 可作为采样源（`SAMPLED_IMAGE`）。

```rust
const FILTER_LINEAR: Self = Self(1 << 1)
```
✅️完成 · 可线性过滤（`SAMPLED_IMAGE_FILTER_LINEAR`）。

```rust
const RENDERABLE: Self = Self(1 << 2)
```
✅️完成 · 可作为渲染目标 / 存储写入。

```rust
const STORAGE: Self = Self(1 << 3)
```
✅️完成 · 可作为存储图像（compute 的 `STORAGE_IMAGE`）。

```rust
FormatFeatures::empty() -> Self
```
✅️完成

```rust
FormatFeatures::contains(self, other: Self) -> bool
```
✅️完成

```rust
FormatFeatures::union(self, other: Self) -> Self
```
✅️完成

```rust
FormatFeatures::sampled(filterable: bool) -> Self
```
✅️完成

```rust
struct DeviceLimits
```
成员：`maxTextureSize`, `maxTextureLayers`, `maxVertexAttributes`, `maxPushConstantSize`, `maxFramebufferWidth`, `maxFramebufferHeight`, `minUniformBufferOffsetAlignment`, `minStorageBufferOffsetAlignment`, `optimalRowPitchAlignment`, `bufferImageGranularity`, `supportsCompute`, `computeEmulated`, `supportsGeometryShader`, `supportsTimestampQuery`, `supportsAnisotropy`, `rayQueryHardware`
✅️完成 · 从物理设备读到的限制值（`VkPhysicalDeviceLimits` 的子集，外加特性位）。  这个结构存在的唯一理由：让「从设备读到的值」与「没有设备时的保守下限」走**同一条** 构造路径（[`Caps::from_limits`] / [`Caps::fallback`]）。`gpu::device` 落地后只需把 查询结果填进来，调用方一行都不用改——这是「对齐值只有一个来源」能成立的前提。

```rust
DeviceLimits::conservativeLowerBound() -> Self
```
✅️完成

```rust
enum Tier
```
成员：`L0`, `L1`, `L2`, `L3`, `L4`
✅️完成 · 能力档位 L0–L4（台账 #7）。  选档依据是 [`Caps`] 表里的能力位，**不按显卡型号硬编码**：同一张卡在不同驱动 / 上下文（Vulkan vs GLES、ES 2.0 vs 3.1）下会落到不同档位。五档只是规划边界， 当前实现只要求「有表、有选档、有日志/单测」，不要求每档都把对应通路跑完。

```rust
Tier::label(self) -> &'static str
```
✅️完成

```rust
struct Caps
```
✅️完成 · 设备限制与能力。上层（render / 2d / 3d）**只通过本表**判断能力， 禁止直接查设备属性。  字段私有：读数只能经查询函数取出，这样「对齐值只有一个来源」才是编译器能守住的 事实，而不是靠人记得。要构造一份表用 [`Caps::fallback`] / [`Caps::from_limits`]。

```rust
Caps::fallback() -> Self
```
✅️完成

```rust
Caps::fromLimits(limits: DeviceLimits) -> Self
```
✅️完成

```rust
Caps::desktopPreset() -> Self
```
✅️完成

```rust
Caps::glesPreset() -> Self
```
✅️完成

```rust
Caps::setFormat(&mut self, format: BlockFormat, features: FormatFeatures)
```
✅️完成

```rust
Caps::glesRuntime(es: (u32, u32), floatColorRenderable: bool) -> Self
```
✅️完成

```rust
Caps::setCompute(&mut self, native: bool, emulated: bool)
```
✅️完成

```rust
Caps::formatFeatures(&self, format: BlockFormat) -> FormatFeatures
```
✅️完成

```rust
Caps::supportsSampled(&self, format: BlockFormat) -> bool
```
✅️完成

```rust
Caps::supportsLinearFilter(&self, format: BlockFormat) -> bool
```
✅️完成

```rust
Caps::supportsRenderable(&self, format: BlockFormat) -> bool
```
✅️完成

```rust
Caps::supportsStorage(&self, format: BlockFormat) -> bool
```
✅️完成

```rust
Caps::textureSizeOk(&self, width: u32, height: u32) -> bool
```
✅️完成

```rust
Caps::maxTextureSize(&self) -> u32
```
✅️完成

```rust
Caps::maxTextureLayers(&self) -> u32
```
✅️完成

```rust
Caps::maxVertexAttributes(&self) -> u32
```
✅️完成

```rust
Caps::maxPushConstantSize(&self) -> u32
```
✅️完成

```rust
Caps::maxFramebufferWidth(&self) -> u32
```
✅️完成

```rust
Caps::maxFramebufferHeight(&self) -> u32
```
✅️完成

```rust
Caps::supportsCompute(&self) -> bool
```
✅️完成

```rust
Caps::computeIsNative(&self) -> bool
```
✅️完成

```rust
Caps::computeIsEmulated(&self) -> bool
```
✅️完成

```rust
Caps::hasRayQueryHardware(&self) -> bool
```
✅️完成

```rust
Caps::setRayQueryHardware(&mut self, on: bool)
```
✅️完成

```rust
Caps::supportsRayQuery(&self) -> bool
```
✅️完成

```rust
Caps::supportsGeometryShader(&self) -> bool
```
✅️完成

```rust
Caps::supportsTimestampQuery(&self) -> bool
```
✅️完成

```rust
Caps::supportsAnisotropy(&self) -> bool
```
✅️完成

```rust
Caps::minUniformOffsetAlignment(&self) -> u32
```
✅️完成

```rust
Caps::minStorageBufferOffsetAlignment(&self) -> u32
```
✅️完成

```rust
Caps::optimalRowPitchAlignment(&self) -> u32
```
✅️完成

```rust
Caps::bufferImageGranularity(&self) -> u32
```
✅️完成

```rust
Caps::uboOffsetAligned(&self, offset: u32) -> bool
```
✅️完成

```rust
Caps::selectTier(&self) -> Tier
```
✅️完成

## `l1_geom23_gpu::command`

文件：`src/command.rs` · 共 28 条（✅️完成 28 / ❌️骨架 0；类型 2 / 函数 26 / 常量 0 / 再导出 0）

```rust
struct CommandPool
```
✅️完成 · 命令池。

```rust
CommandPool::create(device: &Device) -> Result<Self, GpuError>
```
✅️完成

```rust
CommandPool::allocate(&self, device: &Device) -> Result<CommandBuffer, GpuError>
```
✅️完成

```rust
CommandPool::handle(&self) -> VkCommandPool
```
✅️完成

```rust
CommandPool::destroy(self)
```
✅️完成

```rust
struct CommandBuffer
```
✅️完成 · 一条命令缓冲。

```rust
CommandBuffer::begin(&self) -> Result<(), GpuError>
```
✅️完成

```rust
CommandBuffer::barrierImage( &self, image: VkImage, oldLayout: i32, newLayout: i32, srcStage: u32, dstStage: u32, srcAccess: u32, dstAccess: u32, )
```
✅️完成

```rust
CommandBuffer::copyBuffer(&self, src: VkBuffer, dst: VkBuffer, regions: &[VkBufferCopy])
```
✅️完成

```rust
CommandBuffer::barrierBuffer( &self, buffer: VkBuffer, offset: u64, size: u64, srcStage: u32, dstStage: u32, srcAccess: u32, dstAccess: u32, )
```
✅️完成

```rust
CommandBuffer::bindComputePipeline(&self, pipeline: VkPipeline)
```
✅️完成

```rust
CommandBuffer::bindDescriptorSet(&self, layout: VkPipelineLayout, set: VkDescriptorSet)
```
✅️完成

```rust
CommandBuffer::bindDescriptorSetGraphics(&self, layout: VkPipelineLayout, set: VkDescriptorSet)
```
✅️完成

```rust
CommandBuffer::bindDescriptorSetGraphicsAt(&self, layout: VkPipelineLayout, set: u32, handle: VkDescriptorSet)
```
✅️完成

```rust
CommandBuffer::dispatch(&self, groups: (u32, u32, u32))
```
✅️完成

```rust
CommandBuffer::clearColorImage(&self, image: VkImage, rgba: [f32; 4])
```
✅️完成

```rust
CommandBuffer::copyBufferToImage(&self, src: VkBuffer, dst: VkImage, dstLayout: i32, extent: (u32, u32))
```
✅️完成

```rust
CommandBuffer::copyImageToBuffer(&self, image: VkImage, layout: i32, dst: VkBuffer, extent: (u32, u32))
```
✅️完成

```rust
CommandBuffer::bindVertexBuffer(&self, buffer: VkBuffer, offset: u64)
```
✅️完成

```rust
CommandBuffer::bindIndexBuffer(&self, buffer: VkBuffer, offset: u64)
```
✅️完成

```rust
CommandBuffer::setViewport(&self, extent: (u32, u32))
```
✅️完成

```rust
CommandBuffer::setScissor(&self, extent: (u32, u32))
```
✅️完成

```rust
CommandBuffer::drawIndexed(&self, index_count: u32, firstIndex: u32, vertexOffset: i32)
```
✅️完成

```rust
CommandBuffer::drawIndexedIndirect(&self, buffer: VkBuffer, offset: u64, count: u32, stride: u32)
```
✅️完成

```rust
CommandBuffer::pushConstants(&self, layout: VkPipelineLayout, stages: u32, offset: u32, bytes: &[u8])
```
✅️完成

```rust
CommandBuffer::end(&self) -> Result<(), GpuError>
```
✅️完成

```rust
CommandBuffer::handle(&self) -> VkCommandBuffer
```
✅️完成

```rust
CommandBuffer::free(self)
```
✅️完成

## `l1_geom23_gpu::compress::format`

文件：`src/compress/format.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 4 / 函数 11 / 常量 2 / 再导出 0）

```rust
enum BlockFormat
```
成员：`Bc1`, `Bc3`, `Bc4`, `Bc5`, `Bc6H`, `Bc7`, `Astc4x4`, `Astc5x5`, `Astc6x6`, `Astc8x8`, `Astc10x10`, `Astc12x12`, `Etc2Rgb`, `Etc2Rgba`, `EacR11`, `EacRg11`, `Rgba8`, `Rgba8Srgb`, `R8`, `Rg8`
✅️完成 · 是什么：块压缩格式枚举与字节计算。 参数和返回：BlockFormat；FormatInfo{block, bytes, channels, alpha, color_space}；level_bytes 与 total_bytes。 一般用法：按块向上取整算每级字节，不要用像素数除。 用在案例：暂无 公式：mipᵢ 尺寸 = max(1, ⌊base / 2^i⌋)；每级字节 = ⌈w/4⌉·⌈h/4⌉·bytes_per_block；行跨距 = align_up(row_bytes, align) 符号：base 基础层边长；i mip 层号；w、h 该层宽高；bytes_per_block 每 4×4 块字节数；align 行对齐字节数 核心思想：块压缩以 4×4 像素为最小单元，尺寸与字节一律按块向上取整；先按像素数除再乘块大小会在边上少算一行，导致显存越界 块压缩格式（含未压缩兜底）。

```rust
enum Alpha
```
成员：`None`, `PunchThrough`, `Full`
✅️完成 · alpha 通道的可用程度。**必须显式**：用 BC1 存半透明图会变成硬边， 而它看起来像渲染 bug。

```rust
enum TexelColorSpace
```
成员：`Linear`, `Srgb`, `Data`
✅️完成 · 色彩空间（也包括「不是颜色」）。

```rust
struct FormatInfo
```
成员：`block`, `bytes`, `channels`, `alpha`, `colorSpace`
✅️完成 · 格式语义表的一行。

```rust
const ALL: &'static [BlockFormat] = …
```
✅️完成 · 全部格式（用于遍历与建表）。

```rust
const COUNT: usize = Self::ALL.len()
```
✅️完成 · 格式总数（`Caps` 里逐格式数组的长度）。

```rust
BlockFormat::index(self) -> usize
```
✅️完成

```rust
BlockFormat::info(self) -> FormatInfo
```
✅️完成

```rust
BlockFormat::isCompressed(self) -> bool
```
✅️完成

```rust
BlockFormat::bitsPerPixel(self) -> f32
```
✅️完成

```rust
BlockFormat::bytesPerPixel(self) -> Option<u32>
```
✅️完成

```rust
BlockFormat::sameFamily(self) -> &'static [BlockFormat]
```
✅️完成

```rust
mipSize(base: (u32, u32), level: u32) -> (u32, u32)
```
✅️完成

```rust
levelBytes(format: BlockFormat, size: (u32, u32)) -> u64
```
✅️完成

```rust
totalBytes(format: BlockFormat, base: (u32, u32), levels: u32) -> u64
```
✅️完成

```rust
mipLevelsFor(size: (u32, u32)) -> u32
```
✅️完成

```rust
alignRowPitch(rowBytes: u64, align: u64) -> u64
```
✅️完成

## `l1_geom23_gpu::compress::ktx2`

文件：`src/compress/ktx2.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 7 / 函数 12 / 常量 6 / 再导出 0）

```rust
const CODE_NO_MIPS: crate::diag::Code = crate::diag::Code::new(0x5001)
```
✅️完成

```rust
const IDENTIFIER: [u8; 12] = [0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A]
```
✅️完成 · KTX2 标识符：`«KTX 20»\r\n\x1A\n`。

```rust
const SUPPORTED_VERSION: (u16, u16) = (2, 0)
```
✅️完成 · 支持的版本号（major.minor）。

```rust
const MAX_DIMENSION: u32 = 16384
```
✅️完成 · 尺寸上限：超过直接拒绝，避免恶意文件触发巨大分配。

```rust
const MAX_LAYERS: u32 = 32
```
✅️完成 · 层数 / 面数上限。

```rust
const MAX_LEVELS: u32 = 32
```
✅️完成 · mip 级数上限（16384² 的完整链是 15 级，留余量）。

```rust
enum Supercompression
```
成员：`None`, `Zstd`
✅️完成 · supercompression 方案。

```rust
enum KtxError
```
成员：`TooShort`, `BadMagic`, `UnsupportedVersion`, `BadDimensions`, `TooManyLayers`, `BadLevelCount`, `NoEntries`, `UnsupportedFormat`, `BasisLzUnsupported`, `UnknownSupercompression`, `OutOfBounds`, `LevelOutOfRange`
✅️完成 · 解析失败的原因。

```rust
struct Entry
```
成员：`format`, `offset`, `len`, `uncompressedLen`
✅️完成 · 一条格式条目的数据位置。

```rust
struct Level
```
成员：`width`, `height`, `entries`
✅️完成 · 一级 mip。

```rust
struct Ktx2
```
成员：`width`, `height`, `levels`, `entries`, `supercompression`, `face_count`, `layer_count`
✅️完成 · 解析结果。只读视图，不持有文件字节。

```rust
Ktx2::entry(&self, level: u32, format: BlockFormat) -> Option<&Entry>
```
✅️完成

```rust
Ktx2::hasMips(&self) -> bool
```
✅️完成

```rust
Ktx2::formats(&self) -> Vec<BlockFormat>
```
✅️完成

```rust
Ktx2::data<'a>(&self, bytes: &'a [u8], level: u32, format: BlockFormat) -> Option<&'a [u8]>
```
✅️完成

```rust
parse(bytes: &[u8]) -> Result<Ktx2, KtxError>
```
✅️完成

```rust
levelImageSize(k: &Ktx2, level: u32) -> Option<u64>
```
✅️完成

```rust
vkFormatToBlock(vkFormat: u32) -> Option<BlockFormat>
```
✅️完成

```rust
struct SetEntry
```
成员：`level`, `format`, `offset`, `len`
✅️完成 · 单条「某级 + 某格式」的数据位置，供上传使用。

```rust
struct TextureSet
```
成员：`width`, `height`, `mipLevels`, `entries`
✅️完成 · 扁平化的纹理集合：一份 mip 链 × 多个格式条目。  这是「纹理资源」的数据模型：同一条 mip 在不同平台需要不同的格式条目， 所以核心类型是集合而不是「一张压缩图」。

```rust
TextureSet::formats(&self) -> Vec<BlockFormat>
```
✅️完成

```rust
TextureSet::countOf(&self, format: BlockFormat) -> usize
```
✅️完成

```rust
TextureSet::entry(&self, level: u32, format: BlockFormat) -> Option<&SetEntry>
```
✅️完成

```rust
TextureSet::bytesOf(&self, format: BlockFormat) -> u64
```
✅️完成

```rust
Ktx2::toTextureSet(&self) -> TextureSet
```
✅️完成

## `l1_geom23_gpu::compress::support`

文件：`src/compress/support.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 3 / 函数 7 / 常量 0 / 再导出 0）

```rust
enum Usage
```
成员：`Color`, `Normal`, `Mask`, `Hdr`
✅️完成 · 这张纹理**是什么用途**。由上游（`2d::image` / `3d::material`）决定， 不由格式猜。

```rust
Usage::as_str(self) -> &'static str
```
✅️完成

```rust
struct Request
```
成员：`usage`, `size`, `maxBpp`
✅️完成 · 选择请求。`max_bpp` 来自质量档，`None` 表示不限。

```rust
Request::new(usage: Usage, size: (u32, u32)) -> Self
```
✅️完成

```rust
Request::withMaxBpp(mut self, maxBpp: f32) -> Self
```
✅️完成

```rust
enum Choice
```
成员：`Use`, `FallbackUncompressed`, `Unsupported`
✅️完成 · 选择结果。**必须能解释**：用户会问「为什么我的 4K 贴图变糊了」。

```rust
Choice::isCompressed(&self) -> bool
```
✅️完成

```rust
Choice::reason(&self) -> &'static str
```
✅️完成

```rust
choose(caps: &Caps, set: &TextureSet, req: &Request) -> Choice
```
✅️完成

```rust
level0Bytes(set: &TextureSet, format: BlockFormat) -> Option<u64>
```
✅️完成

## `l1_geom23_gpu::compute`

文件：`src/compute.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 2 / 函数 13 / 常量 1 / 再导出 0）

```rust
struct ComputeJob
```
✅️完成 · 一组能跑计算的设备资源。描述符固定：binding 0 = 输入、binding 1 = 输出， 之后每个 binding = 一份**附加只读缓冲**（大而少变，比如光追的几何表；见 `new_with_extras`）。  为什么不让调用方自己拼描述符：光追/梯度这类「单遍计算」的骨架完全一样， 每个内核复制一遍 40 行容易在屏障上写错（写错的表现是主机读到计算前的值，独显才复现）。

```rust
ComputeJob::new( device: &Device, words: &[u32], inputLen: u64, outputLen: u64, entry: &str, ) -> core::result::Result<Self, GpuError>
```
✅️完成

```rust
ComputeJob::newWithExtras( device: &Device, words: &[u32], inputLen: u64, outputLen: u64, extraLens: &[u64], entry: &str, ) -> core::result::Result<Self, GpuError>
```
✅️完成

```rust
ComputeJob::extraCount(&self) -> usize
```
✅️完成

```rust
ComputeJob::extraSize(&self, idx: usize) -> Option<u64>
```
✅️完成

```rust
ComputeJob::writeExtra(&mut self, _device: &Device, idx: usize, data: &[f32]) -> core::result::Result<(), GpuError>
```
✅️完成

```rust
ComputeJob::run( &mut self, device: &Device, input: &[f32], groups: (u32, u32, u32), ) -> core::result::Result<Vec<f32>, GpuError>
```
✅️完成

```rust
ComputeJob::runPrefix( &mut self, device: &Device, prefix: &[f32], groups: (u32, u32, u32), ) -> core::result::Result<Vec<f32>, GpuError>
```
✅️完成

```rust
ComputeJob::runPrefixTiled( &mut self, device: &Device, prefix: &[f32], baseSlot: usize, pixels: usize, batch: usize, local: u32, ) -> core::result::Result<Vec<f32>, GpuError>
```
✅️完成

```rust
ComputeJob::runPrefixSlice( &mut self, device: &Device, prefix: &[f32], baseSlot: usize, pixels: usize, base: usize, count: usize, channels: u32, local: u32, ) -> core::result::Result<Vec<f32>, GpuError>
```
✅️完成

```rust
ComputeJob::destroy(self)
```
✅️完成

```rust
tiles(pixels: usize, batch: usize) -> Tiles
```
✅️完成

```rust
struct Tiles
```
✅️完成 · [`tiles`] 的迭代器（`base` 是下一批的起始号）。

```rust
groupsFor(total: usize, local: u32) -> (u32, u32, u32)
```
✅️完成

```rust
const MAX_WORKGROUP_COUNT_X: u32 = 65_535
```
✅️完成 · `maxComputeWorkGroupCount` 的 x 上限（Vulkan 规范保证的最小值，恒可用的保守数）。

```rust
groupsFor2d(total: usize, local: u32) -> (u32, u32, u32)
```
✅️完成

## `l1_geom23_gpu::descriptor`

文件：`src/descriptor.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 5 / 函数 17 / 常量 0 / 再导出 0）

```rust
enum DescriptorKind
```
成员：`UniformBuffer`, `StorageBuffer`, `CombinedImageSampler`, `SampledImage`, `StorageImage`
✅️完成 · 描述符种类：缓冲两类 + 纹理三类。  五类齐全之后再没有任何「其它类型」的兜底——`BindingDesc` / `DescriptorPool` / `write_*` 三处都只认这里列出的值，新增一类就必须三处一起改（编译期会挡住忘改的那处）。

```rust
DescriptorKind::vkType(self) -> i32
```
✅️完成

```rust
DescriptorKind::isImage(self) -> bool
```
✅️完成

```rust
struct BindingDesc
```
成员：`binding`, `kind`, `count`, `stage`
✅️完成 · 一条绑定声明（布局创建时按它建）。

```rust
BindingDesc::one(binding: u32, kind: DescriptorKind) -> Self
```
✅️完成

```rust
BindingDesc::vertex(binding: u32, kind: DescriptorKind) -> Self
```
✅️完成

```rust
BindingDesc::fragment(binding: u32, kind: DescriptorKind) -> Self
```
✅️完成

```rust
BindingDesc::vertexFragment(binding: u32, kind: DescriptorKind) -> Self
```
✅️完成

```rust
struct DescriptorSetLayout
```
✅️完成 · 描述符集布局。

```rust
DescriptorSetLayout::create(device: &Device, bindings: &[BindingDesc]) -> Result<Self, GpuError>
```
✅️完成

```rust
DescriptorSetLayout::handle(&self) -> VkDescriptorSetLayout
```
✅️完成

```rust
DescriptorSetLayout::destroy(self)
```
✅️完成

```rust
struct DescriptorPool
```
✅️完成 · 描述符池（集的分配器，同时决定「能同时存在几个集」）。

```rust
DescriptorPool::create(device: &Device, maxSets: u32, sizes: &[(DescriptorKind, u32)]) -> Result<Self, GpuError>
```
✅️完成

```rust
DescriptorPool::allocate(&self, layout: &DescriptorSetLayout) -> Result<DescriptorSet, GpuError>
```
✅️完成

```rust
DescriptorPool::destroy(self)
```
✅️完成

```rust
struct DescriptorSet
```
✅️完成 · 描述符集（一个绑定表的具体实例化）。

```rust
DescriptorSet::writeBufferAs(&self, binding: u32, buffer: VkBuffer, offset: u64, range: u64, kind: DescriptorKind)
```
✅️完成

```rust
DescriptorSet::writeBuffer(&self, binding: u32, buffer: VkBuffer, offset: u64, range: u64)
```
✅️完成

```rust
DescriptorSet::handle(&self) -> VkDescriptorSet
```
✅️完成

```rust
DescriptorSet::writeWholeBuffer(&self, binding: u32, buffer: VkBuffer)
```
✅️完成

```rust
DescriptorSet::writeImage(&self, binding: u32, image: crate::ffi::vulkan::VkDescriptorImageInfo, kind: DescriptorKind)
```
✅️完成

## `l1_geom23_gpu::device`

文件：`src/device.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 2 / 函数 12 / 常量 0 / 再导出 0）

```rust
struct Queue
```
✅️完成 · 一个队列。

```rust
Queue::handle(&self) -> VkQueue
```
✅️完成

```rust
Queue::family(&self) -> u32
```
✅️完成

```rust
struct Device
```
✅️完成 · 逻辑设备。

```rust
Device::queue(&self) -> &Queue
```
✅️完成

```rust
Device::graphicsFamily(&self) -> u32
```
✅️完成

```rust
Device::handle(&self) -> VkDevice
```
✅️完成

```rust
Device::supportsCompute(&self) -> bool
```
✅️完成

```rust
Device::rayTracing(&self) -> bool
```
✅️完成

```rust
Device::computeFamily(&self) -> Option<u32>
```
✅️完成

```rust
Device::memoryProperties(&self) -> &VkPhysicalDeviceMemoryProperties
```
✅️完成

```rust
Device::destroy(self)
```
✅️完成

```rust
Device::submit( &self, cmds: &[crate::ffi::vulkan::VkCommandBuffer], wait: Option<&crate::sync::Semaphore>, waitStages: u32, signal: Option<&crate::sync::Semaphore>, fence: Option<&crate::sync::Fence>, ) -> Result<(), GpuError>
```
✅️完成

```rust
Device::waitIdle(&self) -> Result<(), GpuError>
```
✅️完成

## `l1_geom23_gpu::diag`

文件：`src/diag.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 3 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct Code(u16)
```
✅️完成 · 是什么：非致命告警的码、级别与输出口。 口径：`emit` 只打一条 stderr 告警，不改写任何渲染结果；契约 `diagnostics::Diagnostics` 的指标计数归上层性能面板，本模块只负责「哪里不合规但继续干活」的提示。 告警码（按 V2 分段：图形设备段 `0x5xxx`）。

```rust
Code::new(v: u16) -> Self
```
✅️完成

```rust
Code::get(self) -> u16
```
✅️完成

```rust
enum Level
```
成员：`Notice`, `Warning`, `Error`
✅️完成 · 告警级别。

```rust
struct Warning
```
成员：`level`, `code`, `message`
✅️完成 · 一条告警。

```rust
Warning::new(level: Level, code: Code, message: impl Into<String>) -> Self
```
✅️完成

```rust
emit(warning: Warning)
```
✅️完成 · 发出一条非致命告警（不中断调用方，并按线程收集供测试核对）。

```rust
clear()
```
✅️完成 · 清空当前线程的告警收集器（仅测试用）。

```rust
drain() -> Vec<Warning>
```
✅️完成 · 取走当前线程的告警收集器（仅测试用）。

## `l1_geom23_gpu::dynamic_lib`

文件：`src/dynamic_lib.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 1 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct Library
```
✅️完成 · 已加载的动态库。句柄永远不释放，见模块文档。

```rust
Library::open(name: &str) -> io::Result<Library>
```
✅️完成

```rust
Library::openFromPath(path: &str) -> io::Result<Library>
```
✅️完成

```rust
Library::openFirst(candidates: &[&str]) -> io::Result<Library>
```
✅️完成

```rust
Library::name(&self) -> &str
```
✅️完成

```rust
Library::symbol(&self, symbol: &str) -> Option<*const ()>
```
✅️完成

## `l1_geom23_gpu::ffi::vulkan`

文件：`src/ffi/vulkan.rs` · 共 300 条（✅️完成 300 / ❌️骨架 0；类型 85 / 函数 18 / 常量 197 / 再导出 0）

```rust
type VkResult = i32
```
✅️完成 · `VkResult`：0 成功、负数失败。本 crate 只用到下面这几个码，其余按原样透传。

```rust
const VK_SUCCESS: VkResult = 0
```
✅️完成 · 成功。

```rust
const VK_INCOMPLETE: VkResult = 5
```
✅️完成 · 枚举/查询没做完（还有更多）：`vkEnumeratePhysicalDevices` 的第二种成功返回。

```rust
const VK_ERROR_OUT_OF_HOST_MEMORY: VkResult = -1
```
✅️完成 · 主机内存不足。

```rust
const VK_ERROR_INITIALIZATION_FAILED: VkResult = -3
```
✅️完成 · 实例/设备初始化失败（驱动在，但建不出来）。

```rust
const VK_ERROR_EXTENSION_NOT_PRESENT: VkResult = -7
```
✅️完成 · 请求的扩展不存在（层/扩展清单写错）。

```rust
const VK_ERROR_LAYER_NOT_PRESENT: VkResult = -8
```
✅️完成 · 请求的层不存在。

```rust
const VK_ERROR_INCOMPATIBLE_DRIVER: VkResult = -9
```
✅️完成 · 装的不是 ICD 加载器（常见于只装了 GLES 的机器）。

```rust
const VK_STRUCTURE_TYPE_APPLICATION_INFO: i32 = 0
```
✅️完成 · `VkStructureType` 里本轮用到的四个。

```rust
const VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO: i32 = 1
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO: i32 = 2
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO: i32 = 3
```
✅️完成

```rust
const VK_QUEUE_GRAPHICS_BIT: u32 = 0x0000_0001
```
✅️完成 · 队列族能力位：图形。

```rust
const VK_QUEUE_COMPUTE_BIT: u32 = 0x0000_0002
```
✅️完成 · 队列族能不能跑计算（`vkCmdDispatch`）。**图形族通常也带这一位，但规范不保证**， 所以 `device` 建队列前必须看它，不能按「图形族一定能 compute」默认。

```rust
const VK_PHYSICAL_DEVICE_TYPE_OTHER: i32 = 0
```
✅️完成 · `VkPhysicalDeviceType` 五个取值（映射到 `adapter::DeviceKind`）。

```rust
const VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU: i32 = 1
```
✅️完成

```rust
const VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU: i32 = 2
```
✅️完成

```rust
const VK_PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU: i32 = 3
```
✅️完成

```rust
const VK_PHYSICAL_DEVICE_TYPE_CPU: i32 = 4
```
✅️完成

```rust
const VK_API_VERSION_1_0: u32 = 1 << 22
```
✅️完成 · 本 crate 上送驱动的最小版本：Vulkan 1.0。  为什么不是 1.3：这一轮只用 1.0 的核心入口（建实例、列卡、建设备）， 报高版本只会让驱动开更多它自己才用得上的路径；等真要用 1.x 特性时再抬。

```rust
makeVersion(major: u32, minor: u32, patch: u32) -> u32
```
✅️完成

```rust
splitVersion(version: u32) -> (u32, u32, u32)
```
✅️完成

```rust
const NULL: Self = Self(0)
```
✅️完成 · 空句柄（Vulkan 的 `VK_NULL_HANDLE` 就是全 0）。

```rust
is_null(self) -> bool
```
✅️完成

```rust
struct VkApplicationInfo
```
成员：`sType`, `pNext`, `pApplicationName`, `applicationVersion`, `pEngineName`, `engineVersion`, `apiVersion`
✅️完成 · 应用信息。只填三个标识 + 上送版本，其余（`engineVersion` 等）保持 0。

```rust
struct VkInstanceCreateInfo
```
成员：`sType`, `pNext`, `flags`, `pApplicationInfo`, `enabledLayerCount`, `ppEnabledLayerNames`, `enabledExtensionCount`, `ppEnabledExtensionNames`
✅️完成 · 实例创建参数。**本轮不启用任何层与扩展**（没有 surface，扩展一个都不需要）。

```rust
struct VkPhysicalDeviceProperties
```
成员：`apiVersion`, `driverVersion`, `vendorId`, `deviceId`, `deviceType`, `deviceName`, `pipelineCacheUuid`
✅️完成 · 物理设备属性的**前 292 字节**（到 `pipelineCacheUUID` 为止）。  为什么不把整结构抄全：`VkPhysicalDeviceProperties` 在这三个字段之后还有 `VkPhysicalDeviceLimits`（512 字节）与 `VkPhysicalDeviceSparseProperties`（20 字节）， 一百多个字段逐条手抄的收益为零、抄错一处的代价是驱动写越界。所以： 前缀按字段声明（要读的都在这里），余下 532 字节用 [`VkPhysicalDevicePropertiesStorage`] 的 `limits_and_sparse` 原样留着， 等 `caps` 真要用限制表时再按 `#[repr(C)]` 逐段补上（那时有 `caps` 的用例兜着）。

```rust
VkPhysicalDeviceProperties::nameBytes(&self) -> &[u8]
```
✅️完成

```rust
struct VkPhysicalDevicePropertiesStorage
```
成员：`prefix`
✅️完成 · 给 `vkGetPhysicalDeviceProperties` 的**完整**落点：前缀 + `limits`(512) + `sparse`(20)。  必须整块传进去：驱动写的是完整的 `VkPhysicalDeviceProperties`（64 位下 824 字节）， 只给 292 字节的缓冲会让它写越界。字节数在文末 `tests` 里钉死。

```rust
VkPhysicalDevicePropertiesStorage::zeroed() -> Self
```
✅️完成

```rust
struct VkExtent3D
```
成员：`width`, `height`, `depth`
✅️完成 · 三维尺寸（`VkExtent3D`）：队列族的 `minImageTransferGranularity` 用它。

```rust
struct VkQueueFamilyProperties
```
成员：`queueFlags`, `queueCount`, `timestampValidBits`, `minImageTransferGranularity`
✅️完成 · 队列族属性：本轮只读 `queue_flags` 与 `queue_count`（判图形队列族）。

```rust
VkQueueFamilyProperties::hasGraphics(&self) -> bool
```
✅️完成

```rust
VkQueueFamilyProperties::hasCompute(&self) -> bool
```
✅️完成

```rust
struct VkDeviceQueueCreateInfo
```
成员：`sType`, `pNext`, `flags`, `queueFamilyIndex`, `queueCount`, `pQueuePriorities`
✅️完成 · 设备队列创建参数（一个族、一个队列、优先级 1.0）。

```rust
struct VkDeviceCreateInfo
```
成员：`sType`, `pNext`, `flags`, `queueCreateInfoCount`, `pQueueCreateInfos`, `enabledLayerCount`, `ppEnabledLayerNames`, `enabledExtensionCount`, `ppEnabledExtensionNames`, `pEnabledFeatures`
✅️完成 · 逻辑设备创建参数。`p_enabled_features` 传空：本轮不要任何可选特性。

```rust
const VK_KHR_SURFACE_EXTENSION_NAME: &str = "VK_KHR_surface"
```
✅️完成 · 实例级扩展名：所有 surface 都得先有这个。

```rust
const VK_KHR_WIN32_SURFACE_EXTENSION_NAME: &str = "VK_KHR_win32_surface"
```
✅️完成 · Windows 平台的 surface 扩展名（`vkCreateWin32SurfaceKHR` 靠它）。

```rust
const VK_KHR_SWAPCHAIN_EXTENSION_NAME: &str = "VK_KHR_swapchain"
```
✅️完成 · `VK_KHR_swapchain` 扩展名（P3 用；P2 只登记名字，不请求）。

```rust
struct VkExtensionProperties
```
成员：`extensionName`, `specVersion`
✅️完成 · 一条设备扩展（`VkExtensionProperties`，260 字节：256 字节名 + `u32` 版本）。

```rust
VkExtensionProperties::name(&self) -> &str
```
✅️完成

```rust
const RAY_TRACING_EXTENSIONS: [&str; 3] = [ "VK_KHR_acceleration_structure", "VK_KHR_ray_query", "VK_KHR_deferred_host_operations", ]
```
✅️完成 · 硬件光追必需的三条设备扩展（缺一条就不请求，能力位如实为假）。

```rust
const VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR: i32 = 1_000_009_000
```
✅️完成 · `VkStructureType`：`VkWin32SurfaceCreateInfoKHR`（KHR 段编号）。

```rust
struct VkExtent2D
```
成员：`width`, `height`
✅️完成 · 二维尺寸（`VkExtent2D`）：surface 的 `currentExtent` 就是它。

```rust
const EXTENT_UNSPECIFIED: u32 = u32::MAX
```
✅️完成 · `VkExtent2D` 里的「由 swapchain 决定」哨兵值（`0xFFFFFFFF`）。  判读口径：`currentExtent.width == u32::MAX` 表示「窗口贴满屏幕/尺寸由实现定」， **不是**一个真实宽度，拿它做除零会直接崩。

```rust
struct VkWin32SurfaceCreateInfoKHR
```
成员：`sType`, `pNext`, `flags`, `hinstance`, `hwnd`
✅️完成 · Win32 surface 的创建参数：`hwnd` / `hinstance` 从 `platform::window::NativeHandle::win32()` 原样搬过来。

```rust
struct VkSurfaceCapabilitiesKHR
```
成员：`minImageCount`, `maxImageCount`, `currentExtent`, `minImageExtent`, `maxImageExtent`, `maxImageArrayLayers`, `supportedTransforms`, `currentTransform`, `supportedCompositeAlpha`, `supportedUsageFlags`
✅️完成 · surface 能力表（`vkGetPhysicalDeviceSurfaceCapabilitiesKHR` 的落点）。  只声明真用到的四个字段之外的部分也照样补齐：驱动写的是整个结构（52 字节）， 少声明一个字段就会写越界。

```rust
const VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR: i32 = 1_000_001_000
```
✅️完成 · `VkStructureType`：`VkSwapchainCreateInfoKHR`（KHR 段编号，M2 用）。

```rust
const VK_FORMAT_B8G8R8A8_UNORM: i32 = 44
```
✅️完成 · `VkFormat`：本轮只认这两个呈现格式（其余按驱动报的第一个用，只影响色彩不做假设）。

```rust
const VK_FORMAT_B8G8R8A8_SRGB: i32 = 50
```
✅️完成 · 同上，sRGB 变体。

```rust
const VK_FORMAT_R8_UNORM: i32 = 9
```
✅️完成 · `VkFormat`：离屏与贴图用的其余格式（编号取自 Vulkan 规范的 `VkFormat` 枚举，顺序即编号）。

```rust
const VK_FORMAT_R8G8_UNORM: i32 = 16
```
✅️完成

```rust
const VK_FORMAT_R8G8B8A8_UNORM: i32 = 37
```
✅️完成

```rust
const VK_FORMAT_R8G8B8A8_SRGB: i32 = 43
```
✅️完成

```rust
const VK_FORMAT_R16G16B16A16_SFLOAT: i32 = 97
```
✅️完成

```rust
const VK_FORMAT_D24_UNORM_S8_UINT: i32 = 129
```
✅️完成

```rust
const VK_COLOR_SPACE_SRGB_NONLINEAR_KHR: i32 = 0
```
✅️完成 · `VkColorSpaceKHR`：标准 sRGB 非线性。

```rust
const VK_PRESENT_MODE_FIFO_KHR: i32 = 2
```
✅️完成 · `VkPresentModeKHR`：先进先出（= 垂直同步）。**FIFO 是 Vulkan 规范要求实现必须支持的唯一模式**。

```rust
const VK_PRESENT_MODE_IMMEDIATE_KHR: i32 = 0
```
✅️完成 · `VkPresentModeKHR`：立即（可能撕裂）。

```rust
const VK_PRESENT_MODE_MAILBOX_KHR: i32 = 1
```
✅️完成 · `VkPresentModeKHR`：信箱（FIFO 不够时丢弃旧帧）。

```rust
const VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR: u32 = 0x0000_0001
```
✅️完成 · `VkCompositeAlphaFlagBitsKHR`：不透明（窗口不透明时最常用）。

```rust
const VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT: u32 = 0x0000_0010
```
✅️完成 · `VkImageUsageFlagBits`：颜色附件（交换链图像的常规用法）。

```rust
const VK_SHARING_MODE_EXCLUSIVE: i32 = 0
```
✅️完成 · `VkSharingMode`：独占（单队列族时唯一合法取值）。

```rust
const VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR: u32 = 0x0000_0001
```
✅️完成 · `VkSurfaceTransformFlagBitsKHR`：不变换（桌面窗口的常规取值）。

```rust
const VK_TRUE: u32 = 1
```
✅️完成 · `VkBool32` 的 `true`。

```rust
struct VkSurfaceFormatKHR
```
成员：`format`, `colorSpace`
✅️完成 · 一个 surface 支持的「格式 + 色彩空间」组合（`VkSurfaceFormatKHR`，8 字节）。

```rust
struct VkSwapchainCreateInfoKHR
```
成员：`sType`, `pNext`, `flags`, `surface`, `minImageCount`, `imageFormat`, `imageColorSpace`, `imageExtent`, `imageArrayLayers`, `imageUsage`, `imageSharingMode`, `queueFamilyIndexCount`, `pQueueFamilyIndices`, `preTransform`, `compositeAlpha`, `presentMode`, `clipped`, `oldSwapchain`
✅️完成 · 交换链创建参数（`VkSwapchainCreateInfoKHR`，104 字节）。  本轮只填桌面窗口的常规组合：不透明、`EXCLUSIVE`、不变换、`Fifo`、裁剪开启。

```rust
struct SwapchainFns
```
成员：`createSwapchain`, `getSwapchainImages`, `destroySwapchain`
✅️完成 · 交换链的三个扩展入口（M2）。

```rust
SwapchainFns::load( instance: VkInstance, gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void, ) -> Result<Self, &'static str>
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_SUBMIT_INFO: i32 = 4
```
✅️完成 · `VkStructureType`：M3 用到的七个。

```rust
const VK_STRUCTURE_TYPE_FENCE_CREATE_INFO: i32 = 8
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO: i32 = 9
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO: i32 = 39
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO: i32 = 40
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO: i32 = 42
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER: i32 = 45
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PRESENT_INFO_KHR: i32 = 1_000_001_001
```
✅️完成

```rust
vkResultName(code: VkResult) -> &'static str
```
✅️完成

```rust
const VK_IMAGE_LAYOUT_UNDEFINED: i32 = 0
```
✅️完成 · `VkImageLayout`：清屏链路用到的三个。

```rust
const VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL: i32 = 7
```
✅️完成

```rust
const VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL: i32 = 6
```
✅️完成 · `VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL`：`vkCmdCopyImageToBuffer` 的源布局。

```rust
const VK_IMAGE_LAYOUT_PRESENT_SRC_KHR: i32 = 1_000_001_002
```
✅️完成

```rust
const VK_IMAGE_ASPECT_COLOR_BIT: u32 = 0x0000_0001
```
✅️完成 · `VkImageAspectFlagBits`：颜色。

```rust
const VK_IMAGE_USAGE_TRANSFER_DST_BIT: u32 = 0x0000_0002
```
✅️完成 · `VkImageUsageFlagBits`：传输目标（`vkCmdClearColorImage` 要求）。

```rust
const VK_IMAGE_USAGE_TRANSFER_SRC_BIT: u32 = 0x0000_0001
```
✅️完成 · `VkImageUsageFlagBits`：传输源（`vkCmdCopyImageToBuffer` 要求；交换链建链时必须声明）。

```rust
const VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT: u32 = 0x0000_0001
```
✅️完成 · `VkPipelineStageFlagBits`：屏障两端用到的三段。

```rust
const VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT: u32 = 0x0000_0080
```
✅️完成

```rust
const VK_PIPELINE_STAGE_TRANSFER_BIT: u32 = 0x0000_1000
```
✅️完成

```rust
const VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT: u32 = 0x0000_2000
```
✅️完成

```rust
const VK_ACCESS_TRANSFER_WRITE_BIT: u32 = 0x0000_1000
```
✅️完成 · `VkAccessFlagBits`：写传输目标 / 读传输源 / 读（呈现）。

```rust
const VK_ACCESS_TRANSFER_READ_BIT: u32 = 0x0000_0800
```
✅️完成

```rust
const VK_ACCESS_MEMORY_READ_BIT: u32 = 0x0000_8000
```
✅️完成

```rust
const VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL: i32 = 2
```
✅️完成

```rust
const VK_IMAGE_VIEW_TYPE_2D: i32 = 1
```
✅️完成

```rust
const VK_COMPONENT_SWIZZLE_IDENTITY: i32 = 0
```
✅️完成

```rust
const VK_ATTACHMENT_LOAD_OP_CLEAR: i32 = 1
```
✅️完成

```rust
const VK_ATTACHMENT_LOAD_OP_DONT_CARE: i32 = 2
```
✅️完成

```rust
const VK_ATTACHMENT_STORE_OP_STORE: i32 = 0
```
✅️完成

```rust
const VK_ATTACHMENT_STORE_OP_DONT_CARE: i32 = 1
```
✅️完成

```rust
const VK_BLEND_FACTOR_ZERO: i32 = 0
```
✅️完成

```rust
const VK_BLEND_FACTOR_ONE: i32 = 1
```
✅️完成 · 标准 alpha 混合要的三个因子（`GraphicsPipelineDesc::blend` 走它就是这组）。

```rust
const VK_BLEND_FACTOR_SRC_ALPHA: i32 = 6
```
✅️完成

```rust
const VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: i32 = 7
```
✅️完成

```rust
const VK_BLEND_OP_ADD: i32 = 0
```
✅️完成

```rust
const VK_LOGIC_OP_CLEAR: i32 = 0
```
✅️完成

```rust
const VK_PIPELINE_BIND_POINT_GRAPHICS: i32 = 0
```
✅️完成

```rust
const VK_SUBPASS_CONTENTS_INLINE: u32 = 0
```
✅️完成

```rust
const VK_SUBPASS_EXTERNAL: u32 = u32::MAX
```
✅️完成

```rust
const VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT: u32 = 0x0000_0400
```
✅️完成

```rust
const VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT: u32 = 0x0000_0100
```
✅️完成

```rust
const VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT: u32 = 0x0000_1000
```
✅️完成 · 深度附件写入发生的两个阶段（`VkPipelineStageFlagBits`）与它对应的访问位。

```rust
const VK_PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT: u32 = 0x0000_2000
```
✅️完成

```rust
const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_READ_BIT: u32 = 0x0000_0200
```
✅️完成

```rust
const VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT: u32 = 0x0000_0400
```
✅️完成

```rust
const VK_COMPARE_OP_LESS_OR_EQUAL: i32 = 3
```
✅️完成

```rust
const VK_COMPARE_OP_GREATER_OR_EQUAL: i32 = 6
```
✅️完成 · 深度比较：`>=`。反向 Z（近 = 1）下的**唯一正确**算子（`11` §四）。  值必须是 **6**：`VkCompareOp` 是 `NEVER=0, LESS=1, EQUAL=2, LESS_OR_EQUAL=3, GREATER=4, NOT_EQUAL=5, GREATER_OR_EQUAL=6, ALWAYS=7`。这里曾写成 `4`（那是 `GREATER`）， 差一位就让整条 GPU 链的深度方向与 `11` §四 的「大 = 近」对不上——症状是**远景盖住近景**， 而 CPU 软光栅同帧正确，于是六个案例看起来「各错各的」。

```rust
const VK_FORMAT_D32_SFLOAT: i32 = 126
```
✅️完成

```rust
const VK_SHADER_STAGE_VERTEX_BIT: i32 = 0x0000_0001
```
✅️完成

```rust
const VK_SHADER_STAGE_FRAGMENT_BIT: i32 = 0x0000_0010
```
✅️完成

```rust
const VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: i32 = 3
```
✅️完成

```rust
const VK_FORMAT_R32G32B32_SFLOAT: i32 = 106
```
✅️完成 · `VK_FORMAT_R32G32B32_SFLOAT`：顶点属性三通道 f32（12 字节）。  值 106 是 `VkFormat` 枚举里的位置，**不是**本仓自定的位标志；写错驱动直接判管线无效。

```rust
const VK_FORMAT_R32G32_SFLOAT: i32 = 103
```
✅️完成 · `VK_FORMAT_R32G32_SFLOAT`：顶点属性两通道 f32（8 字节，UV 属性用）。  值是 103，**不是** 16：`VkFormat` 枚举里 16 是 `R8G8_UNORM`（两字节、归一化整型）， 写成 16 时驱动照样建管线（SPIR-V 校验不拦非 FLOAT 类的属性格式），但每个顶点只从 UV 起点读两个字节并按 `[0,1]` 归一化——`0.0f`/`1.0f` 的低两字节都是 0，于是**所有顶点 的 UV 都变成 (0,0)**。症状极隐蔽：几何、法线、光照全对，只有贴图取的是左上角那一个 纹素（黑色 logo 就是整面纯黑），CPU 软光栅同帧却正常。

```rust
const VK_INDEX_TYPE_UINT32: i32 = 1
```
✅️完成 · `VK_INDEX_TYPE_UINT32`：下标 4 字节。`u16` 是 0，写成 0 会让 `u32` 下标被当半字读 → 花屏。  **值是 1，不是 `1000265000`**——后者是 `VK_INDEX_TYPE_UINT8_EXT`（扩展枚举，未协商 `VK_EXT_index_type_uint8` 时驱动按未定义处理：冒烟里表现为「索引绘制整帧只剩清色」， 与「顶点取数坏了」长得一模一样，实际一个像素都没光栅化）。

```rust
const VK_POLYGON_MODE_FILL: i32 = 0
```
✅️完成 · `VK_POLYGON_MODE_FILL`：填充。Vulkan 里 FILL 是 **0**（LINE=1、POINT=2）， 与 OpenGL 的「FILL=2」相反——写成 2 会让驱动按 POINT 光栅化，一个面片都不出。

```rust
const VK_CULL_MODE_NONE: u32 = 0
```
✅️完成

```rust
const VK_CULL_MODE_BACK_BIT: u32 = 0x0000_0002
```
✅️完成 · `VK_CULL_MODE_BACK_BIT`：剔背面。场景 pass 靠它替代深度缓冲（见 `scene.rs` 头注释）。

```rust
const VK_CULL_MODE_FRONT_BIT: u32 = 0x0000_0001
```
✅️完成 · `VK_CULL_MODE_FRONT_BIT`：剔正面。选中描边靠它——放大一圈的外壳只留背面， 落在物体轮廓外的那圈像素就是描边（`scene.rs` 的 `outline_pipeline`）。

```rust
const VK_FRONT_FACE_CLOCKWISE: i32 = 1
```
✅️完成 · `VK_FRONT_FACE_CLOCKWISE`：正面判据为顺时针。  为什么要它：场景着色器把裁剪空间的 Y 取反（Vulkan NDC 的 +Y 朝下），取反会**翻转绕序**， 于是按右手系约定逆时针为正面时，剔除方向会整个反掉——现象是「球体只剩下背面，看着像被掏空」。

```rust
const VK_FRONT_FACE_COUNTER_CLOCKWISE: i32 = 0
```
✅️完成

```rust
const VK_COLOR_COMPONENT_R_BIT: u32 = 0x0000_0001
```
✅️完成

```rust
const VK_COLOR_COMPONENT_G_BIT: u32 = 0x0000_0002
```
✅️完成

```rust
const VK_COLOR_COMPONENT_B_BIT: u32 = 0x0000_0004
```
✅️完成

```rust
const VK_COLOR_COMPONENT_A_BIT: u32 = 0x0000_0008
```
✅️完成

```rust
const VK_DYNAMIC_STATE_VIEWPORT: i32 = 0
```
✅️完成

```rust
const VK_DYNAMIC_STATE_SCISSOR: i32 = 1
```
✅️完成

```rust
const VK_SAMPLE_COUNT_1_BIT: u32 = 1
```
✅️完成

```rust
const VK_SAMPLE_COUNT_4_BIT: u32 = 4
```
✅️完成 · `VK_SAMPLE_COUNT_4_BIT`：4× MSAA（二维 GPU 档离屏画布的 MSAA 附件用）。

```rust
const VK_FORMAT_R32G32B32A32_SFLOAT: i32 = 109
```
✅️完成 · `VK_FORMAT_R32G32B32A32_SFLOAT`：顶点属性四通道 f32（16 字节，RGBA 颜色用）。

```rust
const VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO: i32 = 15
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO: i32 = 16
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO: i32 = 30
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO: i32 = 18
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO: i32 = 19
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO: i32 = 20
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO: i32 = 23
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO: i32 = 22
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO: i32 = 24
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO: i32 = 25
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO: i32 = 26
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO: i32 = 27
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO: i32 = 28
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO: i32 = 37
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO: i32 = 38
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO: i32 = 43
```
✅️完成

```rust
const VK_QUEUE_FAMILY_IGNORED: u32 = u32::MAX
```
✅️完成 · 队列族「无」。

```rust
const VK_COMMAND_BUFFER_LEVEL_PRIMARY: i32 = 0
```
✅️完成 · 命令缓冲层级：主。

```rust
const VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT: u32 = 0x0000_0002
```
✅️完成 · 命令池/围栏的常用标志。

```rust
const VK_FENCE_CREATE_SIGNALED_BIT: u32 = 0x0000_0001
```
✅️完成

```rust
const VK_SUBOPTIMAL_KHR: VkResult = 1_000_001_003
```
✅️完成 · 交换链相关的结果码：`OUT_OF_DATE` 要重建立链，`SUBOPTIMAL` 能画但建议重建。

```rust
const VK_ERROR_OUT_OF_DATE_KHR: VkResult = -1_000_001_004
```
✅️完成

```rust
const VK_TIMEOUT: VkResult = 2
```
✅️完成 · `vkWaitForFences` 的超时。

```rust
struct VkClearColorValue
```
成员：`float32`
✅️完成 · 颜色清屏值（`VkClearColorValue`，16 字节的 union；本轮只用 float 这一支）。

```rust
struct VkImageSubresourceRange
```
成员：`aspectMask`, `baseMipLevel`, `levelCount`, `baseArrayLayer`, `layer_count`
✅️完成 · 图像子资源区间（20 字节）。

```rust
struct VkImageMemoryBarrier
```
成员：`sType`, `pNext`, `srcAccessMask`, `dstAccessMask`, `oldLayout`, `newLayout`, `srcQueueFamilyIndex`, `dstQueueFamilyIndex`, `image`, `subresourceRange`
✅️完成 · 图像布局屏障（64 位下 72 字节）。

```rust
struct VkCommandPoolCreateInfo
```
成员：`sType`, `pNext`, `flags`, `queueFamilyIndex`
✅️完成 · 命令池创建参数（24 字节）。

```rust
struct VkCommandBufferAllocateInfo
```
成员：`sType`, `pNext`, `commandPool`, `level`, `commandBufferCount`
✅️完成 · 命令缓冲分配参数（40 字节）。

```rust
struct VkCommandBufferBeginInfo
```
成员：`sType`, `pNext`, `flags`, `pInheritanceInfo`
✅️完成 · 命令缓冲录制开始参数（32 字节）。

```rust
struct VkSubmitInfo
```
成员：`sType`, `pNext`, `waitSemaphoreCount`, `pWaitSemaphores`, `pWaitDstStageMask`, `commandBufferCount`, `pCommandBuffers`, `signalSemaphoreCount`, `pSignalSemaphores`
✅️完成 · 提交参数（72 字节）。

```rust
struct VkPresentInfoKHR
```
成员：`sType`, `pNext`, `waitSemaphoreCount`, `pWaitSemaphores`, `swapchainCount`, `pSwapchains`, `pImageIndices`, `pResults`
✅️完成 · 呈现参数（64 字节）。

```rust
struct VkSemaphoreCreateInfo
```
成员：`sType`, `pNext`, `flags`
✅️完成 · 信号量创建参数（24 字节）。

```rust
struct VkFenceCreateInfo
```
成员：`sType`, `pNext`, `flags`
✅️完成 · 围栏创建参数（24 字节）。

```rust
struct VkComponentMapping
```
成员：`r`, `g`, `b`, `a`
✅️完成 · 通道映射（16 字节，四个 `VkComponentSwizzle`；恒等 = 四个 0）。

```rust
struct VkImageViewCreateInfo
```
成员：`sType`, `pNext`, `flags`, `image`, `viewType`, `format`, `components`, `subresourceRange`
✅️完成 · 图像视图创建参数（80 字节）。

```rust
struct VkAttachmentDescription
```
成员：`flags`, `format`, `samples`, `loadOp`, `storeOp`, `stencilLoadOp`, `stencilStoreOp`, `initialLayout`, `finalLayout`
✅️完成 · 颜色附件描述（36 字节）。

```rust
struct VkAttachmentReference
```
成员：`attachment`, `layout`
✅️完成 · 附件引用（8 字节）。

```rust
struct VkSubpassDescription
```
成员：`flags`, `pipelineBindPoint`, `inputAttachmentCount`, `pInputAttachments`, `colorAttachmentCount`, `pColorAttachments`, `pResolveAttachments`, `pDepthStencilAttachment`, `preserveAttachmentCount`, `pPreserveAttachments`
✅️完成 · 子通道描述（72 字节）。

```rust
struct VkSubpassDependency
```
成员：`srcSubpass`, `dstSubpass`, `srcStageMask`, `dstStageMask`, `srcAccessMask`, `dstAccessMask`, `dependencyFlags`
✅️完成 · 子通道依赖（28 字节）。

```rust
struct VkRenderPassCreateInfo
```
成员：`sType`, `pNext`, `flags`, `attachmentCount`, `pAttachments`, `subpassCount`, `pSubpasses`, `dependencyCount`, `pDependencies`
✅️完成 · 渲染通道创建参数（64 字节）。

```rust
struct VkFramebufferCreateInfo
```
成员：`sType`, `pNext`, `flags`, `renderPass`, `attachmentCount`, `pAttachments`, `width`, `height`, `layers`
✅️完成 · 帧缓冲创建参数（56 字节）。

```rust
struct VkShaderModuleCreateInfo
```
成员：`sType`, `pNext`, `flags`, `codeSize`, `pCode`
✅️完成 · 着色器模块创建参数（40 字节；`code_size` 是 `size_t`，8 字节）。

```rust
struct VkPipelineShaderStageCreateInfo
```
成员：`sType`, `pNext`, `flags`, `stage`, `module`, `pName`, `pSpecializationInfo`
✅️完成 · 管线着色器阶段（48 字节）。

```rust
struct VkVertexInputBindingDescription
```
成员：`binding`, `stride`, `inputRate`
✅️完成 · 一个顶点缓冲的步长与取数节奏（12 字节）。  `input_rate` = 0 即 `VK_VERTEX_INPUT_RATE_VERTEX`：每顶点前进一格。1 是每实例， 本仓还没有实例化绘制，用不到但先留着字段名免得以后写错顺序。

```rust
struct VkVertexInputAttributeDescription
```
成员：`location`, `binding`, `format`, `offset`
✅️完成 · 一个顶点属性的取数方式（16 字节）：`location` 对着着色器的 `layout(location=N)`。

```rust
struct VkPipelineVertexInputStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `vertexBindingDescriptionCount`, `pVertexBindingDescriptions`, `vertexAttributeDescriptionCount`, `pVertexAttributeDescriptions`
✅️完成 · 顶点输入状态（48 字节；三角形阶段顶点全在着色器里生成，两张表都空）。

```rust
struct VkPushConstantRange
```
成员：`stageFlags`, `offset`, `size`
✅️完成 · 一段推送常量（12 字节）：着色器里 `layout(push_constant)` 的那块。  `stage_flags` 必须覆盖**所有**会读这块的着色阶段；只写顶点阶段而片元也读它， 片元读到的是未定义值（现象：颜色随机花屏，不是黑屏）。

```rust
struct VkPipelineInputAssemblyStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `topology`, `primitiveRestartEnable`
✅️完成 · 输入装配状态（32 字节）。

```rust
struct VkPipelineViewportStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `viewportCount`, `pViewports`, `scissorCount`, `pScissors`
✅️完成 · 视口状态（48 字节；真正取值走动态状态）。

```rust
struct VkPipelineRasterizationStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `depthClampEnable`, `rasterizerDiscardEnable`, `polygonMode`, `cullMode`, `frontFace`, `depthBiasEnable`, `depthBiasConstantFactor`, `depthBiasClamp`, `depthBiasSlopeFactor`, `lineWidth`
✅️完成 · 光栅化状态（64 字节）。

```rust
struct VkPipelineDepthStencilStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `depthTestEnable`, `depthWriteEnable`, `depthCompareOp`, `depthBoundsTestEnable`, `stencilTestEnable`, `front`, `back`, `minDepthBounds`, `maxDepthBounds`
✅️完成 · 深度/模板状态（`VkPipelineDepthStencilStateCreateInfo`，64 位下 104 字节）。  字段顺序照结构体原样排：`depth_bounds_test_enable` 后面还有 `min/max_depth_bounds`， 少写一行就是后面所有字段错位。

```rust
struct VkStencilOpState
```
成员：`failOp`, `passOp`, `depthFailOp`, `compareOp`, `compareMask`, `writeMask`, `reference`
✅️完成 · 单面模板操作（`VkStencilOpState`，28 字节）。本仓不开模板，全填零值。

```rust
struct VkPipelineMultisampleStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `rasterizationSamples`, `sampleShadingEnable`, `minSampleShading`, `pSampleMask`, `alphaToCoverageEnable`, `alphaToOneEnable`
✅️完成 · 多重采样状态（48 字节）。

```rust
struct VkPipelineColorBlendAttachmentState
```
成员：`blendEnable`, `srcColorBlendFactor`, `dstColorBlendFactor`, `colorBlendOp`, `srcAlphaBlendFactor`, `dstAlphaBlendFactor`, `alphaBlendOp`, `colorWriteMask`
✅️完成 · 颜色混合的单个附件状态（32 字节）。

```rust
struct VkPipelineColorBlendStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `logicOpEnable`, `logicOp`, `attachmentCount`, `pAttachments`, `blendConstants`
✅️完成 · 颜色混合状态（56 字节；`flags` 是保留位，位置不能省）。

```rust
struct VkPipelineDynamicStateCreateInfo
```
成员：`sType`, `pNext`, `flags`, `dynamicStateCount`, `pDynamicStates`
✅️完成 · 动态状态（32 字节）。

```rust
struct VkPipelineLayoutCreateInfo
```
成员：`sType`, `pNext`, `flags`, `setLayoutCount`, `pSetLayouts`, `pushConstantRangeCount`, `pPushConstantRanges`
✅️完成 · 管线布局创建参数（48 字节；这轮没有描述符集、没有 push constant）。

```rust
struct VkGraphicsPipelineCreateInfo
```
成员：`sType`, `pNext`, `flags`, `stageCount`, `pStages`, `pVertexInputState`, `pInputAssemblyState`, `pTessellationState`, `pViewportState`, `pRasterizationState`, `pMultisampleState`, `pDepthStencilState`, `pColorBlendState`, `pDynamicState`, `layout`, `renderPass`, `subpass`, `basePipelineHandle`, `basePipelineIndex`
✅️完成 · 图形管线创建参数（144 字节）。

```rust
struct VkRenderPassBeginInfo
```
成员：`sType`, `pNext`, `renderPass`, `framebuffer`, `renderArea`, `clearValueCount`, `pClearValues`
✅️完成 · 渲染通道开始参数（64 字节）。

```rust
struct VkClearValue
```
成员：`color`
✅️完成 · 清屏/清深度用的联合（16 字节）。  是 Vulkan 的 `VkClearValue` 联合：成员重叠在同一段内存上。这里保留颜色的 `float32[4]` 作为主成员，另给深度一个构造函数——`depthStencil` 的 `depth` 占前 4 字节， 所以「颜色成员的第一个 f32」和「深度值」是同一块内存，写哪个由调用方决定。

```rust
VkClearValue::depth(depth: f32) -> Self
```
✅️完成

```rust
struct VkClearAttachment
```
成员：`aspectMask`, `colorAttachment`, `clearValue`
✅️完成 · 一次清附件的目标与颜色（`vkCmdClearAttachments` 用，24 字节）。

```rust
struct VkClearRect
```
成员：`rect`, `baseArrayLayer`, `layer_count`
✅️完成 · 一次清附件的作用矩形（`vkCmdClearAttachments` 用，24 字节）。

```rust
struct VkOffset2D
```
成员：`x`, `y`
✅️完成 · 二维偏移（8 字节）。

```rust
struct VkRect2D
```
成员：`offset`, `extent`
✅️完成 · 矩形（16 字节：偏移 + 尺寸）。

```rust
struct VkViewport
```
成员：`x`, `y`, `width`, `height`, `minDepth`, `max_depth`
✅️完成 · 视口（24 字节：六个 f32）。

```rust
struct VkPipelineCacheCreateInfo
```
成员：`sType`, `pNext`, `flags`, `initialDataSize`, `pInitialData`
✅️完成 · 管线缓存的创建参数（`VkPipelineCacheCreateInfo`，64 位下 40 字节）。  本仓只建「空缓存、不落盘」的一种：`initial_data_size = 0` + 空指针 = 驱动自己攒， 攒出来的东西只在本进程内用（`vkGetPipelineCacheData` 落盘留给「启动要秒开」那天）。 字段仍按官方顺序写满，漏 `flags` 之后的 4 字节补白会让指针整体错位。

```rust
const VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO: i32 = 17
```
✅️完成

```rust
const VK_IMAGE_TYPE_1D: i32 = 0
```
✅️完成 · 图像类型 / 铺排 / 用途（`VkImageType` / `VkImageTiling` / `VkImageUsageFlagBits`）。  `VK_IMAGE_TYPE_2D` = **1**（`1D` = 0、`3D` = 2）。写成 0 就是「建 1D 图」：驱动不报错、 内存照给，但图只有一行——`vkCmdCopyBufferToImage` 的 `imageExtent.height` 与 `imageOffset.y` 全被无视，8×1 的贴图正常、超过 1 行的贴图只剩第 0 行（其余全 0）， 采样出来是一片黑。这是本仓踩过的坑，务必别改回 0。

```rust
const VK_IMAGE_TYPE_2D: i32 = 1
```
✅️完成

```rust
const VK_IMAGE_TYPE_3D: i32 = 2
```
✅️完成

```rust
const VK_IMAGE_TILING_OPTIMAL: i32 = 0
```
✅️完成

```rust
const VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT: u32 = 0x0000_0020
```
✅️完成 · 深度附件用途位 = `0x20`。**写成 `0x10`（那是颜色附件）后果极隐蔽**：深度图建出来没申请 深度用途，无校验层的驱动不报错、帧缓冲照样建成功，深度测试静默失效——画面退化成 「谁后提交谁盖谁」，六个案例一起「远盖近」。

```rust
const VK_IMAGE_ASPECT_DEPTH_BIT: u32 = 0x0000_0002
```
✅️完成

```rust
const VK_IMAGE_USAGE_SAMPLED_BIT: u32 = 0x0000_0004
```
✅️完成 · `VkImageUsageFlagBits` 的贴图与存储两位（拷贝两侧的两位在上面 501 附近已声明，不重复）。  与 `VK_BUFFER_USAGE_*` 数值不同（图像是 0x1/0x2/0x4/0x8/0x10/0x20）—— `SAMPLED` 与缓冲的 `TRANSFER_SRC` 都是 0x1，别看串；`STORAGE` 是 `0x8`（`0x20` 是深度附件）。

```rust
const VK_IMAGE_USAGE_STORAGE_BIT: u32 = 0x0000_0008
```
✅️完成

```rust
const VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL: i32 = 5
```
✅️完成 · 采样读出时的布局（`VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL`）。

```rust
const VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL: i32 = 3
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO: i32 = 14
```
✅️完成

```rust
struct VkImageCreateInfo
```
成员：`sType`, `pNext`, `flags`, `imageType`, `format`, `extent`, `mipLevels`, `arrayLayers`, `samples`, `tiling`, `usage`, `sharingMode`, `queueFamilyIndexCount`, `pQueueFamilyIndices`, `initialLayout`
✅️完成 · 图像创建参数（`VkImageCreateInfo`，64 位下 88 字节）。  `initial_layout` 一律 `UNDEFINED`：深度附件每帧整屏清一次，上一帧内容没有保留价值， 让渲染通道自己从「不关心」转到附件布局，省掉一次手工 `vkCmdPipelineBarrier`。

```rust
struct VkSamplerCreateInfo
```
成员：`sType`, `pNext`, `flags`, `magFilter`, `minFilter`, `mipmapMode`, `addressModeU`, `addressModeV`, `addressModeW`, `mipLodBias`, `anisotropyEnable`, `maxAnisotropy`, `compareEnable`, `compareOp`, `minLod`, `maxLod`, `borderColor`, `unnormalizedCoordinates`
✅️完成 · 采样器创建参数（`VkSamplerCreateInfo`，64 位下 80 字节）。  只声明本仓真会用到的字段，但**字段顺序与官方一致**（`p_next`、`flags` 之后是 `mag_filter` / `min_filter` / `mipmap_mode` / `address_mode_u/v/w` 这三段连续枚举）—— 漏一个字段就会整块错位，这是手抄 ABI 最容易踩的坑，故在文末 `tests` 里钉死字节数。

```rust
struct VkDescriptorImageInfo
```
成员：`sampler`, `imageView`, `imageLayout`
✅️完成 · 描述符里的图像一项（`VkDescriptorImageInfo`，24 字节）。  `image_layout` 必须与着色器读它时的布局一致：采样读给 `SHADER_READ_ONLY_OPTIMAL`， 写存储给 `GENERAL`。传 `UNDEFINED` 不是「随便」，而是「驱动可以按需猜」——猜错就是花屏。

```rust
const VK_FILTER_NEAREST: i32 = 0
```
✅️完成 · 过滤与铺排（`VkFilter` / `VkSamplerMipmapMode` / `VkSamplerAddressMode` / `VkBorderColor`）。

```rust
const VK_FILTER_LINEAR: i32 = 1
```
✅️完成

```rust
const VK_SAMPLER_MIPMAP_MODE_NEAREST: i32 = 0
```
✅️完成

```rust
const VK_SAMPLER_MIPMAP_MODE_LINEAR: i32 = 1
```
✅️完成

```rust
const VK_SAMPLER_ADDRESS_MODE_REPEAT: i32 = 0
```
✅️完成

```rust
const VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT: i32 = 1
```
✅️完成

```rust
const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE: i32 = 2
```
✅️完成

```rust
const VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER: i32 = 3
```
✅️完成

```rust
const VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK: i32 = 0
```
✅️完成

```rust
const VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK: i32 = 1
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO: i32 = 31
```
✅️完成

```rust
const VK_BUFFER_USAGE_TRANSFER_SRC_BIT: u32 = 0x0000_0001
```
✅️完成 · 缓冲用途位（`VkBufferUsageFlagBits`）。  与 `VK_IMAGE_USAGE_*` **数值上有重合**（`TRANSFER_SRC` 都是 0x1），但它们是两个枚举： 常量名一个带 `BUFFER`、一个带 `IMAGE`，就是为了不让人把一个当另一个赋值。

```rust
const VK_BUFFER_USAGE_TRANSFER_DST_BIT: u32 = 0x0000_0002
```
✅️完成

```rust
const VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT: u32 = 0x0000_0010
```
✅️完成

```rust
const VK_BUFFER_USAGE_STORAGE_BUFFER_BIT: u32 = 0x0000_0020
```
✅️完成

```rust
const VK_BUFFER_USAGE_INDEX_BUFFER_BIT: u32 = 0x0000_0040
```
✅️完成

```rust
const VK_BUFFER_USAGE_VERTEX_BUFFER_BIT: u32 = 0x0000_0080
```
✅️完成

```rust
const VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT: u32 = 0x0000_0100
```
✅️完成

```rust
const VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT: u32 = 0x0000_0001
```
✅️完成 · 内存类型属性位（`VkMemoryPropertyFlagBits`）。

```rust
const VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT: u32 = 0x0000_0002
```
✅️完成

```rust
const VK_MEMORY_PROPERTY_HOST_COHERENT_BIT: u32 = 0x0000_0004
```
✅️完成

```rust
const VK_MEMORY_PROPERTY_HOST_CACHED_BIT: u32 = 0x0000_0008
```
✅️完成

```rust
const VK_MAX_MEMORY_TYPES: usize = 32
```
✅️完成 · `VkPhysicalDeviceMemoryProperties` 里的数组**是定长**的，这两个是 Vulkan 规定的上界。

```rust
const VK_MAX_MEMORY_HEAPS: usize = 16
```
✅️完成

```rust
const VK_WHOLE_SIZE: u64 = u64::MAX
```
✅️完成 · `vkMapMemory` / `vkFlushMappedMemoryRanges` 的「到末尾」：传 `VK_WHOLE_SIZE` 表示整段。

```rust
const VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO: i32 = 5
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE: i32 = 6
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO: i32 = 12
```
✅️完成

```rust
struct VkBufferCreateInfo
```
成员：`sType`, `pNext`, `flags`, `size`, `usage`, `sharingMode`, `queueFamilyIndexCount`, `pQueueFamilyIndices`
✅️完成 · 缓冲创建参数（`VkBufferCreateInfo`，64 位下 56 字节）。  `sharing_mode` 一律 `EXCLUSIVE`：本仓还没有跨队列共享的资源， 传 `CONCURRENT` 会让驱动为每次访问加内部同步，白付代价。

```rust
struct VkMemoryRequirements
```
成员：`size`, `alignment`, `memoryTypeBits`
✅️完成 · 缓冲/图像的真实内存需求（`VkMemoryRequirements`，24 字节）。  `memory_type_bits` 是**位集**：第 n 位为 1 表示第 n 个内存类型可用。 选类型时必须与「需要的属性位」求交，不能只挑第 0 个。

```rust
struct VkMemoryAllocateInfo
```
成员：`sType`, `pNext`, `allocationSize`, `memoryTypeIndex`
✅️完成 · 显存分配参数（`VkMemoryAllocateInfo`，32 字节）。

```rust
struct VkMemoryType
```
成员：`propertyFlags`, `heapIndex`
✅️完成 · 一种内存类型的属性与所属堆（`VkMemoryType`，8 字节）。

```rust
struct VkMemoryHeap
```
成员：`size`, `flags`
✅️完成 · 一个显存堆（`VkMemoryHeap`，16 字节）。

```rust
struct VkPhysicalDeviceMemoryProperties
```
成员：`memoryTypeCount`, `memoryTypes`, `memoryHeapCount`, `memoryHeaps`
✅️完成 · 物理设备的内存类型表与堆表（`VkPhysicalDeviceMemoryProperties`，520 字节）。  两个数组是**定长**的（32 / 16），`*_count` 说明其中前几项有效。整块交给 `vkGetPhysicalDeviceMemoryProperties` 填，不要只给 `count` 的大小——驱动写的是整块。

```rust
VkPhysicalDeviceMemoryProperties::zeroed() -> Self
```
✅️完成

```rust
VkPhysicalDeviceMemoryProperties::types(&self) -> &[VkMemoryType]
```
✅️完成

```rust
VkPhysicalDeviceMemoryProperties::heaps(&self) -> &[VkMemoryHeap]
```
✅️完成

```rust
struct VkMappedMemoryRange
```
成员：`sType`, `pNext`, `memory`, `offset`, `size`
✅️完成 · 一段已映射显存的刷新/失效描述（`VkMappedMemoryRange`，40 字节）。  四十而不是三十二：`sType` 后要补 4 字节才能对齐 `pNext`，`memory` 之后又跟两个 `u64`。 这个数写错会让驱动把 `size` 读成 `offset` 的高半字，表现是「刷新了，但读到旧值」。

```rust
const VK_SHADER_STAGE_COMPUTE_BIT: i32 = 0x0000_0020
```
✅️完成 · 着色器阶段位（`VkShaderStageFlagBits`）。计算阶段是 `0x20`，不是顶点/片元的相邻位。

```rust
const VK_PIPELINE_BIND_POINT_COMPUTE: i32 = 1
```
✅️完成 · 管线绑定点（`VkPipelineBindPoint`）：`vkCmdBindPipeline` / `vkCmdBindDescriptorSets` 的第二个参数。

```rust
const VK_DESCRIPTOR_TYPE_SAMPLER: i32 = 0
```
✅️完成 · 描述符类型（`VkDescriptorType`）。本仓一端口径只用前七种，后三种（texel / dynamic）显式保留编号。

```rust
const VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER: i32 = 1
```
✅️完成

```rust
const VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE: i32 = 2
```
✅️完成

```rust
const VK_DESCRIPTOR_TYPE_STORAGE_IMAGE: i32 = 3
```
✅️完成

```rust
const VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER: i32 = 6
```
✅️完成

```rust
const VK_DESCRIPTOR_TYPE_STORAGE_BUFFER: i32 = 7
```
✅️完成

```rust
const VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT: u32 = 0x0000_0001
```
✅️完成 · 描述符池的 `FREE_DESCRIPTOR_SET`：允许单独释放集，不整池重建。

```rust
const VK_ACCESS_SHADER_READ_BIT: u32 = 0x0000_0020
```
✅️完成 · 访问掩码（`VkAccessFlagBits`）里计算通路用到的几位。

```rust
const VK_ACCESS_SHADER_WRITE_BIT: u32 = 0x0000_0040
```
✅️完成

```rust
const VK_ACCESS_HOST_READ_BIT: u32 = 0x0000_0200
```
✅️完成

```rust
const VK_ACCESS_HOST_WRITE_BIT: u32 = 0x0000_0400
```
✅️完成

```rust
const VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT: u32 = 0x0000_0800
```
✅️完成 · 管线阶段（`VkPipelineStageFlagBits`）。`HOST_BIT` 用于「CPU 要读」的那一端。

```rust
const VK_PIPELINE_STAGE_HOST_BIT: u32 = 0x0000_4000
```
✅️完成

```rust
const VK_PIPELINE_STAGE_ALL_COMMANDS_BIT: u32 = 0x0001_0000
```
✅️完成 · `ALL_COMMANDS`：拷贝前不必精确到「哪一类传输」，CPU→GPU 的小拷贝用它最不容易错。

```rust
const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO: i32 = 32
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO: i32 = 33
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO: i32 = 34
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET: i32 = 35
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO: i32 = 29
```
✅️完成

```rust
const VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER: i32 = 44
```
✅️完成

```rust
struct VkDescriptorSetLayoutBinding
```
成员：`binding`, `descriptorType`, `descriptorCount`, `stageFlags`, `pImmutableSamplers`
✅️完成 · 描述符布局里的一条绑定（`VkDescriptorSetLayoutBinding`，24 字节）。

```rust
VkDescriptorSetLayoutBinding::compute(binding: u32, descriptorType: i32, descriptorCount: u32) -> Self
```
✅️完成

```rust
struct VkDescriptorSetLayoutCreateInfo
```
成员：`sType`, `pNext`, `flags`, `bindingCount`, `pBindings`
✅️完成 · 描述符布局创建参数（`VkDescriptorSetLayoutCreateInfo`，32 字节）。

```rust
struct VkDescriptorPoolSize
```
成员：`descriptorType`, `descriptorCount`
✅️完成 · 池里每种描述符各要几个（`VkDescriptorPoolSize`，8 字节）。

```rust
struct VkDescriptorPoolCreateInfo
```
成员：`sType`, `pNext`, `flags`, `maxSets`, `poolSizeCount`, `pPoolSizes`
✅️完成 · 描述符池创建参数（`VkDescriptorPoolCreateInfo`，40 字节）。

```rust
struct VkDescriptorSetAllocateInfo
```
成员：`sType`, `pNext`, `descriptorPool`, `descriptorSetCount`, `pSetLayouts`
✅️完成 · 分配描述符集（`VkDescriptorSetAllocateInfo`，40 字节）。

```rust
struct VkDescriptorBufferInfo
```
成员：`buffer`, `offset`, `range`
✅️完成 · 一个缓冲绑到描述符上时的区间（`VkDescriptorBufferInfo`，24 字节）。

```rust
struct VkWriteDescriptorSet
```
成员：`sType`, `pNext`, `dstSet`, `dstBinding`, `dstArrayElement`, `descriptorCount`, `descriptorType`, `pImageInfo`, `pBufferInfo`, `pTexelBufferView`
✅️完成 · 更新描述符集（`VkWriteDescriptorSet`，64 字节）。

```rust
struct VkComputePipelineCreateInfo
```
成员：`sType`, `pNext`, `flags`, `stage`, `layout`, `basePipelineHandle`, `basePipelineIndex`
✅️完成 · 计算管线创建参数（`VkComputePipelineCreateInfo`，96 字节）。

```rust
struct VkBufferCopy
```
成员：`srcOffset`, `dstOffset`, `size`
✅️完成 · 缓冲到缓冲的拷贝区间（`VkBufferCopy`，24 字节）。三个字段都是**字节**。

```rust
struct VkImageSubresourceLayers
```
成员：`aspectMask`, `mipLevel`, `baseArrayLayer`, `layer_count`
✅️完成 · 图像的一块子资源（`VkImageSubresourceLayers`，16 字节）。

```rust
struct VkOffset3D
```
成员：`x`, `y`, `z`
✅️完成 · 三维偏移（`VkOffset3D`，12 字节）。

```rust
struct VkBufferImageCopy
```
成员：`bufferOffset`, `bufferRowLength`, `bufferImageHeight`, `imageSubresource`, `imageOffset`, `imageExtent`
✅️完成 · 图像 ↔ 缓冲的一块拷贝区域（`VkBufferImageCopy`，56 字节）。  `buffer_row_length` / `buffer_image_height` 传 0 表示「按 `image_extent` 紧排」—— 传成别的数（比如交换链总宽）会让读回的行跨距与预期不符，画面看着像被斜切。

```rust
struct VkBufferMemoryBarrier
```
成员：`sType`, `pNext`, `srcAccessMask`, `dstAccessMask`, `srcQueueFamilyIndex`, `dstQueueFamilyIndex`, `buffer`, `offset`, `size`
✅️完成 · 缓冲的内存屏障（`VkBufferMemoryBarrier`，56 字节）。  与 `VkImageMemoryBarrier` 的关键差别：这里**没有 old/new layout**， 缓冲没有布局概念；`offset` + `size` 指定受影响区间，`VK_WHOLE_SIZE` 表示整段。

```rust
struct DeviceFns
```
成员：`createCommandPool`, `destroyCommandPool`, `allocateCommandBuffers`, `freeCommandBuffers`, `beginCommandBuffer`, `endCommandBuffer`, `cmdPipelineBarrier`, `cmdClearColorImage`, `createSemaphore`, `destroySemaphore`, `createFence`, `destroyFence`, `queueSubmit`, `waitForFences`, `resetFences`, `deviceWaitIdle`, `acquireNextImage`, `queuePresent`, `createImageView`, `destroyImageView`, `createSampler`, `destroySampler`, `createImage`, `destroyImage`, `getImageMemoryRequirements`, `bindImageMemory`, `createRenderPass`, `destroyRenderPass`, `createFramebuffer`, `destroyFramebuffer`, `createShaderModule`, `destroyShaderModule`, `createPipelineLayout`, `destroyPipelineLayout`, `createPipelineCache`, `destroyPipelineCache`, `getPipelineCacheData`, `mergePipelineCaches`, `createGraphicsPipelines`, `destroyPipeline`, `cmdBeginRenderPass`, `cmdEndRenderPass`, `cmdBindPipeline`, `cmdDraw`, `cmdBindVertexBuffers`, `cmdBindIndexBuffer`, `cmdDrawIndexed`, `cmdDrawIndexedIndirect`, `cmdPushConstants`, `cmdSetViewport`, `cmdSetScissor`, `cmdClearAttachments`, `createBuffer`, `destroyBuffer`, `getBufferMemoryRequirements`, `allocateMemory`, `freeMemory`, `bindBufferMemory`, `mapMemory`, `unmapMemory`, `flushMappedMemoryRanges`, `invalidateMappedMemoryRanges`, `createDescriptorSetLayout`, `destroyDescriptorSetLayout`, `createDescriptorPool`, `destroyDescriptorPool`, `allocateDescriptorSets`, `freeDescriptorSets`, `updateDescriptorSets`, `cmdBindDescriptorSets`, `createComputePipelines`, `cmdDispatch`, `cmdCopyBuffer`, `cmdCopyImageToBuffer`, `cmdCopyBufferToImage`
✅️完成 · M3 的设备级入口（同样经 `vkGetInstanceProcAddr` 取）。

```rust
DeviceFns::load( instance: VkInstance, gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void, ) -> Result<Self, &'static str>
```
✅️完成

```rust
struct VulkanFns
```
成员：`createInstance`, `destroyInstance`, `enumeratePhysicalDevices`, `getPhysicalDeviceProperties`, `getQueueFamilyProperties`, `enumerateDeviceExtensionProperties`, `getPhysicalDeviceMemoryProperties`, `createDevice`, `getDeviceQueue`, `destroyDevice`, `getInstanceProcAddr`
✅️完成 · 本轮用到的 Vulkan 入口表。  装 9 个：约定的 7 个 + `vkGetPhysicalDeviceQueueFamilyProperties`（族号不猜 0） + `vkGetInstanceProcAddr`（**扩展入口必须经它取**，`ffi/mod.rs` 已写这条： 部分驱动不从库里导出 `vkCreateWin32SurfaceKHR`，直接 `dlsym` 会拿到空指针）。

```rust
struct SurfaceFns
```
成员：`createWin32Surface`, `destroySurface`, `getPhysicalDeviceSurfaceCapabilities`, `getPhysicalDeviceSurfaceFormats`, `getPhysicalDeviceSurfacePresentModes`
✅️完成 · surface 相关的三个扩展入口（P2 用）。  由 [`SurfaceFns::load`] 经 `vkGetInstanceProcAddr` 逐个取名，不从库里直接取。

```rust
SurfaceFns::load( instance: VkInstance, gpa: unsafe extern "system" fn(VkInstance, *const std::ffi::c_char) -> *const c_void, ) -> Result<Self, &'static str>
```
✅️完成

```rust
VulkanFns::load(library: &Library) -> Result<Self, &'static str>
```
✅️完成

## `l1_geom23_gpu::gles::bloom`

文件：`src/gles/bloom.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct BloomCfg
```
成员：`strength`, `radius`
✅️完成 · 光晕参数：一帧一份，调用方（案例 / 视口）给，链内部不派生。

```rust
struct BloomChain
```
✅️完成 · 光晕链：三支程序 + 三张目标（两张半分辨率 ping-pong + 一张全尺寸合成目的）。

```rust
BloomChain::build(gl: &Gl, gl3: &ffi::Gl3, w: u32, h: u32, cfg: BloomCfg) -> io::Result<Self>
```
✅️完成

```rust
BloomChain::fits(&self, w: u32, h: u32) -> bool
```
✅️完成

```rust
BloomChain::outFbo(&self) -> ffi::GlUint
```
✅️完成

```rust
BloomChain::setCfg(&mut self, cfg: BloomCfg)
```
✅️完成

```rust
BloomChain::cfg(&self) -> BloomCfg
```
✅️完成

```rust
BloomChain::run(&self, gl: &Gl, gl3: &ffi::Gl3, src: ffi::GlUint) -> io::Result<()>
```
✅️完成

```rust
BloomChain::destroy(self, gl3: &ffi::Gl3)
```
✅️完成

## `l1_geom23_gpu::gles::compute`

文件：`src/gles/compute.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 2 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct KernelEs3<'a>
```
成员：`name`, `fragment`
✅️完成 · 一个 ES 3.0 内核：只是片元着色器源码 + 给人看的名字。  约定（写内核的人要守）： 1. `#version 300 es`，`precision highp float`； 2. 输入统一从 `uniform sampler2D u_src` 取，用 `texelFetch`（不要 `texture`：那会带过滤）； 3. 输出写进 `out vec4 frag_color`，**只用 `.r` 通道**（其余通道本实现不回收）。

```rust
struct Es3Compute
```
✅️完成 · 是什么：一块可派发的 ES 3.0 计算目标——两张 `R32F` 纹理 + 一个 FBO + 一支全屏三角形程序。 用在哪：`GlesPresenter::compute` 持有；`run` 一次 = 上传输入 → 画一遍 → 读回输出。

```rust
Es3Compute::new( gl: &Gl, gl3: &Gl3, extensions: &[String], width: u32, height: u32, kernel: &KernelEs3<'_>, ) -> io::Result<Self>
```
✅️完成

```rust
Es3Compute::extent(&self) -> (u32, u32)
```
✅️完成

```rust
Es3Compute::run(&mut self, input: &[f32], scale: f32, bias: f32) -> io::Result<Vec<f32>>
```
✅️完成

```rust
Es3Compute::upload(&self, input: &[f32]) -> io::Result<()>
```
✅️完成

```rust
Es3Compute::destroy(&mut self)
```
✅️完成

## `l1_geom23_gpu::gles::ffi`

文件：`src/gles/ffi.rs` · 共 107 条（✅️完成 107 / ❌️骨架 0；类型 16 / 函数 2 / 常量 89 / 再导出 0）

```rust
type EglDisplay = *mut c_void
```
✅️完成 · EGL 显示连接（`EGLDisplay`）。

```rust
type EglSurface = *mut c_void
```
✅️完成 · EGL 绘制表面（`EGLSurface`）。

```rust
type EglContext = *mut c_void
```
✅️完成 · EGL 上下文（`EGLContext`）。

```rust
type EglConfig = *mut c_void
```
✅️完成 · EGL 帧缓冲配置（`EGLConfig`）。

```rust
type EglBoolean = u32
```
✅️完成 · `EGL_TRUE` / `EGL_FALSE` 的载体类型（`EGLBoolean`）。

```rust
type EglInt = i32
```
✅️完成 · EGL 整型（`EGLint`）。

```rust
type GlEnum = u32
```
✅️完成 · GL 枚举（`GLenum`）。

```rust
type GlUint = u32
```
✅️完成 · GL 对象名（`GLuint`）。

```rust
type GlInt = i32
```
✅️完成 · GL 整型（`GLint`）。

```rust
type GlSizei = i32
```
✅️完成 · GL 尺寸（`GLsizei`）。

```rust
type GlBitfield = u32
```
✅️完成 · GL 位掩码（`GLbitfield`）。

```rust
type GlFloat = f32
```
✅️完成 · GL 浮点（`GLfloat`）。

```rust
const EGL_DEFAULT_DISPLAY: EglDisplay = core::ptr::null_mut()
```
✅️完成 · 默认显示连接（`EGL_DEFAULT_DISPLAY`）。

```rust
const EGL_NO_HANDLE: *mut c_void = core::ptr::null_mut()
```
✅️完成 · 无上下文 / 无表面（`EGL_NO_CONTEXT`、`EGL_NO_SURFACE`）。

```rust
const EGL_OPENGL_ES_API: EglInt = 0x30A0
```
✅️完成 · `EGL_OPENGL_ES_API`。

```rust
const EGL_SURFACE_TYPE: EglInt = 0x3033
```
✅️完成 · `EGL_SURFACE_TYPE`。

```rust
const EGL_WINDOW_BIT: EglInt = 0x0004
```
✅️完成 · `EGL_WINDOW_BIT`。

```rust
const EGL_RENDERABLE_TYPE: EglInt = 0x3040
```
✅️完成 · `EGL_RENDERABLE_TYPE`。

```rust
const EGL_OPENGL_ES2_BIT: EglInt = 0x0004
```
✅️完成 · `EGL_OPENGL_ES2_BIT`。

```rust
const EGL_RED_SIZE: EglInt = 0x3024
```
✅️完成 · `EGL_RED_SIZE`。

```rust
const EGL_GREEN_SIZE: EglInt = 0x3023
```
✅️完成 · `EGL_GREEN_SIZE`。

```rust
const EGL_BLUE_SIZE: EglInt = 0x3022
```
✅️完成 · `EGL_BLUE_SIZE`。

```rust
const EGL_ALPHA_SIZE: EglInt = 0x3021
```
✅️完成 · `EGL_ALPHA_SIZE`。

```rust
const EGL_NONE: EglInt = 0x3038
```
✅️完成 · 属性列表结尾（`EGL_NONE`）。

```rust
const EGL_CONTEXT_CLIENT_VERSION: EglInt = 0x3098
```
✅️完成 · `EGL_CONTEXT_CLIENT_VERSION`。

```rust
const EGL_DEPTH_SIZE: EglInt = 0x3025
```
✅️完成 · `EGL_DEPTH_SIZE`：不要它，配置给的表面就没有深度位，`GL_DEPTH_TEST` 等于白开。

```rust
const EGL_OPENGL_ES3_BIT: EglInt = 0x0040
```
✅️完成 · `EGL_OPENGL_ES3_BIT`（ES 3.0 的可渲染类型位）。

```rust
const GL_COLOR_BUFFER_BIT: GlBitfield = 0x0000_4000
```
✅️完成 · `GL_COLOR_BUFFER_BIT`。

```rust
const GL_TRIANGLES: GlEnum = 0x0004
```
✅️完成 · `GL_TRIANGLES`。

```rust
const GL_TRIANGLE_STRIP: GlEnum = 0x0005
```
✅️完成 · `GL_TRIANGLE_STRIP`：天空那一层全屏四边形用它（4 个顶点一条带，比两个三角形省一半顶点）。

```rust
const GL_FLOAT: GlEnum = 0x1406
```
✅️完成 · `GL_FLOAT`。

```rust
const GL_ARRAY_BUFFER: GlEnum = 0x8892
```
✅️完成 · `GL_ARRAY_BUFFER`（ES2 允许客户端顶点数组，本仓库不建 VBO，仅留常量备查）。

```rust
const GL_VERTEX_SHADER: GlEnum = 0x8B31
```
✅️完成 · `GL_VERTEX_SHADER`。

```rust
const GL_FRAGMENT_SHADER: GlEnum = 0x8B30
```
✅️完成 · `GL_FRAGMENT_SHADER`。

```rust
const GL_COMPILE_STATUS: GlEnum = 0x8B81
```
✅️完成 · `GL_COMPILE_STATUS`。

```rust
const GL_LINK_STATUS: GlEnum = 0x8B82
```
✅️完成 · `GL_LINK_STATUS`。

```rust
const VERTEX_GLSL: &str = "attribute vec2 a_pos;\nvoid main() {\n gl_Position = vec4(a_pos, 0.0, 1.0);\n}\n"
```
✅️完成 · 顶点着色器：三顶点直接进裁剪空间（GLSL ES 1.00）。

```rust
const FRAGMENT_GLSL: &str = "precision mediump float;\nvoid main() {\n gl_FragColor = vec4(1.0, 0.45, 0.1, 1.0);\n}\n"
```
✅️完成 · 片元着色器：固定橙色，与 Vulkan 通路同色。

```rust
const TRIANGLE_NDC: [[f32; 2]; 3] = [[-0.7, -0.6], [0.7, -0.6], [0.0, 0.8]]
```
✅️完成 · 三角形三顶点（NDC，`x` 右 `y` 上；顶点在屏幕外也能画出屏幕内的部分）。

```rust
const GL_ELEMENT_ARRAY_BUFFER: GlEnum = 0x8893
```
✅️完成 · `GL_ELEMENT_ARRAY_BUFFER`（IBO 绑定目标）。

```rust
const GL_STATIC_DRAW: GlEnum = 0x88E4
```
✅️完成 · `GL_STATIC_DRAW`：VBO/IBO 一次性上传、驱动常驻的用法。

```rust
const GL_DYNAMIC_DRAW: GlEnum = 0x88E8
```
✅️完成 · `GL_DYNAMIC_DRAW`：UBO 每帧/每实例 `glBufferSubData` 覆盖、驱动提示可反复改写的用法。

```rust
const GL_UNIFORM_BUFFER: GlEnum = 0x8A11
```
✅️完成 · `GL_UNIFORM_BUFFER`：uniform block 的缓冲绑定目标（ES 3.0 核心）。

```rust
const GL_RENDERBUFFER: GlEnum = 0x8D41
```
✅️完成 · `GL_RENDERBUFFER`：FBO 深度附件的存储目标。

```rust
const GL_DEPTH_ATTACHMENT: GlEnum = 0x8D00
```
✅️完成 · `GL_DEPTH_ATTACHMENT`：FBO 的深度附件点。

```rust
const GL_DEPTH_COMPONENT24: GlEnum = 0x81A6
```
✅️完成 · `GL_DEPTH_COMPONENT24`：ES 3.0 核心的 24 位深度格式（与 EGL 配置的 24 位深度同口径）。

```rust
const GL_RGBA8: GlEnum = 0x8058
```
✅️完成 · `GL_RGBA8`：FBO 颜色附件的内部格式（8 位 RGBA，读回与默认帧缓冲同格式）。

```rust
const GL_UNSIGNED_INT: GlEnum = 0x1405
```
✅️完成 · `GL_UNSIGNED_INT`（下标类型；`u32` 是 ES 3.0 核心，ES 2.0 需 `OES_element_index_uint`）。

```rust
const GL_UNSIGNED_SHORT: GlEnum = 0x1403
```
✅️完成 · `GL_UNSIGNED_SHORT`。

```rust
const GL_UNSIGNED_BYTE: GlEnum = 0x1401
```
✅️完成 · `GL_UNSIGNED_BYTE`（`glReadPixels` 的像素类型）。

```rust
const GL_DEPTH_TEST: GlEnum = 0x0B71
```
✅️完成 · `GL_DEPTH_TEST`。

```rust
const GL_SCISSOR_TEST: GlEnum = 0x0C11
```
✅️完成 · `GL_SCISSOR_TEST`（裁剪盒：光追 GLES 片元内核按行带分批绘制，压单次提交时长）。

```rust
const GL_CULL_FACE: GlEnum = 0x0B44
```
✅️完成 · `GL_CULL_FACE`。

```rust
const GL_FRONT: GlEnum = 0x0404
```
✅️完成 · `GL_BACK` / `GL_FRONT`（`glCullFace` 的参数）。

```rust
const GL_BACK: GlEnum = 0x0405
```
✅️完成

```rust
const GL_CW: GlEnum = 0x0900
```
✅️完成 · `GL_CW` / `GL_CCW`（`glFrontFace` 的参数）。

```rust
const GL_CCW: GlEnum = 0x0901
```
✅️完成

```rust
const GL_DEPTH_BUFFER_BIT: GlBitfield = 0x0000_0100
```
✅️完成 · `GL_DEPTH_BUFFER_BIT`。

```rust
const GL_GEQUAL: GlEnum = 0x0206
```
✅️完成 · `GL_GEQUAL`（反向 Z：近 = 1、远 = 0，所以「更近」= 更大）。

```rust
const GL_BLEND: GlEnum = 0x0BE2
```
✅️完成 · `GL_BLEND` 与标准 alpha 混合因子（`glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA)`）。

```rust
const GL_SRC_ALPHA: GlEnum = 0x0302
```
✅️完成

```rust
const GL_ONE_MINUS_SRC_ALPHA: GlEnum = 0x0303
```
✅️完成

```rust
const SCENE_VERT_GLSL: &str = include_str!("../shader/scene_pbr_gles.vert")
```
✅️完成 · 场景顶点着色器（GLSL ES 3.00，两块 std140 uniform block）。  公式与 CPU 档逐项同式（`00_doc/00_必读/03_数据模型.md` §二十五）：Cook-Torrance， `f_d = (1-F_avg)(1-m)·diffuse_color/π`、`f_s = F·D·G/(4(n·l)(n·v))`， 唯一 Rust 实现在 `geom23_3d::brdf`，这里逐行复刻。 逐实例推送块在 binding 0（`InstanceBlock`），灯表在 binding 1（`LightBlock`）； `i_extra.yzw` 是眼睛位置（世界空间），`i_model[3]`/`i_nmat[3]` 把顶点与法线换到世界空间； `i_mvp` 已含模型/视图/投影（本档不做 Y 翻转），着色器里不再翻任何轴。

```rust
const SCENE_FRAG_GLSL: &str = include_str!("../shader/scene_pbr_gles.frag")
```
✅️完成 · 场景片元着色器：把顶点算好的**线性**颜色做 sRGB 编码后上屏。  deepseek发现问题-20161215：问题 2，旧版把线性值原样写进 8bit 附件（sRGB 当线性上屏， 画面整体偏暗）；解决方案：编码只在这一处做，与 CPU `Rgba::to_srgb8`、Vulkan `scene.frag` 的同一段分段函数逐项同式（插值仍留在线性空间）。

```rust
const BLOOM_VERT_GLSL: &str = "#version 300 es\n\ out highp vec2 v_uv
```
✅️完成 · 光晕链共用的顶点着色器（GLSL ES 3.00）：一个覆盖全屏的三角形，顶点由 `gl_VertexID` 造。  为什么不给 VBO：三个片元步骤都只画一次全屏，顶点数据恒为同一组三个点—— 为它建 VBO/VAO 是每帧一次多余的绑定，而 ES 3.00 有 `gl_VertexID`，造点不用缓冲。 为什么是三角形不是四边形：四边形要对角切两刀，公共边上的像素会被两次着色（ 对称采样下结果一样但白算一遍）；整屏三角形没有内部边。

```rust
const BLOOM_DOWN_GLSL: &str = "#version 300 es\n\ precision highp float
```
✅️完成 · 光晕第一步：**取种子 + 下采样到半分辨率**（一次 4 tap）。  种子只有自发光件（USD `emissiveColor`，`.a > 0.5`）——不再吃亮度阈值，避免亮面材质整场泛光。  为什么在降采样这一步就取种子：种子只在下采样后的图上用，先降采样再取要多存一张全尺寸种子。

```rust
const BLOOM_BLUR_GLSL: &str = "#version 300 es\n\ precision highp float
```
✅️完成 · 光晕第二步：**可分离高斯模糊**（同一支程序跑两趟，方向由 `u_dx/u_dy` 定）。  9 tap / σ=2.5 的定长核：份量写成编译期常数，省掉一遍动态权重表。 半径（`u_radius`，单位是**半分辨率像素**）只缩放步长——放到 4 倍以上时 tap 之间会露缝， 所以调用方按「全分辨率半径 / 2」给，不再往上加。

```rust
const BLOOM_COMP_GLSL: &str = "#version 300 es\n\ precision highp float
```
✅️完成 · 光晕第三步：**把光晕加性叠回原图**（`base + halo × strength`，截到 1）。  为什么不用混合状态叠：目标就是原图本身，用 `GL_ONE/GL_ONE` 混合要读改写同一张纹理 （同一附件既采样又混合在 GL 里是未定义行为）。这里显式采两张图写第三张，语义干净。

```rust
const SKY_VERT_GLSL: &str = "#version 100\n\ attribute vec2 a_pos
```
✅️完成 · 天空顶点着色器（GLSL ES 1.00）：不取样任何几何，四个角直接是 NDC。  为什么不用「整屏三角形 + `gl_VertexID`」：ES 1.00 没有 `gl_VertexID`， 要顶点位置只能给属性；客户端数组是本档已有的唯一通路（VBO 一条没接）。

```rust
const SKY_FRAG_GLSL: &str = "#version 100\nprecision mediump float;\n\ varying mediump vec2 v_ndc
```
✅️完成 · 天空片元着色器（GLSL ES 1.00）：与 Vulkan `sky.frag` / CPU `SkyGradient::color` 同式。  反向 Z：`u_inv_vp` 吃的是本档几何用的同一个 VP（近 = 1、远 = 0）， 所以「远点」取 `z = 0`、「近点」取 `z = 1`。

```rust
const GL_TEXTURE_2D: GlEnum = 0x0DE1
```
✅️完成 · `GL_TEXTURE_2D`。

```rust
const GL_TEXTURE0: GlEnum = 0x84C0
```
✅️完成 · `GL_TEXTURE0`。

```rust
const GL_TEXTURE_MIN_FILTER: GlEnum = 0x2801
```
✅️完成 · `GL_TEXTURE_MIN_FILTER` / `GL_TEXTURE_MAG_FILTER`。

```rust
const GL_TEXTURE_MAG_FILTER: GlEnum = 0x2800
```
✅️完成 · `GL_TEXTURE_MAG_FILTER`。

```rust
const GL_TEXTURE_WRAP_S: GlEnum = 0x2802
```
✅️完成 · `GL_TEXTURE_WRAP_S` / `GL_TEXTURE_WRAP_T`。

```rust
const GL_TEXTURE_WRAP_T: GlEnum = 0x2803
```
✅️完成 · `GL_TEXTURE_WRAP_T`。

```rust
const GL_NEAREST: GlInt = 0x2600
```
✅️完成 · `GL_NEAREST`。

```rust
const GL_LINEAR: GlInt = 0x2601
```
✅️完成 · `GL_LINEAR`（基色贴图的采样：`RGBA8` 在 ES 3.0 里可线性过滤）。

```rust
const GL_CLAMP_TO_EDGE: GlInt = 0x812F
```
✅️完成 · `GL_CLAMP_TO_EDGE`。

```rust
const GL_MIRRORED_REPEAT: GlInt = 0x8370
```
✅️完成 · `GL_MIRROR_REPEAT`（USD `mirror` 包裹模式）。

```rust
const GL_REPEAT: GlInt = 0x2901
```
✅️完成 · `GL_REPEAT`（USD 缺省 `repeat` 包裹模式）。

```rust
const GL_R32F: GlInt = 0x822E
```
✅️完成 · `GL_R32F`（单通道 32 位浮点纹理，ES 3.0 核心格式；可渲染需 `EXT_color_buffer_float`）。

```rust
const GL_RGBA32F: GlInt = 0x8814
```
✅️完成 · `GL_RGBA32F`（四通道 32 位浮点纹理，图像内核的输出格式；可渲染需 EXT_color_buffer_float）。

```rust
const GL_RGBA: GlEnum = 0x1908
```
✅️完成 · `GL_RGBA`（像素格式：四通道，与 GL_RGBA32F 配对）。

```rust
const GL_RED: GlEnum = 0x1903
```
✅️完成 · `GL_RED`。

```rust
const GL_FRAMEBUFFER: GlEnum = 0x8D40
```
✅️完成 · `GL_FRAMEBUFFER`。

```rust
const GL_READ_FRAMEBUFFER: GlEnum = 0x8CA8
```
✅️完成 · `GL_READ_FRAMEBUFFER`（blit 源）。

```rust
const GL_DRAW_FRAMEBUFFER: GlEnum = 0x8CA9
```
✅️完成 · `GL_DRAW_FRAMEBUFFER`（blit 目标）。

```rust
const GL_COLOR_ATTACHMENT0: GlEnum = 0x8CE0
```
✅️完成 · `GL_COLOR_ATTACHMENT0`。

```rust
const GL_FRAMEBUFFER_COMPLETE: GlEnum = 0x8CD5
```
✅️完成 · `GL_FRAMEBUFFER_COMPLETE`。

```rust
const GL_PACK_ALIGNMENT: GlEnum = 0x0D05
```
✅️完成 · `GL_PACK_ALIGNMENT`。

```rust
const GL_UNPACK_ALIGNMENT: GlEnum = 0x0CF5
```
✅️完成 · `GL_UNPACK_ALIGNMENT`（`texImage2D` / `texSubImage2D` 读客户端内存时的行对齐）。

```rust
const GL_MAX_TEXTURE_SIZE: GlEnum = 0x0D33
```
✅️完成 · `GL_MAX_TEXTURE_SIZE`。

```rust
const GL_NUM_EXTENSIONS: GlEnum = 0x821D
```
✅️完成 · `GL_NUM_EXTENSIONS`。

```rust
const GL_EXTENSIONS: GlEnum = 0x1F03
```
✅️完成 · `GL_EXTENSIONS`（ES 2.0 的取法；ES 3.0 起必须走 `glGetStringi`）。

```rust
const FULLSCREEN_VS: &str = "#version 300 es\nvoid main() {\n vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));\n gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);\n}\n"
```
✅️完成 · 顶点着色器（ES 3.00）：靠 `gl_VertexID` 出一个覆盖全屏的三角形，不需要顶点属性与 VBO。

```rust
const GRADIENT_FS: &str = …
```
✅️完成 · 渐变内核的片元着色器（ES 3.00）：`dst = src * u_scale + u_bias`，与 Vulkan 内核同一语义。

```rust
type PfnGetProcAddress = unsafe extern "system" fn(name: *const c_char) -> *mut c_void
```
✅️完成 · `eglGetProcAddress`：GLES 入口的第二个来源（ANGLE 也直接从 `libGLESv2` 导出）。

```rust
const GL_NO_ERROR: GlEnum = 0
```
✅️完成 · `GL_NO_ERROR`。

```rust
const GL_VENDOR: GlEnum = 0x1F00
```
✅️完成 · `GL_VENDOR`。

```rust
const GL_RENDERER: GlEnum = 0x1F01
```
✅️完成 · `GL_RENDERER`。

```rust
const GL_VERSION: GlEnum = 0x1F02
```
✅️完成 · `GL_VERSION`。

```rust
struct Egl
```
成员：`getDisplay`, `initialize`, `bindApi`, `chooseConfig`, `createWindowSurface`, `createContext`, `makeCurrent`, `swapBuffers`, `destroySurface`, `destroyContext`, `terminate`, `getError`, `getProcAddress`
✅️完成 · EGL 入口表。

```rust
struct Gl
```
成员：`viewport`, `clearColor`, `clear`, `createShader`, `shaderSource`, `compileShader`, `getShaderiv`, `getShaderInfoLog`, `createProgram`, `attachShader`, `linkProgram`, `getProgramiv`, `useProgram`, `getAttribLocation`, `enableVertexAttribArray`, `vertexAttribPointer`, `drawArrays`, `drawElements`, `enable`, `disable`, `blendFunc`, `depthFunc`, `cullFace`, `frontFace`, `clearDepthf`, `uniformMatrix4fv`, `uniform4fv`, `uniform3fv`, `getUniformLocation`, `finish`, `getError`, `getString`, `genBuffers`, `deleteBuffers`, `bindBuffer`, `bufferData`
✅️完成 · GLES 2.0 入口表。  可 `Copy`：字段全是函数指针，复制一份与借用同一份等价（`gles::compute` 就是这么拿的）。

```rust
take<T: Copy>(lib: &crate::dynamic_lib::Library, name: &str) -> std::io::Result<T>
```
✅️完成

```rust
struct Gl3
```
成员：`genTextures`, `deleteTextures`, `bindTexture`, `activeTexture`, `texImage2d`, `texSubImage2d`, `texParameteri`, `genFramebuffers`, `deleteFramebuffers`, `bindFramebuffer`, `framebufferTexture2d`, `checkFramebufferStatus`, `getUniformLocation`, `scissor`, `uniform1i`, `uniform1f`, `pixelStorei`, `readPixels`, `getIntegerv`, `getStringi`, `deleteProgram`, `deleteShader`, `bufferSubData`, `bindBufferBase`, `getUniformBlockIndex`, `uniformBlockBinding`, `genRenderbuffers`, `deleteRenderbuffers`, `bindRenderbuffer`, `renderbufferStorage`, `framebufferRenderbuffer`, `blitFramebuffer`
✅️完成 · ES 3.0 入口表：纹理 / FBO / 读回 / uniform。  只在上下文版本 ≥ 3.0 时由 [`take3`] 建出来；建不出来就说明本机 GLES 库没有这套入口 （典型是只发 ES 2.0 的老驱动），此时计算通路如实报不可用，不静默补齐。

```rust
take3<T: Copy>( lib: &crate::dynamic_lib::Library, getProc: PfnGetProcAddress, name: &str, ) -> std::io::Result<T>
```
✅️完成

## `l1_geom23_gpu::gles::image`

文件：`src/gles/image.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 2 / 函数 8 / 常量 1 / 再导出 0）

```rust
const PARAMS_TEX_W: u32 = 1024
```
✅️完成 · 参数表纹理的宽度（texel）：一维参数表按每行 [`PARAMS_TEX_W`] 个 texel 折成 2D 纹理。  为什么要折：光追参数表约 242 万 f32（9.7 MB），单行宽度早超 `GL_MAX_TEXTURE_SIZE`（常见 16384）； 内核读第 i 个参数统一写 `texelFetch(u_params, ivec2(i % 1024, i / 1024), 0).r`。

```rust
struct ImageKernelEs3<'a>
```
成员：`name`, `fragment`, `extraTables`
✅️完成 · 6. 像素坐标 `ivec2(gl_FragCoord.xy)` 即输出 texel（第 0 行 = 读回的第 0 行）。

```rust
struct Es3ImageKernel
```
✅️完成 · 一块可派发的 ES 3.0 图像目标：参数表纹理 + RGBA32F 输出纹理 + FBO + 全屏三角形程序。

```rust
Es3ImageKernel::new( gl: &Gl, gl3: &Gl3, extensions: &[String], width: u32, height: u32, kernel: &ImageKernelEs3<'_>, ) -> io::Result<Self>
```
✅️完成

```rust
Es3ImageKernel::setExtra(&mut self, idx: usize, data: &[f32]) -> io::Result<()>
```
✅️完成

```rust
Es3ImageKernel::resize(&mut self, width: u32, height: u32) -> io::Result<()>
```
✅️完成

```rust
Es3ImageKernel::extent(&self) -> (u32, u32)
```
✅️完成

```rust
Es3ImageKernel::run(&mut self, params: &[f32]) -> io::Result<Vec<f32>>
```
✅️完成

```rust
Es3ImageKernel::runPrefix(&mut self, prefix: &[f32], fullLen: usize) -> io::Result<Vec<f32>>
```
✅️完成

```rust
Es3ImageKernel::destroy(&mut self)
```
✅️完成

```rust
glslBody(source: &str) -> &str
```
✅️完成

## `l1_geom23_gpu::gles`

文件：`src/gles/mod.rs` · 共 46 条（✅️完成 46 / ❌️骨架 0；类型 3 / 函数 41 / 常量 1 / 再导出 1）

```rust
pub use bloom::{BloomCfg, BloomChain};
```
✅️完成

```rust
const ANGLE_DIR_ENV: &str = "GEOM23_ANGLE_DIR"
```
✅️完成 · 环境变量：直接指定 ANGLE 目录（含 `libEGL.dll` 与 `libGLESv2.dll`）。

```rust
enum RuntimeSource
```
成员：`Shipped`, `Borrowed`, `EnvDir`
✅️完成 · 是从别处借来的运行库（浏览器自带），还是就在本程序目录。

```rust
ready() -> bool
```
✅️完成 · 是什么：本机 GLES 档能不能真的出图。 参数：无。 返回：能定位并加载 ANGLE（两份库齐、`eglGetDisplay` 可用）给 `true`。 用在哪：三档可用性的 `gles` 位。

```rust
runtimeLocation() -> Option<(PathBuf, RuntimeSource)>
```
✅️完成 · 运行库所在目录与来源（诊断与面板提示用）。

```rust
boostCurrentThread()
```
✅️完成 · 是什么：把**当前线程**的调度优先级提一档（Windows 下 `ABOVE_NORMAL`，别的平台空操作）。 参数：无。 返回：无。 用在哪：后台编 GLES 内核的那条线程开头。  为什么要提：那一段是 ANGLE 的单线程昂价翻译（1.39 万行、十几处 `while (true)`）， 而同一时间主线程正拿满核跑 CPU 兜底的路径追踪。不提一档，实测同一份内核的编完时间 在 61 秒到 171 秒以上之间飘；提一档让这条线程先拿到时间片，等待才回到一分钟量级。

```rust
struct GlesPresenter
```
✅️完成 · GLES 上屏器：一个窗口表面 + 一个 GLES 2.0 上下文 + 一支三角形管线。

```rust
enum ComputePath
```
成员：`Unavailable`, `EmulatedEs30`
✅️完成 · 本机 GLES 档能跑哪一种计算。  命名口径：**没有 `Native` 这一档**——ES 3.1 的 `glDispatchCompute` 本仓库还没实现， 所以即便设备报 3.1 也走模拟，不拿未实现的路径冒充原生 dispatch。

```rust
ComputePath::label(self) -> &'static str
```
✅️完成

```rust
GlesPresenter::forOffscreen(width: u32, height: u32) -> io::Result<Self>
```
✅️完成 · 是什么：在一扇**隐藏宿主窗口**上建 EGL 表面与 GLES 上下文（不吃主窗口）。 参数：`width` / `height` 宿主窗口尺寸（与主窗口客户区同量级即可）。 返回：可跑图像内核的 presenter；宿主窗口或上下文建不起来给 `io::Error`。 用在哪：`geom23_viewport::render::viewport::GpuViewport` 的 GLES 档——GPU 算完的结果由 GDI 贴主窗口， EGL 表面绑主窗口就会把贴图挡掉一块，所以 GLES 一律建在宿主窗口上。

```rust
GlesPresenter::forWindow(hwnd: isize, width: u32, height: u32) -> io::Result<Self>
```
✅️完成 · 是什么：为窗口建 EGL 表面与 GLES 2.0 上下文，并编好三角形管线。 参数：`hwnd` 客户区窗口句柄；`width` / `height` 客户区物理像素。 返回：可上屏的 presenter；运行库缺失、配置无解或编译失败都返回 `io::Error`。 用在哪：`geom23_viewport::render::viewport::GpuViewport` 在 Vulkan 失败后按 `GpuGles` 档调用。

```rust
GlesPresenter::setSceneBlend(&mut self, on: bool)
```
✅️完成 · 场景绘制是否开标准 alpha 混合（缺省关）。光栅产品有半透明材质时打开； 内置视口保持关闭，避免旧路径里 alpha=光晕掩码被当成混合权重。

```rust
GlesPresenter::setBloom(&mut self, cfg: Option<BloomCfg>)
```
✅️完成 · 开 / 关自发光光晕（`None` = 关）。开着的帧在场景画完之后于显存里跑三步全屏后处理。  为什么按帧给而不在构造时定死：同一台视口既要在「看得见光晕」下出图，也要能一键对照 「没有光晕」的原样——开关进 env / 面板，渲染器只认这一次设置。

```rust
GlesPresenter::bloomCfg(&self) -> Option<BloomCfg>
```
✅️完成 · 当前光晕参数（`None` = 关）。

```rust
GlesPresenter::sceneFboExtent(&self) -> Option<(u32, u32)>
```
✅️完成 · 当前场景 FBO 尺寸；未建（ES2/尚未绘制）为 `None`。  与 [`Self::requested_extent`]、读回缓冲尺寸三者应一致，resize 后由测试/探针复核。

```rust
GlesPresenter::drawTriangle(&mut self, bg: [f32; 4]) -> io::Result<()>
```
✅️完成 · 是什么：清底色 + 画一块橙色三角形 + 上屏。 参数：`bg` 清屏色（RGBA，0–1）。 返回：`eglSwapBuffers` 成功给 `Ok(())`，失败给 `io::Error`（本帧不出图）。 用在哪：`geom23_viewport::render::viewport::GpuViewport::render` 的 GLES 分支。

```rust
GlesPresenter::setSky(&mut self, sky: Option<crate::scene::SkyPush>)
```
✅️完成 · 是什么：喂本帧的天空渐变（`None` = 不铺渐变，只清一色）。 参数：`sky` 与 Vulkan 档同一份 `SkyPush`（逆 VP + 两端色 + 暖调权重）。 用在哪：`geom23_viewport::render::viewport::GpuViewport` 每帧绘制前调一次。

```rust
GlesPresenter::setLights(&mut self, lights: Option<crate::scene::LightTable>)
```
✅️完成 · 是什么：喂本帧的灯表（`None` = 空表，只剩环境项）。 参数：`lights` 与 Vulkan 档同一份 [`crate::scene::LightTable`]（§29.3 唯一转换点产）。 用在哪：`geom23_viewport::render::viewport::GpuViewport` 每帧绘制前调一次，与 `set_sky` 同位。

```rust
GlesPresenter::lights(&self) -> Option<&crate::scene::LightTable>
```
✅️完成 · 是什么：本帧当前持有的灯表（诊断/读数用；`None` = 没设过）。

```rust
GlesPresenter::setTextures(&mut self, sources: &[crate::scene::TextureSource<'_>]) -> io::Result<()>
```
✅️完成 · 是什么：整表替换基色贴图表（表内 0 号恒为 1×1 白，`sources` 从 1 号起排）。 参数：`sources` 与 Vulkan 档同一份 [`crate::scene::TextureSource`]（线性 RGBA）。 返回：`Ok(())` 已落表；尺寸不自洽给 `io::Error`；场景程序没建起来给 `Unsupported`。 用在哪：`geom23_viewport::render::viewport::GpuViewport` 的 GLES 分支每帧在 `draw_scene*` 之前调一次—— 与 Vulkan 档 `Presenter::set_textures` 同一位置、同一份表。  为什么这里可以「每帧调」：`SceneProgram::set_textures` 先比表指纹， 整表没变就整段返回；真正贵的 `glTexImage2D` 只在换图那一帧发生。

```rust
GlesPresenter::drawScene( &mut self, bg: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], ) -> io::Result<()>
```
✅️完成 · 是什么：清底色 + 深度 + 按实例表画整份网格 + 上屏（GPU(GLES) 档的真场景）。 参数：`bg` 清屏色；`mesh` 合并网格；`instances` 实例表（空表 = 只清屏）。 返回：`Ok(())` 已上屏；场景程序没建起来给 `Unsupported`；`eglSwapBuffers` 失败给 `Other`。 用在哪：`geom23_viewport::render::viewport::GpuViewport::render` 的 GLES 分支。

```rust
GlesPresenter::drawSceneKeyed( &mut self, bg: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], meshKey: Option<u64>, ) -> io::Result<()>
```
✅️完成 · 是什么：同 [`Self::draw_scene`]，但把 render 侧的几何键透传下来。 参数：`mesh_key` 是 `render::gpu::geometry_key`（同源几何键）；`None` 退化为摊平切片身份。 用在哪：`geom23_viewport::render::viewport::GpuViewport` 的 GLES 提交点（与 Vulkan 的 `draw_scene_keyed` 同口径）。  为什么要有：键透传前 GLES 侧只能按「摊平切片的分配身份」判几何变没变， 摊平缓冲每次重摊都换地址 ⇒ 键恒定不变时仍会重灌 VBO/IBO（台账「几何键透传未接」）。

```rust
GlesPresenter::drawSceneCapture( &mut self, bg: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], out: &mut Vec<u8>, ) -> io::Result<()>
```
✅️完成 · 是什么：同 [`Self::draw_scene`]，但把这一帧的客户区像素读回 `out`（RGBA8，逐行紧排、首行是顶）。 参数：`out` 会被清空再填满 `宽 × 高 × 4` 字节。 返回：同 `draw_scene`；读回要求 ES 3.0 子集（`glReadPixels` 在 [`ffi::Gl3`]），没有给 `Unsupported`。 用在哪：`gpu_probe --stage gles-scene` 的「GPU 画面 vs CPU 预期」取证。  为什么要翻行：`glReadPixels` 第 0 行是**屏幕底边**，而 Vulkan 回读与 CPU 光栅都是顶行在前。 不翻就是上下颠倒的两张图在比差异。

```rust
GlesPresenter::drawSceneCaptureKeyed( &mut self, bg: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], meshKey: Option<u64>, out: &mut Vec<u8>, ) -> io::Result<()>
```
✅️完成 · 是什么：同 [`Self::draw_scene_capture`]，但把 render 侧的几何键透传下来。 参数：`mesh_key` 意义同 [`Self::draw_scene_keyed`]；`out` 会被清空再填满 `宽 × 高 × 4` 字节。 用在哪：`geom23_viewport::render::viewport::GpuViewport::draw_capture` 的 GLES 分支（读回帧也要共用同一个几何键）。

```rust
GlesPresenter::errorStages(&self) -> &[(&'static str, u32)]
```
✅️完成 · 是什么：本帧被 GL 拒绝的调用（调用名 + 错误码）。 参数：无。 返回：按发生顺序排列的列表；空表表示本帧没有 GL 错误。 用在哪：`gpu_probe --stage gles` 定位「清了屏但没出三角形」。

```rust
GlesPresenter::attributeIndex(&self) -> i32
```
✅️完成 · 是什么：`a_pos` 的属性槽位（`glGetAttribLocation` 的结果）。 参数：无。 返回：`>= 0` 为有效槽位。 用在哪：探针排查「属性槽位非法导致 `glEnableVertexAttribArray` 被拒」。

```rust
GlesPresenter::backendName(&self) -> &'static str
```
✅️完成 · 是什么：后端短名。 参数：无。 返回：固定 `"gles"`。 用在哪：面板与 `RenderOutcome` 的 `api` 段。

```rust
GlesPresenter::requestedExtent(&self) -> (u32, u32)
```
✅️完成 · 是什么：当前交换区尺寸。 参数：无。 返回：`(宽, 高)`，px。 用在哪：`geom23_viewport::render::viewport::GpuViewport` 比对窗口尺寸，变了才 `resize`。

```rust
GlesPresenter::glError(&self) -> u32
```
✅️完成 · 是什么：本帧之后 GL 里残留的错误码（`glGetError`）。 参数：无。 返回：`0` 表示无错；其余为 GL 错误枚举（例如 `0x502` = `GL_INVALID_OPERATION`）。 用在哪：`gpu_probe --stage gles` 定位「清了屏但没出三角形」这类问题。

```rust
GlesPresenter::implementation(&self) -> (String, String, String)
```
✅️完成 · 是什么：驱动自报的实现信息（`GL_VENDOR` / `GL_RENDERER` / `GL_VERSION`）。 参数：无。 返回：三段字符串，缺项给空串。 用在哪：探针打印「借的哪份 ANGLE、跑在什么后端上」。

```rust
GlesPresenter::resize(&mut self, width: u32, height: u32) -> io::Result<()>
```
✅️完成 · 是什么：改交换区尺寸。 参数：`width` / `height` 新的客户区物理像素。 返回：`eglMakeCurrent` 失败给 `Err`（旧实现吞掉失败仍返回 `Ok`，上层会以为 resize 成功）。 用在哪：窗口尺寸变化（`geom23_viewport::render::viewport::GpuViewport` 的 `capture`/`render`）。  尺寸变化的三处落点： 1. 隐藏宿主窗口用 `SetWindowPos` 跟着改——EGL 窗口表面绑定原生窗口， 不 resize 窗口、只设 viewport，放大后的画面会被旧后备缓冲裁掉； 2. `glViewport` 设成新尺寸； 3. 计算内核的 FBO/纹理按输出尺寸缓存（[`Self::image_kernel`] / [`Self::compute`] 的 extent 键），下次取内核发现尺寸变化会自动重建，这里不主动拆。  EGL 窗口表面不需要在 resize 时 `eglDestroySurface`/重建：表面随原生窗口尺寸走， 重建只在换窗口/换配置时才需要。

```rust
GlesPresenter::drainFrameCounters(&mut self) -> FrameCounters
```
✅️完成 · 取走本帧提交/上传计数并清零（与 Vulkan `drain_frame_counters` 同名同口径）。  用在哪：render GLES 提交点（当前该点仍内联写 0，见汇报「跨 crate 剩余」）； gpu crate 单测/探针可直接读真实 `uploads`/`uploaded_bytes`。

```rust
GlesPresenter::runtime(&self) -> (&Path, RuntimeSource)
```
✅️完成 · 是什么：运行库目录与来源（诊断打印）。 参数：无。 返回：`(目录, 来源)`。 用在哪：`tools/gpu_probe` 的 GLES 阶段打印「借的哪份库」。

```rust
GlesPresenter::esVersion(&self) -> (u32, u32)
```
✅️完成 · 是什么：实际的 GLES 版本。 参数：无。 返回：`(主, 次)`，例如 `(3, 0)`。 用在哪：探针打印、面板「这一档是什么」的说明。

```rust
GlesPresenter::caps(&self) -> crate::caps::Caps
```
✅️完成 · 是什么：按本档实测结果给出能力表。 参数：无。 返回：[`crate::caps::Caps`]——ES ≥ 3.1 记原生 compute，ES 3.0 + 浮点可渲染记模拟 compute。 用在哪：上层拿它做门禁（不要自己拼 `supports_compute`）。

```rust
GlesPresenter::tier(&self) -> crate::caps::Tier
```
✅️完成 · 台账 #7：按本机 GLES 实测能力选档（L0~L4）。  这是 `Caps::select_tier` 在真实 GLES 上下文上的生产入口；窗口档/探针 可据此报告当前能力阶梯。Vulkan 侧的物理设备 limits 探测尚未接入 （见 `device.rs` 与 `caps.rs` 的落地注释），故 Vulkan 档暂无对应方法。

```rust
GlesPresenter::sceneSubmitCounters(&self) -> scene::SceneSubmitCounters
```
✅️完成 · 台账 #8：最近一次场景绘制的逐实例 uniform/draw 调用计数。 场景程序尚未建立（首帧/驱动失败）时返回全 0。

```rust
GlesPresenter::es3Error(&self) -> Option<&str>
```
✅️完成 · 是什么：ES 3.0 上下文没建成的原因（拿到了 3.0 就是 `None`）。 参数：无。 返回：失败文案，例如「eglChooseConfig 没有可用配置（renderable=0x40）」。 用在哪：探针打印「为什么退到了 ES 2.0」——不猜，直接给 EGL 的原话。

```rust
GlesPresenter::extensions(&self) -> &[String]
```
✅️完成 · 是什么：扩展名列表（只读）。    /// 参数：无。 返回：上下文自报的扩展名。 用在哪：诊断打印「有没有 `EXT_color_buffer_float`」。

```rust
GlesPresenter::hasExtension(&self, name: &str) -> bool
```
✅️完成 · 是什么：有没有某条扩展（带不带 `GL_` 前缀都认）。 参数：`name` 扩展名。 返回：有给 `true`。 用在哪：[`Self::compute_path`]。

```rust
GlesPresenter::computePath(&self) -> ComputePath
```
✅️完成 · 是什么：这一档能跑哪种计算。 参数：无。 返回：[`ComputePath::EmulatedEs30`]（版本 ≥ 3.0 且浮点纹理可渲染）或 [`ComputePath::Unavailable`]。 用在哪：三个案例的后端选择行、探针的阶段打印。

```rust
GlesPresenter::compute(&mut self, width: u32, height: u32) -> io::Result<&mut compute::Es3Compute>
```
✅️完成 · 是什么：取（或首次建）ES 3.0 计算目标——`width × height` 个 texel 的浮点暂存。 参数：`width` / `height` 纹理尺寸（texel）；内核固定为「渐变」（`dst = src * scale + bias`）。 返回：可派发的 [`compute::Es3Compute`]；本档 `Unavailable` 或缺浮点渲染给 `io::Error`。 用在哪：`gpu_probe --stage gles-compute`；案例里「GPU 跑软光追」的批处理。

```rust
GlesPresenter::imageKernel( &mut self, width: u32, height: u32, kernel: &image::ImageKernelEs3<'_>, ) -> io::Result<&mut image::Es3ImageKernel>
```
✅️完成 · 是什么：取（或首次建）ES 3.0 的**图像内核**——参数表纹理进、RGBA32F 出。 参数：`width` / `height` 输出像素；`kernel` 内核（名字参与缓存键，换内核就重建）。 返回：可派发的 [`image::Es3ImageKernel`]；本档 `Unavailable` 或缺浮点渲染给 `io::Error`。 用在哪：`geom23_viewport::GpuViewport::compute_image` 的 GLES 半边（光追档）。

```rust
GlesPresenter::ensureCurrent(&mut self) -> io::Result<()>
```
✅️完成 · 是什么：保证本实例的上下文是**本线程当前**的上下文（不是才 `eglMakeCurrent`）。 参数：无。 返回：已当前（或刚绑成）给 `Ok(())`；`eglMakeCurrent` 失败给 `io::Error`。 用在哪：`image_kernel` 首次建内核、以及每帧派发前（`run_prefix` / `run`）。  为什么要有这一步：GLES 的上下文是**绑定在线程上**的，而本仓库同一线程里会先后 建/拆多个 presenter（切档、重建视口、测试里 CPU→GPU 交替）。拆掉一个 presenter 时 `destroy` 会把线程绑成「无上下文」，之后新的 presenter 就算建好了也不一定是 当前的——GL 调用会静默变成 `GL_INVALID_OPERATION` / `GL_MAX_TEXTURE_SIZE=0`。

```rust
GlesPresenter::releaseCurrent(&mut self)
```
✅️完成 · 是什么：把本实例的上下文从**当前线程**解绑（`eglMakeCurrent` 换成无表面无上下文）。 参数：无。 返回：无。 用在哪：后台线程编完内核要把它交回主线程之前（见 `geom23_viewport::GpuViewport::start_gles_warm`）。  为什么要有：EGL 的上下文绑在线程上，一个上下文同一时刻只能在一个线程里 current。 后台线程编完就解绑，主线程后面每帧派发时 `ensure_current` 会重新绑到自己身上—— 这条「用完就交还」的约定是 [`Self`] 能跨线程移交的前提。

```rust
GlesPresenter::destroy(&mut self)
```
✅️完成 · 是什么：释放上下文与表面（重复调用安全）。 参数：无。 返回：无。 用在哪：`Drop` 与案例切回 CPU 档。  **不调 `eglTerminate`**：`eglGetDisplay(EGL_DEFAULT_DISPLAY)` 全进程只有一个 display， 多个 presenter（主窗口 + 离屏宿主、或前后两代视口）共用它；先释放的那个一旦 `eglTerminate`，别人手里的上下文与表面就一起作废（表现为后续 GL 调用全返 `GL_INVALID_OPERATION`、`GL_MAX_TEXTURE_SIZE` 读回 0）。EGL 进程退出时自然会收， 这里只解绑 + 销毁本实例自己的 context / surface。

## `l1_geom23_gpu::gles::scene`

文件：`src/gles/scene.rs` · 共 28 条（✅️完成 28 / ❌️骨架 0；类型 5 / 函数 18 / 常量 5 / 再导出 0）

```rust
struct SceneSubmitCounters
```
成员：`uniformCalls`, `drawCalls`
✅️完成 · 逐实例提交的 GL 调用计数（台账 #8）。  UBO 路径（ES 3.00）：每个实例 1 次 `glBufferSubData` 覆盖实例块（binding 0）， 灯表每帧 1 次 `glBufferSubData` 整表覆盖（binding 1）；每实例 1 次 `glDrawElements`。 旧的逐实例 `glUniform*` 直传已由两块真 UBO 替代。

```rust
const UBO_SUBDATA_PER_INSTANCE: u64 = 1
```
✅️完成 · 每个实例写实例 UBO 的一次 `glBufferSubData`（替代旧路径 13 个逐实例 uniform 槽）。

```rust
const UBO_SUBDATA_PER_FRAME: u64 = 1
```
✅️完成 · 每帧灯表 UBO 一次 `glBufferSubData`（整表 [`LightTable::BYTE_SIZE`]）。

```rust
struct SkyProgram
```
✅️完成 · GLES 档的天空渐变程序。  是什么：一个独立的小程序 —— 全屏四边形 + 逐像素反解视线。 用在哪：`GlesPresenter::draw_scene_inner` 清屏之后、场景之前调 [`SkyProgram::draw`]。 为什么单独一个程序而不是塞进场景着色器：场景是逐顶点着色，天空必须逐像素 （只有像素才知道自己对应哪条视线），两者没法共用一条顶点着色路径。

```rust
SkyProgram::build(gl: &Gl) -> io::Result<Self>
```
✅️完成

```rust
SkyProgram::draw(&self, gl: &Gl, push: &crate::scene::SkyPush)
```
✅️完成

```rust
const DRAW_CALLS_PER_INSTANCE: u64 = 1
```
✅️完成 · 每个实例的 draw 次数（逐实例 `glDrawElements`）。

```rust
submitCalls(instances: usize) -> SceneSubmitCounters
```
✅️完成

```rust
const INSTANCE_BLOCK_BYTES: usize = 288
```
✅️完成 · 一个实例块在 UBO 里的字节数：`mat4`(64) + 13 个 `vec4`(各 16) = 272 B。  | 偏移 | 大小 | 字段 | | --- | --- | --- | | 0   | 64 | `mvp` mat4（模型/视图/投影） | | 64  | 16 | `light` vec4（`.x` = ior 源） | | 80  | 16 | `base` vec4（rgb 基色，`.a` 金属度） | | 96  | 16 | `params` vec4（`.x` 环境光，`.y` Dome 漫反射权重） | | 112 | 16 | `extra` vec4（`.x` 粗糙度，`yzw` 眼睛位置） | | 128 | 16 | `anim` vec4（t / 振幅 / 相位 / w） | | 144 | 16 | `model[0]` vec4 | | 160 | 16 | `model[1]` vec4 | | 176 | 16 | `model[2]` vec4（`.w` 平移；`nmat*.w` 借位放天顶色） | | 192 | 16 | `nmat[0]` vec4 | | 208 | 16 | `nmat[1]` vec4 | | 224 | 16 | `nmat[2]` vec4 | | 240 | 16 | `sky` vec4（rgb 地平色，`.a` 方向/双面/镜面三位编码） | | 256 | 16 | `spec` vec4（rgb = specularColor，`.a` 镜面工作流位） | | 272 | 16 | `emissive` vec4（rgb = `emissiveColor × emissiveStrength`，`.a` 有无发光 0/1） |

```rust
const LIGHT_UBO_BYTES: usize = LightTable::BYTE_SIZE
```
✅️完成 · 灯表 UBO 字节数（与 [`LightTable::BYTE_SIZE`] 同源；表头 16 B + 8 槽 × 80 B = 656 B）。

```rust
struct InstanceBlock
```
成员：`mvp`, `light`, `base`, `params`, `extra`, `anim`, `model`, `nmat`, `sky`, `spec`, `emissive`
✅️完成 · std140 实例块的 CPU 侧镜像（字段顺序与 GLSL `InstanceBlock` 一一对应）。

```rust
workflowFlag(p: &PushConstants) -> f32
```
✅️完成

```rust
InstanceBlock::fromPush(p: &PushConstants, specular_color: [f32; 3], workflow: f32, emissive: [f32; 4]) -> Self
```
✅️完成

```rust
InstanceBlock::writeLe(&self, out: &mut [u8])
```
✅️完成

```rust
packInstanceBlocks(instances: &[SceneInstance], out: &mut Vec<u8>)
```
✅️完成

```rust
enum GlesCall
```
成员：`GenVertexArrays`, `BindVertexArray`, `EnableVertexAttribArray`, `VertexAttribPointer`, `GenBuffers`, `GetUniformBlockIndex`, `UniformBlockBinding`, `BindBufferBase`, `BufferData`, `BufferSubData`, `DrawElements`
✅️完成 · UBO/VAO 改造涉及的 GL 调用（无 GL 上下文也能在单测里断言调用序列）。  FFI 入口（`glGenBuffers`/`glGetUniformBlockIndex`/`glUniformBlockBinding`/ `glBindBufferBase`/`glBufferSubData`）已在 `gles/ffi.rs` 声明，场景着色器是 GLSL ES 3.00 的两个 std140 uniform block；本枚举把调用序列钉成可测规格。

```rust
vaoSetupCalls() -> Vec<GlesCall>
```
✅️完成

```rust
uboSetupCalls() -> Vec<GlesCall>
```
✅️完成

```rust
uboFramePlan(instances: usize) -> (usize, Vec<GlesCall>)
```
✅️完成

```rust
struct SceneProgram
```
✅️完成 · 着色程序 + 两块真 UBO（实例块 binding 0、灯表 binding 1；ES 3.00 std140）。

```rust
SceneProgram::build(gl: &Gl, gl3: &ffi::Gl3) -> io::Result<Self>
```
✅️完成

```rust
SceneProgram::setTextures(&mut self, gl3: &ffi::Gl3, sources: &[TextureSource<'_>]) -> io::Result<()>
```
✅️完成

```rust
SceneProgram::draw( &mut self, gl: &Gl, gl3: &ffi::Gl3, mesh: &SceneMesh<'_>, instances: &[SceneInstance], lights: &LightTable, meshKey: Option<u64>, )
```
✅️完成

```rust
SceneProgram::takeGeometryUpload(&mut self) -> (u32, u64)
```
✅️完成

```rust
SceneProgram::submitCounters(&self) -> SceneSubmitCounters
```
✅️完成

```rust
SceneProgram::takeSubmitCounters(&mut self) -> SceneSubmitCounters
```
✅️完成

```rust
SceneProgram::plannedUboUploadBytes(&self) -> u64
```
✅️完成

```rust
SceneProgram::destroy(self, gl: &Gl, gl3: &ffi::Gl3)
```
✅️完成

## `l1_geom23_gpu::gpu_info`

文件：`src/gpu_info.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 3 / 函数 4 / 常量 1 / 再导出 0）

```rust
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1)
```
✅️完成 · 最短采样间隔：1 秒（与 V2 PDH 节流一致）。

```rust
struct GpuAdapter
```
成员：`name`, `vendorId`, `deviceId`, `driverVersion`, `driverVersionText`, `isDiscrete`
✅️完成 · 适配器静态信息。

```rust
struct GpuUsage
```
成员：`utilization`, `dedicatedUsedBytes`, `dedicatedTotalBytes`
✅️完成 · 一次 GPU 采样的原始数字。

```rust
struct GpuSampler
```
✅️完成 · GPU 采样器（当前为「取不到」的诚实空实现，接口与 V2 一致）。

```rust
GpuSampler::new() -> Self
```
✅️完成

```rust
GpuSampler::sample(&mut self) -> &GpuUsage
```
✅️完成

```rust
GpuSampler::usage(&self) -> &GpuUsage
```
✅️完成

```rust
GpuSampler::adapter(&self) -> &GpuAdapter
```
✅️完成

## `l1_geom23_gpu::headless`

文件：`src/headless.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct Headless
```
✅️完成 · 一块没有窗口的 Vulkan 设备。  为什么单独一个类型：`Presenter` 那条路必须先有窗口与交换链，而离线计算（把一张图 追出来、把一批数据算出来）根本不需要呈现。硬塞进 `Presenter` 会让「无窗口」变成 一堆 `Option`，而且案例里那块 CPU 软光栅的画布并不需要交换链。

```rust
Headless::open(appName: &str) -> Result<Self, GpuError>
```
✅️完成

```rust
Headless::device(&self) -> &Device
```
✅️完成

```rust
Headless::adapterName(&self) -> &str
```
✅️完成

```rust
Headless::destroy(self)
```
✅️完成

## `l1_geom23_gpu::info`

文件：`src/info.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 5 / 函数 12 / 常量 0 / 再导出 0）

```rust
struct GpuStatic
```
成员：`deviceName`, `driverVersion`, `driverVersionText`, `apiVersion`, `vendorId`, `deviceId`, `isDiscrete`
✅️完成 · 不随帧变化的信息。

```rust
struct HeapUsage
```
成员：`index`, `sizeBytes`, `usageBytes`, `budgetBytes`, `deviceLocal`
✅️完成 · 一个显存堆的用量。

```rust
HeapUsage::ratio(&self) -> Option<f32>
```
✅️完成

```rust
HeapUsage::isPressured(&self, threshold: f32) -> bool
```
✅️完成

```rust
struct GpuSample
```
成员：`heaps`, `totalBytes`, `usedBytes`, `utilization`, `allocatedByUs`
✅️完成 · 一次 GPU 采样。

```rust
GpuSample::usageRatio(&self) -> Option<f32>
```
✅️完成

```rust
GpuSample::ourRatio(&self) -> Option<f32>
```
✅️完成

```rust
GpuSample::tightestHeap(&self) -> Option<&HeapUsage>
```
✅️完成

```rust
trait GpuInfoProvider
```
✅️完成 · GPU 信息提供者。可以有多个实现（系统计数器 / Vulkan / 测试桩）。  三件事分开：`statics()` 取不随帧变化的描述、`sample()` 取**最近一次**快照（不等待、 不触发采集）、`request()`/`poll()` 走异步刷新。同步实现直接 `sample()` 即可， 异步实现（[`SystemGpuProvider`]）把采集放到后台线程。  判据：**渲染线程只能调 `sample()`/`poll()`，永远不能在帧内等一次采集。**

```rust
GpuInfoProvider::statics(&self) -> &GpuStatic
```
✅️完成

```rust
GpuInfoProvider::sample(&mut self) -> GpuSample
```
✅️完成 · 取最近一次快照。**必须立即返回**：宁可给上一帧的数字，也不许在这里阻塞。

```rust
GpuInfoProvider::request(&mut self) -> bool
```
✅️完成 · 请求后台立刻刷一次。`true` = 请求已派发（数据会在之后的 `poll()` 里出现）。  默认实现返回 `false`，表示「本实现没有后台采集，直接 `sample()` 就是最新的」。

```rust
GpuInfoProvider::poll(&mut self) -> Option<GpuSample>
```
✅️完成 · 取「自上次 `poll()` 之后」的新样本，没有新数据返回 `None`。  默认实现把每次 `sample()` 都当成新数据——同步实现本来就每次都是现采的。

```rust
struct SystemGpuProvider
```
✅️完成 · 走系统计数器（PDH / 注册表）的实现：不依赖 Vulkan，窗口一开就能显示数字。  这是 `gpu::instance` 落地前的过渡数据源，也是它落地后的兜底： Vulkan 拿不到利用率，系统计数器能。  采集在后台线程，渲染线程只读快照。构造时会**同步采一次**，所以首帧就有数字。

```rust
SystemGpuProvider::new() -> Self
```
✅️完成

```rust
SystemGpuProvider::withInterval(interval: Duration) -> Self
```
✅️完成

```rust
SystemGpuProvider::withOurBytesSource(interval: Duration, source: Arc<AtomicU64>) -> Self
```
✅️完成

## `l1_geom23_gpu::instance`

文件：`src/instance.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 6 / 常量 1 / 再导出 0）

```rust
const RUNTIME_CANDIDATES: &[&str] = &["vulkan-1.dll", "libvulkan.so.1", "libvulkan.so"]
```
✅️完成 · 运行时库的候选名：Windows 一种，Linux/鸿蒙两种命名都试。  排在最前的是本机实测存在的那一个（`C:\Windows\System32\vulkan-1.dll`）； 候选列表而不是单名，是因为「换台机器就要改代码」是不可接受的。

```rust
struct Instance
```
✅️完成 · Vulkan 实例。  持有句柄与入口表；**不持有**加载器库（见文件头约定）。

```rust
Instance::new(appName: &str) -> Result<Self, GpuError>
```
✅️完成

```rust
Instance::newWithCandidates(appName: &str, candidates: &[&str]) -> Result<Self, GpuError>
```
✅️完成

```rust
Instance::hasWin32Surface(&self) -> bool
```
✅️完成

```rust
Instance::handle(&self) -> VkInstance
```
✅️完成

```rust
Instance::destroy(self)
```
✅️完成

```rust
Instance::enumerateAdapters(&self) -> Result<Vec<Adapter>, GpuError>
```
✅️完成

## `l1_geom23_gpu::mem`

文件：`src/mem.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
alignUp(value: usize, align: usize) -> usize
```
✅️完成 · 是什么：GPU 内核自足的内存小工具——对齐与 POD 字节长度。 为什么不依赖 SDK：`geom23_contracts` / `geom23_math` 不承载这类实现工具， 按「一个名词一处定义」在本 crate 内只放这一份，供 allocator / buffer / texture 共用。 任意正数对齐（**不要求 2 的幂**），`align <= 1` 直通。

```rust
alignUpU64(value: u64, align: u64) -> u64
```
✅️完成 · `u64` 口径的 [`alignUp`]，显存子分配账本用。

```rust
trait Pod: Copy + 'static
```
✅️完成 · 可按原始字节拷贝的平凡类型（Vulkan 映射读写不解释其内存布局）。

```rust
byteLen<T: Pod>(count: usize) -> usize
```
✅️完成 · `count` 个 `T` 占用的字节数。

## `l1_geom23_gpu::native`

文件：`src/native.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 6 / 常量 0 / 再导出 1）

```rust
pub use crate::native_hidden::HiddenWindow;
```
✅️完成

```rust
struct HiddenWindow
```
✅️完成

```rust
HiddenWindow::new(_w: u32, _h: u32) -> Option<Self>
```
✅️完成

```rust
HiddenWindow::handle(&self) -> isize
```
✅️完成

```rust
HiddenWindow::setSize(&self, _w: u32, _h: u32)
```
✅️完成

```rust
enum NativeHandle
```
成员：`Win32`, `Cocoa`, `Ohos`, `X11`, `None`
✅️完成 · 原生窗口句柄（迁自 V2 `crate::native::NativeHandle`，入口改为 V3 `SurfaceLease`）。

```rust
NativeHandle::from_lease(lease: &SurfaceLease) -> Self
```
✅️完成 · 从 v3 平台租约取原生句柄；空指针即 `None`。

```rust
NativeHandle::is_none(&self) -> bool
```
✅️完成

```rust
NativeHandle::win32(&self) -> Option<(*mut c_void, *mut c_void)>
```
✅️完成

## `l1_geom23_gpu::native_hidden`

文件：`src/native_hidden.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct HiddenWindow
```
✅️完成 · 无显示、无任务栏图标的宿主窗口；活着期间提供合法 HWND 供 Vulkan 交换链绑定。

```rust
HiddenWindow::new(w: u32, h: u32) -> Option<Self>
```
✅️完成

```rust
HiddenWindow::handle(&self) -> isize
```
✅️完成

```rust
HiddenWindow::setSize(&self, w: u32, h: u32)
```
✅️完成

## `l1_geom23_gpu::pipeline`

文件：`src/pipeline.rs` · 共 30 条（✅️完成 30 / ❌️骨架 0；类型 11 / 函数 19 / 常量 0 / 再导出 0）

```rust
struct PipelineLayout
```
✅️完成 · 管线布局（描述符集的「签名」）。

```rust
PipelineLayout::create(device: &Device, setLayouts: &[&DescriptorSetLayout]) -> Result<Self, GpuError>
```
✅️完成

```rust
PipelineLayout::handle(&self) -> VkPipelineLayout
```
✅️完成

```rust
PipelineLayout::destroy(self)
```
✅️完成

```rust
struct ComputePipeline
```
✅️完成 · 计算管线。

```rust
ComputePipeline::create( device: &Device, layout: &PipelineLayout, module: &ShaderModule, entry: &str, ) -> Result<Self, GpuError>
```
✅️完成

```rust
ComputePipeline::handle(&self) -> VkPipeline
```
✅️完成

```rust
ComputePipeline::bindPoint() -> i32
```
✅️完成

```rust
ComputePipeline::destroy(self)
```
✅️完成

```rust
struct PipelineCache
```
✅️完成 · 一个设备级的 `VkPipelineCache`。寿命要**长于**所有用它建出来的管线。

```rust
PipelineCache::new(device: &Device) -> Result<Self, GpuError>
```
✅️完成

```rust
PipelineCache::withInitial(device: &Device, initial: &[u8]) -> Result<Self, GpuError>
```
✅️完成

```rust
PipelineCache::handle(&self) -> VkPipelineCache
```
✅️完成

```rust
PipelineCache::dump(&self) -> Vec<u8>
```
✅️完成

```rust
PipelineCache::destroy(self)
```
✅️完成

```rust
struct VertexBinding
```
成员：`binding`, `stride`, `perInstance`
✅️完成 · 顶点绑定的一个槽（`VkVertexInputBindingDescription`）。

```rust
struct VertexInputAttribute
```
成员：`location`, `binding`, `format`, `offset`
✅️完成 · 顶点属性（`VkVertexInputAttributeDescription`）：着色器里的一个 `location`。

```rust
enum CullMode
```
成员：`None`, `Back`, `Front`
✅️完成 · 剔除方式。  `Front` 是描边（outline）的做法：剔正面、只留背面，配合「略微放大」得到轮廓。 它必须与 `front_face` 成对理解——单改剔除方向等于换了一组可见三角形。

```rust
CullMode::bits(self) -> u32
```
✅️完成

```rust
enum DepthCompare
```
成员：`LessOrEqual`, `GreaterOrEqual`
✅️完成 · 深度比较算子。  本仓的深度是**反向 Z**（近 = 1、远 = 0），所以场景走 `GreaterOrEqual`； `LessOrEqual` 只给「非反向 Z」的历史路径留口。写反了不会报错， 现象是「球还在、但看到的是背面」或整片被裁掉。

```rust
DepthCompare::op(self) -> i32
```
✅️完成

```rust
struct DepthState
```
成员：`write`, `compare`
✅️完成 · 深度状态：`None`（整条管线不做深度）由 `GraphicsPipelineDesc::depth` 表达。

```rust
struct PushConstantRange
```
成员：`stages`, `offset`, `size`
✅️完成 · 推送常量的一段（`VkPushConstantRange`）。  `stages` 必须与录制时 `CommandBuffer::push_constants` 传的阶段**完全一致**： 往范围外的阶段推，在部分实现上整次推送会被吞掉（`gl_Position` 拿到全零 → 全裁掉）， 且不报任何错。

```rust
struct GraphicsPipelineDesc<'a>
```
成员：`vertexSpv`, `fragmentSpv`, `bindings`, `attributes`, `topology`, `extent`, `cull`, `depth`, `blend`, `blendPremul`, `colorAttachments`, `samples`, `pushConstants`, `setLayouts`, `pipeline_cache`, `renderPass`, `subpass`
✅️完成 · 一个图形管线的完整声明。**只写与「这条管线自己」有关的差异**。

```rust
struct GraphicsPipeline
```
✅️完成 · 一条建好的图形管线：**连带**它的 layout 与两份着色器模块。  三者一起持有是有意的：它们的销毁顺序是固定的（管线 → 模块 → layout）， 拆给调用方管，迟早会出现「layout 先销毁、管线还在用」这种规范违规。

```rust
GraphicsPipeline::create(device: &Device, desc: &GraphicsPipelineDesc<'_>) -> Result<Self, GpuError>
```
✅️完成

```rust
GraphicsPipeline::handle(&self) -> VkPipeline
```
✅️完成

```rust
GraphicsPipeline::layout(&self) -> VkPipelineLayout
```
✅️完成

```rust
GraphicsPipeline::bindPoint() -> i32
```
✅️完成

```rust
GraphicsPipeline::destroy(self)
```
✅️完成

## `l1_geom23_gpu::presenter`

文件：`src/presenter.rs` · 共 31 条（✅️完成 31 / ❌️骨架 0；类型 2 / 函数 29 / 常量 0 / 再导出 0）

```rust
struct GpuPresenter
```
✅️完成 · 窗口上屏者（一条完整的 GPU 呈现链）。  生命周期：`for_window` 建、`destroy` 收；中间可反复 `clear_frame` / `resize`。 **不要 `Drop`**：销毁顺序（缓冲先于池、池先于交换链、交换链先于 surface、surface 先于设备、 设备先于实例）只有 [`GpuPresenter::destroy`] 一处说了算。

```rust
GpuPresenter::setSky(&mut self, sky: Option<crate::scene::SkyPush>)
```
✅️完成

```rust
GpuPresenter::sky(&self) -> &Option<crate::scene::SkyPush>
```
✅️完成

```rust
GpuPresenter::setLights(&mut self, lights: Option<crate::scene::LightTable>)
```
✅️完成

```rust
GpuPresenter::lights(&self) -> &Option<crate::scene::LightTable>
```
✅️完成

```rust
GpuPresenter::setTextures(&mut self, sources: &[crate::scene::TextureSource<'_>]) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::device(&self) -> &Device
```
✅️完成

```rust
GpuPresenter::forWindow(hwnd: isize, wPx: u32, hPx: u32) -> Result<Self, GpuError>
```
✅️完成

```rust
GpuPresenter::forWindowWithCache(hwnd: isize, wPx: u32, hPx: u32, initial: &[u8]) -> Result<Self, GpuError>
```
✅️完成

```rust
GpuPresenter::forOffscreenWithCache(wPx: u32, hPx: u32, initial: &[u8]) -> Result<Self, GpuError>
```
✅️完成

```rust
GpuPresenter::forOffscreen(wPx: u32, hPx: u32) -> Result<Self, GpuError>
```
✅️完成

```rust
GpuPresenter::clearFrame(&mut self, rgba: [f32; 4]) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::drawTriangle(&mut self, clear: [f32; 4]) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::triangleFormat(&self) -> Option<i32>
```
✅️完成

```rust
GpuPresenter::drawScene( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], ) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::drawSceneKeyed( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], key: u64, ) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::drawScenePartial( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], key: u64, ranges: &[crate::scene::DirtyRange], ) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::drawSceneIndirect( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], ) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::drawSceneOverlaid( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], overlays: &[crate::scene::SceneInstance], ) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::drawSceneCapture( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], out: &mut Vec<u8>, ) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::drawSceneCaptureKeyed( &mut self, clear: [f32; 4], mesh: &crate::scene::SceneMesh<'_>, instances: &[crate::scene::SceneInstance], key: u64, out: &mut Vec<u8>, ) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::backendName(&self) -> &'static str
```
✅️完成

```rust
GpuPresenter::drainFrameCounters(&mut self) -> FrameCounters
```
✅️完成

```rust
GpuPresenter::cacheDump(&self) -> Vec<u8>
```
✅️完成

```rust
GpuPresenter::resize(&mut self, wPx: u32, hPx: u32) -> Result<(), GpuError>
```
✅️完成

```rust
GpuPresenter::forgetMeshVersion(&mut self)
```
✅️完成

```rust
GpuPresenter::swapchainInfo(&self) -> SwapchainInfo
```
✅️完成

```rust
GpuPresenter::formatName(&self) -> &'static str
```
✅️完成

```rust
GpuPresenter::requestedExtent(&self) -> (u32, u32)
```
✅️完成

```rust
GpuPresenter::destroy(self)
```
✅️完成

```rust
struct FrameCounters
```
成员：`drawCalls`, `uploads`, `uploadedBytes`
✅️完成 · 一帧的提交 / 上传计数（供 render 侧填 `RenderStats`）。  字段口径与 `RenderStats` 对齐：`draw_calls` 是本帧 `draw_indexed` 次数； `uploads` 是真灌进缓冲的次数；`uploaded_bytes` 是这些上传的字节合计。

## `l1_geom23_gpu::query`

文件：`src/query.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 3 / 函数 8 / 常量 1 / 再导出 0）

```rust
struct VkQueryPool(*mut c_void)
```
✅️完成 · `VkQueryPool` 不透明句柄（与 `vk_handle!` 生成的类型同构）。

```rust
const NULL: Self = Self(ptr::null_mut())
```
✅️完成 · 空句柄。

```rust
VkQueryPool::is_null(self) -> bool
```
✅️完成

```rust
enum TimestampProbe
```
成员：`RuntimeReady`, `Unavailable`
✅️完成 · 时间戳查询的运行时探测结果。

```rust
probe() -> TimestampProbe
```
✅️完成

```rust
struct TimestampQueryPool
```
✅️完成 · 两个槽位的时间戳查询池（槽 0 = 帧首，槽 1 = 帧尾）。

```rust
TimestampQueryPool::create(device: &Device) -> Result<Self, GpuError>
```
✅️完成

```rust
TimestampQueryPool::writeTop(&self, cb: &CommandBuffer)
```
✅️完成

```rust
TimestampQueryPool::writeBottom(&self, cb: &CommandBuffer)
```
✅️完成

```rust
TimestampQueryPool::readDeltaTicks(&self) -> Result<u64, GpuError>
```
✅️完成

```rust
selfTestTicks(device: &Device) -> Result<u64, GpuError>
```
✅️完成

```rust
ticksToNs(ticks: u64, timestampPeriodNs: f32) -> Option<u64>
```
✅️完成

## `l1_geom23_gpu::scene`

文件：`src/scene.rs` · 共 43 条（✅️完成 43 / ❌️骨架 0；类型 10 / 函数 22 / 常量 11 / 再导出 0）

```rust
const VERTEX_STRIDE: u32 = 32
```
✅️完成 · 一个顶点在缓冲里的字节步长：`vec3 位置 + vec3 法线 + vec2 UV`（8 个 f32 紧挨）。

```rust
struct PushConstants
```
成员：`mvp`, `light`, `base`, `params`, `extra`, `anim`, `model`, `nmat`, `sky`
✅️完成 · 推送常量：与 `scene.vert.spv` 的 `layout(push_constant)` 逐字段对应（共 256 字节）。  字段顺序**不能动**：着色器按字节偏移取值（0 / 64 / 80 / 96 / 112 / 128 / 144 / 160 / 176 / 192 / 208 / 224 / 240），改顺序＝MVP 读到环境光。  256 字节超过 Vulkan 保证的最小 128：设备至少要到 256 才走这条顶点通路 （桌面 Vulkan 普遍报 256，`caps::max_push_constant_size` 可查；不够就整帧回落 CPU， 要求「显式回落」而不是悄悄少送一项）。 deepseek发现问题-20161215：问题 3，后面 6 个 `vec4` 是为「世界空间着色」加的—— `model` 三行把顶点换到世界（平移塞在 `.w`），`nmat` 三行是逆转置法线矩阵。 旧版只有模型空间的法线与位置，却拿世界空间灯向去点乘，模型一带旋转就整片偏暗、 非等比缩放时法线长度也不对。

```rust
PushConstants::skyFlag(directional: bool, twoSided: bool) -> f32
```
✅️完成

```rust
PushConstants::skyFlagWithSpec(directional: bool, twoSided: bool, specularWorkflow: bool) -> f32
```
✅️完成

```rust
PushConstants::skyFlagFull(directional: bool, twoSided: bool, specularWorkflow: bool, wrapCode: u8, rawMode: bool) -> f32
```
✅️完成

```rust
PushConstants::as_bytes(&self) -> &[u8]
```
✅️完成

```rust
struct SceneInstance
```
成员：`push`, `firstIndex`, `index_count`, `vertexOffset`, `twoSided`, `specular_color`, `texture`, `emissive`
✅️完成 · 一个实例（一次 `draw_indexed`）的绘制参数 + 它在共享网格里的区间。

```rust
struct IndirectCommand
```
成员：`index_count`, `instance_count`, `firstIndex`, `vertexOffset`, `firstInstance`
✅️完成 · 一条 `VkDrawIndexedIndirectCommand`：逐字节对齐 Vulkan 布局，20 字节。  字段顺序就是驱动读到的字节偏移（0 / 4 / 8 / 12 / 16），改顺序＝驱动把顶点基址读成首索引。

```rust
struct DirtyRange
```
成员：`vertexOffset`, `vertexBytes`, `indexOffset`, `indexBytes`
✅️完成 · 一个脏块在顶点段 / 索引段里的字节区间（台账 #19 分块增量上传）。  偏移都相对各自的 arena 段起点（顶点段是 24 B/顶点的紧密交错字节， 索引段是 4 B/索引的 `u32` 数组）。只有「块数、每块顶点/索引数、顺序」 都没变时才允许给出这种区间——长度一变，后续块的偏移整体平移， 必须整份重灌（见 render 侧 `ChunkUploadLedger` 的 `Full` 决策）。

```rust
DirtyRange::bytes(&self) -> u64
```
✅️完成

```rust
struct IndirectCommands
```
成员：`commands`
✅️完成 · 一批间接绘制命令：**循环外建一次**，帧内只做一次 `draw_indexed_indirect` 派发。  与 L1 逐实例提交（`record`）并存：L0 是整批一条间接命令，L1 是兜底档。 命令流是「画什么」的唯一真相——CPU 侧计数与 GPU 侧缓冲读同一份字节。

```rust
const STRIDE: u32 = 20
```
✅️完成 · 每条命令的字节步长（`vkCmdDrawIndexedIndirect` 的 `stride` 必须是这个值）。

```rust
IndirectCommands::from_scene(instances: &[SceneInstance]) -> Self
```
✅️完成

```rust
IndirectCommands::commandCount(&self) -> usize
```
✅️完成

```rust
IndirectCommands::bytes(&self) -> Vec<u8>
```
✅️完成

```rust
IndirectCommands::parse(bytes: &[u8]) -> Vec<IndirectCommand>
```
✅️完成

```rust
const LIGHT_CAP: usize = 8
```
✅️完成 · GPU 灯表容量：**直接光**最多几盏能同时进着色（`Dome` 不进这张表，它是环境项）。  为什么是 8 而不是 2：早期只能塞「一盏平行光 + 一盏 Dome」到推送常量里，多灯场景的 第二盏太阳被静默丢掉（`09_问题清单` 第 58 条）。现在整表走 UBO（`16 + 80×8 = 656 B`）， 每条路径按这张表逐盏累加；8 是「够用且着色器不至于膨胀成一片」的折中， 超了由 [`LightTable::dropped`] 如实报数（**不静默**，规范 §29.3）。

```rust
const LIGHT_KIND_DISTANT: f32 = 0.0
```
✅️完成 · 灯槽的种类码（写进 [`GpuLight::place_kind`] 的 `w`）：着色器按它选衰减式，是**唯一**解码点。  与 `geom23_3d::light::Light` 的六种一一对应，除了 `Dome`（不进直接光表，见 [`LIGHT_CAP`]）。

```rust
const LIGHT_KIND_SPHERE: f32 = 1.0
```
✅️完成 · `SphereLight`：`num / (num + d²)` 的软球形式因子（`d = r` 时正好 0.5）。

```rust
const LIGHT_KIND_RECT: f32 = 2.0
```
✅️完成 · `RectLight` / `DiskLight` / `CylinderLight`：`min(num / d², 1)` + 面朝向因子。

```rust
const LIGHT_KIND_DISK: f32 = 3.0
```
✅️完成

```rust
const LIGHT_KIND_CYLINDER: f32 = 4.0
```
✅️完成

```rust
struct GpuLight
```
成员：`placeKind`, `colorInt`, `axisNum`, `coneFlags`, `diffuseSpecular`
✅️完成 · 一个灯槽（80 B = 5 × `vec4`，std140 布局，与 `scene.vert` 的 `Lights.items[i]` 逐字段对应）。  为什么把「跟点无关的量」全在 CPU 侧折好：着色器每顶点要跑满整张表，逐盏再算 `r²`、`area/π`、`2πrh/π` 是白花；这里只留**点相关**的那几步（距离、朝向、锥）。 折进来的量必须与 `geom23_3d::light` 的 `Light::incident` 同式同序， 否则 CPU 与 GPU 的同一盏灯会给出两个亮度（§29 第 1 条）。

```rust
struct LightTable
```
✅️完成 · 一帧的灯表：表头（`x` = 盏数）+ 定长灯槽。GPU 侧按它逐盏累加，CPU 侧不吃这份。  为什么要一个结构而不是 `Vec<f32>`：`count` 与 `items` 必须同时生产、同时消费， 拆成两个参数就有「传了 3 盏却只写 2 个槽」的空档。

```rust
LightTable::new() -> Self
```
✅️完成

```rust
LightTable::setEnvSh(&mut self, coeffs: [[f32; 3]; 9])
```
✅️完成

```rust
LightTable::fromSlots(slots: &[GpuLight]) -> Self
```
✅️完成

```rust
LightTable::push(&mut self, slot: GpuLight) -> bool
```
✅️完成

```rust
LightTable::len(&self) -> usize
```
✅️完成

```rust
LightTable::is_empty(&self) -> bool
```
✅️完成

```rust
LightTable::dropped(&self) -> u32
```
✅️完成

```rust
LightTable::items(&self) -> &[GpuLight]
```
✅️完成

```rust
LightTable::bytes(&self) -> Vec<u8>
```
✅️完成

```rust
const BYTE_SIZE: usize = 16 + LIGHT_CAP * LIGHT_SLOT_BYTES + 9 * 16
```
✅️完成 · 上传字节数（UBO 建缓冲与 `as_bytes` 同源）。

```rust
const LIGHT_SLOT_BYTES: usize = 80
```
✅️完成 · 单个灯槽的字节数（`5 × vec4` = 80 B，含 `diffuse_specular` 槽）。

```rust
struct SceneMesh<'a>
```
成员：`positions`, `normals`, `uvs`, `indices`
✅️完成 · 一份可上传的网格：三份并列数组，长度自洽由 [`Self::validate`] 检查。

```rust
SceneMesh::validate(&self) -> Result<(), &'static str>
```
✅️完成

```rust
SceneMesh::interleaved(&self) -> Vec<u8>
```
✅️完成

```rust
SceneMesh::interleavedInto(&self, bytes: &mut Vec<u8>)
```
✅️完成

```rust
struct TextureSource<'a>
```
成员：`width`, `height`, `px`, `linear8`, `wrap`
✅️完成 · 一张要进 GPU 的基色贴图（线性 RGBA，行 0 = V=0）。**tint 已折进 rgb**（契约 §5）。

```rust
struct SkyPush
```
成员：`inv_vp`, `zenith`, `horizon`
✅️完成 · 天空 pass 的推送常量（96 B，`sky.frag.spv` 的 `Push` 块）。  是什么：视图投影的逆（NDC → 世界）+ 两端色 + 暖调权重。 用在哪：`ScenePass::record` 开完渲染通道后先画它，再画实体——天空永远在最底下， 且不写深度、不测深度，所以它不会和几何抢 Z。 为什么逆矩阵放这里而不是回读相机：片段着色器要的是「像素 → 世界射线」， 只有逆 VP 能给；CPU 档 `sky::fill_soft` 用的也是同一件事（逐像素反解）。

```rust
SkyPush::as_bytes(&self) -> &[u8]
```
✅️完成

```rust
const LIGHT_TABLE_BYTES: u64 = LightTable::BYTE_SIZE as u64
```
✅️完成 · 灯表 UBO 的字节数：与 [`LightTable::BYTE_SIZE`] 同源，独立成常量只为在建缓冲时不依赖实例。

## `l1_geom23_gpu::shader`

文件：`src/shader.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 2 / 函数 4 / 常量 14 / 再导出 0）

```rust
enum ShaderStage
```
成员：`Vertex`, `Fragment`, `Compute`
✅️完成 · 着色器阶段（建管线时用；图形与计算共用一套）。

```rust
ShaderStage::bits(self) -> i32
```
✅️完成

```rust
struct ShaderModule
```
✅️完成 · SPIR-V 模块。**没有 `Drop`**，显式 [`ShaderModule::destroy`]（与 `Device` 同口径）。

```rust
ShaderModule::create(device: &Device, words: &[u32]) -> Result<Self, GpuError>
```
✅️完成

```rust
ShaderModule::handle(&self) -> VkShaderModule
```
✅️完成

```rust
ShaderModule::destroy(self)
```
✅️完成

```rust
const TRIANGLE_VERTEX_SPV: &[u8] = include_bytes!("shader/triangle.vert.spv")
```
✅️完成 · M4 三角形的顶点着色器（SPIR-V 二进制，`shader/triangle.vert.spv`）。  是什么：三个 `gl_VertexIndex` → `gl_Position`，位置用整数多项式算（不出现 bool/OpSelect）： `X2 = 7*i - 3*i*i - 2`、`YI = i*i - i - 1`、`pos = (X2*0.3, YI*0.6)`。 从哪来：本机没有 glslangValidator / glslc / dxc，仓库也不带 shaderc，所以由 `gen_spirv.py`（手写指令表）生成，产物随仓库提交；生成脚本的说明与顶点公式同源。 怎么改：改位置/公式要重跑生成脚本再覆盖 `shader/triangle.vert.spv`； 改完用 `cargo test -p geom23-gpu` 的 `spirv_assets_are_well_formed` 兜底。

```rust
const TRIANGLE_FRAGMENT_SPV: &[u8] = include_bytes!("shader/triangle.frag.spv")
```
✅️完成 · M4 三角形的片元着色器（SPIR-V 二进制，`shader/triangle.frag.spv`）。  是什么：固定输出橙 `(1.0, 0.45, 0.1, 1.0)`（等价 `#FF7319` 附近），写 `Location 0`。 从哪来/怎么改：同 [`TRIANGLE_VERTEX_SPV`]。

```rust
const COMPUTE_GRADIENT_SPV: &[u8] = include_bytes!("shader/compute/gradient.spv")
```
✅️完成 · M2 计算冒烟内核（SPIR-V 二进制，`shader/compute/gradient.spv`）。  是什么：`dst[i] = src[i] * 2.0 + 1.0`，`local_size_x = 64`， `set 0 / binding 0` = 只读 SSBO，`binding 1` = 只写 SSBO。 从哪来：`shader/compute/gradient.comp` 是**给人看的语义**，二进制由 `shader/gen_spirv.py`（手写指令表）生成；两者必须同步改。 怎么改：先改 `.comp` 的式子，再改生成器里的指令表，重跑脚本，最后跑 `gpu_probe --stage compute` 与 `cargo test -p geom23-gpu` 兜底。

```rust
const SCENE_VERTEX_SPV: &[u8] = include_bytes!("shader/scene.vert.spv")
```
✅️完成 · M5 场景顶点着色器（SPIR-V 二进制，`shader/scene.vert.spv`）。  是什么：`location 0` = 位置、`location 1` = 法线、`location 2` = UV（`vec2`，交错步长 32 字节），用 256 字节推送常量做一次兰伯特着色 + 环境光，结果经 `location 0` 交给片元； `location 1` 出参 `v_uv` 把顶点 UV **原样透传**给片元——不翻 V、不做任何变换（契约 §27.5）。 推送常量布局见 [`crate::scene::PushConstants`]：`mat4 mvp | vec4 light | vec4 base | vec4 params | …`。 从哪来：同 [`TRIANGLE_VERTEX_SPV`]——`gen_spirv.py::build_scene_vert` 生成，产物入库。 怎么改：改式子先改 `build_scene_vert` 的 docstring（那是唯一语义来源），再重跑脚本。

```rust
const COMPUTE_ANIM_EVAL_SPV: &[u8] = include_bytes!("shader/compute/anim_eval.spv")
```
✅️完成 · 属性动画 S1 的 GPU 求值内核（`shader/compute/anim_eval.spv`）。  是什么：输入 SSBO = `[t, n] + 12 条通道数组`，输出 SSBO = 三轴位置；`local_size_x = 64`， 每个线程算一个节点的三条轴。布局的唯一来源是 `gpu::anim_eval::AnimEvalJob::channel_offset`。 从哪来：`shader/gen_spirv.py::build_anim_eval`（docstring 里是等价 GLSL），产物入库。 怎么改：改式子先改那个 docstring，再重跑脚本，跑 `gpu_probe --stage anim` 验收 （判据是与 `geom23-anim` 的 CPU 求值逐元素误差 < 1e-5）。

```rust
const SCENE_FRAGMENT_SPV: &[u8] = include_bytes!("shader/scene.frag.spv")
```
✅️完成 · M5 场景片元着色器（SPIR-V 二进制，`shader/scene.frag.spv`）。  是什么：入参 `location 0` `v_color`、`location 1` `v_uv`；`set 1 / binding 0` 的 combined image sampler `u_tex` 按 `v_uv` 采样，逐通道 `v_color.k × t.k` 后各自做一次 sRGB 编码（`enc()` 与顶点侧同式，IEC 61966-2-1），alpha 原样写 `location 0`。 为什么仍然一句推送常量都不读：本机 AMD 驱动只要片元读推送常量， `vkCreateGraphicsPipelines` 就 `0xC0000005` 崩进程（最小复现是只有三个 `vec4` 推送成员的片元模块）；片元读描述符（set 1）是允许的。所以贴图坐标只走 varying `v_uv`，片元不碰推送常量。`u_tex` 是 `UniformConstant`，不进 `OpEntryPoint` 接口表（SPIR-V 1.0 口径）。 从哪来/怎么改：同 [`SCENE_VERTEX_SPV`]。

```rust
const SKY_VERTEX_SPV: &[u8] = include_bytes!("shader/sky.vert.spv")
```
✅️完成 · 天空顶点着色器（`shader/sky.vert.spv`）：不取顶点缓冲，用 `gl_VertexIndex` 铺满全屏。  是什么：出一条覆盖整个裁剪体的大三角形（`(-1,-1) (3,-1) (-1,3)`），**在这里**用 `inv_vp`（推送常量，96 字节）把两个 NDC 点 `(x,y,0)`/`(x,y,1)` 反解成世界点， 再把「远点、近点、两端色」四个 varying 交给片元。 为什么逆矩阵乘法放在顶点：本机 AMD 驱动只要**片元**读推送常量，`vkCreateGraphicsPipelines` 就 `0xC0000005` 崩进程（最小复现是只有三个 `vec4` 推送成员的片元模块）。所以片元一句 推送常量都不读，只吃 varying。 为什么 `gl_Position` 的 y 原样写、不自己取反：交进来的 `inv_vp` 已经是 `(flip_y · VP)⁻¹` （`gpu/viewport.rs` 每帧 `flip_y() * camera.view_projection()`），Y 翻转折在矩阵里； 再取反一次就是「上下颠倒的天空」（2026-12-16 实测过一版，已回退）。 从哪来：`gen_spirv.py::build_sky_vert`（docstring 是等价 GLSL）。 怎么改：改语义先改那个 docstring，再重跑脚本；产物入库，跑 `spirv_assets_are_well_formed`。

```rust
const SKY_FRAGMENT_SPV: &[u8] = include_bytes!("shader/sky.frag.spv")
```
✅️完成 · 天空片元着色器（`shader/sky.frag.spv`）：逐像素反解视线算渐变，替代「一色清屏」。  是什么：`dir = normalize(v_far - v_near)`、`t = max(dir.z,0)^0.45` → 天顶↔地平插值 → 暖调权重 → sRGB 编码，与 CPU `SkyGradient::color` + `Rgba::to_srgb8` 逐项同式。 **两个已经踩过的坑，改这个模块前必须先读**： 1. 这里不能读推送常量（AMD 崩管线，见 [`SKY_VERTEX_SPV`]）； 2. `OpConstant` 必须落在模块全局区——`gen_spirv.py::Assembler` 会把「函数体内就地 `const(...)`」自动挪到第一条 `OpFunction` 之前；常量留在函数体里时驱动不报错、 但读到的是 0，现象是整幅天空算成纯黑（2026-12-16 定位）。 从哪来/怎么改：同 [`SKY_VERTEX_SPV`]（`gen_spirv.py::build_sky_frag`）。

```rust
const COMPUTE_SELFCHECK_SPV: &[u8] = include_bytes!("shader/compute/selfcheck.spv")
```
✅️完成 · 生成器自检内核 A（`shader/compute/selfcheck.spv`）：`out[i] = in[i] * 2.0 + 1.0`。  是什么：与 [`COMPUTE_GRADIENT_SPV`] 同式**但由 `spirv.py` 生成器出**，用途只有一条： 证明生成器的类型登记、常量缓存与 SSBO 索引是对的（手写指令表那条证明不了生成器）。 从哪来：`shader/selftest_spirv.py::build_selfcheck`。 怎么改：改式子要同时改那个脚本并重跑；跑 `gpu_probe --stage builder` 验收。

```rust
const COMPUTE_LOOPCHECK_SPV: &[u8] = include_bytes!("shader/compute/loopcheck.spv")
```
✅️完成 · 生成器自检内核 B（`shader/compute/loopcheck.spv`）：循环 8 次累加 + 一条条件块 + `sqrt`。  是什么：`out[0] = Σ_{i<8} 0.5i (+ 1 若 in[0] > 0)`、`out[1] = sqrt(16)`， 覆盖 `spirv.py` 的 `loop` / `if_` / 扩展集三条路径。控制流写错的代价是驱动崩进程或 设备丢失，所以它单独一条内核，不和算术自检混在一起。 从哪来：`shader/selftest_spirv.py::build_loopcheck`。 怎么改：同上，跑 `gpu_probe --stage builder` 验收。

```rust
const CANVAS2D_VERTEX_SPV: &[u8] = include_bytes!("shader/canvas2d.vert.spv")
```
✅️完成 · 二维 GPU 档顶点着色器（`shader/canvas2d.vert.spv`）：`in vec2 pos (loc 0) + in vec4 col (loc 1)` → `gl_Position = vec4(pos, 0, 1)` + `out vec4 v_col (loc 0)`。 从哪来：`shader/gen_canvas2d.py`（直接按 SPIR-V 二进制指令表手写，无第三方编译器）。

```rust
const CANVAS2D_FRAGMENT_SPV: &[u8] = include_bytes!("shader/canvas2d.frag.spv")
```
✅️完成 · 二维 GPU 档片元着色器（`shader/canvas2d.frag.spv`）：`in vec4 v_col → out vec4 o_color = v_col`。 混合走管线固定功能（`SRC_ALPHA / ONE_MINUS_SRC_ALPHA`）；从哪来：`shader/gen_canvas2d.py`。

```rust
const RAYTRACE_V2_SPV: &[u8] = include_bytes!("shader/raytrace/raytrace_v2.spv")
```
✅️完成 · V2 GPU 多弹射路径追踪 compute 内核（迁自 V2 `03_product/renderer/raytrace/shaders/raytrace_v2.spv`）。  是什么：与 CPU 积分器同式的 Vulkan compute 内核（Cook-Torrance / NEE + MIS / 多弹射 / RR / firefly 抑制；参数表布局与 `shader/raytrace/gen_v2.py` 一一对应）。 从哪来/怎么改：`shader/raytrace/gen_v2.py`（依赖同目录上层 `spirv.py`），产出 `shader/raytrace/raytrace_v2.spv` 与本常量，GLES 回退源码为 `shader/raytrace/raytrace_v2_gles.glsl`。

```rust
const RAYTRACE_V2_GLES: &str = include_str!("shader/raytrace/raytrace_v2_gles.glsl")
```
✅️完成 · 同上内核的 GLES ES 3.0 片元着色器源码（`drawScene` 之外的 compute 回退路径）。

## `l1_geom23_gpu::surface`

文件：`src/surface.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 2 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct GpuSurfaceCaps
```
成员：`minImageCount`, `maxImageCount`, `currentExtent`, `maxImageArrayLayers`, `minImageExtent`, `maxImageExtent`
✅️完成 · surface 能力摘要：swapchain 建链时真正要读的四个数。

```rust
struct Surface
```
✅️完成 · 窗口 surface。

```rust
Surface::fromHandle(instance: &Instance, handle: NativeHandle) -> Result<Self, GpuError>
```
✅️完成

```rust
Surface::handle(&self) -> VkSurfaceKHR
```
✅️完成

```rust
Surface::capabilities(&self, adapter: &Adapter) -> Result<GpuSurfaceCaps, GpuError>
```
✅️完成

```rust
Surface::formats(&self, adapter: &Adapter) -> Result<Vec<(i32, i32)>, GpuError>
```
✅️完成

```rust
Surface::presentModes(&self, adapter: &Adapter) -> Result<Vec<i32>, GpuError>
```
✅️完成

```rust
Surface::destroy(self)
```
✅️完成

## `l1_geom23_gpu::swapchain`

文件：`src/swapchain.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 10 / 常量 0 / 再导出 0）

```rust
struct SwapchainInfo
```
成员：`format`, `extent`, `imageCount`, `presentMode`
✅️完成 · 交换链的静态读数（探针与面板要的那几个数）。

```rust
struct Swapchain
```
✅️完成 · 交换链。

```rust
Swapchain::create( device: &Device, surface: &Surface, adapter: &Adapter, requested: (u32, u32), ) -> Result<Self, GpuError>
```
✅️完成

```rust
Swapchain::images(&self) -> &[VkImage]
```
✅️完成

```rust
Swapchain::info(&self) -> &SwapchainInfo
```
✅️完成

```rust
Swapchain::formatName(&self) -> &'static str
```
✅️完成

```rust
Swapchain::handle(&self) -> VkSwapchainKHR
```
✅️完成

```rust
Swapchain::destroy(self)
```
✅️完成

```rust
Swapchain::instance(&self) -> VkInstance
```
✅️完成

```rust
Swapchain::acquireNextImage(&mut self, device: &Device, semaphore: &crate::sync::Semaphore) -> Result<u32, GpuError>
```
✅️完成

```rust
Swapchain::present(&mut self, device: &Device, wait: &crate::sync::Semaphore, imageIndex: u32) -> Result<(), GpuError>
```
✅️完成

```rust
formatName(format: i32) -> &'static str
```
✅️完成

## `l1_geom23_gpu::sync`

文件：`src/sync.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 2 / 函数 8 / 常量 2 / 再导出 0）

```rust
const MAX_FRAMES_IN_FLIGHT: u32 = 2
```
✅️完成 · 是什么：栅栏、信号量、每帧槽同步组。 参数和返回：Fence 的 wait/reset；Semaphore；FrameSync 是一个帧槽的 acquire/render/fence 三件套。 一般用法：每个帧槽一套，槽数只认 [`MAX_FRAMES_IN_FLIGHT`]；Presenter 按帧轮转取用。 用在案例：3D 案例 的逐帧提交 同时在飞的帧数。**这是延迟回收帧数的唯一来源**： `gpu::allocator::DEFAULT_RETIRE_FRAMES` 由它派生，两处不许各写一个数字。  取 2 是回落验收口径（删除后 `retire_frames` 帧内 `our_bytes` 回落）。 下调会增大 GPU 空转风险，上调会推迟 `our_bytes` 回落并增加输入延迟； 改动此值即改动验收期限，须同步改文档。

```rust
const FENCE_TIMEOUT_NS: u64 = 30_000_000_000
```
✅️完成 · 等待围栏的超时（纳秒）：**30 秒**。超时按「设备卡死」上报，不无限阻塞（见文件头约定）。  为什么从 5 秒抬到 30 秒：这个数不是「帧预算」，是**判死线**。2880×1879（540 万像素） 的一次光追派发在本机集成显卡上要 8~9 秒——5 秒会把「算得慢」误判成「设备卡死」， 于是大画幅永远回落 CPU，「GPU 档」等于没开。真正的死锁仍然会被这条兜住（30 秒 vs 无响应）。 调试口：`GEOM23_GPU_FENCE_S=<秒>`（浮点）覆盖，验收时用来把死线压回 5 秒复现旧行为。

```rust
struct Semaphore
```
✅️完成 · 信号量（M3 用两个：图像可用 / 渲染完成）。

```rust
Semaphore::create(device: &Device) -> Result<Self, GpuError>
```
✅️完成

```rust
Semaphore::handle(&self) -> VkSemaphore
```
✅️完成

```rust
Semaphore::destroy(self)
```
✅️完成

```rust
struct Fence
```
✅️完成 · 围栏（CPU 等 GPU 用）。

```rust
Fence::create(device: &Device, signaled: bool) -> Result<Self, GpuError>
```
✅️完成

```rust
Fence::wait(&self) -> Result<(), GpuError>
```
✅️完成

```rust
Fence::reset(&self) -> Result<(), GpuError>
```
✅️完成

```rust
Fence::handle(&self) -> VkFence
```
✅️完成

```rust
Fence::destroy(self)
```
✅️完成

## `l1_geom23_gpu::texture`

文件：`src/texture.rs` · 共 54 条（✅️完成 54 / ❌️骨架 0；类型 10 / 函数 39 / 常量 5 / 再导出 0）

```rust
enum Format
```
成员：`Rgba8Unorm`, `Rgba8Srgb`, `Bgra8Unorm`, `Bgra8Srgb`, `R8Unorm`, `Rg8Unorm`, `Rgba16Float`, `Depth32Float`, `Depth24Stencil8`
✅️完成 · 纹理格式（未压缩与深度）。**sRGB 与线性分开定义**，不做运行时自动转换。

```rust
Format::bitsPerPixel(self) -> u16
```
✅️完成

```rust
Format::bytesPerPixel(self) -> u32
```
✅️完成

```rust
Format::extentBytes(self, extent: (u32, u32)) -> u64
```
✅️完成

```rust
Format::isSrgb(self) -> bool
```
✅️完成

```rust
Format::isDepth(self) -> bool
```
✅️完成

```rust
Format::isColorRenderable(self) -> bool
```
✅️完成

```rust
bytesForBpp(extent: (u32, u32), bpp: u16) -> u64
```
✅️完成

```rust
struct TextureUsage(u32)
```
✅️完成 · 纹理用途。可以组合（同一次创建既当采样源又当渲染目标）。

```rust
const SAMPLED: Self = Self(1 << 0)
```
✅️完成

```rust
const RENDER_TARGET: Self = Self(1 << 1)
```
✅️完成

```rust
const STORAGE: Self = Self(1 << 2)
```
✅️完成

```rust
const TRANSFER_SRC: Self = Self(1 << 3)
```
✅️完成

```rust
const TRANSFER_DST: Self = Self(1 << 4)
```
✅️完成

```rust
TextureUsage::empty() -> Self
```
✅️完成

```rust
TextureUsage::union(self, other: Self) -> Self
```
✅️完成

```rust
TextureUsage::contains(self, other: Self) -> bool
```
✅️完成

```rust
TextureUsage::is_empty(self) -> bool
```
✅️完成

```rust
struct TextureDesc
```
成员：`extent`, `format`, `usage`, `mipLevels`, `samples`, `label`
✅️完成 · 创建纹理的描述。

```rust
TextureDesc::new2d(width: u32, height: u32, format: Format, usage: TextureUsage) -> Self
```
✅️完成

```rust
TextureDesc::withMips(mut self, levels: u32) -> Self
```
✅️完成

```rust
TextureDesc::withLabel(mut self, label: &'static str) -> Self
```
✅️完成

```rust
TextureDesc::validate(&self) -> Result<(), TextureError>
```
✅️完成

```rust
TextureDesc::totalBytes(&self) -> u64
```
✅️完成

```rust
mipLevelsForExtent(extent: (u32, u32, u32)) -> u32
```
✅️完成

```rust
enum TextureError
```
成员：`EmptyExtent`, `NoMipLevels`, `TooManyMipLevels`, `BadSampleCount`, `MultisampledWithMips`, `NoUsage`, `DepthWithoutRenderTarget`, `FormatNotRenderable`
✅️完成 · 纹理参数错误。

```rust
enum Filter
```
成员：`Nearest`, `Linear`
✅️完成 · 过滤方式。

```rust
enum AddressMode
```
成员：`ClampToEdge`, `Repeat`, `MirroredRepeat`, `ClampToBorder`
✅️完成 · 寻址模式。

```rust
struct SamplerDesc
```
成员：`magFilter`, `minFilter`, `mipmapMode`, `addressU`, `addressV`, `anisotropy`, `nearestOnlyForData`
✅️完成 · 采样器描述。按 `(filter, address, mipmap, anisotropy)` 缓存复用。

```rust
SamplerDesc::forData() -> Self
```
✅️完成

```rust
SamplerDesc::usesAnisotropy(&self) -> bool
```
✅️完成

```rust
rowPitch(rowBytes: u64, align: u64) -> u64
```
✅️完成

```rust
Format::vkFormat(self) -> i32
```
✅️完成

```rust
Format::vkAspect(self) -> u32
```
✅️完成

```rust
TextureUsage::vkBits(self, format: Format) -> u32
```
✅️完成

```rust
struct Texture
```
✅️完成 · 一张真实图像与它独占的显存（**不含视图**）。  建出来就占住 `allocated_bytes`：这张图不参与跨图子分配（那个归 `buffer::BufferArena` 管，图像的子分配要拼 `vkBindImageMemory2` 的别名规则，本仓还没到那一步）。

```rust
Texture::new(device: &Device, desc: TextureDesc) -> Result<Self, GpuError>
```
✅️完成

```rust
Texture::newDepth(device: &Device, extent: (u32, u32)) -> Result<Self, GpuError>
```
✅️完成

```rust
Texture::handle(&self) -> VkImage
```
✅️完成

```rust
Texture::desc(&self) -> &TextureDesc
```
✅️完成

```rust
Texture::allocatedBytes(&self) -> u64
```
✅️完成

```rust
Texture::view(&self, device: &Device, aspect: u32, mipLevels: u32) -> Result<TextureView, GpuError>
```
✅️完成

```rust
Texture::destroy(self, device: &Device)
```
✅️完成

```rust
struct TextureView
```
✅️完成 · 一张图像的视图（`VkImageView`）。  交换链图像也走这里：它们的 `VkImage` **不归调用方销毁**，所以 `TextureView` 只管视图本身， 谁持有图谁负责图的寿命——这条分界写进类型里，就不会出现「把交换链图一起 destroy」的惨案。

```rust
TextureView::create( device: &Device, image: VkImage, format: Format, aspect: u32, mipLevels: u32, ) -> Result<Self, GpuError>
```
✅️完成

```rust
TextureView::createWithVkFormat( device: &Device, image: VkImage, vkFormat: i32, aspect: u32, mipLevels: u32, ) -> Result<Self, GpuError>
```
✅️完成

```rust
TextureView::handle(&self) -> VkImageView
```
✅️完成

```rust
TextureView::vkFormat(&self) -> i32
```
✅️完成

```rust
TextureView::destroy(self, device: &Device)
```
✅️完成

```rust
struct Sampler
```
✅️完成 · 采样器（`VkSampler`）：过滤、铺排、各向异性的实体。  与 `SamplerDesc` 的关系是「描述 → 对象」：同描述可共用一份，缓存由上层按 `SamplerDesc` 的 `Hash` 做（本类型自己不做全局缓存——那会把销毁责任变得没人说得清）。

```rust
Sampler::create(device: &Device, desc: &SamplerDesc) -> Result<Self, GpuError>
```
✅️完成

```rust
Sampler::handle(&self) -> VkSampler
```
✅️完成

```rust
Sampler::destroy(self, device: &Device)
```
✅️完成

```rust
descriptorImage(view: &TextureView, sampler: &Sampler) -> VkDescriptorImageInfo
```
✅️完成

