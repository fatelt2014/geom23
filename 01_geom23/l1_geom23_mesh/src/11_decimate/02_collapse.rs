//! 减面（`网格.md` §4 `decimate`）：按二次误差做边塌缩，逼近目标面数。
//!
//! 实现口径（Garland-Heckbert 的贪心边塌缩，落到 V3 契约 `Mesh` 的扁平数组上）：
//! 1. 每个面的平面方程给出二次型，按面内顶点累加到顶点；
//! 2. 每条边的代价 = 两端二次型之和在「较优端点 / 中点」上的误差最小者；
//! 3. 取代价最小的边塌缩（`b` 并入 `a`），会破坏流形或让面数不降的塌缩直接跳过试下一条；
//! 4. 每步重算二次型与边代价（正确优先，未上优先队列；大网格换成优先队列是后续优化点）。
//!
//! 塌缩后的输出只保留拓扑与位置（法线 / UV / 切线 / primvar 置空，不留与新区号错位的悬空数据）。
//! `ratio` 非法（非有限或不在 0..=1）返回 `InvalidParam`；面数已不大于目标时原样返回副本。

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::error::{MeshError, Result};
use crate::mesh::Mesh;
use crate::quadric::Quadric;

/// 减面参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecimateOptions {
    /// 目标面数占比，0..1（0.5 表示减到一半）。
    pub ratio: f64,
    /// 是否保持边界形状（边界点不塌缩）。
    pub preserve_boundary: bool,
}

impl Default for DecimateOptions {
    fn default() -> Self {
        Self {
            ratio: 0.5,
            preserve_boundary: true,
        }
    }
}

impl DecimateOptions {
    /// 参数是否可用（占比在 0..=1 内且有限）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.ratio.is_finite() && (0.0..=1.0).contains(&self.ratio)
    }
}

/// 减面，返回新网格（不改入参）。
pub fn decimate(mesh: &Mesh, options: &DecimateOptions) -> Result<Mesh> {
    if !options.is_valid() {
        return Err(MeshError::InvalidParam(
            "decimate：ratio 需为 0..=1 内的有限数",
        ));
    }
    let start_faces = mesh.face_count();
    let target = ((start_faces as f64) * options.ratio).round() as usize;
    if start_faces == 0 || target >= start_faces {
        return Ok(mesh.clone());
    }
    let mut soup = Soup::from_mesh(mesh)?;
    // 每次成功塌缩至少少一个顶点，所以步数上界取起始顶点数即可保证终止。
    let max_steps = soup.points.len();
    for _ in 0..max_steps {
        if soup.faces.len() <= target || soup.points.len() <= 3 {
            break;
        }
        let Some(next) = soup.collapse_once(options)? else {
            break;
        };
        soup = next;
    }
    Ok(soup.into_mesh(mesh.orientation))
}

/// 轻量多边形汤：减面过程中只动顶点坐标与面环，属性不跟着带（避免错位）。
struct Soup {
    points: Vec<[f64; 3]>,
    faces: Vec<Vec<u32>>,
}

impl Soup {
    fn from_mesh(mesh: &Mesh) -> Result<Self> {
        let mut faces = Vec::with_capacity(mesh.face_count());
        for face in 0..mesh.face_count() as u32 {
            let corners = mesh
                .face(face)
                .map_err(|_| MeshError::InvalidParam("decimate：面号越界"))?;
            if corners.len() < 3 {
                return Err(MeshError::DegenerateFace { face });
            }
            faces.push(corners.to_vec());
        }
        Ok(Self {
            points: mesh.points.clone(),
            faces,
        })
    }

    fn into_mesh(self, orientation: crate::mesh::Orientation) -> Mesh {
        let mut mesh = Mesh {
            points: self.points,
            orientation,
            ..Mesh::new()
        };
        for face in self.faces {
            mesh.face_vertex_counts.push(face.len() as u32);
            mesh.face_vertex_indices.extend_from_slice(&face);
        }
        mesh
    }

    /// 无向边 → 挂着的面数；同时返回边界点集合（挂在只出现一次的边上的顶点）。
    fn edge_incidence(&self) -> HashMap<(u32, u32), usize> {
        let mut counts: HashMap<(u32, u32), usize> = HashMap::new();
        for face in &self.faces {
            for slot in 0..face.len() {
                let a = face[slot];
                let b = face[(slot + 1) % face.len()];
                if a == b {
                    continue;
                }
                let key = if a < b { (a, b) } else { (b, a) };
                *counts.entry(key).or_insert(0) += 1;
            }
        }
        counts
    }

    /// 每个顶点的二次型：面平面二次型按面内顶点累加。
    fn vertex_quadrics(&self) -> Vec<Quadric> {
        let mut quadrics = vec![Quadric::zero(); self.points.len()];
        for face in &self.faces {
            let Some(unit) = newell_unit_normal(&self.points, face) else {
                continue;
            };
            let p0 = self.points[face[0] as usize];
            let offset = -(unit[0] * p0[0] + unit[1] * p0[1] + unit[2] * p0[2]);
            let Ok(plane) = Quadric::from_plane(unit, offset) else {
                continue;
            };
            for &vertex in face {
                if let Some(slot) = quadrics.get_mut(vertex as usize) {
                    slot.add(&plane);
                }
            }
        }
        quadrics
    }

    /// 做一次代价最小的合法塌缩；没有任何合法塌缩时返回 `None`。
    fn collapse_once(&self, options: &DecimateOptions) -> Result<Option<Self>> {
        let incidence = self.edge_incidence();
        let quadrics = self.vertex_quadrics();
        let mut boundary = HashSet::new();
        if options.preserve_boundary {
            for (&(a, b), &count) in &incidence {
                if count == 1 {
                    boundary.insert(a);
                    boundary.insert(b);
                }
            }
        }

        // 候选边：(代价, 保留点, 并入点, 新位置)。
        let mut candidates: Vec<(f64, u32, u32, [f64; 3])> = Vec::with_capacity(incidence.len());
        for &(a, b) in incidence.keys() {
            if options.preserve_boundary && (boundary.contains(&a) || boundary.contains(&b)) {
                continue;
            }
            let Some(qa) = quadrics.get(a as usize) else {
                continue;
            };
            let Some(qb) = quadrics.get(b as usize) else {
                continue;
            };
            let pa = self.points[a as usize];
            let pb = self.points[b as usize];
            let midpoint = [
                (pa[0] + pb[0]) / 2.0,
                (pa[1] + pb[1]) / 2.0,
                (pa[2] + pb[2]) / 2.0,
            ];
            let mut total = *qa;
            total.add(qb);
            let mut best: Option<(f64, [f64; 3])> = None;
            for candidate in [pa, pb, midpoint] {
                let Ok(error) = total.error(candidate) else {
                    continue;
                };
                if !error.is_finite() {
                    continue;
                }
                if best.is_none_or(|(cost, _)| error < cost) {
                    best = Some((error, candidate));
                }
            }
            if let Some((cost, point)) = best {
                candidates.push((cost, a, b, point));
            }
        }
        candidates.sort_by(|lhs, rhs| lhs.0.partial_cmp(&rhs.0).unwrap_or(Ordering::Equal));

        for (_, keep, drop, point) in candidates {
            if let Some(next) = self.try_collapse(keep, drop, point) {
                return Ok(Some(next));
            }
        }
        Ok(None)
    }

    /// 试塌缩 `drop → keep`（`keep` 移到 `point`）；破坏流形或面数不降时返回 `None`。
    fn try_collapse(&self, keep: u32, drop: u32, point: [f64; 3]) -> Option<Self> {
        let mut points = self.points.clone();
        *points.get_mut(keep as usize)? = point;

        let mut faces: Vec<Vec<u32>> = Vec::with_capacity(self.faces.len());
        for face in &self.faces {
            let mut remapped: Vec<u32> = Vec::with_capacity(face.len());
            for &vertex in face {
                let target = if vertex == drop { keep } else { vertex };
                if remapped.last() != Some(&target) {
                    remapped.push(target);
                }
            }
            // 环尾与环首重合（塌缩发生在首尾之间）也要去掉。
            while remapped.len() >= 2 && remapped.first() == remapped.last() {
                remapped.pop();
            }
            if remapped.len() < 3 {
                continue;
            }
            // 环内出现重复顶点（蝴蝶结 / 退化）→ 这次塌缩不合法。
            let mut unique = remapped.clone();
            unique.sort_unstable();
            unique.dedup();
            if unique.len() != remapped.len() {
                return None;
            }
            faces.push(remapped);
        }
        if faces.len() > self.faces.len() {
            return None;
        }

        // 流形体检：同向边不重复、无向边不超过两个面。
        let mut directed: HashSet<(u32, u32)> = HashSet::new();
        let mut undirected: HashMap<(u32, u32), usize> = HashMap::new();
        for face in &faces {
            for slot in 0..face.len() {
                let a = face[slot];
                let b = face[(slot + 1) % face.len()];
                if a == b || !directed.insert((a, b)) {
                    return None;
                }
                let key = if a < b { (a, b) } else { (b, a) };
                let count = undirected.entry(key).or_insert(0);
                *count += 1;
                if *count > 2 {
                    return None;
                }
            }
        }

        // 去掉被并入的顶点并重排号。
        points.remove(drop as usize);
        for face in &mut faces {
            for vertex in face.iter_mut() {
                if *vertex > drop {
                    *vertex -= 1;
                }
            }
        }
        Some(Self { points, faces })
    }
}

/// Newell 法线归一化；面积退化（长度近零）返回 `None`。
fn newell_unit_normal(points: &[[f64; 3]], face: &[u32]) -> Option<[f64; 3]> {
    let mut normal = [0.0; 3];
    for slot in 0..face.len() {
        let a = *points.get(face[slot] as usize)?;
        let b = *points.get(face[(slot + 1) % face.len()] as usize)?;
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if length < 1e-12 {
        return None;
    }
    Some([normal[0] / length, normal[1] / length, normal[2] / length])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3×3 顶点的平面方格（XZ 平面，4 个四边面）：中心点是唯一内点。
    fn grid() -> Mesh {
        let mut points = Vec::new();
        for z in 0..3 {
            for x in 0..3 {
                points.push([f64::from(x), 0.0, f64::from(z)]);
            }
        }
        let quads = [[0, 1, 4, 3], [1, 2, 5, 4], [3, 4, 7, 6], [4, 5, 8, 7]];
        Mesh {
            points,
            face_vertex_counts: vec![4; 4],
            face_vertex_indices: quads.into_iter().flatten().collect(),
            ..Mesh::new()
        }
    }

    #[test]
    fn default_options_halve_the_faces() {
        let options = DecimateOptions::default();
        assert_eq!(options.ratio, 0.5);
        assert!(options.preserve_boundary);
        assert!(options.is_valid());
    }

    #[test]
    fn invalid_ratio_is_refused_and_full_ratio_is_a_verbatim_copy() {
        assert!(matches!(
            decimate(
                &grid(),
                &DecimateOptions {
                    ratio: 1.5,
                    ..DecimateOptions::default()
                }
            ),
            Err(MeshError::InvalidParam(_))
        ));
        let mesh = grid();
        let copy = decimate(
            &mesh,
            &DecimateOptions {
                ratio: 1.0,
                preserve_boundary: false,
            },
        )
        .unwrap();
        assert_eq!(copy, mesh);
        assert!(decimate(&Mesh::new(), &DecimateOptions::default())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn boundary_preservation_blocks_all_collapses_on_a_small_grid() {
        // 3×3 方格里每条边都挂着边界点 → 保持边界时一条都不能塌。
        let mesh = grid();
        let kept = decimate(
            &mesh,
            &DecimateOptions {
                ratio: 0.5,
                preserve_boundary: true,
            },
        )
        .unwrap();
        assert_eq!(kept.face_count(), 4);

        // 关掉边界保护 → 真的减面，且结果仍是合法网格、点仍落在 y = 0 平面上。
        let reduced = decimate(
            &mesh,
            &DecimateOptions {
                ratio: 0.5,
                preserve_boundary: false,
            },
        )
        .unwrap();
        assert!(
            reduced.face_count() < 4,
            "应减面，实际 {}",
            reduced.face_count()
        );
        crate::validate::validate(&reduced).unwrap();
        assert!(reduced.points.iter().all(|p| p[1].abs() < 1e-9));
    }

    #[test]
    fn closed_cube_can_be_reduced_and_stays_valid() {
        let cube = crate::cube::build(&crate::cube::CubeSpec::default()).unwrap();
        let reduced = decimate(&cube, &DecimateOptions::default()).unwrap();
        assert!(reduced.face_count() <= cube.face_count() / 2);
        assert!(reduced.face_count() >= 1);
        assert!(reduced.vertex_count() < cube.vertex_count());
        crate::validate::validate(&reduced).unwrap();
        assert!(reduced
            .points
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite())));
    }
}
