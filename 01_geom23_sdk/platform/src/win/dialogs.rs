// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Win32 的**系统对话框**——目前只有「选择文件夹」（`IFileOpenDialog` + `FOS_PICKFOLDERS`）。
//! 参数和返回：`pick_folder(title, owner)` → 选中的绝对路径；用户取消 / COM 起不来 / 非文件系统项 → `None`。
//! 一般用法：`platform::dialogs::pick_folder(..)`——**只在用户点了某颗按钮时调**，不在主循环里弹：
//!   `Show` 是模态的，它会自己跑消息泵，调用线程的帧循环到这就停住了（点完才继续）。
//! 用在案例：`geom23-demo-model-io` 的「导入 / 导出」八颗按钮（导出选落点、导入选来源）。
//!
//! ## 为什么手写 COM
//!
//! 本仓零三方依赖（`egui` 是唯一白名单），选文件夹这件事只用得上 `CLSID_FileOpenDialog`
//! 的四个调用（`SetOptions` / `SetTitle` / `Show` / `GetResult`）+ `IShellItem::GetDisplayName`。
//! 为一个对话框拖进一整套 shell 绑定不值得，所以这里按 COM 的 ABI 直接排 vtable。
//!
//! **vtable 下标是这份文件里唯一「写错就崩」的东西**，全部逐条注明（`IModalWindow` 在
//! `IUnknown` 之后占 1 槽，`IFileDialog` 26 槽，`IFileOpenDialog` 再 2 槽）。

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use super::ffi::HWND;
use super::wide_str;

/// COM 的 16 字节 GUID（`uuidof` 的 C 布局：`u32 / u16 / u16 / [u8; 8]`）。
#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

/// `CLSID_FileOpenDialog`（`{DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7}`）。
const CLSID_FILE_OPEN_DIALOG: Guid = Guid {
    d1: 0xDC1C_5A9C,
    d2: 0xE88A,
    d3: 0x4DDE,
    d4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
};

/// `IID_IFileOpenDialog`（`{D57C7288-D4AD-4768-BE02-9D969532D960}`）。
const IID_IFILE_OPEN_DIALOG: Guid = Guid {
    d1: 0xD57C_7288,
    d2: 0xD4AD,
    d3: 0x4768,
    d4: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60],
};

/// 进程内组件（`CLSCTX_INPROC_SERVER`）：文件对话框是 shell 的进程内对象。
const CLSCTX_INPROC_SERVER: u32 = 0x1;
/// 单线程套间（`COINIT_APARTMENTTHREADED`）：文件对话框要求 STA。
const COINIT_APARTMENTTHREADED: u32 = 0x2;
/// `CoInitializeEx` 的「本线程已经是另一种套间」：不算失败，对话框照样能弹。
const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;

/// `FOS_PICKFOLDERS`：选的是文件夹，不是文件。
const FOS_PICKFOLDERS: u32 = 0x0000_0020;
/// `FOS_FORCEFILESYSTEM`：只让选文件系统里的真路径（否则可能给出「文档库」这类壳命名空间）。
const FOS_FORCEFILESYSTEM: u32 = 0x0000_0040;
/// `FOS_PATHMUSTEXIST`：路径必须真实存在。
const FOS_PATHMUSTEXIST: u32 = 0x0000_0800;
/// `SIGDN_FILESYSPATH`：`IShellItem::GetDisplayName` 要一条盘符路径。
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;

// ---------------------------------------------------------------- vtable 下标

/// `IUnknown::Release`。
const VT_RELEASE: usize = 2;
/// `IModalWindow::Show`（`IUnknown` 之后第 1 槽）。
const VT_SHOW: usize = 3;
/// `IFileDialog::SetOptions`（`IModalWindow::Show` 之后第 4 个方法：SetFileTypes 0、SetFileTypeIndex 1、
/// GetFileTypeIndex 2、Advise 3、Unadvise 4、SetOptions 5 → 3 + 6 = 9）。
const VT_SET_OPTIONS: usize = 9;
/// `IFileDialog::GetOptions`（`SetOptions` 的下一槽）。
const VT_GET_OPTIONS: usize = 10;
/// `IFileDialog::SetTitle`（`GetCurrentSelection` 与 `SetFileName` 之间：3 + 8 + 6 = 17）。
const VT_SET_TITLE: usize = 17;
/// `IFileDialog::GetResult`（`SetFileNameLabel` 的下一槽）。
const VT_GET_RESULT: usize = 20;
/// `IShellItem::GetDisplayName`（`IUnknown` 3 槽 + BindToHandler 1 + GetParent 1 = 5）。
const VT_GET_DISPLAY_NAME: usize = 5;

// ---------------------------------------------------------------- 函数指针形状

type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
type ShowFn = unsafe extern "system" fn(*mut c_void, HWND) -> i32;
type SetOptionsFn = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type GetOptionsFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
type SetTitleFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
type GetResultFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
type GetDisplayNameFn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(pv_reserved: *mut c_void, co_init: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const Guid,
        p_unk_outer: *mut c_void,
        cls_context: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
    fn CoTaskMemFree(pv: *mut c_void);
}

/// 取 COM 对象 vtable 的第 `index` 个方法地址。
///
/// SAFETY：`this` 必须是活的 COM 接口指针（它的第一个字段就是 vtable 指针）。
/// 下标必须落在该接口声明的方法范围内——越界取到的是别人的函数，调用即崩。
unsafe fn method(this: *mut c_void, index: usize) -> *const c_void {
    let vtable = unsafe { *(this as *const *const *const c_void) };
    unsafe { *vtable.add(index) }
}

/// `IUnknown::Release`（空指针安全：COM 允许 `Release(NULL)`？不，这里由调用处保证非空）。
///
/// SAFETY：`this` 是活的接口指针；调用后不可再使用它。
unsafe fn release(this: *mut c_void) {
    if this.is_null() {
        return;
    }
    let f: ReleaseFn = unsafe { std::mem::transmute(method(this, VT_RELEASE)) };
    unsafe { f(this) };
}

/// 弹一次「选择文件夹」。返回用户选的绝对路径；取消 / 出错都是 `None`。
///
/// `owner` 是父窗口句柄（`0` = 无父窗，对话框可以跑到别的窗口后面去）。
pub fn pick_folder(title: &str, owner: HWND) -> Option<PathBuf> {
    // SAFETY: 无参数调用；返回 S_OK / S_FALSE 都要配一次 CoUninitialize，
    // 返回 RPC_E_CHANGED_MODE 表示线程已在自己管套间，此时**不许**再 Uninitialize。
    let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
    let owned = hr >= 0;
    if hr < 0 && hr != RPC_E_CHANGED_MODE {
        return None;
    }
    // SAFETY: 对话框在本次 COM 初始化期间使用，返回前已全部 Release。
    let picked = unsafe { run_dialog(title, owner) };
    if owned {
        // SAFETY: 与上面成功的 CoInitializeEx 成对。
        unsafe { CoUninitialize() };
    }
    picked
}

/// SAFETY：调用线程已初始化 COM（`pick_folder` 保证）。
unsafe fn run_dialog(title: &str, owner: HWND) -> Option<PathBuf> {
    let mut dialog: *mut c_void = std::ptr::null_mut();
    // SAFETY: 两个 GUID 都指向 `'static` 常量；`dialog` 是本地可写指针。
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_FILE_OPEN_DIALOG,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IFILE_OPEN_DIALOG,
            &mut dialog,
        )
    };
    if hr < 0 || dialog.is_null() {
        return None;
    }

    // 选项：保留系统默认（含「不许选不存在的项」等），再叠三条我们必须的。
    let mut options: u32 = 0;
    let get_options: GetOptionsFn = unsafe { std::mem::transmute(method(dialog, VT_GET_OPTIONS)) };
    // SAFETY: `dialog` 是活的 IFileDialog；`options` 是本地可写 u32。
    if unsafe { get_options(dialog, &mut options) } >= 0 {
        options |= FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
        let set_options: SetOptionsFn =
            unsafe { std::mem::transmute(method(dialog, VT_SET_OPTIONS)) };
        // SAFETY: 同上；按位或过的掩码是合法的 FILEOPENDIALOGOPTIONS。
        unsafe { set_options(dialog, options) };
    }

    if !title.is_empty() {
        let wide = wide_str(title);
        let set_title: SetTitleFn = unsafe { std::mem::transmute(method(dialog, VT_SET_TITLE)) };
        // SAFETY: `wide` 以 NUL 结尾且活到调用结束；对话框会自己拷一份。
        unsafe { set_title(dialog, wide.as_ptr()) };
    }

    let show: ShowFn = unsafe { std::mem::transmute(method(dialog, VT_SHOW)) };
    // SAFETY: `owner` 可以是 0（无父窗）；`Show` 是模态的，返回时对话框已关。
    let hr = unsafe { show(dialog, owner) };
    if hr < 0 {
        // 取消也走这条（`HRESULT_FROM_WIN32(ERROR_CANCELLED)`）：不是错误，就是没选。
        unsafe { release(dialog) };
        return None;
    }

    let mut item: *mut c_void = std::ptr::null_mut();
    let get_result: GetResultFn = unsafe { std::mem::transmute(method(dialog, VT_GET_RESULT)) };
    // SAFETY: `dialog` 活着；`item` 是本地可写指针，成功后由我们 Release。
    let hr = unsafe { get_result(dialog, &mut item) };
    let mut picked = None;
    if hr >= 0 && !item.is_null() {
        let get_display_name: GetDisplayNameFn =
            unsafe { std::mem::transmute(method(item, VT_GET_DISPLAY_NAME)) };
        let mut raw: *mut u16 = std::ptr::null_mut();
        // SAFETY: `item` 是活的 IShellItem；`raw` 成功后是 CoTaskMemAlloc 出来的宽字符串。
        if unsafe { get_display_name(item, SIGDN_FILESYSPATH, &mut raw) } >= 0 && !raw.is_null() {
            let mut len = 0usize;
            // SAFETY: 系统给的是一条以 NUL 结尾的串，逐字符读到 NUL 为止。
            while unsafe { *raw.add(len) } != 0 {
                len += 1;
            }
            // SAFETY: 前 `len` 个字符都在同一条分配里。
            let wide = unsafe { std::slice::from_raw_parts(raw, len) };
            picked = Some(PathBuf::from(std::ffi::OsString::from_wide(wide)));
            // SAFETY: `raw` 由 `GetDisplayName` 用 CoTaskMemAlloc 分配，必须用 CoTaskMemFree 释放。
            unsafe { CoTaskMemFree(raw as *mut c_void) };
        }
        unsafe { release(item) };
    }
    unsafe { release(dialog) };
    picked
}
