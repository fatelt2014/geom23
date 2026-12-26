//! 程序化噪声（大模块 11 的第二块）：值噪声、分形叠加、蓝噪声式的确定性抖动。
//!
//! 用整数哈希而不是查表，保证同样的坐标在任何平台、任何后端都得到同一结果——
//! 这是"同一场景在 CPU 与 GPU 上噪点一致"的前提（见 `00_doc/00_契约.md` §2.1）。

/// 整数哈希 → `[0, 1)`，位运算版（无三角函数，跨平台逐位一致）。
pub fn hash01(seed: u64, x: i64, y: i64, z: i64) -> f64 {
    let mut h = seed
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// 五次平滑插值 `6t⁵ - 15t⁴ + 10t³`。
fn smooth(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + t * (b - a)
}

/// 二维值噪声，返回 `[0, 1)`。
pub fn value_noise_2d(seed: u64, x: f64, y: f64) -> f64 {
    let xi = x.floor();
    let yi = y.floor();
    let tx = smooth(x - xi);
    let ty = smooth(y - yi);
    let (x0, y0) = (xi as i64, yi as i64);
    let c00 = hash01(seed, x0, y0, 0);
    let c10 = hash01(seed, x0 + 1, y0, 0);
    let c01 = hash01(seed, x0, y0 + 1, 0);
    let c11 = hash01(seed, x0 + 1, y0 + 1, 0);
    lerp(lerp(c00, c10, tx), lerp(c01, c11, tx), ty)
}

/// 三维值噪声，返回 `[0, 1)`。
pub fn value_noise_3d(seed: u64, x: f64, y: f64, z: f64) -> f64 {
    let xi = x.floor();
    let yi = y.floor();
    let zi = z.floor();
    let (tx, ty, tz) = (smooth(x - xi), smooth(y - yi), smooth(z - zi));
    let (x0, y0, z0) = (xi as i64, yi as i64, zi as i64);
    let mut acc = 0.0;
    for dz in 0..2 {
        for dy in 0..2 {
            for dx in 0..2 {
                let corner = hash01(seed, x0 + dx, y0 + dy, z0 + dz);
                let w = if dx == 0 { 1.0 - tx } else { tx }
                    * if dy == 0 { 1.0 - ty } else { ty }
                    * if dz == 0 { 1.0 - tz } else { tz };
                acc += corner * w;
            }
        }
    }
    acc
}

/// 分形叠加（fBm）2D：`octaves` 层，每层频率 ×`lacunarity`、幅度 ×`gain`。
pub fn fbm_2d(seed: u64, x: f64, y: f64, octaves: u32, lacunarity: f64, gain: f64) -> f64 {
    let mut amplitude = 1.0;
    let mut frequency = 1.0;
    let mut total = 0.0;
    let mut norm = 0.0;
    for octave in 0..octaves {
        let layer_seed = seed.wrapping_add(u64::from(octave).wrapping_mul(0x9E37_79B9));
        total += amplitude * value_noise_2d(layer_seed, x * frequency, y * frequency);
        norm += amplitude;
        amplitude *= gain;
        frequency *= lacunarity;
    }
    if norm == 0.0 {
        0.0
    } else {
        total / norm
    }
}

/// 分形叠加 3D。
pub fn fbm_3d(seed: u64, x: f64, y: f64, z: f64, octaves: u32, lacunarity: f64, gain: f64) -> f64 {
    let mut amplitude = 1.0;
    let mut frequency = 1.0;
    let mut total = 0.0;
    let mut norm = 0.0;
    for octave in 0..octaves {
        let layer_seed = seed.wrapping_add(u64::from(octave).wrapping_mul(0x9E37_79B9));
        total +=
            amplitude * value_noise_3d(layer_seed, x * frequency, y * frequency, z * frequency);
        norm += amplitude;
        amplitude *= gain;
        frequency *= lacunarity;
    }
    if norm == 0.0 {
        0.0
    } else {
        total / norm
    }
}

/// 抖动：把 `value` 按像素坐标打散到 `±amount`，用于消除条带。
pub fn dither(seed: u64, x: i64, y: i64, value: f64, amount: f64) -> f64 {
    value + (hash01(seed, x, y, 0) - 0.5) * 2.0 * amount
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_deterministic_and_bounded() {
        for i in 0..64 {
            let x = i as f64 * 0.37;
            let v = value_noise_2d(9, x, -x * 0.5);
            assert!((0.0..1.0).contains(&v));
            assert_eq!(v, value_noise_2d(9, x, -x * 0.5));
        }
        let d = value_noise_3d(1, 0.5, 0.5, 0.5);
        assert!((0.0..1.0).contains(&d));
    }

    #[test]
    fn fbm_stays_normalized() {
        for i in 0..32 {
            let v = fbm_2d(3, i as f64 * 0.1, 0.0, 4, 2.0, 0.5);
            assert!((0.0..1.0).contains(&v), "fbm = {v}");
        }
        assert_eq!(fbm_2d(1, 0.0, 0.0, 0, 2.0, 0.5), 0.0);
    }

    #[test]
    fn dither_shifts_within_bounds() {
        for x in 0..16 {
            let v = dither(5, x, 0, 0.5, 0.1);
            assert!((0.4..=0.6).contains(&v));
        }
    }
}
