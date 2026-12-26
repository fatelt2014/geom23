// 代码风格鸿蒙化
// USD 未涉及：GPU 内核的告警码与轻量告警输出（迁自 V2 `geom23::core::diag`）。
//! 是什么：非致命告警的码、级别与输出口。
//! 口径：`emit` 只打一条 stderr 告警，不改写任何渲染结果；契约 `diagnostics::Diagnostics`
//! 的指标计数归上层性能面板，本模块只负责「哪里不合规但继续干活」的提示。

/// 告警码（按 V2 分段：图形设备段 `0x5xxx`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Code(u16);

impl Code {
    #[must_use]
    pub const fn new(v: u16) -> Self {
        Self(v)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// 告警级别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Notice,
    Warning,
    Error,
}

/// 一条告警。
#[derive(Clone, Debug)]
pub struct Warning {
    pub level: Level,
    pub code: Code,
    pub message: String,
}

impl Warning {
    #[must_use]
    pub fn new(level: Level, code: Code, message: impl Into<String>) -> Self {
        Self {
            level,
            code,
            message: message.into(),
        }
    }
}

use std::cell::RefCell;

thread_local! {
    static COLLECTED: RefCell<Vec<Warning>> = const { RefCell::new(Vec::new()) };
}

/// 发出一条非致命告警（不中断调用方，并按线程收集供测试核对）。
pub fn emit(warning: Warning) {
    eprintln!(
        "[geom23_gpu:{:?} 0x{:04X}] {}",
        warning.level,
        warning.code.get(),
        warning.message
    );
    COLLECTED.with(|slot| slot.borrow_mut().push(warning));
}

/// 清空当前线程的告警收集器（仅测试用）。
pub fn clear() {
    COLLECTED.with(|slot| slot.borrow_mut().clear());
}

/// 取走当前线程的告警收集器（仅测试用）。
#[must_use]
pub fn drain() -> Vec<Warning> {
    COLLECTED.with(|slot| slot.borrow_mut().drain(..).collect())
}
