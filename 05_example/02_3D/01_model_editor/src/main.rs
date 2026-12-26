// 代码风格鸿蒙化
// USD 涉及：本案例声明 `.export("release/model_editor.usda")`，由引擎 `geom23_studio::stage` 导出 USD 场景；
// 本文件本身不碰 USD 类型。
/*!
是什么：**三维模型编辑器**（`05_example/02_3D/01_model_editor`，仿 Blender 5.3.1 的简化版）——
  真窗口打开三维视口：左侧叠一块 240 pt 宽的按钮面板（UI 覆盖层），全部是按钮：
  - **物体模式**：点击模型选中 → Blender 口径把手**移动 / 旋转 / 缩放**（轴箭头 / 平面块 / 视向把手，
    也可按 G / R / S 热键，Tab 切编辑模式，面板切全局 / 局部坐标系）；
  - **编辑模式**：在选中实体的网格上编辑**点 / 线 / 面**（面板或 1 / 2 / 3 切元素），常驻工具
    **选择 / 移动 / 旋转 / 缩放**（G / R / S，拖同一套把手改选中顶点），一键操作
    **挤出 / 内插 / 倒角 / 细分 / 删除**（X / Delete），A 全选、Ctrl+Z 撤销、Ctrl+Shift+Z 重做；
    Shift + 点击 = 加选 / 反选；活动摄像机：Alt + 左键拖动 = 平移，Alt + 右键拖动 = 旋转，滚轮 = 推进拉远
    （兼容旧口径：右键 / 中键拖动或 Shift + 左键拖动 = 平移，左键拖动空白 = 旋转）。

文件分工（V3 声明式：案例侧只写声明，实现在引擎 `geom23_studio`，引擎只依赖 `01_geom23` SDK）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .stage(..) → .model_editor() → .renderer(..)
    → .chain(..) → .export(..) → .shot(..) → .keys([..]) → .boot(shell::ModelEditorCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `stage.rs`：舞台声明（1.2 m 立方体 + 黏土材质 + 主光 / 穹顶灯 + 相机）；
  - 需求文档：`模型编辑器.md`（同目录）。
实现全在引擎 `geom23_studio::model_editor`（`03_engine/00_studio/src/03_3d/03_model_editor/`）。

参数和返回：`cargo run -p geom23-example-model-editor --offline --release`；
  `GEOM23_FRAMES=N` 画满 N 帧自动关窗；`GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧编码 PNG 落盘。
用在案例：05_example/02_3D/01_model_editor。
*/

mod shell;

use geom23_example_model_editor::stage;
use geom23_studio::renderer::{Chain as RendererChain, Choice as RendererChoice};
use geom23_studio::{Studio, StudioError};

// 全仓案例 main 逐字同形：Studio::new → .size → 案例配置 → .boot。
fn main() -> Result<(), StudioError> {
    Studio::new("geom23 — 模型编辑器")
        .size(1280, 720)
        .stage(stage::build_stage)
        .model_editor()
        .renderer(RendererChoice::Raster)
        .chain(RendererChain::Vulkan)
        .export("release/model_editor.usda")
        .shot("release/model_editor.png")
        .keys([
            "Esc 退出",
            "Tab 切换物体 / 编辑模式，Home 复位机位",
            "G 移动 / R 旋转 / S 缩放（拖轴 / 平面 / 视向把手）",
            "编辑模式：1/2/3 点线面，A 全选，X 删除，Ctrl+Z 撤销",
            "Alt+左键 平移 / Alt+右键 旋转 / 滚轮 推进拉远",
        ])
        .boot(shell::ModelEditorCase::new)
}