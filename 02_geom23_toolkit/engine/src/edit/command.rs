// USD 符合性待核：未过契约 §21 三闸
//! 是什么：编辑命令契约——每条修改封装成可回滚的命令，只存差异补丁（before/after），不深拷贝整场景。
//! 参数和返回：[`EditCommand`] trait；现成实现 [`PatchCommand`]。
//! 一般用法：场景侧把改动序列化成目标的 before/after 字节包进 [`PatchCommand`]；apply/revert 由栈驱动。
//! 用在：engine 撤销栈；插件经命令队列提交的修改。

/// 一条可回滚的编辑命令。
///
/// 实现约束：`patch_bytes` 只算这条命令自带的差异数据；命令里不许藏整份场景 / 网格快照。
pub trait EditCommand: 'static {
    /// 菜单 / 历史面板上的名字（"移动 立方体"）。
    fn label(&self) -> &str;

    /// 差异补丁字节数（before + after）；容量控制与面板读数用。
    fn patch_bytes(&self) -> usize;

    /// 正向执行（栈 `redo` / 新提交时调）。
    fn apply(&mut self);

    /// 回退（栈 `undo` 时调）。
    fn revert(&mut self);
}

/// 一条目标对象的差异补丁命令：只存这个目标的前后字节，不持有场景副本。
#[derive(Clone, Debug)]
pub struct PatchCommand {
    label: &'static str,
    /// 被改对象的标识（对象 id / 槽位）。
    target: u32,
    before: Vec<u8>,
    after: Vec<u8>,
    applied: bool,
}

impl PatchCommand {
    /// 包一条差异：`before` 是改前序列化值，`after` 是改后序列化值。
    pub fn new(label: &'static str, target: u32, before: Vec<u8>, after: Vec<u8>) -> Self {
        Self {
            label,
            target,
            before,
            after,
            applied: false,
        }
    }

    pub fn target(&self) -> u32 {
        self.target
    }

    pub fn before(&self) -> &[u8] {
        &self.before
    }

    pub fn after(&self) -> &[u8] {
        &self.after
    }

    pub fn is_applied(&self) -> bool {
        self.applied
    }
}

impl EditCommand for PatchCommand {
    fn label(&self) -> &str {
        self.label
    }

    fn patch_bytes(&self) -> usize {
        self.before.len() + self.after.len()
    }

    fn apply(&mut self) {
        self.applied = true;
    }

    fn revert(&mut self) {
        self.applied = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_command_stores_only_diff_bytes() {
        let mut cmd = PatchCommand::new("移动 立方体", 7, vec![1, 2, 3], vec![4, 5, 6, 7]);
        assert_eq!(cmd.patch_bytes(), 7);
        assert_eq!(cmd.target(), 7);
        assert!(!cmd.is_applied());
        cmd.apply();
        assert!(cmd.is_applied());
        cmd.revert();
        assert!(!cmd.is_applied());
    }
}
