// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染器货架的**快捷键与切换**——数字键 `1`–`6` 的键位表、当前选哪台 / 哪条链的
//!   状态、读数卡要印的「当前渲染器」与提示行，三样全在本模块里，案例只持有 [`Switch`] 一个值。
//! 参数和返回：
//! - [`Shortcut`]：一个快捷键动作（换执行链 / 换渲染器）；
//! - [`Keymap`]：**可配置**的键位表（[`Keymap::DEFAULT`] 是用户定的那六个键；将来设置面板 /
//!   配置文件构造一份新的交给 [`Switch::set_keys`]，案例一行不用改）；
//! - [`Switch`]：有状态的切换器——`press` / `pump` 收按键、`choice` / `kind` 报当前档、
//!   `profile` 给读数卡抬头（当前渲染器的规范名）、`hint` 给读数卡提示行（由当前键位表派生）；
//! - [`key_cap`]：键帽上的字（提示行用，只此一处拼）。
//!
//! 一般用法：
//! ```ignore
//! // 壳里建一次：选哪台、哪条链、支持哪几台、用哪份键位
//! let switch = geom23_pipeline::shortcut::Switch::new(Choice::Raytrace, kind);
//! // 每帧把按下的键交给它（命中的快捷键立刻生效，返回真的改动了哪几项）
//! for sc in switch.pump(|k| input.key_pressed(k)) {
//!     println!("{}", sc.label());
//! }
//! // 读数卡：当前渲染器与快捷键提示都从切换器要，案例不拼字符串
//! let card = Card::new(switch.profile()).hint(switch.hint());
//! ```
//!
//! 用在案例：`demo_mini` / `demo_usd` / `02_post` / `00_model/library/example`。
//!
//! 键位（用户定，2026-12-17）：
//! - `1` CPU 软光栅 · `2` GPU Vulkan · `3` GPU GLES（**执行链**，`viewport::Kind`）；
//! - `4` 内置视口渲染器 · `5` 光栅化渲染器 · `6` 光线追踪渲染器（**用哪台**，`pick::Choice`）。
//!
//! 为什么放这里：执行链与渲染器都是**货架的语义**，键位、切换、读数卡上那两行字跟着语义走；
//! 案例只认「按了什么键 → 货架给了什么」，不再自己 `match Key::Digit*`，也不再自己拼
//! 「当前渲染器」的名字或提示行（`00_必读/05` §〇、`03_geom23_demo/demo_perf`）。

use geom23_platform::event::Key;

use crate::pick::Choice;
use crate::viewport::{Kind, Mode};

/// 一个快捷键要做的事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shortcut {
    /// 换执行链（键 `1` / `2` / `3`）：CPU / Vulkan / GLES。
    Kind(Kind),
    /// 换渲染器（键 `4` / `5` / `6`）：内置视口 / 光栅化 / 光线追踪。
    Choice(Choice),
}

impl Shortcut {
    /// 这件事叫什么（提示行与日志共用；只此一处拼）。
    pub const fn label(self) -> &'static str {
        match self {
            Shortcut::Kind(Kind::Cpu) => "CPU",
            Shortcut::Kind(Kind::Vulkan) => "Vulcan",
            Shortcut::Kind(Kind::Gles) => "GLES",
            Shortcut::Choice(Choice::Viewport) => "内置视口",
            Shortcut::Choice(Choice::Raster) => "光栅化",
            Shortcut::Choice(Choice::Raytrace) => "光线追踪",
        }
    }
}

/// 键帽上的字（提示行用；只此一处拼）。
///
/// 数字 / 字母 / 功能键给常用写法，其余键回落到 `"?"`——将来键位重绑到别的键，
/// 提示行也不会印出一串调试名。
pub const fn key_cap(key: Key) -> &'static str {
    match key {
        Key::Digit0 => "0",
        Key::Digit1 => "1",
        Key::Digit2 => "2",
        Key::Digit3 => "3",
        Key::Digit4 => "4",
        Key::Digit5 => "5",
        Key::Digit6 => "6",
        Key::Digit7 => "7",
        Key::Digit8 => "8",
        Key::Digit9 => "9",
        Key::KeyA => "A",
        Key::KeyB => "B",
        Key::KeyC => "C",
        Key::KeyD => "D",
        Key::KeyE => "E",
        Key::KeyF => "F",
        Key::KeyG => "G",
        Key::KeyH => "H",
        Key::KeyI => "I",
        Key::KeyJ => "J",
        Key::KeyK => "K",
        Key::KeyL => "L",
        Key::KeyM => "M",
        Key::KeyN => "N",
        Key::KeyO => "O",
        Key::KeyP => "P",
        Key::KeyQ => "Q",
        Key::KeyR => "R",
        Key::KeyS => "S",
        Key::KeyT => "T",
        Key::KeyU => "U",
        Key::KeyV => "V",
        Key::KeyW => "W",
        Key::KeyX => "X",
        Key::KeyY => "Y",
        Key::KeyZ => "Z",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        _ => "?",
    }
}

/// **可配置**的键位表：六个动作各绑一个键，顺序即提示行顺序。
///
/// [`Keymap::DEFAULT`] 是用户定的那六个键（`1/2/3` 执行链、`4/5/6` 渲染器）。
/// 将来要在别处（设置面板 / 配置文件）改快捷键，就构造一份新的 `Keymap`
/// （`Keymap::DEFAULT.rebind(..)` 或直接改字段）交给 [`Switch::set_keys`]——切换逻辑与提示行自动跟着走。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    /// `1`：CPU 软光栅。
    pub cpu: Key,
    /// `2`：GPU Vulkan。
    pub vulkan: Key,
    /// `3`：GPU GLES。
    pub gles: Key,
    /// `4`：内置视口渲染器。
    pub viewport: Key,
    /// `5`：光栅化渲染器。
    pub raster: Key,
    /// `6`：光线追踪渲染器。
    pub raytrace: Key,
}

impl Keymap {
    /// 六个动作的声明顺序（提示行、遍历、查键都按它）。
    pub const ORDER: [Shortcut; 6] = [
        Shortcut::Kind(Kind::Cpu),
        Shortcut::Kind(Kind::Vulkan),
        Shortcut::Kind(Kind::Gles),
        Shortcut::Choice(Choice::Viewport),
        Shortcut::Choice(Choice::Raster),
        Shortcut::Choice(Choice::Raytrace),
    ];

    /// 用户定的默认键位：`1` CPU · `2` Vulkan · `3` GLES · `4` 内置视口 · `5` 光栅化 · `6` 光线追踪。
    pub const DEFAULT: Self = Self {
        cpu: Key::Digit1,
        vulkan: Key::Digit2,
        gles: Key::Digit3,
        viewport: Key::Digit4,
        raster: Key::Digit5,
        raytrace: Key::Digit6,
    };

    /// 某个动作现在绑的键。
    pub fn key_of(&self, action: Shortcut) -> Key {
        match action {
            Shortcut::Kind(Kind::Cpu) => self.cpu,
            Shortcut::Kind(Kind::Vulkan) => self.vulkan,
            Shortcut::Kind(Kind::Gles) => self.gles,
            Shortcut::Choice(Choice::Viewport) => self.viewport,
            Shortcut::Choice(Choice::Raster) => self.raster,
            Shortcut::Choice(Choice::Raytrace) => self.raytrace,
        }
    }

    /// 改一个动作的键（内部用；冲突对调在 [`Keymap::rebind`]）。
    fn set_key(&mut self, action: Shortcut, key: Key) {
        match action {
            Shortcut::Kind(Kind::Cpu) => self.cpu = key,
            Shortcut::Kind(Kind::Vulkan) => self.vulkan = key,
            Shortcut::Kind(Kind::Gles) => self.gles = key,
            Shortcut::Choice(Choice::Viewport) => self.viewport = key,
            Shortcut::Choice(Choice::Raster) => self.raster = key,
            Shortcut::Choice(Choice::Raytrace) => self.raytrace = key,
        }
    }

    /// 这个键归哪个动作；不归快捷键表就是 `None`（安静跳过）。
    pub fn action_of(&self, key: Key) -> Option<Shortcut> {
        Self::ORDER.into_iter().find(|&a| self.key_of(a) == key)
    }

    /// 整张表：`[(键, 动作); 6]`（按 [`Keymap::ORDER`] 顺序，提示行由它派生）。
    pub fn entries(&self) -> [(Key, Shortcut); 6] {
        Self::ORDER.map(|a| (self.key_of(a), a))
    }

    /// 改绑：把 `action` 改到 `key` 上，返回它原来的键。
    ///
    /// 新键若已被别的动作占用，两者**对调**——一张表里同一个键不许有两个动作（否则按下去听谁的）。
    pub fn rebind(&mut self, action: Shortcut, key: Key) -> Key {
        let old = self.key_of(action);
        if let Some(other) = self.action_of(key)
            && other != action
        {
            self.set_key(other, old);
        }
        self.set_key(action, key);
        old
    }

    /// 读数卡提示行（由当前键位表派生，**改键提示跟着改**）。
    ///
    /// 两行：执行链一行、渲染器一行——读数卡宽 240 pt，六个键挤一行会被截断。
    pub fn hint(&self) -> String {
        let line = |actions: &[Shortcut]| {
            actions
                .iter()
                .map(|&a| format!("{} {}", key_cap(self.key_of(a)), a.label()))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        format!(
            "{}\n{}",
            line(&Self::ORDER[..3]),
            line(&Self::ORDER[3..])
        )
    }
}

/// 渲染器切换器：**货架替案例记住「现在用哪台 / 哪条链」**，并处理快捷键。
///
/// 案例持有它一个值就够：按键交给 [`Switch::pump`] / [`Switch::press`]，读数卡抬头问
/// [`Switch::profile`]，提示行问 [`Switch::hint`]，画图时按 [`Switch::choice`] / [`Switch::kind`] 分派。
///
/// 支持哪几台由 `supported` 给定：只接了两台的案例（如 `02_post`）按到第三台的键会被忽略，
/// 不会切到一个画不出来的档上。
#[derive(Clone, Debug)]
pub struct Switch {
    choice: Choice,
    kind: Kind,
    mode: Mode,
    keys: Keymap,
    supported: &'static [Choice],
}

impl Switch {
    /// 默认键位 + 支持全部三台。
    pub fn new(choice: Choice, kind: Kind) -> Self {
        Self::with(choice, kind, &Choice::ALL, Keymap::DEFAULT)
    }

    /// 指定「支持哪几台」与「用哪份键位」（键位将来可从设置面板 / 配置文件来）。
    pub fn with(choice: Choice, kind: Kind, supported: &'static [Choice], keys: Keymap) -> Self {
        Self {
            choice,
            kind,
            mode: Mode::Lit,
            keys,
            supported,
        }
    }

    /// 现在选的是哪台渲染器。
    pub fn choice(&self) -> Choice {
        self.choice
    }

    /// 现在选的是哪条执行链。
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// 内置视口当前的显示模式（只影响 [`Switch::profile`] 的抬头）。
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// 当前键位表（将来要读出来改键、或显示「现在是哪几个键」）。
    pub fn keys(&self) -> &Keymap {
        &self.keys
    }

    /// 换一份键位表（将来在别处配置好快捷键后调它；切换逻辑与提示行立刻按新表走）。
    pub fn set_keys(&mut self, keys: Keymap) {
        self.keys = keys;
    }

    /// 这个宿主接不接这台渲染器。
    pub fn supports(&self, choice: Choice) -> bool {
        self.supported.contains(&choice)
    }

    /// 直接选一台（开局从环境变量读出来用）：不支持或没变返回 `None`。
    pub fn set_choice(&mut self, choice: Choice) -> Option<Choice> {
        if !self.supports(choice) || self.choice == choice {
            return None;
        }
        self.choice = choice;
        Some(choice)
    }

    /// 直接换执行链：没变返回 `None`。
    pub fn set_kind(&mut self, kind: Kind) -> Option<Kind> {
        if self.kind == kind {
            return None;
        }
        self.kind = kind;
        Some(kind)
    }

    /// 同步内置视口的显示模式（案例切了模式后调一次，读数卡抬头才跟着换）：没变返回 `None`。
    pub fn set_mode(&mut self, mode: Mode) -> Option<Mode> {
        if self.mode == mode {
            return None;
        }
        self.mode = mode;
        Some(mode)
    }

    /// 这个动作现在绑的键。
    pub fn key_of(&self, action: Shortcut) -> Key {
        self.keys.key_of(action)
    }

    /// 一个按键：命中了快捷键且真的改了档就返回改了什么；没变 / 不认识的键 / 这台不支持的渲染器
    /// 一律返回 `None`——调用方只在 `Some` 时打日志 / 重建读数卡 / 作废累积。
    pub fn press(&mut self, key: Key) -> Option<Shortcut> {
        match self.keys.action_of(key)? {
            Shortcut::Kind(next) => {
                if self.kind == next {
                    None
                } else {
                    self.kind = next;
                    Some(Shortcut::Kind(next))
                }
            }
            Shortcut::Choice(next) => {
                if !self.supports(next) || self.choice == next {
                    None
                } else {
                    self.choice = next;
                    Some(Shortcut::Choice(next))
                }
            }
        }
    }

    /// 把「这一帧按了哪些键」交给货架：按当前键位表逐个问 `pressed`，命中的立刻生效。
    ///
    /// 返回这次真的发生的改动（按 [`Keymap::ORDER`] 顺序）。案例不遍历键位表、也不认具体键值。
    pub fn pump(&mut self, pressed: impl Fn(Key) -> bool) -> Vec<Shortcut> {
        let mut changed = Vec::new();
        for &(key, _) in &self.keys.entries() {
            if pressed(key)
                && let Some(sc) = self.press(key)
            {
                changed.push(sc);
            }
        }
        changed
    }

    /// 读数卡抬头「当前渲染器」：规范全名（内置视口带显示模式），由货架给，案例不拼字符串。
    pub fn profile(&self) -> String {
        self.choice.profile(self.mode)
    }

    /// 读数卡提示行：由**当前键位表**派生（改键提示跟着改），案例不拼字符串。
    pub fn hint(&self) -> String {
        self.keys.hint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 键位就是用户定的那六个：1 CPU / 2 Vulkan / 3 GLES / 4 内置视口 / 5 光栅化 / 6 光线追踪。
    #[test]
    fn keys_are_the_six_user_defined_ones() {
        let keys = Keymap::DEFAULT;
        assert_eq!(
            keys.entries(),
            [
                (Key::Digit1, Shortcut::Kind(Kind::Cpu)),
                (Key::Digit2, Shortcut::Kind(Kind::Vulkan)),
                (Key::Digit3, Shortcut::Kind(Kind::Gles)),
                (Key::Digit4, Shortcut::Choice(Choice::Viewport)),
                (Key::Digit5, Shortcut::Choice(Choice::Raster)),
                (Key::Digit6, Shortcut::Choice(Choice::Raytrace)),
            ]
        );
        for &(key, sc) in &keys.entries() {
            assert_eq!(keys.action_of(key), Some(sc), "{key:?} 查回来要一致");
        }
        assert_eq!(keys.action_of(Key::Digit0), None, "不归货架的键要安静跳过");
        assert_eq!(keys.action_of(Key::KeyR), None);
    }

    /// 切换器：1/2/3 改执行链、4/5/6 改渲染器；重复按同一键返回 `None`（不重建、不刷日志）。
    #[test]
    fn press_switches_kind_and_choice_and_reports_only_real_changes() {
        let mut sw = Switch::new(Choice::Viewport, Kind::Cpu);

        assert_eq!(
            sw.press(Key::Digit4),
            None,
            "已经是内置视口，再按 4 不算改动"
        );
        assert_eq!(
            sw.press(Key::Digit5),
            Some(Shortcut::Choice(Choice::Raster))
        );
        assert_eq!(sw.choice(), Choice::Raster);
        assert_eq!(sw.kind(), Kind::Cpu, "4/5/6 只动渲染器，不动执行链");

        assert_eq!(
            sw.press(Key::Digit6),
            Some(Shortcut::Choice(Choice::Raytrace))
        );
        assert_eq!(sw.choice(), Choice::Raytrace);

        assert_eq!(sw.press(Key::Digit2), Some(Shortcut::Kind(Kind::Vulkan)));
        assert_eq!(sw.kind(), Kind::Vulkan);
        assert_eq!(sw.choice(), Choice::Raytrace, "1/2/3 只动执行链，不动渲染器");

        assert_eq!(sw.press(Key::Digit2), None);
        assert_eq!(sw.press(Key::KeyR), None);
        assert_eq!(sw.kind(), Kind::Vulkan, "不认识的键不许改状态");
        assert_eq!(sw.choice(), Choice::Raytrace);
    }

    /// `pump` 走整张键位表：这一帧按下哪几个键就生效哪几个，不认识的键不动。
    #[test]
    fn pump_applies_every_pressed_key_of_the_keymap() {
        let mut sw = Switch::new(Choice::Viewport, Kind::Cpu);
        let changed = sw.pump(|k| matches!(k, Key::Digit3 | Key::Digit6 | Key::KeyQ));
        assert_eq!(
            changed,
            vec![
                Shortcut::Kind(Kind::Gles),
                Shortcut::Choice(Choice::Raytrace)
            ]
        );
        assert_eq!(sw.kind(), Kind::Gles);
        assert_eq!(sw.choice(), Choice::Raytrace);
        // 一个键都没按：什么都不动。
        assert!(sw.pump(|_| false).is_empty());
    }

    /// 宿主只接了两台时：第三台的键被忽略，不许切到画不出来的档上。
    #[test]
    fn unsupported_renderer_is_ignored() {
        const TWO: [Choice; 2] = [Choice::Viewport, Choice::Raytrace];
        let mut sw = Switch::with(Choice::Viewport, Kind::Cpu, &TWO, Keymap::DEFAULT);
        assert_eq!(sw.press(Key::Digit5), None, "没接光栅化那台，按 5 不动");
        assert_eq!(sw.choice(), Choice::Viewport);
        assert_eq!(sw.set_choice(Choice::Raster), None);
        assert_eq!(sw.press(Key::Digit6), Some(Shortcut::Choice(Choice::Raytrace)));
        assert_eq!(sw.choice(), Choice::Raytrace);
    }

    /// 读数卡两行字都由货架给：抬头跟渲染器（内置视口还跟显示模式）换，提示行跟键位表走。
    #[test]
    fn profile_and_hint_follow_the_switch_state() {
        let mut sw = Switch::new(Choice::Viewport, Kind::Cpu);
        assert_eq!(sw.profile(), geom23_demo_ui::perf::viewport("光照模式"));
        assert_eq!(sw.set_mode(Mode::Wire), Some(Mode::Wire));
        assert_eq!(sw.profile(), geom23_demo_ui::perf::viewport("线框模式"));

        sw.press(Key::Digit5);
        assert_eq!(sw.profile(), geom23_demo_ui::perf::RASTER);
        sw.press(Key::Digit6);
        assert_eq!(sw.profile(), geom23_demo_ui::perf::RAYTRACE);
    }

    /// 提示行把六个键的键帽与称呼都报出来，且分成两行（一行放不下六个）。
    #[test]
    fn hint_mentions_every_key_and_label_in_two_lines() {
        let hint = Keymap::DEFAULT.hint();
        let lines: Vec<&str> = hint.lines().collect();
        assert_eq!(lines.len(), 2, "六个键分两行：{hint:?}");
        for &(key, sc) in &Keymap::DEFAULT.entries() {
            assert!(
                hint.contains(&format!("{} {}", key_cap(key), sc.label())),
                "提示行漏了 {} {}：{hint}",
                key_cap(key),
                sc.label()
            );
        }
    }

    /// 键位可配置：改绑一个键，切换与提示行都按新表走；撞到别的动作时两者对调。
    #[test]
    fn keymap_is_configurable_and_rebinding_swaps_conflicts() {
        let mut keys = Keymap::DEFAULT;
        // 把「光栅化」改到 `R` 上：`R` 原来没主，直接换过去。
        let old = keys.rebind(Shortcut::Choice(Choice::Raster), Key::KeyR);
        assert_eq!(old, Key::Digit5);
        assert_eq!(keys.action_of(Key::KeyR), Some(Shortcut::Choice(Choice::Raster)));
        assert_eq!(keys.action_of(Key::Digit5), None);

        // 再把它改到 `1`（CPU 的键）上：两个动作对调，不留重复键。
        let old = keys.rebind(Shortcut::Choice(Choice::Raster), Key::Digit1);
        assert_eq!(old, Key::KeyR);
        assert_eq!(keys.action_of(Key::Digit1), Some(Shortcut::Choice(Choice::Raster)));
        assert_eq!(keys.action_of(Key::KeyR), Some(Shortcut::Kind(Kind::Cpu)));

        // 交给切换器：新键立刻生效，提示行也跟着换成新键帽。
        let mut sw = Switch::new(Choice::Viewport, Kind::Gles);
        sw.set_keys(keys);
        assert_eq!(sw.hint(), sw.keys().hint());
        assert!(sw.hint().contains("1 光栅化"), "{}", sw.hint());
        assert_eq!(sw.press(Key::Digit1), Some(Shortcut::Choice(Choice::Raster)));
        assert_eq!(sw.choice(), Choice::Raster);
        assert_eq!(sw.press(Key::KeyR), Some(Shortcut::Kind(Kind::Cpu)));
        assert_eq!(sw.kind(), Kind::Cpu);
    }
}
