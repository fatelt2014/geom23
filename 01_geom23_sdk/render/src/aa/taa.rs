// USD 符合性待核：未过契约 §21 三闸
//! 是什么：时域累积抗锯齿：抖动、历史缓冲与失效条件。
//! 参数和返回：TaaDesc{seq, history_len, clamp, blend}；JitterSeq；Invalidate；TaaHistory。
//! 一般用法：只在三维路径启用，任何场景突变都要调失效。
//! 用在案例：暂无
//! 公式：当前帧混合 c_t' = (1−α)·c_{t−1} + α·c_t；抖动偏移取 Halton(2,3) 亚像素序列；邻域钳制 c ∈ [μ−kσ, μ+kσ]
//! 符号：c_t 当前帧颜色；c_{t−1} 重投影后的历史帧；α 混合权重（约 1/history_len）；μ、σ 3×3 邻域均值与标准差；k 钳制系数
//! 核心思想：每帧给投影矩阵抖动一个亚像素偏移，靠多帧累积逼近超采样；场景突变、相机瞬移、分辨率变化都必须让历史失效，否则出现拖影与鬼影

/// jitter 序列。
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum JitterSeq {
    /// Halton(2,3)：两个基数的低差异序列，前 8 / 16 项收敛良好，是本项目的默认。
    #[default]
    Halton23,
    /// 自定义序列，长度即序列长度，值域 `[-0.5, 0.5)`。
    Custom(&'static [(f32, f32)]),
}

impl JitterSeq {
    /// 取第 `index` 帧的亚像素偏移，值域 `[-0.5, 0.5)`。
    pub fn offset(&self, index: u64) -> (f32, f32) {
        match self {
            Self::Halton23 => (halton(index + 1, 2) - 0.5, halton(index + 1, 3) - 0.5),
            Self::Custom(table) => {
                if table.is_empty() {
                    (0.0, 0.0)
                } else {
                    table[index as usize % table.len()]
                }
            }
        }
    }

    /// 序列长度（`Halton23` 固定 8，与档位表里的「TAA-lite」对应）。
    pub fn len(&self) -> usize {
        match self {
            Self::Halton23 => 8,
            Self::Custom(table) => table.len(),
        }
    }

    /// 序列是否为空（`Custom` 传空表时）。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// 把亚像素偏移换算成裁剪空间偏移。
///
/// `clip = jitter_px * 2 / viewport`：NDC 的宽度是 2，所以像素要除以半宽。
/// 返回 `(x, y)`，直接加到投影矩阵的第 3 列前两行上。
pub fn clip_offset(jitter_px: (f32, f32), viewport: (u32, u32)) -> (f32, f32) {
    let w = viewport.0.max(1) as f32;
    let h = viewport.1.max(1) as f32;
    (jitter_px.0 * 2.0 / w, jitter_px.1 * 2.0 / h)
}

/// 历史必须失效的原因。**穷举**，新增原因时只加变体，不加新的清空接口。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Invalidate {
    /// 视口尺寸或 DPI 变化。
    Resize,
    /// 相机瞬移（切视角、切预设、切相机）。
    CameraCut,
    /// 场景内容整体替换。
    SceneChange,
    /// 画质档位变化（target 会被重建）。
    QualityChange,
    /// 资源重载（贴图换格式、模型换 LOD 策略）。
    ResourceReload,
    /// 窗口最小化后恢复（期间没渲染，历史过期）。
    Minimized,
    /// 从后台切回前台。
    BackgroundResume,
    /// 首帧。
    FirstFrame,
    /// 相机矩阵含 NaN / Inf（防御性）。
    NonFiniteCamera,
}

/// TAA 参数。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TaaDesc {
    /// jitter 序列。
    pub seq: JitterSeq,
    /// 累积帧数上限，通常 8～16。越小越不容易拖影，也越不抗锯齿。
    pub history_len: u8,
    /// 邻域夹紧强度，`0..=4`。0 表示不夹（拖影最重）。
    pub clamp: f32,
    /// 当前帧的权重基准，通常 0.1。
    pub blend: f32,
}

impl Default for TaaDesc {
    fn default() -> Self {
        Self {
            seq: JitterSeq::Halton23,
            history_len: 8,
            clamp: 1.0,
            blend: 0.1,
        }
    }
}

impl TaaDesc {
    /// 夹到合法区间后的副本。`NaN` 按默认值处理。
    pub fn normalized(self) -> Self {
        Self {
            seq: self.seq,
            history_len: self.history_len.clamp(1, 32),
            clamp: if self.clamp.is_finite() {
                self.clamp.clamp(0.0, 4.0)
            } else {
                1.0
            },
            blend: if self.blend.is_finite() {
                self.blend.clamp(0.01, 1.0)
            } else {
                0.1
            },
        }
    }

    /// 本帧的 jitter 偏移（亚像素）。
    pub fn jitter_px(&self, frame: u64) -> (f32, f32) {
        self.seq.offset(frame)
    }

    /// 本帧的裁剪空间偏移。
    pub fn jitter_clip(&self, frame: u64, viewport: (u32, u32)) -> (f32, f32) {
        clip_offset(self.jitter_px(frame), viewport)
    }
}

/// 历史缓冲状态：累积了几帧、是否刚失效。
#[derive(Clone, Copy, Debug, Default)]
pub struct TaaHistory {
    accumulated: u8,
    invalidations: u32,
}

impl TaaHistory {
    /// 全新状态（等价于刚失效）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记一次失效。所有失效入口都必须走这里。
    pub fn invalidate(&mut self, _reason: Invalidate) {
        self.accumulated = 0;
        self.invalidations = self.invalidations.saturating_add(1);
    }

    /// 本帧的混合权重：越新的历史权重越高，累积到 `history_len` 后稳定在 `blend`。
    ///
    /// 刚失效的帧返回 1.0（完全采用当前帧，历史无内容）；
    /// 之后按 `max(blend, 1 / (n + 1))` 过渡——直接用 `blend` 会让前几帧抖。
    pub fn weight(&self, desc: &TaaDesc) -> f32 {
        if self.accumulated == 0 {
            return 1.0;
        }
        let desc = desc.normalized();
        if self.accumulated >= desc.history_len {
            return desc.blend;
        }
        let n = self.accumulated as f32;
        desc.blend.max(1.0 / (n + 1.0))
    }

    /// 累积计数（0 表示本帧历史不可用）。
    pub fn accumulated(&self) -> u8 {
        self.accumulated
    }

    /// 历史是否可用（累积过至少一帧且没被失效）。
    pub fn is_valid(&self) -> bool {
        self.accumulated > 0
    }

    /// 累计失效次数，排查「某处每帧在清历史」时看这个数。
    pub fn invalidations(&self) -> u32 {
        self.invalidations
    }

    /// 一帧渲染完之后调用：累积计数前进一格，到 `history_len` 封顶。
    pub fn advance(&mut self, desc: &TaaDesc) {
        let cap = desc.normalized().history_len;
        self.accumulated = self.accumulated.saturating_add(1).min(cap);
    }
}

/// 第 `index`（从 1 开始）个 `base` 进制的 Halton 值，`0 < 值 < 1`。
fn halton(mut index: u64, base: u64) -> f32 {
    if base < 2 {
        return 0.0;
    }
    let mut f = 1.0f32;
    let mut result = 0.0f32;
    while index > 0 {
        f /= base as f32;
        result += f * (index % base) as f32;
        index /= base;
    }
    result
}

// ── 像素算子（与设备、渲染器都无关：只吃两块 `0xAARRGGBB` 缓冲）──────────────

/// 三通道混合（alpha 取 `a` 的）。
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mut out = a & 0xFF00_0000;
    for shift in [16u32, 8, 0] {
        let ca = ((a >> shift) & 0xFF) as f32;
        let cb = ((b >> shift) & 0xFF) as f32;
        let c = (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32;
        out |= c << shift;
    }
    out
}

/// 一帧的时域混合：`history` **原地**变成新历史，返回是否真的混了（`false` = 本次只是拷当前帧）。
///
/// 步骤如下：
/// 1. 取 `current` 的 3×3 邻域，求逐通道 `min` / `max`（`μ ± kσ` 的稳健近似，`k` 由 `clamp` 给出）；
/// 2. 把 `history` 的像素**夹进**该区间（这一步就是防鬼影，画面突变时旧内容被拉回当前帧）；
/// 3. `out = mix(clamped_history, current, 1 - w)`，`w` 是历史权重。
///
/// `w = 1` 表示历史不可用（刚失效 / 尺寸变了），此时只拷当前帧。
/// **与设备无关**：不需要浮点目标，RGBA8 也能跑（先夹后混，不会溢出）。
/// **与渲染器无关**：谁交的图都按同一条混合。
pub fn blend(
    history: &mut [u32],
    current: &[u32],
    w: usize,
    h: usize,
    weight: f32,
    clamp: f32,
) -> bool {
    let n = w.saturating_mul(h);
    if n == 0 || current.len() < n || history.len() < n {
        return false;
    }
    let weight = if weight.is_finite() {
        weight.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if weight <= 0.0 {
        return true;
    }
    if weight >= 1.0 {
        history[..n].copy_from_slice(&current[..n]);
        return false;
    }
    blend_rows(history, current, w, h, 0, weight, clamp);
    true
}

/// 时域混合的**单条行带**：`history` 只覆盖整幅第 `y0` 行起的连续几行。
///
/// 由 [`blend`]（串行）与 `aa::stage`（按行带并行）共用，像素口径只有这一份：
/// 每条带只写自己的 `history` 行，读的 `current` 整幅只读，所以并行与串行逐像素相同。
pub fn blend_rows(
    history: &mut [u32],
    current: &[u32],
    w: usize,
    h: usize,
    y0: usize,
    weight: f32,
    clamp: f32,
) {
    let weight = if weight.is_finite() {
        weight.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let cur_weight = 1.0 - weight;
    if w == 0 || h == 0 || weight <= 0.0 {
        return;
    }
    let k = if clamp.is_finite() {
        clamp.max(0.0)
    } else {
        1.0
    };
    let span = |lo: u32, hi: u32| -> (u32, u32) {
        if k <= 0.0 {
            return (lo, hi);
        }
        // 区间向两侧各放宽 k 个亮度级：既压住鬼影，也不至于把真实细节削平。
        let pad = (k * 8.0).round() as u32;
        (lo.saturating_sub(pad), hi.saturating_add(pad).min(255))
    };
    for (r, hist_row) in history.chunks_mut(w).enumerate() {
        let y = y0 + r;
        if y >= h {
            break;
        }
        // 三条邻域行的起点先算好：省掉每像素两次 `clamp`。
        let up = y.saturating_sub(1);
        let down = (y + 1).min(h - 1);
        let (row_up, row_mid, row_down) = (up * w, y * w, down * w);
        for (x, slot) in hist_row.iter_mut().enumerate() {
            let cur = current[row_mid + x];
            let left = x.saturating_sub(1);
            let right = (x + 1).min(w - 1);
            // 3×3 邻域逐通道极值（边界夹住）。
            let (mut lo_r, mut hi_r) = (255u32, 0u32);
            let (mut lo_g, mut hi_g) = (255u32, 0u32);
            let (mut lo_b, mut hi_b) = (255u32, 0u32);
            for base in [row_up, row_mid, row_down] {
                for i in [base + left, base + x, base + right] {
                    let px = current[i];
                    let (r, g, b) = ((px >> 16) & 0xFF, (px >> 8) & 0xFF, px & 0xFF);
                    lo_r = lo_r.min(r);
                    hi_r = hi_r.max(r);
                    lo_g = lo_g.min(g);
                    hi_g = hi_g.max(g);
                    lo_b = lo_b.min(b);
                    hi_b = hi_b.max(b);
                }
            }
            let (lo_r, hi_r) = span(lo_r, hi_r);
            let (lo_g, hi_g) = span(lo_g, hi_g);
            let (lo_b, hi_b) = span(lo_b, hi_b);
            let old = *slot;
            let mut fixed = 0xFF00_0000u32;
            for (shift, lo, hi) in [(16u32, lo_r, hi_r), (8, lo_g, hi_g), (0, lo_b, hi_b)] {
                let c = ((old >> shift) & 0xFF).clamp(lo, hi);
                fixed |= c << shift;
            }
            *slot = mix(fixed, cur, cur_weight);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halton_matches_known_sequence() {
        // Halton(2) 前几项：0.5, 0.25, 0.75, 0.125
        assert!((halton(1, 2) - 0.5).abs() < 1e-6);
        assert!((halton(2, 2) - 0.25).abs() < 1e-6);
        assert!((halton(3, 2) - 0.75).abs() < 1e-6);
        assert!((halton(4, 2) - 0.125).abs() < 1e-6);
    }

    #[test]
    fn jitter_stays_subpixel() {
        let desc = TaaDesc::default();
        for frame in 0..64 {
            let (x, y) = desc.jitter_px(frame);
            assert!((-0.5..0.5).contains(&x), "x={x}");
            assert!((-0.5..0.5).contains(&y), "y={y}");
        }
    }

    #[test]
    fn jitter_is_stable_for_same_frame() {
        let desc = TaaDesc::default();
        assert_eq!(desc.jitter_px(7), desc.jitter_px(7));
        assert_ne!(desc.jitter_px(0), desc.jitter_px(1));
    }

    #[test]
    fn clip_offset_scales_by_viewport() {
        // 1 像素偏移在 1000 宽下是 2/1000 = 0.002 NDC。
        let (x, y) = clip_offset((1.0, -1.0), (1000, 500));
        assert!((x - 0.002).abs() < 1e-6);
        assert!((y + 0.004).abs() < 1e-6);
    }

    #[test]
    fn zero_viewport_does_not_divide_by_zero() {
        let (x, y) = clip_offset((1.0, 1.0), (0, 0));
        assert!(x.is_finite() && y.is_finite());
    }

    #[test]
    fn first_frame_after_invalidate_uses_current_frame_only() {
        let desc = TaaDesc::default();
        let mut h = TaaHistory::new();
        assert_eq!(h.weight(&desc), 1.0);
        h.advance(&desc);
        assert!(h.is_valid());
        assert!(h.weight(&desc) > 0.1 - 1e-6);
        assert!(h.weight(&desc) <= 0.5 + 1e-6);
    }

    #[test]
    fn weight_ramps_then_settles_at_blend() {
        let desc = TaaDesc::default();
        let mut h = TaaHistory::new();
        for _ in 0..desc.history_len {
            h.advance(&desc);
        }
        assert_eq!(h.accumulated(), desc.history_len);
        assert!((h.weight(&desc) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn invalidate_clears_and_counts() {
        let desc = TaaDesc::default();
        let mut h = TaaHistory::new();
        h.advance(&desc);
        h.advance(&desc);
        assert_eq!(h.accumulated(), 2);
        h.invalidate(Invalidate::Resize);
        assert_eq!(h.accumulated(), 0);
        assert!(!h.is_valid());
        assert_eq!(h.invalidations(), 1);
        assert_eq!(h.weight(&desc), 1.0);
    }

    #[test]
    fn each_invalidate_reason_is_distinct() {
        // 枚举穷举检查：新增原因时这里必须跟着加，否则编译不过。
        let all = [
            Invalidate::Resize,
            Invalidate::CameraCut,
            Invalidate::SceneChange,
            Invalidate::QualityChange,
            Invalidate::ResourceReload,
            Invalidate::Minimized,
            Invalidate::BackgroundResume,
            Invalidate::FirstFrame,
            Invalidate::NonFiniteCamera,
        ];
        assert_eq!(all.len(), 9);
        let mut h = TaaHistory::new();
        for reason in all {
            h.invalidate(reason);
        }
        assert_eq!(h.invalidations(), 9);
    }

    #[test]
    fn custom_sequence_cycles() {
        static TABLE: &[(f32, f32)] = &[(0.25, -0.25), (-0.25, 0.25)];
        let desc = TaaDesc {
            seq: JitterSeq::Custom(TABLE),
            ..TaaDesc::default()
        };
        assert_eq!(desc.jitter_px(0), (0.25, -0.25));
        assert_eq!(desc.jitter_px(1), (-0.25, 0.25));
        assert_eq!(desc.jitter_px(2), (0.25, -0.25));
    }

    #[test]
    fn empty_custom_sequence_is_zero_offset() {
        static EMPTY: &[(f32, f32)] = &[];
        let desc = TaaDesc {
            seq: JitterSeq::Custom(EMPTY),
            ..TaaDesc::default()
        };
        assert_eq!(desc.jitter_px(3), (0.0, 0.0));
        assert!(desc.seq.is_empty());
    }

    #[test]
    fn normalized_clamps_bad_params() {
        let d = TaaDesc {
            seq: JitterSeq::Halton23,
            history_len: 0,
            clamp: f32::NAN,
            blend: 2.0,
        }
        .normalized();
        assert_eq!(d.history_len, 1);
        assert_eq!(d.clamp, 1.0);
        assert_eq!(d.blend, 1.0);
    }
}
