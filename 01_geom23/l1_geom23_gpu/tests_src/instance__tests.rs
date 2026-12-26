//! 本文件是 `01_geom23_sdk/gpu/src/instance.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../test/geom23-gpu/src/instance__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

/// 没有运行库时必须给 `NoRuntime`，且**不 panic**——这是 CI 上唯一能跑的失败路径。
#[test]
fn missing_runtime_reports_no_runtime() {
  let err = Instance::newWithCandidates("geom23 测试", &["definitely-not-vulkan-xyz"])
    .err()
    .expect("不存在的库名不可能建成实例");
  assert_eq!(err, GpuError::NoRuntime);
}

/// 应用名非法（含 NUL）要报 `Unsupported`，不是 panic。
#[test]
fn app_name_with_nul_is_rejected() {
  // 用一个存在的库名也行不通——先把 NUL 校验收口在 `CString::new` 之前。
  // 这里直接测错误类型：库名不存在会先短路成 `NoRuntime`，所以用默认候选。
  if Library::openFirst(RUNTIME_CANDIDATES).is_err() {
    // 本机没驱动：这条路径测不到，跳过（CI 上就是这种情形）。
    return;
  }
  let err = Instance::new("含\u{0}零的应用名").err().expect("含 NUL 应失败");
  assert_eq!(err, GpuError::Unsupported("应用名含 NUL 字节"));
}

/// 本机有驱动时建实例要成功，并给出可销毁的真实句柄。
///
/// 本机有 `vulkan-1.dll`；CI 不一定有，所以没有驱动时**跳过而不是失败**。
#[test]
fn instance_builds_when_runtime_exists() {
  if Library::openFirst(RUNTIME_CANDIDATES).is_err() {
    return;
  }
  let instance = Instance::new("geom23 测试").expect("有运行库时应能建实例");
  assert!(!instance.handle().is_null());
  instance.destroy();
}

/// 本机探针：`GEOM23_GPU_PROBE=1` 时打印真驱动读数（CI 不设这个变量，默认什么都不做）。
///
/// 这条测试的存在理由是「结构体字节数断言只能证明我没改字段，证明不了字段对不对」——
/// 真驱动填一遍、把读出来的值打出来，才算验过。
#[test]
fn probe_local_adapters_when_asked() {
  if std::env::var("GEOM23_GPU_PROBE").as_deref() != Ok("1") {
    return;
  }
  let instance = Instance::new("geom23 探针").expect("探针要求本机有 Vulkan");
  let adapters = instance.enumerateAdapters().expect("枚举失败");
  println!("adapters: {}", adapters.len());
  for (index, adapter) in adapters.iter().enumerate() {
    let (major, minor, patch) = adapter.apiVersion();
    println!(
      "#{index} {} | {} | Vulkan {major}.{minor}.{patch} | vendor 0x{:04X} device 0x{:04X} driver 0x{:08X}",
      adapter.name(),
      adapter.kind().label(),
      adapter.vendorId(),
      adapter.deviceId(),
      adapter.info().driverVersion,
    );
  }
  if let Some(adapter) = adapters.first() {
    let device = adapter.createDevice().expect("建设备失败");
    println!(
      "device: ok · graphics family {} · queue family {}",
      device.graphicsFamily(),
      device.queue().family()
    );
    device.destroy();
  }
  instance.destroy();
  println!("probe: done");
}
