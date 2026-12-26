//! 沙箱文件系统（公共层，`平台适配.md` §4 `fs`）：契约 `fs::FileSystem` 的实现。
//!
//! 全家族**唯一**的文件字节入口（`00_doc/00_契约.md` §10-11 / `02_安全性保障.md` 硬约束 2）：
//! 所有路径都落在 [`SandboxFs::new`] 给的最初 `root` 之内，越界（`..`、绝对路径、符号链接）
//! 一律返回 [`ContractError::Io`]；文件监视是拉取式的快照比对，不依赖平台通知。
//!
//! 桌面端允许 `root` 为空串（不限根，契约 `FileSystem::root` 的约定）；鸿蒙侧必须给实根。

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::fs::{FileSystem, FsChange, FsEntry, WatchId};

/// 一次扫描里单条路径的指纹（修改时间 + 字节数）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    /// 最后修改时间；读不到为 `None`。
    modified: Option<SystemTime>,
    /// 字节数；目录为 0。
    size: u64,
}

/// 一条监视：目标路径 + 上次扫描的指纹表。
#[derive(Clone, Debug)]
struct Watch {
    /// 句柄号。
    id: WatchId,
    /// 被监视的绝对路径（文件或目录）。
    target: PathBuf,
    /// 上次扫描结果：键是相对 root 的 `/` 分隔路径。
    snapshot: BTreeMap<String, Stamp>,
}

/// 以某个目录为根的沙箱文件系统。
#[derive(Clone, Debug)]
pub struct SandboxFs {
    /// 规范化后的绝对 root；空串表示不限根（仅桌面端允许）。
    root: PathBuf,
    /// `root()` 返回的文本（绝对路径；不限根时为空串）。
    root_text: String,
    /// 已登记的监视。
    watches: Vec<Watch>,
    /// 下一个监视号。
    next_watch: u64,
}

impl SandboxFs {
    /// 以 `root` 为沙箱根新建；目录不存在或不可规范化时返回 [`ContractError::Io`]。
    ///
    /// `root` 为空串表示不限根（仅桌面端允许），此时 `root()` 返回空串。
    pub fn new(root: impl AsRef<Path>) -> Result<Self> {
        let raw = root.as_ref();
        if raw.as_os_str().is_empty() {
            return Ok(Self {
                root: PathBuf::new(),
                root_text: String::new(),
                watches: Vec::new(),
                next_watch: 1,
            });
        }
        let canonical = std::fs::canonicalize(raw)
            .map_err(|e| ContractError::Io(format!("沙箱根不可用 {}：{e}", raw.display())))?;
        let meta = std::fs::metadata(&canonical).map_err(io_err)?;
        if !meta.is_dir() {
            return Err(ContractError::Io(format!(
                "沙箱根不是目录：{}",
                canonical.display()
            )));
        }
        Ok(Self {
            root_text: canonical.to_string_lossy().into_owned(),
            root: canonical,
            watches: Vec::new(),
            next_watch: 1,
        })
    }

    /// 沙箱是否不限根（桌面端模式）。
    pub fn is_unbounded(&self) -> bool {
        self.root.as_os_str().is_empty()
    }

    /// 把调用方给的路径解析成沙箱内的绝对路径；越界一律 `Io`。
    fn resolve(&self, path: &str) -> Result<PathBuf> {
        let input = path.replace('\\', "/");
        let raw = Path::new(&input);
        if self.is_unbounded() {
            return Ok(lexical(raw));
        }
        let candidate = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            self.root.join(raw)
        };
        let normalized = lexical(&candidate);
        if !has_prefix(&normalized, &self.root) {
            return Err(ContractError::Io(format!("路径越出沙箱 root：{path}")));
        }
        // 符号链接可能把路径带到 root 之外：存在时再做一次真实路径校验。
        if normalized.exists() {
            let real = std::fs::canonicalize(&normalized).map_err(io_err)?;
            if !has_prefix(&real, &self.root) {
                return Err(ContractError::Io(format!("符号链接指向沙箱外：{path}")));
            }
        }
        Ok(normalized)
    }

    /// 相对 root 的 `/` 分隔路径（枚举结果与变更事件都用这个口径）。
    fn relative_text(&self, path: &Path) -> String {
        if self.is_unbounded() {
            return path.to_string_lossy().replace('\\', "/");
        }
        match path.strip_prefix(&self.root) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => path.to_string_lossy().replace('\\', "/"),
        }
    }

    /// 扫描一个目标（文件或目录）得到指纹表。
    fn scan(&self, target: &Path) -> BTreeMap<String, Stamp> {
        let mut out = BTreeMap::new();
        let Ok(meta) = std::fs::metadata(target) else {
            return out;
        };
        if meta.is_file() {
            out.insert(self.relative_text(target), stamp_of(&meta));
            return out;
        }
        walk(target, &mut |path, meta| {
            out.insert(self.relative_text(path), stamp_of(meta));
        });
        out
    }
}

impl FileSystem for SandboxFs {
    fn root(&self) -> &str {
        &self.root_text
    }

    fn read(&self, path: &str) -> Result<Vec<u8>> {
        let target = self.resolve(path)?;
        std::fs::read(&target).map_err(io_err)
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<()> {
        let target = self.resolve(path)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(io_err)?;
        }
        std::fs::write(&target, bytes).map_err(io_err)
    }

    fn exists(&self, path: &str) -> bool {
        self.resolve(path).map(|p| p.exists()).unwrap_or(false)
    }

    fn canonicalize(&self, path: &str) -> Result<String> {
        let target = self.resolve(path)?;
        let real = std::fs::canonicalize(&target).map_err(io_err)?;
        if !self.is_unbounded() && !has_prefix(&real, &self.root) {
            return Err(ContractError::Io(format!("路径越出沙箱 root：{path}")));
        }
        Ok(real.to_string_lossy().into_owned())
    }

    fn list(&self, dir: &str) -> Result<Vec<FsEntry>> {
        let target = self.resolve(dir)?;
        let meta = std::fs::metadata(&target).map_err(io_err)?;
        if !meta.is_dir() {
            return Err(ContractError::Io(format!("不是目录：{dir}")));
        }
        let mut entries = Vec::new();
        let iter = std::fs::read_dir(&target).map_err(io_err)?;
        for item in iter {
            let item = item.map_err(io_err)?;
            let path = item.path();
            let meta = item.metadata().map_err(io_err)?;
            let is_dir = meta.is_dir();
            entries.push(FsEntry {
                path: self.relative_text(&path),
                is_dir,
                size: if is_dir { 0 } else { meta.len() },
            });
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    fn watch(&mut self, path: &str) -> Result<WatchId> {
        let target = self.resolve(path)?;
        if !target.exists() {
            return Err(ContractError::Io(format!("监视目标不存在：{path}")));
        }
        let snapshot = self.scan(&target);
        let id = WatchId(self.next_watch);
        self.next_watch += 1;
        self.watches.push(Watch {
            id,
            target,
            snapshot,
        });
        Ok(id)
    }

    fn unwatch(&mut self, watch: WatchId) {
        self.watches.retain(|w| w.id != watch);
    }

    fn take_changes(&mut self, watch: WatchId) -> Vec<FsChange> {
        let Some(index) = self.watches.iter().position(|w| w.id == watch) else {
            return Vec::new();
        };
        let target = self.watches[index].target.clone();
        let current = self.scan(&target);
        let previous = std::mem::replace(&mut self.watches[index].snapshot, current.clone());
        let mut changes = Vec::new();
        for (path, stamp) in &current {
            match previous.get(path) {
                None => changes.push(FsChange::Created(path.clone())),
                Some(old) if old != stamp => changes.push(FsChange::Modified(path.clone())),
                Some(_) => {}
            }
        }
        for path in previous.keys() {
            if !current.contains_key(path) {
                changes.push(FsChange::Removed(path.clone()));
            }
        }
        changes
    }
}

/// 取一条元信息的指纹。
fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    Stamp {
        modified: meta.modified().ok(),
        size: if meta.is_dir() { 0 } else { meta.len() },
    }
}

/// 递归遍历目录（不跟随目录符号链接，避免环）。
fn walk(dir: &Path, visit: &mut impl FnMut(&Path, &std::fs::Metadata)) {
    let Ok(iter) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = iter.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    children.sort();
    for path in children {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            walk(&path, visit);
        } else {
            visit(&path, &meta);
        }
    }
}

/// 词法规范化：消 `.`、`..`（`..` 越过根即停在根上）。
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// `path` 是否在 `root` 之内（Windows 下大小写不敏感）。
fn has_prefix(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let p = path.to_string_lossy().to_lowercase().replace('/', "\\");
        let mut r = root.to_string_lossy().to_lowercase().replace('/', "\\");
        if !r.ends_with('\\') {
            r.push('\\');
        }
        p == r.trim_end_matches('\\') || p.starts_with(&r)
    }
    #[cfg(not(windows))]
    {
        path.starts_with(root)
    }
}

/// `std::io::Error` → 契约 `Io`。
fn io_err(err: std::io::Error) -> ContractError {
    ContractError::Io(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// 测试用临时目录：系统临时目录下独立一枚，用完即删。
    struct TempRoot {
        path: PathBuf,
    }

    impl TempRoot {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "geom23_platform_fs_{tag}_{}_{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            std::fs::create_dir_all(&path).expect("建临时 root");
            Self { path }
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn write_read_exists_and_root_are_sandboxed() {
        let tmp = TempRoot::new("rw");
        let mut fs = SandboxFs::new(&tmp.path).expect("new");
        assert!(!fs.root().is_empty());
        assert!(!fs.is_unbounded());

        fs.write("sub/dir/a.txt", b"hello").expect("write");
        assert!(fs.exists("sub/dir/a.txt"));
        assert_eq!(fs.read("sub/dir/a.txt").expect("read"), b"hello");
        assert!(!fs.exists("missing.txt"));
        assert!(fs.read("missing.txt").is_err());
        assert!(fs.canonicalize("sub/dir/a.txt").is_ok());
    }

    #[test]
    fn escape_attempts_are_rejected_with_io() {
        let tmp = TempRoot::new("escape");
        let mut fs = SandboxFs::new(&tmp.path).expect("new");
        fs.write("inside.txt", b"x").expect("write");
        let err = fs.read("../outside.txt").expect_err(".. 越界必须 Io");
        assert!(matches!(err, ContractError::Io(_)), "{err:?}");
        assert!(!fs.exists("../outside.txt"));
        assert!(fs.write("../evil.txt", b"x").is_err());
        let outside = std::env::temp_dir().join("geom23_platform_fs_outside_probe.txt");
        assert!(
            fs.read(&outside.to_string_lossy()).is_err(),
            "外部绝对路径必须 Io"
        );
        assert!(fs
            .canonicalize(&format!("{}/../outside", fs.root()))
            .is_err());
    }

    #[test]
    fn list_is_sorted_and_relative_to_root() {
        let tmp = TempRoot::new("list");
        let mut fs = SandboxFs::new(&tmp.path).expect("new");
        fs.write("b.txt", b"12").expect("write");
        fs.write("a/inner.txt", b"1").expect("write");
        let entries = fs.list("").expect("list root");
        assert_eq!(
            entries,
            vec![
                FsEntry {
                    path: String::from("a"),
                    is_dir: true,
                    size: 0,
                },
                FsEntry {
                    path: String::from("b.txt"),
                    is_dir: false,
                    size: 2,
                },
            ]
        );
        let nested = fs.list("a").expect("list dir");
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0].path, "a/inner.txt");
        assert!(fs.list("b.txt").is_err(), "非目录返回 Io");
    }

    #[test]
    fn watch_reports_created_modified_removed() {
        let tmp = TempRoot::new("watch");
        let mut fs = SandboxFs::new(&tmp.path).expect("new");
        fs.write("dir/a.txt", b"one").expect("write");
        let watch = fs.watch("dir").expect("watch");
        assert!(fs.take_changes(watch).is_empty(), "无变化");

        fs.write("dir/a.txt", b"one-plus").expect("write");
        let changes = fs.take_changes(watch);
        assert_eq!(changes, vec![FsChange::Modified(String::from("dir/a.txt"))]);

        fs.write("dir/b.txt", b"new").expect("write");
        let changes = fs.take_changes(watch);
        assert_eq!(changes, vec![FsChange::Created(String::from("dir/b.txt"))]);

        std::fs::remove_file(tmp.path.join("dir").join("a.txt")).expect("remove");
        let changes = fs.take_changes(watch);
        assert_eq!(changes, vec![FsChange::Removed(String::from("dir/a.txt"))]);

        fs.unwatch(watch);
        assert!(fs.take_changes(watch).is_empty(), "已取消返回空");
        assert!(fs.watch("missing").is_err());
    }

    #[test]
    fn watch_file_and_unbounded_root_behaviour() {
        let tmp = TempRoot::new("filewatch");
        let mut fs = SandboxFs::new(&tmp.path).expect("new");
        fs.write("one.txt", b"a").expect("write");
        let watch = fs.watch("one.txt").expect("watch file");
        assert!(fs.take_changes(watch).is_empty());
        std::thread::sleep(Duration::from_millis(15));
        fs.write("one.txt", b"abcdef").expect("write");
        let changes = fs.take_changes(watch);
        assert_eq!(changes, vec![FsChange::Modified(String::from("one.txt"))]);

        let unbounded = SandboxFs::new("").expect("empty root");
        assert!(unbounded.is_unbounded());
        assert_eq!(unbounded.root(), "");
    }
}
