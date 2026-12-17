//! 守卫：`render::Scene` 是**从 USD 舞台派生的视图**，不是第二份场景真值。
//!
//! 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §13 / §15 / §24.1 —— 场景真值只有一份
//! （USD [`Stage`]，灯与相机落在 `/World/Lights`、`/World/Cameras`）；渲染侧的 `Scene`
//! 由装配层 [`assemble`] 或灯装配点 `Lighting::apply` 从舞台读回，案例**只读**。
//!
//! 台账验收原话是「全仓搜不到 `Scene::new(` 的案例调用」。这里把它拆成三条能跑的断言：
//!
//! 1. `render::Scene` 在类型层面只有 `empty()` 一个构造口——`Scene::new(` 根本不存在；
//! 2. 案例侧不许**造灯**（`Light::Dome(..)` / `Sphere::new(..)` 这类）再塞进 `world.lights`：
//!    灯只能由 `01_light::Lighting` 写进舞台、再派生回来；
//! 3. `Scene::empty()` 只允许出现在「当读回出参」的几处（灯装配点、编辑器取整表、测试）。
//!
//! 渲染器那一路（`03_geom23_demo/01_renderer/`）不归本守卫管：它是渲染实现的货架，
//! 边界见 `00_必读/05_AI代理规则契约.md` §〇。

use std::fs;
use std::path::{Component, Path, PathBuf};

/// 仓库根：`<root>/03_geom23_demo/00_scene` 是本 crate 的清单目录。
fn repo_root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.ancestors()
        .nth(2)
        .expect("00_scene 在 03_geom23_demo 下，再上一层是仓库根")
        .to_path_buf()
}

/// 收集 `03_geom23_demo` 下的 `.rs`，跳过构建产物 / 缓存 / 渲染器货架。
fn case_sources() -> Vec<(String, String)> {
    let root = repo_root().join("03_geom23_demo");
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files
        .into_iter()
        .map(|p| {
            let rel = p
                .strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let text = fs::read_to_string(&p).unwrap_or_else(|e| panic!("读不了 {}：{e}", p.display()));
            (rel, text)
        })
        .collect()
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let skipped_dir = matches!(name.as_str(), "target" | "geom23_cache" | "_tmp" | "01_renderer");
        if path.is_dir() {
            if !skipped_dir {
                walk(root, &path, out);
            }
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// 某条命中所在的整行，用来写失败消息（`file:line: 原文`）。
fn nearby(text: &str, needle: &str) -> String {
    for (i, line) in text.lines().enumerate() {
        if line.contains(needle) {
            return format!("第 {} 行：{}", i + 1, line.trim());
        }
    }
    String::new()
}

/// 断言 1：`render::Scene` 没有 `new()`——台账验收那句话在类型层面就是空的。
#[test]
fn render_scene_has_no_new_constructor() {
    let file = repo_root().join("01_geom23_sdk/render/src/scene.rs");
    let text = fs::read_to_string(&file).expect("读 render/src/scene.rs");
    let block = text
        .split("impl Scene {")
        .nth(1)
        .expect("scene.rs 里应当有 `impl Scene {`");
    // `impl Scene` 到下一个顶层 `}` 之间就是 `Scene` 自己的构造函数。
    let body: String = block.lines().take_while(|l| *l != "}").collect::<Vec<_>>().join("\n");
    assert!(
        body.contains("pub fn empty("),
        "`Scene::empty()` 是派生视图的唯一空壳构造口，不该消失"
    );
    assert!(
        !body.contains("pub fn new("),
        "`render::Scene` 又长出了 `new()`：那等于允许案例自己开一份场景真值（§13/§15/§24.1）。\
         构造只能经装配层 `assemble` 或 `Lighting::apply` 从舞台派生。"
    );
}

/// 断言 2：案例不许往**渲染场景的灯表**里塞灯。灯的唯一装配点是 `01_light::Lighting`。
///
/// 判据只看写入动作（`.lights.push(` / `.lights.clear(`），不看造灯：读完 `scene.lights`
/// 再造一盏用于着色的回退灯（`02_post` 就有一处）不算第二份真值，写进场景才算。
/// USD 舞台自己的灯池 `stage.lights.push(` 是真值，不在禁止之列。
#[test]
fn cases_never_write_into_the_render_scene_light_table() {
    const WRITES: &[&str] = &[".lights.push(", ".lights.clear("];
    // 灯装配点自己：它就是把舞台里的灯读回成 `Light` 再整表交出的那一处。
    const ALLOWED: &[&str] = &["00_scene/01_light/mod.rs"];

    let mut hits = Vec::new();
    for (rel, text) in case_sources() {
        if ALLOWED.contains(&rel.as_str()) || rel.contains("/tests/") || rel.starts_with("tests/") {
            continue;
        }
        for needle in WRITES {
            for (i, line) in text.lines().enumerate() {
                let Some(at) = line.find(needle) else { continue };
                // 舞台灯池（`self.stage.lights`）是真值，跳过。
                let head = &line[..at];
                if head.trim_end().ends_with("stage") {
                    continue;
                }
                hits.push(format!("{rel}:{}｜{}", i + 1, line.trim()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "案例在往渲染场景的灯表里写灯：灯只能由 `01_light::Lighting` 写进 `/World/Lights` \
         再派生回 `Scene`（§13/§15/§24.1）：\n{}",
        hits.join("\n")
    );
}

/// 断言 3：`Scene::empty()` 只当「读回出参」用，不许被案例当成自己那份场景。
#[test]
fn scene_empty_is_only_an_out_param() {
    // 允许的三类，各有各的理由：
    //   01_light  —— 灯装配点：`apply(&mut scene)` 的读回目标（灯表整表交出）；
    //   00_model/stage.rs —— 测试里造一只空场景喂装配层 `assemble`，验证派生结果；
    //   03_edit   —— 编辑器拿 `FrameLighting` 而不是场景：一次性出参，用完即丢。
    const ALLOWED: &[&str] = &["00_scene/01_light/mod.rs", "00_scene/00_model/stage.rs", "03_edit/"];

    let mut hits = Vec::new();
    for (rel, text) in case_sources() {
        if !text.contains("Scene::empty(") {
            continue;
        }
        if rel.contains("/tests/") || rel.starts_with("tests/") {
            continue;
        }
        if ALLOWED.iter().any(|ok| rel.starts_with(ok)) {
            continue;
        }
        hits.push(format!("{rel}｜{}", nearby(&text, "Scene::empty(")));
    }
    assert!(
        hits.is_empty(),
        "这些地方自己开了一只 `Scene`：案例不该持有场景真值，要画什么从 `Stage::evaluate` 取。\n{}",
        hits.join("\n")
    );
}

/// 守卫自己的体检：扫描器真的读到了案例源码（否则上面三条会「空过」）。
#[test]
fn the_scanner_actually_sees_the_cases() {
    let sources = case_sources();
    assert!(
        sources.len() > 40,
        "只扫到 {} 个 .rs，路径推算可能错了（期望几十个案例源文件）",
        sources.len()
    );
    let joined: String = sources.iter().map(|(_, t)| t.as_str()).collect();
    assert!(
        joined.contains("MiniScene"),
        "样例场景（`MiniScene`）没被扫到，扫描范围不对"
    );
    // 反向体检：装配层与灯装配点必须在扫描范围内——它们是「派生」的正身。
    assert!(
        sources.iter().any(|(rel, _)| rel == "00_scene/01_light/mod.rs"),
        "灯装配点没进扫描范围"
    );
    assert!(
        !sources.iter().any(|(rel, _)| rel.starts_with("01_renderer/")),
        "渲染器货架不该被本守卫扫描（边界：`00_必读/05` §〇）"
    );
    // 路径都应当是相对 `03_geom23_demo` 的正常组件（没有 `..` 逃逸）。
    for (rel, _) in &sources {
        assert!(
            Path::new(rel).components().all(|c| matches!(c, Component::Normal(_))),
            "扫描路径不干净：{rel}"
        );
    }
}
