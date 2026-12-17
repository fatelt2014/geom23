// USD 符合性待核：未过契约 §21 三闸
//! 是什么：双节拍档位定义与基线表——Interactive（拖拽期）/ Full（静止期），档位参数是数据表一行。
//! 参数和返回：[`Tier`]；[`TierProfile`]；[`TABLE`]；[`baseline`]；[`REV`]。
//! 一般用法：切档就是从 [`TABLE`] 取一行，不在热路径写 `match tier { ... 参数 ... }` 分支。
//! 用在：engine 的渲染档位选择；案例输入节拍驱动 [`super::resolve::Beat`]。

/// 节拍档位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tier {
    /// 交互档：拖拽 / 连续输入期间，降采样、关重阴影，保帧率。
    Interactive,
    /// 完整档：静止后恢复全部质量与采样累积。
    Full,
}

impl Tier {
    /// 表内下标（[`TABLE`] 按这个顺序排）。
    pub fn index(self) -> usize {
        match self {
            Tier::Interactive => 0,
            Tier::Full => 1,
        }
    }
}

/// 一档的渲染参数：数据表一行，切档换一行而不是改代码分支。
#[derive(Clone, Copy, Debug)]
pub struct TierProfile {
    pub tier: Tier,
    /// 阴影分辨率倍数（0 = 本档不开阴影）。
    pub shadow_scale: f32,
    /// 光追 / 抗锯齿采样倍数（0 = 暂停累积）。
    pub sample_scale: f32,
    /// 剔除距离系数（小于 1 更早剔远景）。
    pub cull_factor: f32,
    /// 面板标签。
    pub label: &'static str,
}

/// 档位表版本：表结构 / 默认值变了就 +1，旧覆盖项按版本迁移。
pub const REV: u32 = 1;

/// 连续输入多少帧进交互档（#25 判据：3 帧）。
pub const INTERACTIVE_AFTER_INPUTS: u32 = 3;

/// 静止多少毫秒回完整档（#25 判据：150 ms）。
pub const IDLE_AFTER_MS: u64 = 150;

/// 档位基线表：下标与 [`Tier::index`] 对齐。
pub const TABLE: [TierProfile; 2] = [
    TierProfile {
        tier: Tier::Interactive,
        shadow_scale: 0.0,
        sample_scale: 0.25,
        cull_factor: 0.7,
        label: "interactive",
    },
    TierProfile {
        tier: Tier::Full,
        shadow_scale: 1.0,
        sample_scale: 1.0,
        cull_factor: 1.0,
        label: "full",
    },
];

/// 取一档的基线参数。
pub fn baseline(tier: Tier) -> &'static TierProfile {
    &TABLE[tier.index()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_covers_every_tier() {
        assert_eq!(TABLE.len(), 2);
        for tier in [Tier::Interactive, Tier::Full] {
            assert_eq!(baseline(tier).tier, tier);
        }
    }

    #[test]
    fn interactive_is_cheaper_than_full() {
        let i = baseline(Tier::Interactive);
        let f = baseline(Tier::Full);
        assert!(i.sample_scale <= f.sample_scale);
        assert!(i.shadow_scale <= f.shadow_scale);
        assert!(i.cull_factor <= f.cull_factor);
    }
}
