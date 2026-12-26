//! 变换操作堆栈（`3d场景.md` §5 `XformOps` / §6）：有序的平移 / 旋转 / 缩放 / 矩阵。
//!
//! 顺序与 OpenUSD 的 `xformOpOrder` 一致：**按入栈顺序**作用于点，`reset_stack` 对应
//! `!resetXformStack!`。求值在 [`crate::world`]。

use geom23_contracts::base::{Quat, Vector3};
use geom23_contracts::space::AffineTransform;

/// 一个变换操作。
#[derive(Clone, Debug, PartialEq)]
pub enum XformOp {
    /// `xformOp:translate`。
    Translate(Vector3),
    /// `xformOp:rotateQuat`（四元数，§2.2；显示为欧拉角由 [`crate::world`] 换算）。
    Rotate(Quat),
    /// `xformOp:scale`。
    Scale(Vector3),
    /// `xformOp:transform`（整矩阵）。
    Transform(AffineTransform),
}

impl XformOp {
    /// USD 的属性名。
    #[must_use]
    pub fn usd_name(&self) -> &'static str {
        match self {
            Self::Translate(_) => "xformOp:translate",
            Self::Rotate(_) => "xformOp:rotateQuat",
            Self::Scale(_) => "xformOp:scale",
            Self::Transform(_) => "xformOp:transform",
        }
    }

    /// 是否不起作用（零平移、单位缩放、单位四元数、单位阵）。
    #[must_use]
    pub fn is_identity(&self) -> bool {
        match self {
            Self::Translate(offset) => offset.x == 0.0 && offset.y == 0.0 && offset.z == 0.0,
            Self::Scale(scale) => scale.x == 1.0 && scale.y == 1.0 && scale.z == 1.0,
            Self::Rotate(quat) => quat.w == 1.0 && quat.x == 0.0 && quat.y == 0.0 && quat.z == 0.0,
            Self::Transform(matrix) => *matrix == AffineTransform::IDENTITY,
        }
    }
}

/// 一组有序变换操作。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XformOps {
    /// 操作序列，顺序即应用顺序。
    pub ops: Vec<XformOp>,
    /// 是否重置父级堆栈（`!resetXformStack!`）。
    pub reset_stack: bool,
}

impl XformOps {
    /// 空堆栈。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 由一串操作构造。
    #[must_use]
    pub fn with_ops(ops: Vec<XformOp>) -> Self {
        Self {
            ops,
            reset_stack: false,
        }
    }

    /// 追加一个操作。
    pub fn push(&mut self, op: XformOp) {
        self.ops.push(op);
    }

    /// 操作个数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// 没有操作。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// 清空操作（`reset_stack` 保持不动）。
    pub fn clear(&mut self) {
        self.ops.clear();
    }

    /// 全部操作名，写 `xformOpOrder` 时按这个顺序。
    #[must_use]
    pub fn identifiers(&self) -> Vec<&'static str> {
        self.ops.iter().map(XformOp::usd_name).collect()
    }

    /// 所有操作都不起作用。
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.ops.iter().all(XformOp::is_identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit() -> Vector3 {
        Vector3 {
            x: 1.0,
            y: 1.0,
            z: 1.0,
        }
    }

    #[test]
    fn empty_stack_is_identity() {
        let ops = XformOps::new();
        assert!(ops.is_empty());
        assert!(ops.is_identity());
        assert!(ops.identifiers().is_empty());
    }

    #[test]
    fn push_keeps_order_and_names() {
        let mut ops = XformOps::new();
        ops.push(XformOp::Translate(Vector3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        }));
        ops.push(XformOp::Scale(unit()));
        assert_eq!(ops.len(), 2);
        assert_eq!(
            ops.identifiers(),
            vec!["xformOp:translate", "xformOp:scale"]
        );
        assert!(!ops.is_identity(), "平移 1 不是恒等");
        ops.reset_stack = true;
        assert!(ops.reset_stack);
        ops.clear();
        assert!(ops.is_identity());
        assert!(ops.reset_stack, "清空操作不动 reset_stack");
    }

    #[test]
    fn identity_detection_covers_every_variant() {
        assert!(XformOp::Translate(Vector3 {
            x: 0.0,
            y: 0.0,
            z: 0.0
        })
        .is_identity());
        assert!(XformOp::Scale(unit()).is_identity());
        assert!(XformOp::Rotate(Quat::default()).is_identity());
        assert!(XformOp::Transform(AffineTransform::IDENTITY).is_identity());
        assert!(!XformOp::Transform(AffineTransform::from_rows([
            [2.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]))
        .is_identity());
        assert_eq!(
            XformOp::Rotate(Quat::default()).usd_name(),
            "xformOp:rotateQuat"
        );
        assert_eq!(
            XformOp::Transform(AffineTransform::IDENTITY).usd_name(),
            "xformOp:transform"
        );
    }
}
