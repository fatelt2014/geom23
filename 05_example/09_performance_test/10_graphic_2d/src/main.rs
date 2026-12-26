// 代码风格鸿蒙化
// USD 未涉及：纯二维案例——只有画幅、二维图形与像素目标，没有 USD 场景 / 三维相机。
/*!
是什么：**二维图形集**（V3 迁移版）—— 黑底 + 无限画布底格上的各种二维图形（五角星 / 圆角矩形 / 圆 /
  圆角正多边形 / 直线与端帽 / 填充），等价于 V2 `03_product/example/10_graphic_2d`。
  文件分工（V3 声明式，与 V2 三页同形）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .with_perf_panel → .canvas(canvas::scene) → .boot(shell::StarCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `canvas.rs`：画面声明（`Canvas` / `Shapes` / `draw` / `edit.rotate_samples` / `edit.translate_y_samples`）。

实现全部封装在引擎 `geom23_studio`（`03_engine/00_studio`，只依赖 `01_geom23` SDK）：声明式画布落成
`geom23_scene2d::Scene` → `geom23_anim` 采样 → `composite_cached` 合成 → `WindowsHost` 真窗口 + 上屏。

窗口与运行口径（V2 同形）：
  - 标题「geom23 — 二维图形集」、初始客户区 1280×720 逻辑点、可缩放（客户区尺寸变 → 引擎按新逻辑画幅重建画面）；
  - 动画：24 fps、舞台帧 0..=120（5 秒一圈）按墙钟循环回放 —— 五角星 / 圆角矩形绕中心转一圈、三角上下浮动；
  - 交互：滚轮缩放（以客户区中心为锚，25%..1600%）、左键按住拖动平移、Esc 或窗口 × 退出。

参数和返回：`cargo run -p geom23-example-graphic-2d --offline --release`；
  `GEOM23_FRAMES=N` 画满 N 帧自动关窗（冒烟 / CI 用）；`GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧编码 PNG 落盘；
  `GEOM23_STEP_LOG=1` 逐帧向 stderr 打原始步骤耗时行（交 `03_engine/00_studio/04_tools/05_step_log --file/--stdin` 聚合）。
用在案例：05_example/09_performance_test/10_graphic_2d。
*/

mod shell;

use geom23_example_graphic_2d::canvas;
use geom23_studio::{perf, Studio, StudioError, UiLayer};

// 全仓案例 main 逐字同形（只有配置数据不同）：Studio::new → .size → .with_perf_panel → 案例配置 → .boot。

fn main() -> Result<(), StudioError> {
    Studio::new("geom23 — 二维图形集")
        .size(1280, 720)
        .with_perf_panel(perf::D2, UiLayer::Panel)
        .canvas(canvas::scene)
        .boot(shell::StarCase::new)
}
