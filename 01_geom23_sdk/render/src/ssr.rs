// USD 符合性待核：未过契约 §21 三闸
//! 是什么：屏幕空间技巧共用的深度交接契约 + 屏幕步进纯函数：SSR / SSAO / 遮挡剔除读同一份深度。
//! 参数和返回：`SharedDepth`（深度切片 + 尺寸 + Z 方向）；`march(depth, start, dir, steps, thickness) -> Option<MarchHit>`。
//! 一般用法：先由视口把当前帧深度包成 [`SharedDepth`]，遮挡剔除建 HiZ 用它，SSR/SSAO 步进也用它——
//!   两侧不各留一份深度副本；步进命中后再回屏幕坐标取颜色。
//! 用在案例：暂无（HiZ 金字塔与视口装配在 toolkit `culling` / `demo_render`）
//! 公式：沿屏幕方向离散步进 `t = i/steps`；命中条件 = 采样面比起点更近、且深度差超过 `thickness`
//! 符号：start/dir 像素坐标；steps 步进次数；thickness 深度厚度容忍（0..1 深度口径）
//! 核心思想：SSR 与遮挡剔除**共用一份 HiZ / 深度**（台账 #32）：先把「深度从哪来、什么口径」定死，
//!   步进算法做成不认识后端的纯函数；HiZ 金字塔本体在剔除侧建，SSR 只查询，不另建一份
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §SSR；`00_doc/00_必读/03_geom23 USD 规范.md` 屏幕空间节
//!
//! 待接（不在本模块范围）：HiZ 金字塔构建与遮挡查询（toolkit `3D/src/culling.rs`）、SSR 颜色回贴与
//!   反射模糊、SSAO 积分与降噪。清单条目：`08_API清单.md` A5 `IntegrateSSR` / `IntegrateSSAO`；
//!   A6 `ScreenSpaceRayMarch` / `BuildHiZ` / `QueryHiZ` / `OcclusionCull`。

/// 共享深度切片：遮挡剔除与 SSR / SSAO 必须读这同一份（台账 #32：HiZ 与剔除共用一份）。
///
/// `depth` 长度必须 ≥ `w × h`；深度口径 0..1。`reverse_z = true` 时 1 = 近、0 = 远（Reverse-Z），
/// 默认 `false`：0 = 近、1 = 远。本结构只借切片引用，不持有缓冲、不拷贝。
#[derive(Clone, Copy, Debug)]
pub struct SharedDepth<'a> {
    /// 深度切片（行主序，`depth[y*w + x]`）。
    pub depth: &'a [f32],
    /// 宽（像素）。
    pub w: usize,
    /// 高（像素）。
    pub h: usize,
    /// 是否 Reverse-Z（1 = 近）。
    pub reverse_z: bool,
}

impl<'a> SharedDepth<'a> {
    /// 采一个像素深度，坐标越界夹到边界；缓冲不足返回 `None`。
    pub fn sample(&self, x: f32, y: f32) -> Option<f32> {
        if self.w == 0 || self.h == 0 || self.depth.len() < self.w * self.h {
            return None;
        }
        let ix = (x.round() as isize).clamp(0, self.w as isize - 1) as usize;
        let iy = (y.round() as isize).clamp(0, self.h as isize - 1) as usize;
        Some(self.depth[iy * self.w + ix])
    }

    /// `a` 是否比 `b` 更近（按 `reverse_z` 口径）。
    pub fn is_nearer(&self, a: f32, b: f32) -> bool {
        if self.reverse_z {
            a > b
        } else {
            a < b
        }
    }
}

/// 步进命中：屏幕坐标 + 命中深度。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MarchHit {
    /// 命中列（像素）。
    pub x: u32,
    /// 命中行（像素）。
    pub y: u32,
    /// 命中处深度（0..1，原口径）。
    pub depth: f32,
}

/// 一帧的屏幕空间步进（台账 #32 的 CPU 参考入口）：对每个像素用 `ray_at` 给的起点与方向
/// 跑 [`march`]，命中写入调用方复用的 `hits`，返回命中像素数。
///
/// `ray_at(x, y)` 返回 `(start, dir)`，坐标都是像素坐标；真实视口的起点是像素中心、
/// 方向由反射向量经投影反算得到，深度来自当前帧（与遮挡剔除共用同一份 [`SharedDepth`]）。
/// `hits` 每帧清空、由调用方持有，避免逐帧分配；本函数不做颜色回贴与模糊（那是帧图层的事）。
pub fn march_frame<F>(
    depth: &SharedDepth<'_>,
    steps: u32,
    thickness: f32,
    mut ray_at: F,
    hits: &mut Vec<MarchHit>,
) -> usize
where
    F: FnMut(usize, usize) -> ((f32, f32), (f32, f32)),
{
    hits.clear();
    let mut count = 0;
    for y in 0..depth.h {
        for x in 0..depth.w {
            let (start, dir) = ray_at(x, y);
            if let Some(hit) = march(depth, start, dir, steps, thickness) {
                hits.push(hit);
                count += 1;
            }
        }
    }
    count
}

/// 屏幕空间步进：从 `start`（像素）沿 `dir`（像素方向，分量不必归一）走 `steps` 步。
///
/// 命中条件：某步采样面比起点更近，且深度差超过 `thickness`（避免把同一块平面误判成反射面）。
/// 走到边界 / 全程没有更近的面返回 `None`。纯函数：不建 HiZ、不读颜色，只回屏幕命中点。
pub fn march(
    d: &SharedDepth<'_>,
    start: (f32, f32),
    dir: (f32, f32),
    steps: u32,
    thickness: f32,
) -> Option<MarchHit> {
    let steps = steps.max(1);
    let origin = d.sample(start.0, start.1)?;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let x = start.0 + dir.0 * t;
        let y = start.1 + dir.1 * t;
        if x < 0.0 || y < 0.0 || x >= d.w as f32 || y >= d.h as f32 {
            return None;
        }
        let hit = d.sample(x, y)?;
        if d.is_nearer(hit, origin) && (origin - hit).abs() > thickness {
            return Some(MarchHit {
                x: x.round() as u32,
                y: y.round() as u32,
                depth: hit,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(w: usize, h: usize, fill: f32) -> Vec<f32> {
        vec![fill; w * h]
    }

    #[test]
    fn sample_clamps_to_border() {
        let buf = buffer(4, 4, 0.5);
        let d = SharedDepth { depth: &buf, w: 4, h: 4, reverse_z: false };
        assert_eq!(d.sample(-3.0, -2.0), Some(0.5));
        assert_eq!(d.sample(99.0, 99.0), Some(0.5));
        assert!(d.sample(0.0, 0.0).is_some());
    }

    #[test]
    fn march_hits_foreground_surface() {
        let (w, h) = (8usize, 8usize);
        let mut buf = buffer(w, h, 0.9); // 远处背景
        // 右半是更近的前景（普通 Z：0 = 近）。
        for y in 0..h {
            for x in w / 2..w {
                buf[y * w + x] = 0.1;
            }
        }
        let d = SharedDepth { depth: &buf, w, h, reverse_z: false };
        let hit = march(&d, (1.0, 4.0), (6.0, 0.0), 8, 0.05);
        let hit = hit.expect("右半前景该被步进命中");
        assert!(hit.x >= w as u32 / 2);
        assert!(hit.depth < 0.5);
    }

    #[test]
    fn march_misses_open_sky() {
        let buf = buffer(8, 8, 0.9);
        let d = SharedDepth { depth: &buf, w: 8, h: 8, reverse_z: false };
        assert!(march(&d, (1.0, 4.0), (6.0, 0.0), 8, 0.05).is_none());
    }

    #[test]
    fn reverse_z_flips_nearer_test() {
        let buf = buffer(4, 4, 0.1); // Reverse-Z 下 0.1 = 远
        let d = SharedDepth { depth: &buf, w: 4, h: 4, reverse_z: true };
        assert!(d.is_nearer(0.9, 0.2));
        assert!(!d.is_nearer(0.1, 0.2));
    }

    #[test]
    fn march_frame_counts_hits_and_reuses_buffer() {
        let (w, h) = (8usize, 8usize);
        let mut buf = buffer(w, h, 0.9);
        for y in 0..h {
            for x in w / 2..w {
                buf[y * w + x] = 0.1;
            }
        }
        let d = SharedDepth { depth: &buf, w, h, reverse_z: false };
        let mut hits = Vec::with_capacity(w * h);
        // 每个像素都从左缘向右步进：右半前景行应命中。
        let count = march_frame(&d, 8, 0.05, |_, y| ((1.0, y as f32 + 0.5), (6.0, 0.0)), &mut hits);
        assert!(count > 0, "整帧步进应至少命中前景行");
        assert!(count <= w * h);
        assert_eq!(hits.len(), count);
        // 第二次调用清空旧结果，不累积。
        let count2 = march_frame(&d, 8, 0.05, |_, y| ((1.0, y as f32 + 0.5), (6.0, 0.0)), &mut hits);
        assert_eq!(count2, count);
        assert_eq!(hits.len(), count2);
    }

    #[test]
    fn march_frame_open_sky_returns_zero() {
        let buf = buffer(8, 8, 0.9);
        let d = SharedDepth { depth: &buf, w: 8, h: 8, reverse_z: false };
        let mut hits = Vec::new();
        let count = march_frame(&d, 8, 0.05, |_, y| ((1.0, y as f32), (6.0, 0.0)), &mut hits);
        assert_eq!(count, 0);
        assert!(hits.is_empty());
    }
}
