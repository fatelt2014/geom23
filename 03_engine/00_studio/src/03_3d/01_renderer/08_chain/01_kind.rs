// 代码风格鸿蒙化
// USD 未涉及：执行链枚举与文案常量，不读写 USD。
//! 执行链档位（`Chain`）：CPU / Vulkan / GLES 三档 + 全部中文文案与解析集中在这里。
//!
//! 键位对照（与 V2 `geom23_runtime::keymap` 一致）：`1` CPU · `2` Vulkan · `3` GLES。
//! 环境变量：`GEOM23_CHAIN=cpu|vulkan|gles`（也收 `1|2|3`）。

use crate::renderer::Choice;

/// 执行链档位：同一台渲染器跑在哪条链上（V2 `BackendId` 的三档口径）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Chain {
    /// CPU 确定性基线（`geom23_soft`；显式选 `1` / `.chain(Chain::Cpu)`）。
    Cpu,
    /// Vulkan 执行链（**三维案例默认档**；`geom23_gpu` 原生 Vulkan 场景管线，失败回落 CPU 并如实标注）。
    #[default]
    Vulkan,
    /// GLES 执行链（`geom23_gpu` 原生 GLES ES 3.0 场景管线，失败回落 CPU 并如实标注）。
    Gles,
}

impl Chain {
    /// 三档声明顺序（面板轮转 / 单测遍历）：CPU → Vulkan → GLES。
    pub const ALL: [Chain; 3] = [Chain::Cpu, Chain::Vulkan, Chain::Gles];

    /// 链名（终端 / 面板 / 日志共用，全大写缩写）。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Vulkan => "Vulkan",
            Self::Gles => "GLES",
        }
    }

    /// 清单 id（环境变量 / 日志同源）。
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Vulkan => "vulkan",
            Self::Gles => "gles",
        }
    }

    /// 本档是否是原生 GPU 执行链（Vulkan / GLES）。
    #[must_use]
    pub const fn is_gpu(self) -> bool {
        !matches!(self, Self::Cpu)
    }

    /// 这条链有没有原生执行体（CPU = `geom23_soft`；Vulkan / GLES = `geom23_gpu`）。
    #[must_use]
    pub const fn has_native_backend(self) -> bool {
        true
    }

    /// 链上后端说明（面板 / 日志静态文案；运行期实际后端见 `RenderStats::backend`）。
    #[must_use]
    pub const fn backend_note(self) -> &'static str {
        match self {
            Self::Cpu => "geom23_soft CPU 基线（原生）",
            Self::Vulkan => "geom23_gpu Vulkan 原生（SPIR-V 场景管线）",
            Self::Gles => "geom23_gpu GLES 原生（ES 3.0 场景管线）",
        }
    }

    /// 完整「执行链」文案（面板「执行链」行 / 启动日志）：链名 + 渲染器 + 后端说明。
    #[must_use]
    pub fn line(self, choice: Choice) -> String {
        format!(
            "{} ｜ {} ｜ {}",
            self.name(),
            choice.reasoner_line(),
            self.backend_note()
        )
    }

    /// 从字符串解析执行链：`cpu/1`、`vulkan/vk/2`、`gles/gl/3`（大小写与空白不敏感）。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "cpu" | "1" => Some(Self::Cpu),
            "vulkan" | "vk" | "2" => Some(Self::Vulkan),
            "gles" | "gl" | "gles3" | "3" => Some(Self::Gles),
            _ => None,
        }
    }

    /// 按 `1/2/3` 键切链（虚拟键码）；不是这三颗键返回 `None`。
    #[must_use]
    pub const fn from_vk(vk: u32) -> Option<Self> {
        match vk {
            0x31 => Some(Self::Cpu),
            0x32 => Some(Self::Vulkan),
            0x33 => Some(Self::Gles),
            _ => None,
        }
    }
}

/// 步骤名前缀表：把渲染器原步骤名映射成带链前缀的静态名（`None` = 不在表里，保持原名）。
#[must_use]
pub fn prefixed_name(chain: Chain, name: &'static str) -> Option<&'static str> {
    match chain {
        Chain::Cpu => Some(name),
        Chain::Vulkan => match name {
            "光追 02 累积" => Some("Vulkan 光追 02 累积"),
            "光追 03 解析" => Some("Vulkan 光追 03 解析"),
            "光追 04 降噪" => Some("Vulkan 光追 04 降噪"),
            "光栅 02 天空清屏" => Some("Vulkan 光栅 02 天空清屏"),
            "光栅 04 光栅化" => Some("Vulkan 光栅 04 光栅化"),
            "光栅 05 落图" => Some("Vulkan 光栅 05 落图"),
            "视口 02 清屏" => Some("Vulkan 视口 02 清屏"),
            "视口 04 光栅化" => Some("Vulkan 视口 04 光栅化"),
            "视口 05 落图" => Some("Vulkan 视口 05 落图"),
            _ => None,
        },
        Chain::Gles => match name {
            "光追 02 累积" => Some("GLES 光追 02 累积"),
            "光追 03 解析" => Some("GLES 光追 03 解析"),
            "光追 04 降噪" => Some("GLES 光追 04 降噪"),
            "光栅 02 天空清屏" => Some("GLES 光栅 02 天空清屏"),
            "光栅 04 光栅化" => Some("GLES 光栅 04 光栅化"),
            "光栅 05 落图" => Some("GLES 光栅 05 落图"),
            "视口 02 清屏" => Some("GLES 视口 02 清屏"),
            "视口 04 光栅化" => Some("GLES 视口 04 光栅化"),
            "视口 05 落图" => Some("GLES 视口 05 落图"),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chains_parse_round_trip_ids_and_aliases() {
        for chain in Chain::ALL {
            assert_eq!(Chain::parse(chain.id()), Some(chain));
            assert_eq!(Chain::parse(chain.name()), Some(chain));
        }
        assert_eq!(Chain::parse(" vk "), Some(Chain::Vulkan));
        assert_eq!(Chain::parse("2"), Some(Chain::Vulkan));
        assert_eq!(Chain::parse("gl"), Some(Chain::Gles));
        assert_eq!(Chain::parse("3"), Some(Chain::Gles));
        assert_eq!(Chain::parse("metal"), None);
    }

    #[test]
    fn all_three_chains_have_native_backends() {
        assert!(Chain::Cpu.has_native_backend());
        assert!(Chain::Vulkan.has_native_backend());
        assert!(Chain::Gles.has_native_backend());
        assert!(Chain::Cpu.backend_note().contains("geom23_soft"));
        assert!(Chain::Vulkan.backend_note().contains("geom23_gpu Vulkan"));
        assert!(Chain::Gles.backend_note().contains("geom23_gpu GLES"));
    }

    #[test]
    fn vk_digits_map_to_three_chains() {
        assert_eq!(Chain::from_vk(0x31), Some(Chain::Cpu));
        assert_eq!(Chain::from_vk(0x32), Some(Chain::Vulkan));
        assert_eq!(Chain::from_vk(0x33), Some(Chain::Gles));
        assert_eq!(Chain::from_vk(0x34), None);
    }

    #[test]
    fn step_names_are_prefixed_per_chain() {
        assert_eq!(
            prefixed_name(Chain::Vulkan, "光追 02 累积"),
            Some("Vulkan 光追 02 累积")
        );
        assert_eq!(
            prefixed_name(Chain::Gles, "视口 05 落图"),
            Some("GLES 视口 05 落图")
        );
        assert_eq!(
            prefixed_name(Chain::Cpu, "视口 05 落图"),
            Some("视口 05 落图")
        );
        assert_eq!(prefixed_name(Chain::Vulkan, "未知步骤"), None);
    }
}
