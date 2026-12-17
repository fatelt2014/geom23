// USD 符合性待核：未过契约 §21 三闸
//! 是什么：模型展示场景的**性能参数面板数据**——右上角「性能参数」一扇（`demo_ui::Perf`，
//!   全库唯一模板）：渲染器 / 帧率 / 占用 / 场景计数四组读数 + 底注键位。
//! 参数和返回：`perf(reading) -> Perf`（只填数，不排版）；`spec(frame, reading) -> PanelSpec`
//!   （本帧要显示什么，直接交给 `draw_panels`）。
//! 一般用法：壳 `ui()` 里 `let spec = ui::spec(frame, &reading);` → `Overlay::run` 画 → `Overlay::present` 贴。
//! 用在案例：`00_model/library/example`。
//!
//! 本文件**不画一个像素、不写一个坐标、不自己排一行读数**：窗壳、字号、行距、分隔线全在
//! `03_geom23_demo/demo_ui`；数字由壳从本帧真实统计里取（`Showcase` / 视口 / 覆盖层），
//! 这里只把数交给 `Perf`。案例自有读数走 `.extra()`，一行一个 `标签：值`。

use geom23_demo_ui::perf::{FrameLoad, Parts, RenderLoad};
use geom23_demo_ui::{PanelSpec, Perf};
use geom23_engine::app::Frame;

/// 本帧交给性能参数面板的全部数字（壳填，本文件只转手给 `Perf`）。
pub struct Reading<'a> {
    /// 当前渲染器（`Switch::profile()` 的规范名）。
    pub renderer: &'a str,
    /// 当前驱动（`perf::driver(..)` 归一后的 `CPU` / `GPU（Vulkan）` / `GPU（GLES）`）。
    pub driver: &'a str,
    /// 驱动行尾状态注（`· 未出图` / `· CPU 叠加`；空串 = 不加）。
    pub driver_note: &'a str,
    /// 渲染器 / 执行链的快捷键提示（`Switch::hint()`，一行一条）。
    pub hint: &'a str,
    /// 模型数量（不含场地：地台是场地，不是模型）。
    pub models: usize,
    /// 全精度总面数（不剔除、不降 LOD）。
    pub total_tris: u64,
    /// 本帧真正提交 / 进加速器的面数（或图元数）。
    pub drawn_tris: u64,
    /// 场景里的灯数（净值：`fold` 之后的表长）。
    pub lights: usize,
    /// `逻辑` 的再拆（场景 / 阴影 / 网格 / 面板）。
    pub parts: Parts,
    /// 窗口帧耗时中位数 / p99 / 卡顿次数。
    pub frame_load: FrameLoad,
    /// 案例自有读数（`标签：值`，一行一个）。
    pub extra: Vec<String>,
    /// 备注与快捷键（一条一行）。
    pub keys: Vec<String>,
}

/// 把读数摊成 `Perf`（纯数据，不碰像素、不碰 `Frame`；单测只测这一半）。
pub fn perf(r: &Reading<'_>) -> Perf {
    Perf::new(r.renderer, r.driver)
        // 本案例没接抗锯齿：默认印「关闭」——那是真话，不是缺省值。
        .aa("关闭")
        .driver_note(r.driver_note)
        .hint(r.hint)
        .counts(r.models, r.total_tris, r.drawn_tris)
        .lights(r.lights)
        .parts(r.parts)
        .frame_load(r.frame_load)
        // 渲染量三指标（GPU 时间 / draw call / 上传字节）的采集点还没接上，三格保持 `None`：
        // 印「未填数」，不退化成 0。
        .render_load(RenderLoad::default())
        .extra(r.extra.clone())
        .keys(r.keys.clone())
}

/// 本帧性能参数面板的全部内容（四组读数 + 底注，标题永远是 `perf::TITLE`）。
pub fn spec(frame: &Frame<'_>, r: &Reading<'_>) -> PanelSpec {
    perf(r).spec(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_demo_ui::perf::{self, Metrics};

    fn reading() -> Reading<'static> {
        Reading {
            renderer: perf::RASTER,
            driver: "CPU",
            driver_note: "",
            hint: "1 CPU · 2 Vulkan · 3 GLES",
            models: 17,
            total_tris: 12_345,
            drawn_tris: 12_000,
            lights: 2,
            parts: Parts {
                scene_ms: 0.4,
                shadow_ms: perf::SEGMENT_OFF,
                grid_ms: perf::SEGMENT_OFF,
                ui_ms: 0.2,
            },
            frame_load: FrameLoad {
                median_ms: 16.0,
                p99_ms: 18.0,
                stutters: 1,
            },
            extra: vec!["剔除：5 面".to_owned()],
            keys: vec!["切换快捷键：R 复位".to_owned()],
        }
    }

    /// 面板标题固定「性能参数」，四组读数与底注都在，案例自有读数并进第四组。
    #[test]
    fn the_panel_is_the_shared_perf_template() {
        let spec = perf(&reading()).spec_from(&Metrics::default());
        assert_eq!(spec.title, perf::TITLE);
        assert_eq!(spec.title, "性能参数");
        assert_eq!(spec.sections.len(), 4, "四组：渲染器 / 帧率 / 占用 / 场景计数");
        assert!(
            spec.sections.iter().all(|s| s.title.is_empty()),
            "读数面板不写组头"
        );
        let lines = spec.lines();
        let text: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert!(text.iter().any(|t| *t == "当前渲染器：光栅化渲染器"));
        assert!(text.iter().any(|t| *t == "当前驱动：CPU"));
        assert!(text.iter().any(|t| *t == "当前模型数量：17"));
        assert!(text.iter().any(|t| *t == "当前总面数：12,345"));
        assert!(text.iter().any(|t| *t == "渲染总面数：12,000"));
        assert!(text.iter().any(|t| *t == "当前灯光数量：2"));
        assert!(text.iter().any(|t| *t == "剔除：5 面"), "案例自有读数在第四组");
        assert_eq!(spec.footer.len(), 1, "快捷键一条一行");
        assert_eq!(spec.footer[0], "切换快捷键：R 复位");
    }

    /// 驱动行尾的状态注照原样接到驱动后面：选了 GPU 链却没出图，不许退成 CPU。
    #[test]
    fn driver_note_keeps_the_chain_the_user_chose() {
        let mut r = reading();
        r.renderer = perf::RAYTRACE;
        r.driver = "GPU（Vulkan）";
        r.driver_note = "· 未出图";
        let spec = perf(&r).spec_from(&Metrics::default());
        let lines = spec.lines();
        assert!(
            lines
                .iter()
                .any(|l| l.text == "当前驱动：GPU（Vulkan）· 未出图"),
            "选中的链与状态注都要在"
        );
    }
}
