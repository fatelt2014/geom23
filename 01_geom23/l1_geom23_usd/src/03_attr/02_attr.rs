//! 属性（`usd.md` §5 `attr`）：读写、类型、数组值、连接。
//!
//! 句柄只持有「节点路径 + 属性名 + 共享 stage 数据」，读写都落到同一份数据上。
//! 类型不符返回 [`crate::error::UsdError::TypeMismatch`]，节点/属性不存在返回
//! [`crate::error::UsdError::NotFound`]，游离句柄返回 [`crate::error::UsdError::Detached`]。

use crate::data::StageRef;
use crate::error::{Result, UsdError};
use crate::path::{parse, SdfPath};
use crate::value::Value;

/// 一个属性的句柄。
///
/// 相等与哈希只看「节点路径 + 属性名」。
#[derive(Clone, Debug)]
pub struct Attr {
    prim: SdfPath,
    name: String,
    stage: Option<StageRef>,
}

impl PartialEq for Attr {
    fn eq(&self, other: &Self) -> bool {
        self.prim == other.prim && self.name == other.name
    }
}

impl Eq for Attr {}

impl core::hash::Hash for Attr {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.prim.hash(state);
        self.name.hash(state);
    }
}

impl Attr {
    /// 造一个**游离**句柄（不绑 stage）。
    #[must_use]
    pub fn new(prim: SdfPath, name: impl Into<String>) -> Self {
        Self {
            prim,
            name: name.into(),
            stage: None,
        }
    }

    /// 由节点路径、属性名与共享数据造句柄。
    #[must_use]
    pub(crate) fn bind(prim: SdfPath, name: impl Into<String>, stage: Option<StageRef>) -> Self {
        Self {
            prim,
            name: name.into(),
            stage,
        }
    }

    /// 所属节点路径。
    #[must_use]
    pub fn prim(&self) -> &SdfPath {
        &self.prim
    }

    /// 属性名。
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 是否绑在某个 stage 上。
    #[must_use]
    pub fn is_bound(&self) -> bool {
        self.stage.is_some()
    }

    /// 属性全路径（`/World/Cube.points`）。
    pub fn path(&self) -> Result<SdfPath> {
        parse(&format!("{}.{}", self.prim, self.name))
    }

    /// 属性类型（USD typeName，作者写的原样）。
    pub fn type_name(&self) -> Result<String> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::type_name"))?;
        let data = stage.borrow();
        Ok(data
            .attr(&self.prim, &self.name)
            .map(|attr| attr.type_name.clone())
            .unwrap_or_default())
    }

    /// 读当前时间的值（默认时间）。
    pub fn get(&self) -> Result<Value> {
        let stage = self.stage.as_ref().ok_or(UsdError::Detached("attr::get"))?;
        let data = stage.borrow();
        data.attr(&self.prim, &self.name)
            .and_then(|attr| attr.value.clone())
            .ok_or_else(|| UsdError::NotFound(format!("{}.{}", self.prim, self.name)))
    }

    /// 读指定时间（秒）的值：有采样时按插值方式求值，没有采样则退回默认值。
    pub fn get_at(&self, seconds: f64) -> Result<Value> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::get_at"))?;
        let data = stage.borrow();
        let entry = data
            .attr(&self.prim, &self.name)
            .ok_or_else(|| UsdError::NotFound(format!("{}.{}", self.prim, self.name)))?;
        crate::time_sample::eval_attr(entry, seconds)
    }

    /// 写值（同时成为默认值）；类型不符返回
    /// [`crate::error::UsdError::TypeMismatch`]。
    pub fn set(&self, value: &Value) -> Result<()> {
        let stage = self.stage.as_ref().ok_or(UsdError::Detached("attr::set"))?;
        stage.borrow_mut().set_attr(&self.prim, &self.name, value)?;
        Ok(())
    }

    /// 按指定 USD 类型名写值。
    ///
    /// `set` 只能按值域的存储名落类型（`Vec3Array` → `float3[]`），但 USD 里
    /// `point3f[]` / `normal3f[]` / `texCoord2f[]` 与 `float3[]` / `float2[]` 存储相同、
    /// 类型名不同，且网格属性必须写规范类型名，故留这一条显式指定。
    pub fn set_typed(&self, type_name: &str, value: &Value) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::set_typed"))?;
        let mut data = stage.borrow_mut();
        let node = data.prim_mut(&self.prim)?;
        let attr = node
            .attrs
            .entry(self.name.clone())
            .or_insert_with(|| crate::data::AttrData::declared(type_name));
        attr.type_name = type_name.to_string();
        attr.value = Some(value.clone());
        Ok(())
    }

    /// 是否已有值。
    pub fn has_value(&self) -> Result<bool> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::has_value"))?;
        let data = stage.borrow();
        Ok(data
            .attr(&self.prim, &self.name)
            .is_some_and(|attr| attr.value.is_some()))
    }

    /// 清除值（保留声明与类型）。
    pub fn clear(&self) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::clear"))?;
        stage.borrow_mut().attr_mut(&self.prim, &self.name)?.value = None;
        Ok(())
    }

    /// 是否用户自定义属性（`custom` 元数据）。
    pub fn is_custom(&self) -> Result<bool> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::is_custom"))?;
        let data = stage.borrow();
        Ok(data
            .attr(&self.prim, &self.name)
            .is_some_and(|attr| attr.custom))
    }

    /// 设成 / 取消用户自定义属性。
    pub fn set_custom(&self, custom: bool) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::set_custom"))?;
        stage.borrow_mut().attr_mut(&self.prim, &self.name)?.custom = custom;
        Ok(())
    }

    /// 声明属性（只给类型不给值）；已存在则保留原值。
    pub fn declare(&self, type_name: &str) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::declare"))?;
        let mut data = stage.borrow_mut();
        if data.attr(&self.prim, &self.name).is_some() {
            return Ok(());
        }
        let node = data.prim_mut(&self.prim)?;
        node.attrs.insert(
            self.name.clone(),
            crate::data::AttrData::declared(type_name),
        );
        Ok(())
    }

    /// 该属性的连接来源（shader 输入接线）。
    pub fn connections(&self) -> Result<Vec<SdfPath>> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::connections"))?;
        let data = stage.borrow();
        Ok(data
            .attr(&self.prim, &self.name)
            .map(|attr| attr.connections.clone())
            .unwrap_or_default())
    }

    /// 接到另一个属性的输出上（追加一条连接）。
    pub fn connect_to(&self, source: &SdfPath) -> Result<()> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::connect_to"))?;
        let mut data = stage.borrow_mut();
        let node = data.prim_mut(&self.prim)?;
        let attr = node
            .attrs
            .entry(self.name.clone())
            .or_insert_with(|| crate::data::AttrData::declared(""));
        attr.connections.push(source.clone());
        Ok(())
    }

    /// 本 crate 不建模、原样保留的元数据行（`interpolation = "faceVarying"` 这类）。
    pub fn extra_metadata(&self) -> Result<Vec<String>> {
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::extra_metadata"))?;
        let data = stage.borrow();
        Ok(data
            .attr(&self.prim, &self.name)
            .map(|attr| attr.extra_metadata.clone())
            .unwrap_or_default())
    }

    /// 写一条原样保留的元数据行；同名键（`=` 前那段）先删再加，保证只有一条。
    pub fn set_extra_metadata(&self, line: impl Into<String>) -> Result<()> {
        let line = line.into();
        let key = metadata_key(&line).to_string();
        let stage = self
            .stage
            .as_ref()
            .ok_or(UsdError::Detached("attr::set_extra_metadata"))?;
        let mut data = stage.borrow_mut();
        let node = data.prim_mut(&self.prim)?;
        let attr = node
            .attrs
            .entry(self.name.clone())
            .or_insert_with(|| crate::data::AttrData::declared(""));
        attr.extra_metadata
            .retain(|existing| metadata_key(existing) != key);
        attr.extra_metadata.push(line);
        Ok(())
    }

    /// 取一条元数据的字面量文本（`token` / `string` / 数字都按文本给，去引号与空白）。
    pub fn metadata_token(&self, key: &str) -> Result<Option<String>> {
        for line in self.extra_metadata()? {
            if metadata_key(&line) != key {
                continue;
            }
            let Some((_, raw)) = line.split_once('=') else {
                return Ok(None);
            };
            let text = raw.trim().trim_matches('"').trim();
            return Ok((!text.is_empty()).then(|| text.to_string()));
        }
        Ok(None)
    }
}

/// 元数据行的键（`interpolation = "faceVarying"` → `interpolation`）。
fn metadata_key(line: &str) -> &str {
    line.split_once('=').map_or(line, |(key, _)| key).trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::StageData;

    fn bound_attr(name: &str) -> Attr {
        let data = StageData::new().shared();
        let prim = parse("/World/Cube").unwrap();
        data.borrow_mut().define(&prim, "Mesh");
        Attr::bind(prim, name, Some(data))
    }

    #[test]
    fn handle_carries_prim_and_name() {
        let attr = Attr::new(parse("/World/Cube").unwrap(), "points");
        assert_eq!(attr.name(), "points");
        assert_eq!(attr.prim(), &parse("/World/Cube").unwrap());
        assert_eq!(attr.path().unwrap(), parse("/World/Cube.points").unwrap());
        assert!(!attr.is_bound());
    }

    #[test]
    fn detached_handles_report_clearly() {
        let attr = Attr::new(SdfPath::root(), "size");
        assert!(matches!(attr.get(), Err(UsdError::Detached(_))));
        assert!(matches!(attr.type_name(), Err(UsdError::Detached(_))));
        assert!(matches!(
            attr.set(&Value::Double(1.0)),
            Err(UsdError::Detached(_))
        ));
        assert!(matches!(attr.has_value(), Err(UsdError::Detached(_))));
        assert!(matches!(attr.clear(), Err(UsdError::Detached(_))));
        assert!(matches!(attr.is_custom(), Err(UsdError::Detached(_))));
        assert!(matches!(attr.set_custom(true), Err(UsdError::Detached(_))));
        assert!(matches!(attr.connections(), Err(UsdError::Detached(_))));
        assert!(matches!(
            attr.connect_to(&SdfPath::root()),
            Err(UsdError::Detached(_))
        ));
    }

    #[test]
    fn values_roundtrip_and_types_are_enforced() {
        let attr = bound_attr("size");
        assert!(!attr.has_value().unwrap());
        assert!(matches!(attr.get(), Err(UsdError::NotFound(_))));

        attr.set(&Value::Double(2.0)).unwrap();
        assert_eq!(attr.type_name().unwrap(), "double");
        assert_eq!(attr.get().unwrap(), Value::Double(2.0));
        assert_eq!(attr.get_at(3.0).unwrap(), Value::Double(2.0));
        assert!(attr.has_value().unwrap());
        assert!(matches!(
            attr.set(&Value::Token("big".into())),
            Err(UsdError::TypeMismatch { .. })
        ));

        attr.clear().unwrap();
        assert!(!attr.has_value().unwrap());
        assert_eq!(attr.type_name().unwrap(), "double", "清值不丢声明");
    }

    #[test]
    fn declare_custom_and_connections_work_on_the_shared_data() {
        let attr = bound_attr("inputs:color");
        attr.declare("color3f").unwrap();
        assert_eq!(attr.type_name().unwrap(), "color3f");
        attr.declare("float3").unwrap();
        assert_eq!(attr.type_name().unwrap(), "color3f", "重复声明不改类型");

        assert!(!attr.is_custom().unwrap());
        attr.set_custom(true).unwrap();
        assert!(attr.is_custom().unwrap());

        let shader = parse("/World/Shader").unwrap();
        attr.connect_to(&shader).unwrap();
        assert_eq!(attr.connections().unwrap(), vec![shader]);
    }
}
