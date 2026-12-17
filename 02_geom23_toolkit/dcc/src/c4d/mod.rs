// USD 符合性待核：未过契约 §21 三闸
//! C4D（Cinema 4D）适配器**骨骼框架**（未落地）：与 `blender` 同一套 [`DccAdapter`] 形状。
//! 用户清单里 `c4d` 出现两次，这里只保留一个目录 / 一个适配器（去重）。
//!
//! 以后接 C4D 时在这里实现：
//! - `validate_usda`：Cinema 4D 的 USD 导入口径（Z-up / 单位 / 材质节点映射）；
//! - `import_script`：C4D Python 的 USD 导入脚本；
//! - 原生 `.c4d` 仍不读，只走 `exchange_formats()` 里的交换格式（蓝图 §17）。

use crate::{AdapterReport, DccAdapter, DccError, DccKind};

#[derive(Clone, Copy, Debug, Default)]
pub struct C4d;

impl DccAdapter for C4d {
    fn kind(&self) -> DccKind {
        DccKind::C4d
    }

    fn exchange_formats(&self) -> &'static [&'static str] {
        &["usd", "fbx", "gltf", "obj"]
    }

    fn validate_usda(&self, _text: &str) -> Result<AdapterReport, DccError> {
        Err(DccError::Unsupported(
            DccKind::C4d,
            "USD 口径体检未实现；当前只能经 FBX/glTF/USD 交换后走 3D loader",
        ))
    }

    fn import_script(&self, _path: &str) -> Result<String, DccError> {
        Err(DccError::Unsupported(DccKind::C4d, "C4D 导入脚本未实现"))
    }
}
