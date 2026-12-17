// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GPU 呈现窗口之上的 UI 分层窗口。
//! 参数和返回：分层窗口的创建、透明叠加与命中透传。
//! 一般用法：只在需要「GPU 画面加独立 UI 层」时使用。
//! 用在案例：暂无

// Win32 类型名照抄头文件，与 `window.rs` 同一套约定。
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::ptr;
use std::sync::Once;

use super::window::{IntRect, PRESENT_REGION_CAP};

type HWND = *mut c_void;
type HDC = *mut c_void;
type HBITMAP = *mut c_void;
type HGDIOBJ = *mut c_void;
type HINSTANCE = *mut c_void;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
/// 点击穿透：弹层只贡献像素，鼠标事件一律落到下面的主窗口。
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SRCCOPY: u32 = 0x00CC_0020;
const BI_RGB: u32 = 0;
const DIB_RGB_COLORS: u32 = 0;
const ULW_ALPHA: u32 = 0x0000_0002;
const AC_SRC_OVER: u8 = 0;
const AC_SRC_ALPHA: u8 = 1;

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

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct SIZE {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    /// 负值 = 自上而下的行序（第 0 行在内存开头），与后缓冲的行序一致。
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [u32; 1],
}

#[repr(C)]
struct BLENDFUNCTION {
    BlendOp: u8,
    BlendFlags: u8,
    SourceConstantAlpha: u8,
    AlphaFormat: u8,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: *mut c_void,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> isize;
    fn DestroyWindow(hWnd: HWND) -> i32;
    fn IsWindow(hWnd: HWND) -> i32;
    fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> i32;
    fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        uFlags: u32,
    ) -> i32;
    fn GetDC(hWnd: HWND) -> HDC;
    fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    fn ClientToScreen(hWnd: HWND, lpPoint: *mut POINT) -> i32;
    fn UpdateLayeredWindow(
        hWnd: HWND,
        hdcDst: HDC,
        pptDst: *const POINT,
        psize: *const SIZE,
        hdcSrc: HDC,
        pptSrc: *const POINT,
        crKey: u32,
        pblend: *const BLENDFUNCTION,
        dwFlags: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BITMAPINFO,
        usage: u32,
        ppvBits: *mut *mut c_void,
        hSection: *mut c_void,
        offset: u32,
    ) -> HBITMAP;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn BitBlt(
        hdcDest: HDC,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: HDC,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn DeleteObject(ho: HGDIOBJ) -> i32;
    fn DeleteDC(hdc: HDC) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
}

/// 弹层的窗口过程：什么都不做，全部交回系统默认（它不响应鼠标、不抢焦点）。
unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    // SAFETY: 纯转发，句柄由系统传入。
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

static REGISTER_OVERLAY: Once = Once::new();

/// 一块弹层：一个窗口 + 一张 32 位 DIB，尺寸随矩形变。
struct Slot {
    hwnd: HWND,
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
    /// 上次摆放的屏幕坐标，位置没变就不发 `SetWindowPos`。
    pos: (i32, i32),
}

impl Slot {
    /// 建窗口与 DIB（`w × h` 物理像素）。
    ///
    /// # Safety
    ///
    /// `owner` 必须是有效窗口句柄，且在当前线程上。
    unsafe fn create(owner: HWND, w: i32, h: i32) -> Option<Self> {
        REGISTER_OVERLAY.call_once(|| {
            // SAFETY: 模块句柄恒有效，类名字符串以 NUL 结尾并在调用期间存活。
            unsafe {
                let hinstance = GetModuleHandleW(ptr::null());
                let class: Vec<u16> = "Geom23UiOverlay"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let wc = WNDCLASSW {
                    style: 0,
                    lpfnWndProc: Some(overlay_proc),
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
        // SAFETY: 类已注册；owner 有效，弹层归 owner 所有（owner 最小化/销毁时一起走）。
        unsafe {
            let hinstance = GetModuleHandleW(ptr::null());
            let class: Vec<u16> = "Geom23UiOverlay"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let title: Vec<u16> = std::iter::once(0).collect();
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                w,
                h,
                owner,
                ptr::null_mut(),
                hinstance,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE
            let mut slot = Self {
                hwnd,
                mem_dc: ptr::null_mut(),
                bitmap: ptr::null_mut(),
                old_bitmap: ptr::null_mut(),
                bits: ptr::null_mut(),
                w: 0,
                h: 0,
                pos: (i32::MIN, i32::MIN),
            };
            if !slot.resize(w, h) {
                DestroyWindow(hwnd);
                return None;
            }
            Some(slot)
        }
    }

    /// 换一张 `w × h` 的 DIB，旧的全部释放。
    ///
    /// # Safety
    ///
    /// 句柄全部由本结构持有，替换前没有任何 DC 还在用旧位图。
    unsafe fn resize(&mut self, w: i32, h: i32) -> bool {
        if self.w == w && self.h == h && !self.bitmap.is_null() {
            return true;
        }
        unsafe {
            if !self.mem_dc.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                DeleteObject(self.bitmap);
                DeleteDC(self.mem_dc);
                self.mem_dc = ptr::null_mut();
                self.bitmap = ptr::null_mut();
                self.bits = ptr::null_mut();
            }
            let screen = GetDC(ptr::null_mut());
            if screen.is_null() {
                return false;
            }
            let mem_dc = CreateCompatibleDC(screen);
            ReleaseDC(ptr::null_mut(), screen);
            if mem_dc.is_null() {
                return false;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [0],
            };
            let mut bits: *mut c_void = ptr::null_mut();
            let bitmap =
                CreateDIBSection(mem_dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(mem_dc);
                return false;
            }
            let old = SelectObject(mem_dc, bitmap);
            self.mem_dc = mem_dc;
            self.bitmap = bitmap;
            self.old_bitmap = old;
            self.bits = bits as *mut u8;
            self.w = w;
            self.h = h;
            true
        }
    }

    /// 从 `src` 的 `rect` 取像素，盖上弹层并摆到 `screen` 位置。
    ///
    /// # Safety
    ///
    /// `src` 必须是当前线程上有效的设备上下文，且至少覆盖 `rect`。
    unsafe fn show(&mut self, src: HDC, rect: IntRect, screen: (i32, i32)) -> bool {
        unsafe {
            if !self.resize(rect.w, rect.h) {
                return false;
            }
            if BitBlt(
                self.mem_dc,
                0,
                0,
                rect.w,
                rect.h,
                src,
                rect.x,
                rect.y,
                SRCCOPY,
            ) == 0
            {
                return false;
            }
            // GDI 画出来的是不透明像素：整块 alpha 拉满，不在矩形内的部分才透明。
            if !self.bits.is_null() {
                let count = (self.w as isize) * (self.h as isize);
                let bits = self.bits;
                for i in 0..count {
                    *bits.offset(i * 4 + 3) = 255;
                }
            }
            if self.pos != screen {
                SetWindowPos(
                    self.hwnd,
                    ptr::null_mut(),
                    screen.0,
                    screen.1,
                    rect.w,
                    rect.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                self.pos = screen;
            }
            let dst = POINT {
                x: screen.0,
                y: screen.1,
            };
            let size = SIZE {
                cx: rect.w,
                cy: rect.h,
            };
            let srcpt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA,
            };
            let desktop = GetDC(ptr::null_mut());
            if desktop.is_null() {
                return false;
            }
            let ok = UpdateLayeredWindow(
                self.hwnd,
                desktop,
                &dst,
                &size,
                self.mem_dc,
                &srcpt,
                0,
                &blend,
                ULW_ALPHA,
            );
            ReleaseDC(ptr::null_mut(), desktop);
            ok != 0
        }
    }

    /// 收起来（窗口留着，下次直接复用）。
    ///
    /// # Safety
    ///
    /// `hwnd` 由本结构持有。
    unsafe fn hide(&mut self) {
        if !self.hwnd.is_null() {
            // SAFETY: 句柄有效；`SWP_NOMOVE` 保持位置，尺寸交给下次 `show` 定。
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                ShowWindow(self.hwnd, 0); // SW_HIDE
            }
            self.pos = (i32::MIN, i32::MIN);
        }
    }

    /// 销毁窗口与 DIB。
    ///
    /// # Safety
    ///
    /// 句柄有效且本线程持有。
    unsafe fn destroy(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() {
                SelectObject(self.mem_dc, self.old_bitmap);
                DeleteObject(self.bitmap);
                DeleteDC(self.mem_dc);
                self.mem_dc = ptr::null_mut();
                self.bitmap = ptr::null_mut();
                self.bits = ptr::null_mut();
            }
            if !self.hwnd.is_null() {
                if IsWindow(self.hwnd) != 0 {
                    DestroyWindow(self.hwnd);
                }
                self.hwnd = ptr::null_mut();
            }
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        // SAFETY: 句柄全部由本结构创建，此刻无人使用。
        unsafe { self.destroy() };
    }
}

/// 四块弹层的集合（容量与 `PRESENT_REGION_CAP` 对齐）。
pub(super) struct Overlays {
    slots: [Option<Slot>; PRESENT_REGION_CAP],
}

impl Overlays {
    /// 空集合：一块都没建。
    pub(super) const fn new() -> Self {
        Self {
            slots: [const { None }; PRESENT_REGION_CAP],
        }
    }

    /// 按本帧的矩形把弹层摆好；`regions` 里的 `None` / 空矩形＝这块收起。
    ///
    /// 参数：`owner` 主窗口（定客户区原点、也做弹层的所有者）；`src` 画着 UI 的后缓冲 DC；
    ///   `regions` 物理像素、客户区坐标。
    /// 返回：成功贴出的块数（0 表示这一帧弹层全收起）。
    ///
    /// # Safety
    ///
    /// 必须在主窗口所在线程调用，`src` 在这一帧内有效。
    pub(super) unsafe fn apply(
        &mut self,
        owner: HWND,
        src: HDC,
        regions: &[Option<IntRect>; PRESENT_REGION_CAP],
    ) -> usize {
        // SAFETY: owner 有效。
        let mut origin = POINT { x: 0, y: 0 };
        unsafe { ClientToScreen(owner, &mut origin) };
        let mut shown = 0;
        for (i, region) in regions.iter().enumerate() {
            let rect = region.filter(|r| !r.is_empty());
            match rect {
                Some(rect) => {
                    if self.slots[i].is_none() {
                        // SAFETY: owner 有效，尺寸取自本帧矩形。
                        self.slots[i] = unsafe { Slot::create(owner, rect.w, rect.h) };
                    }
                    let screen = (origin.x + rect.x, origin.y + rect.y);
                    if let Some(slot) = self.slots[i].as_mut()
                        && unsafe { slot.show(src, rect, screen) }
                    {
                        shown += 1;
                    }
                }
                None => {
                    if let Some(slot) = self.slots[i].as_mut() {
                        // SAFETY: 句柄由 slot 持有。
                        unsafe { slot.hide() };
                    }
                }
            }
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_region_cap_matches_present_regions() {
        assert_eq!(PRESENT_REGION_CAP, 4);
    }

    #[test]
    fn new_overlays_have_no_windows() {
        let o = Overlays::new();
        assert!(o.slots.iter().all(|s| s.is_none()));
    }
}
