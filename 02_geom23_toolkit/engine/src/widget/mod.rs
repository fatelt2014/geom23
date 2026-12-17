// USD 符合性待核：未过契约 §21 三闸
//! 是什么：引擎层控件门面与自绘控件（不使用 egui 的案例走这里）。
//! 参数和返回：`slider`（转发 `ui::widget::slider`）、`theme`（全项目唯一配色常量）、
//!   `nav`（`< BACK` 返回按钮：版式 / 落笔 / 命中 / 退出）、`groups`（标题 + 按钮组：版式与命中）。
//! 一般用法：案例通过它用控件，不直接依赖 `ui`；颜色一律从 `theme` 取，不写十六进制字面量。
//! 用在案例：早期案例 的面板（主题与返回按钮）、`demo_editmod` 的左侧面板（主题）
//!
//! 为什么这些在引擎而不在案例：主题色、返回按钮、按钮组是**任何案例都要用**的东西。
//! 放在案例里的后果是第二个案例各写一份，然后两边按钮高度差 2 pt、两边「禁用色」不一样，
//! 却没人能说清哪个对。控件只回答「矩形与命中」，点了之后意味什么仍归案例。

pub mod groups;
pub mod nav;
pub mod theme;

pub mod slider {

    /// 滑条控件：只回答「拖到这个 x，值是多少」。
    pub use geom23_ui::widget::slider::Slider;
    /// 按下时记下的拖拽状态（起点 + 每像素步长），由 [`Slider::begin_drag`] 产出。
    pub use geom23_ui::widget::slider::SliderDrag;
    /// 轨道几何：值比例 → 底轨 / 已填段 / 手柄三段矩形，以及指针 x → 比例。
    pub use geom23_ui::widget::slider::SliderTrack;
}
