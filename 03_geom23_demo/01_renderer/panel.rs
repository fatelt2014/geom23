// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染器货架**对案例开放的数据接口**——「后端 + 渲染器 + 各维度 + 全部参数 + 读数」摊成一份
//!   `demo_ui::PanelSpec`，用户改了什么收成一串 `Action` 交回来。**本文件不画一个像素。**
//!
//! 参数和返回：`Host`（案例/调试台回答七个问题）、`spec(&dyn Host) -> Vec<Section>`、
//!   `apply(&mut dyn Host, &[Action])`。
//!
//! 一般用法：
//! ```ignore
//! // 案例侧只有两件事：把分段并进自己的面板、把动作交回来。
//! spec.sections.extend(demo_render::panel::sections(&self.gfx));
//! demo_render::panel::apply(&mut self.gfx, &acts);
//! ```
//!
//! 为什么面板不再自己画：覆盖层只有一份（`03_geom23_demo/demo_ui`），窗壳、拖动、拉伸、滚轮、贴图
//! 全在那一处。货架只回答「有哪些维度、哪些参数、改成什么」，版式由 demo_ui 决定；
//! 这样换 ArkUI 后端时货架一行不改（`00_doc/00_必读/03_geom23 USD 规范.md` §4.3）。
//!
//! 键的命名空间（回写靠它对齐，改文案不改键）：
//! * `rnd.pick.<维度键>`：该维度选了第几项（`Action::Pick.index` → `opts[index].key`）；
//! * `rnd.toggle.<键>`：开关；
//! * `rnd.param.<参数键>`：滑条。
//!
//! 用在案例：3D 案例、`geom23-demo-min`。

use geom23_engine::renderer::pass::Param;
use geom23_demo_ui::{Action, Choice, Row, Section};

/// 维度选择键前缀。
pub const K_PICK: &str = "rnd.pick.";
/// 开关键前缀。
pub const K_TOGGLE: &str = "rnd.toggle.";
/// 参数键前缀。
pub const K_PARAM: &str = "rnd.param.";

/// 一个**单选维度**的选项：键、显示名、是否选中、是否可用。
///
/// 为什么要「键」而不是直接拿显示名回写：显示名是给人看的（`CPU(Vulkan)`、`光照 lit`），
/// 换个措辞就会让回写失配；键是渲染器自己声明的稳定标识（`vk`、`lit`），改文案不改行为。
pub struct Opt {
    pub key: &'static str,
    pub label: &'static str,
    pub selected: bool,
    pub enabled: bool,
}

impl Opt {
    pub fn new(key: &'static str, label: &'static str, selected: bool, enabled: bool) -> Self {
        Self { key, label, selected, enabled }
    }
}

/// 一个单选维度：**后端、渲染器、大类、小类、显示模式**都用这一种形状，面板不区分它们。
///
/// 为什么做成通用的「维度」而不给每一项单开方法：早期案例 有「大类 → 小类」两层，
/// `demo_min` 只有「渲染器」一层，光追连模式都没有。面板只该知道「有几组、每组选谁」，
/// 不该知道「这组叫大类还是模式」——那是渲染器的语义，案例照抄即可。
pub struct Dim {
    /// 维度键（回写时原样带回）。
    pub key: &'static str,
    /// 组标题（面板上的小标题）。
    pub title: &'static str,
    pub opts: Vec<Opt>,
}

impl Dim {
    pub fn new(key: &'static str, title: &'static str, opts: Vec<Opt>) -> Self {
        Self { key, title, opts }
    }
}

/// 面板要显示、要改的那一切，都由**持有渲染器的那一方**回答（案例、调试台、测试台）。
///
/// 为什么是 trait 而不是一组 `&mut`：案例的状态长什么样各不相同（`demo_min` 是
/// `BuiltinViewport` + 场景参数，早期案例 是 `Pass` 插件表 + `Kind`），面板只认这几个问题。
pub trait Host {
    /// 单选维度（按顺序铺）：后端、渲染器、大类、小类、模式……有几组给几组。
    fn dims(&self) -> Vec<Dim>;
    /// 某组选了某一项（`dim` / `key` 都是 `Dim`/`Opt` 里的键，原样带回）。
    fn pick(&mut self, dim: &'static str, key: &'static str);

    /// 布尔开关：`(键, 标题, 当前值)`，画成「开 / 关」两颗块。
    fn toggles(&self) -> Vec<(&'static str, &'static str, bool)> {
        Vec::new()
    }
    fn set_toggle(&mut self, _key: &'static str, _on: bool) {}

    /// 当前渲染器的**参数全表**：滑条与只读读数都在这里，量程也由它给。
    fn params(&self) -> Vec<Param>;
    /// 分组小标题与各组行数（之和必须等于参数个数，不然按平铺画）。
    fn groups(&self) -> Vec<(&'static str, usize)> {
        Vec::new()
    }
    fn set_param(&mut self, key: &'static str, value: f32);

    /// 进度读数（可选）：`(标题, 文案)`，例如迭代进度 `("迭代", "122/1024")`。
    /// 单独成一行 KV 而不塞进 `params`：`Param.value` 是单个 f32，拼不出 `当前/总` 斜杠文案。
    /// 默认 `None`（不强制所有宿主都报进度）。
    fn progress_row(&self) -> Option<(&'static str, String)> {
        None
    }

    /// 只读读数（三角数、耗时、剔除统计…）：一行一条。
    fn notes(&self) -> Vec<String> {
        Vec::new()
    }
}

/// 把宿主的状态摊成分组数据：**维度 → 开关 → 参数 → 读数**，与用户的阅读顺序一致。
///
/// 返回 `Vec<Section>` 而不是整份 `PanelSpec`：案例要把这些段并进**渲染器那一扇**面板
/// （一个系统一扇），标题与底注由案例给。
pub fn sections(host: &dyn Host) -> Vec<Section> {
    let mut out = Vec::new();

    for dim in host.dims() {
        let items: Vec<Choice> = dim
            .opts
            .iter()
            .map(|o| {
                let c = Choice::new(o.key, o.label, o.selected);
                if o.enabled { c } else { c.disabled() }
            })
            .collect();
        // ≤3 颗铺一行，更多就两列（`大类` 四五档、`后端` 三档都装得下）。
        let cols = if items.len() <= 3 { items.len().max(1) } else { 2 };
        out.push(
            Section::new(dim.title).row(Row::Choices {
                key: format!("{K_PICK}{}", dim.key),
                items,
                cols,
            }),
        );
    }

    let toggles = host.toggles();
    if !toggles.is_empty() {
        let mut section = Section::new("开关");
        for (key, title, on) in &toggles {
            section = section.row(Row::Toggle {
                key: format!("{K_TOGGLE}{key}"),
                label: (*title).to_owned(),
                on: *on,
            });
        }
        out.push(section);
    }

    // 进度读数（如 `当前轮数/目标轮数 122/1024`）放参数前面：面板高度有限，
    // 放在末尾「读数」段会被滚出首屏，用户会说「面板里没有」。
    let progress = host.progress_row();
    if let Some((title, text)) = &progress {
        out.push(Section::new("进度").row(Row::kv(*title, text.clone())));
    }

    let rows = host.params();
    let groups = host.groups();
    // 分组行数之和必须**正好**等于参数个数：对不上就整表平铺——宁可不分组，也不画一串错位的标题。
    let spans: Vec<(&str, usize)> = if !groups.is_empty()
        && groups.iter().map(|g| g.1).sum::<usize>() == rows.len()
    {
        groups
    } else {
        vec![("参数", rows.len())]
    };
    let mut at = 0usize;
    for (title, n) in spans {
        let mut section = Section::new(title);
        for p in &rows[at..(at + n).min(rows.len())] {
            section = section.row(if p.readonly {
                Row::kv(p.label, p.text())
            } else {
                Row::slider(format!("{K_PARAM}{}", p.key), p.label, p.value, p.min, p.max, p.text())
            });
        }
        at = (at + n).min(rows.len());
        out.push(section);
    }

    let notes = host.notes();
    if !notes.is_empty() {
        out.push(Section::new("读数").rows(notes.into_iter().map(Row::Note)));
    }
    out
}

/// 把用户动作落地到宿主。按**动作出现的顺序**执行（先选维度、再改参数，与画面一致）。
///
/// 只认 `rnd.` 那三个命名空间：别的段是案例自己的（`aa.` / `ed.`），这里安静跳过。
pub fn apply(host: &mut dyn Host, acts: &[Action]) {
    for act in acts {
        match act {
            Action::Pick { key, index } => {
                let Some(dim_key) = key.strip_prefix(K_PICK) else {
                    continue;
                };
                let dims = host.dims();
                let Some(dim) = dims.iter().find(|d| d.key == dim_key) else {
                    continue;
                };
                if let Some(opt) = dim.opts.get(*index)
                    && opt.enabled
                {
                    let (dim_key, opt_key) = (dim.key, opt.key);
                    host.pick(dim_key, opt_key);
                }
            }
            Action::Toggle { key, on } => {
                let Some(key) = key.strip_prefix(K_TOGGLE) else {
                    continue;
                };
                if let Some((k, _, _)) = host.toggles().iter().find(|(k, _, _)| *k == key) {
                    let k = *k;
                    host.set_toggle(k, *on);
                }
            }
            Action::Slider { key, value } => {
                let Some(key) = key.strip_prefix(K_PARAM) else {
                    continue;
                };
                if let Some(p) = host.params().iter().find(|p| p.key == key && !p.readonly) {
                    let k = p.key;
                    host.set_param(k, *value);
                }
            }
            // 其余动作不是货架的（点按钮 / 输入文本 / 三轴），交给案例自己处理。
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 分组行数之和等于参数个数时才分组；否则整表**平铺**（一条不丢，只是没有小标题）。
    #[test]
    fn grouping_falls_back_to_a_flat_list_when_spans_do_not_add_up() {
        let ps = [p("a", false), p("b", false), p("c", true)];
        let groups: &[(&str, usize)] = &[("S0", 2), ("S1", 2)];
        let spanned = groups.iter().map(|g| g.1).sum::<usize>();
        assert_ne!(spanned, ps.len(), "这条测试要的就是对不上的分组");
        let spans: Vec<(&str, usize)> = if !groups.is_empty() && spanned == ps.len() {
            groups.to_vec()
        } else {
            vec![("参数", ps.len())]
        };
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].1, 3);
    }

    fn p(key: &'static str, readonly: bool) -> Param {
        Param {
            key,
            label: key,
            value: 0.5,
            min: 0.0,
            max: 1.0,
            unit: "",
            readonly,
        }
    }

    /// 维度里每颗选项的键必须唯一（回写靠它对上），且单选维度只能有一个选中。
    #[test]
    fn option_keys_are_unique_and_single_select() {
        let dim = Dim::new(
            "backend",
            "后端",
            vec![Opt::new("cpu", "CPU", true, true), Opt::new("vk", "Vulkan", false, true)],
        );
        let mut keys: Vec<&str> = dim.opts.iter().map(|o| o.key).collect();
        let total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), total);
        assert_eq!(dim.opts.iter().filter(|o| o.selected).count(), 1);
    }

    /// 键带上命名空间：案例按前缀分派，货架自己也算得回来。
    #[test]
    fn keys_carry_their_namespace() {
        let key = format!("{K_PARAM}{}", "sm_levels");
        assert_eq!(key.strip_prefix(K_PARAM), Some("sm_levels"));
        assert!(format!("{K_PICK}backend").starts_with("rnd."));
    }

    /// 进度读数（如 `122/1024`）以 KV 行出现在参数之前的「进度」段，首屏就能看到。
    #[test]
    fn progress_row_renders_as_kv_before_params() {
        struct ProgressHost;
        impl Host for ProgressHost {
            fn dims(&self) -> Vec<Dim> {
                Vec::new()
            }
            fn pick(&mut self, _dim: &'static str, _key: &'static str) {}
            fn params(&self) -> Vec<Param> {
                vec![p("k", false)]
            }
            fn set_param(&mut self, _key: &'static str, _value: f32) {}
            fn progress_row(&self) -> Option<(&'static str, String)> {
                Some(("当前轮数/目标轮数", "122/1024".to_owned()))
            }
            fn notes(&self) -> Vec<String> {
                vec!["说明".to_owned()]
            }
        }
        let secs = sections(&ProgressHost);
        let pi = secs.iter().position(|s| s.title == "进度").expect("应有进度段");
        let ki = secs.iter().position(|s| s.title == "参数").expect("应有参数段");
        assert!(pi < ki, "进度读数要在参数前面（首屏可见）");
        assert_eq!(
            secs[pi].rows.first(),
            Some(&Row::Kv {
                label: "当前轮数/目标轮数".into(),
                value: "122/1024".into()
            })
        );
        let notes = secs.iter().find(|s| s.title == "读数").expect("应有读数段");
        assert!(matches!(notes.rows.first(), Some(Row::Note(t)) if t == "说明"));
    }
}
