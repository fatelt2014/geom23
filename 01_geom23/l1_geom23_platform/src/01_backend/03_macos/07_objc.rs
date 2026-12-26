//! macOS 原生绑定：objc runtime + AppKit + QuartzCore + CoreVideo + CoreGraphics 手写声明。
//!
//! 全仓不引第三方 crate（§10），所以 AppKit 只能这样接：`objc_msgSend` 按每种签名各转一次函数指针，
//! 类名/选择器用 C 字符串字面量交给 `objc_getClass` / `sel_registerName`。
//!
//! 三条约束写在前面：
//!
//! 1. **`objc_msgSend` 的签名必须与选择器逐字一致**（含结构体按值传递），改调用前先对一遍 Apple 头文件；
//! 2. 结构体一律 `#[repr(C)]`，`NSRange` / `NSRect` / `CGPoint` 的布局就是 Apple 公开的两三个 `f64`；
//! 3. 所有 UI 调用只能在主线程（§9），本文件不做线程切换，由调用方保证。

use core::ffi::{c_char, c_void};

/// `id`：任意 Objective-C 对象。
pub(crate) type ObjcId = *mut c_void;
/// `SEL`：选择器。
pub(crate) type Sel = *mut c_void;
/// `Class`：类对象。
pub(crate) type Class = *mut c_void;
/// `IMP`：方法实现，签名随方法而变。
pub(crate) type Imp = *const c_void;

/// `NSPoint` / `CGPoint`（逻辑单位，AppKit 原点在左下）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NSPoint {
    /// X。
    pub x: f64,
    /// Y。
    pub y: f64,
}

/// `NSSize` / `CGSize`。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NSSize {
    /// 宽。
    pub width: f64,
    /// 高。
    pub height: f64,
}

/// `NSRect` / `CGRect`。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NSRect {
    /// 原点。
    pub origin: NSPoint,
    /// 尺寸。
    pub size: NSSize,
}

impl NSRect {
    /// 按尺寸建一个原点为零的矩形。
    pub(crate) const fn new(width: f64, height: f64) -> Self {
        Self {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize { width, height },
        }
    }
}

/// `NSRange`。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NSRange {
    /// 起点。
    pub location: u64,
    /// 长度。
    pub length: u64,
}

impl NSRange {
    /// 一个表示「没有选区」的哨兵（`NSNotFound`）。
    pub(crate) const NOT_FOUND: Self = Self {
        location: u64::MAX,
        length: 0,
    };
}

/// `NSEdgeInsets`：屏幕安全区。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NSEdgeInsets {
    /// 上。
    pub top: f64,
    /// 左。
    pub left: f64,
    /// 下。
    pub bottom: f64,
    /// 右。
    pub right: f64,
}

/// `CVTime`：CoreVideo 的时间量。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CVTime {
    /// 数值。
    pub time_value: i64,
    /// 时间刻度。
    pub time_scale: i32,
    /// 标志。
    pub flags: i32,
}

/// `CVSMPTETime`（`CVTimeStamp` 的成员，只需布局正确）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CVSMPTETime {
    /// 子帧。
    pub subframes: i16,
    /// 子帧分母。
    pub subframe_divisor: i16,
    /// 计数。
    pub counter: u32,
    /// 类型。
    pub kind: u32,
    /// 标志。
    pub flags: u32,
    /// 时。
    pub hours: i16,
    /// 分。
    pub minutes: i16,
    /// 秒。
    pub seconds: i16,
    /// 帧。
    pub frames: i16,
}

/// `CVTimeStamp`：CoreVideo 的时间戳（80 字节，布局按头文件）。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CVTimeStamp {
    /// 结构版本。
    pub version: u32,
    /// 视频时间刻度。
    pub video_time_scale: i32,
    /// 视频时间。
    pub video_time: i64,
    /// 主机时间（`mach_absolute_time` 口径）。
    pub host_time: u64,
    /// 速率标量。
    pub rate_scalar: f64,
    /// 视频刷新周期。
    pub video_refresh_period: i64,
    /// SMPTE 时间。
    pub smpte_time: CVSMPTETime,
    /// 标志。
    pub flags: u64,
    /// 保留。
    pub reserved: u64,
}

/// `CVDisplayLink` 输出回调。
pub(crate) type CVDisplayLinkOutputCallback = unsafe extern "C" fn(
    link: *mut c_void,
    now: *const CVTimeStamp,
    output_time: *const CVTimeStamp,
    flags_in: u64,
    flags_out: *mut u64,
    context: *mut c_void,
) -> i32;

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Class;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra: usize) -> Class;
    fn objc_registerClassPair(class: Class);
    fn class_addMethod(class: Class, sel: Sel, imp: Imp, types: *const c_char) -> i8;
    fn class_addProtocol(class: Class, protocol: ObjcId) -> i8;
    fn objc_getProtocol(name: *const c_char) -> ObjcId;
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    /// 默认 run loop 模式（`NSString *`）。
    static NSDefaultRunLoopMode: ObjcId;
    /// 窗口即将关闭的通知名（`NSString *`）。
    static NSWindowWillCloseNotification: ObjcId;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDisplayPixelsWide(display: u32) -> usize;
    fn CGDisplayPixelsHigh(display: u32) -> usize;
}

#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
    fn CVDisplayLinkCreateWithActiveCGDisplays(link: *mut *mut c_void) -> i32;
    fn CVDisplayLinkSetOutputCallback(
        link: *mut c_void,
        callback: CVDisplayLinkOutputCallback,
        context: *mut c_void,
    ) -> i32;
    fn CVDisplayLinkStart(link: *mut c_void) -> i32;
    fn CVDisplayLinkStop(link: *mut c_void) -> i32;
    fn CVDisplayLinkRelease(link: *mut c_void);
    fn CVDisplayLinkGetNominalOutputVideoRefreshPeriod(link: *mut c_void) -> CVTime;
}

#[link(name = "QuartzCore", kind = "framework")]
extern "C" {
    /// 开机以来的单调秒数（CoreAnimation 口径）。
    fn CACurrentMediaTime() -> f64;
}

/// 类名 → 类对象；名字必须 NUL 结尾。
pub(crate) fn class(name: &core::ffi::CStr) -> Class {
    // SAFETY: name 是静态 C 字符串字面量。
    unsafe { objc_getClass(name.as_ptr()) }
}

/// 选择器名 → 选择器。
pub(crate) fn selector(name: &core::ffi::CStr) -> Sel {
    // SAFETY: name 是静态 C 字符串字面量。
    unsafe { sel_registerName(name.as_ptr()) }
}

/// 开机以来的单调秒数。
pub(crate) fn monotonic_seconds() -> f64 {
    // SAFETY: 纯查询，无参数。
    unsafe { CACurrentMediaTime() }
}

/// 屏幕物理像素尺寸（`CGDirectDisplayID`）。
pub(crate) fn display_pixels(display: u32) -> (u32, u32) {
    // SAFETY: 纯查询；未知 id 返回 0。
    unsafe {
        (
            CGDisplayPixelsWide(display) as u32,
            CGDisplayPixelsHigh(display) as u32,
        )
    }
}

/// 把 `objc_msgSend` 转成给定的函数签名。
///
/// # Safety
///
/// 签名必须与选择器的 C 签名逐字一致，否则是未定义行为。
macro_rules! send {
    ($sig:ty) => {{
        // SAFETY: 由调用方保证签名匹配。
        unsafe { core::mem::transmute::<*const (), $sig>(objc_msgSend as *const ()) }
    }};
}

/// `(id) 方法`。
///
/// # Safety
///
/// `obj` 必须存活且响应 `sel`，`sel` 必须返回 `id`。
pub(crate) unsafe fn send_id(obj: ObjcId, sel: Sel) -> ObjcId {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> ObjcId)(obj, sel)
}

/// `(void) 方法`。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_unit(obj: ObjcId, sel: Sel) {
    send!(unsafe extern "C" fn(ObjcId, Sel))(obj, sel)
}

/// `(void) 方法(id)`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_unit_id(obj: ObjcId, sel: Sel, a: ObjcId) {
    send!(unsafe extern "C" fn(ObjcId, Sel, ObjcId))(obj, sel, a)
}

/// `(id) 方法(id)`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_id_id(obj: ObjcId, sel: Sel, a: ObjcId) -> ObjcId {
    send!(unsafe extern "C" fn(ObjcId, Sel, ObjcId) -> ObjcId)(obj, sel, a)
}

/// `(void) 方法(BOOL)`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_unit_bool(obj: ObjcId, sel: Sel, a: i8) {
    send!(unsafe extern "C" fn(ObjcId, Sel, i8))(obj, sel, a)
}

/// `(void) 方法(NSUInteger)`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_unit_u64(obj: ObjcId, sel: Sel, a: u64) {
    send!(unsafe extern "C" fn(ObjcId, Sel, u64))(obj, sel, a)
}

/// `(void) 方法(double)`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_unit_f64(obj: ObjcId, sel: Sel, a: f64) {
    send!(unsafe extern "C" fn(ObjcId, Sel, f64))(obj, sel, a)
}

/// `(id) 方法(NSRect)`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_id_rect(obj: ObjcId, sel: Sel, r: NSRect) -> ObjcId {
    send!(unsafe extern "C" fn(ObjcId, Sel, NSRect) -> ObjcId)(obj, sel, r)
}

/// `(id) 方法(NSUInteger)`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_id_u64(obj: ObjcId, sel: Sel, a: u64) -> ObjcId {
    send!(unsafe extern "C" fn(ObjcId, Sel, u64) -> ObjcId)(obj, sel, a)
}

/// `(NSUInteger) 方法`。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_u64(obj: ObjcId, sel: Sel) -> u64 {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> u64)(obj, sel)
}

/// `(NSInteger) 方法`。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_i64(obj: ObjcId, sel: Sel) -> i64 {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> i64)(obj, sel)
}

/// `(u16) 方法`（`keyCode`）。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_u16(obj: ObjcId, sel: Sel) -> u16 {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> u16)(obj, sel)
}

/// `(double) 方法`。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_f64(obj: ObjcId, sel: Sel) -> f64 {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> f64)(obj, sel)
}

/// `(BOOL) 方法`。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_bool(obj: ObjcId, sel: Sel) -> i8 {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> i8)(obj, sel)
}

/// `(BOOL) 方法(SEL)`（`respondsToSelector:`，用来避开旧系统缺选择器）。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_bool_sel(obj: ObjcId, sel: Sel, arg: Sel) -> i8 {
    send!(unsafe extern "C" fn(ObjcId, Sel, Sel) -> i8)(obj, sel, arg)
}

/// `(void) 方法(NSSize)`（`setDrawableSize:`，`CGSize` 与 `NSSize` 同构）。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_unit_size(obj: ObjcId, sel: Sel, s: NSSize) {
    send!(unsafe extern "C" fn(ObjcId, Sel, NSSize))(obj, sel, s)
}

/// `(NSRect) 方法`。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_rect(obj: ObjcId, sel: Sel) -> NSRect {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> NSRect)(obj, sel)
}

/// `(id) 方法(const char *)`（`stringWithUTF8String:`）。
///
/// # Safety
///
/// 指针必须在调用期间有效且 NUL 结尾。
pub(crate) unsafe fn send_id_cstr(obj: ObjcId, sel: Sel, text: *const c_char) -> ObjcId {
    send!(unsafe extern "C" fn(ObjcId, Sel, *const c_char) -> ObjcId)(obj, sel, text)
}

/// `(NSRect) 方法(NSRect)`（`convertRectToBacking:` 等）。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_rect_rect(obj: ObjcId, sel: Sel, r: NSRect) -> NSRect {
    send!(unsafe extern "C" fn(ObjcId, Sel, NSRect) -> NSRect)(obj, sel, r)
}

/// `(void) 方法(id, SEL, id, id)`：`addObserver:selector:name:object:`。
///
/// # Safety
///
/// 参数类型必须与选择器一致；`selector` 参数是 SEL。
pub(crate) unsafe fn send_add_observer(
    obj: ObjcId,
    sel: Sel,
    observer: ObjcId,
    method: Sel,
    name: ObjcId,
    object: ObjcId,
) {
    send!(unsafe extern "C" fn(ObjcId, Sel, ObjcId, Sel, ObjcId, ObjcId))(
        obj, sel, observer, method, name, object,
    )
}

/// `(NSPoint) 方法`（`locationInWindow`）。
///
/// # Safety
///
/// 同 [`send_id`]。
pub(crate) unsafe fn send_point(obj: ObjcId, sel: Sel) -> NSPoint {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> NSPoint)(obj, sel)
}

/// `(NSPoint) 方法(NSPoint)`（`convertPoint:fromView:`）。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_point_point(obj: ObjcId, sel: Sel, p: NSPoint) -> NSPoint {
    send!(unsafe extern "C" fn(ObjcId, Sel, NSPoint) -> NSPoint)(obj, sel, p)
}

/// `(NSRect) 方法(NSRect, id)`（`convertRect:toView:`）。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_rect_rect_id(obj: ObjcId, sel: Sel, r: NSRect, view: ObjcId) -> NSRect {
    send!(unsafe extern "C" fn(ObjcId, Sel, NSRect, ObjcId) -> NSRect)(obj, sel, r, view)
}

/// [`str`] → `NSString`（内部转 UTF-8 C 字符串；含 NUL 的字符被丢掉）。
pub(crate) fn nsstring(text: &str) -> ObjcId {
    let mut bytes: Vec<u8> = text.bytes().filter(|b| *b != 0).collect();
    bytes.push(0);
    // SAFETY: 缓冲区在调用期间有效且 NUL 结尾；`stringWithUTF8String:` 返回自动释放对象。
    unsafe {
        send_id_cstr(
            class(c"NSString"),
            selector(c"stringWithUTF8String:"),
            bytes.as_ptr().cast(),
        )
    }
}

/// `NSString` → [`String`]；空指针给空串。
pub(crate) fn nsstring_to_rust(text: ObjcId) -> String {
    if text.is_null() {
        return String::new();
    }
    /// `(const char *) 方法`：`UTF8String`。
    unsafe fn utf8_string(obj: ObjcId, sel: Sel) -> *const c_char {
        send!(unsafe extern "C" fn(ObjcId, Sel) -> *const c_char)(obj, sel)
    }
    // SAFETY: `UTF8String` 返回对象内部缓冲，在对象存活期间有效；这里立刻拷成 Rust 字符串。
    unsafe {
        let raw = utf8_string(text, selector(c"UTF8String"));
        if raw.is_null() {
            String::new()
        } else {
            core::ffi::CStr::from_ptr(raw)
                .to_string_lossy()
                .into_owned()
        }
    }
}

/// 协议名前是否存在已注册的 `Protocol *`。
pub(crate) fn protocol_named(name: &core::ffi::CStr) -> ObjcId {
    // SAFETY: name 是静态 C 字符串。
    unsafe { objc_getProtocol(name.as_ptr()) }
}

/// `(NSEdgeInsets) 方法`（`safeAreaInsets`，macOS 12+）。
///
/// # Safety
///
/// 调用前必须先用 `respondsToSelector:` 确认系统支持。
pub(crate) unsafe fn send_edge_insets(obj: ObjcId, sel: Sel) -> NSEdgeInsets {
    send!(unsafe extern "C" fn(ObjcId, Sel) -> NSEdgeInsets)(obj, sel)
}

/// `(id) 方法(NSRect, NSUInteger, NSUInteger, BOOL)`：`initWithContentRect:styleMask:backing:defer:`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_window_init(
    obj: ObjcId,
    sel: Sel,
    rect: NSRect,
    style: u64,
    backing: u64,
    defer: i8,
) -> ObjcId {
    send!(unsafe extern "C" fn(ObjcId, Sel, NSRect, u64, u64, i8) -> ObjcId)(
        obj, sel, rect, style, backing, defer,
    )
}

/// `(id) 方法(NSUInteger, id, id, BOOL)`：`nextEventMatchingMask:untilDate:inMode:dequeue:`。
///
/// # Safety
///
/// 参数类型必须与选择器一致。
pub(crate) unsafe fn send_next_event(
    obj: ObjcId,
    sel: Sel,
    mask: u64,
    date: ObjcId,
    mode: ObjcId,
    dequeue: i8,
) -> ObjcId {
    send!(unsafe extern "C" fn(ObjcId, Sel, u64, ObjcId, ObjcId, i8) -> ObjcId)(
        obj, sel, mask, date, mode, dequeue,
    )
}

/// 注册一个新类（继承 `super_name`），返回类对象；`None` 表示同名类已存在或分配失败。
///
/// # Safety
///
/// 调用方必须随后用 [`register_class`] 完成注册，且在两步之间不改类结构以外的东西。
pub(crate) unsafe fn allocate_class(
    super_name: &core::ffi::CStr,
    name: &core::ffi::CStr,
) -> Option<Class> {
    let superclass = class(super_name);
    if superclass.is_null() {
        return None;
    }
    let pair = objc_allocateClassPair(superclass, name.as_ptr(), 0);
    (!pair.is_null()).then_some(pair)
}

/// 注册类，使其可被实例化。
///
/// # Safety
///
/// `class` 必须来自 [`allocate_class`] 且尚未注册。
pub(crate) unsafe fn register_class(class: Class) {
    objc_registerClassPair(class);
}

/// 给类加方法。
///
/// # Safety
///
/// `imp` 的签名必须与 `types` 描述一致。
pub(crate) unsafe fn add_method(class: Class, sel: Sel, imp: Imp, types: &core::ffi::CStr) -> bool {
    class_addMethod(class, sel, imp, types.as_ptr()) != 0
}

/// 给类声明协议（例如 `NSTextInputClient`）。
///
/// # Safety
///
/// `proto_name` 必须是系统已注册的协议名。
pub(crate) unsafe fn add_protocol(class: Class, proto_name: &core::ffi::CStr) -> bool {
    let protocol = objc_getProtocol(proto_name.as_ptr());
    !protocol.is_null() && class_addProtocol(class, protocol) != 0
}

/// 取默认 run loop 模式对象。
pub(crate) fn default_run_loop_mode() -> ObjcId {
    // SAFETY: 只读静态量。
    unsafe { NSDefaultRunLoopMode }
}

/// 取「窗口即将关闭」通知名。
pub(crate) fn window_will_close_notification() -> ObjcId {
    // SAFETY: 只读静态量。
    unsafe { NSWindowWillCloseNotification }
}

/// 建 `CVDisplayLink` 并起跑。
///
/// # Safety
///
/// `callback` 必须在本对象存活期间有效，且只碰静态数据。
pub(crate) unsafe fn display_link_start(callback: CVDisplayLinkOutputCallback) -> *mut c_void {
    let mut link: *mut c_void = core::ptr::null_mut();
    if CVDisplayLinkCreateWithActiveCGDisplays(&mut link) != 0 || link.is_null() {
        return core::ptr::null_mut();
    }
    if CVDisplayLinkSetOutputCallback(link, callback, core::ptr::null_mut()) != 0 {
        CVDisplayLinkRelease(link);
        return core::ptr::null_mut();
    }
    if CVDisplayLinkStart(link) != 0 {
        CVDisplayLinkRelease(link);
        return core::ptr::null_mut();
    }
    link
}

/// 停掉并释放 `CVDisplayLink`（空指针忽略）。
///
/// # Safety
///
/// `link` 必须来自 [`display_link_start`] 且未释放过。
pub(crate) unsafe fn display_link_stop(link: *mut c_void) {
    if link.is_null() {
        return;
    }
    CVDisplayLinkStop(link);
    CVDisplayLinkRelease(link);
}

/// 显示器标称刷新周期（秒）；取不到返回 `0`。
///
/// # Safety
///
/// `link` 必须来自 [`display_link_start`]。
pub(crate) unsafe fn display_link_period(link: *mut c_void) -> f64 {
    if link.is_null() {
        return 0.0;
    }
    let time = CVDisplayLinkGetNominalOutputVideoRefreshPeriod(link);
    if time.time_scale <= 0 || time.time_value <= 0 {
        0.0
    } else {
        time.time_value as f64 / f64::from(time.time_scale)
    }
}
