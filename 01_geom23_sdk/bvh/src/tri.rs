// USD 符合性待核：未过契约 §21 三闸
//! 三角形汤的 BVH 适配器：建树只看三角形盒，命中交给 Möller–Trumbore。
//!
//! **不持有几何**：位置/索引留在调用方（`Mesh` 的 SoA 镜像、`Scene` 的 `Tri` 池），
//! 这里只存树。命中时把同一份几何传回来即可——零拷贝，也不会出现「索引与树脱同步」。

use geom23_core::math::{Aabb3, Ray, Vec3};

use crate::{Bvh, Opts};

/// 一次三角形命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriHit {
    /// 三角形序号（`indices[i * 3 .. i * 3 + 3]`）。
    pub tri: u32,
    /// 沿射线的距离。射线的 `direction` **未归一化时 `t` 与它同尺度**（对象空间拾取就靠这条）。
    pub t: f32,
}

/// 一份三角形索引（树本体）。
#[derive(Clone, Debug, Default)]
pub struct TriSoup {
    bvh: Bvh,
}

impl TriSoup {
    /// 按三角形汤建树：`positions` 是顶点位置，`indices` 每三个一组。
    ///
    /// 越界索引与退化三角形（面积近 0）参与的盒会退化成一条线/一个点：仍然能建、能查，
    /// 只是不会命中——**不许因为一个坏三角形让整次拾取失效**。
    pub fn build(positions: &[[f32; 3]], indices: &[u32], opts: Opts) -> Self {
        let tris = indices.len() / 3;
        let mut bounds = Vec::with_capacity(tris);
        let mut cents = Vec::with_capacity(tris);
        let mut map: Vec<u32> = Vec::with_capacity(tris);
        for t in 0..tris {
            let Some((a, b, c)) = corners(positions, indices, t) else {
                // 索引越界：这一片不进入树（宁可少拾一个坏三角形，也不让整次拾取失效）。
                continue;
            };
            let mut box_ = Aabb3::EMPTY;
            box_.expand(a);
            box_.expand(b);
            box_.expand(c);
            bounds.push(box_);
            // 质心用三点平均，不用盒中心：细长三角形的盒中心会跑到几何外面，分裂轴就选歪了。
            cents.push((a + b + c) * (1.0 / 3.0));
            map.push(t as u32);
        }
        let bvh = Bvh::build_with(&bounds, &cents, opts);
        Self {
            bvh: remapped(bvh, &map),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bvh.is_empty()
    }

    pub fn triangles(&self) -> usize {
        self.bvh.primitives()
    }

    pub fn nodes(&self) -> usize {
        self.bvh.nodes_count()
    }

    pub fn depth(&self) -> u32 {
        self.bvh.depth()
    }

    pub fn heap_bytes(&self) -> usize {
        self.bvh.heap_bytes()
    }

    pub fn as_bvh(&self) -> &Bvh {
        &self.bvh
    }

    /// 最近命中（双面：不做背面剔除，薄片与翻错面的模型也要能选中）。
    pub fn nearest(
        &self,
        ray: &Ray,
        positions: &[[f32; 3]],
        indices: &[u32],
        t_max: f32,
    ) -> Option<TriHit> {
        let (tri, t) = self.bvh.nearest(ray, t_max, |id, best| {
            let (a, b, c) = corners(positions, indices, id as usize)?;
            let t = ray.intersects_triangle(a, b, c)?;
            (t <= best).then_some(t)
        })?;
        Some(TriHit { tri, t })
    }

    /// 遮挡查询：任意一个三角形挡住就是 `true`（阴影/可见性用）。
    pub fn any(&self, ray: &Ray, positions: &[[f32; 3]], indices: &[u32], t_max: f32) -> bool {
        self.bvh.any(ray, t_max, |id, best| {
            let Some((a, b, c)) = corners(positions, indices, id as usize) else {
                return false;
            };
            ray.intersects_triangle(a, b, c).is_some_and(|t| t <= best)
        })
    }
}

/// 第 `tri` 个三角形的三个顶点（对象空间）。索引越界返回 `None`。
fn corners(positions: &[[f32; 3]], indices: &[u32], tri: usize) -> Option<(Vec3, Vec3, Vec3)> {
    let at = |k: usize| -> Option<Vec3> {
        let p = positions.get(*indices.get(tri * 3 + k)? as usize)?;
        Some(Vec3::new(p[0], p[1], p[2]))
    };
    Some((at(0)?, at(1)?, at(2)?))
}

/// 把树的图元下标从「紧凑数组下标」换回「三角形序号」。
fn remapped(mut bvh: Bvh, map: &[u32]) -> Bvh {
    if map.len() == bvh.primitives() && map.iter().enumerate().all(|(i, &v)| i as u32 == v) {
        return bvh;
    }
    for id in bvh.order.iter_mut() {
        if let Some(&real) = map.get(*id as usize) {
            *id = real;
        }
    }
    bvh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> (Vec<[f32; 3]>, Vec<u32>) {
        let p = vec![
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ];
        (p, vec![0, 1, 2, 0, 2, 3])
    }

    #[test]
    fn hits_the_near_triangle_and_reports_its_index() {
        let (p, i) = quad();
        let soup = TriSoup::build(&p, &i, Opts::default());
        let ray = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        let hit = soup.nearest(&ray, &p, &i, 1.0e3).unwrap();
        assert!((hit.t - 5.0).abs() < 1.0e-3, "t={}", hit.t);
        assert!(hit.tri < 2);
    }

    #[test]
    fn bad_indices_do_not_break_the_index() {
        let (mut p, mut i) = quad();
        // 第三条三角形索引越界：必须被跳过，前两条照常可拾取。
        i.extend([0, 1, 999]);
        p.push([0.0, 0.0, 0.0]);
        let soup = TriSoup::build(&p, &i, Opts::default());
        assert_eq!(soup.triangles(), 2, "越界三角形不进入树");
        let ray = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        let hit = soup.nearest(&ray, &p, &i, 1.0e3).unwrap();
        assert!(hit.tri < 2, "返回的必须是真实三角形序号：{}", hit.tri);
    }

    #[test]
    fn hit_point_lies_on_the_ray() {
        let (p, i) = quad();
        let soup = TriSoup::build(&p, &i, Opts::default());
        // `Ray::new` 会归一化方向：`t` 就是沿射线走过的距离（这里是 5）。
        let ray = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -2.0));
        let hit = soup.nearest(&ray, &p, &i, 1.0e3).unwrap();
        assert!((hit.t - 5.0).abs() < 1.0e-3, "t={}", hit.t);
        assert!((ray.at(hit.t) - Vec3::ZERO).length() < 1.0e-3);
    }

    #[test]
    fn any_matches_nearest_on_a_miss_and_a_hit() {
        let (p, i) = quad();
        let soup = TriSoup::build(&p, &i, Opts::default());
        let miss = Ray::new(Vec3::new(5.0, 5.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(!soup.any(&miss, &p, &i, 1.0e3));
        let hit = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(soup.any(&hit, &p, &i, 1.0e3));
        // 射程不够：同样不命中。
        assert!(!soup.any(&hit, &p, &i, 2.0));
    }
}
