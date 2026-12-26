// 代码风格鸿蒙化
// USD 未涉及：系统剪贴板写入是平台能力，不碰 USD 场景。
//! 系统剪贴板写入（公共层，四端共用同一入口；迁自 V2 `l0_geom23_core/platform/src/clipboard.rs` 的 `setText`）：
//!
//! - [`copy_text`]：把 UTF-8 文本写入系统剪贴板，成功返回 `true`；
//! - Windows 走系统自带 `cmd /C chcp 65001>nul & clip`（切 UTF-8 代码页后写标准输入）；
//! - macOS 走系统自带 `pbcopy`；Linux 先试 `wl-copy`（Wayland），再试 `xclip -selection clipboard`（X11）；
//! - 全程零第三方依赖、不写 `unsafe`（公共层 `unsafe_code = deny`）。

use std::io::Write;
use std::process::{Command, Stdio};

/// 启动一个把标准输入写进剪贴板的系统命令并喂入 `text`；拿不到子进程或写失败给 `false`。
fn pipe_to(mut command: Command, text: &str) -> bool {
    let Ok(mut child) = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        if stdin.write_all(text.as_bytes()).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
    }
    child.wait().is_ok_and(|status| status.success())
}

/// 把文本写入系统剪贴板；返回是否成功。
///
/// 失败不静默吞：调用方（例如「复制代码」按钮）据 `false` 给用户提示「剪贴板不可用」。
#[must_use]
pub fn copy_text(text: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("cmd");
        command.args(["/C", "chcp 65001>nul & clip"]);
        pipe_to(command, text)
    }
    #[cfg(target_os = "macos")]
    {
        pipe_to(Command::new("pbcopy"), text)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut wayland = Command::new("wl-copy");
        if pipe_to(wayland, text) {
            return true;
        }
        let mut x11 = Command::new("xclip");
        x11.args(["-selection", "clipboard"]);
        pipe_to(x11, text)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
    {
        let _ = text;
        false
    }
}