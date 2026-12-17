// USD 符合性待核：未过契约 §21 三闸
//! 是什么：面表示与法线、中心、面积。
//! 参数和返回：Face 枚举；vertex_count；normal（Newell）；centroid；area。
//! 一般用法：多边形法线用 Newell，不要只用前三个点。
//! 用在案例：暂无