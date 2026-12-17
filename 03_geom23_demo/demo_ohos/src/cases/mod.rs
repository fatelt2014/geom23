// USD 符合性待核：未过契约 §21 三闸
//! 案例集合：一个案例一个文件夹。
//!
//! 与 Windows 侧保持一致的组织方式（那边是 `examples/<案例>/main.rs`），
//! 鸿蒙侧因为产物是 cdylib、没有 `main`，所以案例做成「一个模块 + 一个导出函数」。

pub mod hello_window;
