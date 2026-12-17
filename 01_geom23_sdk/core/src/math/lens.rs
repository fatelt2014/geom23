// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §11.1 的镜头真值 [`Lens`]：焦距 + 片基（+ 移轴），FOV 一律派生。
//! 参数和返回：[`Lens::fov_y_rad`] / [`Lens::fov_x_rad`] 由焦距与片基算视角；
//!   [`Lens::focal_from_fov_y`] 用于「按视角设」时把 FOV 折算回焦距。
//! 一般用法：渲染相机、USD 相机资产、面板/存盘都只存 `Lens`；FOV 是只读派生量。
//! 用在案例：3D 视口、USD 相机 prim、demo_usd 同步。
//! 公式：θy = 2·atan(v_aperture / (2·focal_length))；θx 同理用 h_aperture；
//!   反算 f = v_aperture / (2·tan(θy/2))。只用比值，与场景单位无关。
//! 核心思想：焦距 + 片基是可独立设置的真值，FOV 是它们的函数；改焦距/片基只动 `Lens`，
//!   不允许再存一份可独立设置的 FOV，否则面板、存盘、渲染矩阵会各算各的。
//!
//! 依据：《03_geom23 USD 规范》§11.1（镜头）、§11.2（片基与分辨率）。
//!
//! 为什么放在 `geom23-core`：`geom23-render` 只依赖 `geom23-core` + `geom23-gpu`，
//! 不能依赖 `geom23-usd`；而渲染侧也要以 `Lens` 为真值，所以类型必须下沉到 core。
//! `geom23-usd::camera` 再 `pub use` 本类型，`geom23_usd::Lens` 对外路径不变。

/// 默认焦距（USD `focalLength`，单位是场景单位的 1/10）。
pub const DEFAULT_FOCAL_LENGTH: f32 = 50.0;
/// 默认水平片基（USD `horizontalAperture`）。
pub const DEFAULT_H_APERTURE: f32 = 20.955;
/// 默认垂直片基（USD `verticalAperture`）。
pub const DEFAULT_V_APERTURE: f32 = 15.29;
/// 默认近/远裁剪面（米）：USD 回退是 `(1, 1e6)`，导出必须写实际值。
pub const DEFAULT_CLIPPING: (f32, f32) = (0.1, 1000.0);

/// 产品默认垂直视场 60° 对应的焦距：`f = v / (2·tan(60°/2))`。
///
/// 取 USD 默认垂直片基 `15.29`，反算得 `≈13.2415284`（精确值
/// `15.29·√3/2 ≈ 13.2415284239`）。
///
/// `tan` 不是 const fn，常量里只能写数值；它与 `render::camera::DEFAULT_FOV_Y`
/// （60°）的一致性由 [`tests::default_lens_fov_matches_legacy_60_deg`] 钉住，
/// 防止将来两边各改各的。
pub const DEFAULT_LENS: Lens = Lens {
    focal_length: 13.2415284,
    h_aperture: DEFAULT_H_APERTURE,
    v_aperture: DEFAULT_V_APERTURE,
    h_offset: 0.0,
    v_offset: 0.0,
};

/// 镜头。真相是焦距 + 片基，FOV 是派生量——这样往返无损（§11.1）。
/// 单位是「场景单位的 1/10」，换算成米要再乘 `meters_per_unit / 10`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    /// 焦距。USD: `focalLength`（默认 50）。
    pub focal_length: f32,
    /// 水平片基。USD: `horizontalAperture`（默认 20.955）。
    pub h_aperture: f32,
    /// 垂直片基。USD: `verticalAperture`（默认 15.29）。
    pub v_aperture: f32,
    /// 水平移轴。USD: `horizontalApertureOffset`。
    pub h_offset: f32,
    /// 垂直移轴。USD: `verticalApertureOffset`。
    pub v_offset: f32,
}

impl Default for Lens {
    /// USD 标准默认镜头：50mm、片基 20.955 × 15.29、无移轴。
    ///
    /// 注意：产品视口的 60° 默认视角用的是 [`DEFAULT_LENS`]（焦距由 60° 反算），
    /// 不是这个 USD 出厂值；两者用途不同，别合并。
    fn default() -> Self {
        Self {
            focal_length: DEFAULT_FOCAL_LENGTH,
            h_aperture: DEFAULT_H_APERTURE,
            v_aperture: DEFAULT_V_APERTURE,
            h_offset: 0.0,
            v_offset: 0.0,
        }
    }
}

impl Lens {
    /// 垂直视场角（弧度）：`θy = 2·atan(v_aperture / (2·focal_length))`。
    /// 只用比值，与单位无关。
    pub fn fov_y_rad(&self) -> f32 {
        2.0 * (self.v_aperture / (2.0 * self.focal_length)).atan()
    }

    /// 水平视场角（弧度）：`θx = 2·atan(h_aperture / (2·focal_length))`。
    /// 只用比值，与单位无关。
    pub fn fov_x_rad(&self) -> f32 {
        2.0 * (self.h_aperture / (2.0 * self.focal_length)).atan()
    }

    /// 由垂直 FOV（弧度）反算焦距，用于「编辑 FOV / 按视角设」后写回真相字段。
    ///
    /// 片基由调用方给定（通常是当前 `v_aperture`）；本函数只算焦距，不动片基。
    pub fn focal_from_fov_y(v_aperture: f32, fov_y_rad: f32) -> f32 {
        v_aperture / (2.0 * (fov_y_rad * 0.5).tan())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::FRAC_PI_3;

    /// 默认镜头必须仍然是产品历史口径的 60° 垂直视场（`DEFAULT_FOV_Y`）。
    ///
    /// `DEFAULT_LENS.focal_length` 是手写数值（`tan` 不能进 const），
    /// 这条测试兜底：将来谁改了片基或焦距常量，60° 这条产品观感不会悄悄漂移。
    #[test]
    fn default_lens_fov_matches_legacy_60_deg() {
        let fov = DEFAULT_LENS.fov_y_rad();
        assert!(
            (fov - FRAC_PI_3).abs() < 1e-5,
            "DEFAULT_LENS 垂直 FOV={fov}，应为 π/3（60°）"
        );
        // 片基取 USD 默认，焦距是 60° 反算值。
        assert_eq!(DEFAULT_LENS.v_aperture, DEFAULT_V_APERTURE);
        assert_eq!(DEFAULT_LENS.h_aperture, DEFAULT_H_APERTURE);
        assert!((DEFAULT_LENS.focal_length - 13.2415284).abs() < 1e-6);
    }

    /// FOV → 焦距 → FOV 往返：对一组合法视角，折算误差在浮点精度内。
    #[test]
    fn focal_from_fov_y_round_trips() {
        for fov in [0.3_f32, FRAC_PI_3, 1.2] {
            let focal = Lens::focal_from_fov_y(DEFAULT_V_APERTURE, fov);
            let back = 2.0 * (DEFAULT_V_APERTURE / (2.0 * focal)).atan();
            assert!((back - fov).abs() < 1e-6, "fov={fov} back={back}");
        }
    }

    /// 焦距越长视角越窄（片基不变）：这是「焦距是真值、FOV 是派生量」的基本单调性。
    #[test]
    fn longer_focal_length_narrows_fov() {
        let wide = Lens {
            focal_length: 35.0,
            ..DEFAULT_LENS
        };
        let tele = Lens {
            focal_length: 85.0,
            ..DEFAULT_LENS
        };
        assert!(tele.fov_y_rad() < wide.fov_y_rad());
        assert_eq!(tele.v_aperture, wide.v_aperture);
        assert_eq!(tele.h_aperture, wide.h_aperture);
    }
}
