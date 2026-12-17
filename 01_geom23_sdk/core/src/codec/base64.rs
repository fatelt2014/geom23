// USD 符合性待核：未过契约 §21 三闸
//! 是什么：标准 base64 编解码（RFC 4648 §4：字母表 A-Z a-z 0-9 +/ 与 `=` 填充）。
//! 参数和返回：encode(&[u8]) -> String；decode(&str) -> Result<Vec<u8>, ()>。
//! 一般用法：glTF data URI 内嵌 buffer；decode 忽略空白与 `=`，非法字符返回 Err。
//! 用在案例：geom23-demo-model-io 的 glTF 导入。

// 收编：2026-12-15 20:10 由 geom23-demo-model-io 候选区 `sdk/` 收入 geom23-core。

// 规范：RFC 4648 §4（标准字母表与填充）
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// 编码；每 3 字节一组，末组补 `=`。
pub fn encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(ALPHABET[(b0 >> 2) as usize] as char);
        out.push(ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// 解码；忽略空白与 `=` 填充，非法字符返回 `Err(())`。
pub fn decode(src: &str) -> Result<Vec<u8>, ()> {
    let mut out = Vec::with_capacity(src.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for byte in src.bytes() {
        if byte.is_ascii_whitespace() || byte == b'=' {
            continue;
        }
        let v = ALPHABET.iter().position(|&c| c == byte).ok_or(())? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_lengths() {
        for n in 0..20 {
            let data: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect();
            let s = encode(&data);
            assert_eq!(decode(&s).unwrap(), data, "长度 {n} 的往返应无损");
        }
    }

    #[test]
    fn known_vectors() {
        assert_eq!(encode(b""), "");
        assert_eq!(encode(b"f"), "Zg==");
        assert_eq!(encode(b"fo"), "Zm8=");
        assert_eq!(encode(b"foo"), "Zm9v");
        assert_eq!(decode("Zm9v").unwrap(), b"foo");
        assert!(decode("!!!!").is_err());
    }
}
