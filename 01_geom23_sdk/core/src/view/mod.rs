// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视图维度与执行者：区分二维画布与三维视口，以及 CPU 与 GPU 两条路径。
//! 参数和返回：enum Path{Canvas2d,Viewport3d}；enum Driver{Cpu,Gpu}；enum Fallback{ToGles,ToCpu}。
//! 一般用法：拿 Path 决定走哪套渲染与交互规则，拿 Fallback 决定降级方向。
//! 用在案例：暂无

/// 视图维度：这一帧画的是什么内容。
///
/// 每个视口一份，**不是**全局单例——一个窗口可以同时有 2D 画布与 3D 视口。
/// 谁持有实例、谁填值，见 `04_架构与依赖规则.md` 的「视图状态责任表」。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Path {
    /// 2D 画布：矢量内容，解析覆盖率兜底，抗锯齿默认不开 FXAA。
    Canvas2d,
    /// 3D 视口：几何边缘与高光，抗锯齿用 MSAA + TAA。
    Viewport3d,
}

impl Path {
    /// 稳定短名，用于日志、面板与控制台摘要（`"2D"` / `"3D"`）。
    ///
    /// 引擎开发工程师：展示层不要再写一遍 `match` 把它们翻成 `"2D"`——
    /// 三处各翻一次，迟早出现「面板 2D、日志 canvas2d」。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Canvas2d => "2D",
            Self::Viewport3d => "3D",
        }
    }
}

/// 执行者：这一帧的绘制命令由谁执行。
///
/// 只描述**绘制**，不含上屏合成（见模块文档）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Driver {
    /// CPU 软件绘制（当前 GDI 画布就是这条）。
    #[default]
    Cpu,
    /// GPU 绘制，具体 API（Vulkan / GLES）另记，不在这里展开。
    Gpu,
}

impl Driver {
    /// 稳定短名，用于日志与面板（`"CPU"` / `"GPU"`）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
        }
    }

    /// 由「图形 API 的短名」反推执行者：有 API 就是 GPU，没有就是 CPU。
    ///
    /// 引擎开发工程师：**整个仓库只允许这一处**做这个判断。`api.is_none()` 写成
    /// `if backend.is_none() { Cpu } else { Gpu }` 的地方一旦有两处，就会出现
    /// 「GPU 通了但面板还写 CPU」这类只在部分机器上复现的问题。
    /// 传 `gpu::backend::Backend::as_str()` 的结果即可（`"vulkan"` / `"gles"`）。
    pub const fn from_api(api: Option<&str>) -> Self {
        match api {
            Some(_) => Self::Gpu,
            None => Self::Cpu,
        }
    }
}

// SDK已补: fallback 改 Fallback::{ToGles,ToCpu}，文案归 common —— 以后要新增降级类别只加变体、不加字符串
/// 降级类别：这一帧没能走在首选通路上，改走了哪一条。
///
/// 是什么：两类降级的**原始量**，只有变体、不带文案。
/// 参数：无。
/// 返回：无（纯枚举）。
/// 用在哪：`render::RenderOutcome::fallback` 与 `engine::RenderState::fallback`；
///
/// 为什么要两类而不是「有原因 / 无原因」：
/// - [`Self::ToGles`]：`GpuVulkan` 建不出设备、内部改走 GLES——`driver` 仍是 [`Driver::Gpu`]，
///   属于**同层内切换**，但用户必须看到提示，否则会以为跑的是 Vulkan；
/// - [`Self::ToCpu`]：两套 GPU 库都没有，落回 CPU 软光栅——`driver` 已是 [`Driver::Cpu`]。
///
/// 文案（「vulkan 失败，已切到 gles」这类句子）归展示层 `03` 的 `common`，本枚举只给原始量。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fallback {
    /// GPU 内部：Vulkan 不可用，改走 GLES。
    ToGles,
    /// 整条落回 CPU 软光栅（无 GPU 运行库）。
    ToCpu,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names_are_stable() {
        // 面板 / 日志的措辞靠这两个常量，改了就是对外口径变化。
        assert_eq!(Path::Canvas2d.as_str(), "2D");
        assert_eq!(Path::Viewport3d.as_str(), "3D");
        assert_eq!(Driver::Cpu.as_str(), "CPU");
        assert_eq!(Driver::Gpu.as_str(), "GPU");
    }

    #[test]
    fn driver_defaults_to_cpu() {
        // 「什么都没说」必须是 CPU：这是唯一不需要显卡就能成立的答案。
        assert_eq!(Driver::default(), Driver::Cpu);
        assert_eq!(Driver::from_api(None), Driver::Cpu);
    }

    #[test]
    fn driver_from_api_is_the_only_mapping() {
        assert_eq!(Driver::from_api(Some("vulkan")), Driver::Gpu);
        assert_eq!(Driver::from_api(Some("gles")), Driver::Gpu);
    }

    #[test]
    fn dimension_and_driver_are_orthogonal() {
        // 四种组合都合法，没有任何一种被类型系统排除——这正是分成两个枚举的原因。
        for path in [Path::Canvas2d, Path::Viewport3d] {
            for driver in [Driver::Cpu, Driver::Gpu] {
                let pair = (path.as_str(), driver.as_str());
                assert!(matches!(pair, ("2D" | "3D", "CPU" | "GPU")));
            }
        }
    }
}