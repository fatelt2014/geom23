// USD 符合性待核：未过契约 §21 三闸
//! 是什么：系统信息采集的统一出口：时间、CPU、内存、GPU、屏幕。
//! 参数和返回：TimeInfo、LocalTime、CpuInfo、MemoryInfo 等数据结构；各子模块提供采样函数。
//! 一般用法：引擎的遥测面板只读这里，不在案例里各写一份系统调用。
//! 用在案例：3D 案例 的性能面板

pub mod cpu;
pub mod gpu;
pub mod memory;
pub mod screen;
pub mod time;

/// 采样节奏的**代码形态**：上表每一行在这里只有一个数字。
///
/// `cpu::SAMPLE_INTERVAL` / `memory::SAMPLE_INTERVAL` / `gpu::SAMPLE_INTERVAL`
/// 都从这几个常量派生。改节奏就改这里并同步上表，
/// 不许在采样器里另写一个 `from_millis(...)`。
pub const CPU_SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// 内存采样间隔，见 [`CPU_SAMPLE_INTERVAL`]。
pub const MEMORY_SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// GPU 利用率采样间隔：PDH / 驱动计数器本身就是秒级统计。
pub const GPU_SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1000);
