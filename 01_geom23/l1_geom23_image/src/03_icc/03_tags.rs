//! ICC 标签表的读取与求值（`图像.md` §3、§11.2）。
//!
//! 只覆盖**矩阵 / TRC** 这一类特性文件（绝大多数显示器与 sRGB / Adobe RGB 都是这类）：
//!
//! ```text
//! device → (TRC 逐通道) → (3×3 矩阵) → XYZ(D50 PCS)
//! ```
//!
//! 支持的标签：
//!
//! | 标签 | 类型 | 用途 |
//! | --- | --- | --- |
//! | `rXYZ` `gXYZ` `bXYZ` | `XYZ ` | 三原色矩阵列 |
//! | `rTRC` `gTRC` `bTRC` | `curv` / `para` | 逐通道色调曲线 |
//! | `wtpt` | `XYZ ` | 介质白点（绝对比色用） |
//!
//! 不支持的一律 [`ImageError::Unsupported`] 并写明要什么：`A2B0` / `B2A0` 的 LUT、
//! CMYK 设备数据、`nCLR`、命名色（这些需要 mft1 / mft2 / mAB 的插值器，等到 io 侧真拿到
//! 印刷特性文件再接，见协作看板）。

use crate::error::{ImageError, Result};
use crate::profile::{read_u32, IccColorSpace, IccProfile};

/// 标签记录长度（`sig + offset + size`）。
const RECORD_LEN: usize = 12;

/// 一份特性文件里本模块要用的标签。
#[derive(Clone, Debug, PartialEq)]
pub struct MatrixTrcProfile {
    /// 3×3 设备 → XYZ 矩阵（行主序：`matrix[row][col]`）。
    pub matrix: [[f64; 3]; 3],
    /// 三通道色调曲线（设备值 `0..=1` → 线性 `0..=1`）。
    pub curves: [ToneCurve; 3],
    /// 介质白点（PCS 下的 XYZ），缺省为 D50。
    pub white: [f64; 3],
    /// 数据色彩空间（必须是 `RGB `）。
    pub data_space: IccColorSpace,
}

/// D50 参考白。
pub(crate) const WHITE_D50: [f64; 3] = [0.964_22, 1.0, 0.824_91];

/// 色调曲线：恒等、纯 gamma、参数式、表格四种形态统一成一个求值入口。
#[derive(Clone, Debug, PartialEq)]
pub enum ToneCurve {
    /// 恒等（`curv` 的 count = 0）。
    Identity,
    /// 纯 gamma（`curv` 的 count = 1）。
    Gamma(f64),
    /// 参数式 `para`：五个参数按 ICC 的 `g, a, b, c, d, e, f` 顺序存，缺的按规范取默认。
    Parametric {
        /// 函数式类型 0..=4。
        kind: u16,
        /// 参数（长度固定 7，未用到的位置按规范填默认值）。
        params: [f64; 7],
    },
    /// 表格（`curv` 的 count >= 2），线性插值。
    Table(Vec<f64>),
}

impl ToneCurve {
    /// 求值：输入 `0..=1`（越界夹住），输出 `0..=1`（para 类型允许略越界的会夹住）。
    pub fn eval(&self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        let value = match self {
            Self::Identity => t,
            Self::Gamma(g) => t.powf(*g),
            Self::Parametric { kind, params } => parametric(*kind, params, t),
            Self::Table(table) => {
                if table.is_empty() {
                    t
                } else if table.len() == 1 {
                    table[0]
                } else {
                    let pos = t * (table.len() - 1) as f64;
                    let index = (pos.floor() as usize).min(table.len() - 2);
                    let frac = pos - index as f64;
                    table[index] * (1.0 - frac) + table[index + 1] * frac
                }
            }
        };
        value.clamp(0.0, 1.0)
    }
}

/// ICC 的 `para` 五种函数式（规范 v4 §10.15）。
fn parametric(kind: u16, p: &[f64; 7], x: f64) -> f64 {
    let (g, a, b, c, d, e, f) = (p[0], p[1], p[2], p[3], p[4], p[5], p[6]);
    match kind {
        0 => x.powf(g),
        1 => {
            if x >= -b / a {
                (a * x + b).max(0.0).powf(g)
            } else {
                0.0
            }
        }
        2 => {
            if x >= -b / a {
                (a * x + b).max(0.0).powf(g) + c
            } else {
                c
            }
        }
        3 => {
            if x >= d {
                (a * x + b).max(0.0).powf(g)
            } else {
                c * x
            }
        }
        4 => {
            if x >= d {
                (a * x + b).max(0.0).powf(g) + e
            } else {
                c * x + f
            }
        }
        // 未知函数式：当恒等，不让一次错误标签毁掉整张图（口径写在这里，不改调用方语义）。
        _ => x,
    }
}

/// 解析一份特性文件的矩阵 / TRC 标签。
pub fn read_matrix_trc(profile: &IccProfile) -> Result<MatrixTrcProfile> {
    let header = profile.header()?;
    let bytes = profile.as_bytes();
    if header.data_color_space != IccColorSpace::Rgb {
        return Err(ImageError::Unsupported(
            "矩阵 / TRC 只适用于 RGB 设备数据；CMYK / Gray / nCLR 需要 A2B0 LUT",
        ));
    }
    let tags = tag_table(bytes)?;
    let find = |sig: &[u8; 4]| -> Option<&[u8]> {
        tags.iter()
            .find(|(name, _, _)| name == sig)
            .map(|(_, offset, size)| &bytes[*offset..*offset + *size])
    };

    let mut columns = [[0.0_f64; 3]; 3];
    for (column, sig) in [b"rXYZ", b"gXYZ", b"bXYZ"].iter().enumerate() {
        let data = find(sig).ok_or(ImageError::Unsupported(
            "特性文件缺少 rXYZ / gXYZ / bXYZ 标签，不是矩阵 / TRC 型",
        ))?;
        columns[column] = read_xyz(data)?;
    }
    // 标签给的是列向量，转成行主序矩阵。
    let matrix = [
        [columns[0][0], columns[1][0], columns[2][0]],
        [columns[0][1], columns[1][1], columns[2][1]],
        [columns[0][2], columns[1][2], columns[2][2]],
    ];

    let mut curves = [
        ToneCurve::Identity,
        ToneCurve::Identity,
        ToneCurve::Identity,
    ];
    for (index, sig) in [b"rTRC", b"gTRC", b"bTRC"].iter().enumerate() {
        let data = find(sig).ok_or(ImageError::Unsupported(
            "特性文件缺少 rTRC / gTRC / bTRC 标签，不是矩阵 / TRC 型",
        ))?;
        curves[index] = read_curve(data)?;
    }

    let white = match find(b"wtpt") {
        Some(data) => read_xyz(data)?,
        None => WHITE_D50,
    };

    Ok(MatrixTrcProfile {
        matrix,
        curves,
        white,
        data_space: header.data_color_space,
    })
}

impl MatrixTrcProfile {
    /// 设备值 → PCS（XYZ，D50）。
    pub fn to_pcs(&self, device: [f64; 3]) -> [f64; 3] {
        let linear = [
            self.curves[0].eval(device[0]),
            self.curves[1].eval(device[1]),
            self.curves[2].eval(device[2]),
        ];
        let mut xyz = [0.0_f64; 3];
        for (row, slot) in xyz.iter_mut().enumerate() {
            *slot = self.matrix[row][0] * linear[0]
                + self.matrix[row][1] * linear[1]
                + self.matrix[row][2] * linear[2];
        }
        xyz
    }

    /// PCS（XYZ，D50）→ 设备值（矩阵求逆 + 曲线反解）。
    pub fn from_pcs(&self, xyz: [f64; 3]) -> Result<[f64; 3]> {
        let inverse = invert_3x3(self.matrix).ok_or(ImageError::Unsupported(
            "特性文件的三原色矩阵不可逆（行列式为 0）",
        ))?;
        let mut linear = [0.0_f64; 3];
        for (row, slot) in linear.iter_mut().enumerate() {
            *slot = inverse[row][0] * xyz[0] + inverse[row][1] * xyz[1] + inverse[row][2] * xyz[2];
        }
        let mut device = [0.0_f64; 3];
        for (index, slot) in device.iter_mut().enumerate() {
            *slot = invert_curve(&self.curves[index], linear[index].clamp(0.0, 1.0));
        }
        Ok(device)
    }
}

/// 曲线反解：二分（单调曲线），20 次迭代足够到 1e-6。
fn invert_curve(curve: &ToneCurve, target: f64) -> f64 {
    match curve {
        ToneCurve::Identity => target,
        ToneCurve::Gamma(g) => target.powf(1.0 / *g),
        other => {
            let (mut low, mut high) = (0.0_f64, 1.0_f64);
            for _ in 0..24 {
                let mid = 0.5 * (low + high);
                if other.eval(mid) < target {
                    low = mid;
                } else {
                    high = mid;
                }
            }
            0.5 * (low + high)
        }
    }
}

/// 读标签表：返回 `(签名, 偏移, 长度)`。
fn tag_table(bytes: &[u8]) -> Result<Vec<([u8; 4], usize, usize)>> {
    if bytes.len() < 132 {
        return Err(ImageError::BufferTooSmall {
            expected: 132,
            got: bytes.len(),
        });
    }
    let count = read_u32(bytes, 128) as usize;
    if count > 1_000 {
        return Err(ImageError::Unsupported("ICC 标签数量异常（> 1000）"));
    }
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let at = 132 + index * RECORD_LEN;
        if at + RECORD_LEN > bytes.len() {
            return Err(ImageError::BufferTooSmall {
                expected: at + RECORD_LEN,
                got: bytes.len(),
            });
        }
        let sig = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        let offset = read_u32(bytes, at + 4) as usize;
        let size = read_u32(bytes, at + 8) as usize;
        if offset + size > bytes.len() {
            return Err(ImageError::Unsupported("ICC 标签越出文件范围"));
        }
        out.push((sig, offset, size));
    }
    Ok(out)
}

/// 读 `XYZ ` 类型（s15Fixed16 × 3）。
fn read_xyz(data: &[u8]) -> Result<[f64; 3]> {
    if data.len() < 20 || &data[0..4] != b"XYZ " {
        return Err(ImageError::Unsupported("标签不是 XYZ 类型"));
    }
    Ok([s15f16(data, 8), s15f16(data, 12), s15f16(data, 16)])
}

/// 读 `curv` / `para`。
fn read_curve(data: &[u8]) -> Result<ToneCurve> {
    if data.len() < 12 {
        return Err(ImageError::Unsupported("曲线标签长度不足"));
    }
    match &data[0..4] {
        b"curv" => {
            let count = read_u32(data, 8) as usize;
            match count {
                0 => Ok(ToneCurve::Identity),
                1 => Ok(ToneCurve::Gamma(f64::from(read_u16(data, 12)) / 256.0)),
                n => {
                    if data.len() < 12 + n * 2 {
                        return Err(ImageError::Unsupported("curv 表格长度不足"));
                    }
                    let table = (0..n)
                        .map(|index| f64::from(read_u16(data, 12 + index * 2)) / 65_535.0)
                        .collect();
                    Ok(ToneCurve::Table(table))
                }
            }
        }
        b"para" => {
            let kind = read_u16(data, 8);
            let count = match kind {
                0 => 1,
                1 => 3,
                2 => 4,
                3 => 5,
                4 => 7,
                _ => return Err(ImageError::Unsupported("未知的 para 函数式")),
            };
            if data.len() < 12 + count * 4 {
                return Err(ImageError::Unsupported("para 参数长度不足"));
            }
            let mut params = [1.0_f64, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
            for (index, slot) in params.iter_mut().enumerate().take(count) {
                *slot = s15f16(data, 12 + index * 4);
            }
            Ok(ToneCurve::Parametric { kind, params })
        }
        _ => Err(ImageError::Unsupported(
            "曲线标签类型不受支持（非 curv / para）",
        )),
    }
}

/// 大端 `u16`。
fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// s15Fixed16（ICC 的定点格式：有符号 16.16）。
fn s15f16(bytes: &[u8], at: usize) -> f64 {
    f64::from(i32::from_be_bytes([
        bytes[at],
        bytes[at + 1],
        bytes[at + 2],
        bytes[at + 3],
    ])) / 65_536.0
}

/// 3×3 求逆（伴随矩阵 / 行列式），不可逆返回 `None`。
pub(crate) fn invert_3x3(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let determinant = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if determinant.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / determinant;
    Some([
        [
            (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv,
            (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
        ],
        [
            (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * inv,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
            (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv,
        ],
        [
            (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv,
            (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
        ],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_rgb_profile(curve: [u8; 4]) -> Vec<u8> {
        // 头 128 字节 + 计数 + 6 个标签记录 + 数据。
        let mut tags: Vec<([u8; 4], Vec<u8>)> = Vec::new();
        // 单位矩阵列：rXYZ = (1,0,0) …
        let xyz = |v: [f64; 3]| {
            let mut data = Vec::new();
            data.extend_from_slice(b"XYZ ");
            data.extend_from_slice(&[0, 0, 0, 0]);
            for value in v {
                data.extend_from_slice(&((value * 65_536.0) as i32).to_be_bytes());
            }
            data
        };
        tags.push((*b"rXYZ", xyz([0.436, 0.222, 0.014])));
        tags.push((*b"gXYZ", xyz([0.385, 0.717, 0.097])));
        tags.push((*b"bXYZ", xyz([0.143, 0.061, 0.714])));
        // 三条曲线共用同一份数据。
        let mut curve_data = Vec::new();
        curve_data.extend_from_slice(&curve);
        curve_data.extend_from_slice(&[0, 0, 0, 0]);
        curve_data.extend_from_slice(&1u32.to_be_bytes());
        curve_data.extend_from_slice(&(256u16 * 2).to_be_bytes()); // gamma 2.0
        tags.push((*b"rTRC", curve_data.clone()));
        tags.push((*b"gTRC", curve_data.clone()));
        tags.push((*b"bTRC", curve_data));

        let header_len = 128;
        let table_len = 4 + tags.len() * 12;
        let mut body = Vec::new();
        let mut offset = header_len + table_len;
        let mut records = Vec::new();
        for (sig, data) in &tags {
            records.extend_from_slice(sig);
            records.extend_from_slice(&(offset as u32).to_be_bytes());
            records.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            while body.len() % 4 != 0 {
                body.push(0);
            }
            offset = header_len + table_len + body.len();
        }
        let total = header_len + table_len + body.len();
        let mut bytes = vec![0u8; header_len];
        bytes[0..4].copy_from_slice(&(total as u32).to_be_bytes());
        bytes[12..16].copy_from_slice(b"mntr");
        bytes[16..20].copy_from_slice(b"RGB ");
        bytes[20..24].copy_from_slice(b"XYZ ");
        bytes[36..40].copy_from_slice(b"acsp");
        bytes.extend_from_slice(&(tags.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&records);
        bytes.extend_from_slice(&body);
        bytes
    }

    #[test]
    fn reads_matrix_and_trc() {
        let profile = IccProfile::from_bytes(minimal_rgb_profile(*b"curv")).expect("profile");
        let parsed = read_matrix_trc(&profile).expect("matrix / trc");
        assert!(matches!(parsed.curves[0], ToneCurve::Gamma(g) if (g - 2.0).abs() < 1e-6));
        // 设备白 (1,1,1) 经矩阵应落在 D50 附近。
        let pcs = parsed.to_pcs([1.0, 1.0, 1.0]);
        assert!((pcs[1] - 1.0).abs() < 0.01, "{pcs:?}");
    }

    #[test]
    fn round_trip_through_pcs_is_stable() {
        let profile = IccProfile::from_bytes(minimal_rgb_profile(*b"curv")).expect("profile");
        let parsed = read_matrix_trc(&profile).expect("matrix / trc");
        for device in [[0.25, 0.5, 0.75], [1.0, 0.0, 0.0], [0.1, 0.1, 0.1]] {
            let pcs = parsed.to_pcs(device);
            let back = parsed.from_pcs(pcs).expect("invertible");
            for (a, b) in back.iter().zip(device) {
                assert!((a - b).abs() < 2e-3, "{back:?} vs {device:?}");
            }
        }
    }

    #[test]
    fn curve_table_interpolates() {
        let curve = ToneCurve::Table(vec![0.0, 0.5, 1.0]);
        assert!((curve.eval(0.25) - 0.25).abs() < 1e-6);
        assert!((curve.eval(0.75) - 0.75).abs() < 1e-6);
        assert_eq!(curve.eval(-1.0), 0.0);
        assert_eq!(curve.eval(2.0), 1.0);
    }

    #[test]
    fn parametric_srgb_like_curve() {
        // 类型 4：sRGB 拐点式（g=2.4, a=1/1.055, b=0.055/1.055, c=1/12.92, d=0.04045）
        let curve = ToneCurve::Parametric {
            kind: 4,
            params: [
                2.4,
                1.0 / 1.055,
                0.055 / 1.055,
                1.0 / 12.92,
                0.04045,
                0.0,
                0.0,
            ],
        };
        assert!((curve.eval(0.0)).abs() < 1e-6);
        assert!((curve.eval(1.0) - 1.0).abs() < 1e-6);
        // 中灰约 0.2140（线性）。
        assert!(
            (curve.eval(0.5) - 0.2140).abs() < 2e-3,
            "{}",
            curve.eval(0.5)
        );
    }

    #[test]
    fn non_rgb_profiles_are_rejected() {
        let mut bytes = minimal_rgb_profile(*b"curv");
        bytes[16..20].copy_from_slice(b"CMYK");
        let profile = IccProfile::from_bytes(bytes).expect("header ok");
        assert!(matches!(
            read_matrix_trc(&profile),
            Err(ImageError::Unsupported(_))
        ));
    }
}
