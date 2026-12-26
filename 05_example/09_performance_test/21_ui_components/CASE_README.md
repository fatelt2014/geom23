# 21_ui_components — UI 控件总览（UI 库 / 3D / 2D 三页签）

V3 迁移版（等价 V2 `03_product/example/21_ui_components`）。一扇窗里顶部 `UI库 / 3D / 2D` 三页签：

- **UI库**：左侧组件树（「全部」+ 7 类 ArkUI 组件 + geom23 自研 + 渲染控制语句，分组可收起）+ 右侧逐项详情
  （组件名称 + 可交互演示 + ArkUI 用法代码 + 「复制代码」一键写系统剪贴板）；
- **3D**：整块内容区给 3D 视口，挂 `01_animation` 案例的舞台（贴图立方体绕 Y 轴自转）；指针落在 3D 槽位内
  即路由给该槽位的 `StageRuntime`（活动摄像机 Alt+左键平移 / Alt+右键旋转 / 滚轮推进拉远，兼容旧口径左键旋转、右键或中键平移 / 单击选中 + 三轴把手 / 拖灯光把手）；
- **2D**：整块内容区给 2D 视口，挂 `10_graphic_2d` 案例的画面（旋转五角星 / 圆角矩形等）。

## 文件

| 文件 | 内容 |
|---|---|
| `src/main.rs` | 一句话启动：`Studio::new → .size → .ui(Catalog, Show { .. }) → .boot(shell::UiCase::new)` |
| `src/shell.rs` | 壳：`impl App`，一帧一句 `studio.tick(frame)` |
| `src/config/` | 状态 `Catalog`、组件树数据 `TREE`（引擎 `ui::TREE`）、ArkUI 用法代码模板 `codeOf`、观测值 |
| `src/style/` | 样式表：尺寸 / 间距 / 字号 / 取色（颜色引用引擎 Ant Design token） |
| `src/layout/` | 声明式页面：`build` 入口 + 顶栏 / 侧栏 / 内容 / 视口 / 演示 |
| `Cargo.toml` | 包 `geom23-example-ui-components`，bin 同名 |

实现全部封装在引擎 `geom23_studio`（声明层 `ui`：`Column / Row / Scroll / Text / Button / Code / CopyButton /
Sidebar / TabBar / Viewport3D / Viewport2D` + Ant Design 深 / 浅调色板；展示层 `showcase::Showcase`：
消息泵 / 输入分发 / 3D `StageRuntime` 与 2D `Backdrop` 槽位渲染 / 上屏 / 快照）。

## 跑法

```powershell
cargo run -p geom23-example-ui-components --offline --release
```

| 环境变量 | 作用 |
|---|---|
| `GEOM23_FRAMES` | 跑满 N 帧自动关窗（冒烟 / 截图用） |
| `GEOM23_SNAPSHOT` | 退出时把最后一帧编码 PNG 写到该路径 |
| `GEOM23_UI_THEME=dark\|light` | 初始深浅主题（默认深色） |
| `GEOM23_UI_FOCUS=<组件名>` | 直接落到该组件详情页 |
| `GEOM23_UI_SECTION=ui\|3d\|2d` | 初始一级页签 |
| `GEOM23_UI_VIEWPORT_WIDTH=<px>` | 视口内部渲染宽上限（物理像素，0=不限制，默认 0） |

## USD 与口径

- 3D 页签挂的是 `05_example/09_performance_test/01_animation` 的舞台（`geom23_example_animation::stage`），导出的
  `release/draw_cube.usda` 等 USD 产物由该案例 / 引擎负责；本案例文件不直接碰 USD 类型。
- 组件清单以 V3 引擎 `ui::TREE` 为准：V2 的 100+ 专属形态未逐件搬完（看板有记录，按需逐件补）。