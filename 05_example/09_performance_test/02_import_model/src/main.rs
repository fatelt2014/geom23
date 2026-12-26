// 代码风格鸿蒙化
// USD 涉及：本案例声明 `.export("release/import_model.usda")`，由引擎 `geom23_studio::stage` 导出 USD 场景；
// 本文件本身不碰 USD 类型。
/*!
是什么：**导入 glTF 模型出图**（V3 迁移版，等价 V2 `03_product/example/02_import_modle`）——
  把 `07_assets/assets/portable_generator_1k.gltf/portable_generator_1k.gltf` 读成 USD 舞台真值
  （glTF 2.0：节点层级 / 多 primitive / PBR 材质 / 四路贴图；归一化最大边 2 m），补一块石膏地台
  （16 m 见方、32×32 格、抬到导入件最低点）、三盏灯（暖白平行主光 `Key` + 冷灰蓝穹顶 `Dome` +
  矩形柔光板 `Softbox`）与一台透视相机 `Cam`（28°），真窗口跑三维光栅化视口（默认档
  `Raster × Vulkan` 执行链），带性能面板（D3）与右上角「导出 USD 场景…」按钮面板（系统另存为），
  轨道相机可操控（Alt + 左键平移 / Alt + 右键旋转 / 滚轮推拉 / R 复位机位）。

文件分工（V3 声明式）：
  - `main.rs`（本文件）：一句话启动 —— `Studio::new → .size → .with_perf_panel → .with_export_panel
    → .stage(stage::build_stage_default) → .renderer(..) → .chain(..) → .export(..) → .shot(..)
    → .keys([..]) → .boot(shell::ModelCase::new)`；
  - `shell.rs`：壳（`impl App`：一帧一句 `studio.tick(frame)`）；
  - `stage.rs`：舞台声明（`stage.import(ModelKind::Gltf, asset, 2.0)` + 地台 + 三灯 + 相机）；
  - `07_assets/assets/portable_generator_1k.gltf/`：glTF 模型资产（`.gltf` 本体 + `.bin` + `textures/` 四张 JPG 贴图）。

实现全部封装在引擎 `geom23_studio`（`03_engine/00_studio`，只依赖 `01_geom23` SDK）：
  舞台声明 → `stage::Model` → `StageRuntime`（`renderer::Renderer`：光栅化档 × Vulkan 执行链 =
  CPU 软光栅）→ `WindowsHost` 真窗口 + 上屏；导入装配（`stage.import`）在引擎 `03_3d/00_stage/07_import.rs`：
  glTF 读盘（`geom23_io::gltf`）→ 归一化（包围盒中心到原点、最大边 2 m 烘进顶点）→ 贴图派生
  （JPG 解码后按槽位写 PNG 到 `geom23_cache/02_import_model/textures/`：基色 / 法线 / 金属 /
  粗糙 / 遮蔽（金属粗糙打包图按实测通道拆件）/ 镜面）→ 每件登记实体与材质 `PartNN`。

窗口与运行口径：
  - 标题「geom23 — 导入模型出图」、初始客户区 1280×720 逻辑点、可缩放；
  - 相机操控（引擎 `13_interaction3d`）：**Alt + 左键拖动平移 / Alt + 右键拖动旋转 / 滚轮推进拉远**
    （兼容旧口径：右键 / 中键拖动平移、Shift + 左键拖动平移、左键拖动空白旋转）/ `R` 复位机位；
    单击实体选中（包围盒 + 三轴把手）；`1/2/3` 切执行链、`Q/W/E` 切渲染器；`Esc` 或窗口 × 退出；
  - 导出面板：视口右上角「导出 USD 场景…」按钮 → 系统「另存为」（默认名 `import_model.usda`）→
    写出整份舞台 `.usda`（贴图随层拷到旁边 `<层名>.textures/`）；
  - 性能面板：`perf::D3`（执行链 + 渲染器小节：档位 / 迭代 / 累计采样 / 累计射线 / 覆盖像素 / 耗时 / 降噪）。

参数和返回：`cargo run -p geom23-example-import-model --offline --release`；
  `GEOM23_MODEL=<相对仓根的 .gltf>` 换模型（缺省 `07_assets/assets/portable_generator_1k.gltf/portable_generator_1k.gltf`）；
  `GEOM23_FRAMES=N` 画满 N 帧自动关窗（冒烟 / CI 用）；`GEOM23_SNAPSHOT=<路径>` 退出时把最后一帧（含面板）编码 PNG 落盘；
  `GEOM23_STEP_LOG=1` 逐帧向 stderr 打原始步骤耗时行；`GEOM23_PANEL_DUMP=N` 画到第 N 帧把面板行清单打到终端。
用在案例：05_example/09_performance_test/02_import_model。
*/

mod shell;

use geom23_example_import_model::stage;
use geom23_studio::renderer::{Chain as RendererChain, Choice as RendererChoice};
use geom23_studio::{perf, Studio, StudioError, UiLayer};

// 全仓案例 main 逐字同形（只有配置数据不同）：Studio::new → .size → .with_perf_panel → 案例配置 → .boot。
fn main() -> Result<(), StudioError> {
    Studio::new("geom23 — 导入模型出图")
        .size(1280, 720)
        .with_perf_panel(perf::D3, UiLayer::Panel)
        .with_export_panel("import_model.usda")
        .stage(stage::build_stage_default)
        .renderer(RendererChoice::Raster)
        .chain(RendererChain::Vulkan)
        .export("release/import_model.usda")
        .shot("release/import_model.png")
        .keys([
            "Esc 退出",
            "R 复位机位",
            "Alt+左键 平移 / Alt+右键 旋转 / 滚轮 推拉",
            "右上角「导出 USD 场景…」按钮：另存为导出整份舞台 .usda",
        ])
        .boot(shell::ModelCase::new)
}
