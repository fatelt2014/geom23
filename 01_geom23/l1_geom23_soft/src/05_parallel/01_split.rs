//! 分带与并行执行（`软光栅.md` §7「并行」）。
//!
//! 设计要求写的是「rayon 路径追踪」，但零三方底线不许引 `rayon`
//! （`00_doc/需求与目标/02_安全性保障.md`），且能力层彼此零依赖、本库拿不到
//! `geom23_platform` 的统一线程池。所以这里的口径是：
//!
//! - **执行器就是 `std::thread::scope`**（标准库作用域线程，零三方、零 `unsafe`）；
//! - 切分单位是**行带**，每条带独占自己的输出切片，带之间没有共享写区；
//! - 结果的**拼接顺序恒等于带顺序**，与线程数无关——这是「CPU 基线可被快照比对」的前提
//!   （契约 `image_diff` 的家庭口径）。
//!
//! 这条口径是否该改成用平台统一池，已登记 `00_doc/AI协作/01_协作看板.md`。

use core::ops::Range;

use crate::error::SoftError;
use crate::Result;

/// 按 `band_rows` 行一条，切出覆盖 `height` 的行带。
pub fn bands(height: u32, band_rows: u32) -> Result<Vec<Range<u32>>> {
    if height == 0 {
        return Err(SoftError::ZeroExtent);
    }
    if band_rows == 0 {
        return Err(SoftError::BadBandRows);
    }
    let mut out = Vec::with_capacity(height.div_ceil(band_rows) as usize);
    let mut start = 0;
    while start < height {
        let end = (start + band_rows).min(height);
        out.push(start..end);
        start = end;
    }
    Ok(out)
}

/// 逐带映射，按带序拼回一个 `Vec<T>`。
///
/// `threads <= 1` 直接顺序跑（确定性基线）；否则按带序切块、每块一条作用域线程。
/// 无论几线程，返回值顺序都与 `bands` 一致。
pub fn map_bands<T, F>(bands: &[Range<u32>], threads: usize, map: F) -> Result<Vec<T>>
where
    T: Send,
    F: Fn(usize, Range<u32>) -> T + Sync,
{
    if bands.is_empty() {
        return Ok(Vec::new());
    }
    let threads = threads.max(1).min(bands.len());
    if threads <= 1 {
        return Ok(bands
            .iter()
            .enumerate()
            .map(|(index, band)| map(index, band.clone()))
            .collect());
    }

    let chunk = bands.len().div_ceil(threads);
    let parts: Vec<Vec<T>> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut start = 0;
        while start < bands.len() {
            let end = (start + chunk).min(bands.len());
            let slice = &bands[start..end];
            let base = start;
            let map_ref = &map;
            handles.push(scope.spawn(move || {
                slice
                    .iter()
                    .enumerate()
                    .map(|(offset, band)| map_ref(base + offset, band.clone()))
                    .collect::<Vec<T>>()
            }));
            start = end;
        }
        handles
            .into_iter()
            .map(|handle| match handle.join() {
                Ok(part) => part,
                Err(_) => panic!("soft: 分带线程 panic"),
            })
            .collect()
    });
    Ok(parts.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_cover_every_row_once() {
        let ranges = bands(10, 4).unwrap();
        assert_eq!(ranges, vec![0..4, 4..8, 8..10]);
        assert_eq!(bands(3, 16).unwrap(), vec![0..3]);
    }

    #[test]
    fn bad_band_inputs_are_reported() {
        assert_eq!(bands(0, 4).unwrap_err(), SoftError::ZeroExtent);
        assert_eq!(bands(4, 0).unwrap_err(), SoftError::BadBandRows);
    }

    #[test]
    fn single_thread_walks_in_band_order() {
        let ranges = bands(6, 2).unwrap();
        let seen = map_bands(&ranges, 1, |index, band| (index, band.start)).unwrap();
        assert_eq!(seen, vec![(0, 0), (1, 2), (2, 4)]);
    }

    #[test]
    fn parallel_output_keeps_band_order() {
        let ranges = bands(64, 4).unwrap();
        let sequential = map_bands(&ranges, 1, |index, band| (index, band.len())).unwrap();
        let parallel = map_bands(&ranges, 4, |index, band| (index, band.len())).unwrap();
        assert_eq!(sequential, parallel, "线程数不许改变输出顺序");
    }

    #[test]
    fn empty_bands_yield_empty_output() {
        assert!(map_bands::<u32, _>(&[], 4, |_, _| 0).unwrap().is_empty());
    }
}
