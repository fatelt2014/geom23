// USD 符合性待核：未过契约 §21 三闸
//! 是什么：OH_NativeWindow（`libnative_window.so`）封装：拿一块可写图形缓冲并把像素送显。
//! 参数和返回：`NativeWindow::from_surface_id(u64) -> Option<Self>`；
//!   `present_rgba(pixels, row_bytes, w, h) -> i32`（0 = 成功，负数 = 失败阶段）。
//! 一般用法：`surface_id` 来自 ArkTS 侧 `XComponent.getXComponentSurfaceId()`；案例只管画像素，送显走这一条。
//! 用在案例：`geom23-demo-ohos` 的 `hello_window`，以及后续任何「CPU 画完直接上屏」的鸿蒙案例。
//! 公式：无。这一层只做 ABI：结构体逐字段对齐 NDK 头文件，`mmap` 与逐行拷贝在这里收口。
//! 核心思想：平台绑定归 SDK，案例不许自己写 `#[link]`——否则鸿蒙能力被某个案例私藏，第二个案例只能复制。
//!
//! 这是 M2 之前的「无 GPU」通路：先证明画面能上屏。接 `geom23-gpu` 之后本文件会被
//! surface / swapchain 抽象替换，但**签名保持不变**，案例不用改。

#![allow(non_camel_case_types)]

use std::ffi::c_void;

pub type OHNativeWindow = c_void;
pub type OHNativeWindowBuffer = c_void;

/// 与 `BufferHandle`（`buffer_handle.h`）逐字段对应。
///
/// 顺序不能改：`usage` 是 u64，前面 `format` 之后会有 4 字节填充，
/// Rust 的 `repr(C)` 会自动补，写反了会读到错误的 stride。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BufferHandle {
    pub fd: i32,
    pub width: i32,
    pub stride: i32,
    pub height: i32,
    pub size: i32,
    pub format: i32,
    pub usage: u64,
    pub vir_addr: *mut c_void,
    pub key: i32,
    pub phy_addr: u64,
    pub reserve_fds: u32,
    pub reserve_ints: u32,
}

#[repr(C)]
struct Rect {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

#[repr(C)]
struct Region {
    rects: *mut Rect,
    rect_number: i32,
}

#[link(name = "native_window")]
unsafe extern "C" {
    fn OH_NativeWindow_CreateNativeWindowFromSurfaceId(
        surface_id: u64,
        window: *mut *mut OHNativeWindow,
    ) -> i32;
    fn OH_NativeWindow_DestroyNativeWindow(window: *mut OHNativeWindow);
    fn OH_NativeWindow_NativeWindowRequestBuffer(
        window: *mut OHNativeWindow,
        buffer: *mut *mut OHNativeWindowBuffer,
        fence_fd: *mut i32,
    ) -> i32;
    fn OH_NativeWindow_NativeWindowFlushBuffer(
        window: *mut OHNativeWindow,
        buffer: *mut OHNativeWindowBuffer,
        fence_fd: i32,
        region: *const Region,
    ) -> i32;
    fn OH_NativeWindow_GetBufferHandleFromNative(
        buffer: *mut OHNativeWindowBuffer,
    ) -> *mut BufferHandle;
}

#[link(name = "c")]
unsafe extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}

const PROT_READ_WRITE: i32 = 0x1 | 0x2;
const MAP_SHARED: i32 = 0x01;

/// 由 ArkTS 侧 XComponent 提供的 `surfaceId` 打开的一块可写窗口。
pub struct NativeWindow {
    raw: *mut OHNativeWindow,
}

impl NativeWindow {
    /// `surface_id` 来自 ArkTS 的 `XComponent` 回调（`getXComponentSurfaceId()`）。
    pub fn from_surface_id(surface_id: u64) -> Option<Self> {
        let mut raw: *mut OHNativeWindow = std::ptr::null_mut();
        // SAFETY: 出参指针指向本地栈变量，函数成功时由系统写入有效句柄。
        let ret = unsafe { OH_NativeWindow_CreateNativeWindowFromSurfaceId(surface_id, &mut raw) };
        if ret != 0 || raw.is_null() {
            return None;
        }
        Some(Self { raw })
    }

    /// 申请一块缓冲，把 `pixels`（按行紧密排列，每行 `row_bytes`）拷进去并送显。
    ///
    /// `width` / `height` 是期望的画面尺寸，与缓冲实际几何不一致时按较小者裁剪。
    pub fn present_rgba(
        &self,
        pixels: *const u8,
        row_bytes: usize,
        width: u32,
        height: u32,
    ) -> i32 {
        if pixels.is_null() {
            return -1;
        }

        let mut buffer: *mut OHNativeWindowBuffer = std::ptr::null_mut();
        let mut fence_fd: i32 = -1;
        // SAFETY: 句柄有效；buffer / fence_fd 都是本地出参。
        let ret = unsafe {
            OH_NativeWindow_NativeWindowRequestBuffer(self.raw, &mut buffer, &mut fence_fd)
        };
        if ret != 0 || buffer.is_null() {
            return -2;
        }

        // SAFETY: buffer 由上面的 RequestBuffer 返回，句柄归系统所有，只读使用。
        let handle = unsafe { OH_NativeWindow_GetBufferHandleFromNative(buffer) };
        if handle.is_null() {
            return -3;
        }
        // SAFETY: handle 非空，且由系统在本次 buffer 生命周期内保持有效。
        let h = unsafe { *handle };

        let dst_stride = h.stride as usize;
        let copy_w = (width as usize).min(h.width as usize);
        let copy_h = (height as usize).min(h.height as usize);
        let bytes_per_row = copy_w * 4;

        // SAFETY: fd / size 来自系统给出的缓冲区描述；映射范围按 size 截断到必要长度。
        let mapped = unsafe {
            mmap(
                std::ptr::null_mut(),
                h.size as usize,
                PROT_READ_WRITE,
                MAP_SHARED,
                h.fd,
                0,
            )
        };
        if mapped as isize == -1 {
            return -4;
        }

        // 逐行拷贝：源是紧密排列，目标是 stride 对齐，长度不同不能整块 memcpy。
        // SAFETY: 映射区可写，写入范围 = stride × copy_h ≤ size。
        unsafe {
            let dst = mapped as *mut u8;
            for y in 0..copy_h {
                let src_row = pixels.add(y * row_bytes);
                let dst_row = dst.add(y * dst_stride);
                std::ptr::copy_nonoverlapping(src_row, dst_row, bytes_per_row);
            }
            munmap(mapped, h.size as usize);
        }

        let region = Region {
            rects: std::ptr::null_mut(),
            rect_number: 0,
        };
        // SAFETY: buffer 仍持有，region 指向本地栈变量且在调用期间有效。
        unsafe { OH_NativeWindow_NativeWindowFlushBuffer(self.raw, buffer, fence_fd, &region) }
    }
}

impl Drop for NativeWindow {
    fn drop(&mut self) {
        // SAFETY: 句柄由 CreateNativeWindowFromSurfaceId 创建，只在这里释放一次。
        unsafe { OH_NativeWindow_DestroyNativeWindow(self.raw) };
    }
}
