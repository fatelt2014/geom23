// USD 符合性待核：未过契约 §21 三闸
//! 是什么：响应体读取：分块读与整体读。
//! 参数和返回：BodyReader 的 content_length、read_into（0 表示结束）；read_all(reader, limit, cancel)。
//! 一般用法：大文件用 read_into 边收边写，小响应直接 read_all 并给上限。
//! 用在案例：暂无
