// USD 符合性待核：未过契约 §21 三闸
//! 是什么：FBX 导出：ASCII 7.x（Vertices / PolygonVertexIndex / Normals / UV + 材质 / 贴图 / GlobalSettings）。
//! 参数和返回：export(&RawMesh, &Path) -> Result<usize, String>。
//! 一般用法：PolygonVertexIndex 末索引写 -(idx+1)；只出三角面；GlobalSettings 写 Y-up（UpAxis=1）与 UnitScaleFactor=100；按子网格写 LayerElementMaterial。
//! 用在案例：geom23-demo-model-io
// 2026-12-15 20:55 扩展：UV 层、材质（DiffuseColor/Opacity/Shininess）与贴图文件 + 连接，GlobalSettings（轴/单位）。

use std::fs;
use std::path::Path;

use super::super::{RawMesh, RawMaterial, texture_to_rgba8};

/// 导出 ASCII FBX 7.x（几何 + UV + 材质 + 贴图，Y-up，米）。
pub fn export(mesh: &RawMesh, path: &Path) -> Result<usize, String> {
    if !mesh.indices.len().is_multiple_of(3) {
        return Err("FBX 导出要求索引数是 3 的倍数".into());
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let mut out = String::new();
    out.push_str("; FBX 7.3.0 project file\n; geom23 ASCII FBX export (mesh + uv + material)\n");
    out.push_str("FBXHeaderExtension:  {\n\tFBXHeaderVersion: 1003\n\tFBXVersion: 7300\n}\n");
    // GlobalSettings：导出恒为 Y-up、1 单位 = 1 米（UnitScaleFactor=100 表示 100 cm）。
    out.push_str("GlobalSettings:  {\n\tVersion: 1000\n\tProperties70:  {\n");
    out.push_str("\t\tP: \"UpAxis\", \"int\", \"Integer\", \"\",1\n");
    out.push_str("\t\tP: \"UpAxisSign\", \"int\", \"Integer\", \"\",1\n");
    out.push_str("\t\tP: \"FrontAxis\", \"int\", \"Integer\", \"\",2\n");
    out.push_str("\t\tP: \"FrontAxisSign\", \"int\", \"Integer\", \"\",1\n");
    out.push_str("\t\tP: \"CoordAxis\", \"int\", \"Integer\", \"\",0\n");
    out.push_str("\t\tP: \"CoordAxisSign\", \"int\", \"Integer\", \"\",1\n");
    out.push_str("\t\tP: \"UnitScaleFactor\", \"double\", \"Number\", \"\",100\n");
    out.push_str("\t}\n}\n");

    // 每三角形对应的材质下标（parts 为空 → 全部 0）。
    let tri_count = mesh.indices.len() / 3;
    let mut tri_mat = vec![0usize; tri_count];
    if !mesh.parts.is_empty() && !mesh.materials.is_empty() {
        for p in &mesh.parts {
            let first = p.index_start / 3;
            let last = (p.index_start + p.index_count).min(mesh.indices.len()) / 3;
            for t in first..last {
                if let Some(slot) = tri_mat.get_mut(t) {
                    *slot = p.material;
                }
            }
        }
    }
    let materials: Vec<RawMaterial> = if mesh.materials.is_empty() {
        vec![RawMaterial::default()]
    } else {
        mesh.materials.clone()
    };

    out.push_str("Objects:  {\n");
    out.push_str(&format!("\tGeometry: 100, \"Geometry::{}\", \"Mesh\" {{\n", mesh.name));
    out.push_str(&format!("\t\tVertices: *{} {{\n\t\t\ta: ", mesh.positions.len() * 3));
    out.push_str(&join_f32(mesh.positions.iter().flatten().copied()));
    out.push_str("\n\t\t}\n");
    out.push_str(&format!("\t\tPolygonVertexIndex: *{} {{\n\t\t\ta: ", mesh.indices.len()));
    let idx: Vec<String> = mesh
        .indices
        .chunks_exact(3)
        .flat_map(|tri| {
            let mut v: Vec<i64> = tri.iter().map(|&i| i as i64).collect();
            let last = v.len() - 1;
            v[last] = -(v[last] + 1);
            v
        })
        .map(|i| i.to_string())
        .collect();
    out.push_str(&idx.join(","));
    out.push_str("\n\t\t}\n");
    // LayerElementNormal：ByVertice + Direct，与顶点一一对应。
    out.push_str("\t\tLayerElementNormal: 0 {\n\t\t\tVersion: 101\n");
    out.push_str("\t\t\tMappingInformationType: \"ByVertice\"\n\t\t\tReferenceInformationType: \"Direct\"\n");
    out.push_str(&format!("\t\t\tNormals: *{} {{\n\t\t\t\ta: ", mesh.normals.len() * 3));
    out.push_str(&join_f32(mesh.normals.iter().flatten().copied()));
    out.push_str("\n\t\t\t}\n\t\t}\n");
    // LayerElementUV：ByVertice + Direct（与顶点一一对应；导入按长度识别）。
    out.push_str("\t\tLayerElementUV: 0 {\n\t\t\tVersion: 101\n\t\t\tName: \"UVMap\"\n");
    out.push_str("\t\t\tMappingInformationType: \"ByVertice\"\n\t\t\tReferenceInformationType: \"Direct\"\n");
    out.push_str(&format!("\t\t\tUV: *{} {{\n\t\t\t\ta: ", mesh.uvs.len() * 2));
    out.push_str(&join_f32(mesh.uvs.iter().flatten().copied()));
    out.push_str("\n\t\t\t}\n\t\t}\n");
    // LayerElementMaterial：ByPolygon，每个三角形一个材质下标。
    out.push_str("\t\tLayerElementMaterial: 0 {\n\t\t\tVersion: 101\n\t\t\tName: \"\"\n");
    out.push_str("\t\t\tMappingInformationType: \"ByPolygon\"\n\t\t\tReferenceInformationType: \"IndexToDirect\"\n");
    out.push_str(&format!("\t\t\tMaterials: *{} {{\n\t\t\t\ta: ", tri_mat.len()));
    out.push_str(&tri_mat.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(","));
    out.push_str("\n\t\t\t}\n\t\t}\n");
    out.push_str("\t}\n");

    // Model 节点（只挂名，让 Connections 整齐）。
    out.push_str(&format!(
        "\tModel: 200, \"Model::{}\", \"Mesh\" {{\n\t\tVersion: 232\n\t}}\n",
        mesh.name
    ));

    // 材质与贴图。
    let mut conns = String::new();
    for (i, m) in materials.iter().enumerate() {
        let mat_id = 1000 + i;
        let name = if m.name.trim().is_empty() { format!("material_{i}") } else { m.name.trim().to_owned() };
        out.push_str(&format!("\tMaterial: {mat_id}, \"Material::{name}\", \"\" {{\n"));
        out.push_str("\t\tVersion: 102\n\t\tShadingModel: \"phong\"\n\t\tMultiLayer: 0\n");
        out.push_str("\t\tProperties70:  {\n");
        out.push_str(&format!(
            "\t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",{},{},{}\n",
            m.diffuse_color[0], m.diffuse_color[1], m.diffuse_color[2]
        ));
        out.push_str(&format!(
            "\t\t\tP: \"Opacity\", \"double\", \"Number\", \"\",{}\n",
            m.diffuse_color[3]
        ));
        // 粗糙度粗略折成 Shininess（Phong 指数 0..100）。
        let shininess = ((1.0 - m.roughness).clamp(0.0, 1.0)).powi(2) * 100.0;
        out.push_str(&format!(
            "\t\t\tP: \"Shininess\", \"double\", \"Number\", \"\",{shininess}\n"
        ));
        out.push_str("\t\t}\n\t}\n");
        // 标准 FBX：材质连到 Model。
        conns.push_str(&format!("\tC: \"OO\",{mat_id},200\n"));
        if let Some(tex) = &m.diffuse_color_texture {
            let tex_id = 2000 + i;
            let png_name = format!("{stem}_tex{i}.png");
            let png_path = dir.join(&png_name);
            let rgba = texture_to_rgba8(tex);
            let bytes = geom23_2d::image::png::encode::encode_rgba(tex.w, tex.h, &rgba);
            fs::write(&png_path, bytes).map_err(|e| format!("写 {} 失败：{e}", png_path.display()))?;
            out.push_str(&format!("\tTexture: {tex_id}, \"Texture::{name}_tex\", \"\" {{\n"));
            out.push_str(&format!("\t\tType: \"TextureVideoClip\"\n\t\tFileName: \"{png_name}\"\n\t\tRelativeFilename: \"{png_name}\"\n\t}}\n"));
            conns.push_str(&format!("\tC: \"OP\",{tex_id},{mat_id}, \"DiffuseColor\"\n"));
        }
    }
    out.push_str("}\n");
    out.push_str("Connections:  {\n");
    out.push_str("\tC: \"OO\",100,200\n\tC: \"OO\",200,0\n");
    out.push_str(&conns);
    out.push_str("}\n");

    fs::write(path, out.as_bytes()).map_err(|e| format!("写 {} 失败：{e}", path.display()))?;
    Ok(out.len())
}

fn join_f32(iter: impl Iterator<Item = f32>) -> String {
    iter.map(|v| format!("{v}")).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_round_trip_cube() {
        let dir = std::env::temp_dir().join("geom23_3d_fbx_test");
        std::fs::create_dir_all(&dir).unwrap();
        let mesh = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        let path = dir.join("cube.fbx");
        export(&mesh, &path).unwrap();
        let back = super::super::import::import(&path).unwrap();
        assert_eq!(back.positions.len(), mesh.positions.len());
        assert_eq!(back.indices, mesh.indices);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ascii_round_trip_material_texture_and_z_up() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_fbx_mat_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mesh = RawMesh::from_sdk("cube", &crate::geom::primitive::cube(0.5));
        let png = crate::loader::tests_support::tiny_red_png();
        mesh.materials[0] = super::super::super::RawMaterial {
            name: "paint".into(),
            diffuse_color: [0.2, 0.4, 0.6, 0.5],
            metallic: 0.4,
            roughness: 0.3,
            diffuse_color_texture: Some(super::super::super::texture_from_bytes(&png).unwrap()),
            ..super::super::super::RawMaterial::default()
        };
        let path = dir.join("m.fbx");
        export(&mesh, &path).unwrap();
        let back = super::super::import::import(&path).unwrap();
        assert_eq!(back.materials.len(), 1);
        let m = &back.materials[0];
        assert_eq!(m.name, "paint");
        assert!((m.diffuse_color[0] - 0.2).abs() < 1e-4);
        assert!((m.diffuse_color[3] - 0.5).abs() < 1e-4);
        assert!(m.diffuse_color_texture.is_some(), "FBX 贴图未读回");
        // 导出的 GlobalSettings 是 Y-up（UpAxis=1）；再走 loader 入口应转成 Z-up。
        assert_eq!(back.up_axis, super::super::super::UpAxis::Y);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 源文件声明 Z-up（UpAxis=2）时，loader 入口不再转轴：顶点原样保持。
    #[test]
    fn z_up_ascii_is_kept_as_z_up() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_fbx_zup_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("z.fbx");
        let text = "; FBX 7.3.0 project file\nGlobalSettings:  {\n\tProperties70:  {\n\t\tP: \"UpAxis\", \"int\", \"Integer\", \"\",2\n\t\tP: \"UnitScaleFactor\", \"double\", \"Number\", \"\",100\n\t}\n}\nObjects:  {\n\tGeometry: 100, \"Geometry::z\", \"Mesh\" {\n\t\tVertices: *9 {\n\t\t\ta: 0,0,0,1,0,0,0,1,0\n\t\t}\n\t\tPolygonVertexIndex: *3 {\n\t\t\ta: 0,1,-3\n\t\t}\n\t}\n}\n";
        std::fs::write(&path, text).unwrap();
        let raw = super::super::import::import(&path).unwrap();
        assert_eq!(raw.up_axis, super::super::super::UpAxis::Z);
        let mesh = super::super::super::import(&path).unwrap();
        assert!((mesh.positions[1][0] - 1.0).abs() < 1e-6);
        assert!((mesh.positions[2][1] - 1.0).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 单位换算：UnitScaleFactor=1（厘米）的 100 单位顶点应缩到 1 米。
    #[test]
    fn unit_scale_factor_converts_cm_to_m() {
        let dir = std::env::temp_dir().join(format!("geom23_3d_fbx_unit_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cm.fbx");
        let text = "; FBX 7.3.0 project file\nGlobalSettings:  {\n\tProperties70:  {\n\t\tP: \"UpAxis\", \"int\", \"Integer\", \"\",1\n\t\tP: \"UnitScaleFactor\", \"double\", \"Number\", \"\",1\n\t}\n}\nObjects:  {\n\tGeometry: 100, \"Geometry::cm\", \"Mesh\" {\n\t\tVertices: *9 {\n\t\t\ta: 100,0,0,200,0,0,100,100,0\n\t\t}\n\t\tPolygonVertexIndex: *3 {\n\t\t\ta: 0,1,-3\n\t\t}\n\t}\n}\n";
        std::fs::write(&path, text).unwrap();
        let mesh = super::super::super::import(&path).unwrap();
        assert!((mesh.positions[0][0] - 1.0).abs() < 1e-5, "100cm 应为 1m，得到 {:?}", mesh.positions[0]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
