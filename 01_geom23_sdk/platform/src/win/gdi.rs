// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GDI 软件画布（M1 阶段的临时呈现面）。
//! 参数和返回：Canvas 的创建、清屏、画矩形、画文字、呈现。
//! 一般用法：GPU 未就绪时用它把整条链路先跑通。
//! 用在案例：3D 案例 的呈现面

// 类型名照抄 Win32 头文件（`HDC`、`RECT`…），连同 clippy 的缩略词规则一起放行。
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::cell::RefCell;
use std::ffi::c_void;

use crate::window::{Extent2D, FrameTiming, NativeHandle};
use geom23_core::math::color::Color;
use geom23_core::math::rect::Rect;
use geom23_core::view::Driver;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HDC = *mut c_void;
type HBRUSH = *mut c_void;
type HFONT = *mut c_void;
type HGDIOBJ = *mut c_void;

const WM_CLOSE: u32 = 0x0010;

const FW_NORMAL: i32 = 400;
const DEFAULT_CHARSET: u32 = 1;
const OUT_TT_PRECIS: u32 = 4;
const CLIP_DEFAULT_PRECIS: u32 = 0;
const CLEARTYPE_QUALITY: u32 = 5;
const DEFAULT_PITCH: u32 = 0;
const FF_DONTCARE: u32 = 0;
const TRANSPARENT: i32 = 1;
/// DIB 压缩方式：未压缩 RGB（`BI_RGB`）。
const BI_RGB: u32 = 0;
/// `SetDIBitsToDevice` 的颜色表用法：`DIB_RGB_COLORS`，32bpp 无调色板。
const DIB_RGB_COLORS: u32 = 0;

/// 默认字体。中文字形依赖系统字体链接，M1 不接管字体选择。
const DEFAULT_FACE: &str = "Segoe UI";

#[repr(C)]
#[derive(Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct SIZE {
    cx: i32,
    cy: i32,
}

/// `TEXTMETRICW`。字段顺序照抄 Win32 头文件——**顺序错一个就读到垃圾**，
/// 所以整张表都写全，不「只留要用的三个字段」（结构体大小也参与校验）。
#[repr(C)]
#[derive(Default)]
struct TEXTMETRICW {
    tmHeight: i32,
    tmAscent: i32,
    tmDescent: i32,
    tmInternalLeading: i32,
    tmExternalLeading: i32,
    tmAveCharWidth: i32,
    tmMaxCharWidth: i32,
    tmWeight: i32,
    tmOverhang: i32,
    tmDigitizedAspectX: i32,
    tmDigitizedAspectY: i32,
    tmFirstChar: u16,
    tmLastChar: u16,
    tmDefaultChar: u16,
    tmBreakChar: u16,
    tmItalic: u8,
    tmUnderlined: u8,
    tmStruckOut: u8,
    tmPitchAndFamily: u8,
    tmCharSet: u8,
}

/// `BITMAPINFOHEADER`。32bpp DIB 用：`biHeight` 取负表示自上而下（top-down），
/// 避免经典的「画面上下颠倒」坑。字段顺序照抄 Win32 头文件。
#[repr(C)]
#[derive(Default)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn FillRect(hdc: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn PostMessageW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> i32;
    /// 这块窗口当前的 DPI（96 = 100%，192 = 200%）。窗口销毁后返回 `0`。
    fn GetDpiForWindow(hWnd: HWND) -> u32;
    /// 主显示器的物理像素尺寸：`index` 取 `SM_CXSCREEN(0)` / `SM_CYSCREEN(1)`。
    fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateSolidBrush(color: u32) -> HBRUSH;
    fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: u32,
        bUnderline: u32,
        bStrikeOut: u32,
        iCharSet: u32,
        iOutPrecision: u32,
        iClipPrecision: u32,
        iQuality: u32,
        iPitchAndFamily: u32,
        pszFaceName: *const u16,
    ) -> HFONT;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(ho: HGDIOBJ) -> i32;
    fn SetTextColor(hdc: HDC, color: u32) -> u32;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: HDC, lpString: *const u16, c: i32, psizl: *mut SIZE) -> i32;
    fn GetTextMetricsW(hdc: HDC, lptm: *mut TEXTMETRICW) -> i32;
    fn TextOutW(hdc: HDC, x: i32, y: i32, lpString: *const u16, c: i32) -> i32;
    fn SaveDC(hdc: HDC) -> i32;
    fn RestoreDC(hdc: HDC, nSavedDC: i32) -> i32;
    fn IntersectClipRect(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    fn SetDIBitsToDevice(
        hdc: HDC,
        xDest: i32,
        yDest: i32,
        w: u32,
        h: u32,
        xSrc: i32,
        ySrc: i32,
        iScanLine: u32,
        cLines: u32,
        lpvBits: *const c_void,
        lpbmi: *const BITMAPINFOHEADER,
        fuColorUse: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn MulDiv(nNumber: i32, nNumerator: i32, nDenominator: i32) -> i32;
}

/// 字号的量化粒度：0.1pt 一档。换算成像素高度时乘进分子。
const PT_STEPS: i32 = 10;

/// 缓存里最多留几档字体。
///
/// GDI 每进程句柄上限默认 10000，这里留 32 档足够覆盖「一屏里所有字号」；
/// 超出按最久未用淘汰，避免「窗口被拖动改变字号」时无限增长。
const MAX_CACHED_FONTS: usize = 32;

/// `size_pt` → GDI 的 `lfHeight`（负值 = 字符高度，不含行距）。
///
/// 0.1pt 精度：`MulDiv(pt × 10, dpi, 720)`。整 pt 在 192dpi 下 1pt = 2.67px，
/// 等于 2~3 像素才能调一档，自适应字号会明显跳变。
fn pixel_height(size_pt: f32, dpi: u32) -> i32 {
    if !size_pt.is_finite() || size_pt <= 0.0 {
        // 非正字号退化成 1px，不返回 0——`lfHeight = 0` 会让 GDI 用默认字号，
        // 表现为「文字突然变大」，比文字小一点更难查。
        return -1;
    }
    let steps = (size_pt * PT_STEPS as f32).round().clamp(1.0, 20_000.0) as i32;
    // SAFETY: MulDiv 是纯算术，不涉及指针与共享状态。
    let px = unsafe { MulDiv(steps, dpi.max(1) as i32, 72 * PT_STEPS) };
    -px.max(1)
}

/// 一个已缓存的字体。按值传递（只有句柄 + 像素高度），不持有所有权。
#[derive(Clone, Copy)]
pub struct Font {
    hfont: HFONT,
    height: i32,
}

impl Font {
    /// 该字体在 96dpi 下的等效像素高度（正数，便于比较与布局）。
    pub fn pixel_height(&self) -> i32 {
        -self.height
    }
}

/// 按像素高度缓存的字体表。**按线程**存活：GDI 对象属于创建它的线程，
/// 跨线程选进 DC 是未定义行为，所以不做全局共享。
struct FontCache {
    /// `(lfHeight, HFONT, 最近使用序号)`
    entries: Vec<(i32, HFONT, u64)>,
    tick: u64,
    /// `DEFAULT_FACE` 的宽字符副本，建一次复用（每次建字体都转一遍是白分配）。
    face: Vec<u16>,
}

impl FontCache {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            tick: 0,
            face: super::wide_str(DEFAULT_FACE),
        }
    }

    /// 取（或建）指定像素高度的字体。失败返回空句柄，调用方据此跳过绘制。
    fn get(&mut self, height: i32) -> HFONT {
        self.tick += 1;
        if let Some(entry) = self.entries.iter_mut().find(|e| e.0 == height) {
            entry.2 = self.tick;
            return entry.1;
        }

        // SAFETY: face 是 NUL 结尾的宽字符缓冲，长度与本调用一致；失败返回空句柄。
        let hfont = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_TT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                DEFAULT_PITCH | FF_DONTCARE,
                self.face.as_ptr(),
            )
        };
        if hfont.is_null() {
            return std::ptr::null_mut();
        }

        if self.entries.len() >= MAX_CACHED_FONTS {
            // 淘汰最久未用的那一档。淘汰时它一定没被选进任何 DC：
            // 选入 / 换出都在 `Selected` 的作用域内成对完成。
            if let Some((index, _)) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.2)
            {
                let (_, old, _) = self.entries.swap_remove(index);
                // SAFETY: old 是本缓存创建的字体，且没有在别处使用。
                unsafe {
                    DeleteObject(old);
                }
            }
        }

        self.entries.push((height, hfont, self.tick));
        hfont
    }
}

impl Drop for FontCache {
    fn drop(&mut self) {
        // 线程退出时把字体还回去。GDI 句柄是有限资源，靠进程退出回收会让
        // 「反复创建渲染线程」的场景慢慢耗光。
        for (_, hfont, _) in self.entries.drain(..) {
            // SAFETY: 句柄由本缓存创建，此刻已无人使用。
            unsafe {
                DeleteObject(hfont);
            }
        }
    }
}

thread_local! {
    static FONTS: RefCell<FontCache> = RefCell::new(FontCache::new());
    /// 转 UTF-16 用的可复用缓冲。`text` / `text_centered` / `measure` 每帧每行都要
    /// `encode_utf16().collect::<Vec<u16>>()`，一帧几十行就是几十次分配 + 释放。
    /// 复用同一个 `Vec` 后这块分配彻底消失（容量只涨不缩）。
    static UNITS: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
}

/// 把 `text` 转成 UTF-16 交给 `f`，缓冲区跨调用复用。
///
/// **不要在 `f` 里再调本函数**：`RefCell` 会 panic。当前所有调用点都是叶子绘制。
fn with_units<R>(text: &str, f: impl FnOnce(&[u16]) -> R) -> R {
    UNITS.with(|cell| {
        let mut buf = cell.borrow_mut();
        buf.clear();
        buf.extend(text.encode_utf16());
        f(&buf)
    })
}

/// 缓存里最多留几档画刷。界面配色通常不到 8 种，16 档足够，且远低于 GDI 句柄上限。
const MAX_CACHED_BRUSHES: usize = 16;

/// 按颜色缓存的实心画刷表。
///
/// `CreateSolidBrush` + `DeleteObject` 每帧每块矩形各一次（`fill` 一次、每个面板一次），
/// 是 `fill_rect` 的主要开销；颜色是离散的，缓存命中率几乎 100%。
struct BrushCache {
    /// `(COLORREF, HBRUSH, 最近使用序号)`
    entries: Vec<(u32, HBRUSH, u64)>,
    tick: u64,
}

impl BrushCache {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            tick: 0,
        }
    }

    /// 取（或建）指定颜色的画刷。失败返回空句柄，调用方跳过填充。
    fn get(&mut self, color: u32) -> HBRUSH {
        self.tick += 1;
        if let Some(entry) = self.entries.iter_mut().find(|e| e.0 == color) {
            entry.2 = self.tick;
            return entry.1;
        }

        // SAFETY: 纯参数调用，失败返回空句柄。
        let brush = unsafe { CreateSolidBrush(color) };
        if brush.is_null() {
            return std::ptr::null_mut();
        }

        if self.entries.len() >= MAX_CACHED_BRUSHES {
            // 淘汰最久未用的那一种颜色。画刷由本表独占（`FillRect` 不选进 DC），
            // 所以随时可以删。
            if let Some((index, _)) = self.entries.iter().enumerate().min_by_key(|(_, e)| e.2) {
                let (_, old, _) = self.entries.swap_remove(index);
                // SAFETY: old 由本表创建且未在别处使用。
                unsafe {
                    DeleteObject(old);
                }
            }
        }

        self.entries.push((color, brush, self.tick));
        brush
    }
}

impl Drop for BrushCache {
    fn drop(&mut self) {
        for (_, brush, _) in self.entries.drain(..) {
            // SAFETY: 句柄由本表创建，此刻已无人使用。
            unsafe {
                DeleteObject(brush);
            }
        }
    }
}

thread_local! {
    static BRUSHES: RefCell<BrushCache> = RefCell::new(BrushCache::new());
}

/// 把字体选进 DC，离开作用域时自动换回旧对象。
///
/// **这是唯一允许 `SelectObject` 的地方**：手写「选中 → 用 → 换回」三步时，
/// 中途 `return` 或 panic 就会把字体永久留在 DC 上，之后所有绘制都用错字号。
struct Selected {
    hdc: HDC,
    old: HGDIOBJ,
}

impl Selected {
    /// # Safety
    ///
    /// `hdc` 必须是本帧有效的设备上下文；`hfont` 必须来自 [`Canvas::font`]
    /// （即缓存持有，活得比这次调用长）。
    unsafe fn new(hdc: HDC, hfont: HFONT) -> Option<Self> {
        if hfont.is_null() {
            return None;
        }
        // SAFETY: 见函数文档。
        let old = unsafe { SelectObject(hdc, hfont) };
        Some(Self { hdc, old })
    }
}

impl Drop for Selected {
    fn drop(&mut self) {
        // SAFETY: old 是本作用域开始前 DC 里选中的对象，换回去即可。
        unsafe {
            SelectObject(self.hdc, self.old);
        }
    }
}

/// GDI 的 COLORREF 是 `0x00BBGGRR`，与常见的 `0xRRGGBB` 相反。
fn colorref(c: Color) -> u32 {
    (c.b as u32) << 16 | (c.g as u32) << 8 | c.r as u32
}

/// 计算一块 `0xAARRGGBB` 贴图落到后缓冲时的可见宽度 / 高度 / 可贴行数（纯逻辑，不碰 DC）。
///
/// 返回 `(dest_w, dest_h, rows)`：
///
/// - `dest_w`：横向裁到客户区内后的宽度；
/// - `dest_h`：纵向裁到客户区内后的高度；
/// - `rows`：缓冲里**完整存在**、且落在可见区内的行数；最后一个不满一整行的半行丢弃。
///
/// `width == 0` 时 `rows` 直接为 0，避免除零；`height == 0` 自然得到 `dest_h == 0`。
fn present_layout(
    buffer_len: usize,
    width: u32,
    height: u32,
    win_w: u32,
    win_h: u32,
) -> (u32, u32, u32) {
    let dest_w = width.min(win_w);
    let dest_h = height.min(win_h);
    let rows = if width == 0 {
        0
    } else {
        (buffer_len / width as usize) as u32
    };
    let rows = rows.min(dest_h);
    (dest_w, dest_h, rows)
}

/// 一行文字的度量，**物理像素**。
///
/// 为什么不是 `(width, height)`：`(w, h)` 只能把文字的外框居中，而人眼读的是
/// **基线到字身顶**（`ascent`）。「标题比几何中心低半个字」「12pt 与 20pt 混排基线
/// 对不齐」都是因为只有外框高度。`descent` 是基线以下的深度（`g`/`y`/中文下缘），
/// 两行文字「按基线对齐」就靠它：`y2 = y1 + ascent1 - ascent2`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextMetrics {
    /// 排版宽度（`GetTextExtentPoint32W`）。
    pub width: i32,
    /// 行高（`tmHeight`，含行距）。
    pub height: i32,
    /// 基线以上的高度（`tmAscent`）。
    pub ascent: i32,
    /// 基线以下的深度（`tmDescent`）。
    pub descent: i32,
}

/// 裁剪栈的最大深度。超过就忽略新的 `push_clip`（宁可少裁，也不让 `SaveDC` 无限堆）。
const MAX_CLIP_DEPTH: usize = 8;

thread_local! {
    /// GDI 裁剪栈：每层存一个 `SaveDC` 返回的保存级别。
    ///
    /// 裁剪是 **DC 状态**，不是画布字段：`Canvas` 是 `Copy` 的值，把栈放进结构体，
    /// 复制一份就等于复制了一半裁剪状态。放在线程局部按调用顺序配对，`pop_clip`
    /// 只要 `RestoreDC(hdc, 级别)` 就能一次退回那一层的全部 DC 属性。
    static CLIP_STACK: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

/// 一帧的画布。由呈现泵在每帧开始时创建，**指向后缓冲的内存 DC**，
/// 只在这次绘制期间有效（画面由泵在之后整块贴到窗口）。
///
/// `Copy` 是有意的：引擎层把它按值塞进 `Frame`，避免生命周期参数污染整条 API。
#[derive(Clone, Copy)]
pub struct Canvas {
    hwnd: HWND,
    /// 进程模块句柄：`vkCreateWin32SurfaceKHR` 要与 `hwnd` 配对使用，故一起存着。
    hinstance: HINSTANCE,
    hdc: HDC,
    extent: Extent2D,
    dpi: u32,
    /// 上一帧的四段耗时（1 帧延迟）。泵负责打点，这里只做搬运。
    timing: Option<FrameTiming>,
    /// 本窗口所在显示器的刷新率（Hz）。泵在创建/换屏时取一次，`Copy` 着走。
    refresh_hz: Option<f32>,
    /// 本帧窗口是不是「用户看得见」：未最小化、未隐藏。
    visible: bool,
    /// 后缓冲的像素内存首地址（`null` = 没有后缓冲，或后缓冲不是 DIB section）。
    /// 有它时 `present_bgra*` 走逐行 `memcpy`：案例给的 BGRA 已经是后缓冲要的格式，
    /// 不必再让 GDI 按屏幕格式转换一遍。
    bits: *mut u32,
    /// 后缓冲的行宽（物理 px，单位是像素不是字节）。
    stride: u32,
}

/// 建画布时要一起带进来的窗口环境。单独打包是因为参数已经到 6 个，
/// 再加两个位置参数，调用点就会变成「第 5 个 f32 到底是不是 dpi」。
#[derive(Clone, Copy, Debug)]
pub(crate) struct CanvasEnv {
    pub extent: Extent2D,
    pub dpi: u32,
    pub refresh_hz: Option<f32>,
    pub visible: bool,
    /// 进程模块句柄（泵从 `GetModuleHandleW(null)` 取一次，与创建窗口时用的同一个）。
    pub hinstance: HINSTANCE,
    /// 后缓冲的像素内存首地址；`null_mut()` = 没有可直写的后缓冲。
    pub bits: *mut u32,
    /// 后缓冲行宽（像素）。
    pub stride: u32,
}

impl Canvas {
    pub(crate) fn new(hwnd: HWND, hdc: HDC, env: CanvasEnv, timing: Option<FrameTiming>) -> Self {
        // 上一帧的裁剪若没有配平（案例忘了 `pop_clip`），栈会残留。每帧开头清空，
        // 让「少 pop 一次」最多影响一帧，而不是把后面所有帧的可见区域都裁掉。
        CLIP_STACK.with(|stack| stack.borrow_mut().clear());
        Self {
            hwnd,
            hinstance: env.hinstance,
            hdc,
            extent: env.extent,
            dpi: env.dpi,
            timing,
            refresh_hz: env.refresh_hz,
            visible: env.visible,
            bits: env.bits,
            stride: env.stride,
        }
    }

    /// 是什么：这块画布背后的原生窗口句柄（Win32：`hwnd` + 进程模块 `hinstance`）。
    /// 参数：无。
    /// 返回：[`NativeHandle::Win32`]；画布没有窗口（离屏目标 / `hwnd` 为空）时返回
    /// [`NativeHandle::None`]，**不返回空句柄冒充有效句柄**。
    /// 用在哪：`engine::Frame::native_handle()` 原样透传；`gpu::surface` 拿它建
    /// `VkSurfaceKHR`（解引用的安全检查在 `gpu` 的 `unsafe` 块里做）。
    pub fn native_handle(&self) -> NativeHandle {
        if self.hwnd.is_null() {
            return NativeHandle::None;
        }
        NativeHandle::Win32 {
            hwnd: self.hwnd,
            hinstance: self.hinstance,
        }
    }

    /// 窗口所在显示器的刷新率（Hz）。量不到是 `None`，**不是 60**。
    ///
    /// 平台开发工程师：拿它判读 `FPS` 与 `WAIT`——`fps ≈ refresh_hz` 且 `WAIT ≈
    /// 1000/refresh_hz` 说明是被垂直同步限住（正常）；`fps` 明显低于 `refresh_hz`
    /// 且 `LOGIC` 不大，说明在等别的东西。渠道见 `win::display`。
    /// 用法：`if let Some(hz) = canvas.refresh_hz() { let capped = fps >= hz - 1.0; }`
    pub fn refresh_hz(&self) -> Option<f32> {
        self.refresh_hz
    }

    /// 这一帧的绘制命令由谁执行。GDI 画布恒为 [`Driver::Cpu`]。
    ///
    /// 平台开发工程师：这条信息**只能由本层回答**——是平台决定「拿一块后缓冲位图，用
    /// GDI 画进去，再 `BitBlt` 贴屏」的，上层看不到 DC 与位图，猜不出来。
    /// 上层要做的只是把它抄进 `Telemetry`（`engine::runner` 每帧抄一次），别自己推断。
    ///
    /// **不是「谁把画面送上屏」**：DWM 确实用 GPU 合成这一块位图，那不算 `Gpu`，
    /// 否则每台没有独显的机器都会在面板上写「GPU 驱动」。
    /// GPU presenter 落地后，那条实现返回 `Driver::Gpu`，本方法签名不变。
    /// 用法：`let driver = canvas.driver();`（`2D/3D` 维度不在这里，它属于视图模型）
    pub fn driver(&self) -> Driver {
        Driver::Cpu
    }

    /// 本帧窗口是否可见（未最小化、未隐藏）。
    ///
    /// 平台开发工程师：最小化时客户区是 0×0，泵本来就不出帧；但 `SW_HIDE`、被其他
    /// 全屏应用挡住这两种情况客户区仍然非 0，泵会照常按 `Vsync` 出帧。案例据此
    /// 决定「要不要省电」（比如把动画停在一个静态帧上）。
    /// 用法：`if !canvas.is_visible() { return Ok(()); }`
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// 本帧起，平台要不要把后缓冲贴到窗口（那一次 `BitBlt`）。
    ///
    /// 一个窗口同一时刻只允许一个呈现者：GPU 交换链自己 `eglSwapBuffers` / `vkQueuePresentKHR`
    /// 之后，平台层再 `BitBlt` 一次后缓冲，就会把刚呈现的那一帧整块盖掉——画面看上去
    /// 是「GPU 没出图」，其实是被 GDI 的旧后缓冲压在下面。案例在 GPU 档上关掉它，
    /// 切回 CPU 档再打开。关掉只影响「贴」这一步：`fill` / `rect` / `text` /
    /// `present_bgra` 仍然照常画进后缓冲。
    ///
    /// 参数：`on` = 是否由平台贴后缓冲。
    /// 返回：无。
    /// 用在哪：执行者可在运行时切换的案例（`geometry` / 3D 案例），每帧按当前
    ///   执行者调一次：`canvas.set_cpu_present(driver == Driver::Cpu)`。
    pub fn set_cpu_present(&mut self, on: bool) {
        // SAFETY: 与窗口过程同一线程；`hwnd` 由持有本画布的窗口泵保证未销毁。
        let ptr = unsafe { super::window::state_ptr_of(self.hwnd) };
        if ptr.is_null() {
            return;
        }
        // SAFETY: 指针来自本窗口泵的 `HostState`，本帧内有效。
        let was = unsafe { (*ptr).cpu_present };
        unsafe {
            (*ptr).cpu_present = on;
        }
        // GPU → CPU 的那一帧要整窗重贴一次：交换链呈现过的最后一帧还压在窗口的合成表面上，
        // 只做逐帧 `BitBlt` 时它不会自己让位，画面看起来就是「切回 CPU 冻住」。
        if on && !was {
            if std::env::var("GEOM23_PAINT_DEBUG").is_ok() {
                eprintln!("canvas: cpu_present false -> true（整窗失效）");
            }
            // SAFETY: hwnd 未销毁；只标失效，真正贴图在下一轮 WM_PAINT 的兜底里。
            unsafe { super::window::invalidate_all(self.hwnd) };
        }
    }

    /// 本帧「什么都不用上屏」：帧末那次整窗 `BitBlt` 与分层弹层都跳过。
    ///
    /// 场景：案例按脏区出帧（`00_doc/00_必读/03_geom23 USD 规范.md` §四）——这一帧既没重画 3D、
    /// 也没重画面板，窗口上已经是它该有的样子，那就一个像素都不用搬。不声明的话，
    /// 平台每帧仍会搬两遍整屏（贴窗口 + 弹层），2560×1600 上实测 1～3 ms/帧，
    /// 全是「把同一块像素又盖了一遍」。
    ///
    /// 参数：`skip` = `true` 跳过本帧上屏。**生命周期只有一帧**：读完即清，
    ///   下一帧默认照常上屏，案例要跳就得每帧声明（与 `events` 同一套约定）。
    /// 返回：无。
    /// 用在哪：`geom23-demo-min` 的空转帧；任何自己管脏区的案例。
    pub fn set_skip_present(&mut self, skip: bool) {
        // SAFETY: 与窗口过程同一线程；`hwnd` 由持有本画布的窗口泵保证未销毁。
        let ptr = unsafe { super::window::state_ptr_of(self.hwnd) };
        if ptr.is_null() {
            return;
        }
        // SAFETY: 指针来自本窗口泵的 `HostState`，本帧内有效。
        unsafe {
            (*ptr).skip_present = skip;
        }
    }

    /// 请求「整窗重贴一次」：GPU 交换链 → GDI 的交接点由案例显式调。
    ///
    /// 为什么要有这一条（`set_cpu_present` 里也有一次）：`set_cpu_present` 只在
    /// `on && !was` 那一帧动手，而 `was` 由窗口泵里的 `HostState.cpu_present` 记，
    /// 案例切档与平台记录的先后顺序一旦错开（切得快、或某帧没走到 `present`），
    /// 这次重贴就被跳过，用户看到的就是「切回 CPU 后画面冻住」。
    /// 案例在 `kind` 从 GPU 变回 CPU 时无条件调一次，比依赖内部状态可靠。
    ///
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：`geometry` / 3D 案例 的切档后第一帧。
    pub fn request_repaint_all(&self) {
        // SAFETY: 与窗口过程同一线程；`hwnd` 由持有本画布的窗口泵保证未销毁。
        unsafe { super::window::reset_surface(self.hwnd) };
    }

    /// 本帧起，GPU 档下要由 GDI 补上去的 UI 矩形（物理 px，最多 `PRESENT_REGION_CAP` 块）。
    ///
    /// 场景：GPU 交换链出 3D 画面，面板/按钮仍画在 CPU 后缓冲上。整块贴会把 GPU 帧盖掉，
    /// 所以只贴这几块。传空切片 = 不补（纯 GPU 画面）。CPU 档不需要它——那时平台整块贴。
    ///
    /// 参数：`regions` = `(x, y, 宽, 高)` 列表，按客户区物理像素；越界部分由 `BitBlt` 裁。
    /// 返回：无。
    /// 用在哪：`geometry` / 3D 案例 在 GPU 档下，每帧把面板与 `< BACK` 的矩形报进来。
    pub fn set_present_regions(&mut self, regions: &[(i32, i32, i32, i32)]) {
        // SAFETY: 与窗口过程同一线程；`hwnd` 由持有本画布的窗口泵保证未销毁。
        let ptr = unsafe { super::window::state_ptr_of(self.hwnd) };
        if ptr.is_null() {
            return;
        }
        let mut list = [None; super::window::PRESENT_REGION_CAP];
        for (slot, &(x, y, w, h)) in list.iter_mut().zip(regions.iter()) {
            *slot = Some(super::window::IntRect { x, y, w, h });
        }
        // SAFETY: 指针来自本窗口泵的 `HostState`，本帧内有效。
        unsafe {
            (*ptr).present_regions = list;
        }
    }

    /// 上一帧的分段耗时（`wait` / `logic` / `paint` / `present`）。
    ///
    /// **给的是上一帧**：本帧还在画，结束时刻还不存在。这与 GPU 时间需要
    /// 1～2 帧延迟回读是同一套理由，别试图把它改成「本帧」。
    // 平台开发工程师：打点在消息泵里（`win::window`），统计与报表在
    //   `core::time::probe::StageProbe`，这里只转手。
    // 用法：`if let Some(t) = canvas.timing() { t.wait_ms() / t.logic_ms() / t.paint_ms() }`
    //   （毫秒取值来自 `crate::window::FrameTimingExt`）；返回 `None` 表示还没跑完过一帧（首帧）。
    pub fn timing(&self) -> Option<FrameTiming> {
        self.timing
    }

    /// 客户区尺寸（物理像素）。
    pub fn size(&self) -> Extent2D {
        self.extent
    }

    /// 主显示器的**物理像素**尺寸 `(宽, 高)`；量不到给 `None`。
    ///
    /// 用在哪：UI 的像素比按「屏幕分辨率 ÷ 设计基准」算，
    /// 而不是信 Windows 的缩放设置——缩放是用户随时能改的偏好，分辨率才是硬事实。
    /// 进程是 per-monitor DPI aware（`ensure_dpi_aware`），所以这里拿到的就是物理像素。
    pub fn screen_px(&self) -> Option<(u32, u32)> {
        // SAFETY: 两个索引都是只读查询，无指针参数。
        let (w, h) = unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) };
        (w > 0 && h > 0).then_some((w as u32, h as u32))
    }

    /// 本窗口当前的 DPI（96 = 100%，192 = 200%）。**每次问系统**，不信缓存字段。
    ///
    /// 为什么：`self.dpi` 只在建窗（`CanvasEnv`）与 `WM_DPICHANGED` 时被写，而那条消息的
    /// 时序不归我们用——窗口刚建时可能还是 0，滚轮 / 切渲染方式 / 换表面时也可能晚一拍。
    /// 在它对齐之前，`Frame::text` 就按它折字号，**整屏字会小一号**（用户报的正是这个：
    /// 屏幕物理分辨率一个像素都没变，字却变小了）。句柄在手就直接问系统：
    /// 分辨率与系统缩放没变，`GetDpiForWindow` 就不会变。
    pub fn dpi(&self) -> u32 {
        // SAFETY: hwnd 由本画布持有；窗口已销毁时 Win32 返回 0（下面兜底）。
        let live = unsafe { GetDpiForWindow(self.hwnd) };
        if live == 0 {
            self.dpi.max(1)
        } else {
            live
        }
    }

    /// 取指定字号的字体（带缓存），同一字号在一帧里反复用只建一次。
    ///
    /// 返回的是**按值的句柄**而不是 `&Font`：缓存活在线程局部变量里，
    /// 借用它会把这个引用粘在 `RefCell` 上，调用方就没法在持有的同时再调
    /// [`Canvas::text`]。按值传递没有任何成本（两个整数大小的句柄）。
    // 平台开发工程师：新后端（mac / ohos）照这个形状做「字号 → 字体对象」的缓存，
    // 键用**换算后的像素高度**而不是 f32 的 pt——浮点做键会让 12.0 与 12.000001 各建一份。
    // 用法：let font = canvas.font(12.0); 之后交给 text / measure 使用。
    pub fn font(&self, size_pt: f32) -> Font {
        let height = pixel_height(size_pt, self.dpi());
        let hfont = FONTS.with(|cache| cache.borrow_mut().get(height));
        Font { hfont, height }
    }

    /// 用纯色填满整个客户区。
    pub fn fill(&self, color: Color) {
        self.fill_rect(
            0.0,
            0.0,
            self.extent.width as f32,
            self.extent.height as f32,
            color,
        );
    }

    /// 把一块 BGRA 直接拷进后缓冲的像素内存；走不了就返回 `false`（调用方退回 GDI）。
    ///
    /// 只做最省事的一档：**同格式、不缩放**。案例的缓冲本来就与后缓冲一样是 top-down
    /// 32bpp BGRA，所以 `src[r*n .. (r+1)*n]` 对应 `dst[(y+r)*stride + x .. ]`，
    /// 逐行 `copy_nonoverlapping` 就是全部工作。缩放版本没有任何案例需要，先不写。
    fn copy_into_back(&self, x: u32, y: u32, pixels: &[u32], width: u32, rows: u32) -> bool {
        if self.bits.is_null() || self.stride == 0 || width == 0 || rows == 0 {
            return false;
        }
        let n = width as usize;
        let rows = rows as usize;
        let (x, y) = (x as usize, y as usize);
        if x + n > self.stride as usize || y + rows > self.extent.height as usize {
            return false;
        }
        if pixels.len() < n * rows {
            return false;
        }
        let stride = self.stride as usize;
        for r in 0..rows {
            let dst = (y + r) * stride + x;
            // SAFETY: 上面已保证 `x + width <= stride`、`y + rows <= height`，
            // 且 `pixels` 至少有 `width * rows` 个元素；后缓冲内存由平台持有，
            // 与案例的缓冲是两块不同内存，不存在重叠。
            unsafe {
                std::ptr::copy_nonoverlapping(pixels.as_ptr().add(r * n), self.bits.add(dst), n);
            }
        }
        true
    }

    /// 把一整块 `0xAARRGGBB` 像素贴到后缓冲（左上角对齐；尺寸不匹配时按传入宽高，
    /// 超出客户区的部分裁掉）。
    ///
    /// 像素格式即 32bpp DIB 的 BGRA 字节序——小端下 `0xAARRGGBB` 正好对应，
    /// **不做通道重排**，直接按 `BI_RGB` 走 GDI DIB 路径。贴图落在本帧的后缓冲内存 DC 上，
    /// 不另建设备上下文；帧末仍由原有 `BitBlt` 机制整块上屏。
    ///
    /// 裁剪与截断：
    ///
    /// - 横向 / 纵向超出客户区的部分裁到窗口内；
    /// - `pixels.len() < width * height` 时**不 panic**：只贴缓冲里完整存在的行，
    ///   最后一个不完整的半行丢弃；
    /// - `width == 0`、`height == 0` 或缓冲一行都凑不齐时直接返回，不产生绘制。
    pub fn present_bgra(&self, pixels: &[u32], width: u32, height: u32) {
        let (dest_w, _dest_h, rows) = present_layout(
            pixels.len(),
            width,
            height,
            self.extent.width,
            self.extent.height,
        );
        if dest_w == 0 || rows == 0 {
            return;
        }
        // 后缓冲是 DIB section 时这里就结束了：颜色原样进内存，不经 GDI。
        if self.copy_into_back(0, 0, pixels, dest_w, rows) {
            return;
        }

        let mut header = BITMAPINFOHEADER::default();
        header.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        header.biWidth = width as i32;
        // 负高度 = 自上而下的 top-down DIB：32bpp DIB 默认自下而上，正高度会把画面上下颠倒。
        header.biHeight = -(rows as i32);
        header.biPlanes = 1;
        header.biBitCount = 32;
        header.biCompression = BI_RGB;

        // SAFETY: hdc 是本帧后缓冲的内存 DC，绘制期间有效；`pixels` 由借用切片保证存活，
        // 可读范围是前 `rows` 个完整行（行宽 `width`，半行已在 `present_layout` 里剔除）；
        // `header` 为栈上有效结构，字段顺序与 Win32 `BITMAPINFOHEADER` 一致。
        unsafe {
            SetDIBitsToDevice(
                self.hdc,
                0,
                0,
                dest_w,
                rows,
                0,
                0,
                0,
                rows,
                pixels.as_ptr() as *const c_void,
                &header,
                DIB_RGB_COLORS,
            );
        }
    }

    /// 把一块 `0xAARRGGBB` 像素贴到后缓冲的 `(x, y)`（物理像素，左上角对齐）。
    ///
    /// 与 [`Self::present_bgra`] 只差一个偏移：整块贴用于「CPU 软光栅出图」，
    /// 带偏移的这块用于「面板像素在别处算好、只覆盖窗口一角」（egui 面板就是这一种）。
    /// 超出客户区的部分由 GDI 自己裁掉。
    pub fn present_bgra_at(&self, x: i32, y: i32, pixels: &[u32], width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let rows = (pixels.len() / width as usize).min(height as usize) as u32;
        if rows == 0 {
            return;
        }
        // 直写快路：坐标非负、整块落在客户区内才走（负坐标让 GDI 去裁）。
        if x >= 0 && y >= 0 && self.copy_into_back(x as u32, y as u32, pixels, width, rows) {
            return;
        }

        let mut header = BITMAPINFOHEADER::default();
        header.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        header.biWidth = width as i32;
        // 负高度 = 自上而下：正高度会让这块画面上下颠倒。
        header.biHeight = -(rows as i32);
        header.biPlanes = 1;
        header.biBitCount = 32;
        header.biCompression = BI_RGB;

        // SAFETY: hdc 是本帧后缓冲的内存 DC，绘制期间有效；`pixels` 由借用切片保证存活，
        // 可读范围是前 `rows` 个完整行；`header` 为栈上有效结构。
        unsafe {
            SetDIBitsToDevice(
                self.hdc,
                x,
                y,
                width,
                rows,
                0,
                0,
                0,
                rows,
                pixels.as_ptr() as *const c_void,
                &header,
                DIB_RGB_COLORS,
            );
        }
    }

    /// 填充一个矩形。坐标为物理像素，宽高为负数时自动纠正方向。
    pub fn fill_rect(&self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        let x0 = x.round() as i32;
        let y0 = y.round() as i32;
        let x1 = x0 + width.round() as i32;
        let y1 = y0 + height.round() as i32;
        let rc = RECT {
            left: x0.min(x1),
            top: y0.min(y1),
            right: x0.max(x1),
            bottom: y0.max(y1),
        };
        // SAFETY: hdc 在本帧内有效；画刷由线程局部缓存持有，活得比本次调用长，
        // 且 `FillRect` 只借用它、不把它选进 DC。
        unsafe {
            let brush = BRUSHES.with(|cache| cache.borrow_mut().get(colorref(color)));
            if !brush.is_null() {
                FillRect(self.hdc, &rc, brush);
            }
        }
    }

    /// 在 `(x, y)` 画一行文字（左上角对齐），返回实际像素尺寸。
    // 平台开发工程师：字体走缓存，本函数不再 CreateFontW/DeleteObject；
    // 需要「先量再画」的场合直接调两次也不会付出建字体的代价。
    pub fn text(&self, text: &str, x: f32, y: f32, size_pt: f32, color: Color) -> (i32, i32) {
        if text.is_empty() {
            return (0, 0);
        }
        let font = self.font(size_pt);

        // 平台开发工程师：UTF-16 转换走线程局部缓冲（`with_units`），一帧几十行不再是
        // 几十次分配。新后端同样该做成「每线程一块可复用缓冲」，别每帧 new Vec。
        with_units(text, |units| {
            // SAFETY: hdc 在本帧内由 BeginPaint 取得、EndPaint 之前一直有效；
            // 字体由线程缓存持有，活得比本次调用长；`Selected` 在作用域结束时把旧对象换回。
            unsafe {
                let Some(_selected) = Selected::new(self.hdc, font.hfont) else {
                    return (0, 0);
                };
                SetTextColor(self.hdc, colorref(color));
                SetBkMode(self.hdc, TRANSPARENT);

                let mut size = SIZE::default();
                GetTextExtentPoint32W(self.hdc, units.as_ptr(), units.len() as i32, &mut size);
                TextOutW(
                    self.hdc,
                    x.round() as i32,
                    y.round() as i32,
                    units.as_ptr(),
                    units.len() as i32,
                );
                (size.cx, size.cy)
            }
        })
    }

    /// 在客户区居中画一行文字，返回实际像素尺寸。
    // 平台开发工程师：量尺寸与画字共用同一档缓存字体，两次查询不会各建一个 HFONT。
    pub fn text_centered(&self, text: &str, size_pt: f32, color: Color) -> (i32, i32) {
        if text.is_empty() {
            return (0, 0);
        }
        let font = self.font(size_pt);

        with_units(text, |units| {
            // SAFETY: 同 `text`。
            unsafe {
                let Some(_selected) = Selected::new(self.hdc, font.hfont) else {
                    return (0, 0);
                };
                SetTextColor(self.hdc, colorref(color));
                SetBkMode(self.hdc, TRANSPARENT);

                let mut size = SIZE::default();
                GetTextExtentPoint32W(self.hdc, units.as_ptr(), units.len() as i32, &mut size);
                let x = (self.extent.width as i32 - size.cx) / 2;
                let y = (self.extent.height as i32 - size.cy) / 2;
                TextOutW(self.hdc, x, y, units.as_ptr(), units.len() as i32);
                (size.cx, size.cy)
            }
        })
    }

    /// 请求关闭窗口。真正的销毁发生在消息循环处理完 `WM_CLOSE` 之后，
    /// 所以在绘制回调里调用是安全的。
    pub fn request_close(&self) {
        // SAFETY: hwnd 是创建时保存的窗口句柄，绘制期间窗口必然存活。
        unsafe {
            PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
        }
    }

    /// 量一行文字在给定字号下占的像素尺寸，**不绘制**。
    ///
    /// 为什么需要它：`text_centered` 只能把文字放在整个客户区正中。一旦画面上还有
    /// 面板、页脚这类固定元素，标题就得落在「剩余区域」里，而算位置需要知道文字多宽。
    /// 空串返回 `(0, 0)`。
    // 平台开发工程师：这个接口现在便宜到可以做二分——字号走缓存、精度 0.1pt，
    // 一帧里对同一段文字试十几档字号只建十几个 HFONT（且跨帧复用）。
    // 别再用「字符数 × 平均字宽」估宽度，那是比例字体上的瞎猜，中文/数字混排必翻车。
    // 用法（求最大可容纳字号）：
    //   let mut lo = 9.0_f32; let mut hi = 48.0;
    //   for _ in 0..12 { let mid = (lo + hi) / 2.0;
    //       if canvas.measure(text, mid).0 as f32 <= avail { lo = mid } else { hi = mid } }
    pub fn measure(&self, text: &str, size_pt: f32) -> (i32, i32) {
        if text.is_empty() {
            return (0, 0);
        }
        let font = self.font(size_pt);

        with_units(text, |units| {
            // SAFETY: 字体由缓存持有；`GetTextExtentPoint32W` 只写 size，
            // 单位数由 units 决定，不越界。
            unsafe {
                let Some(_selected) = Selected::new(self.hdc, font.hfont) else {
                    return (0, 0);
                };
                let mut size = SIZE::default();
                GetTextExtentPoint32W(self.hdc, units.as_ptr(), units.len() as i32, &mut size);
                (size.cx, size.cy)
            }
        })
    }

    /// 量一行文字的**完整度量**（宽 / 行高 / 基线以上 / 基线以下），不绘制。
    ///
    /// 与 [`Canvas::measure`] 的分工：只要「占多宽」用 `measure`；要**对齐**就得出
    /// `ascent`——按外框高居中会让不同字号的文字看着一个高一个低，因为外框里
    /// 上下留白不一样。
    // 平台开发工程师：字体走同一档缓存，`GetTextMetricsW` 只读 DC 里已选中的字体，
    // 不会再建 HFONT。空串返回全 0（而不是行高），调用方据此跳过排版。
    // 用法（按基线对齐两行）：
    //   let a = canvas.measure_metrics(title, 20.0);
    //   let b = canvas.measure_metrics(sub, 12.0);
    //   canvas.text(sub, x, y + (a.ascent - b.ascent) as f32, 12.0, color);
    pub fn measure_metrics(&self, text: &str, size_pt: f32) -> TextMetrics {
        if text.is_empty() {
            return TextMetrics::default();
        }
        let font = self.font(size_pt);

        with_units(text, |units| {
            // SAFETY: hdc 在本帧内有效；字体来自线程缓存，活得比本次调用长；
            // `Selected` 在作用域结束时把旧对象换回，两个查询都不会越界写。
            unsafe {
                let Some(_selected) = Selected::new(self.hdc, font.hfont) else {
                    return TextMetrics::default();
                };
                let mut size = SIZE::default();
                GetTextExtentPoint32W(self.hdc, units.as_ptr(), units.len() as i32, &mut size);
                let mut tm = TEXTMETRICW::default();
                if GetTextMetricsW(self.hdc, &mut tm) == 0 {
                    // 量不到 ascent 时**不编一个**（比如填 height/2）：宁可让调用方
                    // 看到 0 并退回 `measure` 的外框居中，也不要给一个错的基线。
                    return TextMetrics {
                        width: size.cx,
                        height: size.cy,
                        ascent: 0,
                        descent: 0,
                    };
                }
                TextMetrics {
                    width: size.cx,
                    height: tm.tmHeight,
                    ascent: tm.tmAscent,
                    descent: tm.tmDescent,
                }
            }
        })
    }

    /// 压入一个裁剪矩形（物理像素），之后所有绘制只在该矩形内可见。
    ///
    /// 为什么要它：现在防「字超出面板」的唯一手段是「算出来超宽就不画」，那是
    /// 布局在兜底。一旦字号自适应失手、或者案例自己拼了一行长文本，就画到面板外面去了。
    /// 裁剪是**最后一道防线**，与布局无关。
    ///
    /// 必须与 [`Canvas::pop_clip`] 成对；不平衡时最多影响一帧（每帧开头清栈）。
    /// 超过 [`MAX_CLIP_DEPTH`] 层返回 `false` 且不改变状态——嵌套 8 层还挡不住，
    /// 说明是布局问题，再加层也救不回来。
    // 平台开发工程师：每层用 `SaveDC` 记整个 DC 状态、`RestoreDC` 一次退回，
    // 而不是 `SelectClipRgn` + 手工保存旧区域——后者要自己管 HRGN 的生命周期，
    // 漏删一个就是句柄泄漏。
    // 用法：`canvas.push_clip(Rect::new(x, y, w, h)); ...绘制...; canvas.pop_clip();`
    pub fn push_clip(&self, rect: Rect) -> bool {
        // 空矩形直接当「什么都不可见」：裁剪区交集为空，后续绘制自然不可见。
        let x0 = rect.x.round() as i32;
        let y0 = rect.y.round() as i32;
        let x1 = rect.x.round() as i32 + rect.w.round() as i32;
        let y1 = rect.y.round() as i32 + rect.h.round() as i32;

        CLIP_STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            if stack.len() >= MAX_CLIP_DEPTH {
                return false;
            }
            // SAFETY: hdc 在本帧内有效；SaveDC 只保存状态、不改绘制结果。
            let level = unsafe { SaveDC(self.hdc) };
            if level == 0 {
                return false;
            }
            // SAFETY: 同上；IntersectClipRect 只改本 DC 的裁剪区。
            unsafe {
                IntersectClipRect(self.hdc, x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
            }
            stack.push(level);
            true
        })
    }

    /// 弹出最近一次 [`Canvas::push_clip`] 的裁剪矩形。
    ///
    /// 没有可弹的层时什么都不做（不 panic：绘制代码不值得为一个栈不配平而崩）。
    pub fn pop_clip(&self) {
        let level = CLIP_STACK.with(|stack| stack.borrow_mut().pop());
        if let Some(level) = level {
            // SAFETY: level 是本 DC 上 SaveDC 的返回值，且刚被弹出、不会再被用第二次。
            unsafe {
                RestoreDC(self.hdc, level);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_is_negative_and_never_zero() {
        // GDI 的 lfHeight：负值 = 字符高度。0 会让系统用默认字号，必须避开。
        assert_eq!(pixel_height(12.0, 96), -16);
        assert_eq!(pixel_height(0.0, 96), -1);
        assert_eq!(pixel_height(-3.0, 96), -1);
        assert_eq!(pixel_height(f32::NAN, 96), -1);
        // 0.5pt 在 96dpi 下不到 1px，也不能给 0。
        assert_eq!(pixel_height(0.5, 96), -1);
    }

    #[test]
    fn tenth_of_a_point_is_a_real_step() {
        // 整 pt 的老写法 `MulDiv(round(pt), dpi, 72)` 在 192dpi 下 12pt 与 12.4pt
        // 是同一个像素高度。0.1pt 精度下两者必须能分开。
        let a = pixel_height(12.0, 192);
        let b = pixel_height(12.5, 192);
        assert_ne!(a, b, "0.5pt 在 192dpi 下应产生不同像素高度");
        // 12pt @192dpi = 32px；12.5pt = 33.3 → 33px（MulDiv 向下取整）。
        assert_eq!(a, -32);
        assert_eq!(b, -33);
    }

    #[test]
    fn height_grows_monotonically_with_size() {
        let mut previous = 0;
        for tenths in 10..600 {
            let height = pixel_height(tenths as f32 / 10.0, 144);
            assert!(height < 0);
            if previous != 0 {
                assert!(height <= previous, "字号变大时像素高度不能变小");
            }
            previous = height;
        }
    }

    #[test]
    fn zero_dpi_does_not_divide_or_overflow() {
        // GetDpiForWindow 在窗口销毁后返回 0；这里兜底成 1，不能除零也不能给 0 高度。
        assert!(pixel_height(12.0, 0) < 0);
    }

    #[test]
    fn textmetric_layout_matches_win32() {
        // 整张结构按 Win32 头文件抄，字段漏一个 / 换一下顺序，`GetTextMetricsW` 就会
        // 把行高和基线写到别的字段里——表现为「ascent 是个离谱的大数」，很难联想到
        // 结构定义。60 = 11×i32 + 4×u16 + 5×u8（含末尾 3 字节对齐填充）。
        assert_eq!(std::mem::size_of::<TEXTMETRICW>(), 60);
    }

    #[test]
    fn bitmap_info_header_layout_matches_win32() {
        // 同上：`SetDIBitsToDevice` 按这个布局读头，字段错位会得到垃圾尺寸/位深。
        // 40 = 3×u32 + 2×u16 + 4×u32 + 2×i32 + 2×u32。
        assert_eq!(std::mem::size_of::<BITMAPINFOHEADER>(), 40);
    }

    #[test]
    fn present_layout_zero_height_pastes_nothing() {
        // height 为 0：纵向不可见，行数一并归零，不产生绘制。
        let (dw, dh, rows) = present_layout(100, 10, 0, 100, 100);
        assert_eq!((dw, dh, rows), (10, 0, 0));
    }

    #[test]
    fn present_layout_truncates_short_buffer_half_row_dropped() {
        // 4×3 共需 12 个；只给 10 个：凑齐 2 整行，第 3 行是半行，整行丢弃、不 panic。
        let (dw, dh, rows) = present_layout(10, 4, 3, 8, 8);
        assert_eq!((dw, dh, rows), (4, 3, 2));
        // 缓冲正好给满时三行都贴。
        let (dw, dh, rows) = present_layout(12, 4, 3, 8, 8);
        assert_eq!((dw, dh, rows), (4, 3, 3));
    }

    #[test]
    fn present_layout_clips_to_smaller_window() {
        // 窗口比缓冲小：横向 100→64，纵向 100→32；缓冲给满，可见区按窗口裁。
        let (dw, dh, rows) = present_layout(100 * 100, 100, 100, 64, 32);
        assert_eq!((dw, dh, rows), (64, 32, 32));
    }

    #[test]
    fn present_layout_zero_width_skips_without_divide_by_zero() {
        // width 为 0：不除零，行数归零；高度仍按窗口裁，调用方据此直接返回。
        let (dw, dh, rows) = present_layout(100, 0, 5, 10, 10);
        assert_eq!((dw, dh, rows), (0, 5, 0));
    }
}

impl Canvas {
    /// 本窗口自己的缩放比（pt → 物理像素）。
    ///
    /// 窗口跨屏拖动时 `dpi` 由泵在 `WM_DPICHANGED` 里更新，所以这里读的是**当前**值，
    /// 不是建窗那一刻的。`0` 由 `dpi::scale_from_dpi` 兜底成 1.0，不 panic。
    pub fn scale(&self) -> f32 {
        crate::dpi::scale_from_dpi(self.dpi())
    }
}

#[test]
fn thirteen_logical_points_is_26_px_at_200_percent() {
    // 对外字号是逻辑点（13 pt）；engine 内部折成排版点 9.75 再交给 GDI。
    // 192 dpi 下 lfHeight 应是 26 px（= 13 × 2），不是 34.7 px。
    assert_eq!(pixel_height(13.0 * 72.0 / 96.0, 192), -26); // 负值 = 字符高度
    // 100% 屏上同一字号应是 13 px。
    assert_eq!(pixel_height(13.0 * 72.0 / 96.0, 96), -13);
}
