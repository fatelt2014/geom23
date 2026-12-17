// USD 符合性待核：未过契约 §21 三闸
//! 是什么：MIS 权重：光源采样与 BSDF 采样两条路径的合并（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：compute_mis_weight(pdf_a, pdf_b) -> f32
//! 一般用法：功率启发式：w = pdf_a / (pdf_a + pdf_b)；NEE 与 BSDF 采样各乘自己的权重相加，别只顾一边。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn compute_mis_weight(pdf_a: f32, pdf_b: f32) -> f32
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A5 `ComputeMISWeight`
