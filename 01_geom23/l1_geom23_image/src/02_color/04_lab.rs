//! CIELab（D50）与线性 RGB 的互换（`图像.md` §5.2、§12）。
//!
//! # 存储口径（本层自定，需与 icc 一起复核，已记进协作看板）
//!
//! Lab 缓冲仍是一个 `f32` 一通道，取值范围 `0..=1`，映射为：
//!
//! | 通道 | 含义 | 存储 |
//! | --- | --- | --- |
//! | 0 | `L*` | `L* / 100` |
//! | 1 | `a*` | `(a* + 128) / 255` |
//! | 2 | `b*` | `(b* + 128) / 255` |
//!
//! 这是 8 位 Lab（Photoshop / TIFF 常见编码）的归一化版本，好处是与 `U8` 位深一致、
//! 换 `F32` 位深也不改语义。**中性灰 = `(L, 0.5, 0.5)`**。
//!
//! # 白点
//!
//! 参考白取 **D50**（ICC PCS），线性 sRGB → XYZ 用 Bradford 适配到 D50 的矩阵，
//! 与 Adobe 的「sRGB → Lab」数值在同一量级（误差 < 1 个 8 位台阶）。

/// D50 参考白（ICC PCS）。
pub(crate) const WHITE_D50: [f64; 3] = [0.964_22, 1.0, 0.824_91];

/// 色度中性点在存储里的取值：`(0 + 128) / 255`。
pub(crate) const LAB_NEUTRAL: f32 = 128.0 / 255.0;

/// 线性 sRGB → XYZ(D50)（Bradford 适配）。
const RGB_TO_XYZ: [[f64; 3]; 3] = [
    [0.436_074_8, 0.385_064_9, 0.143_080_3],
    [0.222_504_4, 0.716_878_6, 0.060_616_9],
    [0.013_932_3, 0.097_095_5, 0.714_099_7],
];

/// XYZ(D50) → 线性 sRGB（上式求逆）。
const XYZ_TO_RGB: [[f64; 3]; 3] = [
    [3.134_135_9, -1.617_119_2, -0.490_656_6],
    [-0.978_795_5, 1.916_141_6, 0.033_454_0],
    [0.071_945_2, -0.228_989_4, 1.405_242_6],
];

/// 线性 RGB → 归一化 Lab（`0..=1` 三通道）。
pub fn rgb_to_lab(rgb: [f32; 3]) -> [f32; 3] {
    let r = f64::from(rgb[0]);
    let g = f64::from(rgb[1]);
    let b = f64::from(rgb[2]);
    let mut xyz = [0.0_f64; 3];
    for (row, slot) in xyz.iter_mut().enumerate() {
        *slot = RGB_TO_XYZ[row][0] * r + RGB_TO_XYZ[row][1] * g + RGB_TO_XYZ[row][2] * b;
    }
    let mut f = [0.0_f64; 3];
    for (index, slot) in f.iter_mut().enumerate() {
        let t = xyz[index] / WHITE_D50[index];
        *slot = if t > 216.0 / 24_389.0 {
            t.cbrt()
        } else {
            (24_389.0 / 27.0 * t + 16.0) / 116.0
        };
    }
    let l = 116.0 * f[1] - 16.0;
    let a = 500.0 * (f[0] - f[1]);
    let b_star = 200.0 * (f[1] - f[2]);
    [
        (l / 100.0) as f32,
        ((a + 128.0) / 255.0) as f32,
        ((b_star + 128.0) / 255.0) as f32,
    ]
}

/// 归一化 Lab → 线性 RGB（越界分量夹在 `0..=1`）。
pub fn lab_to_rgb(lab: [f32; 3]) -> [f32; 3] {
    let l = f64::from(lab[0]) * 100.0;
    let a = f64::from(lab[1]) * 255.0 - 128.0;
    let b_star = f64::from(lab[2]) * 255.0 - 128.0;

    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b_star / 200.0;
    let inverse = |t: f64| -> f64 {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            3.0 * (6.0 / 29.0_f64).powi(2) * (t - 4.0 / 29.0)
        }
    };
    let xyz = [
        inverse(fx) * WHITE_D50[0],
        inverse(fy) * WHITE_D50[1],
        inverse(fz) * WHITE_D50[2],
    ];
    let mut rgb = [0.0_f32; 3];
    for (channel, slot) in rgb.iter_mut().enumerate() {
        let value = XYZ_TO_RGB[channel][0] * xyz[0]
            + XYZ_TO_RGB[channel][1] * xyz[1]
            + XYZ_TO_RGB[channel][2] * xyz[2];
        *slot = (value as f32).clamp(0.0, 1.0);
    }
    rgb
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= tolerance)
    }

    #[test]
    fn white_maps_to_l_100_and_neutral_chroma() {
        let lab = rgb_to_lab([1.0, 1.0, 1.0]);
        assert!((lab[0] - 1.0).abs() < 0.01, "{lab:?}");
        assert!((lab[1] - 0.5).abs() < 0.01, "{lab:?}");
        assert!((lab[2] - 0.5).abs() < 0.01, "{lab:?}");
    }

    #[test]
    fn black_maps_to_l_zero() {
        let lab = rgb_to_lab([0.0; 3]);
        assert!(lab[0].abs() < 1e-4, "{lab:?}");
        assert!(
            (lab[1] - LAB_NEUTRAL).abs() < 1e-3 && (lab[2] - LAB_NEUTRAL).abs() < 1e-3,
            "{lab:?}"
        );
    }

    #[test]
    fn mid_gray_round_trips() {
        let lab = rgb_to_lab([0.5, 0.5, 0.5]);
        assert!(close(lab_to_rgb(lab), [0.5, 0.5, 0.5], 2e-3), "{lab:?}");
    }

    #[test]
    fn saturated_colors_round_trip_within_a_step() {
        for color in [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.2, 0.6, 0.9],
        ] {
            let back = lab_to_rgb(rgb_to_lab(color));
            assert!(close(back, color, 6e-3), "{color:?} -> {back:?}");
        }
    }

    #[test]
    fn red_has_positive_a_and_yellow_positive_b() {
        let red = rgb_to_lab([1.0, 0.0, 0.0]);
        let yellow = rgb_to_lab([1.0, 1.0, 0.0]);
        assert!(red[1] > 0.5, "红应偏 +a：{red:?}");
        assert!(yellow[2] > 0.5, "黄应偏 +b：{yellow:?}");
    }
}
