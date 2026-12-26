//! stage（`usd.md` §5 `stage` §6 接口）：打开 / 新建 / 保存场景，stage 级的读写入口。
//!
//! 约定（§6）：
//! - 可修改的操作统一在 `Stage` 上，读取通过 [`crate::prim::Prim`] 进行；
//! - 所有读写返回 [`crate::error::UsdError`]，不暴露 OpenUSD 的异常；
//! - 时间对外统一秒。
//!
//! # 文件口径（`usd.md` §3 方案 B、§9）
//!
//! 本 crate 自己解析/写出 `.usda` 文本（[`crate::usda_parse`] / [`crate::usda_write`]），
//! 不链接 OpenUSD；字节进出**只能**经契约的 [`FileSystem`]（`00_doc/00_契约.md` §10，
//! 本 crate 不碰 `std::fs`）。因此打开/保存需要一个注入的文件系统：
//!
//! ```text
//! let fs: Rc<RefCell<dyn FileSystem>> = …;   // 由 platform 的 SandboxFs 提供
//! let mut stage = Stage::open(fs, "scene.usda")?;
//! ```
//!
//! 没有注入文件系统时，`open` / `save` 报 [`UsdError::Detached`]，不会假装成功；
//! 内存里建场景（[`Stage::create`]）不需要文件系统。
//!
//! # 契约入口（看板裁定：对外主入口只能是契约 trait）
//!
//! [`Stage`] 同时实现 [`UsdReader`] 与 [`UsdWriter`]（组合强度显式、写入版本显式）。

use std::cell::RefCell;
use std::rc::Rc;

use geom23_contracts::error::Result as ContractResult;
use geom23_contracts::fs::FileSystem;
use geom23_contracts::space::{AffineTransform, SpaceConvention};
use geom23_contracts::usd::{ComposeLevel, UsdReader, UsdWriter};

use crate::change::{Change, ChangeBatch, ChangeHandle};
use crate::data::{StageData, StageRef};
use crate::error::{Result, UsdError};
use crate::metadata::StageMetadata;
use crate::path::{parse, SdfPath};
use crate::prim::Prim;

/// 收集一层里声明的全部外部层依赖（subLayers + 所有 prim 的 references / payloads）。
fn collect_assets(layer: &StageData) -> Vec<String> {
    let mut assets: Vec<String> = layer.sub_layers.iter().map(|sub| sub.asset.clone()).collect();
    for prim in layer.prims.values() {
        assets.extend(prim.references.iter().map(|arc| arc.asset.clone()));
        assets.extend(prim.payloads.iter().map(|arc| arc.asset.clone()));
    }
    assets
}

/// 注入的文件系统句柄（`FileSystem::write` 要 `&mut`，所以套一层 `RefCell`）。
pub type FsRef = Rc<RefCell<dyn FileSystem>>;

/// 一个 USD 场景。
///
/// 不派生 `Debug`：数据里装着订阅回调（`Box<dyn Fn(Change)>`），调试信息请打
/// [`Stage::locator`] 与 [`Stage::metadata`]。
pub struct Stage {
    data: StageRef,
    locator: String,
    compose: ComposeLevel,
    fs: Option<FsRef>,
    time_seconds: f64,
}

impl Stage {
    /// 打开一个已有场景；组合强度取 [`ComposeLevel::Full`]（层栈 + 引用 + payload）。
    ///
    /// 读到的内容落进新数据；`.usda` 以外的扩展名按 [`UsdError::Unsupported`] 报
    /// （二进制 `.usdc` / 包 `.usdz` 属期五）。
    pub fn open(fs: FsRef, locator: &str) -> Result<Self> {
        Self::open_with(fs, locator, ComposeLevel::Full)
    }

    /// 以显式组合强度打开：调用方必须自己说明要哪一层，不做隐式语义
    /// （`00_doc/00_契约.md` §7 `usd`）。
    pub fn open_with(fs: FsRef, locator: &str, compose: ComposeLevel) -> Result<Self> {
        let mut stage = Self {
            data: StageData::new().shared(),
            locator: locator.to_string(),
            compose,
            fs: Some(fs),
            time_seconds: 0.0,
        };
        stage.load()?;
        Ok(stage)
    }

    /// 新建一个内存场景，保存时用 [`Stage::save_to`] 指定落点。
    pub fn create() -> Result<Self> {
        Ok(Self {
            data: StageData::new().shared(),
            locator: String::new(),
            compose: ComposeLevel::Full,
            fs: None,
            time_seconds: 0.0,
        })
    }

    /// 新建并直接绑好文件系统与落点（等价于 `create` + [`Stage::attach_fs`] + 设定位串）。
    pub fn create_at(fs: FsRef, locator: &str) -> Result<Self> {
        let mut stage = Self::create()?;
        stage.locator = locator.to_string();
        stage.fs = Some(fs);
        Ok(stage)
    }

    /// 之后要保存到文件时补上文件系统。
    pub fn attach_fs(&mut self, fs: FsRef) {
        self.fs = Some(fs);
    }

    /// 当前是否绑了文件系统。
    #[must_use]
    pub fn has_fs(&self) -> bool {
        self.fs.is_some()
    }

    /// 共享数据句柄（组合模块读写层栈 / 编辑目标用）。
    #[must_use]
    pub(crate) fn shared_data(&self) -> &StageRef {
        &self.data
    }

    /// 可变共享数据句柄（`set_edit_target` 用）。
    #[must_use]
    pub(crate) fn get_mut_data(&self) -> &StageRef {
        &self.data
    }

    /// 注入的文件系统句柄（`save_layer` 用）。
    #[must_use]
    pub(crate) fn fs_ref(&self) -> Option<&FsRef> {
        self.fs.as_ref()
    }

    /// 从 `locator` 读文件并解析进数据（内部用，也供 `open_with` 复用）。
    fn load(&mut self) -> Result<()> {
        let fs = self
            .fs
            .clone()
            .ok_or(UsdError::Detached("stage::open（未注入 FileSystem）"))?;
        let locator = self.locator.clone();
        if !is_usda(&locator) {
            return Err(UsdError::Unsupported(
                "stage::open：只支持 .usda 文本层（.usdc / .usdz 属期五）",
            ));
        }
        let bytes = fs.borrow().read(&locator).map_err(|error| UsdError::Io {
            locator: locator.clone(),
            detail: error.to_string(),
        })?;
        let text = String::from_utf8(bytes).map_err(|error| UsdError::Io {
            locator: locator.clone(),
            detail: format!("不是 UTF-8 文本：{error}"),
        })?;
        let mut parsed = crate::usda_parse::parse_stage(&text)?;
        parsed.identifier = locator.clone();
        if self.compose == ComposeLevel::LocalOnly {
            self.data = parsed.shared();
            return Ok(());
        }
        // Full：按根层的 subLayers / references / payload 递归载入依赖层，再 LIVRPS 组合。
        let mut layers = vec![parsed];
        let mut scanned = 0usize;
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        seen.insert(layers[0].identifier.clone());
        while scanned < layers.len() {
            let current_id = layers[scanned].identifier.clone();
            let assets = collect_assets(&layers[scanned]);
            scanned += 1;
            for asset in assets {
                let resolved = crate::layer::resolve_asset_path(&current_id, &asset);
                if !seen.insert(resolved.clone()) {
                    continue;
                }
                if !is_usda(&resolved) {
                    return Err(UsdError::Unsupported(
                        "stage::open：依赖层只支持 .usda 文本层",
                    ));
                }
                let dep_bytes = fs.borrow().read(&resolved).map_err(|error| UsdError::Io {
                    locator: resolved.clone(),
                    detail: error.to_string(),
                })?;
                let dep_text = String::from_utf8(dep_bytes).map_err(|error| UsdError::Io {
                    locator: resolved.clone(),
                    detail: format!("不是 UTF-8 文本：{error}"),
                })?;
                let mut dep = crate::usda_parse::parse_stage(&dep_text)?;
                dep.identifier = resolved;
                layers.push(dep);
            }
        }
        let composed = crate::layer::compose_layers(&layers)?;
        self.data = composed.shared();
        Ok(())
    }

    /// 只读借用当前组合后的 stage 数据（交给 `geom23_io::usd_io::save_usda` 等 dumps 入口，不克隆）。
    #[must_use]
    pub fn data(&self) -> std::cell::Ref<'_, StageData> {
        self.data.borrow()
    }

    /// 把当前数据序列化成文本（不落盘）。
    pub fn to_text(&self, version: &str) -> Result<String> {
        crate::usda_write::write_stage(&self.data.borrow(), version)
    }

    /// 由内存里的 `.usda` 文本起 stage（不经 `FileSystem`，用于「已有字节」的入口：
    /// 3D 文档打开、`geom23_io` 的 usda 分派）。
    ///
    /// 定位串只作记录，不参与读盘；组合强度按 [`ComposeLevel::Full`] 记录。
    pub fn from_text(text: &str, locator: &str) -> Result<Self> {
        let mut parsed = crate::usda_parse::parse_stage(text)?;
        parsed.identifier = locator.to_string();
        let composed = crate::layer::compose_layers(&[parsed])?;
        Ok(Self {
            data: composed.shared(),
            locator: locator.to_string(),
            compose: ComposeLevel::Full,
            fs: None,
            time_seconds: 0.0,
        })
    }

    /// 由已有数据起 stage（合成结果、`usda_parse` 输出都能直接进来）。
    #[must_use]
    pub fn from_data(data: StageData, locator: &str) -> Self {
        Self {
            data: data.shared(),
            locator: locator.to_string(),
            compose: ComposeLevel::Full,
            fs: None,
            time_seconds: 0.0,
        }
    }

    /// 保存到打开时的定位串。
    pub fn save(&mut self) -> Result<()> {
        let locator = self.locator.clone();
        if locator.is_empty() {
            return Err(UsdError::Detached("stage::save（还没设定位串）"));
        }
        self.save_to(&locator)
    }

    /// 另存到给定定位串；成功后定位串改为新落点。
    pub fn save_to(&mut self, locator: &str) -> Result<()> {
        let fs = self
            .fs
            .clone()
            .ok_or(UsdError::Detached("stage::save_to（未注入 FileSystem）"))?;
        if !is_usda(locator) {
            return Err(UsdError::Unsupported(
                "stage::save_to：只写 .usda 文本层（.usdc / .usdz 属期五）",
            ));
        }
        let text = self.to_text(DEFAULT_VERSION)?;
        fs.borrow_mut()
            .write(locator, text.as_bytes())
            .map_err(|error| UsdError::Io {
                locator: locator.to_string(),
                detail: error.to_string(),
            })?;
        self.locator = locator.to_string();
        Ok(())
    }

    /// 定位串（路径或匿名层标识）。
    #[must_use]
    pub fn locator(&self) -> &str {
        &self.locator
    }

    /// stage 元数据（上轴、单位、帧率）。
    #[must_use]
    pub fn metadata(&self) -> StageMetadata {
        self.data.borrow().metadata
    }

    /// 改 stage 元数据（写文件时生效）。
    pub fn set_metadata(&mut self, metadata: StageMetadata) {
        self.data.borrow_mut().metadata = metadata;
    }

    /// 打开时用的组合强度。
    #[must_use]
    pub fn compose_level(&self) -> ComposeLevel {
        self.compose
    }

    /// 场景根节点；`/` 恒存在，不需要查 stage。
    #[must_use]
    pub fn root(&self) -> Prim {
        Prim::bind(SdfPath::root(), Rc::clone(&self.data))
    }

    /// 按路径找一个节点句柄（不校验存在性，问 [`Prim::exists`]）。
    pub fn prim_at(&self, path: &str) -> Result<Prim> {
        Ok(Prim::bind(parse(path)?, Rc::clone(&self.data)))
    }

    /// 定义（或取已有的）节点；`type_name` 为空表示只建 `def`。
    pub fn define_prim(&mut self, path: &str, type_name: &str) -> Result<Prim> {
        let path = parse(path)?;
        if path.is_root() {
            return Err(UsdError::InvalidPath("/ 是根，不能当节点定义".to_string()));
        }
        let created = {
            let mut data = self.data.borrow_mut();
            let created = data.define(&path, type_name);
            if created {
                data.notifier.emit(Change::Added(path.clone()));
            }
            created
        };
        let _ = created;
        Ok(Prim::bind(path, Rc::clone(&self.data)))
    }

    /// 删除一个节点（含子树）。
    pub fn remove_prim(&mut self, path: &str) -> Result<()> {
        let path = parse(path)?;
        let mut data = self.data.borrow_mut();
        if !data.contains(&path) {
            return Err(UsdError::NotFound(path.to_string()));
        }
        data.remove(&path);
        data.notifier.emit(Change::Removed(path));
        Ok(())
    }

    /// 全部节点路径（先序，`/` 不含）。
    #[must_use]
    pub fn prim_paths(&self) -> Vec<SdfPath> {
        self.data.borrow().prims.keys().cloned().collect()
    }

    /// 默认时间范围（秒）；`None` 表示场景没有声明范围。
    #[must_use]
    pub fn time_range(&self) -> Option<(f64, f64)> {
        self.data.borrow().time_range
    }

    /// 声明默认时间范围（起, 止）；同时同步 stage 级 `startTimeCode / endTimeCode`（写文件时落到
    /// `startTimeCode = 起` / `endTimeCode = 止`，数值原样不做帧率换算）；`None` 清掉两者。
    pub fn set_time_range(&mut self, range: Option<(f64, f64)>) {
        {
            let mut data = self.data.borrow_mut();
            data.time_range = range;
            data.start_time_code = range.map(|(start, _)| start);
            data.end_time_code = range.map(|(_, end)| end);
        }
    }

    /// 当前时间（秒）。
    #[must_use]
    pub fn current_time(&self) -> f64 {
        self.time_seconds
    }

    /// 把当前时间设到 `seconds`；时间采样求值在期四。
    pub fn set_time(&mut self, seconds: f64) {
        self.time_seconds = seconds;
    }

    /// 订阅变更；回调在 [`Stage::flush_changes`] 时被调用（同一批修改只通知一次，§8）。
    pub fn subscribe(&mut self, callback: Box<dyn Fn(Change)>) -> ChangeHandle {
        self.data.borrow_mut().notifier.subscribe(callback)
    }

    /// 取消订阅，返回是否存在过。
    pub fn unsubscribe(&mut self, handle: ChangeHandle) -> bool {
        self.data.borrow_mut().notifier.unsubscribe(handle)
    }

    /// 派发累积的变更并交给调用方一份副本（§8：只给路径与变化类型，不带整份数据）。
    pub fn flush_changes(&mut self) -> ChangeBatch {
        self.data.borrow_mut().notifier.take_batch()
    }

    /// 记录一条变更。
    pub fn record(&mut self, change: Change) {
        self.data.borrow_mut().notifier.emit(change);
    }

    /// 尚未派发的变更条数。
    #[must_use]
    pub fn pending_changes(&self) -> usize {
        self.data.borrow().notifier.pending_len()
    }

    /// 场景单位 → 米的边界步进（单位 → 上轴 → 前向 → 手性，§2.1）。
    pub fn boundary_transform(&self) -> Result<AffineTransform> {
        crate::space_convert::to_family_transform(&self.metadata())
    }
}

/// 缺省写出版本。
pub const DEFAULT_VERSION: &str = "1.0";

/// 是否 `.usda` 文本层（大小写不敏感）。
#[must_use]
pub fn is_usda(locator: &str) -> bool {
    locator.to_ascii_lowercase().ends_with(".usda")
}

impl UsdReader for Stage {
    fn open(&mut self, locator: &str, level: ComposeLevel) -> ContractResult<()> {
        self.compose = level;
        self.locator = locator.to_string();
        self.load()?;
        Ok(())
    }

    fn space(&self) -> Option<SpaceConvention> {
        Some(self.data.borrow().metadata.space())
    }
}

impl UsdWriter for Stage {
    fn create(&mut self, locator: &str) -> ContractResult<()> {
        self.data = StageData::new().shared();
        self.locator = locator.to_string();
        self.time_seconds = 0.0;
        Ok(())
    }

    fn save(&mut self, version: &str) -> ContractResult<()> {
        let locator = self.locator.clone();
        if locator.is_empty() {
            return Err(UsdError::Detached("stage::save（还没设定位串）").into());
        }
        let fs = self
            .fs
            .clone()
            .ok_or(UsdError::Detached("stage::save（未注入 FileSystem）"))?;
        let version = if version.is_empty() {
            DEFAULT_VERSION
        } else {
            version
        };
        let text = self.to_text(version)?;
        fs.borrow_mut()
            .write(&locator, text.as_bytes())
            .map_err(|error| UsdError::Io {
                locator: locator.clone(),
                detail: error.to_string(),
            })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;
    use geom23_contracts::error::ContractError;
    use geom23_contracts::fs::{FsChange, FsEntry, WatchId};
    use std::collections::BTreeMap;

    /// 内存文件系统：只为测试与「不落盘也算一遍读写」服务。
    ///
    /// 内部用 `Rc<RefCell<…>>` 共享一份表，所以 `clone` 出来的句柄看到同一批文件：
    /// 一份当 `FsRef` 注入 stage，另一份留在测试里断言内容。
    #[derive(Clone, Default)]
    pub struct MemoryFs {
        files: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
    }

    impl MemoryFs {
        /// 建一份共享文件表。
        pub fn new() -> Self {
            Self::default()
        }

        /// 包成可注入的 `FsRef`。
        pub fn shared(&self) -> FsRef {
            Rc::new(RefCell::new(self.clone()))
        }

        pub fn insert(&self, path: &str, text: &str) {
            self.files
                .borrow_mut()
                .insert(path.to_string(), text.as_bytes().to_vec());
        }

        pub fn text(&self, path: &str) -> Option<String> {
            self.files
                .borrow()
                .get(path)
                .map(|bytes| String::from_utf8(bytes.clone()).unwrap())
        }
    }

    impl FileSystem for MemoryFs {
        fn root(&self) -> &str {
            ""
        }
        fn read(&self, path: &str) -> ContractResult<Vec<u8>> {
            self.files
                .borrow()
                .get(path)
                .cloned()
                .ok_or_else(|| ContractError::Io(format!("no such file: {path}")))
        }
        fn write(&mut self, path: &str, bytes: &[u8]) -> ContractResult<()> {
            self.files
                .borrow_mut()
                .insert(path.to_string(), bytes.to_vec());
            Ok(())
        }
        fn exists(&self, path: &str) -> bool {
            self.files.borrow().contains_key(path)
        }
        fn canonicalize(&self, path: &str) -> ContractResult<String> {
            Ok(path.to_string())
        }
        fn list(&self, _dir: &str) -> ContractResult<Vec<FsEntry>> {
            Ok(Vec::new())
        }
        fn watch(&mut self, _path: &str) -> ContractResult<WatchId> {
            Ok(WatchId(0))
        }
        fn unwatch(&mut self, _watch: WatchId) {}
        fn take_changes(&mut self, _watch: WatchId) -> Vec<FsChange> {
            Vec::new()
        }
    }

    #[test]
    fn create_then_save_writes_a_readable_usda() {
        let disk = MemoryFs::new();
        let fs = disk.shared();
        let mut stage = Stage::create_at(Rc::clone(&fs), "scene.usda").unwrap();
        stage.define_prim("/World", "Xform").unwrap();
        let cube = stage.define_prim("/World/Cube", "Mesh").unwrap();
        cube.attr("size").set(&Value::Double(2.0)).unwrap();
        stage.save().unwrap();

        let text = disk.text("scene.usda").unwrap();
        assert!(text.starts_with("#usda 1.0"), "{text}");
        assert!(text.contains("def Mesh \"Cube\""), "{text}");
    }

    #[test]
    fn open_reads_back_what_was_saved() {
        let disk = MemoryFs::new();
        disk.insert(
            "scene.usda",
            "#usda 1.0\n(\n    metersPerUnit = 1\n)\n\ndef Xform \"World\"\n{\n    def Mesh \"Cube\"\n    {\n        double size = 2\n    }\n}\n",
        );
        let fs = disk.shared();
        let stage = Stage::open(Rc::clone(&fs), "scene.usda").unwrap();
        assert_eq!(stage.metadata().meters_per_unit, 1.0);
        let cube = stage.prim_at("/World/Cube").unwrap();
        assert!(cube.exists().unwrap());
        assert_eq!(cube.type_name().unwrap(), "Mesh");
        assert_eq!(cube.attr("size").get().unwrap(), Value::Double(2.0));
    }

    #[test]
    fn open_full_composes_sublayers_references_and_variants_from_disk() {
        let disk = MemoryFs::new();
        disk.insert(
            "scenes/base.usda",
            "#usda 1.0\n\ndef Xform \"World\"\n{\n    def Mesh \"Cube\"\n    {\n        double size = 2\n        token color = \"red\"\n    }\n}\n",
        );
        disk.insert(
            "scenes/asset.usda",
            "#usda 1.0\n\ndef Xform \"Asset\"\n{\n    def Mesh \"Geo\"\n    {\n        double weight = 3\n    }\n}\n",
        );
        disk.insert(
            "scenes/main.usda",
            "#usda 1.0\n(\n    subLayers = [@./base.usda@]\n)\n\ndef Xform \"World\" (\n    references = @./asset.usda@</Asset>\n)\n{\n    over Mesh \"Cube\"\n    {\n        double size = 4\n    }\n\n    def Xform \"Inst\" (variants = { token look = \"blue\" }) {\n        variantSet \"look\" = {\n            \"blue\" { def Mesh \"Paint\" { double gloss = 1 } }\n        }\n    }\n}\n",
        );
        let fs = disk.shared();
        let stage = Stage::open(Rc::clone(&fs), "scenes/main.usda").unwrap();
        let cube = stage.prim_at("/World/Cube").unwrap();
        assert_eq!(cube.attr("size").get().unwrap(), Value::Double(4.0));
        assert_eq!(cube.attr("color").get().unwrap(), Value::Token("red".into()));
        assert!(stage.prim_at("/World/Geo").unwrap().exists().unwrap());
        assert_eq!(
            stage.prim_at("/World/Geo").unwrap().attr("weight").get().unwrap(),
            Value::Double(3.0)
        );
        assert!(stage.prim_at("/World/Inst/Paint").unwrap().exists().unwrap());
        let stack = crate::layer::layers(&stage).unwrap();
        assert_eq!(stack.len(), 2);
        assert_eq!(stack[0].identifier(), "scenes/main.usda");
        assert_eq!(stack[1].identifier(), "scenes/base.usda");

        // LocalOnly 不读子层、不展开引用：只保留根层作者项
        let local = Stage::open_with(Rc::clone(&fs), "scenes/main.usda", ComposeLevel::LocalOnly).unwrap();
        assert!(!local.prim_at("/World/Geo").unwrap().exists().unwrap());
        assert!(!local.prim_at("/World/Inst/Paint").unwrap().exists().unwrap());
    }

    #[test]
    fn missing_files_and_binary_formats_are_reported() {
        let disk = MemoryFs::new();
        disk.insert("a.usdc", "PXR-USDC");
        let fs = disk.shared();
        assert!(matches!(
            Stage::open(Rc::clone(&fs), "nope.usda"),
            Err(UsdError::Io { .. })
        ));
        assert!(matches!(
            Stage::open(Rc::clone(&fs), "a.usdc"),
            Err(UsdError::Unsupported(_))
        ));
        let mut stage = Stage::create().unwrap();
        assert!(matches!(stage.save(), Err(UsdError::Detached(_))));
        assert!(matches!(
            stage.save_to("x.usda"),
            Err(UsdError::Detached(_))
        ));
    }

    #[test]
    fn contract_traits_are_the_entry_points() {
        let disk = MemoryFs::new();
        let fs = disk.shared();
        let mut stage = Stage::create().unwrap();
        stage.attach_fs(Rc::clone(&fs));
        UsdWriter::create(&mut stage, "via-trait.usda").unwrap();
        stage.define_prim("/World", "Xform").unwrap();
        UsdWriter::save(&mut stage, "1.0").unwrap();
        assert!(disk.text("via-trait.usda").is_some());

        let mut reopened = Stage::create().unwrap();
        reopened.attach_fs(Rc::clone(&fs));
        UsdReader::open(&mut reopened, "via-trait.usda", ComposeLevel::LocalOnly).unwrap();
        assert_eq!(reopened.compose_level(), ComposeLevel::LocalOnly);
        assert_eq!(
            reopened.space().unwrap().meters_per_unit,
            reopened.metadata().meters_per_unit
        );
        assert!(reopened.prim_at("/World").unwrap().exists().unwrap());
    }

    #[test]
    fn defines_and_removals_are_tracked_as_changes() {
        let mut stage = Stage::create().unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        stage.subscribe(Box::new(move |change| sink.borrow_mut().push(change)));
        stage.define_prim("/World", "Xform").unwrap();
        assert_eq!(stage.pending_changes(), 1, "同一节点只记一条 Added");
        let batch = stage.flush_changes();
        assert_eq!(batch.len(), 1);
        assert_eq!(seen.borrow().len(), 1);

        stage.remove_prim("/World").unwrap();
        assert!(matches!(
            stage.remove_prim("/World"),
            Err(UsdError::NotFound(_))
        ));
        assert!(matches!(
            stage.define_prim("/", "Xform"),
            Err(UsdError::InvalidPath(_))
        ));
    }

    #[test]
    fn local_state_is_readable_and_writable() {
        let mut stage = Stage::create().unwrap();
        assert_eq!(stage.locator(), "");
        assert!(!stage.has_fs());
        stage.set_time(2.5);
        assert_eq!(stage.current_time(), 2.5);
        stage.set_time_range(Some((0.0, 10.0)));
        assert_eq!(stage.time_range(), Some((0.0, 10.0)));
        let metadata = StageMetadata {
            meters_per_unit: 1.0,
            ..StageMetadata::default()
        };
        stage.set_metadata(metadata);
        assert_eq!(stage.metadata().meters_per_unit, 1.0);
        // USD 默认单位是厘米：边界步进必须带 0.01
        let default_rows = Stage::create()
            .unwrap()
            .boundary_transform()
            .unwrap()
            .rows();
        assert!((default_rows[0][0] - 0.01).abs() < 1e-12);
        assert_eq!(stage.root().path(), &SdfPath::root());
    }
}
