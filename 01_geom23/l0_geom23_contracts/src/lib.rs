//! `geom23_contracts` —— geom23 家族契约层。
//!
//! 契约只回答一个问题：**两个 crate 之间交换什么**。实现逻辑、数据布局细节、
//! 业务语义都不在这里（见仓库根 `00_doc/00_契约.md` §1，全家族唯一契约文档）。
//!
//! # 依赖
//! 零三方。不依赖 `geom23_math`，因此本 crate 自带 [`base`] 标量基元，
//! 所有运算由 `geom23_math` 以自由函数提供。
//!
//! # 分档
//! * **Stable**：需 RFC，`pub-api` 快照变动即 fail。
//! * **Provisional**：带 review，一个真实使用方 + 集成测试即可升档。
//! * **Experimental**：随时重构。
//!
//! 依赖方向只能向下：`Experimental → Provisional → Stable`，Stable 不得引用其它档。
//!
//! # 家族约定
//! 三维空间、单位、数学、色彩、光照、时间、2D 约定统一在 [`space`] 等 Stable 模块落地，
//! 口径见 `00_doc/00_契约.md` §2；外部约定（Z 上、左手系、非米单位）只在 io 边界经
//! [`space::to_family`] / [`space::from_family`] 转换一次。
//!
//! # 目录约定
//! `src` 按域分文件夹、文件带 `01_` 序号前缀，序号即 `00_doc/00_契约.md` §4 的列举顺序；
//! Rust 标识符不能以数字开头，故用 `#[path]` 把「带序号的物理路径」与「对外模块名」解耦，
//! 对外路径仍是 `geom23_contracts::space::…`，不随目录移动而变。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

// ── 00 基元：contracts 自留，避免 contracts → math 依赖
#[path = "00_base/01_base.rs"]
pub mod base;

// ── 01 基础（Stable）
#[path = "01_foundation/01_error.rs"]
pub mod error;
#[path = "01_foundation/02_space.rs"]
pub mod space;
#[path = "01_foundation/03_color.rs"]
pub mod color;
#[path = "01_foundation/04_logger.rs"]
pub mod logger;
#[path = "01_foundation/05_font.rs"]
pub mod font;

// ── 02 平台（Stable）
#[path = "02_platform/01_surface.rs"]
pub mod surface;
#[path = "02_platform/02_window.rs"]
pub mod window;
#[path = "02_platform/03_input.rs"]
pub mod input;
#[path = "02_platform/04_ime.rs"]
pub mod ime;
#[path = "02_platform/05_input_capture.rs"]
pub mod input_capture;
#[path = "02_platform/06_clock.rs"]
pub mod clock;
#[path = "02_platform/07_fs.rs"]
pub mod fs;

// ── 03 帧（Stable）
#[path = "03_frame/01_frame.rs"]
pub mod frame;
#[path = "03_frame/02_hit.rs"]
pub mod hit;
#[path = "03_frame/03_pixel.rs"]
pub mod pixel;
#[path = "03_frame/04_present.rs"]
pub mod present;

// ── 04 内核边界（Provisional）
#[path = "04_kernel/01_reactive.rs"]
pub mod reactive;
#[path = "04_kernel/02_render.rs"]
pub mod render;
#[path = "04_kernel/03_layer.rs"]
pub mod layer;
#[path = "04_kernel/04_edit.rs"]
pub mod edit;
#[path = "04_kernel/05_text.rs"]
pub mod text;
#[path = "04_kernel/06_anim.rs"]
pub mod anim;
#[path = "04_kernel/07_job.rs"]
pub mod job;
#[path = "04_kernel/08_playback.rs"]
pub mod playback;

// ── 05 交互与文档（Provisional）
#[path = "05_interaction/01_tool.rs"]
pub mod tool;
#[path = "05_interaction/02_selection.rs"]
pub mod selection;
#[path = "05_interaction/03_gizmo.rs"]
pub mod gizmo;
#[path = "05_interaction/04_document.rs"]
pub mod document;
#[path = "05_interaction/05_clipboard.rs"]
pub mod clipboard;
#[path = "05_interaction/06_drag_drop.rs"]
pub mod drag_drop;

// ── 06 数据与资源（Provisional）
#[path = "06_resource/01_asset.rs"]
pub mod asset;
#[path = "06_resource/02_gpu_resource.rs"]
pub mod gpu_resource;
#[path = "06_resource/03_data_table.rs"]
pub mod data_table;
#[path = "06_resource/04_mesh.rs"]
pub mod mesh;
#[path = "06_resource/05_curve.rs"]
pub mod curve;
#[path = "06_resource/06_camera.rs"]
pub mod camera;
#[path = "06_resource/07_image_codec.rs"]
pub mod image_codec;
#[path = "06_resource/08_viz.rs"]
pub mod viz;
#[path = "06_resource/09_image_diff.rs"]
pub mod image_diff;

// ── 07 应用（Provisional）
#[path = "07_app/01_settings.rs"]
pub mod settings;
#[path = "07_app/02_i18n.rs"]
pub mod i18n;
#[path = "07_app/03_a11y.rs"]
pub mod a11y;
#[path = "07_app/04_diagnostics.rs"]
pub mod diagnostics;
#[path = "07_app/05_theme.rs"]
pub mod theme;

// ── 08 领域（Experimental）
#[path = "08_experimental/01_usd.rs"]
pub mod usd;
#[path = "08_experimental/02_svg.rs"]
pub mod svg;
#[path = "08_experimental/03_material.rs"]
pub mod material;
#[path = "08_experimental/04_light.rs"]
pub mod light;
#[path = "08_experimental/05_skeleton.rs"]
pub mod skeleton;
#[path = "08_experimental/06_brush.rs"]
pub mod brush;
#[path = "08_experimental/07_node_graph.rs"]
pub mod node_graph;
#[path = "08_experimental/08_plugin.rs"]
pub mod plugin;

// ── 09 io 格式（Provisional；`l5_geom23_io` 的注册表边界）
#[path = "09_io/01_format.rs"]
pub mod format;

#[cfg(test)]
mod contract_manifest {
    //! `00_doc/00_契约.md` §10-7 / §10-8 的机器化校验：清单、计数、命名、可达性。
    //!
    //! 清单是本 crate 的「目录即契约」快照：新增或删除模块必须同时改这里与文档，
    //! 否则计数断言当场失败。

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Tier {
        Stable,
        Provisional,
        Experimental,
    }

    use Tier::{Experimental, Provisional, Stable};

    /// 54 个模块，顺序与 §4 的目录列举顺序一致。
    const MODULES: &[(&str, Tier)] = &[
        // 00 基元
        ("base", Stable),
        // 01 基础
        ("error", Stable),
        ("space", Stable),
        ("color", Stable),
        ("logger", Stable),
        ("font", Stable),
        // 02 平台
        ("surface", Stable),
        ("window", Stable),
        ("input", Stable),
        ("ime", Stable),
        ("input_capture", Stable),
        ("clock", Stable),
        ("fs", Stable),
        // 03 帧
        ("frame", Stable),
        ("hit", Stable),
        ("pixel", Stable),
        ("present", Stable),
        // 04 内核边界
        ("reactive", Provisional),
        ("render", Provisional),
        ("layer", Provisional),
        ("edit", Provisional),
        ("text", Provisional),
        ("anim", Provisional),
        ("job", Provisional),
        ("playback", Provisional),
        // 05 交互与文档
        ("tool", Provisional),
        ("selection", Provisional),
        ("gizmo", Provisional),
        ("document", Provisional),
        ("clipboard", Provisional),
        ("drag_drop", Provisional),
        // 06 数据与资源
        ("asset", Provisional),
        ("gpu_resource", Provisional),
        ("data_table", Provisional),
        ("mesh", Provisional),
        ("curve", Provisional),
        ("camera", Provisional),
        ("image_codec", Provisional),
        ("viz", Provisional),
        ("image_diff", Provisional),
        // 07 应用
        ("settings", Provisional),
        ("i18n", Provisional),
        ("a11y", Provisional),
        ("diagnostics", Provisional),
        ("theme", Provisional),
        // 08 领域
        ("usd", Experimental),
        ("svg", Experimental),
        ("material", Experimental),
        ("light", Experimental),
        ("skeleton", Experimental),
        ("brush", Experimental),
        ("node_graph", Experimental),
        ("plugin", Experimental),
        // 09 io 格式
        ("format", Provisional),
    ];

    #[test]
    fn counts_match_contract_doc() {
        let count = |tier: Tier| MODULES.iter().filter(|(_, t)| *t == tier).count();
        assert_eq!(MODULES.len(), 54, "§0 / §4 登记 54 个模块");
        assert_eq!(count(Stable), 17);
        assert_eq!(count(Provisional), 29);
        assert_eq!(count(Experimental), 8);
        assert_eq!(count(Stable) + count(Provisional) + count(Experimental), 54);
    }

    #[test]
    fn names_are_unique_and_documented_style() {
        let mut seen = std::collections::BTreeSet::new();
        for (name, _) in MODULES {
            assert!(seen.insert(*name), "模块名重复：{name}");
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "模块名必须是 snake_case：{name}"
            );
        }
    }

    #[test]
    fn every_module_path_resolves() {
        // 逐个 `use` 一遍：任一名没有 `#[path]` 声明，本函数就编译不过（§10-7）。
        #[allow(unused_imports)]
        use crate::{
            a11y, anim, asset, base, brush, camera, clipboard, clock, color, curve, data_table,
            diagnostics, document, drag_drop, edit, error, font, format, frame, fs, gizmo,
            gpu_resource, hit, i18n, image_codec, image_diff, ime, input, input_capture, job,
            layer, light, logger, material, mesh, node_graph, pixel, playback, plugin, present,
            reactive, render, selection, settings, skeleton, space, surface, svg, text, theme,
            tool, usd, viz, window,
        };
    }
}
