// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：给「无窗口离屏 GPU 出图」用的隐藏宿主窗口（只提供 HWND / 客户区尺寸，不上屏、不显示）。
//! 参数和返回：`HiddenWindow::new(w, h)` 返回持句柄的 RAII 对象；`handle()` 取 HWND，`set_size` 换尺寸。
//! 一般用法：Vulkan 交换链没有纯离屏模式，设备层在无窗口时向平台层要一只隐藏窗口即可。
//! 用在案例：离屏光栅 / 视口取证（21_ui_components 的内嵌视口、headless 导出）。

#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::ptr;
use std::sync::Once;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;

const WS_POPUP: u32 = 0x8000_0000;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;

#[repr(C)]
struct WNDCLASSW {
  style: u32,
  lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
  cbClsExtra: i32,
  cbWndExtra: i32,
  hInstance: HINSTANCE,
  hIcon: *mut c_void,
  hCursor: *mut c_void,
  hbrBackground: *mut c_void,
  lpszMenuName: *const u16,
  lpszClassName: *const u16,
}

#[link(name = "user32")]
unsafe extern "system" {
  fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
  fn RegisterClassW(class: *const WNDCLASSW) -> u16;
  fn CreateWindowExW(
    ex_style: u32,
    class_name: *const u16,
    window_name: *const u16,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: HWND,
    menu: *mut c_void,
    instance: HINSTANCE,
    param: *mut c_void,
  ) -> HWND;
  fn DestroyWindow(hwnd: HWND) -> i32;
  fn SetWindowPos(hwnd: HWND, insert_after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
  fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
}

static REGISTER_HIDDEN: Once = Once::new();

unsafe extern "system" fn hiddenProc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
  // 隐藏窗口不处理业务消息，全部交回系统默认过程，避免销毁/尺寸消息被吞。
  unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// 无显示、无任务栏图标的宿主窗口；活着期间提供合法 HWND 供 Vulkan 交换链绑定。
pub struct HiddenWindow {
  hwnd: HWND,
}

impl HiddenWindow {
  // - 作用：建一只 w × h 物理像素的
  // - 参数：（u32，w：整数）；（u32，h：整数）
  // - 返回：（Option<Self>，可选值结果）
  // - 常见使用方法：`hidden::new(w, h)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(w: u32, h: u32) -> Option<Self> {
    let w = w.max(1) as i32;
    let h = h.max(1) as i32;
    REGISTER_HIDDEN.call_once(|| {
      // SAFETY: 模块句柄恒有效；类名以 NUL 结尾且在调用期间存活。
      unsafe {
        let hinstance = GetModuleHandleW(ptr::null());
        let class: Vec<u16> = "Geom23HiddenGpuWindow"
          .encode_utf16()
          .chain(std::iter::once(0))
          .collect();
        let wc = WNDCLASSW {
          style: 0,
          lpfnWndProc: Some(hiddenProc),
          cbClsExtra: 0,
          cbWndExtra: 0,
          hInstance: hinstance,
          hIcon: ptr::null_mut(),
          hCursor: ptr::null_mut(),
          hbrBackground: ptr::null_mut(),
          lpszMenuName: ptr::null(),
          lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
      }
    });
    // SAFETY: 类已注册；不调用 ShowWindow，窗口不会出现在桌面/任务栏上。
    unsafe {
      let hinstance = GetModuleHandleW(ptr::null());
      let class: Vec<u16> = "Geom23HiddenGpuWindow"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
      let title: Vec<u16> = std::iter::once(0).collect();
      let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        w,
        h,
        ptr::null_mut(),
        ptr::null_mut(),
        hinstance,
        ptr::null_mut(),
      );
      if hwnd.is_null() {
        return None;
      }
      Some(Self { hwnd })
    }
  }

  // - 作用：原生窗口句柄
  // - 参数：（&self，self：借用）
  // - 返回：（isize，整数结果）
  // - 常见使用方法：`hidden::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> isize {
    self.hwnd as isize
  }

  pub fn setSize(&self, w: u32, h: u32) {
    // SAFETY: hwnd 由 Self 持有且有效；只改尺寸，不移动/不抢焦点。
    unsafe {
      SetWindowPos(
        self.hwnd,
        ptr::null_mut(),
        0,
        0,
        w.max(1) as i32,
        h.max(1) as i32,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
      );
    }
  }
}

impl Drop for HiddenWindow {
  fn drop(&mut self) {
    if !self.hwnd.is_null() {
      // SAFETY: hwnd 由 Self 独占持有，且在本线程创建/销毁。
      unsafe {
        DestroyWindow(self.hwnd);
      }
      self.hwnd = ptr::null_mut();
    }
  }
}
