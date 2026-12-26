//! 鸿蒙输入法后端：组词 / 上屏 / 结束三态 + 候选窗锚点。
//!
//! 鸿蒙的输入法框架与候选窗属于 ArkUI 层（`@ohos.inputMethod` + `TextInput`），native 侧
//! 没有可用的 C ABI，所以这里的分工是（§2 `ime`、§6 输入法一行）：
//!
//! - **进**：napi 胶水把组词内容、上屏内容、结束事件喂给
//!   [`OhosHost::ime_update`](super::OhosHost::ime_update) 等接口，本文件只翻译成 [`ImeEvent`]；
//! - **出**：`ImeHost::set_candidate_anchor` 记下锚点，并交给胶水注册的回调
//!   （[`OhosHost::set_anchor_sink`](super::OhosHost::set_anchor_sink)），由它挪 `TextInput` 位置，
//!   候选框的位置就跟着输入框走。

use std::sync::{Arc, Mutex};

use geom23_contracts::base::Point2D;
use geom23_contracts::ime::ImeEvent;

use crate::backend::ImeBackend;

use super::{lock, OhosState};

/// 鸿蒙输入法后端句柄。
#[derive(Clone)]
pub struct OhosIme {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<OhosState>>,
}

impl ImeBackend for OhosIme {
    fn poll_event(&mut self) -> Option<ImeEvent> {
        lock(&self.state).ime_events.pop_front()
    }

    /// 锚点逻辑单位、Y 向下；记下来并交给胶水回调。
    fn set_anchor(&mut self, p: Point2D) {
        let mut guard = lock(&self.state);
        guard.anchor = p;
        if let Some(sink) = guard.anchor_sink.as_ref() {
            sink(p);
        }
    }
}

/// 开始组词。
pub(crate) fn on_start(state: &mut OhosState) {
    state.ime_events.push_back(ImeEvent::CompositionStart);
}

/// 组词内容更新；`cursor_bytes` 是光标在组词串里的字节偏移。
pub(crate) fn on_update(state: &mut OhosState, text: String, cursor_bytes: u32) {
    state
        .ime_events
        .push_back(ImeEvent::Update(text, cursor_bytes));
}

/// 上屏。
pub(crate) fn on_commit(state: &mut OhosState, text: String) {
    state.ime_events.push_back(ImeEvent::Commit(text));
}

/// 结束组词。
pub(crate) fn on_end(state: &mut OhosState) {
    state.ime_events.push_back(ImeEvent::End);
}
