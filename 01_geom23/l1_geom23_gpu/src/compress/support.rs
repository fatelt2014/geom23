// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：按设备能力与用途挑选可用条目。
//! 参数和返回：Usage 四态；Request{usage, size, max_bpp}；choose(&Caps, &TextureSet, &Request) -> Choice。
//! 一般用法：先查能力再查有没有，最后才谈质量。
//! 用在案例：暂无

use core::fmt;

use super::format::{BlockFormat, TexelColorSpace, levelBytes};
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
  // - 作用：as_str
  // - 参数：（self，self：值）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`support::as_str(self)`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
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
  pub maxBpp: Option<f32>,
}

impl Request {
  // - 作用：new
  // - 参数：（Usage，usage：值）；（(u32, u32)，size：值）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`support::new(usage, size)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(usage: Usage, size: (u32, u32)) -> Self {
    Self {
      usage,
      size,
      maxBpp: None,
    }
  }

  pub fn withMaxBpp(mut self, maxBpp: f32) -> Self {
    self.maxBpp = Some(maxBpp);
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
  // - 作用：是否可以直接上传压缩
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`support::isCompressed(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn isCompressed(&self) -> bool {
    matches!(self, Self::Use { .. })
  }

  // - 作用：给用户看的一句话解释
  // - 参数：（&self，self：借用）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`support::reason(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn reason(&self) -> &'static str {
    match self {
      Self::Use { reason, .. } | Self::FallbackUncompressed { reason } | Self::Unsupported { reason } => reason,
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
fn fitsUsage(format: BlockFormat, usage: Usage) -> bool {
  let info = format.info();
  match usage {
    Usage::Color => info.channels >= 3 && info.colorSpace != TexelColorSpace::Data,
    Usage::Normal => info.channels >= 2 && info.colorSpace == TexelColorSpace::Linear,
    Usage::Mask => info.colorSpace != TexelColorSpace::Srgb && info.channels <= 2,
    Usage::Hdr => matches!(format, BlockFormat::Bc6H),
  }
}

// - 作用：挑选一条可用的格式条
// - 参数：（&Caps，caps：借用）；（&TextureSet，set：借用）；（&Request，req：借用）
// - 返回：（Choice，值结果）
// - 常见使用方法：`fmt::choose(caps, set, req)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
  pub fn choose(caps: &Caps, set: &TextureSet, req: &Request) -> Choice {
  // 1. 尺寸必须被设备接受（否则后面全白费）。
  if !caps.textureSizeOk(req.size.0, req.size.1) {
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
    if !caps.supportsSampled(entry.format) {
      continue;
    }
    // 需要缩放的贴图必须能线性过滤，否则缩小会出现硬块。
    if set.mipLevels > 1 && !caps.supportsLinearFilter(entry.format) {
      continue;
    }
    if !fitsUsage(entry.format, req.usage) {
      continue;
    }
    candidates.push((index, entry.format));
  }

  candidates.sort_by(|a, b| {
    let ba = a.1.bitsPerPixel();
    let bb = b.1.bitsPerPixel();
    ba.partial_cmp(&bb).unwrap_or(core::cmp::Ordering::Equal)
  });

  // 3. 质量档限制：≤ max_bpp 的优先；一个都没有就说明档位太紧。
  let mut tight = 0;
  if let Some(maxBpp) = req.maxBpp {
    let before = candidates.len();
    candidates.retain(|(_, f)| f.bitsPerPixel() <= maxBpp + 1e-6);
    tight = before - candidates.len();
  }

  if let Some((index, format)) = candidates.first().copied() {
    let reason = if tight > 0 {
      "按质量档限制挑选（≤ 档位上限的 bit/px）"
    } else {
      "设备支持且符合用途"
    };
    return Choice::Use { index, format, reason };
  }

  // 4. 没有任何压缩条目可用：退回未压缩。RGBA8 在所有目标平台上都可用，
  //    所以这里只检查设备能力，不做分辨率自动降级。
  if caps.supportsSampled(BlockFormat::Rgba8) {
    let reason = if tight > 0 {
      "没有同时满足能力、用途与档位的条目，退回未压缩"
    } else if candidatesEmptyBecauseOfUsage(set, caps, req) {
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
fn candidatesEmptyBecauseOfUsage(set: &TextureSet, caps: &Caps, req: &Request) -> bool {
  set
    .entries
    .iter()
    .filter(|e| e.level == 0 && caps.supportsSampled(e.format))
    .any(|e| !fitsUsage(e.format, req.usage))
}

// - 作用：某个格式在这套集合里
// - 参数：（&TextureSet，set：借用）；（BlockFormat，format：值）
// - 返回：（Option<u64>，可选值结果）
// - 常见使用方法：`support::level0Bytes(set, format)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn level0Bytes(set: &TextureSet, format: BlockFormat) -> Option<u64> {
  let entry = set.entry(0, format)?;
  Some(
    entry
      .len
      .max(levelBytes(format, (set.width, set.height)).min(entry.len)),
  )
}

#[cfg(test)]
#[path = "../../tests_src/compress/support__tests.rs"]
mod tests;
