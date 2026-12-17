// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 案例的**导入导出面板**（版式只有 `demo_ui::io` 那一处）——八颗按钮，
//!   四种格式 × 导入 / 导出；点任何一颗都弹**操作系统的文件夹选择框**。
//!   以及这扇面板（和 `S` / `I` 键、启动那一份）共用的状态行文案。
//!
//! 参数和返回：
//! - `BUTTONS`：八颗（键 / 文案 / 是不是导入 / 格式），行序 = 设计稿 USD → FBX → glTF 2.0 → OBJ；
//! - `spec(note) -> PanelSpec`：本帧面板内容（转手 `demo_ui::io`）；
//! - `apply(scene, acts, size, owner, pick) -> Option<String>`：点了哪颗 → 选目录 → 真读写盘 → 一句状态行；
//! - `export` / `import`：给定路径的落地 + 文案（启动那份导出、测试也用它）；
//! - `export_via_picker` / `import_via_picker`：弹框 + 落地（按钮与 `S` / `I` 键共用）。
//!
//! 一般用法：壳 `shell.rs` 每帧 `spec` → `draw_panels` → `apply` 落地。
//! 用在案例：`demo_usd`。
//!
//! ## 八颗，四格式（用户 12-17 定：接这块面板就是四格式）
//!
//! 编解码全在 `geom23_3d::loader`（obj / glTF / FBX）与 `geom23_usd_io`（`.usda`），
//! 「舞台 ↔ `RawMesh`」的转接只在 `formats.rs` 一份。本文件只做**按钮 → 格式 → 落地**的映射，
//! 一个字节的格式语法都不写，也不画像素。
//!
//! ## 不再有「自绘文件浏览器」
//!
//! 早先那套「目录输入框 + 子目录 / 文件两个下拉 + 转到 / 上一级 / 刷新」的浏览器（老的 `browse.rs`）
//! 和它那扇「USD 文档」面板已经**整扇删掉**：要的是点一下弹**系统的**文件夹选择框，不是自己画一个。

use std::path::{Path, PathBuf};

use geom23_3d::loader::ModelFormat;
use geom23_demo_ui::io as panel;
use geom23_demo_ui::{Action, PanelSpec};
use geom23_platform::window::NativeHandle;

use super::{formats, DemoScene};

/// 八颗按钮：`(键, 文案, 是不是导入, 格式)`。
///
/// **顺序 = 设计稿的行优先**：第一行 USD，第二行 FBX，第三行 glTF 2.0，第四行 OBJ；
/// 左列恒导入、右列恒导出——照稿子摆，不按「先导出后导入」的习惯改。
pub const BUTTONS: [(&str, &str, bool, ModelFormat); 8] = [
    ("io.import.usd", "导入USD", true, ModelFormat::Usd),
    ("io.export.usd", "导出USD", false, ModelFormat::Usd),
    ("io.import.fbx", "导入FBX", true, ModelFormat::Fbx),
    ("io.export.fbx", "导出FBX", false, ModelFormat::Fbx),
    ("io.import.gltf", "导入glTF2.0", true, ModelFormat::Gltf),
    ("io.export.gltf", "导出glTF2.0", false, ModelFormat::Gltf),
    ("io.import.obj", "导入OBJ", true, ModelFormat::Obj),
    ("io.export.obj", "导出OBJ", false, ModelFormat::Obj),
];

/// 导出到所选目录时的文件名（不含扩展名）。
pub const FILE_STEM: &str = "geom23-demo-usd";

/// 本帧面板内容：八颗按钮 → `demo_ui::io::spec`（标题 / 两列 / 间距 / 「提示信息」组全在那一处）。
///
/// 摆上屏的**次序以 `formats::ORDER` 为准**（格式的次序只有那一份）：每行一格式、左导入右导出。
/// `BUTTONS` 那张表照稿子写，但改 `ORDER` 就能整体换行序——不必两处各改一遍。
pub fn spec(note: &str) -> PanelSpec {
    let rank = |format: ModelFormat| {
        formats::ORDER
            .iter()
            .position(|f| *f == format)
            .unwrap_or(usize::MAX)
    };
    let mut items: Vec<(&str, &str, usize)> = BUTTONS
        .iter()
        .map(|(key, label, import, format)| (*key, *label, rank(*format) * 2 + usize::from(!*import)))
        .collect();
    items.sort_by_key(|(_, _, at)| *at);
    let labels: Vec<(&str, &str)> = items.iter().map(|(key, label, _)| (*key, *label)).collect();
    panel::spec(&labels, note)
}

/// 把舞台写成某种格式（`path` 是完整文件路径）。返回一句状态行。
///
/// **唯一一份导出文案**：八颗「导出」按钮、`S` 键、启动那份导出都从这里出字。
pub fn export(scene: &mut DemoScene, format: ModelFormat, size: (u32, u32), path: &Path) -> String {
    match scene.export_model(format, path, size) {
        Ok(bytes) => format!(
            "已导出 {}：{bytes} 字节 → {}",
            formats::label(format),
            path.display()
        ),
        Err(err) => format!("导出 {} 失败：{err}", formats::label(format)),
    }
}

/// 把一份模型读回舞台。返回一句状态行。
///
/// **唯一一份导入文案**：八颗「导入」按钮与 `I` 键都从这里出字；场景自己记的备忘
/// （例如「导入时未带入 N 张贴图」）附在后面，不让它只躺在日志里。
pub fn import(scene: &mut DemoScene, format: ModelFormat, path: &Path) -> String {
    match scene.import_model(path) {
        Ok(report) => {
            let note = scene
                .resource_note()
                .map(|n| format!("；{n}"))
                .unwrap_or_default();
            format!("已导入 {}：{}{note}", formats::label(format), report.summary())
        }
        Err(err) => format!("导入 {} 失败：{err}", formats::label(format)),
    }
}

/// 点了哪颗 → 弹系统文件夹框 → 落地。返回本次产生的状态行；没点本面板的键就是 `None`。
///
/// `pick` 是「弹框选目录」的注入点：真机是 `dialogs::pick_folder`，测试里直接给一个固定目录。
pub fn apply(
    scene: &mut DemoScene,
    acts: &[Action],
    size: (u32, u32),
    owner: NativeHandle,
    pick: impl Fn(&str, NativeHandle) -> Option<PathBuf>,
) -> Option<String> {
    let key = panel::pressed(acts)?;
    let (_, _, import, format) = BUTTONS.iter().find(|(k, _, _, _)| *k == key)?;
    Some(if *import {
        import_via_picker(scene, *format, owner, pick)
    } else {
        export_via_picker(scene, *format, size, owner, pick)
    })
}

/// 弹「选文件夹」→ 把舞台导出到那个目录里的 `<文件名>.<扩展名>`。
pub fn export_via_picker(
    scene: &mut DemoScene,
    format: ModelFormat,
    size: (u32, u32),
    owner: NativeHandle,
    pick: impl Fn(&str, NativeHandle) -> Option<PathBuf>,
) -> String {
    let title = format!("选择 {} 导出到哪个文件夹", formats::label(format));
    let Some(dir) = pick(&title, owner) else {
        // 取消就是取消：不报错、不动场景，只换一句状态行。
        return "已取消（没有选文件夹）".to_owned();
    };
    let path = dir.join(formats::filename(format, FILE_STEM));
    export(scene, format, size, &path)
}

/// 弹「选文件夹」→ 把那个目录里最新的该格式文件读回舞台。
pub fn import_via_picker(
    scene: &mut DemoScene,
    format: ModelFormat,
    owner: NativeHandle,
    pick: impl Fn(&str, NativeHandle) -> Option<PathBuf>,
) -> String {
    let title = format!("选择要导入 {} 的文件夹", formats::label(format));
    let Some(dir) = pick(&title, owner) else {
        return "已取消（没有选文件夹）".to_owned();
    };
    match formats::newest(&dir, format) {
        Some(path) => import(scene, format, &path),
        None => format!(
            "{} 里没有 {} 文件（找 {}）",
            dir.display(),
            formats::label(format),
            formats::exts(format).join(" / ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        // 落在 `target/tmp`（系统 Temp 在被沙箱包住的测试进程里写不了），名字带纳秒戳
        // （本机删除可能不生效），不先清旧目录。
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("demo_usd_io_{name}_{}_{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    /// 收尾：只删文件、不递归（本机 `remove_dir_all` 对目录树可能长时间重试）。
    fn cleanup(dir: &Path) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.filter_map(|e| e.ok()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = std::fs::remove_dir(dir);
    }

    fn click(key: &str) -> Vec<Action> {
        vec![Action::Click {
            key: key.to_owned(),
        }]
    }

    /// 面板摆的是八颗：2 列 × 4 行，行序 USD → FBX → glTF 2.0 → OBJ，左导入右导出。
    #[test]
    fn the_panel_is_eight_buttons_in_the_shared_grid_layout() {
        use geom23_demo_ui::Row;
        let spec = spec("就绪");
        assert_eq!(spec.title, panel::TITLE);
        let Row::ButtonGrid { cols, items, .. } = &spec.sections[0].rows[0] else {
            panic!("第一行是按钮网格");
        };
        assert_eq!(*cols, panel::COLUMNS);
        assert_eq!(items.len(), 8, "四格式 × 导入 / 导出");
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(
            labels,
            vec![
                "导入USD", "导出USD", "导入FBX", "导出FBX", "导入glTF2.0", "导出glTF2.0", "导入OBJ",
                "导出OBJ"
            ]
        );
        assert_eq!(spec.sections[1].title, panel::HINT_TITLE, "提示信息组照在");

        // 行序不在这张表里另说一遍：`BUTTONS` 必须与 `formats::ORDER` 同序，且每行左导入右导出。
        let order: Vec<ModelFormat> = BUTTONS.chunks(2).map(|pair| pair[0].3).collect();
        assert_eq!(order, formats::ORDER.to_vec(), "行序 = formats::ORDER");
        for pair in BUTTONS.chunks(2) {
            assert!(pair[0].2 && !pair[1].2, "{} 那一行要左导入右导出", pair[0].1);
        }
    }

    /// 八颗按钮各自真写盘：`.usda` / `.fbx` / `.gltf` / `.obj` 都落在所选目录里。
    #[test]
    fn every_export_button_writes_its_file() {
        let dir = scratch("export_all");
        let mut scene = DemoScene::new();
        for (key, msg, import, format) in BUTTONS {
            if import {
                continue;
            }
            let text = apply(
                &mut scene,
                &click(key),
                (640, 360),
                NativeHandle::None,
                |_, _| Some(dir.clone()),
            )
            .unwrap_or_else(|| panic!("{msg} 要产生状态行"));
            assert!(text.starts_with("已导出"), "{msg} → {text}");
            let path = dir.join(formats::filename(format, FILE_STEM));
            assert!(path.is_file(), "{msg} 没写盘：{}", path.display());
        }
        cleanup(&dir);
    }

    /// 导出 USD 再导入 USD：三角形数对得上（八颗里的第一行最常用，单独钉一遍）。
    #[test]
    fn usd_round_trips_through_the_buttons() {
        let dir = scratch("usd_round");
        let mut scene = DemoScene::new();
        let before = scene.total_triangles();
        apply(
            &mut scene,
            &click("io.export.usd"),
            (640, 360),
            NativeHandle::None,
            |_, _| Some(dir.clone()),
        )
        .expect("导出");

        let mut fresh = DemoScene::new();
        let text = apply(
            &mut fresh,
            &click("io.import.usd"),
            (640, 360),
            NativeHandle::None,
            |_, _| Some(dir.clone()),
        )
        .expect("导入");
        assert!(text.starts_with("已导入"), "{text}");
        assert_eq!(fresh.total_triangles(), before);
        cleanup(&dir);
    }

    /// 目录里没有该格式的文件：说清「找哪些扩展名」，不动场景。
    #[test]
    fn importing_an_empty_folder_says_which_extensions_it_looked_for() {
        let dir = scratch("empty");
        let mut scene = DemoScene::new();
        let before = scene.model_count();
        let text = apply(
            &mut scene,
            &click("io.import.obj"),
            (640, 360),
            NativeHandle::None,
            |_, _| Some(dir.clone()),
        )
        .expect("要产生状态行");
        assert!(text.contains("没有 OBJ 文件"), "{text}");
        assert!(text.contains("obj"), "要写明找的是哪些扩展名：{text}");
        assert_eq!(scene.model_count(), before);
        cleanup(&dir);
    }

    /// 取消选目录：状态行写「已取消」，不写盘、不动场景。
    #[test]
    fn cancelling_changes_nothing() {
        let mut scene = DemoScene::new();
        let before = scene.model_count();
        let text = apply(
            &mut scene,
            &click("io.export.fbx"),
            (640, 360),
            NativeHandle::None,
            |_, _| None,
        )
        .expect("取消也要有状态行");
        assert!(text.contains("已取消"), "{text}");
        assert_eq!(scene.model_count(), before);
    }

    /// 别的面板的键：安静跳过，不弹框。
    #[test]
    fn foreign_keys_never_open_the_picker() {
        let mut scene = DemoScene::new();
        let got = apply(
            &mut scene,
            &click("perf.reset"),
            (640, 360),
            NativeHandle::None,
            |_, _| panic!("别人的键不许弹框"),
        );
        assert_eq!(got, None);
    }

    /// 给定路径的导入导出各出一句状态行（`S` / `I` 键与按钮走同一对入口）。
    #[test]
    fn export_and_import_are_the_same_landing_for_keys_and_buttons() {
        let dir = scratch("keys");
        let path = dir.join("keys.usda");
        let mut scene = DemoScene::new();
        let before = scene.total_triangles();
        assert!(export(&mut scene, ModelFormat::Usd, (640, 360), &path).starts_with("已导出"));
        assert!(import(&mut scene, ModelFormat::Usd, &path).starts_with("已导入"));
        assert_eq!(scene.total_triangles(), before);
        cleanup(&dir);
    }
}
