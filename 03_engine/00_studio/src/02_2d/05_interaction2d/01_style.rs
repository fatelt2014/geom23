// 代码风格鸿蒙化
// USD 未涉及：二维把手样式（只有屏幕像素尺寸与 sRGB 颜色）。
//! 二维选中把手的样式表（画法与默认值唯一真值已迁 `geom23_editor::overlay`）：
//! 这里只做屏幕像素口径的别名再导出，并保留命中 / 拖动容差的产品参数。
//! 单位：全部是屏幕像素（画布坐标，原点左上、y 向下）；颜色 sRGB `#RRGGBB`。

/// 包围框与把手的颜色（蓝，sRGB `#2D8CFF`）。
pub const COLOR: u32 = geom23_editor::overlay::SELECTION_COLOR;

/// 包围框描边线宽（像素）。
pub const BOX_WIDTH: f64 = geom23_editor::overlay::SELECTION_BOX_WIDTH;

/// 把手方块边长（像素）：四角四边共 8 个，都按这个边长画在框上。
pub const GRIP_SIDE: f64 = geom23_editor::overlay::HANDLE_SIDE;

/// 拾取容差（像素）：指针离把手中心在 `半边长 + 余量` 之内算按中。
pub const PICK_RADIUS: f64 = GRIP_SIDE * 0.5 + 2.0;

/// 拖动阈值（像素）：按下后指针移动超过这个距离才算真正拖动，单纯点击不会把图形挪偏。
pub const DRAG_THRESHOLD: f64 = 2.0;

/// 图形表面命中容差（像素）：点在描边半宽 + 该余量内算命中。
pub const PICK_TOLERANCE: f64 = 4.0;
