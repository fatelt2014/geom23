// USD 符合性待核：未过契约 §21 三闸
//! 是什么：渲染器门面：案例不直接依赖 render。
//! 参数和返回：`pass`（渲染器分层契约：四层名词 / 输入快照 / 插件 trait / 分发器），
//!   以及 `geom23_render::pipeline` 的稳定短名（模式表、渲染器 id、帧结果）。
//! 一般用法：案例按档位选渲染器，不直接 new GPU 对象；渲染器插件按 `pass::Renderer` 实现。
//! 用在案例：3D 案例 的档位切换与四层面板
//!
//! 为什么契约在引擎而不在案例：`00_doc/00_必读/03_geom23 USD 规范.md` 只写了这一套口径。
//! 它挂在案例里时，`demo_min` 想加一层阴影就无处可依——要么抄 1000 行，要么绕开规范自己发明一层。
//! 契约进引擎后，任何案例只提供实现和登记表，不需要再抄「渲染器怎么被调用」。

pub mod pass;

pub use geom23_render::pipeline::{
    RenderFrame, RenderOutcome, RendererId, Renderers, SceneItem, TargetRef, ViewportRenderer,
    POINT_VIEWPORT_RENDERERS,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facade_reexports_the_render_contract() {
        // 案例走这道门能不能拿到「稳定短名 + 扩展点名」两样东西（显示模式不在这里，归渲染器实现）。
        let id = RendererId::from_static("geom23");
        assert_eq!(id.as_str(), "geom23");
        assert_eq!(POINT_VIEWPORT_RENDERERS, "render.viewport_renderers");
    }
}
