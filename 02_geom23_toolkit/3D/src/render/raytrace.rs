// USD 符合性待核：未过契约 §21 三闸
//! 是什么：光线追踪渲染器的内核门面——公共数学 + 各实现模块的挂载点。
//! 参数和返回：`Scene` 类数据结构在 `scene`；`ShadeV2` / `TraceParams` 在 `integrator`；
//!   GPU 参数表在 `gpu_v2`；这里只留跨模块共用的数学与常量。
//! 一般用法：`SceneV2` + 积分器（CPU 整幅）与 `GpuTable`（Vulkan 整幅）都只从本模块取公共项。
//! 用在案例：`03_geom23_demo/01_renderer/raytrace_v2`（本文不认识渲染器名）。
//! 公式：逐步公式在 `integrator` / `geometry` / `material` / `light` / `accel`。
//! 符号：`L` 指向光源（`00_doc/00_必读/03_geom23 USD 规范.md` §二）；承接面法线 `+Z`。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（本文只实现它）。
//!
//! 拓扑：本模块**只有一条光追实现**（完整路径追踪）。历史上一度并存过「V1 解析球追图」与
//! 「V2 路径追踪」两套，2026-12-17 起 V1 已整份删除，不再保留任何 V1 的类型、参数表与内核。

pub mod accel;
pub mod accum;
pub mod denoise;
pub mod geometry;
pub mod gpu_bvh;
pub mod gpu_v2;
pub mod integrator;
pub mod light;
pub mod material;
pub mod mis;
pub mod refract;
pub mod scene;
pub mod volume;

pub use geom23_core::math::{Color, Rgba, Vec3};
pub use geom23_render::Sky;

/// 缺省容差与最远距离（参数未给时的兜底，不是可调参数的替代）。
pub const EPS: f32 = 1.0e-4;
pub const FAR: f32 = 1.0e3;

/// 从 sRGB 8 位取线性反照率（唯一入口）。
pub fn linear_of(color: Color) -> [f32; 3] {
    let rgba = Rgba::from_srgb8(color);
    [rgba.r, rgba.g, rgba.b]
}

/// 一组正交基（`d` 已归一）。
pub fn basis(d: Vec3) -> (Vec3, Vec3) {
    let helper = if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let t = helper.cross(d).normalized_or_zero();
    let b = d.cross(t);
    (t, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basis_is_orthonormal() {
        for d in [Vec3::Z, Vec3::X, Vec3::new(0.3, -0.5, 0.8).normalized_or_zero()] {
            let (t, b) = basis(d);
            assert!(t.dot(b).abs() < 1.0e-5);
            assert!(t.dot(d).abs() < 1.0e-5);
            assert!((t.length() - 1.0).abs() < 1.0e-4);
        }
    }
}
