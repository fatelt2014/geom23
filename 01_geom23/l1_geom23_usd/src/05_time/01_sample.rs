//! 时间采样（`usd.md` §5 `time` §7）。
//!
//! - 对外统一秒；`秒 = timecode / timeCodesPerSecond`，只在边界换算一次（§2.5）；
//! - 采样是「某个时间点上的一条值」，与默认值并存；
//! - 求值（线性 / 保持 / 贝塞尔插值）由 `geom23_anim` 的曲线求值负责，本 crate 只读写。

use geom23_contracts::base::Point3D;
use geom23_math::curve::lerp_point;

use crate::data::AttrData;
use crate::error::{Result, UsdError};
use crate::prim::Prim;
use crate::value::Value;

/// 时间采样的插值方式（USD `interpolation`）。`usd.md` 与契约的 primvar 插值不同义，故与契约 `mesh::Interpolation` 分名。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeInterpolation {
    /// 线性插值（数值类默认）。
    #[default]
    Linear,
    /// 保持上一个采样（`held`，布尔 / token 类）。
    Held,
    /// 贝塞尔（需要切线）。
    Bezier,
}

/// 一条时间采样。
#[derive(Clone, Debug, PartialEq)]
pub struct TimeSample {
    /// 时间，秒。
    pub time: f64,
    /// 该时间点上的值。
    pub value: Value,
}

/// 写入一条采样（时间单位秒）；同一时间点重复写是覆盖，节点或属性类型不符按 `UsdError` 报。
pub fn set(prim: &Prim, attr: &str, time: f64, value: &Value) -> Result<()> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("time::set"))?;
    let mut data = stage.borrow_mut();
    let node = data.prim_mut(prim.path())?;
    let declared = value.type_name();
    let entry = node
        .attrs
        .entry(attr.to_string())
        .or_insert_with(|| AttrData::declared(declared));
    if !entry.type_name.is_empty() && !compatible_type(&entry.type_name, value) {
        return Err(UsdError::TypeMismatch {
            expected: entry.type_name.clone(),
            got: declared.to_string(),
        });
    }
    if entry.type_name.is_empty() {
        entry.type_name = declared.to_string();
    }
    if let Some(existing) = entry.time_samples.iter_mut().find(|(t, _)| *t == time) {
        existing.1 = value.clone();
    } else {
        entry.time_samples.push((time, value.clone()));
    }
    entry
        .time_samples
        // `time` 可能是 NaN（非法输入）：按总序排，保证不 panic。
        .sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(())
}

/// 列出已有采样的时间点（秒，升序）。
pub fn samples(prim: &Prim, attr: &str) -> Result<Vec<f64>> {
    Ok(values(prim, attr)?.into_iter().map(|s| s.time).collect())
}

/// 读出全部采样（时间 + 值）。
pub fn values(prim: &Prim, attr: &str) -> Result<Vec<TimeSample>> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("time::values"))?;
    let data = stage.borrow();
    let entry = data
        .attr(prim.path(), attr)
        .ok_or_else(|| UsdError::NotFound(format!("{}.{attr}", prim.path())))?;
    Ok(entry
        .time_samples
        .iter()
        .map(|(time, value)| TimeSample {
            time: *time,
            value: value.clone(),
        })
        .collect())
}

/// 清除某属性的全部采样（默认值 `value` 保留）。
pub fn clear(prim: &Prim, attr: &str) -> Result<()> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("time::clear"))?;
    stage.borrow_mut().attr_mut(prim.path(), attr)?.time_samples.clear();
    Ok(())
}

/// 某属性的插值方式（没设过就是 USD 默认的线性）。
pub fn interpolation(prim: &Prim, attr: &str) -> Result<TimeInterpolation> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("time::interpolation"))?;
    let data = stage.borrow();
    let entry = data
        .attr(prim.path(), attr)
        .ok_or_else(|| UsdError::NotFound(format!("{}.{attr}", prim.path())))?;
    Ok(entry.interpolation.unwrap_or_default())
}

/// 在给定时间（秒）取值；没有采样时退回默认值。
pub fn eval(prim: &Prim, attr: &str, time: f64) -> Result<Value> {
    let stage = prim
        .shared_stage()
        .ok_or(UsdError::Detached("time::eval"))?;
    let data = stage.borrow();
    let entry = data
        .attr(prim.path(), attr)
        .ok_or_else(|| UsdError::NotFound(format!("{}.{attr}", prim.path())))?;
    eval_attr(entry, time)
}

/// 已有属性声明的 USD 类型与本次采样值是否同源（同名或 USD 的别名写法，如 `xformOp` 的
/// `double3` 与存储变体 `Value::Vec3` 的 `float3`、`point3f`/`normal3f`/`vector3f` 等）。
fn compatible_type(declared: &str, value: &Value) -> bool {
    if declared == value.type_name() {
        return true;
    }
    matches!(
        (declared, value),
        (
            "double2" | "texCoord2f" | "texCoord2d",
            Value::Vec2(_)
        ) | (
            "double3" | "point3f" | "point3d" | "vector3f" | "vector3d" | "normal3f" | "normal3d",
            Value::Vec3(_)
        ) | ("double4", Value::Vec4(_))
            | ("quatf", Value::Quat(_))
            | ("color3d", Value::Color3(_))
            | ("color4d", Value::Color4(_))
    )
}

/// 对一份属性数据求值（[`Attr::get_at`](crate::attr::Attr::get_at) 与 [`eval`] 共用）。
///
/// - 没有采样：退回默认值，默认值也没有就是 `NotFound`；
/// - 采样按时间升序：早于首条取首条，晚于末条取末条；
/// - 落在两条之间：线性插值（可插值的数值类型），`Held` / `Bezier`（无切线）保持前一条；
///   不可插值的非数值类型同样保持前一条。
pub(crate) fn eval_attr(entry: &AttrData, time: f64) -> Result<Value> {
    let samples = &entry.time_samples;
    if samples.is_empty() {
        return entry.value.clone().ok_or_else(|| {
            UsdError::NotFound("属性既没有默认值也没有时间采样".to_string())
        });
    }
    let first = &samples[0];
    if time <= first.0 || samples.len() == 1 {
        return Ok(first.1.clone());
    }
    let last = &samples[samples.len() - 1];
    if time >= last.0 {
        return Ok(last.1.clone());
    }
    let held = entry
        .interpolation
        .is_some_and(|kind| kind != TimeInterpolation::Linear);
    for window in samples.windows(2) {
        let (t0, v0) = &window[0];
        let (t1, v1) = &window[1];
        if time < *t0 || time > *t1 {
            continue;
        }
        if held || (t1 - t0).abs() < f64::EPSILON {
            return Ok(v0.clone());
        }
        let alpha = (time - t0) / (t1 - t0);
        let start = TimeSample {
            time: *t0,
            value: v0.clone(),
        };
        let end = TimeSample {
            time: *t1,
            value: v1.clone(),
        };
        return Ok(start.lerp_value(&end, alpha).unwrap_or_else(|| v0.clone()));
    }
    Ok(last.1.clone())
}

impl TimeSample {
    /// 是否早于另一条采样（便于排序）。
    #[must_use]
    pub fn is_before(&self, other: &Self) -> bool {
        self.time < other.time
    }

    /// 两条采样之间取线性插值（`float` / `double` / `float3`）。
    ///
    /// 只有纯数值能这样算；token / 数组 / 布尔要按 [`TimeInterpolation`] 求值，
    /// 那部分归 `geom23_anim` 的曲线求值（`usd.md` §9），返回 `None` 交给调用方。
    #[must_use]
    pub fn lerp_value(&self, next: &Self, t: f64) -> Option<Value> {
        match (&self.value, &next.value) {
            (Value::Double(lhs), Value::Double(rhs)) => Some(Value::Double(lhs + (rhs - lhs) * t)),
            (Value::Float(lhs), Value::Float(rhs)) => {
                let (lhs, rhs) = (f64::from(*lhs), f64::from(*rhs));
                Some(Value::Float((lhs + (rhs - lhs) * t) as f32))
            }
            (Value::Vec3(lhs), Value::Vec3(rhs)) => {
                let point = lerp_point(
                    Point3D {
                        x: lhs[0],
                        y: lhs[1],
                        z: lhs[2],
                    },
                    Point3D {
                        x: rhs[0],
                        y: rhs[1],
                        z: rhs[2],
                    },
                    t,
                );
                Some(Value::Vec3([point.x, point.y, point.z]))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::SdfPath;

    #[test]
    fn default_interpolation_is_linear() {
        assert_eq!(TimeInterpolation::default(), TimeInterpolation::Linear);
    }

    #[test]
    fn samples_order_by_time() {
        let early = TimeSample {
            time: 0.0,
            value: Value::Double(1.0),
        };
        let late = TimeSample {
            time: 1.0,
            value: Value::Double(2.0),
        };
        assert!(early.is_before(&late));
        assert!(!late.is_before(&early));
    }

    #[test]
    fn numeric_samples_interpolate_and_others_defer() {
        let start = TimeSample {
            time: 0.0,
            value: Value::Vec3([0.0, 0.0, 0.0]),
        };
        let end = TimeSample {
            time: 0.0,
            value: Value::Vec3([2.0, 4.0, 6.0]),
        };
        assert_eq!(
            start.lerp_value(&end, 0.5),
            Some(Value::Vec3([1.0, 2.0, 3.0]))
        );

        let half = TimeSample {
            time: 1.0,
            value: Value::Double(2.0),
        };
        assert_eq!(
            early_double().lerp_value(&half, 0.25),
            Some(Value::Double(1.25))
        );

        let token = TimeSample {
            time: 2.0,
            value: Value::Token("box".to_string()),
        };
        assert_eq!(token.lerp_value(&token, 0.5), None);
    }

    fn early_double() -> TimeSample {
        TimeSample {
            time: 0.0,
            value: Value::Double(1.0),
        }
    }

    use crate::stage::Stage;

    #[test]
    fn samples_can_be_set_read_interpolated_and_cleared() {
        let mut stage = Stage::create().expect("建舞台");
        let prim = stage.define_prim("/World/Cube", "Mesh").expect("建节点");
        let attr = "xformOp:rotateXYZ";
        // 默认值 + 两条采样（秒）。
        prim.attr(attr).set(&Value::Vec3([0.0, 0.0, 0.0])).expect("默认值");
        set(&prim, attr, 0.0, &Value::Vec3([0.0, 0.0, 0.0])).expect("采样 0");
        set(&prim, attr, 3.0, &Value::Vec3([0.0, 90.0, 0.0])).expect("采样 3");
        // 同一时间点覆盖而不新增。
        set(&prim, attr, 3.0, &Value::Vec3([0.0, 120.0, 0.0])).expect("覆盖采样 3");
        assert_eq!(samples(&prim, attr).expect("时间点"), vec![0.0, 3.0]);
        let all = values(&prim, attr).expect("采样值");
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].value, Value::Vec3([0.0, 120.0, 0.0]));
        // 线性插值：1 秒处是 40°。
        assert_eq!(eval(&prim, attr, 1.0).expect("求值"), Value::Vec3([0.0, 40.0, 0.0]));
        // 早于首条 / 晚于末条夹到端点；没有采样时退回默认值。
        assert_eq!(eval(&prim, attr, -1.0).expect("早于首条"), Value::Vec3([0.0, 0.0, 0.0]));
        assert_eq!(eval(&prim, attr, 9.0).expect("晚于末条"), Value::Vec3([0.0, 120.0, 0.0]));
        assert_eq!(interpolation(&prim, attr).expect("插值"), TimeInterpolation::Linear);
        assert_eq!(prim.attr(attr).get_at(1.5).expect("attr.get_at"), Value::Vec3([0.0, 60.0, 0.0]));
        clear(&prim, attr).expect("清采样");
        assert!(samples(&prim, attr).expect("清后时间点").is_empty());
        assert_eq!(eval(&prim, attr, 1.0).expect("退回默认值"), Value::Vec3([0.0, 0.0, 0.0]));
    }

    #[test]
    fn type_mismatch_and_detached_are_reported() {
        let mut stage = Stage::create().expect("建舞台");
        let prim = stage.define_prim("/World/Cube", "Mesh").expect("建节点");
        set(&prim, "xformOp:translate", 0.0, &Value::Vec3([0.0; 3])).expect("首条");
        assert!(matches!(
            set(&prim, "xformOp:translate", 1.0, &Value::Double(1.0)),
            Err(UsdError::TypeMismatch { .. })
        ));
        let detached = Prim::new(SdfPath::root());
        assert!(matches!(
            set(&detached, "xformOp:translate", 0.0, &Value::Vec3([0.0; 3])),
            Err(UsdError::Detached(_))
        ));
        assert!(matches!(
            eval(&detached, "xformOp:translate", 0.0),
            Err(UsdError::Detached(_))
        ));
        assert!(matches!(
            eval(&prim, "xformOp:missing", 0.0),
            Err(UsdError::NotFound(_))
        ));
    }

    #[test]
    fn held_interpolation_keeps_previous_sample() {
        let mut stage = Stage::create().expect("建舞台");
        let prim = stage.define_prim("/World/Cube", "Mesh").expect("建节点");
        set(&prim, "a", 0.0, &Value::Token("box".to_string())).expect("采样 0");
        set(&prim, "a", 2.0, &Value::Token("sphere".to_string())).expect("采样 2");
        // token 不可线性插值：中间保持前一条。
        assert_eq!(eval(&prim, "a", 1.0).expect("求值"), Value::Token("box".to_string()));
        assert_eq!(eval(&prim, "a", 2.0).expect("求值"), Value::Token("sphere".to_string()));
    }
}
