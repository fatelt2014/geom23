//! 变换 schema（`usd.md` §5 `schema`：变换的读写）。
//!
//! 对齐 `UsdGeomXformable`：`xformOpOrder`（op 的顺序）+ `xformOp:translate` /
//! `xformOp:rotateXYZ` / `xformOp:scale`（+ `xformOp:translate:pivot` / `xformOp:transform`）。组合出的矩阵用
//! 契约层的 [`AffineTransform`]（行主序、行向量左乘，§2.2），不另造一套矩阵类型。
//!
//! 两个口径：
//! - **op 顺序只认 `xformOpOrder`**，作者没写就按 USD 的缺省口径当「没有 op」处理，
//!   不替作者猜顺序；`local_transform` 遇到底座不支持的 op（`rotateQuat`、`orient`）如实报
//!   `Unsupported`，不静默跳过。
//! - **`xformOp:transform`（整矩阵）走 `matrix4d` 值域**（`Value::Matrix4d`，行主序、行向量口径），
//!   `local_transform` 能读、[`Xformable::set_matrix_transform`] 能写；`set_local_transform`
//!   仍优先拆 TRS 三件套（DCC 认得更准），拆不出来时调用方可直接落整矩阵。

use geom23_contracts::base::{Quat, Vector3};
use geom23_contracts::space::AffineTransform;

use crate::error::{Result, UsdError};
use crate::prim::Prim;
use crate::value::Value;

/// 平移 op。
pub const OP_TRANSLATE: &str = "xformOp:translate";
/// 绕 X→Y→Z 顺序旋转的 op，角度制。
pub const OP_ROTATE_XYZ: &str = "xformOp:rotateXYZ";
/// 缩放 op。
pub const OP_SCALE: &str = "xformOp:scale";
/// 整矩阵 op（`matrix4d`，行主序、行向量口径）。
pub const OP_TRANSFORM: &str = "xformOp:transform";
/// 轴心平移 op。
pub const OP_PIVOT: &str = "xformOp:translate:pivot";
/// op 顺序属性。
pub const OP_ORDER: &str = "xformOpOrder";

/// 一个可变换节点的读写句柄。
#[derive(Clone, Copy, Debug)]
pub struct Xformable<'a> {
    prim: &'a Prim,
}

impl<'a> Xformable<'a> {
    /// 包一个节点（不校验类型）。
    #[must_use]
    pub fn new(prim: &'a Prim) -> Self {
        Self { prim }
    }

    /// 底层节点。
    #[must_use]
    pub fn prim(&self) -> &'a Prim {
        self.prim
    }

    /// `xformOpOrder`：op 的名字序列（作者没写就是空）。
    pub fn op_order(&self) -> Result<Vec<String>> {
        match self.prim.attr(OP_ORDER).get() {
            Ok(Value::TokenArray(items) | Value::StringArray(items)) => Ok(items),
            Ok(other) => Err(UsdError::TypeMismatch {
                expected: "token[]".to_string(),
                got: other.type_name().to_string(),
            }),
            Err(UsdError::NotFound(_)) => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    /// 局部变换：把 op 栈按 `xformOpOrder` 的顺序合成一个矩阵。
    ///
    /// 行向量口径 `p' = p · M`：`xformOpOrder` 里**靠后的 op 先作用**于点，
    /// 所以合成是 `M = op_n · … · op_2 · op_1`（与 OpenUSD 的
    /// `xformOpOrder = [translate, rotateXYZ, scale]` ⇒ 先缩放、再转、最后平移一致）。
    pub fn local_transform(&self) -> Result<AffineTransform> {
        let mut matrix = AffineTransform::IDENTITY;
        for op in self.op_order()? {
            let step = match op.as_str() {
                OP_TRANSLATE => translation(self.translate()?),
                OP_ROTATE_XYZ => rotation_xyz(self.rotate_xyz_deg()?),
                OP_SCALE => scaling(self.scale()?),
                OP_PIVOT => continue,
                OP_TRANSFORM => self.matrix_transform()?,
                _ => {
                    return Err(UsdError::Unsupported(
                        "schema::xform.local_transform：不支持的 xformOp（只认 translate/rotateXYZ/scale）",
                    ))
                }
            };
            matrix = AffineTransform::from_rows(multiply(step.rows(), matrix.rows()));
        }
        Ok(matrix)
    }

    /// 写入一个整体局部变换：按平移 → 旋转 → 缩放拆成三件套（TRS）。
    ///
    /// 拆不出三件套的矩阵（含切变、非正交基、退化缩放）如实报错，不写一份近似的 `.usda`。
    pub fn set_local_transform(&self, transform: &AffineTransform) -> Result<()> {
        let (translate, rotate, scale) = decompose(transform)?;
        self.set_translate(translate)?;
        self.set_rotate_xyz_deg(rotate)?;
        self.set_scale(scale)?;
        self.set_op_order(&[OP_TRANSLATE, OP_ROTATE_XYZ, OP_SCALE])
    }

    /// 写 `xformOpOrder`。
    pub fn set_op_order(&self, ops: &[&str]) -> Result<()> {
        self.prim.attr(OP_ORDER).set_typed(
            "uniform token[]",
            &Value::TokenArray(ops.iter().map(|op| (*op).to_string()).collect()),
        )
    }

    /// 清空 op 栈：`xformOpOrder = []`，并清掉三件套的值。
    ///
    /// 不删属性（`StageData` 只支持删节点），留空声明等价于「没有变换」。
    pub fn reset_xform_stack(&self) -> Result<()> {
        self.set_op_order(&[])?;
        for name in [
            OP_TRANSLATE,
            OP_ROTATE_XYZ,
            OP_SCALE,
            OP_PIVOT,
            OP_TRANSFORM,
        ] {
            let attr = self.prim.attr(name);
            if attr.has_value()? {
                attr.clear()?;
            }
        }
        Ok(())
    }

    /// `xformOp:translate`（没写就是原点）。
    pub fn translate(&self) -> Result<Vector3> {
        match self.prim.attr(OP_TRANSLATE).get() {
            Ok(Value::Vec3(items)) => Ok(vec3(items)),
            Ok(other) => Err(mismatch("double3", &other)),
            Err(UsdError::NotFound(_)) => Ok(ZERO),
            Err(error) => Err(error),
        }
    }

    /// 写 `xformOp:translate`。
    pub fn set_translate(&self, translate: Vector3) -> Result<()> {
        self.prim.attr(OP_TRANSLATE).set_typed(
            "double3",
            &Value::Vec3([translate.x, translate.y, translate.z]),
        )
    }

    /// `xformOp:rotateXYZ`，角度制（§2.2）；没写就是不转。
    pub fn rotate_xyz_deg(&self) -> Result<Vector3> {
        match self.prim.attr(OP_ROTATE_XYZ).get() {
            Ok(Value::Vec3(items)) => Ok(vec3(items)),
            Ok(other) => Err(mismatch("double3", &other)),
            Err(UsdError::NotFound(_)) => Ok(ZERO),
            Err(error) => Err(error),
        }
    }

    /// 写 `xformOp:rotateXYZ`，角度制。
    pub fn set_rotate_xyz_deg(&self, degrees: Vector3) -> Result<()> {
        self.prim
            .attr(OP_ROTATE_XYZ)
            .set_typed("double3", &Value::Vec3([degrees.x, degrees.y, degrees.z]))
    }

    /// `xformOp:scale`（没写就是不缩放，给 1）。
    pub fn scale(&self) -> Result<Vector3> {
        match self.prim.attr(OP_SCALE).get() {
            Ok(Value::Vec3(items)) => Ok(vec3(items)),
            Ok(other) => Err(mismatch("double3", &other)),
            Err(UsdError::NotFound(_)) => Ok(UNIT),
            Err(error) => Err(error),
        }
    }

    /// 写 `xformOp:scale`。
    pub fn set_scale(&self, scale: Vector3) -> Result<()> {
        self.prim
            .attr(OP_SCALE)
            .set_typed("double3", &Value::Vec3([scale.x, scale.y, scale.z]))
    }

    /// 轴心点（`xformOp:translate:pivot`）；没有则为原点。
    pub fn pivot(&self) -> Result<Vector3> {
        match self.prim.attr(OP_PIVOT).get() {
            Ok(Value::Vec3(items)) => Ok(vec3(items)),
            Ok(other) => Err(mismatch("double3", &other)),
            Err(UsdError::NotFound(_)) => Ok(ZERO),
            Err(error) => Err(error),
        }
    }

    /// 写轴心点。
    pub fn set_pivot(&self, pivot: Vector3) -> Result<()> {
        self.prim
            .attr(OP_PIVOT)
            .set_typed("double3", &Value::Vec3([pivot.x, pivot.y, pivot.z]))
    }

    /// `xformOp:transform`（整矩阵，行主序、行向量口径）；没写就是单位阵。
    pub fn matrix_transform(&self) -> Result<AffineTransform> {
        match self.prim.attr(OP_TRANSFORM).get() {
            Ok(Value::Matrix4d(rows)) => Ok(AffineTransform::from_rows(rows)),
            Ok(other) => Err(mismatch("matrix4d", &other)),
            Err(UsdError::NotFound(_)) => Ok(AffineTransform::IDENTITY),
            Err(error) => Err(error),
        }
    }

    /// 写 `xformOp:transform`（整矩阵）并把 op 栈设成只含这一项。
    ///
    /// 用于拆不出 TRS 的矩阵（切变、镜像、非正交基）：不假装能拆，也不写近似三件套。
    pub fn set_matrix_transform(&self, transform: &AffineTransform) -> Result<()> {
        self.prim
            .attr(OP_TRANSFORM)
            .set_typed("matrix4d", &Value::Matrix4d(transform.rows()))?;
        self.set_op_order(&[OP_TRANSFORM])
    }
}

/// 原点。
const ZERO: Vector3 = Vector3 {
    x: 0.0,
    y: 0.0,
    z: 0.0,
};

/// 一个矩阵对应的四元数（列向量口径的标准公式，喂进去的是转置后的行向量矩阵）。
fn quat_of(rotation: [[f64; 3]; 3]) -> Quat {
    // 行向量矩阵的转置才是列向量公式要的那一份。
    let r = [
        [rotation[0][0], rotation[1][0], rotation[2][0]],
        [rotation[0][1], rotation[1][1], rotation[2][1]],
        [rotation[0][2], rotation[1][2], rotation[2][2]],
    ];
    let trace = r[0][0] + r[1][1] + r[2][2];
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        Quat {
            w: 0.25 * s,
            x: (r[2][1] - r[1][2]) / s,
            y: (r[0][2] - r[2][0]) / s,
            z: (r[1][0] - r[0][1]) / s,
        }
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        Quat {
            w: (r[2][1] - r[1][2]) / s,
            x: 0.25 * s,
            y: (r[0][1] + r[1][0]) / s,
            z: (r[0][2] + r[2][0]) / s,
        }
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        Quat {
            w: (r[0][2] - r[2][0]) / s,
            x: (r[0][1] + r[1][0]) / s,
            y: 0.25 * s,
            z: (r[1][2] + r[2][1]) / s,
        }
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        Quat {
            w: (r[1][0] - r[0][1]) / s,
            x: (r[0][2] + r[2][0]) / s,
            y: (r[1][2] + r[2][1]) / s,
            z: 0.25 * s,
        }
    }
}

/// X→Y→Z 欧拉角（度）→ 四元数；与 [`rotation_xyz`] 同一套约定。
#[must_use]
pub fn quat_from_euler_xyz_deg(degrees: Vector3) -> Quat {
    let rotation = rotation_xyz(degrees);
    quat_of(mat3(rotation.rows()))
}

/// 四元数 → X→Y→Z 欧拉角（度）；[`quat_from_euler_xyz_deg`] 的逆。
#[must_use]
pub fn euler_xyz_deg_from_quat(quat: Quat) -> Vector3 {
    let (w, x, y, z) = (quat.w, quat.x, quat.y, quat.z);
    // 列向量口径的旋转矩阵
    let column = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    // 转回行向量口径
    let rows = [
        [column[0][0], column[1][0], column[2][0]],
        [column[0][1], column[1][1], column[2][1]],
        [column[0][2], column[1][2], column[2][2]],
    ];
    euler_xyz_deg(rows)
}

/// 单位缩放。
const UNIT: Vector3 = Vector3 {
    x: 1.0,
    y: 1.0,
    z: 1.0,
};

/// 三个 f64 组一个向量。
fn vec3(items: [f64; 3]) -> Vector3 {
    Vector3 {
        x: items[0],
        y: items[1],
        z: items[2],
    }
}

/// 类型不符（带期望与实际 token）。
fn mismatch(expected: &str, got: &Value) -> UsdError {
    UsdError::TypeMismatch {
        expected: expected.to_string(),
        got: got.type_name().to_string(),
    }
}

/// 行主序 4×4 相乘（行向量口径：`a` 先作用，`b` 后作用）。
fn multiply(a: [[f64; 4]; 4], b: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut out = [[0.0; 4]; 4];
    for row in 0..4 {
        for col in 0..4 {
            out[row][col] = (0..4).map(|k| a[row][k] * b[k][col]).sum();
        }
    }
    out
}

/// 平移矩阵。
fn translation(offset: Vector3) -> AffineTransform {
    AffineTransform::from_rows([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [offset.x, offset.y, offset.z, 1.0],
    ])
}

/// 缩放矩阵。
fn scaling(scale: Vector3) -> AffineTransform {
    AffineTransform::from_rows([
        [scale.x, 0.0, 0.0, 0.0],
        [0.0, scale.y, 0.0, 0.0],
        [0.0, 0.0, scale.z, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

/// 绕 X→Y→Z 依次旋转（角度制）对应的矩阵；与 [`euler_xyz_deg`] 互为逆。
fn rotation_xyz(degrees: Vector3) -> AffineTransform {
    let (sin_x, cos_x) = degrees.x.to_radians().sin_cos();
    let (sin_y, cos_y) = degrees.y.to_radians().sin_cos();
    let (sin_z, cos_z) = degrees.z.to_radians().sin_cos();
    let x = [[1.0, 0.0, 0.0], [0.0, cos_x, sin_x], [0.0, -sin_x, cos_x]];
    let y = [[cos_y, 0.0, -sin_y], [0.0, 1.0, 0.0], [sin_y, 0.0, cos_y]];
    let z = [[cos_z, sin_z, 0.0], [-sin_z, cos_z, 0.0], [0.0, 0.0, 1.0]];
    let rotation = multiply3(x, multiply3(y, z));
    AffineTransform::from_rows([
        [rotation[0][0], rotation[0][1], rotation[0][2], 0.0],
        [rotation[1][0], rotation[1][1], rotation[1][2], 0.0],
        [rotation[2][0], rotation[2][1], rotation[2][2], 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

/// 3×3 相乘。
fn multiply3(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for row in 0..3 {
        for col in 0..3 {
            out[row][col] = (0..3).map(|k| a[row][k] * b[k][col]).sum();
        }
    }
    out
}

/// 取 3×3 部分。
fn mat3(block: [[f64; 4]; 4]) -> [[f64; 3]; 3] {
    [
        [block[0][0], block[0][1], block[0][2]],
        [block[1][0], block[1][1], block[1][2]],
        [block[2][0], block[2][1], block[2][2]],
    ]
}

/// 从旋转矩阵反解 X→Y→Z 角度（度）；`rotation_xyz` 的逆。
fn euler_xyz_deg(rotation: [[f64; 3]; 3]) -> Vector3 {
    let sin_y = -rotation[0][2].clamp(-1.0, 1.0);
    let y = sin_y.asin();
    let cos_y = y.cos();
    let (x, z) = if cos_y.abs() > 1e-6 {
        (
            rotation[1][2].atan2(rotation[2][2]),
            rotation[0][1].atan2(rotation[0][0]),
        )
    } else {
        // 万向锁：Y 到 ±90°，X 与 Z 同轴，钉住 X = 0。
        (0.0, (-rotation[1][0]).atan2(rotation[1][1]))
    };
    Vector3 {
        x: x.to_degrees(),
        y: y.to_degrees(),
        z: z.to_degrees(),
    }
}

/// 把一个矩阵拆成 TRS 三件套（行向量口径：`M = S · R · T`，行是缩放后的基向量）。
fn decompose(transform: &AffineTransform) -> Result<(Vector3, Vector3, Vector3)> {
    let rows = transform.rows();
    let last = rows[3];
    if (last[3] - 1.0).abs() > 1e-9
        || (rows[0][3]).abs() > 1e-9
        || (rows[1][3]).abs() > 1e-9
        || (rows[2][3]).abs() > 1e-9
        || (last[3]).abs() < 1e-9
    {
        return Err(UsdError::Unsupported(
            "schema::xform.set_local_transform：最后一列不是 (0,0,0,1)，不是仿射变换",
        ));
    }
    let translate = Vector3 {
        x: last[0],
        y: last[1],
        z: last[2],
    };
    let mut scale = [0.0_f64; 3];
    let mut basis = [[0.0_f64; 3]; 3];
    for axis in 0..3 {
        let length = (rows[axis][0] * rows[axis][0]
            + rows[axis][1] * rows[axis][1]
            + rows[axis][2] * rows[axis][2])
            .sqrt();
        if length < 1e-12 {
            return Err(UsdError::InvalidValue(
                "schema::xform.set_local_transform：缩放到 0，拆不出 TRS",
            ));
        }
        scale[axis] = length;
        for col in 0..3 {
            basis[axis][col] = rows[axis][col] / length;
        }
    }
    // 归一后必须仍是正交基，否则矩阵里带切变，三件套表达不了。
    for (first, second) in [(0, 1), (1, 2), (0, 2)] {
        let dot: f64 = (0..3).map(|i| basis[first][i] * basis[second][i]).sum();
        if dot.abs() > 1e-6 {
            return Err(UsdError::Unsupported(
                "schema::xform.set_local_transform：矩阵含切变（基不正交），xformOp 三件套表达不了",
            ));
        }
    }
    // 右手系校正：行列式为 -1 说明含镜像，把 Z 轴翻回来（镜像落不成 TRS）。
    let determinant = basis[0][0] * (basis[1][1] * basis[2][2] - basis[1][2] * basis[2][1])
        - basis[0][1] * (basis[1][0] * basis[2][2] - basis[1][2] * basis[2][0])
        + basis[0][2] * (basis[1][0] * basis[2][1] - basis[1][1] * basis[2][0]);
    if determinant < 0.0 {
        return Err(UsdError::Unsupported(
            "schema::xform.set_local_transform：矩阵含镜像（行列式为负），xformOp 三件套表达不了",
        ));
    }
    Ok((
        translate,
        euler_xyz_deg(basis),
        Vector3 {
            x: scale[0],
            y: scale[1],
            z: scale[2],
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::Stage;

    fn stage_with_prim() -> Stage {
        let mut stage = Stage::create().unwrap();
        stage.define_prim("/World", "Xform").unwrap();
        stage
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "期望 {b}，实际 {a}");
    }

    #[test]
    fn trs_round_trips_through_a_stage() {
        let stage = stage_with_prim();
        let prim = stage.prim_at("/World").unwrap();
        let xform = Xformable::new(&prim);
        let matrix = AffineTransform::from_rows(multiply(
            multiply(
                scaling(vec3([2.0, 2.0, 2.0])).rows(),
                rotation_xyz(vec3([0.0, 0.0, 90.0])).rows(),
            ),
            translation(vec3([1.0, 2.0, 3.0])).rows(),
        ));
        xform.set_local_transform(&matrix).unwrap();

        assert_eq!(
            xform.op_order().unwrap(),
            vec![OP_TRANSLATE, OP_ROTATE_XYZ, OP_SCALE]
        );
        let read_back = xform.local_transform().unwrap();
        for (row_a, row_b) in read_back.rows().iter().zip(matrix.rows().iter()) {
            for col in 0..4 {
                close(row_a[col], row_b[col]);
            }
        }
        close(xform.translate().unwrap().x, 1.0);
        close(xform.rotate_xyz_deg().unwrap().z, 90.0);
        close(xform.scale().unwrap().y, 2.0);
        // 类型名按 USD 口径
        assert_eq!(prim.attr(OP_TRANSLATE).type_name().unwrap(), "double3");
        assert_eq!(prim.attr(OP_ORDER).type_name().unwrap(), "uniform token[]");
    }

    #[test]
    fn empty_stack_is_identity_and_defaults_are_neutral() {
        let stage = stage_with_prim();
        let prim = stage.prim_at("/World").unwrap();
        let xform = Xformable::new(&prim);
        assert!(xform.op_order().unwrap().is_empty());
        let matrix = xform.local_transform().unwrap();
        assert_eq!(matrix.rows(), AffineTransform::IDENTITY.rows());
        close(xform.scale().unwrap().x, 1.0);
        close(xform.translate().unwrap().z, 0.0);
    }

    #[test]
    fn reset_clears_the_stack() {
        let stage = stage_with_prim();
        let prim = stage.prim_at("/World").unwrap();
        let xform = Xformable::new(&prim);
        xform.set_translate(vec3([4.0, 5.0, 6.0])).unwrap();
        xform.set_op_order(&[OP_TRANSLATE]).unwrap();
        xform.reset_xform_stack().unwrap();
        assert!(xform.op_order().unwrap().is_empty());
        assert!(!prim.attr(OP_TRANSLATE).has_value().unwrap());
        assert_eq!(
            xform.local_transform().unwrap().rows(),
            AffineTransform::IDENTITY.rows()
        );
    }

    #[test]
    fn shear_and_mirror_are_refused() {
        let stage = stage_with_prim();
        let prim = stage.prim_at("/World").unwrap();
        let xform = Xformable::new(&prim);
        let shear = AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.5, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        assert!(matches!(
            xform.set_local_transform(&shear),
            Err(UsdError::Unsupported(_))
        ));
        let mirror = AffineTransform::from_rows([
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        assert!(matches!(
            xform.set_local_transform(&mirror),
            Err(UsdError::Unsupported(_))
        ));
    }

    #[test]
    fn unsupported_ops_are_reported_not_skipped() {
        let stage = stage_with_prim();
        let prim = stage.prim_at("/World").unwrap();
        let xform = Xformable::new(&prim);
        xform.set_translate(vec3([1.0, 0.0, 0.0])).unwrap();
        xform.set_op_order(&["xformOp:rotateQuat"]).unwrap();
        assert!(matches!(
            xform.local_transform(),
            Err(UsdError::Unsupported(_))
        ));
    }

    #[test]
    fn matrix_op_round_trips_as_matrix4d() {
        let stage = stage_with_prim();
        let prim = stage.prim_at("/World").unwrap();
        let xform = Xformable::new(&prim);
        // 带切变的矩阵拆不出 TRS，但整矩阵 op 能原样落盘。
        let shear = AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.5, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [2.0, 3.0, 4.0, 1.0],
        ]);
        xform.set_matrix_transform(&shear).unwrap();
        assert_eq!(xform.op_order().unwrap(), vec![OP_TRANSFORM]);
        assert_eq!(prim.attr(OP_TRANSFORM).type_name().unwrap(), "matrix4d");
        let text = stage.to_text("1.0").unwrap();
        assert!(
            text.contains("matrix4d xformOp:transform"),
            "缺少 matrix4d 声明：\n{text}"
        );
        let back = xform.local_transform().unwrap();
        for (row_a, row_b) in back.rows().iter().zip(shear.rows().iter()) {
            for col in 0..4 {
                close(row_a[col], row_b[col]);
            }
        }
        // 空 op 时整矩阵按单位阵读（USD 口径：没写就是没有）。
        xform.reset_xform_stack().unwrap();
        assert_eq!(
            xform.matrix_transform().unwrap().rows(),
            AffineTransform::IDENTITY.rows()
        );
    }

    #[test]
    fn pivot_is_skipped_in_composition() {
        let stage = stage_with_prim();
        let prim = stage.prim_at("/World").unwrap();
        let xform = Xformable::new(&prim);
        xform.set_translate(vec3([1.0, 0.0, 0.0])).unwrap();
        xform.set_pivot(vec3([0.0, 1.0, 0.0])).unwrap();
        xform.set_op_order(&[OP_PIVOT, OP_TRANSLATE]).unwrap();
        close(xform.pivot().unwrap().y, 1.0);
        // pivot 折叠还不在本层（需要在矩阵里做 pivot 的两段补偿），合成时跳过。
        close(xform.local_transform().unwrap().rows()[3][0], 1.0);
    }

    #[test]
    fn euler_extraction_handles_gimbal_lock() {
        let rotation = rotation_xyz(vec3([0.0, 90.0, 30.0]));
        let angles = euler_xyz_deg(mat3(rotation.rows()));
        close(angles.y, 90.0);
        // 万向锁下 X 被钉成 0，Z 吸收剩余的偏航。
        close(angles.x, 0.0);
        let rebuilt = rotation_xyz(angles);
        for (row_a, row_b) in rebuilt.rows().iter().zip(rotation.rows().iter()) {
            for col in 0..4 {
                close(row_a[col], row_b[col]);
            }
        }
    }
}
