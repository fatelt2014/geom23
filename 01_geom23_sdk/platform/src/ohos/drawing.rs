// USD 符合性待核：未过契约 §21 三闸
//! 是什么：OH_Drawing（`libnative_drawing.so`）封装：一块 CPU 位图 + 绑定它的画布 + 一行居中文字。
//! 参数和返回：`Surface::new(w, h) -> Option<Self>`、`clear(color)`、`draw_text_centered(text, pt, color) -> (w, h)`、`pixels() -> (*mut u8, row_bytes)`。
//! 一般用法：先在 `Surface` 上画，再把 `pixels()` 与 `row_bytes` 交给 `native_window::NativeWindow::present_rgba` 上屏。
//! 用在案例：`geom23-demo-ohos` 的 `hello_window`。
//! 公式：无。字号单位是 pt（`double`），与 Windows 侧 pt 同语义；换算到像素由绘制引擎按密度处理，**调用侧不许自己乘**。
//! 核心思想：平台 2D 绑定归 SDK，案例只描述「画什么」。路径、渐变、图片解码留给 `geom23-2d` 落地时再做，
//!   这里只覆盖「黑底 + 一行居中白字」这一件最小可验证的事。

#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_void};

pub type Color = u32; // 0xAARRGGBB

pub const BLACK: Color = 0xFF00_0000;
pub const WHITE: Color = 0xFFFF_FFFF;

/// 与 `OH_Drawing_ColorFormat` 对应，这里只用到 RGBA_8888（枚举值 4）。
const COLOR_FORMAT_RGBA_8888: i32 = 4;
/// 与 `OH_Drawing_AlphaFormat` 对应（UNKNOWN=0, OPAQUE=1, PREMUL=2, UNPREMUL=3）。
const ALPHA_FORMAT_OPAQUE: i32 = 1;

#[repr(C)]
struct BitmapFormat {
    color_type: i32,
    alpha_type: i32,
}

#[link(name = "native_drawing")]
unsafe extern "C" {
    // bitmap
    fn OH_Drawing_BitmapCreate() -> *mut c_void;
    fn OH_Drawing_BitmapBuild(
        bitmap: *mut c_void,
        width: u32,
        height: u32,
        format: *const BitmapFormat,
    );
    fn OH_Drawing_BitmapGetPixels(bitmap: *mut c_void) -> *mut c_void;
    fn OH_Drawing_BitmapDestroy(bitmap: *mut c_void);

    // canvas
    fn OH_Drawing_CanvasCreate() -> *mut c_void;
    fn OH_Drawing_CanvasBind(canvas: *mut c_void, bitmap: *mut c_void);
    fn OH_Drawing_CanvasClear(canvas: *mut c_void, color: Color);
    fn OH_Drawing_CanvasDestroy(canvas: *mut c_void);

    // typography
    fn OH_Drawing_CreateTypographyStyle() -> *mut c_void;
    fn OH_Drawing_DestroyTypographyStyle(style: *mut c_void);
    fn OH_Drawing_CreateFontCollection() -> *mut c_void;
    fn OH_Drawing_DestroyFontCollection(collection: *mut c_void);
    fn OH_Drawing_CreateTypographyHandler(
        style: *mut c_void,
        collection: *mut c_void,
    ) -> *mut c_void;
    fn OH_Drawing_DestroyTypographyHandler(handler: *mut c_void);
    fn OH_Drawing_CreateTextStyle() -> *mut c_void;
    fn OH_Drawing_DestroyTextStyle(style: *mut c_void);
    fn OH_Drawing_SetTextStyleColor(style: *mut c_void, color: Color);
    fn OH_Drawing_SetTextStyleFontSize(style: *mut c_void, size: f64);
    fn OH_Drawing_TypographyHandlerPushTextStyle(handler: *mut c_void, style: *mut c_void);
    fn OH_Drawing_TypographyHandlerAddText(handler: *mut c_void, text: *const c_char);
    fn OH_Drawing_CreateTypography(handler: *mut c_void) -> *mut c_void;
    fn OH_Drawing_DestroyTypography(typography: *mut c_void);
    fn OH_Drawing_TypographyLayout(typography: *mut c_void, max_width: f64);
    fn OH_Drawing_TypographyPaint(typography: *mut c_void, canvas: *mut c_void, x: f64, y: f64);
    fn OH_Drawing_TypographyGetLongestLine(typography: *mut c_void) -> f64;
    fn OH_Drawing_TypographyGetHeight(typography: *mut c_void) -> f64;
}

/// 一块 CPU 端位图 + 绑定它的画布。像素格式固定 RGBA_8888。
pub struct Surface {
    width: u32,
    height: u32,
    bitmap: *mut c_void,
    canvas: *mut c_void,
}

impl Surface {
    /// 新建一块 `width × height` 的位图并绑定画布。失败返回 `None`。
    pub fn new(width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let format = BitmapFormat {
            color_type: COLOR_FORMAT_RGBA_8888,
            alpha_type: ALPHA_FORMAT_OPAQUE,
        };
        // SAFETY: 三个 FFI 都是 NDK 文档里的标准创建流程，指针非空才继续使用。
        unsafe {
            let bitmap = OH_Drawing_BitmapCreate();
            if bitmap.is_null() {
                return None;
            }
            OH_Drawing_BitmapBuild(bitmap, width, height, &format);

            let canvas = OH_Drawing_CanvasCreate();
            if canvas.is_null() {
                OH_Drawing_BitmapDestroy(bitmap);
                return None;
            }
            OH_Drawing_CanvasBind(canvas, bitmap);
            Some(Self {
                width,
                height,
                bitmap,
                canvas,
            })
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// 每行字节数（RGBA_8888 下 = width × 4）。
    pub fn row_bytes(&self) -> usize {
        self.width as usize * 4
    }

    /// 整块清成一种颜色。
    pub fn clear(&self, color: Color) {
        // SAFETY: canvas 由 Self::new 创建，存活期与 self 一致。
        unsafe { OH_Drawing_CanvasClear(self.canvas, color) };
    }

    /// 画一行居中文字，返回实际排版尺寸（宽, 高），单位像素。
    ///
    /// `text` 里不要带内嵌 `\0`：NDK 侧按 C 字符串处理。
    pub fn draw_text_centered(&self, text: &str, pt: f64, color: Color) -> (f64, f64) {
        let mut c_text: Vec<u8> = text.as_bytes().to_vec();
        c_text.push(0);

        // SAFETY: 所有句柄都由下面的 Create* 返回，且在本函数末尾按相反顺序释放；
        // 文本缓冲在调用期间存活（Vec 在栈上，不会被移动）。
        unsafe {
            let typo_style = OH_Drawing_CreateTypographyStyle();
            let collection = OH_Drawing_CreateFontCollection();
            let handler = OH_Drawing_CreateTypographyHandler(typo_style, collection);
            let text_style = OH_Drawing_CreateTextStyle();

            OH_Drawing_SetTextStyleColor(text_style, color);
            OH_Drawing_SetTextStyleFontSize(text_style, pt);
            OH_Drawing_TypographyHandlerPushTextStyle(handler, text_style);
            OH_Drawing_TypographyHandlerAddText(handler, c_text.as_ptr() as *const c_char);

            let typography = OH_Drawing_CreateTypography(handler);
            OH_Drawing_TypographyLayout(typography, self.width as f64);

            let line_w = OH_Drawing_TypographyGetLongestLine(typography);
            let line_h = OH_Drawing_TypographyGetHeight(typography);
            let x = (self.width as f64 - line_w) / 2.0;
            let y = (self.height as f64 - line_h) / 2.0;
            OH_Drawing_TypographyPaint(typography, self.canvas, x, y);

            OH_Drawing_DestroyTypography(typography);
            OH_Drawing_DestroyTextStyle(text_style);
            OH_Drawing_DestroyTypographyHandler(handler);
            OH_Drawing_DestroyFontCollection(collection);
            OH_Drawing_DestroyTypographyStyle(typo_style);

            (line_w, line_h)
        }
    }

    /// 像素起始地址与行字节数，用于往 native window 里拷贝。
    pub fn pixels(&self) -> (*mut u8, usize) {
        // SAFETY: bitmap 由 Self::new 创建且仍然存活。
        let ptr = unsafe { OH_Drawing_BitmapGetPixels(self.bitmap) } as *mut u8;
        (ptr, self.row_bytes())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: 只在这里释放一次，且顺序是「先画布后位图」。
        unsafe {
            OH_Drawing_CanvasDestroy(self.canvas);
            OH_Drawing_BitmapDestroy(self.bitmap);
        }
    }
}
