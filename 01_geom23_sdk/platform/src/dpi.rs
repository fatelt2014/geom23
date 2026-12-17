// USD 符合性待核：未过契约 §21 三闸
//! 是什么：DPI 与逻辑点、物理像素的换算。
//! 参数和返回：sanitize_dpi(u32)、scale_from_dpi(dpi)、dpi_from_scale(scale)、physical_to_logical、logical_to_physical。
//! 一般用法：案例里一律用 pt，交给这里换算；不要在案例里乘缩放系数。
//! 用在案例：所有案例（pt 到像素的换算）

use crate::window::Extent2D;

/// 100% 缩放对应的 DPI。Windows 与多数系统沿用这个基准。
pub const BASE_DPI: u32 = 96;

/// 1 英寸 = 72 排版点（`pt`）。只用于字号，不要拿它去换算坐标。
// 平台开发工程师：三层口径别混——物理 px（SDK 内部语义）→ 逻辑 px（用户给的窗口尺寸、
// UI 布局）→ pt（字号）。混用的表现是高分屏上「文字偏大、边框偏细」。
pub const POINTS_PER_INCH: f32 = 72.0;

/// 缩放下限。低于它基本只出现在系统错误值上。
pub const MIN_SCALE: f32 = 0.5;

/// 缩放上限。Windows 的最大缩放档位是 500%，留一点余量。
pub const MAX_SCALE: f32 = 8.0;

/// 把任意缩放值收进有效区间。`0`、负数、`NaN`、`inf` 一律退化成 1.0。
pub fn sanitize_scale(scale: f32) -> f32 {
    if !scale.is_finite() || scale <= 0.0 {
        return 1.0;
    }
    scale.clamp(MIN_SCALE, MAX_SCALE)
}

/// 把系统给的 DPI 收进有效范围。
///
/// `GetDpiForWindow` 在窗口销毁后返回 `0`，某些虚拟显示器会给 1 之类的荒唐值；
/// 直接拿去做除法会得到「无穷大字号」。
// 平台开发工程师：新后端（mac / ohos / 第三家）拿到显示密度后**先 sanitize 再往下传**，
// 别指望上层写 `.max(96)` ——那是把平台兜底责任推给业务，阈值还会各写一份。
// 用法：let dpi = dpi::sanitize_dpi(raw_dpi_from_system);  之后可以放心做除法。
pub fn sanitize_dpi(dpi: u32) -> u32 {
    if dpi == 0 {
        return BASE_DPI;
    }
    dpi.clamp(dpi_from_scale(MIN_SCALE), dpi_from_scale(MAX_SCALE))
}

/// 物理像素 → 排版点（字号单位）。`96dpi` 下 `16px = 12pt`。
// 平台开发工程师：凡是要把「按像素算出来的字号」交给收 `size_pt` 的接口（如
// `Frame::text`），都调它，不要再手写 `px * 72.0 / dpi`。反向（给定 pt 反算占多高，
// 做行高/垂直居中）用 `points_to_pixels`。
// 用法：let size_pt = dpi::pixels_to_points(font_px, frame.dpi());
pub fn pixels_to_points(pixels: f32, dpi: u32) -> f32 {
    pixels * POINTS_PER_INCH / sanitize_dpi(dpi) as f32
}

/// 排版点 → 物理像素。与 [`pixels_to_points`] 互为逆运算。
// 平台开发工程师：不要拿 pt 直接当像素做布局——非 100% 缩放下两者差三分之一以上。
pub fn points_to_pixels(points: f32, dpi: u32) -> f32 {
    points * sanitize_dpi(dpi) as f32 / POINTS_PER_INCH
}

/// DPI → 缩放因子。`0` 与异常值按 1.0 处理。
pub fn scale_from_dpi(dpi: u32) -> f32 {
    if dpi == 0 {
        return 1.0;
    }
    sanitize_scale(dpi as f32 / BASE_DPI as f32)
}

/// 缩放因子 → DPI。
pub fn dpi_from_scale(scale: f32) -> u32 {
    (sanitize_scale(scale) * BASE_DPI as f32).round() as u32
}

/// 物理像素 → 逻辑像素。
pub fn physical_to_logical(physical: f32, scale: f32) -> f32 {
    physical / sanitize_scale(scale)
}

/// 逻辑像素 → 物理像素。
pub fn logical_to_physical(logical: f32, scale: f32) -> f32 {
    logical * sanitize_scale(scale)
}

/// 尺寸换算：物理 → 逻辑（四舍五入）。
pub fn physical_to_logical_extent(extent: Extent2D, scale: f32) -> Extent2D {
    let s = sanitize_scale(scale);
    Extent2D::new(
        (extent.width as f32 / s).round() as u32,
        (extent.height as f32 / s).round() as u32,
    )
}

/// 尺寸换算：逻辑 → 物理（四舍五入）。
///
/// 调用方若要求「客户区不小于某个逻辑尺寸」，换算后自己再取一次 `max`，
/// 本函数不做这个业务判断。
pub fn logical_to_physical_extent(extent: Extent2D, scale: f32) -> Extent2D {
    let s = sanitize_scale(scale);
    Extent2D::new(
        (extent.width as f32 * s).round() as u32,
        (extent.height as f32 * s).round() as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_windows_scale_steps() {
        assert_eq!(scale_from_dpi(96), 1.0);
        assert_eq!(scale_from_dpi(120), 1.25);
        assert_eq!(scale_from_dpi(144), 1.5);
        assert_eq!(scale_from_dpi(192), 2.0);
    }

    #[test]
    fn invalid_dpi_falls_back_to_one() {
        assert_eq!(scale_from_dpi(0), 1.0);
        assert_eq!(sanitize_scale(0.0), 1.0);
        assert_eq!(sanitize_scale(-2.0), 1.0);
        assert_eq!(sanitize_scale(f32::NAN), 1.0);
        assert_eq!(sanitize_scale(f32::INFINITY), 1.0);
        assert_eq!(sanitize_scale(100.0), MAX_SCALE);
    }

    #[test]
    fn point_roundtrip_keeps_the_value() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let physical = logical_to_physical(37.0, scale);
            let back = physical_to_logical(physical, scale);
            assert!((back - 37.0).abs() < 1e-4, "scale = {scale}");
        }
    }

    #[test]
    fn extent_conversion_rounds_instead_of_truncating() {
        // 截断会得到 1350/841，窗口每换一次屏就矮 1px。
        let logical = Extent2D::new(900, 561);
        let physical = logical_to_physical_extent(logical, 1.5);
        assert_eq!(physical, Extent2D::new(1350, 842));

        // 反向四舍五入回到原尺寸。
        assert_eq!(physical_to_logical_extent(physical, 1.5), logical);
    }

    #[test]
    fn dpi_and_scale_are_inverse_on_integer_steps() {
        for dpi in [96u32, 120, 144, 168, 192, 240] {
            assert_eq!(dpi_from_scale(scale_from_dpi(dpi)), dpi);
        }
    }

    #[test]
    fn points_and_pixels_convert_through_inches() {
        // 96dpi：16px 高 = 12pt。
        assert!((pixels_to_points(16.0, 96) - 12.0).abs() < 1e-5);
        assert!((points_to_pixels(12.0, 96) - 16.0).abs() < 1e-5);
        // 144dpi：同一条 12pt 字号落在 24px 上——这才是「字号跟着缩放走」。
        assert!((points_to_pixels(12.0, 144) - 24.0).abs() < 1e-5);
    }

    #[test]
    fn points_roundtrip_across_common_dpis() {
        for dpi in [96u32, 120, 144, 192, 240] {
            let pt = pixels_to_points(23.5, dpi);
            assert!(
                (points_to_pixels(pt, dpi) - 23.5).abs() < 1e-4,
                "dpi = {dpi}"
            );
        }
    }

    #[test]
    fn zero_and_absurd_dpi_are_sanitized() {
        // 窗口销毁后 GetDpiForWindow 返回 0：按 96 处理，不能除零。
        assert_eq!(sanitize_dpi(0), BASE_DPI);
        assert!((pixels_to_points(16.0, 0) - 12.0).abs() < 1e-5);
        assert_eq!(sanitize_dpi(1), dpi_from_scale(MIN_SCALE));
        assert_eq!(sanitize_dpi(5000), dpi_from_scale(MAX_SCALE));
    }
}

/// 进程/系统级缩放比：**建窗之前的近似值**，不是唯一真相。
///
/// 多显示器、跨屏拖动、建窗瞬间都可能与窗口自己的 DPI 不一致（实测：进程已 PMv2，
/// 这里仍返回 96 → `scale` 1.0，而窗口的 `GetDpiForWindow` 是 192）。
/// 要精确值一律用 [`crate::win::gdi::Canvas::scale`]（`GetDpiForWindow`）。
/// 换算口径与 [`scale_from_dpi`] 一致（96 → 1.0、0 兜底成 96、夹在 0.5..=8.0）。
#[cfg(windows)]
pub fn system_scale() -> f32 {
    // 建窗**之前**也会问 DPI，所以先把 per-monitor v2 感知设上；否则这里只会拿到 96。
    crate::win::window::ensure_dpi_aware();
    // SAFETY: 无参数、无指针；返回 0 表示取不到，由 `sanitize_dpi` 兜底成 96。
    scale_from_dpi(unsafe { crate::win::ffi::GetDpiForSystem() })
}

/// 非 Windows 目标先按 1.0：鸿蒙/mac 的真实密度走各自的平台口（见本模块「约定」）。
#[cfg(not(windows))]
pub fn system_scale() -> f32 {
    1.0
}

/// 对外长度单位 → 内部基准：**恒等**，只给调用方一个显式声明单位的地方。
///
/// 仓库口径里的 `pt` 是**界面逻辑点**（= Windows effective pixel = 鸿蒙 vp = 本函数输入），
/// 物理 px = pt × 系统 scale。它**不是**排版点（1/72 英寸，×1.333 那套只出现在字号的底层，
/// 由 `engine` 内部折，不进任何对外 API）；早先按 1/72 英寸写过 `from_pt`/`from_vp`，
/// 会让 `1280` 在 200% 屏上变成 3413 px，已删。
pub const fn logical(v: f32) -> f32 {
    v
}

#[cfg(test)]
mod rect_scale_tests {
    use super::*;

    /// `Frame::rect(0, 0, 12, 9)` 的内部换算：192 dpi（scale 2.0）下落成 24×18 像素，
    /// 96 dpi（scale 1.0）下仍是 12×9。
    #[test]
    fn twelve_by_nine_pt_becomes_24_by_18_px_at_200_percent() {
        assert_eq!(logical_to_physical(12.0, 2.0), 24.0);
        assert_eq!(logical_to_physical(9.0, 2.0), 18.0);
        assert_eq!(logical_to_physical(12.0, 1.0), 12.0);
        assert_eq!(logical_to_physical(9.0, 1.0), 9.0);
    }

    /// 尺寸版本（`logical_to_physical_extent`）与逐分量换算必须同值，否则描边差一像素。
    #[test]
    fn extent_and_per_component_agree() {
        let e = Extent2D::new(12, 9);
        let px = logical_to_physical_extent(e, 2.0);
        assert_eq!(px.width, 24);
        assert_eq!(px.height, 18);
    }
}
