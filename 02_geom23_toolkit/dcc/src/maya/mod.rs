// USD 符合性待核：未过契约 §21 三闸
//! Maya 适配器**骨骼框架**（未落地）：与 `blender` 同一套 [`DccAdapter`] 形状，
//! 所有入口明确返回 [`DccError::Unsupported`]，绝不返回一份「看着通过」的空报告。
//!
//! 以后接 Maya 时在这里实现：
//! - `validate_usda`：Maya 的 USD 导入口径（`upAxis` / `UsdPreviewSurface` / `Maya:...` 私有属性）；
//! - `import_script`：MEL / Python for Maya 的 `usdImport` 脚本；
//! - 原生 `.ma` / `.mb` 仍不读（蓝图 §17 留空项），只走 `exchange_formats()` 里的交换格式。

use crate::{AdapterReport, DccAdapter, DccError, DccKind};

#[derive(Clone, Copy, Debug, Default)]
pub struct Maya;

impl DccAdapter for Maya {
    fn kind(&self) -> DccKind {
        DccKind::Maya
    }

    fn exchange_formats(&self) -> &'static [&'static str] {
        &["usd", "fbx", "gltf", "obj"]
    }

    fn validate_usda(&self, _text: &str) -> Result<AdapterReport, DccError> {
        Err(DccError::Unsupported(
            DccKind::Maya,
            "USD 口径体检未实现；当前只能经 FBX/glTF/USD 交换后走 3D loader",
        ))
    }

    fn import_script(&self, _path: &str) -> Result<String, DccError> {
        Err(DccError::Unsupported(DccKind::Maya, "Maya 导入脚本未实现"))
    }
}
