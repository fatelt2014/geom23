//! 清单：递归读 `02_API` 下的 `lN_geom23_*.md`（2026-12-26 起在 `01_geom23_SDK_API/` 子目录里，
//! 以后并列放 `02_geom23_engine_API/` 等，所以按文件名认、不认死目录），解析出每条函数，
//! 再与 `api_probe` 的实有探针做差集。
//!
//! `02_API` 的格式（由 `00_工具/api_scan.py` 生成）是这样，别凭记忆改解析：
//!
//! ```text
//! ## `l1_geom23_math::error`
//!
//! 文件：`src/00_base/01_error.rs`
//!
//! ```rust
//! approx_eq(lhs: f64, rhs: f64) -> bool
//! ```
//! 按默认容差比较两个浮点数。
//! ```
//!
//! 判据：代码块首行不含 `=`（常量与类型别名都有 `=`），且 `(` 之前没有空格
//! （`fn x` / `struct X` 都有空格）。`Type::name(` 是方法。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use geom23_contracts::fs::FileSystem;

/// 清单里的一条函数。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    /// 短库名，与 `api_probe` 的 `lib` 一致，如 `math`。
    pub lib: String,
    /// 模块路径（已去掉 crate 前缀），如 `error`。
    pub module: String,
    /// 函数名（方法只有后半段），如 `approx_eq`。
    pub func: String,
    /// 方法的接收者类型，如 `Array`；自由函数为 `None`。
    pub owner: Option<String>,
}

impl Entry {
    /// 探针清单里的写法：`模块::函数`。
    pub fn key(&self) -> String {
        format!("{}::{}", self.module, self.func)
    }

    /// 是否要先造出对象才能调（方法 / 带 `&self`）。
    pub fn needs_instance(&self) -> bool {
        self.owner.is_some()
    }
}

/// 一条的归属分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 已有探针。
    Probed,
    /// 要先造对象，探针不做。
    NeedsInstance,
    /// 自由函数但没探针——真欠账。
    Gap,
}

/// 一条带分类的结果。
pub struct Row {
    /// 原始条目。
    pub entry: Entry,
    /// 分类。
    pub kind: Kind,
}

/// 全量差集结果。
pub struct Report {
    /// 逐条结果。
    pub rows: Vec<Row>,
}

impl Report {
    /// 已探针条数。
    pub fn probed(&self) -> usize {
        self.count(Kind::Probed)
    }

    /// 需实例条数。
    pub fn needs_instance(&self) -> usize {
        self.count(Kind::NeedsInstance)
    }

    /// 可补条数。
    pub fn gaps(&self) -> usize {
        self.count(Kind::Gap)
    }

    /// 全量条数。
    pub fn total(&self) -> usize {
        self.rows.len()
    }

    fn count(&self, kind: Kind) -> usize {
        self.rows.iter().filter(|r| r.kind == kind).count()
    }
}

/// 读目录下（含子目录）全部 `lN_geom23_*.md`。
///
/// `02_API` 拆成 `01_geom23_SDK_API/`、`02_geom23_engine_API/` 等子目录后，清单文件不再平铺在顶层；
/// 只按文件名认（`l` 开头且含 `_geom23_`），索引 / 说明 / 引擎 API 文档都不算清单。
pub fn load(dir: &Path) -> Result<Vec<Entry>, String> {
    let fs = geom23_platform::fs::SandboxFs::new("")
        .map_err(|error| format!("清单扫描：文件系统不可用：{error}"))?;
    let mut files = Vec::new();
    collect_list_files(&fs, dir, &mut files)?;
    files.sort();

    let mut out = Vec::new();
    for path in files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("文件名不是 UTF-8：{}", path.display()))?;
        let lib = short_lib_name(stem);
        let bytes = fs
            .read(&path.to_string_lossy())
            .map_err(|e| format!("{}：{e}", path.display()))?;
        let text = String::from_utf8(bytes).map_err(|e| format!("{}：{e}", path.display()))?;
        out.extend(parse_md(&text, stem, &lib));
    }
    Ok(out)
}

/// 递归收集清单元数据文件（子目录出错直接报，不静默吞）。
fn collect_list_files(
    fs: &dyn FileSystem,
    dir: &Path,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs
        .list(&dir.to_string_lossy())
        .map_err(|e| format!("{}：{e}", dir.display()))?;
    for entry in entries {
        let path = PathBuf::from(&entry.path);
        if entry.is_dir {
            collect_list_files(fs, &path, out)?;
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('l') && n.contains("_geom23_"))
        {
            out.push(path);
        }
    }
    Ok(())
}

/// `l1_geom23_math` → `math`。
fn short_lib_name(stem: &str) -> String {
    stem.split_once("_geom23_")
        .map(|(_, rest)| rest.to_string())
        .unwrap_or_else(|| stem.to_string())
}

/// 解析一份 md。
fn parse_md(text: &str, crate_name: &str, lib: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut module = String::new();
    let lines: Vec<&str> = text.lines().collect();

    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(rest) = line.strip_prefix("## `") {
            if let Some(title) = rest.strip_suffix('`') {
                module = title
                    .strip_prefix(&format!("{crate_name}::"))
                    .unwrap_or(title)
                    .to_string();
            }
        } else if line.trim() == "```rust" {
            if let Some(sig) = lines.get(i + 1) {
                if let Some((owner, func)) = parse_sig(sig) {
                    if !module.is_empty() {
                        out.push(Entry {
                            lib: lib.to_string(),
                            module: module.clone(),
                            func,
                            owner,
                        });
                    }
                }
            }
            // 跳过整块，别把块里的注释行当成条目。
            i += 2;
            while i < lines.len() && lines[i].trim() != "```" {
                i += 1;
            }
        }
        i += 1;
    }
    out
}

/// 从一行签名里取 `(接收者类型, 函数名)`；不是函数就返回 `None`。
fn parse_sig(sig: &str) -> Option<(Option<String>, String)> {
    let sig = sig.trim();
    if sig.is_empty() || sig.contains('=') || sig.contains(' ') && !sig.contains('(') {
        return None;
    }
    let open = sig.find('(')?;
    let head = sig[..open].trim();
    if head.is_empty() || head.contains(' ') {
        return None;
    }

    // `Type::name(` 是方法；再补一条：参数里有 `&self` / `&mut self` 也算。
    let receiver_self = {
        let params = &sig[open..];
        params.contains("&self") || params.contains("&mut self")
    };

    if let Some(pos) = head.find("::") {
        let owner = &head[..pos];
        let func = &head[pos + 2..];
        if owner.chars().next().is_some_and(|c| c.is_uppercase()) && !func.is_empty() {
            return Some((Some(owner.to_string()), func.to_string()));
        }
        return None;
    }

    if receiver_self {
        return Some((Some("(self)".to_string()), head.to_string()));
    }
    Some((None, head.to_string()))
}

/// 与 `api_probe` 的实有探针做差集。
pub fn diff(entries: Vec<Entry>, libs: &[String]) -> Report {
    let probed: BTreeSet<(String, String)> = api_probe::registry::CASES
        .iter()
        .map(|c| (c.lib.to_string(), c.name.to_string()))
        .collect();

    let rows = entries
        .into_iter()
        .filter(|e| libs.is_empty() || libs.contains(&e.lib))
        .map(|entry| {
            let kind = if probed.contains(&(entry.lib.clone(), entry.key())) {
                Kind::Probed
            } else if entry.needs_instance() {
                Kind::NeedsInstance
            } else {
                Kind::Gap
            };
            Row { entry, kind }
        })
        .collect();

    Report { rows }
}

#[cfg(test)]
mod tests {
    use super::{load, parse_md, parse_sig, short_lib_name};

    #[test]
    fn load_walks_subdirectories() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../02_API/01_geom23_SDK_API");
        let got = load(&root).expect("仓库 02_API 清单元数据要能读到");
        assert!(got.iter().any(|entry| entry.lib == "math" && entry.key() == "error::approx_eq"));
        assert!(got.iter().all(|entry| !entry.lib.is_empty()));
    }

    #[test]
    fn lib_name_is_shortened() {
        assert_eq!(short_lib_name("l1_geom23_math"), "math");
        assert_eq!(short_lib_name("l0_geom23_contracts"), "contracts");
    }

    #[test]
    fn free_function_is_parsed() {
        let (owner, name) = parse_sig("approx_eq(lhs: f64, rhs: f64) -> bool").expect("函数");
        assert_eq!(owner, None);
        assert_eq!(name, "approx_eq");
    }

    #[test]
    fn method_carries_owner() {
        let (owner, name) = parse_sig("Array::dot(&self, rhs: &Array) -> f64").expect("方法");
        assert_eq!(owner.as_deref(), Some("Array"));
        assert_eq!(name, "dot");
    }

    #[test]
    fn self_param_marks_instance() {
        let (owner, name) = parse_sig("sample(&mut self, name: &'static str, elapsed_ms: f64)")
            .expect("trait 方法");
        assert_eq!(owner.as_deref(), Some("(self)"), "带 &mut self 就是要实例");
        assert_eq!(name, "sample");
    }

    #[test]
    fn types_consts_and_aliases_are_not_functions() {
        assert!(parse_sig("struct Array {").is_none());
        assert!(parse_sig("const EPS: f64 = 1e-12").is_none());
        assert!(parse_sig("type MathResult<T> = core::result::Result<T, MathError>").is_none());
        assert!(
            parse_sig("fn free_style(x: f64) -> f64").is_none(),
            "带 fn 的不该被当成条目"
        );
    }

    #[test]
    fn md_walk_reads_module_and_entries() {
        let md = "\
# l1_geom23_math API

## `l1_geom23_math::error`

文件：`src/00_base/01_error.rs`

```rust
approx_eq(lhs: f64, rhs: f64) -> bool
```
按默认容差比较。

```rust
const EPS: f64 = 1e-12
```
容差。
";
        let got = parse_md(md, "l1_geom23_math", "math");
        assert_eq!(got.len(), 1, "常量不该进函数清单：{got:?}");
        assert_eq!(got[0].module, "error");
        assert_eq!(got[0].func, "approx_eq");
        assert_eq!(got[0].key(), "error::approx_eq");
    }
}
