//! 契约层自留的标量基元。
//!
//! contracts 零三方依赖（`00_doc/00_契约.md` §1、§10-1），不能引用 `geom23_math`；
//! 而 §5 的签名需要点、向量、尺寸这类基础量，故在此给出值语义一致的最小数据结构。
//!
//! 只放数据：运算符与算法一律由 `geom23_math` 以自由函数提供（§2.2），
//! 本模块任何类型都不实现算术 trait。
//!
//! 注：本模块在 `00_doc/00_契约.md` §0 与 §4 中登记为「基元」层，签名见 §5 `base`。

/// 二维点（数学空间，Y 向上；2D 画布的 Y 向下见 §2.6）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point2D {
    /// X 分量。
    pub x: f64,
    /// Y 分量。
    pub y: f64,
}

/// 三维点（齐次 w = 1，见 §2.2）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point3D {
    /// X 分量。
    pub x: f64,
    /// Y 分量。
    pub y: f64,
    /// Z 分量。
    pub z: f64,
}

/// 三维方向（齐次 w = 0，见 §2.2）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3 {
    /// X 分量。
    pub x: f64,
    /// Y 分量。
    pub y: f64,
    /// Z 分量。
    pub z: f64,
}
impl Point3D {
    /// 原点 `(0, 0, 0)`。
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
}

impl Vector3 {
    /// 零向量 `(0, 0, 0)`。
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
}

/// 射线：命中测试的输入（§5 `hit`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray3D {
    /// 起点。
    pub origin: Point3D,
    /// 方向，调用方保证已归一。
    pub direction: Vector3,
}

/// 四元数 `(w, x, y, z)`，Hamilton 乘法、单位四元数（§2.2）。
///
/// 只存不算：归一化、乘法、与矩阵互转由 `geom23_math` 提供。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    /// 实部。
    pub w: f64,
    /// X 虚部。
    pub x: f64,
    /// Y 虚部。
    pub y: f64,
    /// Z 虚部。
    pub z: f64,
}

impl Default for Quat {
    /// 单位四元数（恒等旋转），不是零四元数。
    fn default() -> Self {
        Self {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }
}

/// 线性 RGBA 颜色，分量 0..=1，**非预乘**（§2.3）。
///
/// 家族内一切「一个颜色」都用它；sRGB 编码值只在 io / Present 边界出现。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color4 {
    /// 红。
    pub r: f32,
    /// 绿。
    pub g: f32,
    /// 蓝。
    pub b: f32,
    /// alpha，非预乘。
    pub a: f32,
}

impl Color4 {
    /// 全透明。
    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    /// 不透明白。
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    /// 不透明黑。
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    /// 全分量构造。
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// 分量线性插值（`t` 夹到 0..=1，四通道一起插；线性空间直接插即可，不做 sRGB 往返）。
    ///
    /// 这是全仓唯一的一份颜色混色定义：主题派生（hover / disabled）、过渡与合成都转发它。
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    /// 朝 `target` 靠 `amount`（0..=1），**alpha 保持自身**：不透明色提亮 / 压暗不会变半透明。
    pub fn lift_toward(self, target: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        Self {
            r: self.r + (target.r - self.r) * amount,
            g: self.g + (target.g - self.g) * amount,
            b: self.b + (target.b - self.b) * amount,
            a: self.a,
        }
    }

    /// 只换 alpha（`alpha` 夹到 0..=1）。
    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: alpha.clamp(0.0, 1.0),
            ..self
        }
    }

    /// 按系数缩放 alpha（`factor` 夹到 0..=1，用于「这条 token 再淡一档」）。
    pub fn scale_alpha(self, factor: f32) -> Self {
        Self {
            a: (self.a * factor.clamp(0.0, 1.0)).clamp(0.0, 1.0),
            ..self
        }
    }

    /// alpha 上限裁剪（淡出但不改成半透明以上的值）。
    pub fn capped_alpha(self, limit: f32) -> Self {
        Self {
            a: self.a.min(limit.clamp(0.0, 1.0)),
            ..self
        }
    }
}

/// 像素尺寸。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent2D {
    /// 宽（像素）。
    pub width: u32,
    /// 高（像素）。
    pub height: u32,
}

/// 三维尺寸（体素、体积纹理、包围盒尺寸）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent3D {
    /// 宽。
    pub width: u32,
    /// 高。
    pub height: u32,
    /// 深。
    pub depth: u32,
}

/// 轴对齐包围盒，家族空间（Y 上、右手、米，§2.1）。
///
/// CI 禁令 6 要求「非默认 stage 经 `to_family` 后的包围盒与 usdview 一致」，
/// 校验两侧都用本类型比较，不各写一份。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BBox3D {
    /// 最小角。
    pub min: Point3D,
    /// 最大角。
    pub max: Point3D,
}

/// 轴对齐矩形，坐标单位由调用方约定（§2.6：2D 为像素、Y 向下）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect2D {
    /// 左边界。
    pub x: f64,
    /// 上边界。
    pub y: f64,
    /// 宽。
    pub width: f64,
    /// 高。
    pub height: f64,
}

/// 仿射变换后的轴对齐外接盒（四角各自 [`AffineTransform::apply`] 后取并集；旋转即外接盒）。
impl Rect2D {
    /// 把本矩形的四个角映射过去再取 min / max；唯一入口，调用方不再手写「四角 + 并」。
    pub fn transformed(&self, transform: &crate::space::AffineTransform) -> Self {
        let corners = [
            Point2D {
                x: self.x,
                y: self.y,
            },
            Point2D {
                x: self.x + self.width,
                y: self.y,
            },
            Point2D {
                x: self.x + self.width,
                y: self.y + self.height,
            },
            Point2D {
                x: self.x,
                y: self.y + self.height,
            },
        ];
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for corner in corners {
            let mapped = transform.apply(corner);
            min_x = min_x.min(mapped.x);
            min_y = min_y.min(mapped.y);
            max_x = max_x.max(mapped.x);
            max_y = max_y.max(mapped.y);
        }
        Self {
            x: min_x,
            y: min_y,
            width: max_x - min_x,
            height: max_y - min_y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_transformed_takes_the_bounding_box_of_mapped_corners() {
        use crate::space::AffineTransform;
        // 行向量左乘的 90° 旋转：(x, y) -> (-y, x)。
        let rotate = AffineTransform::from_rows([
            [0.0, 1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        let rect = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 2.0,
            height: 1.0,
        };
        assert_eq!(
            rect.transformed(&rotate),
            Rect2D {
                x: -1.0,
                y: 0.0,
                width: 1.0,
                height: 2.0,
            }
        );
        assert_eq!(rect.transformed(&AffineTransform::IDENTITY), rect);
        let shift = AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [5.0, -3.0, 0.0, 1.0],
        ]);
        assert_eq!(
            rect.transformed(&shift),
            Rect2D {
                x: 5.0,
                y: -3.0,
                width: 2.0,
                height: 1.0,
            }
        );
    }

    #[test]
    fn quat_default_is_identity_not_zero() {
        let identity = Quat::default();
        assert_eq!(
            (identity.w, identity.x, identity.y, identity.z),
            (1.0, 0.0, 0.0, 0.0)
        );
        let zero = Quat {
            w: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        assert_ne!(identity, zero);
    }

    #[test]
    fn other_primitives_default_to_zero() {
        assert_eq!(
            Point3D::default(),
            Point3D {
                x: 0.0,
                y: 0.0,
                z: 0.0
            }
        );
        assert_eq!(
            Vector3::default(),
            Vector3 {
                x: 0.0,
                y: 0.0,
                z: 0.0
            }
        );
        assert_eq!(
            BBox3D::default(),
            BBox3D {
                min: Point3D::default(),
                max: Point3D::default()
            }
        );
        // 线性非预乘：默认 alpha 为 0，rgb 同为 0
        assert_eq!(
            Color4::default(),
            Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0
            }
        );
        assert_eq!(
            Rect2D::default(),
            Rect2D {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0
            }
        );
        assert_eq!(Extent2D::default().height, 0);
        assert_eq!(Extent3D::default().depth, 0);
    }
}
