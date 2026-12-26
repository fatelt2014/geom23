//! stage 元数据 ↔ 契约空间约定（`usd.md` §5 `convert` §7）。
//!
//! USD 的 stage 只声明 `upAxis` / `metersPerUnit` / `timeCodesPerSecond` 等；手性、正面、
//! 欧拉顺序在 USD 里是固定的（右手、+Z、XYZ），所以这里补全成一份
//! [`SpaceConvention`]，换算动作仍交给契约层的
//! [`geom23_contracts::space::to_family`]（边界转换只做一次，§2.1）。

use geom23_contracts::error::ContractError;
use geom23_contracts::space::{to_family, AffineTransform, Handedness, SpaceConvention, UpAxis};

use crate::error::{Result, UsdError};
use crate::metadata::StageMetadata;

/// 元数据 → 契约空间约定。
#[must_use]
pub fn space_from_metadata(metadata: &StageMetadata) -> SpaceConvention {
    metadata.space()
}

/// 契约空间约定 → 元数据；USD 只存得下能表达的那几项。
#[must_use]
pub fn metadata_from_space(space: &SpaceConvention) -> StageMetadata {
    StageMetadata {
        up_axis: space.up_axis,
        meters_per_unit: space.meters_per_unit,
        kilograms_per_unit: space.kilograms_per_unit,
        time_codes_per_second: space.time_codes_per_frame,
        frames_per_second: space.frames_per_second,
    }
}

/// 元数据里的上轴 token（`"Y"` / `"Z"`），写 stage 时用。
#[must_use]
pub fn up_axis_token(metadata: &StageMetadata) -> &'static str {
    match metadata.up_axis {
        UpAxis::Y => "Y",
        UpAxis::Z => "Z",
    }
}

/// 场景单位 → 米的等比系数。
#[must_use]
pub fn unit_scale(metadata: &StageMetadata) -> f64 {
    metadata.unit_scale()
}

/// 读入方向的边界步进（单位 → 上轴 → 前向 → 手性）。
///
/// USD 固定右手 +Z，所以只有单位与上轴会动；非法组合由契约层返回 `Unsupported`，
/// 这里原样透传，**不猜**（`00_doc/00_契约.md` §2.7）。
pub fn to_family_transform(metadata: &StageMetadata) -> Result<AffineTransform> {
    map_contract(to_family(&metadata.space()))
}

/// 写出方向的边界步进，与 [`to_family_transform`] 互逆。
pub fn from_family_transform(metadata: &StageMetadata) -> Result<AffineTransform> {
    map_contract(geom23_contracts::space::from_family(&metadata.space()))
}

/// 契约错误 → 本层错误：`Unsupported` 原样透传，其余折成 `Backend`。
fn map_contract(
    result: core::result::Result<AffineTransform, ContractError>,
) -> Result<AffineTransform> {
    result.map_err(|err| match err {
        ContractError::Unsupported(what) => UsdError::Unsupported(what),
        other => UsdError::Backend(other.to_string()),
    })
}

/// stage 必须满足的手性（USD 只有右手）。
#[must_use]
pub fn handedness() -> Handedness {
    Handedness::RightHanded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_stage_scales_centimetres_to_metres() {
        let metadata = StageMetadata::default();
        let rows = to_family_transform(&metadata).unwrap().rows();
        assert!((rows[0][0] - 0.01).abs() < 1e-12, "USD 默认 stage 是厘米");
        assert!((rows[1][1] - 0.01).abs() < 1e-12);
        assert_eq!(unit_scale(&metadata), 0.01);
    }

    #[test]
    fn metre_stage_with_y_up_is_identity() {
        let metadata = StageMetadata::from_tokens(Some("Y"), Some(1.0), None, None, None).unwrap();
        assert_eq!(
            to_family_transform(&metadata).unwrap(),
            AffineTransform::IDENTITY
        );
        assert_eq!(up_axis_token(&metadata), "Y");
    }

    #[test]
    fn z_up_stage_gets_the_rotation_not_a_yaw_patch() {
        let metadata = StageMetadata::from_tokens(Some("Z"), Some(1.0), None, None, None).unwrap();
        let transform = to_family_transform(&metadata).unwrap();
        assert_ne!(transform, AffineTransform::IDENTITY);
        // 与反向互为逆：来回一次回到单位阵（浮点容差内）
        let back = from_family_transform(&metadata).unwrap();
        let rows = transform.rows();
        let back_rows = back.rows();
        for (row, lhs_row) in rows.iter().enumerate() {
            let mut columns = [0.0_f64; 4];
            for (k, lhs) in lhs_row.iter().enumerate() {
                for (column, value) in back_rows[k].iter().enumerate() {
                    columns[column] += lhs * value;
                }
            }
            for (column, product) in columns.iter().enumerate() {
                let expected = if row == column { 1.0 } else { 0.0 };
                assert!(
                    (product - expected).abs() < 1e-12,
                    "row {row} column {column} 应该回到单位阵"
                );
            }
        }
    }

    #[test]
    fn metadata_and_space_roundtrip() {
        let metadata = StageMetadata {
            up_axis: UpAxis::Z,
            meters_per_unit: 1.0,
            kilograms_per_unit: 1.0,
            time_codes_per_second: 25.0,
            frames_per_second: 25.0,
        };
        let space = space_from_metadata(&metadata);
        assert_eq!(space.up_axis, UpAxis::Z);
        assert_eq!(space.handedness, handedness());
        assert_eq!(metadata_from_space(&space), metadata);
    }
}
