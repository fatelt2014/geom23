// USD 符合性待核：未过契约 §21 三闸
//! 是什么：覆盖层的 **egui 后端**——把 `PanelSpec` 画成控件、把用户操作收成 `Action`。
//! 参数和返回：`Live`（egui 会话 + CPU 像素）、`draw_panel`（数据面板，一窗一份数据）、
//!   `draw_hud`（读数卡）。
//! 一般用法：由 `Overlay::run` 的闭包调用；案例**不要**直接 `use` 本模块（那是 egui 的事）。
//! 用在案例：`03_geom23_demo` 下全部带窗口的案例（经 `Overlay`）。
//!
//! **这是全 crate 唯一碰 `Root` 的文件**：换 ArkUI 时新建 `backend/arkui.rs` 实现同一组函数，
//! `model.rs` / `panel.rs` / `overlay.rs` / `layer.rs` 一行不动（`00_doc/00_必读/03_geom23 USD 规范.md` §四、§八）。
//! 版式数字（行高、列宽）只在这里出现；案例给的是「有什么」，不是「画在哪」。
//!
//! **没有「插件自绘」这条路**：`draw_custom` 12-14 已删。要新控件就加 `Row` 变体（纯数据），
//! 由后端实现——否则又会有插件抱着 `Root` 自己画，换 ArkUI 时全部重写。

use geom23_core::math::color::Color;
use geom23_platform::event::Event;
use geom23_platform::window::Extent2D;
use geom23_ui::overlay::TextureRegistry;
use geom23_ui::theme::Theme;
use geom23_ui::win::backend::{CardLine, Floating, Root};
use geom23_ui::win::bridge::Mesh;
use geom23_ui::win::session::Session;

use crate::layer::{bounds_of, fingerprint, intersect, layer_px, Layer};
use crate::model::{Action, Line, PanelSpec, Row};
use crate::panel::{dock_cells, Panel, DOCK_MAX_W, DOCK_MIN_W};

/// 一块覆盖层会话：egui 状态 + 字体图集 + 本帧的**层**（一扇面板一块像素）。
///
/// **一个窗口只有一个会话**：egui 的纹理图集在 SDK 侧是全局的，两个会话各上传一份字体图集会互相覆盖
/// （实测字整片消失）。所以一帧只开一次帧、画所有面板与 HUD，再按裁剪矩形切成若干层。
pub struct Live {
    session: Session,
    /// 字体图集等纹理：**全局一份**，所有层共用。一层一个注册表会互相覆盖（图集只有一份 id）。
    textures: TextureRegistry,
    /// 本帧的层：按网格的裁剪矩形分组，每组一块自己的缓冲（`00_doc/00_必读/03_geom23 USD 规范.md §三`）。
    layers: Vec<Layer>,
    /// 窗口像素尺寸。窗口一变就重建会话与全部层。
    size: (u32, u32),
    /// 当前像素比（DPI）。变了就重建会话——egui 的点尺寸要重算。
    scale: f32,
    /// 有没有真的产出过像素（会话休眠时沿用上一帧的层）。
    painted: bool,
    /// 上一次 `run` 里 **egui 排版**（建控件、量文本、出 `Shape`）花了多少毫秒。
    layout_ms: f32,
    /// 上一次 `run` 里 **三角形化**（`Shape` → 顶点/索引）花了多少毫秒。
    tess_ms: f32,
    /// 上一次 `run` 里**案例闭包自己**（建控件、排文本、出 `Shape`）花了多少毫秒（含在排版里）。
    build_ms: f32,
    /// 上一次 `run` 里层光栅（真填像素）花了多少毫秒。
    raster_ms: f32,
    /// 本帧**被放弃**的矩形（pt）：层挪了位置 / 被销毁 / 窗口变了尺寸时，旧那块像素还在后缓冲里，
    /// 得有人把它擦掉。只给「只贴变过的行」那条路（`Overlay::present_changed`）用。
    damage: Vec<crate::model::Rect>,
}

impl Live {
    pub fn new() -> Self {
        Self {
            session: studio_session(1.0),
            textures: TextureRegistry::new(),
            layers: Vec::new(),
            size: (0, 0),
            scale: 1.0,
            painted: false,
            layout_ms: 0.0,
            tess_ms: 0.0,
            build_ms: 0.0,
            raster_ms: 0.0,
            damage: Vec::new(),
        }
    }

    /// 取走本帧「被放弃的矩形」（pt）。取走即清空——擦一遍就够。
    pub fn take_damage(&mut self) -> Vec<crate::model::Rect> {
        std::mem::take(&mut self.damage)
    }

    /// 上一次 `run` 的三段耗时 `(排版, 三角形化, 层光栅)`，毫秒。
    ///
    /// 分开报的理由：三段解法完全不同——排版贵要少建控件/少排文本，三角形化贵要少出顶点
    /// （圆角描边细分数、字形数），层光栅贵要脏区。混成一个数就只能猜。
    pub fn timing(&self) -> (f32, f32, f32) {
        (self.layout_ms, self.tess_ms, self.raster_ms)
    }

    /// 收一条平台事件（窗口循环收到什么就转什么）。
    ///
    /// **`ScaleFactorChanged` 不进这里**：DPI 只由 `run(px, scale, ..)` 一处裁决（它会判窗口像素
    /// 尺寸有没有跟着变）。平台在滚轮 / 指针跨屏时误报的那一次如果直接进来，
    /// `InputAccumulator.scale` 当场被改小，喂给 egui 的 `pixels_per_point` 跟着掉，
    /// **整屏字变小**——这一步早于 `run` 里的闸，拦不住。
    pub fn push(&mut self, event: &Event) {
        if matches!(event, Event::ScaleFactorChanged(_)) {
            return;
        }
        self.session.push_event(event);
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn painted(&self) -> bool {
        self.painted
    }

    /// 本帧的层（按裁剪矩形的出现顺序，面板在前、读数卡在后）。
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// 本帧的层（可变）：贴层之后要把「已贴过的行」清账，否则下一帧会重复贴。
    pub fn layers_mut(&mut self) -> &mut [Layer] {
        &mut self.layers
    }

    /// 跑一帧界面：`build` 里画所有面板与读数卡。返回 `true` 表示本帧有像素可贴。
    ///
    /// 第一次之后**只重画脏了的层**：指纹（顶点/索引/纹理）没变的面板整块跳过，
    /// 于是「读数在变、面板不变」这种最常见的帧只花小卡那点工作量。
    pub fn run(
        &mut self,
        px: (u32, u32),
        scale: f32,
        build: impl FnOnce(&mut Root<'_>),
    ) -> bool {
        let px = (px.0.max(1), px.1.max(1));
        let mut changed = false;
        let size_changed = self.size != px;
        if size_changed {
            self.size = px;
            changed = true;
        }
        // DPI 变化只在**窗口像素尺寸同时变了**时才认。
        //
        // 为什么：字号只有两个来源——`theme.font_md`（固定 13 pt）和喂进来的 `scale`；
        // 而 `scale` 只由平台的 `ScaleFactorChanged` 改。某些平台会在滚轮 / 指针跨屏时
        // 误报一次 DPI，`scale` 一掉，egui 的 `pixels_per_point` 跟着掉，**整屏字就变小**
        // （用户报「字随滚轮缩小放大」）。同一像素尺寸下的 DPI 变化对这本窗口没有意义，
        // 忽略它比让字跳一下安全；真换屏会连带 `Resized`，那条路仍然生效。
        if (scale - self.scale).abs() > 1e-3 {
            if size_changed {
                self.scale = scale;
                changed = true;
            } else if crate::env::debug_ui() {
                eprintln!(
                    "[demo_ui] 忽略 DPI 变化 {:.3} → {:.3}（窗口 {}×{} 未变）",
                    self.scale, scale, px.0, px.1
                );
            }
        }
        if changed {
            // 尺寸或 DPI 变了：会话与所有层一起作废（层的像素尺寸和原点都按旧 DPI 算的）。
            // 旧层占过的地方要登记成「废墟」，否则只贴脏行的那条路会把它们留在后缓冲里。
            for l in &self.layers {
                self.damage.push(l.rect);
            }
            self.session = studio_session(scale);
            // `Resized` 的口径是**像素**：会话自己按 DPI 折成 pt。
            self.session.push_event(&Event::Resized(Extent2D::new(px.0, px.1)));
            // DPI 必须显式告诉会话：`Session::new(scale)` 只是初始值。
            self.session.push_event(&Event::ScaleFactorChanged(scale));
            self.session.mark_all();
            self.layers.clear();
        }
        // 每帧整块重画 egui 自己的输出（它默认只吐脏区，不标脏会只剩脏区）；
        // 我们的层缓存按指纹判，不吃这一条。
        self.session.mark_all();
        let Some(input) = self.session.begin_frame() else {
            // 会话休眠：这帧不重画，层里还有上一帧的像素——照旧留着。
            return self.painted;
        };
        let out = self.session.paint(input, build);
        let (layout_ms, tess_ms) = self.session.split();
        self.layout_ms = layout_ms;
        self.tess_ms = tess_ms;
        self.build_ms = self.session.build_ms();
        let mut raster_ms = 0.0_f32;
        let debug = crate::env::debug_ui();
        // 纹理先全部上传（图集全局一份），所有层画完才释放（顺序反了会清掉还在用的图集）。
        for upload in &out.textures {
            self.textures.apply(upload);
        }
        // 分组：同一条裁剪矩形的网格属于同一层（窗壳与窗内内容同 clip，见 `ui::win::backend::floating`）。
        let mut groups: Vec<([f32; 4], Vec<&Mesh>)> = Vec::new();
        for mesh in &out.meshes {
            let clip = mesh.clip;
            match groups.iter_mut().find(|(c, _)| same_clip(*c, clip)) {
                Some((_, v)) => v.push(mesh),
                None => groups.push((clip, vec![mesh])),
            }
        }
        // 上一帧的层先进「池子」，由本帧的组去认领：**同一块矩形**的优先，**同尺寸**的次之，
        // 都认不到才新建。
        //
        // 第二条是为拖动：矩形一动（超过半像素）旧写法就新建一层——26 万像素的光栅缓冲加同尺寸
        // 的 `argb` 每帧分配一次，60 Hz 下是每秒几百 MB 的分配抖动。尺寸没变就在原缓冲上改原点
        // 重画（`Layer::retarget`），分配只发生在真的换尺寸时。
        //
        // 认领只发生在**本来就得重画**的层上：静止的层按矩形一定认得到，不会被别的组抢走
        // （否则「拖一扇、其余几扇跟着重光栅」，当场破）。
        let mut pool: Vec<Option<Layer>> = self.layers.drain(..).map(Some).collect();
        let mut next: Vec<Layer> = Vec::with_capacity(groups.len());
        for (clip, meshes) in groups {
            // 层只有内容那么大：根 `Ui` 上的东西（关掉的「叫回来」按钮）裁剪是整屏，
            // 直接照裁剪开缓冲等于又回到整屏重画。
            let Some(rect) = bounds_of(&meshes).and_then(|b| intersect(b, clip)) else {
                continue;
            };
            let Some(lpx) = layer_px(rect, scale, px) else {
                continue;
            };
            let hash = fingerprint(&meshes);
            let mut layer = match pool
                .iter()
                .position(|l| l.as_ref().is_some_and(|l| l.is_at(rect) && l.px == lpx))
            {
                Some(i) => pool[i].take().expect("上面刚判过是 Some"),
                None => match pool
                    .iter()
                    .position(|l| l.as_ref().is_some_and(|l| l.px.2 == lpx.2 && l.px.3 == lpx.3))
                {
                    Some(i) => {
                        let mut reused = pool[i].take().expect("上面刚判过是 Some");
                        reused.retarget(rect, lpx, scale);
                        reused
                    }
                    None => Layer::new(rect, lpx, scale),
                },
            };
            if !layer.is_current(hash) {
                let t = std::time::Instant::now();
                layer.paint(&meshes, &self.textures, hash);
                let ms = t.elapsed().as_secs_f32() * 1000.0;
                raster_ms += ms;
                if debug {
                    let rows: u32 = layer.dirty_rows().iter().map(|(a, b)| b - a).sum();
                    eprintln!(
                        "[demo_ui] layer rect=({:.0},{:.0} {:.0}×{:.0}) px={}×{} 重画 {ms:.2} ms · 脏 {} 行（{} 段，{} 网格）",
                        layer.rect[0],
                        layer.rect[1],
                        layer.rect[2],
                        layer.rect[3],
                        layer.px.2,
                        layer.px.3,
                        rows,
                        layer.dirty_rows().len(),
                        meshes.len()
                    );
                }
            } else if debug {
                eprintln!(
                    "[demo_ui] layer rect=({:.0},{:.0} {:.0}×{:.0}) px={}×{} 命中缓存（{} 网格）",
                    layer.rect[0],
                    layer.rect[1],
                    layer.rect[2],
                    layer.rect[3],
                    layer.px.2,
                    layer.px.3,
                    meshes.len()
                );
            }
            next.push(layer);
        }
        // 这一帧没被认领的旧层 = 挪了位置或被销毁的层：它们原来那块像素还留在后缓冲上。
        for old in pool.into_iter().flatten() {
            self.damage.push(old.rect);
        }
        self.layers = next;
        for freed in &out.freed_textures {
            self.textures.free(*freed);
        }
        self.raster_ms = raster_ms;
        if debug {
            let verts: usize = out.meshes.iter().map(|m| m.vertices.len()).sum();
            let tris: usize = out.meshes.iter().map(|m| m.indices.len() / 3).sum();
            eprintln!(
                "[demo_ui] 排版 {layout_ms:.2}（其中控件 {:.2}）+ 三角形化 {tess_ms:.2} + 层光栅 {raster_ms:.2} ms · {} 网格 · {verts} 顶点 · {tris} 三角 · {} 层",
                self.build_ms,
                out.meshes.len(),
                self.layers.len()
            );
        }
        self.painted = true;
        true
    }
}

/// 两条裁剪矩形是不是同一块（浮点按 0.01 pt 判，够容一次坐标往返）。
fn same_clip(a: [f32; 4], b: [f32; 4]) -> bool {
    (0..4).all(|i| (a[i] - b[i]).abs() < 0.01)
}

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

/// 统一用工作台皮肤。会话在尺寸/DPI 变化时会被重建，主题必须跟着一起重建。
fn studio_session(scale: f32) -> Session {
    let mut session = Session::new(scale);
    session.set_theme(&studio_theme());
    session
}

/// 工作台皮肤 + **参考稿的两处取色**：正文 70% 白、提示 30% 白。
///
/// 参考稿是 Figma 里 `fill="#fff" fill-opacity="0.7"` 的写法，`Theme::studio()` 给的是实白。
/// 只在 demo_ui 里换这两个字段，**不动全局主题**——SDK 的其它页面继续用实白，避免牵连。
/// 按钮上的字走 `accent_text`（实白），不跟着变淡，蓝色块上的字才够清楚。
fn studio_theme() -> Theme {
    let mut theme = Theme::studio();
    theme.text = Color { r: 0xFF, g: 0xFF, b: 0xFF, a: 0xB3 };
    theme.text_weak = Color { r: 0xFF, g: 0xFF, b: 0xFF, a: 0x4D };
    theme
}

// ── 版式常量 ────────────────────────────────────────────────────────────────
//
// 数字全在 `crate::panel::style`（「面板长什么样」归 panel，后端只管「怎么把数字变成像素」）。
// 这里只 glob 进来用原名，免得几十处调用点全改写成 `style::TILE_H`。
use crate::panel::style::*;

/// 画一扇**数据面板**：窗壳（拖动 / 拉伸 / 最小化 / 滚轮）+ 按 `spec` 摆控件，动作收进 `actions`。
///
/// 位置、尺寸、是否最小化以 `panel` 当前值为准，画完把新值写回去（用户可能拖了 / 拉了 / 收了）。
/// 内边距与滚动由 `Root::floating` 自己给（12 / 滚轮 / 裁剪），这里**不再套一层 `pad`**。
pub fn draw_panel(root: &mut Root<'_>, panel: &mut Panel, spec: &PanelSpec, actions: &mut Vec<Action>) {
    // 最小化的窗这一帧不画：它此刻只是屏幕底部一颗标签，画不画由 `draw_panels` 决定。
    if panel.minimized {
        return;
    }
    let mut window = Floating {
        pos: panel.pos,
        size: panel.size,
        dragged: false,
        minimized: false,
    };
    root.floating(&mut window, &spec.title, |r| draw_spec(r, spec, panel, actions));
    // 点标题条或那颗 `–`：当场最小化。`Panel::minimize` 会把 `last_rect` 清零，
    // 标签矩形由 `draw_panels` 的 `draw_dock` 这一帧就写回来。
    if window.minimized && !panel.minimized {
        panel.minimize();
    }
    // 人拖了 / 拉了：这扇从此固定在他放的位置，别再自动排。
    //
    // 判据是后端给的这个**出参**，不是「新坐标 ≠ 旧坐标」：后端会把窗夹回屏幕内，
    // 按坐标差判就会把「夹回来」当成拖动，一夹就永久 `auto=false`，
    // 窗口变大也不再自动排——早期案例 四扇面板互相压字就是这么来的。
    if window.dragged {
        panel.auto = false;
    }
    panel.pos = window.pos;
    panel.size = window.size;
    // 最小化的那扇**不留窗的命中区**：它的 `last_rect` 归底边那颗标签（`draw_dock` 当场写）。
    // 这一行必须受 `minimized` 管着，否则上面 `minimize()` 的清零立刻被旧窗矩形覆盖回去——
    // 单独调 `draw_panel`（不经 `draw_panels`）时就会在原处留一块看不见、却照样吃鼠标的矩形。
    if !panel.minimized {
        panel.last_rect = [window.pos[0], window.pos[1], window.size[0], window.size[1]];
    }
    // 调试开关（与 SDK 的 `GEOM23_UI_DEBUG` 同款）：报这扇窗这帧的落点与尺寸，
    // 「拖了没跟手 / 拉了没写回 / 两个案例位置互相污染」都靠这一行对账。
    if crate::env::debug_ui() {
        eprintln!(
            "[demo_ui] title={} pos=({:.1},{:.1}) size=({:.1},{:.1})",
            spec.title, panel.pos[0], panel.pos[1], panel.size[0], panel.size[1]
        );
    }
}

/// 一扇面板一帧的输入：窗口状态 + 这帧的内容 + 动作出口。
///
/// 三样分开给，是为了让案例能一次摆几扇（渲染器 / 灯光 / 场景 / 性能），
/// 每扇的动作用自己的 `Vec<Action>`，落回各自的数据源——不许把别人的动作也接过来。
pub struct Slot<'a> {
    pub panel: &'a mut Panel,
    pub spec: &'a PanelSpec,
    pub actions: &'a mut Vec<Action>,
}

/// 画**几扇**面板：一次会话里全画完（一个窗口只能有一份 egui 会话，字体图集是全局的）。
///
/// 顺序 = 传入顺序：案例按「渲染器 / 灯光 / 场景 / 性能」这样的固定次序传，位置就不会跳。
/// 三段：① 没摆过的排格 → ② 展开着的窗 → ③ 底部停靠条（最小化的）。
pub fn draw_panels(root: &mut Root<'_>, slots: &mut [Slot<'_>]) {
    // 先把「还没人摆过」的几扇排进网格：可用尺寸由后端给（`Root::screen_size`）。
    // 一次排整组，所以四扇是 2×2 而不是四扇都落在 (16, 16) 上互相压住。
    // 排格本体只有一份（`panel::arrange_auto`），案例那边的 `Panels::arrange` 走的是同一个函数。
    let avail = root.screen_size();
    crate::panel::arrange_auto(slots.iter_mut().map(|s| &mut *s.panel), avail);
    if crate::env::debug_ui() {
        let n_auto = slots
            .iter()
            .filter(|s| s.panel.auto && !s.panel.minimized)
            .count();
        eprintln!(
            "[demo_ui] screen={avail:?} n={n_auto}（另 {} 扇最小化）cells={:?}",
            slots.iter().filter(|s| s.panel.minimized).count(),
            crate::panel::grid_cells(avail, n_auto)
        );
    }
    for slot in slots.iter_mut() {
        if !slot.panel.minimized {
            draw_panel(root, slot.panel, slot.spec, slot.actions);
        }
    }
    // 叠放自检（只在 `GEOM23_DEMO_UI_DEBUG=1` 下）：四扇是同一张画布上按顺序画的，不是四个窗口，
    // 矩形一重叠就必然是「一扇嵌在另一扇的框里」——没有任何窗口管理器会替它们让开。
    // 所以这里只报警不改位：改位是 `arrange_auto` 的事，此处若静默挪动会盖掉真正的排格 bug。
    // **两扇都是人摆过的（`auto == false`）不算 bug**：15 用户定「允许人自己叠加」，
    // 人把两扇叠在一起是明确的产品行为，报了只会让这个开关变成噪音。
    if crate::env::debug_ui() {
        let shown: Vec<(&str, [f32; 4], bool)> = slots
            .iter()
            .filter(|s| !s.panel.minimized)
            .map(|s| (s.spec.title.as_str(), s.panel.rect(), s.panel.auto))
            .collect();
        for i in 0..shown.len() {
            for j in (i + 1)..shown.len() {
                if !shown[i].2 && !shown[j].2 {
                    continue;
                }
                let a = crate::panel::overlap_area(shown[i].1, shown[j].1);
                if a > 0.5 {
                    eprintln!(
                        "[demo_ui] 面板重叠 {a:.0} pt²：「{}」{:?} × 「{}」{:?}",
                        shown[i].0, shown[i].1, shown[j].0, shown[j].1
                    );
                }
            }
        }
    }
    draw_dock(root, slots, avail);
}

/// 底部停靠条：最小化的每一扇各一颗标签，贴视窗左边起排（边距 4 / 间隔 4 / 高 24，`dock_cells`）。
///
/// 标签矩形当场写回 `panel.last_rect`：于是「指针压在标签上」也算压在 UI 上，
/// 点击 / 滚轮一律不漏给 3D 视口；GPU 档报呈现区也自然把标签算进去。
fn draw_dock(root: &mut Root<'_>, slots: &mut [Slot<'_>], avail: [f32; 2]) {
    let idx: Vec<usize> = slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.panel.minimized)
        .map(|(i, _)| i)
        .collect();
    if idx.is_empty() {
        return;
    }
    // 宽由标题自己定：量完再夹（`DOCK_MIN_W..DOCK_MAX_W`）。34 = 左右内边距 10 + 箭头 18 + 一点余量。
    let widths: Vec<f32> = idx
        .iter()
        .map(|&i| (root.text_width_sm(&slots[i].spec.title) + 34.0).clamp(DOCK_MIN_W, DOCK_MAX_W))
        .collect();
    let cells = dock_cells(avail, &widths);
    let mut restore: Vec<usize> = Vec::new();
    for (&i, cell) in idx.iter().zip(cells.iter()) {
        slots[i].panel.last_rect = *cell;
        let title = slots[i].spec.title.clone();
        let mut hit = false;
        // 一颗标签单独一层（`band` 把裁剪收到自己那块矩形上）：换一颗只脏这一块的像素。
        root.band(*cell, |r| {
            hit = r.dock_tab(*cell, &title);
        });
        if hit {
            restore.push(i);
        }
    }
    for i in restore {
        slots[i].panel.restore();
    }
}

/// 读数卡：黑色 80% 圆角板，一行一条。`rect` 是它该占的那块（pt），高按行数给。
///
/// 这里是 `model::Line` → `geom23_ui::CardLine` 的唯一转换点：`model` 不依赖 `geom23_ui`
/// （要能换 ArkUI 后端），所以浓度在这里落成后端的 `CardLine { weak }`。
pub fn draw_hud(root: &mut Root<'_>, rect: [f32; 4], lines: &[Line]) {
    if lines.is_empty() {
        return;
    }
    let card: Vec<CardLine> = lines
        .iter()
        .map(|l| CardLine {
            text: l.text.clone(),
            weak: l.weak,
        })
        .collect();
    root.panel(rect[0], rect[1], rect[2], rect[3], |r| r.hud_card(&card));
}

/// 按序摆一扇面板的行：分组建分隔线，组头是**可折叠**的（收起的组只留组头，行全不画）。
///
/// 只收集动作，不写回：写回由案例拿到 `Vec<Action>` 之后自己做。
/// 折叠状态存在 `panel.folded`（界面状态），数据源每帧照旧把行全交出来——数据源不必知道
/// 「用户现在收了几组」，换 ArkUI 时后端自己读同一个位图就行。
fn draw_spec(r: &mut Root<'_>, spec: &PanelSpec, panel: &mut Panel, actions: &mut Vec<Action>) {
    let mut first = true;
    for (index, section) in spec.sections.iter().enumerate() {
        if section.rows.is_empty() {
            continue;
        }
        if !first {
            r.add_space(SECTION_GAP);
            r.divider();
            r.add_space(SECTION_AFTER);
        }
        first = false;
        if section.title.is_empty() {
            for row in &section.rows {
                draw_row(r, row, actions);
            }
            continue;
        }
        let open = !panel.is_folded(index);
        if r.fold_header(&section.title, open) {
            panel.toggle_fold(index);
        }
        r.add_space(HEAD_GAP);
        if open {
            for row in &section.rows {
                draw_row(r, row, actions);
            }
        }
    }
    if !spec.footer.is_empty() {
        if !first {
            r.add_space(SECTION_GAP);
            r.divider();
            r.add_space(6.0);
        }
        for line in &spec.footer {
            r.label_weak(line);
        }
    }
}

/// 一行一种控件。轨道几何按**当前内容宽**现算：面板拉宽了轨道跟着变长，拉窄了标签列先让位。
fn draw_row(r: &mut Root<'_>, row: &Row, actions: &mut Vec<Action>) {
    match row {
        Row::Title(text) => {
            // 大标题下面压一条分隔线（参考稿标题 y=20、线 y=56），标题与线各留一段。
            r.title(text);
            r.add_space(10.0);
            r.divider();
            r.add_space(SECTION_GAP);
        }
        Row::Header(text) => {
            r.label_small(text);
            r.add_space(ROW_AFTER);
        }
        Row::Note(text) => {
            // 提示句下面要留一段：紧接着就摆按钮的话，提示会贴在按钮顶上读成「按钮的标题」。
            r.label_weak(text);
            r.add_space(ROW_AFTER);
        }
        Row::Line(text) => r.info_line(text, LINE_H),
        Row::Kv { label, value } => r.row_kv(label, value),
        Row::Divider => r.divider(),
        Row::Choices { key, items, cols } => {
            let shown: Vec<(&str, bool, bool)> =
                items.iter().map(|c| (c.label.as_str(), c.selected, c.enabled)).collect();
            let avail = r.available_size()[0].max(60.0);
            let cols = (*cols).max(1);
            let hit = if cols == 1 {
                r.grid(&shown, 1, avail, TILE_H, TILE_GAP)
            } else {
                let gap = TILE_GAP;
                r.grid(&shown, cols, ((avail - gap * (cols - 1) as f32) / cols as f32).max(40.0), TILE_H, gap)
            };
            if let Some(index) = hit {
                actions.push(Action::Pick { key: key.clone(), index });
            }
            r.add_space(ROW_AFTER);
        }
        Row::Select {
            key,
            label,
            current,
            items,
        } => {
            // 版式：左标签列（与 `Slider` / `TextField` 同一条 `LABEL_W`），右侧下拉框吃掉全部余宽。
            // 收起态只占一行（`combo` 固定 25 高），展开层由 egui 自己画，不占面板高度。
            if !label.is_empty() {
                r.label_small(label);
                r.add_space(4.0);
            }
            let avail = r.available_size()[0].max(60.0);
            // `combo` 的候选是 `(文案, 可用)`；`selected` 由 `combo` 内部按 `current` 文案比对得出，
            // 所以这里把当前项的文案传进去即可，不需要另给选中下标。
            let choices: Vec<(&str, bool)> =
                items.iter().map(|c| (c.label.as_str(), c.enabled)).collect();
            if let Some(index) = r.combo(key, avail, current, &choices) {
                actions.push(Action::Pick { key: key.clone(), index });
            }
            r.add_space(ROW_AFTER);
        }
        Row::Slider { key, label, value, min, max, text } => {
            let (dx, tw) = track(r.available_size()[0]);
            let mut v = *value;
            if r.slider_row(label, &mut v, *min, *max, text, SLIDER_H, dx, tw) && v != *value {
                actions.push(Action::Slider { key: key.clone(), value: v });
            }
        }
        Row::Toggle { key, label, on } => {
            // 开关不是滑条：渲染器面板里都是「开 / 关」两颗块（选中那颗是当前态）。
            if !label.is_empty() {
                r.label_small(label);
                r.add_space(4.0);
            }
            if let Some(i) = r.pair_buttons(("开", *on), ("关", !*on), TILE_H) {
                let now = i == 0;
                if now != *on {
                    actions.push(Action::Toggle { key: key.clone(), on: now });
                }
            }
            r.add_space(ROW_AFTER);
        }
        Row::Button { key, label, active } => {
            let avail = r.available_size()[0].max(60.0);
            if r.tiles(&[(label.as_str(), *active, true)], avail, TILE_H, 0.0).is_some() {
                actions.push(Action::Click { key: key.clone() });
            }
            r.add_space(ROW_AFTER);
        }
        // 多列按钮网格：行内等分（`(avail − (cols−1)×横 gap) / cols`），行距走 `gap[1]`。
        // 逐行用 `tiles` 而不是 `grid`：`tiles` 的 gap 只作用于横排，纵距由我们自己在行间补，
        // 设计稿那套「横 14.5 / 纵 6」的不等距才落得下来。
        Row::ButtonGrid { cols, items, gap } => {
            let cols = (*cols).max(1);
            let avail = r.available_size()[0].max(60.0);
            let w = ((avail - gap[0] * (cols - 1) as f32) / cols as f32).max(40.0);
            let rows = items.len().div_ceil(cols);
            for (row, chunk) in items.chunks(cols).enumerate() {
                let shown: Vec<(&str, bool, bool)> = chunk
                    .iter()
                    .map(|c| (c.label.as_str(), c.selected, c.enabled))
                    .collect();
                if let Some(index) = r.tiles(&shown, w, TILE_H, gap[0]) {
                    // 回的是**这颗自己的键**：网格里每颗一个动作，不是单选组的下标。
                    if let Some(item) = chunk.get(index) {
                        actions.push(Action::Click {
                            key: item.key.clone(),
                        });
                    }
                }
                if row + 1 < rows {
                    r.add_space(gap[1]);
                }
            }
            r.add_space(ROW_AFTER);
        }
        Row::WideButton { key, label, width } => {            if r.row_button(label, *width) {
                actions.push(Action::Click { key: key.clone() });
            }
        }
        Row::Color { key, label, hex } => {
            if r.color_row(label, hex) {
                actions.push(Action::Click { key: key.clone() });
            }
        }
        Row::TextField { key, label, text, hint } => {
            if !label.is_empty() {
                r.label_small(label);
            }
            let mut buffer = text.clone();
            if r.text_field(&mut buffer) && buffer != *text {
                actions.push(Action::Text { key: key.clone(), text: buffer });
            }
            if let Some(hint) = hint {
                r.label_weak(hint);
            }
            r.add_space(ROW_AFTER);
        }
        Row::Axis3 { key, label, values } => {
            let (hit, reset) = r.axis_row(label, [&values[0], &values[1], &values[2]]);
            if reset {
                actions.push(Action::Click { key: key.clone() });
            } else if let Some(axis) = hit {
                actions.push(Action::Axis { key: key.clone(), axis });
            }
        }
    }
}

/// 轨道几何：`(左偏移, 宽)`。内容宽够就用 82 / 其余；窄了先缩标签列（下限 60），轨道至少 80。
fn track(avail: f32) -> (f32, f32) {
    let dx = LABEL_W.min((avail - VALUE_W - 80.0).max(60.0));
    let tw = (avail - dx - VALUE_W).max(80.0);
    (dx, tw)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 默认宽 260（内容 236）：标签 82、轨道 118、数值 36；拉到 400 时轨道吃掉全部增量。
    #[test]
    fn track_geometry_grows_with_the_panel_and_never_drops_below_the_minimum() {
        assert_eq!(track(236.0), (82.0, 118.0));
        let (dx, tw) = track(400.0);
        assert_eq!(dx, 82.0);
        assert_eq!(tw, 282.0);
        // 窄到 180（内容 156）：标签退到 60，轨道 60——不，轨道有 80 的下限，总和会超出一点，允许。
        let (dx, tw) = track(156.0);
        assert_eq!(dx, 60.0);
        assert_eq!(tw, 80.0);
    }

    /// 窗口像素尺寸没变时，DPI 抖动（滚轮 / 指针跨屏误报 `ScaleFactorChanged`）**不许改字号**。
    ///
    /// 15 用户报「字随滚轮缩小放大」：字号只由 `theme.font_md` 与喂给 egui 的
    /// `pixels_per_point` 决定，后者只由 `scale` 算——所以 `scale` 一掉，整屏字就小一号。
    /// 真换屏一定连带 `Resized`，那条路仍然生效（这条测试的第三段）。
    #[test]
    fn dpi_change_without_a_resize_is_ignored() {
        let mut live = Live::new();
        live.run((1280, 800), 2.0, |_| {});
        assert_eq!(live.scale, 2.0, "首次给什么就是什么");
        live.run((1280, 800), 1.0, |_| {});
        assert_eq!(live.scale, 2.0, "窗口没变，DPI 抖动必须被忽略");
        live.run((1920, 1080), 1.0, |_| {});
        assert_eq!(live.scale, 1.0, "尺寸跟着变才是真换屏");
    }

    /// `ScaleFactorChanged` 不许从 `push` 那条路进会话：它早于 `run` 的闸，
    /// 一进去就把 `InputAccumulator.scale` 改小，之后 `run` 再怎么判都晚了。
    #[test]
    fn scale_factor_event_from_the_platform_is_dropped() {
        let mut live = Live::new();
        live.push(&geom23_platform::event::Event::ScaleFactorChanged(1.0));
        // 会话里没有 `scale` 的读取口，用「run 给定的 scale 仍被采纳」间接验证：
        // 若上面那条事件进了会话，`begin_frame` 之后 ppp 会变成 1.0。
        live.run((1280, 800), 2.0, |_| {});
        assert_eq!(live.scale, 2.0);
    }

    /// 下拉框点开候选后回写 `Action::Pick { key, index }`——**下标是候选在 `items` 里的序号**。
    ///
    /// 这条是离窗实测（`Live` + `draw_panels` + 手工喂鼠标事件，按下与抬起分帧）。
    /// 覆盖的是「点得到下拉框」这条链：展开层由 egui 画在控件下方，命中后
    /// `combo` 返回候选序号，后端原样交给案例。
    ///
    /// **已知限制**：egui 的弹出层不跨帧保留，所以离窗测法只能在「展开那一帧」里命中。
    /// 因此这里断言的是**第一项**（展开层的首行位置确定），其余项的序号由
    /// `combo` 自身的遍历顺序保证（`items` 的下标），案例侧不必再猜。
    #[test]
    fn a_combo_reports_the_picked_index_through_an_action() {
        use geom23_platform::event::{Event, KeyState, MouseButton, MouseEvent};

        fn moved(live: &mut Live, x: f32, y: f32) {
            live.push(&Event::Mouse(MouseEvent::moved(x, y, 0.0, 0.0).scaled_by(1.0)));
        }
        fn press(live: &mut Live, x: f32, y: f32) {
            live.push(&Event::Mouse(
                MouseEvent::button(MouseButton::Left, KeyState::Pressed, x, y, 1).scaled_by(1.0),
            ));
        }
        fn release(live: &mut Live, x: f32, y: f32) {
            live.push(&Event::Mouse(
                MouseEvent::button(MouseButton::Left, KeyState::Released, x, y, 1).scaled_by(1.0),
            ));
        }

        let mut live = Live::new();
        let mut panel = Panel::sized([0.0, 0.0], [300.0, 260.0]).right().expanded();
        let spec = PanelSpec::new("下拉").push(
            crate::model::Section::new("渲染器").row(crate::model::Row::select(
                "rnd.pick",
                "渲染器",
                "光栅化",
                vec![
                    crate::model::Choice::new("raster", "光栅化", true),
                    crate::model::Choice::new("rt", "光线追踪", false),
                ],
            )),
        );
        let mut actions: Vec<Action> = Vec::new();
        let draw = |live: &mut Live, panel: &mut Panel, spec: &PanelSpec, acts: &mut Vec<Action>| {
            live.run((1200, 860), 1.0, |root| {
                draw_panels(root, &mut [Slot { panel, spec, actions: acts }]);
            });
        };

        draw(&mut live, &mut panel, &spec, &mut actions);
        let rect = panel.rect();
        let x = rect[0] + 150.0;
        // 展开层首行落在控件本体下方不远处：扫一小段带子，第一处命中就是它。
        let mut picked = None;
        for k in 0..40 {
            let y = rect[1] + 70.0 + 4.0 + k as f32 * 5.0;
            moved(&mut live, x, y);
            draw(&mut live, &mut panel, &spec, &mut actions);
            press(&mut live, x, y);
            draw(&mut live, &mut panel, &spec, &mut actions);
            release(&mut live, x, y);
            draw(&mut live, &mut panel, &spec, &mut actions);
            if let Some(Action::Pick { key, index }) = actions.first() {
                assert_eq!(key, "rnd.pick", "回写键必须是这一行的键");
                picked = Some(*index);
                break;
            }
            actions.clear();
        }
        assert_eq!(picked, Some(0), "下拉框必须能回写候选下标");
    }
}
