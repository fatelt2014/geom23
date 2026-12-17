// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**模型导入导出案例**的壳——开窗、填底色、每帧画一扇「导入导出面板」、把点击落地。
//!   面板数据与按钮落地在 `ui.rs`，扫目录 / 读写盘在 `files.rs`，格式与编解码在 `crate::io`。
//! 参数和返回：`run()` 开窗跑到关窗（`GEOM23_FRAMES=N` 跑够 N 帧自动退，冒烟用）。
//! 一般用法：`cargo run -p geom23-demo-model-io --bin geom23-demo-model-io --release`；
//!   `GEOM23_WINDOW=WxH` 改窗口尺寸（pt）。
//! 用在案例：`03_geom23_demo/04_io`（本 crate 的 `[[bin]]`）。
//!
//! ## 为什么这个案例没有 3D 视口
//!
//! 本案例是 **IO 段**的案例：它验的是「文件 ↔ 模型」这条链和那扇面板，不验光栅化
//! （渲染器只住 `01_renderer`，案例不自己开第二条软光栅）。所以画面就是一块深色底 +
//! 一扇面板，导入的模型只报「几个 / 多少三角形」——要看画面请看带视口的案例。
//!
//! ## 面板长什么样
//!
//! 严格照设计稿 `导入导出面板.svg`：标题条写「导入导出面板」，下面一颗 **2 列 × 4 行**
//! 按钮网格（左列导入、右列导出；行序 USD → FBX → glTF 2.0 → OBJ），底部一条分隔线 +
//! 一行状态。**导出 / 导入都会弹操作系统的文件夹选择框**（不是自绘的文件浏览器）。

mod files;
mod ui;

use geom23_core::error::Result;
use geom23_core::math::Color;
use geom23_demo_ui::{Action, Overlay, Panel, PanelRect, Slot};
use geom23_engine::app::{App, Frame};
use geom23_engine::config::{EngineConfig, PresentMode};
use geom23_engine::runner;
use geom23_platform::window::NativeHandle;

use files::Loaded;

/// 视口底色：与面板底板同档的深灰（`#1E1E1E`），面板浮上去才有「一块桌面」的感觉。
const BG: Color = Color::from_hex(0x001E_1E1E);

/// 面板默认尺寸（pt）：**口径在 `demo_ui::io`**（设计稿 372 宽的同档），案例不另定一套。
const PANEL_SIZE: [f32; 2] = geom23_demo_ui::io::PANEL_SIZE;

/// 窗口标题。
const WINDOW: &str = "geom23 — 模型导入导出（导入导出面板）";

/// 案例的壳：一扇面板、一份覆盖层、一份「已经导入了什么」。
struct IoCase {
    /// 覆盖层（`demo_ui`）：一个窗口只有这一份会话。
    overlay: Overlay,
    /// 「导入导出面板」的窗口状态：默认展开、自动贴视窗右侧。
    panel: Panel,
    /// 已经导进来的模型（案例不预置任何模型，这里一开始是空的）。
    loaded: Vec<Loaded>,
    /// 面板底部那一行：上一次动作的结果。
    note: String,
}

impl IoCase {
    fn new() -> Self {
        Self {
            overlay: Overlay::new(),
            // 面板位置 / 尺寸 / 排格全归 `Panel`：案例不算矩形。
            // **默认展开**：这扇面板就是本案例的全部内容，收起来等于开了一个空窗口。
            panel: Panel::sized([0.0, 0.0], PANEL_SIZE).right().expanded(),
            loaded: Vec::new(),
            note: "就绪：点「导入」选一个文件夹，把里面的模型读进来".to_owned(),
        }
    }

    /// 量一下现在载入了多少：`(模型数, 三角形数)`。
    fn totals(&self) -> (usize, usize) {
        let tris = self.loaded.iter().map(|l| l.mesh.triangle_count()).sum();
        (self.loaded.len(), tris)
    }

    /// 画面板并贴层：喂事件 → 画（收回动作）→ 落地 → 贴像素。
    ///
    /// 顺序铁律：先填底（`frame.fill`），再贴面板——反过来整块底色会把面板盖掉。
    fn ui(&mut self, frame: &mut Frame<'_>) {
        let spec = ui::spec(&self.note);
        self.overlay.feed(frame);
        let mut acts: Vec<Action> = Vec::new();
        {
            let Self {
                overlay, panel, ..
            } = self;
            overlay.run(frame, |root| {
                geom23_demo_ui::draw_panels(
                    root,
                    &mut [Slot {
                        panel,
                        spec: &spec,
                        actions: &mut acts,
                    }],
                );
            });
        }
        // 落地：点了八颗按钮之一 → 弹系统的文件夹选择框（**这一步会阻塞到用户选完**）→
        // `files` 真读写盘 → 一行状态。父窗口句柄从本帧拿，对话框因此挂在我们的窗口上。
        let owner: NativeHandle = frame.native_handle();
        if let Some(msg) = ui::apply(
            &acts,
            &mut self.loaded,
            owner,
            geom23_platform::dialogs::pick_folder,
        ) {
            println!("{msg}");
            self.note = msg;
        } else if acts.iter().any(|a| matches!(a, Action::Click { .. })) {
            // 本面板没认这个键（别的面板的动作串进来了）：不吞，留给日志。
            // 面板是独立窗口，动作本不该串——串了就是案例接线错了，宁可吵一句。
            eprintln!("[demo_model_io] 收到不认识的键：{acts:?}");
        }
        let rects: Vec<PanelRect> = [self.panel]
            .iter()
            .filter(|p| !p.minimized)
            .map(|p| p.rect())
            .collect();
        self.overlay.present(frame, rects.iter().copied());
    }
}

impl App for IoCase {
    fn start(&mut self) -> Result<()> {
        let (models, tris) = self.totals();
        println!("{WINDOW} 已开窗：{models} 个模型 · {tris} 个三角形（起步是空的，模型只来自你选的那个文件夹）。");
        println!(
            "面板（视窗右侧）：左列「导入 USD / FBX / glTF2.0 / OBJ」，右列「导出」同四格式；\
             点任意一颗都会弹出**系统的文件夹选择框**。"
        );
        println!(
            "导入 = 把所选文件夹里该格式的文件全部读进来；导出 = 把已导入的模型写成该格式、落到所选文件夹。"
        );
        println!("提示：面板标题条点一下 = 最小化（收起后只剩屏幕底部一颗标签，点它还原）。");
        Ok(())
    }

    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()> {
        // 一帧两笔：先铺底色（整块后缓冲），再贴面板那几块矩形。
        frame.fill(BG);
        self.ui(frame);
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
        // 默认窗口只服务这一扇面板：够宽能放下两列按钮、够高能放下四行 + 一行状态。
        .unwrap_or((980, 620));

    let config = EngineConfig::new(WINDOW, win_w, win_h)
        .with_max_frames(max_frames)
        .with_present_mode(PresentMode::Vsync);

    match runner::run(config, IoCase::new()) {
        Ok(()) => {}
        Err(geom23_core::error::Error::Unsupported(_)) => {
            println!("本案例仅在 Windows 下可用；当前平台跳过开窗。");
        }
        Err(err) => {
            eprintln!("模型导入导出案例开窗失败：{err}");
        }
    }
}
