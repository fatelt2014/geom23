// USD 符合性待核：未过契约 §21 三闸
//! 是什么：布局：约束、样式、节点树与一次求解。
//! 参数和返回：Constraints{min, max}；Style{padding, margin, gap, direction, align, size_hint, flex}；LayoutNode。
//! 一般用法：一帧求解一次，输入尺寸变化才重算。
//! 用在案例：暂无（案例层走 engine::layout）
