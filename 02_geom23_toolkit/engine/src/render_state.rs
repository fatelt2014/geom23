// USD 符合性待核：未过契约 §21 三闸
//! 是什么：本帧渲染状态：画的是什么、由谁画。
//! 参数和返回：RenderState{path, driver, api, fallback}。
//! 一般用法：每帧写一次，供面板与日志显示当前通路。
//! 用在案例：3D 案例 的通路指示

use geom23_core::view::{Driver, Fallback, Path};

/// 一帧的渲染状态快照。
///
/// `Copy` 是有意的：它不持有任何分配，按值塞进 `Telemetry`、按值传给面板都无成本，
/// 也就不需要生命周期参数污染整条 API（与 `platform` 的 `Canvas` 同一套理由）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderState {
    /// 这一帧画的是 2D 画布还是 3D 视口。
    pub path: Path,
    /// 这一帧的绘制命令由谁执行。
    pub driver: Driver,
    /// GPU 时的图形 API 短名（`gpu::backend::Backend::as_str()`）；CPU 时为 `None`。
    ///
    /// 存 `&'static str` 而不是 `gpu::backend::Backend`：`gpu` 是可选 feature，
    /// 而本结构必须无条件存在。取短名也正好保证「日志与面板同一个词」。
    pub api: Option<&'static str>,
    /// 换了通路时的**类别**（`ToGles` / `ToCpu`），正常一帧为 `None`。
    ///
    /// 引擎开发工程师：降级**必须留痕**。没有它，用户只看到「帧率掉一半」，
    /// 而原因（这一帧其实在 CPU 上画 / 其实跑的是 GLES）恰恰在面板上。
    /// 存 [`Fallback`] 而不是字符串：文案归展示层 `03` 的 `common`，这里只落原始量。
    // SDK已补: fallback 改 Option<Fallback>（ToGles / ToCpu），文案归 common —— 以后新增降级类别只加变体
    pub fallback: Option<Fallback>,
    /// 当前选中的渲染器**短名**（`render::pipeline::RendererId`，如 `"geom23"`）。
    ///
    /// 只在 `render` feature 下存在：渲染器注册表是 `render` 层的东西，
    /// 而本结构要在所有 feature 组合下都存在。面板要显示的字走 [`Self::renderer_label`]。
    #[cfg(feature = "render")]
    pub renderer: Option<geom23_render::pipeline::RendererId>,
}

impl RenderState {
    /// 最小状态：只给维度与执行者，`api` / `fallback` 为空。
    ///
    /// 引擎开发工程师：`driver == Driver::Gpu` 时务必再 `.with_api(Some(..))`，
    /// 否则面板只能写 `GPU`、写不出是哪套 API；`driver == Cpu` 时不要填 `api`——
    /// 「CPU 画 + vulkan API」是一句自相矛盾的话。
    pub const fn new(path: Path, driver: Driver) -> Self {
        Self {
            path,
            driver,
            api: None,
            fallback: None,
            #[cfg(feature = "render")]
            renderer: None,
        }
    }

    /// 补上图形 API 短名（`Backend::as_str()` 的结果）。
    pub const fn with_api(mut self, api: Option<&'static str>) -> Self {
        self.api = api;
        self
    }

    /// 改写执行者，并同时带上 API 短名（`Cpu` 时必须传 `None`）。
    ///
    /// 引擎开发工程师：平台只知道自己那条上屏通路（GDI 恒 `Cpu`），
    /// 而「这一帧到底谁在画」由案例选中的视口决定——三档可切的案例每帧调
    /// [`crate::app::Frame::note_execution`] 把它改成事实。不调就保持平台口径。
    pub const fn with_driver(mut self, driver: Driver, api: Option<&'static str>) -> Self {
        self.driver = driver;
        self.api = api;
        self
    }

    /// 记下降级类别。只在**真的换过通路**时写，正常帧留 `None`。
    ///
    /// 写点归 [`crate::app::Frame::note_fallback`]：本帧上下文由案例 / GPU presenter 自己填，
    /// 引擎不在 `runner` 里猜（Vulkan→GLES 的切换发生在 presenter 内部，`runner` 看不见）。
    // SDK已补: with_fallback 收 Fallback —— 以后降级只传类别，不再传句子
    pub const fn with_fallback(mut self, fb: Fallback) -> Self {
        self.fallback = Some(fb);
        self
    }

    /// 补上「这一帧由哪一项渲染器负责」。
    ///
    /// 引擎开发工程师：`select` 被 `blocked` 项拒掉时，把对应的降级类别交给
    /// [`Self::with_fallback`]——渲染器没换、原因留痕，画面继续由 soft 出。
    #[cfg(feature = "render")]
    pub const fn with_renderer(mut self, id: geom23_render::pipeline::RendererId) -> Self {
        self.renderer = Some(id);
        self
    }

    /// 渲染器那一格的文字（**稳定短名**，如 `"geom23"`），没选中时 `None`。
    ///
    /// 单独一格、**不并进 [`Self::tag`]**：`tag` 是 `3D/CPU` 这种四字符格，对外口径固定
    /// （单测钉着）；把渲染器名字接进去会让面板首行随机器/配置抖动。
    ///
    /// 这里只给短名不给展示名：插件是运行期注册的，展示名只有实现方自己知道，
    /// 引擎替它猜就等于把展示文案抄进了 SDK。
    pub fn renderer_label(&self) -> Option<&'static str> {
        #[cfg(feature = "render")]
        {
            self.renderer.map(|r| r.as_str())
        }
        #[cfg(not(feature = "render"))]
        {
            None
        }
    }

    /// 面板与日志共用的那一格文字：`2D/CPU`、`3D/GPU(vulkan)`。
    ///
    /// 全 ASCII：GDI 画布没有字体回退，中文在部分系统上会变方块。
    ///
    /// 引擎开发工程师：**这是唯一的拼装点**。案例里再 `format!` 一份，
    /// 迟早出现「面板 3D/GPU、日志 3d/gpu」这类只在截图对比时才发现的差异。
    /// 用法：`let tag = frame.render_state().tag();`
    pub fn tag(&self) -> String {
        let mut out = String::new();
        self.write_tag(&mut out);
        out
    }

    /// [`Self::tag`] 的零分配版本：直接写进调用方复用的缓冲。
    ///
    /// 面板每帧都要拼这一格，所以拼装只能用 `write!`。
    /// 格式仍然只在本函数里定，`tag()` 只是它的薄壳。
    pub fn write_tag(&self, out: &mut String) {
        use core::fmt::Write as _;
        match self.driver {
            Driver::Cpu => {
                let _ = write!(out, "{}/{}", self.path.as_str(), Driver::Cpu.as_str());
            }
            Driver::Gpu => match self.api {
                Some(api) => {
                    let _ = write!(
                        out,
                        "{}/{}({})",
                        self.path.as_str(),
                        Driver::Gpu.as_str(),
                        api
                    );
                }
                // 没记 API 也算 GPU：执行者由 `platform` 定，不由「有没有写短名」定。
                None => {
                    let _ = write!(out, "{}/{}", self.path.as_str(), Driver::Gpu.as_str());
                }
            },
        }
    }
}

impl Default for RenderState {
    /// 不说明时的默认：2D 画布 + CPU。这是唯一不需要显卡就能成立的组合。
    fn default() -> Self {
        Self::new(Path::Canvas2d, Driver::Cpu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_covers_all_four_combinations() {
        // 2D/3D × CPU/GPU 都有话说，且拼装格式固定（面板与日志都取这一处）。
        assert_eq!(RenderState::new(Path::Canvas2d, Driver::Cpu).tag(), "2D/CPU");
        assert_eq!(RenderState::new(Path::Viewport3d, Driver::Cpu).tag(), "3D/CPU");
        assert_eq!(RenderState::new(Path::Canvas2d, Driver::Gpu).tag(), "2D/GPU");
        assert_eq!(
            RenderState::new(Path::Viewport3d, Driver::Gpu)
                .with_api(Some("vulkan"))
                .tag(),
            "3D/GPU(vulkan)"
        );
    }

    #[test]
    fn gpu_without_api_still_reads_gpu() {
        // 执行者由 platform 定；短名只是补充信息，缺了也不许退回 CPU。
        assert_eq!(
            RenderState::new(Path::Viewport3d, Driver::Gpu).tag(),
            "3D/GPU"
        );
    }

    #[test]
    fn tag_is_ascii_only() {
        // GDI 无字体回退，非 ASCII 会变方块。
        let tag = RenderState::new(Path::Viewport3d, Driver::Gpu)
            .with_api(Some("gles"))
            .tag();
        assert!(tag.is_ascii(), "{tag}");
    }

    #[test]
    fn default_is_canvas2d_on_cpu() {
        assert_eq!(RenderState::default(), RenderState::new(Path::Canvas2d, Driver::Cpu));
    }

    #[test]
    fn fallback_does_not_change_the_tag() {
        // 降级类别单独一格展示：混进 tag 会让面板第一行长度随机器变化，字号因此跳动。
        let s = RenderState::new(Path::Viewport3d, Driver::Cpu).with_fallback(Fallback::ToCpu);
        assert_eq!(s.tag(), "3D/CPU");
        assert_eq!(s.fallback, Some(Fallback::ToCpu));
        // GPU 内部切 GLES：执行者仍是 GPU，tag 不变，类别单独可读。
        let g = RenderState::new(Path::Viewport3d, Driver::Gpu)
            .with_api(Some("gles"))
            .with_fallback(Fallback::ToGles);
        assert_eq!(g.tag(), "3D/GPU(gles)");
        assert_eq!(g.fallback, Some(Fallback::ToGles));
    }
}


#[cfg(all(test, feature = "render"))]
mod renderer_tests {
    use super::*;

    /// 渲染器是**单独一格**：`tag()` 的四套组合一个字都不许变。
    #[test]
    fn renderer_label_is_separate_from_tag() {
        let st = RenderState::new(Path::Viewport3d, Driver::Cpu)
            .with_renderer(geom23_render::pipeline::RendererId::from_static("geom23"));
        assert_eq!(st.renderer_label(), Some("geom23"));
        assert_eq!(st.tag(), "3D/CPU", "tag 是对外口径，不随渲染器变化");
        assert_eq!(st.renderer.map(|r| r.as_str()), Some("geom23"));
    }

    /// 没选渲染器时为 `None`（默认装配不写这一格，面板就不显示）。
    #[test]
    fn renderer_label_is_none_by_default() {
        assert_eq!(RenderState::new(Path::Viewport3d, Driver::Cpu).renderer_label(), None);
    }
}