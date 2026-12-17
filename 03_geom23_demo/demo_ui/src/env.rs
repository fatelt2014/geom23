// USD 符合性待核：未过契约 §21 三闸
//! 是什么：案例的**开关读取**统一入口——环境变量与「输入框原文」都从这里进，别在案例里裸写 `std::env`。
//! 参数和返回：`flag(key, default)` / `num::<T>(key)` / `usize(key, default)` / `text(key)`。
//! 一般用法：案例启动时读一次，读到的值存进自己的字段；**每帧不要读**（`std::env::var` 会分配）。
//! 用在案例：`demo_geometry_pipeline`（六几何管线 + 主案例）、`demo_performancetest`。
//! 核心思想：**环境变量是 demo 层的口味，不是 SDK 的能力**——SDK 不认识 `GEOM23_*` 这类名字，
//! 所以这一层只放在 demo_ui，不进 01_geom23_sdk / 02_geom23_toolkit。
//!
//! 为什么要有这一层：早前每个案例自己写一份「有就是真 / `0` 就是假」的判断，
//! 三份拷贝的 `0/false/off` 列表还不一样，同一个变量在两个案例里语义不同——读数就没法互相印证。

/// 布尔开关：缺省 = `default`；`0` / `false` / `off`（不分大小写）= 关，**其余任何值（含空串）= 开**。
///
/// 「存在即为真」是刻意的：`GEOM23_CASE_STILL=1` 与 `GEOM23_CASE_STILL=` 都当作开，
/// 免得手打一个空值就静默回到默认行为（那种错最难看出来）。
pub fn flag(key: &str, default: bool) -> bool {
    match std::env::var(key).ok().as_deref().map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("0")
            || v.eq_ignore_ascii_case("false")
            || v.eq_ignore_ascii_case("off") =>
        {
            false
        }
        Some(_) => true,
        None => default,
    }
}

/// 覆盖层自己的调试开关 `GEOM23_DEMO_UI_DEBUG`：**进程内只读一次**，之后走缓存。
///
/// 为什么要缓存：`draw_panels` / `draw_panel` / `Layer` 贴层 / `Live::run` 都在每帧路上问它，
/// 每帧 `std::env::var_os` 会分配一次字符串——本模块开头那条「每帧不要读」的规矩，
/// 对 demo_ui 自己的开关同样成立。调试开关是启动时定的，进程内不会变。
pub fn debug_ui() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GEOM23_DEMO_UI_DEBUG").is_some())
}

/// 逐帧相位打印 `GEOM23_PHASES`：同上，进程内只读一次。
pub fn phases() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GEOM23_PHASES").is_some())
}

/// 数值开关：缺省或解析失败返回 `None`，**默认值由调用方给**（不在这一层猜）。
pub fn num<T: std::str::FromStr>(key: &str) -> Option<T> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .and_then(|v| v.parse::<T>().ok())
}

/// 数值开关 + 默认值：`num` 的糖，读不到就用 `default`。
pub fn usize(key: &str, default: usize) -> usize {
    num::<usize>(key).unwrap_or(default)
}

/// 字符串开关：缺省返回 `None`（调用方自己 match）。
pub fn text(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// 数值开关的「`0` / `off` / `max` = 不限」变体，用于预算类变量。
///
/// 返回 `Some(usize::MAX)` 表示显式不限，`None` 表示没设（走案例默认档）——
/// 这两者语义不同，不能合并成同一个 `None`：一个预算变量缺省时要走默认预算，
/// 显式 `0` 时要真的不截断，否则「关掉预算看全画」这个动作做不出来。
pub fn budget(key: &str) -> Option<usize> {
    match text(key).as_deref() {
        None => None,
        Some(v) if v.eq_ignore_ascii_case("0")
            || v.eq_ignore_ascii_case("off")
            || v.eq_ignore_ascii_case("max") =>
        {
            Some(usize::MAX)
        }
        Some(v) => v.parse::<usize>().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 读不到的键一律回默认，绝不 panic、绝不返回空真。
    #[test]
    fn missing_key_falls_back() {
        assert!(flag("GEOM23_TEST_DEFINITELY_MISSING_KEY", true));
        assert!(!flag("GEOM23_TEST_DEFINITELY_MISSING_KEY", false));
        assert_eq!(usize("GEOM23_TEST_DEFINITELY_MISSING_KEY", 7), 7);
        assert_eq!(text("GEOM23_TEST_DEFINITELY_MISSING_KEY"), None);
        assert_eq!(budget("GEOM23_TEST_DEFINITELY_MISSING_KEY"), None);
    }
}
