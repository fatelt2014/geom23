//! `.npy` 字节流编解码（`数学库.md` 第 16 项"输入输出"的数学侧）。
//!
//! **只做内存 ↔ 字节**，不碰文件系统：落盘、路径、权限全部归 `l5_geom23_io`
//! （`00_doc/00_契约.md` §10 的"文件访问只经 `fs`"）。这样数学库仍然零 IO 概念。
//!
//! 支持范围（v1.0 / v2.0 / v3.0 头，C 序与 Fortran 序都读）：
//! - 编码：固定写 `<f8`、C 序（家族内部数据一律 f64，§2.2）；
//! - 解码：按头部 `descr` 接受 NumPy 的常见数值 dtype 并提升到 f64——
//!   `f8 / f4`、`i8 / i4 / i2 / i1`、`u8 / u4 / u2 / u1`、`b1`，大小端（`<` `>` `|`）都认，
//!   等价 NumPy `np.load(...).astype(np.float64)` 的结果；`fortran_order: True` 自动转回 C 序。
//!   复数、字符串、结构化 dtype 明确拒绝。

use crate::array::Array;
use crate::error::{MathError, MathResult};

/// `.npy` 魔数。
const MAGIC: [u8; 6] = [0x93, b'N', b'U', b'M', b'P', b'Y'];
/// 头长度对齐粒度（NumPy 的 v1.0 约定：`magic + version + len + header` 对齐到 64 字节）。
const ALIGNMENT: usize = 64;

/// 把数组编码为 `.npy` 字节流（`<f8`、C 序）。
pub fn encode(array: &Array) -> Vec<u8> {
    let shape = match array.shape() {
        [] => "()".to_string(),
        [single] => format!("({single},)"),
        many => {
            let body: Vec<String> = many.iter().map(|d| d.to_string()).collect();
            format!("({})", body.join(", "))
        }
    };
    let mut header = format!("{{'descr': '<f8', 'fortran_order': False, 'shape': {shape}, }}");

    // 头部补齐：总长（10 字节前缀 + header）对齐到 64，末尾必须是换行。
    let base = 6 + 2 + 2 + header.len() + 1;
    let pad = (ALIGNMENT - base % ALIGNMENT) % ALIGNMENT;
    header.push_str(&" ".repeat(pad));
    header.push('\n');

    let mut out = Vec::with_capacity(10 + header.len() + array.len() * 8);
    out.extend_from_slice(&MAGIC);
    out.push(1); // major
    out.push(0); // minor
    out.extend_from_slice(&(header.len() as u16).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    for value in array.data() {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// 从 `.npy` 字节流解码（数值 dtype 提升到 f64，Fortran 序自动转 C 序）。
pub fn decode(bytes: &[u8]) -> MathResult<Array> {
    if bytes.len() < 10 || bytes[..6] != MAGIC {
        return Err(MathError::Unsupported("不是 .npy 数据"));
    }
    let major = bytes[6];
    let (header_len, payload_start) = match major {
        1 => (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10usize),
        2 | 3 => {
            if bytes.len() < 12 {
                return Err(MathError::InvalidShape(vec![bytes.len()]));
            }
            let len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            (len, 12usize)
        }
        _ => return Err(MathError::Unsupported("不支持的 .npy 版本")),
    };
    let header_end = payload_start + header_len;
    if header_end > bytes.len() {
        return Err(MathError::InvalidShape(vec![bytes.len()]));
    }
    let header = std::str::from_utf8(&bytes[payload_start..header_end])
        .map_err(|_| MathError::Unsupported("头部不是合法 UTF-8"))?;

    let descr = header_field(header, "descr").ok_or(MathError::Unsupported("头部缺少 descr"))?;
    let (kind, big_endian) = parse_descr(descr)?;
    let fortran = match header_field(header, "fortran_order") {
        Some("True") => true,
        Some("False") => false,
        _ => return Err(MathError::Unsupported("头部 fortran_order 不是 True/False")),
    };
    let shape_text =
        header_field(header, "shape").ok_or(MathError::Unsupported("头部缺少 shape"))?;
    let shape = parse_shape(shape_text)?;

    let count: usize = shape.iter().copied().product();
    let item = kind.size();
    let needed = count
        .checked_mul(item)
        .ok_or_else(|| MathError::InvalidShape(shape.clone()))?;
    let payload = &bytes[header_end..];
    if payload.len() < needed {
        return Err(MathError::InvalidShape(shape));
    }
    let stored: Vec<f64> = payload[..needed]
        .chunks_exact(item)
        .map(|chunk| kind.read(chunk, big_endian))
        .collect();
    let data = if fortran && shape.len() > 1 {
        fortran_to_c(&stored, &shape)
    } else {
        stored
    };
    Array::from_vec(shape, data)
}

/// 头部字典里某个键的值文本：去掉首尾空白与成对引号；元组内部的逗号保留到括号配平为止。
fn header_field<'a>(header: &'a str, key: &str) -> Option<&'a str> {
    let single = format!("'{key}':");
    let double = format!("\"{key}\":");
    let rest = header
        .find(&single)
        .map(|at| &header[at + single.len()..])
        .or_else(|| header.find(&double).map(|at| &header[at + double.len()..]))?;
    let mut depth = 0usize;
    let mut end = rest.len();
    for (offset, ch) in rest.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            ',' | '}' if depth == 0 => {
                end = offset;
                break;
            }
            _ => {}
        }
    }
    Some(rest[..end].trim().trim_matches(|c| c == '\'' || c == '"'))
}

/// 解码目标类型（统一读出成 f64）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NumericKind {
    F64,
    F32,
    I64,
    I32,
    I16,
    I8,
    U64,
    U32,
    U16,
    U8,
    Bool,
}

impl NumericKind {
    /// 解析 `descr` 去掉字节序前缀后的类型码（`f8`、`i4`、`u1`、`b1` …）。
    fn parse(code: &str) -> MathResult<Self> {
        Ok(match code {
            "f8" => Self::F64,
            "f4" => Self::F32,
            "i8" => Self::I64,
            "i4" => Self::I32,
            "i2" => Self::I16,
            "i1" => Self::I8,
            "u8" => Self::U64,
            "u4" => Self::U32,
            "u2" => Self::U16,
            "u1" => Self::U8,
            "b1" => Self::Bool,
            _ => return Err(MathError::Unsupported("不支持的 .npy dtype")),
        })
    }

    /// 单元素字节数。
    fn size(self) -> usize {
        match self {
            Self::F64 | Self::I64 | Self::U64 => 8,
            Self::F32 | Self::I32 | Self::U32 => 4,
            Self::I16 | Self::U16 => 2,
            Self::I8 | Self::U8 | Self::Bool => 1,
        }
    }

    /// 把一个小端或大端的定宽元素读成 f64。
    fn read(self, bytes: &[u8], big_endian: bool) -> f64 {
        let mut acc = 0u64;
        if big_endian {
            for &byte in bytes {
                acc = (acc << 8) | u64::from(byte);
            }
        } else {
            for &byte in bytes.iter().rev() {
                acc = (acc << 8) | u64::from(byte);
            }
        }
        match self {
            Self::F64 => f64::from_bits(acc),
            Self::F32 => f64::from(f32::from_bits(acc as u32)),
            Self::I64 => acc as i64 as f64,
            Self::I32 => f64::from(acc as u32 as i32),
            Self::I16 => f64::from(acc as u16 as i16),
            Self::I8 => f64::from(acc as u8 as i8),
            Self::U64 => acc as f64,
            Self::U32 => f64::from(acc as u32),
            Self::U16 => f64::from(acc as u16),
            Self::U8 => f64::from(acc as u8),
            Self::Bool => f64::from(acc != 0),
        }
    }
}

/// 解析 `descr`（如 `<f8`、`>i4`、`|u1`），返回（类型, 是否大端）。
///
/// `'|'` 只出现在 1 字节类型上，字节序无意义，按小端读；`'='` 按本机序（本家族目标平台全是小端）。
fn parse_descr(descr: &str) -> MathResult<(NumericKind, bool)> {
    let text = descr.trim();
    let mut chars = text.chars();
    let marker = chars.next().ok_or(MathError::Unsupported("descr 为空"))?;
    let code = chars.as_str();
    let big_endian = match marker {
        '<' | '|' | '=' => false,
        '>' => true,
        _ => return Err(MathError::Unsupported("descr 缺少字节序前缀")),
    };
    Ok((NumericKind::parse(code)?, big_endian))
}

/// 解析头部里的 shape 元组文本（如 `(2, 3)`、`()`、`(5,)`）。
fn parse_shape(text: &str) -> MathResult<Vec<usize>> {
    let trimmed = text.trim();
    let open = trimmed
        .find('(')
        .ok_or(MathError::Unsupported("shape 不是元组"))?;
    let close = trimmed
        .rfind(')')
        .ok_or(MathError::Unsupported("shape 不是元组"))?;
    if close < open {
        return Err(MathError::Unsupported("shape 元组格式错误"));
    }
    let mut shape = Vec::new();
    for piece in trimmed[open + 1..close].split(',') {
        let token = piece.trim();
        if token.is_empty() {
            continue;
        }
        let dim: usize = token
            .parse()
            .map_err(|_| MathError::Unsupported("shape 内含非整数"))?;
        shape.push(dim);
    }
    Ok(shape)
}

/// Fortran（列主序）数据 → C（行主序）顺序；只在 `ndim > 1` 时调用。
fn fortran_to_c(column_major: &[f64], shape: &[usize]) -> Vec<f64> {
    let rank = shape.len();
    let mut out = vec![0.0f64; column_major.len()];
    let mut index = vec![0usize; rank];
    for (c_flat, slot) in out.iter_mut().enumerate() {
        let mut remainder = c_flat;
        for dim in (0..rank).rev() {
            index[dim] = remainder % shape[dim];
            remainder /= shape[dim];
        }
        let mut f_flat = 0usize;
        let mut stride = 1usize;
        for dim in 0..rank {
            f_flat += index[dim] * stride;
            stride *= shape[dim];
        }
        *slot = column_major[f_flat];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 按 NumPy 的写法拼一个 `.npy`（测试用的小工具，不对外）。
    fn craft(header: &str, payload: &[u8]) -> Vec<u8> {
        let mut text = header.to_string();
        let base = 10 + text.len() + 1;
        let pad = (ALIGNMENT - base % ALIGNMENT) % ALIGNMENT;
        text.push_str(&" ".repeat(pad));
        text.push('\n');
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.push(1);
        out.push(0);
        out.extend_from_slice(&(text.len() as u16).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn round_trip_2d() {
        let array = Array::from_slice(&[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        let bytes = encode(&array);
        assert_eq!(&bytes[..6], MAGIC.as_slice());
        // 数据段起始位置按 64 字节对齐（NumPy 的 v1.0 写法）
        let header_len = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        assert_eq!((10 + header_len) % ALIGNMENT, 0);
        let back = decode(&bytes).unwrap();
        assert_eq!(back.shape(), &[2, 3]);
        assert_eq!(back.data(), array.data());
    }

    #[test]
    fn round_trip_1d_and_scalar() {
        let vector = Array::vector(vec![1.5, -2.5]);
        assert_eq!(decode(&encode(&vector)).unwrap(), vector);

        let scalar = Array::scalar(42.0);
        let restored = decode(&encode(&scalar)).unwrap();
        assert_eq!(restored.shape(), &[] as &[usize]);
        assert_eq!(restored.data(), &[42.0]);
    }

    #[test]
    fn rejects_foreign_payload() {
        assert!(decode(b"not a npy file").is_err());
        let mut bytes = encode(&Array::vector(vec![1.0]));
        bytes[0] = 0; // 破坏魔数
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn decodes_other_numeric_dtypes_in_both_endians() {
        let header_f4 = "{'descr': '<f4', 'fortran_order': False, 'shape': (3,), }";
        let mut payload = Vec::new();
        for value in [1.5f32, -2.25, 0.0] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        let back = decode(&craft(header_f4, &payload)).unwrap();
        assert_eq!(back.data(), &[1.5, -2.25, 0.0]);

        let header_i32 = "{'descr': '<i4', 'fortran_order': False, 'shape': (3,), }";
        let mut payload = Vec::new();
        for value in [-1i32, 2, 100_000] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        let back = decode(&craft(header_i32, &payload)).unwrap();
        assert_eq!(back.data(), &[-1.0, 2.0, 100_000.0]);

        let header_u16 = "{'descr': '>u2', 'fortran_order': False, 'shape': (2,), }";
        let mut payload = Vec::new();
        for value in [1u16, 65535] {
            payload.extend_from_slice(&value.to_be_bytes());
        }
        let back = decode(&craft(header_u16, &payload)).unwrap();
        assert_eq!(back.data(), &[1.0, 65535.0]);

        let header_bool = "{'descr': '|b1', 'fortran_order': False, 'shape': (3,), }";
        let back = decode(&craft(header_bool, &[0, 1, 2])).unwrap();
        assert_eq!(back.data(), &[0.0, 1.0, 1.0]);

        let header_big_f64 = "{'descr': '>f8', 'fortran_order': False, 'shape': (1,), }";
        let back = decode(&craft(header_big_f64, &1.5f64.to_be_bytes())).unwrap();
        assert_eq!(back.data(), &[1.5]);

        // 复合类型明确拒绝
        let header_complex = "{'descr': '<c8', 'fortran_order': False, 'shape': (1,), }";
        assert!(decode(&craft(header_complex, &[0; 8])).is_err());
    }

    #[test]
    fn decodes_fortran_order_into_c_order() {
        // C 序 [[1, 2, 3], [4, 5, 6]] 的 Fortran 存储是 [1, 4, 2, 5, 3, 6]。
        let header = "{'descr': '<f8', 'fortran_order': True, 'shape': (2, 3), }";
        let mut payload = Vec::new();
        for value in [1.0f64, 4.0, 2.0, 5.0, 3.0, 6.0] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        let back = decode(&craft(header, &payload)).unwrap();
        assert_eq!(back.shape(), &[2, 3]);
        assert_eq!(back.data(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn accepts_double_quoted_header_and_rejects_short_payload() {
        let header = "{\"descr\": \"<f8\", \"fortran_order\": False, \"shape\": (2,)}";
        let mut payload = Vec::new();
        for value in [0.5f64, 0.25] {
            payload.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(
            decode(&craft(header, &payload)).unwrap().data(),
            &[0.5, 0.25]
        );
        // 载荷不足：报 shape 而不是读出垃圾
        assert!(decode(&craft(header, &payload[..12])).is_err());
    }
}
