// USD 符合性待核：未过契约 §21 三闸
//! 是什么：PBR 六通道贴图：Image / TextureSet / SurfaceSample 与四种程序化材质（木 / 石 / 锈 / 铜锈）。
//! 参数和返回：Image::{new, sample}；TextureSet::sample(uv) -> SurfaceSample；MaterialKind::{ALL, textures}。
//! 一般用法：贴图确定性生成（256²，只依赖 core::math::Rand），采样走 TextureSet::sample 取五通道。
//! 用在案例：geom23-pipeline 的 raytrace_v2（贴图球）、geom23-3d::render::raytrace::material
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-render（原 raytrace_v2/texture.rs）。
//!
//! 命名：通道 diffuse_color / metal_rough / normal / ao；metallic/roughness 打包约定自定。
//! 色彩：diffuse_color 线性↔sRGB 走 `Rgba`（`10` §一/§二）；数据图不过 sRGB（`10` §二「数据不二次编码」）。
//! 公式：四种程序化图案、值噪声 / fbm、高度场→法线（中心差分）、AO（凹处遮蔽）均为程序化近似；
//!   只规定 AO 用法（只压漫反射）。

use geom23_core::math::rand::Rand;

/// 越界采样的四档行为（USD `UsdUVTexture.inputs:wrapS` / `wrapT`，规范 §8 M14 / §18）。
///
/// 与 `geom23_usd::WrapMode` **同名同序**：`render` 按依赖规则不依赖 `usd`，
/// 装配层（`3D::render::assemble`）做一次映射，两边取值必须一一对应。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapMode {
    /// 平铺（缺省）：`[0,1)` 之外按整数周期重复。
    #[default]
    Repeat,
    /// 夹取：越界取最近的边界像素。
    Clamp,
    /// 镜像：每个周期翻转一次采样坐标。
    Mirror,
    /// 黑边：`[0,1]` 之外一律取透明黑 `(0,0,0,0)`（USD `black`）。
    Black,
}

impl WrapMode {
    /// U / V 两轴都用同一档时的数组（`Image::wrap` 的形态）。
    pub const fn pair(self) -> [WrapMode; 2] {
        [self, self]
    }

    /// 把整数像素坐标折进 `0..n`；`Black` 越界返回 `None`（由采样器取透明黑）。
    pub fn wrap_index(self, i: i32, n: usize) -> Option<usize> {
        if n == 0 {
            return None;
        }
        let n = n as i32;
        match self {
            WrapMode::Repeat => Some(i.rem_euclid(n) as usize),
            WrapMode::Clamp => Some(i.clamp(0, n - 1) as usize),
            WrapMode::Mirror => {
                let p = 2 * n;
                let m = i.rem_euclid(p);
                Some(if m < n { m } else { p - 1 - m } as usize)
            }
            WrapMode::Black => {
                if (0..n).contains(&i) {
                    Some(i as usize)
                } else {
                    None
                }
            }
        }
    }
}

/// 一张灰度/彩色贴图：宽高 + RGBA 浮点（线性，法线贴图存的是 [-1,1] 编码到 [0,1]）。
///
/// **行序**：`px[0]` 是 `V = 0` 那一行（§8 `ImageRef` / §27.5）。解码器给的「顶行在前」
/// 只在 `texture_from_rgba8` 一处翻行，采样器不再翻 V。
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    /// 四个通道；diffuse_color 用 rgb、mr 用 r=metallic/g=roughness、normal 用 rgb、ao 用 r。
    /// 索引 = `v_row * w + u_col`，`v_row = 0` 是 `V = 0` 的底行。
    pub px: Vec<[f32; 4]>,
    /// U / V 两轴的越界行为（缺省 `Repeat`，与 USD 缺省一致）。
    pub wrap: [WrapMode; 2],
}

impl Image {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w: w.max(1),
            h: h.max(1),
            px: vec![[0.0; 4]; w.max(1) * h.max(1)],
            wrap: WrapMode::Repeat.pair(),
        }
    }

    /// 只改 U / V 的越界档（链式写法）。
    pub fn with_wrap(mut self, wrap: [WrapMode; 2]) -> Self {
        self.wrap = wrap;
        self
    }

    /// 只改 U / V 的越界档（原地写法，`Image` 不实现 `Copy`）。
    pub fn set_wrap(&mut self, wrap: [WrapMode; 2]) {
        self.wrap = wrap;
    }

    /// 双线性采样（uv 越界按 `wrap` 两轴各自的档位处理，§18 `wrapS` / `wrapT`）。
    pub fn sample(&self, uv: [f32; 2]) -> [f32; 4] {
        let (wu, wv) = (self.wrap[0], self.wrap[1]);
        let x = uv[0] * self.w as f32 - 0.5;
        let y = uv[1] * self.h as f32 - 0.5;
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let at = |ix: i32, iy: i32| {
            match (
                wu.wrap_index(ix, self.w),
                wv.wrap_index(iy, self.h),
            ) {
                (Some(ix), Some(iy)) => self.px[iy * self.w + ix],
                // `Black` 越界：透明黑（与 USD `black` 一档一致）。
                _ => [0.0; 4],
            }
        };
        let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
        let mut out = [0.0; 4];
        for k in 0..4 {
            let top = a[k] * (1.0 - fx) + b[k] * fx;
            let bot = c[k] * (1.0 - fx) + d[k] * fx;
            out[k] = top * (1.0 - fy) + bot * fy;
        }
        out
    }
}

/// 一套 PBR 贴图。
#[derive(Clone, Debug)]
pub struct TextureSet {
    pub diffuse_color: Image,
    /// r = metallic, g = roughness。
    pub metal_rough: Image,
    /// 法线贴图：rgb 存编码后的切线空间法线。
    pub normal: Image,
    /// r = 环境遮蔽。
    pub occlusion: Image,
}

/// 采样结果（线性空间）。
#[derive(Clone, Copy, Debug)]
pub struct SurfaceSample {
    pub diffuse_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    /// 切线空间法线，已解码到 [-1,1]。
    pub normal: [f32; 3],
    pub occlusion: f32,
}

impl TextureSet {
    pub fn sample(&self, uv: [f32; 2]) -> SurfaceSample {
        let a = self.diffuse_color.sample(uv);
        let mr = self.metal_rough.sample(uv);
        let n = self.normal.sample(uv);
        let ao = self.occlusion.sample(uv);
        SurfaceSample {
            diffuse_color: [a[0], a[1], a[2]],
            metallic: mr[0].clamp(0.0, 1.0),
            roughness: mr[1].clamp(0.04, 1.0),
            normal: [n[0] * 2.0 - 1.0, n[1] * 2.0 - 1.0, n[2] * 2.0 - 1.0],
            occlusion: ao[0].clamp(0.0, 1.0),
        }
    }
}

/// 四种材质。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialKind {
    Wood,
    Stone,
    Rust,
    Verdigris,
}

impl MaterialKind {
    pub const ALL: [MaterialKind; 4] = [
        MaterialKind::Wood,
        MaterialKind::Stone,
        MaterialKind::Rust,
        MaterialKind::Verdigris,
    ];
    pub fn label(self) -> &'static str {
        match self {
            MaterialKind::Wood => "木头",
            MaterialKind::Stone => "石头",
            MaterialKind::Rust => "铁锈",
            MaterialKind::Verdigris => "铜锈",
        }
    }

    /// 生成这一材质的整套贴图（256×256，确定性）。
    pub fn textures(self) -> TextureSet {
        const W: usize = 256;
        const H: usize = 256;
        let mut diffuse_color = Image::new(W, H);
        let mut mr = Image::new(W, H);
        let mut normal = Image::new(W, H);
        let mut ao = Image::new(W, H);
        // 高度场：先生成，再用法线贴图从中求梯度（一套公式，四种图案）。
        let mut height = vec![0.0f32; W * H];
        for y in 0..H {
            for x in 0..W {
                let u = x as f32 / W as f32;
                let v = y as f32 / H as f32;
                let (rgb, metallic, roughness, h) = match self {
                    MaterialKind::Wood => wood(u, v),
                    MaterialKind::Stone => stone(u, v),
                    MaterialKind::Rust => rust(u, v),
                    MaterialKind::Verdigris => verdigris(u, v),
                };
                let i = y * W + x;
                diffuse_color.px[i] = [rgb[0], rgb[1], rgb[2], 1.0];
                mr.px[i] = [metallic, roughness, 0.0, 1.0];
                height[i] = h;
            }
        }
        // 法线 + AO 从高度场推（central difference）。
        for y in 0..H {
            for x in 0..W {
                let i = y * W + x;
                let l = height[y * W + (x + W - 1) % W];
                let r = height[y * W + (x + 1) % W];
                let d = height[((y + H - 1) % H) * W + x];
                let u = height[((y + 1) % H) * W + x];
                let nx = (l - r) * 2.5;
                let ny = (d - u) * 2.5;
                let nz = 1.0;
                let len = (nx * nx + ny * ny + nz * nz).sqrt();
                normal.px[i] = [
                    (nx / len * 0.5 + 0.5),
                    (ny / len * 0.5 + 0.5),
                    (nz / len * 0.5 + 0.5),
                    1.0,
                ];
                // AO：凹处变暗、凸处不受遮（AO 只压漫反射）。
                // 邻域平均高于自己 = 自己在凹谷 → 被周围挡住；低于自己 = 凸起 → 无遮蔽。
                let avg = (l + r + d + u) * 0.25;
                // 高度场量级只有 0..0.5，乘 10 把「凹多少」换算到 0..1 的遮蔽比例。
                let occ = ((avg - height[i]) * 10.0).clamp(0.0, 1.0);
                ao.px[i] = [(1.0 - occ * 0.8).clamp(0.2, 1.0), 0.0, 0.0, 1.0];
            }
        }
        TextureSet {
            diffuse_color,
            metal_rough: mr,
            normal,
            occlusion: ao,
        }
    }
}

// ── 四种程序化图案（返回线性 rgb / metallic / roughness / height）─────────

/// 木头：沿 v 的年轮条纹 + 细纤维噪声。
fn wood(u: f32, v: f32) -> ([f32; 3], f32, f32, f32) {
    let grain = (v * 42.0 + noise2(u * 6.0, v * 6.0) * 3.0).sin() * 0.5 + 0.5;
    let fiber = noise2(u * 120.0, v * 18.0) * 0.5 + 0.5;
    let h = grain * 0.6 + fiber * 0.4;
    let base = [
        0.42 + grain * 0.22,
        0.24 + grain * 0.14,
        0.11 + grain * 0.07,
    ];
    (base, 0.0, 0.55 + fiber * 0.25, h * 0.35)
}

/// 石头：多倍频颗粒噪声 + 裂纹。
fn stone(u: f32, v: f32) -> ([f32; 3], f32, f32, f32) {
    let n = fbm(u * 8.0, v * 8.0, 4);
    let crack = (fbm(u * 16.0, v * 16.0, 3) - 0.45).abs();
    let ch = if crack < 0.04 { 0.6 } else { 0.0 };
    let h = n * 0.7 + ch * 0.3;
    let g = 0.32 + n * 0.28 - ch * 0.2;
    ([g * 1.02, g, g * 0.96], 0.0, 0.72 + n * 0.18, h * 0.5)
}

/// 铁锈：金属基底 + 斑驳锈迹（锈处金属度归零、粗糙度升高）。
fn rust(u: f32, v: f32) -> ([f32; 3], f32, f32, f32) {
    let patch = fbm(u * 10.0, v * 10.0, 4);
    let rusted = (patch - 0.42).clamp(0.0, 1.0) * 1.8;
    let metal = [
        0.42 + patch * 0.06,
        0.40 + patch * 0.05,
        0.38 + patch * 0.05,
    ];
    let oxide = [0.55, 0.22, 0.09];
    let rgb = [
        metal[0] * (1.0 - rusted) + oxide[0] * rusted,
        metal[1] * (1.0 - rusted) + oxide[1] * rusted,
        metal[2] * (1.0 - rusted) + oxide[2] * rusted,
    ];
    let m = (1.0 - rusted).clamp(0.0, 1.0);
    (rgb, m, 0.35 + rusted * 0.55, patch * 0.4)
}

/// 铜锈：铜基底 + 青绿色氧化斑。
fn verdigris(u: f32, v: f32) -> ([f32; 3], f32, f32, f32) {
    let patch = fbm(u * 9.0, v * 9.0, 5);
    let oxidized = (patch - 0.38).clamp(0.0, 1.0) * 1.6;
    let copper = [0.72, 0.42, 0.24];
    let patina = [0.18, 0.55, 0.48];
    let rgb = [
        copper[0] * (1.0 - oxidized) + patina[0] * oxidized,
        copper[1] * (1.0 - oxidized) + patina[1] * oxidized,
        copper[2] * (1.0 - oxidized) + patina[2] * oxidized,
    ];
    let m = (1.0 - oxidized).clamp(0.0, 1.0);
    (rgb, m, 0.28 + oxidized * 0.52, patch * 0.35)
}

/// 值噪声（双线性插值的格点随机）。
fn noise2(x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let fx = x - xi as f32;
    let fy = y - yi as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let h = |a: i32, b: i32| -> f32 {
        let mut r = Rand::new(
            (a as u64).wrapping_mul(0x9e37_79b9) ^ (b as u64).wrapping_mul(0x85eb_ca6b),
        );
        r.unit()
    };
    let a = h(xi, yi);
    let b = h(xi + 1, yi);
    let c = h(xi, yi + 1);
    let d = h(xi + 1, yi + 1);
    let top = a * (1.0 - sx) + b * sx;
    let bot = c * (1.0 - sx) + d * sx;
    top * (1.0 - sy) + bot * sy
}

/// 分形噪声（多个倍频叠加）。
fn fbm(x: f32, y: f32, octaves: usize) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for _ in 0..octaves {
        sum += noise2(x * freq, y * freq) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm.max(1e-4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_modes_differ_on_the_same_2x2_image() {
        // 依据 §18 `wrapS` / `wrapT` 四档：同一张 2×2 图，四档各采边界外的同一点，结果互不相同。
        let mut img = Image::new(2, 2);
        // 四像素：左下 1、右下 2、左上 3、右上 4（row 0 = V=0 底行）。
        img.px[0] = [1.0, 0.0, 0.0, 1.0];
        img.px[1] = [2.0, 0.0, 0.0, 1.0];
        img.px[2] = [3.0, 0.0, 0.0, 1.0];
        img.px[3] = [4.0, 0.0, 0.0, 1.0];
        // 取一个两轴都在界外、且带小数（双线性会混合两个像素）的点：
        // `x/y = -1.9` ⇒ 邻居 -2 / -1，四档折出来的邻居各不相同。
        let probe = [-0.7, -0.7];
        let mut got = Vec::new();
        for mode in [
            WrapMode::Repeat,
            WrapMode::Clamp,
            WrapMode::Mirror,
            WrapMode::Black,
        ] {
            let mut probe_img = img.clone();
            probe_img.set_wrap(mode.pair());
            got.push((mode, probe_img.sample(probe)));
        }
        // 四档必须给出四个不同的红通道值。
        let reds: Vec<f32> = got.iter().map(|(_, s)| s[0]).collect();
        for i in 0..reds.len() {
            for j in (i + 1)..reds.len() {
                assert!(
                    (reds[i] - reds[j]).abs() > 1e-4,
                    "{:?} 与 {:?} 在边界外的采样相同（{} vs {}）",
                    got[i].0,
                    got[j].0,
                    reds[i],
                    reds[j]
                );
            }
        }
        // 黑边档在整条 uv 都越界时取透明黑，不是「夹到边缘」。
        let mut black_img = img.clone();
        black_img.set_wrap(WrapMode::Black.pair());
        let black = black_img.sample([1.5, 1.5]);
        assert_eq!(black, [0.0; 4]);
        // 夹取档在整条 uv 都越界时取角像素（右上 = 4）。
        let mut clamp_img = img.clone();
        clamp_img.set_wrap(WrapMode::Clamp.pair());
        let clamp = clamp_img.sample([1.5, 1.5]);
        assert!((clamp[0] - 4.0).abs() < 1e-4);
    }

    #[test]
    fn repeat_is_the_default_wrap() {
        let img = Image::new(4, 4);
        assert_eq!(img.wrap, [WrapMode::Repeat; 2]);
        // 缺省档与老行为一致：`u = 1.25` 等价于 `u = 0.25`。
        let mut a = Image::new(4, 4);
        for (i, p) in a.px.iter_mut().enumerate() {
            *p = [(i % 4) as f32, (i / 4) as f32, 0.0, 1.0];
        }
        let s0 = a.sample([0.25, 0.5]);
        let s1 = a.sample([1.25, 0.5]);
        let s2 = a.sample([-0.75, 0.5]);
        assert!((s0[0] - s1[0]).abs() < 1e-4 && (s0[0] - s2[0]).abs() < 1e-4);
    }

    #[test]
    fn textures_are_finite_and_ranged() {
        for k in MaterialKind::ALL {
            let t = k.textures();
            let s = t.sample([0.37, 0.62]);
            assert!(s.diffuse_color.iter().all(|c| c.is_finite() && *c >= 0.0));
            assert!(s.metallic >= 0.0 && s.metallic <= 1.0);
            assert!(s.roughness >= 0.04 && s.roughness <= 1.0);
            assert!(s.occlusion >= 0.0 && s.occlusion <= 1.0);
            assert!(s.normal.iter().all(|c| c.is_finite()));
        }
    }

    #[test]
    fn rust_has_metal_and_oxide_regions() {
        let t = MaterialKind::Rust.textures();
        let mut min_m: f32 = 1.0;
        let mut max_m: f32 = 0.0;
        for y in 0..256 {
            for x in 0..256 {
                let m = t.metal_rough.px[y * 256 + x][0];
                min_m = min_m.min(m);
                max_m = max_m.max(m);
            }
        }
        assert!(min_m < 0.2 && max_m > 0.8, "铁锈要有金属与锈迹两种区域");
    }

    #[test]
    fn ao_map_darkens_crevices_and_keeps_convex_unoccluded() {
        // 依据：环境光遮蔽（凹处暗、凸处 1.0）。
        for k in MaterialKind::ALL {
            let t = k.textures();
            let vals: Vec<f32> = t.occlusion.px.iter().map(|p| p[0]).collect();
            let min = vals.iter().cloned().fold(f32::INFINITY, f32::min);
            let max = vals.iter().cloned().fold(0.0f32, f32::max);
            assert!(min < 0.9, "{:?} 的 AO 没有任何遮蔽区（min={min} max={max}）", k);
            assert!(max > 0.99, "{:?} 的 AO 没有未遮蔽区（凸处必须为 1）(min={min} max={max})", k);
            assert!(vals.iter().all(|v| (0.2..=1.0).contains(v)));
        }
    }
}
