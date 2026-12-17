// USD 符合性待核：未过契约 §21 三闸
//! 是什么：法线外扩描边。
//! 参数和返回：按每像素多少米外扩并翻转绕序。
//! 一般用法：外扩量随距离换算，固定世界长度会随缩放失效。
//! 用在案例：3D 案例 的选中描边
//! 公式：外扩位移 p' = p + n̂ · (k · 1/depth · width_px)，`n̂` 是**焊接后的平均法线**
//! 符号：p 顶点位置；n̂ 同位置顶点法线的归一化和；k 每像素对应的世界长度系数；depth 到眼睛的距离
//! 核心思想：背面膨胀法（Inverted Hull）：把网格沿法线整体胀一圈、翻绕序只画背面，
//! 露在物体外面的那一圈就是描边。**法线必须先按位置焊接**——硬表面网格每个面各有一套顶点，
//! 逐顶点（不焊接）外扩等于六个面各推各的，角上裂开。
//! 外扩量按视距换算成恒定屏幕像素宽度，固定世界长度会随缩放变粗变细。
//! 外扩壳翻转绕序只画背面，避免盖住本体。

use geom23_core::math::{Color, Mat4, Vec3};
use geom23_render::soft::{Cull, MeshView, SoftRenderer};
use geom23_render::Camera;

use crate::camera::nav::world_per_pixel;
use crate::geom::Mesh;

/// 描边参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineStyle {
    /// 屏幕空间线宽（像素）。
    pub width_px: f32,
    /// 颜色（sRGB，8 位/通道）。
    pub color: Color,
}

impl OutlineStyle {
    /// 从调用方给的线宽与颜色构造（**没有**默认样式：见文件头「边界」）。
    pub const fn new(width_px: f32, color: Color) -> Self {
        Self { width_px, color }
    }

    /// 线宽是否可用（正且有限）。
    pub fn is_visible(&self) -> bool {
        self.width_px.is_finite() && self.width_px > 0.0
    }
}

/// 外扩后的描边壳。位置与法线是逐顶点的，索引已按三角形翻转绕序。
#[derive(Clone, Debug, Default)]
pub struct OutlineHull {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    indices: Vec<u32>,
}

impl OutlineHull {
    pub fn positions(&self) -> &[Vec3] {
        &self.positions
    }

    pub fn normals(&self) -> &[Vec3] {
        &self.normals
    }

    /// 三角形索引，绕序**已翻转**（只画背面）。
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// 生成描边壳。
///
/// 返回 `None` 表示「本帧不画描边」：线宽非正、视口高度为 0（窗口最小化）、
/// 网格为空。调用方据此跳过，而不是画一层和模型完全重合的壳。
pub fn normal_extrusion_hull(
    mesh: &Mesh,
    camera: &Camera,
    viewport_height: f32,
    style: &OutlineStyle,
) -> Option<OutlineHull> {
    normal_extrusion_hull_from_eye(
        mesh,
        camera.eye(),
        camera.perspective().fov_y_rad,
        viewport_height,
        style,
    )
}

/// 生成描边壳，但**眼睛与视场由调用方直接给**。
///
/// 为什么要这一档：摆在同一份网格上的多个实例各有自己的模型矩阵，描边壳必须在
/// **对象空间**里算（「屏幕 1 px」对应的世界长度要按对象空间的距离算），
/// 于是调用方得把眼睛搬进对象空间——那只需要「眼睛位置 + 竖直视场」两个数，
/// 不需要再造一台相机。`normal_extrusion_hull` 是它的相机版本。
pub fn normal_extrusion_hull_from_eye(
    mesh: &Mesh,
    eye: Vec3,
    fov_y_rad: f32,
    viewport_height: f32,
    style: &OutlineStyle,
) -> Option<OutlineHull> {
    if mesh.is_empty() || !style.is_visible() {
        return None;
    }
    if !viewport_height.is_finite() || viewport_height <= 0.0 {
        return None;
    }
    if !eye.is_finite() || !fov_y_rad.is_finite() || fov_y_rad <= 0.0 {
        return None;
    }

    // **焊接法线**：按位置把重合顶点的法线加起来再归一化。
    //
    // 为什么非要这一步：立方体（以及所有硬表面网格）每个面各有一套顶点，逐顶点法线外扩
    // 就变成「六个面各推各的」——角上裂开、看上去是六块板在往外挪。焊接之后同一个角只有
    // 一个朝外的平均法线，壳是闭合的、角上连着，这才是背面膨胀法（Inverted Hull）该有的样子。
    let mut sums: std::collections::HashMap<[i64; 3], Vec3> = std::collections::HashMap::new();
    let key = |p: Vec3| -> [i64; 3] {
        // 位置量化到 1e-5：同一个点的不同副本必须落到同一个键上。
        [
            (p.x * 100_000.0).round() as i64,
            (p.y * 100_000.0).round() as i64,
            (p.z * 100_000.0).round() as i64,
        ]
    };
    for vertex in mesh.vertices() {
        *sums.entry(key(vertex.position())).or_insert(Vec3::ZERO) += vertex.normal();
    }
    let welded = |p: Vec3| -> Vec3 {
        sums.get(&key(p))
            .and_then(|n| n.try_normalized())
            .unwrap_or(Vec3::Y)
    };

    let mut positions = Vec::with_capacity(mesh.vertices().len());
    let mut normals = Vec::with_capacity(mesh.vertices().len());
    for vertex in mesh.vertices() {
        let position = vertex.position();
        // 外扩方向用**焊接后的平均法线**：同一个角只有一个方向，六个面才会连着。
        let normal = welded(position);
        // 深度用视距（欧氏距离）而不是投影后的 z：屏幕尺度按「到眼睛多远」算才准。
        let depth = (position - eye).length();
        let offset = world_per_pixel(depth, fov_y_rad, viewport_height) * style.width_px;
        positions.push(position + normal * offset);
        normals.push(normal);
    }

    let mut indices = Vec::with_capacity(mesh.indices().len());
    for triangle in mesh.indices().as_chunks::<3>().0 {
        // 翻转绕序：只让背面通过 `cull = Front`，于是只剩轮廓。
        indices.extend_from_slice(&[triangle[0], triangle[2], triangle[1]]);
    }

    Some(OutlineHull {
        positions,
        normals,
        indices,
    })
}

/// 画一个实例的选中描边（法线外扩壳 + 关深度写入 + 只画背面）。
///
/// 把「把眼睛搬进对象空间 → 生成壳 → 设剔除/深度状态 → 提交一次网格 → 恢复状态」
/// 这五步收成一次调用：这三条状态设置（`cull` 只画背面、`depth_write=false`、
/// 平涂不给灯）**必须同时成立**，少一条的表现分别是「套了个实心壳」「描边挡住模型」
/// 「描边被光照染色」，且都不报错——所以不该由每个调用方各写一遍。
///
/// 返回是否真的画了：线宽不可见、视口高度为 0、网格为空、`model` 不可逆（零缩放）时
/// 返回 `false` 且不改动光栅器状态，调用方不必自己判。
///
/// `model` 是对象 → 世界，`view_projection` 是世界 → 裁剪；`style` 的线宽与颜色由调用方给。
pub fn draw_selected(
    soft: &mut SoftRenderer,
    mesh: &Mesh,
    model: &Mat4,
    camera: &Camera,
    view_projection: &Mat4,
    viewport_height: f32,
    style: &OutlineStyle,
) -> bool {
    let Some(inverse) = model.inverse() else {
        // 零缩放 / 退化模型：搬不进对象空间，静默跳过（不 panic）。
        return false;
    };
    // sdk · Mat4::transform_point3(&self, p: Vec3) -> Vec3｜来源 01_geom23_sdk/core/src/math/mat.rs
    let eye_obj = inverse.transform_point3(camera.eye());
    let Some(hull) = normal_extrusion_hull_from_eye(
        mesh,
        eye_obj,
        camera.perspective().fov_y_rad,
        viewport_height,
        style,
    ) else {
        return false;
    };

    // `MeshView` 只吃 `[f32; 3]`：壳是逐顶点 `Vec3`，摊平一次（与壳本身同量级的一次分配）。
    let positions: Vec<[f32; 3]> = hull.positions().iter().map(|p| [p.x, p.y, p.z]).collect();
    let normals: Vec<[f32; 3]> = hull.normals().iter().map(|p| [p.x, p.y, p.z]).collect();

    // 壳的索引已翻过绕序（本文件顶部约定），所以「只画背面」在 `render::soft` 这侧
    // 对应 `Cull::Back`：那边的心向面积是按**屏幕空间**定义的，不是世界绕序。
    // 方向与符号约定：别把这里换成 `Cull::Front`——那会留下世界 CCW 的实心外壳（`11` §三）；
    // `depth_write = false` 是因为壳只是轮廓，不参与遮挡。
    soft.set_cull(Cull::Back);
    soft.set_depth_write(false);
    // 平涂：给一盏强度 1 的 `DomeLight`（USD 环境照明唯一来源，§10.4）、不给直射灯 → 输出描边色。
    let mesh_view = MeshView::new(&positions, &normals, hull.indices());
    let dome = geom23_render::light::Light::Dome(geom23_render::light::Dome::new(
        geom23_core::math::Color::WHITE,
        1.0,
    ));
    soft.draw_mesh_lit(&mesh_view, model, view_projection, &[dome], style.color);
    soft.set_depth_write(true);
    true
}

// ─────────────────────────────────────────────────────────────────────────────
// 屏幕空间轮廓（Blender 口径）—— 和上面的外扩壳是两套实现，谁也不替代谁
// ─────────────────────────────────────────────────────────────────────────────
//
// 为什么还得有这一套：外扩壳吃的是**侧面**。零厚度面片（`plane` 就 4 个顶点、法线全 `+Z`）
// 沿法线胀一圈只是把面片整体抬高，翻绕序后正好背对相机，一个像素都画不出来；就算改成贴边
// 放大也没用——壳和目标面共面，会被深度测试埋掉。平面、单面片、凹形里的内轮廓，外扩壳永远
// 做不到（2026-12-16 用户点名「平面怎么没有选中状态」即此）。
//
// 屏幕空间轮廓不看几何，只看**覆盖**：哪些像素是选中物体（掩码）、这些像素各有多近，然后
// 从掩码边界往外打一圈 `width_px` 像素。平面、共面、互相穿透一律出得来，宽度不受朝向影响。

/// 选中物体的屏幕覆盖：逐像素「是不是它」+「它在这一点有多近」。
#[derive(Clone, Debug)]
pub struct Coverage {
    width: usize,
    height: usize,
    /// 1 = 该像素属于选中物体。
    mask: Vec<u8>,
    /// 选中物体在该像素的深度（reverse-Z：越大越近）。掩码为 0 的格子里是 0，不参与判断。
    depth: Vec<f32>,
    /// 掩码的外接矩形 `(x0, y0, x1, y1)`（闭区间，像素下标）。只用来把后面的扫描压到这一块，
    /// 免得为了一个小方块把 400 万像素全跑一遍。
    bounds: Option<(usize, usize, usize, usize)>,
}

/// 判断「前面有没有东西挡着」的深度容差：reverse-Z 下 z 越大越近，差得比它多才算真挡住。
const DEPTH_EPS: f32 = 1e-5;

impl Coverage {
    /// 从「只画了选中物体、用**哨兵色**平涂」的那一帧里取出覆盖。
    ///
    /// 参数：`pixels` 那一帧的像素（`0x00RRGGBB`）、`depth` 同一帧的深度、画幅、
    ///       `sentinel` 平涂用的颜色（只比 RGB，不比 alpha）。
    /// 返回：掩码里一个像素都没有时 `None`（说明物体整块在画外或退化了）。
    pub fn from_pixels(
        pixels: &[u32],
        depth: &[f32],
        width: usize,
        height: usize,
        sentinel: Color,
    ) -> Option<Self> {
        let n = width.checked_mul(height)?;
        if n == 0 || pixels.len() < n || depth.len() < n {
            return None;
        }
        let (sr, sg, sb) = (sentinel.r, sentinel.g, sentinel.b);
        let mut mask = vec![0u8; n];
        let mut own = vec![0.0f32; n];
        let mut count = 0usize;
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        for i in 0..n {
            let p = pixels[i];
            if ((p >> 16) & 0xFF) as u8 == sr
                && ((p >> 8) & 0xFF) as u8 == sg
                && (p & 0xFF) as u8 == sb
            {
                mask[i] = 1;
                own[i] = depth[i];
                count += 1;
                let (x, y) = (i % width, i / width);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        if count == 0 {
            return None;
        }
        Some(Self {
            width,
            height,
            mask,
            depth: own,
            bounds: Some((x0, y0, x1, y1)),
        })
    }

    /// 覆盖了多少像素。
    pub fn count(&self) -> usize {
        self.mask.iter().filter(|m| **m == 1).count()
    }

    /// 画幅。
    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// **描边环**：从掩码边界向外长 `width_px` 像素，回来一张 0/1 表。
    ///
    /// 三个必须成立的规矩：
    /// 1. 只往物体**外面**长——落在掩码里的格子不涂，否则描边会吃掉物体自己的边；
    /// 2. 被**前面的东西**挡住的格子不涂：环是贴着物体轮廓的，物体后面那一截不该浮在
    ///    遮挡物上（`scene_depth` 比该处轮廓更近 ⇒ 那里有东西在它前面 ⇒ 放弃这一格）；
    /// 3. 宽度按像素算（不是世界长度）：这正是屏幕空间的全部好处。
    pub fn ring(&self, width_px: f32, scene_depth: &[f32]) -> Vec<u8> {
        let mut ring = vec![0u8; self.mask.len()];
        if !width_px.is_finite() || width_px <= 0.0 || self.mask.is_empty() {
            return ring;
        }
        let r = width_px.round().max(1.0) as i64;
        // 圆盘偏移表：dx²+dy² ≤ r²。一次算好，逐边界点复用（这样转角是圆的，不是方的）。
        let mut disk: Vec<(i64, i64)> = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    disk.push((dx, dy));
                }
            }
        }
        let (w, h) = (self.width as i64, self.height as i64);
        let have_scene = scene_depth.len() >= self.mask.len();
        let Some((x0, y0, x1, y1)) = self.bounds else {
            return ring;
        };
        // 只扫「掩码外接矩形 + 一圈 r」：小方块不再拖着整屏跑。
        let xs = (x0 as i64 - r).max(0);
        let ys = (y0 as i64 - r).max(0);
        let xe = (x1 as i64 + r).min(w - 1);
        let ye = (y1 as i64 + r).min(h - 1);
        for y in ys..=ye {
            for x in xs..=xe {
                let i = (y * w + x) as usize;
                if self.mask[i] == 0 {
                    continue;
                }
                // 边界：四邻里有一个不在掩码里（画幅外也算外面）。
                let edge = [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        return true;
                    }
                    self.mask[(ny * w + nx) as usize] == 0
                });
                if !edge {
                    continue;
                }
                let own = self.depth[i];
                let eps = DEPTH_EPS + own.abs() * 1e-4;
                for (ox, oy) in &disk {
                    let (tx, ty) = (x + ox, y + oy);
                    if tx < 0 || ty < 0 || tx >= w || ty >= h {
                        continue;
                    }
                    let t = (ty * w + tx) as usize;
                    if self.mask[t] != 0 {
                        continue;
                    }
                    // reverse-Z：`scene_depth[t] > own` ⇒ 这一格有更近的东西，环不往那儿画。
                    if have_scene && scene_depth[t] > own + eps {
                        continue;
                    }
                    ring[t] = 1;
                }
            }
        }
        ring
    }
}

/// 把环直接涂进像素缓冲（纯色覆盖，不做羽化：软光栅没有抗锯齿的描边通道）。
pub fn paint_ring(pixels: &mut [u32], ring: &[u8], color: Color) {
    let packed = ((color.r as u32) << 16) | ((color.g as u32) << 8) | color.b as u32;
    for (pixel, on) in pixels.iter_mut().zip(ring.iter()) {
        if *on == 1 {
            *pixel = packed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::ops::sphere::SphereDesc;
    use geom23_core::math::{Perspective, Vec2, Viewport};
    use geom23_render::camera::DEFAULT_FOV_Y;

    fn camera() -> Camera {
        Camera::from_look_at(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            &Perspective::new(DEFAULT_FOV_Y, 4.0 / 3.0, 0.1, 100.0),
        )
    }

    /// 测试自己的样式：2 px、白色。**故意不用橙色**——橙色是案例的产品决策，
    /// 不该出现在 toolkit 的测试里当默认值（见 `00_doc/00_必读/05_AI代理规则契约.md` §三 的标准）。
    fn style() -> OutlineStyle {
        OutlineStyle::new(2.0, Color::rgb(255, 255, 255))
    }

    #[test]
    fn hull_mirrors_mesh_topology_with_flipped_winding() {
        let mesh = SphereDesc { segments: 8, rings: 6, radius: 1.0, center: Vec3::ZERO }.generate();
        let hull = normal_extrusion_hull(&mesh, &camera(), 600.0, &style()).unwrap();
        assert_eq!(hull.positions().len(), mesh.vertices().len());
        assert_eq!(hull.triangle_count(), mesh.triangle_count());
        for tri in 0..mesh.triangle_count() {
            let src = &mesh.indices()[tri * 3..tri * 3 + 3];
            let dst = &hull.indices()[tri * 3..tri * 3 + 3];
            assert_eq!([dst[0], dst[2], dst[1]], [src[0], src[1], src[2]]);
        }
    }

    #[test]
    fn offset_equals_width_times_world_per_pixel() {
        let mesh = SphereDesc { segments: 8, rings: 6, radius: 1.0, center: Vec3::ZERO }.generate();
        let camera = camera();
        let style = OutlineStyle { width_px: 3.0, color: Color::WHITE };
        let hull = normal_extrusion_hull(&mesh, &camera, 600.0, &style).unwrap();
        for (i, vertex) in mesh.vertices().iter().enumerate() {
            let depth = (vertex.position() - camera.eye()).length();
            let expected = world_per_pixel(depth, camera.perspective().fov_y_rad, 600.0) * style.width_px;
            let moved = hull.positions()[i] - vertex.position();
            // 球是光滑网格：焊接前后法线一样，所以方向仍是顶点法线。
            assert!((moved.length() - expected).abs() < 1e-5, "vertex {i}");
            assert!(
                (moved.try_normalized().unwrap() - vertex.normal()).length() < 1e-4,
                "vertex {i}"
            );
        }
    }

    /// **同一个位置上的所有副本必须挪到同一点**：这就是「焊接法线」的机器可验证形式。
    ///
    /// 立方体每面各有一套顶点（24 个），不焊接时三个面各按自己的法线推，角上就裂成三块。
    /// 焊接后同一个角只有一个平均法线，壳闭合、角连着。
    #[test]
    fn corners_are_welded_so_the_hull_has_no_gaps() {
        let mesh = crate::geom::primitive::cube(1.0);
        let camera = camera();
        let style = OutlineStyle { width_px: 4.0, color: Color::WHITE };
        let hull = normal_extrusion_hull(&mesh, &camera, 600.0, &style).unwrap();
        use std::collections::HashMap;
        let mut seen: HashMap<[i64; 3], Vec3> = HashMap::new();
        for (i, vertex) in mesh.vertices().iter().enumerate() {
            let p = vertex.position();
            let k = [
                (p.x * 100_000.0).round() as i64,
                (p.y * 100_000.0).round() as i64,
                (p.z * 100_000.0).round() as i64,
            ];
            let here = hull.positions()[i];
            match seen.get(&k) {
                Some(first) => assert!(
                    (*first - here).length() < 1e-6,
                    "同一角被挪到两个地方：{first:?} vs {here:?}"
                ),
                None => {
                    seen.insert(k, here);
                }
            }
            // 角上的平均法线是 (±1,±1,±1)/√3，三个分量同号同大小。
            let n = hull.normals()[i];
            let a = n.x.abs();
            assert!((a - 1.0 / 3.0_f32.sqrt()).abs() < 1e-5, "焊接后的法线不对：{n:?}");
            assert!((n.y.abs() - a).abs() < 1e-5 && (n.z.abs() - a).abs() < 1e-5);
        }
        assert_eq!(seen.len(), 8, "立方体应只剩 8 个焊接后的角");
    }

    #[test]
    fn silhouette_offset_is_about_the_requested_pixel_width() {
        // 轮廓点：单位球上 (1,0,0)，法线朝 +X（垂直于视线），外扩会真正在屏幕上挪开。
        let mesh = SphereDesc { segments: 64, rings: 32, radius: 1.0, center: Vec3::ZERO }.generate();
        let camera = camera();
        let viewport = Viewport::new(800, 600);
        let style = OutlineStyle { width_px: 4.0, color: Color::WHITE };
        let hull = normal_extrusion_hull(&mesh, &camera, 600.0, &style).unwrap();

        let (mut checked, mut best) = (false, 0.0_f32);
        for (i, vertex) in mesh.vertices().iter().enumerate() {
            if (vertex.position() - Vec3::new(1.0, 0.0, 0.0)).length() > 0.05 {
                continue;
            }
            let before = camera.world_to_ndc(vertex.position()).map(|n| viewport.ndc_to_pixel(n));
            let after = camera
                .world_to_ndc(hull.positions()[i])
                .map(|n| viewport.ndc_to_pixel(n));
            if let (Some(before), Some(after)) = (before, after) {
                best = best.max((after.x - before.x).abs().max((after.y - before.y).abs()));
                checked = true;
            }
        }
        assert!(checked, "silhouette vertex not found");
        // 换算用的是「到眼睛的距离」，与投影的 z 有约 2% 差，给 15% 容差。
        assert!((best - 4.0).abs() < 0.6, "measured {best} px");
    }

    #[test]
    fn invisible_styles_and_empty_meshes_return_none() {
        let mesh = SphereDesc { segments: 8, rings: 6, radius: 1.0, center: Vec3::ZERO }.generate();
        let camera = camera();
        let zero_width = OutlineStyle { width_px: 0.0, color: Color::WHITE };
        assert!(normal_extrusion_hull(&mesh, &camera, 600.0, &zero_width).is_none());
        assert!(normal_extrusion_hull(&mesh, &camera, 0.0, &style()).is_none());
        assert!(normal_extrusion_hull(&Mesh::empty(), &camera, 600.0, &style()).is_none());
        assert!(!OutlineStyle { width_px: f32::NAN, color: Color::WHITE }.is_visible());
    }

    #[test]
    fn style_carries_caller_values_verbatim() {
        // 本库不预设样式：给什么就是什么（橙色/2 px 属案例的 spec）。
        let style = OutlineStyle::new(2.0, Color::rgb(255, 140, 0));
        assert_eq!(style.width_px, 2.0);
        assert_eq!(style.color, Color::rgb(255, 140, 0));
        assert!(style.is_visible());
    }

    #[test]
    fn from_eye_matches_camera_version() {
        let mesh = SphereDesc { segments: 8, rings: 6, radius: 1.0, center: Vec3::ZERO }.generate();
        let camera = camera();
        let by_camera = normal_extrusion_hull(&mesh, &camera, 600.0, &style()).unwrap();
        let by_eye = normal_extrusion_hull_from_eye(
            &mesh,
            camera.eye(),
            camera.perspective().fov_y_rad,
            600.0,
            &style(),
        )
        .unwrap();
        assert_eq!(by_camera.positions(), by_eye.positions());
        assert_eq!(by_camera.indices(), by_eye.indices());
    }

    #[test]
    fn draw_selected_paints_the_outline_color_and_restores_depth_write() {
        let mesh = SphereDesc { segments: 16, rings: 10, radius: 1.0, center: Vec3::ZERO }.generate();
        let camera = camera();
        let mut soft = SoftRenderer::new(320, 240);
        soft.begin_frame(Color::BLACK);
        let drew = draw_selected(
            &mut soft,
            &mesh,
            &Mat4::IDENTITY,
            &camera,
            camera.view_projection(),
            240.0,
            &style(),
        );
        assert!(drew);
        // 只画壳、不画球：屏幕上的白色像素就是描边（球体本体没有提交）。
        let white = soft
            .target()
            .pixels()
            .iter()
            .filter(|p| {
                let (r, g, b) = (((**p >> 16) & 0xFF) as u8, ((**p >> 8) & 0xFF) as u8, (**p & 0xFF) as u8);
                r > 200 && g > 200 && b > 200
            })
            .count();
        assert!(white > 50, "描边像素太少：{white}");
    }

    #[test]
    fn draw_selected_skips_singular_models_and_invisible_styles() {
        let mesh = SphereDesc { segments: 8, rings: 6, radius: 1.0, center: Vec3::ZERO }.generate();
        let camera = camera();
        let mut soft = SoftRenderer::new(64, 64);
        soft.begin_frame(Color::BLACK);
        // 零缩放模型不可逆：静默跳过，不 panic、不写像素。
        assert!(!draw_selected(
            &mut soft,
            &mesh,
            &Mat4::scale(0.0),
            &camera,
            camera.view_projection(),
            64.0,
            &style()
        ));
        assert_eq!(soft.stats().pixels, 0);
        // 线宽 0 / 视口高度 0：不画。
        let invisible = OutlineStyle::new(0.0, Color::WHITE);
        assert!(!draw_selected(
            &mut soft,
            &mesh,
            &Mat4::IDENTITY,
            &camera,
            camera.view_projection(),
            64.0,
            &invisible
        ));
        assert!(!draw_selected(
            &mut soft,
            &mesh,
            &Mat4::IDENTITY,
            &camera,
            camera.view_projection(),
            0.0,
            &style()
        ));
        assert_eq!(soft.stats().pixels, 0);
    }

    #[test]
    fn offset_does_not_produce_nan_for_vertex_at_eye() {
        // 顶点正好在相机位置上：depth = 0，换算返回 0，位置不变。
        let vertices = vec![
            crate::geom::vertex::Vertex3D::new(Vec3::new(0.0, 0.0, 5.0), Vec3::Y, Vec2::ZERO, Vec3::X),
            crate::geom::vertex::Vertex3D::new(Vec3::new(1.0, 0.0, 5.0), Vec3::Y, Vec2::ZERO, Vec3::X),
            crate::geom::vertex::Vertex3D::new(Vec3::new(0.0, 1.0, 5.0), Vec3::Y, Vec2::ZERO, Vec3::X),
        ];
        let mesh = Mesh::from_triangles(vertices, vec![0, 1, 2]);
        let hull = normal_extrusion_hull(&mesh, &camera(), 600.0, &style()).unwrap();
        assert!(hull.positions().iter().all(|p| p.is_finite()));
    }

    // ── 屏幕空间轮廓 ────────────────────────────────────────────────────────────

    /// 哨兵色：掩码平涂用的绿（只比 RGB）。
    const SENT: u32 = 0x00FF00;
    /// 背景深度（reverse-Z：越小越远）。
    const FAR: f32 = 0.05;
    /// 选中物体的深度。
    const NEAR: f32 = 0.90;

    /// 造一帧「40×40，中间 20×20 的方片被平涂成哨兵色」的画面。
    fn sentinel_frame() -> (Vec<u32>, Vec<f32>) {
        let (w, h) = (40usize, 40usize);
        let mut px = vec![0u32; w * h];
        let mut depth = vec![FAR; w * h];
        for y in 10..30 {
            for x in 10..30 {
                px[y * w + x] = SENT;
                depth[y * w + x] = NEAR;
            }
        }
        (px, depth)
    }

    /// 掩码只认哨兵色，别的颜色一律不算。
    #[test]
    fn the_mask_only_takes_the_sentinel_color() {
        let (px, depth) = sentinel_frame();
        let cov = Coverage::from_pixels(&px, &depth, 40, 40, Color::rgb(0, 255, 0)).unwrap();
        assert_eq!(cov.count(), 400, "20×20 的方片正好 400 像素");

        // 画面里一个哨兵色都没有 ⇒ 没有覆盖（不许造一张空掩码出来）。
        let plain = vec![0x00123456u32; 40 * 40];
        assert!(Coverage::from_pixels(&plain, &depth, 40, 40, Color::rgb(0, 255, 0)).is_none());
        // 尺寸对不上（窗口刚变、缓冲还没跟）⇒ 也不许瞎算。
        assert!(Coverage::from_pixels(&px, &depth, 41, 41, Color::rgb(0, 255, 0)).is_none());
    }

    /// **零厚度面片也出描边**：这一条就是「平面没有选中状态」的回归用例。
    #[test]
    fn a_flat_plate_still_gets_a_ring() {
        let (px, depth) = sentinel_frame();
        let cov = Coverage::from_pixels(&px, &depth, 40, 40, Color::rgb(0, 255, 0)).unwrap();
        let mut scene = vec![FAR; 40 * 40];
        for y in 10..30 {
            for x in 10..30 {
                scene[y * 40 + x] = NEAR;
            }
        }
        let ring = cov.ring(4.0, &scene);
        let painted: Vec<usize> = ring.iter().enumerate().filter(|(_, v)| **v == 1).map(|(i, _)| i).collect();
        assert!(!painted.is_empty(), "平面必须也有描边");
        // 只往外面长：环上一个像素都不许落在掩码里。
        assert!(painted.iter().all(|i| cov.mask[*i] == 0), "描边吃到了物体自己的边");
        // 宽度就是 4 px：左边界外 4 px 处有，5 px 处没有。
        assert_eq!(ring[20 * 40 + 6], 1, "边界外 4 px 应该有环");
        assert_eq!(ring[20 * 40 + 5], 0, "边界外 5 px 不该有环");
        // 转角是圆的：正对着角的那一格（4,4 偏移，斜距 5.66 > 4）不算。
        assert_eq!(ring[6 * 40 + 6], 0, "转角该是圆的，不是方的");
    }

    /// 被前面的东西挡住的那一段环不画（否则描边会浮在遮挡物上）。
    #[test]
    fn something_in_front_cuts_the_ring() {
        let (px, depth) = sentinel_frame();
        let cov = Coverage::from_pixels(&px, &depth, 40, 40, Color::rgb(0, 255, 0)).unwrap();
        // 右侧 x ≥ 30 有一件更近的东西（reverse-Z：0.99 > 0.90）。
        let mut scene = vec![FAR; 40 * 40];
        for y in 0..40 {
            for x in 30..40 {
                scene[y * 40 + x] = 0.99;
            }
        }
        let ring = cov.ring(4.0, &scene);
        for y in 0..40 {
            for x in 30..40 {
                assert_eq!(ring[y * 40 + x], 0, "({x},{y}) 在遮挡物上，环不该画过来");
            }
        }
        // 左侧没遮挡，正常出环。
        assert_eq!(ring[20 * 40 + 6], 1);
    }

    /// 涂色只涂环上那一格，别的一个像素都不碰。
    #[test]
    fn painting_touches_only_the_ring() {
        let (px, depth) = sentinel_frame();
        let cov = Coverage::from_pixels(&px, &depth, 40, 40, Color::rgb(0, 255, 0)).unwrap();
        let scene = vec![FAR; 40 * 40];
        let ring = cov.ring(2.0, &scene);
        let mut out = px.clone();
        paint_ring(&mut out, &ring, Color::rgb(237, 87, 0));
        let orange = 0x00ED5700u32;
        for i in 0..out.len() {
            if ring[i] == 1 {
                assert_eq!(out[i], orange, "第 {i} 格该是橙色");
            } else {
                assert_eq!(out[i], px[i], "第 {i} 格不该被动过");
            }
        }
    }
}
