//! 按编译好的顺序执行 pass，并逐 pass 报耗时（`渲染器内核.md` §4、契约 `diagnostics` 口径）。
//!
//! 内核只执行不决策（契约 `frame`）：这里不判断「该不该跑」，只照着 `Graph::compile` 的
//! 顺序跑，并把每个 pass 的毫秒数攒成一张表交给性能面（step_log / 性能面板同一份读数）。

use std::time::Instant;

use geom23_contracts::error::Result;

use crate::error::RenderError;
use crate::graph::{Graph, PassId};
use crate::pass::PassDesc;

/// 单个 pass 的执行体：各渲染器实现，图只管顺序。
pub trait PassExecutor {
    /// 跑一个 pass；失败立刻中断本帧（不吞错）。
    fn execute(&mut self, pass: &PassDesc) -> Result<()>;
}

/// 一个 pass 的耗时读数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassTiming {
    /// pass 名，与图内一致。
    pub name: &'static str,
    /// 耗时，毫秒。
    pub elapsed_ms: f64,
}

/// 按 `order` 依次执行，返回逐 pass 耗时。
///
/// `order` 必须来自同一个 [`Graph`] 的 [`Graph::compile`]；`PassId` 越界视为
/// [`RenderError::MissingPass`]（说明图在编译后被改过，属于使用错误）。
pub fn execute(
    executor: &mut dyn PassExecutor,
    graph: &Graph,
    order: &[PassId],
) -> Result<Vec<PassTiming>> {
    let mut timings = Vec::with_capacity(order.len());
    for id in order {
        let Some(pass) = graph.pass(*id) else {
            return Err(RenderError::MissingPass(format!("pass #{}", id.0)).into());
        };
        let start = Instant::now();
        executor.execute(pass)?;
        timings.push(PassTiming {
            name: pass.name,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        });
    }
    Ok(timings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::PassKind;

    #[derive(Default)]
    struct Recorder {
        seen: Vec<&'static str>,
        fail_at: Option<&'static str>,
    }

    impl PassExecutor for Recorder {
        fn execute(&mut self, pass: &PassDesc) -> Result<()> {
            if self.fail_at == Some(pass.name) {
                return Err(geom23_contracts::error::ContractError::Backend(
                    "boom".to_string(),
                ));
            }
            self.seen.push(pass.name);
            Ok(())
        }
    }

    #[test]
    fn execution_follows_compiled_order_and_reports_every_pass() {
        let mut graph = Graph::new();
        graph.add(PassDesc::new("3d.shading", PassKind::Shading).after("3d.shadow"));
        graph.add(PassDesc::new("3d.shadow", PassKind::Geometry));
        let order = graph.compile().unwrap();

        let mut recorder = Recorder::default();
        let timings = execute(&mut recorder, &graph, &order).unwrap();
        assert_eq!(recorder.seen, vec!["3d.shadow", "3d.shading"]);
        assert_eq!(timings.len(), 2);
        assert!(timings.iter().all(|timing| timing.elapsed_ms >= 0.0));
    }

    #[test]
    fn failure_stops_the_frame_and_is_not_swallowed() {
        let mut graph = Graph::new();
        graph.add(PassDesc::new("a", PassKind::Geometry));
        graph.add(PassDesc::new("b", PassKind::Composite));
        let order = graph.compile().unwrap();

        let mut recorder = Recorder {
            fail_at: Some("a"),
            ..Recorder::default()
        };
        let result = execute(&mut recorder, &graph, &order);
        assert!(result.is_err());
        assert!(recorder.seen.is_empty(), "失败后不再跑后面的 pass");
    }

    #[test]
    fn stale_pass_id_is_an_error_not_a_panic() {
        let mut graph = Graph::new();
        graph.add(PassDesc::new("a", PassKind::Geometry));
        let mut recorder = Recorder::default();
        let result = execute(&mut recorder, &graph, &[PassId(7)]);
        let error = result.unwrap_err();
        assert!(
            matches!(error, geom23_contracts::error::ContractError::Backend(message) if message.contains("pass #7")),
            "越界 pass 下标要报错并写清是哪一条"
        );
    }
}
