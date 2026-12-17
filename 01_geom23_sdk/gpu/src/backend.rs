// USD 符合性待核：未过契约 §21 三闸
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
    /// 稳定短名，用于日志与配置项（`"vulkan"` / `"gles"`）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vulkan => "vulkan",
            Self::Gles => "gles",
        }
    }

    /// 从配置字符串解析，大小写不敏感。
    pub fn parse(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("vulkan") || name.eq_ignore_ascii_case("vk") {
            Some(Self::Vulkan)
        } else if name.eq_ignore_ascii_case("gles") || name.eq_ignore_ascii_case("gles2") {
            Some(Self::Gles)
        } else {
            None
        }
    }

    /// 该后端的最低可接受版本。
    pub fn minimum_version(self) -> (u32, u32, u32) {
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
    pub api_version: (u32, u32, u32),
    pub supports_compute: bool,
    pub supports_timestamp: bool,
    pub max_texture_2d: u32,
    pub max_samplers: u32,
}

impl BackendCaps {
    pub fn new(
        backend: Backend,
        api_version: (u32, u32, u32),
        max_texture_2d: u32,
        max_samplers: u32,
    ) -> Self {
        Self {
            backend,
            api_version,
            supports_compute: false,
            supports_timestamp: false,
            max_texture_2d,
            max_samplers,
        }
    }

    pub fn with_compute(mut self, on: bool) -> Self {
        self.supports_compute = on;
        self
    }

    pub fn with_timestamp(mut self, on: bool) -> Self {
        self.supports_timestamp = on;
        self
    }

    /// 版本是否达到该后端的最低要求（GLES 3.0 直接判不合格）。
    pub fn version_ok(&self) -> bool {
        self.api_version >= self.backend.minimum_version()
    }
}

/// 应用对后端的最低要求。默认值 = 只要能画：1 张纹理、1 个采样器。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirements {
    pub min_texture_2d: u32,
    pub min_samplers: u32,
    pub need_compute: bool,
    pub need_timestamp: bool,
}

impl Default for Requirements {
    fn default() -> Self {
        Self {
            min_texture_2d: 1,
            min_samplers: 1,
            need_compute: false,
            need_timestamp: false,
        }
    }
}

impl Requirements {
    /// 从设备限制表推导最低要求：应用已经按 `Caps` 申请了多大，就至少要有那么大。
    pub fn from_caps(caps: &Caps) -> Self {
        Self {
            min_texture_2d: caps.max_texture_size(),
            min_samplers: 1,
            need_compute: caps.supports_compute(),
            need_timestamp: caps.supports_timestamp_query(),
        }
    }

    /// 返回第一个不满足的项，全满足时返回 `None`。
    pub fn first_unmet(&self, caps: &BackendCaps) -> Option<&'static str> {
        if !caps.version_ok() {
            return Some("版本低于后端最低要求");
        }
        if caps.max_texture_2d < self.min_texture_2d {
            return Some("max_texture_2d 不够");
        }
        if caps.max_samplers < self.min_samplers {
            return Some("max_samplers 不够");
        }
        if self.need_compute && !caps.supports_compute {
            return Some("缺少 compute");
        }
        if self.need_timestamp && !caps.supports_timestamp {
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
    MissingCapability {
        backend: Backend,
        what: &'static str,
    },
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

/// 从「已探测到的后端」里按策略挑一个。纯函数，不加载任何库。
///
/// `available` 的顺序不重要（内部按优先级再排一遍），但同一后端只允许出现一次，
/// 重复项以先出现的为准。
pub fn select_from(
    available: &[BackendCaps],
    prefer: Option<Backend>,
    requirements: &Requirements,
) -> Result<Backend, SelectError> {
    if available.is_empty() {
        return Err(SelectError::NoUsableBackend);
    }

    // 1. 显式指定：必须存在且达标，否则报错（不静默回落）。
    if let Some(want) = prefer {
        let caps = available
            .iter()
            .find(|c| c.backend == want)
            .ok_or(SelectError::PreferUnavailable(want))?;
        if let Some(what) = requirements.first_unmet(caps) {
            return Err(SelectError::MissingCapability {
                backend: want,
                what,
            });
        }
        return Ok(want);
    }

    // 2. 自动：Vulkan 优先，其次 GLES；跳过不达标的。
    for backend in [Backend::Vulkan, Backend::Gles] {
        let usable = available
            .iter()
            .any(|c| c.backend == backend && requirements.first_unmet(c).is_none());
        if usable {
            return Ok(backend);
        }
    }

    // 3. 一个都不达标：把「最接近的那个」的原因报出来，比只说「没有可用后端」好排查。
    let first = &available[0];
    Err(SelectError::MissingCapability {
        backend: first.backend,
        what: requirements.first_unmet(first).unwrap_or("能力不足"),
    })
}

/// 探测可用后端，按优先级（Vulkan 在前）排序。
///
/// `TODO(M1)`：实现要 `platform::dynamic_lib` 加载 `vulkan-1.dll` / `libvulkan.so` /
/// `libGLESv2.so` 并调 `vkEnumerateInstanceVersion` / `eglQueryString`，
/// 这两件事都在 platform 侧，接口未就绪前不在此处复制代码。
#[cfg(test)]
mod tests {
    use super::*;

    fn vk() -> BackendCaps {
        BackendCaps::new(Backend::Vulkan, (1, 3, 0), 16384, 16)
            .with_compute(true)
            .with_timestamp(true)
    }

    fn gles() -> BackendCaps {
        BackendCaps::new(Backend::Gles, (3, 2, 0), 8192, 16).with_compute(true)
    }

    #[test]
    fn prefers_vulkan_when_both_available() {
        let list = [gles(), vk()];
        let got = select_from(&list, None, &Requirements::default()).unwrap();
        assert_eq!(got, Backend::Vulkan);
    }

    #[test]
    fn falls_back_to_gles() {
        let got = select_from(&[gles()], None, &Requirements::default()).unwrap();
        assert_eq!(got, Backend::Gles);
    }

    #[test]
    fn honors_explicit_preference() {
        let list = [vk(), gles()];
        let got = select_from(&list, Some(Backend::Gles), &Requirements::default()).unwrap();
        assert_eq!(got, Backend::Gles);
    }

    #[test]
    fn explicit_preference_that_is_missing_is_an_error() {
        let err =
            select_from(&[gles()], Some(Backend::Vulkan), &Requirements::default()).unwrap_err();
        assert_eq!(err, SelectError::PreferUnavailable(Backend::Vulkan));
    }

    #[test]
    fn outdated_gles_is_rejected() {
        // GLES 3.0 没有 compute shader，按最低版本 3.1 判不合格。
        let old = BackendCaps::new(Backend::Gles, (3, 0, 0), 8192, 16);
        let err = select_from(&[old], None, &Requirements::default()).unwrap_err();
        assert!(matches!(
            err,
            SelectError::MissingCapability {
                backend: Backend::Gles,
                ..
            }
        ));
    }

    #[test]
    fn requirements_can_push_to_gles() {
        // 要求 compute：Vulkan 与 GLES 3.1+ 都有，仍选 Vulkan。
        let list = [gles(), vk()];
        let req = Requirements {
            need_compute: true,
            ..Requirements::default()
        };
        assert_eq!(select_from(&list, None, &req).unwrap(), Backend::Vulkan);

        // 只要 GLES 且要求 timestamp：GLES 这份没开 timestamp，报能力不足。
        let req = Requirements {
            need_timestamp: true,
            ..Requirements::default()
        };
        let err = select_from(&[gles()], None, &req).unwrap_err();
        assert!(
            matches!(err, SelectError::MissingCapability { what, .. } if what.contains("timestamp"))
        );
    }

    #[test]
    fn name_round_trip() {
        assert_eq!(Backend::parse("Vulkan"), Some(Backend::Vulkan));
        assert_eq!(Backend::parse("gles"), Some(Backend::Gles));
        assert_eq!(Backend::parse("metal"), None);
        assert_eq!(Backend::Vulkan.to_string(), "vulkan");
    }

    #[test]
    fn empty_list_is_reported_as_no_backend() {
        assert_eq!(
            select_from(&[], None, &Requirements::default()).unwrap_err(),
            SelectError::NoUsableBackend
        );
    }
}