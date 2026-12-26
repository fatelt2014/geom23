// 代码风格鸿蒙化
// USD 涉及：本案例声明 `.export("release/glow_cube.usda")`，由引擎 `geom23_studio::stage` 导出 USD 场景；
// 本文件本身不碰 USD 类型。
/*!
是什么：**五个球 · 五张材质**（V3 迁移版）—— 程序生成器吐五个一样的球，材质只写「表面用哪一档」
  （三个快速档 `Preview::pbr / lambert / emissive` + 加载一份着色器产物 + 加载一份定义 id）
  → 引擎 `geom23_studio::stage` 的三维视口（CPU 路径追踪）出图。等价于 V2 `03_product/example/06_shader`。
  文件分工（V3 声明式，与 V2 三页同形）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .with_perf_panel → .stage(stage::build_stage)
    → .export(..) → .shot(..) → .keys([..]) → .boot(shell::GlowCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `stage.rs`：舞台声明（五球五材质 + 主光 / 补光 + 相机；坐标按 V3 契约 Y 上）；
  - `shader.rs`：着色器名字声明（`geom23Glow` / `geom23Custom` + 产物路径）；定义在 `defs` 目录的 `.sdr` 文件。

实现全部封装在引擎 `geom23_studio`（`03_engine/00_studio`，只依赖 `01_geom23` SDK）：舞台声明 → `stage::Model`
→ `StageRuntime`（`renderer::Renderer`：按 `.renderer(..)`/`.chain(..)` 声明的档位建后端，默认光栅化 × Vulkan 执行链
= CPU 软光栅；光追档 = 渐进累积 `geom23_soft::path::render` + 解析 + 降噪）→ `WindowsHost` 真窗口 + 上屏；
渲染器可调参数集中在 `geom23_studio::renderer::parameter`（`09_renderer/01_parameter.rs`，全部中文注释）；
开窗时把舞台导出成 `release/glow_cube.usda`、累计样本达标（16 spp）后落一张纯视口 `release/glow_cube.png`。

窗口与运行口径：
  - 标题「geom23 — 五个球 · 五张材质」、初始客户区 960×600 逻辑点、可缩放（客户区尺寸变 → 引擎按新逻辑画幅重渲）；
  - 静态舞台（无动画）；交互（`13_interaction3d` 引擎交互层）：活动摄像机 **Alt + 左键拖动平移 / Alt + 右键拖动旋转 / 滚轮推进拉远** / 兼容旧口径（左键拖动空白旋转、右键或中键拖动平移、Shift + 左键拖动平移；指针在性能面板内滚面板）/
    单击实体**选中**（蓝色包围盒 + 三轴把手 X 红 / Y 绿 / Z 蓝，`G` 移动 / `T` 旋转 / `S` 缩放 / `Tab` 循环），
    压住轴把手拖动改实体变换（X/Z 旋转与缩放折进网格顶点并同步法线）/ **压住黄色灯光图标拖动 = 拖灯光光源点**
    （UsdLux 六种灯把手：平行光 / 球光 / 矩形 / 圆盘 / 柱面 / 穹顶环境标；本案 Key 平行光、Fill 球光）/
    `R` 复位机位 / `Esc` 或窗口 × 退出；
    相机在动时按快画质（缩小预览画幅 + 单样本）跟手，停下后引擎自动回全画幅从零往上渐进累积到目标轮数；
  - 渲染器档位：`.renderer(RendererChoice::Raster).chain(RendererChain::Vulkan)`（本案例声明；引擎默认也是光栅化 × Vulkan 执行链）；三台渲染器
    内置视口 / 光栅化 / 光线追踪 × 三条执行链 CPU / Vulkan / GLES 全部接入：运行时 `Q/W/E` 切渲染器、
    `1/2/3` 切执行链，`GEOM23_RENDERER=viewport|raster|raytrace` / `GEOM23_CHAIN=cpu|vulkan|gles` 可改初始组合
    （V3 暂无 Vulkan/GLES GPU 后端，两条 GPU 链按 CPU 基线等价兜底，面板「链上后端」如实标注）；
  - 性能面板：`perf::D3`（执行链 + 渲染器小节：档位 / 迭代 / 累计采样 / 累计射线 / 覆盖像素 / 耗时 / 降噪）。

参数和返回：`cargo run -p geom23-example-shader --offline --release`；
  `GEOM23_FRAMES=N` 画满 N 帧自动关窗（冒烟 / CI 用）；`GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧（含面板）编码 PNG 落盘；
  `GEOM23_STEP_LOG=1` 逐帧向 stderr 打原始步骤耗时行；`GEOM23_PANEL_DUMP=N` 画到第 N 帧把面板行清单打到终端。
用在案例：05_example/09_performance_test/06_shader。
*/

mod shell;

use geom23_example_shader::stage;
use geom23_studio::renderer::{Chain as RendererChain, Choice as RendererChoice};
use geom23_studio::{perf, Studio, StudioError, UiLayer};

// 全仓案例 main 逐字同形（只有配置数据不同）：Studio::new → .size → .with_perf_panel → 案例配置 → .boot。
fn main() -> Result<(), StudioError> {
    Studio::new("geom23 — 五个球 · 五张材质")
        .size(960, 600)
        .with_perf_panel(perf::D3, UiLayer::Panel)
        .stage(stage::build_stage)
        .renderer(RendererChoice::Raster)
        .chain(RendererChain::Vulkan)
        .export("release/glow_cube.usda")
        .shot("release/glow_cube.png")
        .keys([
            "Esc 退出",
            "R 复位机位",
            "1/2/3 切执行链（CPU/Vulkan/GLES）",
            "Q/W/E 切渲染器（内置视口/光栅化/光线追踪）",
            "左键转 / 滚轮推拉",
        ])
        .boot(shell::GlowCase::new)
}
