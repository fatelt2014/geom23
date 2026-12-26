// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：后端选择：枚举 Vulkan 与 GLES，探测可用性并按优先级挑选。
//! 参数和返回：enum Backend；BackendCaps；probe() -> Vec<(Backend, BackendCaps)>；select(prefer) -> Result<Backend>。
//! 一般用法：启动时探测一次，之后整条通路只认一个后端。
//! 用在案例：3D 案例 的 GpuVulkan 到 GpuGles 回退

use core::fmt;

use crate::caps::Caps;

/// 图形后端。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Backend {
  /// Vulkan（主路径：桌面、鸿蒙 PC）。
  Vulkan,
  /// OpenGL ES 3.1+（兜底：只有 GL 驱动的机器）。
  Gles,
}

impl Backend {
  // - 作用：稳定短名
  // - 参数：（self，self：值）
  // - 返回：（&'static str，借用结果）
  // - 常见使用方法：`backend::as_str(self)`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
  pub fn as_str(self) -> &'static str {
    match self {
      Self::Vulkan => "vulkan",
      Self::Gles => "gles",
    }
  }

  // - 作用：从配置字符串解析
  // - 参数：（&str，name：借用）
  // - 返回：（Option<Self>，可选值结果）
  // - 常见使用方法：`backend::parse(name)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn parse(name: &str) -> Option<Self> {
    if name.eq_ignore_ascii_case("vulkan") || name.eq_ignore_ascii_case("vk") {
      Some(Self::Vulkan)
    } else if name.eq_ignore_ascii_case("gles") || name.eq_ignore_ascii_case("gles2") {
      Some(Self::Gles)
    } else {
      None
    }
  }

  // - 作用：该后端的最低可接受版
  // - 参数：（self，self：值）
  // - 返回：（(u32, u32, u32)，值结果）
  // - 常见使用方法：`backend::minimumVersion(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn minimumVersion(self) -> (u32, u32, u32) {
    match self {
      Self::Vulkan => (1, 0, 0),
      Self::Gles => (3, 1, 0),
    }
  }
}

impl fmt::Display for Backend {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// 一个可用后端的能力摘要。字段刻意保持扁平：这些是选后端时唯一需要看的量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackendCaps {
  pub backend: Backend,
  /// `(major, minor, patch)`。
  pub apiVersion: (u32, u32, u32),
  pub supportsCompute: bool,
  pub supportsTimestamp: bool,
  pub maxTexture2d: u32,
  pub maxSamplers: u32,
}

impl BackendCaps {
  // - 作用：new
  // - 参数：（Backend，backend：值）；（(u32, u32, u32)，apiVersion：值）；（u32，maxTexture2d：整数）；（u32，maxSamplers：整数）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`backend::new(backend, apiVersion, maxTexture2d, maxSamplers)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new(backend: Backend, apiVersion: (u32, u32, u32), maxTexture2d: u32, maxSamplers: u32) -> Self {
    Self {
      backend,
      apiVersion,
      supportsCompute: false,
      supportsTimestamp: false,
      maxTexture2d,
      maxSamplers,
    }
  }

  pub fn withCompute(mut self, on: bool) -> Self {
    self.supportsCompute = on;
    self
  }

  pub fn withTimestamp(mut self, on: bool) -> Self {
    self.supportsTimestamp = on;
    self
  }

  // - 作用：版本是否达到该后端的
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`backend::versionOk(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn versionOk(&self) -> bool {
    self.apiVersion >= self.backend.minimumVersion()
  }
}

/// 应用对后端的最低要求。默认值 = 只要能画：1 张纹理、1 个采样器。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirements {
  pub minTexture2d: u32,
  pub minSamplers: u32,
  pub needCompute: bool,
  pub needTimestamp: bool,
}

impl Default for Requirements {
  fn default() -> Self {
    Self {
      minTexture2d: 1,
      minSamplers: 1,
      needCompute: false,
      needTimestamp: false,
    }
  }
}

impl Requirements {
  // - 作用：从设备限制表推导最低
  // - 参数：（&Caps，caps：借用）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`backend::fromCaps(caps)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fromCaps(caps: &Caps) -> Self {
    Self {
      minTexture2d: caps.maxTextureSize(),
      minSamplers: 1,
      needCompute: caps.supportsCompute(),
      needTimestamp: caps.supportsTimestampQuery(),
    }
  }

  // - 作用：返回第一个不满足的项
  // - 参数：（&self，self：借用）；（&BackendCaps，caps：借用）
  // - 返回：（Option<&'static str>，可选值结果）
  // - 常见使用方法：`backend::firstUnmet(self, caps)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn firstUnmet(&self, caps: &BackendCaps) -> Option<&'static str> {
    if !caps.versionOk() {
      return Some("版本低于后端最低要求");
    }
    if caps.maxTexture2d < self.minTexture2d {
      return Some("max_texture_2d 不够");
    }
    if caps.maxSamplers < self.minSamplers {
      return Some("max_samplers 不够");
    }
    if self.needCompute && !caps.supportsCompute {
      return Some("缺少 compute");
    }
    if self.needTimestamp && !caps.supportsTimestamp {
      return Some("缺少 timestamp 查询");
    }
    None
  }
}

/// 选择失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectError {
  /// 用户显式指定的后端没有被探测到（驱动缺失、被策略禁用）。
  PreferUnavailable(Backend),
  /// 指定/默认的后端存在，但能力不达标。
  MissingCapability { backend: Backend, what: &'static str },
  /// 一个后端都没有。
  NoUsableBackend,
}

impl fmt::Display for SelectError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::PreferUnavailable(b) => write!(f, "指定的后端 {b} 不可用"),
      Self::MissingCapability { backend, what } => {
        write!(f, "后端 {backend} 能力不足：{what}")
      }
      Self::NoUsableBackend => f.write_str("没有可用的图形后端（Vulkan / GLES 都没有）"),
    }
  }
}

impl std::error::Error for SelectError {}

// - 作用：从
// - 参数：（&[BackendCaps]，available：借用）；（Option<Backend>，prefer：可选值）；（&Requirements，requirements：借用）
// - 返回：（Result<Backend, SelectError>，结果结果）
// - 常见使用方法：`backend::selectFrom(available, prefer, requirements)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn selectFrom( available: &[BackendCaps], prefer: Option<Backend>, requirements: &Requirements, ) -> Result<Backend, SelectError> {
  if available.is_empty() {
    return Err(SelectError::NoUsableBackend);
  }

  // 1. 显式指定：必须存在且达标，否则报错（不静默回落）。
  if let Some(want) = prefer {
    let caps = available
      .iter()
      .find(|c| c.backend == want)
      .ok_or(SelectError::PreferUnavailable(want))?;
    if let Some(what) = requirements.firstUnmet(caps) {
      return Err(SelectError::MissingCapability { backend: want, what });
    }
    return Ok(want);
  }

  // 2. 自动：Vulkan 优先，其次 GLES；跳过不达标的。
  for backend in [Backend::Vulkan, Backend::Gles] {
    let usable = available
      .iter()
      .any(|c| c.backend == backend && requirements.firstUnmet(c).is_none());
    if usable {
      return Ok(backend);
    }
  }

  // 3. 一个都不达标：把「最接近的那个」的原因报出来，比只说「没有可用后端」好排查。
  let first = &available[0];
  Err(SelectError::MissingCapability {
    backend: first.backend,
    what: requirements.firstUnmet(first).unwrap_or("能力不足"),
  })
}

/// 探测可用后端，按优先级（Vulkan 在前）排序。
///
/// `TODO(M1)`：实现要 `platform::dynamic_lib` 加载 `vulkan-1.dll` / `libvulkan.so` /
/// `libGLESv2.so` 并调 `vkEnumerateInstanceVersion` / `eglQueryString`，
/// 这两件事都在 platform 侧，接口未就绪前不在此处复制代码。
#[cfg(test)]
#[path = "../tests_src/backend__tests.rs"]
mod tests;
