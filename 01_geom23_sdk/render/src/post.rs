// USD 符合性待核：未过契约 §21 三闸
//! 是什么：后处理链的单帧纯函数口径——曝光 → 色调映射 → 高光贡献 → 颜色增益 → 伽马编码。
//! 参数和返回：`PostDesc`（色调模式 / 曝光 / 高光阈值与强度 / 通道增益 / 伽马）；`grade(rgb, desc) -> [f32;3]`。
//! 一般用法：视口把 HDR 线性颜色逐像素喂进来，拿到显示用的 0..1 颜色；多通道 bloom 的分离、
//!   降采样与回贴属于帧图装配（`graph_compile` / 视口层），本文件不持有任何缓冲。
//! 用在案例：`tools/render_case`（面板「后期」三行：抗锯齿 / 降噪 / 曝光）；视口逐像素走 [`grade`]。
//! 公式：`c = grade(gain · (tone(exposure · c) + bloom · strength))`；`bloom = max(0, luma(c) − threshold)`
//! 符号：c 线性 HDR 颜色；exposure 曝光倍率；threshold 高光起亮阈值；strength 高光叠加强度；gain 通道增益
//! 核心思想：后处理先定**数学口径**（什么顺序、什么公式），再谈 GPU 通道——本模块不认识后端，
//!   两道后端（Vulkan / GLES）与软光栅都按同一份公式出图，避免各写一套互相矛盾
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` 后处理节；`00_doc/00_必读/03_geom23 USD 规范.md` §四 色调映射
//!
//! 待接：多通道 bloom 分离 / 降采样 / 回贴、3D LUT 色彩分级、HDR 目标解析落格式——这些要帧图装配
//!   与后端目标，落在视口 / `graph_compile`（不在本模块范围）。清单条目：`08_API清单.md` A9
//!   `Bloom` / `ColorGrade` / `ResolveHDR`。

/// 色调映射模式（HDR → LDR）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ToneMode {
    /// 不压缩：只做曝光与增益（调试 / 对比用，超 1 的值直接夹到 1）。
    Linear,
    /// Reinhard：`x / (1 + x)`，暗部保留好、高光压得软。
    Reinhard,
    /// ACES 近似（RRT+ODF 的常用拟合）：高光更硬，皮肤与亮色不过曝。
    #[default]
    Aces,
}

/// 输出伽马编码模式。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum GammaMode {
    /// `pow(c, 1/2.2)`。
    Gamma22,
    /// sRGB 分段编码（与显示器口径一致，默认）。
    #[default]
    SRgb,
}

/// 后处理单帧描述。所有越界值在 [`PostDesc::normalized`] 里夹回合法区间，坏设置不 panic。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PostDesc {
    /// 色调映射模式。
    pub tone: ToneMode,
    /// 曝光倍率（线性，1.0 = 不增不减）。
    pub exposure: f32,
    /// 高光起亮阈值（线性亮度）；低于它不计 bloom 贡献。
    pub bloom_threshold: f32,
    pub bloom_strength: f32,
    /// 三通道增益（线性倍率）。
    pub gain: [f32; 3],
    /// 输出伽马编码。
    pub gamma: GammaMode,
}

impl Default for PostDesc {
    fn default() -> Self {
        Self {
            tone: ToneMode::default(),
            exposure: 1.0,
            bloom_threshold: 1.0,
            bloom_strength: 0.0,
            gain: [1.0, 1.0, 1.0],
            gamma: GammaMode::default(),
        }
    }
}

impl PostDesc {
    /// 夹到合法区间后的副本：曝光 / 阈值 / 强度 ≥ 0，增益逐通道 ≥ 0。
    pub fn normalized(self) -> Self {
        let finite = |v: f32, default: f32| if v.is_finite() { v } else { default };
        Self {
            tone: self.tone,
            exposure: finite(self.exposure, 1.0).max(0.0),
            bloom_threshold: finite(self.bloom_threshold, 1.0).max(0.0),
            bloom_strength: finite(self.bloom_strength, 0.0).max(0.0),
            gain: self.gain.map(|g| finite(g, 1.0).max(0.0)),
            gamma: self.gamma,
        }
    }
}

/// 线性亮度（Rec.709 权重）。
pub fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Reinhard 色调映射：`x / (1 + x)`，逐通道。
pub fn reinhard(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| x / (1.0 + x))
}

/// ACES 近似色调映射（Stephen Hill 的拟合系数），逐通道。
pub fn aces(c: [f32; 3]) -> [f32; 3] {
    const A: f32 = 2.51;
    const B: f32 = 0.03;
    const C: f32 = 2.43;
    const D: f32 = 0.59;
    const E: f32 = 0.14;
    c.map(|x| {
        let y = (x * (A * x + B)) / (x * (C * x + D) + E);
        y.clamp(0.0, 1.0)
    })
}

/// 高光贡献：超过阈值的亮度部分（单帧近似；真正的多通道模糊在帧图层做）。
pub fn bloom_contribution(luma: f32, threshold: f32) -> f32 {
    (luma - threshold).max(0.0)
}

/// sRGB 分段编码（单通道，输入 0..1）。
fn srgb_channel(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// 伽马编码。
pub fn encode_gamma(c: [f32; 3], gamma: GammaMode) -> [f32; 3] {
    match gamma {
        GammaMode::Gamma22 => c.map(|x| x.clamp(0.0, 1.0).powf(1.0 / 2.2)),
        GammaMode::SRgb => c.map(srgb_channel),
    }
}

/// 后处理主入口：线性 HDR 颜色 → 显示用 0..1 颜色。
///
/// 顺序固定：曝光 → 色调映射 → 高光叠加（单帧近似）→ 通道增益 → 伽马编码。
/// `desc` 会先过 [`PostDesc::normalized`]，调用方传坏值不会 panic。
pub fn grade(linear: [f32; 3], desc: &PostDesc) -> [f32; 3] {
    let d = desc.normalized();
    let exposed = linear.map(|x| x * d.exposure);
    let tone = match d.tone {
        ToneMode::Linear => exposed.map(|x| x.clamp(0.0, 1.0)),
        ToneMode::Reinhard => reinhard(exposed),
        ToneMode::Aces => aces(exposed),
    };
    let bloom = bloom_contribution(luma(tone), d.bloom_threshold) * d.bloom_strength;
    let with_bloom = tone.map(|x| (x + bloom).clamp(0.0, 1.0));
    let gained = [
        with_bloom[0] * d.gain[0],
        with_bloom[1] * d.gain[1],
        with_bloom[2] * d.gain[2],
    ];
    encode_gamma(gained, d.gamma)
}

// ── 帧级后期链（所有渲染器共用的一份形状 + 一份实现）─────────────────────────
//
// `grade` 是**逐像素**口径（视口/HDR 目标在出图时用）；[`Chain`] 是**整幅收尾**口径：
// 三台渲染器交出的都是 `Vec<u32>` BGRA（光栅化画在软目标里也一样），收尾三步都在这一层做，
// 于是「降噪 / 抗锯齿 / 后期」不是某台渲染器的私有功能，而是每台都能接的同一段管道。

/// 一帧的后期开关：曝光补偿 / 双边降噪 / FXAA。
///
/// 纯数据，进 `engine::renderer::pass::Input::post` 随每帧快照递进来；三档全关时
/// [`Chain::apply`] 立即返回，不摸一个像素。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chain {
    /// FXAA（屏幕空间抗锯齿）。
    pub aa: bool,
    /// 双边降噪：噪点目标（光追）值得开；光栅化开着等于轻微磨皮。
    pub denoise: bool,
    /// 曝光补偿（EV，`-4..=4`）。0 = 不动。在**线性**空间乘 `2^EV`。
    pub exposure_ev: f32,
}

impl Chain {
    /// 全关：`apply` 立即返回。
    pub const OFF: Chain = Chain {
        aa: false,
        denoise: false,
        exposure_ev: 0.0,
    };

    /// 全开（面板「画质」预设用）。
    pub const FULL: Chain = Chain {
        aa: true,
        denoise: true,
        exposure_ev: 0.0,
    };

    pub const fn new(aa: bool, denoise: bool, exposure_ev: f32) -> Self {
        Self {
            aa,
            denoise,
            exposure_ev,
        }
    }

    /// 三步都不用做。
    pub fn is_off(&self) -> bool {
        !self.aa && !self.denoise && self.exposure_ev.abs() < 1.0e-4
    }

    /// 原地过一遍后期链。`buf` 是 `w × h` 的 BGRA（三台渲染器交给案例的同一格式）。
    ///
    /// 顺序：**曝光 → 降噪 → 抗锯齿**。曝光先做（后面的滤波按最终亮度判边）；
    /// 抗锯齿最后做（在定稿边缘上找边，先 AA 再降噪会把 AA 抹回去）。
    pub fn apply(&self, buf: &mut [u32], w: usize, h: usize) {
        if self.is_off() || w == 0 || h == 0 || buf.len() < w * h {
            return;
        }
        if self.exposure_ev.abs() >= 1.0e-4 {
            exposure8(buf, w * h, self.exposure_ev);
        }
        if self.denoise {
            bilateral8(buf, w, h);
        }
        if self.aa {
            crate::aa::fxaa::apply_in_place(buf, w, h, &crate::aa::FxaaDesc::default());
        }
    }
}

impl Default for Chain {
    fn default() -> Self {
        Self::OFF
    }
}

/// 8 位 BGRA 上的曝光：字节 → sRGB 解码 → 线性 × `2^EV` → sRGB 编码 → 字节。
fn exposure8(buf: &mut [u32], n: usize, ev: f32) {
    let k = 2.0f32.powf(ev.clamp(-8.0, 8.0));
    for px in buf.iter_mut().take(n) {
        let b = (*px & 0xFF) as u8;
        let g = ((*px >> 8) & 0xFF) as u8;
        let r = ((*px >> 16) & 0xFF) as u8;
        let lin = geom23_core::math::Rgba::from_srgb8(geom23_core::math::Color { r, g, b, a: 255 });
        // 逐通道编码：线性 × 2^EV 再回 sRGB（唯一出入口仍是 `Rgba::from_srgb8`）。
        let enc = |v: f32| -> u32 {
            let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
            let s = if v <= 0.0031308 {
                12.92 * v
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            (s * 255.0 + 0.5) as u32
        };
        *px = (enc(lin.r * k) << 16) | (enc(lin.g * k) << 8) | enc(lin.b * k);
    }
}

/// 3×3 双边：权重 = 亮度相近度；亮度差大的边缘权重趋 0，因此不糊边。
fn bilateral8(buf: &mut [u32], w: usize, h: usize) {
    let src = buf.to_vec();
    let luma8 = |p: u32| -> f32 {
        let b = (p & 0xFF) as f32;
        let g = ((p >> 8) & 0xFF) as f32;
        let r = ((p >> 16) & 0xFF) as f32;
        (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
    };
    // 亮度差 ~0.06（8 位 ≈15 级）已越过压缩噪点、又不碰真实边缘。
    let inv = 1.0 / (2.0 * 0.06f32 * 0.06);
    for y in 0..h {
        for x in 0..w {
            let lc = luma8(src[y * w + x]);
            let (mut ar, mut ag, mut ab, mut aw) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    let s = src[sy * w + sx];
                    let d = luma8(s) - lc;
                    let wgt = (-(d * d) * inv).exp();
                    ar += ((s >> 16) & 0xFF) as f32 * wgt;
                    ag += ((s >> 8) & 0xFF) as f32 * wgt;
                    ab += (s & 0xFF) as f32 * wgt;
                    aw += wgt;
                }
            }
            let iw = 1.0 / aw.max(1.0e-6);
            let q = |v: f32| -> u32 { (v * iw + 0.5).clamp(0.0, 255.0) as u32 };
            buf[y * w + x] = (q(ar) << 16) | (q(ag) << 8) | q(ab);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_maps_clip_highlights_and_keep_mid() {
        let desc = PostDesc::default();
        let dark = grade([0.02, 0.02, 0.02], &desc);
        let bright = grade([4.0, 4.0, 4.0], &desc);
        assert!(dark[0] < 0.2, "暗部被抬起来了：{:?}", dark);
        assert!(bright[0] <= 1.0 && bright[0] > 0.6, "高光没压住：{:?}", bright);
    }

    #[test]
    fn bloom_only_above_threshold() {
        assert_eq!(bloom_contribution(0.5, 1.0), 0.0);
        assert!((bloom_contribution(2.0, 1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn normalized_clamps_bad_inputs() {
        let bad = PostDesc {
            exposure: f32::NAN,
            bloom_threshold: -2.0,
            bloom_strength: f32::INFINITY,
            gain: [-0.5, 0.5, 0.0],
            ..PostDesc::default()
        };
        let n = bad.normalized();
        assert_eq!(n.exposure, 1.0);
        assert_eq!(n.bloom_threshold, 0.0);
        assert_eq!(n.bloom_strength, 0.0);
        assert_eq!(n.gain[0], 0.0);
        assert_eq!(n.gain[1], 0.5);
    }

    #[test]
    fn gamma_roundtrip_bounds() {
        let c = grade([0.5, 0.4, 0.3], &PostDesc::default());
        assert!(c.iter().all(|&x| (0.0..=1.0).contains(&x)));
    }

    /// 后期链全关时连一个字节都不改（每台渲染器默认就是这条路径）。
    #[test]
    fn chain_off_is_a_no_op() {
        let mut buf = vec![0x0011_2233u32, 0x00AA_BBCC];
        let before = buf.clone();
        Chain::OFF.apply(&mut buf, 2, 1);
        assert_eq!(buf, before);
    }

    /// 曝光 +1EV 把中灰提亮（线性 ×2，sRGB 上约 +0.2）。
    #[test]
    fn chain_exposure_brightens() {
        let mut buf = vec![0x0080_8080u32];
        Chain::new(false, false, 1.0).apply(&mut buf, 1, 1);
        let r = (buf[0] >> 16) & 0xFF;
        assert!(r > 150, "0x80 加 1EV 应显著变亮，实际 {r:#x}");
    }

    /// 降噪：平坦区基本不动，黑白强反差边保持对比。
    #[test]
    fn chain_bilateral_keeps_edges() {
        let mut buf = vec![0x00FF_FFFFu32; 9];
        buf[4] = 0x0000_0000;
        Chain::new(false, true, 0.0).apply(&mut buf, 3, 3);
        assert!(buf[4] & 0xFF < 60, "中心不该被抹平：{:#x}", buf[4] & 0xFF);
        assert!(buf[0] & 0xFF > 200, "平坦区应保持：{:#x}", buf[0] & 0xFF);
    }

    /// 抗锯齿不许改尺寸、也不许把图写坏。
    #[test]
    fn chain_aa_keeps_frame() {
        let mut buf = vec![0x0033_6699u32; 64];
        Chain::new(true, false, 0.0).apply(&mut buf, 8, 8);
        assert_eq!(buf.len(), 64);
        assert!(buf.iter().all(|p| *p >> 24 == 0));
    }
}
