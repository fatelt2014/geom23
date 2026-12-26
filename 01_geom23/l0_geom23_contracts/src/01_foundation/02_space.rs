//! 空间与单位契约（Stable）。
//!
//! 家族内部只有一个空间、一种单位、一套数学约定（`00_doc/00_契约.md` §2.1 / §2.2）：
//! 右手系、Y 上、正面朝 +Z（等价于相机看向 −Z）、米、千克、角度制、行主序行向量矩阵。
//!
//! 不同 DCC 的约定差别全部收在这一层：
//!
//! | 来源 | 上轴 | 手性 | 正面 | 单位 |
//! |---|---|---|---|---|
//! | USD / Maya / glTF | Y | 右手 | +Z | 米（stage 可声明） |
//! | Blender / 3ds Max | Z | 右手 | −Y | 米 |
//! | Unity | Y | 左手 | +Z | 米 |
//! | UE | Z | 左手 | +X | 厘米 |
//!
//! 所有外部约定只在 io 边界经 [`to_family`] / [`from_family`] 转换**一次**；
//! 场景图、渲染器、拾取内部一律不再出现第二套空间约定。
//!
//! `to_family` / `from_family` 是契约层唯一的「边界归一化」实现（§5 已将它们列入契约），
//! 除此外本 crate 不含算法（§10-2）。

use crate::base::Point2D;
use crate::error::{ContractError, Result};

/// 上轴。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpAxis {
    /// Y 上：USD 默认、Maya、glTF，以及 Z 上数据转换后的家族值。
    Y,
    /// Z 上：Blender、3ds Max、UE 原生。
    Z,
}

/// 手性（对应 `UsdGeomGprim.orientation`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handedness {
    /// 右手系，家族值。
    RightHanded,
    /// 左手系：Unity、UE、部分 FBX 导出。
    LeftHanded,
}

/// 场景正面朝向。
///
/// 与相机视线相反：USD 的 `UsdGeomCamera` 看向 −Z，所以正面是 +Z。
///
/// 依据（裁定「先看 USD 有没有标准，有就按 USD」）：`UsdGeom` 明文规定右手系、
/// up = +Y、right = +X、相机前向 = −Z；stage 上只多一个 `upAxis`（Y / Z）。
/// 所以这里**只开 Z / Y 两组**，不加 `NegX` / `PosX`：UE 的「前 +X」不是 USD 标准，
/// 跨家族时用 [`from_family`] 显式转，不在契约里多开变体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardAxis {
    /// 正面朝 −Z（相机看向 +Z）。
    NegZ,
    /// 正面朝 +Z（相机看向 −Z），家族值。
    PosZ,
    /// 正面朝 −Y（Blender / 3ds Max 的「前视图」方向）。
    NegY,
    /// 正面朝 +Y。
    PosY,
}

/// 欧拉顺序。
///
/// USD 的 `UsdGeomXformable` 固定 `rotateXYZ`，其它顺序不进契约，
/// 边界遇到时返回 [`ContractError::Unsupported`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EulerOrder {
    /// 先 X、再 Y、最后 Z。
    Xyz,
}

/// 一份 stage / 文档声明的空间约定。
///
/// 字段与 `UsdGeom` 的 stage 元数据一一对应：`upAxis`、`metersPerUnit`、
/// `kilogramsPerUnit`、`timeCodesPerSecond`、`framesPerSecond`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceConvention {
    /// 上轴。
    pub up_axis: UpAxis,
    /// 1 个场景单位等于多少米。
    pub meters_per_unit: f64,
    /// 1 个场景单位等于多少千克。
    pub kilograms_per_unit: f64,
    /// 手性。
    pub handedness: Handedness,
    /// 正面朝向。
    pub forward: ForwardAxis,
    /// 欧拉顺序。
    pub euler: EulerOrder,
    /// 每秒多少个 timecode（§2.5：`秒 = timecode / time_codes_per_frame`）。
    pub time_codes_per_frame: f64,
    /// 帧率。
    pub frames_per_second: f64,
}

/// 家族规范：USD 规范的一致子集，单位取米、千克（§2.1），帧率 24（§2.5）。
///
/// 注意 USD 的 stage 默认 `metersPerUnit = 0.01`；家族规范取米，
/// 因此读入默认 stage 时单位步进为 0.01，仍然只走一次边界转换。
pub const USD_DEFAULT: SpaceConvention = SpaceConvention {
    up_axis: UpAxis::Y,
    meters_per_unit: 1.0,
    kilograms_per_unit: 1.0,
    handedness: Handedness::RightHanded,
    forward: ForwardAxis::PosZ,
    euler: EulerOrder::Xyz,
    time_codes_per_frame: 24.0,
    frames_per_second: 24.0,
};

/// 行主序 4×4 仿射矩阵，行向量左乘 `p' = p * M`，平移在第 4 行（§2.2）。
///
/// 与 `GfMatrix4d` 对齐，避免边界转置。矩阵运算由 `geom23_math` 提供。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineTransform([[f64; 4]; 4]);

impl AffineTransform {
    /// 单位阵。
    pub const IDENTITY: Self = Self([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    /// 由行主序 4×4 数据构造。
    pub const fn from_rows(rows: [[f64; 4]; 4]) -> Self {
        Self(rows)
    }

    /// 取出行主序 4×4 数据。
    pub const fn rows(self) -> [[f64; 4]; 4] {
        self.0
    }

    /// 乘法：`self * rhs`。
    ///
    /// 口径与契约 §2.2 一致——**行主序、行向量左乘**，`A * B` 表示「先 A 后 B」，
    /// 平移在 `rows[3][0..3]`。2D 仿射只用前两列，第 3 列与最后一行照单位阵填。
    pub fn multiply(&self, rhs: &Self) -> Self {
        let lhs = self.0;
        let other = rhs.0;
        let mut out = [[0.0f64; 4]; 4];
        for (row, slot) in out.iter_mut().enumerate() {
            for (column, cell) in slot.iter_mut().enumerate() {
                *cell = (0..4).map(|k| lhs[row][k] * other[k][column]).sum();
            }
        }
        Self(out)
    }

    /// 把一个点映射过去（行向量左乘 `p' = p * M`，`w = 1`）。
    ///
    /// 只取前两列 —— 这是 2D 仿射的口径；齐次项与第 3 列不参与，
    /// 免得 3D 的 `z` 混进 2D 结果。
    pub fn apply(&self, point: Point2D) -> Point2D {
        let m = self.0;
        Point2D {
            x: point.x * m[0][0] + point.y * m[1][0] + m[3][0],
            y: point.x * m[0][1] + point.y * m[1][1] + m[3][1],
        }
    }

    /// 求逆；奇异（或含非有限分量）返回 `None`，不返回垃圾矩阵。
    ///
    /// 只求 2D 仿射子块（左上 2×2 + 平移两格）：`det == 0` 即不可逆。
    pub fn inverse(&self) -> Option<Self> {
        let m = self.0;
        if !m
            .iter()
            .all(|row| row.iter().all(|value| value.is_finite()))
        {
            return None;
        }
        let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let inv_det = 1.0 / det;
        // 2×2 子块的逆：[b1 -b0; -b3 b2] / det，其中 b0=m[0][0], b1=m[1][1], b2=m[0][1], b3=m[1][0]。
        let a00 = m[1][1] * inv_det;
        let a01 = -m[0][1] * inv_det;
        let a10 = -m[1][0] * inv_det;
        let a11 = m[0][0] * inv_det;
        let tx = m[3][0];
        let ty = m[3][1];
        Some(Self([
            [a00, a01, 0.0, 0.0],
            [a10, a11, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [-(tx * a00 + ty * a10), -(tx * a01 + ty * a11), 0.0, 1.0],
        ]))
    }
}

/// 把 `from` 约定下的数据转换到家族空间。
///
/// 步进固定为：单位 → 上轴 → 前向 → 手性（§2.1）；每一步都是可交换的纯线性项，
/// 前向只在归一后正面落到 −Z 时补一次 180° 偏航。
pub fn to_family(from: &SpaceConvention) -> Result<AffineTransform> {
    Ok(BoundarySteps::new(from)?.into_family())
}

/// 把家族空间数据转换到 `to` 声明的约定；与 [`to_family`] 互为逆。
pub fn from_family(to: &SpaceConvention) -> Result<AffineTransform> {
    Ok(BoundarySteps::new(to)?.out_of_family())
}

/// 把平面坐标 `(x, y)` 组成的二维点从家族空间 Y 向上翻到 2D 画布 Y 向下（§2.6）。
///
/// 只在 ui_scene / 2D 图层的合成边界调用，禁止在画布内部随意翻转。
pub fn flip_y_2d(height: f64) -> AffineTransform {
    AffineTransform::from_rows([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, height, 0.0, 1.0],
    ])
}

/// 正交基矩阵（常量）。
const Z_UP_TO_Y_UP: AffineTransform = AffineTransform::from_rows([
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, -1.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);

/// [`Z_UP_TO_Y_UP`] 的逆：绕 X 轴 +90°。
const Y_UP_TO_Z_UP: AffineTransform = AffineTransform::from_rows([
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);

/// 绕 Y 轴 180°（自逆）。
const YAW_180: AffineTransform = AffineTransform::from_rows([
    [-1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, -1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);

/// 镜像 X（自逆）：左手系归一到右手系。
const MIRROR_X: AffineTransform = AffineTransform::from_rows([
    [-1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
]);

/// 边界转换的四步布尔/标量描述，正反两个方向共用同一套判定。
#[derive(Clone, Copy, Debug)]
struct BoundarySteps {
    /// 源单位 → 米 的等比系数。
    unit_scale: f64,
    /// 是否要做 Z 上 → Y 上的绕 X 轴 −90°。
    rotate_up: bool,
    /// 是否要补 180° 偏航（归一后正面落到 −Z 时）。
    yaw_180: bool,
    /// 是否要镜像 X（左手 → 右手）。
    mirror: bool,
}

impl BoundarySteps {
    fn new(conv: &SpaceConvention) -> Result<Self> {
        if conv.euler != EulerOrder::Xyz {
            return Err(ContractError::Unsupported("euler order other than XYZ"));
        }
        if !conv.meters_per_unit.is_finite() || conv.meters_per_unit <= 0.0 {
            return Err(ContractError::Unsupported(
                "meters_per_unit must be finite and positive",
            ));
        }
        if !conv.kilograms_per_unit.is_finite() || conv.kilograms_per_unit <= 0.0 {
            return Err(ContractError::Unsupported(
                "kilograms_per_unit must be finite and positive",
            ));
        }

        let rotate_up = conv.up_axis == UpAxis::Z;
        let mut front = front_vector(conv.forward);
        if rotate_up {
            // (x, y, z) → (x, z, -y)
            front = [front[0], front[2], -front[1]];
        }
        if front[2] == 0.0 {
            return Err(ContractError::Unsupported(
                "forward axis coincides with the declared up axis",
            ));
        }

        Ok(Self {
            unit_scale: conv.meters_per_unit / USD_DEFAULT.meters_per_unit,
            rotate_up,
            yaw_180: front[2] < 0.0,
            mirror: conv.handedness == Handedness::LeftHanded,
        })
    }

    /// `p' = p * S * U * Y * H`：先单位，再上轴，再前向，最后手性（§2.2 的「先 A 后 B」）。
    fn into_family(self) -> AffineTransform {
        let mut m = scale(self.unit_scale);
        if self.rotate_up {
            m = mul(m, Z_UP_TO_Y_UP);
        }
        if self.yaw_180 {
            m = mul(m, YAW_180);
        }
        if self.mirror {
            m = mul(m, MIRROR_X);
        }
        m
    }

    /// 逆序取逆：`H * Y * U⁻¹ * S⁻¹`。
    fn out_of_family(self) -> AffineTransform {
        let mut m = if self.mirror {
            MIRROR_X
        } else {
            AffineTransform::IDENTITY
        };
        if self.yaw_180 {
            m = mul(m, YAW_180);
        }
        if self.rotate_up {
            m = mul(m, Y_UP_TO_Z_UP);
        }
        mul(m, scale(1.0 / self.unit_scale))
    }
}

fn front_vector(axis: ForwardAxis) -> [f64; 3] {
    match axis {
        ForwardAxis::NegZ => [0.0, 0.0, -1.0],
        ForwardAxis::PosZ => [0.0, 0.0, 1.0],
        ForwardAxis::NegY => [0.0, -1.0, 0.0],
        ForwardAxis::PosY => [0.0, 1.0, 0.0],
    }
}

fn scale(k: f64) -> AffineTransform {
    AffineTransform::from_rows([
        [k, 0.0, 0.0, 0.0],
        [0.0, k, 0.0, 0.0],
        [0.0, 0.0, k, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ])
}

/// 行向量约定的矩阵乘法：`p * (A * B)` 等于先 A 后 B。
///
/// 只是 [`AffineTransform::multiply`] 的转调——矩阵乘只留一份实现。
fn mul(a: AffineTransform, b: AffineTransform) -> AffineTransform {
    a.multiply(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(up: UpAxis, hand: Handedness, forward: ForwardAxis, mpu: f64) -> SpaceConvention {
        SpaceConvention {
            up_axis: up,
            meters_per_unit: mpu,
            kilograms_per_unit: 1.0,
            handedness: hand,
            forward,
            euler: EulerOrder::Xyz,
            time_codes_per_frame: 24.0,
            frames_per_second: 24.0,
        }
    }

    fn apply(m: AffineTransform, p: [f64; 3]) -> [f64; 3] {
        let r = m.rows();
        let mut out = [0.0; 3];
        for (j, slot) in out.iter_mut().enumerate() {
            *slot = p[0] * r[0][j] + p[1] * r[1][j] + p[2] * r[2][j] + r[3][j];
        }
        out
    }

    #[test]
    fn family_is_identity() {
        let m = to_family(&USD_DEFAULT).expect("usd default is legal");
        assert_eq!(m, AffineTransform::IDENTITY);
    }

    #[test]
    fn blender_z_up_maps_to_y_up_with_front_pos_z() {
        let m = to_family(&conv(
            UpAxis::Z,
            Handedness::RightHanded,
            ForwardAxis::NegY,
            1.0,
        ))
        .expect("blender convention is legal");
        let up = apply(m, [0.0, 0.0, 1.0]);
        let front = apply(m, [0.0, -1.0, 0.0]);
        assert!((up[1] - 1.0).abs() < 1e-12, "up -> +Y, got {up:?}");
        assert!((front[2] - 1.0).abs() < 1e-12, "front -> +Z, got {front:?}");
    }

    #[test]
    fn centimeter_stage_scales_to_meters() {
        let m = to_family(&conv(
            UpAxis::Y,
            Handedness::RightHanded,
            ForwardAxis::PosZ,
            0.01,
        ))
        .expect("usd default stage is legal");
        let p = apply(m, [100.0, 0.0, 0.0]);
        assert!((p[0] - 1.0).abs() < 1e-12, "100cm -> 1m, got {p:?}");
    }

    #[test]
    fn left_handed_stage_mirrors_x() {
        let m = to_family(&conv(
            UpAxis::Y,
            Handedness::LeftHanded,
            ForwardAxis::PosZ,
            1.0,
        ))
        .expect("unity convention is legal");
        let p = apply(m, [1.0, 0.0, 0.0]);
        assert!((p[0] + 1.0).abs() < 1e-12, "x mirrored, got {p:?}");
    }

    #[test]
    fn round_trip_returns_identity() {
        let cases = [
            conv(UpAxis::Z, Handedness::RightHanded, ForwardAxis::NegY, 1.0),
            conv(UpAxis::Z, Handedness::LeftHanded, ForwardAxis::PosY, 0.01),
            conv(UpAxis::Y, Handedness::LeftHanded, ForwardAxis::NegZ, 0.01),
        ];
        for c in cases {
            let fwd = to_family(&c).expect("legal");
            let back = from_family(&c).expect("legal");
            let m = mul(fwd, back);
            let r = m.rows();
            for (i, row) in r.iter().enumerate() {
                for (j, cell) in row.iter().enumerate() {
                    let expect = if i == j { 1.0 } else { 0.0 };
                    assert!(
                        (cell - expect).abs() < 1e-12,
                        "round trip not identity at [{i}][{j}]: {c:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn vertical_forward_is_rejected() {
        let err = to_family(&conv(
            UpAxis::Y,
            Handedness::RightHanded,
            ForwardAxis::PosY,
            1.0,
        ));
        assert!(matches!(err, Err(ContractError::Unsupported(_))));
    }

    #[test]
    fn multiply_with_identity_keeps_the_matrix() {
        let translate = AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [3.0, 4.0, 0.0, 1.0],
        ]);
        let left = translate.multiply(&AffineTransform::IDENTITY);
        let right = AffineTransform::IDENTITY.multiply(&translate);
        assert_eq!(left.rows(), translate.rows());
        assert_eq!(right.rows(), translate.rows());
    }

    #[test]
    fn multiply_composes_translate_then_scale() {
        // 行向量口径：A * B 表示「先 A 后 B」。先平移 (2,0) 再放大 3 倍，结果平移应为 (6,0)。
        let translate = AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [2.0, 0.0, 0.0, 1.0],
        ]);
        let composed = translate.multiply(&scale(3.0));
        let rows = composed.rows();
        assert!((rows[3][0] - 6.0).abs() < 1e-12);
        assert!((rows[0][0] - 3.0).abs() < 1e-12);
        let moved = composed.apply(Point2D { x: 0.0, y: 0.0 });
        assert!((moved.x - 6.0).abs() < 1e-12 && moved.y.abs() < 1e-12);
    }

    #[test]
    fn apply_matches_manual_row_vector_form() {
        // 90° 偏航（角度制）+ 平移 (1,2)。
        let m = AffineTransform::from_rows([
            [0.0, 1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [1.0, 2.0, 0.0, 1.0],
        ]);
        let p = m.apply(Point2D { x: 1.0, y: 0.0 });
        // p' = p * M：x' = 1*0 + 0*(-1) + 1 = 1；y' = 1*1 + 0*0 + 2 = 3。
        assert!(
            (p.x - 1.0).abs() < 1e-12 && (p.y - 3.0).abs() < 1e-12,
            "{p:?}"
        );
    }

    #[test]
    fn inverse_round_trips_and_rejects_singular() {
        let m = AffineTransform::from_rows([
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 4.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [5.0, -6.0, 0.0, 1.0],
        ]);
        let inv = m.inverse().expect("non singular");
        let back = m.multiply(&inv);
        let rows = back.rows();
        for (i, row) in rows.iter().enumerate() {
            for (j, cell) in row.iter().enumerate() {
                let expect = if i == j { 1.0 } else { 0.0 };
                assert!((cell - expect).abs() < 1e-12, "[{i}][{j}]");
            }
        }
        let p = Point2D { x: 7.5, y: 8.5 };
        let round = inv.apply(m.apply(p));
        assert!((round.x - p.x).abs() < 1e-12 && (round.y - p.y).abs() < 1e-12);

        let flat = AffineTransform::from_rows([
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        assert!(flat.inverse().is_none());
    }
}
