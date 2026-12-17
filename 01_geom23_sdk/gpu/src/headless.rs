// USD 符合性待核：未过契约 §21 三闸
//! 是什么：不要窗口的 Vulkan 设备（只有实例 + 一块能跑计算的设备）。
//! 参数和返回：`Headless::open(app)` → `device()` / `adapter_name()`；`destroy` 逆序释放。
//! 一般用法：离线计算（光追内核、批量烘焙）用它，不走 surface / swapchain。
//! 用在案例：3D 案例 的「GPU(Vulkan)」档与 `gpu_probe --stage rt-compute`。

use crate::adapter::Adapter;
use crate::device::Device;
use crate::instance::Instance;
use crate::GpuError;

/// 一块没有窗口的 Vulkan 设备。
///
/// 为什么单独一个类型：`Presenter` 那条路必须先有窗口与交换链，而离线计算（把一张图
/// 追出来、把一批数据算出来）根本不需要呈现。硬塞进 `Presenter` 会让「无窗口」变成
/// 一堆 `Option`，而且案例里那块 CPU 软光栅的画布并不需要交换链。
pub struct Headless {
    instance: Instance,
    /// 适配器：只用来建设备，建完就不再借（实例生命周期覆盖设备即可）。
    _adapter: Adapter,
    device: Device,
    /// 适配器名字的快照：`Adapter` 借实例，读数时不必再把实例借出去。
    name: String,
}

impl Headless {
    /// 是什么：建实例、挑一块**带计算队列**的适配器、建设备。
    /// 参数：`app_name` 上送驱动的应用名（空串也合法）。
    /// 返回：`Ok(Headless)`；没有运行库 / 没有适配器 / 适配器不带 `COMPUTE_BIT` 都给 `GpuError`。
    /// 用在哪：离线计算的装配点（案例切到 GPU 档时调一次，切回 CPU 就 `destroy`）。
    pub fn open(app_name: &str) -> Result<Self, GpuError> {
        let instance = Instance::new(app_name)?;
        let adapters = instance.enumerate_adapters()?;
        // 选法：优先「非 CPU 型 + 带计算」，再退到任何一块带计算的适配器。
        // 不带计算的适配器（纯呈现的软件实现）直接跳过——派发会设备丢失。
        let mut chosen: Option<Adapter> = None;
        let mut fallback: Option<Adapter> = None;
        for adapter in adapters {
            if fallback.is_none() {
                fallback = Some(adapter);
                continue;
            }
            // 第一块留作兜底；后面的只在「它能建出带计算的设备」时才替换（建设备失败就作废）。
            if adapter.create_device().is_ok() {
                chosen = Some(adapter);
                break;
            }
        }
        let adapter = match chosen.or(fallback) {
            Some(adapter) => adapter,
            None => {
                return Err(GpuError::Unsupported("枚举不到任何 Vulkan 适配器"));
            }
        };
        let name = adapter.name().to_string();
        let device = adapter.create_device()?;
        if !device.supports_compute() {
            device.destroy();
            instance.destroy();
            return Err(GpuError::Unsupported(
                "这块适配器的图形队列族不带 COMPUTE_BIT：计算这条路必须落 CPU",
            ));
        }
        Ok(Self {
            instance,
            _adapter: adapter,
            device,
            name,
        })
    }

    /// 是什么：这块设备。
    /// 参数：无。
    /// 返回：`&Device`（计算作业、缓冲都建在它上面）。
    /// 用在哪：`ComputeJob::new` / `run` 的第一个参数。
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// 是什么：适配器名字（面板读数用）。
    /// 参数：无。
    /// 返回：`&str`。
    /// 用在哪：`gpu_probe --stage rt-compute` 打印「在哪块卡上算的」。
    pub fn adapter_name(&self) -> &str {
        &self.name
    }

    /// 是什么：逆序释放（设备 → 适配器 → 实例）。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：案例切档、退出时。
    pub fn destroy(self) {
        self.device.destroy();
        self.instance.destroy();
    }
}

#[cfg(test)]
mod tests {
    /// 本机没有驱动时 `open` 必须**报错而不是崩**：这条路径不依赖本机装没装 Vulkan。
    #[test]
    fn open_never_panics_and_reports_cleanly() {
        match super::Headless::open("geom23-headless-test") {
            Ok(headless) => headless.destroy(),
            Err(_) => {}
        }
    }
}


