// USD 符合性待核：未过契约 §21 三闸
//! 是什么：路径数据模型：MoveTo/LineTo/Quad/Cubic/Close 与填充规则。
//! 参数和返回：enum Verb；Path{verbs, fill_rule}；追加、变换、求界。
//! 一般用法：先建路径再交给填充或描边，不要在绘制时直接拼顶点。
//! 用在案例：暂无