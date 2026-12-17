// USD 符合性待核：未过契约 §21 三闸
//! Blender 适配层验收：拿真实案例导出物体检，并用反例钉住「会拒绝加载」的写法。

use std::path::PathBuf;

use geom23_dcc::{
    DccAdapter, DccError, DccKind, adapter, blender::Blender, c4d::C4d, houdini::Houdini,
    maya::Maya,
};

fn demo_usda() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../03_geom23_demo/usd/demo_usd.usda")
}

#[test]
fn demo_usd_export_is_blender_ready() {
    let report = Blender.validate_file(&demo_usda()).expect("读导出文件");
    assert_eq!(report.kind, DccKind::Blender);
    assert!(report.is_ready(), "Fatal 体检项：{:#?}", report.findings);
    assert!(!report.has_code("usda.syntax.meta.separator"));
    assert!(!report.has_code("usd.input.nonstandard"));
    assert!(!report.has_code("usd.shader.output.missing"));
    assert!(!report.has_code("usd.input.type.useSpecularWorkflow"));
}

#[test]
fn comma_separated_binding_metadata_is_fatal() {
    let text = r#"#usda 1.0
(
    defaultPrim = "World"
    metersPerUnit = 1
    upAxis = "Z"
)

def Xform "World"
{
    rel material:binding = </World/Mat> ( bindMaterialAs = "weakerThanDescendants", strength = 0 )
}
"#;
    let report = Blender.validate_usda(text).unwrap();
    assert!(report.has_code("usda.syntax.meta.separator"));
    assert!(!report.is_ready());
}

#[test]
fn missing_shader_output_is_fatal() {
    let text = r#"#usda 1.0
(
    defaultPrim = "World"
    metersPerUnit = 1
    upAxis = "Z"
)

def Material "Mat"
{
    token outputs:surface.connect = </World/Mat/PreviewSurface.outputs:surface>
    def Shader "PreviewSurface"
    {
        uniform token info:id = "UsdPreviewSurface"
        uniform token info:implementationSource = "id"
    }
}
"#;
    let report = Blender.validate_usda(text).unwrap();
    assert!(report.has_code("usd.shader.output.missing"));
    assert!(report.has_code("usd.shader.output.surface"));
    assert!(!report.is_ready());
}

#[test]
fn nonstandard_input_and_bool_workflow_are_rejected() {
    let text = r#"#usda 1.0
(
    defaultPrim = "World"
    metersPerUnit = 1
    upAxis = "Z"
)

def Material "Mat"
{
    def Shader "PreviewSurface"
    {
        uniform token info:id = "UsdPreviewSurface"
        bool inputs:useSpecularWorkflow = 0
        float inputs:geom23:occlusionStrength = 1
        token outputs:surface
    }
}
"#;
    let report = Blender.validate_usda(text).unwrap();
    assert!(report.has_code("usd.input.nonstandard"));
    assert!(report.has_code("usd.input.type.useSpecularWorkflow"));
    assert!(report.fatal_count() >= 2);
}

#[test]
fn import_script_calls_blender_usd_import() {
    let script = Blender.import_script("D:/myproject/geom23_v2/03_geom23_demo/usd/demo_usd.usda").unwrap();
    assert!(script.contains("bpy.ops.wm.usd_import"));
    assert!(script.contains("demo_usd.usda"));
}

#[test]
fn other_dccs_are_skeletons_not_silent_success() {
    for kind in [DccKind::Maya, DccKind::C4d, DccKind::Houdini] {
        let a = adapter(kind);
        assert_eq!(a.kind(), kind);
        assert_eq!(a.exchange_formats(), &["usd", "fbx", "gltf", "obj"]);
        assert!(matches!(a.validate_usda("#usda 1.0"), Err(DccError::Unsupported(k, _)) if k == kind));
        assert!(matches!(a.import_script("x.usda"), Err(DccError::Unsupported(k, _)) if k == kind));
    }
    assert_eq!((Maya.kind(), C4d.kind(), Houdini.kind()), (DccKind::Maya, DccKind::C4d, DccKind::Houdini));
}
