// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**内置视口渲染器**的显示模式——光照 / 纹理 / 线框三条，语义完全归本渲染器自己。
//! 参数和返回：`Mode::{Lit, Tex, Wire}`；`ALL`（声明顺序）、`id()`（稳定短名）、`label()`（面板字）、
//!   `next()`（`W` 键轮转）、`of_key(id)`（环境变量解析）。
//! 一般用法：`mode = mode.next()`；画的时候按 `match mode` 选一条 SDK 光栅原语。
//! 用在案例：`geom23-demo-min`（`W` 键与 `GEOM23_MIN_MODE=lit|tex|wire`）。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §二 条 4——**显示模式不属于 SDK**，
//!   它是「同一个渲染器怎么着色」，由实现方声明、轮转、分派。SDK 只给原语：
//!   `draw_mesh_lit`（环境光 + 灯）、`draw_mesh_unlit`（只铺基色）、`draw_mesh_wire`（只描边）；
//!   带基色贴图时另有 `draw_mesh_surface_textured` / `draw_mesh_unlit_textured`（2026-12-15 21:05 接入）。
//!
//! 三条模式**都不算阴影**：阴影是 `raster` 的「阴影贴图 / 光照贴图」大类，不是视口的活。

/// 视口显示模式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 光照模式（`lit`）：环境光 + 灯的逐像素求和，**不读阴影**。
    Lit,
    /// 纹理模式（`tex`）：采样材质基色贴图 × 基色因子（无贴图时只铺基色），不吃灯、不吃环境光，**也不读阴影**。
    // 2026-12-15 21:05 更新：贴图模式真正采样基色贴图（`draw_mesh_unlit_textured`）。
    Tex,
    /// 线框模式（`wire`）：只画边，深度测试照旧。
    Wire,
}

impl Mode {
    /// 声明顺序：与面板、环境变量、轮转同一份（改这里就是改全部）。
    pub const ALL: [Mode; 3] = [Mode::Lit, Mode::Tex, Mode::Wire];

    /// 稳定短名（进读数、日志、`GEOM23_MIN_MODE`）。
    pub const fn id(self) -> &'static str {
        match self {
            Mode::Lit => "lit",
            Mode::Tex => "tex",
            Mode::Wire => "wire",
        }
    }

    /// 面板上的字。
    pub const fn label(self) -> &'static str {
        match self {
            Mode::Lit => "光照模式",
            Mode::Tex => "纹理模式",
            Mode::Wire => "线框模式",
        }
    }

    /// `W` 键的轮转顺序：光照 → 纹理 → 线框 → 光照。
    /// 从「有灯的」走到「没灯的」再到「只有边的」，一路是**减法**，看起来最顺。
    pub const fn next(self) -> Self {
        match self {
            Mode::Lit => Mode::Tex,
            Mode::Tex => Mode::Wire,
            Mode::Wire => Mode::Lit,
        }
    }

    /// 短名 → 模式（环境变量解析用；不认识就 `None`，调用方自己决定默认值）。
    pub fn of_id(id: &str) -> Option<Self> {
        Mode::ALL
            .into_iter()
            .find(|m| m.id().eq_ignore_ascii_case(id.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_labels_are_stable() {
        let ids: Vec<&str> = Mode::ALL.iter().map(|m| m.id()).collect();
        assert_eq!(ids, vec!["lit", "tex", "wire"]);
        assert_eq!(Mode::Lit.label(), "光照模式");
        assert_eq!(Mode::Tex.label(), "纹理模式");
        assert_eq!(Mode::Wire.label(), "线框模式");
    }

    #[test]
    fn cycle_returns_to_start_and_covers_every_mode() {
        let mut seen = Vec::new();
        let mut m = Mode::Lit;
        for _ in 0..Mode::ALL.len() {
            seen.push(m.id());
            m = m.next();
        }
        assert_eq!(m, Mode::Lit, "轮转必须回到起点");
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec!["lit", "tex", "wire"], "三条都要走到");
    }

    #[test]
    fn id_parsing_is_case_insensitive_and_rejects_junk() {
        assert_eq!(Mode::of_id(" WIRE "), Some(Mode::Wire));
        assert_eq!(Mode::of_id("Tex"), Some(Mode::Tex));
        assert_eq!(Mode::of_id("matcap"), None);
    }
}
