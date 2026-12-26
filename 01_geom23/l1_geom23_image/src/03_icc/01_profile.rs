//! ICC 特性文件（`图像.md` §3 的 `icc` 契约、§5.2 的输入侧色彩管理）。
//!
//! 本期只做**头部解析**（128 字节头 + `acsp` 签名校验）：版本、设备类、数据色彩空间、
//! PCS 都是硬事实，解析出来就能让 io 侧判断「这份 PSD / PNG 要按哪个色彩空间解释」。
//! 曲线 / 矩阵 / LUT 的求值在 [`crate::transform`]，三期与渲染一起接。
//!
//! 十行提醒：契约层目前**没有** `icc` 模块，`IccProfile` 暂由本层持有
//!（详见 [`crate::transform::IccTransform::apply`] 顶部的 API 提醒块）。

use crate::error::{ImageError, Result};

/// ICC 头部长度，规范固定 128 字节。
const HEADER_LEN: usize = 128;

/// `acsp` 文件签名在头里的偏移。
const SIGNATURE_OFFSET: usize = 36;

/// 渲染意图，对齐 ICC 的 `renderingIntent` 0..=3（`图像.md` §5.2「四种渲染意图」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderingIntent {
    /// 感知（摄影 / 打样默认）。
    Perceptual,
    /// 相对比色（保留纸白，最常用）。
    RelativeColorimetric,
    /// 饱和度优先。
    Saturation,
    /// 绝对比色（不补偿纸白）。
    AbsoluteColorimetric,
}

impl RenderingIntent {
    /// ICC 头里的编号。
    pub const fn code(self) -> u32 {
        match self {
            Self::Perceptual => 0,
            Self::RelativeColorimetric => 1,
            Self::Saturation => 2,
            Self::AbsoluteColorimetric => 3,
        }
    }

    /// 从编号还原；越界返回 `None`（不猜）。
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Perceptual),
            1 => Some(Self::RelativeColorimetric),
            2 => Some(Self::Saturation),
            3 => Some(Self::AbsoluteColorimetric),
            _ => None,
        }
    }
}

/// ICC 设备类（头偏移 12 的 4 字节签名）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IccDeviceClass {
    /// `scnr`：输入设备（扫描仪、相机）。
    Input,
    /// `mntr`：显示设备。
    Display,
    /// `prtr`：输出设备（打印机）。
    Output,
    /// `link`：设备链接。
    Link,
    /// `abst`：抽象（PCS → PCS）。
    Abstract,
    /// `nmcl`：命名色。
    NamedColor,
    /// `spac`：色彩空间转换。
    ColorSpace,
    /// 其它签名，原样保留便于诊断。
    Other([u8; 4]),
}

impl IccDeviceClass {
    /// 由 4 字节签名判定。
    pub fn from_signature(sig: [u8; 4]) -> Self {
        match &sig {
            b"scnr" => Self::Input,
            b"mntr" => Self::Display,
            b"prtr" => Self::Output,
            b"link" => Self::Link,
            b"abst" => Self::Abstract,
            b"nmcl" => Self::NamedColor,
            b"spac" => Self::ColorSpace,
            _ => Self::Other(sig),
        }
    }
}

/// ICC 色彩空间（既用于头的 data colour space，也用于 PCS）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IccColorSpace {
    /// `RGB `。
    Rgb,
    /// `CMYK`。
    Cmyk,
    /// `GRAY`。
    Gray,
    /// `Lab `（PCS 的两种合法值之一）。
    Lab,
    /// `XYZ `（PCS 的另一种合法值）。
    Xyz,
    /// `nCLR`：n 通道。
    NChannel,
    /// 其它签名，原样保留。
    Other([u8; 4]),
}

impl IccColorSpace {
    /// 由 4 字节签名判定。
    pub fn from_signature(sig: [u8; 4]) -> Self {
        match &sig {
            b"RGB " => Self::Rgb,
            b"CMYK" => Self::Cmyk,
            b"GRAY" => Self::Gray,
            b"Lab " => Self::Lab,
            b"XYZ " => Self::Xyz,
            b"nCLR" => Self::NChannel,
            _ => Self::Other(sig),
        }
    }

    /// 回写签名。
    pub const fn signature(self) -> [u8; 4] {
        match self {
            Self::Rgb => *b"RGB ",
            Self::Cmyk => *b"CMYK",
            Self::Gray => *b"GRAY",
            Self::Lab => *b"Lab ",
            Self::Xyz => *b"XYZ ",
            Self::NChannel => *b"nCLR",
            Self::Other(sig) => sig,
        }
    }
}

/// 特性文件头里本层关心的字段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IccHeader {
    /// 文件总字节数（头里声明的值，可与实际长度不一致，用来做校验）。
    pub size: u32,
    /// 主版本。
    pub major: u8,
    /// 次版本。
    pub minor: u8,
    /// 设备类。
    pub device_class: IccDeviceClass,
    /// 数据色彩空间。
    pub data_color_space: IccColorSpace,
    /// 连接空间（PCS）。
    pub pcs: IccColorSpace,
}

/// 一份 ICC 特性文件（不透明字节 + 头解析）。
#[derive(Clone, Debug, PartialEq)]
pub struct IccProfile {
    bytes: Vec<u8>,
}

impl IccProfile {
    /// 从字节构造：至少 128 字节且偏移 36 处必须是 `acsp`。
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        if bytes.len() < HEADER_LEN {
            return Err(ImageError::BufferTooSmall {
                expected: HEADER_LEN,
                got: bytes.len(),
            });
        }
        if &bytes[SIGNATURE_OFFSET..SIGNATURE_OFFSET + 4] != b"acsp" {
            return Err(ImageError::Unsupported(
                "不是 ICC 特性文件：偏移 36 处缺少 acsp 签名",
            ));
        }
        Ok(Self { bytes })
    }

    /// 原始字节（io 侧原样写回 PSD / PNG 的 ICC 块）。
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// 字节数。
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// 是否空（构造时已挡住，留着让 clippy 与调用方都安心）。
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// 解析头。
    pub fn header(&self) -> Result<IccHeader> {
        let bytes = &self.bytes;
        if bytes.len() < HEADER_LEN {
            return Err(ImageError::BufferTooSmall {
                expected: HEADER_LEN,
                got: bytes.len(),
            });
        }
        Ok(IccHeader {
            size: read_u32(bytes, 0),
            major: bytes[8],
            minor: bytes[9],
            device_class: IccDeviceClass::from_signature(read_sig(bytes, 12)),
            data_color_space: IccColorSpace::from_signature(read_sig(bytes, 16)),
            pcs: IccColorSpace::from_signature(read_sig(bytes, 20)),
        })
    }
}

/// 大端读 `u32`（ICC 全文件都是大端；标签解析共用这一份）。
pub(crate) fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// 读 4 字节签名。
fn read_sig(bytes: &[u8], at: usize) -> [u8; 4] {
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一份最小的合法头：只有 128 字节头，没有任何 tag。
    fn minimal_header() -> Vec<u8> {
        let mut bytes = vec![0u8; HEADER_LEN];
        bytes[0..4].copy_from_slice(&128u32.to_be_bytes());
        bytes[8] = 4;
        bytes[9] = 3;
        bytes[12..16].copy_from_slice(b"mntr");
        bytes[16..20].copy_from_slice(b"RGB ");
        bytes[20..24].copy_from_slice(b"XYZ ");
        bytes[36..40].copy_from_slice(b"acsp");
        bytes
    }

    #[test]
    fn rejects_short_input() {
        let err = IccProfile::from_bytes(vec![0u8; 64]).unwrap_err();
        assert_eq!(
            err,
            ImageError::BufferTooSmall {
                expected: HEADER_LEN,
                got: 64
            }
        );
    }

    #[test]
    fn rejects_missing_acsp() {
        let mut bytes = minimal_header();
        bytes[36..40].copy_from_slice(b"junk");
        assert!(matches!(
            IccProfile::from_bytes(bytes),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn parses_header_fields() {
        let profile = IccProfile::from_bytes(minimal_header()).expect("legal header");
        let header = profile.header().expect("header");
        assert_eq!(header.size, 128);
        assert_eq!((header.major, header.minor), (4, 3));
        assert_eq!(header.device_class, IccDeviceClass::Display);
        assert_eq!(header.data_color_space, IccColorSpace::Rgb);
        assert_eq!(header.pcs, IccColorSpace::Xyz);
        assert_eq!(header.data_color_space.signature(), *b"RGB ");
    }

    #[test]
    fn unknown_signature_is_preserved() {
        assert_eq!(
            IccColorSpace::from_signature(*b"3CLR"),
            IccColorSpace::Other(*b"3CLR")
        );
        assert_eq!(
            IccDeviceClass::from_signature(*b"zzzz"),
            IccDeviceClass::Other(*b"zzzz")
        );
    }

    #[test]
    fn intent_codes_round_trip() {
        for intent in [
            RenderingIntent::Perceptual,
            RenderingIntent::RelativeColorimetric,
            RenderingIntent::Saturation,
            RenderingIntent::AbsoluteColorimetric,
        ] {
            assert_eq!(RenderingIntent::from_code(intent.code()), Some(intent));
        }
        assert_eq!(RenderingIntent::from_code(4), None);
    }
}
