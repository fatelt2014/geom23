// 代码风格鸿蒙化
// USD 未涉及：TAA 只混合 3D 渲染出的二维图像，不读写 USD 场景。
//! 时间抗锯齿（TAA）历史混合与 Halton 抖动（迁自引擎 V2 `23_aa::04_taa`）：
//! - Halton(2, 3) 序列给出亚像素抖动偏移；
//! - 新帧与历史帧按历史权重混合，历史邻域按 3×3 当前帧极值夹紧（压运动鬼影）；
//! - 画幅变化 / 显式 reset 时清历史，避免旧画面拖影到新尺寸。

use geom23_contracts::base::{Extent2D, Point2D};

use crate::buffer::ImageBuffer;

/// TAA 历史状态（`clamp` 是邻域夹紧强度，`1.0` 为 V2 默认口径）。
#[derive(Clone, Debug)]
pub struct TaaState {
    history: Option<ImageBuffer>,
    frame: u32,
    clamp: f32,
}

impl Default for TaaState {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl TaaState {
    /// 新建历史状态；`clamp` 每档按 `8/255` 颜色级向 3×3 当前帧邻域外扩（`0` = 不夹紧）。
    #[must_use]
    pub fn new(clamp: f32) -> Self {
        Self {
            history: None,
            frame: 0,
            clamp,
        }
    }

    /// 清空历史（画幅变化、切换场景、重置渲染器时调用）。
    pub fn reset(&mut self) {
        self.history = None;
        self.frame = 0;
    }

    /// 当前是否已有可用的历史帧。
    #[must_use]
    pub fn has_history(&self) -> bool {
        self.history.is_some()
    }

    /// 已累计帧数。
    #[must_use]
    pub const fn frame_count(&self) -> u32 {
        self.frame
    }

    /// 把新帧与历史帧混合并更新历史；`history_length` 为计划历史长度（8 / 16）。
    pub fn accumulate(&mut self, current: ImageBuffer, history_length: u32) -> ImageBuffer {
        let history_len = history_length.clamp(2, 64);
        let replace = match &self.history {
            Some(history)
                if history.width() == current.width() && history.height() == current.height() => false,
            _ => true,
        };
        if replace {
            self.history = Some(current.clone());
            self.frame = 1;
            return current;
        }
        let history = self.history.as_ref().expect("history checked above");
        // 与 V2 `TaaHistory::weight` 同口径：历史权重从 1/(已累计帧+1) 逐帧递减，
        // 到 `history_len` 后固定在 `1/history_len`（默认 8 帧即历史 1/8、当前 7/8），
        // 不再从第 2 帧起就强压当前帧，避免运动时拖出残影和闪烁。
        let history_weight = (1.0 / history_len as f32)
            .max(1.0 / (self.frame as f32 + 1.0))
            .clamp(0.0, 1.0);
        let new_weight = 1.0 - history_weight;
        let keep_weight = history_weight;
        let pad = self.clamp.max(0.0) * (8.0 / 255.0);
        let width = current.width() as usize;
        let height = current.height() as usize;
        let current_data = current.data();
        let history_data = history.data();
        let mut out = current.clone();
        {
            let out_data = out.data_mut();
            for y in 0..height {
                let y_up = y.saturating_sub(1);
                let y_down = (y + 1).min(height.saturating_sub(1));
                for x in 0..width {
                    let x_left = x.saturating_sub(1);
                    let x_right = (x + 1).min(width.saturating_sub(1));
                    // 3×3 当前帧邻域逐通道极值（迁自 V2 `blendRows` 的邻域夹紧，压运动鬼影）。
                    let mut lo = [f32::INFINITY; 3];
                    let mut hi = [f32::NEG_INFINITY; 3];
                    for sy in [y_up, y, y_down] {
                        for sx in [x_left, x, x_right] {
                            let off = (sy * width + sx) * 4;
                            for c in 0..3 {
                                let value = current_data[off + c];
                                lo[c] = lo[c].min(value);
                                hi[c] = hi[c].max(value);
                            }
                        }
                    }
                    let off = (y * width + x) * 4;
                    let dst = &mut out_data[off..off + 4];
                    for c in 0..3 {
                        let old =
                            history_data[off + c].clamp((lo[c] - pad).max(0.0), hi[c] + pad);
                        dst[c] = old * keep_weight + current_data[off + c] * new_weight;
                    }
                    dst[3] = history_data[off + 3] * keep_weight
                        + current_data[off + 3] * new_weight;
                }
            }
        }
        self.history = Some(out.clone());
        self.frame = self.frame.saturating_add(1);
        out
    }

    /// 用最新帧覆盖历史（当前帧被外部修改时同步）。
    pub fn commit(&mut self, image: &ImageBuffer) {
        self.history = Some(image.clone());
    }
}

/// Halton(2, 3) 抖动偏移，返回 `[-0.5, 0.5]` 范围内的像素偏移。
#[must_use]
pub fn halton_jitter(frame: u32) -> Point2D {
    let index = frame.saturating_add(1);
    Point2D {
        x: halton(index, 2) - 0.5,
        y: halton(index, 3) - 0.5,
    }
}

/// 通用 Halton 序列项（转发 `geom23_math::rng::halton`，全仓唯一实现）。
#[must_use]
pub fn halton(index: u32, base: u32) -> f64 {
    geom23_math::rng::halton(u64::from(index), base)
}

/// 画幅尺寸是否与当前历史不一致（外部可用于判断是否需要 reset）。
#[must_use]
pub fn history_mismatch(state: &TaaState, extent: Extent2D) -> bool {
    state
        .history
        .as_ref()
        .is_some_and(|history| history.width() != extent.width || history.height() != extent.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(value: f32) -> ImageBuffer {
        let extent = Extent2D {
            width: 4,
            height: 4,
        };
        let mut texels = Vec::with_capacity(4 * 4 * 4);
        for _ in 0..16 {
            texels.extend_from_slice(&[value, value, value, 1.0]);
        }
        ImageBuffer::from_texels(extent, 4, &texels).expect("图像")
    }

    #[test]
    fn accumulation_blends_history_and_new_frame() {
        let mut state = TaaState::default();
        let first = state.accumulate(solid(0.0), 4);
        assert!((first.data()[0] - 0.0).abs() < 1e-6, "首帧直接作为历史");
        let second = state.accumulate(solid(1.0), 4);
        assert!(
            second.data()[0] > 0.9,
            "历史先被 3×3 邻域夹紧到当前白色邻域，再按 50% 混合，应接近白色，得到 {}",
            second.data()[0]
        );
        assert_eq!(state.frame_count(), 2);
        assert!(state.has_history());
    }

    #[test]
    fn neighborhood_clamp_suppresses_ghosting_on_scene_change() {
        let mut state = TaaState::default();
        state.accumulate(solid(1.0), 8);
        let second = state.accumulate(solid(0.0), 8);
        assert!(
            second.data()[0] < 0.05,
            "旧白色历史必须被当前黑色邻域夹紧，不能留亮鬼影：{}",
            second.data()[0]
        );
    }

    #[test]
    fn reset_and_size_change_clear_history() {
        let mut state = TaaState::default();
        state.accumulate(solid(0.2), 8);
        assert!(history_mismatch(
            &state,
            Extent2D {
                width: 8,
                height: 4
            }
        ));
        state.reset();
        assert!(!state.has_history());
        assert_eq!(state.frame_count(), 0);
    }

    #[test]
    fn halton_jitter_stays_in_unit_range() {
        for frame in 0..16 {
            let point = halton_jitter(frame);
            assert!((-0.5..=0.5).contains(&point.x));
            assert!((-0.5..=0.5).contains(&point.y));
        }
    }
}