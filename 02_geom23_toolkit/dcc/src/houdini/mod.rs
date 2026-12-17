// USD 符合性待核：未过契约 §21 三闸
//! Houdini 适配器**骨骼框架**（未落地）：与 `blender` 同一套 [`DccAdapter`] 形状。
//!
//! 以后接 Houdini 时在这里实现：
//! - `validate_usda`：Houdini Solaris / LOP 的 USD 口径（upAxis / 单位 / 材质与 primvar）；
//! - `import_script`：Houdini Python (hou) 的 USD 导入脚本；
//! - 原生 `.hip` 仍不读，只走 `exchange_formats()` 里的交换格式（蓝图 §17）。

use crate::{AdapterReport, DccAdapter, DccError, DccKind};

#[derive(Clone, Copy, Debug, Default)]
pub struct Houdini;

impl DccAdapter for Houdini {
    fn kind(&self) -> DccKind {
        DccKind::Houdini
    }

    fn exchange_formats(&self) -> &'static [&'static str] {
        &["usd", "fbx", "gltf", "obj"]
    }

    fn validate_usda(&self, _text: &str) -> Result<AdapterReport, DccError> {
        Err(DccError::Unsupported(
            DccKind::Houdini,
            "USD 口径体检未实现；当前只能经 FBX/glTF/USD 交换后走 3D loader",
        ))
    }

    fn import_script(&self, _path: &str) -> Result<String, DccError> {
        Err(DccError::Unsupported(DccKind::Houdini, "Houdini 导入脚本未实现"))
    }
}
