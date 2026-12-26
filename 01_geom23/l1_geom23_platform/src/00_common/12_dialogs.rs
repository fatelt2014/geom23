// 代码风格鸿蒙化
// USD 未涉及：系统「另存为」对话框只负责选一个落盘路径，不读写场景。
//! 系统文件对话框（公共门面）：把「另存为」这类必须由本机 shell 出的模态对话框收成一份跨端 API。
//!
//! - Windows：`01_backend/02_windows/08_dialogs.rs`（`IFileSaveDialog`，手写 COM）；
//! - OHOS / macOS / Linux：尚未实现，如实报 `Err("当前平台未实现另存为对话框（仅 Windows）")`。
//!
//! 口径（与 V2 `geom23_platform::dialogs` 同形）：
//! - [`save_file`] → `Option<PathBuf>`：用户取消 / 失败都折成 `None`；
//! - [`save_file_detailed`] → `Result<Option<PathBuf>, String>`：`Ok(None)` = 用户取消，`Err(原因)` = 真坏了。
//!
//! 只在用户点了某颗按钮时调：`Show` 是模态的，会自己跑消息泵，调用线程的帧循环到这就停住（点完才继续）。

use std::path::PathBuf;

/// 弹「另存为」对话框：返回用户选中的落盘路径；取消或失败都返回 `None`。
///
/// `owner` 是父窗口的原生句柄原值（Windows 是 `HWND` 的 `usize`；`0` = 无父窗）。
#[must_use]
pub fn save_file(title: &str, default_name: &str, owner: usize) -> Option<PathBuf> {
    save_file_detailed(title, default_name, owner)
        .ok()
        .flatten()
}

/// 同 [`save_file`]，但把失败原因带出来（`Ok(None)` = 用户取消；`Err(原因)` = COM 坏了）。
///
/// # Errors
///
/// COM 初始化 / 建对话框 / 设置选项失败时返回带 HRESULT 的原因串；非 Windows 平台返回未实现。
pub fn save_file_detailed(
    title: &str,
    default_name: &str,
    owner: usize,
) -> Result<Option<PathBuf>, String> {
    #[cfg(all(target_os = "windows", not(target_env = "ohos")))]
    {
        crate::windows::dialogs::save_file_detailed(
            title,
            default_name,
            owner as *mut core::ffi::c_void,
        )
    }
    #[cfg(not(all(target_os = "windows", not(target_env = "ohos"))))]
    {
        let _ = (title, default_name, owner);
        Err("当前平台未实现另存为对话框（仅 Windows）".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 非 Windows 平台（或未接线的平台）必须如实报未实现，不能假装成功。
    #[cfg(not(all(target_os = "windows", not(target_env = "ohos"))))]
    #[test]
    fn save_dialog_reports_unimplemented_off_windows() {
        let err = save_file_detailed("t", "a.usda", 0).expect_err("非 Windows 必须报错");
        assert!(err.contains("未实现"), "{err}");
    }
}
