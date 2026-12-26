// 代码风格鸿蒙化
// USD 未涉及：画布是纯二维声明值（画幅 / 底色 / 图层 / 时间轴），不涉及 USD 场景与相机。
//! 声明式画布：[`Canvas`] 是一张**画的值**（画幅、底色、无限画布、图层清单、时间轴），
//! [`draw`] 把 [`Shape`] 记到指定图层上。不持像素、不开窗、不碰显示树——落成场景在 `crate::backdrop`。

use std::collections::BTreeMap;

use crate::shape::Shape;
use crate::style::{Grid, Rgba};

/// 舞台时间码的默认帧率（与 V2 同口径 24 fps：120 帧 = 5 秒一圈）。
pub const FPS: f64 = 24.0;

/// 无限画布组件（V2 `InfiniteCanvas` 同形）：`InfiniteCanvas::new().with_grid(间距, 线色)`。
///
/// 网格由引擎按当前视图可见范围现算（对齐间距整数倍的世界坐标细线），平移 / 缩放时自动延伸；
/// 空白处按住左键拖动 = 平移，滚轮 = 以客户区中心为锚缩放。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InfiniteCanvas {
    grid: Option<Grid>,
}

impl InfiniteCanvas {
    /// 空组件（不画格）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 带底格：世界间距 `step`（设计稿单位）+ 线色 `color`（线性非预乘）。
    #[must_use]
    pub fn with_grid(mut self, step: f64, color: Rgba) -> Self {
        self.grid = Some(Grid { step, color });
        self
    }

    /// 底格配置。
    #[must_use]
    pub fn grid(&self) -> Option<Grid> {
        self.grid
    }
}

/// 一张**画**的声明值：设计稿画幅 / 底色 / 无限画布 / 图层清单 / 时间轴。
///
/// 图层号越小越靠下（0 底）；同层按 [`draw`] 调用顺序叠放。画幅只是设计稿登记，
/// 实际输出尺寸由窗口客户区决定（内容外接盒等比适配进画幅）。
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    width: u32,
    height: u32,
    background: Rgba,
    grid: Option<Grid>,
    layers: BTreeMap<u8, Vec<Shape>>,
    fps: f64,
    time_range: (f64, f64),
}

impl Canvas {
    /// 建一张空画：设计稿 `width × height`、黑底、无图层、时间范围 `0..=0`（静态画）。
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            background: Rgba::BLACK,
            grid: None,
            layers: BTreeMap::new(),
            fps: FPS,
            time_range: (0.0, 0.0),
        }
    }

    /// 底色（`Canvas::new` 默认黑底）。
    pub fn clear(&mut self, color: Rgba) {
        self.background = color;
    }

    /// 挂上无限画布组件（声明「这里有格、间距、线色」这一句，网格与视图都在引擎里）。
    pub fn attach_infinite(&mut self, infinite: InfiniteCanvas) {
        self.grid = infinite.grid;
    }

    /// 帧号 → 舞台时间码：24 fps 口径下时间码就是帧号本身（采样表 `rotate_samples(&times, ..)` 用同一把尺）。
    #[must_use]
    pub fn time_code(&self, frame: f64) -> f64 {
        frame
    }

    /// 一圈写成舞台的时间范围（帧号）：回放按它循环；回放由壳按墙钟走，画面只声明范围。
    pub fn time_range(&mut self, start: f64, end: f64) {
        self.time_range = (start, end);
    }

    /// 设计稿画幅（宽）。
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// 设计稿画幅（高）。
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// 底色。
    #[must_use]
    pub fn background(&self) -> Rgba {
        self.background
    }

    /// 无限画布底格（`None` = 未挂无限画布）。
    #[must_use]
    pub fn grid(&self) -> Option<Grid> {
        self.grid
    }

    /// 取某层某张图形（`02_2d/05_interaction2d` 选中态按层号 + 下标回写用）。
    #[must_use]
    pub fn shape(&self, layer: u8, index: usize) -> Option<&Shape> {
        self.layers.get(&layer)?.get(index)
    }

    /// 改写某层某张图形（选中把手拖动改几何后回写画布）；越界返回 `false`。
    pub fn shape_mut(&mut self, layer: u8, index: usize, shape: Shape) -> bool {
        match self
            .layers
            .get_mut(&layer)
            .and_then(|list| list.get_mut(index))
        {
            Some(slot) => {
                *slot = shape;
                true
            }
            None => false,
        }
    }

    /// 图层清单（层号 → 该层图形，按层号升序）。
    #[must_use]
    pub fn layers(&self) -> &BTreeMap<u8, Vec<Shape>> {
        &self.layers
    }

    /// 舞台帧率（fps）。
    #[must_use]
    pub fn fps(&self) -> f64 {
        self.fps
    }

    /// 舞台时间范围（帧号，`(起点, 终点)`）。
    #[must_use]
    pub fn time_range_value(&self) -> (f64, f64) {
        self.time_range
    }
}

/// 绘制函数（V2 `draw(&mut canvas, &图形, 图层号)` 同名同义）：把 [`Shape`] 记到画布的指定图层上。
///
/// 图层号越小越靠下、越大越靠上；同层按调用顺序叠放；带采样的图形每帧按当前舞台帧号求值。
pub fn draw(canvas: &mut Canvas, shape: &Shape, layer: u8) {
    canvas.layers.entry(layer).or_default().push(shape.clone());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Shapes;
    use crate::style::{Paint, Stroke, Vec2};

    #[test]
    fn draw_groups_shapes_by_layer_number() {
        let mut canvas = Canvas::new(1800, 1200);
        canvas.clear(Rgba::BLACK);
        let circle = Shapes.circle(Vec2::new(1.0, 2.0), 50.0, Stroke::new(6.0), Paint::WHITE);
        let line = Shapes.line(
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Stroke::new(2.0),
            Paint::WHITE,
        );
        draw(&mut canvas, &circle, 3);
        draw(&mut canvas, &line, 1);
        draw(&mut canvas, &circle, 3);
        let numbers: Vec<u8> = canvas.layers().keys().copied().collect();
        assert_eq!(numbers, vec![1, 3], "层号升序（小在下）");
        assert_eq!(canvas.layers()[&1].len(), 1);
        assert_eq!(canvas.layers()[&3].len(), 2, "同层按调用顺序叠放");
    }

    #[test]
    fn infinite_canvas_carries_grid_or_nothing() {
        let plain = InfiniteCanvas::new();
        assert!(plain.grid().is_none());
        let gridded = InfiniteCanvas::new().with_grid(80.0, Rgba::new(1.0, 1.0, 1.0, 0.10));
        let grid = gridded.grid().expect("带底格");
        assert!((grid.step - 80.0).abs() < 1e-12);
        assert!((grid.color.a - 0.10).abs() < 1e-6);
        let mut canvas = Canvas::new(100, 100);
        canvas.attach_infinite(gridded);
        assert!(canvas.grid().is_some(), "attach_infinite 挂上即生效");
    }
}
