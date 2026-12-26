// 代码风格鸿蒙化
// USD 未涉及：数据绘图案例只声明图表展示（声明见 cases.rs / minimal_cases.rs / composite_cases.rs），导出由引擎走 SandboxFs，不碰 USD 场景。
/*!
是什么：**数据绘图案例**（`05_example/03_charts/01_charts`）—— 一扇窗，**两个案例**（`1` / `2` 切换，或 `[` `]` 前后切），
  底部状态条显示当前案例 / 视图与键位提示：

  1. **最小案例**（`最小案例.md`，见 `src/minimal_cases.rs`）：
     - 一条正弦曲线 `y = sin(x)`，坐标轴自动确定范围与刻度，带标题和坐标轴名称；
     - **只导出一张图**：`release/01_charts/minimal.svg`。
  2. **综合案例**（`综合案例.md`，见 `src/composite_cases.rs`）：
     - **2 行 3 列六个面板**：多条折线（图例 + 「峰值」文字箭头标注）/ 散点与拟合直线 / 对数坐标 /
       分组柱状 / 双纵轴（左 `x²`、右 `√x`）/ 三维螺旋线（按住拖动旋转）；
     - 鼠标悬停任意面板数据点显示数值（三维点显示 `(x, y, z)`）；
     - `E` 导出整张图 `composite.svg` + `composite.png`。

文件分工（`charts案例侧规范.md`，案例侧只写声明，实现全在引擎 `geom23_studio`，引擎只依赖 `01_geom23` SDK）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .charts(declaration) → .export(..)
    → .keys([..]) → .boot(shell::ChartsCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `lib.rs`：库入口，只列出对外公开的模块；
  - `data.rs`：数据（只产出数值）；
  - `cases.rs`：案例清单（最小案例 / 综合案例）与总声明函数 `declaration`；
  - `minimal_cases.rs`：最小案例的图表声明（一条正弦曲线，只导出一张图）；
  - `composite_cases.rs`：综合案例的 2×3 综合图声明；
  - `tests.rs`：所有案例的测试；
  - 需求文档：`最小案例.md`、`综合案例.md`；运行说明：`CASE_README.md`；
    MATLAB 对照：`reference/minimal/reference_minimal.m`、`reference/composite/reference_composite.m`。

实现全在引擎 `geom23_studio::charts`（`03_engine/00_studio/src/05_charts/`）：图表 / 综合图按客户区排版、
形状 / 描边 / 文字光栅化、底部状态条、读数叠加（含三维 `(x, y, z)`）、三维面板拖动旋转、SVG / PNG 导出、
窗口帧循环与上屏。

参数和返回：`cargo run -p geom23-example-charts --offline --release`；
  `GEOM23_CHART_CASE=2` 直接从综合案例起播；`GEOM23_FRAMES=N` 画满 N 帧自动关窗；
  `GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧编码 PNG 落盘；
  `GEOM23_PANEL_FONT=<ttf 路径>` 覆盖图表字体（默认随 SDK 内置的 HarmonyOS Sans SC）。
用在案例：05_example/03_charts/01_charts。
*/

mod shell;

use geom23_example_charts::cases::declaration;
use geom23_studio::{Studio, StudioError};

// 全仓案例 main 逐字同形（只有配置数据不同）：Studio::new → .size → 案例配置 → .boot。
fn main() -> Result<(), StudioError> {
    Studio::new("geom23 — 数据绘图")
        .size(1180, 760)
        .charts(declaration)
        .export("release/01_charts")
        .keys([
            "1-2 切换案例（[ ] 也可前后切换；1 最小案例，2 综合案例）",
            "鼠标悬停读取最近数据点数值（综合图任意面板与三维曲线都支持）",
            "综合图：在三维面板上按住拖动旋转",
            "E 导出当前视图（最小案例导出 1 张 SVG；综合案例导出 SVG + PNG）/ Esc 退出",
        ])
        .boot(shell::ChartsCase::new)
}
