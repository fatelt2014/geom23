//! 后端协商（`渲染器内核.md` §3「后端协商」，契约 `render::BackendSelector`）。
//!
//! 一条口径：**能力不足只能沿 `BACKEND_FALLBACK` 向后降级，渲染器不许被隐式换掉。**
//! `select(RendererKind::PathTrace)` 返回的 `BackendChoice.renderer` 恒为 `PathTrace`，
//! 拿不到光追就报错，不悄悄改走光栅（契约 `BackendSelector::select` 的原文要求）。
//!
//! # 「平台有没有这条通路」与「这个渲染器能不能跑」分开问
//!
//! - [`Selector::platform_has`]：该后端在平台上是否存在（能力快照给的布尔/版本位）。
//! - [`Selector::supports`]：在上者成立的前提下，本渲染器所需的额外能力是否具备
//!   （光追要 `raytrace_compute`，CPU 基线自己就会，不需要）。
//!
//! `degraded_from` 只记「平台有这条通路但跑不了这个渲染器」的首个后端，
//! 平台根本没有的通路不算降级（否则 macOS 上每一帧都在「从 Vulkan 降级」，没有信息量）。
//!
//! # 已知缺口（已登记 `00_doc/AI协作/01_协作看板.md`）
//!
//! `SurfaceCaps` 只有 `vulkan_ohos` 一个 Vulkan 位，非鸿蒙平台的 Vulkan 通路无法从能力快照
//! 判定；本模块暂按「`vulkan_ohos` = Vulkan 可用」落地。同理 `raytrace_compute` 是**全家族一个位**，
//! 表达不了「Vulkan 有 compute、Metal 没有」，故本模块按「这一位为假则三条 GPU 通路都跑不了光追」
//! 处理，两者都要靠契约补位才能做到真正的按后端分档。

use geom23_contracts::error::{ContractError, Result};
use geom23_contracts::render::{
    BackendChoice, BackendKind, BackendSelector, RendererKind, BACKEND_FALLBACK,
};
use geom23_contracts::surface::SurfaceCaps;

/// 后端协商器（无状态）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Selector;

impl Selector {
    /// 新建协商器。
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// 该后端在平台上是否存在通路（与渲染器无关）。
    ///
    /// - Vulkan：取 `SurfaceCaps::vulkan_ohos`（缺口：没有通用 Vulkan 位）。
    /// - Metal：取 `SurfaceCaps::metal`。
    /// - GLES：`gles_version >= 20`（即 GLES 2.0 起）。
    /// - CPU：恒有。
    #[must_use]
    pub fn platform_has(kind: BackendKind, caps: &SurfaceCaps) -> bool {
        match kind {
            BackendKind::Vulkan => caps.vulkan_ohos,
            BackendKind::Metal => caps.metal,
            BackendKind::Gles => caps.gles_version >= 20,
            BackendKind::Cpu => true,
        }
    }

    /// 该后端本渲染器所需的额外能力是否具备。
    ///
    /// 光栅化不需要 compute；路径追踪在 GPU 后端上要求 `raytrace_compute`，
    /// CPU 基线（`geom23_soft`）自己就能跑路径追踪，故恒成立。
    #[must_use]
    pub fn capability_ready(kind: BackendKind, renderer: RendererKind, caps: &SurfaceCaps) -> bool {
        match renderer {
            RendererKind::Raster => true,
            RendererKind::PathTrace => kind == BackendKind::Cpu || caps.raytrace_compute,
        }
    }
}

impl BackendSelector for Selector {
    fn select(&self, caps: &SurfaceCaps, renderer: RendererKind) -> Result<BackendChoice> {
        let mut degraded_from = None;
        for kind in BACKEND_FALLBACK {
            if !Self::platform_has(kind, caps) {
                // 平台没有的通路直接跳过，不记作降级。
                continue;
            }
            if !Self::capability_ready(kind, renderer, caps) {
                degraded_from.get_or_insert(kind);
                continue;
            }
            return Ok(BackendChoice {
                kind,
                renderer,
                degraded_from,
            });
        }
        Err(ContractError::Unsupported(
            "render: 四档后端都跑不了该渲染器（光追需 raytrace_compute 或 CPU 基线）",
        ))
    }

    fn supports(&self, kind: BackendKind, renderer: RendererKind, caps: &SurfaceCaps) -> bool {
        Self::platform_has(kind, caps) && Self::capability_ready(kind, renderer, caps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(vulkan: bool, metal: bool, gles: u16, raytrace: bool) -> SurfaceCaps {
        SurfaceCaps {
            vulkan_ohos: vulkan,
            gles_version: gles,
            metal,
            max_texture_dim: 8192,
            raytrace_compute: raytrace,
        }
    }

    #[test]
    fn full_ohos_caps_take_vulkan_without_downgrade() {
        let selector = Selector::new();
        let caps = caps(true, false, 32, true);
        for renderer in [RendererKind::Raster, RendererKind::PathTrace] {
            let choice = selector.select(&caps, renderer).unwrap();
            assert_eq!(choice.kind, BackendKind::Vulkan);
            assert_eq!(choice.renderer, renderer, "渲染器不许被隐式换掉");
            assert_eq!(choice.degraded_from, None);
        }
    }

    #[test]
    fn path_trace_without_compute_downgrades_but_keeps_the_renderer() {
        let selector = Selector::new();
        // 能力快照里 raytrace_compute 是全家族一个位，表达不了「Vulkan 有、Metal 没有」：
        // 这一位为假时三条 GPU 通路都跑不了光追，只能落到 CPU 基线。
        let caps = caps(true, true, 32, false);
        let choice = selector.select(&caps, RendererKind::PathTrace).unwrap();
        assert_eq!(choice.kind, BackendKind::Cpu);
        assert_eq!(
            choice.renderer,
            RendererKind::PathTrace,
            "渲染器不许被隐式换掉"
        );
        assert_eq!(
            choice.degraded_from,
            Some(BackendKind::Vulkan),
            "只记首个「有通路但能力不足」的后端"
        );

        // 同一份能力快照下，光栅化在 Vulkan 上照跑，不算降级。
        let raster = selector.select(&caps, RendererKind::Raster).unwrap();
        assert_eq!(raster.kind, BackendKind::Vulkan);
        assert_eq!(raster.degraded_from, None);
    }

    #[test]
    fn no_platform_channel_is_not_a_downgrade() {
        let selector = Selector::new();
        let caps = caps(false, false, 30, false);
        let choice = selector.select(&caps, RendererKind::Raster).unwrap();
        assert_eq!(choice.kind, BackendKind::Gles);
        assert_eq!(
            choice.degraded_from, None,
            "平台没有 Vulkan 位时不该报「从 Vulkan 降级」"
        );
    }

    #[test]
    fn empty_caps_fall_back_to_cpu_for_both_renderers() {
        let selector = Selector::new();
        let caps = SurfaceCaps::default();
        assert_eq!(
            selector.select(&caps, RendererKind::Raster).unwrap().kind,
            BackendKind::Cpu
        );
        let traced = selector.select(&caps, RendererKind::PathTrace).unwrap();
        assert_eq!(traced.kind, BackendKind::Cpu, "CPU 基线恒可跑光追");
        assert_eq!(traced.degraded_from, None);
    }

    #[test]
    fn supports_matches_select() {
        let selector = Selector::new();
        let caps = caps(true, true, 31, false);
        assert!(selector.supports(BackendKind::Vulkan, RendererKind::Raster, &caps));
        assert!(!selector.supports(BackendKind::Vulkan, RendererKind::PathTrace, &caps));
        assert!(selector.supports(BackendKind::Cpu, RendererKind::PathTrace, &caps));
    }
}
