//! 笔刷（`网格.md` §8）：半径、力度、衰减、八种类别。
//!
//! 笔刷本身只描述参数；落点求值在 [`crate::sculpt::SculptSession::stroke`]。

/// 笔刷衰减曲线。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Falloff {
    /// 平滑衰减（S 形，Blender 默认口径）。
    #[default]
    Smooth,
    /// 线性衰减。
    Linear,
    /// 不衰减（整圈同力度）。
    Constant,
    /// 中心尖、边缘衰减快。
    Sharp,
    /// 球面衰减（按距离在球内的余弦）。
    Sphere,
}

/// 雕刻操作类别（`网格.md` §8 表）。
///
/// 注意与契约 `experimental::brush::BrushKind` 区分：后者是 2D 绘画笔刷类别
/// （Paint/Erase/Smudge/Sculpt 四态），本枚举是三维雕刻的八种操作。二者语义不同，
/// 按 `00_契约.md` §10-12「一个名词一处定义」改名为 [`SculptKind`]，不做 `pub use`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SculptKind {
    /// 沿法线推起或压入。
    #[default]
    Draw,
    /// 沿各自法线推开。
    Inflate,
    /// 抹平起伏。
    Smooth,
    /// 抓住一块区域拖动。
    Grab,
    /// 向笔刷中心收拢。
    Pinch,
    /// 压平到接触面的高度。
    Flatten,
    /// 捏出尖锐的棱。
    Crease,
    /// 绕笔刷中心旋转。
    Twist,
}

/// 一笔的笔刷参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SculptBrush {
    /// 半径，单位米。
    pub radius: f64,
    /// 力度（正负决定推起 / 压入）。
    pub strength: f64,
    /// 衰减曲线。
    pub falloff: Falloff,
    /// 雕刻操作类别。
    pub kind: SculptKind,
}

impl Default for SculptBrush {
    fn default() -> Self {
        Self {
            radius: 0.1,
            strength: 0.5,
            falloff: Falloff::Smooth,
            kind: SculptKind::Draw,
        }
    }
}

impl SculptBrush {
    /// 参数是否可用（半径与力度有限、半径为正）。
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.radius.is_finite() && self.radius > 0.0 && self.strength.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_a_valid_draw_brush() {
        let brush = SculptBrush::default();
        assert_eq!(brush.kind, SculptKind::Draw);
        assert_eq!(brush.falloff, Falloff::Smooth);
        assert!(brush.is_valid());
    }

    #[test]
    fn invalid_radius_is_rejected() {
        let brush = SculptBrush {
            radius: 0.0,
            ..SculptBrush::default()
        };
        assert!(!brush.is_valid());
        let brush = SculptBrush {
            radius: f64::NAN,
            ..SculptBrush::default()
        };
        assert!(!brush.is_valid());
    }
}
