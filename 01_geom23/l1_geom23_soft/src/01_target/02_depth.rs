//! 深度目标：CPU 基线的深度测试与写回（`软光栅.md` §3「深度目标」）。
//!
//! 口径：**f32、越大越远、清除值 `+∞`**；`z` 已由调用方做完透视除法（本层不做投影，
//! 投影矩阵归 `geom23_math`）。测试函数只有三档，与 `UsdGeom` / 图形 API 的常见口径一致，
//! 不允许各渲染器自己发明第四档。

use crate::error::SoftError;
use crate::Result;

/// 深度测试方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthTest {
    /// 新深度严格更近才写（默认，等深不重复着色）。
    Less,
    /// 更近或等深都写。
    LessEqual,
    /// 总写（调试、无深度通道的纯色填充）。
    Always,
}

impl DepthTest {
    /// 是否可以写入该深度。
    #[must_use]
    pub fn allows(self, current: f32, candidate: f32) -> bool {
        match self {
            Self::Less => candidate < current,
            Self::LessEqual => candidate <= current,
            Self::Always => true,
        }
    }
}

/// 深度目标。
#[derive(Clone, Debug, PartialEq)]
pub struct DepthTarget {
    width: u32,
    height: u32,
    values: Vec<f32>,
}

impl DepthTarget {
    /// 新建并清成 `+∞`；任一边为 0 返回 [`SoftError::ZeroExtent`]。
    pub fn new(width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(SoftError::ZeroExtent);
        }
        Ok(Self {
            width,
            height,
            values: vec![f32::INFINITY; width as usize * height as usize],
        })
    }

    /// 宽（像素）。
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// 高（像素）。
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// 全部深度值（行主序）。
    #[must_use]
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// 全部深度的可写视图（超采样降采样回填用；长度 `width × height`）。
    #[must_use]
    pub fn values_mut(&mut self) -> &mut [f32] {
        &mut self.values
    }

    /// 整屏填同一个深度。
    pub fn clear(&mut self, depth: f32) {
        self.values.fill(depth);
    }

    /// 读一个深度值。
    #[must_use]
    pub fn get(&self, x: u32, y: u32) -> Option<f32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some(self.values[(y as usize * self.width as usize) + x as usize])
    }

    /// 按测试方式尝试写入；写入返回 `true`，被测试挡下返回 `false`。
    ///
    /// 越界一律返回 `false`（光栅化循环里像素先裁过，走到这里说明裁得不对，
    /// 但不能因此 panic 掉一整帧）。
    pub fn test_and_write(&mut self, x: u32, y: u32, depth: f32, test: DepthTest) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let index = (y as usize * self.width as usize) + x as usize;
        if test.allows(self.values[index], depth) {
            self.values[index] = depth;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_starts_at_positive_infinity() {
        let target = DepthTarget::new(2, 2).unwrap();
        assert_eq!(target.get(1, 1), Some(f32::INFINITY));
        assert!(target.get(2, 0).is_none());
        assert_eq!(DepthTarget::new(0, 1).unwrap_err(), SoftError::ZeroExtent);
    }

    #[test]
    fn near_wins_and_far_is_rejected() {
        let mut target = DepthTarget::new(1, 1).unwrap();
        assert!(target.test_and_write(0, 0, 0.5, DepthTest::LessEqual));
        assert!(
            !target.test_and_write(0, 0, 0.75, DepthTest::LessEqual),
            "远的挡住"
        );
        assert!(target.test_and_write(0, 0, 0.25, DepthTest::LessEqual));
        assert_eq!(target.get(0, 0), Some(0.25));
    }

    #[test]
    fn equal_depth_depends_on_the_test_mode() {
        let mut target = DepthTarget::new(1, 1).unwrap();
        target.test_and_write(0, 0, 0.5, DepthTest::Less);
        assert!(
            !target.test_and_write(0, 0, 0.5, DepthTest::Less),
            "等深不写"
        );
        assert!(
            target.test_and_write(0, 0, 0.5, DepthTest::LessEqual),
            "等深可写"
        );
        assert!(
            target.test_and_write(0, 0, 9.0, DepthTest::Always),
            "Always 总写"
        );
    }

    #[test]
    fn out_of_range_write_is_false_not_a_panic() {
        let mut target = DepthTarget::new(1, 1).unwrap();
        assert!(!target.test_and_write(5, 5, 0.1, DepthTest::Always));
        target.clear(1.0);
        assert_eq!(target.values(), &[1.0]);
    }
}
