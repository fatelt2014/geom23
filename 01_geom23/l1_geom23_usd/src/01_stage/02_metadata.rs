//! stage 元数据（`usd.md` §7）：`upAxis` / `metersPerUnit` / `kilogramsPerUnit` /
//! `timeCodesPerSecond` / `framesPerSecond`。
//!
//! 这是「USD 世界」与「家族空间」之间唯一的换算入口（`00_doc/00_契约.md` §2.1 §2.5），
//! 换算动作本身仍只用契约层的 [`geom23_contracts::space::to_family`]。

use geom23_contracts::space::{EulerOrder, ForwardAxis, Handedness, SpaceConvention, UpAxis};

use crate::error::{Result, UsdError};

/// 一份 stage 声明的元数据。
///
/// 缺省值取 USD 官方默认（`upAxis = Y`、`metersPerUnit = 0.01`、每秒 24 timecode），
/// 与家族规范（米、24fps）差一个单位步进，读取时经 [`crate::space_convert`] 归一。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageMetadata {
    /// 上轴。
    pub up_axis: UpAxis,
    /// 1 个场景单位等于多少米（USD 默认 0.01）。
    pub meters_per_unit: f64,
    /// 1 个场景单位等于多少千克。
    pub kilograms_per_unit: f64,
    /// 每秒多少个 timecode（§2.5：`秒 = timecode / time_codes_per_second`）。
    pub time_codes_per_second: f64,
    /// 每秒帧数。
    pub frames_per_second: f64,
}

impl Default for StageMetadata {
    /// USD 官方默认：Y 上、厘米、24 timecode/秒。
    fn default() -> Self {
        Self {
            up_axis: UpAxis::Y,
            meters_per_unit: 0.01,
            kilograms_per_unit: 1.0,
            time_codes_per_second: 24.0,
            frames_per_second: 24.0,
        }
    }
}

impl StageMetadata {
    /// 转成契约的空间约定；USD 固定右手、欧拉 XYZ（§2.1）。
    ///
    /// 前向在 USD 里不独立声明，跟着上轴走：Y 上取 +Z（家族正面）；
    /// Z 上取 −Y（与 Blender 同口径，转过上轴后正好落到家族正面 +Z）。
    #[must_use]
    pub fn space(&self) -> SpaceConvention {
        let forward = match self.up_axis {
            UpAxis::Y => ForwardAxis::PosZ,
            UpAxis::Z => ForwardAxis::NegY,
        };
        SpaceConvention {
            up_axis: self.up_axis,
            meters_per_unit: self.meters_per_unit,
            kilograms_per_unit: self.kilograms_per_unit,
            handedness: Handedness::RightHanded,
            forward,
            euler: EulerOrder::Xyz,
            time_codes_per_frame: self.time_codes_per_second,
            frames_per_second: self.frames_per_second,
        }
    }

    /// 场景单位 → 米的等比系数。
    #[must_use]
    pub fn unit_scale(&self) -> f64 {
        self.meters_per_unit
    }

    /// 秒 → timecode。
    #[must_use]
    pub fn seconds_to_timecode(&self, seconds: f64) -> f64 {
        seconds * self.time_codes_per_second
    }

    /// timecode → 秒。
    #[must_use]
    pub fn timecode_to_seconds(&self, timecode: f64) -> f64 {
        if self.time_codes_per_second <= 0.0 {
            return timecode;
        }
        timecode / self.time_codes_per_second
    }

    /// 从 stage 读到的 token / 数值组装元数据；缺省项用 USD 默认，非法值报错。
    pub fn from_tokens(
        up_axis: Option<&str>,
        meters_per_unit: Option<f64>,
        kilograms_per_unit: Option<f64>,
        time_codes_per_second: Option<f64>,
        frames_per_second: Option<f64>,
    ) -> Result<Self> {
        let defaults = Self::default();
        let up_axis = match up_axis {
            None => defaults.up_axis,
            Some("Y") | Some("y") => UpAxis::Y,
            Some("Z") | Some("z") => UpAxis::Z,
            Some(other) => {
                let _ = other;
                return Err(UsdError::InvalidValue("upAxis must be Y or Z"));
            }
        };
        let meters_per_unit = meters_per_unit.unwrap_or(defaults.meters_per_unit);
        let kilograms_per_unit = kilograms_per_unit.unwrap_or(defaults.kilograms_per_unit);
        let time_codes_per_second = time_codes_per_second.unwrap_or(defaults.time_codes_per_second);
        let frames_per_second = frames_per_second.unwrap_or(defaults.frames_per_second);
        if !(meters_per_unit.is_finite() && meters_per_unit > 0.0) {
            return Err(UsdError::InvalidValue(
                "metersPerUnit must be finite and positive",
            ));
        }
        if !(kilograms_per_unit.is_finite() && kilograms_per_unit > 0.0) {
            return Err(UsdError::InvalidValue(
                "kilogramsPerUnit must be finite and positive",
            ));
        }
        if !(time_codes_per_second.is_finite() && time_codes_per_second > 0.0) {
            return Err(UsdError::InvalidValue(
                "timeCodesPerSecond must be finite and positive",
            ));
        }
        if !(frames_per_second.is_finite() && frames_per_second > 0.0) {
            return Err(UsdError::InvalidValue(
                "framesPerSecond must be finite and positive",
            ));
        }
        Ok(Self {
            up_axis,
            meters_per_unit,
            kilograms_per_unit,
            time_codes_per_second,
            frames_per_second,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_usd_not_the_family() {
        let metadata = StageMetadata::default();
        assert_eq!(metadata.up_axis, UpAxis::Y);
        assert_eq!(metadata.meters_per_unit, 0.01);
        assert_eq!(metadata.unit_scale(), 0.01);
        assert_eq!(metadata.space().meters_per_unit, 0.01);
        // 家族规范是米，USD 默认是厘米：两个值必须能区分
        assert_ne!(
            metadata.space().meters_per_unit,
            geom23_contracts::space::USD_DEFAULT.meters_per_unit
        );
    }

    #[test]
    fn time_conversion_roundtrips() {
        let metadata = StageMetadata {
            time_codes_per_second: 24.0,
            ..StageMetadata::default()
        };
        let seconds = metadata.timecode_to_seconds(48.0);
        assert!((seconds - 2.0).abs() < 1e-12);
        assert!((metadata.seconds_to_timecode(seconds) - 48.0).abs() < 1e-12);
    }

    #[test]
    fn tokens_override_defaults() {
        let metadata =
            StageMetadata::from_tokens(Some("Z"), Some(1.0), None, Some(25.0), None).unwrap();
        assert_eq!(metadata.up_axis, UpAxis::Z);
        assert_eq!(metadata.meters_per_unit, 1.0);
        assert_eq!(metadata.time_codes_per_second, 25.0);
        assert_eq!(metadata.kilograms_per_unit, 1.0);
    }

    #[test]
    fn bad_tokens_and_values_are_rejected() {
        assert!(StageMetadata::from_tokens(Some("X"), None, None, None, None).is_err());
        assert!(StageMetadata::from_tokens(None, Some(0.0), None, None, None).is_err());
        assert!(StageMetadata::from_tokens(None, Some(f64::NAN), None, None, None).is_err());
        assert!(StageMetadata::from_tokens(None, None, Some(-1.0), None, None).is_err());
        assert!(StageMetadata::from_tokens(None, None, None, Some(0.0), None).is_err());
        assert!(StageMetadata::from_tokens(None, None, None, None, Some(-24.0)).is_err());
    }
}
