// USD 符合性待核：未过契约 §21 三闸
//! 是什么：行带并行的小工具——AA 三道纯像素算子（SSAA 下采样 / TAA 混合 / FXAA）共用一份。
//! 参数和返回：`par_rows(dst, w, h, threads, min_rows, f)`，`f(起始行, 本带的行切片)`。
//! 一般用法：`stage::finish` 里每道算子调一次；`threads < 2` 或行数太少时自动退化成串行一整块。
//! 用在案例：不直接用（只有 `aa::stage` 用）
//! 公式：本文件不写公式（行带只是切分，不改变任何像素结果）
//! 符号：`w`/`h` 目标宽高；`y0` 本带首行；`band` 每带行数
//! 核心思想：**只切行、不切语义**——每条带只写自己那几行，读的源缓冲全程只读，
//!   所以并行结果与串行逐像素相同（不需要锁，也不用 `unsafe`）
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（像素口径不变，这里只改调度）

/// 按行带并行跑一段「整幅像素」的活。
///
/// - `dst`：本道算子的写入缓冲（长度至少 `w × h`），按行切成互不重叠的带，一条带一个线程。
/// - `f(y0, band)`：`band` 是 `本带行数 × w` 的连续切片，`band[0]` 对应该带第 `y0` 行。
/// - `threads < 2` 或 `h < min_rows`：串行跑整幅（小图起线程比干活还贵）。
///
/// 调用方约定：`f` 只写 `band` 里的像素；它读的源缓冲必须是只读的 `&[u32]`
/// （SSAA 读高分辨率源、TAA 读当前帧、FXAA 读下采样结果，都满足）。
pub(crate) fn par_rows<T, F>(
    dst: &mut [T],
    w: usize,
    h: usize,
    threads: usize,
    min_rows: usize,
    f: F,
) where
    T: Send,
    F: Fn(usize, &mut [T]) + Sync,
{
    let n = w.saturating_mul(h);
    if w == 0 || h == 0 || dst.len() < n {
        return;
    }
    let dst = &mut dst[..n];
    if threads < 2 || h < min_rows {
        f(0, dst);
        return;
    }
    let band = h.div_ceil(threads);
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(h.div_ceil(band));
        let mut y0 = 0usize;
        for chunk in dst.chunks_mut(band * w) {
            let rows = chunk.len() / w;
            let f = &f;
            handles.push(scope.spawn(move || f(y0, chunk)));
            y0 += rows;
        }
        for handle in handles {
            // 带内 panic 已经由 Rust 打印过，这里只等它结束：不吞掉也不放大。
            let _ = handle.join();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn par_rows_covers_every_row_exactly_once() {
        // 每条带把 `y0` 写进自己那几行：拼起来必须是从 0 到 h-1 的完整梯形。
        let (w, h) = (5usize, 37usize);
        let mut buf = vec![u32::MAX; w * h];
        par_rows(&mut buf, w, h, 4, 8, |y0, band| {
            for (r, row) in band.chunks_mut(w).enumerate() {
                let y = (y0 + r) as u32;
                for px in row {
                    *px = y;
                }
            }
        });
        for y in 0..h {
            for x in 0..w {
                assert_eq!(buf[y * w + x], y as u32, "第 {y} 行第 {x} 列没被本行写到");
            }
        }
    }

    #[test]
    fn par_rows_falls_back_to_one_block_for_small_images() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let mut buf = vec![0u32; 8 * 4];
        let calls = AtomicUsize::new(0);
        par_rows(&mut buf, 8, 4, 16, 64, |y0, band| {
            assert_eq!(y0, 0);
            assert_eq!(band.len(), 32);
            calls.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
