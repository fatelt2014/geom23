// USD 符合性待核：未过契约 §21 三闸
//! 是什么：模型 IO 的案例门面：格式展示名 + 分布到 3D loader 的导入导出与往返自检。
//! 参数和返回：Format::{ALL, detect, ext, label, tag, filename}；RawMesh（转出 `geom23_3d::loader::RawMesh`）；
//!   RoundTrip；八个具名接口 `import::{obj, gltf, fbx, usd}(path)` 与 `export::{obj, gltf, fbx, usd}(mesh, path)`；
//!   通用入口 `export / export_file / import / import_file / round_trip`。
//! 一般用法：`import_file` 读回用户选的模型 → `RawMesh` 进场景；`export` 把当前模型落盘。
//! 用在案例：geom23-demo-model-io 本体；其他案例直接 `use geom23_demo_model_io::io::{...}`。
//!
//! 编解码已收编进 `geom23-core::codec`（base64 / inflate）、`geom23-2d::image`（PNG / JPEG）与
//! `geom23-3d::loader`（obj / gltf / fbx / usd，含材质与基色贴图），本模块只保留案例用的 `Format`
//! 展示名与 `RoundTrip` 报告；**不提供任何预置几何**（2026-12-15 用户定「案例不自己加模型」）。
//! USD规范要求：USD 是场景真值格式，导出恒 `upAxis="Z"` / `metersPerUnit=1`、不做轴交换（规范 §27.1 / §27.7）；
//!   `usd` 导出写单层 `.usda`（贴图写同目录 `textures/*.png`），`.usdz` 归档同样可被 `import` 读回。
// 2026-12-15 21:05 更新：材质 / 基色贴图已并入三格式导入导出，`format` 不再只有几何。

pub use geom23_3d::loader::RawMesh;

use std::path::Path;

use geom23_3d::loader::{self, ModelFormat};

/// 支持的模型格式（案例展示用的包装，与 `ModelFormat` 一一对应）：USD / FBX / glTF 2.0 / OBJ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Obj,
    Gltf,
    Fbx,
    /// USD：场景真值格式（`.usda` 文本 / `.usdz` 归档），恒 Z-up / 米。
    Usd,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Obj, Format::Gltf, Format::Fbx, Format::Usd];

    /// 展示名（面板 / 日志用）。
    pub fn label(self) -> &'static str {
        match self {
            Format::Obj => "OBJ",
            Format::Gltf => "glTF 2.0",
            Format::Fbx => "FBX",
            Format::Usd => "USD",
        }
    }

    /// 按钮 / 后缀用短标签（`.obj` / `.glTF 2.0` / `.fbx` / `.usda`）。
    pub fn tag(self) -> &'static str {
        match self {
            Format::Obj => ".obj",
            Format::Gltf => ".glTF 2.0",
            Format::Fbx => ".fbx",
            Format::Usd => ".usda",
        }
    }

    /// 文件扩展名（不含点）。
    pub fn ext(self) -> &'static str {
        match self {
            Format::Obj => "obj",
            Format::Gltf => "gltf",
            Format::Fbx => "fbx",
            Format::Usd => "usda",
        }
    }

    /// 扩展名（含点），拼文件名用。
    pub fn filename(self, stem: &str) -> String {
        format!("{stem}.{}", self.ext())
    }

    /// 由扩展名识别格式，大小写不敏感。
    pub fn detect(path: &str) -> Option<Format> {
        match ModelFormat::detect(path)? {
            ModelFormat::Obj => Some(Format::Obj),
            ModelFormat::Gltf => Some(Format::Gltf),
            ModelFormat::Fbx => Some(Format::Fbx),
            ModelFormat::Usd => Some(Format::Usd),
        }
    }

    fn model(self) -> ModelFormat {
        match self {
            Format::Obj => ModelFormat::Obj,
            Format::Gltf => ModelFormat::Gltf,
            Format::Fbx => ModelFormat::Fbx,
            Format::Usd => ModelFormat::Usd,
        }
    }
}

// 2026-12-15 用户定：**案例不预置任何模型**（球 / 立方体 / 圆柱一律不生成）。
// 本模块不公开任何示例几何函数；单元测试里需要一份几何时，在 `#[cfg(test)]` 内
// 用 `RawMesh::from_sdk` 自建，界面上永远不会自己冒出一个模型。

/// 往返自检报告：只报事实，不判断是否「够好」。
#[derive(Clone, Debug, PartialEq)]
pub struct RoundTrip {
    pub format: Format,
    pub src_vertices: usize,
    pub dst_vertices: usize,
    pub src_triangles: usize,
    pub dst_triangles: usize,
    /// 逐顶点位置的最大绝对误差（顶点数一致时才有意义）。
    pub max_position_error: f32,
    /// 文件字节数。
    pub bytes: usize,
}

impl RoundTrip {
    /// 是否逐项相等（位置误差按 1e-5 容差）。
    pub fn is_lossless(&self) -> bool {
        self.src_vertices == self.dst_vertices
            && self.src_triangles == self.dst_triangles
            && self.max_position_error <= 1e-5
    }

    pub fn summary(&self) -> String {
        format!(
            "{}: {}→{} 顶点 / {}→{} 三角 / 误差 {:.2e} / {} B{}",
            self.format.label(),
            self.src_vertices,
            self.dst_vertices,
            self.src_triangles,
            self.dst_triangles,
            self.max_position_error,
            self.bytes,
            if self.is_lossless() { " · ✅" } else { " · ⚠" }
        )
    }
}

/// 导出为 `dir` 下的 `{stem}.{ext}`（目录不存在会先建），返回写出的字节数。
pub fn export(mesh: &RawMesh, format: Format, dir: &Path, stem: &str) -> Result<usize, String> {
    export_file(mesh, format, &dir.join(format.filename(stem)))
}

/// 导出为指定完整路径（父目录不存在会先建；扩展名按 `format` 写）。
pub fn export_file(mesh: &RawMesh, format: Format, path: &Path) -> Result<usize, String> {
    loader::export(mesh, format.model(), path)
}

/// 从 `dir` 下读回 `{stem}.{ext}`（配对 `export` 的往返）。
pub fn import(format: Format, dir: &Path, stem: &str) -> Result<RawMesh, String> {
    import_file(&dir.join(format.filename(stem)))
}

/// 直接按文件路径导入，扩展名决定格式；兼容 `.glb` / `.gltf` / `.obj` / `.fbx`。
pub fn import_file(path: &Path) -> Result<RawMesh, String> {
    loader::import(path)
}

/// 六个对外格式接口之一：按指定格式导入（共用唯一转换点的源轴→Z-up、UV 翻 V 与补法线，2026-12-15 20:24 修；20:55 起带材质与贴图）。
pub mod import {
    use super::RawMesh;
    use std::path::Path;

    /// 导入 `.obj`。
    pub fn obj(path: &Path) -> Result<RawMesh, String> {
        super::loader::import_as(super::ModelFormat::Obj, path)
    }

    /// 导入 glTF 2.0（`.gltf` 外链 / data URI 或 `.glb` 容器）。
    pub fn gltf(path: &Path) -> Result<RawMesh, String> {
        super::loader::import_as(super::ModelFormat::Gltf, path)
    }

    /// 导入 FBX（ASCII 7.x / 二进制 7.x 几何子集）。
    pub fn fbx(path: &Path) -> Result<RawMesh, String> {
        super::loader::import_as(super::ModelFormat::Fbx, path)
    }

    /// 导入 USD（`.usda` 文本 / `.usdz` 归档）：取场景内可见网格的世界变换并合并。
    pub fn usd(path: &Path) -> Result<RawMesh, String> {
        super::loader::import_as(super::ModelFormat::Usd, path)
    }
}

/// 六个对外格式接口之一：导出到指定路径。父目录不存在会先建，返回写出的字节数。
pub mod export {
    use super::RawMesh;
    use std::path::Path;

    /// 导出 `.obj`（同时写真实 `.mtl` 与贴图 PNG）。
    pub fn obj(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
        super::loader::export(mesh, super::ModelFormat::Obj, path)
    }

    /// 导出 glTF 2.0（JSON 文本，几何缓冲与贴图 PNG 内联 data URI，带 PBR 基色材质）。
    pub fn gltf(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
        super::loader::export(mesh, super::ModelFormat::Gltf, path)
    }

    /// 导出 FBX（ASCII 7.x，带 UV 层 / 材质 / 贴图 / Y-up GlobalSettings）。
    pub fn fbx(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
        super::loader::export(mesh, super::ModelFormat::Fbx, path)
    }

    /// 导出 USD（`.usda` 单层；`.usdz` 走归档）：恒 Z-up / 米，材质写成真实 UsdPreviewSurface 图。
    pub fn usd(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
        super::loader::export(mesh, super::ModelFormat::Usd, path)
    }

    /// 导出整份舞台到 `.usda`（真值格式，不是「一份网格」）。
    ///
    /// 走的不是 `loader::export`：后者只认 `RawMesh`，写出去的是单个 `Mesh` 图元，
    /// 灯 / 相机 / 材质图 / 变换层级全丢。舞台导出必须走 `usd_io::file::save`——
    /// 它按节点表整份写，并把贴图落到 `textures/` sidecar（§15 / §25.5）。
    ///
    /// 返回写出的字节数（正文 + sidecar）。
    pub fn stage(stage: &geom23_usd::Stage, path: &Path) -> Result<usize, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("建目录 {} 失败：{e}", parent.display()))?;
            }
        }
        let saved = geom23_usd_io::file::save(path, stage, None)
            .map_err(|e| format!("写 {} 失败：{e}", path.display()))?;
        Ok(saved.bytes)
    }
}

/// 最大逐顶点位置误差；顶点数不等时返回 `f32::MAX`。
fn max_position_error(a: &RawMesh, b: &RawMesh) -> f32 {
    if a.positions.len() != b.positions.len() {
        return f32::MAX;
    }
    let mut max = 0.0f32;
    for (x, y) in a.positions.iter().zip(b.positions.iter()) {
        for k in 0..3 {
            max = max.max((x[k] - y[k]).abs());
        }
    }
    max
}

/// 导出→导入→比对的完整一圈。
pub fn round_trip(mesh: &RawMesh, format: Format, dir: &Path, stem: &str) -> Result<RoundTrip, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("建目录 {} 失败：{e}", dir.display()))?;
    let bytes = export(mesh, format, dir, stem)?;
    let back = import(format, dir, stem)?;
    Ok(RoundTrip {
        format,
        src_vertices: mesh.positions.len(),
        dst_vertices: back.positions.len(),
        src_triangles: mesh.triangle_count(),
        dst_triangles: back.triangle_count(),
        max_position_error: max_position_error(mesh, &back),
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_formats_case_insensitively() {
        assert_eq!(Format::detect("a.obj"), Some(Format::Obj));
        assert_eq!(Format::detect("A.OBJ"), Some(Format::Obj));
        assert_eq!(Format::detect("a.gltf"), Some(Format::Gltf));
        assert_eq!(Format::detect("a.GLB"), Some(Format::Gltf));
        assert_eq!(Format::detect("a.fbx"), Some(Format::Fbx));
        assert_eq!(Format::detect("a.usda"), Some(Format::Usd));
        assert_eq!(Format::detect("a.USDZ"), Some(Format::Usd));
        assert_eq!(Format::detect("a.txt"), None);
        assert_eq!(Format::detect("noext"), None);
    }

    #[test]
    fn sdk_round_trip_keeps_geometry() {
        let raw = RawMesh::from_sdk("cube", &geom23_3d::geom::primitive::cube(0.5));
        raw.validate().unwrap();
        let mesh = raw.to_sdk();
        assert_eq!(mesh.triangle_count(), raw.triangle_count());
        let back = RawMesh::from_sdk("cube", &mesh);
        assert_eq!(back.positions.len(), raw.positions.len());
        assert_eq!(back.indices, raw.indices);
        assert!(max_position_error(&raw, &back) < 1e-6);
    }

    #[test]
    fn validate_rejects_bad_indices() {
        let mut raw = RawMesh::default();
        raw.positions.push([0.0; 3]);
        raw.indices = vec![0, 1];
        assert!(raw.validate().is_err());
    }

    /// USD 往返：几何（Z-up 位置 + 翻转回内部约定的 UV）与材质基色。
    #[test]
    fn usd_round_trip_keeps_geometry() {
        let dir = std::env::temp_dir().join(format!("geom23_demo_io_usd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut raw = RawMesh::from_sdk("cube", &geom23_3d::geom::primitive::cube(0.5));
        raw.materials = vec![geom23_3d::loader::RawMaterial {
            name: "Red".into(),
            diffuse_color: [0.8, 0.2, 0.1, 1.0],
            metallic: 0.1,
            roughness: 0.45,
            diffuse_color_texture: None,
            ..Default::default()
        }];
        raw.parts.clear();
        let rt = round_trip(&raw, Format::Usd, &dir, "cube").unwrap();
        assert_eq!(rt.src_vertices, rt.dst_vertices);
        assert_eq!(rt.src_triangles, rt.dst_triangles);
        assert!(rt.max_position_error <= 1e-5, "USD 往返位置误差 {}", rt.max_position_error);
        let text = std::fs::read_to_string(dir.join("cube.usda")).unwrap();
        assert!(text.contains("upAxis = \"Z\""));
        assert!(text.contains("UsdPreviewSurface"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `export::stage`：舞台整份写出，不是「一份网格」。
    ///
    /// 反例（改动前）：`04_io` 只有 `loader::export`，它认 `RawMesh`，写出来只有一个 `Mesh` 图元；
    /// 灯 / 相机 / 变换层级 / 材质图全丢——「舞台是唯一真值」这条就没有导出出口。
    #[test]
    fn stage_export_writes_the_whole_stage() {
        use geom23_usd::{Node, ScenePath, Stage};
        let mut stage = Stage::new();
        if stage.nodes.is_empty() {
            stage.nodes.push(Node::group(
                ScenePath::parse("/World").expect("合法 prim 路径"),
                None,
            ));
        }
        let dir = std::env::temp_dir().join(format!("geom23_io_stage_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scene.usda");

        let bytes = export::stage(&stage, &path).expect("舞台导出失败");
        assert!(bytes > 0);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("upAxis = \"Z\""), "舞台导出必须 Z-up：\n{text}");
        assert!(text.contains("def Xform \"World\""), "缺默认 prim：\n{text}");

        // 读回来：`/World` 在节点表里（不是只剩一个 Mesh）；整份舞台可再被 `file::load` 解析。
        let loaded =
            geom23_usd_io::file::load(&path, &geom23_usd::Limits::DEFAULT).expect("舞台读回失败");
        assert!(
            loaded
                .stage
                .find_node(&ScenePath::parse("/World").expect("合法 prim 路径"))
                .is_some(),
            "读回的舞台丢了默认 prim"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
