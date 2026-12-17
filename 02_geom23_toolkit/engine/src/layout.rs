// USD 符合性待核：未过契约 §21 三闸
//! 是什么：排版纯函数：居中、文本带、页边距、单元格矩阵。
//! 参数和返回：centered_x、PageMetrics、PageSpec、TextBand、CellMatrix 等纯计算。
//! 一般用法：算完再画，不持状态。
//! 用在案例：3D 案例 的标题居中与面板位置

use geom23_platform::dpi;

/// 二分迭代次数。10 次把 `max_px / min_px` 的区间收到 0.1% 以内，
/// 对字号来说远超肉眼可辨精度，再多只是浪费 `measure` 调用。
pub const FIT_ITERATIONS: u32 = 10;

/// 二分出「宽度不超过 `max_width` 物理像素的最大字号（物理像素）」。
///
/// - `measure`：量文字在给定 pt 字号下占的宽高，只量不画
///   （`Frame::measure` / `Canvas::measure` 都符合这个签名）。
/// - `max_width`：可用横向空间，物理像素；`<= 0` 或非有限值时返回 `None`。
/// - `max_px` / `min_px`：字号上下限，物理像素；两者写反了也能工作（内部会归一）。
/// - 返回 `None` 表示连 `min_px` 都装不下——调用方据此整行不画。
///
/// 引擎开发工程师：这是「字号自适应」的唯一实现。任何地方要按宽度收字号，
/// 都调这里（或 `Frame::fit_text`），不要在调用方乘一个经验系数估字宽。
/// 用法：
/// ```text
/// let px = fit_text_px(|t, pt| frame.measure(t, pt), "hello, world", 600.0, 96.0, 9.0, 96);
/// match px { Some(px) => draw(px), None => {} }   // None 就整行不画
/// ```
///
/// 性能：最坏 [`FIT_ITERATIONS`] + 2 次 `measure`；每帧每行算一次没有压力，
/// 但**不要**放进「每个字符算一次」的循环里。
pub fn fit_text_px<M>(
    mut measure: M,
    text: &str,
    max_width: f32,
    max_px: f32,
    min_px: f32,
    dpi: u32,
) -> Option<f32>
where
    M: FnMut(&str, f32) -> (f32, f32),
{
    // `dpi` 参数只为兼容签名保留：`Frame::measure` 现在收**逻辑点 pt**、也返回 pt，
    // 字号二分全程在同一单位里跑，不再需要「像素 → 排版点」这一步。
    // sdk · geom23_platform::dpi::sanitize_dpi(dpi: u32) -> u32｜来源 01_geom23_sdk/platform/src/dpi.rs
    let _dpi = dpi::sanitize_dpi(dpi);
    if !max_width.is_finite() || max_width <= 0.0 {
        return None;
    }

    // 二分变量名沿用 `px`（历史），单位是 pt：与 `measure` 的口径一致。
    let to_pt = |v: f32| v;

    let (mut lo, mut hi) = (min_px.min(max_px), max_px.max(min_px));
    if hi <= 0.0 {
        return None;
    }

    // 上限就装得下：直接给上限，不必二分。
    if measure(text, to_pt(hi)).0 <= max_width {
        return Some(hi);
    }
    // 下限都装不下：没有可选字号。
    if measure(text, to_pt(lo)).0 > max_width {
        return None;
    }

    for _ in 0..FIT_ITERATIONS {
        let mid = 0.5 * (lo + hi);
        if measure(text, to_pt(mid)).0 <= max_width {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(lo)
}

// ---------------------------------------------------------------------------
// 页面几何：边距、面板盒、标题带、居中
//
// 这些数字以前散落在案例里（`margin = 20.0`、`+ 12.0`、`h - 40.0`、
// `(w - tw) / 2.0` 的 `max(margin)`），每个案例各写一份，改一处忘一处。
// 这里只做**纯函数 + 小结构**：不持有窗口、不碰事件、不进每帧状态。
//
// 单位口径（混用是这类代码最常见的错）：
// - 本模块**全部是 pt（逻辑点）**：`PageSpec`、`PageMetrics`、`PanelBox`、`TextBand`、
//   `fit_text_px` 的输入输出都是 pt，`PageMetrics::new` 不再乘 scale；
// - 唯一的 pt → 像素换算发生在 `Frame` 与画布的交界（`rect` / `text` / `size`）；
// - 所以这里出现任何 `× scale` 都是错的（200% 下会宽一倍）。
//
// 引擎开发工程师：需要「面板 + 居中标题 + 页脚」的案例按 [`PageSpec`] 写 pt 数字，
// `PageMetrics` 原样搬进布局；**不要**在案例里再写 `x * dpi / 96.0` 或 `* scale`。
// 用法见 3D 案例：`let spec = PageSpec::default();` → `PageMetrics::new(scale, &spec)`
// → `PanelBox::new(w, &metrics, lines.len(), line_h)` → `panel.text_y(i, line_h)`。
// ---------------------------------------------------------------------------

/// 页面尺寸的设计稿口径，**逻辑像素**。
///
/// 默认值是「20 边距 + 14 内边距 + 760 面板宽上限 + 12 间距 + 40 页脚预留」，
/// 与 3D 案例 的视觉一致。要换主题只改这里，案例不用动。
///
/// 这是**案例级设计稿常量**，不是 `ui::theme` 的控件 token：不跨控件复用，
/// 也不与 `theme::spacing` 互相引用（边界见模块文档「间距与尺寸常量归谁」）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSpec {
    /// 客户区四周边距。
    pub margin: f32,
    /// 面板内边距（文字到面板边缘）。
    pub pad: f32,
    /// 面板宽度上限；窗口更窄时按可用宽度收缩。
    pub max_panel_width: f32,
    /// 面板下沿到标题带的留白。
    pub gap: f32,
    /// 页脚占用的高度（从客户区底部往上算），标题带不会压到它。
    pub footer_reserve: f32,
    /// 标题字号占客户区高度的比例（再被 [`PageSpec::title_max`] 截顶）。
    ///
    /// 引擎开发工程师：标题是「越大越好看、但不超过一屏高度的 18%」的东西，
    /// 所以是比例而不是定值——窗口拉高时标题跟着长，拉扁时先让位给面板与页脚。
    pub title_ratio: f32,
    /// 标题字号上限，**逻辑像素**（换算后是物理像素；高分屏上不会缩成一点点）。
    pub title_max: f32,
    /// 允许的最小字号，**逻辑像素**。低于它就不画，而不是挤成看不清的一团。
    ///
    /// 引擎开发工程师：这是「逻辑像素」不是物理像素——最小可读字号应当与 DPI 无关，
    /// 200% 缩放下 9 逻辑像素 = 18 物理像素 = 9pt，才是同一个视觉大小。
    pub min_font: f32,
    /// 行高 = 字号 × 这个系数。
    ///
    /// 引擎开发工程师：`1.5` 是「一行字占一格半」的排版惯例；画布只给字高（约 1.2 倍），
    /// 直接拿字高当行距会让三行字糊成一块。要更松/更紧只改这里。
    pub line_factor: f32,
    /// 面板读数行的字号上限，**逻辑像素**（长型号会把字号压小，但不必让它无限大）。
    pub panel_font_max: f32,
}

impl Default for PageSpec {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl PageSpec {
    /// 默认设计稿，可直接当 `const` 用：`const PAGE: PageSpec = PageSpec::DEFAULT;`。
    pub const DEFAULT: Self = Self {
        margin: 20.0,
        pad: 14.0,
        max_panel_width: 760.0,
        gap: 12.0,
        footer_reserve: 40.0,
        title_ratio: 0.18,
        title_max: 52.0,
        min_font: 9.0,
        line_factor: 1.5,
        panel_font_max: 26.0,
    };
}

/// [`PageSpec`] 换算成物理像素后的结果。构造一次，整帧复用。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageMetrics {
    pub margin: f32,
    pub pad: f32,
    pub max_panel_width: f32,
    pub gap: f32,
    pub footer_reserve: f32,
    /// 标题字号占高度的比例（无量纲，不随 DPI 变）。
    pub title_ratio: f32,
    /// 标题字号上限，物理像素。
    pub title_max: f32,
    /// 最小字号，物理像素。
    pub min_font: f32,
    /// 行高系数（无量纲）。
    pub line_factor: f32,
    /// 面板读数行字号上限，物理像素。
    pub panel_font_max: f32,
}

impl PageMetrics {
    /// `scale` 只为兼容既有签名保留，**布局本身全程 pt**。
    ///
    /// 引擎开发工程师：`Frame` 对外只有一个长度单位（pt = 逻辑点），`rect`/`text`/`size`
    /// 都在画布交界处换算，所以这里**不再**把设计值乘成物理像素——乘了就与 `Frame` 的口径差一个 scale，
    /// 200% 屏下面板会宽一倍。`scale` 仍是 1.0 兜底（0 / 负值 / NaN 归一到 1.0），
    /// 留给将来真要按像素说话的场合（比如像素级描边）。
    /// 用法：`let metrics = PageMetrics::new(frame.scale(), &PageSpec::default());`
    pub fn new(scale: f32, spec: &PageSpec) -> Self {
        // sdk · geom23_platform::dpi::sanitize_scale(scale: f32) -> f32
        //   0 / 负值 / NaN 归一到 1.0；这里只做校验，不参与换算
        //   来源 01_geom23_sdk/platform/src/dpi.rs
        let _scale = geom23_platform::dpi::sanitize_scale(scale);
        Self {
            margin: spec.margin,
            pad: spec.pad,
            max_panel_width: spec.max_panel_width,
            gap: spec.gap,
            footer_reserve: spec.footer_reserve,
            title_ratio: spec.title_ratio,
            title_max: spec.title_max,
            min_font: spec.min_font,
            line_factor: spec.line_factor,
            panel_font_max: spec.panel_font_max,
        }
    }

    /// 标题字号上限：`min(客户区高 × title_ratio, title_max)`，物理像素。
    ///
    /// 引擎开发工程师：这两个数以前写在案例里（`.min(h * 0.18)` 与 `logical(52)`），
    /// 换主题要改两处、还容易漏掉其中一个。只在这里算一次。
    /// 用法：`let max_px = metrics.title_max_for(h);`
    pub fn title_max_for(&self, window_h: f32) -> f32 {
        (window_h * self.title_ratio).min(self.title_max).max(1.0)
    }

    /// 页脚字号的默认上限：预留带高的 40%（40 逻辑像素 → 16），物理像素。
    ///
    /// 引擎开发工程师：这个 `0.4` 以前写在案例里（`footer_reserve * 0.4`），
    /// 换个页脚高度就要重新猜一次。页脚是「一行说明文字」，占带高四成时上下各留三成空白，
    /// 视觉上既不顶边也不发虚；想更醒目就改本函数，别在调用方再乘系数。
    /// 用法：`frame.fit_text_or_skip(&text, w, metrics.footer_font_max(), metrics.min_font)`
    pub fn footer_font_max(&self) -> f32 {
        (self.footer_reserve * 0.4).max(self.min_font)
    }

    /// 页脚预留带（客户区底部 `footer_reserve` 高的一条），物理像素。
    ///
    /// 引擎开发工程师：页脚居中以前是案例里手算的一行
    /// `h - reserve + ((reserve - text_h) / 2).max(0.0)`——正是 [`TextBand::center_y`]
    /// 早该提供的东西，而且手算那版在 `text_h > reserve` 时会顶到窗口外。
    /// 用法：`if let Some(y) = metrics.footer_band(h).center_y(text_h) { frame.text(..) }`
    pub fn footer_band(&self, window_h: f32) -> TextBand {
        TextBand::new(window_h - self.footer_reserve, window_h)
    }
}

/// 左上角面板的矩形与文字锚点，**物理像素**。
///
/// 行高由调用方给（通常是字号 × 1.5）：字体度量归画布，布局不猜基线。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelBox {
    /// 面板左上角。
    pub x: f32,
    pub y: f32,
    /// 面板宽高。
    pub width: f32,
    pub height: f32,
    /// 内边距（物理像素）。
    pub pad: f32,
    /// 左侧强调条宽度（物理像素）。
    pub accent_width: f32,
}

impl PanelBox {
    // 下面三个常量是**物理像素**，刻意不经 `PageMetrics` 换算，也不进 [`PageSpec`]。
    //
    // 理由：强调条与缩进是「设备像素级」的细部——细线按 DPI 等比放大，在 192 dpi 上
    // 会从一条线变成一块色块；按物理像素固定，才是「同一条细线」的观感。
    // `MIN_TEXT_WIDTH = 80` 同理，它约束的是「再窄就没法排版」这个设备像素下限。
    //
    // 引擎开发工程师：要改面板视觉就改这里，不要改成 `metrics.xxx * scale`；
    // 这条口径只记在本注释里，别再往别处引。

    /// 常用强调条宽度，物理像素。窄于它就看不出是「一条」而不是「一块」。
    pub const ACCENT_WIDTH: f32 = 4.0;
    /// 强调条与文字之间再让出的距离，物理像素。
    const TEXT_INDENT: f32 = 6.0;
    /// 文字可用宽度的下限，物理像素：再窄就没有排版的意义，字号兜底到 9px。
    const MIN_TEXT_WIDTH: f32 = 80.0;

    /// 按窗口宽度建面板（此时还不知道行高，高度只有内边距）。
    ///
    /// 宽度只取决于窗口与 [`PageMetrics`]，所以**先建盒子量字号、再用
    /// [`PanelBox::with_lines`] 补高度**——这样字号与面板高度不会互相等对方。
    ///
    /// 引擎开发工程师：不要在案例里写死面板高度，也不要用「先假设行高等于字号」
    /// 这类近似——紧凑模式少两行就会留一片空白。两段式构造是刻意的。
    /// 用法：`let panel = PanelBox::new(w, &metrics);`
    pub fn new(window_w: f32, metrics: &PageMetrics) -> Self {
        let width = (window_w - metrics.margin * 2.0)
            .min(metrics.max_panel_width)
            .max(1.0);
        Self {
            x: metrics.margin,
            y: metrics.margin,
            width,
            height: metrics.pad * 2.0,
            pad: metrics.pad,
            accent_width: Self::ACCENT_WIDTH,
        }
    }

    /// 补上内容行：高度按 `pad × 2 + line_h × 行数` 定。
    ///
    /// 引擎开发工程师：`line_h` 用字号 × 1.5（画布给的是字高，行距还得留出来）。
    /// 用法：`let panel = panel.with_lines(lines.len(), line_h);`
    pub fn with_lines(mut self, line_count: usize, line_h: f32) -> Self {
        self.height = self.pad * 2.0 + line_h * line_count as f32;
        self
    }

    /// 文字左边界（已避开强调条与内边距）。
    pub fn text_x(&self) -> f32 {
        self.x + self.pad + Self::TEXT_INDENT
    }

    /// 每行文字可用的宽度，交给 [`fit_text_px`] 反推字号。
    ///
    /// 引擎开发工程师：**不要**在这里再减一遍 `pad`——`text_x` 已经让过一次，
    /// 宽度只减「内边距 ×2 + 强调条 + 缩进」，否则字号会一路偏小。
    pub fn text_width(&self) -> f32 {
        let used = self.pad * 2.0 + self.accent_width + Self::TEXT_INDENT;
        (self.width - used).max(Self::MIN_TEXT_WIDTH)
    }

    /// 第 `index` 行文字的左上角 y。
    pub fn text_y(&self, index: usize, line_h: f32) -> f32 {
        self.y + self.pad + line_h * index as f32
    }

    /// 面板下沿 y（标题带从这里往下排）。
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// 这行字在**最小字号**下还装得下吗？
    ///
    /// 用来回答「面板该不该转紧凑」：以前案例按窗口宽度猜一个阈值
    /// （`COMPACT_BELOW_LOGICAL = 420`），但同一宽度下「8C/16T · i9-14900K」和
    /// 「8C/16T · AMD Ryzen 7 255 w/ Radeon」占的宽度差一倍，猜必然在某一头出错。
    /// 这里直接问字体：最小字号都放不下，才值得砍掉型号与阶段行。
    ///
    /// `measure` 收到的是**物理像素字号**（与 [`fit_text_px`] 的 `min_px` 同口径），
    /// 直接传 `|t, px| frame.measure_px(t, px)`。
    ///
    /// 引擎开发工程师：判据是「最宽那一行 + 最小字号」，不要改成「平均长度」——
    /// 面板是等宽对齐的，一行溢出就是真的溢出。
    /// 用法：`if !panel.fits(&regular_longest, metrics.min_font, |t, px| frame.measure_px(t, px)) { 用紧凑 }`
    pub fn fits<M>(&self, text: &str, min_px: f32, mut measure: M) -> bool
    where
        M: FnMut(&str, f32) -> (f32, f32),
    {
        measure(text, min_px).0 <= self.text_width()
    }

    /// 这一**批**行在最小字号下是否都装得下（等价于对每行调 [`PanelBox::fits`]）。
    ///
    /// 引擎开发工程师：面板是「一列等宽字号的行」，判据必须是**每一行**都装得下。
    /// 别用「字符数最多的那行」代表整块：`GPU … AMD Radeon 780M Grap.. · VRAM 364 MB / 512 MB`
    /// 与 `CPU … 8C/16T · AMD Ryzen 7 255 w/ Radeo..` 字符数相近，宽度能差 8%
    /// （全角中文、`/`、数字各占不同宽），按字符数挑必然漏掉真正最宽的那行，
    /// 表现为「字号算对了，但文字压到面板外面」。
    /// 用法：`if !panel.fits_all(lines.iter().map(|l| l.text.as_str()), metrics.min_font, |t, px| frame.measure_px(t, px)) { 转紧凑 }`
    pub fn fits_all<'t, I, M>(&self, texts: I, min_px: f32, mut measure: M) -> bool
    where
        I: IntoIterator<Item = &'t str>,
        M: FnMut(&str, f32) -> (f32, f32),
    {
        let limit = self.text_width();
        // 一次最小字号测量就把「要不要紧凑」定下来：每行只量一次，不做二分。
        texts
            .into_iter()
            .all(|text| measure(text, min_px).0 <= limit)
    }
}

/// 一段可用来放居中文字的竖直区间，**物理像素**。
///
/// 为什么需要它：`Frame::text_centered` 只能整窗居中，一旦有面板或页脚就会压上去。
/// 有了区间，案例先量文字尺寸、再问「放这儿够不够」，不够就整行不画。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextBand {
    pub top: f32,
    pub bottom: f32,
}

impl TextBand {
    /// 引擎开发工程师：`top` 一般取 `panel.bottom() + metrics.gap`，
    /// `bottom` 取「有页脚时 `h - footer_reserve`，否则 `h - margin`」。
    /// 用法：`TextBand::new(panel.bottom() + metrics.gap, h - metrics.margin)`
    pub fn new(top: f32, bottom: f32) -> Self {
        Self { top, bottom }
    }

    /// 区间高度；`bottom < top`（窗口被压得很扁）时返回 0，不返回负数。
    pub fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    /// 让高 `text_h` 的文字在区间内居中时的左上角 y；装不下返回 `None`。
    ///
    /// 引擎开发工程师：返回 `None` 就**整行不画**，不要压到面板或页脚上。
    /// 用法：`if let Some(y) = band.center_y(th) { frame.text(.., y, ..) }`
    pub fn center_y(&self, text_h: f32) -> Option<f32> {
        let free = self.height();
        if text_h <= 0.0 || text_h > free {
            return None;
        }
        Some(self.top + (free - text_h) / 2.0)
    }
}

/// 居中排布时的左边界，**物理像素**。
///
/// 常规居中会让「比窗口还宽的文字」左右都溢出；这里先按 `margin` 夹一次，
/// 保证左边缘至少不出界（剩下的交给调用方的宽度判断，超宽就不画）。
pub fn centered_x(window_w: f32, text_w: f32, margin: f32) -> f32 {
    ((window_w - text_w) / 2.0).max(margin)
}

// ---------------------------------------------------------------------------
// 参数面板的行版式、命中，与「格子选择器」的版式
//
// 这三个小件原来长在 `03` 的 `examples/common` 里（`panel::Metrics` / `palette`），
// 三个案例各抄一份「第几行在哪儿」；也曾被试放进 `ui::widget`，次日撤回——它们不产
// `PaintCmd`、不是控件，而 `ui::layout` 只管**有树的**布局（判据：
// 「要不要父子约束」）。无状态、无父子约束、案例每帧手绘直接用 → 落这里。
//
// 为什么行版式必须只算一遍：每一行都要在**两个阶段**被同一套数算两次——画的时候按行排，
// 事件的时候按行命中。各算一遍，行高差半个点就会「点得到、画不准」。
//
// 配色、文案、字号取值、真去画哪一笔（`Frame::rect` / `text`）都留在案例：那是设计稿。
//
// ## 「网格」这词在这里指什么（三种不是一回事，别合并）
//
// | 说法 | 是什么 | 归谁 |
// |---|---|---|
// | 本模块 [`CellMatrix`] | 一格格**可点选**的方块（色块、预设、图元），格间留缝，点一格选中一个 | 这里（控件版式） |
// | 平面网格线 | 世界坐标的地板格线，远景要按距离淡出、画进 3D 场景 | `3d::render::grid`（已有，随相机） |
// | 版式参考线网格 | 设计稿的分栏/基线/出血参考线，只在编辑态可见、不参与交互 | 未来编辑器的视觉层（`2D` 侧），**不在这里** |
//
// 所以本模块的结构体刻意不叫 `Grid`：那名字会被上面三种反复抢，`CellMatrix` 说的是
// 「格子矩阵」这一件事——行列、边长、缝、命中。要做参考线或地板格线，另开，别往里加分支。
// ---------------------------------------------------------------------------

/// 参数面板版式（全 pt）：左上角、宽、内边距、行高、字号。
///
/// 与 [`PanelBox`] 的分工：`PanelBox` 是「一块信息面板」（强调条、文字缩进、装得下判据），
/// 本结构是「一列可调参数行」（每行可点、行内有滑条轨道）。两者不互转、不合并。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamPanel {
    /// 面板左上角 x（pt）。
    pub x: f32,
    /// 第一行的顶边 y（pt）。
    pub y: f32,
    /// 面板宽（pt）。
    pub width: f32,
    /// 左右内边距（pt）。
    pub pad: f32,
    /// 行高（pt）。
    pub line: f32,
    /// 字号（pt）。
    pub font: f32,
}

impl ParamPanel {
    /// 按 pt 造一份版式。
    pub const fn new(
        x_pt: f32,
        y_pt: f32,
        width_pt: f32,
        pad_pt: f32,
        line_pt: f32,
        font_pt: f32,
    ) -> Self {
        Self {
            x: x_pt,
            y: y_pt,
            width: width_pt,
            pad: pad_pt,
            line: line_pt,
            font: font_pt,
        }
    }

    /// 面板总高：`rows × line + pad × 1.6`（上下各外扩 `0.8 pad`）。
    pub fn height(&self, rows: usize) -> f32 {
        rows as f32 * self.line + self.pad * 1.6
    }

    /// 第 `index` 行的顶边 y（pt）。
    pub fn row_y(&self, index: usize) -> f32 {
        self.y + index as f32 * self.line
    }

    /// 第 `index` 行的矩形 `(x, y, w, h)`（pt）：画与命中共用这一个。
    ///
    /// 整行宽都算命中（不是只有文字那一段）：参数行可以点整行切换，与滑条型行不冲突。
    pub fn row_rect(&self, index: usize) -> (f32, f32, f32, f32) {
        (self.x, self.row_y(index), self.width, self.line)
    }

    /// 行内滑条轨道的 `(x, y, w)`（pt）：左右各让出 `pad`，纵向贴行底、上留 `gap_pt`。
    ///
    /// 轨道厚度不在这里——那是滑条自己的皮几何
    /// （`geom23_ui::widget::slider::SliderTrack`，经 `crate::widget::slider` 转发）。
    pub fn track_rect(&self, index: usize, gap_pt: f32) -> (f32, f32, f32) {
        let x = self.x + self.pad;
        let w = self.width - self.pad * 2.0;
        let y = self.row_y(index) + self.line - gap_pt;
        (x, y, w)
    }

    /// `(x_pt, y_pt)` 是否落在第 `index` 行上（含边界）。
    ///
    /// 事件阶段没有 `&Frame`、也拿不到本帧排版结果，靠的就是这个方法——它只吃几何，
    /// 所以和画的时候用的是同一份数。
    pub fn hit_row(&self, index: usize, x_pt: f32, y_pt: f32) -> bool {
        let (rx, ry, rw, rh) = self.row_rect(index);
        x_pt >= rx && x_pt <= rx + rw && y_pt >= ry && y_pt <= ry + rh
    }

    /// 面板整体矩形 `(x, y, w, h)`（pt，含上下各 `0.8 pad` 留白）：画底色用。
    pub fn panel_rect(&self, rows: usize) -> (f32, f32, f32, f32) {
        (
            self.x,
            self.y - self.pad * 0.8,
            self.width,
            self.height(rows),
        )
    }
}

/// 格子矩阵（全 pt）：`cols × rows` 个方格子，中间留缝。
///
/// 给「一排色块 / 一排图元 / 一排预设」这类**选一个**的参数控件用：只算格子在哪、点在哪格，
/// 不管每格画什么色、选中框多粗（那是皮的活，归案例）。
///
/// 名字刻意不叫 `Grid`：网格线（3D 地板格线、版式参考线）是另外的东西，见模块文档那张表。
///
/// 与 [`ParamPanel::hit_row`] 的命中差别：行含边界（相邻行首尾相接，含边界才不漏一行）；
/// 格子**不含**右/下边界与缝隙（格与格之间有缝，缝隙里给 `None`，免得「点出半个格子」）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellMatrix {
    /// 左上第一格的左上角 x（pt）。
    pub x: f32,
    /// 左上第一格的左上角 y（pt）。
    pub y: f32,
    /// 格子边长（pt，方格子）。
    pub cell: f32,
    /// 列数。
    pub cols: usize,
    /// 行数。
    pub rows: usize,
    /// 缝隙占格子边长的比例。
    pub gap_frac: f32,
}

impl CellMatrix {
    /// 默认缝隙比例：`6/34`（34 pt 格子留 6 pt 缝）。
    pub const DEFAULT_GAP_FRAC: f32 = 6.0 / 34.0;

    /// 按默认缝隙造一块矩阵。
    pub fn new(x_pt: f32, y_pt: f32, cell_pt: f32, cols: usize, rows: usize) -> Self {
        Self::with_gap(x_pt, y_pt, cell_pt, cols, rows, Self::DEFAULT_GAP_FRAC)
    }

    /// 指定缝隙比例造一块矩阵；非有限的比例回退到 [`CellMatrix::DEFAULT_GAP_FRAC`]。
    pub fn with_gap(
        x_pt: f32,
        y_pt: f32,
        cell_pt: f32,
        cols: usize,
        rows: usize,
        gap_frac: f32,
    ) -> Self {
        Self {
            x: x_pt,
            y: y_pt,
            cell: cell_pt,
            cols,
            rows,
            gap_frac: if gap_frac.is_finite() {
                gap_frac
            } else {
                Self::DEFAULT_GAP_FRAC
            },
        }
    }

    /// 格数（`cols × rows`）。
    pub fn count(&self) -> usize {
        self.cols * self.rows
    }

    /// 缝隙宽（pt）。
    pub fn gap(&self) -> f32 {
        self.cell * self.gap_frac
    }

    /// 相邻两格的步距（pt）：`cell + gap`。
    pub fn step(&self) -> f32 {
        self.cell + self.gap()
    }

    /// 矩阵整体尺寸 `(宽, 高)`（pt），不含背板留白。
    pub fn size(&self) -> (f32, f32) {
        let w = self.cols as f32 * self.cell + (self.cols.saturating_sub(1)) as f32 * self.gap();
        let h = self.rows as f32 * self.cell + (self.rows.saturating_sub(1)) as f32 * self.gap();
        (w, h)
    }

    /// 第 `index` 格的 `(x, y, w, h)`（pt）；越界给 `None`（不画、也不命中）。
    pub fn cell_rect(&self, index: usize) -> Option<(f32, f32, f32, f32)> {
        if index >= self.count() || self.cols == 0 {
            return None;
        }
        let step = self.step();
        let col = index % self.cols;
        let row = index / self.cols;
        Some((
            self.x + col as f32 * step,
            self.y + row as f32 * step,
            self.cell,
            self.cell,
        ))
    }

    /// `(x_pt, y_pt)` 落在哪一格上：缝隙、矩阵外、越界都给 `None`。
    pub fn hit(&self, x_pt: f32, y_pt: f32) -> Option<usize> {
        if !x_pt.is_finite() || !y_pt.is_finite() || self.cell <= 0.0 {
            return None;
        }
        let (w, h) = self.size();
        if x_pt < self.x || y_pt < self.y || x_pt >= self.x + w || y_pt >= self.y + h {
            return None;
        }
        let step = self.step();
        if step <= 0.0 {
            return None;
        }
        let col = (((x_pt - self.x) / step) as usize).min(self.cols.saturating_sub(1));
        let row = ((y_pt - self.y) / step) as usize;
        if x_pt - self.x - col as f32 * step > self.cell
            || y_pt - self.y - row as f32 * step > self.cell
        {
            return None;
        }
        let index = row * self.cols + col;
        (index < self.count()).then_some(index)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        centered_x, fit_text_px, CellMatrix, PageMetrics, PageSpec, PanelBox, ParamPanel, TextBand,
    };

    /// 假字体：单字符宽度 = 字号(pt) × 0.5，高度 = 字号 × 1.2。
    /// 宽度与字号成正比，因此「装得下的最大字号」有解析解，可以据此断言。
    ///
    /// 口径：输入输出全是 pt，二分里不再有 `pixels_to_points`。
    /// 4 字符、可用宽 100 pt 的解是 `2 × size = 100` → `size = 50`。
    fn fake_measure(text: &str, pt: f32) -> (f32, f32) {
        let w = text.chars().count() as f32 * pt * 0.5;
        (w, pt * 1.2)
    }

    fn fit(text: &str, max_width: f32, max_px: f32, min_px: f32) -> Option<f32> {
        fit_text_px(fake_measure, text, max_width, max_px, min_px, 96)
    }

    #[test]
    fn returns_max_when_it_already_fits() {
        assert_eq!(fit("ab", 100.0, 40.0, 9.0), Some(40.0));
    }

    #[test]
    fn shrinks_until_it_fits() {
        // 4 字符 → 宽 = 2 × size(pt)，可用宽 100 pt 的解析解是 50 pt。
        let px = fit("abcd", 100.0, 80.0, 9.0).expect("应当有可用字号");
        assert!((px - 50.0).abs() < 0.2, "实际 {px}");
        assert!(fake_measure("abcd", 50.0).0 <= 100.0);
    }

    #[test]
    fn none_when_even_min_does_not_fit() {
        // 10 字符、最小 20 pt → 宽 = 10 × 20 × 0.5 = 100 pt，可用宽只有 40 pt。
        assert_eq!(fit("0123456789", 40.0, 80.0, 20.0), None);
    }

    #[test]
    fn handles_swapped_bounds_and_zero_width() {
        // 上下限写反了也要能用（内部归一），非法宽度直接给 None。
        assert_eq!(fit("ab", 100.0, 9.0, 40.0), Some(40.0));
        assert_eq!(fit("ab", 0.0, 40.0, 9.0), None);
        assert_eq!(fit("ab", -1.0, 40.0, 9.0), None);
        assert_eq!(fit("ab", f32::NAN, 40.0, 9.0), None);
        assert_eq!(fit("ab", 100.0, 0.0, 0.0), None);
    }

    #[test]
    fn survives_zero_dpi() {
        // 系统在窗口销毁后会返回 0；sanitize 之后仍应能给出结果，不出现 inf。
        let px = fit_text_px(fake_measure, "abcd", 100.0, 80.0, 9.0, 0).expect("应有可用字号");
        assert!(px.is_finite() && px > 0.0, "实际 {px}");
    }

    #[test]
    fn metrics_are_pt_so_scale_does_not_inflate_them() {
        // 布局全程 pt：150% 缩放下设计稿 20 边距仍是 20 pt，换算发生在 Frame 与画布的交界处。
        let m = PageMetrics::new(1.5, &PageSpec::DEFAULT);
        assert!((m.margin - 20.0).abs() < 0.01);
        assert!((m.pad - 14.0).abs() < 0.01);
        assert!((m.max_panel_width - 760.0).abs() < 0.01);
        assert!((m.footer_reserve - 40.0).abs() < 0.01);

        // 0 / NaN 缩放按 100% 处理；既然不参与换算，三者应当全等。
        assert_eq!(PageMetrics::new(0.0, &PageSpec::DEFAULT), PageMetrics::new(1.0, &PageSpec::DEFAULT));
        assert_eq!(PageMetrics::new(2.0, &PageSpec::DEFAULT), PageMetrics::new(1.0, &PageSpec::DEFAULT));
    }

    /// 设计稿常量逐项钉死：改默认视觉必须先动 `PageSpec::DEFAULT`，
    /// 避免案例与口径各漂一份。
    #[test]
    fn page_spec_defaults_are_pinned() {
        let s = &PageSpec::DEFAULT;
        assert_eq!(s.margin, 20.0);
        assert_eq!(s.pad, 14.0);
        assert_eq!(s.max_panel_width, 760.0);
        assert_eq!(s.gap, 12.0);
        assert_eq!(s.footer_reserve, 40.0);
        assert_eq!(s.title_ratio, 0.18);
        assert_eq!(s.title_max, 52.0);
        assert_eq!(s.min_font, 9.0);
        assert_eq!(s.line_factor, 1.5);
        assert_eq!(s.panel_font_max, 26.0);
    }

    #[test]
    fn metrics_fields_are_pinned_in_pt_at_any_scale() {
        // 逐项与 `PageSpec::DEFAULT` 对齐：布局里出现任何 scale 乘法都会让这组断言炸。
        let m = PageMetrics::new(1.5, &PageSpec::DEFAULT);
        assert!((m.gap - 12.0).abs() < 0.01);
        assert!((m.min_font - 9.0).abs() < 0.01);
        assert!((m.title_max - 52.0).abs() < 0.01);
        assert!((m.panel_font_max - 26.0).abs() < 0.01);

        // 无量纲字段不乘 scale：比例与行高系数与 DPI 无关。
        assert_eq!(m.title_ratio, PageSpec::DEFAULT.title_ratio);
        assert_eq!(m.line_factor, PageSpec::DEFAULT.line_factor);

        // 100% 缩放下逻辑像素与物理像素逐项相等。
        let one = PageMetrics::new(1.0, &PageSpec::DEFAULT);
        assert_eq!(one.margin, PageSpec::DEFAULT.margin);
        assert_eq!(one.pad, PageSpec::DEFAULT.pad);
        assert_eq!(one.gap, PageSpec::DEFAULT.gap);
        assert_eq!(one.footer_reserve, PageSpec::DEFAULT.footer_reserve);
        assert_eq!(one.min_font, PageSpec::DEFAULT.min_font);
    }

    #[test]
    fn panel_two_step_matches_formula() {
        let m = PageMetrics::new(1.0, &PageSpec::DEFAULT);
        let empty = PanelBox::new(900.0, &m);
        assert_eq!(empty.x, 20.0);
        assert_eq!(empty.y, 20.0);
        assert_eq!(empty.width, 760.0);
        assert_eq!(empty.height, 28.0); // 只有上下内边距

        // 三步：宽 + 三行 × 30px 行高。
        let panel = empty.with_lines(3, 30.0);
        assert_eq!(panel.height, 28.0 + 90.0);
        assert_eq!(panel.bottom(), 20.0 + 118.0);
        assert_eq!(panel.text_x(), 20.0 + 14.0 + 6.0);
        assert_eq!(panel.text_width(), 760.0 - 28.0 - 4.0 - 6.0);
        assert_eq!(panel.text_y(1, 30.0), 20.0 + 14.0 + 30.0);
    }

    #[test]
    fn narrow_panel_shrinks_but_keeps_text_readable() {
        let m = PageMetrics::new(1.0, &PageSpec::DEFAULT);
        let p = PanelBox::new(200.0, &m);
        assert_eq!(p.width, 160.0); // 200 - 2×20

        // 窗口比「边距 + 强调条」还窄时，宽度退到 1，文字可用宽仍有下限。
        let tiny = PanelBox::new(40.0, &m);
        assert_eq!(tiny.width, 1.0);
        assert_eq!(tiny.text_width(), 80.0);
    }

    #[test]
    fn band_centers_and_refuses_when_too_tight() {
        let band = TextBand::new(100.0, 200.0);
        assert_eq!(band.height(), 100.0);
        assert_eq!(band.center_y(40.0), Some(130.0));
        assert_eq!(band.center_y(120.0), None);

        // 倒置区间（窗口被压扁）：高度 0，任何文字都装不下。
        let flat = TextBand::new(300.0, 200.0);
        assert_eq!(flat.height(), 0.0);
        assert_eq!(flat.center_y(1.0), None);
    }

    /// 引擎开发工程师：`title_max_for` 是「比例上限」与「绝对上限」取小，
    /// 比例**不随 DPI 放大**（放大就成了 200% 下标题占 36% 高）。
    #[test]
    fn title_max_follows_ratio_then_absolute_cap() {
        let one = PageMetrics::new(1.0, &PageSpec::DEFAULT);
        assert_eq!(one.title_max, 52.0);
        // 高窗：比例算出 100.8，被 52 截住。
        assert!((one.title_max_for(560.0) - 52.0).abs() < 0.01);
        // 矮窗：比例算出 36，成为实际约束。
        assert!((one.title_max_for(200.0) - 36.0).abs() < 0.01);

        // 200%：布局是 pt 的，绝对上限**不**翻倍（翻倍就成了 200% 下标题大一档）。
        let two = PageMetrics::new(2.0, &PageSpec::DEFAULT);
        assert_eq!(two.title_max, 52.0);
        assert_eq!(two.title_ratio, PageSpec::DEFAULT.title_ratio);
        assert!((two.title_max_for(560.0) - 52.0).abs() < 0.01);

        // 高度为 0 / NaN 时不能返回 0 或 NaN（下游要拿它当字号上限）。
        assert_eq!(one.title_max_for(0.0), 1.0);
        assert!(one.title_max_for(f32::NAN).is_finite());
    }

    /// 引擎开发工程师：`footer_band` 就是底部 `footer_reserve` 高的一条，
    /// 交给 `center_y` 之后，「页脚会不会顶出客户区」由 `TextBand` 统一回答。
    #[test]
    fn footer_band_reserves_bottom_strip() {
        let m = PageMetrics::new(1.0, &PageSpec::DEFAULT);
        let band = m.footer_band(560.0);
        assert_eq!(band, TextBand::new(520.0, 560.0));
        // 16px 字在 40px 带里居中。
        assert_eq!(band.center_y(16.0), Some(532.0));
        // 比带还高的字：不画，而不是压出客户区。
        assert_eq!(band.center_y(60.0), None);
    }

    /// 引擎开发工程师：`fits` 判据是「最宽那行 + 最小字号」，
    /// 所以同一宽度下长型号会真的被判为「装不下」，不需要窗口宽度阈值。
    #[test]
    fn fits_asks_the_font_at_min_size() {
        let m = PageMetrics::new(1.0, &PageSpec::DEFAULT);
        let panel = PanelBox::new(900.0, &m);
        let limit = panel.text_width();

        // 假字体：宽度 = 字符数 × px × 0.6，最小字号 9px → 每字符 5.4px。
        let measure = |text: &str, px: f32| (text.chars().count() as f32 * px * 0.6, px * 1.2);

        let fits_exactly = "a".repeat((limit / 5.4).floor() as usize);
        assert!(panel.fits(&fits_exactly, 9.0, measure));

        // 多一个字符就溢出——这正是 `COMPACT_BELOW_LOGICAL` 猜不到的那一头。
        let overflow = format!("{fits_exactly}a");
        assert!(!panel.fits(&overflow, 9.0, measure));

        // 窗口拖窄：原本装得下的行转为装不下。
        let narrow = PanelBox::new(600.0, &m);
        assert!(!narrow.fits(&fits_exactly, 9.0, measure));
    }

    /// 引擎开发工程师：`fits_all` 的判据必须覆盖**每一行**——挑「字符数最多」的那行
    /// 会挑错：`GPU … / 512 MB` 与 `WAIT … PRESENT` 字符数相近，宽度能差几十像素。
    #[test]
    fn fits_all_checks_every_line() {
        let m = PageMetrics::new(1.0, &PageSpec::DEFAULT);
        let panel = PanelBox::new(900.0, &m);
        let limit = panel.text_width();
        // 假字体：宽 = 字符数 × px × 0.6（最小字号 9px → 每字符 5.4px）。
        let measure = |text: &str, px: f32| (text.chars().count() as f32 * px * 0.6, px * 1.2);
        let per_char = 9.0 * 0.6;
        let short = "a".repeat((limit / per_char).floor() as usize - 10);
        let at_edge = "a".repeat((limit / per_char).floor() as usize);
        let over = "a".repeat((limit / per_char).floor() as usize + 1);

        assert!(panel.fits_all([short.as_str(), at_edge.as_str()], 9.0, measure));
        // 只有最后一行溢出，整块也必须算「装不下」。
        assert!(!panel.fits_all([short.as_str(), over.as_str()], 9.0, measure));
        // 空集合视为装得下（没有行要画）。
        assert!(panel.fits_all(std::iter::empty::<&str>(), 9.0, measure));
    }

    #[test]
    fn centered_x_never_crosses_margin() {
        assert_eq!(centered_x(900.0, 100.0, 20.0), 400.0);
        // 比窗口还宽的文字：左边缘夹到边距，剩下的由调用方判宽（超宽就不画）。
        assert_eq!(centered_x(900.0, 1900.0, 20.0), 20.0);
    }

    fn param_panel() -> ParamPanel {
        ParamPanel::new(12.0, 100.0, 200.0, 8.0, 20.0, 13.0)
    }

    /// 引擎开发工程师：行版式是「画」与「命中」共用的唯一一份数，
    /// 行高、行矩形、轨道起点都得落在同一套公式上（差半个点就是点得到、画不准）。
    #[test]
    fn param_rows_stack_by_line_height() {
        let m = param_panel();
        assert_eq!(m.row_y(0), 100.0);
        assert_eq!(m.row_y(2), 140.0);
        assert_eq!(m.row_rect(1), (12.0, 120.0, 200.0, 20.0));
        assert!((m.height(3) - (60.0 + 8.0 * 1.6)).abs() < 1e-6);

        // 整体矩形从 `y - 0.8 pad` 起，高度正好把行与留白都包住。
        let (_, top, _, h) = m.panel_rect(3);
        assert!((top - (100.0 - 6.4)).abs() < 1e-6);
        assert!((top + h - (100.0 + 60.0 + 6.4)).abs() < 1e-6);
    }

    #[test]
    fn param_track_is_inset_by_padding_and_sits_on_the_row_bottom() {
        let m = param_panel();
        let (x, y, w) = m.track_rect(1, 6.0);
        assert_eq!((x, w), (20.0, 184.0));
        assert_eq!(y, 120.0 + 20.0 - 6.0);
    }

    #[test]
    fn param_hit_row_matches_the_drawn_rect_inclusively() {
        let m = param_panel();
        assert!(m.hit_row(2, 12.0, 140.0), "左边界算命中");
        assert!(m.hit_row(2, 212.0, 160.0), "右/下边界算命中");
        assert!(!m.hit_row(2, 11.9, 150.0));
        assert!(!m.hit_row(2, 100.0, 160.1), "下一行不算这一行");
        assert!(m.hit_row(3, 100.0, 160.1));
    }

    fn matrix() -> CellMatrix {
        CellMatrix::new(20.0, 200.0, 34.0, 4, 2)
    }

    #[test]
    fn cell_matrix_size_follows_cells_plus_gaps() {
        let g = matrix();
        let gap: f32 = 34.0 * (6.0 / 34.0);
        assert!((gap - 6.0).abs() < 1e-5);
        assert!((g.gap() - 6.0).abs() < 1e-5);
        assert!((g.step() - 40.0).abs() < 1e-5);
        let (w, h) = g.size();
        assert!((w - (4.0 * 34.0 + 3.0 * 6.0)).abs() < 1e-4);
        assert!((h - (2.0 * 34.0 + 6.0)).abs() < 1e-4);
        assert_eq!(g.count(), 8);
    }

    #[test]
    fn cell_matrix_lays_out_row_major() {
        let g = matrix();
        assert_eq!(g.cell_rect(0), Some((20.0, 200.0, 34.0, 34.0)));
        assert_eq!(g.cell_rect(3), Some((140.0, 200.0, 34.0, 34.0)));
        assert_eq!(g.cell_rect(4), Some((20.0, 240.0, 34.0, 34.0)));
        assert_eq!(g.cell_rect(8), None);
    }

    /// 引擎开发工程师：画的格与命中的格必须一一对上（每格中心都该命中自己）。
    #[test]
    fn cell_matrix_hit_agrees_with_the_drawn_cells() {
        let g = matrix();
        for i in 0..g.count() {
            let (x, y, w, h) = g.cell_rect(i).unwrap();
            assert_eq!(g.hit(x + w * 0.5, y + h * 0.5), Some(i), "第 {i} 格中心应命中");
        }
    }

    #[test]
    fn cell_matrix_gaps_and_outside_do_not_hit() {
        let g = matrix();
        // 第 0 与第 1 格之间那条 6 pt 缝。
        assert_eq!(g.hit(20.0 + 34.0 + 3.0, 210.0), None);
        // 矩阵外，以及右/下边界（含边界不算）。
        assert_eq!(g.hit(19.9, 210.0), None);
        let (w, h) = g.size();
        assert_eq!(g.hit(20.0 + w, 210.0), None);
        assert_eq!(g.hit(30.0, 200.0 + h), None);
        assert_eq!(g.hit(f32::NAN, 210.0), None);
    }
}
