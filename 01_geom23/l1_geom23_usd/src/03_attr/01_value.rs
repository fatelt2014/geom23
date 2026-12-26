//! 属性值域（`usd.md` §5 `attr`：属性的读写、类型、数组值）。
//!
//! **类型本体在契约**：`geom23_contracts::usd::Value`（`00_doc/00_契约.md` §7 usd 行、
//! §10-12「一个名词一处定义」），本模块只再导出它。通用量（`Quat` / `Color4`）就是
//! 契约 `base` 里的交换类型，不另写第二份。
//!
//! 未覆盖的 USD 类型读到就返回 [`crate::error::UsdError::Unsupported`]，不做隐式降级。

pub use geom23_contracts::usd::Value;

#[cfg(test)]
mod tests {
    use geom23_contracts::base::{Color4, Quat};

    use super::*;
    use crate::path::{parse, SdfPath};

    #[test]
    fn scalar_type_tokens_and_lengths() {
        assert_eq!(Value::Bool(true).type_name(), "bool");
        assert_eq!(Value::Double(1.0).type_name(), "double");
        assert_eq!(Value::Vec3([0.0; 3]).type_name(), "float3");
        assert_eq!(Value::Path(SdfPath::root()).type_name(), "path");
        assert_eq!(Value::Color4(Color4::default()).len(), 1);
        assert!(!Value::Double(0.0).is_array());
        assert!(!Value::Double(0.0).is_empty());
    }

    #[test]
    fn array_type_tokens_and_lengths() {
        let points = Value::Vec3Array(vec![[0.0; 3]; 4]);
        assert_eq!(points.type_name(), "float3[]");
        assert!(points.is_array());
        assert_eq!(points.len(), 4);
        assert!(!points.is_empty());

        let empty = Value::IntArray(Vec::new());
        assert!(empty.is_array());
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
    }

    #[test]
    fn quat_uses_the_contract_type() {
        let value = Value::Quat(Quat::default());
        assert_eq!(value.type_name(), "quatd");
        match value {
            Value::Quat(quat) => assert_eq!(quat.w, 1.0),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn matrix4d_is_a_scalar_with_its_own_token() {
        let matrix = Value::Matrix4d([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [2.0, 3.0, 4.0, 1.0],
        ]);
        assert_eq!(matrix.type_name(), "matrix4d");
        assert!(!matrix.is_array());
        assert_eq!(matrix.len(), 1);
        assert!(!matrix.is_empty());
        match matrix {
            Value::Matrix4d(rows) => assert_eq!(rows[3], [2.0, 3.0, 4.0, 1.0]),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn path_values_hold_a_real_sdf_path() {
        let target = parse("/World/Looks/Mat").unwrap();
        match Value::Path(target.clone()) {
            Value::Path(path) => assert_eq!(path, target),
            other => panic!("unexpected: {other:?}"),
        }
    }
}
