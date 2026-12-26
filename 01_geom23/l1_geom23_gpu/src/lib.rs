// 代码风格鸿蒙化
#![allow(non_snake_case)]
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：GPU 抽象层：屏蔽 Vulkan 与 GLES 差异，向上给 device、buffer、texture、pipeline、presenter。
//! 参数和返回：无导出函数；对外是一组顶层模块加 ffi、gles、compress 三个子树。
//! 一般用法：上层只依赖本 crate 的类型，函数指针由 ffi 在运行期加载。
//! 用在案例：3D 案例 的 GPU 视口

// GPU 内核全链路手写 Vulkan / EGL / GLES FFI（零第三方依赖），与 `geom23_platform`
// 同口径：Cargo.toml 把 `unsafe_code` 从 workspace 的 forbid 重写为 deny，
// 本 crate 整体放开 unsafe 块，同时保留 `unsafe_op_in_unsafe_fn = deny` 逼每个裸调用写 SAFETY。
#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod adapter;
pub mod allocator;
pub mod anim_eval;
pub mod backend;
pub mod buffer;
pub mod canvas2d;
pub mod caps;
pub mod command;
pub mod compress;
pub mod compute;
mod depth;
pub mod descriptor;
pub mod device;
pub mod diag;
pub mod dynamic_lib;
pub mod ffi;
pub mod gles;
pub mod gpu_info;
pub mod headless;
pub mod info;
pub mod mem;
pub mod native;
#[cfg(target_os = "windows")]
mod native_hidden;
pub mod instance;
pub mod pipeline;
pub mod presenter;
pub mod query;
pub mod scene;
pub mod shader;
pub mod surface;
pub mod swapchain;
pub mod sync;
mod targets;
pub mod texture;
pub(crate) mod triangle;

/// GPU 层的统一错误。
///
/// 是什么：三层后端（Vulkan / GLES / 将来的自研）共同的失败口径——**只回答「哪一类失败」**，
/// 具体码原样留在 [`GpuError::Vk`] 里，不翻译成文字（翻错一次就等于把真因藏起来）。
/// 参数：无（枚举）。
/// 返回：值本身。`Vk(i32)` 的 `i32` 就是 `ffi::vulkan::VkResult`（同一类型别名，不是另起一套命名）。
/// 用在哪：`Instance::new` / `enumerate_adapters` / `create_device` / `Surface::from_handle`
/// 的返回；上层的降级原因（`RenderOutcome::fallback`）由装配点从 [`GpuError::describe`] 取词。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuError {
  /// 本机没有这个后端：动态库打不开（`vulkan-1.dll` / `libGLESv2.so` 都不在）。
  NoRuntime,
  /// 运行库在，但入口返回了失败码（`vkCreateInstance` 等）。原样保留，别编文字。
  Vk(crate::ffi::vulkan::VkResult),
  /// 这一轮还没实现的能力（surface / swapchain / pipeline …），带一句「缺什么」。
  Unsupported(&'static str),
}

impl GpuError {
  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Option<i32>，可选值结果）
  // - 常见使用方法：`lib::code(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn code(&self) -> Option<i32> {
    match self {
      Self::Vk(code) => Some(*code),
      _ => None,
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`lib::describe(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn describe(&self) -> &'static str {
    match self {
      Self::NoRuntime => "找不到 GPU 运行库（vulkan-1.dll / libGLESv2.so 都打不开）",
      Self::Vk(_) => "Vulkan 入口返回了失败码",
      Self::Unsupported(why) => why,
    }
  }
}

impl core::fmt::Display for GpuError {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    match self {
      Self::Vk(code) => write!(f, "Vulkan 失败码 {code}（{}）", self.describe()),
      _ => f.write_str(self.describe()),
    }
  }
}

pub mod alias;
pub mod debug_ext;
pub mod mips;
pub mod shader_compile;
#[cfg(test)]
#[path = "../tests_src/lib__tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../tests_src/gl_lock.rs"]
pub(crate) mod glLock;
pub mod xr;
