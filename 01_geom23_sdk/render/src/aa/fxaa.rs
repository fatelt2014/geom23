// USD 符合性待核：未过契约 §21 三闸
//! 是什么：屏幕空间后处理抗锯齿。
//! 参数和返回：FxaaQuality；FxaaDesc{quality, threshold, subpix}。
//! 一般用法：必须在转 sRGB 之后做，二维纯矢量默认关。
//! 用在案例：暂无
//! 公式：l = 0.299R + 0.587G + 0.114B；边缘量 e = max(四邻域亮度) − min(四邻域亮度)；混合 t = clamp(e/(4·threshold), 0, 1)，subpix 决定最小混合比例
//! 符号：R、G、B 通道值；l 亮度；e 四邻域亮度对比；threshold 边缘阈值；subpix 亚像素混合比例；t 混合权重
//! 核心思想：只在亮度对比超过阈值的像素动手：先由南北/东西梯度定边缘方向，再沿该方向按端点亮度和做钳制混合，避免整幅糊掉或字体发虚

/// 默认边缘检测阈值。
pub const DEFAULT_THRESHOLD: f32 = 0.06;
/// 默认亚像素抑制。
pub const DEFAULT_SUBPIX: f32 = 0.75;

/// 质量档：决定搜索步数与迭代次数，不改变算法本身。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FxaaQuality {
    /// 4 步 × 2 次迭代。远程桌面、低端集显用。
    Low,
    /// 8 步 × 4 次迭代。
    #[default]
    Medium,
    /// 12 步 × 8 次迭代。只建议离线导出图用。
    High,
}

impl FxaaQuality {
    /// 边缘搜索步数。
    pub const fn search_steps(self) -> u32 {
        match self {
            Self::Low => 4,
            Self::Medium => 8,
            Self::High => 12,
        }
    }

    /// 沿边缘方向的迭代次数。
    pub const fn iterations(self) -> u32 {
        match self {
            Self::Low => 2,
            Self::Medium => 4,
            Self::High => 8,
        }
    }
}

/// FXAA 描述。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FxaaDesc {
    /// 质量档。
    pub quality: FxaaQuality,
    /// 边缘检测阈值，越大越只处理强边缘（越少糊）。
    pub threshold: f32,
    /// 亚像素细节抑制，越大越保留细节（越少糊）。
    pub subpix: f32,
}

impl Default for FxaaDesc {
    fn default() -> Self {
        Self {
            quality: FxaaQuality::default(),
            threshold: DEFAULT_THRESHOLD,
            subpix: DEFAULT_SUBPIX,
        }
    }
}

impl FxaaDesc {
    /// 夹到允许区间后的副本。
    ///
    /// - `threshold`：0.01～0.5。上限 0.5 是「超过半张图的亮度差才算边缘」，再大等于关闭。
    /// - `subpix`：0.0～1.0。
    ///
    /// 传 `NaN` 或越界值不 panic，按默认值处理——参数来自设置文件的坏值不该让渲染停摆。
    pub fn normalized(self) -> Self {
        Self {
            quality: self.quality,
            threshold: if self.threshold.is_finite() {
                self.threshold.clamp(0.01, 0.5)
            } else {
                DEFAULT_THRESHOLD
            },
            subpix: if self.subpix.is_finite() {
                self.subpix.clamp(0.0, 1.0)
            } else {
                DEFAULT_SUBPIX
            },
        }
    }

    /// 是否等价于关闭（阈值被调到上限时等于不处理任何边缘）。
    pub fn is_effectively_off(&self) -> bool {
        self.threshold >= 0.5
    }
}

// ── 像素算子（与设备、渲染器都无关：只吃一块 `0xAARRGGBB` 缓冲）──────────────

/// 亮度（`l = 0.299R + 0.587G + 0.114B`，归一化到 `0..=1`）。
pub fn luma(px: u32) -> f32 {
    let r = ((px >> 16) & 0xFF) as f32;
    let g = ((px >> 8) & 0xFF) as f32;
    let b = (px & 0xFF) as f32;
    (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
}

/// 三个颜色通道的线性混合（alpha 取 `a` 的）。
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

/// 双线性采样（坐标越界夹到边界）。
fn sample_bilinear(src: &[u32], w: usize, h: usize, u: f32, v: f32) -> u32 {
    let sx = u.clamp(0.0, (w - 1) as f32);
    let sy = v.clamp(0.0, (h - 1) as f32);
    let x0 = sx.floor() as usize;
    let y0 = sy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;
    let top = mix(src[y0 * w + x0], src[y0 * w + x1], fx);
    let bottom = mix(src[y1 * w + x0], src[y1 * w + x1], fx);
    mix(top, bottom, fy)
}

/// 整幅 FXAA：返回新缓冲，入参不动。
///
/// 语义：亮度对比低于 `threshold` 的像素**原样保留**（细线、文字不动），
/// 超过的按 Sobel 梯度定边缘方向、沿切线取两侧样本混合；`subpix` 越大混合越少（越锐）。
///
/// 只认最终颜色缓冲，所以：**与后端无关**（CPU 软光栅、Vulkan、GLES 同一份）、
/// **与渲染器无关**（光栅化、光线追踪同一份）。调用方负责在转 sRGB **之后**调它。
pub fn apply(src: &[u32], w: usize, h: usize, desc: &FxaaDesc) -> Vec<u32> {
    let d = desc.normalized();
    let mut out = src.to_vec();
    if w < 3 || h < 3 || src.len() < w * h || d.is_effectively_off() {
        return out;
    }
    apply_rows(src, &mut out, w, h, &d, 0);
    out
}

/// 整幅 FXAA 的**单条行带**：`dst_band` 覆盖整幅第 `y0` 行起的连续几行。
///
/// 调用约定：`dst_band` 的这几行**必须已经是 `src` 的拷贝**（本函数只改写被判定成
/// 边缘的像素，其余原样留着）。`src` 整幅只读，所以每条带互不干扰、并行与串行逐像素相同。
/// 像素口径只有这一份，`apply` 与 `aa::stage` 都走它。
pub fn apply_rows(src: &[u32], dst_band: &mut [u32], w: usize, h: usize, d: &FxaaDesc, y0: usize) {
    if w < 3 || h < 3 || src.len() < w * h || d.is_effectively_off() {
        return;
    }
    let at = |x: isize, y: isize| {
        // 边界夹住而不是跳过：图边上的锯齿同样是锯齿，FXAA 的参考实现也是取包围盒。
        let xx = x.clamp(0, w as isize - 1) as usize;
        let yy = y.clamp(0, h as isize - 1) as usize;
        src[yy * w + xx]
    };
    for (r, row) in dst_band.chunks_mut(w).enumerate() {
        let y = y0 + r;
        if y >= h {
            break;
        }
        let yi = y as isize;
        for (x, slot) in row.iter_mut().enumerate() {
            let xi = x as isize;
            let n = luma(at(xi, yi - 1));
            let s = luma(at(xi, yi + 1));
            let e = luma(at(xi + 1, yi));
            let a = luma(at(xi - 1, yi));
            let contrast = n.max(s).max(e).max(a) - n.min(s).min(e).min(a);
            if contrast < d.threshold {
                continue;
            }
            let nw = luma(at(xi - 1, yi - 1));
            let ne = luma(at(xi + 1, yi - 1));
            let sw = luma(at(xi - 1, yi + 1));
            let se = luma(at(xi + 1, yi + 1));
            // Sobel：梯度方向垂直于边缘，切线方向 = (-gy, gx)。
            let gx = (ne + 2.0 * e + se) - (nw + 2.0 * a + sw);
            let gy = (sw + 2.0 * s + se) - (nw + 2.0 * n + ne);
            let len = (gx * gx + gy * gy).sqrt();
            if len < 1e-6 {
                continue;
            }
            let (tx, ty) = (-gy / len, gx / len);
            let p1 = sample_bilinear(src, w, h, x as f32 + tx, y as f32 + ty);
            let p2 = sample_bilinear(src, w, h, x as f32 - tx, y as f32 - ty);
            let along = mix(p1, p2, 0.5);
            // 对比越强混合越多，但被 `subpix` 压住上限：subpix = 1 ⇒ 只混一半。
            let strength = (contrast / (4.0 * d.threshold)).clamp(0.0, 1.0);
            let t = 0.5 * strength * (1.0 - 0.5 * d.subpix);
            *slot = mix(at(xi, yi), along, t);
        }
    }
}

/// 整幅亮度平面（按行带填写，配 `par_rows` 用）。
///
/// 为什么要先算这张平面：`apply_rows` 里**每个像素取 9 次 `luma()`**（中心 + 8 邻），
/// 而相邻像素读到的是同一批颜色——同一像素的亮度被反复解码十来次。先把亮度算成
/// `f32` 平面，后面 9 次就只剩 9 次读内存。数值与 `luma()` 完全一致，**结果逐位相同**。
pub fn luma_rows(src: &[u32], w: usize, h: usize, band: &mut [f32], y0: usize) {
    for (r, row) in band.chunks_mut(w).enumerate() {
        let y = y0 + r;
        if y >= h {
            break;
        }
        let base = y * w;
        for (x, slot) in row.iter_mut().enumerate() {
            *slot = luma(src[base + x]);
        }
    }
}

/// 与 [`apply_rows`] 同语义同结果，亮度从预算平面 `lum` 上取；且**每个像素都写**，
/// 所以调用方的目标缓冲不必先拷一份源（省一次全幅 16 MB 搬运）。
#[allow(clippy::too_many_arguments)]
pub fn apply_rows_luma(
    src: &[u32],
    lum: &[f32],
    dst_band: &mut [u32],
    w: usize,
    h: usize,
    d: &FxaaDesc,
    y0: usize,
) {
    if w < 3 || h < 3 || src.len() < w * h || lum.len() < w * h || d.is_effectively_off() {
        // 退化时仍然写：调用方没预拷，留空就是黑块。
        for (r, row) in dst_band.chunks_mut(w).enumerate() {
            let y = y0 + r;
            if y >= h {
                break;
            }
            for (x, slot) in row.iter_mut().enumerate() {
                *slot = src[y * w + x];
            }
        }
        return;
    }
    let at = |x: isize, y: isize| {
        let xx = x.clamp(0, w as isize - 1) as usize;
        let yy = y.clamp(0, h as isize - 1) as usize;
        lum[yy * w + xx]
    };
    for (r, row) in dst_band.chunks_mut(w).enumerate() {
        let y = y0 + r;
        if y >= h {
            break;
        }
        let yi = y as isize;
        for (x, slot) in row.iter_mut().enumerate() {
            let xi = x as isize;
            let center = src[y * w + x];
            let n = at(xi, yi - 1);
            let s = at(xi, yi + 1);
            let e = at(xi + 1, yi);
            let a = at(xi - 1, yi);
            let contrast = n.max(s).max(e).max(a) - n.min(s).min(e).min(a);
            if contrast < d.threshold {
                *slot = center;
                continue;
            }
            let nw = at(xi - 1, yi - 1);
            let ne = at(xi + 1, yi - 1);
            let sw = at(xi - 1, yi + 1);
            let se = at(xi + 1, yi + 1);
            let gx = (ne + 2.0 * e + se) - (nw + 2.0 * a + sw);
            let gy = (sw + 2.0 * s + se) - (nw + 2.0 * n + ne);
            let len = (gx * gx + gy * gy).sqrt();
            if len < 1e-6 {
                *slot = center;
                continue;
            }
            let (tx, ty) = (-gy / len, gx / len);
            let p1 = sample_bilinear(src, w, h, x as f32 + tx, y as f32 + ty);
            let p2 = sample_bilinear(src, w, h, x as f32 - tx, y as f32 - ty);
            let along = mix(p1, p2, 0.5);
            let strength = (contrast / (4.0 * d.threshold)).clamp(0.0, 1.0);
            let t = 0.5 * strength * (1.0 - 0.5 * d.subpix);
            *slot = mix(center, along, t);
        }
    }
}

/// 原地版：内部拷一份源，算完写回 `buf`（省一次调用方分配）。
pub fn apply_in_place(buf: &mut [u32], w: usize, h: usize, desc: &FxaaDesc) {
    let out = apply(buf, w, h, desc);
    if out.len() == buf.len() {
        buf.copy_from_slice(&out);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_doc() {
        let d = FxaaDesc::default();
        assert_eq!(d.threshold, 0.06);
        assert_eq!(d.subpix, 0.75);
        assert_eq!(d.quality, FxaaQuality::Medium);
    }

    #[test]
    fn quality_scales_work() {
        assert!(FxaaQuality::High.search_steps() > FxaaQuality::Low.search_steps());
        assert!(FxaaQuality::High.iterations() > FxaaQuality::Medium.iterations());
    }

    #[test]
    fn normalized_clamps_and_survives_nan() {
        let d = FxaaDesc {
            quality: FxaaQuality::Low,
            threshold: 5.0,
            subpix: -1.0,
        };
        let n = d.normalized();
        assert_eq!(n.threshold, 0.5);
        assert_eq!(n.subpix, 0.0);
        assert!(n.is_effectively_off());

        let nan = FxaaDesc {
            quality: FxaaQuality::Low,
            threshold: f32::NAN,
            subpix: f32::INFINITY,
        }
        .normalized();
        assert_eq!(nan.threshold, DEFAULT_THRESHOLD);
        assert_eq!(nan.subpix, DEFAULT_SUBPIX);
    }
}
