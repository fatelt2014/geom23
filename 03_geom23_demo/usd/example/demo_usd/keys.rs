// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范小案例的**按键表**——一个键改哪一处、改完报哪一句读数。壳里不再写按键分发。
//! 参数和返回：`apply(input, scene, view, switch, panel, owner, size) -> Option<String>`。只碰五样东西：
//!   机位（`Rig`）、执行链与显示模式（`BuiltinViewport`）、面板收起状态（`Panel`）、
//!   USD 文档导出 / 导入（`io_panel::export_via_picker` / `import_via_picker`，与面板两颗按钮
//!   同一个落地函数）。返回值 = 导出 / 导入 / 面板切换产生的状态行，壳拿它刷面板状态区；
//!   其它键不产生状态行（返回 `None`）。
//! 一般用法：壳在指针那段之后调一次——`if let Some(msg) = keys::apply(…) { … }`。
//! 用在案例：`demo_usd`（本模块不属于 crate 的公共件，只有这一层壳用）。
//!
//! ## 为什么单独成文件，而不是留在 `shell.rs` 里当一个方法
//!
//! 壳（`shell.rs`）管的是「取场景 → 拼 `Plan` → 交渲染器 → 上屏」，改的是**这一帧的画面**；
//! 按键改的是**长期配置**（机位复位、方向偏好、执行链档位）或一次性动作（导出 / 导入文档）——下一帧
//! 及以后都按新的跑。两类事放一起时，`pump` 会因为「顺手加一个键」越来越长，读的人也分不清
//! 一条 `if` 是在判输入还是在绑快捷键。单独成文件之后加键只动这里。
//!
//! ## 这里只做「键 → 入口」的映射，判断与计算一律不在本文件
//!
//! - 方向 / 复位：调 `Rig`，怎么翻由 `02_camera` 定，本文件不翻符号；
//! - 执行链 / 显示模式：只调 `BuiltinViewport::{set_kind, cycle_mode}`，装配 / 回落 / 不静默全在
//!   `01_renderer` 里，本文件**不判断**「这台机器能不能上 GLES」（判不了，也不该判）；
//! - 导出 / 导入：只调 `io_panel::{export_via_picker, import_via_picker}`（→ `DemoScene::{export_usda, import_usda}`），
//!   写出来的字节与人读的 `.usda` 由 `geom23_usd_io` 决定，键盘与面板按钮走同一个入口、
//!   都弹同一个系统文件夹选择框；
//! - 面板收起 / 展开：只调 `Panel::toggle_min`（界面状态，版式与命中区全归 `demo_ui`）。
//!
//! 本文件不碰指针：那是 `shell.rs` 的 `pump`。两处各改各的，互不串味。
//!
//! 键位与壳 `start()` 里印的那行提示是同一套：`R` 复位 · `T` 切显示模式 · `P` 打印相机参数 ·
//! `S` 导出 `.usda`（弹框选目录）· `I` 导入（弹框选目录）· `Tab` 收起 / 展开面板；
//! 数字键 `1`–`6` 归渲染器货架 `geom23_pipeline::shortcut::Switch`（`1/2/3` 执行链、`4/5/6` 渲染器，
//! 本案例只接了内置视口，按 `4` 选它、`5/6` 被忽略）。
//!
//! ## 为什么还要 `Tab`
//!
//! 面板的**标题条单击 = 收起整扇面板**（`demo_ui` 的既有交互）。用户想点「导出USD」时，
//! 指针若落在标题条上，面板当场收走，只剩屏幕底部一颗标签 —— 于是「导出 / 导入都点不动」。
//! 底部标签点得回来，但那要用户自己想到；`Tab` 给一条明路：**按一下，面板就回来了**。

use geom23_3d::loader::ModelFormat;
use geom23_demo_light::input::Input;
use geom23_demo_ui::Panel;
use geom23_pipeline::shortcut::{Shortcut, Switch};
use geom23_pipeline::viewport::BuiltinViewport;
use geom23_platform::dialogs;
use geom23_platform::event::Key;
use geom23_platform::window::NativeHandle;

use super::{io_panel, DemoScene};

/// 分发这一帧按下的键。**只读输入状态，不回写输入**（`05_input::Input` 是唯一的事件维护点）。
pub(super) fn apply(
    input: &Input,
    scene: &mut DemoScene,
    view: &mut BuiltinViewport,
    switch: &mut Switch,
    panel: &mut Panel,
    owner: NativeHandle,
    size: (u32, u32),
) -> Option<String> {
    let mut status = None;

    // `R`：机位复位（回到 `Rig::new` 那一组数）。
    if input.key_pressed(Key::KeyR) {
        scene.rig.reset();
    }
    // `T`：显示模式轮转（光照 → 纹理 → 线框 → 光照）。贴图在光照 / 纹理两档都能看到：
    // 光照档 = 逐顶点光照 × 贴图反照率，纹理档 = 贴图原色 × 基色因子（不吃灯）。
    if input.key_pressed(Key::KeyT) {
        let now = view.cycle_mode();
        // 显示模式变了：同步给切换器，读数卡抬头跟着换成「内置视口-<模式>」。
        switch.set_mode(now);
        println!("显示模式：{}", now.label());
    }
    // `P`：把相机当前的全部参数打一份，调试时不用猜「现在拖满屏转多少度、fov 是多少」。
    if input.key_pressed(Key::KeyP) {
        println!("相机参数：\n{}", scene.rig.params().summary());
    }
    // `S`：导出 —— 弹**系统文件夹选择框**选落点目录，再写 `.usda`。
    // 与面板「导出USD」按钮同一个落地函数——两处入口只留一份实现与一份文案。
    if input.key_pressed(Key::KeyS) {
        status = Some(io_panel::export_via_picker(
            scene,
            ModelFormat::Usd,
            size,
            owner,
            dialogs::pick_folder,
        ));
    }
    // `I`：导入 —— 弹**系统文件夹选择框**选目录，读那个目录里最新的 `.usda`。
    // 与面板「导入USD」按钮同一个落地函数——键与按钮只此一份实现与一份文案。
    if input.key_pressed(Key::KeyI) {
        status = Some(io_panel::import_via_picker(
            scene,
            ModelFormat::Usd,
            owner,
            dialogs::pick_folder,
        ));
    }
    // `Tab`：面板收起 / 展开。**给误点标题条一条明路**——面板的标题条单击就是收起
    // （`demo_ui` 的既有交互），收起后只剩屏幕底部一颗标签，两颗按钮就都点不到了。
    if input.key_pressed(Key::Tab) {
        panel.toggle_min();
        let msg = if panel.minimized {
            "面板已收起（按 Tab 展开，或点屏幕底部那颗标签）"
        } else {
            "面板已展开"
        };
        println!("{msg}");
        status = Some(msg.to_owned());
    }
    // `1`–`6`：渲染器货架的快捷键（`geom23_pipeline::shortcut::Switch`）——
    // `1/2/3` 换执行链（CPU / Vulkan / GLES），`4/5/6` 选渲染器（本案例只接了内置视口，按 `5` / `6` 被忽略）。
    // 档位没变就不动——重复按同一个键不该重建交换链，也不该再把读数卡刷一遍。
    for sc in switch.pump(|k| input.key_pressed(k)) {
        match sc {
            Shortcut::Kind(kind) => {
                view.set_kind(kind);
                // 只说「换了」：链到底能不能起来要看下一帧。那件事交给卡上的 `当前驱动 · 未出图`。
                println!("执行链：{}", kind.label());
            }
            Shortcut::Choice(choice) => println!("渲染器：{}", choice.label()),
        }
    }
    status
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

    /// 一套最小的运行件（场景 / 视口 / 切换器 / 面板）。
    fn rig() -> (DemoScene, BuiltinViewport, Switch, Panel) {
        (
            DemoScene::new(),
            BuiltinViewport::new(Kind::Cpu, (1, 1)),
            Switch::new(Choice::Viewport, Kind::Cpu),
            Panel::sized([0.0, 0.0], [370.0, 402.0]).expanded(),
        )
    }

    /// `Tab` 能把收起的面板展开、把展开的面板收起 —— 误点标题条之后有明路。
    ///
    /// 这条钉的是真问题：面板的**标题条单击 = 收起**（`demo_ui` 的既有交互），用户想点
    /// 「导出USD」若落在标题条上，面板就被收走，两颗按钮从此都点不动。
    #[test]
    fn tab_toggles_the_panel_so_a_minimized_one_can_be_brought_back() {
        let (mut scene, mut view, mut switch, mut panel) = rig();
        assert!(!panel.minimized, "起手是展开的");

        // 按一下 `Tab` → 收起，状态行说清怎么找回来。
        let msg = apply(
            &pressed(Key::Tab),
            &mut scene,
            &mut view,
            &mut switch,
            &mut panel,
            NativeHandle::None,
            (1280, 800),
        )
        .expect("Tab 要产生状态行");
        assert!(panel.minimized, "Tab 收起面板");
        assert!(msg.contains("Tab"), "状态行要写明怎么展开：{msg}");

        // 再按一下 → 展开，按钮又点得到了。
        apply(
            &pressed(Key::Tab),
            &mut scene,
            &mut view,
            &mut switch,
            &mut panel,
            NativeHandle::None,
            (1280, 800),
        );
        assert!(!panel.minimized, "再按一次 Tab 展开面板");
    }

    /// `S` / `I` 的落地不在这里自己写盘：键位只调 `io_panel::*_via_picker`。
    ///
    /// 这条**故意不按 S / I**：那两个键会真的弹系统文件夹框（模态），测试机上没人点就会把
    /// 测试挂死。可注入 picker 的那一侧已由 `io_panel::tests` 覆盖（含「取消不动场景」），
    /// 这里改钉另一件同样要紧的事：**没按键的帧不许产生状态行**（否则壳每帧刷一句）。
    #[test]
    fn a_frame_without_keys_says_nothing() {
        let (mut scene, mut view, mut switch, mut panel) = rig();
        let got = apply(
            &Input::new(),
            &mut scene,
            &mut view,
            &mut switch,
            &mut panel,
            NativeHandle::None,
            (1280, 800),
        );
        assert_eq!(got, None, "没按键就不该有状态行");
        assert!(!panel.minimized, "没按键也不许动面板");
    }
}
