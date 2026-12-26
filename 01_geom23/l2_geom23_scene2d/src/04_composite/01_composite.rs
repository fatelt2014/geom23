//! 组合流程（`2d场景.md` §8）。
//!
//! 六步逐条落地，顺序就是文档的顺序：
//!
//! | 步 | 文档要求 | 落点 |
//! | --- | --- | --- |
//! | 1 | 取内容 | 像素层按变换重采样（[`place_pixels`]）；矢量层 [`crate::raster::rasterize`]；文字层 [`crate::text_raster::rasterize_text`]（字形轮廓来自 `geom23_text`，字体与颜色由 [`SceneResources`] 给） |
//! | 2 | 应用图层样式 | [`geom23_image::style::apply_effects`]，参数由 [`SceneResources`] 按引用给 |
//! | 3 | 应用蒙版 | [`geom23_image::mask::apply_mask`]（羽化归 image 三期，遇到显式报错） |
//! | 4 | 剪贴基底限制 | 把基底节点单独组合成一块，用它的 alpha 当蒙版乘到本层（`image` 的 `composite_clipped` 未通，本层自己做） |
//! | 5 | 不透明度 + 混合叠加 | [`geom23_image::blend::blend`]（27 种模式、线性空间） |
//! | 6 | 编组先在组内组合再整体叠加 | 隔离组：组内先合成到透明板再叠；`pass_through` 组：跳过整体叠加，直接与下层混 |
//!
//! 中间结果一律 `f32` 线性非预乘；显示编码只在 Present 做一次（本层不做）。
//!
//! 区域合成：`region` 不为空时，输出缓冲就是区域尺寸，所有内容按 `-region.origin` 平移，
//! 一份像素都不多算（§10「导出按区域与分辨率」）。

use std::sync::Arc;

use geom23_contracts::base::{Color4, Extent2D, Point2D, Rect2D};
use geom23_contracts::render::PixelRect;
use geom23_contracts::space::AffineTransform;
use geom23_image::blend::{blend, blend_rect};
use geom23_image::blend_context::{BlendContext, BlendScope};
use geom23_image::buffer::{ImageBuffer, ImageDesc};
use geom23_image::layout::ChannelLayout;
use geom23_image::mask::apply_mask;
use geom23_image::mode::BitDepth;
use geom23_image::style::apply_effects;

use crate::cache::CompositionCache;
use crate::content::Content;
use crate::error::{Result, SceneError};
use crate::id::NodeId;
use crate::node::Node;
use crate::raster::{rasterize_with_bounds, DEFAULT_SAMPLES};
use crate::resources::SceneResources;
use crate::scene::Scene;
use crate::text_raster::rasterize_text;
use crate::transform::{inverse, multiply, translation};

/// 组合参数：画板尺寸 + 背景色 + 可选区域 + 超采样档位。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompositeOptions {
    /// 画板尺寸，像素（区域合成时是整幅画板尺寸，`region` 相对它）。
    pub size: Extent2D,
    /// 背景色；alpha 为 0 即透明底。
    pub background: Color4,
    /// 只组合这块区域（画板坐标）；`None` 为整幅。
    pub region: Option<Rect2D>,
    /// 矢量光栅化的每像素超采样档位（`4` = 16 个采样点）。
    pub samples: u32,
}

impl CompositeOptions {
    /// 指定尺寸，背景全透明、整幅、默认超采样。
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            size: Extent2D { width, height },
            background: Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            },
            region: None,
            samples: DEFAULT_SAMPLES,
        }
    }

    /// 改背景色。
    pub fn with_background(mut self, background: Color4) -> Self {
        self.background = background;
        self
    }

    /// 只组合某块区域。
    pub fn with_region(mut self, region: Rect2D) -> Self {
        self.region = Some(region);
        self
    }

    /// 改超采样档位。
    pub fn with_samples(mut self, samples: u32) -> Self {
        self.samples = samples.max(1);
        self
    }

    /// 实际输出的像素尺寸：区域内为区域取整尺寸，整幅为画板尺寸。
    pub fn output_size(&self) -> Result<Extent2D> {
        match self.region {
            None => Ok(self.size),
            Some(region) => {
                let width = region.width.round();
                let height = region.height.round();
                if !(width >= 1.0 && height >= 1.0) {
                    return Err(SceneError::Invalid("区域宽度与高度必须至少 1 像素"));
                }
                Ok(Extent2D {
                    width: width as u32,
                    height: height as u32,
                })
            }
        }
    }

    fn validate(&self) -> Result<()> {
        if self.size.width == 0 || self.size.height == 0 {
            return Err(SceneError::Invalid("组合画板尺寸不能为 0"));
        }
        if let Some(region) = self.region {
            if !(region.x.is_finite()
                && region.y.is_finite()
                && region.width.is_finite()
                && region.height.is_finite())
            {
                return Err(SceneError::Invalid("区域含非有限值"));
            }
        }
        self.output_size()?;
        Ok(())
    }
}

/// 组合期上下文：画板 / 区域 / 资源表 / 原点平移。
struct Context<'a> {
    options: CompositeOptions,
    output: Extent2D,
    /// 画板坐标 → 输出缓冲坐标的平移（`p - origin`）。
    origin: (f64, f64),
    resources: Option<&'a SceneResources>,
    stack: Vec<NodeId>,
    /// 缓存合成模式下的隔离组缓存；`None` 表示无缓存合成（`composite` / `composite_node`）。
    cache: Option<&'a mut CompositionCache>,
}

/// 把整棵场景组合成一块像素缓冲（线性、`f32`、非预乘、RGBA）。
///
/// 根节点当画板用：直接把子节点叠到画板，不额外做一次「整组隔离再叠」——那次多余的
/// 叠加在 `alpha < 1` 时会按 [`geom23_image::blend`] 的直通公式再衰减一次颜色
/// （见 `lib.rs` 交接提醒第 8 条）。根的 `opacity` / `blend` 因此不参与，根的 `visible` 仍然生效。
pub fn composite(scene: &Scene, options: &CompositeOptions) -> Result<ImageBuffer> {
    composite_with(scene, options, None)
}

/// 带资源表（蒙版 / 样式 / 调整参数）的组合，见 [`SceneResources`]。
pub fn composite_with(
    scene: &Scene,
    options: &CompositeOptions,
    resources: Option<&SceneResources>,
) -> Result<ImageBuffer> {
    options.validate()?;
    let output = options.output_size()?;
    let origin = options
        .region
        .map(|region| (region.x, region.y))
        .unwrap_or((0.0, 0.0));
    let mut context = Context {
        options: *options,
        output,
        origin,
        resources,
        stack: Vec::new(),
        cache: None,
    };
    let mut canvas = blank(output, options.background);
    let root = scene.node(scene.root())?;
    if !root.visible {
        return Ok(canvas);
    }
    for child in &root.children {
        composite_node_into(scene, *child, &mut canvas, &mut context)?;
    }
    Ok(canvas)
}

/// 组合一个节点及其子树，结果直接叠进 `dst`（`dst` 当前内容即 backdrop）。
pub fn composite_node(scene: &Scene, id: NodeId, dst: &mut ImageBuffer) -> Result<()> {
    composite_node_with(scene, id, dst, None)
}

/// 带资源表（蒙版 / 样式 / 调整参数）的单节点组合。
pub fn composite_node_with(
    scene: &Scene,
    id: NodeId,
    dst: &mut ImageBuffer,
    resources: Option<&SceneResources>,
) -> Result<()> {
    let size = dst.size();
    let mut context = Context {
        options: CompositeOptions::new(size.width, size.height),
        output: size,
        origin: (0.0, 0.0),
        resources,
        stack: Vec::new(),
        cache: None,
    };
    composite_node_into(scene, id, dst, &mut context).map(|_bounds| ())
}

/// 用显式合成参数把单个节点及其子树叠进调用方画布。
///
/// 与 [`composite_cached_into`] 的区别是不经过隔离组缓存；调用方可以先复制静态底图，
/// 再只重绘当前帧真正变化的动态叶子，减少每帧的全树遍历、组缓冲分配与背景重写。
pub fn composite_node_into_with_options(
    scene: &Scene,
    id: NodeId,
    dst: &mut ImageBuffer,
    options: &CompositeOptions,
    resources: Option<&SceneResources>,
) -> Result<()> {
    options.validate()?;
    let output = options.output_size()?;
    if dst.size() != output {
        return Err(SceneError::Invalid(
            "复用的画布尺寸与合成参数输出尺寸不一致",
        ));
    }
    let origin = options
        .region
        .map(|region| (region.x, region.y))
        .unwrap_or((0.0, 0.0));
    let mut context = Context {
        options: *options,
        output,
        origin,
        resources,
        stack: Vec::new(),
        cache: None,
    };
    composite_node_into(scene, id, dst, &mut context).map(|_bounds| ())
}

/// 用缓存组合整棵场景：每个隔离组的结果按「节点版本 + 输出尺寸」缓存，
/// 只改一层时其余组直接命中（`2d场景.md` §9 / §15 第 3 条）。
pub fn composite_cached(
    scene: &Scene,
    options: &CompositeOptions,
    resources: Option<&SceneResources>,
    cache: &mut CompositionCache,
) -> Result<ImageBuffer> {
    options.validate()?;
    let output = options.output_size()?;
    let mut canvas = ImageBuffer::new(ImageDesc::new(output, ChannelLayout::Rgba, BitDepth::F32));
    composite_cached_into(scene, options, resources, cache, &mut canvas)?;
    Ok(canvas)
}

/// 用缓存把整棵场景组合进调用方给的 `canvas`（跨帧复用同一块缓冲：省掉每帧新分配 + 清零）。
///
/// `canvas` 必须是 `options.output_size()` 大小的线性 RGBA `f32` 缓冲；背景整幅重写（上一帧的
/// 内容不会残留），其余语义与 [`composite_cached`] 完全一致。
pub fn composite_cached_into(
    scene: &Scene,
    options: &CompositeOptions,
    resources: Option<&SceneResources>,
    cache: &mut CompositionCache,
    canvas: &mut ImageBuffer,
) -> Result<()> {
    options.validate()?;
    let output = options.output_size()?;
    if canvas.size() != output {
        return Err(SceneError::Invalid(
            "复用的画布尺寸与本次合成输出尺寸不一致",
        ));
    }
    let desc = canvas.desc();
    if desc.layout != ChannelLayout::Rgba
        || desc.depth != BitDepth::F32
        || desc.color.space != geom23_contracts::color::ColorSpace::Linear
    {
        return Err(SceneError::Invalid("复用的画布必须是线性 RGBA f32"));
    }
    let origin = options
        .region
        .map(|region| (region.x, region.y))
        .unwrap_or((0.0, 0.0));
    let mut context = Context {
        options: *options,
        output,
        origin,
        resources,
        stack: Vec::new(),
        cache: Some(cache),
    };
    fill_background(canvas, options.background);
    let root = scene.node(scene.root())?;
    if !root.visible {
        return Ok(());
    }
    for child in &root.children {
        composite_node_cached(scene, *child, canvas, &mut context)?;
    }
    Ok(())
}

/// 带缓存地组合一个节点进 `dst`；返回实际写入像素的包围盒（无缓存时等价于
/// [`composite_node_into`]）。穿透组自身不缓存，但仍按子节点逐个走这里。
fn composite_node_cached(
    scene: &Scene,
    id: NodeId,
    dst: &mut ImageBuffer,
    context: &mut Context<'_>,
) -> Result<Option<PixelRect>> {
    if context.cache.is_none() {
        return composite_node_into(scene, id, dst, context);
    }
    let node = scene.node(id)?;
    if !node.visible || node.opacity <= 0.0 {
        return Ok(None);
    }
    // 只有隔离组值得缓存（叶子层的重采样比查缓存便宜，且叶子层的结果依赖下层 backdrop）。
    // 穿透组本身不缓存，但它下面的隔离组走这条路径就能命中缓存（穿透组展开时逐个子节点
    // 走 `composite_node_cached`，不再掉回无缓存的 `composite_node_into`）。
    let cacheable = matches!(
        node.content,
        Content::Group {
            pass_through: false
        } | Content::SmartObject { .. }
    ) && node.mask.is_none()
        && node.clipping.is_none()
        && node.style.is_none();
    if !cacheable {
        return composite_node_into(scene, id, dst, context);
    }
    let generation = scene.version(id);
    let output = context.output;
    if let Some(cache) = context.cache.as_deref_mut() {
        if let Some((cached, bounds)) = cache.get_with_bounds(id, generation, output) {
            blend_layer(dst, &cached, node, bounds, output)?;
            return Ok(bounds);
        }
    }
    let (layer, bounds) = collect_layer(scene, id, context)?;
    let shared = match context.cache.as_deref_mut() {
        Some(cache) => cache.insert_with_bounds(id, generation, output, layer, bounds),
        None => {
            blend_layer(dst, &layer, node, bounds, output)?;
            return Ok(bounds);
        }
    };
    blend_layer(dst, &shared, node, bounds, output)?;
    Ok(bounds)
}

/// 把收集好的图层按节点的不透明度 / 混合模式叠进 `dst`；只混 `bounds` 圈出的那块区域。
///
/// `bounds == None` 表示整层全透明，什么都不混；`bounds` 是整幅时走全幅 [`blend`]，
/// 否则走 [`blend_rect`] —— 区域外一个像素都不碰。
fn blend_layer(
    dst: &mut ImageBuffer,
    layer: &ImageBuffer,
    node: &Node,
    bounds: Option<PixelRect>,
    output: Extent2D,
) -> Result<()> {
    let Some(rect) = bounds else {
        return Ok(());
    };
    let ctx = blend_context(node);
    if rect == full_rect(output) {
        blend(dst, layer, &ctx)?;
    } else {
        blend_rect(dst, layer, &ctx, rect)?;
    }
    Ok(())
}

/// 整幅像素矩形。
fn full_rect(size: Extent2D) -> PixelRect {
    PixelRect {
        x: 0,
        y: 0,
        width: size.width,
        height: size.height,
    }
}

/// 两块包围盒的并集：`None` 表示「一个非透明像素都没有」。
fn union_bounds(a: Option<PixelRect>, b: Option<PixelRect>) -> Option<PixelRect> {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some(a), Some(b)) => {
            let x0 = a.x.min(b.x);
            let y0 = a.y.min(b.y);
            let x1 = (a.x + a.width).max(b.x + b.width);
            let y1 = (a.y + a.height).max(b.y + b.height);
            Some(PixelRect {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
            })
        }
    }
}

/// 组合一个节点进 `dst`；返回这次往 `dst` 里实际写了像素的包围盒（`None` = 什么都没写）。
fn composite_node_into(
    scene: &Scene,
    id: NodeId,
    dst: &mut ImageBuffer,
    context: &mut Context<'_>,
) -> Result<Option<PixelRect>> {
    let node = scene.node(id)?;
    if !node.visible || node.opacity <= 0.0 {
        return Ok(None);
    }
    // 第六步的穿透组：不与组内先合成，直接和下层混合（自己的不透明度 / 混合模式因此不生效）。
    if let Content::Group { pass_through: true } = node.content {
        let mut bounds = None;
        for child in &node.children {
            // 穿透组不缓存自己，但子节点仍走带缓存的入口：下面的隔离组能命中缓存。
            bounds = union_bounds(bounds, composite_node_cached(scene, *child, dst, context)?);
        }
        return Ok(bounds);
    }
    // 调整图层直接改 backdrop，不产生自己的图层；整幅都可能被改到，按整幅记。
    if let Content::Adjustment { kind } = node.content {
        let resources = context
            .resources
            .ok_or(SceneError::MissingResource("调整图层参数"))?;
        let params = resources.require_adjustment(id, kind)?;
        params.apply(dst)?;
        return Ok(Some(full_rect(context.output)));
    }

    let (layer, bounds) = collect_layer(scene, id, context)?;
    blend_layer(dst, &layer, node, bounds, context.output)?;
    Ok(bounds)
}

fn blend_context(node: &Node) -> BlendContext {
    BlendContext {
        opacity: node.opacity,
        fill_opacity: 1.0,
        blend: node.blend,
        scope: BlendScope::Isolated,
        // 溶解类混合的抖动种子固定为 0：同一份场景重复组合必须得到同一张图（缓存按版本号复用）。
        seed: 0,
    }
}

/// 第 1～4 步：把节点自身的内容画进新图层，再套样式、蒙版、剪贴。
///
/// 返回 `(图层, 非透明像素包围盒)`：包围盒外的像素保证全透明（`None` = 整层全透明）；
/// 调用方据此只混有内容的那块区域（`blend_rect`），不用每层都扫整幅。
fn collect_layer(
    scene: &Scene,
    id: NodeId,
    context: &mut Context<'_>,
) -> Result<(ImageBuffer, Option<PixelRect>)> {
    let node = scene.node(id)?;
    if context.stack.contains(&id) {
        return Err(SceneError::Invalid("显示树成环（节点在自己的子树里）"));
    }
    context.stack.push(id);
    let outcome = collect_layer_body(scene, id, node, context);
    context.stack.pop();
    outcome
}

fn collect_layer_body(
    scene: &Scene,
    id: NodeId,
    node: &Node,
    context: &mut Context<'_>,
) -> Result<(ImageBuffer, Option<PixelRect>)> {
    // 内容坐标 → 输出缓冲坐标：世界变换后再减去区域原点。
    let world = scene.world_transform(id)?;
    let shift = translation(-context.origin.0, -context.origin.1);
    let content_to_buffer = multiply(&world, &shift);

    let (mut layer, mut bounds) = match &node.content {
        // 隔离组 / 智能对象：组内先合成到 `layer`，整体叠加由调用方做（第六步）。
        // 穿透组在组合入口已经展开；走到这里说明是嵌套调用（剪贴基底之类），同样按隔离处理。
        Content::Group { .. } | Content::SmartObject { .. } => {
            let mut layer = blank(context.output, TRANSPARENT);
            let mut bounds: Option<PixelRect> = None;
            let children: &[NodeId] = match &node.content {
                Content::SmartObject { scene: nested } => &scene.node(nested.root)?.children,
                _ => &node.children,
            };
            for child in children {
                bounds = union_bounds(
                    bounds,
                    composite_node_cached(scene, *child, &mut layer, context)?,
                );
            }
            (layer, bounds)
        }
        Content::Pixels { source } => (
            place_pixels(&source.handle(), &content_to_buffer, context.output)?,
            Some(full_rect(context.output)),
        ),
        Content::Vector {
            path,
            fill,
            stroke,
            stroke_color,
        } => rasterize_with_bounds(
            path.path(),
            *fill,
            stroke.as_ref(),
            *stroke_color,
            context.output,
            &content_to_buffer,
            context.options.samples,
        )?,
        Content::Text { layout } => {
            let resources = context
                .resources
                .ok_or(SceneError::MissingResource("文字层（字体 + 颜色）"))?;
            let fonts = resources.require_fonts()?;
            let color = resources.require_text_color(id)?;
            (
                rasterize_text(
                    layout.layout(),
                    fonts,
                    color,
                    context.output,
                    &content_to_buffer,
                    context.options.samples,
                )?,
                Some(full_rect(context.output)),
            )
        }
        Content::Adjustment { .. } => {
            return Err(SceneError::Invalid("调整图层不产生自己的图层"));
        }
    };

    // 第 2 步：图层样式（效果可能把像素扩到原包围盒以外，套了样式就按整幅兜底）。
    if let Some(reference) = node.style {
        let resources = context
            .resources
            .ok_or(SceneError::MissingResource("图层样式"))?;
        let effects = resources.require_style(reference)?;
        apply_effects(&mut layer, effects)?;
        bounds = Some(full_rect(context.output));
    }

    // 第 3 步：蒙版（这里不算蒙版后的实际范围，按整幅兜底）。
    if let Some(reference) = node.mask {
        let resources = context
            .resources
            .ok_or(SceneError::MissingResource("蒙版"))?;
        let mask = resources.require_mask(reference)?;
        apply_mask(&mut layer, mask)?;
        bounds = Some(full_rect(context.output));
    }

    // 第 4 步：剪贴——用基底节点的 alpha 当蒙版。本层 alpha 只会被乘小：
    // 结果非零 ⇒ 本层原来非零，所以原来的包围盒仍然罩得住，不用扩大。
    if let Some(base) = node.clipping {
        let (base_layer, _base_bounds) = collect_layer(scene, base, context)?;
        clip_by_alpha(&mut layer, &base_layer);
    }

    Ok((layer, bounds))
}

/// 第 4 步的实现：把本层 alpha 乘上基底 alpha（基底形状之外的像素被裁掉）。
fn clip_by_alpha(layer: &mut ImageBuffer, base: &ImageBuffer) {
    let channels = layer.channels() as usize;
    let base_channels = base.channels() as usize;
    for (pixel, base_pixel) in layer
        .data_mut()
        .chunks_exact_mut(channels)
        .zip(base.data().chunks_exact(base_channels))
    {
        if channels >= 4 && base_channels >= 4 {
            pixel[3] *= base_pixel[3];
        }
    }
}

/// 第 1 步的像素子步：把源像素按 `content_to_buffer` 重采样到输出缓冲尺寸。
///
/// 反向映射 + 双线性 + 边界外取透明（不是夹边）：夹边会把图层外的颜色拖出去。
pub fn place_pixels(
    source: &Arc<ImageBuffer>,
    content_to_buffer: &AffineTransform,
    output: Extent2D,
) -> Result<ImageBuffer> {
    let mut target = ImageBuffer::new(ImageDesc::new(output, ChannelLayout::Rgba, BitDepth::F32));
    let inverse_transform =
        inverse(content_to_buffer).ok_or(SceneError::Invalid("像素层变换不可逆（行列式为 0）"))?;
    let source_width = source.width() as f64;
    let source_height = source.height() as f64;
    let source_channels = source.channels() as usize;
    if source_channels < 4 {
        return Err(SceneError::Unsupported(
            "像素层要求 RGBA 缓冲（灰度 / 双通道请在 image 里先转出来）",
        ));
    }
    let data = source.data();
    let target_width = output.width as usize;
    let target_height = output.height as usize;
    let out = target.data_mut();
    for y in 0..target_height {
        for x in 0..target_width {
            let center = Point2D {
                x: x as f64 + 0.5,
                y: y as f64 + 0.5,
            };
            let local = crate::transform::apply(&inverse_transform, center);
            let sx = local.x - 0.5;
            let sy = local.y - 0.5;
            if sx < -1.0 || sy < -1.0 || sx > source_width || sy > source_height {
                continue;
            }
            let sample =
                sample_bilinear(data, source_width as usize, source_height as usize, sx, sy);
            let offset = (y * target_width + x) * 4;
            out[offset..offset + 4].copy_from_slice(&sample);
        }
    }
    Ok(target)
}

/// 双线性采样（线性、非预乘；边界外按透明处理）。
fn sample_bilinear(data: &[f32], width: usize, height: usize, x: f64, y: f64) -> [f32; 4] {
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = (x - x0) as f32;
    let fy = (y - y0) as f32;
    let mut result = [0.0_f32; 4];
    for (dx, dy, weight) in [
        (0_i64, 0_i64, (1.0 - fx) * (1.0 - fy)),
        (1, 0, fx * (1.0 - fy)),
        (0, 1, (1.0 - fx) * fy),
        (1, 1, fx * fy),
    ] {
        if weight <= 0.0 {
            continue;
        }
        let sx = x0 as i64 + dx;
        let sy = y0 as i64 + dy;
        if sx < 0 || sy < 0 || sx >= width as i64 || sy >= height as i64 {
            continue;
        }
        let offset = (sy as usize * width + sx as usize) * 4;
        for channel in 0..4 {
            result[channel] += data[offset + channel] * weight;
        }
    }
    result
}

const TRANSPARENT: Color4 = Color4 {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};

/// 建一块指定背景的线性 RGBA `f32` 画板（`ImageDesc::new` 默认线性、非预乘）。
///
/// 全透明背景直接走 `ImageBuffer::new`（零初始化，未写到的页不落盘）；其余背景按像素填充。
pub fn blank(size: Extent2D, background: Color4) -> ImageBuffer {
    let desc = ImageDesc::new(size, ChannelLayout::Rgba, BitDepth::F32);
    if background.r == 0.0 && background.g == 0.0 && background.b == 0.0 && background.a == 0.0 {
        return ImageBuffer::new(desc);
    }
    let mut buffer = ImageBuffer::new(desc);
    fill_background(&mut buffer, background);
    buffer
}

/// 把整块画布重写成背景色（整幅覆盖，上一帧的内容不会残留）。
fn fill_background(buffer: &mut ImageBuffer, background: Color4) {
    let pixel = [background.r, background.g, background.b, background.a];
    for slot in buffer.data_mut().chunks_exact_mut(4) {
        slot.copy_from_slice(&pixel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{AdjustmentKind, Fill, PathRef, PixelSource, TextLayoutRef};
    use crate::resources::AdjustmentParams;
    use crate::stroke::StrokeOptions;
    use geom23_contracts::curve::{FillRule, PathDesc, Segment};
    use geom23_contracts::layer::MaskRef;
    use geom23_image::adjust::Threshold;
    use geom23_image::effect::{ColorOverlay, LayerEffect};

    fn solid(color: [f32; 4], size: u32) -> Arc<ImageBuffer> {
        let mut buffer = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: size,
                height: size,
            },
            ChannelLayout::Rgba,
            BitDepth::F32,
        ));
        for pixel in buffer.data_mut().chunks_exact_mut(4) {
            pixel.copy_from_slice(&color);
        }
        Arc::new(buffer)
    }

    fn opaque_black() -> CompositeOptions {
        CompositeOptions::new(2, 2).with_background(Color4 {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        })
    }

    fn first_pixel(buffer: &ImageBuffer) -> [f32; 4] {
        let data = buffer.data();
        [data[0], data[1], data[2], data[3]]
    }

    /// 取一个 RGBA 像素（越界直接失败，测试里没有越界的情形）。
    fn px(buffer: &ImageBuffer, x: u32, y: u32) -> [f32; 4] {
        let pixel = buffer.pixel(x, y).expect("像素在缓冲内");
        [pixel[0], pixel[1], pixel[2], pixel[3]]
    }

    fn layer(color: [f32; 4]) -> Node {
        Node::new(Content::Pixels {
            source: PixelSource::shared(solid(color, 2)),
        })
    }

    fn square_path(size: f64) -> PathDesc {
        let a = Point2D { x: 0.0, y: 0.0 };
        let b = Point2D { x: size, y: 0.0 };
        let c = Point2D { x: size, y: size };
        let d = Point2D { x: 0.0, y: size };
        PathDesc {
            segments: vec![
                Segment::Line { a, b },
                Segment::Line { a: b, b: c },
                Segment::Line { a: c, b: d },
                Segment::Line { a: d, b: a },
            ],
            closed: true,
            fill: FillRule::NonZero,
            stroke: None,
        }
    }

    fn vector_layer(color: Color4) -> Node {
        Node::new(Content::Vector {
            path: PathRef::new(square_path(2.0)),
            fill: Fill::Color(color),
            stroke: None,
            stroke_color: None,
        })
    }

    #[test]
    fn background_only_scene_keeps_background() {
        let scene = Scene::new();
        let out = composite(&scene, &opaque_black()).expect("空场景可组合");
        assert_eq!(first_pixel(&out), [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn opaque_layer_replaces_background() {
        let mut scene = Scene::new();
        scene
            .insert(scene.root(), layer([1.0, 0.0, 0.0, 1.0]))
            .expect("挂层");
        let out = composite(&scene, &opaque_black()).expect("组合");
        let pixel = first_pixel(&out);
        assert!((pixel[0] - 1.0).abs() < 1e-4, "r = {}", pixel[0]);
        assert!(pixel[1].abs() < 1e-4 && pixel[2].abs() < 1e-4);
    }

    #[test]
    fn opacity_is_applied_by_blend() {
        let mut scene = Scene::new();
        scene
            .insert(scene.root(), layer([1.0, 0.0, 0.0, 1.0]).with_opacity(0.5))
            .expect("挂层");
        let out = composite(&scene, &opaque_black()).expect("组合");
        let pixel = first_pixel(&out);
        assert!((pixel[0] - 0.5).abs() < 1e-3, "r = {}", pixel[0]);
        assert!((pixel[3] - 1.0).abs() < 1e-3, "黑底上 alpha 应为 1");
    }

    #[test]
    fn invisible_and_zero_opacity_nodes_are_skipped() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                layer([1.0, 1.0, 1.0, 1.0]).with_visible(false),
            )
            .expect("挂隐藏层");
        scene
            .insert(scene.root(), layer([1.0, 1.0, 1.0, 1.0]).with_opacity(0.0))
            .expect("挂零不透明层");
        let out = composite(&scene, &opaque_black()).expect("组合");
        assert_eq!(first_pixel(&out), [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn isolated_group_applies_opacity_once() {
        let mut scene = Scene::new();
        let group = scene
            .insert(scene.root(), Node::group(false).with_opacity(0.5))
            .expect("组");
        scene
            .insert(group, layer([1.0, 0.0, 0.0, 1.0]))
            .expect("组内层");
        let out = composite(&scene, &opaque_black()).expect("组合");
        let pixel = first_pixel(&out);
        assert!((pixel[0] - 0.5).abs() < 1e-3, "r = {}", pixel[0]);
    }

    #[test]
    fn pass_through_group_does_not_apply_its_own_opacity() {
        let mut scene = Scene::new();
        let group = scene
            .insert(scene.root(), Node::group(true).with_opacity(0.5))
            .expect("穿透组");
        scene
            .insert(group, layer([1.0, 0.0, 0.0, 1.0]))
            .expect("组内层");
        let out = composite(&scene, &opaque_black()).expect("组合");
        let pixel = first_pixel(&out);
        assert!((pixel[0] - 1.0).abs() < 1e-3, "穿透组不整体叠加");
    }

    #[test]
    fn vector_layer_is_rasterized_into_the_plate() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                vector_layer(Color4 {
                    r: 0.0,
                    g: 1.0,
                    b: 0.0,
                    a: 1.0,
                }),
            )
            .expect("矢量层");
        let out = composite(&scene, &opaque_black()).expect("组合");
        let pixel = first_pixel(&out);
        assert!((pixel[1] - 1.0).abs() < 1e-3, "g = {}", pixel[1]);
    }

    #[test]
    fn vector_stroke_reaches_outside_the_fill() {
        let mut scene = Scene::new();
        let mut node = Node::new(Content::Vector {
            path: PathRef::new(square_path(1.0)),
            fill: Fill::Color(Color4 {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }),
            stroke: Some(StrokeOptions::solid(4.0)),
            stroke_color: None,
        });
        // 线宽 4 居中：带覆盖 [-2, 3]，所以 (2, 2) 处被描边覆盖。
        scene.insert(scene.root(), node.clone()).expect("带描边");
        let out = composite(&scene, &CompositeOptions::new(3, 3)).expect("组合");
        assert!(px(&out, 2, 2)[3] > 0.5, "描边把覆盖撑出去");

        node.content = match node.content {
            Content::Vector {
                path,
                fill,
                stroke_color,
                ..
            } => Content::Vector {
                path,
                fill,
                stroke: None,
                stroke_color,
            },
            other => other,
        };
        let mut plain_scene = Scene::new();
        plain_scene
            .insert(plain_scene.root(), node)
            .expect("无描边");
        let plain = composite(&plain_scene, &CompositeOptions::new(3, 3)).expect("组合");
        assert_eq!(px(&plain, 2, 2)[3], 0.0, "只有 1×1 填充时那里是空的");
    }

    #[test]
    fn pixel_layer_transform_moves_content() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                Node::new(Content::Pixels {
                    source: PixelSource::shared(solid([1.0, 0.0, 0.0, 1.0], 1)),
                })
                .with_transform(crate::transform::translation(1.0, 0.0)),
            )
            .expect("移位层");
        let out = composite(&scene, &CompositeOptions::new(2, 1)).expect("组合");
        assert_eq!(px(&out, 0, 0)[3], 0.0, "原位置空出来");
        assert!((px(&out, 1, 0)[0] - 1.0).abs() < 1e-4, "平移后到位");
    }

    #[test]
    fn small_pixel_layer_is_placed_at_origin() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                Node::new(Content::Pixels {
                    source: PixelSource::shared(solid([0.0, 0.0, 1.0, 1.0], 1)),
                }),
            )
            .expect("1×1 层");
        let out = composite(&scene, &CompositeOptions::new(2, 2)).expect("组合");
        assert!((px(&out, 0, 0)[2] - 1.0).abs() < 1e-4, "左上角是层内容");
        assert_eq!(px(&out, 1, 1)[3], 0.0, "其余保持透明");
    }

    #[test]
    fn mask_multiplies_alpha() {
        let mut scene = Scene::new();
        let id = scene
            .insert(
                scene.root(),
                layer([1.0, 0.0, 0.0, 1.0]).with_mask(MaskRef(1)),
            )
            .expect("蒙版层");
        let _ = id;
        let mut resources = SceneResources::new();
        let mut mask = ImageBuffer::new(ImageDesc::new(
            Extent2D {
                width: 2,
                height: 2,
            },
            ChannelLayout::Gray,
            BitDepth::F32,
        ));
        mask.data_mut().fill(0.25);
        resources.insert_mask(MaskRef(1), geom23_image::mask::LayerMask::new(mask));
        let out = composite_with(&scene, &CompositeOptions::new(2, 2), Some(&resources))
            .expect("带蒙版组合");
        assert!((px(&out, 0, 0)[3] - 0.25).abs() < 1e-4, "alpha 被蒙版乘");

        // 没给资源表时必须报缺资源，不能当无蒙版。
        assert!(matches!(
            composite(&scene, &CompositeOptions::new(2, 2)),
            Err(SceneError::MissingResource(_))
        ));
    }

    #[test]
    fn layer_style_color_overlay_is_applied() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                layer([1.0, 0.0, 0.0, 1.0]).with_style(crate::node::LayerStyleRef::new(1)),
            )
            .expect("样式层");
        let mut resources = SceneResources::new();
        resources.insert_style(
            crate::node::LayerStyleRef::new(1),
            vec![LayerEffect::ColorOverlay(ColorOverlay {
                color: Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                ..ColorOverlay::new()
            })],
        );
        let mut options = CompositeOptions::new(2, 2);
        options.background = TRANSPARENT;
        let out = composite_with(&scene, &options, Some(&resources)).expect("样式组合");
        // ColorOverlay（黑）把颜色替换掉，alpha 保持。
        let pixel = px(&out, 0, 0);
        assert!(pixel[0] < 1e-3, "r = {}", pixel[0]);
        assert!((pixel[3] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn clipping_limits_the_layer_to_the_base_alpha() {
        let mut scene = Scene::new();
        // 基底：1×1 不透明像素放在左上（画板 2×2）。
        let base = scene
            .insert(
                scene.root(),
                Node::new(Content::Pixels {
                    source: PixelSource::shared(solid([0.0, 1.0, 0.0, 1.0], 1)),
                }),
            )
            .expect("基底");
        scene
            .insert(
                scene.root(),
                layer([1.0, 0.0, 0.0, 1.0]).with_clipping(base),
            )
            .expect("剪贴层");
        let out = composite(&scene, &CompositeOptions::new(2, 2)).expect("组合");
        assert!((px(&out, 0, 0)[0] - 1.0).abs() < 1e-4, "基底内保留本层颜色");
        assert_eq!(px(&out, 1, 1)[3], 0.0, "基底外被裁掉");
    }

    #[test]
    fn adjustment_layer_changes_backdrop_in_place() {
        let mut scene = Scene::new();
        scene
            .insert(scene.root(), layer([0.25, 0.25, 0.25, 1.0]))
            .expect("底图");
        let id = scene
            .insert(
                scene.root(),
                Node::new(Content::Adjustment {
                    kind: AdjustmentKind::Threshold,
                }),
            )
            .expect("调整层");
        let mut resources = SceneResources::new();
        resources.insert_adjustment(id, AdjustmentParams::Threshold(Threshold { level: 0.1 }));
        let out = composite_with(&scene, &opaque_black(), Some(&resources)).expect("调整");
        assert!((px(&out, 0, 0)[0] - 1.0).abs() < 1e-4, "阈值把灰变白");

        assert!(matches!(
            composite(&scene, &opaque_black()),
            Err(SceneError::MissingResource(_))
        ));
    }

    #[test]
    fn text_layer_is_rasterized_with_font_and_color_from_resources() {
        use geom23_contracts::font::FaceId;
        use geom23_text::bidi::TextDirection;
        use geom23_text::face::FontFaceRef;
        use geom23_text::fontdata::FontData;
        use geom23_text::line::{Line, PlacedRun};
        use geom23_text::shaping::{GlyphRun, ShapedGlyph};
        use geom23_text::store::FontStore;

        // 夹具字体：字形 1 是占满 em 的正方形，unitsPerEm = 100。
        let font =
            FontData::parse(geom23_text::tests_support::tiny_font_bytes()).expect("夹具字体");
        let mut fonts = FontStore::new();
        fonts.insert(FaceId(1), font);

        let run = GlyphRun {
            font: FontFaceRef {
                face: FaceId(1),
                family: "Tiny".into(),
            },
            direction: TextDirection::LeftToRight,
            glyphs: vec![ShapedGlyph::new(1, 0, 4.0)],
        };
        // 4pt 字、基线 4：字形覆盖 [0,4)×[0,4)，正好压住画板左上 4×4。
        let line = Line::new(
            0.0,
            4.0,
            4.0,
            vec![PlacedRun::new(run, [0.0, 0.0], 4.0)],
            4.0,
        );
        let layout = geom23_text::line::Layout::from_lines(vec![line]);

        let mut scene = Scene::new();
        let id = scene
            .insert(
                scene.root(),
                Node::new(Content::Text {
                    layout: TextLayoutRef::new(layout),
                }),
            )
            .expect("文字层");

        // 没给资源表：报缺资源，不静默画空白。
        assert!(matches!(
            composite(&scene, &CompositeOptions::new(4, 4)),
            Err(SceneError::MissingResource(_))
        ));

        let mut resources = SceneResources::new();
        resources.set_fonts(Arc::new(fonts));
        resources.insert_text_color(
            id,
            Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        );
        let out = composite_with(&scene, &CompositeOptions::new(8, 8), Some(&resources))
            .expect("文字层组合");
        assert!(
            px(&out, 1, 1)[3] > 0.99,
            "字形内部被画到：{}",
            px(&out, 1, 1)[3]
        );
        assert_eq!(px(&out, 6, 6)[3], 0.0, "字形外保持透明");
    }

    #[test]
    fn region_outputs_only_that_area() {
        let mut scene = Scene::new();
        scene
            .insert(
                scene.root(),
                Node::new(Content::Pixels {
                    source: PixelSource::shared(solid([1.0, 0.0, 0.0, 1.0], 4)),
                }),
            )
            .expect("整幅层");
        let options = CompositeOptions::new(4, 4).with_region(Rect2D {
            x: 2.0,
            y: 2.0,
            width: 2.0,
            height: 2.0,
        });
        let out = composite(&scene, &options).expect("区域组合");
        assert_eq!((out.width(), out.height()), (2, 2));
        assert!((px(&out, 0, 0)[0] - 1.0).abs() < 1e-4, "区域里仍是该层内容");
    }

    #[test]
    fn cache_reuses_untouched_groups() {
        let mut scene = Scene::new();
        let group = scene.insert(scene.root(), Node::group(false)).expect("组");
        scene
            .insert(group, layer([1.0, 0.0, 0.0, 1.0]))
            .expect("组内层");
        let other = scene
            .insert(scene.root(), Node::group(false))
            .expect("另一组");
        scene
            .insert(other, layer([0.0, 1.0, 0.0, 1.0]))
            .expect("另一组内层");

        let mut cache = CompositionCache::new(8);
        let options = CompositeOptions::new(2, 2);
        composite_cached(&scene, &options, None, &mut cache).expect("首轮");
        let stats_after_first = cache.stats();
        assert_eq!(stats_after_first.misses, 2, "两个组各算一次");

        // 只改第二个组里的层：第一个组应命中缓存。
        let child = scene
            .node(other)
            .expect("组")
            .children
            .first()
            .copied()
            .expect("有子");
        scene.node_mut(child).expect("改层").opacity = 0.5;

        composite_cached(&scene, &options, None, &mut cache).expect("第二轮");
        let stats = cache.stats();
        assert!(stats.hits >= 1, "未改动的组应命中，实测 {:?}", stats);
    }

    #[test]
    fn isolated_group_inside_pass_through_group_hits_cache() {
        let mut scene = Scene::new();
        let pass = scene
            .insert(scene.root(), Node::group(true))
            .expect("穿透组");
        let inner = scene.insert(pass, Node::group(false)).expect("隔离组");
        scene
            .insert(inner, layer([1.0, 0.0, 0.0, 1.0]))
            .expect("隔离组内层");

        let mut cache = CompositionCache::new(8);
        let options = CompositeOptions::new(2, 2);
        let first = composite_cached(&scene, &options, None, &mut cache).expect("首轮");
        let stats_first = cache.stats();
        assert_eq!(stats_first.misses, 1, "穿透组下的隔离组首轮算一次");
        assert!((px(&first, 0, 0)[0] - 1.0).abs() < 1e-3, "首轮出图正确");

        let second = composite_cached(&scene, &options, None, &mut cache).expect("次轮");
        let stats_second = cache.stats();
        assert_eq!(
            stats_second.misses, stats_first.misses,
            "次轮不该再算隔离组（实测 {:?}）",
            stats_second
        );
        assert!(
            stats_second.hits >= 1,
            "穿透组下的隔离组次轮应命中缓存（实测 {:?}）",
            stats_second
        );
        assert_eq!(first.data(), second.data(), "命中缓存与首轮逐像素一致");
    }

    #[test]
    fn cached_composite_matches_uncached_and_canvas_reuse_rewrites_background() {
        let mut scene = Scene::new();
        let group = scene.insert(scene.root(), Node::group(false)).expect("组");
        scene
            .insert(
                group,
                vector_layer(Color4 {
                    r: 0.2,
                    g: 0.4,
                    b: 0.6,
                    a: 0.8,
                }),
            )
            .expect("矢量层");
        scene
            .insert(scene.root(), layer([0.1, 0.2, 0.3, 0.5]))
            .expect("像素层");
        let options = opaque_black().with_samples(2);
        let expected = composite(&scene, &options).expect("无缓存合成");
        let mut cache = CompositionCache::new(8);
        let first = composite_cached(&scene, &options, None, &mut cache).expect("缓存首轮");
        assert_eq!(
            first.data(),
            expected.data(),
            "缓存首轮应与无缓存逐像素一致"
        );

        let output = options.output_size().expect("输出尺寸");
        let mut canvas =
            ImageBuffer::new(ImageDesc::new(output, ChannelLayout::Rgba, BitDepth::F32));
        for slot in canvas.data_mut() {
            *slot = 0.75;
        }
        composite_cached_into(&scene, &options, None, &mut cache, &mut canvas)
            .expect("复用画布合成");
        assert_eq!(
            canvas.data(),
            expected.data(),
            "脏画布复用后背景应整幅重写、结果与整幅合成一致"
        );
        composite_cached_into(&scene, &options, None, &mut cache, &mut canvas)
            .expect("缓存命中路径");
        assert_eq!(canvas.data(), expected.data(), "命中路径同样一致");
    }

    #[test]
    fn zero_size_plate_is_rejected() {
        let scene = Scene::new();
        let options = CompositeOptions::new(0, 4);
        assert!(matches!(
            composite(&scene, &options),
            Err(SceneError::Invalid(_))
        ));
    }
}
