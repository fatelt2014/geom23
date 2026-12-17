// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编解码基础件：base64（RFC 4648 标准字母表）与 DEFLATE/zlib 解压（RFC 1951/1950）。
//! 参数和返回：base64::{encode, decode}；inflate::{inflate_raw, inflate_zlib}。
//! 一般用法：glTF data URI 用 base64::decode；FBX 压缩属性数组用 inflate_zlib。
//! 用在案例：geom23-demo-model-io
// 收编：2026-12-15 20:10 由 geom23-demo-model-io 候选区 `sdk/` 收入 geom23-core（暂存副本已删）。

pub mod base64;
pub mod inflate;
