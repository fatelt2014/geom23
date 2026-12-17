// USD 符合性待核：未过契约 §21 三闸
//! 是什么：CPU 侧光栅器：把 [`crate::win::bridge::FrameOutput`] 的网格画进 [`RgbaBuffer`]。
//! 参数和返回：[`Rasterizer]；`begin` 清屏、`apply_output` 上传纹理并逐三角形落笔。
//! 一般用法：不认识 egui；只消费 bridge 自家的 `Mesh` / `Vertex` / `TextureUpload`。
//! 约束：本模块零 egui 标识符；混合是预乘 over；裁剪矩形与缓冲边界双重裁剪；纹理最近邻采样。

use super::buffer::RgbaBuffer;
use super::registry::TextureRegistry;
use crate::win::bridge::{FrameOutput, Mesh, TextureId, Vertex};

/// 解码预乘打包色 `0xAARRGGBB` → `[r, g, b, a]`（均预乘）。
fn decode_color(packed: u32) -> [u8; 4] {
    [
        ((packed >> 16) & 0xFF) as u8,
        ((packed >> 8) & 0xFF) as u8,
        (packed & 0xFF) as u8,
        ((packed >> 24) & 0xFF) as u8,
    ]
}

/// CPU 光栅器：持有一块像素缓冲，逐帧重画**一块矩形**（见 `00_doc/00_必读/03_geom23 USD 规范.md §三`）。
///
/// 它不持有纹理注册表：字体图集是一份全局资源，一扇面板一块光栅器时各存一份会互相覆盖。
/// 纹理表由调用方（`demo_ui` 的 `Live`）持有，画的时候借进来。
pub struct Rasterizer {
    buffer: RgbaBuffer,
    /// 逻辑点 → 像素的比（DPI）。egui 的交出来的顶点是**逻辑点**，
    /// 缓冲是**像素**：2 倍屏上不乘这一下，界面只有左上四分之一块、字小一半。
    ppp: f32,
    /// 这块缓冲左上角在屏幕上的位置（pt）。顶点与裁剪都先减它，于是「层」只画自己那点地方。
    origin: (f32, f32),
    /// 只重画的**行窗**（像素，半开 `[y0, y1)`）。层内脏区按行带重画时用它：
    /// 行窗外的像素一个都不碰，画出来的结果与整块重画**逐位相同**（见 `set_rows`）。
    rows: (u32, u32),
}

impl Rasterizer {
    /// 建一块 `width × height` 的 CPU 缓冲。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            buffer: RgbaBuffer::new(width, height),
            ppp: 1.0,
            origin: (0.0, 0.0),
            rows: (0, height),
        }
    }

    /// 限定本帧只重画 `[y0, y1)` 这些行（像素）。`set_rows(0, height)` 复位成整块。
    ///
    /// 为什么它是对的：光栅化是**逐像素独立**的（每个像素只按网格顺序混合一次），
    /// 所以「只画这段行」和「整块画完再取这段行」的结果一模一样——行窗只是把扫描范围缩掉，
    /// 不改任何像素的值。层因此可以只重画变了几条的读数，而不动 83 万像素的底板。
    pub fn set_rows(&mut self, y0: u32, y1: u32) {
        let h = self.buffer.height();
        let y0 = y0.min(h);
        self.rows = (y0, y1.clamp(y0, h));
    }

    /// 当前行窗 `[y0, y1)`。
    pub const fn rows(&self) -> (u32, u32) {
        self.rows
    }

    /// 逻辑点 → 像素的比。egui 的顶点是逻辑点，多屏 DPI 下必须乘它。
    pub fn set_ppp(&mut self, ppp: f32) {
        self.ppp = if ppp.is_finite() && ppp > 0.0 {
            ppp
        } else {
            1.0
        };
    }

    /// 缓冲左上角在屏幕上的位置（pt）。一层只画自己那块矩形时，顶点坐标要减它。
    pub fn set_origin(&mut self, x: f32, y: f32) {
        self.origin = (x, y);
    }

    pub const fn width(&self) -> u32 {
        self.buffer.width()
    }

    pub const fn height(&self) -> u32 {
        self.buffer.height()
    }

    /// 裸像素切片（预乘 `[r,g,b,a]`，自上而下）。
    pub fn pixels(&self) -> &[u8] {
        self.buffer.pixels()
    }

    /// 底层缓冲（排障 / 合成时取区域用）。
    pub fn buffer(&self) -> &RgbaBuffer {
        &self.buffer
    }

    /// 清屏为本帧背景（预乘 RGBA）。纹理注册表保留跨帧（图集不该每帧重建）。
    ///
    /// 只清**行窗内**的行：行窗外的像素是上一帧画好的，跳过它们正是脏区优化的全部意义。
    pub fn begin(&mut self, bg: [u8; 4]) {
        let (y0, y1) = self.rows;
        if y0 == 0 && y1 == self.buffer.height() {
            self.buffer.clear(bg);
            return;
        }
        let w = self.buffer.width() as usize;
        let stride = w * 4;
        let px = self.buffer.pixels_mut();
        let (y0, y1) = (y0 as usize, (y1 as usize).min(px.len() / stride.max(1)));
        for row in y0..y1 {
            for dst in px[row * stride..(row + 1) * stride].chunks_exact_mut(4) {
                dst.copy_from_slice(&bg);
            }
        }
    }

    /// 应用一帧输出：先上传纹理、画网格、最后释放纹理（顺序反了会清掉还在用的图集）。
    ///
    /// 整窗一块缓冲时用这条；按面板拆层时用 [`Rasterizer::draw_mesh`] 逐组画，
    /// 上传/释放由调用方在**所有层画完之前/之后**各做一次（图集只有一份）。
    pub fn apply_output(&mut self, out: &FrameOutput, textures: &mut TextureRegistry) {
        for upload in &out.textures {
            textures.apply(upload);
        }
        for mesh in &out.meshes {
            self.draw_mesh(mesh, textures);
        }
        for freed in &out.freed_textures {
            textures.free(*freed);
        }
    }

    /// 画一条网格。`textures` 是调用方持有的图集（同帧内多层共用一份）。
    pub fn draw_mesh(&mut self, mesh: &Mesh, textures: &TextureRegistry) {
        // egui 的顶点/裁剪都是**逻辑点**，缓冲是**像素**：整块乘 ppp 再落笔。
        let p = self.ppp;
        let (ox, oy) = self.origin;
        let [clip_x0, clip_y0, clip_x1, clip_y1] = mesh.clip;
        let clip_x0 = clip_x0 - ox;
        let clip_y0 = clip_y0 - oy;
        let clip_x1 = clip_x1 - ox;
        let clip_y1 = clip_y1 - oy;
        let w = self.buffer.width();
        let h = self.buffer.height();

        // 裁剪矩形 ∩ 缓冲边界 ∩ 行窗。半开区间 [x0, x1)。
        let x0 = (clip_x0 * p).max(0.0).floor() as u32;
        let y0 = ((clip_y0 * p).max(0.0).floor() as u32).max(self.rows.0);
        let x1 = (clip_x1 * p).min(w as f32).ceil() as u32;
        let y1 = (clip_y1 * p).min(h as f32).ceil() as u32;
        let y1 = y1.min(self.rows.1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let verts = &mesh.vertices;
        for tri in mesh.indices.chunks_exact(3) {
            let (Some(a), Some(b), Some(c)) = (
                verts.get(tri[0] as usize),
                verts.get(tri[1] as usize),
                verts.get(tri[2] as usize),
            ) else {
                continue;
            };
            self.draw_triangle(a, b, c, mesh.texture, textures, x0, y0, x1, y1, p);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_triangle(
        &mut self,
        v0: &Vertex,
        v1: &Vertex,
        v2: &Vertex,
        texture: TextureId,
        textures: &TextureRegistry,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
        ppp: f32,
    ) {
        let (ox, oy) = self.origin;
        let (x0p, y0p) = ((v0.pos[0] - ox) * ppp, (v0.pos[1] - oy) * ppp);
        let (x1p, y1p) = ((v1.pos[0] - ox) * ppp, (v1.pos[1] - oy) * ppp);
        let (x2p, y2p) = ((v2.pos[0] - ox) * ppp, (v2.pos[1] - oy) * ppp);

        // 先按包围盒踢掉窗外的三角形，再算面积与边函数：层内按行带重画时，**绝大多数三角形
        // 都不在这一次的行窗里**（一扇面板 300 个三角形、一行窗只盖 32 行），
        // 旧写法给每个三角形都算一遍三条边函数，白算 90% 以上。
        if x0p.max(x1p).max(x2p) < x0 as f32
            || x0p.min(x1p).min(x2p) > x1 as f32
            || y0p.max(y1p).max(y2p) < y0 as f32
            || y0p.min(y1p).min(y2p) > y1 as f32
        {
            return;
        }

        let raw_area = (x1p - x0p) * (y2p - y0p) - (y1p - y0p) * (x2p - x0p);
        if raw_area.abs() < f32::EPSILON {
            return;
        }
        // 统一到「面积 > 0」的朝向：三个边函数同乘一个符号，于是「在三角形内」= `e ≥ lim`。
        let sign = if raw_area > 0.0 { 1.0 } else { -1.0 };
        let area = raw_area * sign;
        let inv = 1.0 / area;
        let lim = -1e-4 * area;

        // 包围盒再夹到裁剪区间。
        let bx0 = x0.max(x0p.min(x1p).min(x2p).floor() as u32);
        let by0 = y0.max(y0p.min(y1p).min(y2p).floor() as u32);
        let bx1 = x1.min(x0p.max(x1p).max(x2p).ceil() as u32);
        let by1 = y1.min(y0p.max(y1p).max(y2p).ceil() as u32);
        if bx0 >= bx1 || by0 >= by1 {
            return;
        }

        // 纹理**每三角形解析一次**（每像素一次 `HashMap` 查找曾是这一层最大的单项开销）。
        let tex = textures.entry(texture);
        let buf = &mut self.buffer;

        // 纯色三角形（三点 UV 相同）**不必逐像素采样**：egui 的实心矩形都贴在字体图集的 (0,0)，
        // 那次采样是常量，直接折进顶点色。逐像素只剩插值 + 混合——这是面板耗时从 36ms 掉到个位数的关键。
        let solid = v0.uv == v1.uv && v1.uv == v2.uv;
        let tint: [u16; 4] = match (solid, tex) {
            (true, Some(t)) => {
                let c = t.sample(v0.uv[0], v0.uv[1]);
                [c[0] as u16, c[1] as u16, c[2] as u16, c[3] as u16]
            }
            _ => [255, 255, 255, 255],
        };
        let sample_tex = !solid && tex.is_some();

        // 恒色免插值：窗底板 / 投影 / 描边 / 分隔线都是单色，走这条快路。
        let flat = solid && v0.color == v1.color && v1.color == v2.color;
        let flat_src = if flat {
            let c = decode_color(v0.color);
            let mut out = [0u8; 4];
            for i in 0..4 {
                out[i] = (c[i] as f32 * tint[i] as f32 / 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            out
        } else {
            [0, 0, 0, 0]
        };
        if flat && flat_src[3] == 0 {
            return;
        }

        // 边函数 `e_k(x, y) = a_k·x + b_k·y + c_k`（已乘朝向符号），重心坐标就是 `e_k / area`：
        // 逐像素只做加法，不再每像素算两条叉积再除（旧写法每像素 3 次除法 + 整块包围盒扫描）。
        let (e0a, e0b, e0c) = (
            (y1p - y2p) * sign,
            (x2p - x1p) * sign,
            (x1p * y2p - y1p * x2p) * sign,
        );
        let (e1a, e1b, e1c) = (
            (y2p - y0p) * sign,
            (x0p - x2p) * sign,
            (x2p * y0p - y2p * x0p) * sign,
        );
        let (e2a, e2b, e2c) = (
            (y0p - y1p) * sign,
            (x1p - x0p) * sign,
            (x0p * y1p - y0p * x1p) * sign,
        );

        // 属性也做成线性函数：`A(x, y) = (e0·a0 + e1·a1 + e2·a2) / area`，
        // 沿行只加一个常数步长。通道**分开插值**（打包成 u32 再插会抹掉低 8 位）。
        // 颜色通道预先乘上纹理常量色 `tint/255`，于是「顶点色 × 纹理」也变成一次线性插值。
        let ch = |v: &Vertex, shift: u32, tint: u16| -> f32 {
            ((v.color >> shift) & 0xFF) as f32 * tint as f32 / 255.0
        };
        let attrs: [[f32; 3]; 6] = [
            [
                ch(v0, 24, tint[0]),
                ch(v1, 24, tint[0]),
                ch(v2, 24, tint[0]),
            ],
            [
                ch(v0, 16, tint[1]),
                ch(v1, 16, tint[1]),
                ch(v2, 16, tint[1]),
            ],
            [ch(v0, 8, tint[2]), ch(v1, 8, tint[2]), ch(v2, 8, tint[2])],
            [ch(v0, 0, tint[3]), ch(v1, 0, tint[3]), ch(v2, 0, tint[3])],
            [v0.uv[0], v1.uv[0], v2.uv[0]],
            [v0.uv[1], v1.uv[1], v2.uv[1]],
        ];
        let mut step = [0.0f32; 6];
        for (i, a) in attrs.iter().enumerate() {
            step[i] = e0a * a[0] + e1a * a[1] + e2a * a[2];
        }

        let width = buf.width() as usize;
        let pixels = buf.pixels_mut();
        for py in by0..by1 {
            let y = py as f32 + 0.5;
            let c0 = e0b * y + e0c;
            let c1 = e1b * y + e1c;
            let c2 = e2b * y + e2c;
            // 三条半平面在这一行上的交集：**只扫真正盖到的像素**。
            // 旧写法每个三角形都扫整块包围盒，阴影那 292 个三角形因此要测几千万次。
            let mut lo = bx0 as f32;
            let mut hi = bx1 as f32;
            let mut empty = false;
            for (a, c) in [(e0a, c0), (e1a, c1), (e2a, c2)] {
                if a > 1e-9 {
                    lo = lo.max((lim - c) / a);
                } else if a < -1e-9 {
                    hi = hi.min((lim - c) / a);
                } else if c < lim {
                    empty = true;
                }
            }
            if empty || lo >= hi {
                continue;
            }
            // 像素中心 `x + 0.5` 必须落在 `[lo, hi]`。
            let px0 = ((lo - 0.5).ceil() as i64).clamp(bx0 as i64, bx1 as i64) as usize;
            let px1 = (((hi - 0.5).floor() as i64) + 1).clamp(bx0 as i64, bx1 as i64) as usize;
            if px0 >= px1 {
                continue;
            }
            let mut f = [0.0f32; 6];
            if !flat {
                let xs = px0 as f32 + 0.5;
                let e0 = e0a * xs + c0;
                let e1 = e1a * xs + c1;
                let e2 = e2a * xs + c2;
                for (i, a) in attrs.iter().enumerate() {
                    f[i] = e0 * a[0] + e1 * a[1] + e2 * a[2];
                }
            }
            let base = (py as usize * width + px0) * 4;
            let row = &mut pixels[base..base + (px1 - px0) * 4];
            // 恒色三角形是绝对大头（投影 / 底板 / 描边 / 分隔线）：整行按 `u32` 字混合，
            // 四个通道一次算完，不再逐字节读改写。
            if flat {
                let sa = flat_src[3] as u32;
                if sa == 255 {
                    for dst in row.chunks_exact_mut(4) {
                        dst.copy_from_slice(&flat_src);
                    }
                } else {
                    // 预乘 over：`out = src + dst·(255-a)/255`，SWAR 一次处理 RGBA 四个通道。
                    let inva = 255 - sa;
                    let src_word = u32::from_le_bytes(flat_src);
                    for dst in row.chunks_exact_mut(4) {
                        let d = u32::from_le_bytes([dst[0], dst[1], dst[2], dst[3]]);
                        let rb = (((d & 0x00FF_00FF) * inva + 0x0080_0080) >> 8) & 0x00FF_00FF;
                        let ag =
                            ((((d >> 8) & 0x00FF_00FF) * inva + 0x0080_0080) >> 8) & 0x00FF_00FF;
                        let out = src_word.wrapping_add(rb | (ag << 8));
                        dst.copy_from_slice(&out.to_le_bytes());
                    }
                }
                continue;
            }
            for dst in row.chunks_exact_mut(4) {
                // **先测 alpha**：字形四边形里近一半像素是全透明的（每个字形一个紧包围盒，
                // 笔画只占其中一部分）。旧写法先算四个通道再判 `sa == 0`，透明像素的采样、
                // 调制、混合全白算——这是文字这一路（唯一不可省的路）最便宜的一刀。
                let a = (f[3] * inv + 0.5) as u8;
                if a != 0 {
                    let mut src = [
                        (f[0] * inv + 0.5) as u8,
                        (f[1] * inv + 0.5) as u8,
                        (f[2] * inv + 0.5) as u8,
                        a,
                    ];
                    if sample_tex {
                        if let Some(t) = tex {
                            src = multiply_premultiplied(t.sample(f[4] * inv, f[5] * inv), src);
                        }
                    }
                    // 预乘 over；两档快路：全透明跳过（上面已排掉）、全不透明直接覆盖。
                    let sa = src[3] as u32;
                    if sa == 255 {
                        dst.copy_from_slice(&src);
                    } else if sa != 0 {
                        // 与恒色三角形同一套 SWAR：一次算完 RGBA 四个通道，不再逐通道除 255。
                        let inva = 255 - sa;
                        let src_word = u32::from_le_bytes(src);
                        let d = u32::from_le_bytes([dst[0], dst[1], dst[2], dst[3]]);
                        let rb = (((d & 0x00FF_00FF) * inva + 0x0080_0080) >> 8) & 0x00FF_00FF;
                        let ag =
                            ((((d >> 8) & 0x00FF_00FF) * inva + 0x0080_0080) >> 8) & 0x00FF_00FF;
                        let out = src_word.wrapping_add(rb | (ag << 8));
                        dst.copy_from_slice(&out.to_le_bytes());
                    }
                }
                for (i, s) in step.iter().enumerate() {
                    f[i] += s;
                }
            }
        }
    }
}

/// 预乘分量相乘：`out = tex * vc / 255`（预乘调制，常用于图集颜色 × 顶点色）。
fn multiply_premultiplied(tex: [u8; 4], vc: [u8; 4]) -> [u8; 4] {
    [
        ((tex[0] as u16 * vc[0] as u16) / 255) as u8,
        ((tex[1] as u16 * vc[1] as u16) / 255) as u8,
        ((tex[2] as u16 * vc[2] as u16) / 255) as u8,
        ((tex[3] as u16 * vc[3] as u16) / 255) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::bridge::TextureUpload;

    fn solid_mesh(clip: [f32; 4], verts: Vec<Vertex>, indices: Vec<u32>) -> Mesh {
        Mesh {
            clip,
            vertices: verts,
            indices,
            texture: TextureId {
                user: false,
                value: 0,
            },
        }
    }

    fn quad(x: f32, y: f32, w: f32, h: f32, color: u32) -> Mesh {
        let verts = vec![
            Vertex {
                pos: [x, y],
                uv: [0.0, 0.0],
                color,
            },
            Vertex {
                pos: [x + w, y],
                uv: [1.0, 0.0],
                color,
            },
            Vertex {
                pos: [x + w, y + h],
                uv: [1.0, 1.0],
                color,
            },
            Vertex {
                pos: [x, y + h],
                uv: [0.0, 1.0],
                color,
            },
        ];
        solid_mesh([0.0, 0.0, 100.0, 100.0], verts, vec![0, 1, 2, 0, 2, 3])
    }

    #[test]
    fn opaque_quad_fills_its_rect() {
        let mut r = Rasterizer::new(8, 8);
        let mut regs = TextureRegistry::new();
        r.begin([0, 0, 0, 0]);
        // 不透明白色，覆盖 2..6 行、2..6 列。
        let white = 0xFFFFFFFF;
        r.apply_output(
            &FrameOutput {
                meshes: vec![quad(2.0, 2.0, 4.0, 4.0, white)],
                textures: Vec::new(),
                freed_textures: Vec::new(),
                cursor: Default::default(),
                repaint_requested: false,
            },
            &mut regs,
        );
        // 内部白。
        assert_eq!(r.buffer().pixel(3, 3), Some([255, 255, 255, 255]));
        // 外部仍透明。
        assert_eq!(r.buffer().pixel(0, 0), Some([0, 0, 0, 0]));
        assert_eq!(r.buffer().pixel(7, 7), Some([0, 0, 0, 0]));
    }

    #[test]
    fn clip_rect_excludes_outside_pixels() {
        let mut r = Rasterizer::new(8, 8);
        let mut regs = TextureRegistry::new();
        r.begin([0, 0, 0, 0]);
        // 整屏白色四边形，但裁剪矩形只留 0..4 × 0..4。
        let mut m = quad(0.0, 0.0, 8.0, 8.0, 0xFFFFFFFF);
        m.clip = [0.0, 0.0, 4.0, 4.0];
        r.apply_output(
            &FrameOutput {
                meshes: vec![m],
                textures: Vec::new(),
                freed_textures: Vec::new(),
                cursor: Default::default(),
                repaint_requested: false,
            },
            &mut regs,
        );
        // 裁剪内白。
        assert_eq!(r.buffer().pixel(3, 3), Some([255, 255, 255, 255]));
        // 裁剪外透明。
        assert_eq!(r.buffer().pixel(5, 5), Some([0, 0, 0, 0]));
        assert_eq!(r.buffer().pixel(3, 5), Some([0, 0, 0, 0]));
    }

    #[test]
    fn texture_atlas_is_sampled_and_modulated() {
        let mut r = Rasterizer::new(2, 1);
        let mut regs = TextureRegistry::new();
        r.begin([0, 0, 0, 0]);
        // 图集：左半红、右半绿（全不透明）。
        let tex = TextureId {
            user: false,
            value: 0,
        };
        let upload = TextureUpload {
            id: tex,
            size: [2, 1],
            offset: None,
            rgba: vec![255, 0, 0, 255, 0, 255, 0, 255],
        };
        // 顶点色用白色调制，不改变图集颜色。
        let verts = vec![
            Vertex {
                pos: [0.0, 0.0],
                uv: [0.0, 0.0],
                color: 0xFFFFFFFF,
            },
            Vertex {
                pos: [2.0, 0.0],
                uv: [1.0, 0.0],
                color: 0xFFFFFFFF,
            },
            Vertex {
                pos: [2.0, 1.0],
                uv: [1.0, 1.0],
                color: 0xFFFFFFFF,
            },
            Vertex {
                pos: [0.0, 1.0],
                uv: [0.0, 1.0],
                color: 0xFFFFFFFF,
            },
        ];
        let mesh = Mesh {
            clip: [0.0, 0.0, 2.0, 1.0],
            vertices: verts,
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: tex,
        };
        r.apply_output(
            &FrameOutput {
                meshes: vec![mesh],
                textures: vec![upload],
                freed_textures: Vec::new(),
                cursor: Default::default(),
                repaint_requested: false,
            },
            &mut regs,
        );
        assert_eq!(r.buffer().pixel(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(r.buffer().pixel(1, 0), Some([0, 255, 0, 255]));
    }

    #[test]
    fn freed_texture_drops_out_after_frame() {
        let mut r = Rasterizer::new(1, 1);
        let mut regs = TextureRegistry::new();
        let tex = TextureId {
            user: false,
            value: 9,
        };
        let upload = TextureUpload {
            id: tex,
            size: [1, 1],
            offset: None,
            rgba: vec![12, 34, 56, 255],
        };
        let tri = || {
            let verts = vec![
                Vertex {
                    pos: [0.0, 0.0],
                    uv: [0.0, 0.0],
                    color: 0xFFFFFFFF,
                },
                Vertex {
                    pos: [1.0, 0.0],
                    uv: [0.0, 0.0],
                    color: 0xFFFFFFFF,
                },
                Vertex {
                    pos: [0.0, 1.0],
                    uv: [0.0, 0.0],
                    color: 0xFFFFFFFF,
                },
            ];
            Mesh {
                clip: [0.0, 0.0, 1.0, 1.0],
                vertices: verts,
                indices: vec![0, 1, 2],
                texture: tex,
            }
        };
        // 第 1 帧：上传、画、随后释放（同帧先画后释放，本帧仍可用图集）。
        r.begin([0, 0, 0, 0]);
        r.apply_output(
            &FrameOutput {
                meshes: vec![tri()],
                textures: vec![upload],
                freed_textures: vec![tex],
                cursor: Default::default(),
                repaint_requested: false,
            },
            &mut regs,
        );
        // 第 2 帧：再引用同一 id，图集已释放 → 回退到顶点色（白），而不是图集像素。
        r.begin([0, 0, 0, 0]);
        r.apply_output(
            &FrameOutput {
                meshes: vec![tri()],
                textures: Vec::new(),
                freed_textures: Vec::new(),
                cursor: Default::default(),
                repaint_requested: false,
            },
            &mut regs,
        );
        assert_eq!(r.buffer().pixel(0, 0), Some([255, 255, 255, 255]));
    }

    #[test]
    fn missing_texture_falls_back_to_vertex_color() {
        let mut r = Rasterizer::new(1, 1);
        let mut regs = TextureRegistry::new();
        r.begin([0, 0, 0, 0]);
        let unknown = TextureId {
            user: true,
            value: 42,
        };
        let verts = vec![
            Vertex {
                pos: [0.0, 0.0],
                uv: [0.0, 0.0],
                color: 0xFFFF0000,
            },
            Vertex {
                pos: [1.0, 0.0],
                uv: [0.0, 0.0],
                color: 0xFFFF0000,
            },
            Vertex {
                pos: [0.0, 1.0],
                uv: [0.0, 0.0],
                color: 0xFFFF0000,
            },
        ];
        let mesh = Mesh {
            clip: [0.0, 0.0, 1.0, 1.0],
            vertices: verts,
            indices: vec![0, 1, 2],
            texture: unknown,
        };
        r.apply_output(
            &FrameOutput {
                meshes: vec![mesh],
                textures: Vec::new(),
                freed_textures: Vec::new(),
                cursor: Default::default(),
                repaint_requested: false,
            },
            &mut regs,
        );
        assert_eq!(r.buffer().pixel(0, 0), Some([255, 0, 0, 255]));
    }
}
