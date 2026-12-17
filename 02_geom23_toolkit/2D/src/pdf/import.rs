// USD 符合性待核：未过契约 §21 三闸
//! 是什么：PDF 导入。
//! 参数和返回：import(bytes, opts)；read_header；parse_xref；resolve_object；decompress。
//! 一般用法：按 xref 定位对象，FlateDecode 复用 PNG 的 inflate。
//! 用在案例：暂无