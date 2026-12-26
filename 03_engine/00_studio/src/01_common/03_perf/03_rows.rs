// 代码风格鸿蒙化
// USD 未涉及：二维性能面板的清单页——只回答「统计什么数据、怎么展示」（标签、单位、档位）。
//! 二维面板的清单页：把账本里的读数摊成 [`Row`]（标签 + 本帧读数 + 档位）。
//!
//! 迁自 V2 `02_engine/perf/src/2d.rs`（`Recorder` 薄壳 + `panel_rows`，行顺序 / 标签 / 单位逐条同形）。
//! - [`Recorder`]：二维统计账本（[`Ledger`] 的薄壳，方法经 `Deref` 直通；案例与引擎写 `Recorder`）；
//! - [`Recorder::panel_rows`]：固定顺序的行清单（缺数印 `--`，不拿 0 冒充实测）；
//! - [`Row`] / [`Tone`]：一行文字 = 固定标签 + 本帧读数，档位决定文字亮度（正文白 70% / 提示白 40%，
//!   与 V2 `geom23_platform::hud::Tone` 同口径）。
//!
//! 版面（距视口左上 2 pt、宽 350 pt、12 pt 字、行距 24 pt、滚轮滚动）在 [`super::panel`]。

use std::ops::{Deref, DerefMut};

use crate::perf::format::{bytes, fps, ms};
use crate::perf::stats::{Ledger, Scene};

/// 一行的展示档位（亮度）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// 正文读数（白 70%）。
    #[default]
    Strong,
    /// 提示、小标题（白 40%）。
    Weak,
}

/// 面板的一行：固定标签（冒号左边）+ 读数（冒号右边）；`value` 为空时整行只有标签。
#[derive(Clone, Debug, Default)]
pub struct Row {
    /// 固定文字（冒号左边）。
    pub label: String,
    /// 本帧读数（冒号右边）；空串 = 这一行只有固定文字（标题 / 小标题）。
    pub value: String,
    /// 展示档位。
    pub tone: Tone,
}

impl Row {
    /// 只有固定文字的一行（标题 / 小标题），默认正文档。
    #[must_use]
    pub fn label(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            tone: Tone::Strong,
        }
    }

    /// 接上本帧读数。
    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    /// 走提示档（白 40%）。
    #[must_use]
    pub fn weak(mut self) -> Self {
        self.tone = Tone::Weak;
        self
    }

    /// 整行文字：有读数拼成 `标签：读数`，没有就是标签本身。
    #[must_use]
    pub fn text(&self) -> String {
        if self.value.is_empty() {
            self.label.clone()
        } else {
            format!("{}：{}", self.label, self.value)
        }
    }
}

/// 二维统计账本（[`Ledger`] 的薄壳，方法经 `Deref` 直通）。
#[derive(Debug, Default)]
pub struct Recorder(pub Ledger);

impl Recorder {
    /// 新账本（从此刻开始计「启动到首帧」）。
    #[must_use]
    pub fn new() -> Self {
        Self(Ledger::new())
    }
}

impl Deref for Recorder {
    type Target = Ledger;

    fn deref(&self) -> &Ledger {
        &self.0
    }
}

impl DerefMut for Recorder {
    fn deref_mut(&mut self) -> &mut Ledger {
        &mut self.0
    }
}

impl Recorder {
    /// 面板要交的清单（固定顺序；缺数印 `--`，绝不拿 0 冒充实测）。
    #[must_use]
    pub fn panel_rows(&self) -> Vec<Row> {
        let frame = self.frame_dist();
        let render = self.render_dist();
        let inter = self.interaction_dist();
        let budget = self.budget_ms();

        let fps_text = fps(self.fps());
        let gpu_text = self
            .gpu_pct()
            .map(|v| format!("{v:.0}%"))
            .unwrap_or_else(|| "--".to_owned());

        let mut rows = vec![Row::label("性能参数")];
        rows.push(Row::label("执行链").value(self.chain_line().unwrap_or("--").to_owned()));
        // 帧率 + 帧时间分布（P50 / P95 / P99 / 最大）与掉帧 / 卡顿。
        if let Some(frame) = frame {
            rows.push(
                Row::label("FPS").value(format!("{fps_text} ｜ 平均帧间隔：{}ms", ms(frame.avg))),
            );
            rows.push(Row::label("帧时间 P50").value(format!("{}ms", ms(frame.p50))));
            rows.push(Row::label("帧时间 P95").value(format!("{}ms", ms(frame.p95))));
            rows.push(Row::label("帧时间 P99").value(format!("{}ms", ms(frame.p99))));
            rows.push(Row::label("帧时间 最大").value(format!("{}ms", ms(frame.max))));
            rows.push(Row::label("窗口样本").value(format!("{} 帧", frame.count)));
            rows.push(
                Row::label(format!("掉帧（>{budget:.1}ms）")).value(format!("{} 帧", self.drops())),
            );
            rows.push(Row::label("卡顿").value(format!("{} 段", self.hitches())));
        } else {
            rows.push(Row::label("FPS").value("-- ｜ 平均帧间隔：--"));
            rows.push(Row::label("帧时间 P50").value("--"));
            rows.push(Row::label("帧时间 P95").value("--"));
            rows.push(Row::label("帧时间 P99").value("--"));
            rows.push(Row::label("帧时间 最大").value("--"));
            rows.push(Row::label("窗口样本").value("0 帧"));
            rows.push(Row::label(format!("掉帧（>{budget:.1}ms）")).value("--"));
            rows.push(Row::label("卡顿").value("--"));
        }

        // 启动到首帧。
        rows.push(match self.startup_ms() {
            Some(v) => Row::label("启动到首帧").value(format!("{}ms", ms(v))),
            None => Row::label("启动到首帧").value("--"),
        });

        // 交互响应延迟分布（点击 / 拖拽 / 缩放后到界面反馈）。
        let inter_row = |label: &'static str, value: f32| match inter {
            Some(_) => Row::label(label).value(format!("{}ms", ms(value))),
            None => Row::label(label).value("--"),
        };
        rows.push(inter_row("交互响应 P50", inter.map_or(0.0, |d| d.p50)));
        rows.push(inter_row("交互响应 P95", inter.map_or(0.0, |d| d.p95)));
        rows.push(inter_row("交互响应 P99", inter.map_or(0.0, |d| d.p99)));

        // 占用：CPU / GPU 同行，内存（CPU）/（GPU）各一行。
        let cpu_text = self
            .cpu_pct()
            .map(|v| format!("{v:.0}%"))
            .unwrap_or_else(|| "--".to_owned());
        rows.push(Row::label("CPU").value(format!("{cpu_text} ｜ GPU：{gpu_text}")));
        rows.push(
            Row::label("内存（CPU）").value(
                self.rss_bytes()
                    .map(|b| format!("{:.1} MB", b as f64 / 1_048_576.0))
                    .unwrap_or_else(|| "--".to_owned()),
            ),
        );
        rows.push(
            Row::label("内存（GPU）").value(
                self.vram_bytes()
                    .map(bytes)
                    .unwrap_or_else(|| "--".to_owned()),
            ),
        );
        if self.avg_alloc_bytes() == 0 && self.last_alloc_bytes() == 0 {
            rows.push(Row::label("每帧分配").value("--"));
            rows.push(Row::label("每帧分配（窗口均值）").value("--"));
        } else {
            rows.push(Row::label("每帧分配").value(bytes(self.last_alloc_bytes())));
            rows.push(Row::label("每帧分配（窗口均值）").value(bytes(self.avg_alloc_bytes())));
        }

        // 渲染耗时分布（合成 + 面板落笔）。
        let render_row = |label: &'static str, value: f32| match render {
            Some(_) => Row::label(label).value(format!("{}ms", ms(value))),
            None => Row::label(label).value("--"),
        };
        rows.push(render_row("渲染耗时 P50", render.map_or(0.0, |d| d.p50)));
        rows.push(render_row("渲染耗时 P95", render.map_or(0.0, |d| d.p95)));
        rows.push(render_row("渲染耗时 P99", render.map_or(0.0, |d| d.p99)));

        // 渲染步骤耗时（最近渲染帧）：每行最多两步、最多展示 12 步。
        let steps = self.steps();
        if steps.is_empty() {
            rows.push(Row::label("渲染步骤").value("--"));
        } else {
            rows.push(Row::label("渲染步骤（最近渲染帧）").weak());
            let shown = &steps[..steps.len().min(12)];
            for pair in shown.chunks(2) {
                let line = pair
                    .iter()
                    .map(|s| {
                        let mark = if s.ok { "" } else { "[失败] " };
                        format!("{mark}{} {:.2}ms", s.name, s.ms)
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                rows.push(Row::label(line));
            }
        }

        // 分场景帧时间：小标题走提示档（白 40%），每个场景一行 P50 / P95 / P99。
        rows.push(Row::label("分场景帧时间（P50 / P95 / P99）").weak());
        for scene in Scene::ALL {
            let dist = self
                .scene_dist(scene)
                .map(|d| format!("{} / {} / {} ms", ms(d.p50), ms(d.p95), ms(d.p99)));
            rows.push(
                Row::label(format!("场景 {}", scene.name()))
                    .value(dist.unwrap_or_else(|| "-- / -- / --".to_owned())),
            );
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf::stats::{FrameSample, StepRow};

    #[test]
    fn empty_ledger_shows_dashes_not_zeros() {
        let recorder = Recorder::new();
        let rows = recorder.panel_rows();
        let text: Vec<String> = rows.iter().map(Row::text).collect();
        assert_eq!(text[0], "性能参数");
        assert!(text.contains(&"执行链：--".to_owned()));
        assert!(text.iter().any(|line| line == "FPS：-- ｜ 平均帧间隔：--"));
        assert!(text.iter().any(|line| line == "帧时间 P50：--"));
        assert!(text.iter().any(|line| line == "交互响应 P50：--"));
        assert!(text.iter().any(|line| line == "CPU：-- ｜ GPU：--"));
        assert!(text.iter().any(|line| line == "渲染步骤：--"));
        assert!(text.iter().any(|line| line == "场景 空闲：-- / -- / --"));
    }

    #[test]
    fn rows_show_numbers_after_samples() {
        let mut recorder = Recorder::new();
        recorder.set_chain_line("CPU 软件合成");
        recorder.submit(FrameSample {
            scene: crate::perf::stats::Scene::Idle,
            frame_ms: 20.0,
            render_ms: 10.0,
            interaction_ms: Some(5.0),
            alloc_bytes: 2048,
        });
        recorder.set_steps(vec![
            StepRow {
                name: "05 合成".to_owned(),
                ms: 12.5,
                ok: true,
            },
            StepRow {
                name: "06 编码 sRGB".to_owned(),
                ms: 3.25,
                ok: false,
            },
        ]);
        let rows = recorder.panel_rows();
        let text: Vec<String> = rows.iter().map(Row::text).collect();
        assert!(text.contains(&"执行链：CPU 软件合成".to_owned()));
        assert!(text.iter().any(|line| line.starts_with("FPS：50.0")));
        assert!(text.contains(&"帧时间 最大：20.0ms".to_owned()));
        assert!(text.contains(&"掉帧（>16.7ms）：1 帧".to_owned()));
        assert!(text.contains(&"交互响应 P50：5.0ms".to_owned()));
        assert!(text.iter().any(|line| line == "每帧分配：2.0 KB"));
        assert!(text.contains(&"渲染耗时 P50：10.0ms".to_owned()));
        assert!(text.contains(&"05 合成 12.50ms · [失败] 06 编码 sRGB 3.25ms".to_owned()));
        assert!(text.contains(&"场景 空闲：20.0 / 20.0 / 20.0 ms".to_owned()));
    }

    #[test]
    fn weak_rows_and_labels_render_as_expected() {
        assert_eq!(Row::label("小标题").weak().text(), "小标题");
        assert_eq!(Row::label("A").value("1").text(), "A：1");
        assert_eq!(Row::label("A").weak().tone, Tone::Weak);
        assert_eq!(Row::default().tone, Tone::Strong);
    }
}
