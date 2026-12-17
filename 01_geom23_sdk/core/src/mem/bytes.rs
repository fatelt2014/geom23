// USD 符合性待核：未过契约 §21 三闸
//! 是什么：字节视图与端序读写，越界返回 None，不 panic。
//! 参数和返回：as_bytes(&T) -> &[u8]；read_u32_le(&[u8], off) -> Option<u32> 等系列。
//! 一般用法：解析 PNG、KTX2、GLB 的文件头时逐字段读，任何越界都走 None。
//! 用在案例：暂无

use crate::error::context::ShortText;
use core::fmt::Write;

/// 从 `buf[offset..]` 读 `u8`。越界返回 `None`。
pub fn read_u8(buf: &[u8], offset: usize) -> Option<u8> {
    buf.get(offset).copied()
}

/// 读小端 `u16`。
pub fn read_u16(buf: &[u8], offset: usize) -> Option<u16> {
    let s = buf.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

/// 读小端 `u32`。
pub fn read_u32(buf: &[u8], offset: usize) -> Option<u32> {
    let s = buf.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// 读小端 `i32`。
pub fn read_i32(buf: &[u8], offset: usize) -> Option<i32> {
    let s = buf.get(offset..offset.checked_add(4)?)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// 读小端 `f32`。
pub fn read_f32(buf: &[u8], offset: usize) -> Option<f32> {
    read_u32(buf, offset).map(f32::from_bits)
}

/// 写 `u8`。越界返回 `false`。
pub fn write_u8(buf: &mut [u8], offset: usize, value: u8) -> bool {
    match buf.get_mut(offset) {
        Some(slot) => {
            *slot = value;
            true
        }
        None => false,
    }
}

/// 写小端 `u16`。
pub fn write_u16(buf: &mut [u8], offset: usize, value: u16) -> bool {
    let bytes = value.to_le_bytes();
    match buf.get_mut(offset..offset.saturating_add(2)) {
        Some(slot) if slot.len() == 2 => {
            slot.copy_from_slice(&bytes);
            true
        }
        _ => false,
    }
}

/// 写小端 `u32`。
pub fn write_u32(buf: &mut [u8], offset: usize, value: u32) -> bool {
    let bytes = value.to_le_bytes();
    match buf.get_mut(offset..offset.saturating_add(4)) {
        Some(slot) if slot.len() == 4 => {
            slot.copy_from_slice(&bytes);
            true
        }
        _ => false,
    }
}

/// 写小端 `i32`。
pub fn write_i32(buf: &mut [u8], offset: usize, value: i32) -> bool {
    write_u32(buf, offset, value as u32)
}

/// 写小端 `f32`。
pub fn write_f32(buf: &mut [u8], offset: usize, value: f32) -> bool {
    write_u32(buf, offset, value.to_bits())
}

/// 追加式的字节缓冲。
#[derive(Clone, Debug, Default)]
pub struct ByteWriter {
    buf: Vec<u8>,
}

impl ByteWriter {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    /// 取走内容，但保留容量。
    pub fn take(&mut self) -> Vec<u8> {
        core::mem::take(&mut self.buf)
    }

    pub fn push_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn push_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn push_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn push_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn push_f32(&mut self, v: f32) {
        self.push_u32(v.to_bits());
    }

    pub fn push_bytes(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// 追加 `n` 个 0。用于顶点数据的 padding 字段。
    pub fn push_zeros(&mut self, n: usize) {
        self.buf.resize(self.buf.len() + n, 0);
    }

    /// 补 0 到 `align` 的整数倍（`align` 必须是 2 的幂）。
    pub fn align_to(&mut self, align: usize) {
        let pad = super::align::padding_for(self.buf.len(), align);
        if pad > 0 {
            self.push_zeros(pad);
        }
    }

    /// 用当前长度回填一个 `u32`（写文件时先占位的场景）。
    pub fn patch_u32(&mut self, offset: usize, v: u32) -> bool {
        write_u32(&mut self.buf, offset, v)
    }
}

/// 字节数的可读写法单位表（1024 进制，非 SI 的 1000）。
pub const SIZE_UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

/// 把字节数写成人看的短串：`0` → `"0 B"`、`1536` → `"1.50 KB"`、`8589934592` → `"8.00 GB"`。
///
/// 小数位按值的量级收：**值 < 10 保留 2 位、< 100 保留 1 位、否则取整**。
/// 这样同一列竖排的数字宽度不会跳来跳去（面板与日志都要对齐）。
///
/// 为什么返回 `ShortText` 而不是 `String`：这是**每帧可能调用几十次**的显示路径
/// （每个读数一个标签），固定 96 字节内联缓冲既不分配、又能直接塞进 UI 的文本缓冲。
/// 一处刻意的取舍：单位用 1024 进制（`KB` 而不是 `kB`），与任务管理器、资源管理器一致，
/// 和 `34` 参数体系 的「存储单位 = 显示单位」不冲突——这里只做显示格式化，不改存储值。
pub fn format_size(bytes: u64) -> ShortText {
    let mut out = FixedBuf::<48>::new();

    if bytes < 1024 {
        // 整数不补小数位：`0 B` 比 `0.00 B` 好读，也不会被误认成精度更高的测量值。
        let _ = write!(out, "{} {}", bytes, SIZE_UNITS[0]);
        return ShortText::new(out.as_str());
    }

    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < SIZE_UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }

    let decimals = if value < 10.0 {
        2
    } else if value < 100.0 {
        1
    } else {
        0
    };

    // 写失败只可能是缓冲不够（48 字节绝无可能），退回空串而不是 panic。
    if write!(out, "{value:.decimals$} {}", SIZE_UNITS[unit]).is_err() {
        return ShortText::empty();
    }
    ShortText::new(out.as_str())
}

/// 定长 UTF-8 缓冲，只为「把格式化结果写进 `ShortText` 而不分配」存在。
struct FixedBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> FixedBuf<N> {
    fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl<const N: usize> core::fmt::Write for FixedBuf<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.len + s.len();
        if end > N {
            return Err(core::fmt::Error);
        }
        self.buf[self.len..end].copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_write_round_trip() {
        let mut buf = [0u8; 16];
        assert!(write_u16(&mut buf, 0, 0xBEEF));
        assert!(write_u32(&mut buf, 2, 0xDEAD_BEEF));
        assert!(write_f32(&mut buf, 6, 3.5));
        assert!(write_u8(&mut buf, 10, 7));

        assert_eq!(read_u16(&buf, 0), Some(0xBEEF));
        assert_eq!(read_u32(&buf, 2), Some(0xDEAD_BEEF));
        assert_eq!(read_f32(&buf, 6), Some(3.5));
        assert_eq!(read_u8(&buf, 10), Some(7));
        assert_eq!(read_i32(&buf, 2), Some(0xDEAD_BEEFu32 as i32));
    }

    #[test]
    fn endianness_is_little() {
        let mut buf = [0u8; 4];
        assert!(write_u32(&mut buf, 0, 0x0102_0304));
        assert_eq!(buf, [0x04, 0x03, 0x02, 0x01]);
    }

    #[test]
    fn out_of_bounds_is_recoverable() {
        let buf = [0u8; 3];
        assert_eq!(read_u32(&buf, 0), None);
        assert_eq!(read_u16(&buf, 2), None);
        assert_eq!(read_u32(&buf, usize::MAX), None);

        let mut buf = [0u8; 2];
        assert!(!write_u32(&mut buf, 0, 1));
        assert!(!write_u32(&mut buf, usize::MAX, 1));
    }

    #[test]
    fn writer_appends_in_order() {
        let mut w = ByteWriter::with_capacity(32);
        w.push_u8(1);
        w.push_u16(0x0203);
        w.push_f32(1.0);
        assert_eq!(w.len(), 1 + 2 + 4);
        assert_eq!(&w.as_slice()[0..3], &[1, 0x03, 0x02]);
        assert_eq!(read_f32(w.as_slice(), 3), Some(1.0));

        w.clear();
        assert!(w.is_empty());
        assert_eq!(w.len(), 0);
    }

    #[test]
    fn align_to_pads_to_boundary() {
        let mut w = ByteWriter::new();
        w.push_u8(0xAA);
        w.align_to(4);
        assert_eq!(w.len(), 4);
        assert_eq!(w.as_slice(), &[0xAA, 0, 0, 0]);

        // 已经对齐时不加字节。
        w.align_to(4);
        assert_eq!(w.len(), 4);
    }

    #[test]
    fn patch_backfills_header() {
        let mut w = ByteWriter::new();
        w.push_u32(0); // 占位
        w.push_bytes(b"body");
        assert!(w.patch_u32(0, 4));
        assert_eq!(read_u32(w.as_slice(), 0), Some(4));
        assert_eq!(&w.as_slice()[4..], b"body");
    }

    #[test]
    fn format_size_small_values_have_no_decimals() {
        assert_eq!(format_size(0).as_str(), "0 B");
        assert_eq!(format_size(1).as_str(), "1 B");
        assert_eq!(format_size(1023).as_str(), "1023 B");
    }

    #[test]
    fn format_size_uses_binary_units() {
        assert_eq!(format_size(1024).as_str(), "1.00 KB");
        assert_eq!(format_size(1536).as_str(), "1.50 KB");
        assert_eq!(format_size(1024 * 1024).as_str(), "1.00 MB");
        assert_eq!(format_size(8 * 1024 * 1024 * 1024).as_str(), "8.00 GB");
        assert_eq!(format_size(2 * 1024_u64.pow(4)).as_str(), "2.00 TB");
    }

    #[test]
    fn format_size_drops_decimals_as_value_grows() {
        // 值 < 10 两位、< 100 一位、否则取整——竖排时的宽度不会跳。
        assert_eq!(
            format_size((9.5 * 1024.0 * 1024.0) as u64).as_str(),
            "9.50 MB"
        );
        assert_eq!(format_size((42.5 * 1024.0) as u64).as_str(), "42.5 KB");
        assert_eq!(format_size((512.0 * 1024.0) as u64).as_str(), "512 KB");
    }

    #[test]
    fn format_size_saturates_at_last_unit() {
        // 超过 PB 也不会越界取单位。
        let huge = u64::MAX;
        let s = format_size(huge);
        assert!(s.as_str().ends_with(" PB"), "got {}", s.as_str());
        assert!(!s.is_truncated());
    }
}