//! 2D 管线：把绘制批次排成「能连续提交」的段，并算出每段的裁剪矩形
//! （`渲染器内核.md` §6「2D+3D 管线」）。
//!
//! 只排顺序、只合并相邻同类，**不含混合算子**（算子实现在 image 侧，`00_doc/00_契约.md` §9
//! 把混合算子排除在契约之外）。判据：本模块不碰任何像素。
//!
//! # 交接面
//!
//! 绘制数据（DisplayList / 图元树）属 `l2_geom23_scene2d` 私有，契约 §9 明确不进契约层，
//! 因此本库只定义最小面 [`DrawFeed`]（批次键的只读视图），由 scene2d 实现、render 消费：
//! 依赖方向是 `scene2d(l2) → render(l1)`，符合 `00_doc/需求与目标/01_设计方案.md` 的层级。
//!
//! # 合并口径
//!
//! 1. 按 `z_order` 升序稳定排序（小的先画，大的盖在上面，与契约 `RenderSubmission.z_order`
//!    「大的在上」一致）；
//! 2. 相邻两条的 `blend` / `texture` / **有效裁剪**全同才并进同一批，否则起新批；
//! 3. 合并只影响提交次数，不改变绘制顺序；
//! 4. [`Pipeline2d::calls`] 把每批折成一条 [`DrawCall`]：裁剪矩形与视口求交后为空**整批丢弃**
//!    （画了也看不见，提交上去纯浪费带宽）。
//!
//! # 组裁剪
//!
//! 图层树里「组对整棵子树做矩形裁剪」等价于 CSS `overflow: hidden`：它既不是把同一矩形透传给
//! 每个子节点（子树各层有自己的坐标系），也不是只在组自身画一笔。本模块的落地口径是
//! **逐批把祖先组链上的裁剪矩形依次求交**（[`DrawFeed::batch_group`] + [`DrawFeed::group`]），
//! 得到该批的「有效裁剪」再与视口求交；组链上任一交为空，整批就不出提交。
//! 没实现组视图的 `DrawFeed` 默认返回「无组」，行为与加组之前完全一致。
//!
//! 坐标前提：[`BatchRef::clip`] 与 [`GroupRef::clip`] 都已经是**像素空间**（Y 向下）的矩形，
//! 变换由上层（scene2d 的图层变换 + 视口映射）做完。本层不做坐标变换，只在同一空间里求交；
//! 若上层给的是组局部坐标，交出来的就是错矩形——这是交接面必须守住的前提。
//!
//! 判据：本模块仍不碰任何像素——只算矩形与顺序。
//!
//! # 图层栈（契约 `LayerPaint`）
//!
//! 契约 `LayerContent::render_with` 递进来的是「本层变换 + 本层裁剪」，两者都在**本层局部
//! 坐标**里。上层把每层 [`LayerPaint`] 依次 [`LayerStack::push`]，本库负责折出像素空间视图：
//! 累积变换 = `本层 transform * 父级累积`，本层 `clip` 的四角按累积变换落到像素空间取
//! 轴对齐外接盒，再与祖先累积裁剪求交；[`Pipeline2d::calls_in_layer`] 拿这份累积裁剪去夹
//! 每条批的 scissor。旋转 / 斜切下外接盒是**保守超集**（宁可少裁，不会把该画的裁掉）；
//! 变换把矩形压成零面积或映射出非有限值按「已裁空」处理；压栈超过 64 层显式 `Unsupported`，
//! 不静默丢层。栈底那层的父坐标系由 [`LayerStack::new`] 的 `to_pixel` 给定（视口映射）。

use geom23_contracts::base::{Point2D, Rect2D};
use geom23_contracts::gpu_resource::TextureHandle;
use geom23_contracts::layer::{BlendMode, LayerPaint};
use geom23_contracts::space::AffineTransform;

use crate::error::{RenderError, RenderResult};
use crate::pass::{PassDesc, PassKind, PassUse};

/// 组链最多走多少层（防御自指/环状父组，不让坏输入把管线挂死）。
const MAX_GROUP_DEPTH: usize = 64;

/// 两个矩形求交；不相交返回 `None`（转发 `geom23_math::vec2::intersect_rect`）。
#[must_use]
pub fn intersect(lhs: Rect2D, rhs: Rect2D) -> Option<Rect2D> {
    geom23_math::vec2::intersect_rect(lhs, rhs)
}

/// 一条绘制批次的「键」：只描述能不能与邻居并入同一批。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BatchRef {
    /// 层序，大的在上。
    pub z_order: i32,
    /// 混合模式（USD 风格 token）。
    pub blend: BlendMode,
    /// 绑定纹理；无纹理表示纯色填充。
    pub texture: Option<TextureHandle>,
    /// 裁剪矩形（像素、Y 向下）；`None` 表示不裁剪，只用视口。
    pub clip: Option<Rect2D>,
}

/// 一个组（图层树的容器节点）的裁剪视图：只暴露裁剪矩形与父组。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroupRef {
    /// 组自身的裁剪矩形（像素、Y 向下）；`None` 表示本组不额外裁剪。
    pub clip: Option<Rect2D>,
    /// 父组下标；`None` 表示挂在根上。
    pub parent: Option<usize>,
}

/// 2D 绘制数据的最小只读面：由 `l2_geom23_scene2d` 实现。
///
/// 组相关的三个方法带默认实现（无组），老实现方不用改。
pub trait DrawFeed {
    /// 本帧批次条数。
    fn batch_count(&self) -> usize;

    /// 第 `index` 条的批次键；实现方保证 `index < batch_count()`。
    fn batch(&self, index: usize) -> BatchRef;

    /// 第 `index` 条挂在哪个组下；`None` 表示直接挂在根上。
    fn batch_group(&self, index: usize) -> Option<usize> {
        let _ = index;
        None
    }

    /// 组数；`0` 表示这份绘制数据没有组。
    fn group_count(&self) -> usize {
        0
    }

    /// 第 `group` 个组的裁剪视图；实现方保证 `group < group_count()`。
    fn group(&self, group: usize) -> GroupRef {
        let _ = group;
        GroupRef::default()
    }
}

/// 一条批次的有效裁剪：无约束 / 被裁空 / 具体矩形。
#[derive(Clone, Copy, Debug, PartialEq)]
enum EffectiveClip {
    /// 没有任何裁剪（只用视口）。
    Unbounded,
    /// 自身与祖先组链求交后为空——整批不可见。
    Empty,
    /// 具体矩形。
    Bounded(Rect2D),
}

impl EffectiveClip {
    /// 叠上一个额外裁剪矩形。
    fn and(self, clip: Option<Rect2D>) -> Self {
        let Some(clip) = clip else { return self };
        match self {
            Self::Empty => Self::Empty,
            Self::Unbounded => Self::Bounded(clip),
            Self::Bounded(rect) => match intersect(rect, clip) {
                Some(rect) => Self::Bounded(rect),
                None => Self::Empty,
            },
        }
    }

    /// 叠上另一份有效裁剪（保留「已被裁空」这一态，供图层栈逐层求交）。
    fn and_state(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => Self::Empty,
            (Self::Unbounded, other) => other,
            (this, Self::Unbounded) => this,
            (Self::Bounded(lhs), Self::Bounded(rhs)) => match intersect(lhs, rhs) {
                Some(rect) => Self::Bounded(rect),
                None => Self::Empty,
            },
        }
    }
}

/// 一次提交：并好的一批 + 它的裁剪矩形。
#[derive(Clone, Debug, PartialEq)]
pub struct DrawCall {
    /// 本批包含的原始批次下标（按绘制顺序）。
    pub batches: Vec<usize>,
    /// 本批的层序（取批内最小，批内已按 z 排好）。
    pub z_order: i32,
    /// 混合模式。
    pub blend: BlendMode,
    /// 绑定纹理。
    pub texture: Option<TextureHandle>,
    /// 实际裁剪矩形：`clip ∩ viewport`，永远不会超出视口。
    pub scissor: Rect2D,
}

impl DrawCall {
    /// 本批包含多少条原始批次。
    #[must_use]
    pub fn len(&self) -> usize {
        self.batches.len()
    }

    /// 本批是否为空（不会出现，留作断言用）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.batches.is_empty()
    }
}

/// 2D 管线（无状态）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Pipeline2d;

impl Pipeline2d {
    /// 本管线在图里占的 pass：一条几何 pass。
    #[must_use]
    pub fn passes() -> Vec<PassDesc> {
        vec![PassDesc::new("2d.geometry", PassKind::Geometry).using("2d.color", PassUse::Write)]
    }

    /// 有效裁剪：批自身的 `clip` 再叠上全部祖先组的 `clip`，逐级求交。
    fn effective_clip(feed: &dyn DrawFeed, index: usize) -> EffectiveClip {
        let mut clip = EffectiveClip::Unbounded.and(feed.batch(index).clip);
        let mut group = feed.batch_group(index);
        let mut depth = 0usize;
        while let Some(current) = group {
            if depth >= MAX_GROUP_DEPTH || current >= feed.group_count() {
                break;
            }
            let view = feed.group(current);
            clip = clip.and(view.clip);
            if clip == EffectiveClip::Empty {
                break;
            }
            group = view.parent;
            depth += 1;
        }
        clip
    }

    /// 排批：返回每个提交批包含的原始批次下标（按绘制顺序）。
    #[must_use]
    pub fn plan(feed: &dyn DrawFeed) -> Vec<Vec<usize>> {
        let mut order: Vec<usize> = (0..feed.batch_count()).collect();
        // 稳定排序：同 z_order 保持原始声明序。
        order.sort_by_key(|index| feed.batch(*index).z_order);
        let effective: Vec<EffectiveClip> = (0..feed.batch_count())
            .map(|index| Self::effective_clip(feed, index))
            .collect();

        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut current: Option<(BatchRef, EffectiveClip)> = None;
        for index in order {
            let key = feed.batch(index);
            let clip = effective[index];
            let mergeable = current.is_some_and(|(previous, previous_clip)| {
                previous.blend == key.blend
                    && previous.texture == key.texture
                    && previous_clip == clip
            });
            match groups.last_mut() {
                Some(group) if mergeable => group.push(index),
                _ => groups.push(vec![index]),
            }
            current = Some((key, clip));
        }
        groups
    }

    /// 出提交：排批 + 逐批算裁剪矩形，全被裁掉的批直接不出。
    #[must_use]
    pub fn calls(feed: &dyn DrawFeed, viewport: Rect2D) -> Vec<DrawCall> {
        Self::calls_under(feed, viewport, EffectiveClip::Unbounded)
    }

    /// 在图层栈里出提交：本层（及其祖先）的累积裁剪先与每条批的有效裁剪求交，
    /// 再与视口求交；栈里已被裁空就一条提交都不出。
    ///
    /// 这是契约 [`LayerContent::render_with`] 落到 2D 管线的入口——
    /// 上层把 [`LayerPaint`] 逐层 [`LayerStack::push`]，本库负责把「本层局部坐标」
    /// 折成像素空间的累积裁剪（见 [`LayerStack`] 的口径），不自己去翻图层树。
    ///
    /// [`LayerContent::render_with`]: geom23_contracts::layer::LayerContent::render_with
    #[must_use]
    pub fn calls_in_layer(
        feed: &dyn DrawFeed,
        viewport: Rect2D,
        layer: &LayerStack,
    ) -> Vec<DrawCall> {
        Self::calls_under(feed, viewport, layer.effective())
    }

    /// [`calls`](Self::calls) / [`calls_in_layer`](Self::calls_in_layer) 的共用体：
    /// `outer` 是图层栈折出来的像素空间裁剪。
    fn calls_under(feed: &dyn DrawFeed, viewport: Rect2D, outer: EffectiveClip) -> Vec<DrawCall> {
        let mut calls = Vec::new();
        for group in Self::plan(feed) {
            let first = *group.first().expect("plan 不会给出空批");
            let key = feed.batch(first);
            let scissor = match outer.and_state(Self::effective_clip(feed, first)) {
                EffectiveClip::Empty => continue,
                EffectiveClip::Unbounded => viewport,
                EffectiveClip::Bounded(clip) => match intersect(clip, viewport) {
                    Some(rect) => rect,
                    None => continue,
                },
            };
            calls.push(DrawCall {
                batches: group,
                z_order: key.z_order,
                blend: key.blend,
                texture: key.texture,
                scissor,
            });
        }
        calls
    }
}

/// 图层栈最多压多少层（防御坏输入把栈撑爆，与组链的 `MAX_GROUP_DEPTH` 同口径）。
const MAX_LAYER_DEPTH: usize = 64;

/// 把一个**局部坐标**矩形经仿射映射到像素空间，取轴对齐外接盒。
///
/// 旋转 / 斜切下外接盒是真实裁剪区域的**保守超集**（宁可少裁，不可错裁）；
/// 映射出非有限值或退化成零面积时返回 `None`，调用方按「已裁空」处理。
fn mapped_box(transform: &AffineTransform, rect: Rect2D) -> Option<Rect2D> {
    let corners = [
        Point2D {
            x: rect.x,
            y: rect.y,
        },
        Point2D {
            x: rect.x + rect.width,
            y: rect.y,
        },
        Point2D {
            x: rect.x,
            y: rect.y + rect.height,
        },
        Point2D {
            x: rect.x + rect.width,
            y: rect.y + rect.height,
        },
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for corner in corners {
        let mapped = transform.apply(corner);
        if !mapped.x.is_finite() || !mapped.y.is_finite() {
            return None;
        }
        min_x = min_x.min(mapped.x);
        min_y = min_y.min(mapped.y);
        max_x = max_x.max(mapped.x);
        max_y = max_y.max(mapped.y);
    }
    if max_x <= min_x || max_y <= min_y {
        return None;
    }
    Some(Rect2D {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    })
}

/// 已压入的一层：留档的 paint + 折好的像素空间视图。
#[derive(Clone, Copy, Debug)]
struct LayerLevel {
    /// 本层原样的契约视图（`pop` 时原样还回去）。
    paint: LayerPaint,
    /// 本层局部坐标 → 像素空间（本层 `transform` 乘上祖先链）。
    local_to_pixel: AffineTransform,
    /// 本层及其祖先的累积裁剪（像素空间）。
    clip: EffectiveClip,
}

/// 图层栈：把契约 [`LayerPaint`] 的「本层变换 + 本层裁剪」逐层折成**像素空间**
/// 的累积变换与累积裁剪，供 [`Pipeline2d::calls_in_layer`] 出提交。
///
/// # 口径（与契约 `LayerPaint` 一致）
///
/// 1. `LayerPaint.transform` 把**本层局部坐标**映射到父层坐标，`clip` 是本层局部坐标下的
///    矩形；合成端已把祖先链折进这份视图，故本层只压栈、不翻图层树。
/// 2. 栈底那层的父坐标系就是像素空间，由 [`LayerStack::new`] 的 `to_pixel` 给出
///    （通常是「客户区 pt → 像素」的视口映射；没有额外缩放时给 [`AffineTransform::IDENTITY`]）。
/// 3. 累积变换 = `本层 transform * 父级累积`（契约 §2.2 行向量左乘，`A * B` 即先 A 后 B）；
///    本层 `clip` 的四个角按累积变换落到像素空间取轴对齐外接盒，再与父级累积裁剪求交。
///    旋转 / 斜切下这是**保守超集**——只可能多画几像素边，不会把该画的裁掉。
/// 4. 变换把矩形压成零面积（奇异矩阵）或映射出非有限值时，本层按「已裁空」处理：
///    [`LayerStack::clipped_away`] 为真、`calls_in_layer` 一条提交都不出。
/// 5. 压栈超过 `MAX_LAYER_DEPTH`（64 层）显式返回 `Unsupported`，不静默丢层。
///
/// 判据：本模块仍不碰像素——这里只算矩阵与矩形。
#[derive(Clone, Debug)]
pub struct LayerStack {
    /// 根坐标系 → 像素空间的映射。
    to_pixel: AffineTransform,
    /// 自底向顶已压的层。
    levels: Vec<LayerLevel>,
}

impl LayerStack {
    /// 新建空栈；`to_pixel` 是**栈底那层的父坐标系 → 像素空间**的映射。
    #[must_use]
    pub fn new(to_pixel: AffineTransform) -> Self {
        Self {
            to_pixel,
            levels: Vec::new(),
        }
    }

    /// 当前栈深（0 = 还没压层，等价于「整块视口」）。
    #[must_use]
    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    /// 当前层局部坐标 → 像素空间的累积变换；空栈时就是 `to_pixel`。
    #[must_use]
    pub fn local_to_pixel(&self) -> AffineTransform {
        self.levels
            .last()
            .map_or(self.to_pixel, |level| level.local_to_pixel)
    }

    /// 当前累积裁剪（像素空间）；`None` = 不裁（只受视口约束）。
    ///
    /// 已被祖先裁空时也返回 `None`——要看「是不是彻底看不见」用
    /// [`clipped_away`](Self::clipped_away)。
    #[must_use]
    pub fn clip(&self) -> Option<Rect2D> {
        match self.effective() {
            EffectiveClip::Bounded(rect) => Some(rect),
            EffectiveClip::Unbounded | EffectiveClip::Empty => None,
        }
    }

    /// 是否已被本层或祖先裁空（整层不可见）。
    #[must_use]
    pub fn clipped_away(&self) -> bool {
        self.effective() == EffectiveClip::Empty
    }

    /// 已压各层的契约视图（自底向顶），只读。
    pub fn layers(&self) -> impl Iterator<Item = &LayerPaint> {
        self.levels.iter().map(|level| &level.paint)
    }

    /// 压一层：按本层 `transform` / `clip` 折出像素空间视图。
    ///
    /// 超过 `MAX_LAYER_DEPTH`（64 层）返回 `Unsupported`（指名缺什么），栈不变。
    pub fn push(&mut self, paint: &LayerPaint) -> RenderResult<()> {
        if self.levels.len() >= MAX_LAYER_DEPTH {
            return Err(RenderError::Unsupported(
                "render: 2D 图层栈超过 64 层（拒绝继续压栈，不静默丢层）",
            ));
        }
        let parent_to_pixel = self.local_to_pixel();
        let local_to_pixel = paint.transform.multiply(&parent_to_pixel);
        let own = match paint.clip {
            None => EffectiveClip::Unbounded,
            Some(clip) => match mapped_box(&local_to_pixel, clip) {
                Some(rect) => EffectiveClip::Bounded(rect),
                None => EffectiveClip::Empty,
            },
        };
        let clip = self.effective().and_state(own);
        self.levels.push(LayerLevel {
            paint: *paint,
            local_to_pixel,
            clip,
        });
        Ok(())
    }

    /// 弹一层，把该层的契约视图原样还回去；空栈返回 `None`（不 panic）。
    pub fn pop(&mut self) -> Option<LayerPaint> {
        self.levels.pop().map(|level| level.paint)
    }

    /// 当前累积裁剪的内部三态视图（`Empty` 与「不裁」必须分开，供管线判定）。
    fn effective(&self) -> EffectiveClip {
        self.levels
            .last()
            .map_or(EffectiveClip::Unbounded, |level| level.clip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Feed(Vec<BatchRef>);

    impl DrawFeed for Feed {
        fn batch_count(&self) -> usize {
            self.0.len()
        }

        fn batch(&self, index: usize) -> BatchRef {
            self.0[index]
        }
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    fn batch(z_order: i32, blend: BlendMode, texture: Option<u64>) -> BatchRef {
        BatchRef {
            z_order,
            blend,
            texture: texture.map(TextureHandle),
            clip: None,
        }
    }

    fn viewport() -> Rect2D {
        rect(0.0, 0.0, 100.0, 50.0)
    }

    #[test]
    fn sorts_by_z_order_before_grouping() {
        let feed = Feed(vec![
            batch(20, BlendMode::NORMAL, Some(1)),
            batch(10, BlendMode::NORMAL, Some(1)),
        ]);
        let groups = Pipeline2d::plan(&feed);
        assert_eq!(groups, vec![vec![1, 0]], "小的先画；同材质可直接并批");
    }

    #[test]
    fn different_texture_breaks_the_batch() {
        let feed = Feed(vec![
            batch(0, BlendMode::NORMAL, Some(1)),
            batch(1, BlendMode::NORMAL, Some(2)),
            batch(2, BlendMode::NORMAL, Some(2)),
        ]);
        assert_eq!(Pipeline2d::plan(&feed), vec![vec![0], vec![1, 2]]);
    }

    #[test]
    fn different_blend_breaks_the_batch() {
        let feed = Feed(vec![
            batch(0, BlendMode::NORMAL, None),
            batch(1, BlendMode::PLUS, None),
        ]);
        assert_eq!(Pipeline2d::plan(&feed), vec![vec![0], vec![1]]);
    }

    #[test]
    fn different_clip_breaks_the_batch() {
        let feed = Feed(vec![
            BatchRef {
                clip: Some(rect(0.0, 0.0, 10.0, 10.0)),
                ..batch(0, BlendMode::NORMAL, None)
            },
            BatchRef {
                clip: Some(rect(0.0, 0.0, 20.0, 20.0)),
                ..batch(1, BlendMode::NORMAL, None)
            },
        ]);
        assert_eq!(Pipeline2d::plan(&feed), vec![vec![0], vec![1]]);
    }

    #[test]
    fn equal_z_order_keeps_declaration_order() {
        let feed = Feed(vec![
            batch(5, BlendMode::NORMAL, None),
            batch(5, BlendMode::NORMAL, None),
        ]);
        assert_eq!(Pipeline2d::plan(&feed), vec![vec![0, 1]]);
        let empty = Feed(Vec::new());
        assert!(Pipeline2d::plan(&empty).is_empty());
    }

    #[test]
    fn calls_scissor_to_the_viewport_when_not_clipped() {
        let feed = Feed(vec![batch(0, BlendMode::NORMAL, None)]);
        let calls = Pipeline2d::calls(&feed, viewport());
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].scissor, viewport(), "无裁剪就是用整块视口");
        assert_eq!(calls[0].batches, vec![0]);
        assert_eq!(calls[0].len(), 1);
        assert!(!calls[0].is_empty());
    }

    #[test]
    fn calls_take_the_intersection_with_the_viewport() {
        let feed = Feed(vec![BatchRef {
            clip: Some(rect(-10.0, -10.0, 30.0, 30.0)),
            ..batch(0, BlendMode::NORMAL, None)
        }]);
        let calls = Pipeline2d::calls(&feed, viewport());
        assert_eq!(
            calls[0].scissor,
            rect(0.0, 0.0, 20.0, 20.0),
            "批裁剪被视口夹住"
        );
    }

    #[test]
    fn fully_clipped_batches_are_dropped() {
        let feed = Feed(vec![
            BatchRef {
                clip: Some(rect(200.0, 200.0, 10.0, 10.0)),
                ..batch(0, BlendMode::NORMAL, None)
            },
            batch(1, BlendMode::NORMAL, None),
        ]);
        let calls = Pipeline2d::calls(&feed, viewport());
        assert_eq!(calls.len(), 1, "看不见的批不出提交");
        assert_eq!(calls[0].batches, vec![1]);
    }

    #[test]
    fn intersect_rejects_touching_and_empty_rects() {
        assert!(intersect(rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 0.0, 10.0, 10.0)).is_none());
        assert!(intersect(rect(0.0, 0.0, 10.0, 10.0), rect(0.0, 0.0, 0.0, 10.0)).is_none());
        assert_eq!(
            intersect(rect(0.0, 0.0, 10.0, 10.0), rect(5.0, 5.0, 10.0, 10.0)),
            Some(rect(5.0, 5.0, 5.0, 5.0))
        );
    }

    #[test]
    fn passes_write_the_2d_color_target() {
        let passes = Pipeline2d::passes();
        assert_eq!(passes.len(), 1);
        assert_eq!(passes[0].name, "2d.geometry");
        assert_eq!(passes[0].uses_resource("2d.color"), Some(PassUse::Write));
    }

    // ---- 组裁剪（看板 `geom23_ui_scene · 组 clip` 裁定：render 侧落地） ----

    /// 带组视图的绘制数据：批次 → 组 → 父组。
    struct GroupedFeed {
        batches: Vec<BatchRef>,
        groups: Vec<GroupRef>,
        membership: Vec<Option<usize>>,
        /// 报告给管线的组数（小于 `groups.len()` 时用来验「组下标越界」的兜底）。
        reported: usize,
    }

    impl GroupedFeed {
        fn new(
            batches: Vec<BatchRef>,
            groups: Vec<GroupRef>,
            membership: Vec<Option<usize>>,
        ) -> Self {
            let reported = groups.len();
            Self {
                batches,
                groups,
                membership,
                reported,
            }
        }
    }

    impl DrawFeed for GroupedFeed {
        fn batch_count(&self) -> usize {
            self.batches.len()
        }

        fn batch(&self, index: usize) -> BatchRef {
            self.batches[index]
        }

        fn batch_group(&self, index: usize) -> Option<usize> {
            self.membership[index]
        }

        fn group_count(&self) -> usize {
            self.reported
        }

        fn group(&self, group: usize) -> GroupRef {
            self.groups[group]
        }
    }

    fn group(clip: Option<Rect2D>, parent: Option<usize>) -> GroupRef {
        GroupRef { clip, parent }
    }

    #[test]
    fn group_clip_narrows_every_batch_inside_it() {
        let feed = GroupedFeed::new(
            vec![
                batch(0, BlendMode::NORMAL, None),
                batch(1, BlendMode::NORMAL, None),
            ],
            vec![group(Some(rect(0.0, 0.0, 40.0, 40.0)), None)],
            vec![Some(0), Some(0)],
        );
        let calls = Pipeline2d::calls(&feed, viewport());
        assert_eq!(calls.len(), 1, "同组同类仍并成一批");
        assert_eq!(calls[0].batches, vec![0, 1]);
        assert_eq!(
            calls[0].scissor,
            rect(0.0, 0.0, 40.0, 40.0),
            "组裁剪压到组内每个批次上"
        );
    }

    #[test]
    fn nested_groups_intersect_their_clips() {
        let feed = GroupedFeed::new(
            vec![batch(0, BlendMode::NORMAL, None)],
            vec![
                group(Some(rect(0.0, 0.0, 100.0, 100.0)), None),
                group(Some(rect(10.0, 10.0, 20.0, 20.0)), Some(0)),
            ],
            vec![Some(1)],
        );
        let calls = Pipeline2d::calls(&feed, viewport());
        assert_eq!(calls[0].scissor, rect(10.0, 10.0, 20.0, 20.0));
    }

    #[test]
    fn batch_clip_and_group_clip_both_apply() {
        let feed = GroupedFeed::new(
            vec![BatchRef {
                clip: Some(rect(0.0, 0.0, 30.0, 50.0)),
                ..batch(0, BlendMode::NORMAL, None)
            }],
            vec![group(Some(rect(10.0, 10.0, 50.0, 50.0)), None)],
            vec![Some(0)],
        );
        let calls = Pipeline2d::calls(&feed, viewport());
        assert_eq!(
            calls[0].scissor,
            rect(10.0, 10.0, 20.0, 40.0),
            "自身裁剪 ∩ 组裁剪 ∩ 视口"
        );
    }

    #[test]
    fn batches_are_dropped_when_a_group_clips_them_away() {
        let feed = GroupedFeed::new(
            vec![
                batch(0, BlendMode::NORMAL, None),
                batch(1, BlendMode::NORMAL, None),
            ],
            vec![group(Some(rect(200.0, 200.0, 10.0, 10.0)), None)],
            vec![Some(0), None],
        );
        let calls = Pipeline2d::calls(&feed, viewport());
        assert_eq!(calls.len(), 1, "组外那条照常出提交");
        assert_eq!(calls[0].batches, vec![1]);
    }

    #[test]
    fn different_group_clips_break_the_batch() {
        let feed = GroupedFeed::new(
            vec![
                batch(0, BlendMode::NORMAL, None),
                batch(1, BlendMode::NORMAL, None),
            ],
            vec![
                group(Some(rect(0.0, 0.0, 10.0, 10.0)), None),
                group(Some(rect(0.0, 0.0, 20.0, 20.0)), None),
            ],
            vec![Some(0), Some(1)],
        );
        assert_eq!(
            Pipeline2d::plan(&feed),
            vec![vec![0], vec![1]],
            "有效裁剪不同的两条不能并批"
        );
    }

    #[test]
    fn group_cycle_or_missing_group_does_not_hang() {
        // 自指父组：走满深度上限就停，不挂死。
        let cyclic = GroupedFeed::new(
            vec![batch(0, BlendMode::NORMAL, None)],
            vec![group(Some(rect(0.0, 0.0, 30.0, 30.0)), Some(0))],
            vec![Some(0)],
        );
        let calls = Pipeline2d::calls(&cyclic, viewport());
        assert_eq!(calls[0].scissor, rect(0.0, 0.0, 30.0, 30.0));

        // 组下标越界（报告 0 个组）：按「无组」处理，退回视口。
        let mut missing = GroupedFeed::new(
            vec![batch(0, BlendMode::NORMAL, None)],
            vec![group(Some(rect(0.0, 0.0, 30.0, 30.0)), None)],
            vec![Some(0)],
        );
        missing.reported = 0;
        let calls = Pipeline2d::calls(&missing, viewport());
        assert_eq!(calls[0].scissor, viewport());
    }

    // ---- 图层栈（契约 `LayerPaint` 压栈：render 侧落地） ----

    fn translate(dx: f64, dy: f64) -> AffineTransform {
        AffineTransform::from_rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [dx, dy, 0.0, 1.0],
        ])
    }

    fn rotate_45_degrees() -> AffineTransform {
        let c = std::f64::consts::FRAC_1_SQRT_2;
        AffineTransform::from_rows([
            [c, c, 0.0, 0.0],
            [-c, c, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    fn paint(transform: AffineTransform, clip: Option<Rect2D>) -> LayerPaint {
        LayerPaint { transform, clip }
    }

    fn close(lhs: Rect2D, rhs: Rect2D) -> bool {
        (lhs.x - rhs.x).abs() < 1e-9
            && (lhs.y - rhs.y).abs() < 1e-9
            && (lhs.width - rhs.width).abs() < 1e-9
            && (lhs.height - rhs.height).abs() < 1e-9
    }

    #[test]
    fn layer_clip_is_mapped_into_pixels_and_intersected_with_ancestors() {
        let mut stack = LayerStack::new(AffineTransform::IDENTITY);
        let parent = paint(translate(10.0, 20.0), Some(rect(0.0, 0.0, 50.0, 50.0)));
        stack.push(&parent).expect("压栈");
        assert_eq!(
            stack.clip(),
            Some(rect(10.0, 20.0, 50.0, 50.0)),
            "本层局部裁剪按本层变换落到像素空间"
        );

        let child = paint(translate(5.0, 5.0), Some(rect(0.0, 0.0, 20.0, 20.0)));
        stack.push(&child).expect("压栈");
        assert_eq!(stack.depth(), 2);
        assert_eq!(
            stack.clip(),
            Some(rect(15.0, 25.0, 20.0, 20.0)),
            "子层局部裁剪先经祖先链再与本层求交"
        );

        assert_eq!(stack.pop(), Some(child), "弹出原样还回契约视图");
        assert_eq!(stack.clip(), Some(rect(10.0, 20.0, 50.0, 50.0)));
        assert_eq!(stack.pop(), Some(parent));
        assert_eq!(stack.clip(), None, "空栈不裁");
        assert_eq!(stack.pop(), None, "空栈再弹不 panic");
    }

    #[test]
    fn rotated_layer_clip_becomes_a_conservative_axis_aligned_box() {
        let mut stack = LayerStack::new(AffineTransform::IDENTITY);
        stack
            .push(&paint(
                rotate_45_degrees(),
                Some(rect(0.0, 0.0, 10.0, 10.0)),
            ))
            .expect("压栈");
        let clip = stack.clip().expect("旋转后的裁剪仍有矩形");
        let half = 10.0 * std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            close(clip, rect(-half, 0.0, 2.0 * half, 2.0 * half)),
            "45° 旋转后取轴对齐外接盒：{clip:?}"
        );
        assert!(
            clip.width * clip.height > 100.0,
            "外接盒是保守超集，不会把该画的裁掉"
        );
    }

    #[test]
    fn calls_in_layer_scopes_every_batch_to_the_layer_clip() {
        let feed = Feed(vec![
            batch(0, BlendMode::NORMAL, None),
            batch(1, BlendMode::NORMAL, None),
        ]);
        let empty = LayerStack::new(AffineTransform::IDENTITY);
        assert_eq!(
            Pipeline2d::calls_in_layer(&feed, viewport(), &empty),
            Pipeline2d::calls(&feed, viewport()),
            "空栈与老入口等价"
        );

        let mut stack = LayerStack::new(AffineTransform::IDENTITY);
        stack
            .push(&paint(
                AffineTransform::IDENTITY,
                Some(rect(0.0, 0.0, 10.0, 20.0)),
            ))
            .expect("压栈");
        let calls = Pipeline2d::calls_in_layer(&feed, viewport(), &stack);
        assert_eq!(calls.len(), 1, "同层同裁剪仍并成一批");
        assert_eq!(calls[0].batches, vec![0, 1]);
        assert_eq!(calls[0].scissor, rect(0.0, 0.0, 10.0, 20.0));

        stack
            .push(&paint(
                translate(5.0, 5.0),
                Some(rect(0.0, 0.0, 10.0, 10.0)),
            ))
            .expect("压栈");
        let calls = Pipeline2d::calls_in_layer(&feed, viewport(), &stack);
        assert_eq!(
            calls[0].scissor,
            rect(5.0, 5.0, 5.0, 10.0),
            "祖先裁剪 ∩ 本层裁剪 ∩ 视口"
        );
    }

    #[test]
    fn mutually_exclusive_layer_clips_clip_the_layer_away() {
        let feed = Feed(vec![batch(0, BlendMode::NORMAL, None)]);
        let mut stack = LayerStack::new(AffineTransform::IDENTITY);
        stack
            .push(&paint(
                AffineTransform::IDENTITY,
                Some(rect(0.0, 0.0, 10.0, 10.0)),
            ))
            .expect("压栈");
        stack
            .push(&paint(
                AffineTransform::IDENTITY,
                Some(rect(50.0, 50.0, 10.0, 10.0)),
            ))
            .expect("压栈");
        assert!(stack.clipped_away(), "本层与祖先裁剪不相交就是彻底看不见");
        assert_eq!(stack.clip(), None, "裁空时不给矩形，免得被当成不裁");
        assert!(Pipeline2d::calls_in_layer(&feed, viewport(), &stack).is_empty());
    }

    #[test]
    fn a_layer_outside_the_viewport_emits_no_calls() {
        let feed = Feed(vec![batch(0, BlendMode::NORMAL, None)]);
        let mut stack = LayerStack::new(AffineTransform::IDENTITY);
        stack
            .push(&paint(
                translate(500.0, 500.0),
                Some(rect(0.0, 0.0, 10.0, 10.0)),
            ))
            .expect("压栈");
        assert!(
            !stack.clipped_away(),
            "离开视口不是裁空，裁剪仍是一块具体矩形"
        );
        assert_eq!(stack.clip(), Some(rect(500.0, 500.0, 10.0, 10.0)));
        assert!(Pipeline2d::calls_in_layer(&feed, viewport(), &stack).is_empty());
    }

    #[test]
    fn singular_transform_collapses_the_layer_to_nothing() {
        let mut stack = LayerStack::new(AffineTransform::IDENTITY);
        stack
            .push(&paint(
                AffineTransform::from_rows([[0.0; 4]; 4]),
                Some(rect(0.0, 0.0, 10.0, 10.0)),
            ))
            .expect("压栈");
        assert!(stack.clipped_away(), "零面积映射按裁空处理");
    }

    #[test]
    fn layer_depth_cap_is_reported_not_silently_dropped() {
        let mut stack = LayerStack::new(AffineTransform::IDENTITY);
        for _ in 0..MAX_LAYER_DEPTH {
            stack
                .push(&paint(AffineTransform::IDENTITY, None))
                .expect("压栈");
        }
        let error = stack
            .push(&paint(AffineTransform::IDENTITY, None))
            .expect_err("超过上限要显式报错");
        assert!(matches!(error, RenderError::Unsupported(_)));
        assert_eq!(stack.depth(), MAX_LAYER_DEPTH, "被拒的压栈不改栈");
    }
}
