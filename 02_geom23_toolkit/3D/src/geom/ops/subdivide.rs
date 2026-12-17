// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**网格细分操作**——把一个四边面切成 `cells × cells` 格。细分是「操作」，不是图元参数：
//!   图元只负责形状（一块平面就是 2 个三角形），要切碎是拿到网格之后的下一步。
//! 参数和返回：`Mesh::subdivide(&self, cells) -> Mesh`（链式，`cells` 由调用方给）；
//!   自由函数 `subdivide_quads(&Mesh, cells)` 是它的实现；`quad_grid_counts(quads, cells)` 是面数预览。
//! 一般用法：拿到任何带四边面的网格之后按需调用；**块数没有默认值，也不由 SDK 猜**。
//! 用在案例：`geom23-demo-min` 的地面、3D 案例 的地面（都为躲开「软光栅不做近平面裁剪」）//! 公式：双线性插值 `p(s,t) = (1−t)·[(1−s)·p₀ + s·p₁] + t·[(1−s)·p₃ + s·p₂]`，`s = i/cells`、`t = j/cells`
//! 符号：p₀..p₃ 四边面按逆时针排的四个角（左下、右下、右上、左上）；s/t 面内归一化坐标
//! 核心思想：**只沿已有四边面细分**——位置/法线/切线/uv 走同一组双线性权重，
//!   所以细分不改变形状、不改变绕序、不改变朝向（法线与切线只重新归一化）

use crate::geom::mesh::Mesh;
use crate::geom::ops::topology::Supports;
use crate::geom::vertex::Vertex3D;
use geom23_core::math::{Vec2, Vec3};
/// 细分/环切只落在一件事上：**面**。点与边没有「格子」可切，所以这两个域是 false。
pub const DOMAINS: Supports = Supports::new(false, false, true);

/// 细分后的面数预览。**唯一的计数来源**：生成器与测试都从这里取。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridCounts {
    /// 顶点数（每个四边面 `(cells+1)²`，面与面之间不共享）。
    pub vertices: usize,
    /// 四边面数。
    pub quads: usize,
    /// 三角形数（每个四边面两个）。
    pub triangles: usize,
}

/// 预览「`quads` 个四边面各切成 `cells × cells`」之后的面数。
///
/// `cells <= 1` 或 `quads == 0` 时是原样（不细分），`vertices` 记 0 表示「等于原网格」。
pub fn quad_grid_counts(quads: usize, cells: u32) -> GridCounts {
    if cells <= 1 || quads == 0 {
        return GridCounts {
            vertices: 0,
            quads,
            triangles: quads * 2,
        };
    }
    let edge = cells as usize + 1;
    let cells = cells as usize;
    GridCounts {
        vertices: quads * edge * edge,
        quads: quads * cells * cells,
        triangles: quads * cells * cells * 2,
    }
}

impl Mesh {
    /// 把每个四边面切成 `cells × cells` 格（细分是操作，所以挂在网格上而不是图元上）。
    ///
    /// 块数 `cells` 是**调用方的决定**：它取决于这个网格要拿来干什么
    /// （例如贴地看时要多细才不缺口），SDK 不预设、也不给默认值。
    ///
    /// ## 语义边界（刻意保守）
    ///
    /// - 只细分四边面：三角形面无法「切格子」，**不猜**，原样留在输出里。
    /// - `cells <= 1`：原样返回（拷贝），不做无意义的顶点复制。
    /// - 网格没有四边面（`quad_count() == 0`）：原样返回。
    /// - 四边面索引越界（坏网格）：跳过该面，不 panic——细分是「画得更细」，不该让渲染停摆。
    ///
    /// ## 为什么要细分
    ///
    /// `render::soft` 不做近平面裁剪：任一顶点跑到相机背后，整个三角形被丢掉。
    /// 一整块大四边形只要有一个角在相机身后，整块就没了——切成格子后被丢掉的
    /// 只是一小格。细分**不减少**填充量（覆盖的像素一样多），
    /// 它换的是「贴地看时地面不缺口」。
    pub fn subdivide(&self, cells: u32) -> Mesh {
        subdivide_quads(self, cells)
    }

    /// 把顶点沿径向**贴回球面**（`center` + `radius`），法线取径向、切线重新正交化。
    ///
    /// 细分只做双线性插值：新顶点落在「原来的弦」上，球被切开之后格点会陷进球体内部，
    /// 越细越像多面体。所以「细分球」是**两步**：`subdivide` 加密，本函数把点贴回解析面。
    ///
    /// 这是操作，不是图元参数：图元只给一颗基础球（`primitive::uv_sphere`），
    /// 要多圆、要多密由调用方按这两步自己配。
    ///
    /// 语义边界：`radius` 非有限或 `<= 0` 时原样返回；顶点正好落在 `center` 上
    /// （退化）时保留原法线，不产 NaN。
    pub fn project_to_sphere(&self, center: Vec3, radius: f32) -> Mesh {
        if !radius.is_finite() || radius <= 0.0 || !center.is_finite() {
            return self.clone();
        }
        let vertices = self
            .vertices()
            .iter()
            .map(|v| {
                let dir = (v.position() - center)
                    .try_normalized()
                    .or_else(|| v.normal().try_normalized())
                    .unwrap_or(Vec3::Z);
                // 切线去掉法线方向的分量再归一化：贴面之后原切线一般不再严格相切。
                let tangent = (v.tangent() - dir * v.tangent().dot(dir))
                    .try_normalized()
                    .unwrap_or(v.tangent());
                Vertex3D::new(center + dir * radius, dir, v.uv0(), tangent)
            })
            .collect();
        Mesh::from_triangles(vertices, self.indices().to_vec()).with_quads(self.quads().to_vec())
    }
}

/// `Mesh::subdivide` 的实现本体（不依赖任何图元：只认网格里的四边面）。
pub fn subdivide_quads(mesh: &Mesh, cells: u32) -> Mesh {
    if cells <= 1 || mesh.quad_count() == 0 {
        return mesh.clone();
    }
    let counts = quad_grid_counts(mesh.quad_count(), cells);
    let mut vertices = Vec::with_capacity(counts.vertices);
    let mut indices = Vec::with_capacity(counts.triangles * 3);
    let mut quads = Vec::with_capacity(counts.quads);
    let edge = cells as usize + 1;

    for quad in mesh.quads() {
        let [Some(c0), Some(c1), Some(c2), Some(c3)] = [
            mesh.vertex(quad[0]),
            mesh.vertex(quad[1]),
            mesh.vertex(quad[2]),
            mesh.vertex(quad[3]),
        ] else {
            continue;
        };
        let base = vertices.len() as u32;
        for j in 0..=cells {
            let t = j as f32 / cells as f32;
            for i in 0..=cells {
                let s = i as f32 / cells as f32;
                let position = bilinear3(c0.position(), c1.position(), c2.position(), c3.position(), s, t);
                let normal = bilinear3(c0.normal(), c1.normal(), c2.normal(), c3.normal(), s, t);
                let tangent = bilinear3(c0.tangent(), c1.tangent(), c2.tangent(), c3.tangent(), s, t);
                let uv = bilinear2(c0.uv0(), c1.uv0(), c2.uv0(), c3.uv0(), s, t);
                vertices.push(Vertex3D::new(
                    position,
                    normal.try_normalized().unwrap_or(c0.normal()),
                    uv,
                    tangent.try_normalized().unwrap_or(c0.tangent()),
                ));
            }
        }
        for j in 0..cells as usize {
            for i in 0..cells as usize {
                let a = base + (j * edge + i) as u32;
                let b = a + 1;
                let c = a + edge as u32;
                let d = c + 1;
                // 与 `primitive::plane` 同一绕序：a（左下）→ b（右下）→ d（右上）→ c（左上）。
                indices.extend_from_slice(&[a, b, d, a, d, c]);
                quads.push([a, b, d, c]);
            }
        }
    }

    Mesh::from_triangles(vertices, indices).with_quads(quads)
}

fn bilinear3(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, s: f32, t: f32) -> Vec3 {
    let bottom = p0 * (1.0 - s) + p1 * s;
    let top = p3 * (1.0 - s) + p2 * s;
    bottom * (1.0 - t) + top * t
}

fn bilinear2(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, s: f32, t: f32) -> Vec2 {
    let w0 = (1.0 - s) * (1.0 - t);
    let w1 = s * (1.0 - t);
    let w2 = s * t;
    let w3 = (1.0 - s) * t;
    Vec2::new(
        p0.x * w0 + p1.x * w1 + p2.x * w2 + p3.x * w3,
        p0.y * w0 + p1.y * w1 + p2.y * w2 + p3.y * w3,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::primitive::plane;

    #[test]
    fn subdividing_a_plane_keeps_the_shape_and_winding() {
        let quad = plane(3.0, -0.5);
        assert_eq!(quad.triangle_count(), 2, "平面图元就是一块四边形");
        let fine = quad.subdivide(4);
        assert_eq!(fine.vertices().len(), 25);
        assert_eq!(fine.quad_count(), 16);
        assert_eq!(fine.triangle_count(), 32);
        for v in fine.vertices() {
            assert!((v.position().z + 0.5).abs() < 1e-6);
            assert!((v.normal() - Vec3::Z).length() < 1e-6);
            assert!((v.tangent() - Vec3::X).length() < 1e-6);
            assert!(v.position().x.abs() <= 3.0 + 1e-6 && v.position().y.abs() <= 3.0 + 1e-6);
        }
        // 包围盒不变：细分只加密，不挪点。
        let (a, b) = (quad.bounds(), fine.bounds());
        assert!((a.min - b.min).length() < 1e-5 && (a.max - b.max).length() < 1e-5);
        // 绕序不变：第一块仍然朝上。
        let t = fine.triangle(0).unwrap();
        assert!((t[1] - t[0]).cross(t[2] - t[0]).z > 0.0);
    }

    #[test]
    fn counts_are_the_only_source_of_face_numbers() {
        let quad = plane(1.0, 0.0);
        for cells in [1u32, 2, 3, 16] {
            let c = quad_grid_counts(quad.quad_count(), cells);
            let mesh = quad.subdivide(cells);
            assert_eq!(mesh.triangle_count(), c.triangles, "cells = {cells}");
            assert_eq!(mesh.quad_count(), c.quads, "cells = {cells}");
            if cells > 1 {
                assert_eq!(mesh.vertices().len(), c.vertices, "cells = {cells}");
            }
        }
    }

    #[test]
    fn one_cell_is_a_no_op_and_triangle_meshes_are_left_alone() {
        let quad = plane(2.0, 0.0);
        assert_eq!(quad.subdivide(1).triangle_count(), 2);
        assert_eq!(quad.subdivide(0).triangle_count(), 2);
        // 没有四边面信息的网格原样返回：不猜、不重排。
        let tris = Mesh::from_triangles(quad.vertices().to_vec(), quad.indices().to_vec());
        assert_eq!(tris.quad_count(), 0);
        assert_eq!(tris.subdivide(8).triangle_count(), tris.triangle_count());
    }
}
