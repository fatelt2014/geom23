//! USD 值 ↔ 契约类型（`usd.md` §5 `convert`）。
//!
//! 家族里「一个点」「一个颜色」「一个四元数」只有契约层一份定义（`00_doc/00_契约.md` §10-12），
//! 这里只做搬运与类型收口：`float` / `int` 归一到 `f64`，`color3f` 补 alpha = 1。
//! 网格几何的互转不在这里（归 `geom23_mesh` 的 convert 模块，`usd.md` §10）。

use geom23_contracts::base::{Color4, Point3D, Quat, Vector3};

use crate::error::{Result, UsdError};
use crate::value::Value;

/// 任意数值型 → `f64`（`float` / `int` 一并收口，§7「对外用 f64」）。
pub fn value_to_f64(value: &Value) -> Result<f64> {
    match value {
        Value::Double(number) => Ok(*number),
        Value::Float(number) => Ok(f64::from(*number)),
        Value::Int(number) => Ok(f64::from(*number)),
        Value::Bool(flag) => Ok(if *flag { 1.0 } else { 0.0 }),
        other => Err(mismatch("double", other)),
    }
}

/// `float3` / `point3f` / `normal3f` → [`Point3D`]。
pub fn value_to_point3(value: &Value) -> Result<Point3D> {
    match value {
        Value::Vec3([x, y, z]) => Ok(Point3D {
            x: *x,
            y: *y,
            z: *z,
        }),
        other => Err(mismatch("float3", other)),
    }
}

/// [`Point3D`] → `float3`。
#[must_use]
pub fn point3_to_value(point: Point3D) -> Value {
    Value::Vec3([point.x, point.y, point.z])
}

/// `float3` → [`Vector3`]。
pub fn value_to_vector3(value: &Value) -> Result<Vector3> {
    match value {
        Value::Vec3([x, y, z]) => Ok(Vector3 {
            x: *x,
            y: *y,
            z: *z,
        }),
        other => Err(mismatch("float3", other)),
    }
}

/// [`Vector3`] → `float3`。
#[must_use]
pub fn vector3_to_value(vector: Vector3) -> Value {
    Value::Vec3([vector.x, vector.y, vector.z])
}

/// `color4f` / `color3f` / `float4` → [`Color4`]（线性、非预乘，§2.3；`color3f` 的 alpha 取 1）。
pub fn value_to_color4(value: &Value) -> Result<Color4> {
    match value {
        Value::Color4(color) => Ok(*color),
        Value::Color3([r, g, b]) => Ok(Color4 {
            r: *r as f32,
            g: *g as f32,
            b: *b as f32,
            a: 1.0,
        }),
        Value::Vec4([r, g, b, a]) => Ok(Color4 {
            r: *r as f32,
            g: *g as f32,
            b: *b as f32,
            a: *a as f32,
        }),
        other => Err(mismatch("color4f", other)),
    }
}

/// [`Color4`] → `color4f`。
#[must_use]
pub fn color4_to_value(color: Color4) -> Value {
    Value::Color4(color)
}

/// `quatd` / `quatf` → [`Quat`]（`(w, x, y, z)`，§2.2）。
pub fn value_to_quat(value: &Value) -> Result<Quat> {
    match value {
        Value::Quat(quat) => Ok(*quat),
        Value::Vec4([w, x, y, z]) => Ok(Quat {
            w: *w,
            x: *x,
            y: *y,
            z: *z,
        }),
        other => Err(mismatch("quatd", other)),
    }
}

/// [`Quat`] → `quatd`。
#[must_use]
pub fn quat_to_value(quat: Quat) -> Value {
    Value::Quat(quat)
}

/// 每个面的顶点数 → `int[]`（USD 用 `int[]`，这里先收成 `u32` 再交给 `i32`）。
#[must_use]
pub fn counts_to_value(counts: &[u32]) -> Value {
    Value::IntArray(counts.iter().map(|count| *count as i32).collect())
}

/// `int[]` → 顶点数 / 索引数组。
pub fn value_to_indices(value: &Value) -> Result<Vec<u32>> {
    match value {
        Value::IntArray(values) => values
            .iter()
            .map(|item| {
                u32::try_from(*item)
                    .map_err(|_| UsdError::InvalidValue("negative index in int[] attribute"))
            })
            .collect(),
        other => Err(mismatch("int[]", other)),
    }
}

/// 顶点坐标 → `float3[]`。
#[must_use]
pub fn points_to_value(points: &[[f64; 3]]) -> Value {
    Value::Vec3Array(points.to_vec())
}

/// 类型不符时的错误（带期望的 USD 类型 token 与实际 token）。
fn mismatch(expected: &str, value: &Value) -> UsdError {
    UsdError::TypeMismatch {
        expected: expected.to_string(),
        got: value.type_name().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_collapse_to_f64() {
        assert_eq!(value_to_f64(&Value::Double(2.5)).unwrap(), 2.5);
        assert_eq!(value_to_f64(&Value::Float(0.5)).unwrap(), 0.5);
        assert_eq!(value_to_f64(&Value::Int(-3)).unwrap(), -3.0);
        assert_eq!(value_to_f64(&Value::Bool(true)).unwrap(), 1.0);
        assert!(matches!(
            value_to_f64(&Value::Token("x".to_string())),
            Err(UsdError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn points_and_vectors_roundtrip() {
        let point = Point3D {
            x: 1.0,
            y: -2.0,
            z: 3.0,
        };
        let value = point3_to_value(point);
        assert_eq!(value_to_point3(&value).unwrap(), point);

        let vector = Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        };
        assert_eq!(value_to_vector3(&vector3_to_value(vector)).unwrap(), vector);
    }

    #[test]
    fn colors_default_alpha_and_keep_linear_values() {
        let color3 = value_to_color4(&Value::Color3([1.0, 0.5, 0.0])).unwrap();
        assert_eq!(color3.a, 1.0);
        assert_eq!(color3.r, 1.0);

        let color4 = Color4 {
            r: 0.25,
            g: 0.5,
            b: 0.75,
            a: 0.5,
        };
        assert_eq!(value_to_color4(&color4_to_value(color4)).unwrap(), color4);
        assert!(matches!(
            value_to_color4(&Value::Double(1.0)),
            Err(UsdError::TypeMismatch { .. })
        ));
    }

    #[test]
    fn quats_use_wxyz_order() {
        let quat = Quat {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        assert_eq!(value_to_quat(&quat_to_value(quat)).unwrap(), quat);
        assert_eq!(
            value_to_quat(&Value::Vec4([0.0, 1.0, 0.0, 0.0])).unwrap(),
            Quat {
                w: 0.0,
                x: 1.0,
                y: 0.0,
                z: 0.0,
            }
        );
    }

    #[test]
    fn index_arrays_reject_negative_values() {
        let counts = counts_to_value(&[4, 3]);
        assert_eq!(value_to_indices(&counts).unwrap(), vec![4, 3]);
        assert!(matches!(
            value_to_indices(&Value::IntArray(vec![-1])),
            Err(UsdError::InvalidValue(_))
        ));
        assert!(matches!(
            value_to_indices(&Value::FloatArray(vec![1.0])),
            Err(UsdError::TypeMismatch { .. })
        ));

        let points = points_to_value(&[[0.0, 1.0, 2.0]]);
        assert_eq!(points.type_name(), "float3[]");
    }
}
