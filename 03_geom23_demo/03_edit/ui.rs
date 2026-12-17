// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编辑模式案例的**面板数据**——模式 / 新建立方体 / 变换工具 / 元素类型 / **操作按钮区 + 参数滑条** /
//!   对象列表 / 底注提示。
//! 参数和返回：`spec(&Scene) -> PanelSpec`（本帧要显示什么），`apply(&mut Scene, &[Action])`（用户改了什么）。
//! 一般用法：`frame()` 里取数据 → `Overlay::run` 画 → `apply` 落地（`00_doc/00_必读/03_geom23 USD 规范.md` §4.4 的五步）。
//! 用在案例：`geom23-demo-editmod`。
//!
//! 本文件**不画一个像素、不写一个坐标**：窗壳、按钮、圆角、行距、滚动、拖动全在
//! `03_geom23_demo/demo_ui`。
//!
//! ## 操作区为什么是「一张表驱动」
//!
//! 面板不写死六个按钮：它遍历 `OPS`（SDK 的操作注册表），一个 `OpSpec` 一颗格子。所以
//! SDK 加一个操作，这里**一行都不用改**——新格子自动出现，`available` 决定它是能点还是置灰。
//! 这正是「易扩展」那条判据的可验证形态：加操作 = 改操作层 + 注册表一行。
//!
//! ## 「置灰」是三重门
//!
//! 一颗操作按钮能点，必须同时满足：**已实现**（`status == Ready`）、**模式对**（编辑模式）、
//! **选区满足前提**（`available`）。三者任一不成立就 `Choice::disabled()`——用户看到的是灰的，
//! 点下去也真的什么都不发生（`Scene::run_op` 还会再挡一道）。不存在「点了才知道不行」。

use geom23_3d::geom::edit::{ElemKind, OpKind, OPS};
use geom23_3d::gizmo::GizmoMode;
use geom23_demo_light::Lighting;
use geom23_demo_ui::{Action, Choice, PanelSpec, Row, Section};
use geom23_render::sky::FrameLighting;

use crate::model::{Mode, Scene};

/// 模式组（第 0 颗 = 物体模式，第 1 颗 = 编辑模式）。
pub const K_MODE: &str = "em.mode";
/// 新建立方体。
pub const K_ADD: &str = "em.add";
/// 变换工具组（第 0/1/2 颗 = 平移 / 旋转 / 缩放）。
pub const K_TOOL: &str = "em.tool";
/// 元素类型组（第 0/1/2 颗 = 点 / 线 / 面）。
pub const K_ELEM: &str = "em.elem";
/// 操作组：**第几颗 = `OPS` 的第几项**（下标回写，键就是操作自己的稳定键）。
pub const K_OP: &str = "em.op";
/// 内插宽度滑条。
pub const K_P_WIDTH: &str = "em.p.width";
/// 细分格数滑条。
pub const K_P_CELLS: &str = "em.p.cells";
/// 挤出距离滑条。
pub const K_P_DISTANCE: &str = "em.p.distance";
/// 对象列表前缀（后面接下标）。
pub const K_OBJ: &str = "em.obj.";

/// 本帧面板的全部内容。
pub fn spec(scene: &Scene) -> PanelSpec {
    let mut spec = PanelSpec::new("geom23 · 编辑模式");

    spec = spec.push(Section::new("模式").row(Row::Choices {
        key: K_MODE.to_owned(),
        items: vec![
            Choice::new("object", "1 物体模式", scene.mode == Mode::Object),
            Choice::new("edit", "2 编辑模式", scene.mode == Mode::Edit),
        ],
        cols: 2,
    }));

    spec = spec.push(Section::new("").row(Row::button(K_ADD, "＋ 新建立方体", false)));

    spec = spec.push(Section::new("变换（拖把手）").row(Row::Choices {
        key: K_TOOL.to_owned(),
        items: vec![
            Choice::new("translate", "G 平移", scene.tool == GizmoMode::Translate),
            Choice::new("rotate", "R 旋转", scene.tool == GizmoMode::Rotate),
            Choice::new("scale", "S 缩放", scene.tool == GizmoMode::Scale),
        ],
        cols: 3,
    }));

    // 元素类型 + 操作 + 参数只有编辑模式用得上：物体模式下整段不出现（不留点了没反应的按钮）。
    if scene.mode == Mode::Edit {
        spec = spec.push(Section::new("元素类型").row(Row::Choices {
            key: K_ELEM.to_owned(),
            items: ElemKind::ALL
                .iter()
                .enumerate()
                .map(|(i, kind)| {
                    Choice::new(
                        kind.key(),
                        format!("{} {}", i + 3, kind.label()),
                        scene.elem == *kind,
                    )
                })
                .collect(),
            cols: 3,
        }));

        // 操作区：一格一个操作，直接读 SDK 的注册表。
        // 三列：11 项排成 4 行，`260×800` 的默认面板里也能整片看见，不用滚。
        let items: Vec<Choice> = OPS
            .iter()
            .map(|op| {
                let mut label = op.label.to_owned();
                // 上一次做成的那颗打勾：面板上能看出「我刚才点了哪个」。
                if scene
                    .last
                    .is_some_and(|last| last.kind == op.kind && last.after.is_some())
                {
                    label = format!("✓ {label}");
                }
                let mut choice = Choice::new(op.key, label, false);
                if !scene.op_can_run(op) {
                    choice = choice.disabled();
                }
                choice
            })
            .collect();
        // 置灰的两种理由分开说：待做的点名列出（随 `OPS` 自动更新），其余是选区不适用。
        let planned: Vec<&str> = OPS
            .iter()
            .filter(|op| !op.is_ready())
            .map(|op| op.label)
            .collect();
        let legend = if planned.is_empty() {
            "灰 = 选中的东西不适用这个操作".to_owned()
        } else {
            format!("灰 = 待做（{}），或选区不适用", planned.join(" / "))
        };
        let mut section = Section::new("操作（先选点 / 线 / 面）")
            .row(Row::Choices { key: K_OP.to_owned(), items, cols: 3 })
            .row(Row::note(legend));
        section = section.row(Row::slider(
            K_P_WIDTH,
            "内插宽度",
            scene.params.width(),
            0.02,
            0.6,
            format!("{:.2} m", scene.params.width()),
        ));
        section = section.row(Row::slider(
            K_P_CELLS,
            "细分格数",
            scene.params.cells(),
            2.0,
            8.0,
            format!("{:.0}", scene.params.cells()),
        ));
        section = section.row(Row::slider(
            K_P_DISTANCE,
            "挤出距离",
            scene.params.distance(),
            -0.8,
            0.8,
            format!("{:.2} m", scene.params.distance()),
        ));
        // 上一次操作的结果（成功 / 没做成都要说）——否则「点了没反应」就是猜谜。
        if let Some(last) = &scene.last {
            section = section.row(Row::note(last.text()));
        }
        // 顺手给一个「预览」：能点的操作点了会变成几个点/面/边（拿内插当样本，参数最好理解）。
        let preview = OPS
            .iter()
            .find(|op| op.kind == OpKind::Inset)
            .and_then(|op| scene.op_counts(op).map(|c| (op, c)));
        if let Some((op, counts)) = preview {
            section = section.row(Row::note(format!(
                "{} 预览：点 {} · 面 {} · 边 {}",
                op.label, counts.vertices, counts.faces, counts.edges
            )));
        }
        spec = spec.push(section);
    }

    let mut objects = Section::new("对象");
    for (i, object) in scene.objects.iter().enumerate() {
        objects = objects.row(Row::button(
            format!("{K_OBJ}{i}"),
            format!("{}. {}", i + 1, object.name),
            scene.active == Some(i),
        ));
    }
    if scene.objects.is_empty() {
        objects = objects.row(Row::Note("还没有对象：点上面「＋ 新建立方体」".to_owned()));
    }
    spec = spec.push(objects);

    // 底注只留键位：读数（模式 / 计数 / 帧耗时）在性能面板的 `.extra()` 里，这里不重复。
    spec = spec.footer(vec![
        "左键：选 / 拖把手 · Shift 加选".to_owned(),
        "拖空白环绕 · 滚轮推拉 · Home 回视角".to_owned(),
        "1/2 模式 · G/R/S 变换 · 3/4/5 点线面".to_owned(),
        "Esc 清选择 · L 灯光面板".to_owned(),
    ]);
    spec
}

/// 灯光面板的数据：**分段与读数全部来自 `demo_light`**（`Lighting::spec` / `Lighting::hud`）。
///
/// 案例这一侧只做两件事：套一层窗壳标题、把「怎么叫回这扇」写进底注。灯的字段、天光三组、
/// 开关顺序都在插件里（「一个系统一扇」，「案例只 `apply` / `fold` / 取视图」）。
pub fn light_spec(lighting: &Lighting, f: &FrameLighting) -> PanelSpec {
    let mut spec = PanelSpec::new("geom23 · 灯光系统");
    for section in lighting.spec() {
        spec = spec.push(section);
    }
    let mut footer = lighting.hud(f);
    // 面板能被 × 掉，必须留一条「怎么叫回来」，否则关一次就再也调不到灯。
    footer.push("L：收起 / 叫回这扇面板".to_owned());
    spec.footer(footer)
}

/// 把面板动作落地到场景。只认本案例的键（`em.*`），别的段安静跳过。
///
/// 三组单选都用**下标**回写（`Choice::key` 是给人读的稳定标识，下标是位置）：
/// 组里第几颗就对应 `[...; 3]` 的第几项，与 `spec` 里那一行逐个对齐。
/// 操作组例外：下标直接是 `OPS` 的下标，回写只问 `OPS[i].kind`——面板不认操作名。
pub fn apply(scene: &mut Scene, acts: &[Action]) {
    for act in acts {
        match act {
            Action::Pick { key, index } if key == K_MODE => {
                scene.set_mode(if *index == 0 { Mode::Object } else { Mode::Edit });
            }
            Action::Pick { key, index } if key == K_TOOL => {
                if let Some(tool) = [GizmoMode::Translate, GizmoMode::Rotate, GizmoMode::Scale]
                    .get(*index)
                {
                    scene.set_tool(*tool);
                }
            }
            Action::Pick { key, index } if key == K_ELEM => {
                if let Some(elem) = ElemKind::ALL.get(*index) {
                    scene.set_elem(*elem);
                }
            }
            Action::Pick { key, index } if key == K_OP => {
                if let Some(op) = OPS.get(*index) {
                    scene.run_op(op.kind);
                }
            }
            Action::Slider { key, value } if key == K_P_WIDTH => {
                scene.params.set("width", *value);
            }
            Action::Slider { key, value } if key == K_P_CELLS => {
                scene.params.set("cells", *value);
            }
            Action::Slider { key, value } if key == K_P_DISTANCE => {
                scene.params.set("distance", *value);
            }
            Action::Click { key } if key == K_ADD => {
                scene.add_cube();
            }
            Action::Click { key } => {
                if let Some(rest) = key.strip_prefix(K_OBJ)
                    && let Ok(i) = rest.parse::<usize>()
                    && i < scene.objects.len()
                {
                    scene.active = Some(i);
                    scene.sel.clear();
                }
            }
            _ => {}
        }
    }
}

/// 面板里某一行 `Choices` 的项（测试与自查都用它，不猜布局）。
#[cfg(test)]
pub fn choices(spec: &PanelSpec, key: &str) -> Vec<Choice> {
    spec.sections
        .iter()
        .flat_map(|sec| sec.rows.iter())
        .find_map(|row| match row {
            Row::Choices { key: k, items, .. } if k == key => Some(items.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Pick, Scene};
    use geom23_3d::geom::edit::{OpKind, OpSpec};

    #[test]
    fn the_element_row_only_exists_in_edit_mode() {
        let mut scene = Scene::new();
        assert!(choices(&spec(&scene), K_ELEM).is_empty(), "物体模式不该出现元素类型");
        assert!(choices(&spec(&scene), K_OP).is_empty(), "物体模式不该出现操作区");
        scene.set_mode(Mode::Edit);
        assert_eq!(choices(&spec(&scene), K_ELEM).len(), 3);
        assert_eq!(choices(&spec(&scene), K_OP).len(), OPS.len());
    }

    /// **核心规矩**：每一颗操作格子的可点性 = `Scene::op_can_run`，一个都不许例外。
    #[test]
    fn every_op_cell_is_enabled_exactly_when_the_scene_allows_it() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        scene.set_elem(ElemKind::Face);
        scene.click_select(Some(Pick::Face(0)), false);
        let items = choices(&spec(&scene), K_OP);
        assert_eq!(items.len(), OPS.len());
        for (item, op) in items.iter().zip(OPS.iter()) {
            assert_eq!(item.key, op.key, "第几颗就是 OPS 的第几项");
            assert_eq!(
                item.enabled,
                scene.op_can_run(op),
                "{} 的可点性必须与场景一致",
                op.key
            );
        }
        // 面选区下：内插等面操作可点，未实现的环切一定灰。
        let by_key = |key: &str| items.iter().find(|c| c.key == key).unwrap().enabled;
        assert!(by_key("inset"));
        assert!(by_key("extrude_region"));
        assert!(!by_key("loop_cut"), "未实现的操作必须置灰");
        assert!(!by_key("edge_face_add"), "面选区下点操作不适用");
    }

    #[test]
    fn clicking_an_op_cell_runs_that_operation() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        scene.set_elem(ElemKind::Face);
        scene.click_select(Some(Pick::Face(0)), false);
        let index = OPS.iter().position(|op| op.kind == OpKind::Inset).unwrap();
        apply(
            &mut scene,
            &[Action::Pick {
                key: K_OP.to_owned(),
                index,
            }],
        );
        let obj = scene.active_object().unwrap();
        assert_eq!(obj.face_count(), 10, "内插之后 6 面变 10 面");
        assert!(scene.selection_is_empty());
    }

    #[test]
    fn disabled_cells_do_nothing_when_clicked() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit); // 空选：所有需要选区的操作都该是灰的
        let before = scene.objects[0].face_count();
        let index = OPS.iter().position(|op| op.kind == OpKind::Poke).unwrap();
        apply(
            &mut scene,
            &[Action::Pick {
                key: K_OP.to_owned(),
                index,
            }],
        );
        assert_eq!(scene.objects[0].face_count(), before, "灰按钮点了不许改模型");
        assert!(scene.last.is_some_and(|run| run.after.is_none()), "要留下「没做成」的读数");
    }

    #[test]
    fn sliders_write_back_into_the_scene_params() {
        let mut scene = Scene::new();
        scene.set_mode(Mode::Edit);
        apply(
            &mut scene,
            &[
                Action::Slider {
                    key: K_P_WIDTH.to_owned(),
                    value: 0.25,
                },
                Action::Slider {
                    key: K_P_CELLS.to_owned(),
                    value: 3.0,
                },
                Action::Slider {
                    key: K_P_DISTANCE.to_owned(),
                    value: -0.2,
                },
            ],
        );
        assert!((scene.params.width() - 0.25).abs() < 1e-6);
        assert!((scene.params.cells() - 3.0).abs() < 1e-6);
        assert!((scene.params.distance() + 0.2).abs() < 1e-6);
        // 宽度改了，内插的预览数字跟着变（点/面/边不变，但参数确实进了 Params）。
        scene.set_elem(ElemKind::Face);
        scene.click_select(Some(Pick::Face(0)), false);
        let inset: &OpSpec = OPS.iter().find(|op| op.kind == OpKind::Inset).unwrap();
        let params = scene.params.for_spec(inset);
        assert!((params.get(0) - 0.25).abs() < 1e-6, "参数按 key 对号入座，不靠槽位猜");
    }

    /// 对象列表跟着场景走：新建一颗就多一行，点第 2 行选中的就是第 2 个。
    #[test]
    fn the_object_rows_follow_the_scene_and_write_back() {
        let mut scene = Scene::new();
        // 开局场景自带一个立方体：行数断言一律按「相对基线」写，不猜初值。
        let before = scene.objects.len();
        scene.add_cube();
        scene.add_cube();
        let rows = spec(&scene)
            .sections
            .iter()
            .flat_map(|s| s.rows.iter())
            .filter(|r| matches!(r, Row::Button { key, .. } if key.starts_with(K_OBJ)))
            .count();
        assert_eq!(rows, before + 2);
        apply(
            &mut scene,
            &[Action::Click {
                key: format!("{K_OBJ}1"),
            }],
        );
        assert_eq!(scene.active, Some(1));
    }

    /// 加一颗立方体走的是面板按钮，不是键盘：点了必须真的多一个对象。
    #[test]
    fn the_new_cube_button_adds_one_object() {
        let mut scene = Scene::new();
        let before = scene.objects.len();
        apply(
            &mut scene,
            &[Action::Click {
                key: K_ADD.to_owned(),
            }],
        );
        assert_eq!(scene.objects.len(), before + 1);
    }
}
