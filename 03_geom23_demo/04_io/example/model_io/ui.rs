// USD 符合性待核：未过契约 §21 三闸
//! 是什么：本案例的**按钮清单与落地**——八颗按钮是哪些格式、哪颗导入哪颗导出（业务），
//!   以及「点了哪颗 → 弹系统文件夹框 → 该目录里导入 / 导出 → 一句状态行」。
//! 参数和返回：`BUTTONS`（八颗：键 / 文案 / 是否导入 / 格式）、`spec(note)`、`apply(...) -> Option<String>`。
//! 一般用法：壳（`mod.rs`）每帧调 `spec` 与 `apply`；面板**长什么样不在这里**。
//! 用在案例：`geom23-demo-model-io`。
//!
//! 分界（用户 12-17 定「demo_ui 只放 UI 样式和交互」）：
//! - **版式**（标题、两列、间距、状态行位置、点了谁）归 `demo_ui::io`；
//! - **这里**只留 `demo_ui` 不该知道的三件事：八颗按钮的业务清单、格式标签 → [`Format`] 的映射、
//!   真读写盘（`files`）。`demo_ui` 是覆盖层，不许依赖 IO 段。

use std::path::PathBuf;

use geom23_demo_ui::io as panel;
use geom23_demo_ui::{Action, PanelSpec};
use geom23_platform::window::NativeHandle;

use crate::io::Format;

use super::files::{self, Loaded};

/// 八颗按钮：`(键, 文案, 是不是导入, 格式)`。
///
/// **顺序 = 设计稿的行优先**：第一行「导入 USD / 导出 USD」，第二行 FBX，第三行 glTF 2.0，
/// 第四行 OBJ。左列恒导入、右列恒导出——照稿子摆，不按「先导出后导入」的习惯改。
pub const BUTTONS: [(&str, &str, bool, Format); 8] = [
    ("io.import.usd", "导入USD", true, Format::Usd),
    ("io.export.usd", "导出USD", false, Format::Usd),
    ("io.import.fbx", "导入FBX", true, Format::Fbx),
    ("io.export.fbx", "导出FBX", false, Format::Fbx),
    ("io.import.gltf", "导入glTF2.0", true, Format::Gltf),
    ("io.export.gltf", "导出glTF2.0", false, Format::Gltf),
    ("io.import.obj", "导入OBJ", true, Format::Obj),
    ("io.export.obj", "导出OBJ", false, Format::Obj),
];

/// 本帧面板内容：业务清单 → `demo_ui::io::spec`（版式只有那一处）。
pub fn spec(note: &str) -> PanelSpec {
    let labels: Vec<(&str, &str)> = BUTTONS.iter().map(|(k, l, _, _)| (*k, *l)).collect();
    panel::spec(&labels, note)
}

/// 弹一次系统文件夹框并落地：导入 = 把该目录里这一格式的文件读进 `loaded`；
/// 导出 = 把 `loaded` 全写成该目录下的这一格式。
///
/// `pick` 是「弹框选目录」这一步的**注入点**（真机上是 `dialogs::pick_folder`，
/// 测试里是一个直接返回固定目录的闭包）——「点按钮 → 真读写盘」这条链因此能离线测。
///
/// 返回：本次产生的新状态行；没点本面板的按钮就是 `None`。
pub fn apply(
    acts: &[Action],
    loaded: &mut Vec<Loaded>,
    owner: NativeHandle,
    pick: impl Fn(&str, NativeHandle) -> Option<PathBuf>,
) -> Option<String> {
    let key = panel::pressed(acts)?;
    let Some((_, _, import, format)) = BUTTONS.iter().find(|(k, _, _, _)| *k == key) else {
        return None;
    };
    let title = if *import {
        format!("选择要导入 {} 的文件夹", format.label())
    } else {
        format!("选择 {} 导出到哪个文件夹", format.label())
    };
    // 取消就是取消：不报错、不动数据，只把状态行换成一句「已取消」。
    let Some(dir) = pick(&title, owner) else {
        return Some("已取消（没有选文件夹）".to_owned());
    };
    Some(if *import {
        files::import_dir(&dir, *format, loaded)
    } else {
        files::export_dir(&dir, *format, loaded)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{self, RawMesh};

    fn cube() -> RawMesh {
        // 「案例不预置模型」只约束界面：测试里需要一份几何时自己建，界面上永远不会自己冒出来。
        RawMesh::from_sdk("cube", &geom23_3d::geom::primitive::cube(0.5))
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("_tmp")
            .join(format!("model_io_ui_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    fn click(key: &str) -> Vec<Action> {
        vec![Action::Click {
            key: key.to_owned(),
        }]
    }

    /// 八颗按钮的清单本身：四格式 × 两向各一颗，行优先（偶数位导入、奇数位导出）。
    ///
    /// 这条钉的是**设计稿的摆法**：左列四颗全是「导入」、右列四颗全是「导出」，
    /// 行序 USD → FBX → glTF 2.0 → OBJ。顺序错了网格照样画得出，但那就不再是设计稿。
    #[test]
    fn the_business_list_is_four_formats_times_two_directions() {
        for tag in [Format::Usd, Format::Fbx, Format::Gltf, Format::Obj] {
            let hit: Vec<&(&str, &str, bool, Format)> =
                BUTTONS.iter().filter(|(_, _, _, f)| *f == tag).collect();
            assert_eq!(hit.len(), 2, "{} 要正好两颗", tag.label());
            assert!(hit.iter().any(|(_, _, import, _)| *import));
            assert!(hit.iter().any(|(_, _, import, _)| !*import));
        }
        for (i, (key, _, import, _)) in BUTTONS.iter().enumerate() {
            assert_eq!(*import, i % 2 == 0, "第 {i} 颗（{key}）的左右位置错了");
        }
    }

    /// 面板画出来的网格：八颗、两列、间距照 `demo_ui::io` 的版式常量。
    ///
    /// 第二组是「提示信息」：状态行作为那一组的一行弱字，不是底注。
    #[test]
    fn the_panel_shows_eight_buttons_in_two_columns() {
        use geom23_demo_ui::Row;
        let spec = spec("就绪");
        let Row::ButtonGrid { cols, items, gap } = &spec.sections[0].rows[0] else {
            panic!("第一行是按钮网格");
        };
        assert_eq!(*cols, panel::COLUMNS);
        assert_eq!(*gap, panel::GRID_GAP);
        assert_eq!(items.len(), 8);
        assert_eq!(items[0].label, "导入USD");
        assert_eq!(items[7].label, "导出OBJ");
        assert_eq!(spec.sections[1].title, panel::HINT_TITLE);
        assert!(
            matches!(&spec.sections[1].rows[0], Row::Note(t) if t == "就绪"),
            "状态行进「提示信息」组"
        );
    }

    /// 点「导出 OBJ」、场景里还没有模型：先弹框问落点，选完明说「还没有模型」。
    #[test]
    fn exporting_with_nothing_loaded_says_so_after_picking() {
        let mut loaded = Vec::new();
        let opened = std::cell::Cell::new(0);
        let msg = apply(&click("io.export.obj"), &mut loaded, NativeHandle::None, |_, _| {
            opened.set(opened.get() + 1);
            Some(scratch("unused"))
        })
        .expect("导出按钮要产生状态行");
        assert_eq!(opened.get(), 1, "点导出要先问落点");
        assert!(msg.contains("还没有模型"), "{msg}");
    }

    /// 点「导入 OBJ」→ 选目录 → 真把目录里的 `.obj` 读进来（第二次不重复）。
    #[test]
    fn importing_reads_every_obj_in_the_chosen_folder_once() {
        let dir = scratch("import");
        io::export_file(&cube(), Format::Obj, &dir.join("box.obj")).expect("先写一份 .obj");
        let mut loaded = Vec::new();
        let msg = apply(&click("io.import.obj"), &mut loaded, NativeHandle::None, |_, _| {
            Some(dir.clone())
        })
        .expect("导入按钮要产生状态行");
        assert!(msg.starts_with("已导入 1 个 .obj"), "{msg}");
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].mesh.triangle_count() > 0);

        let msg = apply(&click("io.import.obj"), &mut loaded, NativeHandle::None, |_, _| {
            Some(dir.clone())
        })
        .expect("第二次导入也要有状态行");
        assert_eq!(loaded.len(), 1, "同一份文件不许载入两次：{msg}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 点「导出 glTF 2.0」：把载入的模型真写进选定目录，扩展名跟着格式走。
    #[test]
    fn exporting_writes_the_loaded_meshes_in_the_chosen_format() {
        let src = scratch("export_src");
        let dst = scratch("export_dst");
        io::export_file(&cube(), Format::Obj, &src.join("box.obj")).unwrap();
        let mut loaded = Vec::new();
        files::import_dir(&src, Format::Obj, &mut loaded);
        assert_eq!(loaded.len(), 1);

        let msg = apply(
            &click("io.export.gltf"),
            &mut loaded,
            NativeHandle::None,
            |_, _| Some(dst.clone()),
        )
        .expect("导出按钮要产生状态行");
        assert!(msg.contains("gltf"), "{msg}");
        assert!(dst.join("box.gltf").is_file(), "要按来源主名写成 .gltf");
        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dst);
    }

    /// 取消选目录：状态行写「已取消」，数据一个都不动、不报错。
    #[test]
    fn cancelling_the_picker_changes_nothing() {
        let mut loaded = Vec::new();
        let msg = apply(
            &click("io.import.fbx"),
            &mut loaded,
            NativeHandle::None,
            |_, _| None,
        )
        .expect("取消也要有状态行");
        assert!(msg.contains("已取消"), "{msg}");
        assert!(loaded.is_empty());
    }

    /// 别的面板的键：安静跳过，不弹框。
    #[test]
    fn foreign_keys_never_open_the_picker() {
        let mut loaded = Vec::new();
        let got = apply(
            &click("perf.reset"),
            &mut loaded,
            NativeHandle::None,
            |_, _| panic!("别人的键不许弹框"),
        );
        assert_eq!(got, None);
    }
}
