// USD 符合性待核：未过契约 §21 三闸
//! 是什么：显示器刷新率查询。
//! 参数和返回：当前显示器刷新率与随窗口移动的更新。
//! 一般用法：判断「60fps 是跑不动还是被垂直同步限住」只信这里。
//! 用在案例：3D 案例 性能面板的刷新率上限

// 类型名照抄 Win32 头文件（`HWND`、`HDC`），连同 clippy 的缩略词规则一起放行——
// 换成 `Hwnd` 反而和所有调用点、所有文档对不上。
#![allow(non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;

type HWND = *mut c_void;
type HDC = *mut c_void;

/// `GetDeviceCaps` 的索引：当前垂直刷新率（Hz）。
const VREFRESH: i32 = 116;

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmGetCompositionTimingInfo(hwnd: HWND, ptiming_info: *mut TimingHead) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hwnd: HWND) -> HDC;
    fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetDeviceCaps(hdc: HDC, index: i32) -> i32;
}

/// `UNSIGNED_RATIO { uiNumerator, uiDenominator }`。
#[repr(C, packed(1))]
#[derive(Clone, Copy, Default)]
struct UnsignedRatio {
    numerator: u32,
    denominator: u32,
}

/// `DWM_TIMING_INFO` 的**前 20 字节**。
///
/// 只声明用到的那三个字段，不把整张结构抄一遍（后面还有三十来个字段，抄错一个
/// 就变成读垃圾）。系统按 `cbSize` 回填，传 20 就只写 20 字节，缓冲不会溢出；
/// 若系统坚持要完整大小、返回失败，走 `GetDeviceCaps` 兜底。
#[repr(C, packed(1))]
#[derive(Clone, Copy, Default)]
struct TimingHead {
    cb_size: u32,
    rate_refresh: UnsignedRatio,
    qpc_refresh_period: u64,
}

/// 主显示器的刷新率（Hz）。量不到返回 `None`。
///
/// 平台开发工程师：没有窗口句柄的场合（纯离屏、离线导出、启动前的日志）用它。
/// 用法：`let hz = platform::win::display::refresh_hz();`
pub fn refresh_hz() -> Option<f32> {
    // SAFETY: 传 NULL 表示「桌面合成器」，是 `DwmGetCompositionTimingInfo` 允许的用法；
    // 结构体由本函数持有，`cb_size` 与声明大小一致。
    unsafe { probe(std::ptr::null_mut()) }
}

/// 指定窗口所在显示器的刷新率（Hz）。量不到返回 `None`。
///
/// 平台开发工程师：窗口句柄类型（`NativeHandle`）还没定形，所以这个入口先留在
/// crate 内，由上层的 `Canvas::refresh_hz()` 转出去——不要为了一个 `*mut c_void`
/// 把裸句柄写进公共 API。
pub(crate) fn refresh_hz_of(hwnd: HWND) -> Option<f32> {
    // SAFETY: 调用方保证 hwnd 在本线程有效（见各调用点的 SAFETY 注释）。
    unsafe { probe(hwnd) }
}

/// # Safety
///
/// `hwnd` 必须为 NULL 或本线程内有效的窗口句柄。
unsafe fn probe(hwnd: HWND) -> Option<f32> {
    if let Some(hz) = unsafe { from_dwm(hwnd) } {
        return Some(hz);
    }
    unsafe { from_device_caps(hwnd) }
}

/// # Safety
///
/// 同 [`probe`]。
unsafe fn from_dwm(hwnd: HWND) -> Option<f32> {
    let mut info = TimingHead {
        cb_size: std::mem::size_of::<TimingHead>() as u32,
        ..TimingHead::default()
    };
    // SAFETY: info 由本函数持有，cbSize 与声明大小一致；失败只返回非 0 HRESULT。
    let hr = unsafe { DwmGetCompositionTimingInfo(hwnd, &mut info) };
    if hr != 0 {
        return None;
    }
    // packed 结构只能按值读字段（取引用会编译失败，这正是想要的保险）。
    let ratio = info.rate_refresh;
    let (num, den) = (ratio.numerator, ratio.denominator);
    if num > 0 && den > 0 {
        let hz = num as f32 / den as f32;
        // 1Hz 以下是明显没填过的零值组合，当取不到处理。
        if hz > 1.0 {
            return Some(hz);
        }
    }
    let period = info.qpc_refresh_period;
    if period == 0 {
        return None;
    }
    // period（QPC 单位）→ Hz：需要频率，取不到频率就交给兜底。
    let freq = qpc_frequency()?;
    let hz = freq as f64 / period as f64;
    (hz > 1.0).then_some(hz as f32)
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceFrequency(freq: *mut i64) -> i32;
}

fn qpc_frequency() -> Option<i64> {
    let mut freq: i64 = 0;
    // SAFETY: 只写 freq，失败返回 0。
    let ok = unsafe { QueryPerformanceFrequency(&mut freq) };
    (ok != 0 && freq > 0).then_some(freq)
}

/// # Safety
///
/// 同 [`probe`]。
unsafe fn from_device_caps(hwnd: HWND) -> Option<f32> {
    // SAFETY: GetDC 与 ReleaseDC 必须成对；hwnd 为 NULL 时取的是屏幕 DC，
    // 此时 ReleaseDC 也必须传 NULL（Win32 的成对规则）。
    unsafe {
        let hdc = GetDC(hwnd);
        if hdc.is_null() {
            return None;
        }
        let hz = GetDeviceCaps(hdc, VREFRESH);
        ReleaseDC(hwnd, hdc);
        from_raw_devcaps(hz)
    }
}

/// `GetDeviceCaps(VREFRESH)` 的原始值 → Hz。`0` / `1` 是「硬件默认」→ `None`。
///
/// 平台开发工程师：这个换算单独拉出来是为了能被单测钉住——一条 `<= 1` 的判断写成
/// `< 1` 不会有任何编译错误，但会让 1Hz 屏（虚拟显示器、录制虚拟屏）显示成
/// 「fps 是刷新率的 60 倍」。
fn from_raw_devcaps(hz: i32) -> Option<f32> {
    (hz > 1).then_some(hz as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_head_matches_win32_layout() {
        // 只读前 20 字节靠的就是这个布局：cbSize @0、rateRefresh @4、qpcRefreshPeriod @12。
        // 打包成 packed(1)，所以没有对齐填充；改动字段顺序会让它变成读垃圾。
        assert_eq!(std::mem::size_of::<TimingHead>(), 20);
        assert_eq!(std::mem::size_of::<UnsignedRatio>(), 8);
    }

    #[test]
    fn hardware_default_is_not_a_refresh_rate() {
        assert_eq!(from_raw_devcaps(0), None);
        assert_eq!(from_raw_devcaps(1), None);
        assert_eq!(from_raw_devcaps(-1), None);
        assert_eq!(from_raw_devcaps(60), Some(60.0));
        assert_eq!(from_raw_devcaps(165), Some(165.0));
    }
}
