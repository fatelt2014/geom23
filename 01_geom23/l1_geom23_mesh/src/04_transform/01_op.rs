//! 变换操作与参考系（`网格.md` §6.2）。
//!
//! 一个 [`TransformOp`] 就是一次「拖拽中的一帧」；结束时由调用方把整段拖拽合成一条撤销记录
//! （`网格.md` §6.2 末条）。

/// 变换参考系。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransformSpace {
    /// 全局坐标（世界轴）。
    #[default]
    Global,
    /// 法线坐标（沿选中元素的平均法线）。
    Normal,
    /// 选择中心的局部坐标。
    Local,
}

/// 一次变换：移动 / 旋转 / 缩放。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransformOp {
    /// 平移，单位米。
    Translate([f64; 3]),
    /// 绕 `axis` 转 `angle_deg` 度，轴心 `pivot`。
    Rotate {
        /// 轴心点。
        pivot: [f64; 3],
        /// 旋转轴（调用方保证归一）。
        axis: [f64; 3],
        /// 角度，角度制（`00_doc/00_契约.md` §2.2）。
        angle_deg: f64,
    },
    /// 以 `pivot` 为中心按轴缩放。
    Scale {
        /// 轴心点。
        pivot: [f64; 3],
        /// 三轴缩放系数。
        factor: [f64; 3],
    },
}

impl TransformOp {
    /// 轴心点：平移没有轴心，返回 `None`。
    #[must_use]
    pub fn pivot(self) -> Option<[f64; 3]> {
        match self {
            Self::Translate(_) => None,
            Self::Rotate { pivot, .. } | Self::Scale { pivot, .. } => Some(pivot),
        }
    }
}

/// 一次变换的结果：被改动的顶点（升序去重）+ 新修订号。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransformResult {
    /// 被改动的顶点编号。
    pub vertices: Vec<u32>,
    /// 变换后的网格修订号。
    pub revision: u64,
}

impl TransformResult {
    /// 没有顶点被改动（空选择时不改网格）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_has_no_pivot_but_rotate_does() {
        assert_eq!(TransformOp::Translate([1.0, 0.0, 0.0]).pivot(), None);
        let rotate = TransformOp::Rotate {
            pivot: [1.0, 2.0, 3.0],
            axis: [0.0, 1.0, 0.0],
            angle_deg: 90.0,
        };
        assert_eq!(rotate.pivot(), Some([1.0, 2.0, 3.0]));
    }

    #[test]
    fn default_space_is_global_and_empty_result_is_empty() {
        assert_eq!(TransformSpace::default(), TransformSpace::Global);
        assert!(TransformResult::default().is_empty());
    }
}
