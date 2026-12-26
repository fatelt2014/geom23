// 代码风格鸿蒙化
// USD 未涉及：系统「另存为」对话框只负责选一个落盘路径，不读写场景。
//! Windows 系统对话框（手写 COM，零第三方依赖）：`IFileSaveDialog` 另存为。
//!
//! 迁自 V2 `l0_geom23_core/platform/src/win/dialogs.rs`：`CLSID_FileSaveDialog` 的
//! `SetOptions / SetFileTypes / SetDefaultExtension / SetFileName / SetTitle / Show / GetResult`
//! 与 `IShellItem::GetDisplayName`，按 COM 的 ABI 直接排 vtable。
//!
//! **vtable 下标是这份文件里唯一「写错就崩」的东西**，全部逐条注明（`IModalWindow` 在
//! `IUnknown` 之后占 1 槽，`IFileDialog` 26 槽）。
//!
//! 口径：`Ok(None)` = 用户在对话框里点了取消；`Err(原因)` = 真坏了（带 HRESULT）。
//! `Show` 是模态的：调用线程的帧循环在这里停住，点完才继续（只在用户点了按钮时调）。

use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use super::win32::{self, HWND};

/// COM 的 16 字节 GUID（`uuidof` 的 C 布局：`u32 / u16 / u16 / [u8; 8]`）。
#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

/// `CLSID_FileSaveDialog`（`{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}`）。
const CLSID_FILE_SAVE_DIALOG: Guid = Guid {
    d1: 0xC0B4_E2F3,
    d2: 0xBA21,
    d3: 0x4773,
    d4: [0x8D, 0xBA, 0x33, 0x5E, 0xC9, 0x46, 0xEB, 0x8B],
};

/// `IID_IFileSaveDialog`（`{84BCCD23-5FDE-4CDB-AEA4-AF64B83D78AB}`）。
///
/// 它是 `IFileDialog` 的派生接口，**前 27 槽与 `IFileDialog` 逐槽对齐**
/// （`IFileSaveDialog` 自己的 `SetSaveAsItem` 等方法排在 `IFileDialog` 全部方法之后）。
const IID_IFILE_SAVE_DIALOG: Guid = Guid {
    d1: 0x84BC_CD23,
    d2: 0x5FDE,
    d3: 0x4CDB,
    d4: [0xAE, 0xA4, 0xAF, 0x64, 0xB8, 0x3D, 0x78, 0xAB],
};

/// 进程内组件（`CLSCTX_INPROC_SERVER`）：文件对话框是 shell 的进程内对象。
const CLSCTX_INPROC_SERVER: u32 = 0x1;
/// 单线程套间（`COINIT_APARTMENTTHREADED`）：文件对话框要求 STA。
const COINIT_APARTMENTTHREADED: u32 = 0x2;
/// `CoInitializeEx` 的「本线程已经是另一种套间」：不算失败，对话框照样能弹。
const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;

/// `FOS_FORCEFILESYSTEM`：只让选文件系统里的真路径（否则可能给出「文档库」这类壳命名空间）。
const FOS_FORCEFILESYSTEM: u32 = 0x0000_0040;
/// `FOS_PATHMUSTEXIST`：路径必须真实存在。
const FOS_PATHMUSTEXIST: u32 = 0x0000_0800;
/// `FOS_OVERWRITEPROMPT`：保存时目标已存在就先问「覆盖吗」（保存对话框的常规行为）。
const FOS_OVERWRITEPROMPT: u32 = 0x0000_0002;
/// `FOS_NOCHANGEDIR`：对话框里换来换去**不许**把进程的当前目录也改了。
const FOS_NOCHANGEDIR: u32 = 0x0000_0008;
/// `SIGDN_FILESYSPATH`：`IShellItem::GetDisplayName` 要一条盘符路径。
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
/// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`：用户点了取消——`Show` 的失败里唯一「正常」的那一个。
const HRESULT_CANCELLED: i32 = 0x8007_04C7u32 as i32;

// ---------------------------------------------------------------- vtable 下标

/// `IUnknown::Release`。
const VT_RELEASE: usize = 2;
/// `IModalWindow::Show`（`IUnknown` 之后第 1 槽）。
const VT_SHOW: usize = 3;
/// `IFileDialog::SetFileTypes`（`IModalWindow::Show` 的下一槽）。
const VT_SET_FILE_TYPES: usize = 4;
/// `IFileDialog::SetOptions`（`SetFileTypes` 0、`SetFileTypeIndex` 1、`GetFileTypeIndex` 2、
/// `Advise` 3、`Unadvise` 4、`SetOptions` 5 → 3 + 6 = 9）。
const VT_SET_OPTIONS: usize = 9;
/// `IFileDialog::GetOptions`（`SetOptions` 的下一槽）。
const VT_GET_OPTIONS: usize = 10;
/// `IFileDialog::SetFileName`（`GetCurrentSelection` 的下一槽：3 + 8 + 4 = 15）。
const VT_SET_FILE_NAME: usize = 15;
/// `IFileDialog::SetTitle`（`GetCurrentSelection` 与 `SetFileName` 之间：3 + 8 + 6 = 17）。
const VT_SET_TITLE: usize = 17;
/// `IFileDialog::GetResult`（`SetFileNameLabel` 的下一槽）。
const VT_GET_RESULT: usize = 20;
/// `IFileDialog::SetDefaultExtension`（`GetResult` 之后的 AddPlace 1 + 自身 = 3 + 8 + 14 = 22）。
const VT_SET_DEFAULT_EXTENSION: usize = 22;
/// `IShellItem::GetDisplayName`（`IUnknown` 3 槽 + BindToHandler 1 + GetParent 1 = 5）。
const VT_GET_DISPLAY_NAME: usize = 5;

/// `COMDLG_FILTERSPEC`：一条「人看的名字 + 分号分隔的通配符」。
#[repr(C)]
struct ComdlgFilterSpec {
    name: *const u16,
    spec: *const u16,
}

// ---------------------------------------------------------------- 函数指针形状

type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
type ShowFn = unsafe extern "system" fn(*mut c_void, HWND) -> i32;
type SetFileTypesFn = unsafe extern "system" fn(*mut c_void, u32, *const ComdlgFilterSpec) -> i32;
type SetOptionsFn = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type GetOptionsFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
type SetFileNameFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
type SetTitleFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
type GetResultFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
type SetDefaultExtensionFn = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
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

/// `IUnknown::Release`。
///
/// SAFETY：`this` 是活的接口指针；调用后不可再使用它。
unsafe fn release(this: *mut c_void) {
    if this.is_null() {
        return;
    }
    let f: ReleaseFn = unsafe { std::mem::transmute(method(this, VT_RELEASE)) };
    unsafe { f(this) };
}

/// HRESULT 的十六进制写法（诊断串里带原值，别人才查得动）。
fn hex(hr: i32) -> String {
    format!("0x{:08X}", hr as u32)
}

/// 弹「另存为」对话框：`title` 是对话框标题、`default_name` 是预填文件名（可为空）、
/// `owner` 是父窗口句柄（0 = 无父窗）。
///
/// 返回 `Ok(Some(路径))` = 用户选了落点；`Ok(None)` = 用户取消；`Err(原因)` = COM 失败（带 HRESULT）。
pub fn save_file_detailed(
    title: &str,
    default_name: &str,
    owner: HWND,
) -> Result<Option<PathBuf>, String> {
    // SAFETY: 无参数调用；与 V2 同口径：返回 S_OK / S_FALSE 都要配一次 CoUninitialize，
    // 返回 RPC_E_CHANGED_MODE 表示线程已在自己管套间，此时**不许**再 Uninitialize。
    let hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) };
    let owned = hr >= 0;
    if hr < 0 && hr != RPC_E_CHANGED_MODE {
        return Err(format!("CoInitializeEx 失败：{}", hex(hr)));
    }
    // SAFETY: 对话框在本次 COM 初始化期间使用，返回前已全部 Release。
    let picked = unsafe { run_save_dialog(title, default_name, owner) };
    if owned {
        // SAFETY: 与上面成功的 CoInitializeEx 成对。
        unsafe { CoUninitialize() };
    }
    picked
}

/// 建出保存对话框并配好选项 / 类型 / 后缀 / 预填名，**不** `Show`。
///
/// 返回活的 `IFileSaveDialog`（调用方负责 `release`）。任何一步失败都返回原因——
/// vtable 下标或 CLSID / IID 写错会在这里现形，而不是在 `Show` 之后变成一个语义含糊的 `None`。
///
/// SAFETY：调用线程已初始化 COM（[`save_file_detailed`] 保证）。
unsafe fn prepare_save_dialog(title: &str, default_name: &str) -> Result<*mut c_void, String> {
    let mut dialog: *mut c_void = std::ptr::null_mut();
    // SAFETY: 两个 GUID 都指向 `'static` 常量；`dialog` 是本地可写指针。
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_FILE_SAVE_DIALOG,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IFILE_SAVE_DIALOG,
            &mut dialog,
        )
    };
    if hr < 0 || dialog.is_null() {
        return Err(format!("建不出 IFileSaveDialog：{}", hex(hr)));
    }

    // 选项：覆盖确认 + 只要文件系统真路径 + 不许改进程当前目录。
    let mut options: u32 = 0;
    let get_options: GetOptionsFn = unsafe { std::mem::transmute(method(dialog, VT_GET_OPTIONS)) };
    // SAFETY: `dialog` 是活的 IFileDialog；`options` 是本地可写 u32。
    if unsafe { get_options(dialog, &mut options) } >= 0 {
        options |= FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR;
        let set_options: SetOptionsFn =
            unsafe { std::mem::transmute(method(dialog, VT_SET_OPTIONS)) };
        // SAFETY: 同上；按位或过的掩码是合法的 FILEOPENDIALOGOPTIONS。
        let hr = unsafe { set_options(dialog, options) };
        if hr < 0 {
            unsafe { release(dialog) };
            return Err(format!("SetOptions 失败：{}", hex(hr)));
        }
    }

    // 文件类型：USD 文本场景（引擎导出写 `.usda`）。
    let name_usda = win32::wide("USD 文本场景 (*.usda)");
    let spec_usda = win32::wide("*.usda");
    let filters = [ComdlgFilterSpec {
        name: name_usda.as_ptr(),
        spec: spec_usda.as_ptr(),
    }];
    let set_file_types: SetFileTypesFn =
        unsafe { std::mem::transmute(method(dialog, VT_SET_FILE_TYPES)) };
    // SAFETY: `filters` 的串活到本次调用结束；对话框会自己拷一份。
    let hr = unsafe { set_file_types(dialog, 1, filters.as_ptr()) };
    if hr < 0 {
        unsafe { release(dialog) };
        return Err(format!("SetFileTypes 失败：{}", hex(hr)));
    }

    // 默认后缀：人只打「myscene」时系统补 `.usda`。
    let ext = win32::wide("usda");
    let set_default_ext: SetDefaultExtensionFn =
        unsafe { std::mem::transmute(method(dialog, VT_SET_DEFAULT_EXTENSION)) };
    // SAFETY: `ext` 以 NUL 结尾且活到调用结束。
    unsafe { set_default_ext(dialog, ext.as_ptr()) };

    if !default_name.is_empty() {
        let wide = win32::wide(default_name);
        let set_name: SetFileNameFn =
            unsafe { std::mem::transmute(method(dialog, VT_SET_FILE_NAME)) };
        // SAFETY: 串以 NUL 结尾，对话框自己拷一份。
        unsafe { set_name(dialog, wide.as_ptr()) };
    }
    if !title.is_empty() {
        let wide = win32::wide(title);
        let set_title: SetTitleFn = unsafe { std::mem::transmute(method(dialog, VT_SET_TITLE)) };
        // SAFETY: `wide` 以 NUL 结尾且活到调用结束；对话框会自己拷一份。
        unsafe { set_title(dialog, wide.as_ptr()) };
    }
    Ok(dialog)
}

/// SAFETY：调用线程已初始化 COM（[`save_file_detailed`] 保证）。
unsafe fn run_save_dialog(
    title: &str,
    default_name: &str,
    owner: HWND,
) -> Result<Option<PathBuf>, String> {
    let dialog = unsafe { prepare_save_dialog(title, default_name)? };

    let show: ShowFn = unsafe { std::mem::transmute(method(dialog, VT_SHOW)) };
    // SAFETY: `owner` 可以是 0（无父窗）；`Show` 是模态的，返回时对话框已关。
    let hr = unsafe { show(dialog, owner) };
    if hr < 0 {
        unsafe { release(dialog) };
        return if hr == HRESULT_CANCELLED {
            Ok(None)
        } else {
            Err(format!("Show 失败：{}", hex(hr)))
        };
    }

    // SAFETY: `dialog` 活着且已经 `Show` 成功。
    let picked = unsafe { result_path(dialog) };
    unsafe { release(dialog) };
    Ok(picked)
}

/// 从刚 `Show` 完的对话框取落点（`GetResult` → `IShellItem::GetDisplayName`）。
///
/// SAFETY：调用线程已初始化 COM，`dialog` 是活的 IFileDialog 且 `Show` 已返回成功。
unsafe fn result_path(dialog: *mut c_void) -> Option<PathBuf> {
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
    picked
}
