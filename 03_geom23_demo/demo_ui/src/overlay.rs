// USD 符合性待核：未过契约 §21 三闸
//! 是什么：覆盖层的**对外门面**——事件进、像素出、贴回窗口，案例只跟它打交道。
//! 参数和返回：`Overlay::new/push/feed/run/present/composite`，`Hud`（读数卡），`present_regions`。
//! 一般用法：
//! ```ignore
//! // 案例字段：overlay: Overlay, panel: Panel
//! for ev in frame.events() { self.overlay.push(ev); }           // ① 事件
//! let src = WinPanel { gfx: &self.gfx, editor: &self.editor };  // ② 数据（借案例状态）
//! let mut acts = Vec::new();
//! self.overlay.run(frame, |root| {                               // ③ 画（egui / ArkUI 都在这一步里）
//!     draw_panel(root, &mut self.panel, &src.spec(), &mut acts);
//! });
//! self.editor.apply(acts);                                       // ④ 落地
//! self.overlay.present(frame, [self.panel.rect()]);              // ⑤ 贴回窗口
//! frame.set_present_regions(&self.overlay.regions(&[self.panel.rect()]));
//! ```
//! 用在案例：`03_geom23_demo` 下全部带窗口的案例。
//!
//! 顺序铁律：**先贴 3D 整帧（`present_bgra` / GPU 交换链），再 `Overlay::present`**；
//! 反过来面板像素会被整帧盖掉。GPU 档还要把 `regions()` 报给 `Frame::set_present_regions`。

use geom23_engine::app::Frame;
use geom23_platform::event::{Event, MouseEvent};
use geom23_render::soft::SoftRenderer;

use crate::composite::composite;
use crate::model::{Line, Rect};

#[cfg(feature = "egui")]
use crate::backend::egui::Live;
#[cfg(feature = "egui")]
use geom23_ui::win::backend::Root;

/// 读数卡（HUD）：左上角一块黑色半透明的只读文字。它不是面板——没有标题栏、不可拖、不占 `Panel`。
///
/// **半透明只在 `composite` 那条路成立**：`hud_card` 画的是「黑 80%」，压在 3D 上能透出 20%；
/// 但 `present` / `present_changed` 搬的是不透明像素（`to_argb` 把透明处落成底板色，
/// 平台的贴图口只有整块 32 位搬、没有 alpha 混合），走那两条时卡片四周是面板底色。
/// 要真透 3D 就得用 `Overlay::composite`（CPU 档）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hud {
    /// 它该占的矩形（pt）；宽 0 = 不画。
    pub rect: Rect,
    /// 行：字 + 浓度（正文白 70% / 提示白 40%，见 [`Line`](crate::Line)）。
    pub lines: Vec<Line>,
}

impl Hud {
    /// 按「左上角 (x, y) + 宽 360 + 行数 × 16 + 上下 12」算矩形。行数变了高跟着变。
    ///
    /// 这一条给的全是**正文**行（白 70%）；要掺提示行（白 40%）就用 [`Hud::sized`]。
    pub fn at(x: f32, y: f32, lines: Vec<String>) -> Self {
        Self::sized(x, y, 360.0, lines.into_iter().map(Line::strong).collect())
    }

    /// 同 [`Hud::at`]，宽度自己给（pt）。高 = 行数 × 16 + 上下各 12，不计折行。
    ///
    /// 宽只影响这块板多大：文字超出会被截断、板高不会跟着长，所以行要写短
    /// （给多宽是调用方的口味，`hud_card` 的字号与内边距不跟着变）。
    pub fn sized(x: f32, y: f32, width: f32, lines: Vec<Line>) -> Self {
        let h = if lines.is_empty() {
            0.0
        } else {
            24.0 + lines.len() as f32 * 16.0
        };
        Self {
            rect: [x, y, if lines.is_empty() { 0.0 } else { width }, h],
            lines,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rect[2] <= 0.0 || self.rect[3] <= 0.0 || self.lines.is_empty()
    }

    /// 点 `(x, y)`（pt）是否落在读数卡上（读数卡也吃滚轮：不给视口缩放）。
    pub fn hit(&self, x: f32, y: f32) -> bool {
        let [rx, ry, rw, rh] = self.rect;
        rw > 0.0 && rh > 0.0 && x >= rx && x < rx + rw && y >= ry && y < ry + rh
    }
}

/// 覆盖层：一个窗口一个。持有后端会话（egui）与本帧的层。
///
/// **它不再持有一块整屏像素**：像素在层里（一扇面板一块），`present` 只搬层。
pub struct Overlay {
    #[cfg(feature = "egui")]
    live: Live,
    /// 窗口像素尺寸（pt→px 换算用）。
    px: (u32, u32),
    scale: f32,
    /// 是否已经被 `GEOM23_UI_SCALE` 显式钉过档（钉过一次之后不再跟平台走）。
    ///
    /// 见 `run` 里的说明：字号的 pt 是常量（`theme.font_md`），能变的只有这个系数，
    /// 而这个系数只许往上走——否则整屏字就小一号。
    scale_pinned: bool,
    /// 本帧是否真的画了（没画就不贴，省一次 `BitBlt`）。
    painted: bool,
    /// 本帧的读数卡（`set_hud` 写，`present` 贴）。
    pub hud: Hud,
    /// 擦「废墟」用的暂存块（复用，别每次分配）。
    fill: Vec<u32>,
    /// 上一次排版**真正画出来的** UI 矩形（面板 / 读数卡 / 「叫回来」按钮），pt。
    ///
    /// 这是「这块像素归 UI」的唯一判据：案例的相机只许看它，不许自己算左边栏宽度、
    /// 也不许只问 `Panel::hit`——面板关了之后那颗「叫回来」按钮同样吃鼠标，`Panel::hit` 却说「不在」。
    blockers: Vec<Rect>,
    /// 最后一次见到的指针位置（pt）；没收到过移动就是 `None`。
    cursor: Option<(f32, f32)>,
    /// 上一次「贴层」（`present` / `present_changed` 把层像素搬进后缓冲）的耗时，ms。
    ///
    /// 为什么要单独记：`live.timing()` 只量「排版 / 三角形化 / 层光栅」，**不含搬运**；
    /// 而搬运在 2 倍屏上是 80 万像素的整层 `memcpy`，实测比那三段加起来还贵。
    /// 面板的 `面板` 那一行必须含它，否则「逻辑剩多少没记」会把这笔账算错。
    blit_ms: f32,
    /// 读数卡「整块贴是不透明的」这句提醒只印一次（每个窗口一次，不是每帧一次）。
    hud_warned: bool,
}

impl Overlay {
    pub fn new() -> Self {
        Self {
            #[cfg(feature = "egui")]
            live: Live::new(),
            px: (0, 0),
            scale: 1.0,
            scale_pinned: false,
            painted: false,
            hud: Hud::default(),
            fill: Vec::new(),
            blockers: Vec::new(),
            cursor: None,
            blit_ms: 0.0,
            hud_warned: false,
        }
    }

    /// 收一条平台事件。
    pub fn push(&mut self, event: &Event) {
        // 指针位置自己记：`blocks` 是「当前指针在不在 UI 上」，滚轮事件本身不带坐标。
        match event {
            Event::Mouse(MouseEvent::Moved { x_pt, y_pt, .. })
            | Event::Mouse(MouseEvent::Button { x_pt, y_pt, .. }) => {
                self.cursor = Some((*x_pt, *y_pt));
            }
            _ => {}
        }
        #[cfg(feature = "egui")]
        self.live.push(event);
        #[cfg(not(feature = "egui"))]
        let _ = event;
    }

    /// 把这一帧的全部事件转给后端（案例通常直接调这个）。
    pub fn feed(&mut self, frame: &Frame<'_>) {
        for ev in frame.events() {
            self.push(ev);
        }
    }

    /// 设定本帧读数卡（传空行 = 不画）。
    pub fn set_hud(&mut self, hud: Hud) {
        self.hud = hud;
    }

    /// 本帧读数卡的矩形（pt），空卡给全零。
    pub fn hud_rect(&self) -> Rect {
        if self.hud.is_empty() {
            [0.0; 4]
        } else {
            self.hud.rect
        }
    }

    /// 点 `(x, y)`（pt）是否压在 **UI 上**（面板 / 读数卡 / 关掉后那颗「叫回来」按钮）。
    ///
    /// 判据是**上一帧真正画出来的层矩形**，不是案例推的常量，也不是 `Panel::hit`：
    /// - 面板可拖可拉，位置不固定；
    /// - 面板被 × 关掉后，原地那颗按钮照样吃鼠标，而 `Panel::hit` 会说「不在」；
    /// - 读数卡（`Hud`）根本不是 `Panel`。
    ///
    /// 案例用它做**唯一**的指针门：`true` 就让这条鼠标事件别碰相机。
    pub fn blocks(&self, x: f32, y: f32) -> bool {
        self.blockers.iter().any(|r| {
            r[2] > 0.0 && r[3] > 0.0 && x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
        })
    }

    /// 当前指针是不是压在 UI 上（用 `push` 记下的最后位置；没收到过移动就是 `false`）。
    pub fn pointer_over_ui(&self) -> bool {
        self.cursor.is_some_and(|(x, y)| self.blocks(x, y))
    }

    /// 上一次 `run` 画出来的 UI 矩形（pt）。给调试与自检读，别拿它当排版输入。
    pub fn blockers(&self) -> &[Rect] {
        &self.blockers
    }

    /// 跑一帧界面：`build` 里画所有面板与读数卡（面板位置 / 尺寸会被后端写回 `Panel`）。
    ///
    /// 返回 `true` = 本帧有像素可贴。没画过（窗口还没尺寸）时返回 `false`，`present` 会跳过。
    #[cfg(feature = "egui")]
    pub fn run(&mut self, frame: &Frame<'_>, build: impl FnOnce(&mut Root<'_>)) -> bool {
        self.blit_ms = 0.0;
        self.px = frame.size_px();
        // UI 的像素比**只往大走，永不回落**。
        //
        // 字号是 pt 常量（`theme.font_md = 13`），能变的只有「1 pt 占几个像素」这一个系数。
        // 平台给这个数的时机不归我们管：窗口刚建时可能还没问出真实 DPI（先给 1.0），
        // 滚轮 / 指针跨屏时也可能误报一次小值。只要信了小值，**整屏字就小一号**（用户报的就是这个）。
        // 15 用户的口径：字号按 pt 给，就一定是一定的，不可能有任何变化。
        // 所以这里设一道单向阀：
        //   - 没显式钉档时只接受**更大**的值——升到真实值就定住，之后任何抖动都进不来；
        //   - `GEOM23_UI_SCALE` 显式钉档（录屏 / 截图要固定输出）允许可升可降，但只生效一次。
        if self.px.0 > 1 && self.px.1 > 1 && !self.scale_pinned {
            let pinned = crate::env::num::<f32>("GEOM23_UI_SCALE").filter(|s| *s > 0.1 && *s < 8.0);
            // 系数按**屏幕分辨率**算（1280×720 基准），拿不到屏幕尺寸才退回窗口 DPI。
            let base = frame
                .screen_px()
                .map(ui_scale_from_screen)
                .unwrap_or_else(|| frame.scale());
            let (next, pinned_now) = settle_scale(self.scale, base, pinned);
            self.scale = next;
            self.scale_pinned = pinned_now;
        }
        let (px, scale) = (self.px, self.scale);
        let hud = self.hud.clone();
        self.painted = self
            .live
            .run(px, scale, |root| {
                build(root);
                if !hud.is_empty() {
                    crate::backend::egui::draw_hud(root, hud.rect, &hud.lines);
                }
            });
        // 本帧画出来的层就是「UI 占了哪些像素」的**事实**：面板、读数卡、叫回按钮全在里面。
        // 指针分流只认这一组，案例不许再自己推矩形。
        self.blockers = self.live.layers().iter().map(|l| l.rect).collect();
        self.painted
    }

    /// 上一次 `run` 的三段耗时 `(排版, 三角形化, 层光栅)`，毫秒。没画过给 `(0, 0, 0)`。
    ///
    /// 给台架（`panel_probe`）读：覆盖层自己不再打印性能数字，谁来量谁读这一组。
    pub fn timing(&self) -> (f32, f32, f32) {
        #[cfg(feature = "egui")]
        {
            self.live.timing()
        }
        #[cfg(not(feature = "egui"))]
        {
            (0.0, 0.0, 0.0)
        }
    }

    /// 上一次「贴层」耗时（把层像素搬进后缓冲），毫秒。
    pub fn blit_ms(&self) -> f32 {
        self.blit_ms
    }

    /// 上一次 `run` + `present` 的总耗时：排版 + 三角形化 + 层光栅 + 贴层，毫秒。
    ///
    /// 案例面板的 `逻辑 → 面板` 那一段报**这一个数**：
    /// 只报 `timing()` 的三段会漏掉搬运，2 倍屏上那一笔比三段加起来还大。
    pub fn ui_ms(&self) -> f32 {
        let (a, b, c) = self.timing();
        a + b + c + self.blit_ms
    }

    /// 把本帧的层贴回窗口：一层一块矩形，只搬已经算好的 `0xAARRGGBB`。
    ///
    /// `panels` 是案例**申报**的本帧面板矩形（`Panel::rect()`，关着的给全零）。申报单的用处是
    /// 给 `regions()` 挑补区（平台最多 4 块），**不是**贴层的白名单：
    ///
    /// 关掉面板之后那颗「叫回来」按钮（`draw_panels` ③）画在根 `Ui` 上，不落在任何面板矩形里，
    /// 按申报单过滤就「看不见，却照样吃鼠标」——`Overlay::blocks` 收的是全部层。
    /// 所以贴层的口径是**本帧画出来的每一层**：层就是 UI 的像素，没有第二种来源
    /// （案例自绘已被禁止，`03` 标准 1）。必须在 3D 整帧贴完之后调。
    pub fn present(&mut self, frame: &mut Frame<'_>, panels: impl IntoIterator<Item = Rect>) {
        if !self.painted {
            return;
        }
        let t0 = std::time::Instant::now();
        // 申报单（含读数卡）：只用来判「这一帧到底有没有东西可贴」。
        let declared: Vec<Rect> = panels
            .into_iter()
            .chain(std::iter::once(self.hud_rect()))
            .filter(|r| r[2] > 0.0 && r[3] > 0.0)
            .collect();
        #[cfg(feature = "egui")]
        {
            if declared.is_empty() && !self.live.layers().iter().any(|l| l.drawn()) {
                self.blit_ms = 0.0;
                return;
            }
            // 读数卡是半透明层（`hud_card` 画的是 80% 黑），但这条路搬的是**不透明**像素
            // （`to_argb` 把透明处落成底板色）：卡片四周与那 20% 都透不出 3D。
            // 平台只有整块 32 位搬、没有 alpha 混合口，要真透得走 `Overlay::composite`（CPU 档）。
            if !self.hud.is_empty() && !self.hud_warned && crate::env::debug_ui() {
                self.hud_warned = true;
                eprintln!(
                    "[demo_ui] 读数卡在整块贴层下不透明（to_argb 落底板色）；要透 3D 请走 Overlay::composite"
                );
            }
            // 自检：申报单里两扇面板叠在一起 = 又回到「四扇互相压字」。
            // 只报不拦——重叠的画面对，错的是布局。
            if crate::env::debug_ui() {
                for (i, a) in declared.iter().enumerate() {
                    for b in declared.iter().skip(i + 1) {
                        if overlaps(*a, *b) {
                            eprintln!("[demo_ui] 申报单里两块面板重叠：{a:?} × {b:?}（自动排格或人摆的落点撞了）");
                        }
                    }
                }
            }
            // 整块重贴不需要「废墟」：本帧的层已经盖住要盖的地方。不清账的话，
            // 走 `present` 的六个案例会让 `Live::damage` 只增不减（拖一次面板 push 一个矩形）。
            let _ = self.live.take_damage();
            for layer in self.live.layers() {
                if !layer.drawn() {
                    continue;
                }
                let (_, _, w, h) = layer.px;
                let argb = layer.argb();
                if argb.len() < (w * h) as usize {
                    continue;
                }
                // 入参是 **pt**（DPI 由引擎折），像素尺寸原样给：落点与 `layer_px` 用的是**同一个**
                // `rect`，两边各自 `round` 出来的就是同一个像素原点，不必再拿 `px` 反折一次
                // （反折过一次的那版在这里留了个空的 `let _`，检查器不报，读的人以为校过）。
                frame.present_bgra_at(layer.rect[0], layer.rect[1], argb, w, h);
            }
        }
        #[cfg(not(feature = "egui"))]
        {
            let _ = (frame, declared);
        }
        self.blit_ms = t0.elapsed().as_secs_f32() * 1000.0;
    }

    /// 只贴**变过的行**：层里没重画的行不动，后缓冲那块像素原样留着。
    ///
    /// 与 `present` 的区别是「谁负责保证后缓冲没被别人写过」：
    /// - `present`：无条件整层重贴，**任何案例都能用**（3D 整窗画的案例必须用这条，面板才不会被 3D 盖掉）；
    /// - `present_changed`：只贴脏行，**只许「3D 不盖面板」的案例用**（`ViewRect` 裁块那一档，
    ///   如 `demo_min`：3D 只画取景框，面板那几列从头到尾没人碰）。
    ///
    /// 用错的表现是「面板某几行停在旧读数」——不是崩溃，是最难查的那种。所以它是**单独一个方法**，
    /// 名字里就写着「只贴变过的」。
    pub fn present_changed(&mut self, frame: &mut Frame<'_>, panels: impl IntoIterator<Item = Rect>) {
        if !self.painted {
            return;
        }
        let t0 = std::time::Instant::now();
        // 申报单（含读数卡）：与 `present` 同口径——只判「有没有东西可贴」，不做白名单
        // （关掉面板后那颗「叫回来」按钮不在申报单里，也是 UI 像素，必须贴）。
        let declared: Vec<Rect> = panels
            .into_iter()
            .chain(std::iter::once(self.hud_rect()))
            .filter(|r| r[2] > 0.0 && r[3] > 0.0)
            .collect();
        #[cfg(feature = "egui")]
        {
            if declared.is_empty() && !self.live.layers().iter().any(|l| l.drawn()) {
                self.blit_ms = 0.0;
                return;
            }
            let scale = if self.scale > 0.01 { self.scale } else { 1.0 };
            // 旧层挪走 / 销毁 / 窗口换尺寸时，它原来那块像素没人再画了：先按底板色擦掉，
            // 这一帧就退回「整层重贴」（否则只贴脏行会在原地留下一道旧面板的影子）。
            let damage = self.live.take_damage();
            let full = !damage.is_empty();
            for r in &damage {
                let (x, y, w, h) = crate::composite::pt_rect_px(*r, scale);
                let (w, h) = (w.min(self.px.0.saturating_sub(x)), h.min(self.px.1.saturating_sub(y)));
                if w == 0 || h == 0 {
                    continue;
                }
                let n = (w as usize) * (h as usize);
                self.fill.clear();
                self.fill.resize(n, 0xFF00_0000 | crate::composite::panel_bg());
                frame.present_bgra_at(x as f32 / scale, y as f32 / scale, &self.fill, w, h);
            }
            for layer in self.live.layers_mut() {
                if !layer.drawn() {
                    continue;
                }
                let (_, _, w, h) = layer.px;
                let ok = layer.argb().len() >= (w * h) as usize;
                if !ok {
                    continue;
                }
                {
                    let argb = layer.argb();
                    let (x_px, y_px) = (layer.px.0 as f32, layer.px.1 as f32);
                    // 浅条（高 ≤ 停靠标签）每帧整块重贴：3D 取景框按整高取，压不到面板那几列，
                    // 却一定会压到贴着视窗底边的标签；只贴脏行就会在下一帧被 3D 盖掉。
                    let sticky = layer.rect[3] <= crate::panel::DOCK_H + 2.0;
                    let all = [(0u32, h)];
                    let rows: &[(u32, u32)] = if full || sticky { &all } else { layer.dirty_rows() };
                    let mut n_rows = 0u32;
                    for &(y0, y1) in rows {
                        let hh = y1.min(h).saturating_sub(y0);
                        if hh == 0 {
                            continue;
                        }
                        let (s, e) = (y0 as usize * w as usize, (y0 + hh) as usize * w as usize);
                        let Some(part) = argb.get(s..e) else {
                            continue;
                        };
                        n_rows += hh;
                        frame.present_bgra_at(
                            x_px / scale,
                            (y_px + y0 as f32) / scale,
                            part,
                            w,
                            hh,
                        );
                    }
                    if crate::env::debug_ui() {
                        eprintln!(
                            "[demo_ui] 贴层 rect=({:.0},{:.0}) 贴 {} 行 / 共 {h} 行",
                            layer.rect[0], layer.rect[1], n_rows
                        );
                    }
                }
                layer.clear_dirty();
            }
        }
        #[cfg(not(feature = "egui"))]
        {
            let _ = (frame, declared);
        }
        self.blit_ms = t0.elapsed().as_secs_f32() * 1000.0;
    }

    /// GPU 档要报给平台的「CPU 补贴区」（pt）：面板 + 读数卡 + 无主浮层，最多 4 块。
    ///
    /// 平台只认 4 块，多出来的**合并**，不丢——丢一块不是「少画一点」，是那块面板在 GPU 档
    /// 被 3D 整帧盖住（静默少一扇）。合并只多搬一点像素。
    ///
    /// 返回的元组顺序与 `Frame::set_present_regions` 一致：`(x, y, 宽, 高)`。
    pub fn regions(&self, panels: &[Rect]) -> Vec<(f32, f32, f32, f32)> {
        let mut rects: Vec<Rect> = panels
            .iter()
            .copied()
            .chain(std::iter::once(self.hud_rect()))
            .filter(|r| r[2] > 0.0 && r[3] > 0.0)
            .collect();
        // 画出来的层才是事实（与 `present` 同口径）：没申报的浮层也得有补区。
        #[cfg(feature = "egui")]
        rects.extend(
            self.live
                .layers()
                .iter()
                .filter(|l| l.drawn())
                .map(|l| l.rect),
        );
        cap_regions(rects)
            .into_iter()
            .map(|r| (r[0], r[1], r[2], r[3]))
            .collect()
    }

    /// 把本帧的层按 `over` 并进软光栅帧（CPU 档想要半透明面板时用，代替 `present`）。
    ///
    /// 逐层只并自己那块矩形：面板只占屏幕一角，没必要把四百万像素摸一遍。
    pub fn composite(&mut self, soft: &mut SoftRenderer) {
        #[cfg(feature = "egui")]
        {
            if !self.painted {
                return;
            }
            for layer in self.live.layers() {
                if !layer.drawn() {
                    continue;
                }
                composite(soft, layer.pixels(), (layer.px.2, layer.px.3), layer.px);
            }
        }
        #[cfg(not(feature = "egui"))]
        let _ = (soft,);
    }
}

/// 两个矩形的并（外接矩形）。
fn union(a: Rect, b: Rect) -> Rect {
    let x0 = a[0].min(b[0]);
    let y0 = a[1].min(b[1]);
    let x1 = (a[0] + a[2]).max(b[0] + b[2]);
    let y1 = (a[1] + a[3]).max(b[1] + b[3]);
    [x0, y0, x1 - x0, y1 - y0]
}

/// 矩形面积（pt²）。
fn area(r: Rect) -> f32 {
    r[2].max(0.0) * r[3].max(0.0)
}

/// 压到平台认的 4 块以内：**每次把「并起来最省」的两块并成一块**，直到不超过 4。
///
/// 为什么不是截断：截断会静默丢掉一块补区，那块面板在 GPU 档就被 3D 整帧盖住——
/// 表现是「随机少一扇面板」，比多搬一点像素难查得多。并起来只是补区变大，画面仍然对。
fn cap_regions(mut v: Vec<Rect>) -> Vec<Rect> {
    const MAX: usize = 4;
    while v.len() > MAX {
        let mut best = (0usize, 1usize, f32::MAX);
        for i in 0..v.len() {
            for j in (i + 1)..v.len() {
                let grow = area(union(v[i], v[j])) - area(v[i]) - area(v[j]);
                if grow < best.2 {
                    best = (i, j, grow);
                }
            }
        }
        let (i, j, _) = best;
        v[i] = union(v[i], v[j]);
        v.remove(j);
    }
    v
}

/// 两个矩形（pt）是否相交（含边）。零面积一律不算。
///
/// 只剩「申报单里两扇面板是不是叠在一起」这一种用法（自检与文档口径）；贴层不再按相交过滤
/// （见 [`Overlay::present`]：层就是 UI 的像素，全贴）。
pub fn overlaps(a: Rect, b: Rect) -> bool {
    a[2] > 0.0 && a[3] > 0.0 && b[2] > 0.0 && b[3] > 0.0
        && a[0] < b[0] + b[2]
        && b[0] < a[0] + a[2]
        && a[1] < b[1] + b[3]
        && b[1] < a[1] + a[3]
}

/// 设计基准：pt 是相对 **1280×720** 这块画布给的（15 用户定的口径）。
///
/// 也就是说 UI 在 1280×720 上按 1 pt = 1 px 画，换到 2K 屏整体 ×2、4K 屏 ×3。
const BASE_PX: (f32, f32) = (1280.0, 720.0);

/// 屏幕物理分辨率 → UI 像素比。
///
/// 口径（15 用户原话）：字号按 pt 给，先取当前电脑屏幕的分辨率，再乘系数；
/// 「基本上是 2K 乘 2，4K 乘 4」。所以这里**只看屏幕像素**，不看 Windows 缩放设置——
/// 缩放是用户随时能改的偏好，分辨率才是硬事实（改缩放不该让字变大小）。
///
/// 取宽、高两个方向里较小的那个倍数（避免 21:9 超宽屏把字撑爆），**向下落到 0.5 的整数档**，
/// 夹在 `1.0..=4.0`。落档而不是照抄小数是必须的：1280×720 的设计画布一旦被 2.25 这种
/// 小数压到 1066×675 pt，四扇 260 pt 的面板就排不下、最右一扇会被挤到窗外（实测）。
/// 向下取到半档能保证逻辑画布**不小于** 1280×720：`1280×720`→1、`1920×1080`→1.5、
/// `2560×1440`→2、`2880×1920`→2、`3840×2160`→3。
pub fn ui_scale_from_screen(screen_px: (u32, u32)) -> f32 {
    let (w, h) = (screen_px.0 as f32, screen_px.1 as f32);
    let k = (w / BASE_PX.0).min(h / BASE_PX.1);
    ((k * 2.0).floor() / 2.0).clamp(1.0, 4.0)
}

/// 决定本帧的 UI 像素比：**只往大走**，除非显式钉档。
///
/// 抽成纯函数是为了能测：`Overlay::run` 要一整个可运行的 `Frame` 才走得到那段，
/// 而这条单向阀是「字号不许变小」的最后一环，不能只靠真机试。
///
/// 返回 `(新像素比, 是否已被显式钉住)`。
fn settle_scale(current: f32, incoming: f32, pinned: Option<f32>) -> (f32, bool) {
    match pinned {
        Some(p) => (p, true),
        None if incoming > current + 1e-3 => (incoming, false),
        None => (current, false),
    }
}

impl Default for Overlay {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 单向阀：像素比只许升，平台的误报（1.0 / 1.25 …）一律进不来。
    ///
    /// 这是「字号按 pt 给就一定是定的」在代码里的落点：pt 常量不动，系数不许回退，
    /// 字就不可能变小。2.0 屏一旦升上去，之后来什么都保持 2.0。
    /// 屏幕分辨率 → 像素比：1280×720 是 1，2K 是 2，4K 是 3（3840 / 1280）。
    ///
    /// 一律落到 0.5 档：小数档（2.25）会把逻辑画布压到 1280×720 以下、面板排不下
    /// 进而被挤出窗口，所以哪怕物理比例带小数也向下取到最近的半档。
    #[test]
    fn screen_resolution_maps_to_ui_scale() {
        assert_eq!(ui_scale_from_screen((1280, 720)), 1.0);
        assert_eq!(ui_scale_from_screen((1920, 1080)), 1.5);
        assert_eq!(ui_scale_from_screen((2560, 1440)), 2.0, "2K 屏乘 2");
        // 2880/1280 = 2.25 → 落 2.0，逻辑画布留 1440×960 pt（不小于 1280×720）。
        assert_eq!(ui_scale_from_screen((2880, 1920)), 2.0);
        assert_eq!(ui_scale_from_screen((3840, 2160)), 3.0, "4K = 1280×720 的三倍");
        // 下限 1（小屏不许把字压得比设计尺寸还小）、上限 4。
        assert_eq!(ui_scale_from_screen((1024, 600)), 1.0);
        assert_eq!(ui_scale_from_screen((7680, 4320)), 4.0);
    }

    #[test]
    fn ui_scale_only_grows() {        // 2 倍屏：首帧平台还没问出真值（给 1.0），升到 2.0。
        assert_eq!(settle_scale(1.0, 2.0, None), (2.0, false));
        // 已经在 2.0，平台误报 1.0 / 1.25 / 1.5（滚轮、跨屏、切渲染方式都可能来一次）——全部忽略。
        for bad in [1.0_f32, 1.25, 1.5, 1.75] {
            assert_eq!(settle_scale(2.0, bad, None), (2.0, false), "误报 {bad} 不许降级");
        }
        // 同值不算变化。
        assert_eq!(settle_scale(2.0, 2.0, None), (2.0, false));
        // 100% 屏：来 1.0 就保持 1.0，不会因为「没升」被改成别的。
        assert_eq!(settle_scale(1.0, 1.0, None), (1.0, false));
        // 显式钉档：可升可降，且只钉一次。
        assert_eq!(settle_scale(2.0, 2.0, Some(1.0)), (1.0, true));
        assert_eq!(settle_scale(1.0, 2.0, Some(1.5)), (1.5, true));
    }

    /// 指针门：只认画出来的层矩形。面板、读数卡、叫回按钮都在 `blockers` 里，
    /// 但它们之外的空白一像素都不许吃鼠标（否则视口左半边永远转不动）。
    #[test]
    fn pointer_gate_only_covers_drawn_layers() {
        let mut o = Overlay::new();
        o.blockers = vec![[16.0, 16.0, 260.0, 800.0], [0.0, 0.0, 120.0, 40.0]];
        assert!(o.blocks(20.0, 20.0), "面板左上角在里面");
        assert!(o.blocks(275.0, 815.0), "右下角算开区间内");
        assert!(!o.blocks(276.0, 815.0), "出右沿就不算");
        assert!(!o.blocks(300.0, 20.0), "两扇之间的缝归 3D");
        assert!(o.blocks(60.0, 10.0), "读数卡也吃鼠标");
        o.blockers.clear();
        assert!(!o.blocks(20.0, 20.0), "一扇都没画时谁都不该被挡");
    }

    /// 滚轮不带坐标：靠 `push` 记下的指针位置。没收到过移动就按「不在 UI 上」。
    #[test]
    fn cursor_position_is_remembered_for_wheel_events() {
        use geom23_platform::event::{MouseButton, MouseEvent};
        let mut o = Overlay::new();
        o.blockers = vec![[0.0, 0.0, 260.0, 400.0]];
        assert!(!o.pointer_over_ui(), "还没见过指针：不挡");
        o.push(&Event::Mouse(MouseEvent::Moved {
            x_pt: 100.0,
            y_pt: 100.0,
            x_px: 200.0,
            y_px: 200.0,
            delta_x: 0.0,
            delta_y: 0.0,
        }));
        assert!(o.pointer_over_ui(), "移进面板：滚轮归面板");
        o.push(&Event::Mouse(MouseEvent::Moved {
            x_pt: 500.0,
            y_pt: 100.0,
            x_px: 1000.0,
            y_px: 200.0,
            delta_x: 0.0,
            delta_y: 0.0,
        }));
        assert!(!o.pointer_over_ui(), "移出去：滚轮还给相机");
        let _ = MouseButton::Left;
    }

    /// 读数卡矩形随行数长；空卡不占地方；命中按矩形判。
    #[test]
    fn hud_rect_grows_with_lines_and_empty_hud_is_nowhere() {
        let hud = Hud::at(10.0, 12.0, vec!["a".into(), "b".into(), "c".into()]);
        assert_eq!(hud.rect, [10.0, 12.0, 360.0, 72.0]);
        assert!(hud.hit(20.0, 20.0));
        assert!(!hud.hit(400.0, 20.0));
        let none = Hud::at(10.0, 12.0, Vec::new());
        assert!(none.is_empty());
        assert_eq!(none.rect[2], 0.0);
    }

    /// 呈现区：零矩形过滤掉，超过 4 块就合并（**不许静默丢**）。
    #[test]
    fn regions_skip_empty_rects_and_merge_instead_of_dropping() {
        let mut o = Overlay::new();
        o.hud = Hud::at(0.0, 0.0, vec!["x".into()]);
        let rects = [[0.0, 0.0, 0.0, 0.0], [1.0, 1.0, 10.0, 10.0], [2.0, 2.0, 10.0, 10.0]];
        assert_eq!(o.regions(&rects).len(), 3, "零矩形不进申报单（两扇 + 读数卡）");
        // 6 块一模一样的：并到 4 块以内就停（并进来的都是同一块，实际覆盖仍是那 1 块 + 读数卡）。
        let same = [[1.0, 1.0, 10.0, 10.0]; 6];
        let got = o.regions(&same);
        assert!(got.len() <= 4);
        assert!(
            got.iter().any(|g| {
                let (gx, gy, gw, gh) = *g;
                gx <= 1.0 && gy <= 1.0 && gx + gw >= 11.0 && gy + gh >= 11.0
            }),
            "重复的矩形并完之后仍要盖住原位：{got:?}"
        );
        // 5 扇不相交的面板 + 读数卡：只报 4 块，但每一扇都还落在某一块里。
        let five = [
            [0.0, 0.0, 10.0, 10.0],
            [100.0, 0.0, 10.0, 10.0],
            [200.0, 0.0, 10.0, 10.0],
            [300.0, 0.0, 10.0, 10.0],
            [400.0, 0.0, 10.0, 10.0],
        ];
        let got = o.regions(&five);
        assert_eq!(got.len(), 4);
        for r in five {
            assert!(
                got.iter().any(|g| {
                    let (gx, gy, gw, gh) = *g;
                    gx <= r[0] && gy <= r[1] && gx + gw >= r[0] + r[2] && gy + gh >= r[1] + r[3]
                }),
                "被判掉的那扇会在 GPU 档整块消失：{r:?} 不在 {got:?} 里"
            );
        }
    }
}
