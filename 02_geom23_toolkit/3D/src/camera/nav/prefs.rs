// USD 符合性待核：未过契约 §21 三闸
//! 是什么：视窗操作的**方向偏好**——旋转（水平 / 上下）、平移（水平 / 上下）、缩放，每一轴一档。
//! 参数和返回：`NavPrefs` 五个字段，全是 `Sense` / `VerticalDrag`；`sign()` 给 `±1`。
//! 一般用法：相机段持有一份，用户改配置时整体换掉；计算处只乘一次符号。
//! 用在案例：`00_scene/02_camera::Rig` 与 `3D::camera::controller` 共用这一份。
//!
//! 为什么要有它：**各家软件的方向约定本来就不一样**。3ds Max / Maya / Unity / Blender /
//! 各家 CAD 的「上下拖是往前还是往后」「滚轮向前是靠近还是远离」分成几派，而且同一个软件
//! 改版也可能改。钉死任何一方都等于替用户做了决定，所以这些方向一律是**参数**：
//! 默认档给一个最常见的口味，谁觉得别扭就翻一次，翻的是配置，不是源码。

use super::orbit::VerticalDrag;

/// 某一个轴的方向：正向（默认）或反向。
///
/// 名字故意用「正向 / 反向」而不是「对 / 错」：这里没有对错，只有习惯。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sense {
    /// 正向：与 `11` / `40` 记的默认口径一致。
    #[default]
    Natural,
    /// 反向：整个轴取反，其他一切不变。
    Inverted,
}

impl Sense {
    /// 乘进增量里的符号：`±1`。
    pub const fn sign(self) -> f32 {
        match self {
            Sense::Natural => 1.0,
            Sense::Inverted => -1.0,
        }
    }

    /// 另一档。
    pub const fn flipped(self) -> Self {
        match self {
            Sense::Natural => Sense::Inverted,
            Sense::Inverted => Sense::Natural,
        }
    }

    /// 读数用（日志 / 面板）。
    pub const fn label(self) -> &'static str {
        match self {
            Sense::Natural => "正向",
            Sense::Inverted => "反向",
        }
    }
}

/// 一套视窗操作的方向偏好。**整体进出**：面板 / 配置文件只跟这一个结构体打交道，
/// 不散成五个 `bool` 参数到处传（散开之后每加一轴就要改所有签名）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavPrefs {
    /// 水平旋转：左拖时场景往哪边转。
    ///
    /// `Natural` = 沿 `-Y` 方向转（`yaw -= dx` 的默认口径）。
    pub yaw: Sense,
    /// 上下旋转：`UpLowersCamera`（往上拖 = 向后旋转）= 默认；另一档是 `UpRaisesCamera`。
    pub vertical: VerticalDrag,
    /// 平移水平轴：`Natural` = 「抓住画面拖」，画面跟手走。
    pub pan_x: Sense,
    /// 平移上下轴：`Natural` = 往下拖，画面跟着往下走。
    pub pan_y: Sense,
    /// 缩放：`Natural` = 滚轮向前 = 靠近。
    pub zoom: Sense,
}

impl Default for NavPrefs {
    fn default() -> Self {
        Self {
            yaw: Sense::Natural,
            vertical: VerticalDrag::default(),
            pan_x: Sense::Natural,
            pan_y: Sense::Natural,
            zoom: Sense::Natural,
        }
    }
}

impl NavPrefs {
    /// 全默认档（写 `NavPrefs::default()` 太长时用）。
    pub const NATURAL: NavPrefs = NavPrefs {
        yaw: Sense::Natural,
        vertical: VerticalDrag::UpLowersCamera,
        pan_x: Sense::Natural,
        pan_y: Sense::Natural,
        zoom: Sense::Natural,
    };

    /// 每一轴都翻过来（「我全都不习惯」时的快捷档，也方便测试）。
    pub const fn all_flipped(self) -> Self {
        Self {
            yaw: self.yaw.flipped(),
            vertical: self.vertical.flipped(),
            pan_x: self.pan_x.flipped(),
            pan_y: self.pan_y.flipped(),
            zoom: self.zoom.flipped(),
        }
    }

    /// 一行读数：日志 / 面板 / 验收用（顺序固定：旋转 / 上下 / 平移 / 缩放）。
    pub fn summary(self) -> String {
        format!(
            "水平旋转 {} · 上下旋转 {} · 平移({}, {}) · 缩放 {}",
            self.yaw.label(),
            self.vertical.label(),
            self.pan_x.label(),
            self.pan_y.label(),
            self.zoom.label()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_all_natural() {
        let p = NavPrefs::default();
        assert_eq!(p, NavPrefs::NATURAL);
        assert_eq!(p.yaw.sign(), 1.0);
        assert_eq!(p.vertical, VerticalDrag::UpLowersCamera);
        assert_eq!(p.zoom.sign(), 1.0);
    }

    #[test]
    fn flipping_twice_returns_to_default() {
        let p = NavPrefs::default();
        assert_eq!(p.all_flipped().all_flipped(), p);
        assert_eq!(Sense::Natural.flipped(), Sense::Inverted);
        assert_eq!(Sense::Inverted.sign(), -1.0);
    }

    #[test]
    fn summary_names_every_axis() {
        let text = NavPrefs::default().all_flipped().summary();
        assert!(text.contains("水平旋转"), "{text}");
        assert!(text.contains("上下旋转"), "{text}");
        assert!(text.contains("平移"), "{text}");
        assert!(text.contains("缩放"), "{text}");
        assert!(text.contains("反向"), "{text}");
    }
}
