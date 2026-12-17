// USD 符合性待核：未过契约 §21 三闸
//! 是什么：覆盖层的**纯数据模型**——案例说「我的面板有哪些行、每行是什么」，控件怎么画不在这里。
//! 参数和返回：`PanelSpec`（标题 + 分组 + 底注）、`Section`、`Row`（一行一种控件）、`Action`（用户做了什么）。
//! 一般用法：案例每帧攒一份 `PanelSpec` 交给 `draw_panels`（`Slot { panel, spec, actions }`），
//!   `Overlay::run` 画完把用户动作按扇装进各自的 `Vec<Action>` 还给案例。两步之间案例不持有任何 UI 句柄。
//! 用在案例：`03_geom23_demo` 下全部带窗口的案例（早期案例 / demo_editmod / demo_min / demo_light）。
//!
//! **为什么是数据而不是 `&mut Root`**：`Root` 是 egui 隔离层，鸿蒙侧要换成 ArkUI。案例一旦直接拿 `Root`
//! 画控件，换后端就得改每个案例；只交数据的话，换后端只改 `demo_ui` 的一个模块（`backend/`）。
//! 这里**不依赖** `geom23_ui`，也不出现任何 egui 类型。

/// 一块矩形 `(x, y, 宽, 高)`，单位 pt（逻辑点）。
pub type Rect = [f32; 4];

/// 一行纯文字 + 浓度（读数卡 / HUD 用）。
///
/// 只有两档，和 `Root::hud_card` 的字浓度一一对应：
/// - **正文**（[`Line::strong`]，默认）：白 70%，一行一条读数；
/// - **提示**（[`Line::weak`]）：白 40%，按键说明、单位注释这类「不是读数」的行。
///
/// 为什么浓度是 bool 而不是颜色：颜色只许出现在后端（`Theme` / 原语），
/// 这里只描述「这是不是一条读数」，换皮肤时后端一处改、所有行跟着变。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// 这一行的字（一行读完，超宽由后端截断）。
    pub text: String,
    /// `true` = 提示行（白 40%），`false` = 正文读数（白 70%）。
    pub weak: bool,
}

impl Line {
    /// 正文读数行（白 70%）。
    pub fn strong(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            weak: false,
        }
    }

    /// 提示行（白 40%）：按键说明、单位注释这类不是读数的行。
    pub fn weak(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            weak: true,
        }
    }
}

/// 一扇面板的全部内容：标题、若干分组、底部只读注脚。
///
/// **一份 `PanelSpec` = 一扇窗**，不是「一个案例的全部 UI」：渲染器 / 灯光系统 / 场景 / 性能参数
/// 各有自己的一份（「一个系统一扇」），几份由 `draw_panels(&mut [Slot; N])` 一次画完。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelSpec {
    /// 窗口标题栏上的字。
    pub title: String,
    /// 自上而下的分组。空组由后端决定画不画（默认跳过）。
    pub sections: Vec<Section>,
    /// 分隔线之后的只读行（谁在画、键位、几何读数）。
    pub footer: Vec<String>,
}

impl PanelSpec {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            sections: Vec::new(),
            footer: Vec::new(),
        }
    }

    /// 追加一个分组（链式）。
    pub fn section(mut self, title: impl Into<String>, rows: Vec<Row>) -> Self {
        self.sections.push(Section {
            title: title.into(),
            rows,
        });
        self
    }

    /// 追加一个已经建好的分组（拼装多来源数据时用：渲染器的、编辑器的各来一段）。
    pub fn push(mut self, section: Section) -> Self {
        self.sections.push(section);
        self
    }

    /// 追加底注（链式）。
    pub fn footer(mut self, lines: Vec<String>) -> Self {
        self.footer = lines;
        self
    }

    /// 展开成纯文字行（读数卡 / 终端 / 日志用）：组标题一行，`Kv` 拼成「标签　值」。
    ///
    /// 浓度：组标题与读数走正文（白 70%），只有 `Note` 和底注走提示档（白 40%）——
    /// 那两处本来就是「不是读数」的说明文字，画成同样白会和数据抢眼。
    ///
    /// 为什么放在这里而不是案例里：行怎么写只有一处，换呈现（窗口 → HUD → 终端）读同一份，
    /// 案例照旧只交数据。按钮 / 分隔线不出行——读数卡是只读的，画不出可按的东西。
    pub fn lines(&self) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        if !self.title.is_empty() {
            out.push(Line::strong(self.title.clone()));
        }
        for section in &self.sections {
            if !section.title.is_empty() {
                out.push(Line::strong(section.title.clone()));
            }
            for row in &section.rows {
                match row {
                    Row::Title(t) | Row::Header(t) | Row::Line(t) => {
                        out.push(Line::strong(t.clone()));
                    }
                    Row::Note(t) => out.push(Line::weak(t.clone())),
                    Row::Kv { label, value } => out.push(Line::strong(format!("{label}　{value}"))),
                    Row::Slider { label, text, .. } => {
                        out.push(Line::strong(format!("{label}　{text}")))
                    }
                    Row::Toggle { label, on, .. } => out.push(Line::strong(format!(
                        "{label}　{}",
                        if *on { "开" } else { "关" }
                    ))),
                    Row::Color { label, hex, .. } => {
                        out.push(Line::strong(format!("{label}　{hex}")))
                    }
                    Row::TextField { label, text, .. } => {
                        out.push(Line::strong(format!("{label}　{text}")))
                    }
                    Row::Axis3 { label, values, .. } => out.push(Line::strong(format!(
                        "{label}　{} / {} / {}",
                        values[0], values[1], values[2]
                    ))),
                    // 单选组：只留选中的那几个（读数卡不可点，候选列出来是噪音）。
                    Row::Choices { items, .. } => {
                        let picked: Vec<&str> = items
                            .iter()
                            .filter(|c| c.selected)
                            .map(|c| c.label.as_str())
                            .collect();
                        if !picked.is_empty() {
                            out.push(Line::strong(picked.join(" / ")));
                        }
                    }
                    // 下拉框：只留当前那项（候选藏在展开层里，读数卡上摊开就是噪音）。
                    Row::Select {
                        label,
                        current,
                        items,
                        ..
                    } => {
                        let picked = items
                            .iter()
                            .find(|c| c.selected)
                            .map(|c| c.label.clone())
                            .unwrap_or_else(|| current.clone());
                        out.push(Line::strong(format!("{label}　{picked}")));
                    }
                    Row::Button { .. } | Row::WideButton { .. } | Row::ButtonGrid { .. } | Row::Divider => {}
                }
            }
        }
        out.extend(self.footer.iter().cloned().map(Line::weak));
        out
    }
}

/// 一个分组：小标题 + 若干行。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}

impl Section {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            rows: Vec::new(),
        }
    }

    /// 追加一行（链式）。
    pub fn row(mut self, row: Row) -> Self {
        self.rows.push(row);
        self
    }

    /// 批量追加（链式）。
    pub fn rows(mut self, rows: impl IntoIterator<Item = Row>) -> Self {
        self.rows.extend(rows);
        self
    }
}

/// 一个单选项：回写键、显示名、是否选中、是否可用。
///
/// `key` 是回写用的稳定标识（`"vk"` / `"lit"`），`label` 是给人看的（`Vulkan` / `光照`）；
/// 改文案不改键，回写才不会失配。
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub key: String,
    pub label: String,
    pub selected: bool,
    pub enabled: bool,
}

impl Choice {
    pub fn new(key: impl Into<String>, label: impl Into<String>, selected: bool) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            selected,
            enabled: true,
        }
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

/// 一行。**每种控件一个变体**，后端按变体挑原语；案例不许自造「坐标 / 颜色 / 行高」。
///
/// 键一律是 `String`：列表项的数量与下标随场景变（对象列表、灯列表），`&'static str` 装不下。
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// 组内大字标题（如「属性」）。
    Title(String),
    /// 组内小标题（如「锥体」）。
    Header(String),
    /// 普通一行白字（左对齐）：只读的信息行，如「球 5 / 6 · 灯 2    点视口选物体」。
    Line(String),
    /// 次要色说明文字（可折成多行由后端按宽度裁）。
    Note(String),
    /// 左标签 / 右值两列只读。
    Kv {
        label: String,
        value: String,
    },
    /// 一组单选块（模式 / 后端 / 元素类型 / 对象列表）。`cols` = 每行几颗，1 即竖排列表。
    Choices {
        key: String,
        items: Vec<Choice>,
        cols: usize,
    },
    /// 一颗**下拉框**：一行只占一颗，展开后才看到全部候选项。
    ///
    /// 与 [`Row::Choices`] 的分工：那颗把候选项**全摊在面板上**（常驻可见、点一下即中），
    /// 候选项多起来面板就撑爆了；这颗**收起时只占一行**，展开才列出候选（渲染器切换、
    /// 文件选择这类「候选多、只关心当前那个」的场景用）。
    ///
    /// `current` 是收起时显示的文本（案例自己格式化）；`items` 里 `selected` 那颗是当前项。
    /// 选中回写 [`Action::Pick`]（与 `Choices` 同一条路，案例落地时不用分两套）。
    Select {
        key: String,
        label: String,
        current: String,
        items: Vec<Choice>,
    },
    /// 「标签 / 轨道 / 数值」滑条行。`text` 是案例格式化好的读数（`8m` / `45°` / `开`）。
    Slider {
        key: String,
        label: String,
        value: f32,
        min: f32,
        max: f32,
        text: String,
    },
    /// 开关行：画成「开 / 关」两颗块。
    Toggle {
        key: String,
        label: String,
        on: bool,
    },
    /// 单颗按钮（「＋ 新建立方体」「删除这盏」）。
    Button {
        key: String,
        label: String,
        active: bool,
    },
    /// **多列按钮网格**：每颗各是一个独立动作（不是单选组），点了回 [`Action::Click`]。
    ///
    /// 与 [`Row::Button`] 的分工：那颗一行一颗、吃掉整条内容宽；这颗是「同一类动作并排摆」
    /// ——导入导出的八颗（2 列 × 4 行）、成对的「导出 / 导入」这类，设计稿给的就是网格。
    /// 与 [`Row::Choices`] 的区别在**语义**：`Choices` 是一组里挑一个（`selected` 表示当前态），
    /// 这颗是每颗都不相干、点哪颗执行哪个动作（`key` 逐颗不同，`Action::Click` 逐颗回）。
    ///
    /// `gap` = `[横向, 纵向]`（pt）：设计稿的网格两个方向不等距（横 14.5、纵 6），
    /// 只给一个数就得二选一，总有一个方向对不上。
    ButtonGrid {
        cols: usize,
        items: Vec<Choice>,
        gap: [f32; 2],
    },
    /// 右对齐的一颗宽按钮（「重置」）。
    WideButton {
        key: String,
        label: String,
        width: f32,
    },
    /// 色块 + 色值，点一下换下一色。
    Color {
        key: String,
        label: String,
        hex: String,
    },
    /// 单行输入框（改名 / 色值）。`hint` 非空时以次要色显示在下方（校验失败的原因）。
    TextField {
        key: String,
        label: String,
        text: String,
        hint: Option<String>,
    },
    /// 三轴组：一个标签 + 三个窄框 + 重置（`位置 X/Y/Z`）。
    Axis3 {
        key: String,
        label: String,
        values: [String; 3],
    },
    /// 分隔线。
    Divider,
}

impl Row {
    pub fn kv(label: impl Into<String>, value: impl Into<String>) -> Self {
        Row::Kv {
            label: label.into(),
            value: value.into(),
        }
    }

    pub fn note(text: impl Into<String>) -> Self {
        Row::Note(text.into())
    }

    pub fn header(text: impl Into<String>) -> Self {
        Row::Header(text.into())
    }

    pub fn slider(
        key: impl Into<String>,
        label: impl Into<String>,
        value: f32,
        min: f32,
        max: f32,
        text: impl Into<String>,
    ) -> Self {
        Row::Slider {
            key: key.into(),
            label: label.into(),
            value,
            min,
            max,
            text: text.into(),
        }
    }

    pub fn button(key: impl Into<String>, label: impl Into<String>, active: bool) -> Self {
        Row::Button {
            key: key.into(),
            label: label.into(),
            active,
        }
    }

    /// 一颗多列按钮网格（见 [`Row::ButtonGrid`]）：`cols` 列、`gap = [横, 纵]`、逐颗一个 `Choice`。
    ///
    /// 每颗的 `key` 必须各不相同——点了回来的是 [`Action::Click`]，案例按 `key` 分辨是谁。
    pub fn button_grid(
        cols: usize,
        gap: [f32; 2],
        items: impl IntoIterator<Item = Choice>,
    ) -> Self {
        Row::ButtonGrid {
            cols: cols.max(1),
            items: items.into_iter().collect(),
            gap,
        }
    }

    /// 一颗下拉框（见 [`Row::Select`]）。
    pub fn select(
        key: impl Into<String>,
        label: impl Into<String>,
        current: impl Into<String>,
        items: Vec<Choice>,
    ) -> Self {
        Row::Select {
            key: key.into(),
            label: label.into(),
            current: current.into(),
            items,
        }
    }

    /// 一个单行输入框（见 [`Row::TextField`]）。
    pub fn text_field(
        key: impl Into<String>,
        label: impl Into<String>,
        text: impl Into<String>,
        hint: Option<String>,
    ) -> Self {
        Row::TextField {
            key: key.into(),
            label: label.into(),
            text: text.into(),
            hint,
        }
    }
}

/// 用户在这一帧对面板做了什么。后端只**收集**，案例在 `apply` 里按顺序落地。
///
/// 为什么不在控件里直接写回：画控件时借的是案例的只读引用（`spec()`），写回要 `&mut`；
/// 先收集再落地，两步之间没有双重借用，ArkUI 后端也是同一条路。
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// `Choices` 组 `key` 选了第 `index` 项。
    Pick {
        key: String,
        index: usize,
    },
    /// `key` 这条滑条被拖到 `value`。
    Slider {
        key: String,
        value: f32,
    },
    /// `key` 这个开关被设为 `on`。
    Toggle {
        key: String,
        on: bool,
    },
    /// `key` 这颗按钮 / 色块 / 三轴的「重置」被点。
    Click {
        key: String,
    },
    /// 三轴组 `key` 的第 `axis` 个框被点（0..3）。
    Axis {
        key: String,
        axis: usize,
    },
    /// `key` 这个输入框的文本变成 `text`。
    Text {
        key: String,
        text: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一扇面板只有一份数据：分组与底注按追加顺序排，不自己排序。
    #[test]
    fn spec_keeps_sections_and_footer_in_insertion_order() {
        let spec = PanelSpec::new("案例")
            .section("模式", vec![Row::button("object", "物体模式", true)])
            .section("对象", vec![Row::kv("球", "5")])
            .footer(vec!["G 切档".to_owned()]);
        assert_eq!(spec.title, "案例");
        assert_eq!(spec.sections.len(), 2);
        assert_eq!(spec.sections[0].title, "模式");
        assert_eq!(spec.footer, vec!["G 切档".to_owned()]);
    }

    /// 动作是纯数据：同一条动作两次构造相等，案例可以按 `==` 过滤。
    #[test]
    fn actions_compare_by_value() {
        let a = Action::Slider { key: "r".into(), value: 0.5 };
        let b = a.clone();
        assert_eq!(a, b);
        assert_ne!(a, Action::Click { key: "r".into() });
    }

    /// 下拉框的候选在数据里就是「当前项 + 全部候选」：收起时只显示当前项。
    ///
    /// 读数卡（`lines()`）里下拉框摊开候选就是噪音——它只留当前那项，
    /// 候选清单交给真正能点的面板去显示。
    #[test]
    fn a_select_shows_only_the_current_item_in_read_only_lines() {
        let spec = PanelSpec::new("切换").section(
            "渲染器",
            vec![Row::select(
                "rnd.pick",
                "渲染器",
                "光栅化",
                vec![
                    Choice::new("raster", "光栅化", true),
                    Choice::new("rt", "光线追踪", false),
                ],
            )],
        );
        let lines = spec.lines();
        let text = lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" | ");
        assert!(text.contains("渲染器　光栅化"), "只显示当前项：{text}");
        assert!(!text.contains("光线追踪"), "候选不该在只读行里摊开：{text}");
    }

    /// 候选全被禁用的下拉框仍是合法数据（案例先摆好、后端再画）。
    #[test]
    fn a_select_accepts_disabled_choices() {
        let row = Row::select(
            "file",
            "文件",
            "（无）",
            vec![Choice::new("a", "a.usda", false).disabled()],
        );
        let Row::Select { items, .. } = &row else {
            panic!("必须是 Select 变体");
        };
        assert_eq!(items.len(), 1);
        assert!(!items[0].enabled);
    }
}
