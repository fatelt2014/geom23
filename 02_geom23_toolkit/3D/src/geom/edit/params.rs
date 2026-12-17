// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**操作参数与预算**——`ParamSpec`（面板自动生成滑条）/ `Params`（一次调用的定长值槽）/
//!   `Counts`（应用前算出的结果规模，用来一次到位地 `with_capacity`）。
//! 参数和返回：`ParamSpec::new(key, label, min, max, default)`、`.integer()`；
//!   `Params::from_specs(&[ParamSpec])`、`get(i)`、`set(i, v)`、`with(i, v)`；
//!   `Counts{vertices, faces, edges}`、`Counts::saturating_sub`。
//! 一般用法：`let p = Params::from_specs(spec.params).with(0, 0.15);`
//! 用在案例：`geom23-demo-editmod`（三颗滑条：内插宽度 / 细分格数 / 挤出距离）
//!
//! ## 为什么是 `[f32; 4]` 而不是 `&[f32]`
//!
//! 文档 §5.3 写的是 `Params { values: &[f32] }`——借用当然更省，但 `Params` 要能
//! **跨帧存在**（面板滑条的值活得比一次调用久），带生命周期的结构会把案例的 `Scene`
//! 也拖进生命周期参数里。改成定长 4 槽 + `Copy`：16 字节，栈上传，谁都能存。
//! 参数个数上限 4 是硬限制——超过就是设计问题（一个操作要 5 个参数，说明它该拆）。
//!
//! ## Counts 的用途
//!
//! 「一次 apply 里 `Vec` 扩容 0 次」这条硬指标（§5.1）靠的就是它：操作先算出
//! 结果有多少点/面/边，再 `with_capacity` 一次分配。`Counts` 必须是**纯算术**——
//! 不许在算的过程中建临时 `Vec`，否则预算本身就超预算了。

/// 参数槽上限。
pub const MAX_PARAMS: usize = 4;

/// 一个参数的面板描述 + 取值域。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamSpec {
    /// 稳定的参数键（`"width"` / `"cells"` / `"distance"`），案例拼面板键用。
    pub key: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// 整数参数（细分格数）：面板按整数步进显示，取值时 round。
    pub integer: bool,
}

impl ParamSpec {
    pub const fn new(
        key: &'static str,
        label: &'static str,
        min: f32,
        max: f32,
        default: f32,
    ) -> Self {
        Self {
            key,
            label,
            min,
            max,
            default,
            integer: false,
        }
    }

    pub const fn integer(mut self) -> Self {
        self.integer = true;
        self
    }

    /// 夹到 `[min, max]`，整数参数 `round`。
    pub fn clamp(&self, value: f32) -> f32 {
        if !value.is_finite() {
            return self.default;
        }
        let v = value.clamp(self.min, self.max);
        if self.integer { v.round() } else { v }
    }
}

/// 一次操作调用的参数值。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    values: [f32; MAX_PARAMS],
}

impl Default for Params {
    fn default() -> Self {
        Self {
            values: [0.0; MAX_PARAMS],
        }
    }
}

impl Params {
    pub const fn new(values: [f32; MAX_PARAMS]) -> Self {
        Self { values }
    }

    /// 按参数表取默认值（缺的槽留 0）。
    pub fn from_specs(specs: &[ParamSpec]) -> Self {
        let mut params = Self::default();
        for (i, spec) in specs.iter().take(MAX_PARAMS).enumerate() {
            params.values[i] = spec.default;
        }
        params
    }

    pub fn get(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    /// 按参数表夹好再写（越界/NaN 落到默认值）。
    pub fn set_clamped(&mut self, index: usize, value: f32, specs: &[ParamSpec]) {
        let Some(spec) = specs.get(index) else {
            return;
        };
        if index < MAX_PARAMS {
            self.values[index] = spec.clamp(value);
        }
    }

    pub fn with(mut self, index: usize, value: f32) -> Self {
        if index < MAX_PARAMS {
            self.values[index] = value;
        }
        self
    }

    /// 第 `index` 个参数按参数表取整（细分格数这类）。
    pub fn int(&self, index: usize, specs: &[ParamSpec]) -> u32 {
        let raw = self.get(index);
        let value = match specs.get(index) {
            Some(spec) => spec.clamp(raw),
            None => raw,
        };
        value.max(0.0).round() as u32
    }
}

/// 应用前算出的结果规模：全部是「应用之后」的绝对数量（不是增量）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub vertices: usize,
    pub faces: usize,
    pub edges: usize,
}

impl Counts {
    pub const ZERO: Counts = Counts {
        vertices: 0,
        faces: 0,
        edges: 0,
    };

    pub const fn new(vertices: usize, faces: usize, edges: usize) -> Self {
        Self {
            vertices,
            faces,
            edges,
        }
    }

    /// 面板上的一行读数：`点 8 · 面 6 · 边 12 → 点 9 · 面 9 · 边 16`。
    pub fn delta_text(&self, before: Counts) -> String {
        format!(
            "{} · {} · {} → {} · {} · {}",
            before.vertices, before.faces, before.edges, self.vertices, self.faces, self.edges
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: ParamSpec = ParamSpec::new("width", "内插宽度", 0.001, 1.0, 0.15);
    const CELLS: ParamSpec = ParamSpec::integer(ParamSpec::new("cells", "格数", 1.0, 8.0, 2.0));

    #[test]
    fn from_specs_takes_defaults_and_clamps_out_of_range() {
        let specs = [WIDTH, CELLS];
        let mut p = Params::from_specs(&specs);
        assert_eq!(p.get(0), 0.15);
        assert_eq!(p.get(1), 2.0);
        assert_eq!(p.get(3), 0.0, "没声明的槽是 0");

        p.set_clamped(0, 5.0, &specs);
        assert_eq!(p.get(0), 1.0, "上界夹住");
        p.set_clamped(0, f32::NAN, &specs);
        assert_eq!(p.get(0), 0.15, "NaN 落回默认值");
        p.set_clamped(1, 3.6, &specs);
        assert_eq!(p.get(1), 4.0, "整数参数四舍五入");
        assert_eq!(p.int(1, &specs), 4);
    }

    #[test]
    fn counts_text_reads_before_and_after() {
        let before = Counts::new(8, 6, 12);
        let after = Counts::new(9, 9, 16);
        assert_eq!(after.delta_text(before), "8 · 6 · 12 → 9 · 9 · 16");
    }
}
