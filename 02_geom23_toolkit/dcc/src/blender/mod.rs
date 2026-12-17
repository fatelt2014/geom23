// USD 符合性待核：未过契约 §21 三闸
//! Blender 适配器（**已落地**）：导出 USDA 后先做 [`validate`] 的口径体检，再按需生成
//! [`script::import_script`] 的 `bpy` 导入脚本。
//!
//! 与本仓其它部分的分工：几何 / 材质 / 相机 / 灯的真值在 `geom23_usd::Stage`；
//! `geom23_usd_io::usda::export` 负责写成 USDA；本模块只回答「Blender 能不能读、怎么读」。
//! 体检项对应的写法约束已固化在 `usd_io` 的 writer 里（绑定元数据、shader 输出、输入类型）。

use crate::{AdapterReport, DccAdapter, DccError, DccKind};

pub mod script;
pub mod validate;

#[derive(Clone, Copy, Debug, Default)]
pub struct Blender;

impl DccAdapter for Blender {
    fn kind(&self) -> DccKind {
        DccKind::Blender
    }

    /// 蓝图 §17：不读 `.blend`，只走交换格式；本适配器体检的是其中的 USD 一路。
    fn exchange_formats(&self) -> &'static [&'static str] {
        &["usd", "fbx", "gltf", "obj"]
    }

    fn validate_usda(&self, text: &str) -> Result<AdapterReport, DccError> {
        Ok(validate::validate_usda(text))
    }

    fn import_script(&self, path: &str) -> Result<String, DccError> {
        Ok(script::import_script(path))
    }
}
