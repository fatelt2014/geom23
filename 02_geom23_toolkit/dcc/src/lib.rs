// USD 符合性待核：未过契约 §21 三闸
//! 是什么：DCC 软件适配层（`02_geom23_toolkit/dcc`）——把「本仓 USD 交换文件能否被某个
//!   DCC 正确读进去」这件事收口到一个 crate，而不是散在各个 loader / 案例里。
//!
//! 边界（`00_doc/00_必读/USD蓝图/00_蓝图核对清单.md` §17）：
//! - **不读原生工程文件**：`.blend` / `.ma` / `.mb` / `.c4d` / `.hip` 一律不解析；
//!   对接方式只有「DCC 导出成 USD / FBX / glTF 2.0 / OBJ 交换格式 → 第 16 节 loader」。
//! - **不复制场景真值**：`geom23_usd::Stage` 是唯一真值，本层只做「导出文本的 DCC 口径体检」
//!   和「给 DCC 的导入脚本」，不另造网格 / 材质 / 相机。
//! - **不假装支持**：未落地的 DCC 一律返回 [`DccError::Unsupported`]，不静默给个空报告。
//!
//! 模块：`blender` 已落地；`maya` / `c4d` / `houdini` 是与它同一套 trait 的骨骼框架，
//! 以后接哪个就把哪个的 `validate_usda` / `import_script` 换成真实现，调用方不用改。
//!
//! 参数和返回：实现 [`DccAdapter`] 的每个 DCC 都能问 `kind()` / `exchange_formats()` /
//!   `validate_usda()` / `import_script()`；`validate_file()` 是 trait 默认方法（读盘后走同一份体检）。
//! 一般用法：`let report = Blender.validate_file("scene.usda")?; assert!(report.is_ready());`
//! 用在案例：`03_geom23_demo/usd`（导出后可用 `Blender` 体检，见 `tests/blender.rs`）。

use std::error::Error;
use std::fmt;
use std::path::Path;

pub mod blender;
pub mod c4d;
pub mod houdini;
pub mod maya;

/// 支持的 DCC 种类。名字与目录名一一对应，禁止在别处另写字符串。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DccKind {
    Blender,
    Maya,
    C4d,
    Houdini,
}

impl DccKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Blender => "blender",
            Self::Maya => "maya",
            Self::C4d => "c4d",
            Self::Houdini => "houdini",
        }
    }
}

/// 诊断级别：Fatal = 会让 OpenUSD / Blender 拒绝加载或丢材质；Warning = 能加载但口径不对。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Fatal,
    Warning,
}

/// 一条体检结论。`line` 是 1 起始的 USDA 文本行号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    pub severity: Severity,
    pub line: usize,
    pub detail: String,
}

impl Finding {
    pub fn fatal(code: &'static str, line: usize, detail: impl Into<String>) -> Self {
        Self { code, severity: Severity::Fatal, line, detail: detail.into() }
    }

    pub fn warning(code: &'static str, line: usize, detail: impl Into<String>) -> Self {
        Self { code, severity: Severity::Warning, line, detail: detail.into() }
    }
}

/// 某个 DCC 对一份 USDA 的体检报告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterReport {
    pub kind: DccKind,
    pub findings: Vec<Finding>,
}

impl AdapterReport {
    /// 没有 Fatal 就可以交给该 DCC 加载。
    pub fn is_ready(&self) -> bool {
        !self.findings.iter().any(|f| f.severity == Severity::Fatal)
    }

    pub fn fatal_count(&self) -> usize {
        self.findings.iter().filter(|f| f.severity == Severity::Fatal).count()
    }

    pub fn warning_count(&self) -> usize {
        self.findings.iter().filter(|f| f.severity == Severity::Warning).count()
    }

    pub fn has_code(&self, code: &str) -> bool {
        self.findings.iter().any(|f| f.code == code)
    }
}

/// 适配层错误。**骨架 DCC 必须返回 Unsupported**，不许返回一份「看着通过」的空报告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DccError {
    Unsupported(DccKind, &'static str),
    Io(String),
}

impl fmt::Display for DccError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(kind, what) => {
                write!(f, "{} 适配尚未实现：{what}", kind.name())
            }
            Self::Io(msg) => write!(f, "读取交换文件失败：{msg}"),
        }
    }
}

impl Error for DccError {}

/// 所有 DCC 适配器的同一套形状。Blender 已落地，其余三个是骨架。
pub trait DccAdapter {
    fn kind(&self) -> DccKind;

    /// 该 DCC 与本仓交换时走的格式（口径见蓝图 §17：不读原生工程文件）。
    fn exchange_formats(&self) -> &'static [&'static str];

    /// 体检一份 USDA 文本（导出后、交给 DCC 之前调用）。
    fn validate_usda(&self, text: &str) -> Result<AdapterReport, DccError>;

    /// 生成该 DCC 端导入这份交换文件的脚本；不落地时返回 Unsupported。
    fn import_script(&self, path: &str) -> Result<String, DccError>;

    /// 读盘后走同一份体检（trait 默认方法，避免每个 DCC 各写一遍 fs）。
    fn validate_file(&self, path: &Path) -> Result<AdapterReport, DccError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| DccError::Io(format!("{}: {e}", path.display())))?;
        self.validate_usda(&text)
    }
}

/// 按种类取适配器：统一入口，调用方不 import 具体模块。
pub fn adapter(kind: DccKind) -> Box<dyn DccAdapter> {
    match kind {
        DccKind::Blender => Box::new(blender::Blender),
        DccKind::Maya => Box::new(maya::Maya),
        DccKind::C4d => Box::new(c4d::C4d),
        DccKind::Houdini => Box::new(houdini::Houdini),
    }
}
