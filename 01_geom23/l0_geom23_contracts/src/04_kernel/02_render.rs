//! 渲染提交契约（Provisional，`00_doc/00_契约.md` §6 内核边界）。
//!
//! 要点：外壳统一、payload 不透明分派；fence Pending 丢帧不阻塞。
//! 提交必须携带 Surface 代次，代次不一致直接 `StaleGeneration`。

use crate::base::Rect2D;
use crate::error::Result;
use crate::surface::{Generation, NativeSurface, SurfaceCaps};

/// 图形后端种类（需求硬目标 2：四档，Vulkan/Metal → GLES → CPU）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackendKind {
    /// Vulkan（含鸿蒙 Vulkan 通路）。
    Vulkan,
    /// Metal。
    Metal,
    /// OpenGL ES。
    Gles,
    /// CPU 确定性基线。
    Cpu,
}

/// 渲染器种类：同一后端上并列的两条执行链。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RendererKind {
    /// 光栅化（内置视口、2D 管线）。
    Raster,
    /// 路径追踪。
    PathTrace,
}

/// 降级顺序：协商只能沿此顺序向后，不得隐式换渲染器。
pub const BACKEND_FALLBACK: [BackendKind; 4] = [
    BackendKind::Vulkan,
    BackendKind::Metal,
    BackendKind::Gles,
    BackendKind::Cpu,
];

/// 一次协商结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackendChoice {
    /// 实际使用的后端。
    pub kind: BackendKind,
    /// 实际使用的渲染器。
    pub renderer: RendererKind,
    /// 因能力不足从哪个后端降下来；未降级为 `None`。
    pub degraded_from: Option<BackendKind>,
}

/// 后端协商：按 [`SurfaceCaps`] 选后端，按需求顺序降级。
pub trait BackendSelector {
    /// 以 `renderer` 为目标协商；四档全不可用时返回
    /// [`crate::error::ContractError::Unsupported`]，**禁止隐式换渲染器**。
    fn select(&self, caps: &SurfaceCaps, renderer: RendererKind) -> Result<BackendChoice>;

    /// 该组合在给定能力下是否可用。
    fn supports(&self, kind: BackendKind, renderer: RendererKind, caps: &SurfaceCaps) -> bool;
}

/// 不透明渲染载荷：由具体渲染器实现，内核与图层只按 tag 分派。
pub trait RenderPayload {
    /// 载荷种类标签，同类载荷共用一个 tag。
    fn tag(&self) -> &'static str;
}

/// 一次渲染提交。
///
/// TODO(Provisional)：`z_order` 与 UI 覆盖层、视口层的层序口径需与 `layer` 契约对齐后定稿。
pub struct RenderSubmission<'a> {
    /// 载荷。
    pub payload: &'a dyn RenderPayload,
    /// 提交区，逻辑单位、Y 向下。
    pub viewport: Rect2D,
    /// 提交时看到的 Surface 代次。
    pub generation: Generation,
    /// 目标 Surface。
    pub surface: NativeSurface,
    /// 层序，大的在上。
    pub z_order: i32,
    /// 本条提交走哪个渲染器：同一帧内两个视口可以各用一个。
    pub renderer: RendererKind,
}

/// fence 轮询结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FencePoll {
    /// 上一帧未完成：本帧丢帧，不阻塞。
    Pending,
    /// 可以提交。
    Ready,
}

/// 渲染后端。
pub trait RenderBackend {
    /// 提交一帧。
    fn submit(&mut self, submission: &RenderSubmission<'_>);

    /// 轮询 fence。
    fn poll_fence(&mut self) -> FencePoll;
}

/// 载荷注册表：tag → 构造与生命周期钩子。
pub trait PayloadRegistry {
    /// 登记一种载荷。
    fn register(&mut self, tag: &'static str);

    /// 是否登记过。
    fn contains(&self, tag: &str) -> bool;
}

/// 像素网格上的整数矩形（瓦片、脏区、回读区）。
///
/// 与 [`Rect2D`] 的分工：`Rect2D` 是 f64 逻辑单位的矩形（布局、视口），
/// 本类型是像素格上的整数矩形（分块派发、区域回读），两者不互相替代。
/// 面积、包含判定、蛇形排序都属算法，留在实现 crate（§10-3 契约不实现算法）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PixelRect {
    /// 左上角列号。
    pub x: u32,
    /// 左上角行号。
    pub y: u32,
    /// 宽（像素）。
    pub width: u32,
    /// 高（像素）。
    pub height: u32,
}

/// 路径追踪的跨 CPU/GPU 语义参数：只放数据，校验与执行策略留实现侧。
///
/// 光追的 CPU 执行链与每条 GPU 执行链必须吃这同一份设置，否则同参数出不同图。
/// 行带高度、线程数、GPU 的分块/workgroup 调度属执行策略，不进这里。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathTraceSettings {
    /// 每像素样本数，必须 `>= 1`。
    pub samples_per_pixel: u32,
    /// 最大弹射深度。
    pub max_depth: u32,
    /// 漫反射弹射上限（`0` = 不走漫反射续径）。
    pub diffuse_max: u32,
    /// 镜面（含清漆/透射）弹射上限（`0` = 不走镜面续径）。
    pub specular_max: u32,
    /// 每个着色点的显式灯光采样数，必须 `>= 1`。
    pub light_samples: u32,
    /// 每个灯光采样的软影抖动阴影射线数，必须 `>= 1`。
    pub shadow_taps: u32,
    /// 光线起点最小距离，有限的非负值。
    pub t_min: f64,
    /// 从第几次弹射起做俄罗斯轮盘（`0` = 关闭）。
    pub russian_roulette_start: u32,
    /// 轮盘赌存活率下限（`0..=1`，且不大于上限）。
    pub rr_min: f32,
    /// 轮盘赌存活率上限（`0..=1`，且不小于下限）。
    pub rr_max: f32,
    /// BSDF 续径的 firefly 抑制上限（`0` = 关闭；只裁高亮尖峰）。
    pub firefly: f32,
    /// 贡献裁剪阈值；按 V2 同语义只作诊断留档，不参与路径终止（非零小权重
    /// 截断有偏，能量收尾交给无偏轮盘赌）。
    pub clip: f32,
    /// 是否开启 MIS（多重重要性采样）。
    pub mis: bool,
    /// 是否开启显式光源采样（NEE）。
    pub nee: bool,
    /// 是否走漫反射支路。
    pub diffuse_on: bool,
    /// 是否走镜面支路。
    pub specular_on: bool,
    /// 是否使用平滑法线（`false` = 用几何面法线，忽略逐顶点/材质法线）。
    pub smooth_normal: bool,
    /// 景深光圈半径（世界单位；`0` = 针孔相机）。
    pub aperture: f32,
    /// 景深对焦距离（米）。
    pub focus_dist: f32,
    /// 运动模糊快门时间（`0` = 关闭；按 V2 同语义先保留接口并贯穿全链）。
    pub shutter: f32,
    /// 随机种子；同种子必须同图。
    pub seed: u64,
}

impl Default for PathTraceSettings {
    /// CPU 基线默认值：1 spp / 深度 1 / 单灯光采样与单阴影 tap / `t_min = 1e-4` /
    /// 第 4 次弹射起轮盘（5%..95%）/ NEE 与 MIS 开 / 分瓣开关开 / 针孔相机 / 种子 0。
    fn default() -> Self {
        Self {
            samples_per_pixel: 1,
            max_depth: 1,
            diffuse_max: 8,
            specular_max: 8,
            light_samples: 1,
            shadow_taps: 1,
            t_min: 1.0e-4,
            russian_roulette_start: 4,
            rr_min: 0.05,
            rr_max: 0.95,
            firefly: 8.0,
            clip: 0.0,
            mis: true,
            nee: true,
            diffuse_on: true,
            specular_on: true,
            smooth_normal: true,
            aperture: 0.0,
            focus_dist: 5.0,
            shutter: 0.0,
            seed: 0,
        }
    }
}

/// 降噪参数：CPU 与 GPU 后处理共用同一套判据。
///
/// 降噪算法（双缓冲、空间×颜色权重、RGB/alpha 处理）不属契约；这里只有参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DenoiseSettings {
    /// 滤波半径（像素），必须 `> 0`。
    pub radius: u32,
    /// 空间权重标准差，正有限值。
    pub sigma_spatial: f64,
    /// 颜色权重标准差，正有限值。
    pub sigma_color: f64,
    /// 迭代轮数，必须 `> 0`。
    pub iterations: u32,
}

impl Default for DenoiseSettings {
    /// 默认 `radius 2 / sigma_spatial 2.0 / sigma_color 0.1 / iterations 1`。
    fn default() -> Self {
        Self {
            radius: 2,
            sigma_spatial: 2.0,
            sigma_color: 0.1,
            iterations: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_rect_is_integer_geometry_not_a_logical_rect() {
        let tile = PixelRect {
            x: 3,
            y: 4,
            width: 64,
            height: 32,
        };
        assert_eq!(tile.width * tile.height, 2048);
        // 空瓦片就是宽或高为 0；结构体本身不判定，判定属实现侧。
        let empty = PixelRect {
            x: 0,
            y: 0,
            width: 0,
            height: 8,
        };
        assert_eq!(empty.width, 0);
    }

    #[test]
    fn path_trace_settings_match_the_cpu_baseline_defaults() {
        let s = PathTraceSettings::default();
        assert_eq!(s.samples_per_pixel, 1);
        assert_eq!(s.max_depth, 1);
        assert_eq!(s.t_min, 1.0e-4);
        assert_eq!(s.russian_roulette_start, 4);
        assert_eq!(s.light_samples, 1);
        assert_eq!(s.shadow_taps, 1);
        assert_eq!(s.rr_min, 0.05);
        assert_eq!(s.rr_max, 0.95);
        assert!(s.mis && s.nee && s.diffuse_on && s.specular_on && s.smooth_normal);
        assert_eq!(s.aperture, 0.0);
        assert_eq!(s.focus_dist, 5.0);
        assert_eq!(s.shutter, 0.0);
        assert_eq!(s.seed, 0);
        // 种子不同即不同图，必须能区分。
        assert_ne!(s, PathTraceSettings { seed: 1, ..s });
    }

    #[test]
    fn denoise_settings_defaults_are_the_documented_ones() {
        let d = DenoiseSettings::default();
        assert_eq!(d.radius, 2);
        assert_eq!(d.sigma_spatial, 2.0);
        assert_eq!(d.sigma_color, 0.1);
        assert_eq!(d.iterations, 1);
    }
}
