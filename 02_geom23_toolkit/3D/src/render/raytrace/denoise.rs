// USD 符合性待核：未过契约 §21 三闸
//! 是什么：降噪算法接入接口：Denoiser trait（线性 HDR 整幅原地处理）+ NoDenoise 直通 + BilateralDenoise 示例。
//! 参数和返回：trait Denoiser::{name, is_noop, denoise}；NoDenoise；BilateralDenoise::{default, new}。
//! 一般用法：挂在 resolve 之后、sRGB 编码之前；is_noop()==true 时渲染器跳过调用，输出逐位不变。
//! 用在案例：geom23-pipeline 的 raytrace_v2（CPU resolve 后 / GPU encode_gpu 中）
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-3d。
//
// 接口形状为扩展（`12` 第三编 §十三 只把降噪列进后处理计划，未定算法与数据格式）。

/// 降噪器接口：吃一整幅线性 HDR 图（行优先，`w * h` 个 RGB），原地降噪。
///
/// 为什么 `&mut self`：时域降噪（重投影 + 历史缓冲）需要持有上一帧状态；
/// 空域双边/均值可以直接不存状态。为什么给 `is_noop`：默认直通时跳过整幅拷贝与遍历，
/// 不给未接降噪的渲染路径加任何开销。
pub trait Denoiser {
    /// 名字（面板/日志/测试用来确认当前挂的是哪一个）。
    fn name(&self) -> &str;
    /// 直通实现返回 `true`，渲染器会跳过调用（结果必须与不降噪逐位一致）。
    fn is_noop(&self) -> bool {
        false
    }
    /// 就地处理整幅线性 HDR 辐射图（`linear.len()` 应为 `w * h`）。
    fn denoise(&mut self, linear: &mut [[f32; 3]], w: usize, h: usize);
}

/// 直通降噪器：不改变任何像素（默认）。
#[derive(Clone, Copy, Debug, Default)]
pub struct NoDenoise;

impl Denoiser for NoDenoise {
    fn name(&self) -> &str {
        "直通（不降噪）"
    }
    fn is_noop(&self) -> bool {
        true
    }
    fn denoise(&mut self, _linear: &mut [[f32; 3]], _w: usize, _h: usize) {}
}

/// 内置示例降噪器：空域双边滤波（自写简化，边缘保持，仅作接口示例，不是生产级降噪）。
///
/// 权重只看颜色距离：`w = exp(-Δrgb² / (2 σ² L_c²))`，`L_c` 为当前像素亮度（相对尺度，
/// 让 HDR 高亮区的绝对阈值跟着亮度走）。`radius` = 邻域半径（像素），`sigma` = 颜色相对阈值。
#[derive(Clone, Copy, Debug)]
pub struct BilateralDenoise {
    pub radius: i32,
    pub sigma: f32,
}

impl Default for BilateralDenoise {
    fn default() -> Self {
        Self {
            radius: 1,
            sigma: 0.25,
        }
    }
}

impl BilateralDenoise {
    pub fn new(radius: i32, sigma: f32) -> Self {
        Self {
            radius: radius.max(0),
            sigma: sigma.max(1.0e-4),
        }
    }
}

impl Denoiser for BilateralDenoise {
    fn name(&self) -> &str {
        "双边滤波（内置示例）"
    }

    fn denoise(&mut self, linear: &mut [[f32; 3]], w: usize, h: usize) {
        if w == 0 || h == 0 || linear.len() < w * h {
            return;
        }
        let r = self.radius.max(0);
        if r == 0 {
            return;
        }
        let src = linear.to_vec();
        let sigma = self.sigma.max(1.0e-4);
        let two_sigma2 = 2.0 * sigma * sigma;
        for y in 0..h {
            let y0 = y.saturating_sub(r as usize);
            let y1 = (y + r as usize).min(h - 1);
            for x in 0..w {
                let x0 = x.saturating_sub(r as usize);
                let x1 = (x + r as usize).min(w - 1);
                let c = src[y * w + x];
                let lc = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(1.0e-3);
                let scale2 = lc * lc;
                let mut sum = [0.0f32; 3];
                let mut wsum = 0.0f32;
                for yy in y0..=y1 {
                    for xx in x0..=x1 {
                        let s = src[yy * w + xx];
                        let d = [s[0] - c[0], s[1] - c[1], s[2] - c[2]];
                        let d2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                        let wt = (-d2 / (two_sigma2 * scale2)).exp();
                        sum[0] += s[0] * wt;
                        sum[1] += s[1] * wt;
                        sum[2] += s[2] * wt;
                        wsum += wt;
                    }
                }
                if wsum > 0.0 {
                    linear[y * w + x] = [sum[0] / wsum, sum[1] / wsum, sum[2] / wsum];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_denoise_is_passthrough() {
        let mut img = vec![[0.1f32, 0.2, 0.3], [1.5, 0.0, 0.7]];
        let before = img.clone();
        let mut d = NoDenoise;
        assert!(d.is_noop());
        d.denoise(&mut img, 2, 1);
        assert_eq!(img, before);
    }

    #[test]
    fn bilateral_smooths_noise_but_keeps_edges() {
        // 平坦区里的小幅随机噪声应被压低（双边权重随相对色差衰减）。
        let mut img = vec![[0.5f32, 0.5, 0.5]; 9];
        img[4] = [0.54, 0.46, 0.5];
        let noisy_before = img[4][0];
        let mut d = BilateralDenoise::new(1, 0.25);
        d.denoise(&mut img, 9, 1);
        assert!(
            (img[4][0] - 0.5).abs() < (noisy_before - 0.5).abs() * 0.6,
            "小幅噪声没被压低：{}",
            img[4][0]
        );
        // 强边缘（0.2 | 0.8）不能被抹平：边界两侧仍各自贴近原值。
        let mut edge = vec![[0.2f32, 0.2, 0.2]; 4]
            .into_iter()
            .chain(vec![[0.8f32, 0.8, 0.8]; 4])
            .collect::<Vec<_>>();
        let mut d = BilateralDenoise::new(1, 0.25);
        d.denoise(&mut edge, 8, 1);
        assert!((edge[3][0] - 0.2).abs() < 0.01, "边缘暗侧被抹亮：{}", edge[3][0]);
        assert!((edge[4][0] - 0.8).abs() < 0.01, "边缘亮侧被抹暗：{}", edge[4][0]);
    }
}