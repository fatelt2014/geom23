// 代码风格鸿蒙化
// USD 未涉及：本案例 main 只做 Studio 启动配置（开窗尺寸 / 案例声明 / 导出目录 / 键位提示），不碰 USD 场景。
/*!
是什么：**最复杂 viz 案例**（`05_example/03_charts/02_viz`，需求见 `viz最复杂案例.md`）—— 一扇窗，
  **7 个案例**（`1`~`7` 直达或 `[` `]` 前后切）：案例 1~6 是六个单坐标区小图，案例 7 是 2×3 六坐标区综合图：

  - 案例 1~6：多条曲线（`sin` / `cos` / `0.5 sin`）/ 散点与拟合线 / 柱状（8 类两组）/ 阶梯与面积 /
    对数与双纵轴（横轴对数、左轴线性 `2^x`、右轴对数 `ln x`）/ 三维曲线（200 点螺旋线）；
  - 案例 7：2 行 3 列六坐标区综合图，**4 个视图**（`空格` / `←` `→` 切换）：
    `overview`（六区全显）/ `row1`（第 1 行三区）/ `row2`（第 2 行三区）/
    `large`（大数据量：20 条曲线 × 10000 个点）。

交互（全在引擎 `geom23_studio::charts`）：
  - `1`~`7` / `[` `]` 切案例；`空格` / `←` `→` 切视图；
  - 滚轮缩放当前坐标区；鼠标按住拖动平移当前坐标区；
  - 点击图例色块显示 / 隐藏该条曲线（至少保留一条可见）；
  - 悬停读取最近数据点数值；三维曲线面板按住拖动旋转；
  - `E` 导出当前视图（保留缩放 / 平移 / 图例状态）；`Esc` 退出。

文件分工（`viz最复杂案例.md`）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .charts(declaration) → .export(..)
    → .keys([..]) → .boot(shell::VizCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `lib.rs`：库入口，只列出对外公开的模块；
  - `data.rs`：数据（只产出数值）；
  - `cases.rs`：案例 1 到 6（单坐标区）与总声明函数 `declaration`；
  - `composite.rs`：综合图主题 / 坐标轴 / 六个小图 / `composite` / `composite_large` / 4 个视图的 `declaration`；
  - `tests.rs`：视图 / 综合图 / 第 5、6 坐标区 / 大数据量 / 主题 / 数据点数测试。

参数和返回：`cargo run -p geom23-example-viz --offline --release`；
  `GEOM23_CHART_CASE=7` 直接从综合图案例起播；`GEOM23_FRAMES=N` 画满 N 帧自动关窗；
  `GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧编码 PNG 落盘；
  `GEOM23_PANEL_FONT=<ttf 路径>` 覆盖图表字体（默认随 SDK 内置的 HarmonyOS Sans SC）。
用在案例：05_example/03_charts/02_viz。
*/

mod shell;

use geom23_example_viz::cases::declaration;
use geom23_studio::{Studio, StudioError};

// 全仓案例 main 逐字同形（只有配置数据不同）：Studio::new → .size → 案例配置 → .boot。
fn main() -> Result<(), StudioError> {
    Studio::new("geom23 — 最复杂 viz 案例")
        .size(1360, 860)
        .charts(declaration)
        .export("release/03_viz")
        .keys([
            "1-7 切换案例（[ ] 也可前后切换；1-6 单坐标区小图，7 为 2×3 六坐标区综合图）",
            "空格 / ← → 切换视图（综合图：overview / row1 / row2 / large）",
            "滚轮缩放当前坐标区 · 按住鼠标拖动平移当前坐标区",
            "点击图例色块显示 / 隐藏该条曲线（至少保留一条可见）",
            "鼠标悬停读取最近数据点数值；三维曲线面板按住拖动旋转",
            "E 导出当前视图（保留缩放 / 平移 / 图例状态）/ Esc 退出",
        ])
        .boot(shell::VizCase::new)
}
