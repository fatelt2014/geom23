// USD 符合性待核：未过契约 §21 三闸
//! 是什么：全项目唯一一份配色常量（近黑底 + 冷灰面板 + 一支蓝强调）。
//! 参数和返回：`BG` / `PANEL` / `ACCENT` / `LABEL` / `VALUE` / `HOT` / `DIM` / `FOCUS` /
//!   `ROW` / `TRACK` / `BUTTON` / `BUTTON_HOVER` / `BUTTON_TEXT`，全是 `Color` 常量。
//! 一般用法：色值只从这里取；案例与控件都**不许**写十六进制字面量。
//! 用在案例：全部案例的面板与控件配色（早期案例、`demo_editmod`）
//!
//! 语义分组（换主题时按组换，不要按需挑单个色号）：
//! - 面：`BG` 窗口底 / `PANEL` 面板底 / `ROW` 行底 / `TRACK` 滑条底轨
//! - 字：`VALUE` 主文 / `LABEL` 次文 / `DIM` 禁用 / `HOT` 告警
//! - 交互：`ACCENT` 强调与已填 / `FOCUS` 焦点与手柄 / `BUTTON`·`BUTTON_HOVER`·`BUTTON_TEXT` 按钮三态

#![allow(dead_code)] // 一整套主题色不可能每个案例都用满，缺用不等于死代码

use geom23_core::math::Color;

/// 是什么：窗口底色（近黑）。
pub const BG: Color = Color::from_hex(0x0E1116);
/// 是什么：面板底色（比窗口底色亮一档）。
pub const PANEL: Color = Color::from_hex(0x1B2028);
/// 是什么：强调色（顶部色条、已填充的滑条）。
pub const ACCENT: Color = Color::from_hex(0x3D7EFF);
/// 是什么：次要文字（标签列、页脚）。
pub const LABEL: Color = Color::from_hex(0x8A93A6);
/// 是什么：主要文字（值列）。
pub const VALUE: Color = Color::from_hex(0xE6EAF2);
/// 是什么：告警/过热（`Tone::Hot` 的行）。
pub const HOT: Color = Color::from_hex(0xE5544B);
/// 是什么：禁用/占位。
pub const DIM: Color = Color::from_hex(0x5A6373);
/// 是什么：焦点框（当前色的外框、滑条高亮）。
pub const FOCUS: Color = Color::from_hex(0x7FB2FF);
/// 是什么：行底（悬停/交替行）。
pub const ROW: Color = Color::from_hex(0x243040);
/// 是什么：滑条底轨。
pub const TRACK: Color = Color::from_hex(0x2E3846);
/// 是什么：按钮底色。
pub const BUTTON: Color = Color::from_hex(0x252B36);
/// 是什么：按钮悬停底色。
pub const BUTTON_HOVER: Color = Color::from_hex(0x3A4454);
/// 是什么：按钮文字。
pub const BUTTON_TEXT: Color = Color::from_hex(0xE4E8F1);
