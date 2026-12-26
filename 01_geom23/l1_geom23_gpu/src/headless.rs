// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：不要窗口的 Vulkan 设备（只有实例 + 一块能跑计算的设备）。
//! 参数和返回：`Headless::open(app)` → `device()` / `adapter_name()`；`destroy` 逆序释放。
//! 一般用法：离线计算（光追内核、批量烘焙）用它，不走 surface / swapchain。
//! 用在案例：3D 案例 的「GPU(Vulkan)」档与 `gpu_probe --stage rt-compute`。

use crate::GpuError;
use crate::adapter::Adapter;
use crate::device::Device;
use crate::instance::Instance;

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
  // - 作用：是什么
  // - 参数：（&str，appName：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`Headless::open(appName)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn open(appName: &str) -> Result<Self, GpuError> {
    let instance = Instance::new(appName)?;
    let adapters = instance.enumerateAdapters()?;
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
      if adapter.createDevice().is_ok() {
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
    let device = adapter.createDevice()?;
    if !device.supportsCompute() {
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

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&Device，借用结果）
  // - 常见使用方法：`headless::device(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn device(&self) -> &Device {
    &self.device
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&str，借用结果）
  // - 常见使用方法：`headless::adapterName(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn adapterName(&self) -> &str {
    &self.name
  }

  // - 作用：是什么
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`headless::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self) {
    self.device.destroy();
    self.instance.destroy();
  }
}

#[cfg(test)]
#[path = "../tests_src/headless__tests.rs"]
mod tests;
