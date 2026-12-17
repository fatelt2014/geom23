// USD 符合性待核：未过契约 §21 三闸
//! 是什么：应用回调解构：init、update、render、resize。
//! 参数和返回：trait App 及 EngineContext / Frame 的生命周期回调。
//! 一般用法：案例实现 App，把绘制与交互写在对应回调里。
//! 用在案例：3D 案例、3D 案例

use geom23_core::error::Result;
use geom23_core::math::color::Color;

use geom23_platform::event::Event;
use geom23_platform::window::NativeHandle;

#[cfg(target_os = "windows")]
use geom23_platform::win::gdi::Canvas;

use geom23_core::view::{Driver, Fallback};
use crate::render_state::RenderState;
use crate::stats::Telemetry;

/// 一行的字号结论：像素给行高、pt 给画字，两个都算好了。
///
/// 引擎开发工程师：存在的理由就是「`Some(px)` 之后必然跟一句 `frame.points(px)`」——
/// 案例里这样写会重复三次，且每次都可能漏换算（`text` 吃的是 pt，给 px 字号就全错）。
/// 字段是公开的常量，可以 `const` 比较，不带生命周期，能存进案例的状态里。
/// 用法：`if let Some(f) = frame.fit_text_or_skip(..) { frame.text(t, x, y, f.pt, c); }`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    /// 字号，物理像素。用于行高（`px * line_factor`）与几何判断。
    pub px: f32,
    /// 同一字号换算成的 pt。直接交给 [`Frame::text`]。
    pub pt: f32,
}

/// 一帧的绘制上下文。
///
/// 这是门面层给开发者看的东西：坐标是物理像素，颜色是 sRGB 8 bit，字号是 pt；
/// 唯一透出的平台类型是 [`events()`] 返回的事件切片（`platform::event::Event`），
/// 输入事件由案例自己 `match` 消费。
///
/// 生命周期参数绑的是 [`Telemetry`] 快照与事件切片的借用：`Frame` 只在本次回调内
/// 有效，回调返回后引擎继续推进统计，所以不能把它存起来。
pub struct Frame<'a> {
    #[cfg(target_os = "windows")]
    canvas: Canvas,
    stats: &'a Telemetry,
    /// 本帧渲染状态的可写副本：`render_state()` 读它，[`Frame::note_fallback`] 写它。
    ///
    /// 为什么是副本而不是指向 `stats.render`：本轮上下文里只有案例 / GPU presenter 知道
    /// 「这帧到底换没换通路」，它们必须能写；`Telemetry` 那边仍是只读快照。
    render: RenderState,
    /// 本帧事件切片，借用循环内复用的事件缓冲；`Frame` 只读，不持有所有权。
    events: &'a [Event],
}

impl<'a> Frame<'a> {
    #[cfg(target_os = "windows")]
    pub(crate) fn from_canvas(
        canvas: Canvas,
        stats: &'a Telemetry,
        events: &'a [Event],
    ) -> Self {
        Self {
            canvas,
            render: stats.render,
            stats,
            events,
        }
    }

    /// 本帧收到的输入 / 窗口事件，按平台投递顺序排列，只读。
    ///
    /// 事件的生命周期就是一帧：平台在回调返回后清空队列，需要跨帧记住
    /// 「当前按着吗 / 指针在哪」这类状态，由案例写进自己的字段里累积，
    /// 不要把这个切片存到 `Frame` 之外。案例自己 `match` 事件取按键、指针
    /// 位置与滚轮，engine 不在门面层另做输入聚合类型或状态机。
    pub fn events(&self) -> &[Event] {
        self.events
    }

    /// 本帧的性能数字：帧率、帧耗时分布、CPU、GPU。
    ///
    /// 数据按 100ms 刷新（CPU 500ms、GPU 1000ms 由采样器自己节流），
    /// 所以它是「最近的读数」而不是「这一帧的瞬时值」——每帧都变的小数位没有意义。
    pub fn telemetry(&self) -> &Telemetry {
        self.stats
    }

    /// 本帧渲染状态：画的是 2D 还是 3D、这一帧由 CPU 还是 GPU 执行。
    ///
    /// 引擎开发工程师：等价于 `frame.telemetry().render`，单独一个方法是因为
    /// 「我现在走的哪条路」几乎每个应用都要读一次，`telemetry().render.tag()`
    /// 出现在每帧的绘制代码里太长。
    /// **口径**：`render` 是**本帧**的值——`runner` 在本帧快照（`Frame` 借用）
    /// 之前先 `set_render(..)`，所以这里读到的就是这一帧的维度与执行者；
    /// 与 [`Frame::telemetry()`] 里按 100ms 节流、阶段明细带 1 帧延迟的数字不同，
    /// 上下文字段不节流、不滞后。
    /// **不要**用 `frame.telemetry().gpu.is_some()` 推「GPU 驱动」——那只表示
    /// 「有采集源」，GDI 机器上它也是有值的（见 `crate::render_state` 模块文档）。
    /// 用法：`if frame.render_state().driver == Driver::Gpu { … }`；
    /// 展示就直接 `frame.render_state().tag()`（`2D/CPU`）。
    pub fn render_state(&self) -> &RenderState {
        &self.render
    }

    // SDK已补: 新增 Frame::note_fallback(Fallback)，把降级类别写进本帧 RenderState —— 以后案例与 GPU presenter 降级时第一句就调它，别再自造字符串
    /// 是什么：记下本帧的降级类别（`ToGles` / `ToCpu`），让面板/控制台看见「这帧换了通路」。
    /// 参数：`fb` 由调用方判定——案例自己降级就传案例的判定，GPU presenter 内部切 GLES 就传 `ToGles`。
    /// 返回：无。
    /// 用在哪：案例拿到 `RenderOutcome` 后第一句；或 presenter 切后端时。
    ///
    /// 为什么写点是 `Frame`：`runner` 早于案例建 `RenderState`，而 Vulkan→GLES 的切换发生在
    /// presenter 内部，`runner` 根本看不见；只有「本帧持有者」能说清原因。写的是本帧副本，
    /// `telemetry().render` 仍是只读快照，`tag()` 口径不变。
    pub fn note_fallback(&mut self, fb: Fallback) {
        self.render = self.render.with_fallback(fb);
    }

    /// 是什么：改写本帧的**执行者**（CPU / GPU 与哪套 API），让面板首行与日志摘要说真话。
    /// 参数：`driver` 本帧实际绘制者；`api` GPU 时给 `backend_name()`（`"vulkan"` / `"gles"`），CPU 传 `None`。
    /// 返回：无。
    /// 用在哪：三档可切的案例——`runner` 填的是平台的上屏通路（GDI 恒 `Cpu`），
    ///   而这一帧由哪个视口画只有案例知道，所以每帧在 `render(..)` 之后调一次。
    ///
    /// 写的是本帧副本；`runner` 在回调返回后把它抄回 `Telemetry`，面板与日志因此同一个口径。
    pub fn note_execution(&mut self, driver: Driver, api: Option<&'static str>) {
        self.render = self.render.with_driver(driver, api);
    }

    /// 是什么：本帧画布背后的**原生窗口句柄**（Win32：`hwnd` + 进程模块 `hinstance`）。
    /// 参数：无。
    /// 返回：[`NativeHandle::Win32`]；没有系统窗口的后端 / 平台返回 [`NativeHandle::None`]。
    /// 用在哪：GPU 通路建 surface（`gpu::surface::Surface::from_handle`）；案例里核对
    ///   「是不是同一个窗口」（对照 Spy++ 或 `GetActiveWindow()`）时也读它。
    ///
    /// 句柄**只透传**：有效性、线程亲和、窗口存活期由 GPU 层的 `unsafe` 块承担，
    /// 门面层不对句柄做任何解读，也不缓存它（`Frame` 只活一帧）。
    pub fn native_handle(&self) -> NativeHandle {
        #[cfg(target_os = "windows")]
        {
            self.canvas.native_handle()
        }
        #[cfg(not(target_os = "windows"))]
        {
            NativeHandle::None
        }
    }

    /// 客户区尺寸，单位 **pt（逻辑单位）**——与 [`Frame::rect`] / [`Frame::text`] 的坐标同一口径。
    ///
    /// **布局用这个**；要物理像素（软光栅目标、`present_bgra`、拾取视口、`set_viewport`）用
    /// [`Frame::size_px`]。两者差一次 scale，**调用方不许自己乘**。
    pub fn size(&self) -> (f32, f32) {
        #[cfg(target_os = "windows")]
        {
            let e = self.canvas.size();
            pt_size_from_px((e.width, e.height), self.scale())
        }
        #[cfg(not(target_os = "windows"))]
        {
            (0.0, 0.0)
        }
    }

    /// 客户区尺寸，单位 **物理像素**（宽, 高）——软光栅目标、[`Frame::present_bgra`]、
    /// 拾取视口、`set_viewport` 用这个。
    ///
    /// 直接来自画布自身的像素尺寸，**不含任何换算**；它和 [`Frame::size`] 是同一块客户区的
    /// 两种口径（`size_px ≈ size × scale`），选哪一个看用途，不要两个都用再相乘。
    pub fn size_px(&self) -> (u32, u32) {
        #[cfg(target_os = "windows")]
        {
            let e = self.canvas.size();
            (e.width, e.height)
        }
        #[cfg(not(target_os = "windows"))]
        {
            (0, 0)
        }
    }

    /// 当前显示缩放（96 = 100%）。
    ///
    /// **只是读数，不是换算入口**：要像素尺寸用 [`Frame::size_px`]，要 pt 用 [`Frame::size`]。
    /// 把它拿去自己乘 `x * dpi / 96.0` 就是重复换算，案例层禁止。
    pub fn dpi(&self) -> u32 {
        #[cfg(target_os = "windows")]
        {
            self.canvas.dpi()
        }
        #[cfg(not(target_os = "windows"))]
        {
            96
        }
    }

    /// 主显示器的**物理像素**尺寸 `(宽, 高)`；量不到给 `None`。
    ///
    /// 用在哪：UI 的像素比按「屏幕分辨率 ÷ 1280×720 设计基准」算，
    /// 而不是信系统缩放——缩放是用户随时能改的偏好，分辨率才是硬事实。
    /// **案例层不许调用**：界面只写 pt，换算归 `demo_ui`。
    pub fn screen_px(&self) -> Option<(u32, u32)> {
        #[cfg(target_os = "windows")]
        {
            self.canvas.screen_px()
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    /// 本窗口当前的缩放比（pt → 物理像素；1.0 = 100%，1.5 = 150%）。
    ///
    /// **案例层不许调用**：案例只写 pt 数字（`rect` / `text` / `size` 都是 pt），
    /// 自己乘就是重复换算。给 `PageMetrics`、像素缓冲这类引擎内部用途保留。
    /// 转调 [`Canvas::scale`]：窗口跨屏拖动时 `WM_DPICHANGED` 会更新它，读到的是当前值；
    /// 窗口销毁后系统返回 0 的情况已兜底成 1.0，可直接参与除法。
    pub fn dpi_scale(&self) -> f32 {
        #[cfg(target_os = "windows")]
        {
            self.canvas.scale()
        }
        #[cfg(not(target_os = "windows"))]
        {
            1.0
        }
    }

    /// 当前显示缩放（96 dpi = 1.0，150% 缩放即 1.5）。
    ///
    /// 引擎开发工程师：门面层（`geom23`）拿不到 `platform::dpi`，凡是要按 DPI 缩放
    /// 布局的地方都从这里取。与 [`Frame::dpi_scale`] 是同一个值，这里只是保留了旧名字。
    /// **案例层不许调用**（同上：案例只写 pt 数字）。布局侧改走
    /// `PageMetrics::new(frame.scale(), &spec)` 只为兼容签名，内部并不参与换算。
    /// 用法：`let metrics = PageMetrics::new(frame.scale(), &PageSpec::default());`
    pub fn scale(&self) -> f32 {
        self.dpi_scale()
    }

    /// 逻辑像素 → 物理像素（按本帧 DPI）。
    ///
    /// **案例层不许调用**：对外只有 pt，`rect`/`text`/`size` 已替你换算。
    /// 引擎内部（像素缓冲、软光栅目标）才需要它。
    pub fn logical(&self, logical: f32) -> f32 {
        // sdk · geom23_platform::dpi::logical_to_physical(logical: f32, scale: f32) -> f32
        //   来源 01_geom23_sdk/platform/src/dpi.rs
        geom23_platform::dpi::logical_to_physical(logical, self.scale())
    }

    /// 用纯色填满整个客户区。每帧的第一笔通常就是它。
    pub fn fill(&mut self, color: Color) {
        #[cfg(target_os = "windows")]
        self.canvas.fill(color);
        #[cfg(not(target_os = "windows"))]
        let _ = color;
    }

    /// 把一整块 `0xAARRGGBB` 像素贴到客户区左上角（物理像素，超出部分裁掉）。
    ///
    /// 用于「自己在别处算好像素」的通路：CPU 软光栅（`render::soft`）出图后整块上屏。
    /// 与 `fill` / `rect` / `text` 共用同一条后缓冲，所以**先贴像素、再画文字**，
    /// 反过来文字会被整块覆盖。像素格式与 `platform` 的 `present_bgra` 一致，不做通道重排。
    pub fn present_bgra(&mut self, pixels: &[u32], width: u32, height: u32) {
        #[cfg(target_os = "windows")]
        self.canvas.present_bgra(pixels, width, height);
        #[cfg(not(target_os = "windows"))]
        let _ = (pixels, width, height);
    }

    /// 把一块 `0xAARRGGBB` 像素贴到客户区的 `(x_pt, y_pt)`（物理像素按 DPI 折算，超出部分裁掉）。
    ///
    /// 与 [`Self::present_bgra`] 的区别只有位置：整块贴用于「软光栅出一整帧」，
    /// 这块用于「面板像素在别处算好、只盖窗口一角」——egui 面板走的正是这条。
    /// 像素格式与 `present_bgra` 一致（BGRA 字节序，不做通道重排）。
    pub fn present_bgra_at(&mut self, x_pt: f32, y_pt: f32, pixels: &[u32], width: u32, height: u32) {
        #[cfg(target_os = "windows")]
        {
            let s = self.scale();
            let px = geom23_platform::dpi::logical_to_physical;
            self.canvas.present_bgra_at(
                px(x_pt, s).round() as i32,
                px(y_pt, s).round() as i32,
                pixels,
                width,
                height,
            );
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (x_pt, y_pt, pixels, width, height);
    }

    /// 本帧起，GPU 档下要由 GDI 补上去的 UI 矩形（**pt**，最多 4 块）。
    ///
    /// GPU 档整块贴会把交换链那一帧盖掉，所以只补面板/按钮这几块，其余像素留给 GPU。
    /// 传空切片 = 不补。CPU 档不用调（那时平台整块贴后缓冲）。
    ///
    /// 参数：`regions` = `(x, y, 宽, 高)`，单位 pt，左上角为客户区原点。
    /// 返回：无。
    /// 用在哪：`geometry` / 3D 案例 的 `frame()` 里、画完面板之后。
    pub fn set_present_regions(&mut self, regions: &[(f32, f32, f32, f32)]) {
        #[cfg(target_os = "windows")]
        {
            let s = self.scale();
            let px = geom23_platform::dpi::logical_to_physical;
            let mut buf = [(0i32, 0i32, 0i32, 0i32); 4];
            let n = regions.len().min(buf.len());
            for (slot, &(x, y, w, h)) in buf.iter_mut().zip(regions.iter()) {
                *slot = (
                    px(x, s).round() as i32,
                    px(y, s).round() as i32,
                    px(w, s).round() as i32,
                    px(h, s).round() as i32,
                );
            }
            self.canvas.set_present_regions(&buf[..n]);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = regions;
    }

    /// 请求整窗重贴一次（GPU 交换链 → GDI 的交接点）。
    ///
    /// 案例在「渲染方式从 GPU 切回 CPU」的那一帧无条件调一次：交换链刚呈现的最后一帧
    /// 还压在窗口的合成表面上，只做逐帧 `BitBlt` 它不会自己让位，画面看起来就是冻住。
    pub fn request_repaint_all(&self) {
        #[cfg(target_os = "windows")]
        self.canvas.request_repaint_all();
    }

    /// 本帧什么都不用上屏：平台那一步（贴后缓冲 / 弹层）整个跳过。
    ///
    /// 给「按脏区出帧」的案例用：这一帧既没重画 3D 也没重画面板，窗口上已经是它该有的
    /// 样子了。**生命周期只有一帧**，每帧要跳就得每帧调一次。
    ///
    /// 参数：无。返回：无。
    /// 用在案例：`geom23-demo-min` 的空转帧。
    pub fn skip_present(&mut self) {
        #[cfg(target_os = "windows")]
        self.canvas.set_skip_present(true);
    }

    /// 本帧起，平台要不要把后缓冲贴到窗口（那一次 `BitBlt`）。
    ///
    /// 一个窗口同一时刻只允许一个呈现者：GPU 交换链自己呈现之后，平台再贴一次后缓冲
    /// 会把 GPU 那一帧整块盖掉，看上去就是「GPU 没出图」。执行者能在运行时切换的案例
    /// 每帧调一次即可：GPU 档关、CPU 档开。
    ///
    /// 参数：`on` = 是否由平台贴后缓冲。
    /// 返回：无。关掉只影响「贴」，`fill` / `rect` / `text` / `present_bgra` 照常画。
    /// 用在哪：`geometry` / 3D 案例 的 `frame()`，按当前 `driver()` 设定。
    pub fn set_cpu_present(&mut self, on: bool) {
        #[cfg(target_os = "windows")]
        self.canvas.set_cpu_present(on);
        #[cfg(not(target_os = "windows"))]
        let _ = on;
    }

    /// 填充矩形。`x` / `y` / `width` / `height` 全是 **pt（逻辑单位）**，内部按本帧 DPI 换成像素。
    ///
    /// 全 Frame 对外只有一个长度单位：坐标、宽高、字号都是 pt。案例只写 pt 数字，
    /// **不许**自己乘 `scale`——换算只在这一处与画布交界的地方发生。
    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        #[cfg(target_os = "windows")]
        {
            // sdk · dpi::logical_to_physical(logical: f32, scale: f32) -> f32
            //   来源 01_geom23_sdk/platform/src/dpi.rs
            let s = self.scale();
            let px = geom23_platform::dpi::logical_to_physical;
            self.canvas
                .fill_rect(px(x, s), px(y, s), px(width, s), px(height, s), color);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (x, y, width, height, color);
    }

    /// 在 `(x, y)` 画一行文字（左上角对齐），返回实际**pt**尺寸。
    ///
    /// `x` / `y` / `size_pt` 全是 pt（逻辑单位）。GDI 的坐标是物理像素、`lfHeight` 收排版点，
    /// 两次折算都在本 crate 内部做，调用方看不见、也不许自己乘。
    pub fn text(&mut self, text: &str, x: f32, y: f32, size_pt: f32, color: Color) -> (f32, f32) {
        #[cfg(target_os = "windows")]
        {
            let s = self.scale();
            let px = geom23_platform::dpi::logical_to_physical;
            let (w, h) = self
                .canvas
                .text(text, px(x, s), px(y, s), typeset(size_pt), color);
            (w as f32 / s, h as f32 / s)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (text, x, y, size_pt, color);
            (0.0, 0.0)
        }
    }

    /// 在客户区居中画一行文字，返回实际像素尺寸。
    pub fn text_centered(&mut self, text: &str, size_pt: f32, color: Color) -> (f32, f32) {
        #[cfg(target_os = "windows")]
        {
            let (w, h) = self.canvas.text_centered(text, typeset(size_pt), color);
            (w as f32, h as f32)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (text, size_pt, color);
            (0.0, 0.0)
        }
    }

    /// 量一行文字在给定字号下占的像素尺寸，不绘制。
    ///
    /// 用途：`text_centered` 只能把文字放在整个客户区正中；画面上一旦有面板、页脚，
    /// 标题就得落在「剩余区域」，算位置需要先知道文字多宽。空串返回 `(0, 0)`。
    pub fn measure(&self, text: &str, size_pt: f32) -> (f32, f32) {
        #[cfg(target_os = "windows")]
        {
            let (w, h) = self.canvas.measure(text, typeset(size_pt));
            let s = self.scale();
            (w as f32 / s, h as f32 / s)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (text, size_pt);
            (0.0, 0.0)
        }
    }

    /// 按**物理像素字号**量一行字，不绘制。
    ///
    /// 引擎开发工程师：`measure` 收 pt、`fit_text` 收 px，中间差一次换算；
    /// 凡是「已经拿到 px、只想问宽高」的场景（比如 [`crate::layout::PanelBox::fits`]）
    /// 都走这里，别在调用方写 `frame.measure(t, frame.points(px))`——多一层换算就多一处错。
    /// 用法：`let (tw, th) = frame.measure_px(text, font_px);`
    pub fn measure_px(&self, text: &str, px: f32) -> (f32, f32) {
        // toolkit · Frame::points(&self, px: f32) -> f32
        //   来源 02_geom23_toolkit/engine/src/app.rs
        let pt = self.points(px);
        // `measure` 收 pt、返回 pt；本函数是**像素口径的适配口**（`fit_text`/`fits` 用），
        // 出去前换回像素。除了这里与 `points`，engine 里不再有第二处 px↔pt。
        let (w, h) = self.measure(text, pt);
        let s = self.scale();
        (w * s, h * s)
    }

    /// 物理像素 → 字号 pt（`px * 72 / dpi`）。[`Frame::text`] 的 `size_pt` 就用它换。
    ///
    /// **案例层不许调用**：案例的字号就是 pt，直接写数字。
    /// 只给「像素已经算好」的内部通路（`measure_px` / `PageMetrics`）用。
    pub fn points(&self, px: f32) -> f32 {
        // 「物理像素 → 逻辑点」：本 crate 唯一的字号换算口径（线性，可逆）。
        px / self.scale()
    }

    /// 二分出「宽度不超过 `max_width` 物理像素的最大字号」，单位是物理像素。
    ///
    /// 连 `min_px` 都装不下时返回 `None`——调用方据此**整行不画**，而不是画半截字。
    ///
    /// 引擎开发工程师：字号自适应只有这一处实现（内部走
    /// [`crate::layout::fit_text_px`]），不要在案例里乘经验系数估字宽。
    /// `dpi` 与 `measure` 已经接好，案例只给「文字、可用宽、字号上下限」。
    /// 用法：`let px = frame.fit_text(&footer, w - x - 10.0, 16.0 * scale, 9.0);`
    /// 返回的 `px` 可以直接用于行高，也可经 `dpi::pixels_to_points` 交给 [`Frame::text`]。
    pub fn fit_text(&self, text: &str, max_width: f32, max_px: f32, min_px: f32) -> Option<f32> {
        // toolkit · geom23_engine::layout::fit_text_px(measure, text, max_width, max_px, min_px, dpi) -> Option<f32>
        //   measure 只量不画；dpi 由本帧画布给出并做 sanitize，调用方不必再处理 0 DPI
        //   来源 02_geom23_toolkit/engine/src/layout.rs
        crate::layout::fit_text_px(
            |t, pt| self.measure(t, pt),
            text,
            max_width,
            max_px,
            min_px,
            self.dpi(),
        )
    }

    /// 已有字号（**pt**）时换成 [`Fitted`]：`pt` 直接交给 [`Frame::text`]，
    /// `px` 只是「行高、几何判断换算成物理像素」方便，200% 屏上会是 pt 的两倍。
    ///
    /// 引擎开发工程师：`fit_text` / `fit_text_or_skip` 返回的就是 pt，直接喂进来即可，
    /// 不要再过 `points()`——那是给「像素已经算好」的另一条路用的。
    /// 用法：`frame.text(t, x, y, frame.fitted(pt).pt, c);`
    pub fn fitted(&self, pt: f32) -> Fitted {
        Fitted {
            px: pt * self.scale(),
            pt,
        }
    }

    /// 同 [`Frame::fit_text`]，但把 pt 一起算好，装不下就是 `None`。
    ///
    /// 引擎开发工程师：**需要画这行字时用这个，不要用 `fit_text` 再自己 `points`**。
    /// `fit_text` 留给「只要字号、不要 pt」的场合（量行高、做几何判断）；
    /// 两者走同一条二分，不会给出不同结果，区别只是这里多做一次 `pixels_to_points`。
    /// 用法：`if let Some(f) = frame.fit_text_or_skip(t, width, max_px, min_px) { frame.text(t, x, y, f.pt, c); }`
    ///   `None` 表示最小字号也装不下——整行不画，不要 `unwrap_or(9.0)` 硬画出来（那会溢出边界）。
    pub fn fit_text_or_skip(
        &self,
        text: &str,
        max_width: f32,
        max_px: f32,
        min_px: f32,
    ) -> Option<Fitted> {
        // toolkit · Frame::fit_text(&self, text, max_width, max_px, min_px) -> Option<f32>
        //   同一个二分实现，这里只补一步 px → pt｜来源 02_geom23_toolkit/engine/src/app.rs
        let px = self.fit_text(text, max_width, max_px, min_px)?;
        Some(self.fitted(px))
    }

    /// 一组行共用一个字号时用这个：返回「**所有**行都装得下」的最大字号。
    ///
    /// 引擎开发工程师：面板、列表、多行说明都是「一列等宽字号的行」，必须整块一起量。
    /// 不要挑「字符数最多的那行」代表整块——字符数与像素宽度不成正比（全角中文 ≈ 2 个西文，
    /// `1` 与 `W` 差一倍），挑错行就会出现「字号算对了、文字压到面板外面」。
    /// 内部只收集一次行引用（面板 4 行，约几十字节），随后**单次**二分：10 轮 × 行数 次测量，
    /// 与「每行各二分一次」测量次数相同，但各行字号保证一致。
    /// 用法：`frame.fit_lines(self.lines.iter().map(|l| l.text.as_str()), w, max_px, min_px)`
    /// 返回 `None` 表示最小字号也有一行装不下——整块降级（转紧凑 / 截短），不要硬画。
    pub fn fit_lines<'t, I>(
        &self,
        texts: I,
        max_width: f32,
        max_px: f32,
        min_px: f32,
    ) -> Option<Fitted>
    where
        I: IntoIterator<Item = &'t str>,
    {
        let texts: Vec<&'t str> = texts.into_iter().collect();
        if texts.is_empty() {
            return None;
        }
        // toolkit · geom23_engine::layout::fit_text_px(measure, text, max_width, max_px, min_px, dpi) -> Option<f32>
        //   `measure` 在这里被换成「整块的最宽值」：`text` 形参不用，改成遍历所有行取 max
        //   来源 02_geom23_toolkit/engine/src/layout.rs
        let px = crate::layout::fit_text_px(
            |_, pt| {
                let mut widest = (0.0_f32, 0.0_f32);
                for text in &texts {
                    // toolkit · Frame::measure(&self, text: &str, size_pt: f32) -> (f32, f32)
                    //   来源 02_geom23_toolkit/engine/src/app.rs
                    let (w, h) = self.measure(text, pt);
                    widest = (widest.0.max(w), widest.1.max(h));
                }
                widest
            },
            // 行内容已经由上面的闭包接管，这里传空串即可。
            "",
            max_width,
            max_px,
            min_px,
            self.dpi(),
        )?;
        Some(self.fitted(px))
    }

    /// 请求关闭窗口。异步生效：当前帧画完后进入销毁流程。
    pub fn request_close(&mut self) {
        #[cfg(target_os = "windows")]
        self.canvas.request_close();
    }
}

/// 应用回调。
///
/// `start` 与 `exit` 有默认实现，`frame` 没有：一个不画东西的应用没有存在意义，
/// 强制实现它可以避免「窗口开了但一片空白」的困惑。
pub trait App {
    /// 窗口已创建、消息循环开始之前调用一次。
    fn start(&mut self) -> Result<()> {
        Ok(())
    }

    /// 每帧一次。返回 `Err` 会结束消息循环并把错误抛给 `run`。
    fn frame(&mut self, frame: &mut Frame<'_>) -> Result<()>;

    /// 消息循环结束后调用一次，用于收尾（关文件、停线程）。
    fn exit(&mut self) {}
}
/// 逻辑点（对外单位）→ 排版点（GDI `lfHeight` 的单位，1/72 英寸）：`v * 72 / 96`。
///
/// 只在本 crate 里折这一次。对外一切字号都是逻辑点（200% 屏上 13 → 26 物理像素），
/// 排版点不进任何对外 API，调用方也不许自己乘。
#[cfg(target_os = "windows")]
const fn typeset(logical_pt: f32) -> f32 {
    logical_pt * 72.0 / 96.0
}



/// 像素尺寸 → pt 尺寸：`pt = px / scale`（[`Frame::size`] 的全部换算就这一行）。
///
/// 与 [`Frame::size_px`] 成对：一个是画布给的像素，一个是折出来的布局单位。
#[cfg(target_os = "windows")]
fn pt_size_from_px(px: (u32, u32), scale: f32) -> (f32, f32) {
    // sdk · geom23_platform::dpi::sanitize_scale(scale: f32) -> f32
    //   0 / 负值 / NaN 归一到 1.0｜来源 01_geom23_sdk/platform/src/dpi.rs
    let s = geom23_platform::dpi::sanitize_scale(scale);
    (px.0 as f32 / s, px.1 as f32 / s)
}

#[cfg(test)]
mod size_unit_tests {
    use super::pt_size_from_px;

    /// 192 dpi（scale 2.0）：客户区 2560×1600 像素 ⇔ `size()` (1280, 800) pt。
    #[test]
    fn size_px_is_double_size_at_200_percent() {
        assert_eq!(pt_size_from_px((2560, 1600), 2.0), (1280.0, 800.0));
    }

    /// 96 dpi（scale 1.0）：两种口径相等。
    #[test]
    fn size_px_equals_size_at_100_percent() {
        assert_eq!(pt_size_from_px((1280, 800), 1.0), (1280.0, 800.0));
    }

    /// 0 / NaN 缩放不能把尺寸折成 0 或 inf（窗口销毁后系统会给 0 DPI）。
    #[test]
    fn broken_scale_falls_back_to_one() {
        assert_eq!(pt_size_from_px((640, 480), 0.0), (640.0, 480.0));
        assert!(pt_size_from_px((640, 480), f32::NAN).0.is_finite());
    }
}
