// USD 符合性待核：未过契约 §21 三闸
//! 是什么：鼠标事件与按键枚举。
//! 参数和返回：enum MouseEvent（移动、按下、抬起、滚轮、离开）；MouseButton 五键加 Other。
//! 一般用法：逐条喂给 InputState，不要自己维护按下集合。
//! 用在案例：3D 案例 的返回按钮与影子案例的拖拽

use super::key::KeyState;

/// 鼠标按钮。
///
/// `Other` 保留平台原始码：五键以上鼠标的侧键在不同厂商驱动下编号并不统一，
/// 但状态表只给它一位（见 [`MouseButton::index`]）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

impl MouseButton {
    /// 状态位下标，范围 `0..COUNT`。
    ///
    /// 五个标准按钮各占一位，`Other` 共用最后一位——侧键只需要「按着了」，
    /// 不需要逐键区分（要区分时看事件里的原始码）。
    pub const fn index(self) -> u8 {
        match self {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            MouseButton::Back => 3,
            MouseButton::Forward => 4,
            MouseButton::Other(_) => 5,
        }
    }

    /// 状态位总数。
    pub const COUNT: u8 = 6;
}

/// 一次鼠标事件。
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MouseEvent {
    /// 指针移动。`delta` 是相对**上一次移动事件**的增量。
    Moved {
        x_px: f32,
        y_px: f32,
        x_pt: f32,
        y_pt: f32,
        delta_x: f32,
        delta_y: f32,
    },
    /// 按钮按下 / 抬起。`click_count` 由系统双击判定给出（1 = 单击，2 = 双击）。
    Button {
        button: MouseButton,
        state: KeyState,
        x_px: f32,
        y_px: f32,
        x_pt: f32,
        y_pt: f32,
        click_count: u8,
    },
    /// 滚轮。`lines = true` 表示单位是「行」，`false` 表示已经是像素。
    Wheel { dx: f32, dy: f32, lines: bool },
    /// 进入客户区。
    Entered {
        x_px: f32,
        y_px: f32,
        x_pt: f32,
        y_pt: f32,
    },
    /// 离开客户区。
    Left {
        x_px: f32,
        y_px: f32,
        x_pt: f32,
        y_pt: f32,
    },
}

impl MouseEvent {
    /// 用**物理像素**构造（pt 两字段先按 1:1 填，真值由 [`MouseEvent::scaled_by`] 覆盖）。
    ///
    /// 平台后端只知道自己手里的像素坐标，不该去猜缩放比；`engine::runner` 拿到本帧
    /// `Canvas::scale()` 后统一调 `scaled_by`，那是**唯一**一次 pt 换算。
    pub const fn moved(x_px: f32, y_px: f32, delta_x: f32, delta_y: f32) -> Self {
        MouseEvent::Moved {
            x_px,
            y_px,
            x_pt: x_px,
            y_pt: y_px,
            delta_x,
            delta_y,
        }
    }

    pub const fn button(
        button: MouseButton,
        state: KeyState,
        x_px: f32,
        y_px: f32,
        click_count: u8,
    ) -> Self {
        MouseEvent::Button {
            button,
            state,
            x_px,
            y_px,
            x_pt: x_px,
            y_pt: y_px,
            click_count,
        }
    }

    pub const fn entered(x_px: f32, y_px: f32) -> Self {
        MouseEvent::Entered {
            x_px,
            y_px,
            x_pt: x_px,
            y_pt: y_px,
        }
    }

    pub const fn left(x_px: f32, y_px: f32) -> Self {
        MouseEvent::Left {
            x_px,
            y_px,
            x_pt: x_px,
            y_pt: y_px,
        }
    }

    /// 把 pt 两字段按给定缩放比重算：`pt = px / scale`（滚轮没有位置，原样返回）。
    ///
    /// `scale` 由 `Canvas::scale()` 给出（窗口自己的 DPI），不是系统近似值。
    pub fn scaled_by(self, scale: f32) -> Self {
        let s = crate::dpi::sanitize_scale(scale);
        let pt = |px: f32| px / s;
        match self {
            MouseEvent::Moved {
                x_px,
                y_px,
                delta_x,
                delta_y,
                ..
            } => MouseEvent::Moved {
                x_px,
                y_px,
                x_pt: pt(x_px),
                y_pt: pt(y_px),
                delta_x,
                delta_y,
            },
            MouseEvent::Button {
                button,
                state,
                x_px,
                y_px,
                click_count,
                ..
            } => MouseEvent::Button {
                button,
                state,
                x_px,
                y_px,
                x_pt: pt(x_px),
                y_pt: pt(y_px),
                click_count,
            },
            MouseEvent::Entered { x_px, y_px, .. } => MouseEvent::Entered {
                x_px,
                y_px,
                x_pt: pt(x_px),
                y_pt: pt(y_px),
            },
            MouseEvent::Left { x_px, y_px, .. } => MouseEvent::Left {
                x_px,
                y_px,
                x_pt: pt(x_px),
                y_pt: pt(y_px),
            },
            wheel @ MouseEvent::Wheel { .. } => wheel,
        }
    }

    /// 指针位置（**物理像素**），给视口拾取、软光栅这类像素空间用。滚轮没有位置。
    pub const fn position_px(&self) -> Option<(f32, f32)> {
        match *self {
            MouseEvent::Moved { x_px, y_px, .. }
            | MouseEvent::Button { x_px, y_px, .. }
            | MouseEvent::Entered { x_px, y_px, .. }
            | MouseEvent::Left { x_px, y_px, .. } => Some((x_px, y_px)),
            MouseEvent::Wheel { .. } => None,
        }
    }

    /// 指针位置（**pt**），给面板、控件命中用。滚轮没有位置。
    pub const fn position_pt(&self) -> Option<(f32, f32)> {
        match *self {
            MouseEvent::Moved { x_pt, y_pt, .. }
            | MouseEvent::Button { x_pt, y_pt, .. }
            | MouseEvent::Entered { x_pt, y_pt, .. }
            | MouseEvent::Left { x_pt, y_pt, .. } => Some((x_pt, y_pt)),
            MouseEvent::Wheel { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_slots_do_not_overlap() {
        let named = [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
        ];
        for (i, b) in named.iter().enumerate() {
            assert_eq!(b.index() as usize, i);
        }
        assert_eq!(MouseButton::Other(0x40).index(), 5);
        assert_eq!(MouseButton::Other(0x41).index(), 5);
        assert_eq!(MouseButton::COUNT, 6);
    }

    #[test]
    fn wheel_carries_no_position_but_moves_do() {
        let wheel = MouseEvent::Wheel {
            dx: 0.0,
            dy: 120.0,
            lines: true,
        };
        assert_eq!(wheel.position_px(), None);
        assert_eq!(wheel.position_pt(), None);
        let moved = MouseEvent::moved(3.0, 4.0, 1.0, 1.0);
        assert_eq!(moved.position_px(), Some((3.0, 4.0)));
        // 构造时 pt 先按 1:1 填（平台不认识缩放比）。
        assert_eq!(moved.position_pt(), Some((3.0, 4.0)));
    }

    /// 192 dpi（scale 2.0）：鼠标 `(100, 60) px` → `(50.0, 30.0) pt`；96 dpi 下不变。
    #[test]
    fn scaled_by_gives_pt_at_200_percent() {
        let moved = MouseEvent::moved(100.0, 60.0, 4.0, 4.0).scaled_by(2.0);
        assert_eq!(moved.position_px(), Some((100.0, 60.0)));
        assert_eq!(moved.position_pt(), Some((50.0, 30.0)));
        let same = MouseEvent::moved(100.0, 60.0, 4.0, 4.0).scaled_by(1.0);
        assert_eq!(same.position_pt(), Some((100.0, 60.0)));
        // 按钮与出入客户区走同一把尺子。
        let pressed =
            MouseEvent::button(MouseButton::Left, KeyState::Pressed, 100.0, 60.0, 1).scaled_by(2.0);
        assert_eq!(pressed.position_pt(), Some((50.0, 30.0)));
        let entered = MouseEvent::entered(100.0, 60.0).scaled_by(2.0);
        assert_eq!(entered.position_pt(), Some((50.0, 30.0)));
    }

    /// 跨屏拖动（`WM_DPICHANGED`）：同一像素位置，pt 值随新 scale 变。
    #[test]
    fn same_pixel_has_new_pt_after_dpi_change() {
        let before = MouseEvent::moved(200.0, 100.0, 0.0, 0.0).scaled_by(1.0);
        let after = MouseEvent::moved(200.0, 100.0, 0.0, 0.0).scaled_by(2.0);
        assert_eq!(before.position_pt(), Some((200.0, 100.0)));
        assert_eq!(after.position_pt(), Some((100.0, 50.0)));
        // 物理像素那一套不受影响。
        assert_eq!(before.position_px(), after.position_px());
    }

    /// 滚轮没有位置，`scaled_by` 原样传回、不崩。
    #[test]
    fn wheel_survives_scaling() {
        let w = MouseEvent::Wheel {
            dx: 0.0,
            dy: 120.0,
            lines: true,
        }
        .scaled_by(2.0);
        assert_eq!(
            w,
            MouseEvent::Wheel {
                dx: 0.0,
                dy: 120.0,
                lines: true
            }
        );
    }
}
