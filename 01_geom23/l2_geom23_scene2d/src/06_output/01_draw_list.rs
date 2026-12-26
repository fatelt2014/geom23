//! 绘制列表（`2d场景.md` §10）。
//!
//! 每项四件事：变换、来源（已组合像素或路径）、不透明度、裁剪区域。
//! 本层**不上屏、不栅格化**：列表交给 render（或 io 导出）消费；像素来源是共享句柄，不拷数据。
//!
//! 坐标口径：项里的 `transform` 一律把「来源自身坐标」映射到**画板坐标**，`clip` 也是画板坐标。
//! `region` 只做两件事——收紧每一项的裁剪、丢掉完全在区域外的项；它不改变各层的变换。
//!
//! 保真优先的降级：蒙版 / 剪贴基底 / 图层样式 / 调整图层在「按层下发」的表达里放不下
//! （它们依赖上下层或整幅 backdrop），这些节点改为**先组合成像素**再作为一项下发，
//! 项的不透明度因此是 1（已烘进像素）。文字层仍显式 `Unsupported`：`geom23_text` 的
//! `shape` / `glyph_outline` 还没通，本层拿不到轮廓，也不猜。

use std::sync::Arc;

use geom23_contracts::base::{Extent2D, Rect2D};
use geom23_contracts::curve::PathDesc;
use geom23_contracts::space::AffineTransform;
use geom23_image::buffer::{ImageBuffer, ImageDesc};
use geom23_image::layout::ChannelLayout;
use geom23_image::mode::BitDepth;

use crate::composite::{composite_node_with, composite_with, CompositeOptions};
use crate::content::Content;
use crate::error::{Result, SceneError};
use crate::extent;
use crate::id::NodeId;
use crate::resources::SceneResources;
use crate::scene::Scene;
use crate::transform::{multiply, transformed_bounds};

/// 绘制项的来源。
#[derive(Clone, Debug)]
pub enum DrawSource {
    /// 已组合好的像素（线性、非预乘、RGBA）。
    Pixels(Arc<ImageBuffer>),
    /// 路径（填充 / 描边参数在 `PathDesc` 里）。
    Path(Arc<PathDesc>),
}

impl DrawSource {
    /// 种类标签（性能面板与 step_log 记账用）。
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Pixels(_) => "pixels",
            Self::Path(_) => "path",
        }
    }
}

/// 一个绘制项。
#[derive(Clone, Debug)]
pub struct DrawItem {
    /// 世界变换（本节点 → 根逐级相乘，§6：`p · 本节点 · 父 · … · 根`）：来源坐标 → 画板坐标。
    pub transform: AffineTransform,
    /// 来源。
    pub source: DrawSource,
    /// 累计不透明度（父链相乘；降级成像素的项为 1，因为已烘进像素）。
    pub opacity: f32,
    /// 裁剪区域（画板坐标）；`None` 为不裁。
    pub clip: Option<Rect2D>,
}

/// 绘制列表。
#[derive(Clone, Debug, Default)]
pub struct DrawList {
    /// 按叠加顺序排列的项（先画的在前）。
    pub items: Vec<DrawItem>,
    /// 所有项包围盒的并（局部盒经世界变换后的轴对齐盒，偏保守）。
    pub bounds: Rect2D,
}

impl DrawList {
    /// 项数。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否没有可画内容。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// 绘制列表参数。
#[derive(Clone, Copy, Debug)]
pub struct DrawListOptions<'a> {
    /// 画板尺寸（降级项按它组合；只影响区域外的裁剪与像素项尺寸）。
    pub plate: Extent2D,
    /// 只下发这块区域（画板坐标）；`None` 为整幅。
    pub region: Option<Rect2D>,
    /// 资源表（蒙版 / 样式 / 调整参数）；没有降级节点时可为 `None`。
    pub resources: Option<&'a SceneResources>,
    /// 降级项与矢量项的超采样档位。
    pub samples: u32,
}

impl<'a> DrawListOptions<'a> {
    /// 指定画板尺寸，整幅、无资源、默认超采样。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            plate: Extent2D { width, height },
            region: None,
            resources: None,
            samples: crate::raster::DEFAULT_SAMPLES,
        }
    }

    /// 只下发某块区域。
    pub fn with_region(mut self, region: Rect2D) -> Self {
        self.region = Some(region);
        self
    }

    /// 带资源表。
    pub fn with_resources(mut self, resources: &'a SceneResources) -> Self {
        self.resources = Some(resources);
        self
    }

    /// 改超采样档位。
    pub fn with_samples(mut self, samples: u32) -> Self {
        self.samples = samples.max(1);
        self
    }
}

/// 从场景生成绘制列表，画板尺寸取场景包围盒（至少 1 像素）。
///
/// 元素等比 / 定稿流程里画板尺寸由 document 给，那种场合用 [`build_with`]。
pub fn build(scene: &Scene, region: Option<Rect2D>) -> Result<DrawList> {
    let bounds = scene_bounds(scene, scene.root())?;
    let mut width = bounds.width.ceil().max(1.0);
    let mut height = bounds.height.ceil().max(1.0);
    // 画板至少要罩住请求的区域，否则区域会被自己的画板裁掉一半。
    if let Some(region) = region {
        width = width.max(region.x + region.width);
        height = height.max(region.y + region.height);
    }
    let options = DrawListOptions {
        plate: Extent2D {
            width: width as u32,
            height: height as u32,
        },
        region,
        resources: None,
        samples: crate::raster::DEFAULT_SAMPLES,
    };
    build_with(scene, &options)
}

/// 按显式参数生成绘制列表。
pub fn build_with(scene: &Scene, options: &DrawListOptions<'_>) -> Result<DrawList> {
    if options.plate.width == 0 || options.plate.height == 0 {
        return Err(SceneError::Invalid("绘制列表的画板尺寸不能为 0"));
    }
    let plate = rect_of_extent(options.plate);

    // 调整图层改的是 backdrop：只要树里有它，按层下发就不再等价，整幅组合成一项下发。
    if contains_adjustment(scene, scene.root())? {
        let composed = composite_with(
            scene,
            &CompositeOptions {
                size: options.plate,
                background: transparent(),
                region: options.region,
                samples: options.samples.max(1),
            },
            options.resources,
        )?;
        let clip = match options.region {
            Some(region) => extent::intersect(plate, region),
            None => Some(plate),
        };
        let bounds = match options.region {
            Some(region) => region,
            None => plate,
        };
        return Ok(DrawList {
            items: vec![DrawItem {
                transform: AffineTransform::IDENTITY,
                source: DrawSource::Pixels(Arc::new(composed)),
                opacity: 1.0,
                clip,
            }],
            bounds,
        });
    }

    let mut state = WalkState {
        options: *options,
        items: Vec::new(),
        bounds: None,
    };
    walk(
        scene,
        scene.root(),
        &AffineTransform::IDENTITY,
        1.0,
        options
            .region
            .and_then(|region| extent::intersect(plate, region)),
        &mut state,
    )?;
    Ok(DrawList {
        items: state.items,
        bounds: state.bounds.unwrap_or(Rect2D {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        }),
    })
}

struct WalkState<'a> {
    options: DrawListOptions<'a>,
    items: Vec<DrawItem>,
    bounds: Option<Rect2D>,
}

fn walk(
    scene: &Scene,
    id: NodeId,
    parent_transform: &AffineTransform,
    parent_opacity: f32,
    clip: Option<Rect2D>,
    state: &mut WalkState<'_>,
) -> Result<()> {
    let node = scene.node(id)?;
    if !node.visible {
        return Ok(());
    }
    let opacity = parent_opacity * node.opacity;
    if opacity <= 0.0 {
        return Ok(());
    }
    // 先本节点、再父：行向量口径「先 A 后 B」，点要先过自己的局部变换才进父空间。
    let transform = multiply(&node.transform, parent_transform);

    // 蒙版 / 剪贴基底 / 样式 / 智能对象：保真优先，先组合成像素（编组也一样）。
    if needs_precompose(scene, id)? {
        let mut layer = ImageBuffer::new(ImageDesc::new(
            state.options.plate,
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        composite_node_with(scene, id, &mut layer, state.options.resources)?;
        state.push(
            DrawItem {
                transform: AffineTransform::IDENTITY,
                source: DrawSource::Pixels(Arc::new(layer)),
                opacity: 1.0,
                clip,
            },
            rect_of_extent(state.options.plate),
        );
        return Ok(());
    }

    match &node.content {
        Content::Group { .. } => {
            for child in &node.children {
                walk(scene, *child, &transform, opacity, clip, state)?;
            }
            Ok(())
        }
        Content::Pixels { source } => {
            let local = rect_of_extent(source.buffer().size());
            state.push(
                DrawItem {
                    transform,
                    source: DrawSource::Pixels(source.handle()),
                    opacity,
                    clip,
                },
                transformed_bounds(local, &transform),
            );
            Ok(())
        }
        Content::Vector { path, .. } => {
            let local = extent::of_path(path.path());
            state.push(
                DrawItem {
                    transform,
                    source: DrawSource::Path(path.handle()),
                    opacity,
                    clip,
                },
                transformed_bounds(local, &transform),
            );
            Ok(())
        }
        Content::Text { .. } => Err(SceneError::Unsupported(
            "文字项：绘制列表不带字体资源，文字层由 composite 先光栅成像素再下发（见协作看板）",
        )),
        Content::SmartObject { .. } => Err(SceneError::Unsupported(
            "智能对象应走「先组合成像素」的降级路径（needs_precompose 已覆盖）",
        )),
        Content::Adjustment { .. } => Err(SceneError::Unsupported(
            "调整图层只能整幅组合（build_with 入口已整幅降级）",
        )),
    }
}

impl WalkState<'_> {
    /// 记一项：区域/裁剪之外的项直接丢掉，`bounds` 取轴对齐盒的并。
    fn push(&mut self, item: DrawItem, item_bounds: Rect2D) {
        if let Some(clip) = item.clip {
            if extent::intersect(item_bounds, clip).is_none() {
                return;
            }
        }
        self.bounds = Some(match self.bounds {
            None => item_bounds,
            Some(current) => extent::union(Some(current), item_bounds),
        });
        self.items.push(item);
    }
}

/// 该节点是否必须「先组合成像素」才能保真下发。
fn needs_precompose(scene: &Scene, id: NodeId) -> Result<bool> {
    let node = scene.node(id)?;
    Ok(node.mask.is_some()
        || node.style.is_some()
        || node.clipping.is_some()
        || matches!(node.content, Content::SmartObject { .. }))
}

/// 树里是否有可见的调整图层（含智能对象内部的树）。
fn contains_adjustment(scene: &Scene, id: NodeId) -> Result<bool> {
    let node = scene.node(id)?;
    if !node.visible {
        return Ok(false);
    }
    if matches!(node.content, Content::Adjustment { .. }) {
        return Ok(true);
    }
    if let Content::SmartObject { scene: nested } = &node.content {
        if contains_adjustment(scene, nested.root)? {
            return Ok(true);
        }
    }
    for child in &node.children {
        if contains_adjustment(scene, *child)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 场景（含智能对象内部）可见内容的包围盒，画板尺寸不够时兜底。
fn scene_bounds(scene: &Scene, id: NodeId) -> Result<Rect2D> {
    let node = scene.node(id)?;
    if !node.visible {
        return Ok(Rect2D {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        });
    }
    let mut union: Option<Rect2D> = match &node.content {
        Content::Pixels { source } => Some(rect_of_extent(source.buffer().size())),
        Content::Vector { path, .. } => Some(extent::of_path(path.path())),
        Content::SmartObject { scene: nested } => Some(scene_bounds(scene, nested.root)?),
        _ => None,
    };
    for child in &node.children {
        let child_bounds = scene_bounds(scene, *child)?;
        union = Some(match union {
            None => child_bounds,
            Some(current) => extent::union(Some(current), child_bounds),
        });
    }
    Ok(union.unwrap_or(Rect2D {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    }))
}

fn rect_of_extent(size: Extent2D) -> Rect2D {
    Rect2D {
        x: 0.0,
        y: 0.0,
        width: f64::from(size.width),
        height: f64::from(size.height),
    }
}

fn transparent() -> geom23_contracts::base::Color4 {
    geom23_contracts::base::Color4 {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{AdjustmentKind, PathRef, PixelSource, TextLayoutRef};
    use crate::node::Node;
    use crate::transform::{apply, translation};
    use geom23_contracts::base::Point2D;
    use geom23_contracts::curve::{FillRule, Segment};
    use geom23_image::buffer::ImageDesc;
    use geom23_image::layout::{ChannelLayout as Layout, ChannelLayout};
    use geom23_image::mode::BitDepth;

    fn pixels(size: u32) -> Content {
        Content::Pixels {
            source: PixelSource::new(ImageBuffer::new(ImageDesc::new(
                Extent2D {
                    width: size,
                    height: size,
                },
                ChannelLayout::Rgba,
                BitDepth::F32,
            ))),
        }
    }

    fn gray(size: u32, value: f32) -> ImageBuffer {
        ImageBuffer::filled(
            ImageDesc::new(
                Extent2D {
                    width: size,
                    height: size,
                },
                Layout::Gray,
                BitDepth::F32,
            ),
            value,
        )
    }

    fn triangle() -> Content {
        Content::Vector {
            path: PathRef::new(PathDesc {
                segments: vec![
                    Segment::Line {
                        a: Point2D { x: 0.0, y: 0.0 },
                        b: Point2D { x: 4.0, y: 0.0 },
                    },
                    Segment::Line {
                        a: Point2D { x: 4.0, y: 0.0 },
                        b: Point2D { x: 0.0, y: 3.0 },
                    },
                ],
                closed: true,
                fill: FillRule::NonZero,
                stroke: None,
            }),
            fill: crate::content::Fill::None,
            stroke: Some(crate::stroke::StrokeOptions::solid(1.0)),
            stroke_color: None,
        }
    }

    #[test]
    fn empty_scene_has_no_items() {
        let scene = Scene::new();
        let list = build(&scene, None).expect("生成");
        assert!(list.is_empty());
        assert_eq!(list.bounds.width, 0.0);
    }

    #[test]
    fn order_and_opacity_follow_tree() {
        let mut scene = Scene::new();
        let group = scene
            .insert(scene.root(), Node::group(false).with_opacity(0.5))
            .expect("组");
        scene.insert(group, Node::new(pixels(2))).expect("层 1");
        scene
            .insert(group, Node::new(pixels(3)).with_opacity(0.5))
            .expect("层 2");

        let list = build(&scene, None).expect("生成");
        assert_eq!(list.len(), 2);
        assert!((list.items[0].opacity - 0.5).abs() < 1e-6);
        assert!((list.items[1].opacity - 0.25).abs() < 1e-6);
        assert_eq!(list.bounds.width, 3.0, "包围盒取大者");
    }

    #[test]
    fn invisible_layer_is_skipped() {
        let mut scene = Scene::new();
        scene
            .insert(scene.root(), Node::new(pixels(2)).with_visible(false))
            .expect("隐藏层");
        assert!(build(&scene, None).expect("生成").is_empty());
    }

    #[test]
    fn transform_is_accumulated_like_world_transform() {
        let mut scene = Scene::new();
        let outer = scene
            .insert(
                scene.root(),
                Node::group(false).with_transform(translation(10.0, 0.0)),
            )
            .expect("外组");
        // 叶用「放大 2 倍」而不是平移：缩放与平移不可交换，父在前会被算成 (1+10)*2=22。
        let leaf = scene
            .insert(
                outer,
                Node::new(pixels(2)).with_transform(crate::transform::scaling(2.0, 2.0)),
            )
            .expect("叶");

        let list = build(&scene, None).expect("生成");
        let item = &list.items[0];
        assert_eq!(
            item.transform.rows(),
            scene.world_transform(leaf).expect("世界变换").rows()
        );
        // 先放大再平移：p=(1,0) → (2,0) → (12,0)。
        let moved = apply(&item.transform, Point2D { x: 1.0, y: 0.0 });
        assert!((moved.x - 12.0).abs() < 1e-12, "x = {}", moved.x);
        assert!(moved.y.abs() < 1e-12);
    }

    #[test]
    fn vector_layer_becomes_path_item() {
        let mut scene = Scene::new();
        scene
            .insert(scene.root(), Node::new(triangle()))
            .expect("矢量层");
        let list = build(&scene, None).expect("生成");
        assert_eq!(list.items[0].source.tag(), "path");
        assert_eq!(list.bounds.width, 4.0);
        assert_eq!(list.bounds.height, 3.0);
    }

    #[test]
    fn region_is_handed_to_every_item() {
        let mut scene = Scene::new();
        scene
            .insert(scene.root(), Node::new(pixels(2)))
            .expect("层");
        let region = Rect2D {
            x: 1.0,
            y: 1.0,
            width: 1.0,
            height: 1.0,
        };
        let list = build(&scene, Some(region)).expect("生成");
        assert_eq!(list.items[0].clip, Some(region));
    }

    #[test]
    fn text_is_explicitly_unsupported() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                Node::new(Content::Text {
                    layout: TextLayoutRef::new(geom23_text::line::Layout::from_lines(Vec::new())),
                }),
            )
            .expect("文字层");
        assert!(matches!(
            build(&scene, None),
            Err(SceneError::Unsupported(_))
        ));
    }

    #[test]
    fn adjustment_without_resources_reports_missing_resource() {
        let mut scene = Scene::new();
        scene
            .insert(scene.root(), Node::new(pixels(2)))
            .expect("底层");
        scene
            .insert(
                scene.root(),
                Node::new(Content::Adjustment {
                    kind: AdjustmentKind::Levels,
                }),
            )
            .expect("调整层");
        assert!(matches!(
            build(&scene, None),
            Err(SceneError::MissingResource(_))
        ));
    }

    #[test]
    fn mask_layer_is_precomposited_into_pixels() {
        let mut scene = Scene::new();
        let mut node = Node::new(pixels(4));
        node.mask = Some(geom23_contracts::layer::MaskRef(7));
        scene.insert(scene.root(), node).expect("带蒙版层");

        // 资源表里没有 7 号蒙版：必须报资源缺失，而不是画出未蒙版的内容。
        let options = DrawListOptions::new(4, 4);
        assert!(matches!(
            build_with(&scene, &options),
            Err(SceneError::MissingResource(_))
        ));

        let mut resources = crate::resources::SceneResources::new();
        resources.insert_mask(
            geom23_contracts::layer::MaskRef(7),
            geom23_image::mask::LayerMask::new(gray(4, 1.0)),
        );
        let options = DrawListOptions::new(4, 4).with_resources(&resources);
        let list = build_with(&scene, &options).expect("降级成像素");
        assert_eq!(list.len(), 1);
        assert_eq!(list.items[0].source.tag(), "pixels");
        assert_eq!(list.items[0].opacity, 1.0, "不透明度已烘进像素");
    }

    #[test]
    fn layer_outside_the_region_is_dropped() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                Node::new(pixels(2)).with_transform(translation(10.0, 10.0)),
            )
            .expect("区域外的层");
        scene
            .insert(scene.root(), Node::new(pixels(2)))
            .expect("区域内的层");
        let region = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 4.0,
            height: 4.0,
        };
        let list = build(&scene, Some(region)).expect("区域列表");
        assert_eq!(list.len(), 1, "只留下区域内的层");
        assert_eq!(list.items[0].clip, Some(region));
    }

    #[test]
    fn transformed_layer_is_culled_by_its_world_box() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                Node::new(pixels(2)).with_transform(translation(-50.0, 0.0)),
            )
            .expect("左边很远的层");
        let region = Rect2D {
            x: 0.0,
            y: 0.0,
            width: 4.0,
            height: 4.0,
        };
        assert!(build(&scene, Some(region)).expect("生成").is_empty());
    }
}
