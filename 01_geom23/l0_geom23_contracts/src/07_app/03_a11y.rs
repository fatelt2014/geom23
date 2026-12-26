//! 无障碍契约（Provisional，`00_doc/00_契约.md` §6 应用）。
//!
//! 要点：无障碍节点树。节点角色命名对齐平台（鸿蒙 / Windows）后收敛。

/// 节点角色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum A11yRole {
    /// 通用容器。
    Group,
    /// 按钮。
    Button,
    /// 文本。
    Text,
    /// 滑动条。
    Slider,
    /// 输入框。
    Input,
}

/// 无障碍节点。
#[derive(Clone, Debug, PartialEq)]
pub struct A11yNode {
    /// 角色。
    pub role: A11yRole,
    /// 供朗读的标签。
    pub label: String,
    /// 子节点。
    pub children: Vec<A11yNode>,
}
