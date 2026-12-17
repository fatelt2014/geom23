// USD 符合性待核：未过契约 §21 三闸
//! **视口三层**：场景层 → 3D 把手层 → UI 覆盖层。顺序即不变量。
//!
//! 为什么要把这件事写成一个类型：三层一旦靠「谁先调谁后调」隐式维持，画面迟早会互相盖住。
//! 典型症状——把手被模型挡住、UI 卡片被下一帧的 3D 整窗重绘吞掉、某个案例「贴完帧又画一遍 3D」
//! 导致双份像素。层序写在类型里、写在 `ORDER` 里，才有地方对着检查。
//!
//! **铁律：UI 覆盖层绝不参与渲染管线。**
//!
//! - 前三件里，`Scene` 与 `Handles` 是**渲染管线内**的两层：都吃相机投影、都进软目标 / 交换链，
//!   区别只在「吃不吃光照」与「挡不挡」。
//! - `Ui` 是**管线之外**的第三层：屏幕空间、由宿主（`geom23_engine` 的窗口 / `demo_ui` 的
//!   `Overlay` / 将来的 egui 或 ArkUI）在拿到 3D 出图**之后**贴上去。
//!   它不是一个渲染 pass，`01_renderer` 不认它、不画它、也不许按它的矩形去「留白」——
//!   一旦 UI 参与管线，就是把「覆盖层」变成「场景的一部分」：换 UI 框架要动渲染器，
//!   渲染器的剔除 / 深度 / 光照也会开始为一块卡片服务。
//!
//! 三层的口径表：
//!
//! | 层 | 谁画 | 相机 | 深度 / 遮挡 | 吃光照 | 在管线内 |
//! |---|---|---|---|---|---|
//! | `Scene` | `01_renderer` 的 CPU / GPU 链 | 投影 + 视锥裁剪 | 正常深度测试 | 是 | 是 |
//! | `Handles` | 同一台渲染器的第二遍（`Plan.handles`） | 投影（屏幕尺寸由 `bake` 按视口高定） | `handles_on_top`：清深度压最上 / 参与深度 | 否（unlit 纯色） | 是 |
//! | `Ui` | 宿主 | **不吃**：屏幕坐标即最终像素 | 不适用（整块覆盖） | 否 | **否** |
//!
//! 两条配套规矩：
//!
//! 1. **只许往上盖，不许回写**：`Scene` → `Handles` → `Ui` 单向。下层不许擦掉上层的像素；
//!    UI 更不许把自己的像素塞回软目标让下一帧的 3D 再叠一次。
//! 2. **换 UI 框架不动渲染器**：egui 换成 ArkUI 时，`Scene` / `Handles` 一条代码都不用改——
//!    这正是把 `Ui` 划到管线外的收益。

/// 视口里的一层。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// 场景层：模型、天空、灯的光照结果（`Plan.items` / `Plan.sky` / `Plan.lights`）。
    Scene,
    /// 3D 把手层：变换把手、选中盒、描边（`Plan.handles`）。
    Handles,
    /// UI 覆盖层：面板、读数卡、按钮。**不在渲染管线内**，由宿主贴。
    Ui,
}

impl Layer {
    /// 这一层是不是渲染管线的一层。
    ///
    /// `Ui` 恒为 `false`：它由宿主在 3D 出图之后贴，渲染器不认它。
    /// 任何「在 `Plan` 里给 UI 留字段 / 在渲染器里给 UI 留矩形」的改法，都会让这条变成 `true`——
    /// 那就是把覆盖层拉进了管线，是本模块开头那条铁律要挡的事。
    pub const fn in_pipeline(self) -> bool {
        !matches!(self, Layer::Ui)
    }

    /// 打印 / 面板 / 审计用的名字（与枚举同名，别造第二套词）。
    pub const fn label(self) -> &'static str {
        match self {
            Layer::Scene => "scene",
            Layer::Handles => "handles",
            Layer::Ui => "ui",
        }
    }
}

/// 从下到上的固定顺序：**场景 → 3D 把手 → UI**。
///
/// 它是常量而不是「各处的调用顺序」：壳、渲染器、宿主三方都对着这一张表，加层只改这里。
pub const ORDER: [Layer; 3] = [Layer::Scene, Layer::Handles, Layer::Ui];

/// 渲染管线内的层（`Scene` / `Handles`），按绘制先后。
///
/// 渲染器只遍历这一份；`Ui` 由宿主在上面贴。
pub const PIPELINE: [Layer; 2] = [Layer::Scene, Layer::Handles];

#[cfg(test)]
mod tests {
    use super::*;

    /// 顺序钉死：场景在最下、UI 在最上。改顺序会让「把手被模型挡住」这类问题复活。
    #[test]
    fn the_layer_order_is_scene_then_handles_then_ui() {
        assert_eq!(ORDER, [Layer::Scene, Layer::Handles, Layer::Ui]);
        assert_eq!(ORDER.len(), 3);
    }

    /// UI 覆盖层**不是**渲染管线的一层：这条一旦变红，说明有人在把 UI 往管里塞。
    #[test]
    fn ui_is_not_part_of_the_render_pipeline() {
        assert!(!Layer::Ui.in_pipeline(), "UI 覆盖层绝不许参与渲染管线");
        assert!(Layer::Scene.in_pipeline());
        assert!(Layer::Handles.in_pipeline());
        assert!(!PIPELINE.contains(&Layer::Ui), "管线批次里不许出现 UI");
        assert_eq!(PIPELINE, [Layer::Scene, Layer::Handles]);
    }
}
