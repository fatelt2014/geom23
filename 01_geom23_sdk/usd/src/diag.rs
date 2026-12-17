// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §14 诊断。
//! 参数和返回：`Severity` / `Diagnostic` / `Diagnostics`（收集器，超上限折叠汇总）。
//! 一般用法：每条丢弃 / 降级 / 近似都必须产生一条，禁止静默（§14.3 / J?）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§14（14.1–14.4）、§25.5.11（诊断洪泛折叠）。

use crate::limits::Limits;

/// 诊断级别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// 无法继续，返回 Err，不产生半个场景。
    Fatal,
    /// 局部坏，跳过该处继续。
    Recoverable,
    /// 合法但不支持，记录后继续。
    Ignored,
}

/// 一条诊断。每条丢弃/降级/近似都必须产生一条，禁止静默。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// 级别。
    pub severity: Severity,
    /// 稳定码，只加不改，UI 与测试按它筛选（§14.2）。
    pub code: &'static str,
    /// 人可读路径（不是句柄），如 `/World/Assets/Obj_000/Mesh`。
    pub path: String,
    /// 一句话原因，含关键数值。
    pub detail: String,
}

impl Diagnostic {
    pub fn new(
        severity: Severity,
        code: &'static str,
        path: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            code,
            path: path.into(),
            detail: detail.into(),
        }
    }

    pub fn fatal(code: &'static str, path: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(Severity::Fatal, code, path, detail)
    }

    pub fn recoverable(
        code: &'static str,
        path: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self::new(Severity::Recoverable, code, path, detail)
    }

    pub fn ignored(code: &'static str, path: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(Severity::Ignored, code, path, detail)
    }
}

/// 诊断收集器。超过 `limits.diagnostics` 条后折叠成一条汇总（§25.5.11）。
#[derive(Clone, Debug)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
    dropped: usize,
    limit: usize,
}

impl Default for Diagnostics {
    fn default() -> Self {
        Self::with_limit(Limits::default().diagnostics)
    }
}

impl Diagnostics {
    pub fn with_limit(limit: usize) -> Self {
        Self {
            items: Vec::new(),
            dropped: 0,
            limit,
        }
    }

    /// 追加一条；超过上限时只计数，不逐条进 UI。
    pub fn push(&mut self, d: Diagnostic) {
        if self.items.len() < self.limit {
            self.items.push(d);
        } else {
            self.dropped += 1;
        }
    }

    pub fn fatal(&mut self, code: &'static str, path: impl Into<String>, detail: impl Into<String>) {
        self.push(Diagnostic::fatal(code, path, detail));
    }

    pub fn recoverable(
        &mut self,
        code: &'static str,
        path: impl Into<String>,
        detail: impl Into<String>,
    ) {
        self.push(Diagnostic::recoverable(code, path, detail));
    }

    pub fn ignored(&mut self, code: &'static str, path: impl Into<String>, detail: impl Into<String>) {
        self.push(Diagnostic::ignored(code, path, detail));
    }

    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 按稳定码筛选（UI 与测试用，§14.2）。
    pub fn by_code(&self, code: &str) -> Vec<&Diagnostic> {
        self.items.iter().filter(|d| d.code == code).collect()
    }

    pub fn has_code(&self, code: &str) -> bool {
        self.items.iter().any(|d| d.code == code)
    }

    pub fn has_fatal(&self) -> bool {
        self.items.iter().any(|d| d.severity == Severity::Fatal)
    }

    /// 因超过上限而未逐条记录的条数（折叠汇总）。
    pub fn dropped(&self) -> usize {
        self.dropped
    }
}
