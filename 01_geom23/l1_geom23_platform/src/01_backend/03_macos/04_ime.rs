//! macOS 输入法后端：`NSTextInputClient` 协议（组词 / 上屏 / 结束 + 候选窗位置）。
//!
//! 视图子类对系统声明遵守 `NSTextInputClient`，实现组词与上屏那几条方法；系统输入法
//! （拼音、五笔…）在 `keyDown:` 之前把组词送进来，本文件翻成 [`ImeEvent`]。
//!
//! 候选窗位置走 `firstRectForCharacterRange:actualRange:`：把 `ImeHost::set_candidate_anchor`
//! 给的锚点从 vp 换成屏幕坐标回给系统，候选窗就跟着编辑位置走（§2 `ime`）。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Point2D;
use geom23_contracts::ime::ImeEvent;

use crate::backend::ImeBackend;

use super::objc::{
    self, class, selector, send_id, send_rect, send_rect_rect_id, send_unit_id, Class, NSRange,
    NSRect, ObjcId, Sel,
};
use super::{lock, MacosState};

/// macOS 输入法后端句柄。
#[derive(Clone)]
pub struct MacosIme {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<MacosState>>,
}

impl ImeBackend for MacosIme {
    fn poll_event(&mut self) -> Option<ImeEvent> {
        lock(&self.state).ime_events.pop_front()
    }

    /// 锚点逻辑单位、Y 向下；只记录，候选窗位置在系统回调时现算。
    fn set_anchor(&mut self, p: Point2D) {
        let mut guard = lock(&self.state);
        guard.anchor = p;
    }
}

/// `hasMarkedText`。
unsafe extern "C" fn has_marked_text(this: ObjcId, _cmd: Sel) -> i8 {
    let Some(state) = super::lookup(this) else {
        return 0;
    };
    let guard = lock(&state);
    i8::from(guard.marked_range.location != u64::MAX)
}

/// `markedRange`。
unsafe extern "C" fn marked_range(this: ObjcId, _cmd: Sel) -> NSRange {
    let Some(state) = super::lookup(this) else {
        return NSRange::NOT_FOUND;
    };
    let range = lock(&state).marked_range;
    range
}

/// `selectedRange`。
unsafe extern "C" fn selected_range(this: ObjcId, _cmd: Sel) -> NSRange {
    let Some(state) = super::lookup(this) else {
        return NSRange::NOT_FOUND;
    };
    let range = lock(&state).selected_range;
    range
}

/// `setMarkedText:selectedRange:replacementRange:`：组词内容与光标。
unsafe extern "C" fn set_marked_text(
    this: ObjcId,
    _cmd: Sel,
    text: ObjcId,
    selected: NSRange,
    _replacement: NSRange,
) {
    let Some(state) = super::lookup(this) else {
        return;
    };
    let content = objc::nsstring_to_rust(text);
    let units = content.encode_utf16().count() as u64;
    let mut guard = lock(&state);
    if guard.marked_range.location == u64::MAX {
        guard.ime_events.push_back(ImeEvent::CompositionStart);
    }
    guard.marked_range = NSRange {
        location: 0,
        length: units,
    };
    guard.selected_range = selected;
    // 契约要字节偏移；系统给的是 UTF-16 单元偏移，这里按 UTF-16 → 字节换算。
    let cursor_bytes = utf16_to_bytes(&content, selected.location.min(units));
    guard
        .ime_events
        .push_back(ImeEvent::Update(content, cursor_bytes));
}

/// `unmarkText`：结束组词。
unsafe extern "C" fn unmark_text(this: ObjcId, _cmd: Sel) {
    let Some(state) = super::lookup(this) else {
        return;
    };
    let mut guard = lock(&state);
    guard.marked_range = NSRange::NOT_FOUND;
    guard.selected_range = NSRange::NOT_FOUND;
    guard.ime_events.push_back(ImeEvent::End);
}

/// `insertText:replacementRange:`：上屏。
unsafe extern "C" fn insert_text(this: ObjcId, _cmd: Sel, text: ObjcId, _replacement: NSRange) {
    commit(this, text);
}

/// 旧版 `insertText:`：上屏（无 replacementRange）。
unsafe extern "C" fn insert_text_legacy(this: ObjcId, _cmd: Sel, text: ObjcId) {
    commit(this, text);
}

/// 上屏公共处理。
fn commit(this: ObjcId, text: ObjcId) {
    let Some(state) = super::lookup(this) else {
        return;
    };
    let content = objc::nsstring_to_rust(text);
    let mut guard = lock(&state);
    let was_composing = guard.marked_range.location != u64::MAX;
    guard.marked_range = NSRange::NOT_FOUND;
    guard.selected_range = NSRange::NOT_FOUND;
    guard.ime_events.push_back(ImeEvent::Commit(content));
    if was_composing {
        guard.ime_events.push_back(ImeEvent::End);
    }
}

/// `validAttributesForMarkedText`：空数组即可。
unsafe extern "C" fn valid_attributes(_this: ObjcId, _cmd: Sel) -> ObjcId {
    send_id(class(c"NSArray"), selector(c"array"))
}

/// `attributedSubstringForProposedRange:actualRange:`：不提供历史文本。
unsafe extern "C" fn attributed_substring(
    _this: ObjcId,
    _cmd: Sel,
    _range: NSRange,
    actual: *mut NSRange,
) -> ObjcId {
    if !actual.is_null() {
        *actual = NSRange::NOT_FOUND;
    }
    core::ptr::null_mut()
}

/// `firstRectForCharacterRange:actualRange:`：候选窗该出现的位置（屏幕坐标）。
unsafe extern "C" fn first_rect(
    this: ObjcId,
    _cmd: Sel,
    _range: NSRange,
    actual: *mut NSRange,
) -> NSRect {
    if !actual.is_null() {
        *actual = NSRange::NOT_FOUND;
    }
    let Some(state) = super::lookup(this) else {
        return NSRect::default();
    };
    let (anchor, density) = {
        let guard = lock(&state);
        (guard.anchor, guard.density)
    };
    // vp → 视图点：除以密度；再换算成屏幕坐标（Cocoa 屏幕原点左下，需翻 Y）。
    let scale = f64::from(if density > 0.0 { density } else { 1.0 });
    let bounds = send_rect(this, selector(c"bounds"));
    let height_pt = bounds.size.height;
    let point = geom23_contracts::base::Point2D {
        x: anchor.x / scale,
        y: anchor.y / scale,
    };
    let local = NSRect {
        origin: objc::NSPoint {
            x: point.x,
            y: height_pt - point.y,
        },
        size: objc::NSSize {
            width: 1.0,
            height: height_pt,
        },
    };
    // 视图坐标 → 窗口坐标 → 屏幕坐标。
    let in_window = send_rect_rect_id(
        this,
        selector(c"convertRect:toView:"),
        local,
        core::ptr::null_mut(),
    );
    let window = send_id(this, selector(c"window"));
    if window.is_null() {
        return in_window;
    }
    send_rect_rect_id(
        window,
        selector(c"convertRectToScreen:"),
        in_window,
        core::ptr::null_mut(),
    )
}

/// `characterIndexForPoint:`：不参与点击定位。
unsafe extern "C" fn character_index(_this: ObjcId, _cmd: Sel, _point: objc::NSPoint) -> u64 {
    u64::MAX
}

/// `doCommandBySelector:`：不接管编辑命令。
unsafe extern "C" fn do_command(_this: ObjcId, _cmd: Sel, _command: Sel) {}

/// UTF-16 单元偏移 → UTF-8 字节偏移。
fn utf16_to_bytes(text: &str, units: u64) -> u32 {
    let mut seen = 0u64;
    for (bytes, ch) in text.char_indices() {
        if seen >= units {
            return bytes as u32;
        }
        seen += ch.len_utf16() as u64;
    }
    text.len() as u32
}

/// 给视图子类挂上 `NSTextInputClient` 的方法与协议声明。
///
/// # Safety
///
/// `cls` 必须是尚未注册的、继承 `NSView` 的类。
pub(crate) unsafe fn register_view_methods(cls: Class) {
    let methods: [(&core::ffi::CStr, *const core::ffi::c_void, &core::ffi::CStr); 11] = [
        (
            c"hasMarkedText",
            has_marked_text as *const core::ffi::c_void,
            c"c@:",
        ),
        (
            c"markedRange",
            marked_range as *const core::ffi::c_void,
            c"{_NSRange=QQ}@:",
        ),
        (
            c"selectedRange",
            selected_range as *const core::ffi::c_void,
            c"{_NSRange=QQ}@:",
        ),
        (
            c"setMarkedText:selectedRange:replacementRange:",
            set_marked_text as *const core::ffi::c_void,
            c"v@:@{_NSRange=QQ}{_NSRange=QQ}",
        ),
        (
            c"unmarkText",
            unmark_text as *const core::ffi::c_void,
            c"v@:",
        ),
        (
            c"insertText:replacementRange:",
            insert_text as *const core::ffi::c_void,
            c"v@:@{_NSRange=QQ}",
        ),
        (
            c"insertText:",
            insert_text_legacy as *const core::ffi::c_void,
            c"v@:@",
        ),
        (
            c"validAttributesForMarkedText",
            valid_attributes as *const core::ffi::c_void,
            c"@@:",
        ),
        (
            c"attributedSubstringForProposedRange:actualRange:",
            attributed_substring as *const core::ffi::c_void,
            c"@@:{_NSRange=QQ}^{_NSRange=QQ}",
        ),
        (
            c"firstRectForCharacterRange:actualRange:",
            first_rect as *const core::ffi::c_void,
            c"{CGRect={CGPoint=dd}{CGSize=dd}}@:{_NSRange=QQ}^{_NSRange=QQ}",
        ),
        (
            c"characterIndexForPoint:",
            character_index as *const core::ffi::c_void,
            c"Q@:{CGPoint=dd}",
        ),
    ];
    for (name, imp, types) in methods {
        objc::add_method(cls, selector(name), imp, types);
    }
    objc::add_method(
        cls,
        selector(c"doCommandBySelector:"),
        do_command as *const core::ffi::c_void,
        c"v@::",
    );
    objc::add_protocol(cls, c"NSTextInputClient");
}

/// 让系统输入法把组词送进视图：激活输入上下文。
pub(crate) fn activate_input_context(view: ObjcId) {
    if view.is_null() {
        return;
    }
    // SAFETY: view 活着；`inputContext` 在 macOS 10.6+ 一定有。
    unsafe {
        let context = send_id(view, selector(c"inputContext"));
        if !context.is_null() {
            send_unit_id(context, selector(c"activate"), core::ptr::null_mut());
        }
    }
}

/// 当前组词串长度（UTF-16 单元，诊断用）。
pub(crate) fn marked_length(state: &MacosState) -> u64 {
    state.marked_range.length
}

/// `NSTextInputClient` 协议是否已注册（诊断用）。
pub(crate) fn protocol_present() -> bool {
    !objc::protocol_named(c"NSTextInputClient").is_null()
}

/// 是否正在组词。
pub(crate) fn composing(state: &MacosState) -> bool {
    state.marked_range.location != u64::MAX
}

/// 光标位置（UTF-16 单元）。
pub(crate) fn caret(state: &MacosState) -> u64 {
    state.selected_range.location
}

/// 让视图放弃第一响应者（切窗口时收尾组词）。
pub(crate) fn resign_first_responder(window: ObjcId) {
    if window.is_null() {
        return;
    }
    // SAFETY: window 活着。
    unsafe {
        send_unit_id(
            window,
            selector(c"makeFirstResponder:"),
            core::ptr::null_mut(),
        );
    }
}
