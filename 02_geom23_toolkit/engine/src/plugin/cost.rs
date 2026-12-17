// USD 符合性待核：未过契约 §21 三闸
//! 是什么：插件成本契约——清单申报 draw / upload / alloc 三项开销上限，实测读数越界由面板点名。
//! 参数和返回：[`CostBudget`]（申报）；[`CostReading`]（实测）；[`CostViolation`]；[`Contract::check`]。
//! 一般用法：插件在清单里填预算；内核每帧把实测读数喂给 [`Contract::check`]，越界条目进报告。
//! 用在：engine 插件面板的「越界点名」。
//!
//! # 边界
//!
//! 本模块只做契约判定与点名报告；读数本身由 render 侧统计采集（A 组 `render/src/stats.rs`），
//! 这里不碰统计口径，也不直接读 GPU 计数器。

/// 三项开销预算（清单申报值；`u32::MAX` / `u64::MAX` 表示不设限）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostBudget {
    /// 一帧提交的绘制调用数上限。
    pub draw_calls: u32,
    /// 一帧上传的字节数上限（纹理 / 缓冲）。
    pub upload_bytes: u64,
    /// 驻留堆 / GPU 分配字节数上限。
    pub alloc_bytes: u64,
}

impl Default for CostBudget {
    fn default() -> Self {
        Self::unlimited()
    }
}

impl CostBudget {
    /// 三项都不设限（默认：插件不申报就不约束）。
    pub const fn unlimited() -> Self {
        Self {
            draw_calls: u32::MAX,
            upload_bytes: u64::MAX,
            alloc_bytes: u64::MAX,
        }
    }

    pub const fn new(draw_calls: u32, upload_bytes: u64, alloc_bytes: u64) -> Self {
        Self {
            draw_calls,
            upload_bytes,
            alloc_bytes,
        }
    }
}

/// 一帧实测读数（render 侧采集后按插件归组喂进来）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CostReading {
    pub draw_calls: u32,
    pub upload_bytes: u64,
    pub alloc_bytes: u64,
}

/// 一项越界记录：哪项、申报多少、实测多少。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CostViolation {
    /// 插件 id（字符串回传，面板点名用）。
    pub plugin: String,
    pub metric: CostMetric,
    pub budget: u64,
    pub observed: u64,
}

/// 三项可申报的开销类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostMetric {
    DrawCalls,
    UploadBytes,
    AllocBytes,
}

impl CostMetric {
    pub fn label(self) -> &'static str {
        match self {
            CostMetric::DrawCalls => "draw",
            CostMetric::UploadBytes => "upload",
            CostMetric::AllocBytes => "alloc",
        }
    }
}

/// 契约判定：把清单预算与实测读数逐项对照。
#[derive(Clone, Copy, Debug, Default)]
pub struct Contract;

impl Contract {
    /// 对照一个插件的预算与读数；返回全部越界项（空 = 合规）。
    pub fn check(plugin: &str, budget: &CostBudget, observed: &CostReading) -> Vec<CostViolation> {
        let mut violations = Vec::new();
        if observed.draw_calls as u64 > budget.draw_calls as u64 {
            violations.push(CostViolation {
                plugin: plugin.to_string(),
                metric: CostMetric::DrawCalls,
                budget: budget.draw_calls as u64,
                observed: observed.draw_calls as u64,
            });
        }
        if observed.upload_bytes > budget.upload_bytes {
            violations.push(CostViolation {
                plugin: plugin.to_string(),
                metric: CostMetric::UploadBytes,
                budget: budget.upload_bytes,
                observed: observed.upload_bytes,
            });
        }
        if observed.alloc_bytes > budget.alloc_bytes {
            violations.push(CostViolation {
                plugin: plugin.to_string(),
                metric: CostMetric::AllocBytes,
                budget: budget.alloc_bytes,
                observed: observed.alloc_bytes,
            });
        }
        violations
    }

    /// 批量判定：汇总所有插件的越界记录（面板点名列表）。
    pub fn check_all(
        entries: impl IntoIterator<Item = (String, CostBudget, CostReading)>,
    ) -> Vec<CostViolation> {
        entries
            .into_iter()
            .flat_map(|(plugin, budget, observed)| Self::check(&plugin, &budget, &observed))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_budget_reports_nothing() {
        let budget = CostBudget::new(100, 4096, 1024 * 1024);
        let observed = CostReading {
            draw_calls: 80,
            upload_bytes: 3000,
            alloc_bytes: 512 * 1024,
        };
        assert!(Contract::check("demo.ok", &budget, &observed).is_empty());
    }

    #[test]
    fn over_budget_plugin_is_named_per_metric() {
        let budget = CostBudget::new(100, 4096, 1024 * 1024);
        let observed = CostReading {
            draw_calls: 120,
            upload_bytes: 8000,
            alloc_bytes: 2 * 1024 * 1024,
        };
        let violations = Contract::check("demo.heavy", &budget, &observed);
        assert_eq!(violations.len(), 3);
        assert!(violations.iter().all(|v| v.plugin == "demo.heavy"));
        assert!(violations.iter().any(|v| v.metric == CostMetric::DrawCalls));
        assert!(violations.iter().any(|v| v.metric == CostMetric::UploadBytes));
        assert!(violations.iter().any(|v| v.metric == CostMetric::AllocBytes));
    }

    #[test]
    fn unlimited_budget_never_flags() {
        let budget = CostBudget::unlimited();
        let observed = CostReading {
            draw_calls: u32::MAX,
            upload_bytes: u64::MAX,
            alloc_bytes: u64::MAX,
        };
        assert!(Contract::check("demo.open", &budget, &observed).is_empty());
    }
}
