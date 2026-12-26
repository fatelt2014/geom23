// 代码风格鸿蒙化：参数结构体、字段注释和校验错误信息按鸿蒙 Rust 工程约定维护。
//! 路径追踪参数：**跨 CPU/GPU 的采样语义取契约 `PathTraceSettings`，本文件只加行带/线程调度**（`软光栅.md` §6）。
//!
//! 为什么这样切：`samples_per_pixel` / `max_depth` / `t_min` / `russian_roulette_start` / `seed`
//! 是 CPU 基线与 Vulkan / GLES 内核必须逐字段同义的交换数据，按看板裁定已上收契约
//! `geom23_contracts::render::PathTraceSettings`（契约只放数据，非零/有限/范围校验留实现层，§10-3）；
//! `band_rows` / `threads` 是 CPU 行带执行策略，GPU 的 tile / workgroup 调度用后端自己的配置，
//! 因此留本库，不进契约（`00_doc/AI协作/01_协作看板.md`）。
//!
//! 所有可调值都带中文注释，供直接改值；`PathParams::default()` 与契约默认值同源。

use geom23_contracts::render::PathTraceSettings;

use crate::error::SoftError;
use crate::Result;

/// 路径追踪参数：契约采样设置 + CPU 行带调度。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathParams {
    /// 跨 CPU/GPU 共用的采样语义（唯一真值在契约，这里只引用）。
    pub settings: PathTraceSettings,
    /// 分带高度（行）；一条带是一次并行切片单位。`0` 非法。
    pub band_rows: u32,
    /// 并行线程数；`1` 为单线程确定性基线，`0` 表示交给运行时可用的核数。
    pub threads: usize,
}

/// 契约默认值即 CPU 基线：1 spp / 深度 1 / `t_min = 1e-4` / 第 4 次弹射起轮盘 / 种子 0。
const DEFAULT_BAND_ROWS: u32 = 16;
/// 默认单线程，先保证可复现。
const DEFAULT_THREADS: usize = 1;

impl Default for PathParams {
    fn default() -> Self {
        Self {
            settings: PathTraceSettings::default(),
            band_rows: DEFAULT_BAND_ROWS,
            threads: DEFAULT_THREADS,
        }
    }
}

impl From<PathTraceSettings> for PathParams {
    /// 只换采样设置，行带/线程取默认。
    fn from(settings: PathTraceSettings) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }
}

impl PathParams {
    /// 每像素样本数（转出契约字段，调用方不必认识 `settings`）。
    #[must_use]
    pub const fn samples_per_pixel(&self) -> u32 {
        self.settings.samples_per_pixel
    }

    /// 最大弹射次数；`0` 表示只出背景色。
    #[must_use]
    pub const fn max_depth(&self) -> u32 {
        self.settings.max_depth
    }

    /// 射线起点偏移（自交容差）。
    #[must_use]
    pub const fn t_min(&self) -> f64 {
        self.settings.t_min
    }

    /// 从第几次弹射起启用俄罗斯轮盘。
    #[must_use]
    pub const fn russian_roulette_start(&self) -> u32 {
        self.settings.russian_roulette_start
    }

    /// 采样序列种子；同种子同结果。
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.settings.seed
    }

    /// 漫反射弹射上限（`0` = 不走漫反射续径）。
    #[must_use]
    pub const fn diffuse_max(&self) -> u32 {
        self.settings.diffuse_max
    }

    /// 镜面弹射上限（`0` = 不走镜面续径）。
    #[must_use]
    pub const fn specular_max(&self) -> u32 {
        self.settings.specular_max
    }

    /// 每个着色点的显式灯光采样数。
    #[must_use]
    pub const fn light_samples(&self) -> u32 {
        self.settings.light_samples
    }

    /// 每个灯光采样的软影阴影射线数。
    #[must_use]
    pub const fn shadow_taps(&self) -> u32 {
        self.settings.shadow_taps
    }

    /// 轮盘赌存活率下限。
    #[must_use]
    pub const fn rr_min(&self) -> f32 {
        self.settings.rr_min
    }

    /// 轮盘赌存活率上限。
    #[must_use]
    pub const fn rr_max(&self) -> f32 {
        self.settings.rr_max
    }

    /// firefly 抑制上限（`0` = 关闭）。
    #[must_use]
    pub const fn firefly(&self) -> f32 {
        self.settings.firefly
    }

    /// 贡献裁剪阈值（诊断留档，不参与终止）。
    #[must_use]
    pub const fn clip(&self) -> f32 {
        self.settings.clip
    }

    /// 是否开启 MIS。
    #[must_use]
    pub const fn mis(&self) -> bool {
        self.settings.mis
    }

    /// 是否开启显式光源采样（NEE）。
    #[must_use]
    pub const fn nee(&self) -> bool {
        self.settings.nee
    }

    /// 是否走漫反射支路。
    #[must_use]
    pub const fn diffuse_on(&self) -> bool {
        self.settings.diffuse_on
    }

    /// 是否走镜面支路。
    #[must_use]
    pub const fn specular_on(&self) -> bool {
        self.settings.specular_on
    }

    /// 是否使用平滑（顶点/材质）法线。
    #[must_use]
    pub const fn smooth_normal(&self) -> bool {
        self.settings.smooth_normal
    }

    /// 景深光圈半径（`0` = 针孔）。
    #[must_use]
    pub const fn aperture(&self) -> f32 {
        self.settings.aperture
    }

    /// 景深对焦距离（米）。
    #[must_use]
    pub const fn focus_dist(&self) -> f32 {
        self.settings.focus_dist
    }

    /// 运动模糊快门时间（`0` = 关闭）。
    #[must_use]
    pub const fn shutter(&self) -> f32 {
        self.settings.shutter
    }

    /// 换采样设置。
    #[must_use]
    pub const fn with_settings(mut self, settings: PathTraceSettings) -> Self {
        self.settings = settings;
        self
    }

    /// 改样本数（其余设置不动）。
    #[must_use]
    pub const fn with_samples(mut self, samples_per_pixel: u32) -> Self {
        self.settings.samples_per_pixel = samples_per_pixel;
        self
    }

    /// 改最大弹射次数。
    #[must_use]
    pub const fn with_max_depth(mut self, max_depth: u32) -> Self {
        self.settings.max_depth = max_depth;
        self
    }

    /// 改射线起点偏移。
    #[must_use]
    pub const fn with_t_min(mut self, t_min: f64) -> Self {
        self.settings.t_min = t_min;
        self
    }

    /// 改俄罗斯轮盘起始弹射次数。
    #[must_use]
    pub const fn with_roulette_start(mut self, bounce: u32) -> Self {
        self.settings.russian_roulette_start = bounce;
        self
    }

    /// 改采样种子。
    #[must_use]
    pub const fn with_seed(mut self, seed: u64) -> Self {
        self.settings.seed = seed;
        self
    }

    /// 改分带高度（行）。
    #[must_use]
    pub const fn with_band_rows(mut self, band_rows: u32) -> Self {
        self.band_rows = band_rows;
        self
    }

    /// 改并行线程数。
    #[must_use]
    pub const fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    /// 参数自检：样本数、分带高度必须为正，`t_min` 必须有限且非负。
    ///
    /// 契约只放数据（§10-3），非零/有限校验按裁定留实现层，故在这里报错。
    pub fn validate(&self) -> Result<()> {
        if self.samples_per_pixel() == 0 {
            return Err(SoftError::Unsupported("soft: samples_per_pixel 必须 >= 1"));
        }
        if self.band_rows == 0 {
            return Err(SoftError::BadBandRows);
        }
        if !self.t_min().is_finite() || self.t_min() < 0.0 {
            return Err(SoftError::Unsupported("soft: t_min 必须是有限的非负数"));
        }
        if self.light_samples() == 0 {
            return Err(SoftError::Unsupported("soft: light_samples 必须 >= 1"));
        }
        if self.shadow_taps() == 0 {
            return Err(SoftError::Unsupported("soft: shadow_taps 必须 >= 1"));
        }
        if !self.rr_min().is_finite()
            || !self.rr_max().is_finite()
            || self.rr_min() < 0.0
            || self.rr_max() > 1.0
            || self.rr_min() > self.rr_max()
        {
            return Err(SoftError::Unsupported(
                "soft: rr_min / rr_max 必须在 0..=1 且 rr_min <= rr_max",
            ));
        }
        if !self.firefly().is_finite() || self.firefly() < 0.0 {
            return Err(SoftError::Unsupported("soft: firefly 必须是有限的非负数"));
        }
        if !self.clip().is_finite() || !(0.0..=1.0).contains(&self.clip()) {
            return Err(SoftError::Unsupported("soft: clip 必须在 0..=1"));
        }
        if !self.aperture().is_finite() || self.aperture() < 0.0 {
            return Err(SoftError::Unsupported("soft: aperture 必须是有限的非负数"));
        }
        if !self.focus_dist().is_finite() || self.focus_dist() <= 0.0 {
            return Err(SoftError::Unsupported("soft: focus_dist 必须是有限的正数"));
        }
        if !self.shutter().is_finite() || !(0.0..=1.0).contains(&self.shutter()) {
            return Err(SoftError::Unsupported("soft: shutter 必须在 0..=1"));
        }
        Ok(())
    }

    /// 实际使用的线程数（`0` 取运行时核数，至少 1）。
    #[must_use]
    pub fn worker_count(&self) -> usize {
        if self.threads == 0 {
            std::thread::available_parallelism()
                .map(|count| count.get())
                .unwrap_or(1)
        } else {
            self.threads
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_contract_baseline_and_single_threaded() {
        let params = PathParams::default();
        assert_eq!(
            params.settings,
            PathTraceSettings::default(),
            "采样语义必须与契约默认值同源，否则 CPU/GPU 同参数出两张图"
        );
        assert_eq!(params.samples_per_pixel(), 1);
        assert_eq!(params.max_depth(), 1);
        assert_eq!(params.seed(), 0);
        assert_eq!(params.threads, 1, "默认单线程，先保证可复现");
        assert!(params.validate().is_ok());
    }

    #[test]
    fn zero_samples_and_bad_bands_are_rejected() {
        let zero_samples = PathParams::default().with_samples(0);
        assert!(zero_samples.validate().is_err());

        let zero_bands = PathParams::default().with_band_rows(0);
        assert_eq!(zero_bands.validate().unwrap_err(), SoftError::BadBandRows);

        let neg_t = PathParams::default().with_t_min(-1.0);
        assert!(neg_t.validate().is_err());

        let no_light_samples = PathParams::from(PathTraceSettings {
            light_samples: 0,
            ..PathTraceSettings::default()
        });
        assert!(no_light_samples.validate().is_err());

        let bad_rr = PathParams::from(PathTraceSettings {
            rr_min: 0.8,
            rr_max: 0.2,
            ..PathTraceSettings::default()
        });
        assert!(bad_rr.validate().is_err());

        let bad_aperture = PathParams::from(PathTraceSettings {
            aperture: -0.1,
            ..PathTraceSettings::default()
        });
        assert!(bad_aperture.validate().is_err());
    }

    #[test]
    fn worker_count_resolves_zero_to_at_least_one() {
        let auto = PathParams::default().with_threads(0);
        assert!(auto.worker_count() >= 1);
        let fixed = PathParams::default().with_threads(3);
        assert_eq!(fixed.worker_count(), 3);
    }

    #[test]
    fn sampling_settings_come_from_the_contract_type_not_a_local_copy() {
        // 注释锚点：改这里的样本数只动契约字段，本库不另存一份同名真值。
        let params = PathParams::from(PathTraceSettings {
            samples_per_pixel: 7,
            seed: 42,
            ..PathTraceSettings::default()
        })
        .with_band_rows(5);
        assert_eq!(params.samples_per_pixel(), 7, "取自契约字段");
        assert_eq!(params.seed(), 42);
        assert_eq!(params.band_rows, 5, "行带是本地调度，不进契约");
        assert_eq!(params.threads, DEFAULT_THREADS);
    }
}
