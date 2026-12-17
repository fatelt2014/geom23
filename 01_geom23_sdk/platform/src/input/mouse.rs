// USD 符合性待核：未过契约 §21 三闸
//! 是什么：鼠标状态：位置、帧间位移、滚轮增量。
//! 参数和返回：position()、delta()、wheel()、is_down(MouseButton)、was_clicked。
//! 一般用法：画布平移缩放读 delta 与 wheel；不要在案例里自己记上一帧坐标。
//! 用在案例：3D 案例 的视口拖拽与缩放

use crate::event::key::KeyState;
use crate::event::mouse::{MouseButton, MouseEvent};

use super::BitSet;

/// 拖拽阈值出厂值，等于 `SM_CXDRAG` / `SM_CYDRAG` 的默认 4 像素。
///
/// 只作兜底：真实值应由平台从系统设置读出来传给 [`MouseState::new`]。
pub const DEFAULT_DRAG_THRESHOLD: (f32, f32) = (4.0, 4.0);

/// 鼠标状态表。
#[derive(Clone, Copy, Debug)]
pub struct MouseState {
    threshold: (f32, f32),
    pos: (f32, f32),
    pos_known: bool,
    delta: (f32, f32),
    wheel: (f32, f32),
    wheel_in_lines: bool,
    buttons: BitSet<1>,
    pressed: BitSet<1>,
    released: BitSet<1>,
    click_count: u8,
    inside: bool,
    captured: bool,
    drag_origin: Option<(f32, f32)>,
    dragging: bool,
}

impl MouseState {
    /// `threshold` 是「按下后移动多少物理像素才算拖拽」，来自系统设置。
    pub const fn new(threshold: (f32, f32)) -> Self {
        Self {
            threshold,
            pos: (0.0, 0.0),
            pos_known: false,
            delta: (0.0, 0.0),
            wheel: (0.0, 0.0),
            wheel_in_lines: true,
            buttons: BitSet::new(),
            pressed: BitSet::new(),
            released: BitSet::new(),
            click_count: 0,
            inside: false,
            captured: false,
            drag_origin: None,
            dragging: false,
        }
    }

    /// 指针位置（物理像素，窗口内、左上原点）。
    pub fn position(&self) -> (f32, f32) {
        self.pos
    }

    /// 位置是否已经由系统给过。`false` 表示 `position()` 只是占位值。
    pub fn position_known(&self) -> bool {
        self.pos_known
    }

    /// 本帧累积的移动增量（物理像素）。
    pub fn delta(&self) -> (f32, f32) {
        self.delta
    }

    /// 本帧累积的滚轮量，单位看 [`MouseState::wheel_in_lines`]。
    pub fn wheel(&self) -> (f32, f32) {
        self.wheel
    }

    /// 滚轮单位：`true` = 行，`false` = 像素（精密触控板）。
    pub fn wheel_in_lines(&self) -> bool {
        self.wheel_in_lines
    }

    pub fn is_down(&self, button: MouseButton) -> bool {
        self.buttons.get(button.index())
    }

    pub fn was_pressed(&self, button: MouseButton) -> bool {
        self.pressed.get(button.index())
    }

    pub fn was_released(&self, button: MouseButton) -> bool {
        self.released.get(button.index())
    }

    /// 是否处于「超过阈值」的拖动。一旦为真，到松开前不会变回 `false`。
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// 相对按下点的位移，用于拖动位移（不是相机灵敏度）。
    pub fn drag_delta(&self) -> (f32, f32) {
        match self.drag_origin {
            Some((x, y)) => (self.pos.0 - x, self.pos.1 - y),
            None => (0.0, 0.0),
        }
    }

    /// 指针是否在客户区内（由 `Entered` / `Left` 维护）。
    pub fn is_inside(&self) -> bool {
        self.inside
    }

    /// 指针是否被捕获（拖动期间移出窗口也能收到移动事件）。
    pub fn is_captured(&self) -> bool {
        self.captured
    }

    /// 最近一次按下事件给出的点击计数（1 = 单击，2 = 双击）。
    pub fn click_count(&self) -> u8 {
        self.click_count
    }

    /// 由窗口层设置：`SetCapture` / `ReleaseCapture` 之后同步过来。
    ///
    /// 捕获被系统抢走（`WM_CAPTURECHANGED`）时，窗口层应调 `set_captured(false)`
    /// 并调 [`MouseState::cancel_drag`]，否则会「粘住」。
    pub fn set_captured(&mut self, captured: bool) {
        self.captured = captured;
        if !captured {
            self.cancel_drag();
        }
    }

    /// 放弃当前拖动（捕获丢失、窗口失焦）。
    pub fn cancel_drag(&mut self) {
        self.drag_origin = None;
        self.dragging = false;
    }

    /// 捕获被别人抢走时的处理：标记未捕获并放弃拖动。
    pub fn on_capture_lost(&mut self) {
        self.captured = false;
        self.cancel_drag();
    }

    /// 喂一个鼠标事件。
    pub fn on_event(&mut self, ev: &MouseEvent) {
        match *ev {
            // 这里追踪的是**像素空间**的指针状态（拖动起点、位移都是像素），
            // 所以读 `x_px`/`y_px`；pt 那套给 UI 命中用，本状态机不消费。
            MouseEvent::Moved {
                x_px,
                y_px,
                delta_x,
                delta_y,
                ..
            } => {
                self.set_position(x_px, y_px);
                self.delta.0 += delta_x;
                self.delta.1 += delta_y;
                self.update_drag();
            }
            MouseEvent::Button {
                button,
                state,
                x_px: x,
                y_px: y,
                click_count,
                ..
            } => {
                self.set_position(x, y);
                let index = button.index();
                match state {
                    KeyState::Pressed => {
                        if !self.buttons.get(index) {
                            self.pressed.set(index);
                            // 第一个按下确定拖动起点；多键齐按时沿用第一个。
                            if self.drag_origin.is_none() {
                                self.drag_origin = Some((x, y));
                                self.dragging = false;
                            }
                        }
                        self.buttons.set(index);
                        self.click_count = click_count;
                    }
                    KeyState::Released => {
                        if self.buttons.get(index) {
                            self.released.set(index);
                        }
                        self.buttons.clear_bit(index);
                        self.click_count = click_count;
                        // 松开结束拖动：点击与拖动的分界只看这一次按下到松开的位移。
                        self.cancel_drag();
                    }
                }
            }
            MouseEvent::Wheel { dx, dy, lines } => {
                self.wheel.0 += dx;
                self.wheel.1 += dy;
                // 像素优先：同一帧里出现精密增量，说明是触控板，按像素解读更准。
                if !lines {
                    self.wheel_in_lines = false;
                }
            }
            MouseEvent::Entered {
                x_px: x, y_px: y, ..
            } => {
                self.set_position(x, y);
                self.inside = true;
            }
            MouseEvent::Left {
                x_px: x, y_px: y, ..
            } => {
                self.set_position(x, y);
                self.inside = false;
            }
        }
    }

    /// 结束这一帧：清边沿与帧内累积量。`inside` / `captured` / `click_count` 保留。
    pub fn end_frame(&mut self) {
        self.pressed.clear_all();
        self.released.clear_all();
        self.delta = (0.0, 0.0);
        self.wheel = (0.0, 0.0);
        self.wheel_in_lines = true;
    }

    /// 焦点丢失：清空按下状态与拖动。位置与 `inside` 保留（下一次移动会刷新）。
    pub fn clear(&mut self) {
        self.buttons.clear_all();
        self.pressed.clear_all();
        self.released.clear_all();
        self.delta = (0.0, 0.0);
        self.wheel = (0.0, 0.0);
        self.wheel_in_lines = true;
        self.click_count = 0;
        self.cancel_drag();
    }

    fn set_position(&mut self, x: f32, y: f32) {
        self.pos = (x, y);
        self.pos_known = true;
    }

    fn update_drag(&mut self) {
        if self.dragging {
            return;
        }
        let Some((ox, oy)) = self.drag_origin else {
            return;
        };
        let dx = (self.pos.0 - ox).abs();
        let dy = (self.pos.1 - oy).abs();
        // 任一方向超过阈值即算拖动：用户斜着拖时不会被某一轴的抖动卡住。
        if dx > self.threshold.0 || dy > self.threshold.1 {
            self.dragging = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(x: f32, y: f32) -> MouseEvent {
        MouseEvent::moved(x, y, 1.0, 0.0)
    }

    fn button(state: KeyState, x: f32, y: f32) -> MouseEvent {
        MouseEvent::button(MouseButton::Left, state, x, y, 1)
    }

    #[test]
    fn drag_needs_to_cross_the_threshold_and_then_sticks() {
        let mut m = MouseState::new((4.0, 4.0));
        m.on_event(&button(KeyState::Pressed, 100.0, 100.0));
        assert!(!m.is_dragging());

        // 手抖 3 像素：还是点击。
        m.on_event(&moved(103.0, 100.0));
        assert!(!m.is_dragging());

        // 越过阈值：进入拖动。
        m.on_event(&moved(106.0, 100.0));
        assert!(m.is_dragging());
        assert_eq!(m.drag_delta(), (6.0, 0.0));

        // 拖回原点附近也不能变回点击。
        m.on_event(&moved(100.5, 100.0));
        assert!(m.is_dragging());

        m.on_event(&button(KeyState::Released, 100.5, 100.0));
        assert!(!m.is_dragging());
        assert_eq!(m.drag_delta(), (0.0, 0.0));
    }

    #[test]
    fn delta_and_wheel_accumulate_within_a_frame_then_reset() {
        let mut m = MouseState::new(DEFAULT_DRAG_THRESHOLD);
        m.on_event(&moved(10.0, 10.0));
        m.on_event(&moved(12.0, 10.0));
        assert_eq!(m.delta(), (2.0, 0.0));

        m.on_event(&MouseEvent::Wheel {
            dx: 0.0,
            dy: 120.0,
            lines: true,
        });
        m.on_event(&MouseEvent::Wheel {
            dx: 0.0,
            dy: 0.5,
            lines: false,
        });
        assert_eq!(m.wheel(), (0.0, 120.5));
        assert!(!m.wheel_in_lines(), "像素优先于行");

        m.end_frame();
        assert_eq!(m.delta(), (0.0, 0.0));
        assert_eq!(m.wheel(), (0.0, 0.0));
        assert!(m.wheel_in_lines(), "单位标记也要复原");
    }

    #[test]
    fn button_edges_are_visible_for_one_frame_only() {
        let mut m = MouseState::new(DEFAULT_DRAG_THRESHOLD);
        m.on_event(&button(KeyState::Pressed, 5.0, 5.0));
        assert!(m.is_down(MouseButton::Left));
        assert!(m.was_pressed(MouseButton::Left));

        m.end_frame();
        assert!(m.is_down(MouseButton::Left));
        assert!(!m.was_pressed(MouseButton::Left));

        m.on_event(&button(KeyState::Released, 5.0, 5.0));
        assert!(m.was_released(MouseButton::Left));
        assert!(!m.is_down(MouseButton::Left));
    }

    #[test]
    fn position_starts_unknown_then_becomes_known() {
        let mut m = MouseState::new(DEFAULT_DRAG_THRESHOLD);
        assert!(!m.position_known());
        m.on_event(&moved(42.0, 24.0));
        assert!(m.position_known());
        assert_eq!(m.position(), (42.0, 24.0));
    }

    #[test]
    fn inside_comes_from_enter_and_leave_not_from_coordinates() {
        let mut m = MouseState::new(DEFAULT_DRAG_THRESHOLD);
        m.on_event(&MouseEvent::entered(1.0, 1.0));
        assert!(m.is_inside());

        // 捕获期间坐标拖到窗口外，仍然算「在里面」——事件才是权威。
        m.on_event(&moved(-50.0, -50.0));
        assert!(m.is_inside());

        m.on_event(&MouseEvent::left(-60.0, -60.0));
        assert!(!m.is_inside());
    }

    #[test]
    fn losing_capture_cancels_the_drag() {
        let mut m = MouseState::new((4.0, 4.0));
        m.set_captured(true);
        m.on_event(&button(KeyState::Pressed, 0.0, 0.0));
        m.on_event(&moved(30.0, 0.0));
        assert!(m.is_dragging());

        // 别的窗口抢走捕获：必须重置，否则松开事件永远不来，拖动会「粘住」。
        m.set_captured(false);
        assert!(!m.is_captured());
        assert!(!m.is_dragging());
    }
}
