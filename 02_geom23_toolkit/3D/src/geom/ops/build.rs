// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**造网格的小工具**——操作层要往外吐面（侧壁、盖、倒角窄条），统一从这里拼，
//!   不各写一套「算法线 + 定绕序 + 填 uv」。
//! 参数和返回：`MeshBuilder::{new, triangle, quad, polygon, finish}`；返回 `Mesh`。
//! 一般用法：操作里把算好的位置丢进来，`outward` 给「这一面应该朝哪边」，绕序自动定。
//! 用在案例：暂无（`extrude` / `bevel` 内部用）
//! 公式：面法线 = normalize((p1−p0) × (p2−p0))；若与 `outward` 反向则交换两个角
//! 符号：p 位置；outward 期望朝外方向（不要求单位长，零向量当「不检查」）
//! 核心思想：**绕序不该由每个操作自己记**。挤出侧壁、倒角窄条、多边形补片的正反面判断
//!   都是同一道题：给定「这块面应该朝外朝哪」，把三角形的绕序摆对。摆错一次就是一个
//!   黑洞（软光栅背面剔除会直接把它剔掉），所以这件事集中在一处、被单测钉住。
//!
//! ## UV 与切线
//!
//! 操作层产出的面**不保 UV 语义**（一个被挤出的侧壁，原 UV 无从对应）。这里按主轴做
//! 平面投影（单位 1 米 = 1 个 UV），法线为主轴的轴对齐面投影最稳；切线取投影平面内
//! 与法线垂直的方向。要精确保 UV 的场合，用不经过 `ops` 的图元 + `subdivide`。

use geom23_core::math::{Vec2, Vec3};

use crate::geom::mesh::Mesh;
use crate::geom::vertex::Vertex3D;

/// 逐面拼网格：每个三角形/四边面自带顶点（硬边），交给 `Mesh` 后按三角形渲染。
#[derive(Clone, Debug, Default)]
pub struct MeshBuilder {
    vertices: Vec<Vertex3D>,
    indices: Vec<u32>,
    quads: Vec<[u32; 4]>,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// 三角形；法线与绕序由 `outward` 决定（零向量 = 保留传入顺序）。
    pub fn triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, outward: Vec3) {
        let normal = (b - a).cross(c - a).normalized_or_zero();
        let (b, c) = if normal.dot(outward) < 0.0 && outward.length_squared() > 0.0 {
            (c, b)
        } else {
            (b, c)
        };
        let normal = (b - a).cross(c - a).normalized_or_zero();
        self.push_face(&[a, b, c], normal);
    }

    /// 四边面（按 `a→b→c→d` 一圈）；绕序同 [`Self::triangle`]。
    pub fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, outward: Vec3) {
        let normal = (b - a).cross(c - a).normalized_or_zero();
        let (b, d) = if normal.dot(outward) < 0.0 && outward.length_squared() > 0.0 {
            (d, b)
        } else {
            (b, d)
        };
        let start = self.vertices.len() as u32;
        let normal = (b - a).cross(c - a).normalized_or_zero();
        let (u, w) = basis(normal);
        for p in [a, b, c, d] {
            self.vertices
                .push(Vertex3D::new(p, normal, planar_uv(p, u, w), u));
        }
        self.indices
            .extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
        self.quads.push([start, start + 1, start + 2, start + 3]);
    }

    /// 任意凸多边形：以重心为轴做扇形三角化，绕序由 `outward` 决定。
    ///
    /// 少于 3 个点、或全部共线（面积为零）时**什么都不吐**：退化面进了网格只会污染
    /// 面数与剔除，不如不放。
    pub fn polygon(&mut self, points: &[Vec3], outward: Vec3) {
        if points.len() < 3 {
            return;
        }
        let centroid = points.iter().fold(Vec3::ZERO, |acc, p| acc + *p) / points.len() as f32;
        let normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalized_or_zero();
        let (u, w) = basis(normal);
        // 以重心为中心按角度排序，扇形的边才不交叉。
        let mut order: Vec<usize> = (0..points.len()).collect();
        order.sort_by(|&i, &j| {
            let key = |k: usize| {
                let d = points[k] - centroid;
                d.dot(w).atan2(d.dot(u))
            };
            key(i).partial_cmp(&key(j)).unwrap_or(core::cmp::Ordering::Equal)
        });
        for i in 1..order.len() - 1 {
            let (a, b, c) = (points[order[0]], points[order[i]], points[order[i + 1]]);
            if (b - a).cross(c - a).length() < 1e-12 {
                continue;
            }
            self.triangle(a, b, c, outward);
        }
    }

    /// 把一整块已有面（三角形或四边面）按「平移后」的形式放进来，绕序保持。
    pub fn face_translated(&mut self, points: &[Vec3], offset: Vec3) {
        match points.len() {
            3 => self.push_face(
                &[points[0] + offset, points[1] + offset, points[2] + offset],
                (points[1] - points[0])
                    .cross(points[2] - points[0])
                    .normalized_or_zero(),
            ),
            4 => {
                let normal = (points[1] - points[0])
                    .cross(points[2] - points[0])
                    .normalized_or_zero();
                let start = self.vertices.len() as u32;
                let (u, w) = basis(normal);
                for p in points.iter().map(|p| *p + offset) {
                    self.vertices
                        .push(Vertex3D::new(p, normal, planar_uv(p, u, w), u));
                }
                self.indices.extend_from_slice(&[
                    start,
                    start + 1,
                    start + 2,
                    start,
                    start + 2,
                    start + 3,
                ]);
                self.quads.push([start, start + 1, start + 2, start + 3]);
            }
            _ => self.polygon(
                &points.iter().map(|p| *p + offset).collect::<Vec<_>>(),
                Vec3::ZERO,
            ),
        }
    }

    /// 原样放一块面（不平移），绕序保持；用于「没被选中的面照抄」。
    pub fn face(&mut self, points: &[Vec3]) {
        self.face_translated(points, Vec3::ZERO);
    }

    fn push_face(&mut self, points: &[Vec3], normal: Vec3) {
        if normal.length_squared() < 1e-12 {
            return;
        }
        let (u, w) = basis(normal);
        let start = self.vertices.len() as u32;
        for p in points {
            self.vertices
                .push(Vertex3D::new(*p, normal, planar_uv(*p, u, w), u));
        }
        if points.len() == 3 {
            self.indices
                .extend_from_slice(&[start, start + 1, start + 2]);
        } else {
            for i in 1..points.len() - 1 {
                self.indices
                    .extend_from_slice(&[start, start + i as u32, start + i as u32 + 1]);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// 收尾成 `Mesh`（四边面记录一并带上，面数口径才对得上）。
    pub fn finish(self) -> Mesh {
        Mesh::from_triangles(self.vertices, self.indices).with_quads(self.quads)
    }
}

/// 与 `normal` 垂直的一组正交基（`u` 优先贴近世界轴，避免退化）。
fn basis(normal: Vec3) -> (Vec3, Vec3) {
    let n = if normal.length_squared() > 1e-12 {
        normal.normalized()
    } else {
        Vec3::Z
    };
    let helper = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let u = helper.cross(n).normalized_or_zero();
    let w = n.cross(u);
    (u, w)
}

/// 平面 UV：位置在 `u`/`w` 两张方向上的投影（1 米 = 1）。
fn planar_uv(p: Vec3, u: Vec3, w: Vec3) -> Vec2 {
    Vec2::new(p.dot(u), p.dot(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winding_follows_outward_hint() {
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(1.0, 0.0, 0.0);
        let c = Vec3::new(0.0, 1.0, 0.0);
        // 传 CCW，`outward` 给 −Z → 必须被翻成 CW，法线朝 −Z。
        let mut out = MeshBuilder::new();
        out.triangle(a, b, c, Vec3::new(0.0, 0.0, -1.0));
        let mesh = out.finish();
        assert!((mesh.vertices()[0].normal() - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-6);
        let t = mesh.triangle(0).unwrap();
        assert!((t[1] - t[0]).cross(t[2] - t[0]).z < 0.0, "绕序必须跟着翻");
        // 给 +Z 则原样。
        let mut out = MeshBuilder::new();
        out.triangle(a, b, c, Vec3::Z);
        assert!((out.finish().vertices()[0].normal() - Vec3::Z).length() < 1e-6);
    }

    #[test]
    fn polygon_orders_points_and_keeps_area() {
        // 乱序给四边形的四个角，扇三角化后面积必须还是 1。
        let pts = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let mut out = MeshBuilder::new();
        out.polygon(&pts, Vec3::Z);
        let mesh = out.finish();
        let area: f32 = (0..mesh.triangle_count())
            .map(|i| {
                let t = mesh.triangle(i).unwrap();
                (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5
            })
            .sum();
        assert!((area - 1.0).abs() < 1e-5, "面积 {area}");
        for v in mesh.vertices() {
            assert!((v.normal() - Vec3::Z).length() < 1e-6);
        }
    }

    #[test]
    fn degenerate_faces_are_dropped() {
        let mut out = MeshBuilder::new();
        let p = Vec3::new(1.0, 2.0, 3.0);
        out.triangle(p, p, p, Vec3::Z);
        out.polygon(&[p, p * 2.0, p * 3.0], Vec3::Z);
        assert!(out.is_empty());
        assert!(out.finish().is_empty());
    }

    #[test]
    fn quad_records_survive_finish() {
        let mut out = MeshBuilder::new();
        out.quad(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::Z,
        );
        let mesh = out.finish();
        assert_eq!(mesh.quad_count(), 1);
        assert_eq!(mesh.face_count(), 1, "一块四边面 = 1 个面");
        assert_eq!(mesh.triangle_count(), 2);
    }
}
