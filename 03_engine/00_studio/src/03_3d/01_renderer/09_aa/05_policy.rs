// 代码风格鸿蒙化
// USD 未涉及：抗锯齿策略表只决定 3D 软光栅的 AA 方案组合，不读写 USD。
//! 3D 抗锯齿**唯一策略表**（V2 `23_aa::01_policy` 同口径）。
//!
//! 质量档：
//! - `Off`：全关；
//! - `Low`：仅 FXAA（默认最省，只处理强边缘）；
//! - `Medium`：MSAA 2×（多采样不足用 SSAA 2× 代偿）；
//! - `High`：MSAA 4×（默认稳定档，不叠加时间历史）；
//! - `Ultra`：MSAA 4× + FXAA（纯空间，无历史残留）；
//! - `Auto`：集显 / 大视口降中档，省电再降一档。
//!
//! 技术选择覆盖：`Auto` 按档位组合，`Ssaa / Msaa / Taa / Fxaa` 强制单方案，
//! 四套方案的算法实现统一在 SDK（SSAA → `geom23_soft::ssaa`，TAA / FXAA → `geom23_image::{taa, fxaa}`），
//! 本目录 `01_msaa` / `02_ssaa` / `04_fxaa` 只留入口与配置适配，TAA 入口内联在 `00_mod.rs`。
//! 说明：V3 软光栅没有逐像素亚像素抖动 / 运动矢量，TAA 只在显式
//! `AaTech::Taa`（`GEOM23_AA_TECH=taa`）时启用；`Auto` 不默认叠加时间历史，
//! 避免运动时拖影、重影与闪屏。
//! 2D 矢量与 UI / 文字不走本表：2D 固定解析覆盖率（16 条子扫描线 + 横向解析），
//! 文字固定字形覆盖率图集 + 线性预乘混合。

use geom23_contracts::base::Extent2D;

use crate::renderer::antialias::{self, AaLevel, AaTech, TAA_HISTORY_HIGH, TAA_HISTORY_ULTRA};

/// 软光栅当前支持的最大 SSAA 倍率（唯一口径在 SDK [`geom23_soft::ssaa::MAX_SCALE`]）。
pub const MAX_SSAA_SCALE: u32 = geom23_soft::ssaa::MAX_SCALE;
/// 软光栅当前支持的最大 MSAA 采样数。
pub const MAX_MSAA_SAMPLES: u32 = 8;
/// 自动档判定「大视口」的像素数阈值（约 1080p）。
pub const LARGE_VIEWPORT_PIXELS: u64 = 2_000_000;

/// 3D 渲染设备 / 视口能力（策略表降档依据）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AaCaps {
    /// 设备支持的最大 MSAA 采样数（0 = 不支持）。
    pub msaa_max: u32,
    /// 设备支持的最大 SSAA 倍率。
    pub ssaa_max: u32,
    /// 是否支持 TAA 历史缓冲。
    pub taa_supported: bool,
    /// 最大渲染目标边长（SSAA 放大后不得超限）。
    pub max_texture_dim: u32,
    /// 是否高 DPI 视口。
    pub high_dpi: bool,
    /// 是否集成显卡（降档依据）。
    pub integrated_gpu: bool,
    /// 是否省电模式。
    pub low_power: bool,
    /// 视口像素数。
    pub viewport_pixels: u64,
}

impl AaCaps {
    /// 当前 V3 CPU 软光栅的默认能力（可被未来 GPU 后端替换）。
    #[must_use]
    pub fn cpu(extent: Extent2D) -> Self {
        Self {
            msaa_max: MAX_MSAA_SAMPLES,
            ssaa_max: MAX_SSAA_SCALE,
            taa_supported: true,
            max_texture_dim: 8192,
            high_dpi: true,
            integrated_gpu: false,
            low_power: false,
            viewport_pixels: u64::from(extent.width) * u64::from(extent.height),
        }
    }
}

/// 策略表输出：一帧 3D 画面实际启用的抗锯齿组合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AaPlan {
    /// MSAA 采样数（1 = 关闭）。
    pub msaa: u32,
    /// SSAA 倍率（1 = 关闭）。
    pub ssaa: u32,
    /// 是否启用 TAA。
    pub taa: bool,
    /// TAA 历史帧数。
    pub taa_history: u32,
    /// 是否启用 FXAA。
    pub fxaa: bool,
}

impl AaPlan {
    /// 是否全部关闭。
    #[must_use]
    pub const fn is_off(&self) -> bool {
        self.msaa <= 1 && self.ssaa <= 1 && !self.taa && !self.fxaa
    }
}

/// 按质量档 + 技术选择 + 设备能力折出最终组合。
#[must_use]
pub fn plan(level: AaLevel, tech: AaTech, caps: AaCaps) -> AaPlan {
    let effective_level = resolve_auto_level(level, caps);
    let mut result = match effective_level {
        AaLevel::Off => AaPlan {
            msaa: 1,
            ssaa: 1,
            taa: false,
            taa_history: 0,
            fxaa: false,
        },
        AaLevel::Low => AaPlan {
            msaa: 1,
            ssaa: 1,
            taa: false,
            taa_history: 0,
            fxaa: true,
        },
        AaLevel::Medium => {
            if caps.msaa_max >= 2 {
                AaPlan {
                    msaa: 2,
                    ssaa: 1,
                    taa: false,
                    taa_history: 0,
                    fxaa: false,
                }
            } else {
                AaPlan {
                    msaa: 1,
                    ssaa: 2,
                    taa: false,
                    taa_history: 0,
                    fxaa: false,
                }
            }
        }
        AaLevel::High => AaPlan {
            msaa: 4,
            ssaa: 1,
            taa: false,
            taa_history: 0,
            fxaa: false,
        },
        AaLevel::Ultra => AaPlan {
            msaa: 4,
            ssaa: 1,
            taa: false,
            taa_history: 0,
            fxaa: true,
        },
        AaLevel::Auto => unreachable!("auto level resolved before plan"),
    };
    match tech {
        AaTech::Auto => {}
        AaTech::Ssaa => {
            result = AaPlan {
                msaa: 1,
                ssaa: antialias::config().ssaa_scale.max(2),
                taa: false,
                taa_history: 0,
                fxaa: false,
            };
        }
        AaTech::Msaa => {
            result = AaPlan {
                msaa: baseline_msaa(effective_level, caps),
                ssaa: 1,
                taa: false,
                taa_history: 0,
                fxaa: false,
            };
        }
        AaTech::Taa => {
            result = if caps.taa_supported {
                AaPlan {
                    msaa: baseline_msaa(effective_level, caps).max(2),
                    ssaa: 1,
                    taa: true,
                    taa_history: if matches!(effective_level, AaLevel::Ultra) {
                        TAA_HISTORY_ULTRA
                    } else {
                        TAA_HISTORY_HIGH
                    },
                    fxaa: false,
                }
            } else {
                AaPlan {
                    msaa: 1,
                    ssaa: 1,
                    taa: false,
                    taa_history: 0,
                    fxaa: true,
                }
            };
        }
        AaTech::Fxaa => {
            result = AaPlan {
                msaa: 1,
                ssaa: 1,
                taa: false,
                taa_history: 0,
                fxaa: true,
            };
        }
    }
    apply_caps(result, caps)
}

fn baseline_msaa(level: AaLevel, caps: AaCaps) -> u32 {
    let wanted = match level {
        AaLevel::Medium => 2,
        AaLevel::High | AaLevel::Ultra => 4,
        _ => caps.msaa_max.min(2),
    };
    wanted.min(caps.msaa_max).max(1)
}

fn resolve_auto_level(level: AaLevel, caps: AaCaps) -> AaLevel {
    let base = if level != AaLevel::Auto {
        level
    } else if caps.integrated_gpu || caps.viewport_pixels > LARGE_VIEWPORT_PIXELS {
        AaLevel::Medium
    } else {
        AaLevel::High
    };
    // Auto 档不依赖 TAA 历史，TAA 能力缺失不影响 High/Ultra 的空间抗锯齿档位。
    let capped = base;
    if caps.low_power {
        match capped {
            AaLevel::Ultra => AaLevel::High,
            AaLevel::High => AaLevel::Medium,
            AaLevel::Medium => AaLevel::Low,
            other => other,
        }
    } else {
        capped
    }
}

fn apply_caps(mut plan: AaPlan, caps: AaCaps) -> AaPlan {
    if caps.msaa_max == 0 || plan.msaa <= 1 {
        plan.msaa = 1;
    } else {
        plan.msaa = plan.msaa.min(caps.msaa_max);
    }
    let max_scale = caps.ssaa_max.min(antialias::SSAA_SCALE_MAX).max(1);
    plan.ssaa = plan.ssaa.clamp(1, max_scale);
    let dim_limit = if caps.max_texture_dim >= 1024 {
        caps.max_texture_dim
    } else {
        1024
    };
    // 视口尺寸未知时由 render 侧再按实际尺寸裁；这里先按能力上限裁倍率。
    if dim_limit < 2048 {
        plan.ssaa = plan.ssaa.min(2);
    }
    if !caps.taa_supported {
        plan.taa = false;
        plan.taa_history = 0;
    }
    plan
}

/// 当前配置 + 视口尺寸对应的 3D 抗锯齿组合。
#[must_use]
pub fn current_plan(extent: Extent2D, apply_switch: bool) -> AaPlan {
    let config = antialias::config();
    if !apply_switch || matches!(config.mode, antialias::AntialiasMode::Off) {
        return AaPlan {
            msaa: 1,
            ssaa: 1,
            taa: false,
            taa_history: 0,
            fxaa: false,
        };
    }
    plan(config.level, config.tech, AaCaps::cpu(extent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn large_caps() -> AaCaps {
        AaCaps::cpu(Extent2D {
            width: 800,
            height: 600,
        })
    }

    #[test]
    fn levels_follow_v2_policy_table() {
        let caps = large_caps();
        let off = plan(AaLevel::Off, AaTech::Auto, caps);
        assert!(off.is_off());
        let low = plan(AaLevel::Low, AaTech::Auto, caps);
        assert!(low.fxaa && low.msaa == 1 && !low.taa);
        let medium = plan(AaLevel::Medium, AaTech::Auto, caps);
        assert_eq!(medium.msaa, 2);
        assert!(!medium.fxaa && !medium.taa);
        let high = plan(AaLevel::High, AaTech::Auto, caps);
        assert_eq!(high.msaa, 4);
        assert!(
            !high.taa,
            "Auto High 不默认叠加 TAA，避免无运动矢量时重影/闪屏"
        );
        assert_eq!(high.taa_history, 0);
        let ultra = plan(AaLevel::Ultra, AaTech::Auto, caps);
        assert_eq!(ultra.msaa, 4);
        assert!(ultra.fxaa && !ultra.taa);
    }

    #[test]
    fn tech_override_selects_single_scheme() {
        let caps = large_caps();
        let ssaa = plan(AaLevel::High, AaTech::Ssaa, caps);
        assert!(ssaa.ssaa >= 2 && ssaa.msaa == 1 && !ssaa.taa && !ssaa.fxaa);
        let msaa = plan(AaLevel::High, AaTech::Msaa, caps);
        assert_eq!(msaa.msaa, 4);
        assert!(msaa.ssaa == 1 && !msaa.taa && !msaa.fxaa);
        let taa = plan(AaLevel::High, AaTech::Taa, caps);
        assert!(taa.taa && taa.taa_history == 8 && !taa.fxaa);
        let fxaa = plan(AaLevel::Ultra, AaTech::Fxaa, caps);
        assert!(fxaa.fxaa && fxaa.msaa == 1 && !fxaa.taa && fxaa.ssaa == 1);
    }

    #[test]
    fn capability_downgrade_disables_taa_and_medium_falls_back_to_ssaa() {
        let mut caps = large_caps();
        caps.taa_supported = false;
        let high = plan(AaLevel::High, AaTech::Auto, caps);
        assert!(!high.taa && high.msaa == 4, "Auto 档不启用时间历史");
        caps.msaa_max = 1;
        let medium = plan(AaLevel::Medium, AaTech::Auto, caps);
        assert_eq!(medium.msaa, 1);
        assert_eq!(medium.ssaa, 2, "无 MSAA 时用 SSAA 2× 代偿");
    }

    #[test]
    fn auto_level_large_viewport_prefers_medium() {
        let mut caps = large_caps();
        caps.integrated_gpu = true;
        let auto = plan(AaLevel::Auto, AaTech::Auto, caps);
        assert_eq!(auto.msaa, 2);
        caps.integrated_gpu = false;
        caps.low_power = true;
        let auto = plan(AaLevel::Auto, AaTech::Auto, caps);
        assert_eq!(auto.msaa, 2);
    }
}
