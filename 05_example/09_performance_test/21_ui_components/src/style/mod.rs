// 代码风格鸿蒙化
// USD 未涉及：案例样式文件入口——页面尺寸/间距表引用引擎主题 token，不定义主题实现
//! 是什么：`style/` 入口，只再导出样式表 [`style`]。
//! 参数和返回：见 [`style`]。
//! 边界：只有样式数值与取色别名。

// V2 案例侧样式表固定叫 `style/style.rs`（模块名与目录同名），保留该文件分工。
#![allow(clippy::module_inception)]

pub mod style;