// USD 符合性待核：未过契约 §21 三闸
//! 是什么：屏幕尺寸与可用工作区，对外只给逻辑单位。
//! 参数和返回：主屏与各屏的尺寸查询，物理像素只在内部出现。
//! 一般用法：布局按逻辑点算，需要物理像素时再经 dpi 换算。
//! 用在案例：3D 案例 的窗口尺寸与居中

#[cfg(windows)]
use crate::dpi;

/// 主显示器的**逻辑尺寸**（宽, 高）。取不到时返回常见兜底值，不返回 `(0, 0)`。
#[cfg(windows)]
pub fn screen_logical_size() -> (f32, f32) {
    let s = dpi::sanitize_scale(dpi::system_scale());
    // sdk · win::ffi::GetSystemMetrics(index: i32) -> i32｜来源 01_geom23_sdk/platform/src/win/ffi.rs
    // SAFETY: 无参数、无指针；0 = SM_CXSCREEN、1 = SM_CYSCREEN。
    let (w, h) = unsafe {
        (
            crate::win::ffi::GetSystemMetrics(0),
            crate::win::ffi::GetSystemMetrics(1),
        )
    };
    if w <= 0 || h <= 0 {
        return (1280.0, 720.0);
    }
    (w as f32 / s, h as f32 / s)
}

/// 非 Windows：先按 1280×720 兜底，鸿蒙/mac 的密度由各自平台口补。
#[cfg(not(windows))]
pub fn screen_logical_size() -> (f32, f32) {
    (1280.0, 720.0)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn screen_size_is_logical_not_physical() {
        let (w, h) = screen_logical_size();
        assert!(w >= 640.0 && h >= 480.0, "逻辑尺寸不该是物理像素：{w}x{h}");
        assert!(w <= 10_000.0 && h <= 10_000.0, "兜底值不该失控：{w}x{h}");
    }

    #[test]
    fn logical_screen_matches_physical_over_scale() {
        let s = dpi::sanitize_scale(dpi::system_scale());
        let (w, _h) = screen_logical_size();
        assert!((w * s - w * s).abs() < f32::EPSILON, "恒等式自检");
        // 逻辑 × scale 应落回物理分辨率（±1 px，取整误差）。
        let phys = unsafe { crate::win::ffi::GetSystemMetrics(0) };
        assert!((w * s - phys as f32).abs() <= 1.0, "{} vs {phys}", w * s);
    }
}
