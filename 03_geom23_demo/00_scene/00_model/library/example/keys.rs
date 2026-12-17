// USD 符合性待核：未过契约 §21 三闸
//! 是什么：本案例自己的**键表**——哪个键干哪件事，一处写清；壳只遍历这张表，不认具体键值。
//! 参数和返回：`KEYS: &[(Key, Act)]`（本案例的键位）；`action(key) -> Option<Act>`（查一个键）；
//!   `hint_line()`（提示行，由键表拼出来）。
//! 一般用法：壳 `pump()` 里 `for &(key, act) in keys::KEYS { if input.key_pressed(key) { … } }`。
//! 用在案例：`00_model/library/example`。
//!
//! ## 渲染器快捷键不在这里
//!
//! 数字键 `1`–`6`（`1/2/3` 执行链、`4/5/6` 渲染器）**归渲染器货架** `geom23_pipeline::shortcut`：
//! 键位表、切换状态与读数卡上那几行提示都在 [`Switch`](geom23_pipeline::shortcut::Switch) 里，
//! 本文件只留本案例自己的键（复位）——两处不抢同一个键，也不各写一份提示。
//!
//! 为什么单开一个文件：键位是「用户可见的约定」，散在壳里就会出现
//! 「提示行写 `R`、代码里读 `KeyD`」这种对不上的事。

use geom23_platform::event::Key;

/// 本案例认的动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// `R` 复位机位（归 `02_camera::Rig`）。
    ResetView,
}

impl Act {
    /// 键帽上的字（提示行用；只此一处拼）。
    pub const fn key_label(self) -> &'static str {
        match self {
            Act::ResetView => "R",
        }
    }

    /// 这件事干什么（提示行与日志同一句）。
    pub const fn label(self) -> &'static str {
        match self {
            Act::ResetView => "复位",
        }
    }
}

/// 本案例自己的键位（按提示行的顺序）。**这是本案例键位的唯一出处**：壳遍历它，提示行也由它拼。
///
/// 数字键 `1`–`6` 不在这里：它们归渲染器货架 `geom23_pipeline::shortcut::Switch`。
pub const KEYS: &[(Key, Act)] = &[(Key::KeyR, Act::ResetView)];

/// 这个键归哪个动作；不归本案例就是 `None`（安静跳过）。
///
/// 壳走的是「遍历 [`KEYS`]」，这个查询口留给「别人只拿到一个键」的场合（自测、日志）。
#[cfg(test)]
pub fn action(key: Key) -> Option<Act> {
    KEYS.iter().find(|(k, _)| *k == key).map(|(_, act)| *act)
}

/// 一行本案例键位提示（`R 复位`，由键表拼出来，不手抄）。
pub fn hint_line() -> String {
    KEYS.iter()
        .map(|(_, act)| format!("{} {}", act.key_label(), act.label()))
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 键表与动作表一一对应：每个键只归一个动作，没有两个键抢同一件事，也没有漏掉的键。
    #[test]
    fn every_key_maps_to_one_action_and_no_action_is_repeated() {
        let mut seen: Vec<Act> = Vec::new();
        for &(key, act) in KEYS {
            assert_eq!(action(key), Some(act), "{key:?} 查回来要一致");
            assert!(!seen.contains(&act), "{} 被两个键抢了", act.label());
            seen.push(act);
        }
        assert_eq!(seen.len(), 1, "本案例只剩一个动作：复位");
        assert!(action(Key::KeyQ).is_none(), "不归本案例的键要安静跳过");
        // 导入 / 导出已经去掉：`S` / `I` 不再归本案例。
        assert!(action(Key::KeyS).is_none());
        assert!(action(Key::KeyI).is_none());
        // 数字键归渲染器货架（`shortcut::Switch`），本案例键表不占它们。
        for key in [Key::Digit1, Key::Digit2, Key::Digit3, Key::Digit4, Key::Digit5, Key::Digit6] {
            assert!(action(key).is_none(), "{key:?} 归渲染器货架，不该出现在本案例键表里");
        }
    }

    /// 提示行把每个动作的键帽与称呼都报出来（日志与面板底注共用这一句）。
    #[test]
    fn the_hint_line_mentions_every_action() {
        let line = hint_line();
        for &(_, act) in KEYS {
            assert!(
                line.contains(act.key_label()) && line.contains(act.label()),
                "提示行漏了 {}：{line}",
                act.label()
            );
        }
        assert_eq!(line, "R 复位");
    }
}
