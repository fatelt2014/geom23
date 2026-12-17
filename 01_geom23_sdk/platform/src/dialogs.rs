// USD 符合性待核：未过契约 §21 三闸
//! 是什么：系统对话框：**选择文件夹**（今天只有这一种）。
//! 参数和返回：`pick_folder(title, owner) -> Option<PathBuf>`——选中的绝对路径；取消 / 平台不支持 → `None`。
//! 一般用法：只在用户主动触发时调用（点了「导入 / 导出」这类按钮），**不要在主循环里弹**。
//!   切的是操作系统的原生对话框，不是自绘的那一套：用户能直接拖盘符、走网络位置、点「新建文件夹」。
//! 用在案例：`geom23-demo-model-io`（`03_geom23_demo/04_io`）的「导入 / 导出」按钮。

use std::path::PathBuf;

use crate::window::NativeHandle;

/// 是什么：弹系统的**文件夹选择**对话框，返回用户选中的绝对路径。
///
/// 参数：
/// - `title`：对话框标题（空串 = 用系统的默认标题）；
/// - `owner`：父窗口句柄（[`NativeHandle`]）。有父窗时对话框居中在它上面、跟着它最小化；
///   传 [`NativeHandle::None`] 也能弹，但对话框可能跑到本窗口后面去。
///
/// 返回：`Some(路径)` / `None`（用户点了取消，或本平台没接这个能力）。
///
/// **模态**：调用期间会阻塞，直到用户选完或取消——所以只许在「点了一颗按钮」的那一帧里调，
/// 不要在每帧回调的开头无条件调用它。
///
/// 平台：Windows 走 `IFileOpenDialog` + `FOS_PICKFOLDERS`（原生资源管理器那一套）；
/// macOS / OpenHarmony 还没接，恒返回 `None`（调用方按「用户取消」处理即可，不要当错误弹窗）。
pub fn pick_folder(title: &str, owner: NativeHandle) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let hwnd = owner
            .win32()
            .map(|(hwnd, _)| hwnd)
            .unwrap_or(std::ptr::null_mut());
        crate::win::dialogs::pick_folder(title, hwnd)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (title, owner);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 不开对话框也能过的一条：能力缺席时必须给 `None`，不许 panic、不许造一个假路径。
    ///
    /// 这条钉的是**调用方的契约**：`None` = 「没选」（取消 / 没这功能二义），
    /// 面板据此改写一句「已取消」，而不是弹一个失败对话框。
    #[test]
    fn a_missing_capability_returns_none_instead_of_panicking() {
        // Windows 上真弹会卡住测试机：这里只验「类型可实例化、签名可当函数指针用」，
        // 不真的把对话框弹出来（谁在测试里点按钮，谁自己在交互环境里验）。
        let _picker: fn(&str, NativeHandle) -> Option<PathBuf> = pick_folder;
        #[cfg(not(target_os = "windows"))]
        assert_eq!(pick_folder("选文件夹", NativeHandle::None), None);
    }
}
