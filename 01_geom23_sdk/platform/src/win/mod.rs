// USD 符合性待核：未过契约 §21 三闸
//! 是什么：Win32 后端入口。
//! 参数和返回：无导出函数；转发 window、event_loop、ffi、gdi、display、info、overlay、dialogs。
//! 一般用法：上层只经 platform 的公共接口使用，不直接引 win 子树。
//! 用在案例：所有 Windows 案例（间接）

pub mod dialogs;
pub mod display;
pub mod event_loop;
pub mod ffi;
pub mod gdi;
pub mod info;
pub mod overlay;
pub mod window;

/// UTF-8 → 以 NUL 结尾的 UTF-16，所有 `...W` 系列 API 的入参都要这个形状。
///
/// 放在这里而不是各文件各写一份：字符串转换是纯逻辑，重复三份只会让其中一份忘了补 NUL。
pub(crate) fn wide_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 是什么：进程级单实例闸门（一条命名互斥体，进程活多久就持有多久）。
/// 参数：无。
/// 返回：`true` = 本进程是唯一实例；`false` = 已经有别的实例在跑。
/// 用在哪：案例 `main` 的第一句。两个窗口实例会抢同一个分层弹层与同一份呈现面，
/// 观感就是「切档后画面冻住」——这不是渲染 bug，但会把真 bug 藏起来。
pub fn single_instance() -> bool {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    unsafe extern "system" {
        fn CreateMutexW(attrs: *const core::ffi::c_void, owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
    }
    // `Global\` 而不是 `Local\`：pip 桌面/另一个登录会话里起的实例也要被拦住，
    // `Local\` 只在同一会话内可见，实际会放过第二份窗口。
    let name = wide_str("Global\\geom23_早期案例_single_instance");
    // SAFETY: 名字以 NUL 结尾且在调用期间存活；互斥体句柄故意不关（进程退出时系统收回），
    // 句柄挂着才能让后来者看到 `ERROR_ALREADY_EXISTS`。
    let handle = unsafe { CreateMutexW(core::ptr::null(), 0, name.as_ptr()) };
    if handle == 0 {
        // 建不出互斥体（极少见）就放行，不要让单实例检查把程序挡死。
        return true;
    }
    // SAFETY: 无参数。
    unsafe { GetLastError() != ERROR_ALREADY_EXISTS }
}
