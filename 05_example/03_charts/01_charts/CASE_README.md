# 01_charts · 数据绘图案例（两个案例：最小案例 / 综合案例）

`geom23_plot` 的展示案例，数据全部由代码生成、不读文件；案例侧**只写声明**（数据 + 图表配置），
窗口 / 输入 / 光栅化（形状 + 描边 + 文字）/ 读数叠加 / 状态条 / SVG + PNG 导出全在引擎
`geom23_studio::charts`（`03_engine/00_studio/src/05_charts/`），引擎只依赖 `01_geom23` SDK。

## 目录结构（`charts案例侧规范.md`）

```text
05_example/03_charts/01_charts/
├── Cargo.toml                  工程配置：包 geom23-example-charts（只依赖 geom23_studio）
├── 最小案例.md                  需求：最小案例（一条正弦曲线，只导出一张图）
├── 综合案例.md                  需求：综合案例（2×3 六面板综合图）
├── CASE_README.md              本说明：如何运行、命令、环境变量、产物位置
├── reference/
│   ├── minimal/reference_minimal.m      最小案例的 MATLAB 对照脚本（plot → minimal.svg）
│   └── composite/reference_composite.m  综合案例的 MATLAB 对照脚本（2×3 → composite.png / .svg）
└── src/                        案例目录
    ├── main.rs                 入口：窗口标题与尺寸、交给引擎的声明 declaration、导出位置、按键提示
    ├── shell.rs                壳：每一帧调用一次引擎 studio.tick(frame)，判断是否关闭窗口
    ├── lib.rs                  库入口：只列出对外公开的模块
    ├── data.rs                 数据：只产出数值（两个案例共用）
    ├── cases.rs                案例清单与总声明函数 declaration（1 最小案例，2 综合案例）
    ├── minimal_cases.rs        最小案例的图表声明（一条正弦曲线，只导出一张图 minimal.svg）
    ├── composite_cases.rs      综合案例的 2×3 综合图声明（六面板，导出 composite.svg + composite.png）
    └── tests.rs                所有案例的测试
```

引用方向：`main.rs ── declaration ──▶ cases.rs ──▶ minimal_cases.rs / composite_cases.rs ──▶ data.rs`；
`shell.rs` 只使用引擎运行时，不引用任何案例文件。

## 运行

```text
cargo run -p geom23-example-charts --offline --release
GEOM23_CHART_CASE=2 cargo run -p geom23-example-charts --offline          # 直接从案例 2（综合案例）起播
GEOM23_FRAMES=4 GEOM23_SNAPSHOT=temporary_files/01_charts_window.png cargo run -p geom23-example-charts --offline
```

- 真窗口（初始 1180×760 逻辑 pt，可缩放；高 DPI 下按物理像素出图）；
- 开窗即把两个案例的图导出到 `release/01_charts/`：
  - 最小案例：**只导出一张图** `minimal.svg`（单 `<svg>` 根，矢量）；
  - 综合案例：`composite.svg`（整张 2×3 图矢量）+ `composite.png`（按 1500×900 设计画幅光栅化）；
  - 同时在同目录写纯文本耗时日志 `charts_export_log.txt`（逐视图耗时 ms、合计；`E` 再导出时追加一行）；
- 环境变量：`GEOM23_CHART_CASE=1|2` 指定起始案例；`GEOM23_FRAMES=N` 画满 N 帧自动关窗；
  `GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧编码 PNG；`GEOM23_PANEL_FONT=<ttf>` 覆盖图表字体；
  `GEOM23_STEP_LOG=1` 逐帧向 stderr 打步骤耗时行（`cargo run --release -p step_log -- --file <读数文件>` 聚合）；
  `GEOM23_FRAME_PORT=47800` 每帧上屏后发 UDP 帧标记（`cargo run --release -p perf_monitor -- --port 47800` 统计 FPS / 帧耗时）。

## 窗口操作

| 操作 | 效果 |
|---|---|
| `1` / `2`（或 `[` `]`） | 切换案例（底部状态条显示「案例 i/2 · 名字」：1 最小案例，2 综合案例） |
| 鼠标悬停 | 综合案例：读数显示最近数据点的引导线 + 圆点 + `(x, y)`（三维点显示 `(x, y, z)`），值取数据表原值、保留 3 位小数；最小案例不打开读数 |
| 在综合案例三维面板按住拖动 | 旋转螺旋线（偏航 / 俯仰；切案例后复位） |
| `E` | 导出当前视图（最小案例 → `minimal.svg`；综合案例 → `composite.svg` + `composite.png`），耗时追加到日志 |
| `Esc` / 窗口 × | 退出 |

## 案例 1 · 最小案例（`最小案例.md`，`src/minimal_cases.rs`，1 个视图）

| 项目 | 内容 | 用到的 `geom23_plot` 能力 |
|---|---|---|
| 曲线 | 一条折线 `y = sin(x)`（x 取 0..2π 等距 100 点） | `SeriesKind::Line` + `Theme::matlab()` |
| 坐标轴 | 横轴 `x`、纵轴 `y`，范围与刻度自动 | `AxisSpec::linear()` 自动域与刻度 |
| 标题 / 轴名 | `最小案例：y = sin(x)`、`x`、`y` | `ChartOptions::title`、`AxisSpec::title` |
| 导出 | **只导出一张图**：`release/01_charts/minimal.svg` | `Chart::to_svg()`（引擎导出时调用） |

预期：横轴自动域 `(0, 8)` 刻度 `0 2 4 6 8`；纵轴自动域 `(-1, 1)` 刻度 `-1.0 -0.5 0.0 0.5 1.0`；只有一条折线（100 点）、无图例。

## 案例 2 · 综合案例（`综合案例.md`，`src/composite_cases.rs`，1 个视图）

2 行 3 列六个面板（行优先），设计画幅 `1500 × 900`：

| 位置 | 面板 | 内容 | 声明 / 能力 |
|---|---|---|---|
| 第 1 行第 1 列 | 多条折线图 | 正弦 / 余弦 / 半幅正弦（图例：sin / cos / sin/2）+ 「峰值」文字箭头标注 | `Chart::annotate(Annotation)`（文字底板 + 箭头指向峰值 `(1.587, 1.0)`） |
| 第 1 行第 2 列 | 散点图 | 50 个点 `y = x/2 + 噪声`（固定种子 SplitMix64）+ 拟合直线 `y = x/2` | `SeriesKind::Scatter` + `Line` |
| 第 1 行第 3 列 | 对数坐标图 | `x = 1..10`，`y = 2^x`，纵轴对数刻度 `10 / 100 / 1,000` | `AxisSpec::log()` |
| 第 2 行第 1 列 | 柱状图 | 两组各 5 根柱子并排（A = 3 5 2 7 4，B = 2 4 6 1 3）+ 图例 | `AxisSpec::band()` + 多柱系列并排 |
| 第 2 行第 2 列 | 双纵轴图 | 左轴 `x²`（`0..100`）、右轴 `√x`（`0..4`），各自刻度独立 | `Chart::build_dual(..)` + `SeriesSpec::on_right_axis()`；`ChartScene.y_right_axis` |
| 第 2 行第 3 列 | 三维曲线 | 螺旋线 `[cos t, sin t, t/(3π)]`，`t ∈ [0, 6π]` 200 点，可拖动旋转 | 引擎 `Curve3d` 面板（立方体线框 + 轴名 x / y / z + 投影锚点） |

导出：`release/01_charts/composite.svg`（整张图矢量，单 `<svg>` 根）与 `release/01_charts/composite.png`
（按 1500×900 光栅化）；窗口 `GEOM23_SNAPSHOT` 另可存整扇窗口（含状态条）的 PNG。

## 与 MATLAB 对照

图表主题用 `Theme::matlab()`（MATLAB R2014b+ 默认七色 `#0072BD #D95319 #EDB120 #7E2F8E #77AC30 #4DBEEE #A2142F`，
深灰 `#262626` 文字 / 轴线），SVG 颜色从线性 `Color4` 写回 sRGB，取色误差 < 1/255；`geom23_plot` 默认主题仍是 ECharts。
参考脚本：`reference/minimal/reference_minimal.m`（最小案例）、`reference/composite/reference_composite.m`（综合案例 2×3）。

## 现状与边界

- 两个案例都在同一扇窗口里（`1` / `2` 切换），各 1 个视图；综合图的 2×3 排版、读数叠加、三维拖动旋转、
  SVG + PNG 导出全在引擎 `geom23_studio::charts`（`01_decl.rs` / `02_paint.rs` / `03_runtime.rs` / `04_composite.rs`）；
- 最小案例只导出一张 SVG（`minimal.svg`），不导出 PNG；
- 三维面板为轻量级正交投影（线框 + 轴名 + 曲线 + 读数），不引入 3D 相机 / 透视 / 深度排序；
- 导出 PNG 为引擎光栅化结果（线性帧缓冲 → `geom23_io::image_io::write_png`），与窗口显示同一份图元；
  `l4_geom23_2d` 的通用 `ChartScene` 栅格化仍未接（记在协作看板）。
