//! 重采样核（`图像.md` §7）。
//!
//! 六种方法全部给出一维核 `k(x)` 与支撑半径；缩小时核按缩放比展宽（`图像.md` §7
//! 「缩小时核半径随比例放大，避免走样」），展开在 [`crate::resample`] 里做。
//!
//! # 口径
//!
//! - 双三次用 **Keys 三次卷积**（参数 `a` 决定锐度）：`a = -0.5` 是常见标准，
//!   越接近 `-1` 越锐、越接近 `0` 越平滑。Photoshop 的「两次立方（较平滑 / 较锐利）」是
//!   自家曲线，本层按同一方向取 `a = -0.25 / -0.75` 近似，**不是 PS 的逐位复刻**；
//! - Lanczos 取 `a = 3`（`sinc(x) · sinc(x / 3)`）。

/// 缩放 / 变换的重采样方法，命名照抄 Photoshop「图像大小」的下拉框。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResampleMethod {
    /// 最邻近（硬边、像素画）。
    NearestNeighbor,
    /// 双线性（默认）。
    Bilinear,
    /// 双三次。
    Bicubic,
    /// 双三次平滑（放大优先）。
    BicubicSmoother,
    /// 双三次锐利（缩小优先）。
    BicubicSharper,
    /// Lanczos（`a = 3`）。
    Lanczos,
}

impl ResampleMethod {
    /// 稳定名字（配置、日志、PSD 映射用）。
    pub const fn tag(self) -> &'static str {
        match self {
            Self::NearestNeighbor => "nearest_neighbor",
            Self::Bilinear => "bilinear",
            Self::Bicubic => "bicubic",
            Self::BicubicSmoother => "bicubic_smoother",
            Self::BicubicSharper => "bicubic_sharper",
            Self::Lanczos => "lanczos",
        }
    }

    /// 从名字还原。
    pub fn from_tag(tag: &str) -> Option<Self> {
        [
            Self::NearestNeighbor,
            Self::Bilinear,
            Self::Bicubic,
            Self::BicubicSmoother,
            Self::BicubicSharper,
            Self::Lanczos,
        ]
        .into_iter()
        .find(|method| method.tag() == tag)
    }

    /// 核支撑半径（`k(x) == 0` 的边界，以输入像素为单位）。
    pub const fn support(self) -> f32 {
        match self {
            Self::NearestNeighbor => 0.5,
            Self::Bilinear => 1.0,
            Self::Bicubic | Self::BicubicSmoother | Self::BicubicSharper => 2.0,
            Self::Lanczos => 3.0,
        }
    }

    /// 双三次的 Keys 参数 `a`；非双三次返回 `None`。
    pub const fn cubic_a(self) -> Option<f32> {
        match self {
            Self::Bicubic => Some(-0.5),
            Self::BicubicSmoother => Some(-0.25),
            Self::BicubicSharper => Some(-0.75),
            _ => None,
        }
    }

    /// 一维核函数 `k(x)`（未归一化；缩放时由调用方按权重和归一）。
    pub fn weight(self, x: f32) -> f32 {
        let a = x.abs();
        match self {
            Self::NearestNeighbor => {
                if a < 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Bilinear => {
                if a < 1.0 {
                    1.0 - a
                } else {
                    0.0
                }
            }
            Self::Bicubic | Self::BicubicSmoother | Self::BicubicSharper => {
                // `cubic_a` 对这三档一定有值，取不到就按标准 -0.5 走（不会发生）。
                cubic(a, self.cubic_a().unwrap_or(-0.5))
            }
            Self::Lanczos => {
                if a < 3.0 {
                    sinc(a) * sinc(a / 3.0)
                } else {
                    0.0
                }
            }
        }
    }

    /// 本期是否已接通（六种全通）。
    pub const fn is_wired(self) -> bool {
        true
    }
}

/// 采样越界时的边缘策略（Photoshop「边缘」下拉的三种，`图像.md` §7 相邻口径）。
///
/// 重采样与图案铺贴共用一套：重采样历来是「边缘像素延伸」（[`EdgeWrap::Clamp`]），
/// 图案铺贴默认「重复」（[`EdgeWrap::Repeat`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EdgeWrap {
    /// 夹到边缘像素（PS「边缘延伸」）。
    Clamp,
    /// 按周期环绕（图案铺贴的默认）。
    Repeat,
    /// 镜像反射（接缝无跳变）。
    Mirror,
}

impl EdgeWrap {
    /// 稳定名字（配置、日志）。
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Clamp => "clamp",
            Self::Repeat => "repeat",
            Self::Mirror => "mirror",
        }
    }

    /// 从名字还原。
    pub fn from_tag(tag: &str) -> Option<Self> {
        [Self::Clamp, Self::Repeat, Self::Mirror]
            .into_iter()
            .find(|wrap| wrap.tag() == tag)
    }

    /// 把可能越界的整数下标折回 `0..size`。
    ///
    /// `size == 0` 时返回 0（调用方应先拒绝空缓冲；这里只为不 panic）。
    pub fn fold(self, index: i64, size: i64) -> i64 {
        if size <= 0 {
            return 0;
        }
        match self {
            Self::Clamp => index.clamp(0, size - 1),
            Self::Repeat => index.rem_euclid(size),
            Self::Mirror => {
                let period = 2 * size;
                let folded = index.rem_euclid(period);
                if folded < size {
                    folded
                } else {
                    period - 1 - folded
                }
            }
        }
    }
}

/// Keys 三次卷积核。
fn cubic(x: f32, a: f32) -> f32 {
    if x <= 1.0 {
        (a + 2.0) * x * x * x - (a + 3.0) * x * x + 1.0
    } else if x < 2.0 {
        a * x * x * x - 5.0 * a * x * x + 8.0 * a * x - 4.0 * a
    } else {
        0.0
    }
}

/// 归一化 sinc：`sin(πx) / (πx)`，`x = 0` 取 1。
fn sinc(x: f32) -> f32 {
    if x.abs() < 1e-8 {
        1.0
    } else {
        let px = core::f32::consts::PI * x;
        px.sin() / px
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_round_trip() {
        for method in [
            ResampleMethod::NearestNeighbor,
            ResampleMethod::Bilinear,
            ResampleMethod::Bicubic,
            ResampleMethod::BicubicSmoother,
            ResampleMethod::BicubicSharper,
            ResampleMethod::Lanczos,
        ] {
            assert_eq!(ResampleMethod::from_tag(method.tag()), Some(method));
            assert!(method.is_wired());
        }
        assert_eq!(ResampleMethod::from_tag("no_such"), None);
    }

    #[test]
    fn kernels_are_one_at_zero_and_zero_past_support() {
        for method in [
            ResampleMethod::NearestNeighbor,
            ResampleMethod::Bilinear,
            ResampleMethod::Bicubic,
            ResampleMethod::Lanczos,
        ] {
            assert!((method.weight(0.0) - 1.0).abs() < 1e-6, "{}", method.tag());
            assert_eq!(
                method.weight(method.support() + 0.5),
                0.0,
                "{} 超出支撑",
                method.tag()
            );
        }
        assert_eq!(ResampleMethod::NearestNeighbor.support(), 0.5);
        assert_eq!(ResampleMethod::Bicubic.support(), 2.0);
        assert_eq!(ResampleMethod::Lanczos.support(), 3.0);
    }

    #[test]
    fn cubic_weights_sum_to_one_per_tap_group() {
        // 整数偏移处的四次采样权重和为 1（Keys 核的划分单位性质）。
        for method in [ResampleMethod::Bicubic, ResampleMethod::BicubicSharper] {
            for frac in [0.0_f32, 0.25, 0.5, 0.75] {
                let sum: f32 = (-1..=2).map(|i| method.weight(i as f32 - frac)).sum();
                assert!((sum - 1.0).abs() < 1e-5, "{} {frac}: {sum}", method.tag());
            }
        }
    }

    #[test]
    fn sharper_weights_undershoot_more_than_smoother() {
        // 锐利核在 1.5 处有更深的负瓣（过冲更大）；平滑核负瓣更浅。
        let sharper = ResampleMethod::BicubicSharper.weight(1.5);
        let smoother = ResampleMethod::BicubicSmoother.weight(1.5);
        assert!(sharper < 0.0 && smoother < 0.0);
        assert!(sharper < smoother, "{sharper} 应比 {smoother} 更负");
    }

    #[test]
    fn edge_wrap_folds_indices() {
        // 尺寸 4：[0,1,2,3]
        assert_eq!(EdgeWrap::Clamp.fold(-2, 4), 0);
        assert_eq!(EdgeWrap::Clamp.fold(9, 4), 3);
        assert_eq!(EdgeWrap::Repeat.fold(-1, 4), 3);
        assert_eq!(EdgeWrap::Repeat.fold(4, 4), 0);
        assert_eq!(EdgeWrap::Repeat.fold(9, 4), 1);
        // Mirror 周期 8：[-1..8] → [0,1,2,3,3,2,1,0,0]
        assert_eq!(EdgeWrap::Mirror.fold(-1, 4), 0);
        assert_eq!(EdgeWrap::Mirror.fold(4, 4), 3);
        assert_eq!(EdgeWrap::Mirror.fold(5, 4), 2);
        assert_eq!(EdgeWrap::Mirror.fold(8, 4), 0);
        assert_eq!(EdgeWrap::Repeat.fold(3, 0), 0);
        for wrap in [EdgeWrap::Clamp, EdgeWrap::Repeat, EdgeWrap::Mirror] {
            assert_eq!(EdgeWrap::from_tag(wrap.tag()), Some(wrap));
        }
        assert_eq!(EdgeWrap::from_tag("no_such"), None);
    }

    #[test]
    fn lanczos_has_negative_lobes() {
        assert!(ResampleMethod::Lanczos.weight(1.5) < 0.0);
        assert!(ResampleMethod::Lanczos.weight(2.5) > 0.0);
        assert_eq!(ResampleMethod::Lanczos.weight(3.5), 0.0);
    }
}
