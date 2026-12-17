// USD 符合性待核：未过契约 §21 三闸
//! 是什么：最小案例的**按键表**——一个键改哪一处、改完报哪一句读数。壳里不再写按键分发。
//! 参数和返回：`apply(input, scene, switch, render_div)`，无返回。只碰三样东西：
//!   相机的方向偏好（`Rig`）、渲染器切换器（`shortcut::Switch`：执行链 + 渲染器）、
//!   壳自己的渲染比例（`render_div`）。
//! 一般用法：壳在指针那段之后调一次——
//! `keys::apply(&self.input, &mut self.scene, &mut self.switch, &mut self.render_div);`
//! 用在案例：`demo_mini`（本模块不属于 `00_scene` 的公共件，只有这一层壳用）。
//!
//! ## 为什么单独成文件，而不是留在 `shell.rs` 里当一个方法
//!
//! 壳（`shell.rs`）管的是「取场景 → 拼 `Plan` → 交渲染器 → 上屏」，改的是**这一帧的画面**；
//! 按键改的是**长期配置**（四路方向偏好、执行链档位、渲染器、渲染比例）——下一帧及以后都按新的跑。
//! 两类事放一起时，`pump` 会因为「顺手加一个键」越来越长，读的人也分不清一条 `if` 是在判输入
//! 还是在绑快捷键。单独成文件之后加键只动这里。
//!
//! ## 这里只做「键 → 入口」的映射，判断与计算一律不在本文件
//!
//! - 方向：翻的是 `Rig` 里那份 `NavPrefs`，怎么翻由 `02_camera/nav` 定，壳不翻符号；
//! - 执行链 / 渲染器：**键位表、切换状态与提示行全归渲染器货架 `geom23_pipeline::shortcut`**
//!   （`Switch::pump` 按 `1/2/3` 执行链、`4/5/6` 渲染器自己切），本文件只把按下的键交给它并打一句日志；
//!   装配 / 回落 / 不静默全在 `01_renderer` 里，本文件**不判断**「这台机器能不能上 GLES」；
//! - 渲染比例：只改壳自己的 `render_div`（键 `D`，循环 1 → 2 → 4）。
//!
//! 本文件也不碰指针、不碰选中：那是 `shell.rs` 的 `pump`。两处各改各的，互不串味。

use geom23_pipeline::shortcut::{Shortcut, Switch};
use geom23_platform::event::Key;

use super::MiniScene;
use crate::input::Input;

/// 分发这一帧按下的键。**只读输入状态，不回写输入**（`05_input::Input` 是唯一的事件维护点）。
///
/// 渲染器快捷键与读数卡上印的那两行（`Switch::hint()`：`1 CPU · 2 Vulkan · 3 GLES` /
/// `4 内置视口 · 5 光栅化 · 6 光线追踪`）同源——卡上写了就说明这几个键真的绑着，不许出现
/// 「提示印着、按下去没反应」。
pub(super) fn apply(
    input: &Input,
    scene: &mut MiniScene,
    switch: &mut Switch,
    render_div: &mut u32,
) {
    if input.key_pressed(Key::KeyR) {
        scene.rig_mut().reset();
    }
    // `V` / `H` / `T` / `Z`：翻一路方向。**这是用户偏好**（各家软件约定不一样），
    // 存在 `Rig` 里的一整份 `NavPrefs`；将来的设置面板从同一个入口进，
    // 这里只负责按键 → 切换 + 报一句读数。
    if input.key_pressed(Key::KeyV) {
        let now = scene.rig_mut().toggle_vertical_drag();
        println!("上下旋转方向：{}", now.label());
    }
    if input.key_pressed(Key::KeyH) {
        let mut prefs = scene.rig().prefs();
        prefs.yaw = prefs.yaw.flipped();
        scene.rig_mut().set_prefs(prefs);
        println!("水平旋转方向：{}", prefs.yaw.label());
    }
    if input.key_pressed(Key::KeyT) {
        let mut prefs = scene.rig().prefs();
        prefs.pan_x = prefs.pan_x.flipped();
        prefs.pan_y = prefs.pan_y.flipped();
        scene.rig_mut().set_prefs(prefs);
        println!("平移方向：横向 {} · 纵向 {}", prefs.pan_x.label(), prefs.pan_y.label());
    }
    if input.key_pressed(Key::KeyZ) {
        let mut prefs = scene.rig().prefs();
        prefs.zoom = prefs.zoom.flipped();
        scene.rig_mut().set_prefs(prefs);
        println!("缩放方向：{}", prefs.zoom.label());
    }
    // `P`：把相机当前的**全部**参数（几何 / 限位 / 手感 / 投影 / 方向）打一份，
    // 调试时不用猜「现在拖满屏转多少度、fov 是多少」。
    if input.key_pressed(Key::KeyP) {
        println!("相机参数：\n{}", scene.rig().params().summary());
    }
    // `D`：切**渲染比例**（追图分辨率 ÷ 这个数）。1 = 1:1、2 = 半分辨率、4 = 四分之一。
    // 键按住不放就循环：路径追踪越跑越稳，用户会想多看几档。
    if input.key_pressed(Key::KeyD) {
        *render_div = match *render_div {
            1 => 2,
            2 => 4,
            _ => 1,
        };
        println!(
            "渲染比例：1/{}（追图按显示分辨率的 1/{} 渲染）",
            render_div, render_div
        );
    }
    // `1`–`6`：键位表、切换与判定全归渲染器货架（`geom23_pipeline::shortcut::Switch`）——
    // `1/2/3` 换执行链（CPU / Vulkan / GLES），`4/5/6` 选渲染器（内置视口 / 光栅化 / 光线追踪）。
    // 档位没变就不动（`pump` 只报真改动）：重复按同一个键不该重建交换链、也不该刷日志。
    for sc in switch.pump(|k| input.key_pressed(k)) {
        match sc {
            // 只说「换了」：链到底能不能起来要看下一帧（追图那台的读数是上一次的结果，
            // 这里立刻读必然是「未初始化」）。所以那件事交给卡上的 `当前驱动 · 未出图`。
            Shortcut::Kind(k) => println!("执行链：{}", k.label()),
            Shortcut::Choice(c) => println!("渲染器：{}", c.label()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_pipeline::pick::Choice;
    use geom23_pipeline::viewport::Kind;
    use geom23_platform::event::{Event, KeyEvent, KeyState, Modifiers, PhysicalKey};

    /// 造一个「本帧按下了 `key`」的输入状态。
    fn pressed(key: Key) -> Input {
        let mut input = Input::new();
        input.pump(&[Event::Key(KeyEvent::new(
            key,
            PhysicalKey::Unidentified,
            KeyState::Pressed,
            Modifiers::default(),
        ))]);
        input
    }

    /// 数字键 `1`–`6` 真的走渲染器货架的切换器：`4/6` 换渲染器、`1/2/3` 换执行链，
    /// 本文件不自己判键位；`D` 仍归壳自己的渲染比例。键 `5`（货架光栅化）**不该生效**：
    /// §29 只有四条路径，本案例的切换器只接内置视口与光追。
    #[test]
    fn digit_keys_route_through_the_shelf_switch() {
        let (mut scene, _names) = MiniScene::new();
        let mut switch = Switch::with(
            Choice::Raytrace,
            Kind::Cpu,
            super::super::shell::SUPPORTED,
            geom23_pipeline::shortcut::Keymap::DEFAULT,
        );
        let mut div = 4u32;

        apply(&pressed(Key::Digit4), &mut scene, &mut switch, &mut div);
        assert_eq!(switch.choice(), Choice::Viewport);
        apply(&pressed(Key::Digit5), &mut scene, &mut switch, &mut div);
        assert_eq!(switch.choice(), Choice::Viewport, "§29 没有第五条纹路");
        apply(&pressed(Key::Digit6), &mut scene, &mut switch, &mut div);
        assert_eq!(switch.choice(), Choice::Raytrace);

        apply(&pressed(Key::Digit2), &mut scene, &mut switch, &mut div);
        assert_eq!(switch.kind(), Kind::Vulkan);
        assert_eq!(switch.choice(), Choice::Raytrace, "换链不动渲染器");

        apply(&pressed(Key::KeyD), &mut scene, &mut switch, &mut div);
        assert_eq!(div, 1, "D 切渲染比例：4 → 1");
    }
}
