//! 资源定位与加载（契约 [`AssetStore`] 的实现体）。
//!
//! 契约只保证「键稳定、状态可查、变更可拉」，定位怎么解释归 io：这里把
//! [`AssetLocator`] 折成文件系统路径（`FileSystem` 契约，不碰 `std::fs`），
//! 用「定位方式标记 + 路径 + 解析器版本」的哈希做键，所以同一个 locator
//! 在任何一次会话、任何一帧都得到同一个 [`AssetKey`]。
//!
//! 加载是**同步但状态机完整**的：`Unknown → Loading → Ready / Failed`，
//! 每次状态变化都进变更队列（`take_changes` 拉走即清空）。真正的异步线程
//! 调度归 `geom23_kernel` 的 job，本层只负责把状态推到位。

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use geom23_contracts::asset::{AssetChange, AssetKey, AssetLocator, AssetState, AssetStore};
use geom23_contracts::error::Result;
use geom23_contracts::fs::FileSystem;

/// 共享文件系统句柄（与 `geom23_usd` 的 `Stage::open` 同一口径）。
pub type FsRef = Rc<RefCell<dyn FileSystem>>;

/// 解析器版本：改了定位解释或路径规范化规则就加一，保证旧键不复用。
pub const PARSER_VERSION: u32 = 1;

/// 一条资源记录。
#[derive(Clone, Debug)]
pub struct AssetEntry {
    /// 原始定位。
    pub locator: AssetLocator,
    /// 折成的文件系统路径（`SdfPath` / `Packed` 为空）。
    pub path: String,
    /// 当前状态。
    pub state: AssetState,
}

impl AssetEntry {
    /// 已经读到字节。
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self.state, AssetState::Ready)
    }
}

/// 走契约 `FileSystem` 的资源库。
pub struct FsAssetStore {
    fs: FsRef,
    entries: BTreeMap<u64, AssetEntry>,
    data: BTreeMap<u64, Vec<u8>>,
    changes: Vec<AssetChange>,
}

impl FsAssetStore {
    /// 挂到一个文件系统上。
    #[must_use]
    pub fn new(fs: FsRef) -> Self {
        Self {
            fs,
            entries: BTreeMap::new(),
            data: BTreeMap::new(),
            changes: Vec::new(),
        }
    }

    /// 已登记的资源数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 没有登记任何资源。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 取记录。
    #[must_use]
    pub fn entry(&self, key: AssetKey) -> Option<&AssetEntry> {
        self.entries.get(&key.0)
    }

    /// 取已加载的字节（未就绪返回 `None`）。
    #[must_use]
    pub fn bytes(&self, key: AssetKey) -> Option<&[u8]> {
        self.data.get(&key.0).map(Vec::as_slice)
    }

    /// 直接按定位读一次（不登记、不发变更）：给「打开文件」这种一次性场景用。
    pub fn read_once(&self, path: &str) -> Result<Vec<u8>> {
        self.fs.borrow().read(path)
    }

    /// 把状态改成新值并记一条变更（状态没变就不记）。
    fn set_state(&mut self, key: AssetKey, state: AssetState) {
        let Some(entry) = self.entries.get_mut(&key.0) else {
            return;
        };
        if entry.state == state {
            return;
        }
        entry.state = state;
        self.changes.push(AssetChange { key, state });
    }

    /// 定位 → 路径。`SdfPath` / `Packed` 需要解析器，这里如实标出来。
    fn path_of(locator: &AssetLocator) -> std::result::Result<String, &'static str> {
        match locator {
            AssetLocator::Relative(path) | AssetLocator::Absolute(path) => Ok(path.clone()),
            AssetLocator::SdfPath(_) => Err("asset: sdf path needs a stage resolver"),
            AssetLocator::Packed(_) => Err("asset: packed asset needs a g23x reader"),
        }
    }
}

impl AssetStore for FsAssetStore {
    fn resolve(&mut self, locator: AssetLocator) -> Result<AssetKey> {
        let path = Self::path_of(&locator).unwrap_or_default();
        let key = AssetKey(asset_digest(&locator, &path));
        self.entries.entry(key.0).or_insert(AssetEntry {
            locator,
            path,
            state: AssetState::Unknown,
        });
        Ok(key)
    }

    fn begin_load(&mut self, key: AssetKey) -> Result<()> {
        let Some(entry) = self.entries.get(&key.0).cloned() else {
            return Ok(());
        };
        // 已经就绪或正在加载：幂等返回，不重复读盘
        if matches!(entry.state, AssetState::Ready | AssetState::Loading) {
            return Ok(());
        }
        self.set_state(key, AssetState::Loading);
        let outcome = Self::path_of(&entry.locator)
            .map_err(|reason| reason.to_string())
            .and_then(|path| {
                self.fs
                    .borrow()
                    .read(&path)
                    .map_err(|error| error.to_string())
            });
        match outcome {
            Ok(bytes) => {
                self.data.insert(key.0, bytes);
                self.set_state(key, AssetState::Ready);
            }
            Err(reason) => {
                let reason = if reason.contains("sdf path") {
                    "asset: sdf path needs a stage resolver"
                } else if reason.contains("packed") {
                    "asset: packed asset needs a g23x reader"
                } else {
                    "asset: read failed"
                };
                self.set_state(key, AssetState::Failed(reason));
            }
        }
        Ok(())
    }

    fn state(&self, key: AssetKey) -> AssetState {
        self.entries
            .get(&key.0)
            .map_or(AssetState::Unknown, |entry| entry.state)
    }

    fn take_changes(&mut self) -> Vec<AssetChange> {
        std::mem::take(&mut self.changes)
    }
}

/// 键 = FNV-1a 64（定位方式标记 + 路径 + 解析器版本）。
fn asset_digest(locator: &AssetLocator, path: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(PRIME);
        }
    };
    match locator {
        AssetLocator::Relative(_) => feed(b"rel:"),
        AssetLocator::Absolute(_) => feed(b"abs:"),
        AssetLocator::SdfPath(_) => feed(b"sdf:"),
        AssetLocator::Packed(id) => {
            feed(b"pak:");
            feed(&id.to_le_bytes());
        }
    }
    feed(path.as_bytes());
    feed(&PARSER_VERSION.to_le_bytes());
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::fs::{FsChange, FsEntry, WatchId};

    /// 内存文件系统（只实现读所需部分）。
    #[derive(Default)]
    struct MemoryFs {
        files: BTreeMap<String, Vec<u8>>,
    }

    impl FileSystem for MemoryFs {
        fn root(&self) -> &str {
            "/"
        }
        fn read(&self, path: &str) -> Result<Vec<u8>> {
            self.files.get(path).cloned().ok_or_else(|| {
                geom23_contracts::error::ContractError::Backend("no such file".to_string())
            })
        }
        fn write(&mut self, path: &str, bytes: &[u8]) -> Result<()> {
            self.files.insert(path.to_string(), bytes.to_vec());
            Ok(())
        }
        fn exists(&self, path: &str) -> bool {
            self.files.contains_key(path)
        }
        fn canonicalize(&self, path: &str) -> Result<String> {
            Ok(path.to_string())
        }
        fn list(&self, _dir: &str) -> Result<Vec<FsEntry>> {
            Ok(Vec::new())
        }
        fn watch(&mut self, _path: &str) -> Result<WatchId> {
            Ok(WatchId(1))
        }
        fn unwatch(&mut self, _watch: WatchId) {}
        fn take_changes(&mut self, _watch: WatchId) -> Vec<FsChange> {
            Vec::new()
        }
    }

    fn store() -> FsAssetStore {
        let mut fs = MemoryFs::default();
        fs.files.insert("a.png".to_string(), vec![1, 2, 3]);
        FsAssetStore::new(Rc::new(RefCell::new(fs)))
    }

    #[test]
    fn resolve_is_stable_and_idempotent() {
        let mut store = store();
        let first = store
            .resolve(AssetLocator::Relative("a.png".into()))
            .unwrap();
        let second = store
            .resolve(AssetLocator::Relative("a.png".into()))
            .unwrap();
        assert_eq!(first, second);
        assert_eq!(store.len(), 1);
        let other = store
            .resolve(AssetLocator::Absolute("a.png".into()))
            .unwrap();
        assert_ne!(first, other, "定位方式不同即不同键");
    }

    #[test]
    fn load_walks_the_state_machine_and_reports_changes() {
        let mut store = store();
        let key = store
            .resolve(AssetLocator::Relative("a.png".into()))
            .unwrap();
        assert_eq!(store.state(key), AssetState::Unknown);
        store.begin_load(key).unwrap();
        assert_eq!(store.state(key), AssetState::Ready);
        assert_eq!(store.bytes(key), Some(&[1u8, 2, 3][..]));
        let changes = store.take_changes();
        assert_eq!(changes.len(), 2, "Loading 与 Ready 各一条");
        assert_eq!(changes[0].state, AssetState::Loading);
        assert_eq!(changes[1].state, AssetState::Ready);
        assert!(store.take_changes().is_empty());

        // 幂等：再调一次不产生新变更
        store.begin_load(key).unwrap();
        assert!(store.take_changes().is_empty());
    }

    #[test]
    fn missing_file_and_unsupported_locators_fail_honestly() {
        let mut store = store();
        let key = store
            .resolve(AssetLocator::Relative("missing.png".into()))
            .unwrap();
        store.begin_load(key).unwrap();
        assert_eq!(store.state(key), AssetState::Failed("asset: read failed"));

        let packed = store.resolve(AssetLocator::Packed(7)).unwrap();
        store.begin_load(packed).unwrap();
        assert!(matches!(
            store.state(packed),
            AssetState::Failed("asset: packed asset needs a g23x reader")
        ));
        let sdf = store
            .resolve(AssetLocator::SdfPath("/World/Looks/M".into()))
            .unwrap();
        store.begin_load(sdf).unwrap();
        assert!(matches!(
            store.state(sdf),
            AssetState::Failed("asset: sdf path needs a stage resolver")
        ));
    }

    #[test]
    fn read_once_bypasses_registration() {
        let store = store();
        assert_eq!(store.read_once("a.png").unwrap(), vec![1u8, 2, 3]);
        assert!(store.is_empty());
    }
}
