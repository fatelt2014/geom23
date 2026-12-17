// USD 符合性待核：未过契约 §21 三闸
//! 是什么：投影矩阵生成：透视与正交，含深度范围变体。
//! 参数和返回：perspective(fovy, aspect, near, far, DepthRange)；orthographic 同族；DepthRange 为 ZeroToOne 或 MinusOneToOne。
//! 一般用法：3D 视口用 ZeroToOne 送 Vulkan，只有对接 GL ES 时取另一个变体。
//! 用在案例：暂无
//! 公式：透视 f = 1/tan(fov_y/2)，m00 = f/aspect，m11 = f，m22 = (far+near)/(near−far)，m23 = −1；正交 m00 = 2/(r−l)，m03 = −(r+l)/(r−l)
//! 符号：fov_y 垂直视角（弧度）；aspect = 宽/高；near、far 近远平面；l、r、b、t 正交视锥左右下上；m_ij 列主序矩阵元素
//! 核心思想：把视锥压进 NDC；ZeroToOne 与 MinusOneToOne 只差 z 的一次仿射重映射；反向 Z 把近平面映射到 1，把浮点精度集中到远处

use super::bounds::Aabb3;
use super::mat::Mat4;
use super::ray::Plane;
use super::vec::Vec3;

/// 裁剪空间深度范围。
// 方向与符号约定：深度区间取 `0..1`，且投影一律 **反向 Z：近平面 = 1、远平面 = 0**（大 = 近）。
// 口径见 `00_doc/00_必读/03_geom23 USD 规范.md` §27（方向契约）；比较方向写反就是「远处盖住近处」。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthRange {
    /// `0..1`，Vulkan / D3D / Metal 使用。**默认**。
    ZeroToOne,
    /// `-1..1`，传统 GL 使用。仅在后端需要时显式指定。
    MinusOneToOne,
}

impl DepthRange {
    /// 把已经算好的 `0..1` 投影矩阵改成 `-1..1`：`z' = 2z - w`。
    fn adjust(self, mut m: Mat4) -> Mat4 {
        if self == Self::MinusOneToOne {
            for col in &mut m.cols {
                col[2] = 2.0 * col[2] - col[3];
            }
        }
        m
    }
}

/// NDC 的 Y 轴是否翻转。
// 方向与符号约定：世界 `upAxis = "Z"`（§27.1），NDC `+Y` 向上（§27.4）；Vulkan 裁剪空间 `+Y` 朝下，
// 只在 `render::gpu::flip_y()` 翻一次（§27.7-3），本枚举保持 `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YFlip {
    /// 保持右手系的 Y 向上（数学 / GL 习惯）。
    None,
    /// 翻转 Y（Vulkan 的 NDC 是 Y 向下）。
    Flip,
}

impl YFlip {
    const fn sign(self) -> f32 {
        match self {
            Self::None => 1.0,
            Self::Flip => -1.0,
        }
    }
}

/// 视锥剔除结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intersect {
    /// 完全在外，可整批剔除。
    Out,
    /// 与平面相交，部分可见。
    Intersect,
    /// 完全在内。
    Inside,
}

/// 透视投影参数（运行时构造用；场景 FOV 由 `Lens` 派生，§11.1）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perspective {
    /// 垂直视场角（弧度），必须落在 `(0, PI)`。
    pub fov_y_rad: f32,
    /// 宽高比 `width / height`，必须为正。
    pub aspect: f32,
    /// 近平面距离，必须 `> 0`。
    pub znear: f32,
    /// 远平面距离，可以 `f32::INFINITY`。
    pub zfar: f32,
    pub depth_range: DepthRange,
    pub y_flip: YFlip,
}

impl Perspective {
    /// 常用默认值：`60°` 垂直视场、`0..1` 深度、不翻 Y。
    pub fn new(fov_y_rad: f32, aspect: f32, znear: f32, zfar: f32) -> Self {
        Self {
            fov_y_rad,
            aspect,
            znear,
            zfar,
            depth_range: DepthRange::ZeroToOne,
            y_flip: YFlip::None,
        }
    }

    /// 水平视场角（由垂直方向与宽高比推出）。
    pub fn fov_x_rad(&self) -> f32 {
        2.0 * ((self.fov_y_rad * 0.5).tan() * self.aspect).atan()
    }

    pub fn is_infinite(&self) -> bool {
        self.zfar.is_infinite()
    }

    /// 生成投影矩阵（反向 Z）。
    pub fn to_mat4(&self) -> Mat4 {
        debug_assert!(self.znear > 0.0, "znear must be positive");
        debug_assert!(self.aspect > 0.0, "aspect must be positive");
        debug_assert!(
            self.fov_y_rad > 0.0 && self.fov_y_rad < core::f32::consts::PI,
            "vertical fov must be in (0, PI)"
        );
        debug_assert!(self.zfar > self.znear, "zfar must be greater than znear");

        // 发布版不 panic，但也不能让矩阵变成 NaN/全 1。
        let znear = self.znear.max(1.0e-6);
        let aspect = if self.aspect > 0.0 { self.aspect } else { 1.0 };
        let f = 1.0 / (self.fov_y_rad.clamp(1.0e-3, core::f32::consts::PI - 1.0e-3) * 0.5).tan();
        let ys = self.y_flip.sign();

        let m = if self.zfar.is_finite() && self.zfar > znear {
            let zfar = self.zfar;
            let inv = 1.0 / (zfar - znear);
            Mat4::from_cols(
                [f / aspect, 0.0, 0.0, 0.0],
                [0.0, f * ys, 0.0, 0.0],
                [0.0, 0.0, znear * inv, -1.0],
                [0.0, 0.0, znear * zfar * inv, 0.0],
            )
        } else {
            // 无限远：z_ndc = znear / -z_view。
            Mat4::from_cols(
                [f / aspect, 0.0, 0.0, 0.0],
                [0.0, f * ys, 0.0, 0.0],
                [0.0, 0.0, 0.0, -1.0],
                [0.0, 0.0, znear, 0.0],
            )
        };

        self.depth_range.adjust(m)
    }

    /// 由屏幕尺寸与水平视场角构造（水平 FOV 更符合窗口宽高变化的直觉）。
    pub fn from_fov_x(fov_x_rad: f32, aspect: f32, znear: f32, zfar: f32) -> Self {
        let fov_y = 2.0 * ((fov_x_rad * 0.5).tan() / aspect.max(1.0e-6)).atan();
        Self::new(fov_y, aspect, znear, zfar)
    }
}

/// 正交投影参数。左右上下是视图空间里的边界（不是屏幕像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orthographic {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub znear: f32,
    pub zfar: f32,
    pub depth_range: DepthRange,
}

impl Orthographic {
    pub fn new(left: f32, right: f32, bottom: f32, top: f32, znear: f32, zfar: f32) -> Self {
        Self {
            left,
            right,
            bottom,
            top,
            znear,
            zfar,
            depth_range: DepthRange::ZeroToOne,
        }
    }

    /// 居中正交：以原点为中心，尺寸为 `width x height`。
    pub fn from_size(width: f32, height: f32, znear: f32, zfar: f32) -> Self {
        let hw = width * 0.5;
        let hh = height * 0.5;
        Self::new(-hw, hw, -hh, hh, znear, zfar)
    }

    /// 生成投影矩阵（反向 Z：`-znear -> 1`，`-zfar -> 0`）。
    pub fn to_mat4(&self) -> Mat4 {
        debug_assert!(self.right > self.left, "right must exceed left");
        debug_assert!(self.top > self.bottom, "top must exceed bottom");

        let w = (self.right - self.left).max(1.0e-6);
        let h = (self.top - self.bottom).max(1.0e-6);
        let d = (self.zfar - self.znear).max(1.0e-6);

        // 视图空间 z 为负：at -znear -> 1，at -zfar -> 0。
        let m = Mat4::from_cols(
            [2.0 / w, 0.0, 0.0, 0.0],
            [0.0, 2.0 / h, 0.0, 0.0],
            [0.0, 0.0, 1.0 / d, 0.0],
            [
                -(self.right + self.left) / w,
                -(self.top + self.bottom) / h,
                self.zfar / d,
                1.0,
            ],
        );
        self.depth_range.adjust(m)
    }
}

/// 视锥：六个平面，法线朝内。
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    pub planes: [Plane; 6],
}

impl Frustum {
    /// 左、右、下、上、近、远。
    pub const PLANE_NAMES: [&'static str; 6] = ["left", "right", "bottom", "top", "near", "far"];

    /// 由视图投影矩阵提取六个平面（Gribb–Hartmann），按 `0..1` 深度处理。
    ///
    /// 深度范围是 `-1..1` 时请用 [`Frustum::from_view_projection_range`]：
    /// 只给矩阵无法区分两种深度约定，猜错会把近裁剪面提成一个斜平面，
    /// 表现为「近处的物体整批消失」。
    pub fn from_view_projection(vp: &Mat4) -> Self {
        Self::from_view_projection_range(vp, DepthRange::ZeroToOne)
    }

    /// 同上，显式指定深度范围。
    pub fn from_view_projection_range(vp: &Mat4, range: DepthRange) -> Self {
        let row = |r: usize| [vp.cols[0][r], vp.cols[1][r], vp.cols[2][r], vp.cols[3][r]];

        let r0 = row(0);
        let r1 = row(1);
        let r2 = row(2);
        let r3 = row(3);

        let (near, far) = match range {
            DepthRange::ZeroToOne => (r2, sub(r3, r2)),
            DepthRange::MinusOneToOne => (add(r3, r2), sub(r3, r2)),
        };

        let combos = [
            add(r3, r0), // left
            sub(r3, r0), // right
            add(r3, r1), // bottom
            sub(r3, r1), // top
            near,
            far,
        ];

        let mut planes = [Plane {
            normal: Vec3::new(0.0, 1.0, 0.0),
            d: 0.0,
        }; 6];

        for (i, c) in combos.iter().enumerate() {
            let n = Vec3::new(c[0], c[1], c[2]);
            let len = n.length();
            planes[i] = if len > 0.0 && len.is_finite() {
                Plane {
                    normal: n / len,
                    d: c[3] / len,
                }
            } else {
                // 退化矩阵（例如全零）：给一个永远成立的平面，宁可多画也不误剔除。
                Plane {
                    normal: Vec3::new(0.0, 1.0, 0.0),
                    d: f32::INFINITY,
                }
            };
        }

        // 用 NDC 中心反投影出一个内部点，把六个平面统一朝向内部。
        let inside = vp
            .inverse()
            .and_then(|inv| inv.mul_point(Vec3::new(0.0, 0.0, 0.5)))
            .unwrap_or(Vec3::ZERO);

        for p in &mut planes {
            *p = p.oriented_towards(inside);
        }

        Self { planes }
    }

    /// 点是否在视锥内。
    pub fn test_point(&self, p: Vec3) -> bool {
        self.planes.iter().all(|pl| pl.distance_to_point(p) >= 0.0)
    }

    /// AABB 与视锥的关系（保守判定：只有六个平面都判定「在外」才返回 `Out`）。
    pub fn test_aabb(&self, aabb: &Aabb3) -> Intersect {
        if aabb.is_empty() {
            return Intersect::Out;
        }

        let center = aabb.center();
        let extents = aabb.extents();
        let mut result = Intersect::Inside;

        for plane in &self.planes {
            // 中心到平面的距离，与盒子在该法线方向上的投影半径比较。
            let dist = plane.distance_to_point(center);
            let radius = extents.x * plane.normal.x.abs()
                + extents.y * plane.normal.y.abs()
                + extents.z * plane.normal.z.abs();

            if dist + radius < 0.0 {
                return Intersect::Out;
            }
            if dist - radius < 0.0 {
                result = Intersect::Intersect;
            }
        }

        result
    }
}

fn add(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn sub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::scalar::approx_eq_abs;

    fn ndc_z(p: &Perspective, z_view: f32) -> f32 {
        let m = p.to_mat4();
        let v = m * super::super::vec::Vec4::new(0.0, 0.0, z_view, 1.0);
        v.z / v.w
    }

    #[test]
    fn reverse_z_maps_near_to_one_and_far_to_zero() {
        let p = Perspective::new(1.0, 16.0 / 9.0, 0.1, 1000.0);
        assert!(approx_eq_abs(ndc_z(&p, -0.1), 1.0));
        assert!(approx_eq_abs(ndc_z(&p, -1000.0), 0.0));
        // 反向 Z 的精度都压在近平面附近：距离 2 x znear 的点已经用掉一半深度范围。
        let mid = ndc_z(&p, -0.2);
        assert!((0.49..0.51).contains(&mid), "got {mid}");

        // 而 100 单位远的点几乎贴着 0，远景共享剩下的那一半。
        let far = ndc_z(&p, -100.0);
        assert!(far < 1.0e-3, "got {far}");
    }

    #[test]
    fn infinite_far_plane_works() {
        let p = Perspective::new(1.0, 1.0, 0.1, f32::INFINITY);
        assert!(p.is_infinite());
        assert!(approx_eq_abs(ndc_z(&p, -0.1), 1.0));
        // 无穷远处趋近 0 但不为负。
        let far = ndc_z(&p, -1.0e6);
        assert!(far > 0.0 && far < 1.0e-3);
    }

    #[test]
    fn y_flip_changes_sign_only() {
        let mut p = Perspective::new(1.0, 1.0, 0.1, 100.0);
        let m1 = p.to_mat4();
        p.y_flip = YFlip::Flip;
        let m2 = p.to_mat4();
        assert!(approx_eq_abs(m1.cols[1][1], -m2.cols[1][1]));
        assert!(approx_eq_abs(m1.cols[0][0], m2.cols[0][0]));
    }

    #[test]
    fn minus_one_to_one_shifts_range() {
        let mut p = Perspective::new(1.0, 1.0, 0.1, 100.0);
        p.depth_range = DepthRange::MinusOneToOne;
        assert!(approx_eq_abs(ndc_z(&p, -0.1), 1.0));
        assert!(approx_eq_abs(ndc_z(&p, -100.0), -1.0));
    }

    #[test]
    fn orthographic_maps_corners() {
        let o = Orthographic::from_size(2.0, 2.0, 0.1, 10.0);
        let m = o.to_mat4();
        let near = m.transform_point3(Vec3::new(1.0, 1.0, -0.1));
        assert!(approx_eq_abs(near.x, 1.0) && approx_eq_abs(near.y, 1.0));
        assert!(approx_eq_abs(near.z, 1.0));

        let far = m.transform_point3(Vec3::new(-1.0, -1.0, -10.0));
        assert!(approx_eq_abs(far.x, -1.0) && approx_eq_abs(far.z, 0.0));
    }

    #[test]
    fn fov_x_matches_aspect() {
        let p = Perspective::new(core::f32::consts::FRAC_PI_2, 2.0, 0.1, 100.0);
        // fov_y = 90° 时 tan(fov_y / 2) = 1，水平角 = 2 * atan(aspect)。
        let expected = 2.0 * (2.0_f32).atan();
        assert!(approx_eq_abs(p.fov_x_rad(), expected), "got {}", p.fov_x_rad());
    }

    #[test]
    fn frustum_classifies_boxes() {
        let proj = Perspective::new(1.0, 1.0, 0.1, 100.0);
        let view = Mat4::look_at_rh(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
        let f = Frustum::from_view_projection(&(proj.to_mat4() * view));

        let inside = Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(0.2));
        assert_eq!(f.test_aabb(&inside), Intersect::Inside);
        assert!(f.test_point(Vec3::ZERO));

        let behind_camera = Aabb3::from_center_extents(Vec3::new(0.0, 0.0, 50.0), Vec3::splat(0.5));
        assert_eq!(f.test_aabb(&behind_camera), Intersect::Out);

        let straddling = Aabb3::from_center_extents(Vec3::new(30.0, 0.0, 0.0), Vec3::splat(30.0));
        assert_eq!(f.test_aabb(&straddling), Intersect::Intersect);
    }

    #[test]
    fn frustum_works_with_flipped_y_and_minus_one_range() {
        let mut proj = Perspective::new(1.0, 1.5, 0.5, 50.0);
        proj.y_flip = YFlip::Flip;
        proj.depth_range = DepthRange::MinusOneToOne;
        let view = Mat4::look_at_rh(Vec3::new(0.0, 0.0, 3.0), Vec3::ZERO, Vec3::Y);
        let f = Frustum::from_view_projection_range(&(proj.to_mat4() * view), DepthRange::MinusOneToOne);

        // 平面朝向必须仍然朝内，否则这里会误判。
        assert_eq!(
            f.test_aabb(&Aabb3::from_center_extents(Vec3::ZERO, Vec3::splat(0.1))),
            Intersect::Inside
        );
        assert_eq!(
            f.test_aabb(&Aabb3::from_center_extents(
                Vec3::new(0.0, 0.0, 20.0),
                Vec3::splat(0.2)
            )),
            Intersect::Out
        );
    }
}