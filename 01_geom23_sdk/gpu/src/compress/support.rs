// USD 符合性待核：未过契约 §21 三闸
//! 是什么：按设备能力与用途挑选可用条目。
//! 参数和返回：Usage 四态；Request{usage, size, max_bpp}；choose(&Caps, &TextureSet, &Request) -> Choice。
//! 一般用法：先查能力再查有没有，最后才谈质量。
//! 用在案例：暂无

use core::fmt;

use super::format::{BlockFormat, ColorSpace, level_bytes};
use super::ktx2::TextureSet;
use crate::caps::Caps;

/// 这张纹理**是什么用途**。由上游（`2d::image` / `3d::material`）决定，
/// 不由格式猜。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// 颜色贴图（diffuse_color / emissive）：要 sRGB、3 通道以上。
    Color,
    /// 法线：要 Linear、2 通道以上（BC4 只有 1 通道，不够）。
    Normal,
    /// 遮罩 / ID / 高度：Data 空间，1 通道够用。
    Mask,
    /// HDR 环境图：只有 BC6H 或未压缩浮点。
    Hdr,
}

impl Usage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Color => "颜色",
            Self::Normal => "法线",
            Self::Mask => "遮罩",
            Self::Hdr => "HDR",
        }
    }
}

impl core::fmt::Display for Usage {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 选择请求。`max_bpp` 来自质量档，`None` 表示不限。
#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub usage: Usage,
    pub size: (u32, u32),
    pub max_bpp: Option<f32>,
}

impl Request {
    pub fn new(usage: Usage, size: (u32, u32)) -> Self {
        Self {
            usage,
            size,
            max_bpp: None,
        }
    }

    pub fn with_max_bpp(mut self, max_bpp: f32) -> Self {
        self.max_bpp = Some(max_bpp);
        self
    }
}

/// 选择结果。**必须能解释**：用户会问「为什么我的 4K 贴图变糊了」。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 用集合里的第几条（`TextureSet::entries` 的下标）与原因串。
    Use {
        index: usize,
        format: BlockFormat,
        reason: &'static str,
    },
    /// 没有可用条目，退回未压缩 RGBA8（由调用方按尺寸分配）。
    FallbackUncompressed { reason: &'static str },
    /// 连兜底都不行。
    Unsupported { reason: &'static str },
}

impl Choice {
    /// 是否可以直接上传压缩数据。
    pub fn is_compressed(&self) -> bool {
        matches!(self, Self::Use { .. })
    }

    /// 给用户看的一句话解释。
    pub fn reason(&self) -> &'static str {
        match self {
            Self::Use { reason, .. }
            | Self::FallbackUncompressed { reason }
            | Self::Unsupported { reason } => reason,
        }
    }
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Use { format, reason, .. } => write!(f, "使用 {format:?}（{reason}）"),
            Self::FallbackUncompressed { reason } => {
                write!(f, "退回未压缩 RGBA8（{reason}）")
            }
            Self::Unsupported { reason } => write!(f, "无法使用（{reason}）"),
        }
    }
}

/// 用途约束：这个格式能不能装这个用途的内容。
fn fits_usage(format: BlockFormat, usage: Usage) -> bool {
    let info = format.info();
    match usage {
        Usage::Color => info.channels >= 3 && info.color_space != ColorSpace::Data,
        Usage::Normal => info.channels >= 2 && info.color_space == ColorSpace::Linear,
        Usage::Mask => info.color_space != ColorSpace::Srgb && info.channels <= 2,
        Usage::Hdr => matches!(format, BlockFormat::Bc6H),
    }
}

/// 挑选一条可用的格式条目。
///
/// 顺序不能反：**先能力、再有没有、再用途、最后质量**。
/// 先按质量排序再取第一个支持的做法，会在只支持 ASTC 的设备上挑到 BC7 条目。
pub fn choose(caps: &Caps, set: &TextureSet, req: &Request) -> Choice {
    // 1. 尺寸必须被设备接受（否则后面全白费）。
    if !caps.texture_size_ok(req.size.0, req.size.1) {
        return Choice::Unsupported {
            reason: "纹理尺寸超过设备上限",
        };
    }

    // 2. 收集「设备支持 + 用途匹配 + 有 mip0 条目」的候选，按 bit/px 升序（省内存优先），
    //    同 bit/px 时保留集合中的原始顺序（稳定）。
    let mut candidates: Vec<(usize, BlockFormat)> = Vec::new();
    for (index, entry) in set.entries.iter().enumerate() {
        if entry.level != 0 {
            continue;
        }
        if !caps.supports_sampled(entry.format) {
            continue;
        }
        // 需要缩放的贴图必须能线性过滤，否则缩小会出现硬块。
        if set.mip_levels > 1 && !caps.supports_linear_filter(entry.format) {
            continue;
        }
        if !fits_usage(entry.format, req.usage) {
            continue;
        }
        candidates.push((index, entry.format));
    }

    candidates.sort_by(|a, b| {
        let ba = a.1.bits_per_pixel();
        let bb = b.1.bits_per_pixel();
        ba.partial_cmp(&bb).unwrap_or(core::cmp::Ordering::Equal)
    });

    // 3. 质量档限制：≤ max_bpp 的优先；一个都没有就说明档位太紧。
    let mut tight = 0;
    if let Some(max_bpp) = req.max_bpp {
        let before = candidates.len();
        candidates.retain(|(_, f)| f.bits_per_pixel() <= max_bpp + 1e-6);
        tight = before - candidates.len();
    }

    if let Some((index, format)) = candidates.first().copied() {
        let reason = if tight > 0 {
            "按质量档限制挑选（≤ 档位上限的 bit/px）"
        } else {
            "设备支持且符合用途"
        };
        return Choice::Use {
            index,
            format,
            reason,
        };
    }

    // 4. 没有任何压缩条目可用：退回未压缩。RGBA8 在所有目标平台上都可用，
    //    所以这里只检查设备能力，不做分辨率自动降级。
    if caps.supports_sampled(BlockFormat::Rgba8) {
        let reason = if tight > 0 {
            "没有同时满足能力、用途与档位的条目，退回未压缩"
        } else if candidates_empty_because_of_usage(set, caps, req) {
            "没有符合用途的格式条目，退回未压缩"
        } else {
            "设备不支持集合里的任何格式，退回未压缩"
        };
        return Choice::FallbackUncompressed { reason };
    }

    Choice::Unsupported {
        reason: "设备连 RGBA8 都不可用",
    }
}

/// 只用于让上面的原因串更准确：是否存在「设备支持但用途不符」的条目。
fn candidates_empty_because_of_usage(set: &TextureSet, caps: &Caps, req: &Request) -> bool {
    set.entries
        .iter()
        .filter(|e| e.level == 0 && caps.supports_sampled(e.format))
        .any(|e| !fits_usage(e.format, req.usage))
}

/// 某个格式在这套集合里第 0 级的字节数（用于体积预估与面板显示）。
pub fn level0_bytes(set: &TextureSet, format: BlockFormat) -> Option<u64> {
    let entry = set.entry(0, format)?;
    Some(
        entry
            .len
            .max(level_bytes(format, (set.width, set.height)).min(entry.len)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compress::ktx2::SetEntry;

    fn set_with(formats: &[BlockFormat], mips: u32) -> TextureSet {
        let mut entries = Vec::new();
        for level in 0..mips {
            for f in formats {
                entries.push(SetEntry {
                    level,
                    format: *f,
                    offset: 0,
                    len: 16,
                });
            }
        }
        TextureSet {
            width: 512,
            height: 512,
            mip_levels: mips,
            entries,
        }
    }

    #[test]
    fn picks_a_format_the_device_actually_supports() {
        // 集合里同时有 BC7 与 ASTC，但设备只支持 ASTC：
        // 先按质量挑 BC7 的实现会在这里失败。
        let set = set_with(&[BlockFormat::Bc7, BlockFormat::Astc4x4], 1);
        let caps = {
            let mut c = Caps::fallback();
            c.set_format(
                BlockFormat::Astc4x4,
                crate::caps::FormatFeatures::sampled(true),
            );
            c.set_format(
                BlockFormat::Rgba8,
                crate::caps::FormatFeatures::sampled(true),
            );
            c
        };
        match choose(&caps, &set, &Request::new(Usage::Color, (512, 512))) {
            Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Astc4x4),
            other => panic!("expected Astc4x4, got {other:?}"),
        }
    }

    #[test]
    fn usage_constraints_are_enforced() {
        // 法线不能用 sRGB 的 BC7，也不能用只有 1 通道的 BC4。
        let set = set_with(&[BlockFormat::Bc7, BlockFormat::Bc4, BlockFormat::Bc5], 1);
        let caps = Caps::desktop_preset();
        match choose(&caps, &set, &Request::new(Usage::Normal, (256, 256))) {
            Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc5),
            other => panic!("expected Bc5, got {other:?}"),
        }

        // 颜色不能用 Data 空间的 R8。
        let set = set_with(&[BlockFormat::R8, BlockFormat::Bc1], 1);
        match choose(&caps, &set, &Request::new(Usage::Color, (256, 256))) {
            Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc1),
            other => panic!("expected Bc1, got {other:?}"),
        }

        // HDR 只有 BC6H 可用。
        let set = set_with(&[BlockFormat::Bc7, BlockFormat::Bc6H], 1);
        match choose(&caps, &set, &Request::new(Usage::Hdr, (256, 256))) {
            Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc6H),
            other => panic!("expected Bc6H, got {other:?}"),
        }
    }

    #[test]
    fn bpp_budget_prefers_smaller_formats() {
        let set = set_with(&[BlockFormat::Bc7, BlockFormat::Bc1], 1);
        let caps = Caps::desktop_preset();
        // 不限档位时按「省内存优先」挑 BC1（4 bit/px）。
        match choose(&caps, &set, &Request::new(Usage::Color, (256, 256))) {
            Choice::Use { format, .. } => assert_eq!(format, BlockFormat::Bc1),
            other => panic!("got {other:?}"),
        }
        // 档位 ≤ 2 bit/px 时两个都不满足 → 退回未压缩并说明原因。
        let choice = choose(
            &caps,
            &set,
            &Request::new(Usage::Color, (256, 256)).with_max_bpp(2.0),
        );
        assert!(matches!(choice, Choice::FallbackUncompressed { .. }));
        assert!(choice.reason().contains("档位"));
    }

    #[test]
    fn filter_requirement_depends_on_mip_chain() {
        let mut caps = Caps::fallback();
        // 声明支持 BC7 但只允许最近邻（低端驱动常见）。
        caps.set_format(BlockFormat::Bc7, crate::caps::FormatFeatures::SAMPLED);
        caps.set_format(
            BlockFormat::Rgba8,
            crate::caps::FormatFeatures::sampled(true),
        );

        // 无 mip：线性过滤不是必需，可用。
        let set = set_with(&[BlockFormat::Bc7], 1);
        assert!(choose(&caps, &set, &Request::new(Usage::Color, (64, 64))).is_compressed());

        // 有 mip：需要缩放采样，必须能线性过滤 → 退回未压缩。
        let set = set_with(&[BlockFormat::Bc7], 3);
        let choice = choose(&caps, &set, &Request::new(Usage::Color, (64, 64)));
        assert!(!choice.is_compressed());
    }

    #[test]
    fn unsupported_when_even_rgba8_is_missing() {
        let caps = Caps::fallback();
        let set = set_with(&[BlockFormat::Bc7], 1);
        let choice = choose(&caps, &set, &Request::new(Usage::Color, (64, 64)));
        assert!(matches!(choice, Choice::Unsupported { .. }));
    }

    #[test]
    fn oversize_texture_is_rejected_early() {
        let caps = Caps::gles_preset();
        let set = set_with(&[BlockFormat::Etc2Rgba], 1);
        let choice = choose(&caps, &set, &Request::new(Usage::Color, (16384, 16384)));
        assert!(matches!(choice, Choice::Unsupported { .. }));
        assert!(choice.reason().contains("尺寸"));
    }

    #[test]
    fn reason_strings_are_human_readable() {
        let caps = Caps::gles_preset();
        let set = set_with(&[BlockFormat::Bc7], 1);
        let choice = choose(&caps, &set, &Request::new(Usage::Color, (64, 64)));
        assert!(matches!(choice, Choice::FallbackUncompressed { .. }));
        assert!(choice.to_string().contains("未压缩"));
    }
}