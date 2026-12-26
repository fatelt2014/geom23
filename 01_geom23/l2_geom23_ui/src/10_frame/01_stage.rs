// 代码风格鸿蒙化：模块说明、命名和错误口径按鸿蒙 Rust 工程约定维护。
//! 阶段登记（看板 `## geom23_ui · stage 端口待内核适配` 裁定 ③「契约先行」的 UI 侧落地）。
//!
//! 端口三件套 [`StageRegistrar`] / [`StageTick`] / [`StageWork`] 的真值已上收契约
//! `geom23_contracts::frame`（四库共用同一口径），本模块只做再导出并固定 UI 的两段登记：
//! - **布局**（测 + 摆）挂 `StageKind::Layout`，work 名 [`LAYOUT_WORK`]；
//! - **录制**（组件树 → [`crate::display_list::DisplayList`]）挂 `StageKind::Composite`，
//!   work 名 [`COMPOSITE_WORK`]。
//!
//! 本层是 l2，**不依赖内核**（`l3_geom23_kernel` 在上）：内核的 `Scheduler` / `FrameDriver`
//! 实现契约 `frame::StageRegistrar`（把内核 `FrameContext` 的帧号 / 时间折成契约
//! [`StageTick`]），本层只把自己的两段 work 经 [`register`] 交进去。
//!
//! 为什么 work 体由调用方给：组件树、主题、绘制列表都归应用壳持有（本层没有全局单例），
//! 本层只固定「叫什么名、挂哪个阶段、先后怎么排」，body 由持有者写。
//!
//! 两段都必须 `Send`：内核可能把 work 投线程池（`kernel.md` §8）；
//! 跨线程共享状态由 body 自己用等价手段保证，本层不给共享句柄。

use geom23_contracts::error::Result;
use geom23_contracts::frame::StageKind;

pub use geom23_contracts::frame::{StageRegistrar, StageTick, StageWork};

/// 布局阶段（测 + 摆）。
pub const LAYOUT_STAGE: StageKind = StageKind::Layout;

/// 录制阶段（组件树 → 绘制列表，合成前的准备）。
pub const COMPOSITE_STAGE: StageKind = StageKind::Composite;

/// 布局 work 名。
pub const LAYOUT_WORK: &str = "ui.layout";

/// 录制 work 名。
pub const COMPOSITE_WORK: &str = "ui.composite";

/// 把 UI 的布局 / 录制两段 work 登记进调度器（契约 `frame::StageRegistrar`）；返回登记的名字，
/// 顺序即执行阶段顺序。
///
/// 同名已存在时的口径由登记方定义（内核是 `DuplicateWork` 错误），本层只负责上抛。
/// 阶段先后由契约 `StageKind` 的顺序保证，故 `deps` 留空——同阶段内若有新增 work 再填。
///
/// # Errors
///
/// 登记方报错时原样返回（如撞名）。
pub fn register(
    registrar: &mut dyn StageRegistrar,
    layout: StageWork,
    composite: StageWork,
) -> Result<[&'static str; 2]> {
    registrar.register(LAYOUT_STAGE, LAYOUT_WORK, &[], layout)?;
    registrar.register(COMPOSITE_STAGE, COMPOSITE_WORK, &[], composite)?;
    Ok([LAYOUT_WORK, COMPOSITE_WORK])
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::error::ContractError;

    /// 记录登记、可回放 work 的假登记方（冒烟用）。
    #[derive(Default)]
    struct Recorder {
        items: Vec<(StageKind, &'static str, &'static [&'static str])>,
        works: Vec<StageWork>,
    }

    impl StageRegistrar for Recorder {
        fn register(
            &mut self,
            stage: StageKind,
            name: &'static str,
            deps: &'static [&'static str],
            mut work: StageWork,
        ) -> Result<()> {
            if self.items.iter().any(|(_, existing, _)| *existing == name) {
                return Err(ContractError::Unsupported("同名 work 重复登记"));
            }
            // 冒烟：登记时先跑一次，确认 body 能被调度器调到。
            work(&StageTick::default())?;
            self.items.push((stage, name, deps));
            self.works.push(work);
            Ok(())
        }
    }

    #[test]
    fn both_stages_are_registered_in_order_with_their_names() {
        let mut registrar = Recorder::default();
        let names = register(&mut registrar, Box::new(|_| Ok(())), Box::new(|_| Ok(()))).unwrap();
        assert_eq!(names, [LAYOUT_WORK, COMPOSITE_WORK]);
        assert_eq!(
            registrar.items,
            vec![
                (StageKind::Layout, LAYOUT_WORK, &[][..]),
                (StageKind::Composite, COMPOSITE_WORK, &[][..]),
            ],
            "布局先于录制，且各自挂到契约 StageKind 上"
        );
        assert_eq!(LAYOUT_STAGE, StageKind::Layout);
        assert_eq!(COMPOSITE_STAGE, StageKind::Composite);
    }

    #[test]
    fn work_bodies_get_the_tick_and_errors_propagate() {
        let mut registrar = Recorder::default();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<StageTick>::new()));
        let probe = seen.clone();
        let error = register(
            &mut registrar,
            Box::new(move |tick| {
                probe.lock().unwrap().push(*tick);
                Err(ContractError::Unsupported("布局缺主题"))
            }),
            Box::new(|_| Ok(())),
        )
        .expect_err("登记期的冒烟失败要上抛");
        assert!(matches!(error, ContractError::Unsupported("布局缺主题")));
        assert_eq!(
            *seen.lock().unwrap(),
            vec![StageTick::default()],
            "body 收到的是调度器给的快照"
        );
    }

    #[test]
    fn tick_is_the_contract_snapshot() {
        // 契约先行：本层再导出的 `StageTick` 就是契约类型本身（不是本层的第二份定义）。
        assert_eq!(
            core::any::type_name::<StageTick>(),
            "geom23_contracts::frame::StageTick"
        );
        fn assert_send<T: Send>() {}
        assert_send::<StageTick>();
        let tick = StageTick {
            frame_index: 7,
            time: 0.25,
        };
        assert_eq!((tick.frame_index, tick.time), (7, 0.25));
        assert_eq!(
            StageTick::default(),
            StageTick {
                frame_index: 0,
                time: 0.0
            }
        );
    }
}
