// USD 符合性待核：未过契约 §21 三闸
//! 是什么：导入导出面板的**落地层**——扫目录、按格式导入、把已载入的模型写回别的格式。
//! 参数和返回：`Loaded`（一份网格 + 它从哪来）、`exts(format)`、`scan(dir, format)`、
//!   `import_dir(dir, format, &mut loaded)`、`export_dir(dir, format, &loaded)`（后两个各返回一句人话）。
//! 一般用法：面板只认按钮键，这几件事全在这里做；**不画像素、不碰窗口**。
//! 用在案例：`geom23-demo-model-io`（`example/model_io/`）。
//!
//! 「案例不预置任何模型」（15 用户定）：这里的模型**只可能**来自用户选的那个目录，
//! 没有任何一个函数会自己造几何。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::io::{self, Format, RawMesh};

/// 一份已载入的模型：网格 + 它从哪个文件来（导出时用同一个名字回去）。
#[derive(Clone, Debug)]
pub struct Loaded {
    /// 网格本体（几何 / UV / 法线 / 材质 / 贴图）。
    pub mesh: RawMesh,
    /// 来源文件（绝对路径）。
    pub source: PathBuf,
}

impl Loaded {
    /// 导出时的默认文件名（不含扩展名）：来源文件的主名。
    ///
    /// 用主名而不是 `mesh.name`：`mesh.name` 是格式内部的物件名（OBJ 里常常是 `default`，
    /// glTF 里常常是 `mesh_0`），拿它出来命名会得到一堆 `default.obj`，用户认不出是哪一份。
    pub fn stem(&self) -> String {
        self.source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "model".to_owned())
    }
}

/// 某格式在磁盘上的扩展名（不含点，小写）；导入按它认文件，导出按第一个拼名字。
///
/// glTF 有两个容器：`.gltf`（JSON + 外链/data URI）与 `.glb`（单文件二进制），两个都认。
/// USD 的两个容器同理（`.usda` 文本 / `.usdz` 归档）。
pub fn exts(format: Format) -> &'static [&'static str] {
    match format {
        Format::Obj => &["obj"],
        Format::Gltf => &["gltf", "glb"],
        Format::Fbx => &["fbx"],
        Format::Usd => &["usda", "usdz"],
    }
}

/// 这个文件是不是 `format` 要的那种（按扩展名，大小写不敏感）。
pub fn matches(path: &Path, format: Format) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    exts(format).iter().any(|want| *want == ext)
}

/// 列出 `dir` 下所有该格式的**文件**（不递归、跳过子目录），按文件名升序。
pub fn scan(dir: &Path, format: Format) -> Result<Vec<PathBuf>, String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("读不了目录 {}：{e}", dir.display()))?;
    let mut out: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("读目录项失败：{e}"))?;
        let path = entry.path();
        if !path.is_file() || !matches(&path, format) {
            continue;
        }
        out.push(path);
    }
    // 排序：目录枚举顺序是文件系统的自由，面板上的「导入了哪几个」要稳定可复现。
    out.sort();
    Ok(out)
}

/// 把 `dir` 里该格式的文件全部导入，追加进 `loaded`（同一个来源文件不重复载入）。
///
/// 返回：一句状态行（成功 / 部分失败 / 一个都没有都各是一句人话，**不静默**）。
pub fn import_dir(dir: &Path, format: Format, loaded: &mut Vec<Loaded>) -> String {
    let files = match scan(dir, format) {
        Ok(files) => files,
        Err(err) => return format!("导入失败：{err}"),
    };
    if files.is_empty() {
        return format!(
            "{} 里没有 .{} 文件",
            dir.display(),
            format.ext()
        );
    }
    let known: HashSet<PathBuf> = loaded.iter().map(|l| l.source.clone()).collect();
    let (mut ok, mut skipped, mut triangles, mut failed) = (0usize, 0usize, 0usize, Vec::new());
    for path in files {
        if known.contains(&path) {
            skipped += 1;
            continue;
        }
        match io::import_file(&path) {
            Ok(mesh) => {
                triangles += mesh.triangle_count();
                loaded.push(Loaded {
                    mesh,
                    source: path,
                });
                ok += 1;
            }
            Err(err) => failed.push(format!(
                "{}：{err}",
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string())
            )),
        }
    }
    let mut msg = format!("已导入 {ok} 个 .{}（+{triangles} 个三角形）", format.ext());
    if skipped > 0 {
        msg.push_str(&format!("，{skipped} 个已载入过"));
    }
    if !failed.is_empty() {
        msg.push_str(&format!("，{} 个失败：{}", failed.len(), failed.join("；")));
    }
    if ok == 0 && failed.is_empty() {
        msg = format!("没有新文件可导入（{} 里的都载入过了）", dir.display());
    }
    msg
}

/// 把 `loaded` 里每一份模型都写成 `dir` 下的 `{来源主名}.{ext}`（重名自动加 `-2`、`-3`）。
///
/// 返回：一句状态行。**没有模型就明说**，不要写一堆空文件出来。
pub fn export_dir(dir: &Path, format: Format, loaded: &[Loaded]) -> String {
    if loaded.is_empty() {
        return "还没有模型：先「导入」一份，再导出".to_owned();
    }
    if let Err(err) = std::fs::create_dir_all(dir) {
        return format!("导出失败：建不了目录 {}：{err}", dir.display());
    }
    let ext = format.ext();
    let mut used: HashSet<String> = HashSet::new();
    let (mut ok, mut bytes, mut failed) = (0usize, 0usize, Vec::new());
    for item in loaded {
        let mut stem = item.stem();
        let mut n = 1usize;
        while !used.insert(stem.to_ascii_lowercase()) {
            n += 1;
            stem = format!("{}-{n}", item.stem());
        }
        let path = dir.join(format!("{stem}.{ext}"));
        match io::export_file(&item.mesh, format, &path) {
            Ok(size) => {
                ok += 1;
                bytes += size;
            }
            Err(err) => failed.push(format!("{stem}.{ext}：{err}")),
        }
    }
    let mut msg = format!(
        "已导出 {ok} 个 .{ext}（{bytes} 字节）→ {}",
        dir.display()
    );
    if !failed.is_empty() {
        msg.push_str(&format!("，{} 个失败：{}", failed.len(), failed.join("；")));
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("_tmp")
            .join(format!("model_io_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    /// 扩展名表：glTF 两个容器都认，大小写不敏感。
    #[test]
    fn extensions_cover_both_containers_and_ignore_case() {
        assert!(matches(Path::new("a.OBJ"), Format::Obj));
        assert!(matches(Path::new("a.glb"), Format::Gltf));
        assert!(matches(Path::new("a.GLTF"), Format::Gltf));
        assert!(matches(Path::new("a.usdz"), Format::Usd));
        assert!(!matches(Path::new("a.obj"), Format::Fbx));
        assert!(!matches(Path::new("a"), Format::Obj));
    }

    /// 扫描只挑该格式的文件、跳过子目录，并按名字排好序（面板上的清单要稳定）。
    #[test]
    fn scan_filters_by_extension_and_sorts() {
        let dir = scratch("scan");
        std::fs::write(dir.join("b.obj"), "x").unwrap();
        std::fs::write(dir.join("a.OBJ"), "x").unwrap();
        std::fs::write(dir.join("c.fbx"), "x").unwrap();
        std::fs::create_dir_all(dir.join("sub.obj")).unwrap();
        let got = scan(&dir, Format::Obj).unwrap();
        assert_eq!(got.len(), 2, "两个 .obj（大小写各一），子目录不算：{got:?}");
        assert!(got[0].ends_with("a.OBJ"));
        assert!(got[1].ends_with("b.obj"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 空目录导入：说「没有」，不返回空串、不报成功。
    #[test]
    fn importing_an_empty_dir_says_so() {
        let dir = scratch("empty");
        let mut loaded = Vec::new();
        let msg = import_dir(&dir, Format::Obj, &mut loaded);
        assert!(msg.contains("没有"), "{msg}");
        assert!(loaded.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 没有模型就点导出：明说「还没有模型」，不写空文件。
    #[test]
    fn exporting_without_models_refuses_politely() {
        let dir = scratch("noexport");
        let msg = export_dir(&dir, Format::Obj, &[]);
        assert!(msg.contains("还没有模型"), "{msg}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "不许写出文件");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
