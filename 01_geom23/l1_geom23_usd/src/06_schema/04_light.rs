//! 灯光 schema（`usd.md` §5 `schema`：灯光的读写）。
//!
//! 对齐 `UsdLux`：类型（由节点类型名决定）、强度与曝光（有效强度 `value × 2^exposure`，§2.4）、
//! 颜色、聚光锥角。单位随类型：点光 / 聚光 candela、面光 nit、平行光无单位辐照 ——
//! 都由契约层的 [`LightKind`] 说明，本模块只搬运数值。
//!
//! 强度不再用 `UsdLux` 的 `intensity × 2^exposure` 之外的私有口径：`inputs:intensity`
//! 与 `inputs:exposure` 分开写，读出来再合成 [`LightIntensity`]，与 OpenUSD 一致。

use geom23_contracts::base::Color4;
use geom23_contracts::light::{LightIntensity, LightKind};

use crate::error::{Result, UsdError};
use crate::prim::Prim;
use crate::value::Value;

/// 强度输入（`float`）。
pub const INPUT_INTENSITY: &str = "inputs:intensity";
/// 曝光输入（`float`，2 的幂次）。
pub const INPUT_EXPOSURE: &str = "inputs:exposure";
/// 颜色输入（`color3f`，线性）。
pub const INPUT_COLOR: &str = "inputs:color";
/// 聚光锥角输入（`float`，角度制）。
pub const INPUT_CONE_ANGLE: &str = "inputs:coneAngle";

/// `UsdLux` 的聚光缺省锥角（度）。
const DEFAULT_CONE_ANGLE: f64 = 90.0;

/// 读灯光类型（`UsdLuxPointLight` / `SpotLight` / `AreaLight` / `DistantLight` 及其族变体）。
pub fn kind(prim: &Prim) -> Result<LightKind> {
    let type_name = prim.type_name()?;
    if type_name.is_empty() {
        return Err(UsdError::Unsupported("schema::light.kind：节点没有类型名"));
    }
    match type_name.as_str() {
        "PointLight" | "SphereLight" => Ok(LightKind::Point),
        "SpotLight" => Ok(LightKind::Spot),
        "AreaLight" | "RectLight" | "DiskLight" | "CylinderLight" => Ok(LightKind::Area),
        "DistantLight" => Ok(LightKind::Distant),
        _ => Err(UsdError::Unsupported(
            "schema::light.kind：不是 UsdLux 的灯光节点",
        )),
    }
}

/// 读强度与曝光。
pub fn intensity(prim: &Prim) -> Result<LightIntensity> {
    Ok(LightIntensity {
        value: optional_f64(prim, INPUT_INTENSITY)?.unwrap_or(1.0),
        exposure: optional_f64(prim, INPUT_EXPOSURE)?.unwrap_or(0.0),
    })
}

/// 写强度与曝光。
pub fn set_intensity(prim: &Prim, intensity: LightIntensity) -> Result<()> {
    prim.attr(INPUT_INTENSITY)
        .set(&Value::Float(intensity.value as f32))?;
    prim.attr(INPUT_EXPOSURE)
        .set(&Value::Float(intensity.exposure as f32))
}

/// 读颜色（线性、非预乘，§2.3）；USD 里只有三通道，alpha 补 1。
pub fn color(prim: &Prim) -> Result<Color4> {
    match optional(prim, INPUT_COLOR)? {
        Some(Value::Color3(items) | Value::Vec3(items)) => Ok(Color4 {
            r: items[0] as f32,
            g: items[1] as f32,
            b: items[2] as f32,
            a: 1.0,
        }),
        Some(Value::Color4(value)) => Ok(value),
        Some(other) => Err(mismatch("color3f", &other)),
        None => Ok(Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        }),
    }
}

/// 写颜色（`color3f`，丢掉 alpha：USD 的灯光颜色只有三通道）。
pub fn set_color(prim: &Prim, color: Color4) -> Result<()> {
    prim.attr(INPUT_COLOR).set(&Value::Color3([
        f64::from(color.r),
        f64::from(color.g),
        f64::from(color.b),
    ]))
}

/// 读聚光的锥角（度）；非聚光返回 `None`。
pub fn cone_angle_deg(prim: &Prim) -> Result<Option<f64>> {
    match kind(prim)? {
        LightKind::Spot => Ok(Some(
            optional_f64(prim, INPUT_CONE_ANGLE)?.unwrap_or(DEFAULT_CONE_ANGLE),
        )),
        _ => Ok(None),
    }
}

/// 写聚光锥角（度）；非聚光报 `Unsupported`，不往点光上写一条无害但会误导的属性。
pub fn set_cone_angle_deg(prim: &Prim, degrees: f64) -> Result<()> {
    match kind(prim)? {
        LightKind::Spot => prim
            .attr(INPUT_CONE_ANGLE)
            .set(&Value::Float(degrees as f32)),
        _ => Err(UsdError::Unsupported(
            "schema::light.set_cone_angle：只有聚光有锥角",
        )),
    }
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

/// 读一条属性，没写就是 `None`。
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

    fn stage_with_lights() -> Stage {
        let mut stage = Stage::create().unwrap();
        stage.define_prim("/World", "Xform").unwrap();
        stage.define_prim("/World/Key", "DistantLight").unwrap();
        stage.define_prim("/World/Spot", "SpotLight").unwrap();
        stage
    }

    #[test]
    fn light_kind_comes_from_the_type_name() {
        let stage = stage_with_lights();
        let key = stage.prim_at("/World/Key").unwrap();
        assert_eq!(kind(&key).unwrap(), LightKind::Distant);
        let spot = stage.prim_at("/World/Spot").unwrap();
        assert_eq!(kind(&spot).unwrap(), LightKind::Spot);
        let world = stage.prim_at("/World").unwrap();
        assert!(matches!(kind(&world), Err(UsdError::Unsupported(_))));
    }

    #[test]
    fn intensity_color_and_cone_round_trip() {
        let stage = stage_with_lights();
        let spot = stage.prim_at("/World/Spot").unwrap();
        let strong = LightIntensity {
            value: 10.0,
            exposure: 2.0,
        };
        set_intensity(&spot, strong).unwrap();
        set_color(
            &spot,
            Color4 {
                r: 0.5,
                g: 0.25,
                b: 1.0,
                a: 1.0,
            },
        )
        .unwrap();
        set_cone_angle_deg(&spot, 45.0).unwrap();

        let read_back = intensity(&spot).unwrap();
        assert!((read_back.value - 10.0).abs() < 1e-4);
        assert!((read_back.exposure - 2.0).abs() < 1e-4);
        assert!((read_back.effective() - 40.0).abs() < 1e-3);
        let read_color = color(&spot).unwrap();
        assert!((read_color.r - 0.5).abs() < 1e-6);
        assert!((read_color.b - 1.0).abs() < 1e-6);
        assert!((read_color.a - 1.0).abs() < 1e-6);
        assert!((cone_angle_deg(&spot).unwrap().unwrap() - 45.0).abs() < 1e-4);

        // USD 口径：强度与曝光分开两条，颜色是 color3f。
        assert_eq!(spot.attr(INPUT_INTENSITY).type_name().unwrap(), "float");
        assert_eq!(spot.attr(INPUT_COLOR).type_name().unwrap(), "color3f");
    }

    #[test]
    fn defaults_are_neutral_and_cone_is_spot_only() {
        let stage = stage_with_lights();
        let key = stage.prim_at("/World/Key").unwrap();
        let read_back = intensity(&key).unwrap();
        assert!((read_back.value - 1.0).abs() < 1e-9);
        assert!((read_back.exposure - 0.0).abs() < 1e-9);
        assert!((color(&key).unwrap().r - 1.0).abs() < 1e-9);
        assert_eq!(cone_angle_deg(&key).unwrap(), None);
        assert!(matches!(
            set_cone_angle_deg(&key, 30.0),
            Err(UsdError::Unsupported(_))
        ));
        // 聚光没写锥角时给 USD 缺省 90°
        let spot = stage.prim_at("/World/Spot").unwrap();
        assert!((cone_angle_deg(&spot).unwrap().unwrap() - 90.0).abs() < 1e-9);
    }

    #[test]
    fn wrong_types_are_reported() {
        let stage = stage_with_lights();
        let key = stage.prim_at("/World/Key").unwrap();
        key.attr(INPUT_INTENSITY).set(&Value::Int(1)).unwrap();
        assert!(matches!(
            intensity(&key),
            Err(UsdError::TypeMismatch { .. })
        ));
        key.attr(INPUT_COLOR).set(&Value::Int(1)).unwrap();
        assert!(matches!(color(&key), Err(UsdError::TypeMismatch { .. })));
    }
}
