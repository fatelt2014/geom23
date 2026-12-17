// USD 符合性待核：未过契约 §21 三闸
//! 是什么：保存的原子写入序列。
//! 参数和返回：save_atomic；load；backup_path；temp_path；SaveOptions。
//! 一般用法：临时文件写完再改名，顺序不可换。
//! 用在案例：暂无