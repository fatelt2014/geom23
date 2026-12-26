// 代码风格鸿蒙化
// USD 未涉及：本文件把声明式画布落成 `geom23_scene2d::Scene`（显示树 + 动画曲线 + 合成 + 视图），
// 不涉及 USD 场景 / 相机 / 灯光（2D 案例沿用 V2「USD 未涉及」口径）。
//! 实现层（引擎内部）：[`Backdrop`] —— 把声明式 [`Canvas`] 落成 V3 的 2D 显示树，并按帧驱动它。
//!
//! # 口径（与 V2 `10_graphic_2d` 对齐，全部走 V3 契约）
//!
//! - **图层**：每个声明过的层号一个**隔离编组**（`Node::group(false)`），直接挂在根下（先挂的在下）；
//!   网格单独一个隔离编组并在最底；**当前视图变换就挂在每个图层编组自己的 `transform` 上**
//!   （不套穿透视口组——`composite_cached` 遇到穿透组会递归走 `composite_node_into`，绕过隔离组缓存，
//!   当时 `CacheStats` 实测 `hits=0`；见协作看板）。
//! - **颜色**：声明颜色是线性非预乘 `Color4`（`Paint::from_hex` 已在样式层折过 sRGB→线性）。
//!   描边色走 `Content::filled_stroked(.., stroke_color: Some(..))`（V3 反向修补的显式描边色口径），
//!   只描边走 `Content::stroked(.., 描边色)`。
//! - **动画**：`ShapeEdit` 的帧号采样折成 `AnimCurve` 的 `Float` 关键帧（时间 = 帧号 / fps 秒）；
//!   [`Backdrop::set_frame`] 求值后写节点 `transform`（绕图形中心旋转 `T(-c)·R(θ)·T(c)`；纵向位移 `T(0, dy)`），
//!   曲线不直接改几何。
//! - **视图**：内容外接盒 + 动画余量 [`MOTION_MARGIN`] 等比适配进输出画幅（四周留 [`SCREEN_PADDING`]）得到
//!   基准视图；交互（滚轮缩放 / 拖动平移）在基准视图上复合。
//! - **合成**：`composite_cached` 按隔离组版本缓存——动画只改个别图层子节点，其余图层的 `node_mut`
//!   不碰它们，版本不变即命中缓存；视图变化写的是图层编组自身的 `transform`，`node_mut` 推进该组版本，
//!   该组缓存自然失效（无需整树 `touch`）。
//! - **网格**：按当前视图反算可见的设计稿范围，对齐 [`Grid::step`] 整数倍的全部横竖线合成**一条**
//!   `PathDesc`（一个矢量节点），视图变化时重算。

use std::collections::HashSet;
use std::time::Instant;

use geom23_anim::curve::AnimCurve;
use geom23_anim::keyframe::KeyValue;
use geom23_anim::time::TimeCode;
use geom23_contracts::base::{Color4, Extent2D, Rect2D};
use geom23_contracts::curve::{CapStyle, JoinStyle, PathDesc, StrokeStyle};
use geom23_contracts::space::AffineTransform;
use geom23_geom2d::path::Path;
use geom23_geom2d::{basic, conic, poly};
use geom23_image::buffer::ImageBuffer;
use geom23_scene2d::cache::CompositionCache;
use geom23_scene2d::composite::{
    blank, composite_cached, composite_cached_into, composite_node_into_with_options,
    CompositeOptions,
};
use geom23_scene2d::content::{Content, PathRef};
use geom23_scene2d::extent;
use geom23_scene2d::id::NodeId;
use geom23_scene2d::node::Node;
use geom23_scene2d::scene::Scene;
use geom23_scene2d::stroke::{StrokeAlign, StrokeOptions};
use geom23_scene2d::transform::{multiply, rotate_about, scaling, transformed_bounds, translation};

use crate::canvas::Canvas;
use crate::error::StudioError;
use crate::shape::{Geometry, Samples, Shape, FIRST_VERTEX_UP, STAR_INNER_RATIO};
use crate::style::{Grid, Vec2};

/// 内容外接盒外扩的设计稿余量：兜住描边半宽（最大 4）与动画摆动（旋转最远到半径 70、纵向位移 ±18）。
pub const MOTION_MARGIN: f64 = 80.0;

/// 视图适配时输出画幅四周留的像素边距。
pub const SCREEN_PADDING: f64 = 24.0;

/// 缩放下限（相对基准视图的倍率）。
pub const MIN_ZOOM_RATIO: f64 = 0.25;

/// 缩放上限（相对基准视图的倍率）。
pub const MAX_ZOOM_RATIO: f64 = 16.0;

/// 网格底格层的登记名。
pub const GRID_LAYER_NAME: &str = "网格（无限画布底格）";

/// 图层登记：层号（网格底格为 `None`）、名字、对应的编组节点号。
///
/// `geom23_scene2d::Node` 没有名称字段，图层名在这里并列登记（见协作看板）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// 声明的层号（0 底）；无限画布底格层为 `None`（在最底层）。
    pub number: Option<u8>,
    /// 图层名（仅供打印 / 上层挂载时区分）。
    pub name: String,
    /// 图层对应的编组节点号（`Scene::children` 取它下面的图形节点）。
    pub node: NodeId,
}

/// 一条动画轨道（节点号 + 旋转中心 + 旋转 / 纵向位移曲线）。
struct Animated {
    /// 被驱动的图形节点。
    node: NodeId,
    /// 旋转中心（设计稿坐标）。
    center: Vec2,
    /// 旋转曲线（度，顺时针为正）。
    rotate: Option<AnimCurve>,
    /// 纵向位移曲线（设计稿单位，正向下）。
    translate_y: Option<AnimCurve>,
    /// 图形自带通用仿射（`Shape::transform`；先动画、后本矩阵）。
    base: AffineTransform,
}

/// 无限画布底格层：编组下的唯一网格节点 + 底格配置。
struct GridLayer {
    /// 网格矢量节点。
    node: NodeId,
    /// 底格配置。
    grid: Grid,
}

/// 一幅落成 V3 显示树的画面：树 + 视图 + 图层登记 + 动画轨道 + 输出尺寸。
pub struct Backdrop {
    scene: Scene,
    /// 基准视图（内容外接盒适配进输出画幅，交互前的视图）。
    base_view: AffineTransform,
    /// 当前视图（基准视图 ∘ 交互平移缩放）——挂在每个图层编组自己的 `transform` 上。
    view: AffineTransform,
    layers: Vec<Layer>,
    animated: Vec<Animated>,
    frame: f64,
    fps: f64,
    time_range: (f64, f64),
    grid: Option<GridLayer>,
    width: u32,
    height: u32,
    background: Color4,
    /// 静态前缀（不包含整体动画图层）的已合成底图；视图 / 尺寸变化时失效。
    static_canvas: Option<ImageBuffer>,
    /// 静态底图对应的合成采样档。
    static_samples: u32,
    /// 静态底图是否需要重建。
    static_dirty: bool,
    /// 可安全按“静态底图 + 动态叶子”分层的顶层动画组及其动画叶子。
    dynamic_layers: Vec<(NodeId, Vec<NodeId>)>,
    /// 当前显示树是否存在可跳过的顶层动态后缀。
    layered_animation: bool,
}

impl Backdrop {
    /// 把声明式 [`Canvas`] 落成 `width × height` 像素输出的显示树（停在第 0 帧）。
    ///
    /// 根下**直接**挂各图层隔离编组（网格层在最底，其后按层号升序）：不套穿透视口组，
    /// `composite_cached` 才能对每个图层组走缓存；视图变换逐个写在各图层编组上。
    pub fn compile(canvas: &Canvas, width: u32, height: u32) -> Result<Self, StudioError> {
        if width == 0 || height == 0 {
            return Err(StudioError::new("画幅宽高必须至少 1 像素"));
        }
        let mut scene = Scene::new();
        let root = scene.root();
        let fps = canvas.fps();

        // ① 图层登记（先定根下顺序：网格层最底，再按层号升序的隔离编组）。
        let mut layers: Vec<Layer> = Vec::new();
        let mut grid_group: Option<NodeId> = None;
        if let Some(grid) = canvas.grid() {
            let step = grid.step;
            if !(step.is_finite() && step > 0.0) {
                return Err(StudioError::new(format!(
                    "无限画布底格间距必须是正的有限数，实际 {step}"
                )));
            }
            let layer_node = scene
                .insert(root, Node::group(false))
                .map_err(|error| StudioError::new(format!("挂网格层失败：{error}")))?;
            grid_group = Some(layer_node);
            layers.push(Layer {
                number: None,
                name: String::from(GRID_LAYER_NAME),
                node: layer_node,
            });
        }
        let numbers: Vec<u8> = canvas.layers().keys().copied().collect();
        let mut groups: Vec<(u8, NodeId)> = Vec::with_capacity(numbers.len());
        for &number in &numbers {
            let node = scene
                .insert(root, Node::group(false))
                .map_err(|error| StudioError::new(format!("挂图层 {number} 编组失败：{error}")))?;
            groups.push((number, node));
            layers.push(Layer {
                number: Some(number),
                name: format!("{number} 图层"),
                node,
            });
        }

        // ② 各层图形：几何 → 路径 → 内容节点；并量内容外接盒、登记动画轨道。
        let mut piece = Piece {
            scene: &mut scene,
            animated: Vec::new(),
            bounds: None,
            fps,
        };
        for &(number, group) in &groups {
            let shapes = canvas
                .layers()
                .get(&number)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            for shape in shapes {
                piece.place(group, shape)?;
            }
        }
        let animated = std::mem::take(&mut piece.animated);
        let bounds = piece.bounds;
        drop(piece);
        let content_bounds =
            bounds.ok_or_else(|| StudioError::new("画面没有任何图形，无法适配视图"))?;

        // ③ 基准视图：内容外接盒 + 动画余量 → 输出画幅（等比缩放 + 居中）；
        //    当前视图变换写到根下每个图层编组自己的 `transform`。
        let framed = Rect2D {
            x: content_bounds.x - MOTION_MARGIN,
            y: content_bounds.y - MOTION_MARGIN,
            width: content_bounds.width + 2.0 * MOTION_MARGIN,
            height: content_bounds.height + 2.0 * MOTION_MARGIN,
        };
        let base_view = fit_view(&framed, width, height);
        for layer in &layers {
            scene
                .node_mut(layer.node)
                .map_err(|error| StudioError::new(format!("写图层变换失败：{error}")))?
                .transform = base_view;
        }

        // ④ 无限画布底格：网格层编组下的唯一矢量节点（路径按基准视图算一次）。
        let grid = match (canvas.grid(), grid_group) {
            (Some(grid), Some(layer_node)) => {
                let desc =
                    geom23_geom2d::grid::grid_path_in_view(&base_view, grid.step, width, height);
                let node = scene
                    .insert(layer_node, Node::new(grid_content(&grid, desc)))
                    .map_err(|error| StudioError::new(format!("挂网格节点失败：{error}")))?;
                Some(GridLayer { node, grid })
            }
            _ => None,
        };

        let mut backdrop = Self {
            scene,
            base_view,
            view: base_view,
            layers,
            animated,
            frame: f64::NAN,
            fps,
            time_range: canvas.time_range_value(),
            grid,
            width,
            height,
            background: canvas.background().to_color4(),
            static_canvas: None,
            static_samples: 0,
            static_dirty: true,
            dynamic_layers: Vec::new(),
            layered_animation: false,
        };
        backdrop.configure_dynamic_layers();
        backdrop.set_frame(0.0)?;
        backdrop.dump_structure_for_w3();
        let samples = crate::renderer::antialias::backdrop_samples();
        let mut cache = CompositionCache::new(16);
        backdrop.rebuild_static_base(&mut cache, samples)?;
        Ok(backdrop)
    }

    /// 显示树（交 `composite` / `composite_cached` 合成，或给上层挂载同一份画面）。
    #[must_use]
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// 当前视图变换（`p' = p · 当前视图`，设计稿坐标 → 输出像素）。
    #[must_use]
    pub fn view(&self) -> AffineTransform {
        self.view
    }

    /// 基准视图（内容适配进输出画幅，交互前的视图）。
    #[must_use]
    pub fn base_view(&self) -> AffineTransform {
        self.base_view
    }

    /// 图层登记（第 0 条是网格底格层（若挂了无限画布），其后是各矢量图层，按层号升序）。
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// 输出像素尺寸 `(宽, 高)`。
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// 当前停在第几帧（舞台帧号）。
    #[must_use]
    pub fn frame(&self) -> f64 {
        self.frame
    }

    /// 舞台帧率（fps）。
    #[must_use]
    pub fn fps(&self) -> f64 {
        self.fps
    }

    /// 舞台时间范围（帧号，`(起点, 终点)`）。
    #[must_use]
    pub fn time_range(&self) -> (f64, f64) {
        self.time_range
    }

    /// 底色（线性非预乘）。
    #[must_use]
    pub fn background(&self) -> Color4 {
        self.background
    }

    /// 采样到第 `frame` 帧：各动画曲线按 `frame / fps` 秒求值，写进节点 `transform`。
    pub fn set_frame(&mut self, frame: f64) -> Result<(), StudioError> {
        if (frame - self.frame).abs() <= f64::EPSILON {
            return Ok(());
        }
        let time = TimeCode::new(frame / self.fps);
        for animated in &self.animated {
            let radians = animated
                .rotate
                .as_ref()
                .map_or(0.0, |curve| eval_float(curve, time).to_radians());
            let dy = animated
                .translate_y
                .as_ref()
                .map_or(0.0, |curve| eval_float(curve, time));
            // 先动画（绕基准几何中心旋转 + 纵向位移）、后图形自带通用仿射（`Shape::transform`）。
            let anim = if radians == 0.0 && dy == 0.0 {
                AffineTransform::IDENTITY
            } else {
                let center = animated.center.to_point();
                multiply(&rotate_about(center, radians), &translation(0.0, dy))
            };
            let transform = multiply(&anim, &animated.base);
            self.scene
                .node_mut(animated.node)
                .map_err(|error| StudioError::new(format!("动画采样写节点失败：{error}")))?
                .transform = transform;
        }
        self.frame = frame;
        Ok(())
    }

    /// 换视图：把当前视图写到每个图层编组自己的 `transform`（`node_mut` 推进该组版本，
    /// 缓存按键含节点自身版本 → 自然失效；不碰兄弟节点也不整树 `touch`）→ 网格按新可见范围重算。
    pub fn set_view(&mut self, view: AffineTransform) -> Result<(), StudioError> {
        self.view = view;
        self.static_dirty = true;
        for layer in &self.layers {
            self.scene
                .node_mut(layer.node)
                .map_err(|error| StudioError::new(format!("写图层变换失败：{error}")))?
                .transform = view;
        }
        self.rebuild_grid()
    }

    /// 按输出像素平移视图 `(dx, dy)`（拖动平移）。
    pub fn pan_by(&mut self, dx: f64, dy: f64) -> Result<(), StudioError> {
        if !(dx.is_finite() && dy.is_finite()) || (dx == 0.0 && dy == 0.0) {
            return Ok(());
        }
        let view = multiply(&self.view, &translation(dx, dy));
        self.set_view(view)
    }

    /// 以输出像素点 `anchor` 为锚缩放 `factor` 倍（>1 放大）；超出 [`MIN_ZOOM_RATIO`]..=[`MAX_ZOOM_RATIO`] 的倍率直接忽略。
    pub fn zoom_at(&mut self, anchor: Vec2, factor: f64) -> Result<(), StudioError> {
        if !factor.is_finite() || factor <= 0.0 {
            return Ok(());
        }
        let next = multiply(
            &multiply(
                &multiply(&self.view, &translation(-anchor.x, -anchor.y)),
                &scaling(factor, factor),
            ),
            &translation(anchor.x, anchor.y),
        );
        let base_scale = self.base_view.rows()[0][0].abs().max(1e-9);
        let ratio = next.rows()[0][0].abs() / base_scale;
        if !(MIN_ZOOM_RATIO..=MAX_ZOOM_RATIO).contains(&ratio) {
            return Ok(());
        }
        self.set_view(next)
    }

    /// 视图回到基准（内容适配画幅）。
    pub fn reset_view(&mut self) -> Result<(), StudioError> {
        let base = self.base_view;
        self.set_view(base)
    }

    /// W3_TEMP_PROBE：打印 2D 场景真实节点结构，确认动画组 / clip / effect / 嵌套组形态。
    fn dump_structure_for_w3(&self) {
        let enabled = std::env::var_os("GEOM23_W3_BACKDROP_PROBE")
            .is_some_and(|value| !value.is_empty() && value != "0");
        if !enabled {
            return;
        }
        let animated: HashSet<NodeId> = self.animated.iter().map(|item| item.node).collect();
        eprintln!(
            "W3_2D_TREE_BEGIN size={}x{} layers={} animated={} layered_safe={}",
            self.width,
            self.height,
            self.layers.len(),
            animated.len(),
            self.layered_animation,
        );
        fn walk(scene: &Scene, id: NodeId, depth: usize, animated: &HashSet<NodeId>) {
            let Ok(node) = scene.node(id) else {
                eprintln!("W3_2D_NODE depth={depth} id={id:?} missing");
                return;
            };
            let children = scene.children(id).unwrap_or(&[]);
            eprintln!(
                "W3_2D_NODE depth={depth} id={id:?} tag={} children={} visible={} opacity={:.4} blend={:?} mask={} clip={} style={} animated={} transform={:?}",
                node.content.tag(),
                children.len(),
                node.visible,
                node.opacity,
                node.blend,
                node.mask.is_some(),
                node.clipping.is_some(),
                node.style.is_some(),
                animated.contains(&id),
                node.transform,
            );
            for child in children {
                walk(scene, *child, depth + 1, animated);
            }
        }
        walk(&self.scene, self.scene.root(), 0, &animated);
        eprintln!("W3_2D_TREE_END");
    }

    /// 合成一帧：`composite_cached` 走隔离组缓存（只改个别图层时其余图层命中缓存）。
    ///
    /// `samples` 是每像素子采样数（抗锯齿）：1 = 最快，4 = 与默认出图同口径。
    pub fn render(
        &mut self,
        cache: &mut CompositionCache,
        samples: u32,
    ) -> Result<ImageBuffer, StudioError> {
        let options = CompositeOptions::new(self.width, self.height)
            .with_background(self.background)
            .with_samples(samples);
        composite_cached(&self.scene, &options, None, cache)
            .map_err(|error| StudioError::new(format!("合成失败：{error}")))
    }

    /// 合成一帧进调用方复用的画布（`canvas` 尺寸不符 / 为空时按输出尺寸重建）。
    ///
    /// 与 [`Self::render`] 同一口径，只是跨帧复用同一块 `ImageBuffer`：省掉每帧新分配画布 +
    /// 首次写入的缺页清零（1280×720 RGBA f32 一块 14.7 MB），背景由 `composite_cached_into` 整幅重写。
    pub fn render_into(
        &mut self,
        cache: &mut CompositionCache,
        samples: u32,
        canvas: &mut Option<ImageBuffer>,
    ) -> Result<(), StudioError> {
        let options = CompositeOptions::new(self.width, self.height)
            .with_background(self.background)
            .with_samples(samples);
        let w3_probe = std::env::var_os("GEOM23_W3_BACKDROP_PROBE")
            .is_some_and(|value| !value.is_empty() && value != "0");
        let w3_start = Instant::now();
        let mut w3_copy_ns = 0_u128;
        let mut w3_dynamic_ns = 0_u128;
        let mut w3_full_ns = 0_u128;
        let mut w3_mode = "full";
        let output = options
            .output_size()
            .map_err(|error| StudioError::new(format!("合成失败：{error}")))?;

        if self.layered_animation {
            if self.static_dirty || self.static_canvas.is_none() || self.static_samples != samples {
                self.rebuild_static_base(cache, samples)?;
            }
            if let Some(base) = self.static_canvas.as_ref() {
                if canvas.as_ref().map(ImageBuffer::size) != Some(output) {
                    *canvas = Some(blank(
                        output,
                        Color4 {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        },
                    ));
                }
                let target = canvas.as_mut().expect("上面已确保画布存在");
                let w3_copy_start = Instant::now();
                target.data_mut().copy_from_slice(base.data());
                w3_copy_ns = w3_copy_start.elapsed().as_nanos();
                let w3_dynamic_start = Instant::now();
                for (_group, nodes) in &self.dynamic_layers {
                    for id in nodes {
                        composite_node_into_with_options(&self.scene, *id, target, &options, None)
                            .map_err(|error| {
                                StudioError::new(format!("动态图层合成失败：{error}"))
                            })?;
                    }
                }
                w3_dynamic_ns = w3_dynamic_start.elapsed().as_nanos();
                w3_mode = "static-copy+dynamic";
                if w3_probe {
                    let stats = cache.stats();
                    eprintln!(
                        "W3_BACKDROP_PROBE frame={:.3} mode={} size={}x{} copy={:.3}ms dynamic={:.3}ms total={:.3}ms cache_hits={} cache_misses={}",
                        self.frame,
                        w3_mode,
                        self.width,
                        self.height,
                        w3_copy_ns as f64 / 1e6,
                        w3_dynamic_ns as f64 / 1e6,
                        w3_start.elapsed().as_secs_f64() * 1e3,
                        stats.hits,
                        stats.misses,
                    );
                }
                return Ok(());
            }
        }

        if canvas.as_ref().map(ImageBuffer::size) != Some(output) {
            *canvas = Some(blank(
                output,
                Color4 {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                },
            ));
        }
        let target = canvas.as_mut().expect("上面已确保画布存在");
        let w3_full_start = Instant::now();
        let result = composite_cached_into(&self.scene, &options, None, cache, target);
        w3_full_ns = w3_full_start.elapsed().as_nanos();
        if w3_probe {
            let stats = cache.stats();
            eprintln!(
                "W3_BACKDROP_PROBE frame={:.3} mode={} size={}x{} full={:.3}ms total={:.3}ms cache_hits={} cache_misses={}",
                self.frame,
                w3_mode,
                self.width,
                self.height,
                w3_full_ns as f64 / 1e6,
                w3_start.elapsed().as_secs_f64() * 1e3,
                stats.hits,
                stats.misses,
            );
        }
        result.map_err(|error| StudioError::new(format!("合成失败：{error}")))
    }

    /// 分析哪些顶层图层可以在静态底图之外按叶子节点重绘。
    ///
    /// 仅支持当前案例的安全形态：动画层位于所有静态层之后；组和动画叶子均为默认混合、
    /// 不透明、无蒙版 / 剪贴 / 样式的普通矢量 / 像素 / 文字叶子。出现交集动画、特效组或
    /// 动画层下方仍有静态层时，保留完整场景合成路径，避免改变隔离组与绘制顺序语义。
    fn configure_dynamic_layers(&mut self) {
        let animated: HashSet<NodeId> = self.animated.iter().map(|item| item.node).collect();
        let mut first_dynamic: Option<usize> = None;
        let mut last_static: Option<usize> = None;
        let mut dynamic_layers = Vec::new();

        for (index, layer) in self.layers.iter().enumerate() {
            let children = self.scene.children(layer.node).unwrap_or(&[]);
            let all_animated =
                !children.is_empty() && children.iter().all(|id| animated.contains(id));
            if all_animated {
                first_dynamic.get_or_insert(index);
                dynamic_layers.push((layer.node, children.to_vec()));
            } else {
                last_static = Some(index);
            }
        }

        let suffix_is_contiguous = match (first_dynamic, last_static) {
            (Some(first), Some(last)) => last < first,
            _ => true,
        };
        let mut safe = suffix_is_contiguous;

        if safe {
            for (group_id, children) in &dynamic_layers {
                let Ok(group) = self.scene.node(*group_id) else {
                    safe = false;
                    break;
                };
                let group_is_plain = group.visible
                    && (group.opacity - 1.0).abs() <= f32::EPSILON
                    && group.blend == geom23_image::blend_mode::PixelBlendMode::Normal
                    && group.mask.is_none()
                    && group.clipping.is_none()
                    && group.style.is_none()
                    && matches!(
                        group.content,
                        Content::Group {
                            pass_through: false
                        }
                    );
                if !group_is_plain {
                    safe = false;
                    break;
                }

                for child_id in children {
                    let Ok(child) = self.scene.node(*child_id) else {
                        safe = false;
                        break;
                    };
                    let leaf_is_plain = child.visible
                        && child.children.is_empty()
                        && (child.opacity - 1.0).abs() <= f32::EPSILON
                        && child.blend == geom23_image::blend_mode::PixelBlendMode::Normal
                        && child.mask.is_none()
                        && child.clipping.is_none()
                        && child.style.is_none()
                        && matches!(
                            child.content,
                            Content::Vector { .. } | Content::Pixels { .. } | Content::Text { .. }
                        );
                    if !leaf_is_plain {
                        safe = false;
                        break;
                    }
                }
                if !safe {
                    break;
                }
            }
        }

        self.layered_animation = safe;
        self.dynamic_layers = if safe { dynamic_layers } else { Vec::new() };
        self.static_dirty = true;
    }

    /// 把不参与逐帧位移 / 变换的节点合成到复用底图；动态叶子临时隐藏，结束后恢复。
    fn rebuild_static_base(
        &mut self,
        cache: &mut CompositionCache,
        samples: u32,
    ) -> Result<(), StudioError> {
        let output = Extent2D {
            width: self.width,
            height: self.height,
        };
        let mut base = blank(
            output,
            Color4 {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            },
        );
        let hidden: Vec<NodeId> = self
            .dynamic_layers
            .iter()
            .flat_map(|(_, nodes)| nodes.iter().copied())
            .collect();
        for id in &hidden {
            if let Ok(node) = self.scene.node_mut(*id) {
                node.visible = false;
            }
        }

        let options = CompositeOptions::new(self.width, self.height)
            .with_background(self.background)
            .with_samples(samples);
        let result = composite_cached_into(&self.scene, &options, None, cache, &mut base);

        for id in hidden {
            if let Ok(node) = self.scene.node_mut(id) {
                node.visible = true;
            }
        }
        result.map_err(|error| StudioError::new(format!("静态底图合成失败：{error}")))?;

        self.static_canvas = Some(base);
        self.static_samples = samples;
        self.static_dirty = false;
        Ok(())
    }

    /// 网格按当前视图可见范围重算（无底格时什么都不做）。
    fn rebuild_grid(&mut self) -> Result<(), StudioError> {
        let Some(layer) = self.grid.as_ref() else {
            return Ok(());
        };
        let desc = geom23_geom2d::grid::grid_path_in_view(
            &self.view,
            layer.grid.step,
            self.width,
            self.height,
        );
        let content = grid_content(&layer.grid, desc);
        self.scene
            .node_mut(layer.node)
            .map_err(|error| StudioError::new(format!("重建网格失败：{error}")))?
            .content = content;
        Ok(())
    }
}

/// 落图器：把图形往场景里挂（同时把几何外接盒并进画面外接盒、登记动画轨道）。
struct Piece<'a> {
    scene: &'a mut Scene,
    animated: Vec<Animated>,
    bounds: Option<Rect2D>,
    fps: f64,
}

impl Piece<'_> {
    /// 挂一个图形：几何 → `PathDesc` → 矢量内容节点（先填后描；只描边时描边色即画色）。
    fn place(&mut self, parent: NodeId, shape: &Shape) -> Result<(), StudioError> {
        let path = shape_path(&shape.geometry)?;
        let desc = path_desc(&path)?;
        let stroke = stroke_options(shape.stroke);
        let stroke_color = shape.paint.color().to_color4();
        let content = match &shape.fill {
            Some((paint, _rule)) => Content::filled_stroked(
                PathRef::new(desc.clone()),
                paint.color().to_color4(),
                stroke,
                Some(stroke_color),
            ),
            None => Content::stroked(PathRef::new(desc.clone()), stroke, stroke_color),
        };
        let node = self
            .scene
            .insert(parent, Node::new(content))
            .map_err(|error| StudioError::new(format!("挂图形节点失败：{error}")))?;
        // 画面外接盒：几何外接盒经图形自带仿射（`Shape::transform`）后的外接盒。
        let local = extent::of_path(&desc);
        let base = shape.transform.unwrap_or(AffineTransform::IDENTITY);
        let placed = if base == AffineTransform::IDENTITY {
            local
        } else {
            transformed_bounds(local, &base)
        };
        self.bounds = Some(extent::union(self.bounds, placed));
        let rotate = shape
            .edit
            .rotate
            .as_ref()
            .map(|samples| curve_from_samples(samples, self.fps));
        let translate_y = shape
            .edit
            .translate_y
            .as_ref()
            .map(|samples| curve_from_samples(samples, self.fps));
        let has_base = shape.transform.is_some();
        if rotate.is_some() || translate_y.is_some() || has_base {
            self.animated.push(Animated {
                node,
                center: shape.geometry.center(),
                rotate,
                translate_y,
                base,
            });
        }
        if has_base {
            self.scene
                .node_mut(node)
                .map_err(|error| StudioError::new(format!("写图形变换失败：{error}")))?
                .transform = base;
        }
        Ok(())
    }
}

/// 图形几何 → `geom23_geom2d::Path`（全部走 SDK 几何内核，不在这里造曲线）。
///
/// `pub(crate)`：`02_2d/05_interaction2d` 的命中测试 / 包围框与落图共用同一条几何路径（口径唯一）。
pub(crate) fn shape_path(geometry: &Geometry) -> Result<Path, StudioError> {
    let path = match *geometry {
        Geometry::Star { center, radius } => poly::star_path(
            center.to_point(),
            radius,
            radius * STAR_INNER_RATIO,
            5,
            FIRST_VERTEX_UP,
        ),
        Geometry::Rect {
            x,
            y,
            width,
            height,
            corner_radius,
        } => basic::rect_path(
            Rect2D {
                x,
                y,
                width,
                height,
            },
            corner_radius,
        ),
        Geometry::Circle { center, radius } => conic::circle_path(center.to_point(), radius),
        Geometry::Polygon {
            center,
            radius,
            sides,
            corner_radius,
        } => poly::rounded_regular_polygon(
            center.to_point(),
            radius,
            sides,
            corner_radius,
            FIRST_VERTEX_UP,
        ),
        Geometry::Line { from, to } => Ok(basic::line_path(from.to_point(), to.to_point())),
    };
    path.map_err(|error| StudioError::new(format!("图形几何失败：{error}")))
}

/// `geom23_geom2d::Path` → 契约 `PathDesc`（单个图形只有一条子路径；网格另走 [`geom23_geom2d::grid::grid_path_in_view`]）。
fn path_desc(path: &Path) -> Result<PathDesc, StudioError> {
    let mut descs = path
        .to_descs(None)
        .map_err(|error| StudioError::new(format!("路径转 PathDesc 失败：{error}")))?;
    if descs.len() != 1 {
        return Err(StudioError::new(format!(
            "单个图形应当只有一条子路径，实际 {}",
            descs.len()
        )));
    }
    Ok(descs.remove(0))
}

/// 声明描边 → 场景描边选项（居中描边、实线）。
fn stroke_options(stroke: crate::style::Stroke) -> StrokeOptions {
    StrokeOptions {
        style: StrokeStyle {
            width: stroke.width as f32,
            cap: match stroke.cap {
                CapStyle::Butt => CapStyle::Butt,
                CapStyle::Round => CapStyle::Round,
                CapStyle::Square => CapStyle::Square,
            },
            join: match stroke.join {
                JoinStyle::Miter => JoinStyle::Miter,
                JoinStyle::Round => JoinStyle::Round,
                JoinStyle::Bevel => JoinStyle::Bevel,
            },
            miter_limit: stroke.miter_limit,
        },
        align: StrokeAlign::Center,
        dash: Vec::new(),
        dash_offset: 0.0,
    }
}

/// 帧号采样 → `AnimCurve`：整段采样表折曲线归 `geom23_anim::bake::curve_from_samples`
/// （帧折秒 `frame / fps`、线性 `Float` 关键帧）；入参非法（不会发生：fps 已在 [`Backdrop::compile`] 校验）给空曲线。
fn curve_from_samples(samples: &Samples, fps: f64) -> AnimCurve {
    geom23_anim::bake::curve_from_samples(&samples.times, &samples.values, fps)
        .unwrap_or_else(|_| AnimCurve::new())
}

/// 曲线求值取标量（动画轨道只放 `Float` 关键帧；取不到按 0 处理，不静默改类型）。
fn eval_float(curve: &AnimCurve, time: TimeCode) -> f64 {
    match curve.evaluate(time) {
        Some(KeyValue::Float(value)) => value,
        _ => 0.0,
    }
}

/// 视图适配：内容外接盒等比放进 `width × height`（四周留 [`SCREEN_PADDING`]），短边方向居中。
///
/// 矩阵算法归 `geom23_geom2d::fit::fit_view`（全仓只此一份），这里只补产品边距常量。
fn fit_view(bounds: &Rect2D, width: u32, height: u32) -> AffineTransform {
    geom23_geom2d::fit::fit_view(bounds, Extent2D { width, height }, SCREEN_PADDING)
}

/// 网格内容节点：一条 `PathDesc`（全部横竖线）+ 1px 居中描边 + 底格线色。
fn grid_content(grid: &Grid, desc: PathDesc) -> Content {
    Content::stroked(
        PathRef::new(desc),
        stroke_options(crate::style::Stroke::new(1.0)),
        grid.color.to_color4(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{draw, InfiniteCanvas};
    use crate::shape::Shapes;
    use crate::style::{LineCap, LineJoin, Paint, Rgba, Stroke};
    use geom23_contracts::base::Point2D;
    use geom23_contracts::curve::FillRule;
    use geom23_scene2d::transform::apply;

    /// 两张图层：0 = 填充矩形 + 圆，1 = 带旋转采样的星 + 带纵向位移采样的三角。
    fn sample_canvas() -> Canvas {
        let mut canvas = Canvas::new(400, 300);
        canvas.clear(Rgba::BLACK);
        let rect = Shapes
            .rect(0.0, 0.0, 120.0, 80.0, 16.0, Stroke::new(3.0), Paint::WHITE)
            .filled(Paint::from_hex(0x22_55_CC), FillRule::NonZero);
        let circle = Shapes.circle(
            Vec2::new(300.0, 60.0),
            40.0,
            Stroke::new(4.0),
            Paint::from_hex(0xFF_88_44),
        );
        let mut star = Shapes.star(
            Vec2::new(100.0, 220.0),
            60.0,
            Stroke::new(5.0).with_join(LineJoin::Miter),
            Paint::from_hex(0xFF_D2_4A),
        );
        let frames = [0.0, 30.0, 60.0, 90.0, 120.0];
        star.edit
            .rotate_samples(&frames, &[0.0, 90.0, 180.0, 270.0, 360.0]);
        let mut triangle = Shapes.polygon(
            Vec2::new(300.0, 220.0),
            40.0,
            3,
            10.0,
            Stroke::new(4.0).with_cap(LineCap::Round),
            Paint::from_hex(0x4C_FF_7A),
        );
        triangle
            .edit
            .translate_y_samples(&frames, &[0.0, -18.0, 0.0, 18.0, 0.0]);
        draw(&mut canvas, &rect, 0);
        draw(&mut canvas, &circle, 0);
        draw(&mut canvas, &star, 1);
        draw(&mut canvas, &triangle, 1);
        canvas.time_range(0.0, 120.0);
        canvas
    }

    #[test]
    fn compile_builds_one_isolated_group_per_layer_in_ascending_order() {
        let backdrop = Backdrop::compile(&sample_canvas(), 640, 360).expect("落画面");
        let numbers: Vec<Option<u8>> = backdrop.layers().iter().map(|layer| layer.number).collect();
        assert_eq!(numbers, vec![Some(0), Some(1)], "无无限画布时只有矢量图层");
        let counts: Vec<usize> = backdrop
            .layers()
            .iter()
            .map(|layer| backdrop.scene.children(layer.node).expect("图层节点").len())
            .collect();
        assert_eq!(counts, vec![2, 2]);
        // 图层编组直接挂在根下（不套穿透组，隔离组才能命中 `composite_cached` 缓存）：
        // 0 层先挂（在下），1 层后挂（在上）；视图变换各自挂在自己的 `transform` 上。
        let under_root = backdrop
            .scene
            .children(backdrop.scene.root())
            .expect("根节点");
        let layer_nodes: Vec<NodeId> = backdrop.layers().iter().map(|layer| layer.node).collect();
        assert_eq!(under_root, layer_nodes.as_slice());
        for layer in backdrop.layers() {
            let transform = backdrop.scene.node(layer.node).expect("图层节点").transform;
            assert_eq!(
                transform,
                backdrop.base_view(),
                "图层 {} 带基准视图",
                layer.name
            );
        }
        assert!((backdrop.frame() - 0.0).abs() < 1e-12);
        assert_eq!(backdrop.size(), (640, 360));
    }

    #[test]
    fn rotate_samples_turn_clockwise_around_the_shape_center() {
        let mut backdrop = Backdrop::compile(&sample_canvas(), 640, 360).expect("落画面");
        let star = backdrop
            .scene
            .children(backdrop.layers()[1].node)
            .expect("1 层")[0];
        let center = Vec2::new(100.0, 220.0);
        // 第 30 帧 = 1/4 圈 = 90°：中心不变，中心正右侧的点转到正下方（Y 向下口径 = 视觉顺时针）。
        backdrop.set_frame(30.0).expect("采样");
        let transform = backdrop.scene.node(star).expect("星节点").transform;
        let probed = Point2D {
            x: center.x + 10.0,
            y: center.y,
        };
        let rotated = apply(&transform, probed);
        assert!((rotated.x - center.x).abs() < 1e-6, "x = {}", rotated.x);
        assert!(
            (rotated.y - (center.y + 10.0)).abs() < 1e-6,
            "y = {}",
            rotated.y
        );
    }

    #[test]
    fn translate_y_samples_float_triangle_up_and_down() {
        let mut backdrop = Backdrop::compile(&sample_canvas(), 640, 360).expect("落画面");
        let triangle = backdrop
            .scene
            .children(backdrop.layers()[1].node)
            .expect("1 层")[1];
        for (frame, expected) in [(0.0, 0.0), (30.0, -18.0), (90.0, 18.0), (120.0, 0.0)] {
            backdrop.set_frame(frame).expect("采样");
            let transform = backdrop.scene.node(triangle).expect("三角节点").transform;
            let moved = apply(&transform, Point2D { x: 0.0, y: 0.0 });
            assert!(moved.x.abs() < 1e-9, "横向不动：{}", moved.x);
            assert!(
                (moved.y - expected).abs() < 1e-6,
                "第 {frame} 帧 dy = {}，期望 {expected}",
                moved.y
            );
        }
    }

    #[test]
    fn static_shape_stays_at_identity_transform() {
        let mut backdrop = Backdrop::compile(&sample_canvas(), 640, 360).expect("落画面");
        let rect = backdrop
            .scene
            .children(backdrop.layers()[0].node)
            .expect("0 层")[0];
        backdrop.set_frame(45.0).expect("采样");
        assert_eq!(
            backdrop.scene.node(rect).expect("矩形节点").transform,
            AffineTransform::IDENTITY
        );
    }

    #[test]
    fn grid_is_one_node_under_the_bottom_layer_and_follows_the_view() {
        let mut canvas = sample_canvas();
        canvas
            .attach_infinite(InfiniteCanvas::new().with_grid(80.0, Rgba::new(1.0, 1.0, 1.0, 0.10)));
        let mut backdrop = Backdrop::compile(&canvas, 640, 360).expect("落画面");
        assert_eq!(backdrop.layers()[0].number, None, "网格层在最底");
        assert_eq!(backdrop.layers()[0].name, GRID_LAYER_NAME);
        let grid_nodes = backdrop
            .scene
            .children(backdrop.layers()[0].node)
            .expect("网格层");
        assert_eq!(grid_nodes.len(), 1, "整张网格一个矢量节点");
        let grid_node = grid_nodes[0];
        let segments_of =
            |backdrop: &Backdrop| match &backdrop.scene.node(grid_node).expect("网格节点").content
            {
                Content::Vector { path, .. } => path.path().segments.len(),
                other => panic!("网格应是矢量节点：{}", other.tag()),
            };
        let before = segments_of(&backdrop);
        assert!(before > 0, "基准视图下网格有横竖线");
        // 放大 4 倍：可见范围缩小 → 覆盖同一画幅的网格线变少，说明网格按视图现算。
        let base = backdrop.base_view();
        let center = Vec2::new(320.0, 180.0);
        let zoomed = multiply(
            &multiply(
                &multiply(&base, &translation(-center.x, -center.y)),
                &scaling(4.0, 4.0),
            ),
            &translation(center.x, center.y),
        );
        backdrop.set_view(zoomed).expect("换视图");
        let after = segments_of(&backdrop);
        assert!(
            after > 0 && after < before,
            "放大后网格线应变少：{before} → {after}"
        );
    }

    #[test]
    fn zoom_at_keeps_the_anchor_point_under_the_cursor() {
        let mut canvas = sample_canvas();
        canvas
            .attach_infinite(InfiniteCanvas::new().with_grid(80.0, Rgba::new(1.0, 1.0, 1.0, 0.10)));
        let mut backdrop = Backdrop::compile(&canvas, 640, 360).expect("落画面");
        let anchor = Vec2::new(420.0, 130.0);
        let inverse = backdrop.view().inverse().expect("基准视图可逆");
        let design_point = apply(&inverse, anchor.to_point());
        backdrop.zoom_at(anchor, 2.0).expect("缩放");
        let screen_point = apply(&backdrop.view(), design_point);
        assert!(
            (screen_point.x - anchor.x).abs() < 1e-6,
            "x = {}",
            screen_point.x
        );
        assert!(
            (screen_point.y - anchor.y).abs() < 1e-6,
            "y = {}",
            screen_point.y
        );
        // 倍率越界被忽略：视图原样不动，不炸视图。
        let before_view = backdrop.view();
        backdrop.zoom_at(anchor, 1e9).expect("越界不报错");
        assert_eq!(backdrop.view(), before_view, "越过上限应被忽略");
    }

    #[test]
    fn pan_by_shifts_every_point_by_the_screen_delta() {
        let mut backdrop = Backdrop::compile(&sample_canvas(), 640, 360).expect("落画面");
        let probe = Point2D { x: 123.0, y: 45.0 };
        let before = apply(&backdrop.view(), probe);
        backdrop.pan_by(17.0, -9.0).expect("平移");
        let after = apply(&backdrop.view(), probe);
        assert!(
            (after.x - before.x - 17.0).abs() < 1e-9,
            "dx = {}",
            after.x - before.x
        );
        assert!(
            (after.y - before.y + 9.0).abs() < 1e-9,
            "dy = {}",
            after.y - before.y
        );
        backdrop.reset_view().expect("复位");
        assert_eq!(backdrop.view(), backdrop.base_view());
    }

    #[test]
    fn render_composites_cached_layers_through_the_frame_loop() {
        let mut canvas = Canvas::new(64, 64);
        canvas.clear(Rgba::BLACK);
        let dot = Shapes
            .circle(Vec2::new(32.0, 32.0), 20.0, Stroke::new(1.0), Paint::WHITE)
            .filled(Paint::WHITE, FillRule::NonZero);
        draw(&mut canvas, &dot, 0);
        let mut backdrop = Backdrop::compile(&canvas, 64, 64).expect("落画面");
        let mut cache = CompositionCache::new(8);
        let first = backdrop.render(&mut cache, 1).expect("第 0 帧合成");
        assert_eq!((first.width(), first.height()), (64, 64));
        assert_eq!(first.data().len(), 64 * 64 * 4, "RGBA 四通道 f32");
        let at = |image: &ImageBuffer, x: usize, y: usize| image.data()[(y * 64 + x) * 4];
        assert!(
            at(&first, 32, 32) > 0.9,
            "圆心被白色填充盖住：{}",
            at(&first, 32, 32)
        );
        assert!(
            at(&first, 0, 0) < 1e-6,
            "角落保持黑底：{}",
            at(&first, 0, 0)
        );
        // 第 2 帧：内容没变，隔离组命中缓存，出图一致。
        let second = backdrop.render(&mut cache, 1).expect("第 1 帧合成");
        assert_eq!(
            first.data(),
            second.data(),
            "未改动时缓存命中，像素逐位一致"
        );
    }

    #[test]
    fn rotating_star_stays_visible_at_every_frame() {
        // 回归：带 `rotate_samples` 的图形绕自身中心旋转，任何帧都要留在画幅里画出来
        // （世界变换曾把父子顺序拼反，旋转被放到屏幕空间做，星被甩出画幅）。
        let mut canvas = Canvas::new(200, 200);
        canvas.clear(Rgba::BLACK);
        let mut star = Shapes.star(
            Vec2::new(100.0, 100.0),
            60.0,
            Stroke::new(6.0).with_join(LineJoin::Miter),
            Paint::WHITE,
        );
        let frames = [0.0, 30.0, 60.0, 90.0, 120.0];
        star.edit
            .rotate_samples(&frames, &[0.0, 90.0, 180.0, 270.0, 360.0]);
        draw(&mut canvas, &star, 0);
        let mut backdrop = Backdrop::compile(&canvas, 200, 200).expect("落画面");
        let mut cache = CompositionCache::new(8);
        let mut counts = Vec::new();
        for frame in [0.0, 15.0, 30.0, 60.0, 120.0] {
            backdrop.set_frame(frame).expect("采样");
            let image = backdrop.render(&mut cache, 1).expect("合成");
            let lit = image
                .data()
                .chunks_exact(4)
                .filter(|px| px[0] + px[1] + px[2] > 0.05)
                .count();
            counts.push(lit);
        }
        let base = counts[0];
        assert!(base > 500, "第 0 帧星要画出来，lit={base}");
        for (frame, lit) in [0.0, 15.0, 30.0, 60.0, 120.0].iter().zip(&counts) {
            assert!(
                *lit as f64 >= base as f64 * 0.9,
                "第 {frame} 帧星仍应画出：lit={lit}（第 0 帧 {base}）"
            );
        }
    }

    /// 期望 `compile` 报错并取回错误（`Backdrop` 不实现 `Debug`，不用 `expect_err`）。
    fn compile_error(canvas: &Canvas, width: u32, height: u32) -> StudioError {
        match Backdrop::compile(canvas, width, height) {
            Ok(_) => panic!("应当报错"),
            Err(error) => error,
        }
    }

    #[test]
    fn compile_rejects_empty_canvas_and_bad_grid() {
        let empty = Canvas::new(10, 10);
        let error = compile_error(&empty, 10, 10);
        assert!(error.message().contains("没有任何图形"), "{error}");
        let mut bad_grid = sample_canvas();
        bad_grid.attach_infinite(InfiniteCanvas::new().with_grid(0.0, Rgba::WHITE));
        let error = compile_error(&bad_grid, 10, 10);
        assert!(error.message().contains("底格间距"), "{error}");
        let error = compile_error(&sample_canvas(), 0, 10);
        assert!(error.message().contains("至少 1 像素"), "{error}");
    }
}
