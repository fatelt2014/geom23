//! Windows 输入法后端：IMM32（`ImmGetContext` / `ImmSetCandidateWindow` / `WM_IME_*`）。
//!
//! 只交付「组词 / 上屏 / 结束」三态与候选窗锚点（§2 `ime`）；候选窗本身由系统输入法绘制，
//! 这里只把它的位置钉在客户端坐标上，并跟随 DPI 换算成物理像素。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Point2D;
use geom23_contracts::ime::ImeEvent;

use crate::backend::ImeBackend;

use super::win32::{self, CANDIDATEFORM, COMPOSITIONFORM, HIMC, HWND, POINT, RECT};
use super::{lock, WinState};

/// Windows 输入法后端句柄。
#[derive(Clone)]
pub struct WindowsIme {
    /// 与宿主共享的窗口状态。
    pub(crate) state: Arc<Mutex<WinState>>,
}

impl ImeBackend for WindowsIme {
    fn poll_event(&mut self) -> Option<ImeEvent> {
        lock(&self.state).ime_events.pop_front()
    }

    /// 锚点逻辑单位、Y 向下；写入窗口状态并立刻推给 IMM32。
    fn set_anchor(&mut self, p: Point2D) {
        let mut state = lock(&self.state);
        state.ime_anchor = p;
        let hwnd = state.hwnd();
        drop(state);
        apply_candidate_anchor(hwnd, p);
    }
}

/// 把候选窗 / 组词窗钉到逻辑坐标 `p`（vp）。
pub(crate) fn apply_candidate_anchor(hwnd: HWND, p: Point2D) {
    if hwnd.is_null() {
        return;
    }
    let point = POINT {
        x: super::surface::vp_to_px(hwnd, p.x),
        y: super::surface::vp_to_px(hwnd, p.y),
    };
    // SAFETY: hwnd 有效；上下文在调用期间取用并成对释放。
    unsafe {
        let imc: HIMC = win32::ImmGetContext(hwnd);
        if imc.is_null() {
            return;
        }
        let candidate = CANDIDATEFORM {
            index: 0,
            style: win32::CFS_CANDIDATEPOS,
            current: point,
            area: RECT::default(),
        };
        win32::ImmSetCandidateWindow(imc, &candidate);
        let composition = COMPOSITIONFORM {
            style: win32::CFS_POINT,
            current: point,
            area: RECT::default(),
        };
        win32::ImmSetCompositionWindow(imc, &composition);
        win32::ImmReleaseContext(hwnd, imc);
    }
}

/// `WM_IME_STARTCOMPOSITION`：开始组词。
pub(crate) fn on_start(state: &mut WinState) {
    state.ime_events.push_back(ImeEvent::CompositionStart);
}

/// `WM_IME_ENDCOMPOSITION`：结束组词（可能无上屏）。
pub(crate) fn on_end(state: &mut WinState) {
    state.ime_events.push_back(ImeEvent::End);
}

/// `WM_IME_COMPOSITION`：按 `flags` 交付组词串或上屏串。
pub(crate) fn on_composition(hwnd: HWND, state: &mut WinState, flags: u32) {
    if flags & win32::GCS_RESULTSTR != 0 {
        let text = composition_string(hwnd, win32::GCS_RESULTSTR);
        if !text.is_empty() {
            state.ime_events.push_back(ImeEvent::Commit(text));
        }
        return;
    }
    if flags & win32::GCS_COMPSTR != 0 {
        let text = composition_string(hwnd, win32::GCS_COMPSTR);
        let cursor = composition_cursor_bytes(hwnd, &text);
        state
            .ime_events
            .push_back(ImeEvent::Update(text, cursor as u32));
    }
}

/// 读一段组词 / 上屏字符串。
fn composition_string(hwnd: HWND, index: u32) -> String {
    // SAFETY: 先问长度再按长度分配缓冲，两趟都只在有效 hwnd 上取上下文。
    unsafe {
        let imc = win32::ImmGetContext(hwnd);
        if imc.is_null() {
            return String::new();
        }
        let bytes = win32::ImmGetCompositionStringW(imc, index, core::ptr::null_mut(), 0);
        if bytes <= 0 {
            win32::ImmReleaseContext(hwnd, imc);
            return String::new();
        }
        let units = bytes as usize / size_of::<u16>();
        let mut buffer = vec![0u16; units];
        let written =
            win32::ImmGetCompositionStringW(imc, index, buffer.as_mut_ptr().cast(), bytes as u32);
        win32::ImmReleaseContext(hwnd, imc);
        if written <= 0 {
            return String::new();
        }
        buffer.truncate(written as usize / size_of::<u16>());
        win32::from_wide(&buffer)
    }
}

/// 组词光标（字符位置）换成字节偏移，契约 `ImeEvent::Update` 用字节偏移。
fn composition_cursor_bytes(hwnd: HWND, text: &str) -> usize {
    // SAFETY: 只查光标位置，传入空缓冲不写入；上下文成对释放。
    let cursor = unsafe {
        let imc = win32::ImmGetContext(hwnd);
        if imc.is_null() {
            return 0;
        }
        let value =
            win32::ImmGetCompositionStringW(imc, win32::GCS_CURSORPOS, core::ptr::null_mut(), 0);
        win32::ImmReleaseContext(hwnd, imc);
        value
    };
    if cursor <= 0 {
        return 0;
    }
    text.char_indices()
        .nth(cursor as usize)
        .map_or(text.len(), |(offset, _)| offset)
}
