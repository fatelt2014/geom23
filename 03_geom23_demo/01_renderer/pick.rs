// USD 符合性待核：未过契约 §21 三闸
//! 是什么：这台货架上**案例可选哪几台渲染器**的清单（今天三台：内置视口 / 光栅化 / 光线追踪）。
//! 参数和返回：`Choice::{Viewport,Raster,Raytrace}`、`ALL`、`id()`、`label()`、`profile()`、`of_id()`、`next()`。
//! 一般用法：案例只做两件事——「拿到这档去调对应的渲染器」与「环境变量开局选哪一档」；
//!   清单、名字、读数卡抬头、轮转顺序全在这里，案例不许自建 `enum Renderer`；
//!   数字键 `1`–`6` 的映射与切换状态在 [`crate::shortcut`]（快捷键归货架，不再散在各案例里）。
//! 用在案例：`demo_mini`（`GEOM23_MIN_RENDERER`）、`02_post`（`GEOM23_AA_RENDERER`）、`library`。
//! 核心思想：**渲染器是货架的语义**——有哪些台、叫什么、怎么轮转、读数卡抬头都由货架定义；
//!   环境变量名是案例的口味，留在案例里（键位表也归货架：见 `crate::shortcut`）。

use crate::viewport::Mode;

/// 案例可选的渲染器（与 `00_doc/00_必读/08_API清单.md` 的 id 对齐）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Choice {
    /// 内置视口渲染器：三种显示模式（光照 / 纹理 / 线框）× 三条执行链（CPU / Vulkan / GLES）。
    ///
    /// 它画的是完整场景（承接面 + 网格体 + 把手层），是 3D 视口那台货架件；
    /// 不是「光栅化渲染器」——后者是 [`Choice::Raster`]，画的是承接面 + 阴影覆盖层。
    #[default]
    Viewport,
    /// 光栅化渲染器：阴影三档（阴影贴图 / 光照贴图 / 无阴影，见 [`crate::raster`]）。
    ///
    /// **不是**「内置视口的三条执行链」——CPU/Vulkan/GLES 是 `viewport::Kind`，归
    /// `BuiltinViewport`（那是 3D 视口那台货架件的档位），和这台渲染器是两件事：
    /// 这台画的是承接面 + 阴影覆盖层，它的三个档是"阴影怎么算"。
    Raster,
    /// 光线追踪渲染器：CPU 渐进追图（`raytrace_v2`）。
    Raytrace,
}

impl Choice {
    /// 全部可选项，按 `next()` 的轮转顺序。
    pub const ALL: [Choice; 3] = [Choice::Viewport, Choice::Raster, Choice::Raytrace];

    /// 清单里的 id（环境变量、日志、目录同源）。
    pub fn id(self) -> &'static str {
        match self {
            Choice::Viewport => "viewport",
            Choice::Raster => "raster",
            Choice::Raytrace => "raytrace",
        }
    }

    /// 面板/读数里的短名：**全中文**（id 给环境变量与日志，人看的这一栏不掺英文）。
    ///
    /// 读数卡「当前渲染器」那一栏要的是规范全名，走 [`Choice::profile`]；这里只给提示行与日志。
    pub fn label(self) -> &'static str {
        match self {
            Choice::Viewport => "内置视口",
            Choice::Raster => "光栅化",
            Choice::Raytrace => "光线追踪",
        }
    }

    /// 读数卡抬头那行渲染器名（`demo_ui::perf` 的规范叫法，别处不拼字符串）：
    /// 内置视口 → `内置视口-<模式名>`；光栅化 → [`RASTER`](geom23_demo_ui::perf::RASTER)；
    /// 光线追踪 → [`RAYTRACE`](geom23_demo_ui::perf::RAYTRACE)。
    ///
    /// `mode` 只对内置视口有意义（它决定抬头写「光照模式 / 纹理模式 / 线框模式」），另两台忽略。
    /// 卡抬头只准是这三种规范叫法之一，所以换渲染器必须**换卡**（`Card` 没有改名接口，名字在建卡时定死）。
    pub fn profile(self, mode: Mode) -> String {
        match self {
            Choice::Viewport => geom23_demo_ui::perf::viewport(mode.label()),
            Choice::Raster => geom23_demo_ui::perf::RASTER.to_owned(),
            Choice::Raytrace => geom23_demo_ui::perf::RAYTRACE.to_owned(),
        }
    }

    /// 按 id 找一台（大小写与空白都不敏感；`vp` / `rt` 是别名）。
    pub fn of_id(id: &str) -> Option<Self> {
        let s = id.trim();
        Self::ALL
            .into_iter()
            .find(|c| c.id().eq_ignore_ascii_case(s))
            .or_else(|| {
                if s.eq_ignore_ascii_case("vp") {
                    Some(Choice::Viewport)
                } else if s.eq_ignore_ascii_case("rt") {
                    Some(Choice::Raytrace)
                } else {
                    None
                }
            })
    }

    /// 轮转到下一台：内置视口 → 光栅化 → 光线追踪 → 内置视口。
    pub fn next(self) -> Self {
        match self {
            Choice::Viewport => Choice::Raster,
            Choice::Raster => Choice::Raytrace,
            Choice::Raytrace => Choice::Viewport,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_choices_round_trip_and_ids_are_stable() {
        assert_eq!(Choice::ALL.len(), 3);
        assert_eq!(Choice::Viewport.next(), Choice::Raster);
        assert_eq!(Choice::Raster.next(), Choice::Raytrace);
        assert_eq!(Choice::Raytrace.next(), Choice::Viewport);
        for c in Choice::ALL {
            assert_eq!(Choice::of_id(c.id()), Some(c));
            assert!(!c.label().is_empty());
        }
        assert_eq!(Choice::of_id("vp"), Some(Choice::Viewport));
        assert_eq!(Choice::of_id("rt"), Some(Choice::Raytrace));
        assert_eq!(Choice::of_id(" RAYTRACE "), Some(Choice::Raytrace));
        assert_eq!(Choice::of_id("vulkan"), None);
    }

    /// 读数卡抬头：三台各给规范名，内置视口跟着显示模式换。
    #[test]
    fn profile_names_are_canonical() {
        assert_eq!(
            Choice::Viewport.profile(Mode::Lit),
            geom23_demo_ui::perf::viewport("光照模式")
        );
        assert_eq!(
            Choice::Viewport.profile(Mode::Wire),
            geom23_demo_ui::perf::viewport("线框模式")
        );
        assert_eq!(Choice::Raster.profile(Mode::Lit), geom23_demo_ui::perf::RASTER);
        assert_eq!(
            Choice::Raytrace.profile(Mode::Lit),
            geom23_demo_ui::perf::RAYTRACE
        );
    }
}
