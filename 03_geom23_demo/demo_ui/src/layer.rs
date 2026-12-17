// USD 符合性待核：未过契约 §21 三闸
//! 是什么：覆盖层的**一层**——一块矩形、一个自己的 CPU 光栅器、一份转好的 `0xAARRGGBB`。
//! 参数和返回：`Layer::new/paint/pixels/argb`、`bounds_of`（一组网格的外接矩形）、`fingerprint`（网格指纹）。
//! 一般用法：`Live::run` 按裁剪矩形把网格分组 → 每组一层 → 指纹没变就不重光栅。
//! 用在案例：经 `Overlay` 间接用；案例不碰层（`00_doc/00_必读/03_geom23 USD 规范.md §三`）。
//!
//! 为什么要有层：UI 是 **CPU 上的一堆矩形**，不是 3D 帧的一部分。一扇面板一块缓冲，
//! 它脏了只重画它自己那块（500×1600），不动的面板整块跳过——这一条把「每帧整窗重画」
//! 换成了「谁脏画谁」。层内坐标以层左上角为原点（`Rasterizer::set_origin`），
//! 所以层多大就只扫多大，裁剪外的一切不参与。

use std::hash::{Hash, Hasher};

use geom23_ui::overlay::{Rasterizer, TextureRegistry};
use geom23_ui::win::bridge::{Mesh, Vertex};

use crate::composite::{panel_bg, pt_rect_px, to_argb_rows};
use crate::model::Rect;

/// 行带高度（像素）：层内脏区的最小重画粒度。
///
/// 32 px 的由来：一扇 260×800 pt @2× 的面板高 1600 行 = 50 条带，而一次读数变化通常只动
/// 2–4 条（一行字 28 px 上下）。整层 83 万像素因此掉到几万。再细（8 px）带数涨 4 倍，
/// 每帧算带指纹的开销反超省下的填充；再粗（64 px）就把「改一行」放大成 6 万像素。
const BAND: u32 = 32;

/// 一层：矩形（pt）+ 像素矩形（屏幕 px）+ 自己的光栅器 + 转好的不透明像素。
pub struct Layer {
    /// 这块矩形（pt，屏幕坐标）：贴回去、判重、命中都用它。
    pub rect: Rect,
    /// 屏幕像素矩形 `(x0, y0, w, h)`。
    pub px: (u32, u32, u32, u32),
    /// 本层的光栅器：缓冲 = 本层像素尺寸，原点 = 本层左上角（pt）。
    raster: Rasterizer,
    /// 贴图/合成用的 `0xAARRGGBB`（只有脏了才重算）。
    argb: Vec<u32>,
    /// 上一帧的网格指纹：一样就说明这一层没变，跳过整块光栅。
    hash: u64,
    /// 每条行带的指纹（长度 = 带数）：整层指纹一样时靠它找**哪几条带**变了。
    bands: Vec<u64>,
    /// 本帧真正重画过的行区间（像素行，半开）：贴层可以只搬这些行。
    dirty: Vec<(u32, u32)>,
    /// 本层 DPI（顶点是 pt，缓冲是 px）。
    scale: f32,
    /// 有没有真的画过（没画过就没有像素可贴）。
    drawn: bool,
}

impl Layer {
    /// 按矩形建一层：像素尺寸由 `px` 给，DPI 与原点在这里一次性写进光栅器。
    pub fn new(rect: Rect, px: (u32, u32, u32, u32), scale: f32) -> Self {
        let mut raster = Rasterizer::new(px.2.max(1), px.3.max(1));
        raster.set_ppp(scale);
        raster.set_origin(rect[0], rect[1]);
        Self {
            rect,
            px,
            raster,
            argb: Vec::new(),
            hash: 0,
            bands: Vec::new(),
            dirty: Vec::new(),
            scale,
            drawn: false,
        }
    }

    /// 这块矩形是不是同一块（差半像素以内算同一块：拖动时不必每帧重建缓冲）。
    pub fn is_at(&self, rect: Rect) -> bool {
        (0..4).all(|i| (self.rect[i] - rect[i]).abs() < 0.5)
    }

    /// 指纹相同且画过 = 这一层这一帧不必重画。
    pub fn is_current(&self, hash: u64) -> bool {
        self.drawn && self.hash == hash
    }

    /// 本帧重画过的行区间（像素行，半开）。没重画过就是空。
    pub fn dirty_rows(&self) -> &[(u32, u32)] {
        &self.dirty
    }

    /// 贴完之后清账：这些行已经进过后缓冲了，别再贴第二遍。
    pub fn clear_dirty(&mut self) {
        self.dirty.clear();
    }

    /// 换个落点重画：尺寸不变时**原地复用缓冲**，只改矩形、像素原点与 DPI。
    ///
    /// 为什么要它：拖动时矩形每帧都在变，`is_at` 的半像素容差认不到「同一块」，旧写法就每帧
    /// `Layer::new` 一次——26 万像素的光栅缓冲加同尺寸 `argb`，60 Hz 下是每秒几百 MB 的分配抖动。
    /// 尺寸没变就把同一块缓冲挪个原点接着用，分配与清零只发生在真的换尺寸时。
    ///
    /// 复用之后**必须整层重画**（`drawn = false`）：上一帧的像素是按旧原点排的，
    /// 留着就会在层里留下一道旧位置的影子。省下来的是分配，不是光栅。
    pub fn retarget(&mut self, rect: Rect, px: (u32, u32, u32, u32), scale: f32) {
        if self.px != px {
            self.raster = Rasterizer::new(px.2.max(1), px.3.max(1));
            self.argb.clear();
        }
        if (scale - self.scale).abs() > 1e-3 {
            self.raster.set_ppp(scale);
        }
        self.rect = rect;
        self.px = px;
        self.scale = scale;
        self.raster.set_origin(rect[0], rect[1]);
        self.raster.set_rows(0, px.3.max(1));
        self.bands.clear();
        self.dirty.clear();
        self.hash = 0;
        self.drawn = false;
    }

    /// 重光栅这一层：**只画变了的行带**，其余行保留上一帧的像素。
    ///
    /// 为什么可以只画几条：光栅化逐像素独立，`Rasterizer::set_rows` 把扫描范围缩到那几条带，
    /// 画出来的像素与整块重画**逐位相同**（`layer::tests::partial_repaint_matches_full_repaint`）。
    pub fn paint(&mut self, meshes: &[&Mesh], textures: &TextureRegistry, hash: u64) {
        let (w_px, h_px) = (self.px.2.max(1), self.px.3.max(1));
        let nbands = h_px.div_ceil(BAND).max(1) as usize;

        // 每条带的指纹：喂进去的是**盖到这条带的三角形**，按三角形顺序。
        //
        // 为什么必须细到三角形：egui 一层只吐**一大块**网格（同一裁剪 + 同一图集的所有三角形都在里面），
        // 按网格算指纹等于「一个字变 = 整层变」——那样行带脏区一点用都没有（实测光栅不掉反涨）。
        let mut hashers: Vec<std::collections::hash_map::DefaultHasher> =
            (0..nbands).map(|_| std::collections::hash_map::DefaultHasher::new()).collect();
        for mesh in meshes {
            let tex = mesh.texture.value;
            for tri in mesh.indices.as_chunks::<3>().0 {
                let (Some(a), Some(b), Some(c)) = (
                    mesh.vertices.get(tri[0] as usize),
                    mesh.vertices.get(tri[1] as usize),
                    mesh.vertices.get(tri[2] as usize),
                ) else {
                    continue;
                };
                let th = tri_hash(a, b, c, tex);
                let (b0, b1) = self.tri_span(a, b, c, nbands);
                for h in hashers.iter_mut().take(b1 + 1).skip(b0) {
                    h.write_u64(th);
                }
            }
        }
        let next: Vec<u64> = hashers.into_iter().map(|h| h.finish()).collect();

        // 哪些带要重画：头一次画、带数变了（尺寸 / DPI 变）就整层，否则逐带比。
        let mut dirty: Vec<(u32, u32)> = Vec::new();
        let fresh = !self.drawn || self.bands.len() != next.len();
        for b in 0..nbands {
            let band_dirty = fresh || self.bands[b] != next[b];
            let (y0, y1) = (b as u32 * BAND, ((b as u32 + 1) * BAND).min(h_px));
            if !band_dirty {
                continue;
            }
            // 相邻带并成一段：一次 `begin` + 一遍网格，比逐带各来一遍省掉重复的三角形建立。
            match dirty.last_mut() {
                Some(last) if last.1 == y0 => last.1 = y1,
                _ => dirty.push((y0, y1)),
            }
        }

        if !dirty.is_empty() {
            self.argb.resize((w_px as usize) * (h_px as usize), 0xFF00_0000 | panel_bg());
            for &(y0, y1) in &dirty {
                self.raster.set_rows(y0, y1);
                self.raster.begin([0, 0, 0, 0]);
                for mesh in meshes {
                    self.raster.draw_mesh(mesh, textures);
                }
                to_argb_rows(self.raster.pixels(), panel_bg(), w_px, (y0, y1), &mut self.argb);
            }
            self.raster.set_rows(0, h_px);
        }

        self.bands = next;
        self.dirty = dirty;
        self.hash = hash;
        self.drawn = true;
    }

    /// 一个三角形盖住的带区间 `[b0, b1]`：顶点 y 按 DPI 折成层内像素行，上下各留 1 px 余量
    /// （抗锯齿边缘可能落在整数线上）。
    fn tri_span(&self, a: &Vertex, b: &Vertex, c: &Vertex, nbands: usize) -> (usize, usize) {
        let oy = self.rect[1];
        let s = self.scale;
        let (y0, y1) = (
            (a.pos[1] - oy).min(b.pos[1] - oy).min(c.pos[1] - oy) * s - 1.0,
            (a.pos[1] - oy).max(b.pos[1] - oy).max(c.pos[1] - oy) * s + 1.0,
        );
        let hi = nbands - 1;
        let b0 = ((y0.max(0.0) as u32) / BAND) as usize;
        let b1 = ((y1.max(0.0) as u32) / BAND) as usize;
        (b0.min(hi), b1.min(hi))
    }

    /// 本层的预乘 RGBA（合成进软目标时用）。
    pub fn pixels(&self) -> &[u8] {
        self.raster.pixels()
    }

    /// 本层落地后的 `0xAARRGGBB`（贴回窗口时用）。
    pub fn argb(&self) -> &[u32] {
        &self.argb
    }

    pub fn drawn(&self) -> bool {
        self.drawn
    }
}

/// 一组网格的外接矩形（pt），向上取整到整点、四边各留 1 pt 余量。
///
/// 用法：`clip` 是这组的裁剪矩形（可能大得离谱，比如画在根 `Ui` 上的「叫回来」按钮），
/// 真正的层只该有内容那么大——外接矩形与裁剪取交，层就不会因为一个按钮变成整屏。
pub fn bounds_of(meshes: &[&Mesh]) -> Option<Rect> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut any = false;
    for mesh in meshes {
        for v in &mesh.vertices {
            any = true;
            x0 = x0.min(v.pos[0]);
            y0 = y0.min(v.pos[1]);
            x1 = x1.max(v.pos[0]);
            y1 = y1.max(v.pos[1]);
        }
    }
    if !any {
        return None;
    }
    Some([x0.floor() - 1.0, y0.floor() - 1.0, (x1.ceil() + 1.0) - (x0.floor() - 1.0), (y1.ceil() + 1.0) - (y0.floor() - 1.0)])
}

/// 两个矩形取交（任一为空给 `None`）。
pub fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

/// 一组网格的指纹：顶点位置 / UV / 颜色 + 索引 + 纹理 id。
///
/// 为什么要指纹而不是「脏区标记」：egui 只标脏区，不告诉我们「这块区域里画的字节变了没有」；
/// 而一帧的网格全在手上，算一遍指纹（几千顶点、几十微秒）比整层重光栅（几毫秒）便宜两个数量级。
pub fn fingerprint(meshes: &[&Mesh]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    meshes.len().hash(&mut h);
    for mesh in meshes {
        mesh.texture.value.hash(&mut h);
        mesh.indices.hash(&mut h);
        for v in &mesh.vertices {
            v.pos[0].to_bits().hash(&mut h);
            v.pos[1].to_bits().hash(&mut h);
            v.uv[0].to_bits().hash(&mut h);
            v.uv[1].to_bits().hash(&mut h);
            v.color.hash(&mut h);
        }
    }
    h.finish()
}

/// 一个三角形的指纹：三个顶点的位置 / UV / 颜色 + 纹理 id。
///
/// 与 [`fingerprint`] 分开：那个判「整层要不要重画」，这个判「哪几条带要重画」，
/// 粒度差一整层——行带脏区全靠它细到三角形。
fn tri_hash(a: &Vertex, b: &Vertex, c: &Vertex, texture: u64) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    texture.hash(&mut h);
    for v in [a, b, c] {
        v.pos[0].to_bits().hash(&mut h);
        v.pos[1].to_bits().hash(&mut h);
        v.uv[0].to_bits().hash(&mut h);
        v.uv[1].to_bits().hash(&mut h);
        v.color.hash(&mut h);
    }
    h.finish()
}

/// 层的像素矩形随 `pt` 矩形与 DPI 变，这里统一换算并夹到窗口里（`None` = 整块在屏幕外）。
pub fn layer_px(rect: Rect, scale: f32, window: (u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (x0, y0, w, h) = pt_rect_px(rect, scale);
    let x1 = (x0 + w).min(window.0);
    let y1 = (y0 + h).min(window.1);
    let x0 = x0.min(x1);
    let y0 = y0.min(y1);
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_ui::win::bridge::{TextureId, Vertex};

    fn tri(x: f32, y: f32) -> Mesh {
        Mesh {
            clip: [0.0, 0.0, 1000.0, 1000.0],
            vertices: vec![
                Vertex { pos: [x, y], uv: [0.0, 0.0], color: 0xFFFF_FFFF },
                Vertex { pos: [x + 10.0, y], uv: [0.0, 0.0], color: 0xFFFF_FFFF },
                Vertex { pos: [x, y + 10.0], uv: [0.0, 0.0], color: 0xFFFF_FFFF },
            ],
            indices: vec![0, 1, 2],
            texture: TextureId { user: false, value: 0 },
        }
    }

    /// 外接矩形包住所有顶点，四边各留 1 pt。
    #[test]
    fn bounds_cover_every_vertex_with_a_point_of_slack() {
        let (a, b) = (tri(20.0, 30.0), tri(100.0, 200.0));
        let r = bounds_of(&[&a, &b]).unwrap();
        assert_eq!(r, [19.0, 29.0, 92.0, 182.0]);
        assert!(bounds_of(&[]).is_none());
    }

    /// 指纹：同样的网格一样、挪一像素就不一样（这是「缓存能不能命中」的判据）。
    #[test]
    fn fingerprint_moves_with_the_pixels() {
        let a = tri(10.0, 10.0);
        let same = tri(10.0, 10.0);
        let moved = tri(11.0, 10.0);
        assert_eq!(fingerprint(&[&a]), fingerprint(&[&same]));
        assert_ne!(fingerprint(&[&a]), fingerprint(&[&moved]));
    }

    /// 层矩形换算：夹到窗口内，整块在屏幕外给 `None`。
    #[test]
    fn layer_px_clamps_to_the_window() {
        assert_eq!(layer_px([10.0, 20.0, 30.0, 40.0], 1.0, (100, 100)), Some((10, 20, 30, 40)));
        assert_eq!(layer_px([90.0, 90.0, 30.0, 40.0], 1.0, (100, 100)), Some((90, 90, 10, 10)));
        assert!(layer_px([200.0, 0.0, 10.0, 10.0], 1.0, (100, 100)).is_none());
    }

    /// 两个矩形取交；不相交给 `None`。
    #[test]
    fn intersect_keeps_the_overlap() {
        assert_eq!(intersect([0.0, 0.0, 10.0, 10.0], [5.0, 5.0, 10.0, 10.0]), Some([5.0, 5.0, 5.0, 5.0]));
        assert!(intersect([0.0, 0.0, 4.0, 4.0], [5.0, 5.0, 10.0, 10.0]).is_none());
    }

    // ── 行带级脏区：只重画变了的带，结果必须与整块重画逐位相同 ──────────────

    use geom23_ui::overlay::TextureRegistry;

    /// 一块实心矩形（两个三角形、顶点色相同）：`color` 是 `0xRRGGBBAA` 的 egui 顶点色。
    fn rect_mesh(x0: f32, y0: f32, x1: f32, y1: f32, color: u32) -> Mesh {
        let v = |x: f32, y: f32| Vertex {
            pos: [x, y],
            uv: [0.0, 0.0],
            color,
        };
        Mesh {
            clip: [-1e4, -1e4, 1e4, 1e4],
            vertices: vec![
                v(x0, y0),
                v(x1, y0),
                v(x1, y1),
                v(x0, y0),
                v(x1, y1),
                v(x0, y1),
            ],
            indices: vec![0, 1, 2, 3, 4, 5],
            texture: TextureId { user: false, value: 0 },
        }
    }

    /// 整块重画一层的 `argb`（对照组：新层、一次画完）。
    fn full_paint(px: (u32, u32, u32, u32), rect: Rect, meshes: &[Mesh]) -> Vec<u32> {
        let mut layer = Layer::new(rect, px, 1.0);
        let refs: Vec<&Mesh> = meshes.iter().collect();
        layer.paint(&refs, &TextureRegistry::new(), 0);
        layer.argb().to_vec()
    }

    /// 只改下面的那条读数 → 只重画那几条带，且**像素与整块重画完全一致**。
    #[test]
    fn partial_repaint_matches_full_repaint() {
        let rect: Rect = [0.0, 0.0, 100.0, 200.0];
        let px = (0, 0, 100, 200);
        let top = rect_mesh(0.0, 0.0, 100.0, 40.0, 0x20_40_60_FF);
        let low = rect_mesh(0.0, 150.0, 100.0, 180.0, 0x80_00_00_FF);

        let mut layer = Layer::new(rect, px, 1.0);
        let first = [&top, &low];
        layer.paint(&first, &TextureRegistry::new(), 1);
        assert_eq!(layer.dirty_rows(), &[(0, 200)], "头一次画：整层");

        // 下面那条换个颜色再画：脏区必须只落在它盖住的那几条带（150..180 → 带 4、5）。
        let low2 = rect_mesh(0.0, 150.0, 100.0, 180.0, 0x00_FF_00_FF);
        let second = [&top, &low2];
        layer.paint(&second, &TextureRegistry::new(), 2);
        let dirty = layer.dirty_rows().to_vec();
        assert_eq!(dirty, vec![(128, 192)], "只有变了的带被重画：{dirty:?}");
        assert_eq!(layer.argb(), full_paint(px, rect, &[top.clone(), low2.clone()]).as_slice());

        // 什么都没改：一条带都不脏（贴着上一帧的像素）。
        layer.paint(&second, &TextureRegistry::new(), 3);
        assert!(layer.dirty_rows().is_empty(), "没变化不该重画任何一条带");
    }

    /// 换落点复用同一块缓冲：尺寸没变就不重建，且整层重画（不许在层里留旧位置的影子）。
    #[test]
    fn retarget_reuses_the_buffer_and_forces_a_full_repaint() {
        let m = rect_mesh(0.0, 0.0, 100.0, 64.0, 0x00_00_FF_FF);
        let mut layer = Layer::new([0.0, 0.0, 100.0, 64.0], (0, 0, 100, 64), 1.0);
        layer.paint(&[&m], &TextureRegistry::new(), 1);
        assert_eq!(layer.dirty_rows(), &[(0, 64)]);
        layer.clear_dirty();
        // 同一尺寸、挪 10 pt：缓冲原地复用，原点跟着走，脏区回到整层。
        layer.retarget([10.0, 0.0, 100.0, 64.0], (20, 0, 100, 64), 1.0);
        assert_eq!(layer.px, (20, 0, 100, 64));
        assert!(!layer.drawn(), "复用之后必须重画");
        layer.paint(&[&m], &TextureRegistry::new(), 2);
        assert_eq!(layer.dirty_rows(), &[(0, 64)], "复用层的第一帧是整层");
    }

    /// 带指纹认得出「挡在前面的东西变了」：同形状、换了先后顺序也要重画（不是简单 XOR）。
    #[test]
    fn band_hash_notices_stacking_order() {
        let rect: Rect = [0.0, 0.0, 100.0, 64.0];
        let a = rect_mesh(0.0, 0.0, 100.0, 64.0, 0x00_00_FF_FF);
        let b = rect_mesh(0.0, 0.0, 100.0, 64.0, 0xFF_00_00_80);
        let mut layer = Layer::new(rect, (0, 0, 100, 64), 1.0);
        layer.paint(&[&a, &b], &TextureRegistry::new(), 1);
        layer.paint(&[&b, &a], &TextureRegistry::new(), 2);
        assert_eq!(layer.dirty_rows(), &[(0, 64)], "换了叠放顺序 = 像素变了");
    }
}
