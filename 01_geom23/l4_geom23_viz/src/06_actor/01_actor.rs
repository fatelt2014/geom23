//! 角色：引用一个映射（连接由 `pipeline` 记），决定外观与在场景中的位置
//! （`科学数据可视化.md` §4 / §6 / §10）。
//!
//! 角色只管「怎么摆、可不可见、画成面 / 线 / 点」；显示网格由映射生成，
//! 在 `scene3d` 中的节点由 [`crate::scene`] 建立。

use crate::error::{Result, VizError};

/// 表示方式（VTK `SetRepresentation`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Representation {
    /// 面：画面单元（多边形）。
    #[default]
    Surface,
    /// 线框：画多边形的边线。
    Wireframe,
    /// 点：只画顶点。
    Points,
}

impl Representation {
    /// 名称（界面提示与错误信息用）。
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Surface => "surface",
            Self::Wireframe => "wireframe",
            Self::Points => "points",
        }
    }
}

/// 角色：位置、缩放、可见性与表示方式（`科学数据可视化.md` §4「actor」）。
#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    /// 世界位置（米），默认原点。
    pub position: [f64; 3],
    /// 三轴缩放，默认 `[1, 1, 1]`（不得为 0）。
    pub scale: [f64; 3],
    /// 是否可见，默认 `true`。
    pub visible: bool,
    /// 表示方式，默认 [`Representation::Surface`]。
    pub representation: Representation,
}

impl Default for Actor {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            representation: Representation::Surface,
        }
    }
}

impl Actor {
    /// 默认角色（原点、无缩放、可见、画面）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 设位置（链式）。
    #[must_use]
    pub fn with_position(mut self, position: [f64; 3]) -> Self {
        self.position = position;
        self
    }

    /// 设缩放（链式）。
    #[must_use]
    pub fn with_scale(mut self, scale: [f64; 3]) -> Self {
        self.scale = scale;
        self
    }

    /// 设表示方式（链式）。
    #[must_use]
    pub fn with_representation(mut self, representation: Representation) -> Self {
        self.representation = representation;
        self
    }

    /// 设为不可见（链式）。
    #[must_use]
    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }

    /// 校验：位置 / 缩放必须有限，缩放分量不得为 0。
    pub fn validate(&self) -> Result<()> {
        if self.position.iter().any(|v| !v.is_finite()) {
            return Err(VizError::BadDomain("actor: position must be finite"));
        }
        if self.scale.iter().any(|v| !v.is_finite() || *v == 0.0) {
            return Err(VizError::BadDomain(
                "actor: scale must be finite and non-zero",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_actor_sits_at_origin_and_is_visible() {
        let actor = Actor::new();
        assert_eq!(actor.position, [0.0; 3]);
        assert_eq!(actor.scale, [1.0; 3]);
        assert!(actor.visible);
        assert_eq!(actor.representation, Representation::Surface);
        actor.validate().unwrap();
    }

    #[test]
    fn builders_chain() {
        let actor = Actor::new()
            .with_position([1.0, 2.0, 3.0])
            .with_scale([2.0, 2.0, 2.0])
            .with_representation(Representation::Wireframe)
            .hidden();
        assert_eq!(actor.position, [1.0, 2.0, 3.0]);
        assert_eq!(actor.scale, [2.0, 2.0, 2.0]);
        assert!(!actor.visible);
        assert_eq!(actor.representation.label(), "wireframe");
        actor.validate().unwrap();
        assert_eq!(Representation::Points.label(), "points");
    }

    #[test]
    fn bad_position_or_zero_scale_is_rejected() {
        assert!(matches!(
            Actor::new().with_position([f64::NAN, 0.0, 0.0]).validate(),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            Actor::new().with_scale([1.0, 0.0, 1.0]).validate(),
            Err(VizError::BadDomain(_))
        ));
        assert!(matches!(
            Actor::new()
                .with_scale([f64::INFINITY, 1.0, 1.0])
                .validate(),
            Err(VizError::BadDomain(_))
        ));
    }
}
