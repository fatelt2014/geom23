// 代码风格鸿蒙化
// USD 未涉及：系统字体查找只读本机字体文件，不碰 USD 场景。
//! 系统字体查找与读字节（桌面端口径）。
//!
//! 分工：契约 `font::FontProvider` 负责「枚举系统字体 / 挑面 / 换算度量」，但**没有字体字节出口**
//! （缺口已记协作看板 `geom23_text` 小节）。在契约补字节入口之前，这里只做两件平台相关的事：
//! 1. [`font_candidates`]：按优先级列出界面字体文件路径（环境变量覆盖优先，其后是平台默认字体目录的候选）；
//! 2. [`read_font_bytes`]：走无根 [`SandboxFs`] 读绝对路径（不直接用 `std::fs`，与契约一致）。
//!
//! 字体解析（`FontData::parse`）与回退顺序归 `geom23_text`，本模块不解析、不挑字。

use std::env;
use std::path::{Path, PathBuf};

use geom23_contracts::error::ContractError;
use geom23_contracts::fs::FileSystem;

use crate::fs::SandboxFs;

/// 随 SDK 内置的界面字体（与 V2 同口径：HarmonyOS Sans SC Regular，不依赖系统字体，
/// 保证小字号汉字笔画厚度与清晰度稳定）。
const BUNDLED_UI_FONT: &[u8] = include_bytes!("../../assets/HarmonyOS_Sans_SC_Regular.ttf");

/// 界面内置字体字节（V2 口径的 HarmonyOS Sans SC Regular）。
#[must_use]
pub fn bundled_ui_font_bytes() -> &'static [u8] {
    BUNDLED_UI_FONT
}

/// 平台默认界面字体候选文件名（Windows 字体目录；按简体中文界面常用程度排序，均覆盖拉丁 + 汉字）。
const WINDOWS_FONT_FILES: &[&str] = &["Deng.ttf", "simhei.ttf", "msyh.ttc", "simkai.ttf", "simfang.ttf"];

/// 界面字体候选路径（按优先级）：
///
/// 1. 环境变量 `env_name` 指定的路径（若给了非空名且变量非空）排最前——用于跑测 / 部署时换字；
/// 2. 平台默认字体目录里的候选文件（Windows：`%WINDIR%\Fonts\` 下 [`WINDOWS_FONT_FILES`]，文件存在才列）；
/// 3. 非 Windows 桌面（开发 / 云主机）列常见系统字体路径（存在才列），没有就返回空表（调用方兜底）。
///
/// 调用方按顺序尝试读取 + 解析，第一个能解析成功的为准（解析归 `geom23_text::fontdata::FontData`）。
#[must_use]
pub fn font_candidates(env_name: Option<&str>) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(name) = env_name {
        if let Ok(value) = env::var(name) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                paths.push(PathBuf::from(trimmed));
            }
        }
    }
    if cfg!(windows) {
        let windir = env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_owned());
        let fonts_dir = Path::new(&windir).join("Fonts");
        for file in WINDOWS_FONT_FILES {
            let candidate = fonts_dir.join(file);
            if candidate.is_file() {
                paths.push(candidate);
            }
        }
    } else {
        for candidate in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/Helvetica.ttc",
        ] {
            let path = PathBuf::from(candidate);
            if path.is_file() {
                paths.push(path);
            }
        }
    }
    paths
}

/// 读一个字体文件字节（走无根 [`SandboxFs`]，绝对路径允许越出根；桌面端口径）。
pub fn read_font_bytes(path: &Path) -> Result<Vec<u8>, ContractError> {
    let fs = SandboxFs::new("")?;
    fs.read(&path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_override_comes_first_and_non_empty_paths_are_returned() {
        let key = "GEOM23_PLATFORM_TEST_FONT_CANDIDATE";
        env::set_var(key, "Z:/definitely/not/here/custom.ttf");
        let candidates = font_candidates(Some(key));
        assert_eq!(
            candidates.first(),
            Some(&PathBuf::from("Z:/definitely/not/here/custom.ttf")),
            "环境变量覆盖必须排最前"
        );
        env::remove_var(key);
    }

    #[test]
    fn missing_or_empty_env_name_is_tolerated() {
        let candidates = font_candidates(None);
        assert!(candidates.iter().all(|path| path.is_file()), "默认候选只列磁盘上存在的文件");
        let empty_key = "GEOM23_PLATFORM_TEST_FONT_EMPTY";
        env::set_var(empty_key, "   ");
        let candidates = font_candidates(Some(empty_key));
        assert!(candidates.iter().all(|path| path.is_file()));
        env::remove_var(empty_key);
    }
}