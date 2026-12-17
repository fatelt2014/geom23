// USD 符合性待核：未过契约 §21 三闸
//! 是什么：`UsdPreviewSurface` 16 个输入 → 着色用的数值材质（[`pbr::Material`]）的**唯一**转换点。
//! 参数和返回：`folded(&geom23_render::Material) -> pbr::Material`。
//! 一般用法：光栅（`soft`）、光追（`raytrace`）、GPU 参数表打包（`gpu_v2`）都先过这里取材质，不各写一份默认值。
//! 用在案例：`03` 的装配点；本文件不认识任何渲染器名。

use crate::pbr;
use crate::scene::{self, MapSlot};

/// 把场景材质折成着色数值（常量槽取 `color × factor`，贴图槽取平均色）。
///
/// 口径：
/// - `diffuse_color` 线性；`specular_color` 线性；`ior` 夹到 ≥ 1（非有限按 1）；
/// - `use_specular_workflow` / `metallic`（`metallic` 缺失时按 `0`）原样进 `pbr::Material`，
///   \(F_0\) 的派生（`f0_of`）在 `brdf.rs` 一处完成，这里不算；
/// - `refraction` 从 USD 没有对应输入，恒为 0（渲染器私有开关由调用方另设）。
pub fn folded(m: &scene::Material) -> pbr::Material {
    let scalar = |s: &MapSlot, default: f32| {
        let v = s.factor;
        if v.is_finite() {
            v
        } else {
            default
        }
    };
    // 贴图槽没有常量颜色可言：`color` 是「乘数」，缺省 1；常量槽的 `linear_color()` 是 `color × factor`。
    let slot_color = |s: &MapSlot| -> [f32; 3] {
        if s.texture.is_some() {
            [s.factor, s.factor, s.factor]
        } else {
            s.linear_color()
        }
    };
    let ior = if m.ior.is_finite() { m.ior.max(1.0) } else { 1.0 };
    pbr::Material {
        diffuse_color: slot_color(&m.diffuse_color),
        metallic: scalar(&m.metallic, 0.0),
        roughness: scalar(&m.roughness, 0.5),
        ior,
        specular_color: slot_color(&m.specular_color),
        use_specular_workflow: m.use_specular_workflow,
        refraction: 0.0,
    }
    .clamped()
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Color;

    /// 16 个输入里与着色相关的 6 个必须逐字段落进 `pbr::Material`（§8.4.6）。
    #[test]
    fn folded_material_carries_ior_and_specular_workflow() {
        let mut m = scene::Material::solid(Color::from_hex(0x808080));
        m.metallic = MapSlot::gray(0.25);
        m.roughness = MapSlot::gray(0.4);
        m.ior = 2.0;
        m.specular_color = MapSlot::color_of_linear([0.25, 0.5, 1.0]);
        m.use_specular_workflow = true;
        let f = folded(&m);
        assert_eq!(f.metallic, 0.25);
        assert!((f.roughness - 0.4).abs() < 1e-6);
        assert!((f.ior - 2.0).abs() < 1e-6);
        assert_eq!(f.specular_color, [0.25, 0.5, 1.0]);
        assert!(f.use_specular_workflow);
        assert_eq!(f.refraction, 0.0);
        // 镜面工作流：F0 = 0.08 · specularColor。
        assert_eq!(f.f0(), [0.02, 0.04, 0.08]);
    }

    /// 默认材质：金属工作流、ior = 1.5 ⇒ F0 = 0.04；`ior < 1` 夹到 1。
    #[test]
    fn default_fold_is_ior_glass() {
        let f = folded(&scene::Material::default());
        assert!((f.ior - scene::IOR_GLASS).abs() < 1e-6);
        assert!(!f.use_specular_workflow);
        assert!((f.f0()[0] - 0.04).abs() < 1e-4);
        let mut m = scene::Material::default();
        m.ior = 0.3;
        assert_eq!(folded(&m).ior, 1.0);
    }
}
