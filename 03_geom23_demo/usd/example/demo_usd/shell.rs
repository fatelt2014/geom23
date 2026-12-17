// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范小案例的**壳**——窗口、尺寸、拼 `Plan`、上屏、以及**那一扇**面板
//!   「导入导出面板」（`demo_ui::io` 版式，八颗按钮 = 四格式 × 导入 / 导出，点一颗弹**系统文件夹选择框**）。
//!   场景真值（USD `Stage`）在 `mod.rs`，面板数据与按钮落地在 `io_panel.rs`；本文件不造模型、
//!   不造材质、不造灯，只做「取场景 → 拼 `Plan` → 交内置视口渲染器 → 上屏 → 贴 UI」。
//!
//! ## 早先那扇「USD 文档」面板已删
//!
//! 自绘浏览器（目录输入框 + 子目录 / 文件两个下拉 + 转到 / 上一级 / 刷新 + 写死落点导出）连同
//! `ui.rs` / `browse.rs` 一并删掉了：用户要的是点一下弹**操作系统的**文件夹选择框。
//! 现在导出 / 导入只有一条路 —— `io_panel::{export_via_picker, import_via_picker}`，
//! 面板八颗按钮与 `S` / `I` 键都走它。
//! 参数和返回：`run()` 开窗跑到底；`UsdCase` 实现 `App` 的 `start` / `frame`。
//! 一般用法：`cargo run -p geom23-demo-usd --bin geom23-demo-usd --release`；
//!   `GEOM23_WINDOW=WxH` 改窗口，`GEOM23_FRAMES=N` 跑够 N 帧自动退出（冒烟用），
//!   `GEOM23_USD_OUT=<路径>` 改导出 / 导入的 `.usda` 落点（默认 `03_geom23_demo/usd/demo_usd.usda`）。
//! 用在案例：`03_geom23_demo/usd/example/demo_usd`（默认档 = 内置视口渲染器，`Kind::default_kind()`）。
//!
//! ## 为什么默认档就是内置视口
//!
//! `BuiltinViewport` 是 `01_renderer/viewport` 里那台「一台软目标 + 一条可选 GPU 链」的视口渲染器，
//! `Kind::default_kind()` 已经按「有显卡走显卡、没有走 CPU」定过档。本案例不做渲染器切换：换档是
//! `01_renderer` 的事，案例只按默认档把画面交上去（`1/2/3` 键只是同一台视口的执行链档位）。
//!
//! ## 事件只有一处
//!
//! 本文件**不 `match Event`**：所有鼠标 / 键盘状态都由 `05_input::Input` 收好，这里只问
//! 「这一帧按下了吗 / 指针在哪 / 滚轮几行」，然后决定「谁该动」。

use std::time::Instant;

use geom23_core::error::Result;
use geom23_demo_light::camera::Drag;
use geom23_demo_light::input::Input;
use geom23_demo_perf::{Card, Painted, Snapshot};
use geom23_demo_ui::{Action, Overlay, Panel, PanelRect, Slot};
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, Path, PresentMode};
use geom23_engine::runner;
use geom23_pipeline::pick::Choice;
use geom23_pipeline::shortcut::{Keymap, Switch};
use geom23_pipeline::viewport::{BuiltinViewport, Kind};
use geom23_platform::dialogs;
use geom23_platform::event::MouseButton;

use super::{keys, DemoScene};

/// 本案例只接了内置视口渲染器（键 `4`）：按到另两台的键（`5` / `6`）会被切换器忽略。
const SUPPORTED: [Choice; 1] = [Choice::Viewport];

/// USD 规范小案例的壳：一份场景（USD `Stage` 真值）+ 一台内置视口渲染器 + 一份输入状态 + 一扇面板。
struct UsdCase {
    /// 场景本体（舞台 / 派生的网格与贴图 / 机位 / 灯与天光）。
    scene: DemoScene,
    /// 内置视口渲染器：软目标 + 可选 GPU 链，默认档由 `Kind::default_kind()` 定。
    view: BuiltinViewport,
    /// 渲染器切换器（货架 `geom23_pipeline::shortcut::Switch`）：执行链 + 渲染器 + 键位表 +
    /// 读数卡的「当前渲染器」与提示行全归它，壳不自己拼字符串。
    switch: Switch,
    /// 上一帧的客户区尺寸（变了就重建软目标）。
    viewport: (u32, u32),
    /// 本帧输入（全仓唯一的事件维护点）。
    input: Input,
    /// 覆盖层（`demo_ui`）：一个窗口只有这一份会话；窗壳 / 按钮 / 贴层像素全归它。
    overlay: Overlay,
    /// 「导入导出面板」（`demo_ui::io`）的窗口状态（位置 / 尺寸 / 折叠）：默认展开、贴视窗右侧。
    /// **全案例只有这一扇面板**——早先那扇自绘浏览器的「USD 文档」面板已按用户要求整扇删掉。
    io_panel: Panel,
    /// 那扇面板「提示信息」组里的最后一句（启动时是「点一颗按钮会弹系统文件夹框」）。
    io_note: String,
    /// 性能读数卡（`03_geom23_demo/demo_perf`）：**只有一块卡**，位置 / 宽 / 字号 / 底色都在卡里。
    perf: Card,
    /// 卡抬头现在写的是哪台渲染器的规范名（切显示模式 / 换档就跟不上，要换卡）。
    perf_for: String,
    /// 上一帧光栅段耗时（ms）——报给卡，壳不解释它。
    t_raster: f32,
    /// 上一帧上屏耗时（ms）。
    t_present: f32,
    /// 上一帧回调总耗时（ms）：卡的中位 / p99 / 卡顿都从这个窗口算。
    frame_ms: f32,
    /// 「这条 GPU 链没出图、回落 CPU」这件事报过没有（报过就不再刷屏，出图后复位）。
    fallback_reported: bool,
}

impl UsdCase {
    fn new() -> Self {
        let scene = DemoScene::new();
        let view = BuiltinViewport::new(Kind::default_kind(), (1, 1));
        // 本案例只接内置视口：切换器把「现在哪台 / 哪条链 / 键位表」记在一处，键 `1/2/3` 换链、`4` 选它。
        let switch = Switch::with(Choice::Viewport, view.kind(), &SUPPORTED, Keymap::DEFAULT);
        // 读数卡：抬头与提示行都从切换器要（货架给的规范名 / 键位表派生），壳不拼字符串。
        let perf_for = switch.profile();
        let perf = Card::new(perf_for.clone()).hint(switch.hint());
        Self {
            scene,
            view,
            switch,
            viewport: (0, 0),
            input: Input::new(),
            overlay: Overlay::new(),
            // 面板位置 / 尺寸 / 自动排格全归 `Panel`：案例不算矩形。
            // 默认展开 + 贴视窗右边，和左上角读数卡错开。
            // 导入导出面板：尺寸 / 两列 / 「提示信息」组全由 `demo_ui::io` 定，这里只声明「贴右、展开」。
            io_panel: Panel::sized([0.0, 0.0], geom23_demo_ui::io::PANEL_SIZE)
                .right()
                .expanded(),
            io_note: "点「导入」或「导出」，会打开系统的文件夹选择框".to_owned(),
            perf,
            perf_for,
            t_raster: 0.0,
            t_present: 0.0,
            frame_ms: 0.0,
            fallback_reported: false,
        }
    }

    /// 指针是否压在 UI 上（读数卡 / 导入导出面板）：压在 UI 上时，按下 / 拖 / 滚轮一律不许到相机。
    ///
    /// 主判据是 `Overlay::blocks`（上一帧真画出来的层矩形）；还没画过的那一帧退回 `Panel::hit`
    /// 的几何判。
    fn ui_hit(&self, x: f32, y: f32) -> bool {
        self.perf.blocks(x, y) || self.overlay.blocks(x, y) || self.io_panel.hit(x, y)
    }

    /// 客户区变了：软目标跟着重建（渲染尺寸 = 显示尺寸，本案例不做超采样）。
    fn resize(&mut self, px: (u32, u32)) {
        self.viewport = px;
        self.view.resize((px.0.max(1), px.1.max(1)));
    }

    /// 视口高宽比（相机要它，算一次）。
    fn aspect(&self) -> f32 {
        self.viewport.0 as f32 / self.viewport.1.max(1) as f32
    }

    /// 画**那一扇**面板（导入导出）并贴层：一帧三步「喂事件 → 画（收回动作）→ 落地 → 贴」。
    ///
    /// 必须在 3D 上屏之后调（`draw` 里已经贴完整帧），否则面板像素会被整帧盖掉。
    /// 面板只交数据（`io_panel::spec`），窗壳 / 按钮 / 圆角 / 贴层像素全归 `demo_ui`。
    fn ui(&mut self, frame: &mut Frame<'_>, gpu: bool) {
        let io_spec = super::io_panel::spec(&self.io_note);
        self.overlay.feed(frame);
        let mut io_acts: Vec<Action> = Vec::new();
        {
            let Self {
                overlay, io_panel, ..
            } = self;
            overlay.run(frame, |root| {
                geom23_demo_ui::draw_panels(
                    root,
                    &mut [Slot {
                        panel: io_panel,
                        spec: &io_spec,
                        actions: &mut io_acts,
                    }],
                );
            });
        }
        // 导入导出面板：点一颗 → **系统文件夹框**（模态，阻塞到选完 / 取消）→ 真读写盘。
        // 父窗口句柄从帧上要——对话框要跟着本窗口最小化，不能是孤零零一个。
        if let Some(msg) = super::io_panel::apply(
            &mut self.scene,
            &io_acts,
            self.viewport,
            frame.native_handle(),
            dialogs::pick_folder,
        ) {
            println!("{msg}");
            self.io_note = msg;
        }
        let rects: Vec<PanelRect> = [self.io_panel]
            .iter()
            .filter(|p| !p.minimized)
            .map(|p| p.rect())
            .collect();
        self.overlay.present(frame, rects.iter().copied());
        // GPU 档才报呈现区：本案例全贴图帧按设计走 CPU 软光栅（整帧 `present_bgra`），这条分支只在
        // 用户切到真能出图的 GPU 链时走到——报面板那几块，免得被交换链盖回 3D。
        if gpu {
            frame.set_present_regions(&self.overlay.regions(&rects));
        }
    }

    /// 事件 → 动作：只碰指针（转 / 平移 / 推拉），按键分发在 `keys.rs`。
    fn pump(&mut self, frame: &Frame<'_>) {
        let h_pt = frame.size().1.max(1.0);
        // 父窗口句柄：`S` / `I` 弹的系统文件夹框要跟着本窗口（对话框不该是孤零零一个）。
        let native = frame.native_handle();
        // ⚠⚠ 接入点⑦·输入：**全仓唯一**的事件维护点是 `05_input::Input`。
        // ⚠⚠ 只准这样接：`self.input.pump(frame.events())`，之后只问「按下 / 抬起 / 移动 / 滚轮 / 按键」。
        // ⚠⚠ 不许：在这里 `match Event`，或自己算「算不算点击」的那套容差。
        // ⚠⚠ 后果：第二份输入层——同一帧两个地方判点击，选中与视角会互相抢。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §一 条 16 + `00_必读/11`（事件只有一处）。
        self.input.pump(frame.events());

        // 指针压在 UI 上（读数卡 / 文档面板）：那块是 UI，不是画布——按下 / 拖 / 滚轮都不许落到场景。
        // 判据只有一处（`ui_hit`：`Overlay::blocks` 的上一帧层矩形 + `Panel::hit` 兜底），壳不自己算矩形。
        let over_ui = self
            .ui_hit(self.input.cursor_pt().0, self.input.cursor_pt().1);

        // 丢焦点 / 被抢指针：拖动一律断开，别「粘住」在按着状态。
        if self.input.focus_lost() || self.input.capture_lost() || self.input.pointer_left() {
            self.scene.rig.end();
        }

        // 左键转、右键平移：只调 `02_camera::Rig`（唯一一份导航与限位）。
        if self.input.just_pressed(MouseButton::Left) && !over_ui {
            self.scene.rig.begin(Drag::Rotate, self.input.cursor_pt());
        }
        if self.input.just_pressed(MouseButton::Right) && !over_ui {
            self.scene.rig.begin(Drag::Pan, self.input.cursor_pt());
        }
        if self.input.just_released(MouseButton::Left) || self.input.just_released(MouseButton::Right)
        {
            self.scene.rig.end();
        }
        if let Some(pos) = self.input.moved_pt() {
            if !over_ui {
                self.scene.rig.drag_to(pos, h_pt);
            }
        }
        let lines = self.input.wheel_lines();
        if lines != 0.0 && !over_ui {
            self.scene.rig.wheel(lines);
        }
        // 指针部分到此为止。按键改的是「长期配置」（机位复位 / 显示模式 / 执行链 / 导出与导入文档 /
        // 面板收起与展开），与这一帧的画面无关，放在 `keys.rs` 里单独一张表——加键只动那个文件。
        // `S` / `I` / `Tab` 与面板 USD 那两颗按钮调同一个落地函数，返回值是同一句状态行：这里刷新面板状态区。
        if let Some(msg) = keys::apply(
            &self.input,
            &mut self.scene,
            &mut self.view,
            &mut self.switch,
            &mut self.io_panel,
            native,
            self.viewport,
        ) {
            println!("{msg}");
            self.io_note = msg;
        }
    }

    /// 画一帧：取场景 → 拼 `Plan` → 内置视口渲染器 → 上屏。返回 `true` = GPU 直出（已在交换链上）。
    fn draw(&mut self, frame: &mut Frame<'_>) -> bool {
        let (vw, vh) = self.viewport;
        let cam = self.scene.camera(self.aspect());

        // 本轮要画的实例：全由 USD 舞台求值派生（几何 / 世界矩阵 / 材质绑定 / 贴图）。
        let items = self.scene.items();
        // 灯表整表交出去：折算只有 `Lighting::fold` 一处，案例不再乘系数。
        let lights = self.scene.folded_lights();

        // ⚠⚠ 接入点⑨·Plan 拼装：拼法只有一处（`DemoScene::plan`），壳只**调用**。
        // ⚠⚠ 只准这样接：`self.scene.plan(&items, &lights, &cam, (vw, vh))`。
        // ⚠⚠ 不许：在壳里补字段，或改 `items` 顺序去凑某台渲染器的口味。
        // ⚠⚠ 后果：两个拼装点，换渲染器档位时一边新一边旧，画面与面板对不上。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §7.3 条 3 + `00_必读/11`。
        let plan = self.scene.plan(&items, &lights, &cam, (vw, vh));

        // ⚠⚠ 接入点⑩·呈现权：上屏权在 `01_renderer`，壳只「交出去」或「贴软目标像素」。
        // ⚠⚠ 只准这样接：`if self.view.draw(frame, &plan) { return; }`，否则 `frame.present_bgra(..)`。
        // ⚠⚠ 不许：`draw` 返回 `true` 之后再 `present_bgra` 一次，也不许在壳里开第二条软光栅。
        // ⚠⚠ 后果：叠两次 = 撕裂 / 双份像素；两条呈现路 = GPU 与 CPU 画的东西不一致。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §七（呈现权）+ `00_必读/11`。
        let t_draw = Instant::now();
        if self.view.draw(frame, &plan) {
            // GPU 直出：上屏就在这一句里完成，等不到 `present_bgra`。
            self.t_present = t_draw.elapsed().as_secs_f32() * 1000.0;
            self.t_raster = self.t_present;
            return true;
        }
        self.t_raster = t_draw.elapsed().as_secs_f32() * 1000.0;

        let t_present = Instant::now();
        let target = self.view.target();
        let (src, sw, sh) = (target.pixels(), target.width(), target.height());
        frame.present_bgra(src, sw, sh);
        self.t_present = t_present.elapsed().as_secs_f32() * 1000.0;
        false
    }
}

impl App for UsdCase {
    fn start(&mut self) -> Result<()> {
        let stage = self.scene.stage();
        println!(
            "USD 规范小案例已开窗：整个场景是一份 `geom23_usd::Stage`（/World）——立方体贴 logo 贴图、小球贴 horse 贴图，各绑一份 UsdPreviewSurface。"
        );
        println!(
            "舞台：{} 个 prim · {} 个 Mesh · {} 份材质 · {} 张贴图 · {} 台相机 · 附加灯 {} 盏 + 太阳（{}° / {}°）。",
            stage.nodes.len(),
            stage.meshes.len(),
            stage.materials.len(),
            stage.textures.len(),
            stage.cameras.len(),
            self.scene.lights().len().saturating_sub(1),
            super::SUN_ELEVATION_DEG,
            super::SUN_AZIMUTH_DEG,
        );
        match self.scene.resource_note() {
            Some(note) => eprintln!("[demo_usd] 贴图未接入（对应材质退化为纯色）：{note}"),
            None => println!(
                "贴图：立方体 {} · 小球 {}（USD 资产路径同相对路径；sRGB → 线性，V=0 在行首）",
                super::CUBE_TEXTURE_ASSET,
                super::SPHERE_TEXTURE_ASSET
            ),
        }
        println!(
            "默认档 = 内置视口渲染器（Kind::default_kind()），共 {} 个三角形。",
            self.scene.total_triangles()
        );
        println!(
            "视窗操作：左键拖 = 旋转 · 右键拖 = 平移 · 滚轮 = 推拉 · R 复位 · T 切显示模式（光照/纹理/线框）· P 打印相机参数 · S 导出 .usda（弹框选目录）· I 导入（弹框选目录里最新的 .usda）· 1/2/3 换执行链 · Tab 收起 / 展开面板。"
        );
        println!(
            "面板「导入导出面板」（视窗右侧，全案例就这一扇）：八颗按钮——四种格式（USD / FBX / glTF 2.0 / OBJ）× 导入 / 导出；点任何一颗都会弹**操作系统的文件夹选择框**（取消就说「已取消」，不碰场景）。"
        );
        println!(
            "提示：面板标题条点一下 = 收起（收起后只剩屏幕底部一颗标签）；按 Tab 或点那颗标签就能展开。"
        );
        // 启动时导出一次：`.usda` 是舞台的文档投影（相机 / 镜头 / 分辨率按起手机位与默认窗口写进去）。
        // 与面板「导出USD」按钮、`S` 键同一个落地函数（`io_panel::export`），文案只有一份。
        let path = super::default_export_path();
        let msg = super::io_panel::export(
            &mut self.scene,
            geom23_3d::loader::ModelFormat::Usd,
            super::START_SIZE,
            &path,
        );
        println!("{msg}");
        self.io_note = msg;
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        let t0 = Instant::now();
        // **先认尺寸，再读输入**：`pump` 里的指针换算吃的是这一帧的物理像素视口，
        // 而视口只有 `resize` 之后才是这一帧的；反过来的话首帧 `viewport = (0, 0)`。
        let px = frame.size_px();
        if px != self.viewport || self.viewport == (0, 0) {
            self.resize(px);
        }
        self.pump(frame);
        // 显示模式 / 执行链 / 渲染器刚换过：卡抬头写的是渲染器规范名，名不对就是读数说谎，先换卡。
        if self.perf_for != self.switch.profile() {
            self.perf_for = self.switch.profile();
            self.perf = Card::new(self.perf_for.clone()).hint(self.switch.hint());
        }
        let gpu = self.draw(frame);

        // 这一帧的像素是谁出的：口径只有一处（视图层给的 `CpuReason`），壳不自己推。
        // 贴图帧按设计走 CPU 软光栅（`draw_mesh_surface_textured`），那不算回落。
        let painted = if gpu {
            Painted::Gpu
        } else if self.view.soft_filled() {
            Painted::GpuReadback
        } else {
            match self.view.cpu_reason() {
                Some(reason) if reason.is_fault() => Painted::CpuFallback,
                _ => Painted::CpuByDesign,
            }
        };
        // 回落不许静默：**只报真故障**，只报一次。按设计走 CPU 不刷这一句（那是正常路径）。
        if painted == Painted::CpuFallback && !self.fallback_reported {
            self.fallback_reported = true;
            eprintln!(
                "[demo_usd] {} 未出图，本帧回落 CPU —— {}",
                self.view.kind().label(),
                self.view.gpu().label()
            );
        } else if painted.is_painted() {
            self.fallback_reported = false;
        }

        // ⚠⚠ 接入点⑪·性能读数卡：读数只由 `demo_perf::Card` 生成。
        // ⚠⚠ 只准这样接：`Snapshot { … }` → `card.present(frame, &snap)`，且**在 3D 上屏之后**。
        // ⚠⚠ 不许：壳里拼读数文字、自己定卡的位置 / 宽 / 字号 / 底色，或再开第二个 `Overlay`。
        // ⚠⚠ 后果：卡与数据两处走样——面板上的数就和画面不是一个东西。
        // ⚠⚠ 依据：`00_doc/00_必读/03_geom23 USD 规范.md` §4.11 · `03_geom23_demo/demo_perf/README.md`。
        let stats = self.view.stats();
        let total = self.scene.total_triangles();
        let snap = Snapshot {
            models: self.scene.model_count(),
            total_tris: total,
            // 贴图帧走 CPU 软光栅：`stats().triangles` 就是本帧真画的面数。
            drawn_tris: if painted.is_painted() {
                total
            } else {
                stats.triangles
            },
            lights: self.scene.lights().len(),
            culled: stats.culled,
            scene_ms: self.view.ms,
            raster_ms: self.t_raster,
            present_ms: self.t_present,
            // 上一帧的回调总耗时：卡的中位 / p99 / 卡顿都从这个窗口算（本帧的还没跑完）。
            frame_ms: self.frame_ms,
            driver: Some(self.view.kind().label()),
            painted,
        };
        self.perf.present(frame, &snap);
        // 顺序铁律：先贴 3D 整帧（`draw`），再贴读数卡（`perf.present`），最后贴面板（`ui`）——
        // 反过来面板像素会被整帧盖掉。
        self.ui(frame, gpu);
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
        Ok(())
    }
}

/// 独立开窗入口。
pub fn run() {
    let max_frames: u32 = std::env::var("GEOM23_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let (win_w, win_h) = std::env::var("GEOM23_WINDOW")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?))
        })
        .filter(|(w, h)| *w >= 320 && *h >= 240)
        // 默认开窗够放下左上角那块读数卡（23 行 ≈ 392 pt，加 4 pt 内缩）：卡是固定字号，
        // 窗口高度就是它的下限，开小了卡的下半截会被窗口裁掉。
        .unwrap_or((1200, 860));

    let config = EngineConfig::new("geom23 — USD 规范小案例（立方体 × logo + 小球 × horse）", win_w, win_h)
        .with_view(Path::Viewport3d)
        .with_max_frames(max_frames)
        .with_present_mode(PresentMode::Vsync);

    match runner::run(config, UsdCase::new()) {
        Ok(()) => {}
        Err(geom23_core::error::Error::Unsupported(_)) => {
            println!("本案例仅在 Windows 下可用；当前平台跳过开窗。");
        }
        Err(err) => {
            eprintln!("USD 规范小案例开窗失败：{err}");
        }
    }
}
