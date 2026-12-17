// USD 符合性待核：未过契约 §21 三闸
//! 文件级入口：`load`（usda / usdz + 同目录 sidecar）与 `save`（usda + sidecar / usdz）。
//! 安全：先校验文件字节数上限（§25.5.1），再解析；sidecar 缺失可开、哈希不符拒绝加载（§24.2 / 24.3）。

use crate::usda;
use crate::usdz;
use crate::IoError;
use crate::sha256;
use geom23_usd::{Diagnostics, Limits, Sidecar, Stage};
use std::path::{Path, PathBuf};

/// 加载结果：舞台 + 可选 sidecar + USD 内容哈希 + 诊断。
pub struct Loaded {
    pub stage: Stage,
    pub sidecar: Option<Sidecar>,
    pub hash: [u8; 32],
    pub diagnostics: Diagnostics,
}

/// 保存结果：写出字节数、哈希、sidecar 路径。
pub struct Saved {
    pub bytes: usize,
    pub hash: [u8; 32],
    pub sidecar_path: Option<PathBuf>,
}

/// 内存解码：`bytes` 是 usda 文本或 usdz（PK 头）。`name` 仅用于错误信息。
pub fn load_bytes(name: &str, bytes: &[u8], limits: &Limits) -> Result<Loaded, IoError> {
    if bytes.len() as u64 > limits.file_bytes {
        return Err(IoError::new(
            "usd.err.security.limit",
            format!("{name}: file exceeds {} bytes", limits.file_bytes),
        ));
    }
    let hash = sha256::digest(bytes);
    let mut diagnostics = Diagnostics::default();
    let is_zip = bytes.len() >= 4 && &bytes[..2] == b"PK";
    let (text, _zip_entries) = if is_zip {
        let entries = usdz::read(bytes, limits)?;
        let (_, data) = usdz::find_usda_entry(&entries).ok_or_else(|| {
            IoError::new("usd.err.security.zip", "usdz has no .usda layer entry")
        })?;
        let s = String::from_utf8(data.clone()).map_err(|_| {
            IoError::new("usd.err.security.value", "usda layer is not valid UTF-8")
        })?;
        (s, Some(entries))
    } else {
        let s = std::str::from_utf8(bytes)
            .map_err(|_| IoError::new("usd.err.security.value", "usda is not valid UTF-8"))?
            .to_string();
        (s, None)
    };
    let stage = usda::import(&text, limits, &mut diagnostics)?;
    Ok(Loaded {
        stage,
        sidecar: None,
        hash,
        diagnostics,
    })
}

fn sidecar_path_for(usd_path: &Path) -> PathBuf {
    let mut p = usd_path.to_path_buf();
    p.set_extension("geom23.json");
    p
}

/// 从磁盘加载 `.usda` 或 `.usdz`；同目录同名 `.geom23.json` 存在则按哈希校验后加载（缺失可开）。
pub fn load(path: &Path, limits: &Limits) -> Result<Loaded, IoError> {
    let bytes = std::fs::read(path)
        .map_err(|e| IoError::new("usd.err.io.read", format!("{}: {e}", path.display())))?;
    let mut loaded = load_bytes(&path.display().to_string(), &bytes, limits)?;
    let sc_path = sidecar_path_for(path);
    if let Ok(sc_text) = std::fs::read_to_string(&sc_path) {
        match crate::sidecar::parse_checked(&sc_text, &loaded.hash, &mut loaded.diagnostics) {
            Ok(sc) => loaded.sidecar = Some(sc),
            Err(_) => { /* 诊断已写入 diagnostics；按 §24.2 拒绝加载 sidecar，不阻断 USD */ }
        }
    }
    Ok(loaded)
}

fn write_with_sidecar(path: &Path, text: &str, sidecar: Option<Sidecar>) -> Result<Saved, IoError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                IoError::new("usd.err.io.write", format!("{}: {e}", parent.display()))
            })?;
        }
    }
    std::fs::write(path, text.as_bytes())
        .map_err(|e| IoError::new("usd.err.io.write", format!("{}: {e}", path.display())))?;
    let hash = sha256::digest(text.as_bytes());
    let mut sidecar_path = None;
    if let Some(mut sc) = sidecar {
        sc.usd.1 = hash;
        let p = sidecar_path_for(path);
        // 相对文件名进 sidecar，不写绝对路径。
        if let Some(file_name) = path.file_name().and_then(|s| s.to_str()) {
            sc.usd.0 = geom23_usd::AssetPath::new(&format!("./{file_name}"))
                .unwrap_or_else(|| geom23_usd::AssetPath::verbatim(format!("./{file_name}")));
        }
        let json = crate::sidecar::write(&sc);
        std::fs::write(&p, json.as_bytes())
            .map_err(|e| IoError::new("usd.err.io.write", format!("{}: {e}", p.display())))?;
        sidecar_path = Some(p);
    }
    Ok(Saved {
        bytes: text.len(),
        hash,
        sidecar_path,
    })
}

/// 写 `.usda`（总是单层单文件，§21.13）；给了 sidecar 则同时写同名 `.geom23.json`。
pub fn save(path: &Path, stage: &Stage, sidecar: Option<Sidecar>) -> Result<Saved, IoError> {
    let text = usda::export(stage);
    write_with_sidecar(path, &text, sidecar)
}

/// 写 `.usdz`（内含 `<stem>.usda`；给了 sidecar 则一并放进归档）。
pub fn save_usdz(path: &Path, stage: &Stage, sidecar: Option<Sidecar>) -> Result<Saved, IoError> {
    let text = usda::export(stage);
    let hash = sha256::digest(text.as_bytes());
    let usda_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| format!("{s}.usda"))
        .unwrap_or_else(|| "scene.usda".to_string());
    let mut entries = vec![(usda_name, text.into_bytes())];
    if let Some(mut sc) = sidecar {
        sc.usd.1 = hash;
        sc.usd.0 = geom23_usd::AssetPath::verbatim("./scene.usda");
        let json = crate::sidecar::write(&sc);
        entries.push(("scene.geom23.json".to_string(), json.into_bytes()));
    }
    let bytes = usdz::write(&entries)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                IoError::new("usd.err.io.write", format!("{}: {e}", parent.display()))
            })?;
        }
    }
    std::fs::write(path, &bytes)
        .map_err(|e| IoError::new("usd.err.io.write", format!("{}: {e}", path.display())))?;
    Ok(Saved {
        bytes: bytes.len(),
        hash,
        sidecar_path: None,
    })
}
