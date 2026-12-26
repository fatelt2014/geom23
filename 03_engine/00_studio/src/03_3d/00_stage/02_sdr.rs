// 代码风格鸿蒙化
// USD 未涉及：Sdr-lite 定义（`*.sdr`）是产品侧着色器声明的输入表，只解析成材质参数值，不碰 USD 场景。
//! 着色器定义（Sdr-lite）读取适配：解析 / 去重加载 / 按 id 或产物路径查找都在
//! `geom23_io::sdr_io`，本文件只负责引擎侧的候选 `defs/` 目录扫描（产品布局策略）。
//!
//! 读取顺序（取第一个真有 `*.sdr` 的目录；全部扫一遍后交 SDK 按文件名排序去重）：
//! 1. 环境变量 `GEOM23_SHADER_DIR`（显式指定，最优先）；
//! 2. 当前目录 / 可执行文件各级祖先目录下的 `06_shader/defs`、`05_example/09_performance_test/06_shader/defs`、
//!    `05_example/06_shader/defs`、`03_product/shader/defs`（V2 布局）、`defs`。

use std::path::PathBuf;

use geom23_contracts::error::ContractError;
use geom23_contracts::fs::FileSystem;
use geom23_platform::fs::SandboxFs;

use crate::error::StudioError;

pub use geom23_io::sdr_io::{find_def, ShaderDef};

/// 候选 `defs` 目录（按优先级；经契约 `FileSystem::list` 判定存在并去重）。
fn candidate_dirs(fs: &dyn FileSystem) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for ancestor in dir.ancestors() {
                bases.push(ancestor.to_path_buf());
            }
        }
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push = |dir: PathBuf| {
        if !dirs.contains(&dir) && fs.list(&dir.to_string_lossy()).is_ok() {
            dirs.push(dir);
        }
    };
    if let Ok(explicit) = std::env::var("GEOM23_SHADER_DIR") {
        push(PathBuf::from(explicit));
    }
    for base in bases {
        for rel in [
            "01_animation/defs",
            "05_example/09_performance_test/01_animation/defs",
            "05_example/01_animation/defs",
            "06_shader/defs",
            "05_example/09_performance_test/06_shader/defs",
            "05_example/06_shader/defs",
            "03_product/shader/defs",
            "defs",
        ] {
            push(base.join(rel));
        }
    }
    dirs
}

/// 读全部候选目录里的 `*.sdr`（交 SDK 按文件名排序、同名 id 先到先得）。
pub(crate) fn load_defs() -> Result<Vec<ShaderDef>, StudioError> {
    let fs = SandboxFs::new("").map_err(|error| StudioError::new(format!("着色器定义：{error}")))?;
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in candidate_dirs(&fs) {
        let entries = fs.list(&dir.to_string_lossy()).map_err(|error| {
            StudioError::new(format!("读着色器定义目录 {} 失败：{error}", dir.display()))
        })?;
        for entry in entries {
            if !entry.is_dir
                && entry
                    .path
                    .rsplit('.')
                    .next()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("sdr"))
            {
                files.push(PathBuf::from(entry.path));
            }
        }
    }
    geom23_io::sdr_io::load_files(&fs, &files).map_err(|error| match error {
        ContractError::Io(detail) => StudioError::new(detail),
        other => StudioError::new(other.to_string()),
    })
}
