//! 灯光契约（Experimental，`00_doc/00_契约.md` §2.4 / §7）。
//!
//! 单位口径：点光 / 聚光 candela；面光 nit；Distant 无单位辐照；
//! 有效强度 = `value × 2^exposure`。

/// 灯光类型，对齐 `UsdLux`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    /// 点光，candela。
    Point,
    /// 聚光，candela。
    Spot,
    /// 面光，nit。
    Area,
    /// 平行光，无单位辐照。
    Distant,
}

/// 强度与曝光。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightIntensity {
    /// 强度值，单位随 [`LightKind`]。
    pub value: f64,
    /// 曝光补偿，2 的幂次。
    pub exposure: f64,
}

impl LightIntensity {
    /// 有效强度：`value × 2^exposure`。
    pub fn effective(self) -> f64 {
        self.value * 2.0_f64.powf(self.exposure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_applies_two_to_the_exposure() {
        let exposed = LightIntensity {
            value: 10.0,
            exposure: 2.0,
        };
        assert!((exposed.effective() - 40.0).abs() < 1e-12);

        let neutral = LightIntensity {
            value: 3.0,
            exposure: 0.0,
        };
        assert!((neutral.effective() - 3.0).abs() < 1e-12);

        // 负曝光对应减半，口径与 UsdLux 的 exposure 一致
        let dimmed = LightIntensity {
            value: 5.0,
            exposure: -1.0,
        };
        assert!((dimmed.effective() - 2.5).abs() < 1e-12);
    }
}
