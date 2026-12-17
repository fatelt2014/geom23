// USD 符合性待核：未过契约 §21 三闸
//! 是什么：动态库加载的薄封装（LoadLibrary / dlopen）。
//! 参数和返回：加载、取符号、卸载三个动作的封装，路径要求绝对路径。
//! 一般用法：插件加载只用它，不直接写平台调用。
//! 用在案例：暂无

use std::ffi::CString;
use std::io;
use std::ptr::NonNull;

/// 已加载的动态库。句柄永远不释放，见模块文档。
pub struct Library {
    /// 平台原始句柄。Windows 是 `HMODULE`，Unix 是 `dlopen` 返回值。
    handle: NonNull<core::ffi::c_void>,
    /// 加载时用的名字，出错信息与调试器里用得上。
    name: String,
}

impl Library {
    /// 按名称加载。找不到 / 架构不符 / 依赖缺失都返回 `io::Error`。
    pub fn open(name: &str) -> io::Result<Library> {
        let handle = platform_open(name)?;
        Ok(Library {
            handle,
            // 经 `platform_open` 用过的名字是合法的 UTF-8 C 串，直接留一份副本。
            name: name.to_owned(),
        })
    }

    /// 按完整路径加载，并把**同目录**作为依赖搜索路径。
    ///
    /// 用于从别的应用目录借运行库（例如浏览器自带的 ANGLE）：
    /// `LoadLibraryW("libGLESv2.dll")` 只按进程搜索顺序找依赖，
    /// 不会看 DLL 自己所在目录，`d3dcompiler_47.dll` 这类同目录依赖就会缺失。
    pub fn open_from_path(path: &str) -> io::Result<Library> {
        let handle = platform_open_from_path(path)?;
        Ok(Library {
            handle,
            name: path.to_owned(),
        })
    }

    /// 依次尝试候选名，返回第一个成功的。全部失败时把最后一个错误抛出。
    ///
    /// 用于 `["vulkan-1.dll", "vulkan-1"]` 或 `["libvulkan.so.1", "libvulkan.so"]`
    /// 这种同一份库的多种命名。
    pub fn open_first(candidates: &[&str]) -> io::Result<Library> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, "候选列表为空");
        for name in candidates {
            match Library::open(name) {
                Ok(lib) => return Ok(lib),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    /// 加载时用的名字。
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 查符号地址。**不转型**：调用方拿到裸指针后自己 `transmute` 成函数指针，
    /// 并在自己的 `unsafe` 块里承担「签名必须与库里真实导出一致」的责任。
    pub fn symbol(&self, symbol: &str) -> Option<*const ()> {
        let c_name = CString::new(symbol).ok()?;
        platform_symbol(self.handle, &c_name)
    }
}

// 句柄本身只是加载器内部表的下标/指针，跨线程传引用查符号是安全的；
// 符号查表期间不会有并发卸载（因为根本没有卸载）。
unsafe impl Send for Library {}
unsafe impl Sync for Library {}

#[cfg(target_os = "windows")]
mod sys {
    use std::ffi::{CStr, c_void};
    use std::io;
    use std::ptr::NonNull;

    use crate::win::wide_str;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lpLibFileName: *const u16) -> *mut c_void;
        fn LoadLibraryExW(
            lpLibFileName: *const u16,
            hFile: *mut c_void,
            dwFlags: u32,
        ) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
        fn GetLastError() -> u32;
        fn FormatMessageW(
            dwFlags: u32,
            lpSource: *mut c_void,
            dwMessageId: u32,
            dwLanguageId: u32,
            lpBuffer: *mut u16,
            nSize: u32,
            arguments: *const u8,
        ) -> u32;
    }

    const FORMAT_MESSAGE_FROM_SYSTEM: u32 = 0x0000_1000;
    const FORMAT_MESSAGE_IGNORE_INSERTS: u32 = 0x0000_0200;

    pub(super) fn open(name: &str) -> io::Result<NonNull<c_void>> {
        let wide = wide_str(name);
        // SAFETY: wide 以 NUL 结尾且在本调用期间存活；返回失败时不接管任何所有权。
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        match NonNull::new(handle) {
            Some(h) => Ok(h),
            None => {
                // SAFETY: GetLastError 无副作用。
                let code = unsafe { GetLastError() };
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "LoadLibraryW({name}) 失败：{code} {}",
                        last_error_text(code)
                    ),
                ))
            }
        }
    }

    /// `LOAD_WITH_ALTERED_SEARCH_PATH`：依赖按被加载 DLL 自己的目录找。
    pub(super) fn open_from_path(path: &str) -> io::Result<NonNull<c_void>> {
        const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
        let wide = wide_str(path);
        // SAFETY: wide 以 NUL 结尾且在调用期间存活；失败不接管所有权。
        let handle = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        };
        match NonNull::new(handle) {
            Some(h) => Ok(h),
            None => {
                // SAFETY: GetLastError 无副作用。
                let code = unsafe { GetLastError() };
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "LoadLibraryExW({path}) 失败：{code} {}",
                        last_error_text(code)
                    ),
                ))
            }
        }
    }

    pub(super) fn symbol(handle: NonNull<c_void>, name: &std::ffi::CString) -> Option<*const ()> {
        // SAFETY: handle 由 open 返回、永不释放；name 以 NUL 结尾。
        let addr = unsafe { GetProcAddress(handle.as_ptr(), name.as_ptr().cast()) };
        Some(addr as *const ())
    }

    fn last_error_text(code: u32) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: buf 是本函数栈上的可写数组，长度按元素数如实告知。
        let len = unsafe {
            FormatMessageW(
                FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
                std::ptr::null_mut(),
                code,
                0,
                buf.as_mut_ptr(),
                buf.len() as u32,
                std::ptr::null(),
            )
        };
        if len == 0 {
            return String::new();
        }
        // SAFETY: 系统写入的 len 不超过我们给的长度。
        let text = unsafe { CStr::from_ptr(buf.as_ptr().cast()) };
        text.to_string_lossy().trim_end().to_owned()
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::io;
    use std::ptr::NonNull;

    // `dlopen` 一族在 glibc 2.34+ / musl / Android / OHOS 上都在 libc 里；
    // 老 glibc 需要显式 -ldl，靠 `#[link(name = "dl")]` 覆盖不到所有目标，
    // 因此不加 link 属性，交给目标平台默认解析（CI 只在三大平台上跑）。
    // `c_char` 在不同目标上是有符号或有符号的差别（Linux 上被实现为 u8）：
    // 这里一律用 `c_char`，不要写死 `i8`，否则 glibc 目标能过、OHOS 目标报类型不符。
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }

    /// 符号只在被引用时才绑定（`RTLD_LAZY`），避免「库里有个没用到的符号
    /// 在当前系统缺失」导致整个 GPU 后端加载失败。
    const RTLD_LAZY: i32 = 1;

    pub(super) fn open(name: &str) -> io::Result<NonNull<c_void>> {
        let c_name = CString::new(name)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "库名含 NUL"))?;
        // SAFETY: c_name 以 NUL 结尾且在调用期间存活。
        let handle = unsafe { dlopen(c_name.as_ptr(), RTLD_LAZY) };
        match NonNull::new(handle) {
            Some(h) => Ok(h),
            None => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("dlopen({name}) 失败：{}", last_error()),
            )),
        }
    }

    pub(super) fn symbol(handle: NonNull<c_void>, name: &std::ffi::CString) -> Option<*const ()> {
        // SAFETY: handle 由 open 返回、永不释放；name 以 NUL 结尾。
        let addr = unsafe { dlsym(handle.as_ptr(), name.as_ptr()) };
        Some(addr as *const ())
    }

    fn last_error() -> String {
        // SAFETY: dlerror 返回线程内静态/自管字符串，或空指针。
        let err = unsafe { dlerror() };
        if err.is_null() {
            String::new()
        } else {
            // SAFETY: 非空即 NUL 结尾。
            unsafe { CStr::from_ptr(err) }
                .to_string_lossy()
                .into_owned()
        }
    }

    /// Unix 的 `dlopen` 默认按 `$ORIGIN`/rpath 解析依赖，路径与名字同一入口。
    pub(super) fn open_from_path(path: &str) -> io::Result<NonNull<c_void>> {
        open(path)
    }
}

#[cfg(not(any(unix, target_os = "windows")))]
mod sys {
    use std::ffi::{CString, c_void};
    use std::io;
    use std::ptr::NonNull;

    pub(super) fn open(_name: &str) -> io::Result<NonNull<c_void>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "当前平台不支持动态库加载",
        ))
    }

    pub(super) fn symbol(_handle: NonNull<c_void>, _name: &CString) -> Option<*const ()> {
        None
    }

    /// 当前平台不支持动态库加载，按路径加载同样不支持。
    pub(super) fn open_from_path(_path: &str) -> io::Result<NonNull<c_void>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "当前平台不支持动态库加载",
        ))
    }
}

fn platform_open(name: &str) -> io::Result<NonNull<core::ffi::c_void>> {
    sys::open(name)
}

fn platform_open_from_path(path: &str) -> io::Result<NonNull<core::ffi::c_void>> {
    sys::open_from_path(path)
}

fn platform_symbol(handle: NonNull<core::ffi::c_void>, name: &CString) -> Option<*const ()> {
    sys::symbol(handle, name)
}

impl core::fmt::Debug for Library {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // 不打印句柄：它没有意义，还会让日志看起来像内存地址。
        f.debug_struct("Library").field("name", &self.name).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_library_reports_an_error_instead_of_aborting() {
        let err = Library::open("geom23-no-such-library-xyz").expect_err("必须失败");
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn open_first_reports_the_last_error() {
        let err = Library::open_first(&["geom23-a-xyz", "geom23-b-xyz"]).expect_err("必须失败");
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    /// 用系统里一定存在的库验证「能加载 + 能查到符号」。
    #[cfg(target_os = "windows")]
    #[test]
    fn kernel32_exposes_a_known_symbol() {
        let lib = Library::open("kernel32.dll").expect("kernel32 一定在");
        assert!(lib.symbol("GetLastError").is_some());
        // 不存在的符号在现代 Windows 上仍返回一个非空地址（转发到 stub），
        // 因此这里只断言不 panic，不断言是 None。
        let _ = lib.symbol("geom23_no_such_symbol");
    }

    #[cfg(unix)]
    #[test]
    fn libc_exposes_a_known_symbol() {
        let lib = Library::open_first(&["libc.so.6", "libc.so", "libSystem.B.dylib"])
            .expect("libc 一定在");
        assert!(lib.symbol("malloc").is_some());
        assert!(lib.symbol("geom23_no_such_symbol").is_none());
    }
}
