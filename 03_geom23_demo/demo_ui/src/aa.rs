// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**抗锯齿面板的唯一版式**——两排单选（档位 / 算法）+ 参数行 + 说明。
//! 参数和返回：`section(levels, techs, params, note) -> Section`；键常量 `K_LEVEL` / `K_TECH` / `K_PARAM`。
//! 一般用法：案例把「有哪些档位 / 有哪些算法 / 每条参数当前多少」攒成数据交进来，
//!   本模块负责排成 `Row`（案例侧零版式、零字号、零间距）。
//! 用在案例：3D 案例 的「抗锯齿」组（`case/ui/panel_live::aa_section`）；
//!   以后任何案例要开抗锯齿面板，都走这里，别再各排一遍。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §4.13（抗锯齿接入）+ §四（UI 接入）。
//! 铁律：**抗锯齿与设备、渲染器无关**——所以这一组在光栅 / 光追、CPU / GPU 上长得一模一样。

use crate::model::{Choice, Row, Section};

/// 档位那一排的**整排键**（选中靠 `Pick.index`，组内第 `i` 颗 = 案例给的档位表第 `i` 项）。
pub const K_LEVEL: &str = "aa.level";
/// 算法那一排的**整排键**（同上：用 `index` 定位，键只用于日志与 grep）。
pub const K_TECH: &str = "aa.tech";
/// 参数行的键前缀（后面接参数短键，如 `aa.param.aa_ssaa`）。
pub const K_PARAM: &str = "aa.param.";

/// 一条参数行的数据（案例侧的 `Param` 折成这一份，**这里不认任何渲染类型**）。
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    /// 短键（`aa_ssaa` / `aa_fxaa` …），回写时拼在 [`K_PARAM`] 后面。
    pub key: String,
    pub label: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    /// 右端读数文字（`2×` / `开` / `不可用`）。
    pub text: String,
    /// 只读行（本档不可用的项）：退回「标签 / 值」两列，不给假滑条。
    pub readonly: bool,
}

/// 一颗单选块：键、显示名、是否选中。
pub type Item = (String, String, bool);

/// 拼出「抗锯齿」一组。
///
/// 顺序钉死：档位一排 → 算法一排 → 参数行 → 说明。改顺序 = 改所有案例的面板，别在案例里改。
///
/// 组头叫「档位与算法」而不是「抗锯齿」：窗口标题已经是「抗锯齿」，组头再叫一遍，
/// 同一屏上就出现两个同名标签，读起来像两扇窗（「标题只回答这是哪个系统」）。
pub fn section(levels: &[Item], techs: &[Item], params: &[Param], note: Option<&str>) -> Section {
    let mut section = Section::new("档位与算法");
    if !levels.is_empty() {
        section = section.row(choices(K_LEVEL, levels, 3));
    }
    if !techs.is_empty() {
        section = section.row(choices(K_TECH, techs, 3));
    }
    for p in params {
        section = section.row(param_row(p));
    }
    // 不可用项的原因写在组里（面板上说明，别只留在文档里）。
    if let Some(note) = note.filter(|n| !n.is_empty()) {
        section = section.row(Row::Note(note.to_owned()));
    }
    section
}

/// 一排单选块：**整排共用一个键**（`aa.level` / `aa.tech`），选中由后端按 `Pick.index` 回传。
///
/// 为什么不用「一颗一键」：这套面板的 `Pick` 已经带 `index`，整排一键就够定位，
/// 一颗一键会让 `apply` 还得反解键名——多一层字符串解析，多一处出错的地方。
fn choices(row_key: &str, items: &[Item], cols: usize) -> Row {
    let items: Vec<Choice> = items
        .iter()
        .map(|(k, name, on)| Choice::new(format!("{row_key}.{k}"), name.clone(), *on))
        .collect();
    Row::Choices {
        key: row_key.to_owned(),
        items,
        cols,
    }
}

/// 一条参数行：只读用两列，可写用滑条。
fn param_row(p: &Param) -> Row {
    if p.readonly {
        return Row::kv(p.label.clone(), p.text.clone());
    }
    Row::slider(
        format!("{K_PARAM}{}", p.key),
        p.label.clone(),
        p.value,
        p.min,
        p.max,
        p.text.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(k: &str, n: &str, on: bool) -> Item {
        (k.to_owned(), n.to_owned(), on)
    }

    /// 一组四段：档位排 → 算法排 → 参数行 → 说明。
    #[test]
    fn section_keeps_the_fixed_order() {
        let s = section(
            &[item("off", "关闭", false), item("medium", "中", true)],
            &[item("auto", "自动", true), item("ssaa", "SSAA 超采样", false)],
            &[
                Param {
                    key: "aa_ssaa".into(),
                    label: "超采样倍率".into(),
                    value: 2.0,
                    min: 1.0,
                    max: 4.0,
                    text: "2×".into(),
                    readonly: false,
                },
                Param {
                    key: "aa_samples".into(),
                    label: "多重采样".into(),
                    value: 1.0,
                    min: 1.0,
                    max: 8.0,
                    text: "单采样".into(),
                    readonly: true,
                },
            ],
            Some("时域累积不可用：无线性历史"),
        );
        assert_eq!(s.title, "档位与算法", "组头不与窗口标题重名");
        assert_eq!(s.rows.len(), 5, "两排 + 两参 + 一条说明");
        assert!(matches!(s.rows[0], Row::Choices { cols: 3, .. }));
        assert!(matches!(s.rows[2], Row::Slider { .. }));
        assert!(matches!(s.rows[3], Row::Kv { .. }), "只读项不给滑条");
        assert!(matches!(s.rows[4], Row::Note(_)));
    }

    /// 两排各自一个整排键；每颗的键只是「整排键 + 短键」（给日志与 grep 用）。
    #[test]
    fn both_rows_use_one_key_and_items_carry_a_readable_key() {
        let s = section(
            &[item("low", "低", true)],
            &[item("auto", "自动", true), item("fxaa", "FXAA 屏幕空间", false)],
            &[],
            None,
        );
        let Row::Choices { key, items, .. } = &s.rows[0] else {
            panic!("第一排必须是单选块");
        };
        assert_eq!(key, K_LEVEL);
        assert_eq!(items[0].key, "aa.level.low");
        let Row::Choices { key, items, .. } = &s.rows[1] else {
            panic!("第二排必须是算法单选块");
        };
        assert_eq!(key, K_TECH, "整排一个键，选中靠 index");
        assert_eq!(items[0].key, "aa.tech.auto");
        assert_eq!(items[1].key, "aa.tech.fxaa");
        assert!(!items[1].selected);
    }

    /// 没有说明就不占版面。
    #[test]
    fn empty_note_takes_no_room() {
        let s = section(&[], &[], &[], None);
        assert_eq!(s.rows.len(), 0);
    }
}
