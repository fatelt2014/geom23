// 代码风格鸿蒙化
// USD 未涉及：纯二维画面——声明式列图形 / 图层 / 时间码采样，没有 USD 场景与三维相机。
//! 是什么：本案的**画面**（V3 声明式）——黑底 + **10% 白网格的无限画布底格**，上面铺满各种二维图形
//!   （不同形状、不同颜色、不同线宽与接头）：五角星（带旋转采样动画）、圆角矩形（旋转采样动画）、圆、
//!   圆角正多边形（三角带纵向位移采样动画 / 五边 / 六边 / 八边 / 十二边）、直线（平头 / 圆头 / 方头端帽）、
//!   以及填充图形；每张图形用 `draw(&mut canvas, &图形, 图层号)` 指定所属图层（0 底 → 4 顶）。
//!
//! 案例侧**只写声明**（与 V2 `10_graphic_2d/src/canvas.rs` 同形，方法名按 V3 风格蛇形）：
//! `Canvas::new` → `clear` → `attach_infinite` → `Shapes.star / rect / circle / polygon / line` →
//! `edit.rotate_samples / translate_y_samples`（时间码采样，USD `timeSamples` 口径）→ `draw` → `time_range`。
//! 图形怎么落成 2D 显示树、采样怎么求值、窗口怎么开、帧循环怎么转、像素怎么上屏——全在引擎
//! `geom23_studio`（`03_engine/00_studio`，只依赖 `01_geom23`）里，本文件不碰 SDK / 窗口 / 像素。
//!
//! 坐标口径：所有坐标、半径、线宽都按设计稿 1800×1200 空间写（[`SHIFT_X`] / [`SHIFT_Y`] 把内容块挪到
//!   右上象限，给无限画布留出平移空间）；内容适配进窗口画幅（等比缩放 + 居中）由引擎按外接盒自动做。
//! 颜色口径：`Paint::from_hex(0xRRGGBB)` 是 sRGB 色值，引擎在样式层折成线性非预乘；透明色直接用 `Rgba::new`（线性）。
//! 动画口径：回放按舞台时间范围（0..=120 帧，24 fps = 5 秒一圈）按墙钟循环，画面不写「每秒多少度」。
//!
//! 参数和返回：`scene() -> Canvas`（设计稿 1800×1200，交 `main.rs` 的 `.canvas(canvas::scene)`）。
//! 一般用法：只由 `main.rs` 调；改画面改这里。
//! 用在案例：05_example/09_performance_test/10_graphic_2d、后续 21_ui_components（2D 页签挂同一份 `scene()`）。

use geom23_studio::{
    draw, Canvas, FillRule, InfiniteCanvas, LineCap, LineJoin, Paint, Rgba, Shapes, Stroke, Vec2,
};

/// 一圈多少**帧**：旋转 0 → 360° 的采样区间，也是舞台时间范围（USD `startTimeCode` / `endTimeCode` 口径；
/// 2D 案例不导 USD）。24 fps 下 120 帧 = 5 秒，回放按它循环，由壳按墙钟走。
const TURN_FRAMES: f64 = 120.0;

/// 设计稿画幅：所有坐标、半径、线宽都按这个 1800×1200 的空间写。
pub const DESIGN_WIDTH: u32 = 1800;

/// 设计稿画幅（高）。
pub const DESIGN_HEIGHT: u32 = 1200;

/// 整体偏移：所有图形在目标画幅上往右移 1000 设计稿单位（V2 同口径）。
pub const SHIFT_X: f64 = 1000.0;

/// 整体偏移：所有图形在目标画幅上往下移 800 设计稿单位（V2 同口径）。
pub const SHIFT_Y: f64 = 800.0;

/// 无限画布底格的世界间距（设计稿单位，V2 `len(80.0)` 同口径）。
pub const GRID_STEP: f64 = 80.0;

/// 本案的画面（设计稿 1800×1200）：图层 0 填充底图 / 1 直线与端帽 / 2 多边形 / 3 圆 / 4 动画图形。
#[must_use]
pub fn scene() -> Canvas {
    // ① 建立画布：黑底（设计稿 1800×1200）。
    let mut canvas = Canvas::new(DESIGN_WIDTH, DESIGN_HEIGHT);
    canvas.clear(Rgba::BLACK);

    // 设计稿坐标 → 画布坐标：整体平移（缩放归引擎视图，这里只留平移）。
    let x = |v: f64| SHIFT_X + v;
    let y = |v: f64| SHIFT_Y + v;

    // 无限画布：世界间距 80（设计稿单位）、10% 白细线；网格由引擎按视图可见范围现算。
    canvas.attach_infinite(
        InfiniteCanvas::new().with_grid(GRID_STEP, Rgba::new(1.0, 1.0, 1.0, 0.10)),
    );

    // 时间码表：先按帧列关键帧，再折成舞台时间码（不自己乘 timeCodesPerSecond）。
    let frames = [0.0, 30.0, 60.0, 90.0, TURN_FRAMES];
    let times: Vec<f64> = frames
        .iter()
        .map(|frame| canvas.time_code(*frame))
        .collect();

    // ② 五角星（金色 · 线宽 6 · 斜接尖角）——带时间码旋转采样：4 段 × 90° 一圈。
    let mut star = Shapes.star(
        Vec2::new(x(10.0), y(120.0)),
        70.0,
        Stroke::new(6.0).with_join(LineJoin::Miter),
        Paint::from_hex(0xFF_D2_4A),
    );
    star.edit
        .rotate_samples(&times, &[0.0, 90.0, 180.0, 270.0, 360.0]);

    // ③ 圆角矩形（青色 · 线宽 5 · 圆接 · 圆角 18）——旋转动画写成 `xformOp:rotate` 的 timeSamples：4 段 × 90° 一圈。
    let mut rect = Shapes.rect(
        x(250.0),
        y(60.0),
        150.0,
        100.0,
        18.0,
        Stroke::new(5.0).with_join(LineJoin::Round),
        Paint::from_hex(0x33_E0_FF),
    );
    rect.edit
        .rotate_samples(&times, &[0.0, 90.0, 180.0, 270.0, 360.0]);

    // ④ 圆（洋红 · 线宽 6 · 圆头）。
    let circle = Shapes.circle(
        Vec2::new(x(500.0), y(110.0)),
        50.0,
        Stroke::new(6.0).with_cap(LineCap::Round),
        Paint::from_hex(0xFF_4F_D8),
    );

    // ⑤ 正多边形 · 三角形（翠绿 · 线宽 5 · 斜接 · 圆角 16）——上下浮动写成纵向位移的 timeSamples：
    //    0 → 上 18 → 0 → 下 18 → 0，区间与旋转同一圈。
    let mut triangle = Shapes.polygon(
        Vec2::new(x(680.0), y(110.0)),
        52.0,
        3,
        16.0,
        Stroke::new(5.0).with_join(LineJoin::Miter),
        Paint::from_hex(0x4C_FF_7A),
    );
    triangle
        .edit
        .translate_y_samples(&times, &[0.0, -18.0, 0.0, 18.0, 0.0]);

    // ⑥ 正多边形 · 五边形（橙色 · 线宽 6 · 圆接 · 圆角 10）。
    let pentagon = Shapes.polygon(
        Vec2::new(x(110.0), y(320.0)),
        56.0,
        5,
        10.0,
        Stroke::new(6.0).with_join(LineJoin::Round),
        Paint::from_hex(0xFF_8A_33),
    );

    // ⑦ 正多边形 · 六边形（蓝色 · 线宽 5 · 斜切 · 圆角 12）。
    let hexagon = Shapes.polygon(
        Vec2::new(x(290.0), y(320.0)),
        58.0,
        6,
        12.0,
        Stroke::new(5.0).with_join(LineJoin::Bevel),
        Paint::from_hex(0x33_66_FF),
    );

    // ⑧ 正多边形 · 八边形（玫红 · 线宽 7 · 圆接 · 圆角 14）。
    let octagon = Shapes.polygon(
        Vec2::new(x(470.0), y(320.0)),
        58.0,
        8,
        14.0,
        Stroke::new(7.0).with_join(LineJoin::Round),
        Paint::from_hex(0xFF_33_66),
    );

    // ⑨ 正多边形 · 十二边形（青绿 · 线宽 4 · 斜切 · 圆角 10）。
    let dodecagon = Shapes.polygon(
        Vec2::new(x(650.0), y(320.0)),
        58.0,
        12,
        10.0,
        Stroke::new(4.0).with_join(LineJoin::Bevel),
        Paint::from_hex(0x2E_E6_C8),
    );

    // ⑩ 直线（金黄 · 线宽 8 · 圆头），水平一条。
    let line = Shapes.line(
        Vec2::new(x(60.0), y(470.0)),
        Vec2::new(x(740.0), y(470.0)),
        Stroke::new(8.0).with_cap(LineCap::Round),
        Paint::from_hex(0xFF_C2_33),
    );

    // ⑪ 直线端帽示例：三条短竖线，平头（白）/ 圆头（红）/ 方头（绿）。
    let cap_butt = Shapes.line(
        Vec2::new(x(80.0), y(530.0)),
        Vec2::new(x(80.0), y(570.0)),
        Stroke::new(10.0).with_cap(LineCap::Butt),
        Paint::WHITE,
    );
    let cap_round = Shapes.line(
        Vec2::new(x(130.0), y(530.0)),
        Vec2::new(x(130.0), y(570.0)),
        Stroke::new(10.0).with_cap(LineCap::Round),
        Paint::from_hex(0xFF_44_44),
    );
    let cap_square = Shapes.line(
        Vec2::new(x(180.0), y(530.0)),
        Vec2::new(x(180.0), y(570.0)),
        Stroke::new(10.0).with_cap(LineCap::Square),
        Paint::from_hex(0x44_FF_88),
    );

    // ⑫ 填充图形 · 圆角矩形（蓝色填充 + 白色描边，圆角 16，先填后描）。
    let filled_rect = Shapes
        .rect(
            x(260.0),
            y(510.0),
            130.0,
            80.0,
            16.0,
            Stroke::new(3.0),
            Paint::WHITE,
        )
        .filled(Paint::from_hex(0x22_55_CC), FillRule::NonZero);

    // ⑬ 填充图形 · 圆（半透明红色填充 + 橙红描边）。
    let filled_circle = Shapes
        .circle(
            Vec2::new(x(470.0), y(550.0)),
            42.0,
            Stroke::new(4.0),
            Paint::from_hex(0xFF_88_44),
        )
        .filled(
            Paint::solid(Rgba::new(0.9, 0.15, 0.15, 0.55)),
            FillRule::NonZero,
        );

    // ⑭ 填充图形 · 五角星（紫色填充 + 粉紫描边）。
    let filled_star = Shapes
        .star(
            Vec2::new(x(650.0), y(550.0)),
            46.0,
            Stroke::new(4.0).with_join(LineJoin::Miter),
            Paint::from_hex(0xE0_B0_FF),
        )
        .filled(Paint::from_hex(0x6A_2C_AA), FillRule::NonZero);

    // 四、绘制函数：按图层从下到上画到画布上，`draw` 最后一个参数是图层号：
    //     0 填充底图 / 1 直线与端帽 / 2 多边形 / 3 圆 / 4 动画图形（五角星、圆角矩形、三角）。
    //     图层号越小越靠下、越大越靠上；同层按调用顺序叠放；带采样的图形重绘时按当前时间码求值。
    draw(&mut canvas, &filled_rect, 0);
    draw(&mut canvas, &filled_circle, 0);
    draw(&mut canvas, &filled_star, 0);
    draw(&mut canvas, &line, 1);
    draw(&mut canvas, &cap_butt, 1);
    draw(&mut canvas, &cap_round, 1);
    draw(&mut canvas, &cap_square, 1);
    draw(&mut canvas, &pentagon, 2);
    draw(&mut canvas, &hexagon, 2);
    draw(&mut canvas, &octagon, 2);
    draw(&mut canvas, &dodecagon, 2);
    draw(&mut canvas, &circle, 3);
    draw(&mut canvas, &star, 4);
    draw(&mut canvas, &rect, 4);
    draw(&mut canvas, &triangle, 4);

    // ⑤ 一圈写成舞台的时间范围：回放按它循环，壳自己拿墙钟走，画面不写「每帧多少度」。
    canvas.time_range(0.0, TURN_FRAMES);
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_studio::Backdrop;

    #[test]
    fn scene_declares_five_layers_with_v2_shape_counts() {
        let canvas = scene();
        let numbers: Vec<u8> = canvas.layers().keys().copied().collect();
        assert_eq!(numbers, vec![0, 1, 2, 3, 4], "五个图层：0 底 → 4 顶");
        let counts: Vec<usize> = canvas.layers().values().map(Vec::len).collect();
        assert_eq!(counts, vec![3, 4, 4, 1, 3], "按 V2 draw 清单");
        assert_eq!(canvas.background(), Rgba::BLACK);
        let grid = canvas.grid().expect("挂了无限画布");
        assert!((grid.step - GRID_STEP).abs() < 1e-12);
        assert_eq!(canvas.time_range_value(), (0.0, TURN_FRAMES));
        assert_eq!(canvas.width(), DESIGN_WIDTH);
        assert_eq!(canvas.height(), DESIGN_HEIGHT);
    }

    #[test]
    fn compiled_scene_has_grid_plus_five_layers_and_animates() {
        let canvas = scene();
        let mut backdrop = Backdrop::compile(&canvas, 1280, 720).expect("落画面");
        let layers = backdrop.layers();
        assert_eq!(layers.len(), 6, "网格 + 五个图层");
        assert_eq!(layers[0].number, None, "第 0 条是网格底格");
        let counts: Vec<usize> = layers[1..]
            .iter()
            .map(|layer| {
                backdrop
                    .scene()
                    .children(layer.node)
                    .expect("图层节点")
                    .len()
            })
            .collect();
        assert_eq!(counts, vec![3, 4, 4, 1, 3], "各层图形数按 V2 draw 清单");

        // 图层 4 的三个动画图形：五角星（旋转）/ 圆角矩形（旋转）/ 三角（纵向位移）。
        let animated_layer = layers[5].node;
        let animated_children = backdrop.scene().children(animated_layer).expect("层 4");
        assert_eq!(animated_children.len(), 3);
        let star = animated_children[0];
        let triangle = animated_children[2];
        backdrop.set_frame(0.0).expect("采样第 0 帧");
        let star_at_zero = backdrop.scene().node(star).expect("星").transform;
        let triangle_at_zero = backdrop.scene().node(triangle).expect("三角").transform;
        backdrop.set_frame(30.0).expect("采样第 30 帧");
        let star_at_quarter = backdrop.scene().node(star).expect("星").transform;
        let triangle_at_quarter = backdrop.scene().node(triangle).expect("三角").transform;
        assert_ne!(star_at_zero, star_at_quarter, "第 30 帧五角星转了 1/4 圈");
        assert_ne!(
            triangle_at_zero, triangle_at_quarter,
            "第 30 帧三角上浮（纵向位移采样生效）"
        );
    }

    #[test]
    fn rotated_star_and_rounded_rect_stay_visible_across_the_loop() {
        // 回归：带旋转采样的五角星（金）与圆角矩形（青）在任意帧都要留在画幅里画出来。
        // 之前 `Scene::world_transform` 把父子顺序拼反（父在前），旋转被放到屏幕空间做，
        // 星和矩形被甩到画幅外（星中心落到 (1423, -11)），窗口里只剩纵向位移的三角。
        let canvas = scene();
        let mut backdrop = Backdrop::compile(&canvas, 1280, 720).expect("落画面");
        let mut cache = geom23_studio::CompositionCache::new(16);
        for frame in [0.0_f64, 15.0, 22.11, 30.0, 60.0, 90.0, 120.0] {
            backdrop.set_frame(frame).expect("采样");
            let image = backdrop.render(&mut cache, 1).expect("合成");
            let mut gold = 0usize;
            let mut cyan = 0usize;
            let mut green = 0usize;
            for px in image.data().chunks_exact(4) {
                let (r, g, b) = (px[0], px[1], px[2]);
                if r > 0.5 && g > 0.3 && b < 0.2 {
                    gold += 1;
                } else if r < 0.3 && g > 0.5 && b > 0.8 {
                    cyan += 1;
                } else if g > 0.5 && r < 0.3 && b < 0.5 {
                    green += 1;
                }
            }
            assert!(gold > 500, "第 {frame} 帧金色五角星可见，金色像素={gold}");
            assert!(cyan > 500, "第 {frame} 帧青色圆角矩形可见，青色像素={cyan}");
            assert!(green > 300, "第 {frame} 帧绿色三角可见，绿色像素={green}");
        }
    }
}
