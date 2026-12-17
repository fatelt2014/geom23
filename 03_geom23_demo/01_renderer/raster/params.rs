// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**光栅化渲染器对外暴露的参数索引**——按「大类 × 小类」点名该族那份参数表。
//!
//! 参数和返回：`rows(class, sub)`（该族全部滑条行，含默认值与量程）、`families(class)`（该大类有哪些小类）、
//!   `keys(class, sub)`（键清单）。
//!
//! 一般用法：面板与测试要「这台渲染器能调什么」时只问这里；`plugin.rs` 的 `params()` 仍按当前
//!   大类的活状态取值（值在 `MapPass` / `LightmapPass` 里），本文件回答的是**表结构**。
//!
//! 为什么参数表不搬到一个文件里：光栅化的参数按**族**分家（四个阴影族 + 三个烘格族，各自一套
//!   量程与缓存），搬过来只会变成第二份表。本文件是索引：族表在 `map` / `lightmap`，
//!   这里只把「哪个族暴露哪些行」列成一张可测试的清单。

use geom23_engine::renderer::pass::Param;

use super::lightmap::{JitterParams, LightmapFamily, SingleParams, SmoothParams};
use super::map::{HardParams, MapFamily, PcfParams, PlanarParams, VarianceParams};

/// 该「大类 × 小类」暴露的全部滑条行（顺序 = 面板顺序）；不认识的组合给空表。
///
/// 参数结构体都是 `Copy + Default`，这里按默认值取表——**只取表结构**，不碰任何活状态，
/// 也不分配缓存（阴影贴图 / 光照贴图那些缓冲都在 `MapPass` / `LightmapPass` 里）。
pub fn rows(class: &str, sub: &str) -> Vec<Param> {
    match (class, sub) {
        ("map", "planar") => PlanarParams::default().rows(),
        ("map", "hard") => HardParams::default().rows(),
        ("map", "pcf") => PcfParams::default().rows(),
        ("map", "variance") => VarianceParams::default().rows(),
        ("lightmap", "single") => SingleParams::default().rows(),
        ("lightmap", "jitter") => JitterParams::default().rows(),
        ("lightmap", "smooth") => SmoothParams::default().rows(),
        // 「无阴影」一个参数都没有：没有阴影要调。
        _ => Vec::new(),
    }
}

/// 该大类有哪些小类：`(键, 显示名)`；「无阴影」与不认识的大类给空表。
pub fn families(class: &str) -> Vec<(&'static str, &'static str)> {
    match class {
        "map" => MapFamily::ALL.iter().map(|f| (f.key(), f.label())).collect(),
        "lightmap" => LightmapFamily::ALL
            .iter()
            .map(|f| (f.key(), f.label()))
            .collect(),
        _ => Vec::new(),
    }
}

/// 该「大类 × 小类」的键清单（写回按 key 对齐，顺序 = 面板顺序）。
pub fn keys(class: &str, sub: &str) -> Vec<&'static str> {
    rows(class, sub).into_iter().map(|p| p.key).collect()
}

/// 全部键（三个大类的族表拼起来）：给「有没有重名键」这类全局自检用。
pub fn all_keys() -> Vec<&'static str> {
    let mut out = Vec::new();
    for class in ["map", "lightmap"] {
        for (sub, _) in families(class) {
            out.extend(keys(class, sub));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 族表与「一族一套参数」对齐：四个阴影族 + 三个烘格族，每族至少一行，
    /// 「无阴影」一行都没有。
    #[test]
    fn every_family_has_its_own_rows_and_shadowless_has_none() {
        assert_eq!(families("map").len(), 4);
        assert_eq!(families("lightmap").len(), 3);
        assert!(families("none").is_empty(), "无阴影没有小类");
        for class in ["map", "lightmap"] {
            for (sub, _) in families(class) {
                assert!(!rows(class, sub).is_empty(), "{class}/{sub} 一行参数都没有");
            }
        }
        assert!(rows("none", "").is_empty(), "无阴影没有可调参数");
    }

    /// 每行量程自洽（`min <= 默认 <= max`），且键在整个渲染器内不重名——重名就会「拖这个动那个」。
    #[test]
    fn rows_are_within_range_and_keys_are_unique() {
        for class in ["map", "lightmap"] {
            for (sub, _) in families(class) {
                for p in rows(class, sub) {
                    assert!(p.min <= p.value && p.value <= p.max, "{} 默认值越界", p.key);
                    assert!(p.min < p.max, "{} 量程退化", p.key);
                }
            }
        }
        let all = all_keys();
        let total = all.len();
        let mut uniq = all.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), total, "参数键重名：同一台渲染器内键必须唯一");
    }
}
