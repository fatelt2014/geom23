// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::05_input` —— **输入段**：全仓唯一的鼠标 / 键盘事件维护点。
//!
//! 是什么：把 `Frame::events()` 那串裸事件收成一份**可查询的帧状态**——指针在哪、哪个键这一帧按下、
//!   哪个键还按着、滚轮转了几行、这一帧有没有丢焦点。事件只在这里被 `match` 一次。
//! 参数和返回：[`Input::pump`] 吃一帧的事件切片；查询走 `cursor_pt` / `cursor_px` / `moved_pt` /
//!   `just_pressed` / `is_held` / `just_released` / `wheel_lines` / `key_pressed` / `key_held` / `text`。
//! 一般用法：
//! ```ignore
//! self.input.pump(frame.events());
//! if self.input.just_pressed(MouseButton::Left) { /* 按下判据 */ }
//! if let Some(pos) = self.input.moved_pt() { /* 拖动 */ }
//! ```
//! 用在案例：`example/demo_mini`（`shell.rs` 只问状态，不再 `match Event`）；`03_edit` / `02_post` 的壳同理。
//!
//! 边界（**这就是它存在的理由**）：
//! - **只回答「这一帧发生过什么」，不决定「谁该动」**：它不认识相机、把手、面板，也不做拾取。
//!   「按在把手上不转视角、按在空白处才转」这类优先级属于壳。
//! - **不做 DPI 换算**：`x_pt` / `x_px` 两套都由平台给，这里原样存两份。
//! - **不持有长命状态机**：除了「按住 / 悬停」这类必须跨帧记住的位，其余边沿每帧开头清零。
//!
//! 为什么必须只有一处：`demo_light` 的调试台、`demo_mini` 的壳、`03_edit` 的视口交互各自写过一遍
//! `match Event { Mouse(Moved) => … }`，于是「丢焦点要清按住」「指针离开要断拖」「滚轮行 vs 像素」
//! 三件事在每个案例里各修一次、各漏一次。事件是唯一的，维护它的代码也该是唯一的。

use geom23_platform::event::{Event, Key, KeyState, Modifiers, MouseButton, MouseEvent};

/// 鼠标按钮的状态位长度：五个标准键 + 最后一位共给 `Other`（与 `MouseButton::COUNT` 同源）。
const BUTTONS: usize = MouseButton::COUNT as usize;

/// 一次按下到抬起之间，位移超过这么多 pt 就算「拖」，不算「点」。
///
/// 为什么这是一个输入层的事：每个案例都要回答「这一下是点击还是拖动」，答案只取决于
/// **按下点与抬手点的距离**，与相机、把手、选中都无关。写在壳里就会一份一份地漂
/// （`03_edit` 直接认按下、`demo_mini` 认 3 pt，两边手感不同）。
pub const CLICK_SLOP_PT: f32 = 3.0;

/// 一帧的输入状态。跨帧只有「按住 / 悬停」这几件事活下来，其余边沿每帧清零。
#[derive(Clone, Debug)]
pub struct Input {
    /// 指针位置（排版点，界面用）。
    cursor_pt: (f32, f32),
    /// 指针位置（物理像素，拾取与视口用）。
    cursor_px: (f32, f32),
    /// 本帧最后一次移动到的位置；`None` = 这一帧指针没动。
    moved_pt: Option<(f32, f32)>,
    /// 正按着的按钮（跨帧）。
    held: [bool; BUTTONS],
    /// 本帧刚按下 / 刚抬起的按钮（边沿）。
    pressed: [bool; BUTTONS],
    released: [bool; BUTTONS],
    /// 正按着的键（跨帧）：`Focused(false)` 与 `PointerCaptureLost` 都要清它。
    keys_held: Vec<Key>,
    /// 本帧刚按下 / 刚抬起的键（边沿，忽略系统自动重复）。
    keys_pressed: Vec<Key>,
    keys_released: Vec<Key>,
    /// 本帧提交的文本（IME 提交后整段给出）。
    text: String,
    /// 本帧滚轮累计（行：往前推为正）。
    wheel_lines: f32,
    /// 修饰键快照（取本帧最后一次键事件里的那一份）。
    modifiers: Modifiers,
    /// 指针这一帧是否进了客户区 / 是否已经离开。
    entered: bool,
    left: bool,
    /// 平台层事件：关窗、丢焦点、拖动被抢。
    close: bool,
    focus_lost: bool,
    capture_lost: bool,
    /// 左键按下的位置（跨帧）：抬手时用它判「点击还是拖动」。
    press_pt: Option<(f32, f32)>,
    /// 左键按下的位置（**物理像素**，跨帧）：拾取用这一份。
    ///
    /// 为什么两份都要记：界面对齐用 pt、射线求交用 px。高 DPI 屏上 `pt * dpi = px`，
    /// 把 pt 当 px 传进拾取，射线会整体偏向屏幕左上——**点哪儿都点不中**，
    /// 但鼠标悬停的高亮又是对的（那条路用的是 `cursor_px`），于是看起来像「只有点击坏了」。
    press_px: Option<(f32, f32)>,
    /// 这次按下之后动过没有（超过 [`CLICK_SLOP_PT`] 就是拖）。
    dragging: bool,
    /// 本帧完成的一次**点击**的位置（排版点，`None` = 这一帧没点成）。
    ///
    /// 只认左键；且只在「按下 → 几乎没动 → 抬起」时给值。计数点在输入层，案例只消费结论。
    clicked_pt: Option<(f32, f32)>,
    /// 同一次点击的**物理像素**位置：拾取与视口认这一份（见 [`Input::press_px`]）。
    clicked_px: Option<(f32, f32)>,
}

impl Default for Input {
    fn default() -> Self {
        Self::new()
    }
}

impl Input {
    pub fn new() -> Self {
        Self {
            cursor_pt: (0.0, 0.0),
            cursor_px: (0.0, 0.0),
            moved_pt: None,
            held: [false; BUTTONS],
            pressed: [false; BUTTONS],
            released: [false; BUTTONS],
            keys_held: Vec::new(),
            keys_pressed: Vec::new(),
            keys_released: Vec::new(),
            text: String::new(),
            wheel_lines: 0.0,
            modifiers: Modifiers::default(),
            entered: false,
            left: false,
            close: false,
            focus_lost: false,
            capture_lost: false,
            press_pt: None,
            press_px: None,
            dragging: false,
            clicked_pt: None,
            clicked_px: None,
        }
    }

    /// 吃一帧事件：先清边沿，再逐条压进来。**壳每帧只调这一个**。
    pub fn pump(&mut self, events: &[Event]) {
        self.begin_frame();
        for ev in events {
            self.push(ev);
        }
    }

    /// 清单帧的边沿（`pump` 内部先调它；要自己分发事件时也可以单独用）。
    pub fn begin_frame(&mut self) {
        self.moved_pt = None;
        self.pressed = [false; BUTTONS];
        self.released = [false; BUTTONS];
        self.keys_pressed.clear();
        self.keys_released.clear();
        self.text.clear();
        self.wheel_lines = 0.0;
        self.entered = false;
        self.left = false;
        self.close = false;
        self.focus_lost = false;
        self.capture_lost = false;
        // 点击是「本帧的结论」：每帧开头清掉，`press_pt` / `press_px` / `dragging` 跨帧活着。
        self.clicked_pt = None;
        self.clicked_px = None;
    }

    /// 压一条事件。`pump` 就是「`begin_frame` + 一串 `push`」。
    pub fn push(&mut self, ev: &Event) {
        match ev {
            Event::Close => self.close = true,
            // 丢焦点：平台会把「当前按住的键」清空，这里也必须清——
            // 否则 Alt+Tab 回来时相机还在跟着一个根本没按着的手指转。
            Event::Focused(false) => {
                self.focus_lost = true;
                self.held = [false; BUTTONS];
                self.keys_held.clear();
                // 丢了焦点那次按下不算点击：回来时不该「隔空选中」一个物体。
                self.press_pt = None;
                self.dragging = false;
            }
            Event::Focused(true) => {}
            // 指针被别的东西抢走（Windows 的 `WM_CAPTURECHANGED`）：不放弃拖动就会「粘住」。
            Event::PointerCaptureLost => {
                self.capture_lost = true;
                self.held = [false; BUTTONS];
                self.press_pt = None;
                self.dragging = false;
            }
            Event::Key(ev) => {
                self.modifiers = ev.modifiers;
                match ev.state {
                    KeyState::Pressed => {
                        if !self.keys_held.contains(&ev.key) {
                            self.keys_held.push(ev.key);
                        }
                        // 系统自动重复不开新边沿：按住 R 只该复位一次，不是每帧一次。
                        if !ev.repeat {
                            self.keys_pressed.push(ev.key);
                        }
                    }
                    KeyState::Released => {
                        self.keys_held.retain(|k| *k != ev.key);
                        self.keys_released.push(ev.key);
                    }
                }
            }
            Event::Text(ev) => self.text.push_str(&ev.text),
            Event::Mouse(ev) => self.push_mouse(ev),
            // 触摸、文件拖入、尺寸变化、重绘请求：不属于「输入状态」。
            // 尺寸看 `Frame::size` / `size_px`，触摸与文件拖入等真接的时候再各自成段。
            _ => {}
        }
    }

    fn push_mouse(&mut self, ev: &MouseEvent) {
        match ev {
            MouseEvent::Moved {
                x_px,
                y_px,
                x_pt,
                y_pt,
                ..
            } => {
                self.cursor_px = (*x_px, *y_px);
                self.cursor_pt = (*x_pt, *y_pt);
                self.moved_pt = Some((*x_pt, *y_pt));
                // 拖出去多远算拖：判据只在这里一份，壳不再各写一个阈值。
                if let Some((sx, sy)) = self.press_pt {
                    let (dx, dy) = (*x_pt - sx, *y_pt - sy);
                    if dx * dx + dy * dy > CLICK_SLOP_PT * CLICK_SLOP_PT {
                        self.dragging = true;
                    }
                }
            }
            MouseEvent::Button {
                button,
                state,
                x_px,
                y_px,
                x_pt,
                y_pt,
                ..
            } => {
                self.cursor_px = (*x_px, *y_px);
                self.cursor_pt = (*x_pt, *y_pt);
                let i = button.index() as usize;
                if i >= BUTTONS {
                    return;
                }
                match state {
                    KeyState::Pressed => {
                        self.held[i] = true;
                        self.pressed[i] = true;
                        if *button == MouseButton::Left {
                            self.press_pt = Some((*x_pt, *y_pt));
                            self.press_px = Some((*x_px, *y_px));
                            self.dragging = false;
                        }
                    }
                    KeyState::Released => {
                        self.held[i] = false;
                        self.released[i] = true;
                        if *button == MouseButton::Left {
                            // 按下到抬起来几乎没动 ⇒ 这一次是「点」。位置取按下点（手指会抖）。
                            // pt 与 px 两份**同进同出**：判据只有一个（`dragging`），两种单位各给一份。
                            //
                            // **抬起必须有对应的按下**：没有 `press` 的抬起不是本窗口里的点击——
                            // 它是「在别的窗口按下、拖进来松手」，或者窗口刚激活时系统补的那一条。
                            // 以前这里用 `.or(Some(当前位置))` 兜底，结果开窗/切窗口时凭空冒一次
                            // 「幽灵点击」，把光标底下那件东西直接选中（全新实例一开窗就是选中态）。
                            let started_here = self.press_pt.is_some() && self.press_px.is_some();
                            if self.dragging || !started_here {
                                self.clicked_pt = None;
                                self.clicked_px = None;
                            } else {
                                self.clicked_pt = self.press_pt;
                                self.clicked_px = self.press_px;
                            }
                            self.press_pt = None;
                            self.press_px = None;
                            self.dragging = false;
                        }
                    }
                }
            }
            MouseEvent::Wheel { dy, lines, .. } => {
                // 行就直接给，像素按 120 px 一行折：不折的话高精度滚轮一格能动半米。
                self.wheel_lines += if *lines { *dy } else { *dy / 120.0 };
            }
            MouseEvent::Entered { x_pt, y_pt, .. } => {
                self.entered = true;
                self.cursor_pt = (*x_pt, *y_pt);
            }
            MouseEvent::Left { .. } => {
                self.left = true;
                // 指针离开客户区：按住状态清零，别让相机跟着一个已经不在窗口里的手指转。
                self.held = [false; BUTTONS];
                self.press_pt = None;
                self.press_px = None;
                self.dragging = false;
            }
        }
    }

    /// 指针位置（排版点）：界面坐标用这一份。
    pub fn cursor_pt(&self) -> (f32, f32) {
        self.cursor_pt
    }

    /// 本帧是否「点成了」一次：左键按下 → 位移 < [`CLICK_SLOP_PT`] → 抬起。
    ///
    /// 给「点物体 = 选中」用（`21` 条 17）。拖完视角再抬手**不会**给值，
    /// 所以「转视角」和「改选中」共用一个左键也不会互相误伤。
    pub fn clicked_pt(&self) -> Option<(f32, f32)> {
        self.clicked_pt
    }

    /// 同一次点击的**物理像素**位置：拾取（射线求交）与视口坐标认这一份。
    ///
    /// 和 [`Input::clicked_pt`] 是**同一个判据**（`dragging`）、同一对按下/抬手，只是单位不同。
    /// 拾取拿 pt 去算射线，在 DPI ≠ 1 的屏上会整体偏向左上——「点哪儿都不中」，
    /// 而悬停高亮却是准的（那条走 `cursor_px`）。案例点选一律用这一份。
    pub fn clicked_px(&self) -> Option<(f32, f32)> {
        self.clicked_px
    }

    /// 这次左键按下之后是否已经拖出「点击」的判据（跨帧有效）。
    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// 指针位置（物理像素）：拾取与视口坐标用这一份。
    pub fn cursor_px(&self) -> (f32, f32) {
        self.cursor_px
    }

    /// 本帧指针移动到的位置（pt）；`None` = 这一帧没动。
    pub fn moved_pt(&self) -> Option<(f32, f32)> {
        self.moved_pt
    }

    pub fn just_pressed(&self, button: MouseButton) -> bool {
        self.pressed
            .get(button.index() as usize)
            .copied()
            .unwrap_or(false)
    }

    pub fn just_released(&self, button: MouseButton) -> bool {
        self.released
            .get(button.index() as usize)
            .copied()
            .unwrap_or(false)
    }

    pub fn is_held(&self, button: MouseButton) -> bool {
        self.held
            .get(button.index() as usize)
            .copied()
            .unwrap_or(false)
    }

    /// 任何标准键按着（拖动类逻辑「只要还按着就继续」用它，不必逐键问）。
    pub fn any_button_held(&self) -> bool {
        self.held.iter().any(|b| *b)
    }

    /// 本帧滚轮累计（行，往前推为正）。
    pub fn wheel_lines(&self) -> f32 {
        self.wheel_lines
    }

    pub fn key_pressed(&self, key: Key) -> bool {
        self.keys_pressed.contains(&key)
    }

    pub fn key_released(&self, key: Key) -> bool {
        self.keys_released.contains(&key)
    }

    pub fn key_held(&self, key: Key) -> bool {
        self.keys_held.contains(&key)
    }

    /// 本帧提交的文本（没有就是空串）。
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    /// 用户要求关窗（关闭按钮 / Alt+F4）。
    pub fn close_requested(&self) -> bool {
        self.close
    }

    /// 本帧丢了焦点：壳该断掉所有拖动。
    pub fn focus_lost(&self) -> bool {
        self.focus_lost
    }

    /// 本帧拖动被抢：壳该断掉所有拖动。
    pub fn capture_lost(&self) -> bool {
        self.capture_lost
    }

    /// 本帧指针进入 / 离开客户区。
    pub fn pointer_entered(&self) -> bool {
        self.entered
    }

    pub fn pointer_left(&self) -> bool {
        self.left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(x_pt: f32, y_pt: f32) -> Event {
        Event::Mouse(MouseEvent::Moved {
            x_px: x_pt * 2.0,
            y_px: y_pt * 2.0,
            x_pt,
            y_pt,
            delta_x: 1.0,
            delta_y: 1.0,
        })
    }

    fn button(button: MouseButton, state: KeyState) -> Event {
        Event::Mouse(MouseEvent::Button {
            button,
            state,
            x_px: 20.0,
            y_px: 40.0,
            x_pt: 10.0,
            y_pt: 20.0,
            click_count: 1,
        })
    }

    fn key(key: Key) -> Event {
        Event::Key(geom23_platform::event::KeyEvent::new(
            key,
            geom23_platform::event::PhysicalKey::Unidentified,
            KeyState::Pressed,
            Modifiers::default(),
        ))
    }

    /// 一次点击给出**两份**位置：pt 给排版对齐、px 给拾取求交，且同进同出（一条判据）。
    ///
    /// 为什么必须成对：壳里拿 pt 去算射线，在 DPI ≠ 1 的屏上会整体偏左上——
    /// 「悬停高亮是准的、点击却点不中」，看起来像「点击坏了」。
    #[test]
    fn a_click_carries_both_units_and_a_drag_carries_none() {
        let mut input = Input::new();
        input.pump(&[
            button(MouseButton::Left, KeyState::Pressed),
            button(MouseButton::Left, KeyState::Released),
        ]);
        assert_eq!(input.clicked_pt(), Some((10.0, 20.0)));
        assert_eq!(input.clicked_px(), Some((20.0, 40.0)), "拾取要物理像素");

        // 拖出 `CLICK_SLOP_PT` 以外再抬手：这一次不是点击，两份都不给。
        input.pump(&[button(MouseButton::Left, KeyState::Pressed)]);
        input.pump(&[moved(40.0, 20.0)]);
        input.pump(&[button(MouseButton::Left, KeyState::Released)]);
        assert!(input.is_dragging() || input.clicked_pt().is_none());
        assert_eq!(input.clicked_pt(), None, "拖不是点");
        assert_eq!(input.clicked_px(), None, "拖不是点：px 也不许给");
    }

    #[test]
    fn a_release_without_a_press_is_not_a_click() {
        // 「幽灵点击」：窗口刚激活 / 别人窗口按着拖进来松手，都只有抬起没有按下。
        // 以前这里用 `.or(Some(当前位置))` 兜底，于是开窗瞬间就凭空选中了光标底下那件东西。
        let mut input = Input::new();
        input.pump(&[button(MouseButton::Left, KeyState::Released)]);
        assert_eq!(input.clicked_pt(), None, "没有按下的抬起不算点击");
        assert_eq!(input.clicked_px(), None, "px 同样不给");

        // 丢焦点之后紧接的那次抬起：`press` 已被清，同样不算点击（回到窗口不该隔空选中）。
        input.pump(&[button(MouseButton::Left, KeyState::Pressed)]);
        input.push(&Event::Focused(false));
        input.push(&button(MouseButton::Left, KeyState::Released));
        assert_eq!(input.clicked_px(), None, "丢焦点后的抬起不算点击");
    }

    #[test]
    fn edges_are_cleared_by_the_next_frame() {
        let mut input = Input::new();
        input.pump(&[button(MouseButton::Left, KeyState::Pressed), moved(10.0, 20.0)]);
        assert!(input.just_pressed(MouseButton::Left));
        assert!(input.is_held(MouseButton::Left));
        assert_eq!(input.moved_pt(), Some((10.0, 20.0)));

        // 下一帧没有事件：边沿消失，但「按住」还在。
        input.pump(&[]);
        assert!(!input.just_pressed(MouseButton::Left), "按下只是边沿，不该跨帧");
        assert!(input.is_held(MouseButton::Left), "按住要跨帧");
        assert_eq!(input.moved_pt(), None);
        assert_eq!(input.cursor_pt(), (10.0, 20.0), "指针位置跨帧保留");
    }

    #[test]
    fn wheel_is_always_in_lines() {        let mut input = Input::new();
        input.pump(&[Event::Mouse(MouseEvent::Wheel {
            dx: 0.0,
            dy: 3.0,
            lines: true,
        })]);
        assert!((input.wheel_lines() - 3.0).abs() < 1e-6, "行就是行");

        input.pump(&[Event::Mouse(MouseEvent::Wheel {
            dx: 0.0,
            dy: 240.0,
            lines: false,
        })]);
        assert!((input.wheel_lines() - 2.0).abs() < 1e-6, "像素按 120 折成 2 行");
    }

    #[test]
    fn losing_focus_drops_everything_held() {
        let mut input = Input::new();
        input.pump(&[button(MouseButton::Left, KeyState::Pressed), key(Key::KeyR)]);
        assert!(input.any_button_held() && input.key_held(Key::KeyR));

        input.pump(&[Event::Focused(false)]);
        assert!(input.focus_lost());
        assert!(!input.any_button_held(), "丢焦点之后不该还有手指按着");
        assert!(!input.key_held(Key::KeyR));
    }

    #[test]
    fn pointer_leaving_also_drops_the_hold() {
        let mut input = Input::new();
        input.pump(&[button(MouseButton::Right, KeyState::Pressed)]);
        assert!(input.any_button_held());

        input.pump(&[Event::Mouse(MouseEvent::Left {
            x_px: 0.0,
            y_px: 0.0,
            x_pt: 0.0,
            y_pt: 0.0,
        })]);
        assert!(input.pointer_left());
        assert!(!input.any_button_held(), "指针离开客户区还按着就会粘住");
    }

    #[test]
    fn auto_repeat_does_not_open_a_new_edge() {
        let mut input = Input::new();
        let mut repeat = geom23_platform::event::KeyEvent::new(
            Key::KeyR,
            geom23_platform::event::PhysicalKey::Unidentified,
            KeyState::Pressed,
            Modifiers::default(),
        );
        repeat.repeat = true;
        input.pump(&[Event::Key(repeat)]);
        assert!(!input.key_pressed(Key::KeyR), "系统自动重复不算新的一次按下");
        assert!(input.key_held(Key::KeyR), "但它确实是按着的");
    }
}
