// USD 符合性待核：未过契约 §21 三闸
//! 是什么：确定性随机源——xorshift64\*，种子相同则序列相同，够快、够散、无外部依赖。
//! 参数和返回：`Rand::new(seed)` 建源；`next_u64` / `next_u32` 取整数；`unit` / `range` / `sym`
//!   取浮点；`chance` / `pick_index` / `shuffle` 做选择。
//! 一般用法：程序化撒点、抖动、打散顺序一律用它，**不要**在案例里再手写一份 xorshift。
//! 用在案例：`03_geom23_demo/demo_geometry_pipeline`（50 万个立方体的位置 / 姿态 / 色桶）

/// 确定性随机源（xorshift64\*，Marsaglia 的 64 位变体 + 乘性输出扰动）。
///
/// ## 为什么这个模块在 `math` 里，而不在 `core::rand`
///
/// 它产出的东西全是数学量（`[0,1)` 的浮点、区间内的向量、排列），用法与 `Vec3` / `Mat4`
/// 同级；放在 `math` 下，调用方 `use geom23_core::math::Rand` 一句就够，不必记第二个根。
///
/// ## 三条硬口径
///
/// 1. **可复现**：同一个 `seed` 在同一平台上必然给出同一串数。跨平台也一致——
///    这里只用 `u64` 的移位与乘法，没有浮点中间态参与取值。
/// 2. **`seed = 0` 不退化**：xorshift 的状态一旦为 0 就永远吐出 0（乘法也救不回来），
///    所以构造时把 0 换成黄金比例常数，语义是「0 号种子」而不是「坏种子」。
/// 3. **不追求密码学强度**：这是画面用的随机，不是密钥。要不可预测请用 `secure` 模块。
#[derive(Clone, Debug)]
pub struct Rand {
    state: u64,
}

impl Rand {
    /// 黄金比例常数（`2^64 / φ` 取整）：任何非零值都能当状态，0 也映射到它。
    const FALLBACK_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

    /// 用固定种子建源。`0` 与其它种子一样可用（内部换成常数，见类型文档第 2 条）。
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { Self::FALLBACK_SEED } else { seed },
        }
    }

    /// 当前状态：可以存盘续跑，也可以拿它当「这一批随机的指纹」打日志。
    pub fn seed(&self) -> u64 {
        self.state
    }

    /// 下一个 64 位随机数。
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        // 乘性扰动：xorshift 的低位线性相关，乘一个奇数常数把低位搅散。
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// 下一个 32 位随机数（取 64 位结果的高半部分：低位质量差，别直接截断）。
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// `[0, 1)` 的浮点。**取 24 位尾数**：`f32` 的有效位就是 24，多取无益；
    /// 除以 `2^24` 保证右端开区间（除以 `u32::MAX` 会蹦出 1.0，`[0,1)` 的契约就破了）。
    pub fn unit(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32; // 24 位
        bits as f32 / 16_777_216.0 // 2^24
    }

    /// `[lo, hi)` 之间的浮点。`lo > hi` 时按交换后的区间取（区间方向不该让结果变 NaN）。
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        a + (b - a) * self.unit()
    }

    /// `[-half, half)` 之间的浮点：撒点最常用的一档（以原点为中心）。
    pub fn sym(&mut self, half: f32) -> f32 {
        self.range(-half, half)
    }

    /// 以概率 `p` 返回 `true`。`p <= 0` 恒假，`p >= 1` 恒真（不做概率校正，边界就是确定的）。
    pub fn chance(&mut self, p: f32) -> bool {
        if p <= 0.0 {
            return false;
        }
        if p >= 1.0 {
            return true;
        }
        self.unit() < p
    }

    /// `[0, n)` 的下标。`n == 0` 返回 0（调用方自己保证 `n > 0`；这里不 panic 是为了
    /// 让「空表随机取一个」不至于在渲染循环里炸掉进程）。用乘高位法而不是取模：
    /// 取模在 `n` 不是 2 的幂时会把低位偏置带进结果。
    pub fn pick_index(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        ((self.next_u64() as u128 * n as u128) >> 64) as usize
    }

    /// 原地洗牌（Fisher–Yates，从后往前）。结果的每个排列等概率，且**只交换、不复制**。
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        if items.len() < 2 {
            return;
        }
        for i in (1..items.len()).rev() {
            let j = self.pick_index(i + 1);
            items.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同种子同序列：截图对比、几何对账全靠这条。
    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rand::new(0x5EED_2312);
        let mut b = Rand::new(0x5EED_2312);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    /// 不同种子必须分道扬镳（否则「换一批随机」是假的）。
    #[test]
    fn different_seeds_diverge() {
        let mut a = Rand::new(1);
        let mut b = Rand::new(2);
        let diff = (0..64).filter(|_| a.next_u64() != b.next_u64()).count();
        assert!(diff > 60, "两个种子的序列几乎一样：{diff}/64 位不同");
    }

    /// 种子 0 不能用成死循环（状态恒 0 是 xorshift 的经典坑）。
    #[test]
    fn zero_seed_still_produces_noise() {
        let mut r = Rand::new(0);
        let a = r.next_u64();
        let b = r.next_u64();
        assert_ne!(a, 0);
        assert_ne!(a, b);
    }

    /// `unit` 落在 `[0,1)`，且均值贴近 0.5：偏了说明取位或缩放写错。
    #[test]
    fn unit_stays_in_range_and_is_unbiased() {
        let mut r = Rand::new(7);
        let mut sum = 0.0f64;
        let n = 100_000;
        for _ in 0..n {
            let v = r.unit();
            assert!((0.0..1.0).contains(&v), "unit 越界：{v}");
            sum += v as f64;
        }
        let mean = sum / n as f64;
        assert!((mean - 0.5).abs() < 0.01, "均值 {mean} 偏离 0.5");
    }

    /// `range` / `sym` 的端点是硬边界（右端开，所以只验「不超」）。
    #[test]
    fn range_and_sym_respect_bounds() {
        let mut r = Rand::new(11);
        for _ in 0..10_000 {
            let v = r.range(-2.0, 3.0);
            assert!((-2.0..3.0).contains(&v), "range 越界：{v}");
            let s = r.sym(0.25);
            assert!((-0.25..0.25).contains(&s), "sym 越界：{s}");
        }
        // 区间反着写也要能用（不能让结果变 NaN）。
        let v = r.range(5.0, 1.0);
        assert!((1.0..5.0).contains(&v));
    }

    /// `shuffle` 是排列：元素一个不多一个不少，但顺序确实变了。
    #[test]
    fn shuffle_is_a_permutation() {
        let mut r = Rand::new(3);
        let mut v: Vec<u32> = (0..64).collect();
        let before = v.clone();
        r.shuffle(&mut v);
        let mut sorted = v.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, before, "洗牌丢了或多了元素");
        assert_ne!(v, before, "64 个元素洗完还是原序，随机源有问题");
    }

    /// `pick_index` 覆盖 `0..n` 且不越界；`chance` 的边界是确定的。
    #[test]
    fn pick_index_and_chance_edges() {
        let mut r = Rand::new(99);
        let mut seen = [false; 8];
        for _ in 0..1000 {
            let i = r.pick_index(8);
            assert!(i < 8);
            seen[i] = true;
        }
        assert!(seen.iter().all(|&s| s), "8 个下标里有没被抽到过的");
        assert_eq!(r.pick_index(0), 0);
        assert!(!r.chance(0.0));
        assert!(r.chance(1.0));
    }
}
