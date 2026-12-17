// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**导入导出面板的样式与交互**——标题、两列按钮网格的列数与间距、底部状态行的位置，
//!   以及「这一帧点了哪颗」。**面板里有哪些格式、哪颗是导入哪颗是导出，一个字都不在这里**：
//!   那是案例的业务数据（`03_geom23_demo/04_io` 的 `BUTTONS`）。
//! 参数和返回：`TITLE` / `PANEL_SIZE` / `GRID_GAP` / `COLUMNS`、`spec(buttons, note) -> PanelSpec`、
//!   `pressed(acts) -> Option<&str>`（被点的键，原样交回案例）。
//! 一般用法：案例每帧把自己的 `[(键, 文案)]` 交给 `spec`，画完拿 `pressed` 认出是谁。
//! 用在案例：`geom23-demo-model-io`（`03_geom23_demo/04_io/example/model_io/`）。
//!
//! ## 版式是设计稿量出来的
//!
//! 照 `导入导出面板.svg`（372×222）：
//! - 标题条写「导入导出面板」，标题条下一条分隔线（由窗壳给）；
//! - 一颗 **2 列** 的按钮网格（行数由案例给几颗决定），横向 14.5 pt、纵向 6 pt——
//!   设计稿的网格**两向不等距**（横 193.5 − 13.5 − 165.5；纵 104.75 − 75.5 − 23.25），
//!   给一个共用值就必有一个方向对不上；
//! - 再一条分隔线（`draw_spec` 的组间分隔），下面一组「提示信息」：组头 + 一行弱字，
//!   再往下是**留给提示 / 日志的空白区**（设计稿 402 高的下半截就是它）。
//!
//! 按钮的底色 / 圆角 / 字色 / 悬停全在 `backend::egui` 的 `tiles`（`#404040` / 3.5 / 白 70%），
//! 换皮肤只改那一处——本模块只决定「摆几列、隔多远、占多宽」。

use crate::model::{Action, Choice, PanelSpec, Row, Section};

/// 窗标题（设计稿标题条上的字）。
pub const TITLE: &str = "导入导出面板";

/// 面板默认尺寸（pt）：**照设计稿 372×402**（12-17 版：按钮网格下面多了「提示信息」区）。
///
/// 宽：12 内边距 × 2 + 165.5 按钮 × 2 + 14.5 横距 = 369.5（取 370）；
/// 高：照稿子给满 402——「提示信息」那块是**留给提示 / 日志的空白区**，
/// 不是「内容没填满」的余量，所以这里不按内容收高。
pub const PANEL_SIZE: [f32; 2] = [370.0, 402.0];

/// 第二组的标题：设计稿 y=200 那条分隔线下面写着这四个字。
pub const HINT_TITLE: &str = "提示信息";

/// 网格间距（pt）：`[横向, 纵向]`（见模块文档的两个实测值）。
pub const GRID_GAP: [f32; 2] = [14.5, 6.0];

/// 网格列数：设计稿是两列（左导入、右导出）。**列数归版式**，哪一列放什么归案例。
pub const COLUMNS: usize = 2;

/// 本帧面板的全部内容：一颗 `COLUMNS` 列的按钮网格 + 下面一组「提示信息」。
///
/// `buttons` 是案例给的 `(键, 文案)`，顺序 = 显示顺序（行优先：第 1 颗左上、第 2 颗右上…）。
/// 第一组标题留空：设计稿在标题条与按钮之间只有一条分隔线，没有小标题；`draw_spec` 对空标题
/// 的组不画组头，正好只留网格。
///
/// 第二组是 12-17 版新增的「提示信息」：一条分隔线 + 组头 + 一行弱字（`note`）。
/// 组头在、`note` 空时不画那行——标题本身是设计稿的一部分，不许因为「今天没话要说」就消失。
pub fn spec(buttons: &[(&str, &str)], note: &str) -> PanelSpec {
    let items: Vec<Choice> = buttons
        .iter()
        .map(|(key, label)| Choice::new(*key, *label, false))
        .collect();
    let hint = if note.is_empty() {
        Section::new(HINT_TITLE)
    } else {
        Section::new(HINT_TITLE).row(Row::note(note))
    };
    PanelSpec::new(TITLE)
        .push(Section::new("").row(Row::button_grid(COLUMNS, GRID_GAP, items)))
        .push(hint)
}

/// 这一帧点的按钮是哪一个：返回它的**键**（案例自己的键，本模块不认识它的含义）。
///
/// 只认第一个：一次只处理一颗——多颗同时到（双击 / 脚本注入）也只做第一颗，
/// 免得连弹两个文件夹选择框。别的面板的动作（`Action::Slider` 之类）一律跳过。
pub fn pressed(acts: &[Action]) -> Option<&str> {
    acts.iter().find_map(|act| match act {
        Action::Click { key } => Some(key.as_str()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EIGHT: [(&str, &str); 8] = [
        ("a", "导入USD"),
        ("b", "导出USD"),
        ("c", "导入FBX"),
        ("d", "导出FBX"),
        ("e", "导入glTF2.0"),
        ("f", "导出glTF2.0"),
        ("g", "导入OBJ"),
        ("h", "导出OBJ"),
    ];

    /// 八颗按钮落成一颗两列网格，键与文案按传入顺序（= 行优先）原样进数据。
    ///
    /// 这条钉的是**版式**：列数是 2、间距是设计稿那对不等距的值、键与文案一个不丢。
    #[test]
    fn eight_buttons_become_one_two_column_grid_in_order() {
        let spec = spec(&EIGHT, "就绪");
        assert_eq!(spec.title, TITLE);
        let grids: Vec<&Row> = spec
            .sections
            .iter()
            .flat_map(|s| s.rows.iter())
            .filter(|row| matches!(row, Row::ButtonGrid { .. }))
            .collect();
        assert_eq!(grids.len(), 1, "只有一颗网格");
        let Row::ButtonGrid { cols, items, gap } = grids[0] else {
            unreachable!()
        };
        assert_eq!(*cols, COLUMNS);
        assert_eq!(*gap, GRID_GAP);
        let got: Vec<(&str, &str)> = items
            .iter()
            .map(|c| (c.key.as_str(), c.label.as_str()))
            .collect();
        assert_eq!(got, EIGHT.to_vec());
    }

    /// 第二组恒为「提示信息」：分隔线 + 组头（设计稿 y=200 那条线下面就是这四个字）。
    ///
    /// 空 `note` 时组头照在、行不画——「没话要说」不等于「这一组不存在」。
    #[test]
    fn the_hint_section_is_always_there_and_the_line_follows_the_note() {
        let loud = spec(&EIGHT, "已导出 2 个 .obj");
        assert_eq!(loud.sections.len(), 2);
        let hint = &loud.sections[1];
        assert_eq!(hint.title, HINT_TITLE);
        assert_eq!(hint.rows.len(), 1);
        assert!(matches!(&hint.rows[0], Row::Note(text) if text == "已导出 2 个 .obj"));

        let quiet = spec(&EIGHT, "");
        assert_eq!(quiet.sections[1].title, HINT_TITLE, "组头不许消失");
        assert!(quiet.sections[1].rows.is_empty(), "没话就不出行");
    }

    /// 一颗按钮都没有也是合法数据（案例还没准备好按钮清单）：画得出一颗空网格，不 panic。
    #[test]
    fn an_empty_button_list_is_still_valid_data() {
        let spec = spec(&[], "就绪");
        let Row::ButtonGrid { items, .. } = &spec.sections[0].rows[0] else {
            panic!("仍然是网格行");
        };
        assert!(items.is_empty());
    }

    /// `pressed` 原样回键；非点击动作跳过；多颗同时到只认第一颗。
    #[test]
    fn pressed_returns_the_first_clicked_key() {
        let click = |k: &str| Action::Click { key: k.to_owned() };
        assert_eq!(pressed(&[click("io.export.obj")]), Some("io.export.obj"));
        assert_eq!(
            pressed(&[Action::Slider {
                key: "x".into(),
                value: 1.0
            }]),
            None
        );
        assert_eq!(
            pressed(&[click("io.export.obj"), click("io.import.obj")]),
            Some("io.export.obj")
        );
    }
}
