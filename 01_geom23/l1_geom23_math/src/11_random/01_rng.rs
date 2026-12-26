//! 随机数（大模块 11 的第一块）：PCG32 生成器 + 常用分布 + 洗牌。
//!
//! 只服务笔刷抖动、粒子初值、噪声种子、采样抗锯齿这类"可复现的伪随机"，
//! 不做密码学强度。不引入 `rand` 等随机数库，因此自己实现 PCG（O'Neill 2014）。

/// PCG32 伪随机数生成器（XSH-RR 输出）。
#[derive(Clone, Debug)]
pub struct Pcg32 {
    state: u64,
    increment: u64,
    /// Box-Muller 第二份样本，避免每次正态采样都浪费一个随机数。
    spare_normal: Option<f64>,
}

/// 通用随机入口名：与 [`Pcg32`] 是同一个类型（`Rng::new(seed)` 即 `Pcg32::new(seed)`）。
///
/// 上层（如 `geom23_image` 的噪声）按这个名字等过；同种子同序列，跨库复现同一段噪声。
pub type Rng = Pcg32;

/// 默认增量（任意奇数即可，取值来自 PCG 参考实现）。
const DEFAULT_INCREMENT: u64 = 1_442_695_040_888_963_407;

impl Pcg32 {
    /// 用种子构造（同种子必得同序列）。
    pub fn new(seed: u64) -> Self {
        let mut rng = Self {
            state: 0,
            increment: DEFAULT_INCREMENT,
            spare_normal: None,
        };
        rng.state = rng.state.wrapping_add(seed);
        rng.next_u32();
        rng
    }

    /// 指定状态与流，便于跨进程复现同一段序列。
    pub fn from_state(seed: u64, stream: u64) -> Self {
        let mut rng = Self {
            state: 0,
            increment: (stream << 1) | 1,
            spare_normal: None,
        };
        rng.state = rng.state.wrapping_add(seed);
        rng.next_u32();
        rng
    }

    /// 内推进一步。
    fn advance(&mut self) {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(self.increment);
    }

    /// 下一个 32 位随机数。
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.advance();
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// 下一个 64 位随机数（两次 32 位拼接）。
    pub fn next_u64(&mut self) -> u64 {
        let high = u64::from(self.next_u32());
        let low = u64::from(self.next_u32());
        (high << 32) | low
    }

    /// `[0, 1)` 均匀浮点。
    pub fn next_f64(&mut self) -> f64 {
        // 高位取 27 位 + 低位取 26 位 = 53 位有效位，与 f64 尾数等宽。
        let high = u64::from(self.next_u32() >> 5);
        let low = u64::from(self.next_u32() >> 6);
        ((high << 26) | low) as f64 / (1u64 << 53) as f64
    }

    /// `[0, 1)` 均匀浮点（f32 口径：取高 24 位有效位，正好填满 f32 尾数）。
    ///
    /// 噪声抖动、采样抗锯齿这类按 f32 存储的像素热路径直接用它，不必先转 f64 再窄化。
    pub fn next_f32(&mut self) -> f32 {
        let bits = self.next_u32() >> 8;
        bits as f32 / (1u32 << 24) as f32
    }

    /// 均匀分布 `[low, high)`。
    pub fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next_f64()
    }

    /// 整数均匀分布 `[low, high)`；区间为空返回 `low`。
    ///
    /// 用 64 位随机源 + 拒绝采样：跨度超过 `2³²` 时也能取到整个区间（不再只用 `next_u32`），
    /// 同时消除取模偏差；用 i128 算跨度，`low = i64::MIN, high = i64::MAX` 不溢出。
    pub fn randint(&mut self, low: i64, high: i64) -> i64 {
        if high <= low {
            return low;
        }
        let span = (high as i128 - low as i128) as u64;
        // (2^64 mod span)：把 [0, 2^64) 中前面这段会被多算一次的余量拒掉。
        let threshold = (u64::MAX % span + 1) % span;
        loop {
            let sample = self.next_u64();
            if sample >= threshold {
                let offset = sample % span;
                return (low as i128 + offset as i128) as i64;
            }
        }
    }

    /// 标准正态（Box-Muller），带一份缓存。
    pub fn next_normal(&mut self) -> f64 {
        if let Some(spare) = self.spare_normal.take() {
            return spare;
        }
        let u1 = self.next_f64().max(f64::MIN_POSITIVE);
        let u2 = self.next_f64();
        let radius = (-2.0 * u1.ln()).sqrt();
        let angle = std::f64::consts::TAU * u2;
        self.spare_normal = Some(radius * angle.sin());
        radius * angle.cos()
    }

    /// 标准正态（Box-Muller），f32 口径（结果由 f64 样本窄化，仍带缓存）。
    pub fn next_normal_f32(&mut self) -> f32 {
        self.next_normal() as f32
    }

    /// 正态分布 `N(mu, sigma)`。
    pub fn normal(&mut self, mu: f64, sigma: f64) -> f64 {
        mu + sigma * self.next_normal()
    }

    /// 指数分布（均值 `mean`）。
    pub fn exponential(&mut self, mean: f64) -> f64 {
        -mean * (1.0 - self.next_f64()).ln()
    }

    /// 原地洗牌（Fisher-Yates）。
    pub fn shuffle<T>(&mut self, data: &mut [T]) {
        if data.len() < 2 {
            return;
        }
        for i in (1..data.len()).rev() {
            let j = self.randint(0, (i + 1) as i64) as usize;
            data.swap(i, j);
        }
    }

    /// 从 `len` 个候选里等概率取一个下标；`len == 0` 返回 `None`。
    pub fn choice(&mut self, len: usize) -> Option<usize> {
        if len == 0 {
            None
        } else {
            Some(self.randint(0, len as i64) as usize)
        }
    }

    /// 批量填均匀值。
    pub fn fill_uniform(&mut self, out: &mut [f64], low: f64, high: f64) {
        for slot in out.iter_mut() {
            *slot = self.uniform(low, high);
        }
    }
}

/// 低差异 Halton 序列第 `index` 项（van der Corput 按 `base` 展开到 `0..1`）。
///
/// 全仓唯一实现：TAA 亚像素抖动（base 2 / 3）与路径追踪采样流都用这里。
/// `base` 小于 2 时按 2 处理；`index = 0` 返回 `0.0`。
#[must_use]
pub fn halton(mut index: u64, base: u32) -> f64 {
    let base = u64::from(base.max(2));
    let mut result = 0.0_f64;
    let mut fraction = 1.0_f64 / base as f64;
    while index > 0 {
        result += (index % base) as f64 * fraction;
        index /= base;
        fraction /= base as f64;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halton_follows_van_der_corput() {
        assert_eq!(halton(0, 2), 0.0);
        // base 2：1/2, 1/4, 3/4, 1/8
        assert!((halton(1, 2) - 0.5).abs() < 1e-12);
        assert!((halton(2, 2) - 0.25).abs() < 1e-12);
        assert!((halton(3, 2) - 0.75).abs() < 1e-12);
        assert!((halton(4, 2) - 0.125).abs() < 1e-12);
        // base 3：1/3, 2/3, 1/9
        assert!((halton(1, 3) - 1.0 / 3.0).abs() < 1e-12);
        assert!((halton(2, 3) - 2.0 / 3.0).abs() < 1e-12);
        assert!((halton(3, 3) - 1.0 / 9.0).abs() < 1e-12);
        // 合法 base 小于 2 按 2 处理
        assert!((halton(1, 1) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Pcg32::new(42);
        let mut b = Pcg32::new(42);
        for _ in 0..8 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
        let mut c = Pcg32::new(43);
        assert_ne!(Pcg32::new(42).next_u32(), c.next_u32());
    }

    #[test]
    fn floats_and_normals_are_in_range() {
        let mut rng = Pcg32::new(7);
        let mut sum = 0.0;
        let samples = 4096;
        for _ in 0..samples {
            let v = rng.next_f64();
            assert!((0.0..1.0).contains(&v));
            sum += v;
        }
        let mean = sum / samples as f64;
        assert!((mean - 0.5).abs() < 0.02, "mean = {mean}");

        let mut total = 0.0;
        for _ in 0..samples {
            total += rng.next_normal();
        }
        let normal_mean = total / samples as f64;
        assert!(normal_mean.abs() < 0.06, "normal mean = {normal_mean}");
    }

    #[test]
    fn f32_draws_cover_the_unit_interval() {
        let mut rng = Rng::new(99);
        let mut seen_low = false;
        let mut seen_high = false;
        for _ in 0..4096 {
            let v = rng.next_f32();
            assert!((0.0..1.0).contains(&v), "{v}");
            seen_low |= v < 0.25;
            seen_high |= v > 0.75;
        }
        assert!(seen_low && seen_high);
        // f64 正态样本的缓存对 f32 入口同样生效：两次调用不是同一个数。
        let a = rng.next_normal_f32();
        let b = rng.next_normal_f32();
        assert!(a.is_finite() && b.is_finite() && a != b);
        // `Rng` 是 `Pcg32` 的别名：同一类型，同一序列。
        let mut alias = Rng::new(7);
        let mut explicit = Pcg32::new(7);
        assert_eq!(alias.next_u32(), explicit.next_u32());
    }

    #[test]
    fn shuffles_and_choices() {
        let mut rng = Pcg32::new(1);
        let mut data: Vec<u32> = (0..32).collect();
        rng.shuffle(&mut data);
        data.sort_unstable();
        assert_eq!(data, (0..32).collect::<Vec<_>>());
        assert_eq!(rng.choice(0), None);
        let picked = rng.choice(10).unwrap();
        assert!(picked < 10);

        // 大跨度整型：不再被 next_u32 截断在 2³² 以内，且极值边界不溢出。
        let mut big = Pcg32::new(2026);
        let mut seen_above_u32 = false;
        for _ in 0..256 {
            let value = big.randint(0, 1i64 << 40);
            assert!((0..(1i64 << 40)).contains(&value));
            seen_above_u32 |= value >= 1i64 << 32;
        }
        assert!(seen_above_u32, "跨度 2^40 应能采到 2^32 以上的值");
        for _ in 0..64 {
            let value = big.randint(i64::MIN, i64::MAX);
            assert!(value < i64::MAX, "{value}");
        }
    }
}
