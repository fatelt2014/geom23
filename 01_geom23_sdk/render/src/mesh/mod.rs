// USD 符合性待核：未过契约 §21 三闸
//! 是什么：程序化网格与网格二进制资产编解码（GM2M）。
//! 参数和返回：generate::{MeshData, sphere, sphere_segments}；codec::{encode, decode}；MeshData::{to_bytes, from_bytes}。
//! 一般用法：资产落盘用 sphere(10000) 生成再 to_bytes；读回走 MeshData::from_bytes。
//! 用在案例：geom23-pipeline 的 raytrace_v2 资产
// 收编：2026-12-15 20:14 由 geom23-pipeline V2 候选区收入 geom23-render。

pub mod codec;
pub mod generate;

pub use codec::{decode, encode};
pub use generate::{MeshData, sphere, sphere_segments};
