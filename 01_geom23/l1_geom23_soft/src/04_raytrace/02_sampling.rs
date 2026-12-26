//! 采样序列：确定性 2D 低差异序列（`软光栅.md` §6「路径追踪」）。
//!
//! 零三方底线不许引 `rand`（`00_doc/需求与目标/02_安全性保障.md`），所以自己实现一个
//! **可复现**的序列：Halton(base 2, 3) + Cranley–Patterson 旋转（旋转量由种子派生）。
//!
//! 口径：
//! - 样本下标从 0 起，同 `(seed, start)` 必得同一串点；
//! - 每个点严格落在 `[0, 1)`，不做抖动分布之外的任何随机化；
//! - 逐像素发送时按 `像素下标 × 每像素样本数 + 样本号` 取起点，保证任意线程切片都一致。

/// 采样流。
#[derive(Clone, Debug)]
pub struct SampleStream {
    index: u64,
    offset_x: f64,
    offset_y: f64,
}

impl SampleStream {
    /// 以 `seed` 为旋转量、从 `start` 号样本开始。
    #[must_use]
    pub fn new(seed: u64, start: u64) -> Self {
        let bits = splitmix64(seed);
        Self {
            index: start,
            offset_x: (bits & 0xffff) as f64 / 65536.0,
            offset_y: ((bits >> 16) & 0xffff) as f64 / 65536.0,
        }
    }

    /// 当前样本下标。
    #[must_use]
    pub const fn index(&self) -> u64 {
        self.index
    }

    /// 取下一个 2D 样本，落域 `[0, 1)`。
    pub fn next_2d(&mut self) -> [f64; 2] {
        // 从 1 起算，避开 Halton 的 0 号点（恒为原点）。
        let n = self.index + 1;
        let x = wrap(geom23_math::rng::halton(n, 2), self.offset_x);
        let y = wrap(geom23_math::rng::halton(n, 3), self.offset_y);
        self.index += 1;
        [x, y]
    }
}

/// 折回 `[0, 1)`，避免 `1.0 - epsilon + offset` 之后越界。
fn wrap(value: f64, offset: f64) -> f64 {
    let shifted = value + offset;
    if shifted >= 1.0 {
        shifted - 1.0
    } else {
        shifted
    }
}

/// SplitMix64：只为把种子摊开，不追求密码学强度。
fn splitmix64(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = SampleStream::new(7, 0);
        let mut b = SampleStream::new(7, 0);
        for _ in 0..8 {
            assert_eq!(a.next_2d(), b.next_2d());
        }
        assert_eq!(a.index(), 8);
    }

    #[test]
    fn different_seed_shifts_the_pattern() {
        let mut a = SampleStream::new(1, 0);
        let mut b = SampleStream::new(2, 0);
        let differs = (0..8).any(|_| a.next_2d() != b.next_2d());
        assert!(differs, "换种子必须换图样");
    }

    #[test]
    fn every_sample_lies_in_the_unit_square() {
        let mut stream = SampleStream::new(0, 0);
        for _ in 0..1024 {
            let [x, y] = stream.next_2d();
            assert!((0.0..1.0).contains(&x), "x 越界：{x}");
            assert!((0.0..1.0).contains(&y), "y 越界：{y}");
        }
    }

    #[test]
    fn start_index_is_reproducible_midway() {
        let mut stream = SampleStream::new(9, 0);
        for _ in 0..5 {
            stream.next_2d();
        }
        let mut resumed = SampleStream::new(9, 5);
        assert_eq!(stream.next_2d(), resumed.next_2d(), "按样本号可断点续采");
    }

    #[test]
    fn points_do_not_collapse_onto_one_spot() {
        let mut stream = SampleStream::new(3, 0);
        let first = stream.next_2d();
        let second = stream.next_2d();
        assert_ne!(first, second);
        let distinct = (0..100)
            .map(|_| {
                let point = stream.next_2d();
                (point[0].to_bits(), point[1].to_bits())
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert!(distinct.len() > 90, "低差异序列不该大面积重复");
    }
}
