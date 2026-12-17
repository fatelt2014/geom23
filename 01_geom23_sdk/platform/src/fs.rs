// USD 符合性待核：未过契约 §21 三闸
//! 是什么：文件系统：路径规范化、读写、目录遍历、应用数据目录。
//! 参数和返回：read/write/exists/canonicalize、app_data_dir() 等纯函数。
//! 一般用法：工程保存与资源加载都走这里，不在业务里直接拼路径。
//! 用在案例：暂无

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 包内只读资源的路径前缀。鸿蒙上由 `OH_ResourceManager` 接管，其他平台映射到
/// [`asset_dir`]。
pub const ASSET_SCHEME: &str = "asset://";

/// 一次性读入整个文件。
///
/// 大文件（>几十 MB）应该用流式接口，但骨架期没有 `File` 抽象，先只给这一版。
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    fs::read(path)
}

/// 读入整个文件并校验为 UTF-8。
pub fn read_string(path: &Path) -> io::Result<String> {
    fs::read_to_string(path)
}

/// 写入整个文件，**父目录不存在时自动创建**。
///
/// 着色器缓存、日志这类「路径由代码拼出来」的写入方不该自己 `create_dir_all`。
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)
}

/// 路径存在（文件、目录、符号链接本身都算）。
pub fn exists(path: &Path) -> bool {
    path.exists()
}

/// 解析成绝对路径，消掉 `.`、`..` 与符号链接。
///
/// 失败条件与 `std::fs::canonicalize` 一致（路径不存在即失败）。
pub fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(path)
}

/// 递归创建目录，已存在不算错。
pub fn create_dir_all(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

/// 删除文件或**空**目录。递归删除不提供：删错一个参数就没了整棵树。
pub fn remove(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    }
}

/// 列出目录内容（不含 `.` / `..`），**按文件名排序**。
///
/// 排序不是多余的：`readdir` 的顺序在不同文件系统上不一致，不排序会让
/// 「最后一次写入的崩溃日志」这类选取逻辑随机漂移。
pub fn list_dir(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(path)? {
        entries.push(entry?.path());
    }
    entries.sort();
    Ok(entries)
}

/// 各平台的可写目录（已创建）。取不到就返回 `None`，不猜路径。
///
/// - Windows：`%LOCALAPPDATA%\geom23`
/// - macOS：`~/Library/Application Support/geom23`
/// - 其他类 Unix：`$XDG_DATA_HOME/geom23` 或 `~/.local/share/geom23`
pub fn app_data_dir() -> Option<PathBuf> {
    let dir = platform_data_root()?.join("geom23");
    match fs::create_dir_all(&dir) {
        Ok(()) => Some(dir),
        Err(_) => None,
    }
}

/// 只读资源目录：可执行文件同级的 `assets`，退回到当前工作目录的 `assets`。
///
/// 两者都不存在时返回 `None`——「没有资源」是合法状态，不该报错。
pub fn asset_dir() -> Option<PathBuf> {
    if let Some(dir) = exe_dir().map(|d| d.join("assets"))
        && dir.is_dir()
    {
        return Some(dir);
    }
    let cwd = env::current_dir().ok()?.join("assets");
    if cwd.is_dir() { Some(cwd) } else { None }
}

/// 是否是 `asset://` 形式的包内资源路径。
pub fn is_asset_path(path: &Path) -> bool {
    path.to_str().is_some_and(|s| s.starts_with(ASSET_SCHEME))
}

#[cfg(target_os = "windows")]
fn platform_data_root() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn platform_data_root() -> Option<PathBuf> {
    env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_data_root() -> Option<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
        return Some(PathBuf::from(xdg));
    }
    env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
}

#[cfg(not(any(unix, target_os = "windows")))]
fn platform_data_root() -> Option<PathBuf> {
    None
}

fn exe_dir() -> Option<PathBuf> {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个测试用自己的目录，避免并行跑测试时互相踩。
    fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("geom23-fs-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// 收尾用。`remove` 刻意不递归删目录，所以清理走标准库。
    fn cleanup(root: &Path) {
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn write_creates_missing_parents_and_reads_back() {
        let root = scratch("roundtrip");
        let file = root.join("a/b/c.txt");

        write(&file, b"hello").expect("write");
        assert!(exists(&file));
        assert_eq!(read(&file).expect("read"), b"hello");
        assert_eq!(read_string(&file).expect("read_string"), "hello");

        cleanup(&root);
    }

    #[test]
    fn remove_refuses_non_empty_directories() {
        let root = scratch("remove-nonempty");
        write(&root.join("inner.txt"), b"").expect("inner");

        // 递归删除是有意不提供的：删错一个参数就不该带走整棵树。
        assert!(remove(&root).is_err());

        cleanup(&root);
    }

    /// 空目录能删掉。
    ///
    /// 为什么单独一条、且不经过「先删掉里面唯一的文件」那条路：Windows 的删除挂起
    /// （`remove_file` / `remove_dir` 都已返回 `Ok`，目录项却仍在列表里、句柄还没回收）
    /// 会让紧随的 `remove_dir` 报 `DirectoryNotEmpty`（`Os { code: 145 }`），
    /// 实测在这台机器的项目盘上能持续 1.5 秒以上。那是系统的时序，不是 [`remove`] 的语义：
    /// 本测试只断言「调用成功」，不断言「调用完立刻不存在」。
    #[test]
    fn remove_deletes_an_empty_directory() {
        let root = scratch("remove-empty");
        create_dir_all(&root).expect("dir");
        // 目录里确实什么都没有：先把这一点断言下来，下面删的成功才不会被「本来就空」蒙混。
        assert_eq!(list_dir(&root).expect("list").len(), 0);
        remove(&root).expect("remove empty dir");
    }

    #[test]
    fn list_dir_is_sorted_and_skips_dot_entries() {
        let root = scratch("list");
        write(&root.join("b.txt"), b"").expect("b");
        write(&root.join("a.txt"), b"").expect("a");

        let names: Vec<String> = list_dir(&root)
            .expect("list")
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
            .collect();
        assert_eq!(names, ["a.txt", "b.txt"]);

        cleanup(&root);
    }

    #[test]
    fn missing_file_is_an_error_not_a_panic() {
        let root = scratch("missing");
        assert!(read(&root.join("nope.bin")).is_err());
        assert!(!exists(&root.join("nope.bin")));
    }

    #[test]
    fn asset_scheme_is_recognized() {
        assert!(is_asset_path(Path::new("asset://shaders/basic.wgsl")));
        assert!(!is_asset_path(Path::new("shaders/basic.wgsl")));
        assert!(!is_asset_path(Path::new("C:/asset/shaders")));
    }

    #[test]
    fn app_data_dir_is_created() {
        let dir = app_data_dir().expect("app_data_dir");
        assert!(dir.is_dir());
        assert!(dir.ends_with("geom23"));
    }
}
