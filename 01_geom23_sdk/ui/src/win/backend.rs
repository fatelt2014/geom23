// USD 符合性待核：未过契约 §21 三闸
//! 是什么：egui 适配器，全仓库唯一允许引用 egui 的文件。
//! 参数和返回：版本锁定 =0.38.0；把自家绘制指令与输入翻译成 egui 的，再收回网格。
//! 一般用法：换 UI 技术只改这一个文件。
//! 用在案例：所有 Windows 案例

use egui::style::WidgetVisuals;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Event, FontId, Key as EguiKey,
    Modifiers as EguiModifiers, MouseWheelUnit, PointerButton as EguiPointerButton, Pos2, RawInput,
    RichText, Sense, Stroke, TextStyle, TextureId as EguiTextureId, Vec2, Visuals,
};

use super::bridge::{
    CursorShape, FrameInput, FrameOutput, InputEvent, Key, Mesh, Modifiers, NamedKey,
    PointerButton, TextureId, TextureUpload, Vertex,
};
use crate::theme::{Theme as UiTheme, WidgetVisual};

/// 给 egui 挂一份系统中文字体（找不到就保持原样，界面仍然能跑，只是中文显示为方块）。
///
/// 只用系统字体、不把字体文件塞进仓库：字形是操作系统的事，二进制体积不该为此翻几倍。
/// 挂在「比例字体」族的**末尾**当兜底：拉丁字符继续用 egui 自带字体（字重更匀），
/// 只有它没有的字（中文）才落到这里。
fn install_cjk_font(ctx: &egui::Context) {
    const CANDIDATES: [&str; 4] = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyhl.ttc",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    let Some(bytes) = CANDIDATES.iter().find_map(|p| std::fs::read(p).ok()) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "cjk".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("cjk".to_owned());
    }
    ctx.set_fonts(fonts);
}

/// 读数卡的一行：字 + 浓度。
///
/// 只有两档（`hud_card` 的字只有两级浓度，多一档就要多一套配色）：
/// - **正文**（默认）：白 70%，一行一条读数；
/// - **提示**（[`CardLine::weak`]）：白 40%，按键说明 / 单位注释这类「不是读数」的行。
///
/// 为什么弱字要做成类型而不是调用处传颜色：色值只许出现在 ui 层（`Theme` / 原语），
/// 调用方只描述「这是提示」，配色换皮肤时一处改、全库变。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardLine {
    /// 这一行的字（一行读完，超宽由 `hud_card` 截断）。
    pub text: String,
    /// `true` = 提示行（白 40%），`false` = 正文读数（白 70%）。
    pub weak: bool,
}

impl CardLine {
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

/// egui 上下文 + 它需要的长期状态。
pub struct Host {
    ctx: egui::Context,
    theme: UiTheme,
    /// 上一次 `frame` 里 **egui 排版**（`run_ui`：建控件、量文本、出 `Shape`）花了多少毫秒。
    last_run_ms: f32,
    /// 上一次 `frame` 里 **三角形化**（`tessellate`：`Shape` → 顶点/索引）花了多少毫秒。
    last_tess_ms: f32,
    /// 上一次 `frame` 里**案例闭包自己**（建控件、排文本、出 `Shape`）花了多少毫秒。
    last_build_ms: f32,
}

impl Host {
    pub fn new(pixels_per_point: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(pixels_per_point);
        // 字号**只**由平台 DPI 裁决（`Host::frame` 每帧把 ppp 钉回 `FrameInput`）。
        // egui 默认开着的 Ctrl +/−/0 全局缩放会让「按着 Ctrl 滚滚轮」顺手把整屏字缩小，
        // 而 `Host::frame` 下一帧才把它拉回来，表现就是「字有时候随滚轮变小」。
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        // 中文字形：egui 自带字体只有拉丁字母，界面上的中文会全变成豆腐块。
        // 这是平台细节（Windows 用系统的微软雅黑），所以放在后端，案例/库的别处都不该知道。
        install_cjk_font(&ctx);
        let host = Self {
            ctx,
            theme: UiTheme::dark(),
            last_run_ms: 0.0,
            last_tess_ms: 0.0,
            last_build_ms: 0.0,
        };
        // 开门就套上自己的主题，而不是 egui 的默认观感：
        // 否则第一帧到 `set_theme` 之间会闪一下，且两套间距/字号规则混着用。
        host.apply_theme();
        host
    }

    /// 换主题。调用方拿的是 `ui::theme::Theme`，拿不到任何 egui 类型。
    ///
    /// 只改样式，不改窗口尺寸；下次 `frame` 生效。
    pub fn set_theme(&mut self, theme: &UiTheme) {
        if &self.theme != theme {
            self.theme = theme.clone();
            self.apply_theme();
        }
    }

    /// 当前主题。
    pub fn theme(&self) -> &UiTheme {
        &self.theme
    }

    /// 把主题翻成 egui 的 `Visuals` / `Style`。**唯一**做这个翻译的地方。
    ///
    /// 只写「语义色 + 间距 + 字号 + 圆角 + 动效时长」，不碰 egui 的布局细节：
    /// 布局归 egui，我们只负责它看起来像我们的产品。
    fn apply_theme(&self) {
        let theme = if self.theme.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        self.ctx.set_theme(theme);
        self.ctx
            .set_visuals_of(theme, visuals_from_theme(&self.theme));

        let ui_theme = self.theme.clone();
        self.ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = Vec2::new(ui_theme.spacing, ui_theme.spacing * 0.5);
            style.spacing.button_padding =
                Vec2::new(ui_theme.spacing * 1.25, ui_theme.spacing * 0.5);
            style.spacing.interact_size.y = ui_theme.line_box(ui_theme.font_md);
            // 动效时长按主题走：`anim_ms == 0` 就是关掉过渡，不是复制个默认值。
            style.animation_time = ui_theme.anim_seconds();
            style
                .text_styles
                .insert(TextStyle::Small, FontId::proportional(ui_theme.font_sm));
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(ui_theme.font_md));
            style
                .text_styles
                .insert(TextStyle::Button, FontId::proportional(ui_theme.font_md));
            style
                .text_styles
                .insert(TextStyle::Heading, FontId::proportional(ui_theme.font_lg));
        });
    }

    /// DPI 变化、窗口跨屏时调用。不要在每帧里设。
    pub fn set_pixels_per_point(&mut self, pixels_per_point: f32) {
        self.ctx.set_pixels_per_point(pixels_per_point);
    }

    /// 跑一帧：输入进来、闭包里搭界面、绘制结果出去。
    pub fn frame(&mut self, input: FrameInput, build: impl FnOnce(&mut Root<'_>)) -> FrameOutput {
        self.ctx.set_pixels_per_point(input.pixels_per_point);
        if std::env::var_os("GEOM23_UI_DEBUG").is_some() {
            eprintln!(
                "[ui] in ppp={} egui ppp={} screen={:?} zoom={}",
                input.pixels_per_point,
                self.ctx.pixels_per_point(),
                self.ctx.content_rect(),
                self.ctx.zoom_factor()
            );
        }

        // 0.38 的入口是 `run_ui`：它自己完成 begin_pass → 根 Ui → end_pass。
        // 老教程里的 `CentralPanel::show(&ctx, ..)` 在 0.38 已经改成只收 `&mut Ui`，编译不过。
        //
        // `run_ui` 收的是 `FnMut`，而我们的闭包是 `FnOnce`：用 `Option` 保证只取一次。
        let mut build = Some(build);
        let theme = &self.theme;
        // 闭包里那段（案例搭控件）单独计时：它和 egui 自己的开场/收尾是两种成本，
        // 只有分开才知道该改「少摆几行」还是「少让 egui 走一趟」。
        let build_ms = std::cell::Cell::new(0.0_f32);
        let t_run = std::time::Instant::now();
        let mut full = self.ctx.run_ui(to_raw_input(&input), |ui| {
            if let Some(build) = build.take() {
                let bounds = ui.max_rect();
                let mut root = Root {
                    ui,
                    theme,
                    bounds,
                    desk: None,
                };
                let t = std::time::Instant::now();
                build(&mut root);
                build_ms.set(t.elapsed().as_secs_f32() * 1000.0);
            }
        });
        self.last_run_ms = t_run.elapsed().as_secs_f32() * 1000.0;
        self.last_build_ms = build_ms.get();

        let shapes = std::mem::take(&mut full.shapes);
        let t_tess = std::time::Instant::now();
        let primitives = self.ctx.tessellate(shapes, full.pixels_per_point);
        self.last_tess_ms = t_tess.elapsed().as_secs_f32() * 1000.0;
        from_full_output(full, primitives)
    }

    /// 上一次 `frame` 的两段耗时 `(排版, 三角形化)`，毫秒。
    ///
    /// **分开报的理由**：两段的解法完全不同——排版贵要少建控件 / 少排文本（缓存 galley、
    /// 别每帧 `mark_all`），三角形化贵要少出顶点（圆角/描边/阴影的细分数、字形数量）。
    /// 混成一个数就只能猜（`00_doc/00_必读/03_geom23 USD 规范.md` §十）。
    pub fn last_split(&self) -> (f32, f32) {
        (self.last_run_ms, self.last_tess_ms)
    }

    /// 上一次 `frame` 里案例闭包自己花的时间（毫秒），含在所有「排版」里。
    ///
    /// 「排版 0.22 ms」里到底有多少是我们的控件、多少是 egui 的开场收尾，看这一个数就分开。
    pub fn last_build_ms(&self) -> f32 {
        self.last_build_ms
    }

    /// 上一帧之后是否要求立刻再来一帧（动画、拖动中）。
    pub fn wants_repaint(&self) -> bool {
        self.ctx.has_requested_repaint()
    }
}

/// 一扇浮窗的位置、尺寸与开关（pt，逻辑点）。由**调用方**持有：面板每帧读写它。
///
/// 为什么状态在调用方手里而不是 ui 层缓存里：界面状态（用户把它拖到哪、缩没缩）属于
/// 「谁开这扇窗」，ui 层只按这一帧的值画。这样同一套浮窗能被案例、渲染器、调试台各自持有，
/// 互不串味；也让「窗口位置」能跟着配置存盘，而不用在 ui 里再长一套持久化。
///
/// **只有两态**：展开（画整扇窗）与最小化（什么都不画，只剩调用方在屏幕底部摆的一颗标签）。
/// 曾经还有「× 关掉」和「点标题条收起成一条标题条」两态，三套状态互相打架——收起后
/// 标题条还吃点击、关掉后左上角冒出一颗叫回来按钮压在别的面板上。15 用户定：收起就是
/// 最小化，去掉 ×，只留 `–`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floating {
    /// 标题栏左上角（pt）。
    pub pos: [f32; 2],
    /// 宽与高（pt）。宽是默认值（可沿右沿拉伸，下限 180），高是上限（可沿底沿拉伸，下限 `BAR_H + 60`），
    /// 内容超出就滚动。
    pub size: [f32; 2],
    /// 这一帧是**人**拖/拉的（不是程序按网格摆的）。调用方据此决定「以后还要不要自动排」：
    /// 拿坐标差判会把「后端按屏幕边界夹回来的位移」误当成人的拖动，一夹就永久锁死，
    /// 窗口变大也不会再自动排（早期案例 四扇互相压字就是这么来的）。
    pub dragged: bool,
    /// 已最小化：这扇窗不再画，只剩调用方在屏幕底部摆的那颗标签（点了标签再还原）。
    /// 后端只负责**置位**（点标题条或 `–` 都写 true），`false` 由调用方写（还原）。
    pub minimized: bool,
}

impl Floating {
    /// 标题条高（拖动区就是这一条）。
    pub const BAR_H: f32 = 26.0;

    /// 一扇展开着的浮窗。
    pub fn new(pos: [f32; 2], size: [f32; 2]) -> Self {
        Self {
            pos,
            size,
            dragged: false,
            minimized: false,
        }
    }
}

/// 界面搭建句柄。字段私有：调用方拿不到 egui 类型。
pub struct Root<'a> {
    ui: &'a mut egui::Ui,
    theme: &'a UiTheme,
    /// 这块面板的**真实矩形**（pt）：绝对定位、裁剪、截断宽度都只认它。
    /// 不能回头问 `ui.max_rect()`——`scope_builder` 的 `max_rect` 只是提示，
    /// 实测拿到的仍是整屏，于是文字既不截断也不裁剪，会一路画到 3D 视口上。
    bounds: egui::Rect,
    /// 绝对定位游标。`None` 表示还没进「工作台」排版（走 egui 自己的流式布局）。
    desk: Option<Desk>,
}

/// 工作台排版游标：面板内容的左沿、右沿，以及下一块该落在的 y。
///
/// 为什么不用 egui 的竖向流：控件的行高由字号×行距决定，`Slider`/`ComboBox` 还会在
/// 外面再套一层内边距。设计稿的行距是量出来的定值（28 / 31 / 32），一屏十几行走下来
/// 差个两像素就摊成一整行。所以这里自己拿游标，每个原语「占多高」由调用处给死。
struct Desk {
    left: f32,
    right: f32,
    y: f32,
}

impl Root<'_> {
    /// 普通文字。
    pub fn label(&mut self, text: &str) {
        self.ui.label(text);
    }

    /// 次要文字（提示、单位、辅助说明）。颜色取自主题的 `text_weak`，
    /// 不要在调用处自己传一个灰色——那样两处灰永远不一致。
    ///
    /// 工作台排版里走游标（否则会画到 `Ui` 的流式游标处，和绝对定位的块叠在一起）。
    pub fn label_weak(&mut self, text: &str) {
        if self.desk.is_some() {
            self.text_line(text, self.theme.font_sm, self.theme.text_weak, 15.0);
        } else {
            self.label_colored(text, self.theme.text_weak);
        }
    }

    /// 一块**绝对定位**的面板：左下角 `(x, y)`、宽 `w`、最多高 `h`（pt）。
    ///
    /// 与 [`Root::column`] 的区别：`column` 是「在竖直流里加一条栏」，同一帧里放第二条时
    /// 会被前一条吃掉的整行宽度挤成一条竖线（实测右栏的字一个一行竖着排）。面板要的是
    /// **互不相干的几块矩形**，所以这里按屏幕坐标直接给一块 `max_rect`。
    pub fn panel(&mut self, x: f32, y: f32, w: f32, h: f32, add: impl FnOnce(&mut Root<'_>)) {
        let theme = self.theme;
        let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h.max(1.0)));
        self.ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.set_width(w);
                ui.set_max_height(h.max(1.0));
                // 裁剪与排版边界都用**调用方给的矩形**，不读 `ui.max_rect()`
                // （那是整屏，读它会让文字越过面板右沿画到 3D 上）。
                ui.set_clip_rect(rect);
                let mut root = Root {
                    ui,
                    theme,
                    bounds: rect,
                    desk: None,
                };
                add(&mut root);
            });
    }

    /// 一扇**可拖动、可拉伸、可最小化**的浮窗：按住标题栏即拖、拖右沿 / 底沿 / 右下角改尺寸，
    /// 点标题条或右上角那颗 `–` 就最小化（窗当场消失，只剩调用方在底部摆的标签），
    /// 内容在窗内竖排 + 滚轮纵向滚动。
    ///
    /// 为什么要有这条：案例的栏是「钉在屏幕上的两块矩形」（左参数 / 右场景），
    /// 钉死的位置既挡画面又不够高——渲染器多起来、参数几十行之后，用户想把它挪开都没法挪。
    /// 浮窗把「摆在哪」交给用户、把「摆什么」留给渲染器；位置与开关由**调用方**持有
    /// （[`Floating`]），ui 层不替任何人记界面状态（与 `pad` 的滚动量一样，是「调用方的状态」）。
    pub fn floating(&mut self, state: &mut Floating, title: &str, add: impl FnOnce(&mut Root<'_>)) {
        if state.minimized {
            return;
        }
        // 出参：本帧有没有人手动拖/拉（每帧重新判定，别把上一帧的真留着）。
        state.dragged = false;
        const BAR: f32 = Floating::BAR_H;
        const PAD: f32 = 12.0;
        let theme = self.theme;
        let screen = self.ui.ctx().content_rect();
        let mut w = state.size[0].max(180.0).min(screen.width().max(180.0));
        let mut h = state.size[1]
            .max(BAR + 60.0)
            .min(screen.height().max(BAR + 60.0));
        // 标题栏永远留在屏幕内：拖出边界就夹回来，否则「窗口拖丢了」只能重启程序。
        state.pos[0] = state.pos[0].clamp(screen.left() - w + 64.0, screen.right() - 64.0);
        state.pos[1] = state.pos[1].clamp(screen.top(), (screen.bottom() - BAR).max(screen.top()));
        let mut rect =
            egui::Rect::from_min_size(egui::pos2(state.pos[0], state.pos[1]), Vec2::new(w, h));
        let mut bar = egui::Rect::from_min_size(rect.min, Vec2::new(w, BAR));
        // 唯一的一颗标题条按钮：右上角 `–`（18×18 命中区）。没有 ×。
        let mut min = egui::Rect::from_center_size(
            egui::pos2(bar.right() - 14.0, bar.center().y),
            Vec2::splat(18.0),
        );
        // 拖动：同一帧内把位移落到位置上再画，跟手不滞后一帧。
        // `click_and_drag` 而不是 `drag`：标题条还要认「单击 = 最小化」（`clicked()` 在
        // 纯 drag sense 下永远是 false）。位移超过 egui 的阈值才算拖，两者不会互相吃掉。
        let grip = self
            .ui
            .interact(
                bar,
                egui::Id::unique(("geom23-floating", title)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Grab);
        if grip.dragged() {
            let d = grip.drag_delta();
            state.pos[0] += d.x;
            state.pos[1] += d.y;
            state.dragged = true;
            rect =
                egui::Rect::from_min_size(egui::pos2(state.pos[0], state.pos[1]), Vec2::new(w, h));
            bar = egui::Rect::from_min_size(rect.min, Vec2::new(w, BAR));
            min = egui::Rect::from_center_size(
                egui::pos2(bar.right() - 14.0, bar.center().y),
                Vec2::splat(18.0),
            );
        }
        // **收起就是最小化**：单击标题条（不在 `–` 上）当场把窗收走。
        // 本帧立刻 return，连窗壳都不画——否则最小化后还留一条标题条吃鼠标、点一下又展开。
        if grip.clicked() {
            let on_button = self
                .ui
                .ctx()
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| min.contains(p));
            if !on_button {
                state.minimized = true;
                return;
            }
        }
        // 右沿 / 底沿拉伸：右沿一条 9 pt 宽的竖带改宽，底沿一条 9 pt 高的横带改高，
        // 右下角 14×14 两样都改。三条把手都在窗壳**之内**（不越出矩形），所以不会被邻窗抢走。
        // 拉完立刻按最小尺寸与屏幕夹一次，并把新尺寸写回调用方的 `Floating::size`。
        const MIN_W: f32 = 180.0;
        let screen = self.ui.ctx().content_rect();
        let edge_r = egui::Rect::from_min_max(
            egui::pos2(rect.right() - 9.0, bar.bottom()),
            egui::pos2(rect.right(), rect.bottom()),
        );
        let edge_b = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 24.0, rect.bottom() - 9.0),
            egui::pos2(rect.right(), rect.bottom()),
        );
        let corner = egui::Rect::from_min_max(
            egui::pos2(rect.right() - 14.0, rect.bottom() - 14.0),
            egui::pos2(rect.right(), rect.bottom()),
        );
        let grab_c = self
            .ui
            .interact(
                corner,
                egui::Id::unique(("geom23-floating-corner", title)),
                Sense::drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeNwSe);
        let (mut dw, mut dh) = (0.0, 0.0);
        if grab_c.dragged() {
            let d = grab_c.drag_delta();
            dw = d.x;
            dh = d.y;
        } else {
            let hr = self
                .ui
                .interact(
                    edge_r,
                    egui::Id::unique(("geom23-floating-w", title)),
                    Sense::drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if hr.dragged() {
                dw = hr.drag_delta().x;
            }
            let hb = self
                .ui
                .interact(
                    edge_b,
                    egui::Id::unique(("geom23-floating-h", title)),
                    Sense::drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeVertical);
            if hb.dragged() {
                dh = hb.drag_delta().y;
            }
        }
        if dw != 0.0 || dh != 0.0 {
            w = (w + dw).clamp(MIN_W, screen.width().max(MIN_W));
            h = (h + dh).clamp(BAR + 60.0, screen.height().max(BAR + 60.0));
            state.size = [w, h];
            state.dragged = true;
            rect =
                egui::Rect::from_min_size(egui::pos2(state.pos[0], state.pos[1]), Vec2::new(w, h));
            bar = egui::Rect::from_min_size(rect.min, Vec2::new(w, BAR));
            min = egui::Rect::from_center_size(
                egui::pos2(bar.right() - 14.0, bar.center().y),
                Vec2::splat(18.0),
            );
        }

        // 最小化按钮：右上角唯一的一颗 `–`（18×18 命中区）。点了只**置位**，
        // 窗怎么变成底部一颗标签由调用方决定——ui 层不知道屏幕底部有什么。
        if self
            .ui
            .interact(
                min,
                egui::Id::unique(("geom23-floating-min", title)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            state.minimized = true;
            // 本帧就消失：不能留一扇「已经最小化」的窗壳继续吃鼠标。
            return;
        }

        // 窗壳：投影 → 底板 → 描边 → 标题条 ＋ 标题下分隔线，全部在内容之前画，内容自然压在最上面。
        // **底板取 `theme.background`（#262626），不是 `surface`（#404040）**：参考稿里整扇窗的底就是
        // 最深那一档，方块按钮 / 输入框才用 `surface` 抬起来；底板跟着按钮一起变亮会让整扇窗糊成一片灰。
        let radius = CornerRadius::same(theme.radius_md.max(0.0) as u8);
        // 壳的裁剪收到窗自己的矩形里：投影 / 底板 / 描边 / 标题条都只属于这一扇窗，
        // 于是它们和内容落在**同一块裁剪矩形**上，整扇窗正好是一层（`00_doc/00_必读/03_geom23 USD 规范.md §三`）。
        // 用根画笔（裁剪 = 整屏）的话，四扇窗的壳会被并成一整屏那么大的一层，拆层就没意义了。
        let painter = self.ui.painter().with_clip_rect(rect);
        painter.rect_filled(
            rect.translate(Vec2::new(0.0, 6.0)),
            radius,
            Color32::from_rgba_unmultiplied(0, 0, 0, 110),
        );
        painter.rect_filled(rect, radius, to_color32(theme.background));
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(theme.border_width.max(1.0), to_color32(theme.border)),
            egui::StrokeKind::Inside,
        );
        // 标题条与底板同色（参考稿没有更亮的一条），只用一条 1px 分隔线交代「标题到此为止」。
        painter.line_segment(
            [
                egui::pos2(bar.left(), bar.bottom()),
                egui::pos2(bar.right(), bar.bottom()),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
        );
        painter.text(
            egui::pos2(bar.left() + 12.0, bar.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(theme.font_md),
            to_color32(theme.text),
        );
        // `–` 手绘：一根 8 pt 横线，线宽能对齐标题条（字形在三档字号下粗细不一）。
        let m = min.center();
        let half = 4.0;
        painter.line_segment(
            [
                egui::pos2(m.x - half, m.y),
                egui::pos2(m.x + half, m.y),
            ],
            Stroke::new(1.2, to_color32(theme.text_weak)),
        );

        // 内容：一片独立矩形，裁剪到窗内，纵向滚动复用 `pad`（滚轮 + 内容高夹取都在那一处）。
        let inner = egui::Rect::from_min_max(
            egui::pos2(rect.left() + PAD, bar.bottom() + 8.0),
            egui::pos2(rect.right() - PAD, rect.bottom() - PAD),
        );
        self.ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_width(inner.width());
                ui.set_max_height(inner.height());
                ui.set_clip_rect(rect);
                let mut root = Root {
                    ui,
                    theme,
                    bounds: inner,
                    desk: None,
                };
                root.pad(0.0, add);
            });
    }

    /// 内容光标的屏幕位置：`[左沿, 下一个原语该落的 y, 右沿, 面板底沿]`（pt）。
    ///
    /// 给「独立分层的一条带」自算矩形用：读数（FPS / ms / 面数）每帧都在变，
    /// 把它画进面板本体，整扇面板的层就每帧都脏、缓存全打不中。
    pub fn cursor(&self) -> [f32; 4] {
        let b = self.bounds;
        match self.desk {
            Some(ref d) => [d.left, d.y, d.right, b.bottom()],
            None => [b.left(), b.top(), b.right(), b.bottom()],
        }
    }

    /// 在 `rect`（屏幕 pt）里画一块**自成一幅**的子区：它的像素单独成层，换个读数不必重画整扇面板。
    ///
    /// 裁剪是 `rect ∩ 上层裁剪`——带子只会画在自己那块矩形里，绝不越到 3D 视图上。
    /// 排版游标从 `rect` 左上开始（`label_weak` 这类原语照旧往下走），所以带子的内容
    /// 与「直接画在面板里」位置逐点一致。带上写多少字由调用方给，这里不猜高度。
    pub fn band(&mut self, rect: [f32; 4], add: impl FnOnce(&mut Root<'_>)) {
        let theme = self.theme;
        let r = egui::Rect::from_min_size(
            egui::pos2(rect[0], rect[1]),
            egui::vec2(rect[2].max(1.0), rect[3].max(1.0)),
        );
        let clip = r.intersect(self.ui.clip_rect());
        self.ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.set_clip_rect(clip);
            let mut root = Root {
                ui,
                theme,
                bounds: r,
                desk: Some(Desk { left: r.left(), right: r.right(), y: r.top() }),
            };
            add(&mut root);
        });
    }

    /// 一块**限定宽度与左边距**的竖栏（pt）。
    ///
    /// 根 `Ui` 是整屏的，直接往里塞控件会横着铺满整屏、把 3D 视图压成一条缝。
    /// 案例的面板（左栏参数、右栏场景）都是「从 x 开始、宽 w」的一块，所以这里给一条
    /// 显式的竖栏：`x` 用空格顶，宽度用 `set_max_width` 夹，里面的控件按竖排流。
    pub fn column(&mut self, x: f32, y: f32, width: f32, add: impl FnOnce(&mut Root<'_>)) {
        let theme = self.theme;
        if y > 0.0 {
            self.ui.add_space(y);
        }
        self.ui.horizontal(|ui| {
            if x > 0.0 {
                ui.add_space(x);
            }
            ui.vertical(|ui| {
                // 宽度必须**定死**（不是 max）：横向容器里的竖栏默认拿到「刚刚够」的宽度，
                // 滑条会缩成一个小圆点、滚动区只放得下一行。
                ui.set_width(width);
                let bounds = ui.max_rect();
                let mut root = Root {
                    ui,
                    theme,
                    bounds,
                    desk: None,
                };
                add(&mut root);
            });
        });
    }

    /// 指定颜色的文字。
    pub fn label_colored(&mut self, text: &str, color: geom23_core::math::color::Color) {
        self.ui.colored_label(to_color32(color), text);
    }

    /// 标题级文字。
    pub fn heading(&mut self, text: &str) {
        self.ui.heading(text);
    }

    /// 按钮。返回本帧是否被点击。
    pub fn button(&mut self, text: &str) -> bool {
        self.ui.button(text).clicked()
    }

    /// 一段文字按 `theme.font_sm` 量出来的宽（pt）。
    ///
    /// 给「宽度由标题自己定」的控件用：底部停靠条上那颗最小化标签，写「场景」是 2 字、
    /// 写「geom23 · 编辑模式」是 10 字，宽度写死就会一半挤一半空。
    pub fn text_width_sm(&self, text: &str) -> f32 {
        self.ui
            .painter()
            .layout_no_wrap(
                text.to_owned(),
                FontId::proportional(self.theme.font_sm),
                to_color32(self.theme.text),
            )
            .size()
            .x
    }

    /// **底部停靠条上的一颗标签**（一扇被最小化的窗）：底板 + 标题 + 右端一枚上折小箭头。
    /// `rect` 是它的整块矩形（pt，绝对坐标）；返回本帧是否被点（点了就该把那扇窗还原）。
    ///
    /// 为什么是 SDK 的原语而不是调用方自己画：`Root` 的画笔与主题是私有的，调用方拿不到
    /// 颜色和圆角；更重要的是换 ArkUI 时这颗标签也得跟着换实现，不能各画一套。
    pub fn dock_tab(&mut self, rect: [f32; 4], label: &str) -> bool {
        let theme = self.theme;
        let r = egui::Rect::from_min_size(
            egui::pos2(rect[0], rect[1]),
            Vec2::new(rect[2].max(1.0), rect[3].max(1.0)),
        );
        let resp = self
            .ui
            .interact(r, egui::Id::unique(("geom23-dock-tab", label)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let visual = if resp.hovered() {
            WidgetVisual::Hovered
        } else {
            WidgetVisual::Normal
        };
        let pal = theme.palette(visual);
        let painter = self.ui.painter().with_clip_rect(r);
        painter.rect_filled(r, corner(theme.radius_sm), to_color32(pal.background));
        painter.rect_stroke(
            r,
            corner(theme.radius_sm),
            Stroke::new(theme.border_width.max(1.0), to_color32(theme.border)),
            egui::StrokeKind::Inside,
        );
        // 标题左内边距 10，右侧留 18 给箭头：文字超宽也只会被裁在标签里（clip 已经收到 r）。
        painter.text(
            egui::pos2(r.left() + 10.0, r.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(theme.font_sm),
            to_color32(pal.text),
        );
        let c = egui::pos2(r.right() - 11.0, r.center().y + 1.5);
        let s = 3.5;
        painter.line_segment(
            [egui::pos2(c.x - s, c.y + s * 0.6), egui::pos2(c.x, c.y - s * 0.6)],
            Stroke::new(1.2, to_color32(theme.text_weak)),
        );
        painter.line_segment(
            [egui::pos2(c.x, c.y - s * 0.6), egui::pos2(c.x + s, c.y + s * 0.6)],
            Stroke::new(1.2, to_color32(theme.text_weak)),
        );
        resp.clicked()
    }

    /// 分隔线。
    pub fn separator(&mut self) {
        self.ui.separator();
    }

    /// 竖直留白，单位逻辑点。
    ///
    /// 工作台排版里只推进游标（不占 `Ui` 的空间），流式排版里才真的塞给 egui。
    pub fn add_space(&mut self, amount: f32) {
        if self.desk.is_some() {
            self.desk().y += amount;
        } else {
            self.ui.add_space(amount);
        }
    }

    /// 剩余可用空间（逻辑点）。
    /// 整个可用画布多大（pt）：浮窗自动排格、面板默认落点都要它。
    ///
    /// 与 `available_size` 的区别：那个是**排版游标的剩余量**（会随已画内容变），这个是窗口的
    /// **总可用尺寸**（与已画多少无关）。案例自己算不了（`Frame::scale()` 未必等于 UI 的缩放），
    /// 所以由后端给——换 ArkUI 时同样由它的后端给。
    pub fn screen_size(&self) -> [f32; 2] {
        let r = self.ui.ctx().content_rect();
        [r.width(), r.height()]
    }

    pub fn available_size(&self) -> [f32; 2] {
        let v = self.ui.available_size();
        [v.x, v.y]
    }

    /// 本帧键盘是否被输入框接管（焦点在某个 `text_field` 里）。
    ///
    /// 案例的快捷键必须在**没接管**时才认：否则往「立方体数量」里打 `1`、`2`，
    /// 会顺手把执行链切到 CPU / GLES——输入框和全局热键抢同一批按键。
    pub fn wants_keyboard(&self) -> bool {
        // 这一版 egui 只有 `Memory::focused()`（哪一帧的 `TextEdit` 拿到焦点），
        // 没有更高层的 `wants_keyboard_input`——判定口径一样：有焦点就等于键归控件。
        self.ui.ctx().memory(|m| m.focused().is_some())
    }

    // ---- 其余原语 ----
    //
    // 每个都返回「本帧用户做了什么」，不返回控件对象：调用方拿不到 egui 类型，
    // 也就没法在闭包外面继续持有它——这正是隔离能守住的原因。

    /// 小号按钮。返回本帧是否被点击。
    pub fn small_button(&mut self, text: &str) -> bool {
        self.ui.small_button(text).clicked()
    }

    /// 可选中项（列表行、工具按钮）。返回本帧是否被点击。
    ///
    /// `selected` 是**状态**，不由控件自己记：状态归调用方的 `ViewState`，
    /// 控件只负责画成选中样并上报点击。
    pub fn selectable(&mut self, text: &str, selected: bool) -> bool {
        self.ui.selectable_label(selected, text).clicked()
    }

    /// 复选框。返回本帧是否被点击（不只是值有没有变）。
    pub fn checkbox(&mut self, checked: &mut bool, text: &str) -> bool {
        self.ui.checkbox(checked, text).clicked()
    }

    /// 拖动条。返回本帧值是否变化。`min > max` 时按两者交换处理，
    /// 不让 egui 的区间断言炸在用户手里。
    pub fn slider(&mut self, value: &mut f32, min: f32, max: f32) -> bool {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        if lo == hi {
            *value = lo;
            return false;
        }
        self.ui
            .add(egui::Slider::new(value, lo..=hi).show_value(false))
            .changed()
    }

    /// 单行文本框。返回本帧内容是否变化。输入法、选区、光标由平台层负责。
    pub fn text_edit(&mut self, text: &mut String) -> bool {
        self.ui.text_edit_singleline(text).changed()
    }

    /// 横向排布。
    pub fn horizontal(&mut self, add: impl FnOnce(&mut Root<'_>)) {
        let theme = self.theme;
        self.ui.horizontal(|ui| {
            let bounds = ui.max_rect();
            add(&mut Root {
                ui,
                theme,
                bounds,
                desk: None,
            })
        });
    }

    /// 纵向排布。
    pub fn vertical(&mut self, add: impl FnOnce(&mut Root<'_>)) {
        let theme = self.theme;
        self.ui.vertical(|ui| {
            let bounds = ui.max_rect();
            add(&mut Root {
                ui,
                theme,
                bounds,
                desk: None,
            })
        });
    }

    /// 分组标题（工作台版）：高 14，纯文字，**不带三角**——设计稿上组头就是一行字。
    ///
    /// 不自绘折叠箭头：稿上没有箭头，画出来就是多一个元素；点击仍然切换展开/收起，
    /// 只是不给视觉提示，保持稿面的干净。
    pub fn section(&mut self, header: &str, default_open: bool, add: impl FnOnce(&mut Root<'_>)) {
        let rect = self.advance(14.0);
        let id = egui::Id::unique(("section", header));
        let mut open = self
            .ui
            .data(|d| d.get_temp::<bool>(id))
            .unwrap_or(default_open);
        let resp = self
            .ui
            .interact(rect, id.with("hit"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            open = !open;
            self.ui.data_mut(|d| d.insert_temp(id, open));
        }
        let cy = rect.center().y;
        self.ui.painter().text(
            egui::pos2(rect.left(), cy),
            Align2::LEFT_CENTER,
            header,
            FontId::proportional(self.theme.font_md),
            to_color32(self.theme.text),
        );
        if open {
            add(self);
        }
    }

    /// 可折叠分组。`default_open` 只对第一次出现的 id 生效；
    /// 要让开合状态跟 `ViewState` 走，用 `selectable` 那套显式状态，别依赖控件记忆。
    pub fn collapsing(
        &mut self,
        header: &str,
        default_open: bool,
        add: impl FnOnce(&mut Root<'_>),
    ) {
        let theme = self.theme;
        egui::CollapsingHeader::new(header)
            .default_open(default_open)
            .show(self.ui, |ui| {
                let bounds = ui.max_rect();
                add(&mut Root {
                    ui,
                    theme,
                    bounds,
                    desk: None,
                })
            });
    }

    /// 纵向滚动区。内容超出可用高度时出现滚动条。
    pub fn scroll(&mut self, add: impl FnOnce(&mut Root<'_>)) {
        let theme = self.theme;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(self.ui, |ui| {
                let bounds = ui.max_rect();
                add(&mut Root {
                    ui,
                    theme,
                    bounds,
                    desk: None,
                })
            });
    }

    // ---- 工作台原语 ----
    //
    // 设计稿（`geom23UI/左边栏.svg`）那套观感：炭灰底、填充块按钮、靛蓝主色。
    // 原语只描述「一块多大、选中没有、点了没点」，颜色全部取自 `Theme::studio()`，
    // 调用处不许出现色值——换皮肤只改主题。

    /// 性能读数浮层：一块黑色 80% 圆角 4 的板，四周 12 pt 内边距，字是 12 pt。
    ///
    /// 字有两档浓度：正文读数白 70%，提示行（如「1：CPU ｜ 2：Vulkan」）白 40%——
    /// 提示不是读数，压深一档才不会被当成一项数据读（[`CardLine::weak`]）。
    ///
    /// 底板**铺满调用方给的整块矩形**：面板像素贴回时是「整块压底板色」，
    /// 底板只按文字宽画的话，右边会露出一条灰（面板底色），和黑卡片接不上。
    pub fn hud_card(&mut self, lines: &[CardLine]) {
        if lines.is_empty() {
            return;
        }
        let panel = self.bounds;
        let pad = 12.0;
        let line_h = 16.0;
        let font = FontId::proportional(12.0);
        let avail = (panel.width() - pad * 2.0).max(40.0);
        // 两档浓度：正文白 70%，提示行白 40%（提示不是读数，压深一档）。
        let strong = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 178);
        let weak = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 102);
        // 每行只排一次（旧写法先 `fit` 量一趟、再 `painter.text` 排一趟，读数卡 8 行 = 16 趟）。
        let galleys: Vec<_> = lines
            .iter()
            .map(|l| {
                let tint = if l.weak { weak } else { strong };
                self.line_galley(&l.text, &font, tint, avail)
            })
            .collect();
        let painter = self.ui.painter();
        // 黑 80%：`from_rgba_unmultiplied(0,0,0,204)`——底下的 3D 还能透出 20%。
        painter.rect_filled(
            panel,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(0, 0, 0, 204),
        );
        for (i, galley) in galleys.into_iter().enumerate() {
            let y = panel.top() + pad + line_h * i as f32 + line_h * 0.5;
            let tint = if lines[i].weak { weak } else { strong };
            painter.galley(
                egui::pos2(panel.left() + pad, y - galley.size().y * 0.5),
                galley,
                tint,
            );
        }
    }

    /// 内容框：把左沿右沿各内缩 `x`，之后所有原语都落在这条竖带里。
    ///
    /// 整个工作台排版是「游标 + 绝对矩形」：没有 egui 的流式累加，所以左右边距
    /// 每一行都严格是同一个 `x`，往上往下也不会因为控件自带内边距而错开。
    ///
    /// 这里同时做两件事：把绘制裁到面板矩形内（参数行数随小类变化，比设计稿多时
    /// 不该画到面板外面去），以及接滚轮纵向滚动——面板高度固定，内容只能滚。
    pub fn pad(&mut self, x: f32, add: impl FnOnce(&mut Root<'_>)) {
        let panel = self.bounds;
        self.ui.set_clip_rect(panel);
        // 左右两栏是同一帧里的两个 `Ui`，滚动量按面板左上角分开记。
        let id = egui::Id::unique((
            "desk-scroll",
            panel.left() as i32,
            panel.top() as i32,
            panel.width() as i32,
        ));
        // 滚动量分两份记：
        // * `target`：用户想去哪（滚轮一次加满，**不因「本帧还不知道内容多高」被丢掉**）；
        // * `off`：本帧真正用来排版的上移量，按上一帧量到的内容高夹住。
        // 只用一个值、边夹边丢的做法会让「一次滚十格」在首帧被夹成 0，整段滚动丢失
        // （实测：滚到底只前进一行）。
        let mut target = self
            .ui
            .data(|d| d.get_temp::<f32>(id.with("target")))
            .unwrap_or(0.0);
        // 上限用上一帧量到的内容总高：本帧内容还没排，只能先拿旧值夹住。
        let max_off = self
            .ui
            .data(|d| d.get_temp::<f32>(id.with("max")))
            .unwrap_or(0.0);
        if self.ui.rect_contains_pointer(panel) {
            // 直接扫本帧的滚轮事件，不走 `smooth_scroll_delta`：后者是「几帧慢慢吐」的量，
            // 而本程序空闲时不重绘（CPU 档一帧 300ms），吐不完的余量会被丢掉。
            let mut dy = 0.0;
            self.ui.input(|i| {
                for e in &i.events {
                    if let egui::Event::MouseWheel { unit, delta, .. } = e {
                        dy += match unit {
                            // 一格 = 48 pt，与 egui 默认的行滚动速度同一量级。
                            MouseWheelUnit::Line => delta.y * 48.0,
                            MouseWheelUnit::Point => delta.y,
                            MouseWheelUnit::Page => delta.y * 400.0,
                        };
                    }
                }
            });
            if dy != 0.0 {
                target -= dy;
            }
        }
        let off = target.max(0.0).min(max_off);
        self.ui.data_mut(|d| d.insert_temp(id, off));
        {
            let d = self.desk();
            d.left += x;
            d.right -= x;
            d.y -= off;
        }
        add(self);
        // 排完之后才知道内容有多高：记下来给下一帧夹滚动上限，并把目标量收敛进合法区间
        // （超出的部分不是「留着下次滚」，而是本来就滚不动）。
        let content_h = self.desk().y + off - panel.top();
        let max = (content_h - panel.height()).max(0.0);
        self.ui.data_mut(|d| {
            d.insert_temp(id.with("max"), max);
            d.insert_temp(id.with("target"), target.clamp(0.0, max));
        });
        if std::env::var("GEOM23_SCROLL_DEBUG").is_ok() {
            eprintln!(
                "ui: pad left={:.0} content_h={content_h:.1} panel_h={:.1} max={max:.1} off={off:.1} target={target:.1}",
                panel.left(),
                panel.height()
            );
        }
    }

    /// 取（必要时建立）游标。首次建立时以**这块面板的矩形**为框（见 `Root::bounds`）。
    fn desk(&mut self) -> &mut Desk {
        if self.desk.is_none() {
            let r = self.bounds;
            self.desk = Some(Desk {
                left: r.left(),
                right: r.right(),
                y: r.top(),
            });
        }
        // 上面刚保证过是 Some，这里 unwrap 不会炸。
        self.desk.as_mut().unwrap()
    }

    /// 向下推进 `h`，并返回这一块占的矩形（宽度就是内容宽）。
    fn advance(&mut self, h: f32) -> egui::Rect {
        let d = self.desk();
        let rect = egui::Rect::from_min_size(
            egui::pos2(d.left, d.y),
            Vec2::new((d.right - d.left).max(1.0), h),
        );
        d.y += h;
        rect
    }

    /// 内容区的左右沿（给需要自己算列宽的原语用）。
    fn span(&mut self) -> (f32, f32) {
        let d = self.desk();
        (d.left, d.right)
    }

    /// 顶部拖动把手：一条 #1A1919 的顶条 + 三根居中短线，整块高 13。
    ///
    /// 顶条是设计稿里贯穿面板宽的那条深色带，不属于任何控件，所以画在这里；
    /// 短线颜色是 `#D9D9D9` 取 15% 透明度。
    pub fn grip(&mut self) {
        let rect = self.advance(13.0);
        let painter = self.ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgb(0x1A, 0x19, 0x19),
        );
        let color = Color32::from_rgba_unmultiplied(0xD9, 0xD9, 0xD9, 38);
        // 稿上把手不是正中：右栏 371 宽，三条线在 x 190..202（中心 196，面板中心 185.5），
        // 左栏 253 宽同理偏右 9.5。统一按「中心 +10 起 12 宽」画，两栏都对得上。
        let cx = rect.center().x + 10.0;
        for i in 0..3 {
            let y = rect.top() + 4.5 + i as f32 * 2.0;
            painter.hline(cx - 6.0..=cx + 6.0, y, Stroke::new(1.0, color));
        }
    }

    /// 品牌行：logo 位图 + 产品名，两者垂直居中于同一条 40 pt 高的行内。
    ///
    /// logo 用设计给的原图（`03_geom23_demo/aseets/geom23.png`，米色圆角底 + 红块马头），
    /// 不再自绘——自绘那版只在拿不到原图时用得上，色差一眼能看出来。
    /// 传 `None` 时退回自绘的简化标记，方便没带资源的场景（测试、探针）。
    pub fn brand(&mut self, logo: Option<Bitmap<'_>>, title: &str, mark: f32) {
        let theme = self.theme;
        let rect = self.advance(mark);
        let painter = self.ui.painter();
        let mark_rect = egui::Rect::from_min_size(rect.min, Vec2::splat(mark));
        match logo.and_then(|bmp| logo_texture(self.ui.ctx(), bmp)) {
            Some(tex) => {
                painter.image(
                    tex.id(),
                    mark_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => paint_mark(painter, mark_rect),
        }
        // 设计稿：logo 右边距 20（logo 右沿 52、标题起 72）。
        painter.text(
            egui::pos2(mark_rect.right() + 20.0, rect.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(theme.font_lg),
            to_color32(theme.text),
        );
    }

    /// 区块小标题（「渲染器 / 大类 / 参数」这一层）。块高固定 13，色 `#727272`。
    pub fn label_small(&mut self, text: &str) {
        self.text_line(text, self.theme.font_sm, self.dim(), 13.0);
    }

    /// 设计稿里区块小标题用的灰（左栏量到的主色 `#727272`）。
    fn dim(&self) -> geom23_core::math::color::Color {
        geom23_core::math::color::Color::from_hex(0x727272)
    }

    /// 属性名那一列的灰（右栏量到的主色 `#989898`，比左栏区块标题亮一档）。
    fn key_gray(&self) -> geom23_core::math::color::Color {
        geom23_core::math::color::Color::from_hex(0x989898)
    }

    /// 面板标题（「属性」这一层）：字号与正文相同、颜色更亮，块高同样 13。
    pub fn title(&mut self, text: &str) {
        self.text_line(text, self.theme.font_md, self.theme.text, 13.0);
    }

    /// 一行文字（左对齐、垂直居中、块高精确给死）。
    ///
    /// 不用 `Ui::label`：label 的高度是「字号 × 行高」，会给每行多出几像素，
    /// 一屏十行走下来就和设计稿错开一整行。
    ///
    /// **一次排版**：量宽与绘制共用同一块 galley。旧写法先 `layout_no_wrap` 量一次、再
    /// `painter.text` 排一次，每行两趟（每趟都是一次 `LayoutJob` 构造 + 哈希 + 查缓存 +
    /// 一个 `String` 拷贝）；一扇面板 40 行就是 80 趟，这是「排版」那一栏的主要来源。
    fn text_line(&mut self, text: &str, size: f32, color: geom23_core::math::color::Color, h: f32) {
        let rect = self.advance(h);
        let font = FontId::proportional(size);
        let tint = to_color32(color);
        let galley = self.line_galley(text, &font, tint, rect.width());
        let pos = egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5);
        self.ui.painter().galley(pos, galley, tint);
    }

    /// 一行文字的 galley：**只排一次**，超宽才换成截断版（`…` 结尾）。
    ///
    /// 这是全界面最热的一条路：一扇面板 40 行、4 Hz 重画，每行多排一趟就是多 40 趟
    /// `LayoutJob` 构造 + 哈希 + 查缓存 + `String` 拷贝。
    fn line_galley(
        &self,
        text: &str,
        font: &FontId,
        color: Color32,
        width: f32,
    ) -> std::sync::Arc<egui::Galley> {
        let painter = self.ui.painter();
        let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
        // 超宽才截断：设计稿里这一列是「一行读完」，宁可少几个字，
        // 也不能让文字顶穿右内边距（那是唯一会破坏左右边距的地方）。
        if galley.size().x > width {
            painter.layout_no_wrap(self.fit(text, font, width), font.clone(), color)
        } else {
            galley
        }
    }

    /// 按可用宽度把一行文字截成 `…` 结尾。`n` 很小（十几个字），二分不值得。
    fn fit(&self, text: &str, font: &FontId, width: f32) -> String {
        let measure = |s: &str| {
            self.ui
                .painter()
                .layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
        };
        if measure(text) <= width {
            return text.to_owned();
        }
        let mut out = String::new();
        for ch in text.chars() {
            let mut probe = out.clone();
            probe.push(ch);
            probe.push('…');
            if measure(&probe) > width {
                break;
            }
            out.push(ch);
        }
        out.push('…');
        out
    }

    /// 两列只读行：左标签（`#989898`、定宽 64）+ 右值（白）。块高 28（设计稿行距）。
    pub fn row_kv(&mut self, label: &str, value: &str) {
        let theme = self.theme;
        let rect = self.advance(28.0);
        let painter = self.ui.painter();
        painter.text(
            egui::pos2(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(theme.font_sm),
            to_color32(self.key_gray()),
        );
        painter.text(
            egui::pos2(rect.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            value,
            FontId::proportional(theme.font_sm),
            to_color32(theme.text),
        );
    }

    /// 右对齐的小按钮（设计稿里三轴后面那颗「重置」）。返回本帧是否被点击。
    ///
    /// 右沿永远贴内容区右沿：`pad` 给的是同一条右边界，所以整列按钮右侧严丝合缝。
    pub fn row_button(&mut self, label: &str, width: f32) -> bool {
        let theme = self.theme;
        let rect = self.advance(20.0);
        let btn = egui::Rect::from_min_size(
            egui::pos2(rect.right() - width, rect.top()),
            Vec2::new(width, 20.0),
        );
        let resp = self
            .ui
            .interact(btn, egui::Id::unique(("row-btn", label)), Sense::click());
        let visual = if resp.hovered() {
            WidgetVisual::Hovered
        } else {
            WidgetVisual::Normal
        };
        let pal = theme.palette(visual);
        let painter = self.ui.painter();
        painter.rect_filled(btn, corner(theme.radius_sm), to_color32(pal.background));
        painter.text(
            btn.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(theme.font_sm),
            to_color32(pal.text),
        );
        resp.clicked()
    }

    /// 一条细线分隔，宽度就是内容区宽度。
    pub fn divider(&mut self) {
        let rect = self.advance(1.0);
        // 设计稿：`fill="white" fill-opacity="0.1"`——是 10% 白叠在底上，不是实色。
        self.ui.painter().hline(
            rect.left()..=rect.right(),
            rect.center().y,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x1A)),
        );
    }

    /// 一行普通文字（白色），块高给死。
    pub fn info_line(&mut self, text: &str, h: f32) {
        self.text_line(text, self.theme.font_sm, self.theme.text, h);
    }

    /// **可折叠的分组头**（设计稿的 `▾ 展开收起模块`）：三角 + 组名，整行可点。返回本帧是否被点。
    ///
    /// 为什么不用 egui 的 `CollapsingHeader`：面板里所有块都由 [`Root::pad`] 的游标绝对定位，
    /// 而 `CollapsingHeader` 自带一套流式布局，插进来会把后面的行全顶到左上角。
    /// 这里只占一行 22 pt：三角 8×8（白 70%）、间隔 8、组名 13 pt（白 70%，超宽截断加 `…`）。
    /// 折叠状态**不归这里**——调用方自己记（面板里存在 `Panel::folded`），本原语只画当前态并报点击。
    pub fn fold_header(&mut self, text: &str, open: bool) -> bool {
        const H: f32 = 22.0;
        const TRI: f32 = 4.0;
        const TEXT_DX: f32 = 16.0;
        let theme = self.theme;
        let rect = self.advance(H);
        let resp = self
            .ui
            .interact(
                rect,
                egui::Id::unique(("fold-header", text)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let ink = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xB3);
        let cy = rect.center().y;
        let cx = rect.left() + TRI + 1.0;
        let points = if open {
            vec![
                egui::pos2(cx - TRI, cy - TRI * 0.6),
                egui::pos2(cx + TRI, cy - TRI * 0.6),
                egui::pos2(cx, cy + TRI * 0.8),
            ]
        } else {
            vec![
                egui::pos2(cx - TRI * 0.6, cy - TRI),
                egui::pos2(cx - TRI * 0.6, cy + TRI),
                egui::pos2(cx + TRI * 0.8, cy),
            ]
        };
        let font = FontId::proportional(theme.font_md);
        let label = self.fit(text, &font, rect.width() - TEXT_DX);
        let painter = self.ui.painter();
        painter.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
        painter.text(
            egui::pos2(rect.left() + TEXT_DX, cy),
            Align2::LEFT_CENTER,
            label,
            font,
            ink,
        );
        resp.clicked()
    }

    /// 颜色行：左标签 + 右侧色块 + 色值。返回是否被点（点了换下一色）。
    ///
    /// 颜色不是滑条也不是普通按钮：稿上材质组的「基础色」就该是一块能看见的颜色，
    /// 只写个「基础色」按钮会把颜色藏起来，用户看不出当前是什么色。
    pub fn color_row(&mut self, label: &str, hex: &str) -> bool {
        let theme = self.theme;
        let (left, right) = self.span();
        let band = self.advance(28.0);
        let swatch = egui::Rect::from_min_size(
            egui::pos2(right - 26.0, band.center().y - 8.0),
            Vec2::new(26.0, 16.0),
        );
        let resp = self
            .ui
            .interact(
                swatch,
                egui::Id::unique(("color-row", label)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let painter = self.ui.painter();
        painter.text(
            egui::pos2(left, band.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(theme.font_sm),
            to_color32(theme.text),
        );
        painter.text(
            egui::pos2(right - 32.0, band.center().y),
            Align2::RIGHT_CENTER,
            hex,
            FontId::proportional(theme.font_sm),
            to_color32(self.key_gray()),
        );
        painter.rect_filled(swatch, corner(theme.radius_sm), hex_color(hex));
        resp.clicked()
    }

    /// 两列等宽按钮（设计稿「增加球 N / 删除球 B」那一行）。返回被点的是第几颗。
    ///
    /// 稿上两列各 165.5 宽、中间隔 14（347 - 165.5×2 = 16，含两侧描边），高 23.25，圆角 3.5。
    pub fn pair_buttons(&mut self, a: (&str, bool), b: (&str, bool), h: f32) -> Option<usize> {
        let theme = self.theme;
        let (left, right) = self.span();
        let band = self.advance(h);
        let gap = 14.0;
        let w = ((right - left) - gap) / 2.0;
        let mut hit = None;
        for (i, (label, enabled)) in [a, b].iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                egui::pos2(left + i as f32 * (w + gap), band.top()),
                Vec2::new(w, h),
            );
            if block(self.ui, theme, rect, label, false, *enabled) {
                hit = Some(i);
            }
        }
        hit
    }

    /// 一根近黑底的输入框（设计稿「输入名称」那一格）：左对齐文字、全宽、高 25、描边 `#4D4C4C`。
    ///
    /// 只画外观，不接管键盘：改名仍然走案例自己的文字输入（`World::input_text`），
    /// 面板只负责把当前名字摆在框里。
    pub fn field(&mut self, text: &str) {
        let theme = self.theme;
        let rect = self.advance(25.0);
        let painter = self.ui.painter();
        painter.rect(
            rect,
            corner(theme.radius_md),
            Color32::from_rgb(0x0D, 0x0D, 0x0D),
            Stroke::new(1.0, Color32::from_rgb(0x4D, 0x4C, 0x4C)),
            egui::StrokeKind::Inside,
        );
        let shown = self.fit(
            text,
            &FontId::proportional(theme.font_sm),
            rect.width() - 16.0,
        );
        painter.text(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            shown,
            FontId::proportional(theme.font_sm),
            to_color32(theme.text),
        );
    }

    /// 单行输入框（**可编辑**），外观与 [`Self::field`] 同一套：槽位由游标给死、宽度就是内容宽。
    ///
    /// 为什么需要它：`text_edit` 是纯 egui 布局的控件，放进 `panel` / `desk` 这类
    /// **绝对定位**的面板里会跑到面板左上角去（egui 的游标每帧从面板头开始），
    /// 而 `field` 只画外观、不接键盘。本方法把「外观 + 键盘」装进同一个由 `advance` 定死的槽里，
    /// 于是输入框能和它上下的滑条严格对齐。
    pub fn text_field(&mut self, text: &mut String) -> bool {
        let theme = self.theme;
        let rect = self.advance(25.0);
        let mut changed = false;
        self.ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                let dark = Color32::from_rgb(0x0D, 0x0D, 0x0D);
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.inactive.bg_fill = dark;
                widgets.inactive.weak_bg_fill = dark;
                widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x4D, 0x4C, 0x4C));
                widgets.hovered.bg_fill = to_color32(theme.surface_alt);
                changed = ui
                    .add_sized(
                        [rect.width(), 25.0],
                        egui::TextEdit::singleline(text)
                            .font(FontId::proportional(theme.font_sm))
                            .text_color(to_color32(theme.text))
                            .margin(egui::Margin::symmetric(8, 4)),
                    )
                    .changed();
            },
        );
        changed
    }

    /// 三轴输入行（设计稿「位置 x 0.00 y 0.00 z 0.00 重置」）：标签 + 三个窄框 + 右对齐按钮。
    ///
    /// 稿上量（371 宽、内容 x 13..359）：标签列 86.7，三只框各 49×25、间距 27、
    /// 圆角 4.5、底 `#0D0D0D` 描边 `#4D4C4C`，右侧「重置」49×25 `#404040`。
    ///
    /// 返回 `(被点的轴, 是否点了重置)`；轴 0/1/2 = x/y/z。框里的值只显示，
    /// 拖值靠左栏或视口，这里不接键盘——和右栏其余控件同一条规矩：只出数据不出输入法。
    pub fn axis_row(&mut self, label: &str, values: [&str; 3]) -> (Option<usize>, bool) {
        let theme = self.theme;
        let (left, right) = self.span();
        let band = self.advance(32.0);
        let box_h = 25.0;
        let top = band.center().y - box_h / 2.0;
        // 稿上是 371 宽的总排布（86.7 + 49×3 + 27×2 + 49）。面板窄到 260（内容 236）时
        // 这一串会顶出右沿，所以先按**可用宽**折一次：宽够了原样照稿，窄了先让间距、再让标签列，
        // 三个框与「重置」保底 34 / 42——字号与圆角**不跟着缩**（缩字就成另一套样式了）。
        let avail = (right - left).max(200.0);
        let wide = avail >= 341.0;
        let reset_w = if wide { 49.0 } else { 42.0 };
        let gap = if wide {
            27.0
        } else {
            ((avail - 86.7 - 49.0 * 3.0 - reset_w) / 2.0).clamp(6.0, 27.0)
        };
        let label_w = if wide {
            86.7
        } else {
            (avail * 0.21).clamp(52.0, 86.7)
        };
        let box_w = ((avail - label_w - reset_w - gap * 2.0) / 3.0).max(34.0);
        let mut clicked = None;
        let painter = self.ui.painter();
        painter.text(
            egui::pos2(left, band.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(theme.font_sm),
            to_color32(self.key_gray()),
        );
        for (i, value) in values.iter().enumerate() {
            let x = left + label_w + i as f32 * (box_w + gap);
            let rect = egui::Rect::from_min_size(egui::pos2(x, top), Vec2::new(box_w, box_h));
            let painter = self.ui.painter();
            painter.rect(
                rect,
                corner(theme.radius_md),
                Color32::from_rgb(0x0D, 0x0D, 0x0D),
                Stroke::new(1.0, Color32::from_rgb(0x4D, 0x4C, 0x4C)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                egui::pos2(rect.left() + 5.0, rect.center().y),
                Align2::LEFT_CENTER,
                ["x", "y", "z"][i],
                FontId::proportional(theme.font_sm),
                to_color32(self.dim()),
            );
            painter.text(
                egui::pos2(rect.right() - 5.0, rect.center().y),
                Align2::RIGHT_CENTER,
                *value,
                FontId::proportional(theme.font_sm),
                to_color32(theme.text),
            );
            let resp = self
                .ui
                .interact(rect, egui::Id::unique(("axis", label, i)), Sense::click());
            if resp.clicked() {
                clicked = Some(i);
            }
        }
        let reset =
            egui::Rect::from_min_size(egui::pos2(right - reset_w, top), Vec2::new(reset_w, box_h));
        let resp = self.ui.interact(
            reset,
            egui::Id::unique(("axis-reset", label)),
            Sense::click(),
        );
        let visual = if resp.hovered() {
            WidgetVisual::Hovered
        } else {
            WidgetVisual::Normal
        };
        let pal = theme.palette(visual);
        let painter = self.ui.painter();
        painter.rect_filled(reset, corner(theme.radius_md), to_color32(pal.background));
        painter.text(
            reset.center(),
            Align2::CENTER_CENTER,
            "重置",
            FontId::proportional(theme.font_sm),
            to_color32(pal.text),
        );
        (clicked, resp.clicked())
    }

    /// 一行等宽方块按钮。`items` = `(文案, 选中, 可用)`；返回本帧被点的下标。
    pub fn tiles(
        &mut self,
        items: &[(&str, bool, bool)],
        w: f32,
        h: f32,
        gap: f32,
    ) -> Option<usize> {
        let (left, _) = self.span();
        let row = self.advance(h);
        let mut hit = None;
        for (i, (label, selected, enabled)) in items.iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                egui::pos2(left + i as f32 * (w + gap), row.top()),
                Vec2::new(w, h),
            );
            if block(self.ui, self.theme, rect, label, *selected, *enabled) {
                hit = Some(i);
            }
        }
        hit
    }

    /// 网格方块按钮，每行 `cols` 颗。返回被点的下标（按 `items` 顺序）。
    pub fn grid(
        &mut self,
        items: &[(&str, bool, bool)],
        cols: usize,
        w: f32,
        h: f32,
        gap: f32,
    ) -> Option<usize> {
        let theme = self.theme;
        let cols = cols.max(1);
        let (left, _) = self.span();
        let mut hit = None;
        for (row, chunk) in items.chunks(cols).enumerate() {
            let band = self.advance(h);
            for (c, (label, selected, enabled)) in chunk.iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    egui::pos2(left + c as f32 * (w + gap), band.top()),
                    Vec2::new(w, h),
                );
                if block(self.ui, theme, rect, label, *selected, *enabled) {
                    hit = Some(row * cols + c);
                }
            }
            if row + 1 < items.len().div_ceil(cols) {
                self.add_space(gap);
            }
        }
        hit
    }

    /// 下拉框。`current` 是当前文案，`items` = `(文案, 可用)`；返回被选中的下标。
    ///
    /// 外观按设计稿：收起态是近黑底（`#0D0D0D`）+ 圆角。这里只改常态填充色，
    /// 作用域只在这一颗控件上，不影响别处。位置由游标给死，宽度就是内容宽。
    pub fn combo(
        &mut self,
        id: &str,
        width: f32,
        current: &str,
        items: &[(&str, bool)],
    ) -> Option<usize> {
        let theme = self.theme;
        let mut picked = None;
        let rect = self.advance(25.0);
        let dark = Color32::from_rgb(0x0D, 0x0D, 0x0D);
        let slot = egui::Rect::from_min_size(rect.min, Vec2::new(width, rect.height()));
        self.ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(slot)
                .layout(egui::Layout::left_to_right(egui::Align::Min)),
            |ui| {
                // 收起态高度固定 25（设计稿 161..186 / 238..263 都是 25）。
                ui.spacing_mut().interact_size.y = 25.0;
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.inactive.bg_fill = dark;
                widgets.inactive.weak_bg_fill = dark;
                widgets.hovered.bg_fill = to_color32(theme.surface_alt);
                egui::ComboBox::from_id_salt(id)
                    .width(width)
                    .selected_text(
                        RichText::new(current)
                            .size(theme.font_md)
                            .color(to_color32(theme.text)),
                    )
                    .show_ui(ui, |ui| {
                        for (i, (label, enabled)) in items.iter().enumerate() {
                            let is_current = *label == current;
                            if ui
                                .add_enabled(*enabled, egui::Button::selectable(is_current, *label))
                                .clicked()
                            {
                                picked = Some(i);
                            }
                        }
                    });
            },
        );
        picked
    }

    /// 参数行：左标签 + 细轨道 + 右值。
    ///
    /// `track_dx` / `track_w` 是轨道的左偏移与宽度，**由设计稿量出来当参数传**：
    /// 左栏轨道 x 93..236（面板左沿起 82、宽 143），右栏环境光 74..300（61 / 226）、
    /// 材质 81..307（68 / 226）。写死一套数字会让两栏里必有一栏偏几像素。
    ///
    /// 轨道是自己画的而不是 `egui::Slider`：Slider 自带一圈内边距和手柄，
    /// 画出来比设计稿（4 pt 细条、蓝底白心圆点）胖一圈，横向还会缩进几个像素。
    pub fn slider_row(
        &mut self,
        label: &str,
        value: &mut f32,
        min: f32,
        max: f32,
        text: &str,
        row_h: f32,
        track_dx: f32,
        track_w: f32,
    ) -> bool {
        let theme = self.theme;
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        let row = self.advance(row_h);
        let mut changed = false;
        if hi > lo {
            *value = value.clamp(lo, hi);
        } else {
            *value = lo;
        }
        let track = egui::Rect::from_min_size(
            egui::pos2(row.left() + track_dx, row.center().y - 2.0),
            Vec2::new(track_w.max(20.0), 4.0),
        );
        // 命中区比轨道高：4 pt 的条直接点很难点中，上下各放大 10 pt 不算欺骗，
        // 因为这一列除了这条没有任何可点的东西。
        if hi > lo {
            let hit = track.expand2(Vec2::new(0.0, 10.0));
            let resp = self.ui.interact(
                hit,
                egui::Id::unique(("slider-row", label)),
                Sense::click_and_drag(),
            );
            if resp.is_pointer_button_down_on() || resp.clicked() || resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
                    let v = lo + (hi - lo) * t;
                    if v != *value {
                        *value = v;
                        changed = true;
                    }
                }
            }
        }
        let painter = self.ui.painter();
        painter.text(
            egui::pos2(row.left(), row.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(theme.font_sm),
            to_color32(theme.text),
        );
        // 轨道底：白 15%（设计稿是 fill="white" opacity="0.15"，不是实色 #474747）。
        painter.rect_filled(
            track,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x26),
        );
        if hi > lo {
            let t = ((*value - lo) / (hi - lo)).clamp(0.0, 1.0);
            let hx = track.left() + track.width() * t;
            if t > 0.0 {
                let fill = egui::Rect::from_min_size(
                    track.min,
                    Vec2::new(track.width() * t, track.height()),
                );
                painter.rect_filled(fill, CornerRadius::same(2), to_color32(theme.accent));
            }
            // 手柄：设计稿是 r7 的蓝圆里套 r4 白圆（不是灰点、也不是 egui 的默认球）。
            painter.circle_filled(
                egui::pos2(hx, track.center().y),
                7.0,
                to_color32(theme.accent),
            );
            painter.circle_filled(egui::pos2(hx, track.center().y), 4.0, Color32::WHITE);
        }
        // 数值一律**右对齐到内容区右沿**，和滑条行、开关行共用同一列：
        // 这样面板里「4 / 8m / 0.01 / 1.00开关」全在同一条竖线上，滑条右端到数字的
        // 距离也永远一样，不会一会儿贴着一会儿飘出去。
        painter.text(
            egui::pos2(row.right(), row.center().y),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(theme.font_sm),
            to_color32(theme.text),
        );
        changed
    }
}

/// `#RRGGBB` → 色块颜色；解析不了就给中灰（宁可灰一块，也不要整行消失）。
fn hex_color(text: &str) -> Color32 {
    let t = text.trim().trim_start_matches('#');
    u32::from_str_radix(t, 16)
        .ok()
        .map(|v| {
            Color32::from_rgb(
                ((v >> 16) & 0xFF) as u8,
                ((v >> 8) & 0xFF) as u8,
                (v & 0xFF) as u8,
            )
        })
        .unwrap_or(Color32::from_rgb(0x80, 0x80, 0x80))
}

/// 一颗填充式方块按钮的绘制与命中。矩形由调用处给死，这里只管画和收点击。
fn block(
    ui: &mut egui::Ui,
    theme: &UiTheme,
    rect: egui::Rect,
    text: &str,
    selected: bool,
    enabled: bool,
) -> bool {
    let resp = ui.interact(
        rect,
        egui::Id::unique(("tile", rect.min.x as i32, rect.min.y as i32)),
        Sense::click(),
    );
    let visual = if !enabled {
        WidgetVisual::Disabled
    } else if selected {
        WidgetVisual::Pressed
    } else if resp.hovered() {
        WidgetVisual::Hovered
    } else {
        WidgetVisual::Normal
    };
    let pal = theme.palette(visual);
    let painter = ui.painter();
    painter.rect_filled(rect, corner(theme.radius_sm), to_color32(pal.background));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(theme.font_md),
        to_color32(pal.text),
    );
    resp.clicked() && enabled
}

/// 一张已解码的位图：RGBA8、行优先、无行距填充。
///
/// 不在这里做 PNG 解码：workspace 走 `vendor` 目录离线构建，多一个解码器就是多一份
/// 要 vendor 的依赖；logo 是固定的构建期资源，转成裸像素直接嵌进二进制更省事
/// （转换脚本 `tools/make_logo_raw.py`，换图后重跑一次）。
#[derive(Clone, Copy)]
pub struct Bitmap<'a> {
    pub rgba: &'a [u8],
    pub size: [usize; 2],
}

/// 把位图登记成纹理：只解码/上传一次，之后每帧只是贴图。
///
/// 缓存挂在 `Context::data` 上而不在 `Root` 里：`Root` 每帧新建，纹理句柄必须比它活得久。
fn logo_texture(ctx: &egui::Context, bmp: Bitmap<'_>) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("geom23-bitmap", bmp.size));
    if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }
    if bmp.rgba.len() != bmp.size[0] * bmp.size[1] * 4 {
        return None;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied(bmp.size, bmp.rgba);
    let tex = ctx.load_texture("geom23-bitmap", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// 品牌标记：白底圆角块 + 红顶深色主体（设计稿小图标的轮廓近似）。
fn paint_mark(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_filled(
        rect,
        CornerRadius::same(10),
        Color32::from_rgb(0xFE, 0xFC, 0xED),
    );
    let inner = rect.shrink(rect.width() * 0.14);
    let cx = inner.center().x;
    painter.circle_filled(
        egui::pos2(cx, inner.center().y - inner.height() * 0.18),
        inner.width() * 0.30,
        Color32::from_rgb(0xDF, 0x3B, 0x2E),
    );
    let body = egui::Rect::from_center_size(
        egui::pos2(cx, inner.center().y + inner.height() * 0.16),
        Vec2::new(inner.width() * 0.64, inner.height() * 0.40),
    );
    painter.rect_filled(
        body,
        CornerRadius::same(3),
        Color32::from_rgb(0x1A, 0x1A, 0x1A),
    );
    painter.rect_filled(
        egui::Rect::from_center_size(
            body.center(),
            Vec2::new(body.width() * 0.40, body.height() * 0.52),
        ),
        CornerRadius::same(2),
        Color32::from_rgb(0xFE, 0xFC, 0xED),
    );
}

// ---------------------------------------------------------------------------
// 输入翻译
// ---------------------------------------------------------------------------

fn to_raw_input(input: &FrameInput) -> RawInput {
    let mut raw = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(input.screen_size[0], input.screen_size[1]),
        )),
        time: Some(input.time),
        focused: input.focused,
        ..Default::default()
    };

    // 焦点丢了就一帧输入都不收。否则 Alt+Tab 回来会出现「没按却一直在动」。
    if !input.focused {
        return raw;
    }

    // 记住最后一次指针位置：捕获丢失时要「在原地点一次抬起」，
    // 没有位置的抬起事件上位会忽略。
    let mut last_pos = Pos2::ZERO;

    for ev in &input.events {
        match ev {
            InputEvent::PointerMoved { x, y } => {
                last_pos = Pos2::new(*x, *y);
                raw.events.push(Event::PointerMoved(last_pos));
            }
            InputEvent::PointerButton {
                x,
                y,
                button,
                pressed,
                modifiers,
            } => {
                last_pos = Pos2::new(*x, *y);
                raw.events.push(Event::PointerButton {
                    pos: Pos2::new(*x, *y),
                    button: to_pointer_button(*button),
                    pressed: *pressed,
                    modifiers: to_modifiers(*modifiers),
                });
            }
            InputEvent::Wheel {
                dx,
                dy,
                lines,
                modifiers,
            } => {
                // 滚轮的 Ctrl / Command 一律抹掉：egui 的 `InputOptions::zoom_modifier` 默认
                // 是 COMMAND，`matches_any` 认 ctrl 也认 command，会算出 `zoom_factor_delta`
                // （Ctrl+滚轮 → 整屏字忽大忽小）。滚轮对我们只有「滚动面板内容」一个语义，
                // 修饰键归 3D 视口自己判，不进 egui。
                let mut mods = to_modifiers(*modifiers);
                mods.ctrl = false;
                mods.command = false;
                mods.mac_cmd = false;
                raw.events.push(Event::MouseWheel {
                    unit: if *lines {
                        MouseWheelUnit::Line
                    } else {
                        MouseWheelUnit::Point
                    },
                    delta: Vec2::new(*dx, *dy),
                    // 0.38 新增：Windows 上系统的来源标记不可靠，按 Unknown 送，
                    // 触控板要区分 Wheel/Trackpad 时再在 platform 层补来源探测。
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: mods,
                });
            }
            InputEvent::Text(text) => raw.events.push(Event::Text(text.clone())),
            InputEvent::Key {
                key,
                pressed,
                repeat,
                modifiers,
            } => {
                // 认不出的键直接丢弃：egui 的键枚举和我们的不完全重合，
                // 硬塞一个近似值会让快捷键误触发，比丢掉更糟。
                if let Some(key) = to_key(*key) {
                    raw.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed: *pressed,
                        repeat: *repeat,
                        modifiers: to_modifiers(*modifiers),
                    });
                }
            }
            InputEvent::PointerGone => raw.events.push(Event::PointerGone),
            InputEvent::PointerCancel => {
                // 捕获被抢走：把五个按钮都补一次「在原地点抬起」，再清指针。
                // 少补一个就会出现「用户早就松手了，界面还在拖」。
                for button in [
                    EguiPointerButton::Primary,
                    EguiPointerButton::Secondary,
                    EguiPointerButton::Middle,
                    EguiPointerButton::Extra1,
                    EguiPointerButton::Extra2,
                ] {
                    raw.events.push(Event::PointerButton {
                        pos: last_pos,
                        button,
                        pressed: false,
                        modifiers: EguiModifiers::default(),
                    });
                }
                raw.events.push(Event::PointerGone);
            }
            // 全局 UI 缩放不属于本 SDK 的输入契约：字号只认 DPI，手势 / Ctrl+滚轮
            // 都不能改 `pixels_per_point`（`Event::Zoom` 会写成 `zoom_factor_delta`）。
            InputEvent::Zoom(_) => {}
        }
    }

    raw
}

fn to_modifiers(m: Modifiers) -> EguiModifiers {
    EguiModifiers {
        alt: m.alt,
        ctrl: m.ctrl,
        shift: m.shift,
        mac_cmd: m.super_key,
        // Windows 上 command 就是 ctrl；macOS 后端将来自己覆盖。
        command: m.ctrl,
    }
}

fn to_pointer_button(b: PointerButton) -> EguiPointerButton {
    match b {
        PointerButton::Primary => EguiPointerButton::Primary,
        PointerButton::Secondary => EguiPointerButton::Secondary,
        PointerButton::Middle => EguiPointerButton::Middle,
        PointerButton::Extra1 => EguiPointerButton::Extra1,
        PointerButton::Extra2 => EguiPointerButton::Extra2,
    }
}

fn to_key(key: Key) -> Option<EguiKey> {
    match key {
        Key::Char(c) => match c.to_ascii_uppercase() {
            'A' => Some(EguiKey::A),
            'B' => Some(EguiKey::B),
            'C' => Some(EguiKey::C),
            'D' => Some(EguiKey::D),
            'E' => Some(EguiKey::E),
            'F' => Some(EguiKey::F),
            'G' => Some(EguiKey::G),
            'H' => Some(EguiKey::H),
            'I' => Some(EguiKey::I),
            'J' => Some(EguiKey::J),
            'K' => Some(EguiKey::K),
            'L' => Some(EguiKey::L),
            'M' => Some(EguiKey::M),
            'N' => Some(EguiKey::N),
            'O' => Some(EguiKey::O),
            'P' => Some(EguiKey::P),
            'Q' => Some(EguiKey::Q),
            'R' => Some(EguiKey::R),
            'S' => Some(EguiKey::S),
            'T' => Some(EguiKey::T),
            'U' => Some(EguiKey::U),
            'V' => Some(EguiKey::V),
            'W' => Some(EguiKey::W),
            'X' => Some(EguiKey::X),
            'Y' => Some(EguiKey::Y),
            'Z' => Some(EguiKey::Z),
            '0' => Some(EguiKey::Num0),
            '1' => Some(EguiKey::Num1),
            '2' => Some(EguiKey::Num2),
            '3' => Some(EguiKey::Num3),
            '4' => Some(EguiKey::Num4),
            '5' => Some(EguiKey::Num5),
            '6' => Some(EguiKey::Num6),
            '7' => Some(EguiKey::Num7),
            '8' => Some(EguiKey::Num8),
            '9' => Some(EguiKey::Num9),
            _ => None,
        },
        Key::Named(named) => match named {
            NamedKey::Escape => Some(EguiKey::Escape),
            NamedKey::Enter => Some(EguiKey::Enter),
            NamedKey::Tab => Some(EguiKey::Tab),
            NamedKey::Backspace => Some(EguiKey::Backspace),
            NamedKey::Delete => Some(EguiKey::Delete),
            NamedKey::Space => Some(EguiKey::Space),
            NamedKey::Left => Some(EguiKey::ArrowLeft),
            NamedKey::Right => Some(EguiKey::ArrowRight),
            NamedKey::Up => Some(EguiKey::ArrowUp),
            NamedKey::Down => Some(EguiKey::ArrowDown),
            NamedKey::Home => Some(EguiKey::Home),
            NamedKey::End => Some(EguiKey::End),
            NamedKey::PageUp => Some(EguiKey::PageUp),
            NamedKey::PageDown => Some(EguiKey::PageDown),
            NamedKey::Insert => Some(EguiKey::Insert),
            NamedKey::F(1) => Some(EguiKey::F1),
            NamedKey::F(2) => Some(EguiKey::F2),
            NamedKey::F(3) => Some(EguiKey::F3),
            NamedKey::F(4) => Some(EguiKey::F4),
            NamedKey::F(5) => Some(EguiKey::F5),
            NamedKey::F(6) => Some(EguiKey::F6),
            NamedKey::F(7) => Some(EguiKey::F7),
            NamedKey::F(8) => Some(EguiKey::F8),
            NamedKey::F(9) => Some(EguiKey::F9),
            NamedKey::F(10) => Some(EguiKey::F10),
            NamedKey::F(11) => Some(EguiKey::F11),
            NamedKey::F(12) => Some(EguiKey::F12),
            NamedKey::F(_) => None,
        },
        Key::Unknown(_) => None,
    }
}

// ---------------------------------------------------------------------------
// 输出翻译
// ---------------------------------------------------------------------------

fn from_full_output(
    mut full: egui::FullOutput,
    primitives: Vec<egui::ClippedPrimitive>,
) -> FrameOutput {
    let mut out = FrameOutput::default();

    // 先上传纹理：字体图集第一帧就在这里，漏了会整屏空白。
    for (id, deltas) in &full.textures_delta.set {
        let id = to_texture_id(*id);
        for delta in deltas {
            let egui::ImageData::Color(image) = &delta.image;
            let [w, h] = image.resolution();
            // Color32 已经是预乘 sRGB，这里只搬字节，不再乘 alpha。
            let mut rgba = Vec::with_capacity(w * h * 4);
            for px in image.pixels() {
                rgba.extend_from_slice(&px.to_array());
            }
            out.textures.push(TextureUpload {
                id,
                size: [w as u32, h as u32],
                offset: delta.pos.map(|p| [p[0] as u32, p[1] as u32]),
                rgba,
            });
        }
    }

    for primitive in primitives {
        if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
            out.meshes.push(Mesh {
                clip: [
                    primitive.clip_rect.min.x,
                    primitive.clip_rect.min.y,
                    primitive.clip_rect.max.x,
                    primitive.clip_rect.max.y,
                ],
                vertices: mesh
                    .vertices
                    .iter()
                    .map(|v| Vertex {
                        pos: [v.pos.x, v.pos.y],
                        uv: [v.uv.x, v.uv.y],
                        color: to_packed(v.color),
                    })
                    .collect(),
                indices: mesh.indices.clone(),
                texture: to_texture_id(mesh.texture_id),
            });
        }
    }

    // 释放放在最后：顺序反了会把还在用的字体图集清掉。
    out.freed_textures = full
        .textures_delta
        .free
        .iter()
        .map(|id| to_texture_id(*id))
        .collect();

    out.cursor = to_cursor_shape(full.platform_output.cursor_icon);
    out.repaint_requested = full
        .viewport_output
        .values()
        .any(|v| v.repaint_delay.is_zero());

    // 关键：`TexturesDelta` 的 `Drop` 里有一条 `debug_assert`（epaint/src/textures.rs），
    // 只要还有没被「应用」的增量就 panic。上面按引用读完了全部增量，这里必须显式清空，
    // 否则**第一帧就会 panic**——表现为窗口一开就崩，且堆栈落在 egui 里，很难归因。
    full.textures_delta.clear();

    out
}

fn to_texture_id(id: EguiTextureId) -> TextureId {
    match id {
        EguiTextureId::Managed(v) => TextureId {
            user: false,
            value: v,
        },
        EguiTextureId::User(v) => TextureId {
            user: true,
            value: v,
        },
    }
}

fn to_packed(c: Color32) -> u32 {
    let [r, g, b, a] = c.to_array();
    ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

fn to_cursor_shape(icon: CursorIcon) -> CursorShape {
    match icon {
        CursorIcon::Default => CursorShape::Default,
        CursorIcon::PointingHand => CursorShape::PointingHand,
        CursorIcon::Text => CursorShape::Text,
        CursorIcon::ResizeHorizontal => CursorShape::ResizeHorizontal,
        CursorIcon::ResizeVertical => CursorShape::ResizeVertical,
        CursorIcon::Grab => CursorShape::Grab,
        CursorIcon::Grabbing => CursorShape::Grabbing,
        CursorIcon::Crosshair => CursorShape::Crosshair,
        CursorIcon::NotAllowed => CursorShape::NotAllowed,
        CursorIcon::None => CursorShape::Hidden,
        _ => CursorShape::Default,
    }
}

// ---------------------------------------------------------------------------
// 主题翻译
// ---------------------------------------------------------------------------

/// 本项目的颜色是 sRGB 编码、非预乘；egui 的 `Color32` 是预乘 sRGB。
/// 用 `from_rgba_unmultiplied` 让它自己做预乘，别手写 `<< 24`——半透明会发灰。
fn to_color32(c: geom23_core::math::color::Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn corner(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.clamp(0.0, 255.0).round() as u8)
}

fn widget_from(theme: &UiTheme, visual: WidgetVisual) -> WidgetVisuals {
    let p = theme.palette(visual);
    WidgetVisuals {
        bg_fill: to_color32(p.background),
        weak_bg_fill: to_color32(p.background),
        bg_stroke: Stroke::new(theme.border_width, to_color32(p.border)),
        corner_radius: corner(theme.radius_md),
        fg_stroke: Stroke::new(1.0, to_color32(p.text)),
        expansion: 0.0,
    }
}

/// 主题 → egui `Visuals`。
///
/// 控件四态走 `Theme::palette`，不在两处各写一套配色——否则改一个悬停色要点两个文件，
/// 而且必定有一处忘掉。
fn visuals_from_theme(theme: &UiTheme) -> Visuals {
    let mut v = if theme.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = to_color32(theme.background);
    v.window_fill = to_color32(theme.surface);
    v.extreme_bg_color = to_color32(theme.background);
    v.faint_bg_color = to_color32(theme.surface_alt);
    v.window_stroke = Stroke::new(theme.border_width, to_color32(theme.border));
    v.window_corner_radius = corner(theme.radius_md);
    v.menu_corner_radius = corner(theme.radius_md);
    v.hyperlink_color = to_color32(theme.accent);
    v.warn_fg_color = to_color32(theme.warning);
    v.error_fg_color = to_color32(theme.danger);
    // 选中底色用半透明主色：不透明会把底下的文字盖掉。
    v.selection.bg_fill = to_color32(theme.accent.with_alpha(70));
    v.selection.stroke = Stroke::new(1.0, to_color32(theme.accent_text));

    v.widgets.noninteractive = WidgetVisuals {
        bg_fill: to_color32(theme.background),
        weak_bg_fill: to_color32(theme.background),
        bg_stroke: Stroke::new(theme.border_width, to_color32(theme.border)),
        corner_radius: corner(theme.radius_sm),
        fg_stroke: Stroke::new(1.0, to_color32(theme.text)),
        expansion: 0.0,
    };
    v.widgets.inactive = widget_from(theme, WidgetVisual::Normal);
    v.widgets.hovered = widget_from(theme, WidgetVisual::Hovered);
    v.widgets.active = widget_from(theme, WidgetVisual::Pressed);
    v.widgets.open = widget_from(theme, WidgetVisual::Selected);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::color::Color;

    fn frame_of(host: &mut Host, text: &str) -> FrameOutput {
        host.frame(FrameInput::new([800.0, 600.0], 1.0, 0.0), |root| {
            root.label(text);
            root.button("OK");
        })
    }

    fn egui_theme(dark: bool) -> egui::Theme {
        if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        }
    }

    fn visuals(host: &Host, dark: bool) -> Visuals {
        host.ctx.style_of(egui_theme(dark)).visuals.clone()
    }

    /// 浮窗的标题栏必须**带着窗口走**：按住拖动 → `pos` 跟着位移，且不出屏幕。
    ///
    /// 这条测的是「可随意移动」这个承诺本身。以前没有任何浮窗原语，案例只能把面板钉死在
    /// 左右两栏，用户想挪开都没法挪——所以这里必须有断言，而不是靠装上去肉眼看一眼。
    #[test]
    fn floating_window_follows_the_pointer_by_its_title_bar() {
        let mut host = Host::new(1.0);
        let mut state = Floating::new([100.0, 60.0], [300.0, 400.0]);
        let mut step = |host: &mut Host, events: Vec<InputEvent>, t: f64| {
            let mut input = FrameInput::new([1280.0, 800.0], 1.0, t);
            input.events = events;
            host.frame(input, |root| {
                root.floating(&mut state, "测试浮窗", |r| {
                    r.label("内容");
                });
            });
        };
        let press = |x: f32, y: f32| InputEvent::PointerButton {
            x,
            y,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        // 第 1 帧：先把指针移到标题栏上（egui 的命中用**上一帧**的控件表，
        // 所以按下之前必须有一帧「指针已经在上面」，真实程序里这帧天然存在）。
        step(
            &mut host,
            vec![InputEvent::PointerMoved { x: 150.0, y: 70.0 }],
            0.0,
        );
        // 第 2 帧：按下。
        step(&mut host, vec![press(150.0, 70.0)], 0.05);
        // 第 3、4 帧：拖到 (200, 80) → (260, 90)。位移必须落到位置上。
        step(
            &mut host,
            vec![InputEvent::PointerMoved { x: 200.0, y: 80.0 }],
            0.10,
        );
        step(
            &mut host,
            vec![InputEvent::PointerMoved { x: 260.0, y: 90.0 }],
            0.15,
        );
        assert!(
            state.pos[0] > 100.0 && state.pos[1] > 60.0,
            "标题栏拖动必须带着窗口走，实际 {:?}",
            state.pos
        );
        assert!(!state.minimized, "拖动不该顺带把窗口最小化");
    }

    /// 同一套输入映射下的普通按钮：先确认「点击能被 egui 收到」，浮窗那条断言才有意义。
    #[test]
    fn button_click_reaches_egui() {
        let mut host = Host::new(1.0);
        let mut hits = 0;
        let step = |host: &mut Host, events: Vec<InputEvent>, t: f64, hits: &mut i32| {
            let mut input = FrameInput::new([1280.0, 800.0], 1.0, t);
            input.events = events;
            host.frame(input, |root| {
                if root.button("OK") {
                    *hits += 1;
                }
            });
        };
        // 按钮落在 (0,0) 附近：先移过去，再按一次、抬一次。
        let press = |pressed: bool| InputEvent::PointerButton {
            x: 20.0,
            y: 12.0,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        step(
            &mut host,
            vec![InputEvent::PointerMoved { x: 20.0, y: 12.0 }],
            0.0,
            &mut hits,
        );
        step(
            &mut host,
            vec![InputEvent::PointerMoved { x: 20.0, y: 12.0 }, press(true)],
            0.05,
            &mut hits,
        );
        step(&mut host, vec![press(false)], 0.10, &mut hits);
        assert!(
            hits >= 1,
            "普通按钮都没收到点击，说明问题在输入映射而不是浮窗"
        );
    }

    #[test]
    fn default_theme_is_dark_and_reaches_visuals() {
        let host = Host::new(1.0);
        let v = visuals(&host, true);
        assert!(v.dark_mode);
        assert_eq!(v.panel_fill, to_color32(UiTheme::dark().background));
        // 控件四态必须在 egui 里真的不同，否则「悬停没反馈」这种 bug 只能靠肉眼发现。
        assert_ne!(v.widgets.inactive.bg_fill, v.widgets.hovered.bg_fill);
        assert_ne!(v.widgets.hovered.bg_fill, v.widgets.active.bg_fill);
    }

    #[test]
    fn switching_theme_rewrites_the_whole_style() {
        let mut host = Host::new(1.0);
        host.set_theme(&UiTheme::light());
        assert_eq!(host.theme(), &UiTheme::light());
        let v = visuals(&host, false);
        assert!(!v.dark_mode);
        assert_eq!(v.panel_fill, to_color32(UiTheme::light().background));
        assert_eq!(v.window_fill, to_color32(UiTheme::light().surface));
        // 字号跟着主题走（两套主题尺寸一致，但必须真的被写进去）。
        let body = host.ctx.style_of(egui_theme(false)).text_styles[&TextStyle::Body].clone();
        assert_eq!(body.size, UiTheme::light().font_md);
    }

    #[test]
    fn animation_can_be_switched_off() {
        let mut theme = UiTheme::dark();
        theme.anim_ms = 0;
        let mut host = Host::new(1.0);
        host.set_theme(&theme);
        assert_eq!(host.ctx.style_of(egui_theme(true)).animation_time, 0.0);
    }

    #[test]
    fn first_frame_uploads_font_atlas_and_draws() {
        let mut host = Host::new(1.0);
        let out = frame_of(&mut host, "Hello");
        assert!(!out.meshes.is_empty(), "首帧必须有几何图形");
        assert!(
            !out.textures.is_empty(),
            "首帧必须上传字体图集，漏了会整屏空白"
        );
        assert!(
            out.meshes.iter().all(|m| !m.vertices.is_empty()),
            "不应产出空网格"
        );
    }

    #[test]
    fn geometry_stays_inside_the_reported_screen() {
        let mut host = Host::new(2.0);
        let out = host.frame(FrameInput::new([800.0, 600.0], 2.0, 0.0), |root| {
            root.label("Hello world")
        });
        for mesh in &out.meshes {
            for v in &mesh.vertices {
                assert!(
                    v.pos[0] >= -1.0 && v.pos[0] <= 801.0,
                    "顶点跑出屏幕：{}",
                    v.pos[0]
                );
                assert!(v.pos[1] >= -1.0 && v.pos[1] <= 601.0);
            }
        }
    }

    #[test]
    fn packed_vertex_color_is_premultiplied_argb() {
        // a=0x40 的半透明像素：预乘后必须仍然是 0x40 偏移的 AARRGGBB。
        let c = Color32::from_rgba_premultiplied(0x10, 0x20, 0x30, 0x40);
        assert_eq!(to_packed(c), 0x4010_2030);
        // 不透明颜色：A 位是 0xFF。
        assert_eq!(to_packed(to_color32(Color::RED)), 0xFFFF_0000);
    }

    #[test]
    fn pointer_gone_and_cursor_are_translated() {
        let mut host = Host::new(1.0);
        let mut input = FrameInput::new([400.0, 300.0], 1.0, 1.0);
        input.events.push(InputEvent::PointerGone);
        let out = host.frame(input, |root| root.label("x"));
        assert_eq!(out.cursor, CursorShape::Default);
        assert!(!out.meshes.is_empty());
    }

    #[test]
    fn every_primitive_runs_and_reports_state() {
        let mut host = Host::new(1.0);
        let mut checked = true;
        let mut value = 0.5;
        let mut text = String::from("abc");
        let out = host.frame(FrameInput::new([600.0, 400.0], 1.0, 0.0), |root| {
            root.heading("标题");
            root.label("普通");
            root.label_weak("次要");
            root.label_colored("强调", Color::RED);
            // 没有真实点击：所有交互原语都应报「没发生」。
            assert!(!root.button("确定"));
            assert!(!root.small_button("小"));
            assert!(!root.selectable("行", true));
            assert!(!root.checkbox(&mut checked, "勾选"));
            assert!(!root.slider(&mut value, 0.0, 1.0));
            assert!(!root.text_edit(&mut text));
            root.add_space(4.0);
            root.horizontal(|row| {
                row.label("左");
                row.label("右");
            });
            root.vertical(|col| col.label("上下"));
            root.collapsing("分组", true, |inner| inner.label("内容"));
            root.scroll(|list| {
                for i in 0..40 {
                    list.label(&format!("行 {i}"));
                }
            });
            root.separator();
            let size = root.available_size();
            assert!(size[0] >= 0.0 && size[1] >= 0.0);
        });
        assert!(!out.meshes.is_empty());
        // 没交互就不该改值。
        assert!(checked);
        assert_eq!(value, 0.5);
        assert_eq!(text, "abc");
    }

    // ---- 以下是「升级契约」测试 ------------------------------------------
    //
    // 升级 egui 时，上面那些测试大多还能过（它们测的是我们的语义），真正会变的是
    // **翻译表里的字段**。所以这三条只钉三件事，每一条都对应 02 §5 记下的一个坑：
    // 滚轮多了 `phase`/`source`、指针捕获丢失要让五个键都抬起、失焦时的输入必须整帧丢弃。
    // 升级后这三条红了，说明该去核对新版本的事件结构，而不是「改测试让它过」。

    #[test]
    fn wheel_event_carries_unit_phase_and_source() {
        let mut input = FrameInput::new([400.0, 300.0], 1.0, 0.0);
        input.events.push(InputEvent::Wheel {
            dx: 0.0,
            dy: -3.0,
            lines: true,
            modifiers: Modifiers::NONE,
        });

        let raw = to_raw_input(&input);
        assert_eq!(raw.events.len(), 1, "一个滚轮事件只该翻成一条 egui 事件");
        match &raw.events[0] {
            Event::MouseWheel {
                unit,
                delta,
                phase,
                source,
                ..
            } => {
                // `lines: true` 表示单位是行，翻错会让滚动速度差一个行高。
                assert_eq!(*unit, MouseWheelUnit::Line);
                // 这两个字段是 0.38 新增的必填项：删掉它们会编译不过，
                // 语义变了则表现为「滚轮不生效」或「滚动方向反了」。
                assert_eq!(*phase, egui::TouchPhase::Move);
                assert_eq!(*source, egui::MouseWheelSource::Unknown);
                assert_eq!([delta.x, delta.y], [0.0, -3.0]);
            }
            other => panic!("滚轮应翻成 MouseWheel，实际是 {other:?}"),
        }
    }

    #[test]
    fn pointer_cancel_releases_five_buttons_in_place() {
        let mut input = FrameInput::new([400.0, 300.0], 1.0, 0.0);
        input
            .events
            .push(InputEvent::PointerMoved { x: 12.0, y: 34.0 });
        input.events.push(InputEvent::PointerButton {
            x: 12.0,
            y: 34.0,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        input.events.push(InputEvent::PointerCancel);

        let raw = to_raw_input(&input);
        // 前两条是移动 + 按下，`PointerCancel` 必须再补 5 次抬起 + 1 次 PointerGone。
        assert_eq!(raw.events.len(), 2 + 6);

        let tail = &raw.events[raw.events.len() - 6..];
        assert!(
            matches!(tail[5], Event::PointerGone),
            "五个键抬起之后才清指针"
        );

        let mut released = Vec::new();
        for ev in &tail[..5] {
            match ev {
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    // 少一个键停在「按下」，界面就会出现「用户早松手了，元素还在拖」。
                    assert!(!*pressed, "补的必须是抬起");
                    assert_eq!([pos.x, pos.y], [12.0, 34.0], "必须在原地点抬起");
                    released.push(*button);
                }
                other => panic!("PointerCancel 应先补五个抬起，实际混进 {other:?}"),
            }
        }
        assert_eq!(
            released,
            vec![
                EguiPointerButton::Primary,
                EguiPointerButton::Secondary,
                EguiPointerButton::Middle,
                EguiPointerButton::Extra1,
                EguiPointerButton::Extra2,
            ],
            "五个键一个不能漏"
        );
    }

    #[test]
    fn unfocused_frame_drops_events_but_keeps_screen_and_time() {
        let mut input = FrameInput::new([400.0, 300.0], 1.0, 2.5);
        input.focused = false;
        input
            .events
            .push(InputEvent::PointerMoved { x: 1.0, y: 1.0 });
        input.events.push(InputEvent::Text(String::from("a")));

        let raw = to_raw_input(&input);
        assert!(raw.events.is_empty(), "失焦帧一个输入都不该进 egui");
        // 但屏幕尺寸与时间要照给：否则这一帧的布局按 0×0 算，切回来会闪一下。
        let screen = raw.screen_rect.expect("screen_rect 必须给");
        assert_eq!(
            [screen.min.x, screen.min.y, screen.max.x, screen.max.y],
            [0.0, 0.0, 400.0, 300.0]
        );
        assert_eq!(raw.time, Some(2.5));
    }

    #[test]
    fn slider_tolerates_bad_ranges() {
        let mut host = Host::new(1.0);
        let mut value = 7.0;
        host.frame(FrameInput::new([300.0, 200.0], 1.0, 0.0), |root| {
            // 反着的区间按交换处理，不 panic。
            assert!(!root.slider(&mut value, 1.0, 0.0));
            // 退化区间直接钉在唯一取值上。
            assert!(!root.slider(&mut value, 3.0, 3.0));
        });
        assert_eq!(value, 3.0);
    }
}
