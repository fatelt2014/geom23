//! 鸿蒙窗口后端：窗口状态、显示器、安全区。
//!
//! 暗色模式、缩放、全屏、安全区都只有一个真来源：ArkTS 的显示与窗口 API
//! （`@ohos.display` / `window.getWindowAvoidArea` / `configuration.colorMode`）。
//! 平台层不猜，按 §6「napi」那一列由胶水喂进
//! [`OhosHost::push_metrics`](super::OhosHost::push_metrics)，本文件只把它们端成契约的
//! [`WindowState`] / [`DisplayInfo`] / [`Insets`]。

use std::sync::{Arc, Mutex};

use geom23_contracts::window::{DisplayInfo, WindowState};

use crate::backend::WindowBackend;
use crate::normalize::Insets;

use super::{lock, OhosState};

/// 鸿蒙窗口后端句柄。
#[derive(Clone)]
pub struct OhosWindow {
    /// 与宿主共享的状态。
    pub(crate) state: Arc<Mutex<OhosState>>,
}

impl WindowBackend for OhosWindow {
    fn poll_state(&mut self) -> Option<WindowState> {
        lock(&self.state).pending_state.take()
    }

    fn poll_displays(&mut self) -> Option<Vec<DisplayInfo>> {
        lock(&self.state).pending_displays.take()
    }

    /// 安全区来自避让区（折叠屏展开、刘海、手势条），由胶水按 `getWindowAvoidArea` 填。
    fn safe_area(&self) -> Insets {
        lock(&self.state).safe_area
    }
}
