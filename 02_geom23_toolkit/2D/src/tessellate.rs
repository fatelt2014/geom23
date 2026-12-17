// USD 符合性待核：未过契约 §21 三闸
//! 是什么：顶点三角化（给 GPU 用）。
//! 参数和返回：Vertex2D{pos, uv, color}；tessellate_spans；tessellate_path。
//! 一般用法：GPU 二维路径走它，CPU 画布不需要。
//! 用在案例：暂无