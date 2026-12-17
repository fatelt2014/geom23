// USD 符合性待核：未过契约 §21 三闸
//! 案例：黑底、白字、40 pt 的 "hello, world"，画到 XComponent 的 native window 上。
//!
//! 与 Windows 侧 `examples/hello_window` 共享**同一块黑底与同一行标题**，用来比对两个平台的
//! 视觉一致性。Windows 侧另有实时性能面板，鸿蒙侧**没有移植**，原因是采集这一格本来就是空的：
//! 鸿蒙手上没有 CPU 使用率与 GPU 利用率的等价接口（
//! 「平台没有该能力 → `None`」），硬画一块全 `N/A` 的面板只会误导人。
//! 等 `platform::info` 在鸿蒙落地后，面板文字直接用
//! `geom23_engine::stats::TelemetryView::lines(compact)`、几何用 `engine::layout::PageSpec`，
//! **不要**在本文件里自己拼读数串或自己乘缩放——两边数字对不上的根源都在这种「各写一份」。
//!
//! 调用约定（ArkTS 侧伪代码）：
//!
//! ```typescript
//! // XComponent 的 onLoad 回调里拿到 surfaceId
//! import demo from 'libgeom23_demo_ohos.so';
//! demo.drawHello(surfaceId);   // surfaceId 是 64 位整数，JS 侧建议用 bigint 或字符串
//! ```
//!
//! 现状：代码与 NDK 头文件逐个符号核对过、能编译并链接成 `.so`，
//! 但**还没有在真机或模拟器上跑过**（当前机器没有连接任何 hdc 设备）。
//! 真机验证时最可能出问题的三处，按可能性排序：
//!
//! 1. 缓冲像素格式不是 RGBA_8888（用 `handle.format` 打印出来核对，
//!    `OH_NativeBuffer_Format` 里 RGBA_8888 = 12）；
//! 2. `surfaceId` 传参出错——JS 的 number 精度不够，必须 bigint 或字符串；
//! 3. 竖屏/横屏尺寸与 `handle.width/height` 不一致，导致画面被裁。

use crate::ffi::drawing::{BLACK, Surface, WHITE};
use crate::ffi::window::NativeWindow;

// UI开发工程师：鸿蒙侧**不要**在 native 补控件——控件归 ArkTS 画，Rust 只给数据与回调。
//   建议：以后要加按钮/滑条，加在 ArkTS 侧，本文件继续保持「只画一帧」这一件事；
//     在 native 重画一套控件，等于让同一个界面有两份实现，行为迟早分叉。
//   使用方法：状态从 Rust 推给 ArkTS 要帧末批量（同一个值改 10 次只推最后一次），
//     事件由 ArkTS 逐条回传（点两次就是两次，不能合并）；字段名两边同源，
//     别在 ArkTS 的 @State 和 Rust 里各写一份——改名漏一边不会报错，只会「某个数永远不更新」。

/// 画面参数集中放这里，换文案/字号只改一处。
const TITLE: &str = "hello, world";
const FONT_PT: f64 = 40.0;

/// 把「黑底白字 hello, world」画到指定 surface 上。
///
/// 返回 0 表示成功，负数表示失败阶段（便于在日志里定位）。
pub fn draw(surface_id: u64, width: u32, height: u32) -> i32 {
    let Some(window) = NativeWindow::from_surface_id(surface_id) else {
        return -10;
    };
    let Some(surface) = Surface::new(width, height) else {
        return -11;
    };

    surface.clear(BLACK);
    surface.draw_text_centered(TITLE, FONT_PT, WHITE);

    let (pixels, row_bytes) = surface.pixels();
    window.present_rgba(pixels, row_bytes, width, height)
}

/// 给 ArkTS 调用的 C 入口。
///
/// 参数用「宽高显式传入」而不是去查 buffer 几何，是为了让调用方（ArkTS）自己决定
/// 分辨率，也方便在没有窗口的单元测试里直接渲染到内存。
///
/// # Safety
/// `surface_id` 必须是有效的 XComponent surface；错的值只会返回负错误码，不会崩溃。
#[unsafe(no_mangle)]
pub extern "C" fn geom23_demo_hello_draw(surface_id: u64, width: u32, height: u32) -> i32 {
    draw(surface_id, width, height)
}
