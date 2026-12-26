//! 雕刻会话（`网格.md` §8）。
//!
//! 规则：一笔一记录（开笔前存 `base`，取消整笔回退）、只动点不动拓扑、
//! 空间索引开笔前建一次、对称按轴镜像。
//!
//! # 落笔求值口径（[`SculptSession::stroke`]）
//!
//! - 笔刷采样的位移幅度 `a = strength · delta.scale · radius`（米，正负由 `strength` 定）；
//! - 衰减 `f(t)`（`t = |p − 命中点| / radius ∈ [0, 1]`，超出 1 的顶点不动）：
//!   `Smooth` = `3w² − 2w³`（`w = 1 − t`）、`Linear` = `1 − t`、`Constant` = `1`、
//!   `Sharp` = `(1 − t)³`、`Sphere` = `√(1 − t²)`；
//! - 八类操作（`n` 为命中处法线、`c` 为命中点）：
//!   - `Draw`：`p += n · f·a`（沿命中法线推 / 压）；
//!   - `Inflate`：`p += nᵥ · f·a`（`nᵥ` 为顶点法线，`geom23_mesh::normal::vertex_normals` 现算）；
//!   - `Smooth`：`p = lerp(p, 一环邻点平均, clamp(f·strength·scale, 0, 1))`（邻接取半边结构）；
//!   - `Grab`：`p += delta.delta · f`（拖动向量，米）；
//!   - `Pinch`：`p += (c − p) · clamp(f·|strength|·scale, 0, 0.5)`；
//!   - `Flatten`：`p += n · ((c − p)·n) · clamp(f·|strength|·scale, 0, 1)`（压到过命中点、法线为 `n` 的平面）；
//!   - `Crease`：先沿法线压入 `0.5·|f·a|`，再向笔刷轴线（过 `c` 沿 `n`）收拢 `clamp(f·|strength|·scale, 0, 0.5)`；
//!   - `Twist`：绕轴线（过 `c` 沿 `n`）转 `delta.angle_deg · f` 度（右手定则）；
//! - 对称：`symmetry[i]` 为真的轴按「镜像命中点 + 镜像法线」再落一遍同样的笔（同一顶点一笔内只改一次）；
//! - 每次落笔结束 `revision + 1`，并按当前坐标重建空间索引（点动过，旧索引的快照已过期）。

use std::collections::HashSet;

use crate::adjacency::vertex_ring;
use crate::brush::{Falloff, SculptBrush, SculptKind};
use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::vec3::{dot, normalized, sub};
use crate::normal::{vertex_normals, NormalWeight};
use crate::spatial::SpatialIndex;
use crate::topology::HalfedgeMesh;

/// 一次笔刷落点（由拾取层给，`网格.md` §11 拾取不归本 crate）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceHit {
    /// 命中点，家族空间。
    pub point: [f64; 3],
    /// 命中处表面法线。
    pub normal: [f64; 3],
    /// 命中面编号。
    pub face: u32,
}

/// 一笔之内相邻两次采样的增量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeDelta {
    /// Grab 类笔刷的拖动向量。
    pub delta: [f64; 3],
    /// 压力 / 力度系数。
    pub scale: f64,
    /// Twist 类笔刷的旋转角，角度制。
    pub angle_deg: f64,
}

impl Default for StrokeDelta {
    fn default() -> Self {
        Self {
            delta: [0.0, 0.0, 0.0],
            scale: 1.0,
            angle_deg: 0.0,
        }
    }
}

/// 雕刻会话：基础网格 + 当前网格 + 空间索引 + 对称轴。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SculptSession {
    base: Mesh,
    current: Mesh,
    spatial: Option<SpatialIndex>,
    /// Smooth 类笔刷要用的半边邻接（拓扑在落笔里不变，建一次即可）。
    topology: Option<HalfedgeMesh>,
    symmetry: [bool; 3],
}

/// 衰减权重 `f(t)`，`t ∈ [0, 1]`。
fn falloff_weight(falloff: Falloff, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    match falloff {
        Falloff::Smooth => {
            let w = 1.0 - t;
            w * w * (3.0 - 2.0 * w)
        }
        Falloff::Linear => 1.0 - t,
        Falloff::Constant => 1.0,
        Falloff::Sharp => {
            let w = 1.0 - t;
            w * w * w
        }
        Falloff::Sphere => (1.0 - t * t).max(0.0).sqrt(),
    }
}

/// 绕「过 `origin`、方向 `axis`（单位）」的轴按右手定则转 `angle` 弧度。
fn rotate_around_axis(p: [f64; 3], origin: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let v = sub(p, origin);
    let (sin, cos) = angle.sin_cos();
    let k = dot(axis, v) * (1.0 - cos);
    let cross = [
        axis[1] * v[2] - axis[2] * v[1],
        axis[2] * v[0] - axis[0] * v[2],
        axis[0] * v[1] - axis[1] * v[0],
    ];
    [
        origin[0] + v[0] * cos + cross[0] * sin + axis[0] * k,
        origin[1] + v[1] * cos + cross[1] * sin + axis[1] * k,
        origin[2] + v[2] * cos + cross[2] * sin + axis[2] * k,
    ]
}

impl SculptSession {
    /// 开一个会话：记下基础网格，当前网格从它复制；空间索引在第一次落笔前建。
    #[must_use]
    pub fn new(mesh: Mesh) -> Self {
        Self {
            current: mesh.clone(),
            base: mesh,
            spatial: None,
            topology: None,
            symmetry: [false; 3],
        }
    }

    /// 开笔时的网格（整笔回退的依据，也用于多分辨率回低级别改大形）。
    #[must_use]
    pub fn base(&self) -> &Mesh {
        &self.base
    }

    /// 当前（正在被雕刻的）网格。
    #[must_use]
    pub fn current(&self) -> &Mesh {
        &self.current
    }

    /// 已建的顶点空间索引；`stroke` 之前为 `None`。
    #[must_use]
    pub fn spatial(&self) -> Option<&SpatialIndex> {
        self.spatial.as_ref()
    }

    /// 对称轴（X / Y / Z），`true` 表示该轴镜像雕刻。
    #[must_use]
    pub fn symmetry(&self) -> [bool; 3] {
        self.symmetry
    }

    /// 设置对称轴。
    pub fn set_symmetry(&mut self, axes: [bool; 3]) {
        self.symmetry = axes;
    }

    /// 一笔中的一次采样：只改笔刷范围内的顶点，不改拓扑。
    ///
    /// 笔刷参数不可用（半径非正 / 非有限）报 `InvalidParam`；命中点 / 法线 / 增量含非有限数报 `NotFinite`。
    /// 空网格不落笔、直接返回 `Ok(())`。
    pub fn stroke(
        &mut self,
        brush: &SculptBrush,
        hit: &SurfaceHit,
        delta: &StrokeDelta,
    ) -> Result<()> {
        if !brush.is_valid() {
            return Err(MeshError::InvalidParam(
                "sculpt：笔刷参数不可用（radius 须为有限正数、strength 须有限）",
            ));
        }
        if hit
            .point
            .iter()
            .chain(hit.normal.iter())
            .any(|v| !v.is_finite())
        {
            return Err(MeshError::NotFinite {
                context: "sculpt::stroke：hit",
            });
        }
        if !delta.scale.is_finite()
            || !delta.angle_deg.is_finite()
            || delta.delta.iter().any(|v| !v.is_finite())
        {
            return Err(MeshError::NotFinite {
                context: "sculpt::stroke：delta",
            });
        }
        if self.current.points.is_empty() {
            return Ok(());
        }
        let radius = brush.radius;
        // 空间索引：格子取笔刷半径（球只跨 3×3×3 个格），每笔按最新坐标重建。
        self.spatial = Some(SpatialIndex::build(&self.current, radius)?);
        if brush.kind == SculptKind::Smooth && self.topology.is_none() {
            self.topology = Some(HalfedgeMesh::build(&self.current)?);
        }
        let normals: Vec<[f64; 3]> = if brush.kind == SculptKind::Inflate {
            vertex_normals(&self.current, NormalWeight::Area)?
        } else {
            Vec::new()
        };

        let hit_normal = normalized(hit.normal).unwrap_or([0.0, 1.0, 0.0]);
        // 命中样本（原始 + 各对称镜像）。
        let mut samples: Vec<([f64; 3], [f64; 3])> = vec![(hit.point, hit_normal)];
        for mask in 1u8..8 {
            if (0..3).any(|axis| (mask >> axis) & 1 == 1 && !self.symmetry[axis]) {
                continue;
            }
            let mut point = hit.point;
            let mut normal = hit_normal;
            for axis in 0..3 {
                if (mask >> axis) & 1 == 1 {
                    point[axis] = -point[axis];
                    normal[axis] = -normal[axis];
                }
            }
            samples.push((point, normal));
        }

        let amplitude = brush.strength * delta.scale * radius;
        let mut updates: Vec<(u32, [f64; 3])> = Vec::new();
        let mut touched: HashSet<u32> = HashSet::new();
        let mut candidates: Vec<u32> = Vec::new();
        for (center, normal) in &samples {
            let Some(spatial) = self.spatial.as_ref() else {
                continue;
            };
            spatial.query_sphere(*center, radius, &mut candidates);
            for &vertex in &candidates {
                if !touched.insert(vertex) {
                    continue;
                }
                let p = self.current.points[vertex as usize];
                let distance = dot(sub(p, *center), sub(p, *center)).sqrt();
                if distance > radius {
                    continue;
                }
                let weight = falloff_weight(brush.falloff, distance / radius);
                if weight <= 0.0 {
                    continue;
                }
                let strength = brush.strength;
                let scaled = delta.scale;
                let moved = match brush.kind {
                    SculptKind::Draw => {
                        let d = weight * amplitude;
                        [
                            p[0] + normal[0] * d,
                            p[1] + normal[1] * d,
                            p[2] + normal[2] * d,
                        ]
                    }
                    SculptKind::Inflate => {
                        let vertex_normal = normals
                            .get(vertex as usize)
                            .copied()
                            .and_then(normalized)
                            .unwrap_or(*normal);
                        let d = weight * amplitude;
                        [
                            p[0] + vertex_normal[0] * d,
                            p[1] + vertex_normal[1] * d,
                            p[2] + vertex_normal[2] * d,
                        ]
                    }
                    SculptKind::Smooth => {
                        let average = match self.topology.as_ref() {
                            Some(topology) => {
                                let ring = vertex_ring(topology, vertex)?;
                                if ring.is_empty() {
                                    p
                                } else {
                                    let mut sum = [0.0; 3];
                                    for &neighbor in &ring {
                                        let q = self.current.points[neighbor as usize];
                                        sum[0] += q[0];
                                        sum[1] += q[1];
                                        sum[2] += q[2];
                                    }
                                    let n = ring.len() as f64;
                                    [sum[0] / n, sum[1] / n, sum[2] / n]
                                }
                            }
                            None => p,
                        };
                        let k = (weight * strength * scaled).clamp(0.0, 1.0);
                        [
                            p[0] + (average[0] - p[0]) * k,
                            p[1] + (average[1] - p[1]) * k,
                            p[2] + (average[2] - p[2]) * k,
                        ]
                    }
                    SculptKind::Grab => [
                        p[0] + delta.delta[0] * weight,
                        p[1] + delta.delta[1] * weight,
                        p[2] + delta.delta[2] * weight,
                    ],
                    SculptKind::Pinch => {
                        let k = (weight * strength.abs() * scaled).clamp(0.0, 0.5);
                        [
                            p[0] + (center[0] - p[0]) * k,
                            p[1] + (center[1] - p[1]) * k,
                            p[2] + (center[2] - p[2]) * k,
                        ]
                    }
                    SculptKind::Flatten => {
                        let k = (weight * strength.abs() * scaled).clamp(0.0, 1.0);
                        let side = dot(sub(*center, p), *normal);
                        [
                            p[0] + normal[0] * side * k,
                            p[1] + normal[1] * side * k,
                            p[2] + normal[2] * side * k,
                        ]
                    }
                    SculptKind::Crease => {
                        let k = (weight * strength.abs() * scaled).clamp(0.0, 0.5);
                        let along = dot(sub(p, *center), *normal);
                        let axis_point = [
                            center[0] + normal[0] * along,
                            center[1] + normal[1] * along,
                            center[2] + normal[2] * along,
                        ];
                        let push = -0.5 * (weight * amplitude).abs();
                        [
                            p[0] + (axis_point[0] - p[0]) * k + normal[0] * push,
                            p[1] + (axis_point[1] - p[1]) * k + normal[1] * push,
                            p[2] + (axis_point[2] - p[2]) * k + normal[2] * push,
                        ]
                    }
                    SculptKind::Twist => {
                        let angle = delta.angle_deg.to_radians() * weight;
                        rotate_around_axis(p, *center, *normal, angle)
                    }
                };
                updates.push((vertex, moved));
            }
        }
        for (vertex, point) in updates {
            self.current.points[vertex as usize] = point;
        }
        self.current.touch();
        // 点动过：按最新坐标刷新索引快照。
        self.spatial = Some(SpatialIndex::build(&self.current, radius)?);
        Ok(())
    }

    /// 结束这一笔，交出结果网格。
    #[must_use]
    pub fn finish_stroke(&self) -> Mesh {
        self.current.clone()
    }

    /// 取消这一整笔：当前网格回到开笔时的基础网格。
    pub fn cancel_stroke(&mut self) {
        self.current = self.base.clone();
        self.spatial = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 单个四边面（XZ 平面，面法线朝 −Y）。
    fn quad() -> Mesh {
        Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            face_vertex_counts: vec![4],
            face_vertex_indices: vec![0, 1, 2, 3],
            ..Mesh::new()
        }
    }

    #[test]
    fn new_session_copies_the_mesh_into_current() {
        let mesh = Mesh {
            points: vec![[0.0, 0.0, 0.0]],
            ..Mesh::new()
        };
        let session = SculptSession::new(mesh.clone());
        assert_eq!(session.base(), &mesh);
        assert_eq!(session.current(), &mesh);
        assert!(session.spatial().is_none());
        assert_eq!(session.symmetry(), [false; 3]);
    }

    #[test]
    fn draw_moves_vertices_inside_the_radius_along_the_hit_normal() {
        let mut session = SculptSession::new(quad());
        let brush = SculptBrush {
            radius: 2.0,   // 覆盖四个角点（最远 0.707）
            strength: 1.0, // a = 1.0 * 1.0 * 2.0 = 2 米
            falloff: Falloff::Constant,
            kind: SculptKind::Draw,
        };
        let hit = SurfaceHit {
            point: [0.5, 0.0, 0.5],
            normal: [0.0, -1.0, 0.0],
            face: 0,
        };
        session
            .stroke(&brush, &hit, &StrokeDelta::default())
            .unwrap();
        // Constant 衰减 → 四个角点都沿法线移动 2 米（y 变成 −2）。
        for p in &session.current().points {
            assert!((p[1] + 2.0).abs() < 1e-12, "p = {p:?}");
        }
        // 只动点，不动拓扑。
        assert_eq!(session.current().face_count(), 1);
        assert_eq!(session.current().face_vertex_indices, vec![0, 1, 2, 3]);
        assert!(session.spatial().is_some(), "落笔后空间索引已建");
        assert!(session.current().revision > 0);
    }

    #[test]
    fn falloff_makes_nearer_vertices_move_more() {
        let mut session = SculptSession::new(quad());
        let brush = SculptBrush {
            radius: 1.0,
            strength: 1.0,
            falloff: Falloff::Linear,
            kind: SculptKind::Draw,
        };
        // 命中点放在角点 0 上：角点 0 权重 1，角点 2 距离 1.4141 > 1 不动。
        let hit = SurfaceHit {
            point: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            face: 0,
        };
        session
            .stroke(&brush, &hit, &StrokeDelta::default())
            .unwrap();
        let points = &session.current().points;
        // 角点 0：dist 0 → f = 1 → 位移 = strength·scale·radius = 1。
        assert!((points[0][1] - 1.0).abs() < 1e-12);
        // 角点 1 / 3：dist 1 → f = 0 → 不动。
        assert!(points[1][1].abs() < 1e-12);
        assert!(points[3][1].abs() < 1e-12);
        // 角点 2：dist √2 > 1 → 不动。
        assert!(points[2][1].abs() < 1e-12);
    }

    #[test]
    fn symmetry_mirrors_the_stroke_across_enabled_axes() {
        // 两个孤立顶点关于 x = 0 对称。
        let mesh = Mesh {
            points: vec![[0.5, 0.0, 0.0], [-0.5, 0.0, 0.0]],
            ..Mesh::new()
        };
        let brush = SculptBrush {
            radius: 0.6,
            strength: 1.0,
            falloff: Falloff::Constant,
            kind: SculptKind::Draw,
        };
        let hit = SurfaceHit {
            point: [0.5, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            face: 0,
        };
        // 不开对称：只有 +x 那个点动。
        let mut plain = SculptSession::new(mesh.clone());
        plain.stroke(&brush, &hit, &StrokeDelta::default()).unwrap();
        assert!(plain.current().points[0][1] > 0.0);
        assert!(plain.current().points[1][1].abs() < 1e-12);

        // 开 X 对称：两个点一起动。
        let mut mirrored = SculptSession::new(mesh);
        mirrored.set_symmetry([true, false, false]);
        mirrored
            .stroke(&brush, &hit, &StrokeDelta::default())
            .unwrap();
        assert!(mirrored.current().points[0][1] > 0.0);
        assert!(mirrored.current().points[1][1] > 0.0);
    }

    #[test]
    fn grab_pinch_flatten_and_twist_follow_their_formulas() {
        // Grab：单点、Constant 衰减 → 正好移动 delta.delta。
        let single = |p: [f64; 3]| Mesh {
            points: vec![p],
            ..Mesh::new()
        };
        let brush = |kind: SculptKind| SculptBrush {
            radius: 1.0,
            strength: 1.0,
            falloff: Falloff::Constant,
            kind,
        };
        let origin_hit = SurfaceHit {
            point: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            face: 0,
        };
        let mut session = SculptSession::new(single([0.0, 0.0, 0.0]));
        session
            .stroke(
                &brush(SculptKind::Grab),
                &origin_hit,
                &StrokeDelta {
                    delta: [1.0, 2.0, 3.0],
                    scale: 1.0,
                    angle_deg: 0.0,
                },
            )
            .unwrap();
        assert_eq!(session.current().points[0], [1.0, 2.0, 3.0]);

        // Pinch：点 (1,0,0) → 向原点收拢 k = 0.5（上限 0.5）→ (0.5, 0, 0)。
        let mut session = SculptSession::new(single([1.0, 0.0, 0.0]));
        session
            .stroke(
                &brush(SculptKind::Pinch),
                &origin_hit,
                &StrokeDelta::default(),
            )
            .unwrap();
        assert!((session.current().points[0][0] - 0.5).abs() < 1e-12);

        // Flatten：点 (0.5, 0.5, 0) 在半径 1 内、沿法线高出平面 0.5 米 → 压回过原点、法线为 +Y 的平面 y = 0。
        let mut session = SculptSession::new(single([0.5, 0.5, 0.0]));
        session
            .stroke(
                &brush(SculptKind::Flatten),
                &origin_hit,
                &StrokeDelta::default(),
            )
            .unwrap();
        assert!(session.current().points[0][1].abs() < 1e-12);
        assert!(
            (session.current().points[0][0] - 0.5).abs() < 1e-12,
            "法线方向以外的分量不动"
        );

        // Twist：绕 +Y 转 90° → (1,0,0) → (0,0,-1)。
        let mut session = SculptSession::new(single([1.0, 0.0, 0.0]));
        session
            .stroke(
                &brush(SculptKind::Twist),
                &origin_hit,
                &StrokeDelta {
                    delta: [0.0; 3],
                    scale: 1.0,
                    angle_deg: 90.0,
                },
            )
            .unwrap();
        let p = session.current().points[0];
        assert!(p[0].abs() < 1e-12, "p = {p:?}");
        assert!(p[1].abs() < 1e-12);
        assert!((p[2] + 1.0).abs() < 1e-12, "p = {p:?}");
    }

    #[test]
    fn smooth_and_inflate_use_topology_and_normals() {
        // 四个角点在 z = 0 平面上，中心点（顶点 4）高出到 z = 1；
        // Smooth 应把中心点拉回它四个邻点的平均位置（z → 0）。
        let mesh = Mesh {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.5, 0.5, 1.0],
            ],
            face_vertex_counts: vec![3, 3, 3, 3],
            face_vertex_indices: vec![0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4],
            ..Mesh::new()
        };
        let mut session = SculptSession::new(mesh);
        let brush = SculptBrush {
            radius: 0.6,
            strength: 1.0,
            falloff: Falloff::Constant,
            kind: SculptKind::Smooth,
        };
        let hit = SurfaceHit {
            point: [0.5, 0.5, 1.0],
            normal: [0.0, 0.0, 1.0],
            face: 0,
        };
        session
            .stroke(&brush, &hit, &StrokeDelta::default())
            .unwrap();
        // 只有顶点 4 在半径内（四个角点离中心 1.22 > 0.6）：k = 1 → 正好落到平均位置 z = 0。
        assert!(session.current().points[4][2].abs() < 1e-12);
        for corner in &session.current().points[..4] {
            assert!(corner[2].abs() < 1e-12, "角点不该动");
        }

        // Inflate：顶点法线朝上（面绕序按右手），沿顶点法线推。
        let mut session = SculptSession::new(Mesh {
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            face_vertex_counts: vec![3],
            face_vertex_indices: vec![0, 1, 2],
            ..Mesh::new()
        });
        let brush = SculptBrush {
            radius: 5.0,
            strength: 0.5,
            falloff: Falloff::Constant,
            kind: SculptKind::Inflate,
        };
        let hit = SurfaceHit {
            point: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            face: 0,
        };
        session
            .stroke(&brush, &hit, &StrokeDelta::default())
            .unwrap();
        // a = 0.5 · 1.0 · 5.0 = 2.5，沿 +Z。
        for p in &session.current().points {
            assert!((p[2] - 2.5).abs() < 1e-12, "p = {p:?}");
        }
    }

    #[test]
    fn invalid_brush_is_refused_and_empty_mesh_is_a_no_op() {
        let mut session = SculptSession::new(quad());
        let bad = SculptBrush {
            radius: 0.0,
            ..SculptBrush::default()
        };
        let hit = SurfaceHit {
            point: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            face: 0,
        };
        assert!(matches!(
            session.stroke(&bad, &hit, &StrokeDelta::default()),
            Err(MeshError::InvalidParam(_))
        ));
        let mut empty = SculptSession::new(Mesh::new());
        assert_eq!(
            empty.stroke(&SculptBrush::default(), &hit, &StrokeDelta::default()),
            Ok(())
        );
    }

    #[test]
    fn cancel_restores_the_base_mesh() {
        let mesh = Mesh {
            points: vec![[1.0, 2.0, 3.0]],
            ..Mesh::new()
        };
        let mut session = SculptSession::new(mesh.clone());
        session.current.points[0] = [9.0, 9.0, 9.0];
        session.cancel_stroke();
        assert_eq!(session.current(), &mesh);
        assert!(session.spatial().is_none());

        session.set_symmetry([true, false, true]);
        assert_eq!(session.symmetry(), [true, false, true]);
    }
}
