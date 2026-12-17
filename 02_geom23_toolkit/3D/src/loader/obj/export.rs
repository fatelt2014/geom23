// USD 符合性待核：未过契约 §21 三闸
//! 是什么：OBJ 导出（几何 + 材质 + 贴图）。
//! 参数和返回：export(&RawMesh, &Path) -> Result<usize, String>。
//! 一般用法：顶点索引从 1 开始；按 `parts` 切 `usemtl` 子网格；同名 `.mtl` 写 Kd / d / Pr / Pm 与 `map_Kd`，基色贴图另存为同目录 PNG。
//! 用在案例：geom23-demo-model-io
// 2026-12-15 20:55 扩展：输出真实 MTL 与贴图 PNG（此前只写占位 MTL）。

use std::fs;
use std::path::Path;

use super::super::{RawMesh, RawMaterial, texture_to_rgba8};

/// 把材质名规整成 MTL 可用且不重名的名字。
fn unique_names(mesh: &RawMesh) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (i, m) in mesh.materials.iter().enumerate() {
        let base = if m.name.trim().is_empty() { format!("material_{i}") } else { m.name.trim().to_owned() };
        let mut name = base.clone();
        let mut k = 1usize;
        while names.contains(&name) {
            name = format!("{base}_{k}");
            k += 1;
        }
        names.push(name);
    }
    if names.is_empty() {
        names.push("default".into());
    }
    names
}

/// 导出 OBJ + 同名 `.mtl` + 贴图 PNG。返回 obj 文件字节数。
pub fn export(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
    if !mesh.indices.len().is_multiple_of(3) {
        return Err("OBJ 导出要求索引数是 3 的倍数".into());
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let names = unique_names(mesh);
    let mut out = String::new();
    out.push_str("# geom23 3D loader OBJ export\n");
    out.push_str(&format!("o {}\n", mesh.name));
    let mtl_name = format!("{stem}.mtl");
    out.push_str(&format!("mtllib {mtl_name}\n"));
    for p in &mesh.positions {
        out.push_str(&format!("v {} {} {}\n", p[0], p[1], p[2]));
    }
    for uv in &mesh.uvs {
        out.push_str(&format!("vt {} {}\n", uv[0], uv[1]));
    }
    for n in &mesh.normals {
        out.push_str(&format!("vn {} {} {}\n", n[0], n[1], n[2]));
    }
    // 子网格：`part_slices` 在 parts 为空时给整份 indices + 材质 0。
    let slices = mesh.part_slices();
    let mut last_mat: Option<usize> = None;
    for (idx_slice, mat) in &slices {
        // 找回材质下标（同值取首个匹配）以取对应的唯一名。
        let mi = mesh
            .materials
            .iter()
            .position(|m| std::ptr::eq(m, *mat))
            .unwrap_or(0);
        if last_mat != Some(mi) {
            out.push_str(&format!("usemtl {}\n", names.get(mi).cloned().unwrap_or_else(|| "default".into())));
            last_mat = Some(mi);
        }
        // 索引可能不是 0 起点：OBJ 面索引为 1 基。
        for tri in idx_slice.chunks_exact(3) {
            let (a, b, c) = (tri[0] + 1, tri[1] + 1, tri[2] + 1);
            out.push_str(&format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n"));
        }
    }
    fs::write(path, out.as_bytes()).map_err(|e| format!("写 {} 失败：{e}", path.display()))?;

    // MTL：逐材质写 Kd / d / Pr / Pm；有基色贴图则写 PNG 文件并挂 map_Kd。
    let mut mtl = String::new();
    for (i, m) in mesh.materials.iter().enumerate() {
        let material = m as &RawMaterial;
        let name = names.get(i).cloned().unwrap_or_else(|| "default".into());
        mtl.push_str(&format!("newmtl {name}\n"));
        mtl.push_str(&format!(
            "Kd {} {} {}\n",
            material.diffuse_color[0], material.diffuse_color[1], material.diffuse_color[2]
        ));
        mtl.push_str(&format!("d {}\n", material.diffuse_color[3]));
        mtl.push_str(&format!("Pr {}\n", material.roughness));
        mtl.push_str(&format!("Pm {}\n", material.metallic));
        if let Some(tex) = &material.diffuse_color_texture {
            let png_name = format!("{stem}_tex{i}.png");
            let png_path = dir.join(&png_name);
            let rgba = texture_to_rgba8(tex);
            let bytes = geom23_2d::image::png::encode::encode_rgba(tex.w, tex.h, &rgba);
            fs::write(&png_path, bytes).map_err(|e| format!("写 {} 失败：{e}", png_path.display()))?;
            mtl.push_str(&format!("map_Kd {png_name}\n"));
        }
        mtl.push('\n');
    }
    if mesh.materials.is_empty() {
        mtl.push_str("newmtl default\nKd 0.8 0.8 0.8\n");
    }
    let mtl_path = path.with_extension("mtl");
    fs::write(&mtl_path, mtl).map_err(|e| format!("写 {} 失败：{e}", mtl_path.display()))?;
    Ok(out.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_cube() {
        let dir = std::env::temp_dir().join("geom23_3d_obj_test");
        std::fs::create_dir_all(&dir).unwrap();
        let mesh = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        let path = dir.join("cube.obj");
        export(&mesh, &path).unwrap();
        let back = super::super::import::import(&path).unwrap();
        assert_eq!(back.positions.len(), mesh.positions.len());
        assert_eq!(back.indices, mesh.indices);
        assert_eq!(back.normals.len(), mesh.normals.len());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn writes_material_and_texture_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_obj_export_mtl_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mesh = RawMesh::from_sdk("tri", &crate::geom::primitive::cube(0.5));
        let png = crate::loader::tests_support::tiny_red_png();
        mesh.materials[0] = super::super::super::RawMaterial {
            name: "paint".into(),
            diffuse_color: [0.2, 0.4, 0.6, 0.5],
            metallic: 0.7,
            roughness: 0.3,
            diffuse_color_texture: Some(super::super::super::texture_from_bytes(&png).unwrap()),
            ..super::super::super::RawMaterial::default()
        };
        let path = dir.join("m.obj");
        export(&mesh, &path).unwrap();
        let back = super::super::import::import(&path).unwrap();
        assert!(!back.materials.is_empty());
        let m = &back.materials[0];
        assert_eq!(m.name, "paint");
        assert!((m.diffuse_color[0] - 0.2).abs() < 1e-5);
        assert!((m.metallic - 0.7).abs() < 1e-5);
        assert!(m.diffuse_color_texture.is_some(), "导出的 map_Kd 没被读回");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
