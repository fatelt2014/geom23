// USD 符合性待核：未过契约 §21 三闸
//! 是什么：JPEG 导入导出总入口。
//! 参数和返回：能力矩阵与统一分发入口：`decode::{is_jpeg, decode}`（基线 SOF0/SOF1，1/3 分量）；
//!   `encode::{JpegEncodeOptions, encode, encode_with, quality_tables, fdct_8x8, quantize}`（基线 SOF0，3 分量 4:4:4）。
//! 一般用法：不支持算术编码与无损，矩阵里写明；编码质量只改量化表，不改采样因子。
//! 用在案例：暂无

pub mod decode;
pub mod encode;