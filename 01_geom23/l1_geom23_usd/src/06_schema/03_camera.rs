//! 相机 schema（`usd.md` §5 `schema`：相机的读写）。
//!
//! 参数直接复用契约层的 [`CameraParams`]（`00_doc/00_契约.md` §6 `camera`）：
//! 水平视场角、角度制、看向 −Z（§2.1）。单位是场景单位，读出后要乘
//! [`crate::metadata::StageMetadata::unit_scale`] 才是米。
//!
//! USD 侧落的是 `UsdGeomCamera` 的标准属性：`projection`（token）、
//! `clippingRange`（float2）、`focusDistance` / `fStop` / `focalLength` /
//! `horizontalAperture`（float）。水平视场角不是 USD 属性，而是由
//! `horizontalAperture` 与 `focalLength` 按 `fov = 2·atan(aperture / 2·focal)` 换算出来的，
//! 写的时候固定 `focalLength`、反解 `horizontalAperture`，保证读回来是同一个角度。

use geom23_contracts::camera::{CameraParams, Projection};

use crate::error::{Result, UsdError};
use crate::prim::Prim;
use crate::value::Value;

/// 投影类型属性。
pub const PROJECTION: &str = "projection";
/// 近 / 远裁剪面。
pub const CLIPPING_RANGE: &str = "clippingRange";
/// 对焦距离。
pub const FOCUS_DISTANCE: &str = "focusDistance";
/// 光圈 f 值。
pub const F_STOP: &str = "fStop";
/// 焦距（十个场景单位，USD 惯例）。
pub const FOCAL_LENGTH: &str = "focalLength";
/// 水平感光宽度。
pub const HORIZONTAL_APERTURE: &str = "horizontalAperture";
/// 垂直感光高度。
pub const VERTICAL_APERTURE: &str = "verticalAperture";

/// 写出去时固定使用的焦距：视场角全靠 `horizontalAperture` 反解。
const FIXED_FOCAL_LENGTH: f64 = 50.0;
/// USD 的缺省水平感光宽度（35mm 全画幅）。
const DEFAULT_HORIZONTAL_APERTURE: f64 = 20.955;
/// USD 的缺省垂直感光高度。
const DEFAULT_VERTICAL_APERTURE: f64 = 15.290;

/// 读相机参数。
pub fn read(prim: &Prim) -> Result<CameraParams> {
    let projection = match token(prim, PROJECTION)? {
        Some(token) => match token.as_str() {
            "perspective" => Projection::Perspective,
            "orthographic" => Projection::Orthographic,
            _ => {
                return Err(UsdError::Unsupported(
                    "schema::camera.read：未知 projection token",
                ))
            }
        },
        None => Projection::Perspective,
    };
    let (near, far) = match optional(prim, CLIPPING_RANGE)? {
        Some(Value::Vec2(items)) => (items[0], items[1]),
        Some(other) => return Err(mismatch("float2", &other)),
        None => (0.1, 1000.0),
    };
    let (_, focal_length) = sensor(prim)?;
    let aperture = optional_f64(prim, HORIZONTAL_APERTURE)?.unwrap_or(DEFAULT_HORIZONTAL_APERTURE);
    Ok(CameraParams {
        projection,
        horizontal_fov_deg: fov_deg(aperture, focal_length),
        clipping_range: (near, far),
        focus_distance: optional_f64(prim, FOCUS_DISTANCE)?.unwrap_or(0.0),
        f_stop: optional_f64(prim, F_STOP)?.unwrap_or(0.0),
    })
}

/// 写相机参数。
pub fn write(prim: &Prim, params: &CameraParams) -> Result<()> {
    let projection = match params.projection {
        Projection::Perspective => "perspective",
        Projection::Orthographic => "orthographic",
    };
    prim.attr(PROJECTION)
        .set(&Value::Token(projection.to_string()))?;
    prim.attr(CLIPPING_RANGE).set(&Value::Vec2([
        params.clipping_range.0,
        params.clipping_range.1,
    ]))?;
    prim.attr(FOCUS_DISTANCE)
        .set(&Value::Float(params.focus_distance as f32))?;
    prim.attr(F_STOP).set(&Value::Float(params.f_stop as f32))?;
    prim.attr(FOCAL_LENGTH)
        .set(&Value::Float(FIXED_FOCAL_LENGTH as f32))?;
    let aperture = 2.0 * FIXED_FOCAL_LENGTH * (params.horizontal_fov_deg.to_radians() / 2.0).tan();
    prim.attr(HORIZONTAL_APERTURE)
        .set(&Value::Float(aperture as f32))?;
    Ok(())
}

/// 读感光高度与焦距（`(verticalAperture, focalLength)`），两者都是 USD 的十个场景单位。
///
/// 上层拿它把视场角与像素宽高比换算成真正的焦距和传感器尺寸。
pub fn sensor(prim: &Prim) -> Result<(f64, f64)> {
    Ok((
        optional_f64(prim, VERTICAL_APERTURE)?.unwrap_or(DEFAULT_VERTICAL_APERTURE),
        optional_f64(prim, FOCAL_LENGTH)?.unwrap_or(FIXED_FOCAL_LENGTH),
    ))
}

/// 由感光宽度与焦距求水平视场角（度）。
#[must_use]
pub fn fov_deg(horizontal_aperture: f64, focal_length: f64) -> f64 {
    if focal_length.abs() < f64::EPSILON {
        return 0.0;
    }
    (2.0 * (horizontal_aperture / (2.0 * focal_length)).atan()).to_degrees()
}

/// 读一条浮点属性（`float` / `double` 都认）。
fn optional_f64(prim: &Prim, name: &str) -> Result<Option<f64>> {
    match optional(prim, name)? {
        Some(Value::Float(number)) => Ok(Some(f64::from(number))),
        Some(Value::Double(number)) => Ok(Some(number)),
        Some(other) => Err(mismatch("float", &other)),
        None => Ok(None),
    }
}

/// 读一条 token（`token` / `string` 都认）。
fn token(prim: &Prim, name: &str) -> Result<Option<String>> {
    match optional(prim, name)? {
        Some(Value::Token(text) | Value::String(text)) => Ok(Some(text)),
        Some(other) => Err(mismatch("token", &other)),
        None => Ok(None),
    }
}

/// 读一条属性，没写就是 `None`（不把"没写"当错误）。
fn optional(prim: &Prim, name: &str) -> Result<Option<Value>> {
    match prim.attr(name).get() {
        Ok(value) => Ok(Some(value)),
        Err(UsdError::NotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// 类型不符（带期望与实际 token）。
fn mismatch(expected: &str, got: &Value) -> UsdError {
    UsdError::TypeMismatch {
        expected: expected.to_string(),
        got: got.type_name().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Stage;

    fn params() -> CameraParams {
        CameraParams {
            projection: Projection::Perspective,
            horizontal_fov_deg: 50.0,
            clipping_range: (0.1, 1000.0),
            focus_distance: 10.0,
            f_stop: 2.8,
        }
    }

    fn stage_with_camera() -> Stage {
        let mut stage = Stage::create().unwrap();
        stage.define_prim("/World", "Xform").unwrap();
        stage.define_prim("/World/Cam", "Camera").unwrap();
        stage.define_prim("/World/Cam2", "Camera").unwrap();
        stage
    }

    #[test]
    fn camera_round_trips_through_a_stage() {
        let stage = stage_with_camera();
        let prim = stage.prim_at("/World/Cam").unwrap();
        write(&prim, &params()).unwrap();
        let read_back = read(&prim).unwrap();
        assert_eq!(read_back.projection, Projection::Perspective);
        assert!((read_back.horizontal_fov_deg - 50.0).abs() < 1e-3);
        assert!((read_back.clipping_range.0 - 0.1).abs() < 1e-4);
        assert!((read_back.clipping_range.1 - 1000.0).abs() < 1e-2);
        assert!((read_back.focus_distance - 10.0).abs() < 1e-4);
        assert!((read_back.f_stop - 2.8).abs() < 1e-4);
        assert_eq!(prim.attr(PROJECTION).type_name().unwrap(), "token");
        assert_eq!(prim.attr(CLIPPING_RANGE).type_name().unwrap(), "float2");
    }

    #[test]
    fn missing_attributes_fall_back_to_usd_defaults() {
        let stage = stage_with_camera();
        let prim = stage.prim_at("/World/Cam").unwrap();
        let read_back = read(&prim).unwrap();
        assert_eq!(read_back.projection, Projection::Perspective);
        assert!((read_back.clipping_range.0 - 0.1).abs() < 1e-4);
        let (vertical, focal) = sensor(&prim).unwrap();
        assert!((vertical - DEFAULT_VERTICAL_APERTURE).abs() < 1e-9);
        assert!((focal - FIXED_FOCAL_LENGTH).abs() < 1e-9);
        // 缺省感光宽度 + 缺省焦距 = 35mm 全画幅的约 47° 水平视场
        assert!((read_back.horizontal_fov_deg - fov_deg(20.955, 50.0)).abs() < 1e-9);
    }

    #[test]
    fn orthographic_projection_round_trips() {
        let stage = stage_with_camera();
        let prim = stage.prim_at("/World/Cam").unwrap();
        let mut ortho = params();
        ortho.projection = Projection::Orthographic;
        write(&prim, &ortho).unwrap();
        assert_eq!(read(&prim).unwrap().projection, Projection::Orthographic);
    }

    #[test]
    fn wrong_types_and_unknown_tokens_are_reported() {
        let stage = stage_with_camera();
        let wrong_type = stage.prim_at("/World/Cam").unwrap();
        wrong_type.attr(PROJECTION).set(&Value::Int(3)).unwrap();
        assert!(matches!(
            read(&wrong_type),
            Err(UsdError::TypeMismatch { .. })
        ));
        let unknown = stage.prim_at("/World/Cam2").unwrap();
        unknown
            .attr(PROJECTION)
            .set(&Value::Token("fisheye".to_string()))
            .unwrap();
        assert!(matches!(read(&unknown), Err(UsdError::Unsupported(_))));
    }

    #[test]
    fn camera_params_come_from_contracts() {
        let value = params();
        assert_eq!(value.projection, Projection::Perspective);
        assert_eq!(value.clipping_range.0, 0.1);
        // 35mm 电影画幅（感光宽 20.955）+ 50mm 焦距 ⇒ 水平视场约 23.7°，与 OpenUSD 缺省一致。
        assert!((fov_deg(20.955, 50.0) - 23.7).abs() < 0.1);
    }
}
