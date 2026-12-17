// USD 符合性待核：未过契约 §21 三闸
//! 是什么：启动入口：建窗、跑消息循环、收尾。
//! 参数和返回：run(config, app) -> Result；每帧回调里调用 App。
//! 一般用法：案例只写一行 run，不碰平台层。
//! 用在案例：全部案例

use std::cell::RefCell;
use std::rc::Rc;

use geom23_core::error::{Error, Result};
#[cfg(target_os = "windows")]
use geom23_platform::event::Event;

use crate::app::App;
use crate::config::EngineConfig;
#[cfg(target_os = "windows")]
use crate::render_state::RenderState;

/// 启动应用：建窗、跑消息循环、收尾。阻塞到窗口关闭。
///
/// `App` 用 `Rc<RefCell<_>>` 持有：平台入口的回调必须 `'static`（消息循环存活期
/// 不短于任何借用），所以不能把 `&mut app` 搬进去。回调里只持有 `Rc` 克隆，
/// 函数返回后 `run` 手上还有一份，`exit` 才能一定被调用。
pub fn run<A: App + 'static>(config: EngineConfig, mut app: A) -> Result<()> {
    app.start()?;
    let app = Rc::new(RefCell::new(app));
    let result = run_platform(&config, Rc::clone(&app));
    app.borrow_mut().exit();
    result
}

#[cfg(target_os = "windows")]
fn run_platform<A: App + 'static>(config: &EngineConfig, app: Rc<RefCell<A>>) -> Result<()> {
    use geom23_platform::win::window::{run_window_with_events, Flow};
    use geom23_platform::window::{Extent2D, WindowDesc};

    use crate::app::Frame;

    let failure: Rc<RefCell<Option<Error>>> = Rc::new(RefCell::new(None));
    let failure_in_cb = Rc::clone(&failure);

    // 统计器由消息循环独占：每帧推进一次，`Frame` 只借它的只读快照。
    // 引擎开发工程师：用 `with_config` 而不是 `new`，面板第一行要写的是**在用的**
    //   节拍（`60Hz vsync`），沿用默认值会在 `Uncapped` 下写错模式。
    let mut stats = crate::stats::StatsCollector::with_config(config);

    // 帧数上限（`EngineConfig::max_frames`，0 = 不限）。
    // 引擎开发工程师：循环级开关只在这里实现一处，案例不要自己数帧；
    //   判断放在「本帧回调返回之后」，所以 N 帧是**都画完**才停，不是画到一半切断。
    let max_frames = config.max_frames;
    let mut drawn: u32 = 0;
    // 视图维度是声明值，`Copy`；先取出来再进闭包——平台回调必须 `'static`，
    // 直接闭包捕获 `&EngineConfig` 会把那个借用要求抬到 `'static`。
    let view = config.view;

    // 本帧事件缓存：消息循环内复用，每帧 `clear()` 后从平台队列拷入，容量跨帧保留，
    // 不每帧新建 `Vec`。事件队列所有权归平台（回调返回后由平台清空）；这里只把
    // 只读切片借给 `Frame`，案例不持有队列、也不自己建 `EventQueue`。
    let mut frame_events: Vec<Event> = Vec::new();

    // engine · **不在这里换算**：`EngineConfig` 的宽高是逻辑单位（pt = Windows effective
    // pixel = 鸿蒙 vp），原样交给平台层。pt → px 由 `platform::win::window` 在窗口建好之后
    // 用**窗口自己的 DPI**（`GetDpiForWindow`）做——建窗之前的系统级 DPI 不可靠
    // （实测：进程已 PMv2，`GetDpiForSystem` 仍返回 96，客户区停在 1280×800）。
    // 别处（案例、UI、字号）都不许再乘 scale；排版点（1/72 英寸）也不在这条链上。
    let px = Extent2D::new(config.width, config.height);
    // 最小尺寸交给平台层挡：布局代码不必为「窗口被拖成 1×1」写兜底。
    // sdk · WindowDesc::new(title: &str, extent: Extent2D) -> WindowDesc
    //   extent 是初始客户区，单位 **pt（逻辑单位）**；pt → 物理像素由平台层在窗口建好后
    //   用窗口自己的 DPI 换算｜来源 01_geom23_sdk/platform/src/window.rs
    let mut desc = WindowDesc::new(&config.title, px);
    // 画面由 GPU 交换链自己 `vkQueuePresentKHR` 上屏时，平台层的 `BitBlt` 必须关掉，
    // 否则 GPU 刚翻上去的帧会被 GDI 后缓冲盖掉（窗口里看到的是假上屏）。
    // sdk · WindowDesc::without_cpu_present(self) -> Self
    //   来源 01_geom23_sdk/platform/src/window.rs
    if !config.cpu_present {
        desc = desc.without_cpu_present();
    }
    desc.resizable = config.resizable;
    // sdk · WindowDesc::with_min_extent(self, min: Extent2D) -> Self
    //   客户区下限（**pt**），拖四角时由平台层在 WM_GETMINMAXINFO 里按当时的窗口 DPI 换算
    //   来源 01_geom23_sdk/platform/src/window.rs
    if config.min_width > 0 && config.min_height > 0 {
        desc = desc.with_min_extent(Extent2D::new(
            config.min_width,
            config.min_height,
        ));
    }
    // sdk · WindowDesc::with_present_mode(self, mode: PresentMode) -> Self
    //   呈现节奏（Vsync / Uncapped / Off），由平台消息循环执行；engine 不自己 sleep
    //   来源 01_geom23_sdk/platform/src/window.rs
    // sdk · WindowDesc::with_target_fps(self, fps: Option<u32>) -> Self
    //   叠加在 present_mode 之上的帧率上限（None = 只看 present_mode）；0 视同 None
    //   来源 01_geom23_sdk/platform/src/window.rs
    //
    // 引擎开发工程师：这两个开关到这里就交出去了，**不要**在回调里再加 delay。
    //   要改节拍只改 config，改完在面板第 4 行（WAIT/LOGIC/PAINT/PRESENT）能直接看到效果。
    let desc = desc
        .with_present_mode(config.present_mode)
        .with_target_fps(config.target_fps);
    // sdk · win::window::run_window_with_events(desc: &WindowDesc, on_frame: impl FnMut(&mut EventQueue, Canvas) -> Flow) -> Result<()>
    //   on_frame 由平台消息循环按 present_mode / target_fps 的节拍回调一次；
    //   同时给本帧事件队列（`&mut EventQueue`）与画布；返回 Flow::Exit 或用户
    //   关窗时结束并返回 Ok
    //   来源 01_geom23_sdk/platform/src/win/window.rs
    let result = run_window_with_events(&desc, move |events, canvas| {
        // 诊断开关（`GEOM23_RUNNER_PROF=1`）：把 `logic` 段内部再切四刀——进出场（`set_render` 等）/
        // 采样（`begin_frame` 的 CPU·内存·遥测刷新）/ 事件与 `Frame` 构造 / 案例回调 / 收尾（`end_frame`）。
        // 用来回答「面板上的逻辑 X ms 是哪一段」：空台架（`fps_probe`）实测回调只有 0.10 ms，
        // 而 `phases.logic` 会显示 0.5——差值来自遥测窗口里那一帧（每 100 ms 一次刷新）。
        // 打开它自己有 eprintln 成本（约 0.1–1 ms），**只用来分段，不用来读绝对时间**。
        let prof = std::env::var_os("GEOM23_RUNNER_PROF").is_some();
        let t_enter = std::time::Instant::now();
        // toolkit · StatsCollector::set_refresh_hz(&mut self, hz: Option<f32>)
        //   把本窗口所在显示器的刷新率交给面板（`None` = 量不到，显示 `?Hz`）
        //   来源 02_geom23_toolkit/engine/src/stats.rs
        // sdk · Canvas::refresh_hz(&self) -> Option<f32>（平台按窗口缓存，一帧一问是免费的）
        //   来源 01_geom23_sdk/platform/src/win/gdi.rs
        stats.set_refresh_hz(canvas.refresh_hz());
        // toolkit · StatsCollector::set_render(&mut self, state: RenderState)
        //   本帧状态 = 声明（`config.view`）+ 事实（`Canvas::driver()`）；
        //   `api` 先留 `None`（GDI 没有 GPU API），GPU presenter 落地后由它给出。
        //   来源 02_geom23_toolkit/engine/src/stats.rs
        // sdk · Canvas::driver(&self) -> Driver（GDI 恒为 Cpu）｜来源 01_geom23_sdk/platform/src/win/gdi.rs
        //
        // 引擎开发工程师：这两条信息**各来自一处**，不要在这里加任何推断——
        //   尤其不要用 `stats.snapshot().gpu.is_some()` 反推「GPU 驱动」，
        //   那个字段只表示「有采集源」。`driver` 变了（比如 GPU 掉回 GDI）时
        //   顺便把原因写进 `.with_fallback(..)`，面板与日志靠它解释「为什么变慢了」。
        stats.set_render(RenderState::new(view, canvas.driver()));
        let t_a = std::time::Instant::now();
        // toolkit · StatsCollector::begin_frame(&mut self)
        //   推进 CPU/GPU 采样与刷新节流（不量时间）
        //   来源 02_geom23_toolkit/engine/src/stats.rs
        stats.begin_frame();
        let t_b = std::time::Instant::now();
        // 本帧事件搬进复用缓冲：清空后 extend，容量跨帧保留；队列本体留在平台，
        // 回调返回后由平台清空。`Frame` 只借 `frame_events` 的只读切片。
        // 事件层的**唯一**一次 pt 换算：`scale` 取本帧 `Canvas::scale()`（窗口自己的 DPI），
        // 每条事件的 `x_pt`/`y_pt` 在这里由 `x_px`/`y_px` 折算出来。之后 Frame、案例、ui
        // 都只读 `*_pt`；要像素空间（视口拾取、软光栅）的读 `*_px`，不再换算。
        // sdk · Canvas::scale(&self) -> f32｜来源 01_geom23_sdk/platform/src/win/gdi.rs
        let scale = canvas.scale();
        // sdk · Event::scaled_by(self, scale: f32) -> Event｜来源 01_geom23_sdk/platform/src/event/mod.rs
        //   只重算指针类事件的 pt 两字段；Close/Key/Resized 等原样返回
        frame_events.clear();
        frame_events.extend(events.iter().cloned().map(|e| e.scaled_by(scale)));
        let t_b2 = std::time::Instant::now();
        // toolkit · Frame::from_canvas(canvas: Canvas, stats: &Telemetry, events: &[Event]) -> Frame<'_>
        //   来源 02_geom23_toolkit/engine/src/app.rs
        //
        // 引擎开发工程师：Frame 借的是 stats 的只读快照与事件切片，所以必须先让它
        //   出作用域，再 end_frame()（后者要 &mut stats）。写成块表达式而不是手动
        //   drop，是为了让「借用到此为止」在类型系统里就成立。
        let outcome = {
            let mut frame = Frame::from_canvas(canvas, stats.snapshot(), &frame_events);
            let result = app.borrow_mut().frame(&mut frame);
            (result, *frame.render_state())
        };
        let t_c = std::time::Instant::now();
        // 案例可能用 `Frame::note_execution(..)` 改写本帧执行者（GPU 视口接管时平台仍报 `Cpu`）：
        // 把终值抄回统计，面板与控制台摘要才不会一个说 GPU、一个说 CPU。
        stats.set_render(outcome.1);
        let outcome = outcome.0;
        // toolkit · StatsCollector::end_frame(&mut self, timing: Option<FrameTiming>)
        //   把 `canvas.timing()`（平台量好的上一帧 wait/logic/paint/present）抄进统计环；
        //   `None`（无窗口循环 / 非 Windows）时什么都不记，不补假数
        //   来源 02_geom23_toolkit/engine/src/stats.rs
        // sdk · Canvas::timing(&self) -> Option<FrameTiming>（上一帧明细，1 帧延迟）
        //   来源 01_geom23_sdk/platform/src/win/gdi.rs
        stats.end_frame(canvas.timing());
        if prof {
            let t_d = std::time::Instant::now();
            let ms = |a: std::time::Instant, b: std::time::Instant| {
                b.duration_since(a).as_secs_f32() * 1000.0
            };
            eprintln!(
                "[runner] 进出场 {:.3} · 采样 {:.3} · 事件 {:.3} · 回调 {:.3} · 收尾 {:.3} ms · 事件 {} 条",
                ms(t_enter, t_a),
                ms(t_a, t_b),
                ms(t_b, t_b2),
                ms(t_b2, t_c),
                ms(t_c, t_d),
                frame_events.len(),
            );
        }

        match outcome {
            Ok(()) => {
                drawn = drawn.saturating_add(1);
                if max_frames > 0 && drawn >= max_frames {
                    Flow::Exit
                } else {
                    Flow::Continue
                }
            }
            Err(err) => {
                *failure_in_cb.borrow_mut() = Some(err);
                Flow::Exit
            }
        }
    });

    if let Some(err) = *failure.borrow() {
        return Err(err);
    }
    result
}

#[cfg(not(target_os = "windows"))]
fn run_platform<A: App + 'static>(config: &EngineConfig, app: Rc<RefCell<A>>) -> Result<()> {
    let _ = (config, app);
    Err(Error::Unsupported("窗口系统：当前平台尚未实现"))
}