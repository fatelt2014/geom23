// 代码风格鸿蒙化
// USD 涉及：3D 页签挂 `01_animation` 的程序化 USD 场景（场景装配在兄弟案例库 `stage::build_stage`，本文件不碰 USD 类型）。
/*!
是什么：**UI 控件总览**（V3 迁移版，等价 V2 `03_product/example/21_ui_components`）——一扇窗里顶部
  `UI库 / 3D / 2D` 三页签：
  - `UI库`：左侧组件树（「全部」+ 7 类 ArkUI 组件 + geom23 自研 + 渲染控制语句，分组可收起）+ 右侧逐项详情
    （组件名称 + 可交互演示 + ArkUI 用法代码 + 「复制代码」一键写系统剪贴板）；
  - `3D`：整块内容区给 3D 视口，挂 `01_animation` 案例的舞台（贴图立方体绕 Y 轴自转）；
    指针落在 3D 槽位内即路由给该槽位的 `StageRuntime`：左键拖动旋转机位 / 右键或中键拖动平移 / 滚轮推拉 /
    单击实体选中并画蓝色包围盒与三轴把手（`G` 移动 / `T` 旋转 / `S` 缩放 / `Tab` 循环）/ 压住黄色灯光图标拖光源点；
  - `2D`：整块内容区给 2D 视口，挂 `10_graphic_2d` 案例的画面（旋转五角星 / 圆角矩形等）。

文件分工（V3 声明式）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .ui(Catalog, Show { .. }) → .boot(shell::UiCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `config/`：状态 `Catalog`、组件树数据 `TREE`（引擎 `ui::TREE`）、ArkUI 用法代码模板 `codeOf`、观测值；
  - `style/`：样式表（尺寸 / 间距 / 字号 / 取色，颜色引用引擎 Ant Design token）；
  - `layout/`：声明式页面（`build` 入口 + 顶栏 / 侧栏 / 内容 / 视口 / 演示）。

实现全部封装在引擎 `geom23_studio`：声明层 `ui`（`Column / Row / Scroll / Text / Button / Code / CopyButton /
  Sidebar / TabBar / Viewport3D / Viewport2D` + Ant Design 深 / 浅调色板 + `UiSurface` 排版落笔）+ 展示层
  `showcase::Showcase`（消息泵 / 输入分发 / 3D `StageRuntime` 与 2D `Backdrop` 槽位渲染 / 上屏 / 快照）。
  案例侧不出现窗口 / 像素 / 排版实现。

参数和返回：`cargo run -p geom23-example-ui-components --offline --release`；
  `GEOM23_FRAMES=N` 画满 N 帧自动关窗（冒烟 / 截图用）；`GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧编码 PNG 落盘；
  `GEOM23_UI_THEME=dark|light` 初始深浅（默认深色）；`GEOM23_UI_FOCUS=<组件名>` 直接落到该组件详情页；
  `GEOM23_UI_SECTION=ui|3d|2d` 初始一级页签；`GEOM23_UI_VIEWPORT_WIDTH=<px>` 视口内部渲染宽上限（物理像素，0=不限制，默认 0）。
用在案例：05_example/09_performance_test/21_ui_components。
*/

mod shell;

use config::Catalog;
use geom23_example_animation::stage;
use geom23_example_graphic_2d::canvas;
use geom23_example_ui_components::config;
use geom23_example_ui_components::layout;
use geom23_example_ui_components::style::style::ThemeColorMode;
use geom23_studio::{Show, Studio, StudioError};

// 全仓案例 main 逐字同形（只有配置数据不同）：Studio::new → .size → 案例配置（.ui(状态, Show)）→ .boot。
fn main() -> Result<(), StudioError> {
    let mut catalog = Catalog::new();
    catalog.mode = ThemeColorMode::from_env();
    // 取证入口：`GEOM23_UI_FOCUS=<组件名>` 直接落到该组件单件详情页；`GEOM23_UI_SECTION=ui|3d|2d` 选初始页签。
    if let Ok(name) = std::env::var("GEOM23_UI_FOCUS") {
        if !name.trim().is_empty() {
            catalog.focus = Some(name.trim().to_owned());
        }
    }
    if let Ok(section) = std::env::var("GEOM23_UI_SECTION") {
        catalog.section = match section.trim().to_ascii_lowercase().as_str() {
            "3d" => config::SECTION_3D,
            "2d" => config::SECTION_2D,
            _ => config::SECTION_UI,
        };
    }
    let show = Show {
        build: layout::build,
        stage: stage::build_stage,
        canvas: canvas::scene,
        mood: config::moodOf,
        tab: config::tabOf,
        focus: config::focusOf,
        run: config::runOf,
        sync: config::syncReadout,
    };
    Studio::new("geom23 — UI 控件总览")
        .size(1180, 760)
        .ui(catalog, show)
        .boot(shell::UiCase::new)
}