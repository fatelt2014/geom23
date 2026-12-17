// USD 符合性待核：未过契约 §21 三闸
//! `03_geom23_demo/usd` 导出的 `.usda` 必须能被 Blender 正确加载。
//!
//! Blender 的 USD 导入器与 OpenUSD 同源，所以这里用**两层**验证：
//!
//! 1. **静态口径检查**（默认跑，无外部依赖）：把导出的 USDA 文本过一遍
//!    `geom23_dcc::blender::Blender` 的体检器——它检查的每一条都是真实踩过的坑
//!    （关系元数据用逗号分隔、`outputs:surface` 未声明、`useSpecularWorkflow` 写成 bool、
//!    自造 `inputs:geom23:*` 输入、出图设置写在层元数据里……）。
//! 2. **真 Blender 加载**（可选）：设了 `GEOM23_BLENDER` 环境变量指向 `blender.exe`
//!    时，用 Blender 自己的 USD 导入器真加载一次，断言网格 / 材质 / 贴图都到位。
//!
//! 规范落点：`03_geom23 USD 规范.md` §8（材质节点树）/ §9（绑定）/ §12（出图）/
//! §13（场景根）/ §27.9（Blender ↔ USD 对照）。

use std::path::{Path, PathBuf};
use std::process::Command;

use geom23_dcc::DccAdapter;
use geom23_demo_usd::demo_usd::{DemoScene, START_SIZE};

/// 导出到贴图可达的位置，返回路径。
///
/// 贴图在 `03_geom23_demo/usd/example/assets/`，资产路径写的是相对路径
/// `example/assets/xxx.png`——所以 `.usda` 必须落在 `03_geom23_demo/usd/` 这一层，
/// 否则 Blender / OpenUSD 按「层所在目录」解析资产路径时找不到贴图。
fn export_to() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("_geom23_blender_load_check.usda");
    let _ = std::fs::remove_file(&path);
    let mut scene = DemoScene::new();
    scene
        .export_usda(&path, START_SIZE)
        .expect("导出 .usda 应成功");
    path
}

/// 找一块能写临时文件的地方（优先项目内的 `_tmp`，否则用系统临时目录）。
fn work_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("_tmp")
        .join("blender_check");
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// 导出的落点必须在**贴图旁边**，否则相对资产路径（`example/assets/..`）解析不到，
/// Blender 里两张贴图都会变成「没有像素的空图」。
/// `03_geom23_demo/usd/` 正是贴图相对路径的基准目录（贴图在 `usd/example/assets/`）。
fn export_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("_tmp").join("blender_check");
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// Blender 侧的真实检查脚本（`blender --background --python <脚本> -- <usda>`）。
const BLENDER_SCRIPT: &str = r#"
import bpy
import sys

path = sys.argv[sys.argv.index("--") + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.usd_import(filepath=path, import_materials=True)

meshes = [o for o in bpy.data.objects if o.type == "MESH"]
mats = list(bpy.data.materials)
imgs = list(bpy.data.images)

problems = []
if len(meshes) != 2:
    problems.append("mesh count = %d" % len(meshes))
if len(mats) != 2:
    problems.append("material count = %d" % len(mats))
for m in mats:
    if not m.use_nodes:
        problems.append("material %s has no node tree" % m.name)
        continue
    kinds = [n.bl_idname for n in m.node_tree.nodes]
    if "ShaderNodeBsdfPrincipled" not in kinds:
        problems.append("material %s has no Principled BSDF" % m.name)
    if "ShaderNodeTexImage" not in kinds:
        problems.append("material %s has no image texture" % m.name)
for im in imgs:
    # Blender 的图片是懒加载的：`has_data` 要等真正读过一次像素才为真。
    # 这里主动读一次像素，既确认文件真被解析了，也顺带把 `has_data` 置真。
    try:
        px = list(im.pixels)
    except Exception as e:
        problems.append("image %s pixel read failed: %s" % (im.name, e))
        continue
    if not px:
        problems.append("image %s has no pixel data" % im.name)
    if not im.has_data:
        problems.append("image %s has_data is false" % im.name)
for o in meshes:
    if not o.data.uv_layers:
        problems.append("mesh %s has no UV" % o.name)
    if not o.material_slots:
        problems.append("mesh %s has no material slot" % o.name)

print("BLENDER_PROBLEMS:" + "|".join(problems))
print("BLENDER_SUMMARY:meshes=%d,mats=%d,imgs=%d" % (len(meshes), len(mats), len(imgs)))
"#;

/// 真 Blender 加载：返回 Blender 报的问题列表（空 = 通过）。
fn blender_load_problems(usda: &Path) -> Option<Vec<String>> {
    let exe = std::env::var_os("GEOM23_BLENDER")?;
    let script = work_dir().join("blender_load_check.py");
    std::fs::write(&script, BLENDER_SCRIPT).expect("写 Blender 检查脚本");

    let out = Command::new(&exe)
        .arg("--background")
        .arg("--factory-startup")
        .arg("--python")
        .arg(&script)
        .arg("--")
        .arg(usda)
        .output()
        .expect("跑 Blender");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let line = stdout
        .lines()
        .find(|l| l.starts_with("BLENDER_PROBLEMS:"))
        .unwrap_or_else(|| {
            panic!(
                "Blender 没有输出检查结论（exit={:?}）\nstdout:\n{}\nstderr:\n{}",
                out.status.code(),
                stdout,
                stderr
            )
        });
    let payload = line.trim_start_matches("BLENDER_PROBLEMS:");
    if payload.is_empty() {
        Some(Vec::new())
    } else {
        Some(payload.split('|').map(|s| s.to_owned()).collect())
    }
}

/// 导出文件必须过 Blender 口径的静态体检（不依赖 Blender 是否安装）。
#[test]
fn exported_usda_passes_the_blender_check() {
    let usda = export_to();
    let text = std::fs::read_to_string(&usda).expect("读回导出的文本");

    let report = geom23_dcc::blender::Blender
        .validate_usda(&text)
        .expect("Blender 适配器已落地");
    assert!(
        report.is_ready(),
        "导出的 USDA 过不了 Blender 体检：{:#?}",
        report.findings
    );

    // 关键几处单独钉住：这些是真实让 Blender 拒绝加载 / 丢材质的写法。
    assert!(!report.has_code("usda.syntax.meta.separator"));
    assert!(!report.has_code("usd.shader.output.missing"));
    assert!(!report.has_code("usd.input.nonstandard"));
    assert!(!report.has_code("usd.input.type.useSpecularWorkflow"));
    assert!(!report.has_code("usd.stage.renderSettings.misplaced"));

    // 出图设置必须落在 `RenderSettings` prim 上（§12 / §13），不是层元数据。
    assert!(
        text.contains("def RenderSettings \"Render\""),
        "出图设置没落在 /World/Render 这个 RenderSettings prim 上"
    );
    assert!(text.contains("rel camera = <"));
    assert!(text.contains("int2 resolution = ("));

    let _ = std::fs::remove_file(&usda);
}

/// 装了 Blender 就真加载一次：网格 / 材质 / 贴图必须全部到位（§27.9）。
///
/// 没装 Blender 时这个测试自动跳过——它需要 `GEOM23_BLENDER` 指向 `blender.exe`。
#[test]
fn exported_usda_loads_in_real_blender() {
    if std::env::var_os("GEOM23_BLENDER").is_none() {
        eprintln!("跳过：没设 GEOM23_BLENDER");
        return;
    }
    let usda = export_to();
    let problems = blender_load_problems(&usda).expect("Blender 已配置");
    assert!(problems.is_empty(), "Blender 加载后有问题：{problems:?}");
    let _ = std::fs::remove_file(&usda);
}
