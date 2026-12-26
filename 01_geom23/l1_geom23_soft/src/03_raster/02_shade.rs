//! 着色小件：重心插值与源覆盖混合（`软光栅.md` §5「着色」）。
//!
//! 只放 CPU 基线自身要用的两个最小算子：
//!
//! - [`interpolate`]：三角形三个顶点的颜色按重心权重插值（线性，不做透视校正，
//!   透视校正要 `w` 参与，属后续期次）；
//! - [`blend_over`]：非预乘 `source-over`，与 §2.3「文档 alpha 非预乘」一致。
//!
//! 完整的混合算子集（27 种）在 `geom23_image`，本库不重复实现
//! （`00_doc/00_契约.md` §10-12「一个名词一处定义」）。

use geom23_contracts::base::{Color4, Vector3};
use geom23_math::mat::{dot, normalize};

use crate::path::{Lighting, SurfaceMaterial};

/// 按重心权重把三个顶点颜色插值；权重按 `[w0, w1, w2]` 给，调用方保证和为 1。
#[must_use]
pub fn interpolate(a: Color4, b: Color4, c: Color4, weights: [f32; 3]) -> Color4 {
    let [w0, w1, w2] = weights;
    Color4 {
        r: a.r * w0 + b.r * w1 + c.r * w2,
        g: a.g * w0 + b.g * w1 + c.g * w2,
        b: a.b * w0 + b.b * w1 + c.b * w2,
        a: a.a * w0 + b.a * w1 + c.a * w2,
    }
}

/// 非预乘 `source-over`：`src` 盖在 `dst` 上。
#[must_use]
pub fn blend_over(dst: Color4, src: Color4) -> Color4 {
    let src_a = src.a.clamp(0.0, 1.0);
    let dst_a = dst.a.clamp(0.0, 1.0);
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= f32::EPSILON {
        return Color4::default();
    }
    let mix = |source: f32, target: f32| (source * src_a + target * dst_a * (1.0 - src_a)) / out_a;
    Color4 {
        r: mix(src.r, dst.r),
        g: mix(src.g, dst.g),
        b: mix(src.b, dst.b),
        a: out_a,
    }
}

/// 一个顶点的着色输入（已定好朝向相机的法线）。
#[derive(Clone, Copy, Debug)]
pub struct VertexInput {
    /// 顶点着色法线（已归一、已翻成朝相机一侧）。
    pub normal: Vector3,
    /// 材质。
    pub material: SurfaceMaterial,
}

/// 逐顶点直接光着色（Lambert 漫反射 + 常量环境 + 自发光，无高光 / 无阴影）。
///
/// 口径：漫反射 `base_color × (1 − metallic) × max(N·L, 0) × light_color`（辐照度 π 口径，不除 π）；
/// 环境 `ambient × base_color × (1 − metallic)`；自发光直接加；alpha 取材质 `opacity`（线性非预乘）。
#[must_use]
pub fn shade_vertex(input: &VertexInput, lighting: &Lighting) -> Color4 {
    let material = &input.material;
    let n = input.normal;
    let diffuse_weight = material.diffuse_weight() as f32;
    let mut rgb = [
        material.emissive.r + lighting.ambient * material.base_color.r * diffuse_weight,
        material.emissive.g + lighting.ambient * material.base_color.g * diffuse_weight,
        material.emissive.b + lighting.ambient * material.base_color.b * diffuse_weight,
    ];
    let mut accumulate = |direction: Vector3, light: Color4| {
        let Some(light_dir) = normalize(direction) else {
            return;
        };
        let n_dot_l = dot(n, light_dir).max(0.0) as f32;
        if n_dot_l <= 0.0 {
            return;
        }
        let k = diffuse_weight * n_dot_l;
        rgb[0] += material.base_color.r * k * light.r;
        rgb[1] += material.base_color.g * k * light.g;
        rgb[2] += material.base_color.b * k * light.b;
    };
    accumulate(lighting.direction, lighting.color);
    for extra in &lighting.extra_lights {
        accumulate(extra.direction, extra.color);
    }
    Color4 {
        r: rgb[0],
        g: rgb[1],
        b: rgb[2],
        a: material.opacity.clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod shading_tests {
    use super::*;

    fn lighting() -> Lighting {
        Lighting {
            direction: Vector3 {
                x: 0.0,
                y: 1.0,
                z: 0.0,
            },
            color: Color4 {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            extra_lights: Vec::new(),
            ambient: 0.1,
            ..Lighting::default()
        }
    }

    #[test]
    fn facing_surface_gets_ambient_plus_full_diffuse() {
        let material = SurfaceMaterial::diffuse(Color4 {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        });
        let out = shade_vertex(
            &VertexInput {
                normal: Vector3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                material,
            },
            &lighting(),
        );
        assert!((out.r - 1.1).abs() < 1e-6, "{out:?}");
        assert_eq!(out.a, 1.0);
    }

    #[test]
    fn backfacing_surface_keeps_only_ambient_and_emissive() {
        let mut material = SurfaceMaterial::diffuse(Color4 {
            r: 0.5,
            g: 0.5,
            b: 0.5,
            a: 1.0,
        });
        material.opacity = 0.25;
        material.emissive = Color4 {
            r: 0.2,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        let out = shade_vertex(
            &VertexInput {
                normal: Vector3 {
                    x: 0.0,
                    y: -1.0,
                    z: 0.0,
                },
                material,
            },
            &lighting(),
        );
        assert!((out.r - 0.25).abs() < 1e-6, "{out:?}");
        assert!((out.g - 0.05).abs() < 1e-6);
        assert!((out.a - 0.25).abs() < 1e-6);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn color(r: f32, g: f32, b: f32, a: f32) -> Color4 {
        Color4 { r, g, b, a }
    }

    #[test]
    fn weights_pick_the_matching_corner() {
        let a = color(1.0, 0.0, 0.0, 1.0);
        let b = color(0.0, 1.0, 0.0, 1.0);
        let c = color(0.0, 0.0, 1.0, 1.0);
        assert_eq!(interpolate(a, b, c, [1.0, 0.0, 0.0]), a);
        assert_eq!(interpolate(a, b, c, [0.0, 0.0, 1.0]), c);
        let middle = interpolate(a, b, c, [1.0 / 3.0; 3]);
        assert!((middle.r - 1.0 / 3.0).abs() < 1e-6);
        assert!((middle.g - 1.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn opaque_source_replaces_the_destination() {
        let dst = color(0.0, 0.0, 1.0, 1.0);
        let src = color(1.0, 0.0, 0.0, 1.0);
        assert_eq!(blend_over(dst, src), src);
    }

    #[test]
    fn half_transparent_source_mixes_in_unpremultiplied_space() {
        let dst = color(1.0, 1.0, 1.0, 1.0);
        let src = color(1.0, 0.0, 0.0, 0.5);
        let out = blend_over(dst, src);
        assert_eq!(out.a, 1.0);
        assert!((out.r - 1.0).abs() < 1e-6);
        assert!((out.g - 0.5).abs() < 1e-6, "绿通道被压到一半");
        assert!((out.b - 0.5).abs() < 1e-6);
    }

    #[test]
    fn fully_transparent_source_keeps_the_destination() {
        let dst = color(0.25, 0.5, 0.75, 1.0);
        assert_eq!(blend_over(dst, color(1.0, 1.0, 1.0, 0.0)), dst);
        assert_eq!(
            blend_over(Color4::default(), Color4::default()),
            Color4::default()
        );
    }
}
