// USD 符合性待核：未过契约 §21 三闸
//! `00_scene::04_sky` —— 天空与背景：一个模型或一个梯度，渲染器不自带。
//!
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §10。
//!
//! 是什么：场景层的**天空模型**。天空的**颜色曲线不在这里**（曲线归 `01_light::SkyLight`，
//!   由 `Lighting::apply` 写进 `geom23_render::Scene::sky` 的天顶 / 地平两色）；本段只把这两色
//!   包成「一个梯度」交给渲染器——`Plan.sky` 画背景像素、`Plan.sky_tint` 当环境光的方向色——
//!   并提供一个采样入口 [`Sky::sample`]（转手 `SkyGradient::color`，**不**在这里写第二份插值公式）。
//! 参数和返回：[`Sky`]（梯度模型）；`Sky::of(&world, tint)` 由场景真值构造，
//!   `Sky::gradient()` / `Sky::tint()` 是交给 `01_renderer` 的两份形状，`Sky::sample(dir)` 取某方向天色。
//! 一般用法：
//!   `let sky = Sky::of(&self.world, light::SKY_TINT_NEUTRAL);`
//!   `Plan { sky: sky.gradient(), sky_tint: Some(sky.tint()), skylight: self.sky_on(), .. }`
//! 用在案例：`03_geom23_demo/usd/example/demo_usd`（USD 规范小案例的天空接入点）。
//! 边界：不持有灯、不算大气（那是 `01_light` + `geom23_render::sky::SkyLight`）、不画像素；
//!   不另存一份「本帧天空快照」——`Sky` 是 `&World` + `tint` 的纯函数结果，用完即弃。

use geom23_core::math::Vec3;
use geom23_render::Scene as World;
use geom23_render::sky::SkyGradient;

/// 天空与背景的模型：一层梯度（天顶色 + 地平色 + 暖调权重）。
///
/// 为什么是枚举而不是直接存 `SkyGradient`：模型可以不止「一个梯度」这一种（将来可能是
/// 一张环境贴图 / 一块纯色底）；枚举把「现在只有梯度」写进类型，加第二种时调用方跟着 `match`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sky {
    /// 梯度（天顶 ↔ 地平插值，再乘暖调）。
    Gradient(SkyGradient),
}

impl Sky {
    /// 由场景天空真值（`Scene::sky()`，即 `01_light::Lighting::apply` 写进 `DomeLight` sidecar 的两色）构造。
    ///
    /// 形状转换只在 `SkyGradient::from_scene` 一处：本函数不拆字段、不改色、不夹限。
    pub fn of(world: &World, tint: f32) -> Self {
        Self::Gradient(SkyGradient::from_scene(world.sky(), tint))
    }

    /// 直接给一个梯度（调用方已经算好梯度时用，例如读天空预设）。
    pub const fn gradient_of(g: SkyGradient) -> Self {
        Self::Gradient(g)
    }

    /// 交给渲染器 `Plan.sky` 的那一份（梯度的唯一出口）。
    pub fn gradient(&self) -> SkyGradient {
        match self {
            Self::Gradient(g) => *g,
        }
    }

    /// 环境项的方向色（`Plan.sky_tint`）：`(天顶, 地平)`。转换归 `SkyGradient::tint()`。
    pub fn tint(&self) -> ([f32; 3], [f32; 3]) {
        self.gradient().tint()
    }

    /// 采样入口：某个视线方向的天色（线性 RGB）。
    ///
    /// 公式只在 `SkyGradient::color` 一处（CPU / GPU 两档共用同一份），本函数只转手。
    pub fn sample(&self, dir: Vec3) -> [f32; 3] {
        self.gradient().color(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(zenith: [f32; 3], horizon: [f32; 3]) -> World {
        let mut world = World::empty();
        world.set_sky(geom23_render::Sky::new(horizon, zenith));
        world
    }

    #[test]
    fn sky_of_reads_the_world_sky_and_keeps_the_tint() {
        let w = world([0.10, 0.20, 0.40], [0.80, 0.70, 0.55]);
        let sky = Sky::of(&w, 0.25);
        let g = SkyGradient::from_scene(w.sky(), 0.25);

        assert_eq!(sky.gradient(), g, "梯度只由 from_scene 一处从场景真值派生");
        assert_eq!(sky.tint(), (w.sky().zenith, w.sky().horizon), "方向色就是天顶 / 地平两色");
        assert!((g.tint - 0.25).abs() < 1e-6, "暖调权重原样带下去");
    }

    #[test]
    fn sample_hands_off_to_the_gradient_curve() {
        let w = world([0.10, 0.20, 0.40], [0.80, 0.70, 0.55]);
        let sky = Sky::of(&w, 0.0);

        // 中性暖调时：正上方 = 天顶色，正前方（up = 0）= 地平色——渐变两端的定义。
        let up = sky.sample(Vec3::Z);
        for k in 0..3 {
            assert!((up[k] - w.sky().zenith[k]).abs() < 1e-6, "天顶方向要落到 zenith：{up:?}");
        }
        let side = sky.sample(Vec3::new(1.0, 0.0, 0.0));
        for k in 0..3 {
            assert!((side[k] - w.sky().horizon[k]).abs() < 1e-6, "地平方向要落到 horizon：{side:?}");
        }
        // 与渲染器读的是同一份实现（不许在 04_sky 里再写一条插值）。
        let dir = Vec3::new(0.3, 0.4, 0.5);
        assert_eq!(sky.sample(dir), sky.gradient().color(dir));
    }
}
