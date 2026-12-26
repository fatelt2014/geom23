// 代码风格鸿蒙化
// USD 未涉及：只把读数排版成文字，不碰场景数据。
//! 性能面板的读数排版：毫秒、字节、FPS、千分位整数。
//!
//! 迁自 V2 `02_engine/perf/common/src/format.rs`（逐条同口径，函数名鸿蒙化为 `snake_case`）：
//! - [`ms`]：`<1` ms 印两位小数，其余印 `xx.x` / `xxx.x`（不印 `12.34` 这种假精度）；
//! - [`bytes`]：按 B / KB / MB / GB 自动换算，一位小数；
//! - [`fps`]：一位小数（`"60.0"`），取不到印 `"--"`；
//! - [`thousands`]：千分位逗号（`"1,234,567"`）。

/// 毫秒读数：`0.42` / `12.3` / `123.4`（最小单位 0.1 ms，越小越显两位小数）。
#[must_use]
pub fn ms(value_ms: f32) -> String {
    if !value_ms.is_finite() || value_ms < 0.0 {
        return "--".to_string();
    }
    if value_ms < 1.0 {
        format!("{value_ms:.2}")
    } else {
        format!("{value_ms:.1}")
    }
}

/// 字节读数：自动升 KB / MB / GB（1024 进制，一位小数）。
#[must_use]
pub fn bytes(value_bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = value_bytes as f64;
    if value < KB {
        format!("{value_bytes} B")
    } else if value < MB {
        format!("{:.1} KB", value / KB)
    } else if value < GB {
        format!("{:.1} MB", value / MB)
    } else {
        format!("{:.1} GB", value / GB)
    }
}

/// FPS 读数：一位小数；`None` 印 `"--"`。
#[must_use]
pub fn fps(value: Option<f32>) -> String {
    match value {
        Some(v) if v.is_finite() && v >= 0.0 => format!("{v:.1}"),
        _ => "--".to_string(),
    }
}

/// 千分位整数：`1234567` → `"1,234,567"`。
#[must_use]
pub fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let first = digits.len() % 3;
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (index + 3 - first) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ms_keeps_honest_precision() {
        assert_eq!(ms(0.42), "0.42");
        assert_eq!(ms(12.3), "12.3");
        assert_eq!(ms(123.44), "123.4");
        assert_eq!(ms(f32::NAN), "--");
        assert_eq!(ms(-1.0), "--");
    }

    #[test]
    fn bytes_scale_with_units() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(2048), "2.0 KB");
        assert_eq!(bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn fps_and_thousands() {
        assert_eq!(fps(Some(59.96)), "60.0");
        assert_eq!(fps(None), "--");
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1234), "1,234");
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
