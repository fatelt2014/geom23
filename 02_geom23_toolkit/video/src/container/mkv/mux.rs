// USD 符合性待核：未过契约 §21 三闸
//! 是什么：MKV 封装。
//! 参数和返回：create(opts)；write_element；write_vint；encode_block。
//! 一般用法：写变长整数时固定字节数，便于回填长度。
//! 用在案例：暂无