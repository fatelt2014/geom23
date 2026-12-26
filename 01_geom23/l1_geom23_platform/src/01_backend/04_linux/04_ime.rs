//! Linux 输入法后端：XIM（`XIMPreeditCallbacks`）→ 组词 / 上屏 / 结束三态。
//!
//! 文档 §6 把 Linux 输入法写作 `IBus / FDO text-input`：那条路要 DBus（`org.freedesktop.portal.
//! InputMethod`）或第三方 crate。X11 自带的 XIM 协议就是 IBus / fcitx 的 X11 前端在用的那条，
//! 平台层走 XIM，候选窗位置用 `XNSpotLocation` 交给输入法（等价 Windows 的 `CANDIDATEFORM`）。
//! IBus 原生接口口径已写进协作看板。
//!
//! 组词文本通过 `XNPreeditDrawCallback` 增量送达：`chg_first` / `chg_length` 是字符下标，
//! 按「替换后再算光标字节偏移」更新 [`ImeEvent::Update`]（契约要字节偏移）。

use std::sync::{Arc, Mutex, OnceLock, Weak};

use geom23_contracts::base::Point2D;
use geom23_contracts::ime::ImeEvent;

use crate::backend::ImeBackend;

use super::x11::{
    self, Display, Window, XPointer, Xim, XimCallback, XimPreeditCaret, XimPreeditDraw, XimText,
};
use super::{lock, LinuxState};

/// Linux 输入法后端句柄：与宿主共享同一份窗口状态。
#[derive(Clone)]
pub struct LinuxIme {
    /// 与宿主共享的窗口状态。
    pub(crate) state: Arc<Mutex<LinuxState>>,
}

impl ImeBackend for LinuxIme {
    fn poll_event(&mut self) -> Option<ImeEvent> {
        lock(&self.state).ime_events.pop_front()
    }

    fn set_anchor(&mut self, p: Point2D) {
        let (ic, density) = {
            let mut guard = lock(&self.state);
            guard.anchor = p;
            (guard.ic(), guard.density)
        };
        apply_spot(ic, p, density);
    }
}

/// 当前输入上下文对应的宿主状态（XIM 回调只给 `client_data`，这里存弱引用反查）。
fn target() -> &'static Mutex<Option<Weak<Mutex<LinuxState>>>> {
    static TARGET: OnceLock<Mutex<Option<Weak<Mutex<LinuxState>>>>> = OnceLock::new();
    TARGET.get_or_init(|| Mutex::new(None))
}

/// 从回调里拿到宿主状态。
fn with_state<T>(body: impl FnOnce(&mut LinuxState) -> T) -> Option<T> {
    let weak = target()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()?;
    let state = weak.upgrade()?;
    let mut guard = lock(&state);
    Some(body(&mut guard))
}

/// 建输入法并挂四条组词回调 + 两条状态回调；失败返回空句柄。
///
/// # Safety
///
/// `display` 必须是已打开的显示；`window` 必须是本后端创建的窗口。
pub(crate) unsafe fn create(display: *mut Display, window: Window) -> (Xim, x11::Xic) {
    if display.is_null() {
        return (core::ptr::null_mut(), core::ptr::null_mut());
    }
    // SAFETY: 调用方保证 display 有效；本地化修饰是 XIM 的前置条件，失败不致命。
    unsafe {
        x11::XSetLocaleModifiers(core::ptr::null());
        let im = x11::XOpenIM(
            display,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
        if im.is_null() {
            return (im, core::ptr::null_mut());
        }
        let style = x11::XIM_PREEDIT_CALLBACKS | x11::XIM_STATUS_CALLBACKS;
        let mut filter: core::ffi::c_long = x11::KEY_PRESS_MASK | x11::KEY_RELEASE_MASK;
        let ic = x11::XCreateIC(
            im,
            x11::XN_INPUT_STYLE.as_ptr(),
            style,
            x11::XN_CLIENT_WINDOW.as_ptr(),
            window,
            x11::XN_FOCUS_WINDOW.as_ptr(),
            window,
            x11::XN_FILTER_EVENTS.as_ptr(),
            &mut filter as *mut core::ffi::c_long,
            core::ptr::null::<core::ffi::c_char>(),
        );
        if ic.is_null() {
            x11::XCloseIM(im);
            return (core::ptr::null_mut(), core::ptr::null_mut());
        }
        let callbacks: [(&core::ffi::CStr, x11::XimProc); 6] = [
            (x11::XN_PREEDIT_START_CALLBACK, Some(preedit_start)),
            (x11::XN_PREEDIT_DONE_CALLBACK, Some(preedit_done)),
            (x11::XN_PREEDIT_DRAW_CALLBACK, Some(preedit_draw)),
            (x11::XN_PREEDIT_CARET_CALLBACK, Some(preedit_caret)),
            (x11::XN_STATUS_START_CALLBACK, Some(status_start)),
            (x11::XN_STATUS_DONE_CALLBACK, Some(status_done)),
        ];
        for (name, proc_) in callbacks {
            let mut callback = XimCallback {
                callback: proc_,
                client_data: core::ptr::null_mut(),
            };
            x11::XSetICValues(
                ic,
                name.as_ptr(),
                &mut callback as *mut XimCallback,
                core::ptr::null::<core::ffi::c_char>(),
            );
        }
        (im, ic)
    }
}

/// 让输入上下文拿焦点。
pub(crate) fn focus(ic: x11::Xic) {
    if ic.is_null() {
        return;
    }
    // SAFETY: ic 有效。
    unsafe {
        x11::XSetICFocus(ic);
    }
}

/// 撤输入上下文焦点（切窗口 / 收尾组词）。
pub(crate) fn unfocus(ic: x11::Xic) {
    if ic.is_null() {
        return;
    }
    // SAFETY: ic 有效。
    unsafe {
        x11::XUnsetICFocus(ic);
    }
}

/// 候选窗位置：`XNSpotLocation`（像素，Y 向下，与契约锚点同向）。
pub(crate) fn apply_spot(ic: x11::Xic, anchor: Point2D, density: f32) {
    if ic.is_null() {
        return;
    }
    let mut spot = x11::XPoint {
        x: (anchor.x * f64::from(density)).round() as i16,
        y: (anchor.y * f64::from(density)).round() as i16,
    };
    // SAFETY: ic 有效；spot 是本地可写结构，调用期间一直存在。
    unsafe {
        x11::XSetICValues(
            ic,
            x11::XN_PREEDIT_ATTRIBUTES.as_ptr(),
            x11::XN_SPOT_LOCATION.as_ptr(),
            &mut spot as *mut x11::XPoint,
            core::ptr::null::<core::ffi::c_char>(),
            core::ptr::null::<core::ffi::c_char>(),
        );
    }
}

/// 记下宿主状态，供回调反查。
pub(crate) fn bind_state(state: &Arc<Mutex<LinuxState>>) {
    *target()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::downgrade(state));
}

/// 组词串里第 `caret` 个字符处的字节偏移（契约 `ImeEvent::Update` 要字节）。
fn cursor_bytes(text: &str, caret: usize) -> u32 {
    text.chars().take(caret).map(char::len_utf8).sum::<usize>() as u32
}

/// `XIMText` → Rust 字符串。
///
/// # Safety
///
/// `text` 必须指向 XIM 给出的有效 `XIMText`。
unsafe fn text_of(text: *const XimText) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: 调用方保证 text 有效。
    let struct_ = unsafe { &*text };
    if struct_.string.is_null() {
        return None;
    }
    let length = struct_.length as usize;
    if struct_.encoding_is_wchar != 0 {
        // SAFETY: 宽字符模式下 string 是 wchar_t*（Linux 上 4 字节）长度 length。
        let wide = unsafe { core::slice::from_raw_parts(struct_.string as *const u32, length) };
        Some(
            wide.iter()
                .filter_map(|code| char::from_u32(*code))
                .collect::<String>(),
        )
    } else {
        // SAFETY: 多字节模式下 string 是 char*，length 是字节数（UTF-8）。
        let bytes = unsafe { core::slice::from_raw_parts(struct_.string as *const u8, length) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// `preeditStartCallback`：`-1` 表示不限组词长度。
unsafe extern "C" fn preedit_start(
    _im: Xim,
    _client: XPointer,
    _call: XPointer,
) -> core::ffi::c_int {
    with_state(|state| {
        state.composing = true;
        state.preedit.clear();
        state.caret = 0;
        state.ime_events.push_back(ImeEvent::CompositionStart);
    });
    -1
}

/// `preeditDoneCallback`：组词结束。
unsafe extern "C" fn preedit_done(
    _im: Xim,
    _client: XPointer,
    _call: XPointer,
) -> core::ffi::c_int {
    with_state(|state| state.end_composition());
    0
}

/// `preeditDrawCallback`：增量更新组词串。
unsafe extern "C" fn preedit_draw(_im: Xim, _client: XPointer, call: XPointer) -> core::ffi::c_int {
    if call.is_null() {
        return 0;
    }
    // SAFETY: XIM 传进来的就是 XIMPreeditDrawCallbackStruct。
    let draw = unsafe { &*(call as *const XimPreeditDraw) };
    let insertion = unsafe { text_of(draw.text) };
    let first = draw.chg_first.max(0) as usize;
    let length = draw.chg_length.max(0) as usize;
    let caret = draw.caret.max(0) as usize;
    with_state(|state| {
        if !state.composing {
            state.composing = true;
            state.preedit.clear();
            state.ime_events.push_back(ImeEvent::CompositionStart);
        }
        let chars: Vec<char> = state.preedit.chars().collect();
        let head = first.min(chars.len());
        let tail = (head + length).min(chars.len());
        let mut updated = String::new();
        updated.extend(&chars[..head]);
        if let Some(text) = &insertion {
            updated.push_str(text);
        }
        updated.extend(&chars[tail..]);
        state.preedit = updated;
        state.caret = caret as u32;
        let bytes = cursor_bytes(&state.preedit, caret);
        state
            .ime_events
            .push_back(ImeEvent::Update(state.preedit.clone(), bytes));
    });
    0
}

/// `preeditCaretCallback`：光标在组词串里移动。
unsafe extern "C" fn preedit_caret(
    _im: Xim,
    _client: XPointer,
    call: XPointer,
) -> core::ffi::c_int {
    if call.is_null() {
        return 0;
    }
    // SAFETY: XIM 传进来的就是 XIMPreeditCaretCallbackStruct（同时也是出参）。
    let caret = unsafe { &mut *(call as *mut XimPreeditCaret) };
    let direction = caret.direction;
    let requested = caret.position;
    with_state(|state| {
        let chars = state.preedit.chars().count();
        let current = state.caret as usize;
        let next = match direction {
            x11::XIM_ABSOLUTE_POSITION => requested.max(0) as usize,
            x11::XIM_DONT_CHANGE => current,
            // XIMForwardChar = 0 / XIMBackwardChar = 1；其余方向按字符步长处理。
            0 => current.saturating_add(1),
            1 => current.saturating_sub(1),
            _ => current,
        }
        .min(chars);
        state.caret = next as u32;
        let bytes = cursor_bytes(&state.preedit, next);
        state
            .ime_events
            .push_back(ImeEvent::Update(state.preedit.clone(), bytes));
    });
    // 回写给输入法：它按这个位置画光标。
    0
}

/// `statusStartCallback`：XIM 状态行开始（本后端不画状态行）。
unsafe extern "C" fn status_start(
    _im: Xim,
    _client: XPointer,
    _call: XPointer,
) -> core::ffi::c_int {
    0
}

/// `statusDoneCallback`：XIM 状态行结束。
unsafe extern "C" fn status_done(_im: Xim, _client: XPointer, _call: XPointer) -> core::ffi::c_int {
    0
}
