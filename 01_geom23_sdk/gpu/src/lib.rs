// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 抽象层：屏蔽 Vulkan 与 GLES 差异，向上给 device、buffer、texture、pipeline、presenter。
//! 参数和返回：无导出函数；对外是一组顶层模块加 ffi、gles、compress 三个子树。
//! 一般用法：上层只依赖本 crate 的类型，函数指针由 ffi 在运行期加载。
//! 用在案例：3D 案例 的 GPU 视口

#![deny(unsafe_op_in_unsafe_fn)]

pub mod adapter;
pub mod anim_eval;
pub mod allocator;
pub mod backend;
pub mod buffer;
pub mod caps;
pub mod command;
pub mod compute;
pub mod compress;
pub mod descriptor;
pub mod device;
mod depth;
pub mod ffi;
pub mod gles;
pub mod headless;
pub mod info;
pub mod instance;
pub mod pipeline;
pub mod presenter;
pub mod query;
pub mod scene;
pub mod shader;
pub(crate) mod triangle;
pub mod surface;
mod targets;
pub mod swapchain;
pub mod sync;
pub mod texture;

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
    /// 是什么：取出 Vulkan 错误码（没有码的变体给 `None`）。
    /// 参数：无。
    /// 返回：`Some(code)` / `None`。
    /// 用在哪：探针与日志里想「把码写进一行」时；面板文案不要用码，用 [`Self::describe`]。
    pub fn code(&self) -> Option<i32> {
        match self {
            Self::Vk(code) => Some(*code),
            _ => None,
        }
    }

    /// 是什么：给人看的一句话（面板第 4 行、控制台降级原因）。
    /// 参数：无。
    /// 返回：`&'static str`（全部是常量，不分配）。
    /// 用在哪：`RenderOutcome::fallback` 的取值来源。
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 三种失败的文案与码要分得开：面板上「没装驱动」与「驱动报错」是两条修复路径。
    #[test]
    fn gpu_error_variants_are_distinguishable() {
        assert_eq!(GpuError::NoRuntime.code(), None);
        assert_eq!(GpuError::Unsupported("surface 未实现").code(), None);
        assert_eq!(GpuError::Vk(-3).code(), Some(-3));
        assert!(!GpuError::NoRuntime.describe().is_empty());
        assert_eq!(GpuError::Unsupported("surface 未实现").describe(), "surface 未实现");
        // Display 要带上码，不然日志里只剩一句「失败了」。
        assert!(format!("{}", GpuError::Vk(-7)).contains("-7"));
    }
}
pub mod alias;
pub mod debug_ext;
pub mod mips;
pub mod shader_compile;
pub mod xr;
