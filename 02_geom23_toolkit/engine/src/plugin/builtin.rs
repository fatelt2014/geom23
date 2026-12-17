// USD 符合性待核：未过契约 §21 三闸
//! 是什么：内置静态插件列表。
//! 参数和返回：static_plugins() 返回内置插件。
//! 一般用法：静态插件与动态插件共用同一契约。
//! 用在案例：暂无

use super::manifest::{Manifest, PluginId};
use super::trait_def::{Plugin, PluginError};

// Toolkit-engine：内置插件清单（今天为空）与「必装三项」校验。

/// 必装三项：窗口、GPU 设备、撤销栈。**这个清单必须短**——越长说明内核漏得越多。
pub const REQUIRED: &[PluginId] = &[
    PluginId::from_static("geom23.platform"),
    PluginId::from_static("geom23.gpu.device"),
    PluginId::from_static("geom23.edit.history"),
];

/// 内置插件清单。
///
/// 一项都没有：现有模块（renderer / project / edit）还没改造成 `Plugin` 实现。
/// 等第一条改造落地时，这里就是 `vec![Box::new(RendererPlugin::new())]`——一行。
pub fn static_plugins() -> Vec<Box<dyn Plugin>> {
    Vec::new()
}

/// 清单里缺哪几项必装插件（按 `REQUIRED` 顺序）。
pub fn missing_required(manifests: &[Manifest]) -> Vec<PluginId> {
    REQUIRED
        .iter()
        .copied()
        .filter(|required| !manifests.iter().any(|m| m.id == *required))
        .collect()
}

/// 启动前的必装校验：缺一项就报错（`MissingDep` 在这里的语义是「宿主必需的插件不在」）。
pub fn check_required(manifests: &[Manifest]) -> Result<(), PluginError> {
    match missing_required(manifests).first() {
        Some(missing) => Err(PluginError::MissingDep(*missing)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s33_static_plugins_is_empty_but_structured() {
        // 表存在但今天登记的是零项；结构（返回 `Vec<Box<dyn Plugin>>`）不能少。
        let plugins = static_plugins();
        assert!(plugins.is_empty());
        let manifests: Vec<Manifest> = plugins.iter().map(|p| p.manifest()).collect();
        assert!(manifests.is_empty());
    }

    #[test]
    fn s33_required_trio_is_exactly_three_unique_ids() {
        assert_eq!(REQUIRED.len(), 3);
        let unique: std::collections::BTreeSet<&str> =
            REQUIRED.iter().map(|id| id.as_str()).collect();
        assert_eq!(unique.len(), 3, "必装清单不能有重复");
        assert!(unique.contains("geom23.platform"));
        assert!(unique.contains("geom23.gpu.device"));
        assert!(unique.contains("geom23.edit.history"));
    }

    #[test]
    fn s33_missing_required_is_reported_in_table_order() {
        let empty: Vec<Manifest> = Vec::new();
        assert_eq!(
            missing_required(&empty),
            vec![
                PluginId::from_static("geom23.platform"),
                PluginId::from_static("geom23.gpu.device"),
                PluginId::from_static("geom23.edit.history"),
            ]
        );
        assert_eq!(
            check_required(&empty),
            Err(PluginError::MissingDep(PluginId::from_static("geom23.platform")))
        );

        // 补全三项之后通过（顺序无所谓）。
        let complete = vec![
            Manifest::new(PluginId::from_static("geom23.edit.history"), "history"),
            Manifest::new(PluginId::from_static("geom23.gpu.device"), "gpu"),
            Manifest::new(PluginId::from_static("geom23.platform"), "platform"),
        ];
        assert!(check_required(&complete).is_ok());
        assert!(missing_required(&complete).is_empty());
    }
}