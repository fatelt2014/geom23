// USD 符合性待核：未过契约 §21 三闸
//! 是什么：顶点布局与属性绑定。
//! 参数和返回：layout_of(VertexKind)；编译期尺寸与偏移断言。
//! 一般用法：布局变化必须同步改断言，否则送 GPU 错位。
//! 用在案例：3D 案例 的网格上传

use geom23_core::math::{Vec2, Vec3};

/// 交错顶点，48 字节。
///
/// 字段顺序就是 location 0–3 的顺序（见模块头「location 编号是 ABI」）。
/// 法线与切线在构造时归一化（模块约定 5）；零向量退回 `+Y` / `+X`，
/// 因为零向量归一化出 NaN，而 NaN 法线在着色器里表现为整片黑或整片白，且不报错。
///
/// 紧凑格式 `Vertex3DCompact`（八面体编码 + 半精度）与 `Vertex2D` 仍未落地：
/// 前者依赖 `core::math::half` 与八面体编码，后者要与 `2d::tessellate` 对齐后
/// 再挪过来，都不属于本批（球体 + 导航 + 拾取 + 描边）的范围。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex3D {
    /// location 0：位置。
    pub position: [f32; 3],
    /// location 1：单位法线。
    pub normal: [f32; 3],
    /// location 2：第一套 UV。
    pub uv0: [f32; 2],
    /// location 3：切线 xyz + 手性 `w = ±1`。
    pub tangent: [f32; 4],
}

impl Vertex3D {
    /// 顶点字节数。顶点缓冲的 stride 与 `gpu` 的 `AttributeBinding` 都从这里取，
    /// 不再各写一个 48。
    pub const SIZE_BYTES: usize = 48;

    /// 构造一个顶点：法线、切线归一化，手性取 `+1`。
    pub fn new(position: Vec3, normal: Vec3, uv0: Vec2, tangent: Vec3) -> Self {
        Self::with_handedness(position, normal, uv0, tangent, 1.0)
    }

    /// 构造一个顶点，显式给定切线手性（镜像 UV 的面要传 `-1`）。
    ///
    /// `handedness` 只取符号，`0` 会被当成 `+1`——`w = 0` 在切线空间里没有意义。
    pub fn with_handedness(
        position: Vec3,
        normal: Vec3,
        uv0: Vec2,
        tangent: Vec3,
        handedness: f32,
    ) -> Self {
        let n = normal.try_normalized().unwrap_or(Vec3::Y);
        let t = tangent.try_normalized().unwrap_or(Vec3::X);
        let w = if handedness < 0.0 { -1.0 } else { 1.0 };
        Self {
            position: position.to_array(),
            normal: n.to_array(),
            uv0: uv0.to_array(),
            tangent: [t.x, t.y, t.z, w],
        }
    }

    pub fn position(&self) -> Vec3 {
        Vec3::new(self.position[0], self.position[1], self.position[2])
    }

    pub fn normal(&self) -> Vec3 {
        Vec3::new(self.normal[0], self.normal[1], self.normal[2])
    }

    pub fn uv0(&self) -> Vec2 {
        Vec2::new(self.uv0[0], self.uv0[1])
    }

    pub fn tangent(&self) -> Vec3 {
        Vec3::new(self.tangent[0], self.tangent[1], self.tangent[2])
    }

    /// 切线手性（`±1`），用于 `bitangent = cross(normal, tangent) * w`。
    pub fn handedness(&self) -> f32 {
        self.tangent[3]
    }
}

// 布局断言：加了字段却忘了改着色器 location 映射时，这里编译不过，
// 而不是等「颜色错位到 UV 上」在运行期被发现。
const _: () = assert!(core::mem::size_of::<Vertex3D>() == Vertex3D::SIZE_BYTES);
const _: () = assert!(core::mem::offset_of!(Vertex3D, normal) == 12);
const _: () = assert!(core::mem::offset_of!(Vertex3D, uv0) == 24);
const _: () = assert!(core::mem::offset_of!(Vertex3D, tangent) == 32);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_48_bytes_with_stable_offsets() {
        assert_eq!(core::mem::size_of::<Vertex3D>(), 48);
        assert_eq!(core::mem::offset_of!(Vertex3D, position), 0);
        assert_eq!(core::mem::offset_of!(Vertex3D, normal), 12);
        assert_eq!(core::mem::offset_of!(Vertex3D, uv0), 24);
        assert_eq!(core::mem::offset_of!(Vertex3D, tangent), 32);
    }

    #[test]
    fn new_normalizes_normal_and_tangent() {
        let v = Vertex3D::new(
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(0.0, 4.0, 0.0),
            Vec2::new(0.25, 0.75),
            Vec3::new(3.0, 0.0, 0.0),
        );
        assert!((v.normal().length() - 1.0).abs() < 1e-6);
        assert!((v.tangent().length() - 1.0).abs() < 1e-6);
        assert_eq!(v.position(), Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(v.uv0(), Vec2::new(0.25, 0.75));
        assert_eq!(v.handedness(), 1.0);
    }

    #[test]
    fn zero_normal_and_tangent_do_not_produce_nan() {
        let v = Vertex3D::new(Vec3::ZERO, Vec3::ZERO, Vec2::ZERO, Vec3::ZERO);
        assert!(v.normal().is_finite() && v.tangent().is_finite());
        assert_eq!(v.normal(), Vec3::Y);
        assert_eq!(v.tangent(), Vec3::X);
    }

    #[test]
    fn handedness_only_keeps_sign() {
        let v = Vertex3D::with_handedness(Vec3::ZERO, Vec3::Y, Vec2::ZERO, Vec3::X, -3.0);
        assert_eq!(v.handedness(), -1.0);
        let v = Vertex3D::with_handedness(Vec3::ZERO, Vec3::Y, Vec2::ZERO, Vec3::X, 0.0);
        assert_eq!(v.handedness(), 1.0);
    }
}