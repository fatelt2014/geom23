# 10_graphic_2d — 二维图形集

V3 迁移版（等价 V2 `03_product/example/10_graphic_2d`）。黑底 + 无限画布底格上的各种二维图形
（五角星 / 圆角矩形 / 圆 / 圆角正多边形 / 直线与端帽 / 填充）。声明式画布落成 `geom23_scene2d::Scene` →
`geom23_anim` 采样 → `composite_cached` 合成 → 真窗口上屏；不涉及 USD。

## 文件

| 文件 | 内容 |
|---|---|
| `src/main.rs` | 一句话启动：`Studio::new → .size → .with_perf_panel → .canvas(canvas::scene) → .boot(shell::StarCase::new)` |
| `src/shell.rs` | 壳：`impl App`，一帧一句 `studio.tick(frame)` |
| `src/canvas.rs` | 画面声明：`Canvas` / `Shapes` / `draw` / `edit.rotate_samples` / `edit.translate_y_samples` |
| `Cargo.toml` | 包 `geom23-example-graphic-2d`，bin 同名 |

## 跑法

```powershell
cargo run -p geom23-example-graphic-2d --offline --release
```

| 环境变量 | 作用 |
|---|---|
| `GEOM23_FRAMES` | 跑满 N 帧自动关窗（冒烟 / CI 用） |
| `GEOM23_SNAPSHOT` | 退出时把最后一帧编码 PNG 写到该路径 |
| `GEOM23_STEP_LOG=1` | 逐帧向 stderr 打原始步骤耗时行（交 `03_engine/00_studio/04_tools/05_step_log --file/--stdin` 聚合） |

## 窗口与交互（与 V2 同形）

- 标题「geom23 — 二维图形集」，初始客户区 1280×720 逻辑点，可缩放（客户区尺寸变 → 引擎按新逻辑画幅重建画面）。
- 动画：24 fps、舞台帧 0..=120（5 秒一圈）按墙钟循环回放——五角星 / 圆角矩形绕中心转一圈、三角上下浮动。
- 交互：滚轮缩放（以客户区中心为锚，25%..1600%）、左键按住拖动平移、`Esc` 或窗口 × 退出。

## USD 口径

纯二维案例，只有画幅、二维图形与像素目标，没有 USD 场景 / 三维相机，因此**不导出 USD**（与 V2 同口径）。