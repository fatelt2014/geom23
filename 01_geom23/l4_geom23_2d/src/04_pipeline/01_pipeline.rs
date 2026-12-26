// 代码风格鸿蒙化
// USD 未涉及：本文件只编排 2D 图层操作、画布导出与 PSD/PNG 编码，不处理 USD 场景。
//! 操作流程：规定各类操作依次调用哪些模块（`2d.md` §4.1 §4.3 §4.5）。
//!
//! 一次操作只走这里登记的那条顺序，不临时插步骤（十行提醒 5）。顺序表来自
//! `2d.md` §3 的六步总流程与 §4.3 / §4.5 的逐操作表；六步中的
//! `begin_operation` / `commit` / `cancel_operation` / `mark_changed` 由
//! `geom23_editor` 提供，因此流程里统一记为 [`Step::Editor`]。
//!
//! 本模块是 2D 操作的**唯一入口**：能做的在这里真做，做不了的把下层的
//! `Unsupported` 原样带回，不吞错。

use geom23_contracts::format::FormatId;

use crate::document::{Document2d, DocumentInfo};
use crate::error::{Error2d, Result};
use crate::layer::{self, LayerId, LayerKind, LayerProps};
use crate::tool::{ToolGroup, ToolResult};

/// 流程里可出现的模块调用点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// 本层 `document`：建档、文件读写、导出。
    Document2d,
    /// 本层 `layer`：图层增删与属性。
    Layer,
    /// 本层 `tool`：工具预览与出结果。
    Tool,
    /// `geom23_scene2d`：场景组织与组合。
    Scene2d,
    /// `geom23_image`：像素、编解码、选区运算。
    Image,
    /// `geom23_text`：排版与字形。
    Text,
    /// `geom23_svg`：路径模型与多边形化。
    Svg,
    /// `geom23_ui_scene`：视图、坐标换算、拾取。
    UiScene,
    /// `geom23_editor`：`begin_operation` / `commit` / `cancel_operation` / `mark_changed`。
    Editor,
    /// `geom23_kernel`：把工作登记进当前帧。
    Kernel,
}

/// 一次 2D 编辑操作（带参数，`pipeline` 是唯一入口）。
#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    /// 新建文档。
    NewDocument {
        /// 画布参数。
        info: DocumentInfo,
    },
    /// 打开 PSD。
    OpenPsd {
        /// PSD 字节。
        bytes: Vec<u8>,
        /// 来源路径。
        path: String,
    },
    /// 打开 SVG。
    OpenSvg {
        /// SVG 文本。
        text: String,
        /// 来源路径。
        path: String,
    },
    /// 保存 PSD。
    SavePsd,
    /// 导出图片。
    Export {
        /// 导出区域 `[x, y, w, h]`，`None` 为整幅。
        region: Option<[f64; 4]>,
        /// 目标格式。
        format: FormatId,
        /// 缩放倍数。
        scale: f32,
    },
    /// 新建图层。
    NewLayer {
        /// 挂在哪个组下。
        parent: LayerId,
        /// 图层种类。
        kind: LayerKind,
    },
    /// 复制图层。
    DuplicateLayer {
        /// 源图层。
        layer: LayerId,
    },
    /// 删除图层。
    DeleteLayer {
        /// 目标图层。
        layer: LayerId,
    },
    /// 排序图层。
    ReorderLayer {
        /// 目标图层。
        layer: LayerId,
        /// 目标位置。
        index: usize,
    },
    /// 编组。
    GroupLayers {
        /// 参与编组的图层。
        layers: Vec<LayerId>,
    },
    /// 解组。
    UngroupLayers {
        /// 目标组。
        group: LayerId,
    },
    /// 改图层属性。
    EditLayerProps {
        /// 目标图层。
        layer: LayerId,
        /// 新属性。
        props: LayerProps,
    },
}

impl Operation {
    /// 这条操作的名字（供流程表与日志复用）。
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::NewDocument { .. } => "new document",
            Self::OpenPsd { .. } => "open psd",
            Self::OpenSvg { .. } => "open svg",
            Self::SavePsd => "save psd",
            Self::Export { .. } => "export",
            Self::NewLayer { .. } => "new layer",
            Self::DuplicateLayer { .. } => "duplicate layer",
            Self::DeleteLayer { .. } => "delete layer",
            Self::ReorderLayer { .. } => "reorder layer",
            Self::GroupLayers { .. } => "group layers",
            Self::UngroupLayers { .. } => "ungroup layers",
            Self::EditLayerProps { .. } => "edit layer props",
        }
    }
}

const NEW_DOCUMENT: &[Step] = &[Step::Document2d, Step::Scene2d, Step::UiScene, Step::Kernel];
const OPEN_PSD: &[Step] = &[
    Step::Document2d,
    Step::Image,
    Step::Scene2d,
    Step::Editor,
    Step::UiScene,
];
const OPEN_SVG: &[Step] = &[
    Step::Document2d,
    Step::Svg,
    Step::Layer,
    Step::Scene2d,
    Step::Editor,
    Step::UiScene,
];
const SAVE_PSD: &[Step] = &[Step::Scene2d, Step::Document2d, Step::Image];
const EXPORT: &[Step] = &[Step::Scene2d, Step::Image, Step::Document2d];
const NEW_LAYER: &[Step] = &[Step::Layer, Step::Editor, Step::Kernel];
const DUPLICATE_LAYER: &[Step] = &[Step::Layer, Step::Editor, Step::Kernel];
const DELETE_LAYER: &[Step] = &[Step::Layer, Step::Editor, Step::Kernel];
const REORDER_LAYER: &[Step] = &[Step::Layer, Step::Editor, Step::Kernel];
const GROUP_LAYERS: &[Step] = &[Step::Layer, Step::Editor, Step::Kernel];
const UNGROUP_LAYERS: &[Step] = &[Step::Layer, Step::Editor, Step::Kernel];
const EDIT_LAYER_PROPS: &[Step] = &[Step::Layer, Step::Editor, Step::Kernel];

/// 某条操作的模块调用顺序。
pub fn flow_for(op: &Operation) -> &'static [Step] {
    match op {
        Operation::NewDocument { .. } => NEW_DOCUMENT,
        Operation::OpenPsd { .. } => OPEN_PSD,
        Operation::OpenSvg { .. } => OPEN_SVG,
        Operation::SavePsd => SAVE_PSD,
        Operation::Export { .. } => EXPORT,
        Operation::NewLayer { .. } => NEW_LAYER,
        Operation::DuplicateLayer { .. } => DUPLICATE_LAYER,
        Operation::DeleteLayer { .. } => DELETE_LAYER,
        Operation::ReorderLayer { .. } => REORDER_LAYER,
        Operation::GroupLayers { .. } => GROUP_LAYERS,
        Operation::UngroupLayers { .. } => UNGROUP_LAYERS,
        Operation::EditLayerProps { .. } => EDIT_LAYER_PROPS,
    }
}

/// 操作产物：只有导出 / 保存类操作带字节。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunOutput {
    /// 生成的字节（保存 / 导出）。
    pub bytes: Option<Vec<u8>>,
}

/// 按 [`flow_for`] 的顺序执行一条操作。
pub fn run(doc: &mut Document2d, op: Operation) -> Result<RunOutput> {
    match op {
        Operation::NewDocument { info } => {
            *doc = Document2d::new(info)?;
            Ok(RunOutput::default())
        }
        Operation::OpenPsd { bytes, path } => {
            *doc = Document2d::open_psd(&bytes, &path)?;
            Ok(RunOutput::default())
        }
        Operation::OpenSvg { text, path } => {
            *doc = Document2d::open_svg(&text, &path)?;
            Ok(RunOutput::default())
        }
        Operation::SavePsd => Ok(RunOutput {
            bytes: Some(doc.save_psd()?),
        }),
        Operation::Export {
            region,
            format,
            scale,
        } => Ok(RunOutput {
            bytes: Some(doc.export(region, format, scale)?),
        }),
        Operation::NewLayer { parent, kind } => {
            layer::add(doc, parent, kind)?;
            Ok(RunOutput::default())
        }
        Operation::DuplicateLayer { layer: source } => {
            layer::duplicate(doc, source)?;
            Ok(RunOutput::default())
        }
        Operation::DeleteLayer { layer: target } => {
            layer::remove(doc, target)?;
            Ok(RunOutput::default())
        }
        Operation::ReorderLayer {
            layer: target,
            index,
        } => {
            layer::reorder(doc, target, index)?;
            Ok(RunOutput::default())
        }
        Operation::GroupLayers { layers } => {
            layer::group(doc, &layers)?;
            Ok(RunOutput::default())
        }
        Operation::UngroupLayers { group } => {
            layer::ungroup(doc, group)?;
            Ok(RunOutput::default())
        }
        Operation::EditLayerProps {
            layer: target,
            props,
        } => {
            layer::set_props(doc, target, &props)?;
            Ok(RunOutput::default())
        }
    }
}

/// 把工具结果落进文档（`2d.md` §3 第 5 步 `commit`）。
///
/// 视图类工具直接返回；选区类工具的选择集在 `geom23_editor`（空壳，定位待定），
/// 绘制 / 矢量 / 文字类要写图层内容，而图层内容模型尚未与 `geom23_scene2d` 节点打通，
/// 这两类如实报 `Unsupported`。
pub fn apply_outcome(_doc: &mut Document2d, outcome: &ToolResult) -> Result<()> {
    match outcome.tool.group() {
        ToolGroup::Auxiliary => Ok(()),
        ToolGroup::Selection => Err(Error2d::Unsupported(
            "pipeline: selection set lives in geom23_editor",
        )),
        ToolGroup::Paint | ToolGroup::Vector | ToolGroup::Text => Err(Error2d::Unsupported(
            "pipeline: layer content is not bound to scene2d nodes yet",
        )),
        ToolGroup::Transform | ToolGroup::Crop => Err(Error2d::Unsupported(
            "pipeline: transform and crop need pixel ops on layer content",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::ColorMode;
    use crate::tool::{ToolKind, ToolSession};

    fn doc() -> Document2d {
        Document2d::new(DocumentInfo::new(32, 32, 72.0, ColorMode::Rgba8).unwrap()).unwrap()
    }

    #[test]
    fn every_operation_has_a_flow() {
        let ops = [
            Operation::NewDocument {
                info: DocumentInfo::new(8, 8, 72.0, ColorMode::Rgb8).unwrap(),
            },
            Operation::OpenPsd {
                bytes: Vec::new(),
                path: "a.psd".into(),
            },
            Operation::OpenSvg {
                text: "<svg/>".into(),
                path: "a.svg".into(),
            },
            Operation::SavePsd,
            Operation::Export {
                region: None,
                format: FormatId::PNG,
                scale: 1.0,
            },
            Operation::NewLayer {
                parent: LayerId::from_index(0),
                kind: LayerKind::Raster,
            },
            Operation::DuplicateLayer {
                layer: LayerId::from_index(1),
            },
            Operation::DeleteLayer {
                layer: LayerId::from_index(1),
            },
            Operation::ReorderLayer {
                layer: LayerId::from_index(1),
                index: 0,
            },
            Operation::GroupLayers {
                layers: vec![LayerId::from_index(1)],
            },
            Operation::UngroupLayers {
                group: LayerId::from_index(1),
            },
            Operation::EditLayerProps {
                layer: LayerId::from_index(1),
                props: LayerProps::default(),
            },
        ];
        for op in &ops {
            assert!(!flow_for(op).is_empty(), "{} 没有流程", op.kind_name());
        }
    }

    #[test]
    fn editing_flows_go_through_editor() {
        for op in [
            Operation::NewLayer {
                parent: LayerId::from_index(0),
                kind: LayerKind::Raster,
            },
            Operation::GroupLayers {
                layers: vec![LayerId::from_index(1)],
            },
        ] {
            assert!(flow_for(&op).contains(&Step::Editor));
        }
    }

    #[test]
    fn new_layer_runs_for_real() {
        let mut d = doc();
        let root = d.root_layer();
        run(
            &mut d,
            Operation::NewLayer {
                parent: root,
                kind: LayerKind::Raster,
            },
        )
        .unwrap();
        assert_eq!(d.layer_count(), 1);
        let child = d.layers.children_of(root).unwrap()[0];
        run(&mut d, Operation::DeleteLayer { layer: child }).unwrap();
        assert_eq!(d.layer_count(), 0);
    }

    #[test]
    fn open_svg_through_pipeline_replaces_the_document() {
        let mut d = doc();
        run(
            &mut d,
            Operation::OpenSvg {
                text: r#"<svg viewBox="0 0 10 10"><rect/></svg>"#.into(),
                path: "b.svg".into(),
            },
        )
        .unwrap();
        assert_eq!(d.info.width, 10);
        assert_eq!(d.layer_count(), 1);
    }

    #[test]
    fn psd_input_errors_and_png_export_encodes_real_bytes() {
        let mut d = doc();
        assert!(run(
            &mut d,
            Operation::OpenPsd {
                bytes: Vec::new(),
                path: "a.psd".into(),
            }
        )
        .is_err());

        let exported = run(
            &mut d,
            Operation::Export {
                region: None,
                format: FormatId::PNG,
                scale: 1.0,
            },
        )
        .unwrap();
        let bytes = exported.bytes.expect("png bytes");
        assert!(bytes.len() > 8);
        assert_eq!(
            &bytes[..8],
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        );
    }

    #[test]
    fn jpg_export_still_reports_missing_encoder() {
        let mut d = doc();
        let err = run(
            &mut d,
            Operation::Export {
                region: None,
                format: FormatId::JPG,
                scale: 1.0,
            },
        )
        .unwrap_err();
        assert!(matches!(err, Error2d::Unsupported(_)));
    }

    #[test]
    fn tool_outcomes_split_view_only_from_blocked() {
        let mut d = doc();
        let mut zoom = ToolSession::begin(ToolKind::Zoom).unwrap();
        zoom.drag([1.0, 1.0]).unwrap();
        let outcome = zoom.finish().unwrap();
        apply_outcome(&mut d, &outcome).unwrap();

        let mut select = ToolSession::begin(ToolKind::RectSelect).unwrap();
        select.drag([1.0, 1.0]).unwrap();
        let outcome = select.finish().unwrap();
        assert!(matches!(
            apply_outcome(&mut d, &outcome),
            Err(Error2d::Unsupported(_))
        ));
    }
}
