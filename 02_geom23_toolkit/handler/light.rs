// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 六种灯（`Distant / Sphere / Rect / Disk / Cylinder / Dome`）在 3D 视口里的外观。
//! 参数和返回：`LampShape`（USD 灯种类 + `Shaping`）+ `.build()` → `(Vec<Seg>, Vec<Tri>)`。
//! 一般用法：`demo_light::Lighting::lamps()` 每盏灯调一次，产物进同一份 [`crate::Handler`]。
//! 用在案例：`demo_light` 的灯位把手。
//! 公式：`Distant` = 朝向圆 + 8 根放射短线 + 行进虚线；`Sphere` = 三张正交圆（带 `Shaping` 时画锥）；
//!       `Rect` = 全长 `width × height` 线框 + 发射方向虚线；`Disk` = 圆盘圈 + 法线虚线；
//!       `Cylinder` = 两端圈 + 4 根母线；`Dome` = 半球圈（环境照明，§10.4）。
//! 符号：`s` = 把手基准半径（世界长度）；灯沿局部 `−Z` 发射（`travel`，§10.1）。

use geom23_core::math::{Color, Vec3};
use geom23_render::light::Shaping;

use crate::geom::{arc, basis, dashed_ring, ring, Seg, Tri};
use crate::theme;

/// 灯型（USD 六种灯 + `Shaping`；本 crate 不依赖 demo 插件，只按形状画）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LampShape {
    /// 平行光。`dir` 是**指向光源**的 `L`（§27.2）；光沿 `−dir` 行进。
    Distant { dir: Vec3 },
    /// 球光（USD `SphereLight`）；`shaping` 给出锥形整形（§10.2），有则画锥。
    Sphere { radius: f32, shaping: Option<Shaping> },
    /// 矩形面光（USD `RectLight`）；`width`/`height` 是**全长**（§10）。
    Rect { travel: Vec3, width: f32, height: f32 },
    /// 圆盘面光（USD `DiskLight`）；`radius` 是圆盘半径。
    Disk { travel: Vec3, radius: f32 },
    /// 柱面光（USD `CylinderLight`）；`radius` 柱半径、`height` 全长。
    Cylinder { travel: Vec3, radius: f32, height: f32 },
    /// 穹顶环境光（USD `DomeLight`）。
    Dome,
}

/// 一盏灯的把手。
#[derive(Clone, Copy, Debug)]
pub struct LampHandles {
    /// 灯在世界里的位置。
    pub origin: Vec3,
    /// 形状。
    pub shape: LampShape,
    /// 基准半径（世界长度）。
    pub size: f32,
    /// 是否被选中（选中用 `active` 橙，未选中用 `lamp` 黑）。
    pub selected: bool,
    /// 压暗系数：1.0 = 原色；面板上关掉的灯用 0.45。
    pub dim: f32,
}

impl LampHandles {
    pub const fn new(origin: Vec3, shape: LampShape, size: f32) -> Self {
        Self { origin, shape, size, selected: false, dim: 1.0 }
    }

    pub const fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub const fn dimmed(mut self, on: bool) -> Self {
        self.dim = if on { 0.45 } else { 1.0 };
        self
    }

    fn color(&self) -> Color {
        let c = if self.selected { theme::ACTIVE } else { theme::LAMP };
        let d = self.dim.clamp(0.0, 1.0);
        let q = |v: u8| (v as f32 * d).round() as u8;
        Color::rgba(q(c.r), q(c.g), q(c.b), c.a)
    }

    /// 出几何（只出线，`tris` 恒空）。
    pub fn build(&self) -> (Vec<Seg>, Vec<Tri>) {
        let mut segs = Vec::new();
        let tris: Vec<Tri> = Vec::new();
        if !(self.size.is_finite() && self.size > 0.0) {
            return (segs, tris);
        }
        let s = self.size;
        let o = self.origin;
        let color = self.color();

        match self.shape {
            LampShape::Sphere { shaping, .. } => {
                // 球光：三张正交圆；带 Shaping 时再画锥（USD 的「聚光」）。
                for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                    segs.extend(ring(o, axis, s, 32, color));
                }
                if let Some(sh) = shaping {
                    let d = -Vec3::Z;
                    let len = s;
                    let outer = sh.cone_angle_deg.clamp(1.0, 89.0).to_radians();
                    let inner = sh.inner_angle_deg().clamp(0.5, sh.cone_angle_deg).to_radians();
                    let base = o + d * len;
                    let r_out = len * outer.tan();
                    let r_in = len * inner.tan();
                    segs.extend(ring(base, d, r_out, 32, color));
                    segs.extend(dashed_ring(base, d, r_in, 32, color, 8, 8));
                    let (u, v) = basis(d);
                    for i in 0..4 {
                        let t = i as f32 / 4.0 * std::f32::consts::TAU;
                        segs.push(Seg::thin(o, base + (u * t.cos() + v * t.sin()) * r_out, color));
                    }
                    segs.extend(dashes(o, o + d * (0.8 * s), color, 4, 4));
                    let _ = arc;
                }
            }
            LampShape::Distant { dir } => {
                let d = dir.try_normalized().unwrap_or(Vec3::Z);
                segs.extend(ring(o, d, 0.6 * s, 32, color));
                let (u, v) = basis(d);
                for i in 0..8 {
                    let t = i as f32 / 8.0 * std::f32::consts::TAU;
                    let dirv = u * t.cos() + v * t.sin();
                    segs.push(Seg::new(o + dirv * (0.75 * s), o + dirv * s, color));
                }
                segs.extend(dashes(o, o - d * (2.4 * s), color, 8, 6));
            }
            LampShape::Rect { travel, width, height } => {
                // USD规范要求：RectLight 沿局部 −Z 发射（`travel`），`width`/`height` 为全长（§10）。
                let d = travel.try_normalized().unwrap_or(-Vec3::Z);
                let (u, v) = basis(d);
                let (hu, hv) = ((width * 0.5).max(0.01), (height * 0.5).max(0.01));
                let corners = [
                    o - u * hu - v * hv,
                    o + u * hu - v * hv,
                    o + u * hu + v * hv,
                    o - u * hu + v * hv,
                ];
                for i in 0..4 {
                    segs.push(Seg::new(corners[i], corners[(i + 1) % 4], color));
                }
                let tip = o + d * (1.6 * s);
                segs.extend(dashes(o, tip, color, 6, 4));
                segs.extend(crate::geom::cone(tip - d * (0.12 * s), d, 0.12 * s, 0.05 * s, 8, color));
            }
            LampShape::Disk { travel, radius } => {
                let d = travel.try_normalized().unwrap_or(-Vec3::Z);
                let r = radius.max(0.01);
                segs.extend(ring(o, d, r, 32, color));
                let tip = o + d * (1.6 * s);
                segs.extend(dashes(o, tip, color, 6, 4));
                segs.extend(crate::geom::cone(tip - d * (0.12 * s), d, 0.12 * s, 0.05 * s, 8, color));
            }
            LampShape::Cylinder { travel, radius, height } => {
                let d = travel.try_normalized().unwrap_or(-Vec3::Z);
                let r = radius.max(0.01);
                let h = height.max(0.01);
                let a = o - d * (h * 0.5);
                let b = o + d * (h * 0.5);
                segs.extend(ring(a, d, r, 32, color));
                segs.extend(ring(b, d, r, 32, color));
                let (u, v) = basis(d);
                for i in 0..4 {
                    let t = i as f32 / 4.0 * std::f32::consts::TAU;
                    let off = (u * t.cos() + v * t.sin()) * r;
                    segs.push(Seg::thin(a + off, b + off, color));
                }
            }
            LampShape::Dome => {
                // 环境穹顶：地平圈 + 天顶半圈。
                segs.extend(ring(o, Vec3::Z, s, 32, color));
                segs.extend(ring(o, Vec3::X, s, 32, color));
                segs.extend(ring(o, Vec3::Y, s, 32, color));
            }
        }
        (segs, tris)
    }
}

fn dashes(a: Vec3, b: Vec3, color: Color, on: usize, off: usize) -> Vec<Seg> {
    let total = (on + off).max(2);
    let step = (b - a) / total as f32;
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        if off > 0 && i % (on + off) >= on {
            continue;
        }
        out.push(Seg::thin(a + step * i as f32, a + step * (i + 1) as f32, color));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_usd_light_shape_builds_and_zero_size_is_empty() {
        let shapes = [
            LampShape::Distant { dir: -Vec3::Z },
            LampShape::Sphere { radius: 1.0, shaping: None },
            LampShape::Sphere {
                radius: 1.0,
                shaping: Some(Shaping { cone_angle_deg: 26.0, cone_softness: 0.5, focus: None }),
            },
            LampShape::Rect { travel: -Vec3::Z, width: 3.2, height: 2.4 },
            LampShape::Disk { travel: -Vec3::Z, radius: 1.0 },
            LampShape::Cylinder { travel: -Vec3::Z, radius: 0.5, height: 2.0 },
            LampShape::Dome,
        ];
        for shape in shapes {
            let (segs, _) = LampHandles::new(Vec3::new(0.0, 0.0, 4.0), shape, 0.6).build();
            assert!(!segs.is_empty(), "{shape:?} 应出线段");
            let (empty, _) = LampHandles::new(Vec3::ZERO, shape, 0.0).build();
            assert!(empty.is_empty());
        }
    }

    #[test]
    fn shaping_cone_radius_follows_angle() {
        let radius_of = |deg: f32| {
            let segs = LampHandles::new(
                Vec3::ZERO,
                LampShape::Sphere {
                    radius: 1.0,
                    shaping: Some(Shaping { cone_angle_deg: deg, cone_softness: 0.5, focus: None }),
                },
                1.0,
            )
            .build()
            .0;
            segs.iter()
                .map(|s| {
                    let m = s.mid();
                    (m.x * m.x + m.y * m.y).sqrt()
                })
                .fold(0.0f32, f32::max)
        };
        assert!(radius_of(70.0) > radius_of(30.0) * 2.0);
    }

    #[test]
    fn rect_uses_full_width_height() {
        let (segs, tris) =
            LampHandles::new(Vec3::ZERO, LampShape::Rect { travel: Vec3::Z, width: 4.0, height: 1.0 }, 1.0)
                .build();
        let ext: Vec<f32> = segs
            .iter()
            .flat_map(|s| [s.a, s.b])
            .map(|p| p.x.abs().max(p.y.abs()))
            .collect();
        let emax = ext.iter().cloned().fold(f32::MIN, f32::max);
        assert!((emax - 2.0).abs() < 1e-4, "半宽应为 2.0，实测 {emax}");
        assert!(tris.is_empty());
    }

    #[test]
    fn selected_lamp_uses_active_color() {
        let (segs, _) =
            LampHandles::new(Vec3::ZERO, LampShape::Sphere { radius: 1.0, shaping: None }, 1.0)
                .selected(true)
                .build();
        assert!(segs.iter().all(|s| s.color == theme::ACTIVE));
    }
}
