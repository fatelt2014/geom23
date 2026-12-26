// 代码风格鸿蒙化
// USD 涉及：本案例声明 `.export("release/draw_cube.usda")`，由引擎 `geom23_studio::stage` 导出 USD 场景；
// 本文件本身不碰 USD 类型。
/*!
是什么：**程序化 USD 贴图立方体**（V3 迁移版，等价 V2 `03_product/example/01_animation`）——
  一个 1 m 立方体每面切 65×65 格（50,700 三角）贴上 `logotexture.png`（经 `defs/logo.sdr` 的
  `base_color_map`），暖白平行主光 + 冷蓝穹顶灯，双机位（`Cam` 28° 活动 / `Close` 50° 备用），
  绕 +Y 轴 288 帧自转一圈（24 fps 循环回放）→ 引擎 `geom23_studio::stage` 的三维视口（CPU 路径追踪
  + 纹理采样）逐帧出图。

文件分工（V3 声明式）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .with_perf_panel → .stage(stage::build_stage)
    → .renderer(..) → .export(..) → .shot(..) → .keys([..]) → .boot(shell::CubeCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `stage.rs`：舞台声明（立方体 + 细分 + 材质 `geom23Logo` + 主光 / 穹顶灯 + 双相机 + 旋转关键帧 + 时间范围）；
  - `defs/logo.sdr`：着色器定义（数值基色白 + `base_color_map` 贴图路径）；
  - `07_assets/logotexture.png`：贴图素材（PNG）。

实现全部封装在引擎 `geom23_studio`（`03_engine/00_studio`，只依赖 `01_geom23` SDK）：舞台声明 → `stage::Model`
→ `StageRuntime`（`renderer::Renderer`：按 `.renderer(..)`/`.chain(..)` 声明的档位建后端，默认光栅化 × Vulkan 执行链
= CPU 软光栅；光追档 = 渐进累积 `geom23_soft::path::render_with_sampler` + 解析 + 降噪）→ `WindowsHost` 真窗口 + 上屏；
引擎逐帧按墙钟推进动画帧号（`geom23_anim::playback::loop_frame`，24 fps 循环 0..288 帧），按关键帧插值
绕 +Y 轴角度后重折场景重渲；渲染器可调参数集中在 `geom23_studio::renderer::parameter`（`09_renderer/01_parameter.rs`）；
开窗时把舞台导出成 `release/draw_cube.usda`（含贴图 `UsdUVTexture` 连接 / `DomeLight` / `xformOp:rotateXYZ` /
`startTimeCode/endTimeCode`），累计样本达标（16 spp）后落一张纯视口 `release/draw_cube.png`。

窗口与运行口径：
  - 标题「geom23 — 程序化 USD 贴图立方体」、初始客户区 800×600 逻辑点、可缩放；
  - 动画：默认循环回放（绕 Y 轴 12 s 一圈）；`GEOM23_HOLD_TIME=1` 时停在起始帧（供 `.shot(..)` 收敛出图）；
    交互（`13_interaction3d` 引擎交互层）：活动摄像机 **Alt + 左键拖动平移 / Alt + 右键拖动旋转 / 滚轮推进拉远** / 兼容旧口径（左键拖动空白旋转、右键或中键拖动平移、Shift + 左键拖动平移；指针在性能面板内滚面板）/
    单击实体**选中**（蓝色包围盒 + 三轴把手 X 红 / Y 绿 / Z 蓝，`G` 移动 / `T` 旋转 / `S` 缩放 / `Tab` 循环），
    压住轴把手拖动改实体变换（X/Z 旋转与缩放折进网格顶点并同步法线）/ **压住黄色灯光图标拖动 = 拖平行光光源点**（灯光把手）/
    **`C` 切换多相机 rig**（`Cam` 28° ⇄ `Close` 50°，机位摆到所选相机声明位置）/ `R` 复位机位 / `Esc` 或窗口 × 退出；
  - 渲染器档位：`.renderer(RendererChoice::Raster).chain(RendererChain::Vulkan)`（本案例声明；引擎默认也是光栅化 × Vulkan 执行链；
  - 性能面板：`perf::D3`（执行链 + 渲染器小节：档位 / 迭代 / 累计采样 / 累计射线 / 覆盖像素 / 耗时 / 降噪）。

参数和返回：`cargo run -p geom23-example-animation --offline --release`；
  `GEOM23_FRAMES=N` 画满 N 帧自动关窗（冒烟 / CI 用）；`GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧（含面板）编码 PNG 落盘；
  `GEOM23_STEP_LOG=1` 逐帧向 stderr 打原始步骤耗时行；`GEOM23_PANEL_DUMP=N` 画到第 N 帧把面板行清单打到终端；
  `GEOM23_HOLD_TIME=1` 冻结动画在起始帧（收敛出图用）。
用在案例：05_example/09_performance_test/01_animation。
*/

mod shell;

use geom23_example_animation::stage;
use geom23_studio::renderer::{Chain as RendererChain, Choice as RendererChoice};
use geom23_studio::{perf, Studio, StudioError, UiLayer};

// 全仓案例 main 逐字同形（只有配置数据不同）：Studio::new → .size → .with_perf_panel → 案例配置 → .boot。
fn main() -> Result<(), StudioError> {
    Studio::new("geom23 — 程序化 USD 贴图立方体")
        .size(800, 600)
        .with_perf_panel(perf::D3, UiLayer::Panel)
        .stage(stage::build_stage)
        .renderer(RendererChoice::Raster)
        .chain(RendererChain::Vulkan)
        .export("release/draw_cube.usda")
        .shot("release/draw_cube.png")
        .keys(["Esc 退出", "R 复位机位", "左键转 / 滚轮推拉"])
        .boot(shell::CubeCase::new)
}
