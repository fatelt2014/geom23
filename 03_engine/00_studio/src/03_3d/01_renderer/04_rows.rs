// 代码风格鸿蒙化
// USD 未涉及：面板行清单只摊诊断读数，不碰 USD。
//! 3D 性能面板「渲染器」小节（`Runtime3d` 把 [`panel_rows`] 插在「执行链」行之后）：
//! 档位、迭代进度、诊断读数（`ROWS` 的 `99.诊断读数` 三行：`#rounds/#rays/#covered`）、
//! 弹射 / 轮盘赌起点、每帧预算、本轮耗时、降噪器。
//!
//! 读数全部来自 [`RenderStats`]（最近一次 `Renderer::step` 之后的真实值）；没跑过就印 `--`，
//! 不拿 0 冒充实测（与 `perf::Recorder::panel_rows` 同一口径）。

use crate::perf::{Row, Tone};
use crate::renderer::parameter;
use crate::renderer::{Choice, RenderStats};

/// 千分位数字（诊断行读数用）：排版唯一实现归 `crate::perf::format::thousands`。
use crate::perf::format::thousands as count;

/// 渲染器小节的行清单（第一行是弱化小标题「渲染器」）。
#[must_use]
pub fn panel_rows(stats: &RenderStats) -> Vec<Row> {
    let mut rows = vec![Row::label("渲染器").weak()];
    rows.push(Row::label("档位").value(stats.choice.name()));
    rows.push(Row::label("链上后端").value(stats.backend));
    match stats.choice {
        Choice::Raytrace => {
            if stats.rounds == 0 && stats.extent == (0, 0) {
                rows.push(Row::label("迭代").value("--"));
                rows.push(Row::label("累计采样").value("--"));
                rows.push(Row::label("累计射线").value("--"));
                rows.push(Row::label("覆盖像素").value("--"));
            } else {
                let mode = if stats.preview {
                    format!("{}×{} 预览", stats.extent.0, stats.extent.1)
                } else {
                    format!("{}×{}", stats.extent.0, stats.extent.1)
                };
                rows.push(Row::label("迭代").value(format!(
                    "{} / {} 轮（每轮 {} spp，{}）",
                    count(u64::from(stats.rounds)),
                    count(u64::from(stats.target_rounds)),
                    stats.spp,
                    mode
                )));
                rows.push(
                    Row::label("累计采样").value(format!("{} spp", count(stats.samples_total))),
                );
                rows.push(Row::label("累计射线").value(count(stats.rays)));
                rows.push(Row::label("覆盖像素").value(count(stats.covered)));
            }
            rows.push(
                Row::label("弹射 / 轮赌起点")
                    .value(format!("{} / {}", stats.bounces, stats.rr_start)),
            );
            rows.push(Row::label("每帧预算").value(format!("{:.0}ms", stats.budget_ms)));
            rows.push(Row::label("本轮耗时").value(format!(
                "{}ms（切片 {}ms）",
                fmt_ms(stats.last_frame_ms),
                fmt_ms(stats.last_round_ms)
            )));
        }
        Choice::Raster | Choice::Viewport => {
            if stats.triangles == 0 && stats.fragments == 0 && stats.last_frame_ms <= 0.0 {
                rows.push(Row::label("三角形").value("--"));
                rows.push(Row::label("覆盖像素").value("--"));
                rows.push(Row::label("本轮耗时").value("--"));
            } else {
                rows.push(Row::label("三角形").value(format!(
                    "{}（提交 {}）",
                    count(stats.triangles),
                    count(stats.triangles_drawn)
                )));
                rows.push(Row::label("片元").value(count(stats.fragments)));
                rows.push(Row::label("覆盖像素").value(count(stats.covered)));
                rows.push(
                    Row::label("本轮耗时").value(format!("{}ms", fmt_ms(stats.last_frame_ms))),
                );
            }
        }
    }
    rows.push(Row::label("降噪").value(stats.denoiser));
    rows.push(
        Row::label("参数表")
            .value("03_3d/01_renderer/01_parameter.rs")
            .weak(),
    );
    rows
}

/// 毫秒数保留一位小数（大数不加千分位，面板一行放得下）。
fn fmt_ms(value: f64) -> String {
    if value.is_finite() && value >= 0.0 {
        // `-0.0` 归一成 `0.0`（静态复用帧 steps 求和为空时会带符号零）。
        let value = if value == 0.0 { 0.0 } else { value };
        format!("{value:.1}")
    } else {
        "--".to_owned()
    }
}

/// 未接通的参数行（`ROWS` 里 `!is_wired` 的项）：给「以后接面板滑条」时列清单用。
#[must_use]
pub fn unwired_keys() -> Vec<&'static str> {
    parameter::ROWS
        .iter()
        .map(|row| row.0)
        .filter(|key| !parameter::is_wired(key))
        .collect()
}

/// 面板档位文字（弱化档给「参数表」「小标题」用）。
#[must_use]
pub const fn weak_tone() -> Tone {
    Tone::Weak
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(rows: &[Row]) -> Vec<String> {
        rows.iter().map(Row::text).collect()
    }

    #[test]
    fn format_one_thousands() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1_000), "1,000");
        assert_eq!(count(1_234_567), "1,234,567");
    }

    #[test]
    fn raytrace_rows_show_progress_and_diagnostics() {
        let stats = RenderStats {
            choice: Choice::Raytrace,
            chain: crate::renderer::Chain::Cpu,
            backend: "geom23_soft CPU 基线（原生）",
            extent: (960, 600),
            preview: false,
            rounds: 12,
            target_rounds: 1024,
            spp: 4,
            samples_total: 48,
            rays: 2_211_840_000,
            covered: 191_024,
            triangles: 12_800,
            triangles_drawn: 0,
            fragments: 0,
            converged: false,
            last_round_ms: 98.2,
            last_frame_ms: 101.4,
            denoiser: "none",
            bounces: 8,
            rr_start: 3,
            budget_ms: 12.0,
        };
        let lines = text(&panel_rows(&stats));
        assert_eq!(lines[0], "渲染器");
        assert!(lines.contains(&"档位：光线追踪".to_owned()));
        assert!(lines
            .iter()
            .any(|line| line.starts_with("迭代：12 / 1,024 轮（每轮 4 spp，960×600）")));
        assert!(lines.contains(&"累计采样：48 spp".to_owned()));
        assert!(lines.contains(&"累计射线：2,211,840,000".to_owned()));
        assert!(lines.contains(&"覆盖像素：191,024".to_owned()));
        assert!(lines.contains(&"弹射 / 轮赌起点：8 / 3".to_owned()));
        assert!(lines.contains(&"每帧预算：12ms".to_owned()));
        assert!(lines.contains(&"本轮耗时：101.4ms（切片 98.2ms）".to_owned()));
        assert!(lines.contains(&"降噪：none".to_owned()));
    }

    #[test]
    fn empty_stats_show_dashes_not_zeros() {
        let stats = RenderStats {
            choice: Choice::Raytrace,
            chain: crate::renderer::Chain::Cpu,
            backend: "geom23_soft CPU 基线（原生）",
            extent: (0, 0),
            preview: false,
            rounds: 0,
            target_rounds: 1024,
            spp: 4,
            samples_total: 0,
            rays: 0,
            covered: 0,
            triangles: 0,
            triangles_drawn: 0,
            fragments: 0,
            converged: false,
            last_round_ms: 0.0,
            last_frame_ms: 0.0,
            denoiser: "none",
            bounces: 8,
            rr_start: 3,
            budget_ms: 12.0,
        };
        let lines = text(&panel_rows(&stats));
        assert!(lines.contains(&"迭代：--".to_owned()));
        assert!(lines.contains(&"累计采样：--".to_owned()));
    }

    #[test]
    fn raster_rows_show_triangle_stats() {
        let stats = RenderStats {
            choice: Choice::Raster,
            chain: crate::renderer::Chain::Cpu,
            backend: "geom23_soft CPU 基线（原生）",
            extent: (960, 600),
            preview: false,
            rounds: 1,
            target_rounds: 1,
            spp: 1,
            samples_total: 1,
            rays: 0,
            covered: 190_000,
            triangles: 12_800,
            triangles_drawn: 6_350,
            fragments: 500_000,
            converged: true,
            last_round_ms: 41.0,
            last_frame_ms: 41.0,
            denoiser: "none",
            bounces: 8,
            rr_start: 3,
            budget_ms: 12.0,
        };
        let lines = text(&panel_rows(&stats));
        assert!(lines.contains(&"档位：光栅化".to_owned()));
        assert!(lines.contains(&"三角形：12,800（提交 6,350）".to_owned()));
        assert!(lines.contains(&"片元：500,000".to_owned()));
        assert!(lines.contains(&"覆盖像素：190,000".to_owned()));
    }

    #[test]
    fn viewport_rows_and_gpu_chain_fallback_are_reported_honestly() {
        let stats = RenderStats {
            choice: Choice::Viewport,
            chain: crate::renderer::Chain::Vulkan,
            backend: "geom23_gpu Vulkan 原生（SPIR-V 场景管线）",
            extent: (960, 600),
            preview: false,
            rounds: 1,
            target_rounds: 1,
            spp: 1,
            samples_total: 1,
            rays: 0,
            covered: 190_000,
            triangles: 12_800,
            triangles_drawn: 6_350,
            fragments: 500_000,
            converged: true,
            last_round_ms: 12.0,
            last_frame_ms: 12.0,
            denoiser: "none",
            bounces: 8,
            rr_start: 3,
            budget_ms: 12.0,
        };
        let lines = text(&panel_rows(&stats));
        assert!(lines.contains(&"档位：内置视口".to_owned()));
        assert!(lines
            .iter()
            .any(|line| line.contains("链上后端：geom23_gpu Vulkan 原生")));
        assert!(lines.contains(&"三角形：12,800（提交 6,350）".to_owned()));
    }

    #[test]
    fn unwired_keys_list_matches_parameter_table() {
        let unwired = unwired_keys();
        assert!(
            unwired.is_empty(),
            "全部可调行已接通，未接通清单应为空：{unwired:?}"
        );
        assert!(!unwired.contains(&"bounces"));
        assert_eq!(weak_tone(), Tone::Weak);
    }
}
