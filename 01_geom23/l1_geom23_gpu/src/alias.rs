// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：资源内存别名复用：两张不共存的纹理/缓冲共用一块显存（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：alias_resource(a: &Resource, b: &Resource) -> Result<()>
//! 一般用法：帧图优化时把生命周期不重叠的两张 transient 资源指到同一块内存；要求两者尺寸与格式兼容，否则返回错误。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn alias_resource(a: &Resource, b: &Resource) -> Result<()>
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A2 `AliasResource`
