// USD 符合性待核：未过契约 §21 三闸
//! `usdz`（zip）归档读写：读取支持 stored(0) / deflate(8)，写入用 stored(0)。
//! 安全（§25.5.5 / §25.5.6）：拒绝 `..`、绝对路径、盘符、符号链接条目；
//! 条目数 ≤ `limits.zip_entries`、单条目压缩比 ≤ `limits.zip_ratio`、总解压 ≤ 4 GB。

use crate::IoError;
use geom23_core::codec::inflate::inflate_raw;
use geom23_usd::Limits;

/// 总解压字节上限：4 GB（§25.5.6）。
const TOTAL_UNCOMPRESSED_CAP: u64 = 4 * 1024 * 1024 * 1024;

fn rd_u16(b: &[u8], off: usize) -> Result<u16, IoError> {
    let s = b
        .get(off..off + 2)
        .ok_or_else(|| IoError::new("usd.err.security.zip", "truncated zip header"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn rd_u32(b: &[u8], off: usize) -> Result<u32, IoError> {
    let s = b
        .get(off..off + 4)
        .ok_or_else(|| IoError::new("usd.err.security.zip", "truncated zip header"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn validate_entry_name(name: &str) -> Result<(), IoError> {
    let bad = |msg: &str| Err(IoError::new("usd.err.security.zip", msg));
    if name.is_empty() || name.contains('\0') {
        return bad("empty or NUL zip entry name");
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return bad("absolute zip entry name rejected");
    }
    if name.contains(':') {
        return bad("drive-letter or scheme in zip entry name rejected");
    }
    if name.split(['/', '\\']).any(|seg| seg == "..") {
        return bad("zip slip: `..` segment rejected");
    }
    Ok(())
}

/// 读 zip：返回 `(name, bytes)` 列表（按中央目录顺序，目录条目跳过）。
pub fn read(bytes: &[u8], limits: &Limits) -> Result<Vec<(String, Vec<u8>)>, IoError> {
    if bytes.len() < 22 {
        return Err(IoError::new("usd.err.security.zip", "file too small for zip"));
    }
    // 找 End of Central Directory（从尾部往前，最多 64KB 注释）。
    let min_start = bytes.len().saturating_sub(22 + 65535);
    let mut eocd = None;
    let mut i = bytes.len() - 22;
    loop {
        if bytes[i] == 0x50
            && bytes[i + 1] == 0x4b
            && bytes[i + 2] == 0x05
            && bytes[i + 3] == 0x06
        {
            eocd = Some(i);
            break;
        }
        if i == min_start {
            break;
        }
        i -= 1;
    }
    let eocd = eocd.ok_or_else(|| IoError::new("usd.err.security.zip", "zip EOCD not found"))?;
    let total_entries = rd_u16(bytes, eocd + 10)? as usize;
    if total_entries > limits.zip_entries {
        return Err(IoError::new(
            "usd.err.security.zip",
            format!("zip entry count {total_entries} exceeds limit {}", limits.zip_entries),
        ));
    }
    let cd_size = rd_u32(bytes, eocd + 12)? as usize;
    let cd_off = rd_u32(bytes, eocd + 16)? as usize;
    if cd_off.checked_add(cd_size).is_none_or(|end| end > bytes.len()) {
        return Err(IoError::new("usd.err.security.zip", "central directory out of bounds"));
    }
    let mut out = Vec::new();
    let mut total_uncomp: u64 = 0;
    let mut p = cd_off;
    for _ in 0..total_entries {
        if rd_u32(bytes, p)? != 0x0201_4b50 {
            return Err(IoError::new("usd.err.security.zip", "bad central directory signature"));
        }
        let flags = rd_u16(bytes, p + 8)?;
        let method = rd_u16(bytes, p + 10)?;
        let comp_size = rd_u32(bytes, p + 20)? as u64;
        let uncomp_size = rd_u32(bytes, p + 24)? as u64;
        let name_len = rd_u16(bytes, p + 28)? as usize;
        let extra_len = rd_u16(bytes, p + 30)? as usize;
        let comment_len = rd_u16(bytes, p + 32)? as usize;
        let ext_attr = rd_u32(bytes, p + 38)?;
        let local_off = rd_u32(bytes, p + 42)? as usize;
        let name_bytes = bytes
            .get(p + 46..p + 46 + name_len)
            .ok_or_else(|| IoError::new("usd.err.security.zip", "truncated entry name"))?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| IoError::new("usd.err.security.value", "zip entry name is not UTF-8"))?
            .to_string();
        p = p + 46 + name_len + extra_len + comment_len;
        if flags & 1 != 0 {
            return Err(IoError::new("usd.err.security.zip", "encrypted zip entry rejected"));
        }
        validate_entry_name(&name)?;
        // 符号链接（Unix mode S_IFLNK）：拒绝。
        if (ext_attr >> 16) & 0xF000 == 0xA000 {
            return Err(IoError::new("usd.err.security.zip", "symlink zip entry rejected"));
        }
        if name.ends_with('/') {
            continue;
        }
        // 压缩比（防 zip bomb）。
        if uncomp_size > 0 {
            if comp_size == 0 || uncomp_size / comp_size.max(1) > limits.zip_ratio as u64 {
                return Err(IoError::new(
                    "usd.err.security.zip",
                    format!("zip entry `{name}` compression ratio exceeds {}", limits.zip_ratio),
                ));
            }
        }
        total_uncomp = total_uncomp.saturating_add(uncomp_size);
        if total_uncomp > TOTAL_UNCOMPRESSED_CAP {
            return Err(IoError::new("usd.err.security.zip", "zip total uncompressed size exceeds 4 GB"));
        }
        // 本地文件头。
        if rd_u32(bytes, local_off)? != 0x0403_4b50 {
            return Err(IoError::new("usd.err.security.zip", "bad local file header signature"));
        }
        let ln = rd_u16(bytes, local_off + 26)? as usize;
        let le = rd_u16(bytes, local_off + 28)? as usize;
        let data_start = local_off + 30 + ln + le;
        let data_end = data_start
            .checked_add(comp_size as usize)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| IoError::new("usd.err.security.zip", "entry data out of bounds"))?;
        let data = &bytes[data_start..data_end];
        let decoded = match method {
            0 => data.to_vec(),
            8 => inflate_raw(data, uncomp_size as usize)
                .map_err(|e| IoError::new("usd.err.security.zip", format!("zip inflate failed: {e}")))?,
            other => {
                return Err(IoError::new(
                    "usd.err.security.zip",
                    format!("unsupported zip compression method {other}"),
                ));
            }
        };
        if decoded.len() as u64 != uncomp_size {
            return Err(IoError::new(
                "usd.err.security.zip",
                format!(
                    "entry `{name}` declared {uncomp_size} bytes but decoded {}",
                    decoded.len()
                ),
            ));
        }
        out.push((name, decoded));
    }
    Ok(out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// 写 zip（stored，method 0）。用于生成 `usdz`（内含单个 `.usda`）。
pub fn write(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, IoError> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in entries {
        validate_entry_name(name)?;
        let name_b = name.as_bytes();
        let crc = crc32(data);
        let local_off = out.len() as u32;
        let size = data.len() as u32;
        // local file header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method = stored
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_b);
        out.extend_from_slice(data);

        // central directory entry
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attr
        central.extend_from_slice(&0u32.to_le_bytes()); // external attr
        central.extend_from_slice(&local_off.to_le_bytes());
        central.extend_from_slice(name_b);
    }
    let cd_off = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    Ok(out)
}

/// 从 zip 字节里找出主 `.usda` 层：优先名字以 `.usda` 结尾的最小路径。
pub fn find_usda_entry(entries: &[(String, Vec<u8>)]) -> Option<&(String, Vec<u8>)> {
    let mut usda: Vec<&(String, Vec<u8>)> = entries
        .iter()
        .filter(|(n, _)| n.to_ascii_lowercase().ends_with(".usda"))
        .collect();
    usda.sort_by_key(|(n, _)| (n.len(), n.clone()));
    usda.into_iter().next()
}
