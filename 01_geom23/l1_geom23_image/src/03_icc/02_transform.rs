//! ICC 变换登记与求值入口（`图像.md` §3 `icc`、§11.2「同 ICC、同渲染意图」）。
//!
//! 登记：一份源特性文件 + 一份目标特性文件 + 渲染意图 = 一个可缓存的 `ConversionId`，
//! 与契约 `color::ColorConvert` 的句柄语义一致（同一对参数永远同一个句柄）。
//!
//! 求值：矩阵 / TRC 型特性文件已接通（[`crate::tags`]），流程是
//! `源设备值 → 源 TRC + 矩阵 → XYZ(D50 PCS) → 目标矩阵求逆 + 曲线反解 → 目标设备值`。
//! **绝对比色**额外把 PCS 按介质白点归一（`PCS · D50 / wtpt`）；感知 / 饱和度在没有
//! A2B0 的矩阵型文件里退化成相对比色（规范允许，矩阵型文件本来就只有一种色域映射）。
//!
//! 未接通：`A2B0` / `B2A0` 的 LUT 型（印刷 CMYK 特性文件几乎都是这种），
//! 遇到显式报错并写明原因。

use geom23_contracts::color::ConversionId;

use crate::buffer::ImageBuffer;
use crate::error::{ImageError, Result};
use crate::profile::{IccColorSpace, IccProfile, RenderingIntent};
use crate::tags::{read_matrix_trc, MatrixTrcProfile, WHITE_D50};

// ---------------------------------------------------------------------------
// 需要补的 API（十行提醒，补齐后删掉本块）
// 1. 契约层：`00_doc/00_契约.md` 的 54 个模块里没有 `icc`，所以 `IccProfile` /
//    `RenderingIntent` / `IccColorSpace` 暂时由本层持有，io 侧要用必须经本层，不能自己再解一遍头。
// 2. 建议在 `01_foundation` 之后加 `icc`（Provisional，成本低），至少给：
//    `IccProfile(不透明句柄)` / `RenderingIntent` / `IccColorSpace` / `Matrix3x3` / `TransformId`。
// 3. 一个名词一处定义（§10-12）：加了契约后本层的同名类型改成 `pub use`，不留两份。
// 4. 数学库：LUT 求值（mft1 / mft2 / mAB 的 1D、2D 插值）要走 `geom23_math` 的
//    `elemwise` / `linalg` 自由函数，不要在 image 里手写循环（`图像.md` §8「不自己写循环内核」）。
// 5. 渲染：Present 的显示编码必须拿到同一个 `RenderingIntent`，否则预览与出图不一致。
// 6. 输入侧：`l5_geom23_io` 解 PSD / PNG 的 ICC 块后，只把 `IccProfile` 交给本层。
// 7. 验收（`图像.md` §11.2）需要与 Photoshop 逐值比对，比对脚本放 `l1_geom23_image` 的
//    `test` 目录，不要塞进案例。
// ---------------------------------------------------------------------------

/// 一次已登记的 ICC 变换。
#[derive(Clone, Debug, PartialEq)]
pub struct IccTransform {
    id: ConversionId,
    source: IccProfile,
    destination: IccProfile,
    intent: RenderingIntent,
}

impl IccTransform {
    /// 直接构造；一般不手写，走 [`IccManager::register`] 让句柄连续。
    pub fn new(
        id: ConversionId,
        source: IccProfile,
        destination: IccProfile,
        intent: RenderingIntent,
    ) -> Self {
        Self {
            id,
            source,
            destination,
            intent,
        }
    }

    /// 变换句柄。
    pub fn id(&self) -> ConversionId {
        self.id
    }

    /// 源特性文件。
    pub fn source(&self) -> &IccProfile {
        &self.source
    }

    /// 目标特性文件。
    pub fn destination(&self) -> &IccProfile {
        &self.destination
    }

    /// 渲染意图。
    pub fn intent(&self) -> RenderingIntent {
        self.intent
    }

    /// 把缓冲从源特性文件搬到目标特性文件。
    ///
    /// 只接受 `Rgb` / `Rgba` 缓冲（矩阵 / TRC 型特性文件）；值按**设备值**解释，
    /// 出栈后仍是设备值，色彩描述被改成「已在目标空间」。
    pub fn apply(&self, buf: &mut ImageBuffer) -> Result<()> {
        let source = read_matrix_trc(&self.source)?;
        let destination = read_matrix_trc(&self.destination)?;
        let layout = buf.desc().layout;
        if !matches!(source.data_space, IccColorSpace::Rgb) {
            return Err(ImageError::Unsupported(
                "源特性文件不是 RGB 设备数据：需要 A2B0 LUT",
            ));
        }
        let channels = buf.channels() as usize;
        if channels < 3 {
            return Err(ImageError::Unsupported(
                "ICC 变换要求 RGB 缓冲（灰度 / CMYK 走 LUT 通路）",
            ));
        }
        let _ = layout;
        let white_scale = match self.intent {
            RenderingIntent::AbsoluteColorimetric => {
                // 绝对比色不补偿纸白：PCS 按目标介质白点归一。
                [
                    WHITE_D50[0] / destination.white[0],
                    WHITE_D50[1] / destination.white[1],
                    WHITE_D50[2] / destination.white[2],
                ]
            }
            _ => [1.0; 3],
        };

        for pixel in buf.data_mut().chunks_exact_mut(channels) {
            let device = [
                f64::from(pixel[0]),
                f64::from(pixel[1]),
                f64::from(pixel[2]),
            ];
            let pcs = source.to_pcs(device);
            let pcs = [
                pcs[0] * white_scale[0],
                pcs[1] * white_scale[1],
                pcs[2] * white_scale[2],
            ];
            let converted = destination.from_pcs(pcs)?;
            for (index, value) in converted.iter().enumerate() {
                pixel[index] = (*value as f32).clamp(0.0, 1.0);
            }
        }
        Ok(())
    }

    /// 源 / 目标的矩阵曲线版解析结果（给调用方做缓存或诊断用）。
    pub fn profiles(&self) -> Result<(MatrixTrcProfile, MatrixTrcProfile)> {
        Ok((
            read_matrix_trc(&self.source)?,
            read_matrix_trc(&self.destination)?,
        ))
    }
}

/// 变换登记表：按 `(源, 目标, 意图)` 去重，句柄从 1 开始递增。
#[derive(Clone, Debug, Default)]
pub struct IccManager {
    next_id: u64,
    transforms: Vec<IccTransform>,
}

impl IccManager {
    /// 空登记表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一次变换；同一组参数返回同一个句柄。
    pub fn register(
        &mut self,
        source: IccProfile,
        destination: IccProfile,
        intent: RenderingIntent,
    ) -> ConversionId {
        if let Some(existing) = self
            .transforms
            .iter()
            .find(|t| t.source == source && t.destination == destination && t.intent == intent)
        {
            return existing.id;
        }
        self.next_id += 1;
        let id = ConversionId(self.next_id);
        self.transforms
            .push(IccTransform::new(id, source, destination, intent));
        id
    }

    /// 按句柄取变换。
    pub fn get(&self, id: ConversionId) -> Option<&IccTransform> {
        self.transforms.iter().find(|t| t.id == id)
    }

    /// 已登记条数。
    pub fn len(&self) -> usize {
        self.transforms.len()
    }

    /// 是否还没登记过。
    pub fn is_empty(&self) -> bool {
        self.transforms.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{ImageBuffer, ImageDesc, LINEAR};
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn profile(tag: u8) -> IccProfile {
        let mut bytes = vec![0u8; 128];
        bytes[0..4].copy_from_slice(&128u32.to_be_bytes());
        bytes[12..16].copy_from_slice(b"mntr");
        bytes[16..20].copy_from_slice(b"RGB ");
        bytes[20..24].copy_from_slice(b"XYZ ");
        bytes[36..40].copy_from_slice(b"acsp");
        bytes[100] = tag;
        IccProfile::from_bytes(bytes).expect("legal header")
    }

    #[test]
    fn register_dedupes_and_increments() {
        let mut manager = IccManager::new();
        assert!(manager.is_empty());
        let first = manager.register(
            profile(1),
            profile(2),
            RenderingIntent::RelativeColorimetric,
        );
        let again = manager.register(
            profile(1),
            profile(2),
            RenderingIntent::RelativeColorimetric,
        );
        assert_eq!(first, again);
        let other = manager.register(profile(1), profile(2), RenderingIntent::Perceptual);
        assert_ne!(first, other);
        assert_eq!(manager.len(), 2);
        assert_eq!(
            manager.get(first).expect("registered").intent(),
            RenderingIntent::RelativeColorimetric
        );
    }

    #[test]
    fn apply_on_header_only_profiles_is_explicit() {
        // 只有 128 字节头、没有任何标签 → 显式报「不是矩阵 / TRC 型」。
        let transform = IccTransform::new(
            ConversionId(1),
            profile(1),
            profile(2),
            RenderingIntent::Perceptual,
        );
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgb,
            BitDepth::U8,
        );
        let mut buf = ImageBuffer::new(desc);
        assert_eq!(buf.desc().color, LINEAR);
        // 只有头、没有标签表：报缓冲长度不足（不是矩阵 / TRC 型），绝不静默降级。
        let error = transform.apply(&mut buf).expect_err("header-only 必须报错");
        assert!(
            matches!(error, ImageError::BufferTooSmall { .. }),
            "{error:?}"
        );
    }

    /// 造一份矩阵 / TRC 型 RGB 特性文件：可调矩阵与 gamma。
    fn matrix_profile(matrix: [[f64; 3]; 3], gamma: f64) -> IccProfile {
        let mut tags: Vec<([u8; 4], Vec<u8>)> = Vec::new();
        let xyz_tag = |column: usize| {
            let mut data = Vec::new();
            data.extend_from_slice(b"XYZ ");
            data.extend_from_slice(&[0, 0, 0, 0]);
            for row in matrix {
                let value = (row[column] * 65_536.0) as i32;
                data.extend_from_slice(&value.to_be_bytes());
            }
            data
        };
        tags.push((*b"rXYZ", xyz_tag(0)));
        tags.push((*b"gXYZ", xyz_tag(1)));
        tags.push((*b"bXYZ", xyz_tag(2)));
        let mut curve = Vec::new();
        curve.extend_from_slice(b"curv");
        curve.extend_from_slice(&[0, 0, 0, 0]);
        curve.extend_from_slice(&1u32.to_be_bytes());
        curve.extend_from_slice(&((gamma * 256.0) as u16).to_be_bytes());
        tags.push((*b"rTRC", curve.clone()));
        tags.push((*b"gTRC", curve.clone()));
        tags.push((*b"bTRC", curve));

        let header_len = 128;
        let table_len = 4 + tags.len() * 12;
        let mut body = Vec::new();
        let mut records = Vec::new();
        for (sig, data) in &tags {
            let offset = header_len + table_len + body.len();
            records.extend_from_slice(sig);
            records.extend_from_slice(&(offset as u32).to_be_bytes());
            records.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            while body.len() % 4 != 0 {
                body.push(0);
            }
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
        IccProfile::from_bytes(bytes).expect("legal profile")
    }

    const SRGB_LIKE: [[f64; 3]; 3] = [
        [0.436_074_8, 0.385_064_9, 0.143_080_3],
        [0.222_504_4, 0.716_878_6, 0.060_616_9],
        [0.013_932_3, 0.097_095_5, 0.714_099_7],
    ];

    #[test]
    fn matrix_transform_is_identity_for_the_same_profile() {
        let profile = matrix_profile(SRGB_LIKE, 2.2);
        let transform = IccTransform::new(
            ConversionId(1),
            profile.clone(),
            profile,
            RenderingIntent::RelativeColorimetric,
        );
        let desc = ImageDesc::new(
            Extent2D {
                width: 3,
                height: 1,
            },
            ChannelLayout::Rgb,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        buf.data_mut()
            .copy_from_slice(&[0.2, 0.4, 0.6, 0.9, 0.5, 0.1, 0.05, 0.95, 0.5]);
        let before = buf.data().to_vec();
        transform.apply(&mut buf).expect("same profile");
        for (a, b) in buf.data().iter().zip(&before) {
            assert!((a - b).abs() < 3e-3, "{a} vs {b}");
        }
    }

    #[test]
    fn gamma_difference_reencodes_the_same_linear_value() {
        let dark = matrix_profile(SRGB_LIKE, 2.2);
        let linear = matrix_profile(SRGB_LIKE, 1.0);
        let transform =
            IccTransform::new(ConversionId(2), dark, linear, RenderingIntent::Perceptual);
        let desc = ImageDesc::new(
            Extent2D {
                width: 1,
                height: 1,
            },
            ChannelLayout::Rgb,
            BitDepth::F32,
        );
        let mut buf = ImageBuffer::new(desc);
        buf.data_mut().copy_from_slice(&[0.5, 0.5, 0.5]);
        transform.apply(&mut buf).expect("gamma swap");
        // 源 gamma 2.2：0.5 的设备值 = 0.5^2.2 ≈ 0.2176 的线性值；目标 gamma 1.0 原样输出。
        assert!((buf.data()[0] - 0.2176).abs() < 3e-3, "{:?}", buf.data());
    }
}
