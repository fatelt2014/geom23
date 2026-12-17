// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 案例的**导入导出面板**（版式只有 `demo_ui::io` 那一处）——两颗按钮，
//!   点任何一颗都弹**操作系统的文件夹选择框**；以及这颗面板（和 `S` / `I` 键、启动那一份）
//!   共用的落地函数：把舞台写成 `.usda`、把 `.usda` 读回舞台。
//!
//! 参数和返回：
//! - `spec(note) -> PanelSpec`：本帧面板内容；
//! - `apply(scene, acts, size, owner, pick) -> Option<String>`：点了哪颗 → 选目录 → 真读写盘 → 一句状态行；
//! - `export` / `import`：纯落地（给定路径），启动那份导出与测试也用它；
//! - `export_via_picker` / `import_via_picker`：弹框 + 落地（按钮与 `S` / `I` 键共用）。
//!
//! 一般用法：壳 `shell.rs` 每帧 `spec` → `draw_panels` → `apply` 落地。
//! 用在案例：`demo_usd`。
//!
//! ## 为什么只有两颗（不是设计稿那八颗）
//!
//! 本案例的真值是 USD 舞台，读写能力只有 `.usda`（`DemoScene::export_usda` / `import_usda`）。
//! 四格式（USD / FBX / glTF / OBJ）的导入导出属 **IO 段**（`03_geom23_demo/04_io`），
//! 放到这里等于把那条链抄第二遍（「一处实现」）。所以这扇面板只摆它真能做到的两颗；
//! 版式（两列、14.5 / 6 的间距、提示信息组）仍来自 `demo_ui::io`。
//!
//! ## 这里已经没有「自绘文件浏览器」了
//!
//! 早先那套「目录输入框 + 子目录下拉 + 文件下拉 + 转到 / 上一级 / 刷新」的浏览器（老的
//! `browse.rs`）和它那扇「USD 文档」面板已经**整扇删掉**：用户要的是点一下弹**系统的**
//! 文件夹选择框，不是自己画一个。所以现在全案例只有一扇面板、一条选目录的路。

use std::path::{Path, PathBuf};

use geom23_demo_ui::io as panel;
use geom23_demo_ui::{Action, PanelSpec};
use geom23_platform::window::NativeHandle;

use super::DemoScene;

/// 「导入 USD」按钮的键。
pub const K_IMPORT: &str = "io.import.usd";
/// 「导出 USD」按钮的键。
pub const K_EXPORT: &str = "io.export.usd";

/// 两颗按钮：`(键, 文案)`，顺序 = 设计稿那一行的左右（左导入、右导出）。
pub const BUTTONS: [(&str, &str); 2] = [(K_IMPORT, "导入USD"), (K_EXPORT, "导出USD")];

/// 导出到所选目录时的文件名（不含扩展名）。
pub const FILE_STEM: &str = "geom23-demo-usd";

/// 本帧面板内容：转手 `demo_ui::io`（标题 / 两列 / 间距 / 「提示信息」组全在那一处）。
pub fn spec(note: &str) -> PanelSpec {
    panel::spec(&BUTTONS, note)
}

/// 把当前舞台写成 `.usda`（`path` 是完整文件路径）。返回一句状态行。
///
/// **唯一一份导出文案**：面板的「导出USD」、`S` 键、启动那份导出都从这里出字。
pub fn export(scene: &mut DemoScene, size: (u32, u32), path: &Path) -> String {
    match scene.export_usda(path, size) {
        Ok(bytes) => format!("已导出：{bytes} 字节 → {}", path.display()),
        Err(err) => format!("导出失败：{err}"),
    }
}

/// 把一份 `.usda` 读回舞台。返回一句状态行。
///
/// **唯一一份导入文案**：面板的「导入USD」与 `I` 键都从这里出字。
pub fn import(scene: &mut DemoScene, path: &Path) -> String {
    match scene.import_usda(path) {
        Ok(report) => format!("已导入：{}", report.summary()),
        Err(err) => format!("导入失败：{err}"),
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
    match panel::pressed(acts)? {
        K_IMPORT => Some(import_via_picker(scene, owner, pick)),
        K_EXPORT => Some(export_via_picker(scene, size, owner, pick)),
        // 别的面板的键：不归这扇管。
        _ => None,
    }
}

/// 弹「选文件夹」→ 把舞台导出到那个目录里的 `<文件名>.usda`。
pub fn export_via_picker(
    scene: &mut DemoScene,
    size: (u32, u32),
    owner: NativeHandle,
    pick: impl Fn(&str, NativeHandle) -> Option<PathBuf>,
) -> String {
    let Some(dir) = pick("选择 .usda 导出到哪个文件夹", owner) else {
        // 取消就是取消：不报错、不动场景，只换一句状态行。
        return "已取消（没有选文件夹）".to_owned();
    };
    let path = dir.join(format!("{FILE_STEM}.usda"));
    export(scene, size, &path)
}

/// 弹「选文件夹」→ 把那个目录里最新的 `.usda` 读回舞台。
pub fn import_via_picker(
    scene: &mut DemoScene,
    owner: NativeHandle,
    pick: impl Fn(&str, NativeHandle) -> Option<PathBuf>,
) -> String {
    let Some(dir) = pick("选择要导入 .usda 的文件夹", owner) else {
        return "已取消（没有选文件夹）".to_owned();
    };
    match newest_usda(&dir) {
        Some(path) => import(scene, &path),
        None => format!("{} 里没有 .usda 文件", dir.display()),
    }
}

/// 目录里**最新**的那份 `.usda`（按修改时间，时间相同按名字）：导入一次只吃一份。
///
/// 为什么不问用户选哪份：系统弹窗是「选文件夹」不是「选文件」，一个目录里通常就一份导出的
/// `.usda`；真有多份时取最新的是最不容易错的那条默认。
fn newest_usda(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        let is_usda = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("usda"));
        if !path.is_file() || !is_usda {
            continue;
        }
        let stamp = path
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        let newer = match &best {
            Some((t, p)) => stamp > *t || (stamp == *t && path > *p),
            None => true,
        };
        if newer {
            best = Some((stamp, path));
        }
    }
    best.map(|(_, p)| p)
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

    /// 面板摆的是两颗：左「导入USD」、右「导出USD」，版式仍是 `demo_ui::io` 的两列网格。
    #[test]
    fn the_panel_is_two_buttons_in_the_shared_grid_layout() {
        use geom23_demo_ui::Row;
        let spec = spec("就绪");
        assert_eq!(spec.title, panel::TITLE);
        let Row::ButtonGrid { cols, items, .. } = &spec.sections[0].rows[0] else {
            panic!("第一行是按钮网格");
        };
        assert_eq!(*cols, panel::COLUMNS);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].label, "导入USD");
        assert_eq!(items[1].label, "导出USD");
        assert_eq!(spec.sections[1].title, panel::HINT_TITLE, "提示信息组照在");
    }

    /// 点「导出USD」→ 选目录 → 真写出一份 `.usda`。
    #[test]
    fn exporting_writes_a_usda_into_the_chosen_folder() {
        let dir = scratch("export");
        let mut scene = DemoScene::new();
        let msg = apply(
            &mut scene,
            &click(K_EXPORT),
            (640, 360),
            NativeHandle::None,
            |_, _| Some(dir.clone()),
        )
        .expect("导出要产生状态行");
        assert!(msg.starts_with("已导出："), "{msg}");
        assert!(dir.join(format!("{FILE_STEM}.usda")).is_file());
        cleanup(&dir);
    }

    /// 点「导入USD」→ 选目录 → 把里面最新的 `.usda` 读回场景。
    #[test]
    fn importing_reads_the_newest_usda_in_the_chosen_folder() {
        let dir = scratch("import");
        let mut scene = DemoScene::new();
        let before = scene.total_triangles();
        apply(
            &mut scene,
            &click(K_EXPORT),
            (640, 360),
            NativeHandle::None,
            |_, _| Some(dir.clone()),
        )
        .expect("先导出");

        let mut fresh = DemoScene::new();
        let msg = apply(
            &mut fresh,
            &click(K_IMPORT),
            (640, 360),
            NativeHandle::None,
            |_, _| Some(dir.clone()),
        )
        .expect("导入要产生状态行");
        assert!(msg.starts_with("已导入："), "{msg}");
        assert_eq!(fresh.total_triangles(), before, "读回来的三角形数要对得上");
        cleanup(&dir);
    }

    /// 目录里没有 `.usda`：说清楚，不动场景。
    #[test]
    fn importing_an_empty_folder_says_so() {
        let dir = scratch("empty");
        let mut scene = DemoScene::new();
        let before = scene.model_count();
        let msg = apply(
            &mut scene,
            &click(K_IMPORT),
            (640, 360),
            NativeHandle::None,
            |_, _| Some(dir.clone()),
        )
        .expect("要产生状态行");
        assert!(msg.contains("没有 .usda"), "{msg}");
        assert_eq!(scene.model_count(), before);
        cleanup(&dir);
    }

    /// 取消选目录：状态行写「已取消」，不写盘、不动场景。
    #[test]
    fn cancelling_changes_nothing() {
        let mut scene = DemoScene::new();
        let before = scene.model_count();
        let msg = apply(
            &mut scene,
            &click(K_EXPORT),
            (640, 360),
            NativeHandle::None,
            |_, _| None,
        )
        .expect("取消也要有状态行");
        assert!(msg.contains("已取消"), "{msg}");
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

    /// `S` / `I` 键与按钮走同一对入口：给定路径的导入导出各出一句状态行。
    #[test]
    fn export_and_import_are_the_same_landing_for_keys_and_buttons() {
        let dir = scratch("keys");
        let path = dir.join("keys.usda");
        let mut scene = DemoScene::new();
        let before = scene.total_triangles();
        assert!(export(&mut scene, (640, 360), &path).starts_with("已导出："));
        assert!(import(&mut scene, &path).starts_with("已导入："));
        assert_eq!(scene.total_triangles(), before);
        cleanup(&dir);
    }
}
