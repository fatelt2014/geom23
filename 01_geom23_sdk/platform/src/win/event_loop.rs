// USD 符合性待核：未过契约 §21 三闸
//! 是什么：把 Win32 消息翻成统一 Event。
//! 参数和返回：消息翻译函数与键盘状态查询辅助。
//! 一般用法：输入事件统一从这里产出，不要在窗口过程里写业务。
//! 用在案例：3D 案例 的键鼠输入

use crate::event::{
    Event, EventQueue, Key, KeyEvent, KeyLocation, KeyState, Modifiers, MouseButton, MouseEvent,
    PhysicalKey, TextEvent,
};
use crate::window::Extent2D;

use super::ffi;

/// 把一个 Win32 消息翻成事件，投进队列。
///
/// 翻译需要跨消息保留少量状态（上一次鼠标位置、是否已申请 `WM_MOUSELEAVE`、
/// 点击计数、待配对的 UTF-16 高位代理），因此是个结构体而不是纯函数。
#[derive(Clone, Debug)]
pub struct Translator {
    /// 当前窗口的 DPI，`0` 表示还不知道。
    dpi: u32,
    /// 上一次鼠标位置（客户区物理像素），用于算增量与 `Left` 的落点。
    last_mouse: Option<(f32, f32)>,
    /// 是否已申请 `WM_MOUSELEAVE`（一次有效）。
    tracking_leave: bool,
    /// 本次点击序列的计数：1 = 单击，2 = 双击。
    click_count: u8,
    /// 半个代理对：等下一个 `WM_CHAR` 来配对。
    pending_high_surrogate: Option<u16>,
}

impl Translator {
    pub const fn new() -> Self {
        Self {
            dpi: 0,
            last_mouse: None,
            tracking_leave: false,
            click_count: 0,
            pending_high_surrogate: None,
        }
    }

    /// 当前 DPI（`0` 表示还没有从系统读到）。
    pub fn dpi(&self) -> u32 {
        self.dpi
    }

    /// 窗口重建 / 重新聚焦时清掉跨消息状态。
    ///
    /// `last_mouse` 必须清：窗口被拖动后客户区坐标整体平移，沿用旧位置会得到
    /// 一个几百像素的假增量，表现为「一切回来相机猛地转一下」。
    pub fn reset(&mut self) {
        self.last_mouse = None;
        self.tracking_leave = false;
        self.click_count = 0;
        self.pending_high_surrogate = None;
    }

    /// 翻译一条消息。**不处理的返回 `false`**，调用方仍应把消息交给
    /// `DefWindowProcW`（例如 `WM_SIZE` 之后系统还要更新滚动条状态）。
    ///
    /// # Safety
    ///
    /// `hwnd` 必须是调用线程上有效的窗口句柄：本函数会用它做
    /// `TrackMouseEvent` / `SetWindowPos` 等系统调用。
    pub unsafe fn translate(
        &mut self,
        hwnd: ffi::HWND,
        msg: ffi::UINT,
        wparam: ffi::WPARAM,
        lparam: ffi::LPARAM,
        out: &mut EventQueue,
    ) -> bool {
        match msg {
            ffi::WM_KEYDOWN | ffi::WM_SYSKEYDOWN | ffi::WM_KEYUP | ffi::WM_SYSKEYUP => {
                let state = if msg == ffi::WM_KEYUP || msg == ffi::WM_SYSKEYUP {
                    KeyState::Released
                } else {
                    KeyState::Pressed
                };
                self.push_key(wparam, lparam, state, out);
                true
            }
            ffi::WM_CHAR | ffi::WM_UNICHAR => {
                if wparam != ffi::UNICODE_NOCHAR {
                    self.push_text(wparam as u32, out);
                }
                // WM_UNICHAR 的探测消息必须回 0（表示「不支持」由系统退回 WM_CHAR）。
                true
            }
            ffi::WM_MOUSEMOVE => {
                // SAFETY: 调用方保证 hwnd 有效。
                let (x, y) = unsafe { client_point(hwnd, lparam) };
                self.push_moved(hwnd, x, y, out);
                true
            }
            ffi::WM_MOUSELEAVE => {
                self.tracking_leave = false;
                let (x, y) = self.last_mouse.unwrap_or((0.0, 0.0));
                out.push(Event::Mouse(MouseEvent::left(x, y)));
                true
            }
            ffi::WM_LBUTTONDOWN
            | ffi::WM_RBUTTONDOWN
            | ffi::WM_MBUTTONDOWN
            | ffi::WM_XBUTTONDOWN
            | ffi::WM_LBUTTONDBLCLK
            | ffi::WM_RBUTTONDBLCLK
            | ffi::WM_MBUTTONDBLCLK => {
                let button = button_of(msg, wparam);
                // 双击消息自带「这是第 2 次」的语义；普通按下按 1 算。
                self.click_count = if is_double_click(msg) { 2 } else { 1 };
                // SDK-platform：SetCapture(hwnd: HWND) -> HWND｜来源 01_geom23_sdk/platform/src/win/ffi.rs
                //   按下即抓鼠标：抓住之后拖出客户区仍能收到 WM_MOUSEMOVE 与 WM_LBUTTONUP。
                //   不抓的后果是实打实的：松手落在窗口外，上层永远收不到 Released，拖拽态卡死。
                // SAFETY: `hwnd` 由调用方保证有效（见函数文档）；抓取失败返回 NULL，不影响后续事件。
                unsafe {
                    ffi::SetCapture(hwnd);
                }
                // SAFETY: 调用方保证 hwnd 有效。
                let (x, y) = unsafe { client_point(hwnd, lparam) };
                self.set_position(x, y);
                // 平台只给物理像素；pt 两字段由 `engine::runner` 按本帧 scale 覆盖。
                out.push(Event::Mouse(MouseEvent::button(
                    button,
                    KeyState::Pressed,
                    x,
                    y,
                    self.click_count,
                )));
                true
            }
            ffi::WM_LBUTTONUP | ffi::WM_RBUTTONUP | ffi::WM_MBUTTONUP | ffi::WM_XBUTTONUP => {
                let button = button_of(msg, wparam);
                // SAFETY: 调用方保证 hwnd 有效。
                let (x, y) = unsafe { client_point(hwnd, lparam) };
                self.set_position(x, y);
                // 松开事件沿用本次点击序列的计数：很多控件是在「松开」时才响应，
                // 这里给 1 的话双击就永远只剩单击。
                out.push(Event::Mouse(MouseEvent::button(
                    button,
                    KeyState::Released,
                    x,
                    y,
                    self.click_count.max(1),
                )));
                // SDK-platform：ReleaseCapture() -> BOOL｜来源 01_geom23_sdk/platform/src/win/ffi.rs
                //   只释放自己持有的抓取（先比 GetCapture，避免抢走别的窗口的抓取）。
                //   释放会同步触发 WM_CAPTURECHANGED，上层据此把按压态再复位一次，双保险。
                // SAFETY: 无指针参数；`hwnd` 由调用方保证有效。
                unsafe {
                    if ffi::GetCapture() == hwnd {
                        ffi::ReleaseCapture();
                    }
                }
                self.click_count = 0;
                true
            }
            ffi::WM_MOUSEWHEEL | ffi::WM_MOUSEHWHEEL => {
                // SAFETY: 调用方保证 hwnd 有效。
                let (x, y) = unsafe { screen_point(hwnd, lparam) };
                self.set_position(x, y);
                let delta = ffi::hi_word_signed(wparam) as f32 / 120.0;
                let (dx, dy) = if msg == ffi::WM_MOUSEHWHEEL {
                    (delta, 0.0)
                } else {
                    (0.0, delta)
                };
                out.push(Event::Mouse(MouseEvent::Wheel {
                    dx,
                    dy,
                    lines: true,
                }));
                true
            }
            ffi::WM_CAPTURECHANGED => {
                out.push(Event::PointerCaptureLost);
                true
            }
            ffi::WM_SETFOCUS => {
                out.push(Event::Focused(true));
                true
            }
            ffi::WM_KILLFOCUS => {
                // 失焦必须报，上层据此清空按住的键（系统不会重发它们）。
                self.last_mouse = None;
                out.push(Event::Focused(false));
                true
            }
            ffi::WM_SIZE => {
                // SAFETY: hwnd 由调用方保证有效（见函数文档）。
                let extent = unsafe { self.client_extent(hwnd) };
                out.push(Event::Resized(extent));
                // 交回系统：DefWindowProc 还要维护内部尺寸状态与滚动条。
                false
            }
            ffi::WM_DPICHANGED => {
                let new_dpi = (wparam & 0xFFFF) as u32;
                let scale = crate::dpi::scale_from_dpi(new_dpi);
                out.push(Event::ScaleFactorChanged(scale));
                self.dpi = new_dpi;
                // SAFETY: lparam 指向系统给的建议窗口矩形（RECT），只在本次消息内有效；
                // hwnd 由调用方保证有效。按建议矩形重排，避免窗口被系统裁剪。
                unsafe {
                    let rect = lparam as *const ffi::RECT;
                    if !rect.is_null() {
                        let r = *rect;
                        ffi::SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
                true
            }
            ffi::WM_CLOSE => {
                out.push(Event::Close);
                // 交回系统：DefWindowProc 负责 DestroyWindow → WM_DESTROY → 退出循环。
                false
            }
            _ => false,
        }
    }

    /// 客户区尺寸（物理像素）。
    ///
    /// # Safety
    ///
    /// `hwnd` 必须有效。
    pub unsafe fn client_extent(&self, hwnd: ffi::HWND) -> Extent2D {
        let mut rc = ffi::RECT::default();
        // SAFETY: rc 由本函数持有，hwnd 由调用方保证有效。
        let ok = unsafe { ffi::GetClientRect(hwnd, &mut rc) };
        if ok == 0 {
            return Extent2D::default();
        }
        Extent2D::new(
            (rc.right - rc.left).max(0) as u32,
            (rc.bottom - rc.top).max(0) as u32,
        )
    }

    fn set_position(&mut self, x: f32, y: f32) {
        self.last_mouse = Some((x, y));
    }

    fn push_moved(&mut self, hwnd: ffi::HWND, x: f32, y: f32, out: &mut EventQueue) {
        let (dx, dy) = match self.last_mouse {
            Some((px, py)) => (x - px, y - py),
            // 第一次移动没有参照点，增量给 0：给「当前位置」当增量会让相机第一帧飞出去。
            None => (0.0, 0.0),
        };
        self.last_mouse = Some((x, y));

        // 进入客户区的第一帧补一条 Entered，并申请一次性的 WM_MOUSELEAVE。
        // 申请失败就不发 Entered：否则每次移动都会重复发，把悬停状态刷成闪烁。
        if !self.tracking_leave {
            let mut track = ffi::TRACKMOUSEEVENT::new(hwnd, ffi::TME_LEAVE);
            // SAFETY: track 由本函数持有，hwnd 由调用方保证有效。
            if unsafe { ffi::TrackMouseEvent(&mut track) } != 0 {
                self.tracking_leave = true;
                out.push(Event::Mouse(MouseEvent::entered(x, y)));
            }
        }

        out.push(Event::Mouse(MouseEvent::moved(x, y, dx, dy)));
    }

    fn push_key(
        &mut self,
        wparam: ffi::WPARAM,
        lparam: ffi::LPARAM,
        state: KeyState,
        out: &mut EventQueue,
    ) {
        let vk = (wparam & 0xFF) as u32;
        let physical = physical_key(ffi::scan_code(lparam), ffi::is_extended(lparam));
        let mut event = KeyEvent::new(key_from_vk(vk), physical, state, self.modifiers());
        event.repeat = ffi::is_repeat(lparam);
        event.location = location_of(physical);
        out.push(Event::Key(event));
    }

    /// 当前修饰键状态。
    ///
    /// 用 `GetKeyState`（线程消息队列里的状态）而不是 `GetAsyncKeyState`：
    /// 我们要回答的是「处理这条消息时，系统认为按着什么」，异步状态会在
    /// 消息排队期间继续变化，导致「按下 Shift 的第一条消息里 SHIFT 还没生效」。
    fn modifiers(&self) -> Modifiers {
        let mut m = Modifiers::empty();
        // SAFETY: GetKeyState 无指针参数，任意线程可调。
        let is_down = |vk: i32| unsafe { ffi::GetKeyState(vk) } & ffi::KEY_DOWN_MASK != 0;
        // SAFETY: 同上。
        let is_toggled = |vk: i32| unsafe { ffi::GetKeyState(vk) } & ffi::KEY_TOGGLED_MASK != 0;

        if is_down(ffi::VK_SHIFT) {
            m = m.insert(Modifiers::SHIFT);
        }
        if is_down(ffi::VK_CONTROL) {
            m = m.insert(Modifiers::CTRL);
        }
        if is_down(ffi::VK_MENU) {
            m = m.insert(Modifiers::ALT);
        }
        if is_down(ffi::VK_LWIN) || is_down(ffi::VK_RWIN) {
            m = m.insert(Modifiers::SUPER);
        }
        if is_toggled(ffi::VK_CAPITAL) {
            m = m.insert(Modifiers::CAPS);
        }
        if is_toggled(ffi::VK_NUMLOCK) {
            m = m.insert(Modifiers::NUM);
        }
        m
    }

    /// 把 `WM_CHAR` 的码元拼成文本。
    fn push_text(&mut self, code: u32, out: &mut EventQueue) {
        let unit = code as u16;

        // 高位代理后面必须是低位代理才能拼成一个字符；`take` 无条件消耗，
        // 后半不是低位时那半个高位只能丢（无法还原），继续处理当前码元。
        if let Some(high) = self.pending_high_surrogate.take()
            && (0xDC00..=0xDFFF).contains(&unit)
        {
            let scalar = 0x1_0000 + (((high as u32) - 0xD800) << 10) + ((unit as u32) - 0xDC00);
            if let Some(ch) = char::from_u32(scalar) {
                out.push(Event::Text(TextEvent::new(ch.to_string())));
            }
            return;
        }

        match unit {
            0xD800..=0xDBFF => self.pending_high_surrogate = Some(unit),
            // 孤立的低位代理：没有对应的高位，只能丢。
            0xDC00..=0xDFFF => {}
            _ => {
                if let Some(ch) = char::from_u32(unit as u32) {
                    // 控制字符不是文本：Ctrl+字母 会送来 0x01..0x1A，Enter 是 0x0D。
                    if !ch.is_control() {
                        out.push(Event::Text(TextEvent::new(ch.to_string())));
                    }
                }
            }
        }
    }
}

impl Default for Translator {
    fn default() -> Self {
        Self::new()
    }
}

const SWP_NOZORDER: ffi::UINT = 0x0004;
const SWP_NOACTIVATE: ffi::UINT = 0x0010;

fn is_double_click(msg: ffi::UINT) -> bool {
    matches!(
        msg,
        ffi::WM_LBUTTONDBLCLK | ffi::WM_RBUTTONDBLCLK | ffi::WM_MBUTTONDBLCLK
    )
}

fn button_of(msg: ffi::UINT, wparam: ffi::WPARAM) -> MouseButton {
    match msg {
        ffi::WM_LBUTTONDOWN | ffi::WM_LBUTTONUP | ffi::WM_LBUTTONDBLCLK => MouseButton::Left,
        ffi::WM_RBUTTONDOWN | ffi::WM_RBUTTONUP | ffi::WM_RBUTTONDBLCLK => MouseButton::Right,
        ffi::WM_MBUTTONDOWN | ffi::WM_MBUTTONUP | ffi::WM_MBUTTONDBLCLK => MouseButton::Middle,
        ffi::WM_XBUTTONDOWN | ffi::WM_XBUTTONUP => match ffi::hi_word_unsigned(wparam) {
            1 => MouseButton::Back,
            2 => MouseButton::Forward,
            other => MouseButton::Other(other),
        },
        _ => MouseButton::Other(0),
    }
}

/// 客户区坐标（鼠标移动 / 按键消息的 `lParam` 就是客户区坐标）。
///
/// # Safety
///
/// `hwnd` 必须有效。
unsafe fn client_point(hwnd: ffi::HWND, lparam: ffi::LPARAM) -> (f32, f32) {
    let _ = hwnd;
    (
        ffi::lo_word_signed(lparam) as f32,
        ffi::lo_word_signed(lparam >> 16) as f32,
    )
}

/// 屏幕坐标 → 客户区坐标（滚轮消息的 `lParam` 是屏幕坐标）。
///
/// # Safety
///
/// `hwnd` 必须有效。
unsafe fn screen_point(hwnd: ffi::HWND, lparam: ffi::LPARAM) -> (f32, f32) {
    let mut point = ffi::POINT {
        x: ffi::lo_word_signed(lparam),
        y: ffi::lo_word_signed(lparam >> 16),
    };
    // SAFETY: point 由本函数持有；hwnd 由调用方保证有效。
    unsafe {
        ffi::ScreenToClient(hwnd, &mut point);
    }
    (point.x as f32, point.y as f32)
}

fn location_of(physical: PhysicalKey) -> KeyLocation {
    match physical {
        PhysicalKey::ShiftLeft
        | PhysicalKey::ControlLeft
        | PhysicalKey::AltLeft
        | PhysicalKey::SuperLeft => KeyLocation::Left,
        PhysicalKey::ShiftRight
        | PhysicalKey::ControlRight
        | PhysicalKey::AltRight
        | PhysicalKey::SuperRight => KeyLocation::Right,
        key if key.is_numpad() => KeyLocation::Numpad,
        _ => KeyLocation::Standard,
    }
}

/// 扫描码（set 1 的 make code）+ 扩展标记 → 物理位置。
///
/// 表按「键帽文字」写，语义是位置：法语键盘上 `0x10` 打出来的是 `A`，
/// 但它在这张表里永远是 `KeyQ`（QWERTY 的那个位置）。
fn physical_key(scan: u8, extended: bool) -> PhysicalKey {
    // 先处理「同一扫描码 + E0 前缀 = 另一个键」的那批。
    if extended {
        return match scan {
            0x1C => PhysicalKey::NumpadEnter,
            0x1D => PhysicalKey::ControlRight,
            0x35 => PhysicalKey::NumpadDivide,
            0x37 => PhysicalKey::PrintScreen,
            0x38 => PhysicalKey::AltRight,
            0x45 => PhysicalKey::NumLock,
            0x46 => PhysicalKey::Pause,
            0x47 => PhysicalKey::Home,
            0x48 => PhysicalKey::ArrowUp,
            0x49 => PhysicalKey::PageUp,
            0x4B => PhysicalKey::ArrowLeft,
            0x4D => PhysicalKey::ArrowRight,
            0x4F => PhysicalKey::End,
            0x50 => PhysicalKey::ArrowDown,
            0x51 => PhysicalKey::PageDown,
            0x52 => PhysicalKey::Insert,
            0x53 => PhysicalKey::Delete,
            0x5B => PhysicalKey::SuperLeft,
            0x5C => PhysicalKey::SuperRight,
            0x5D => PhysicalKey::ContextMenu,
            0x19 => PhysicalKey::MediaTrackNext,
            0x20 => PhysicalKey::VolumeMute,
            0x21 => PhysicalKey::MediaPlayPause,
            0x22 => PhysicalKey::MediaStop,
            0x24 => PhysicalKey::MediaTrackPrevious,
            0x2E => PhysicalKey::VolumeDown,
            0x30 => PhysicalKey::VolumeUp,
            _ => PhysicalKey::Unidentified,
        };
    }

    match scan {
        0x01 => PhysicalKey::Escape,
        0x02 => PhysicalKey::Digit1,
        0x03 => PhysicalKey::Digit2,
        0x04 => PhysicalKey::Digit3,
        0x05 => PhysicalKey::Digit4,
        0x06 => PhysicalKey::Digit5,
        0x07 => PhysicalKey::Digit6,
        0x08 => PhysicalKey::Digit7,
        0x09 => PhysicalKey::Digit8,
        0x0A => PhysicalKey::Digit9,
        0x0B => PhysicalKey::Digit0,
        0x0C => PhysicalKey::Minus,
        0x0D => PhysicalKey::Equal,
        0x0E => PhysicalKey::Backspace,
        0x0F => PhysicalKey::Tab,
        0x10 => PhysicalKey::KeyQ,
        0x11 => PhysicalKey::KeyW,
        0x12 => PhysicalKey::KeyE,
        0x13 => PhysicalKey::KeyR,
        0x14 => PhysicalKey::KeyT,
        0x15 => PhysicalKey::KeyY,
        0x16 => PhysicalKey::KeyU,
        0x17 => PhysicalKey::KeyI,
        0x18 => PhysicalKey::KeyO,
        0x19 => PhysicalKey::KeyP,
        0x1A => PhysicalKey::BracketLeft,
        0x1B => PhysicalKey::BracketRight,
        0x1C => PhysicalKey::Enter,
        0x1D => PhysicalKey::ControlLeft,
        0x1E => PhysicalKey::KeyA,
        0x1F => PhysicalKey::KeyS,
        0x20 => PhysicalKey::KeyD,
        0x21 => PhysicalKey::KeyF,
        0x22 => PhysicalKey::KeyG,
        0x23 => PhysicalKey::KeyH,
        0x24 => PhysicalKey::KeyJ,
        0x25 => PhysicalKey::KeyK,
        0x26 => PhysicalKey::KeyL,
        0x27 => PhysicalKey::Semicolon,
        0x28 => PhysicalKey::Quote,
        0x29 => PhysicalKey::Backquote,
        0x2A => PhysicalKey::ShiftLeft,
        0x2B => PhysicalKey::Backslash,
        0x2C => PhysicalKey::KeyZ,
        0x2D => PhysicalKey::KeyX,
        0x2E => PhysicalKey::KeyC,
        0x2F => PhysicalKey::KeyV,
        0x30 => PhysicalKey::KeyB,
        0x31 => PhysicalKey::KeyN,
        0x32 => PhysicalKey::KeyM,
        0x33 => PhysicalKey::Comma,
        0x34 => PhysicalKey::Period,
        0x35 => PhysicalKey::Slash,
        0x36 => PhysicalKey::ShiftRight,
        0x37 => PhysicalKey::NumpadMultiply,
        0x38 => PhysicalKey::AltLeft,
        0x39 => PhysicalKey::Space,
        0x3A => PhysicalKey::CapsLock,
        0x3B => PhysicalKey::F1,
        0x3C => PhysicalKey::F2,
        0x3D => PhysicalKey::F3,
        0x3E => PhysicalKey::F4,
        0x3F => PhysicalKey::F5,
        0x40 => PhysicalKey::F6,
        0x41 => PhysicalKey::F7,
        0x42 => PhysicalKey::F8,
        0x43 => PhysicalKey::F9,
        0x44 => PhysicalKey::F10,
        0x45 => PhysicalKey::NumLock,
        0x46 => PhysicalKey::ScrollLock,
        0x47 => PhysicalKey::Numpad7,
        0x48 => PhysicalKey::Numpad8,
        0x49 => PhysicalKey::Numpad9,
        0x4A => PhysicalKey::NumpadSubtract,
        0x4B => PhysicalKey::Numpad4,
        0x4C => PhysicalKey::Numpad5,
        0x4D => PhysicalKey::Numpad6,
        0x4E => PhysicalKey::NumpadAdd,
        0x4F => PhysicalKey::Numpad1,
        0x50 => PhysicalKey::Numpad2,
        0x51 => PhysicalKey::Numpad3,
        0x52 => PhysicalKey::Numpad0,
        0x53 => PhysicalKey::NumpadDecimal,
        0x56 => PhysicalKey::IntlBackslash,
        0x57 => PhysicalKey::F11,
        0x58 => PhysicalKey::F12,
        0x59 => PhysicalKey::NumpadEqual,
        0x64 => PhysicalKey::F13,
        0x65 => PhysicalKey::F14,
        0x66 => PhysicalKey::F15,
        0x67 => PhysicalKey::F16,
        0x6C => PhysicalKey::F17,
        0x6D => PhysicalKey::F18,
        0x6E => PhysicalKey::F19,
        0x6F => PhysicalKey::F20,
        0x70 => PhysicalKey::F21,
        0x71 => PhysicalKey::F22,
        0x72 => PhysicalKey::F23,
        0x73 => PhysicalKey::F24,
        0x5B => PhysicalKey::SuperLeft,
        0x5C => PhysicalKey::SuperRight,
        0x5D => PhysicalKey::ContextMenu,
        0x90 => PhysicalKey::IntlRo,
        0x91 => PhysicalKey::IntlYen,
        _ => PhysicalKey::Unidentified,
    }
}

/// 虚拟键码 → 逻辑键。
///
/// 字母与数字的 `VK_*` 是**位置码**（`VK_A` 永远是 QWERTY 的 A 位置），
/// 而它在该布局下打出的字符恰好就是 `Key::as_char` 那一套，所以这里能直接对应。
/// 标点是 `VK_OEM_*`：位置固定、符号随布局变，因此非美式布局下 `Key` 会偏，
/// **要符号请用 `TextEvent`**。
fn key_from_vk(vk: u32) -> Key {
    match vk {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x10 => Key::Shift,
        0x11 => Key::Control,
        0x12 => Key::Alt,
        0x13 => Key::Pause,
        0x14 => Key::CapsLock,
        0x1B => Key::Escape,
        0x20 => Key::Space,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::ArrowLeft,
        0x26 => Key::ArrowUp,
        0x27 => Key::ArrowRight,
        0x28 => Key::ArrowDown,
        0x2C => Key::PrintScreen,
        0x2D => Key::Insert,
        0x2E => Key::Delete,
        0x30 => Key::Digit0,
        0x31 => Key::Digit1,
        0x32 => Key::Digit2,
        0x33 => Key::Digit3,
        0x34 => Key::Digit4,
        0x35 => Key::Digit5,
        0x36 => Key::Digit6,
        0x37 => Key::Digit7,
        0x38 => Key::Digit8,
        0x39 => Key::Digit9,
        0x41 => Key::KeyA,
        0x42 => Key::KeyB,
        0x43 => Key::KeyC,
        0x44 => Key::KeyD,
        0x45 => Key::KeyE,
        0x46 => Key::KeyF,
        0x47 => Key::KeyG,
        0x48 => Key::KeyH,
        0x49 => Key::KeyI,
        0x4A => Key::KeyJ,
        0x4B => Key::KeyK,
        0x4C => Key::KeyL,
        0x4D => Key::KeyM,
        0x4E => Key::KeyN,
        0x4F => Key::KeyO,
        0x50 => Key::KeyP,
        0x51 => Key::KeyQ,
        0x52 => Key::KeyR,
        0x53 => Key::KeyS,
        0x54 => Key::KeyT,
        0x55 => Key::KeyU,
        0x56 => Key::KeyV,
        0x57 => Key::KeyW,
        0x58 => Key::KeyX,
        0x59 => Key::KeyY,
        0x5A => Key::KeyZ,
        0x5B | 0x5C => Key::Super,
        0x5D => Key::ContextMenu,
        0x60 => Key::Numpad0,
        0x61 => Key::Numpad1,
        0x62 => Key::Numpad2,
        0x63 => Key::Numpad3,
        0x64 => Key::Numpad4,
        0x65 => Key::Numpad5,
        0x66 => Key::Numpad6,
        0x67 => Key::Numpad7,
        0x68 => Key::Numpad8,
        0x69 => Key::Numpad9,
        0x6A => Key::NumpadMultiply,
        0x6B => Key::NumpadAdd,
        0x6D => Key::NumpadSubtract,
        0x6E => Key::NumpadDecimal,
        0x6F => Key::NumpadDivide,
        0x70..=0x87 => f_key((vk - 0x70 + 1) as u8),
        0x90 => Key::NumLock,
        0x91 => Key::ScrollLock,
        0xA6 => Key::MediaTrackPrevious,
        0xA7 => Key::MediaTrackNext,
        0xAD => Key::VolumeMute,
        0xAE => Key::VolumeDown,
        0xAF => Key::VolumeUp,
        0xB3 => Key::MediaPlayPause,
        0xB2 => Key::MediaStop,
        0xBA => Key::Semicolon,
        0xBB => Key::Equal,
        0xBC => Key::Comma,
        0xBD => Key::Minus,
        0xBE => Key::Period,
        0xBF => Key::Slash,
        0xC0 => Key::Backquote,
        0xDB => Key::BracketLeft,
        0xDC => Key::Backslash,
        0xDD => Key::BracketRight,
        0xDE => Key::Quote,
        0xE2 => Key::IntlBackslash,
        other => Key::Unknown(other),
    }
}

/// `F1..F24`，`n` 从 1 开始。超出范围给 `F24`（`VK_F24` 之后没有标准功能键）。
fn f_key(n: u8) -> Key {
    match n {
        1 => Key::F1,
        2 => Key::F2,
        3 => Key::F3,
        4 => Key::F4,
        5 => Key::F5,
        6 => Key::F6,
        7 => Key::F7,
        8 => Key::F8,
        9 => Key::F9,
        10 => Key::F10,
        11 => Key::F11,
        12 => Key::F12,
        13 => Key::F13,
        14 => Key::F14,
        15 => Key::F15,
        16 => Key::F16,
        17 => Key::F17,
        18 => Key::F18,
        19 => Key::F19,
        20 => Key::F20,
        21 => Key::F21,
        22 => Key::F22,
        23 => Key::F23,
        _ => Key::F24,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_codes_map_to_positions_not_characters() {
        // 0x1E 在 QWERTY 上是 A；法语布局下打出来是 Q，但位置始终是 A。
        assert_eq!(physical_key(0x1E, false), PhysicalKey::KeyA);
        assert_eq!(physical_key(0x10, false), PhysicalKey::KeyQ);
    }

    #[test]
    fn extended_prefix_splits_shared_scan_codes() {
        assert_eq!(physical_key(0x1C, false), PhysicalKey::Enter);
        assert_eq!(physical_key(0x1C, true), PhysicalKey::NumpadEnter);

        assert_eq!(physical_key(0x1D, false), PhysicalKey::ControlLeft);
        assert_eq!(physical_key(0x1D, true), PhysicalKey::ControlRight);

        assert_eq!(physical_key(0x48, false), PhysicalKey::Numpad8);
        assert_eq!(physical_key(0x48, true), PhysicalKey::ArrowUp);
    }

    #[test]
    fn unknown_scan_code_does_not_panic() {
        assert_eq!(physical_key(0xEE, false), PhysicalKey::Unidentified);
        assert_eq!(physical_key(0xEE, true), PhysicalKey::Unidentified);
    }

    #[test]
    fn vk_mapping_covers_letters_digits_and_function_row() {
        assert_eq!(key_from_vk(0x51), Key::KeyQ);
        assert_eq!(key_from_vk(0x30), Key::Digit0);
        assert_eq!(key_from_vk(0x70), Key::F1);
        assert_eq!(key_from_vk(0x87), Key::F24);
        assert_eq!(key_from_vk(0x10), Key::Shift);
    }

    #[test]
    fn unknown_vk_keeps_the_raw_code() {
        assert_eq!(key_from_vk(0xFE), Key::Unknown(0xFE));
    }

    #[test]
    fn location_distinguishes_sides_and_numpad() {
        assert_eq!(location_of(PhysicalKey::ShiftLeft), KeyLocation::Left);
        assert_eq!(location_of(PhysicalKey::ShiftRight), KeyLocation::Right);
        assert_eq!(location_of(PhysicalKey::Numpad5), KeyLocation::Numpad);
        assert_eq!(location_of(PhysicalKey::KeyA), KeyLocation::Standard);
    }

    #[test]
    fn surrogate_pair_becomes_one_event() {
        let mut tr = Translator::new();
        let mut q = EventQueue::new();
        // U+1F600 的 UTF-16 是 D83D DE00。
        tr.push_text(0xD83D, &mut q);
        assert!(q.is_empty(), "半个代理项不能单独投递");
        tr.push_text(0xDE00, &mut q);

        match q.as_slice() {
            [Event::Text(t)] => assert_eq!(t.as_str(), "😀"),
            other => panic!("期望一条文本事件，得到 {other:?}"),
        }
    }

    #[test]
    fn control_characters_are_not_text() {
        let mut tr = Translator::new();
        let mut q = EventQueue::new();
        tr.push_text(0x01, &mut q); // Ctrl+A
        tr.push_text(0x0D, &mut q); // Enter
        assert!(q.is_empty());

        tr.push_text(0x4E2D, &mut q);
        assert_eq!(q.len(), 1);
    }

    #[test]
    fn buttons_and_double_click_counts() {
        assert_eq!(button_of(ffi::WM_LBUTTONDOWN, 0), MouseButton::Left);
        assert_eq!(button_of(ffi::WM_XBUTTONUP, 2 << 16), MouseButton::Forward);
        assert!(is_double_click(ffi::WM_LBUTTONDBLCLK));
        assert!(!is_double_click(ffi::WM_LBUTTONDOWN));
    }

    #[test]
    fn signed_word_decoding_handles_negative_coordinates() {
        // 捕获期间指针可以跑到客户区外，坐标是负的，必须按有符号解。
        let lparam = ((0xFFFFu32 as u64) << 16) as ffi::LPARAM | 0xFFFE;
        assert_eq!(ffi::lo_word_signed(lparam), -2);
        assert_eq!(ffi::lo_word_signed(lparam >> 16), -1);
    }
}
