# 02_import_model — 导入 glTF 模型出图

V3 迁移版（等价 V2 `03_product/example/02_import_modle`；目录名按 V3 规范修正拼写 `modle → model`）。
把 `07_assets/assets/portable_generator_1k.gltf/portable_generator_1k.gltf` 读成 USD 舞台真值
（glTF 2.0：节点层级 / 多 primitive / PBR 材质 / 四路 JPG 贴图；归一化最大边 2 m），补一块石膏地台、
三盏灯（暖白平行主光 `Key` + 冷灰蓝穹顶 `Dome` + 矩形柔光板 `Softbox`）与一台透视相机 `Cam`，
真窗口跑三维光栅化视口（缺省档 `Raster × Vulkan` 执行链，V3 暂无原生 GPU 后端按 CPU 基线等价兜底），
带性能面板（D3）与右上角「导出 USD 场景…」按钮面板（系统另存为），轨道相机可操控。

## 文件

| 文件 | 内容 |
|---|---|
| `src/main.rs` | 一句话启动：`Studio::new → .size(1280,720) → .with_perf_panel(D3) → .with_export_panel("import_model.usda") → .stage(stage::build_stage_default) → .renderer(Raster) → .chain(Vulkan) → .export("release/import_model.usda") → .shot("release/import_model.png") → .keys([..]) → .boot(shell::ModelCase::new)` |
| `src/shell.rs` | 壳：`impl App`，一帧一句 `studio.tick(frame)` |
| `src/stage.rs` | 舞台声明：`stage.import(ModelKind::Gltf, asset, 2.0)` + 石膏地台 `Geom::plane(8.0, 32)` 抬到 `bottom_y` + 三灯 + 相机 `Cam`（水平视场角 41° = V2 的 28 mm 镜头） |
| `src/lib.rs` | 库目标：只暴露 `stage::build_stage_default` / `stage::build_stage` |
| `07_assets/assets/portable_generator_1k.gltf/` | glTF 模型资产：`portable_generator_1k.gltf` 本体 + `portable_generator.bin` + `textures/` 四张 1K JPG（基色 / 法线 / 金属粗糙遮蔽打包 / 镜面） |
| `功能说明.md` | 需求原文（V3 路径） |
| `Cargo.toml` | 包 `geom23-example-import-model`，lib `geom23_example_import_model`，bin 同名；依赖只列 `geom23_studio` |

导入装配与贴图派生在引擎（案例侧只写声明）：
- 读盘：`geom23_io::gltf`（`l5_geom23_io/src/04_gltf/`，JSON 解析 + glTF 2.0：`.gltf` 外链 `.bin` / data URI、`.glb`、节点 TRS / 矩阵层级、多 primitive、PBR 材质与贴图；贴图按字节头分派 JPEG / PNG 解码，统一 RGBA8 sRGB）；
- 装配：`geom23_studio::stage::Stage::import`（`03_engine/00_studio/src/03_3d/00_stage/07_import.rs`）——
  全部件包围盒中心收到原点、最大边折成 2 m（烘进顶点），每件登记实体 `PartNN` + 材质 `PartNN`（`UsdPreviewSurface` 数值）；
  贴图解码像素按槽位写 PNG 到 `geom23_cache/02_import_model/textures/`（相对仓库根，运行时自动重建）：
  `partNN_diff.png`（基色 sRGB）、`partNN_normal.png`（法线 raw）、`partNN_metal.png` / `partNN_rough.png` /
  `partNN_ao.png`（glTF 的金属粗糙遮蔽打包图 R/G/B 三路实测都有起伏 → 逐路拆成灰度图）、`partNN_specular.png`（镜面色）；
  只测到一路有起伏时按引擎口径重排成 `partNN_metal_rough.png`（r = 金属、g = 粗糙）。

## 跑法

```powershell
cargo run -p geom23-example-import-model --offline --release
```

| 环境变量 | 作用 |
|---|---|
| `GEOM23_MODEL` | 换模型：`<相对仓库根的 .gltf>`（缺省 `05_example/09_performance_test/02_import_model/07_assets/assets/portable_generator_1k.gltf/portable_generator_1k.gltf`；必须指到目录里那个 `.gltf`，不能指目录） |
| `GEOM23_FRAMES` | 跑满 N 帧自动关窗（冒烟 / CI 用） |
| `GEOM23_SNAPSHOT` | 退出时把最后一帧（含面板）编码 PNG 写到该路径 |
| `GEOM23_STEP_LOG=1` | 逐帧向 stderr 打原始步骤耗时行 |
| `GEOM23_PANEL_DUMP=N` | 画到第 N 帧把面板行清单打到终端 |
| `GEOM23_RENDERER` / `GEOM23_CHAIN` | 起手渲染器 `viewport\|raster\|raytrace` / 执行链 `cpu\|vulkan\|gles`（运行期 `Q/W/E`、`1/2/3` 切换） |

## 场景

```text
/Scene                       Xform（Y 上、米）
├── Part00..Part04           Mesh：导入件按材质/primitive 切出来的每一件（glTF 4 个 mesh → 5 件，Cube.023 两个材质两件）
├── Floor                    Mesh：石膏地台 Geom::plane(8.0, 32)（16 m 见方、每格 0.5 m），xformOp:translate y = 导入件最低点
├── Key                      DistantLight：暖白 (1.0, 0.96, 0.9)、强度 2.4、角直径 0.53°
├── Dome                     DomeLight：冷灰蓝 (0.62, 0.68, 0.8)、强度 1.5
├── Softbox                  RectLight：1.4 m × 1.0 m 暖白、强度 8.0，从主光对面打向原点
├── Cam                      Camera：透视，水平视场角 41°（= V2 28 mm 镜头 / 20.955 mm 片基），裁剪 0.1..1000
└── Looks/Part00..Part04     Material + UsdPreviewSurface（基色 / 法线 / 金属 / 粗糙 / 遮蔽 / 镜面色 贴图）
    Looks/Plaster            Preview::pbr：基色 0.72/0.71/0.68 线性、金属 0、粗糙 0.92
```

坐标口径（V3 契约 **+Y 上、右手、米**）：glTF 本身 Y-up，导入**不做轴交换**（V2 曾转 Z-up）；UV 在导入边界翻一次
`v → 1 − v`（glTF 左上原点 → USD `primvars:st` 左下原点，全导入只此一处）；灯 / 相机 / 地台由 V2 的 Z-up 按
`(x, y, z)_V2 → (x, z, −y)_V3` 换轴。灯的强度按 V3 能量刻度（`LIGHT_GAIN = 0.3`）从 V2 数值换算
（V2 的 `1.0 / 0.9 / 5.6` 照搬会整体欠曝）。

## 交互（引擎 `13_interaction3d`）

活动摄像机：**Alt + 左键拖动平移、Alt + 右键拖动旋转、滚轮推进拉远**（指针在面板内滚面板）；
兼容旧口径：左键拖动空白旋转、右键（或中键）拖动平移、Shift + 左键拖动平移；
单击实体选中（包围盒 + 三轴把手，`G` / `T` / `S` / `Tab` 循环）；`R` 复位机位；`1/2/3` 切执行链、`Q/W/E` 切渲染器；
`Esc` / 关窗退出。

## 导出 USD

- 开窗时引擎把舞台导出为 `release/import_model.usda`（`.shot(..)` 在首帧达标后落 `release/import_model.png`）；
- 视口右上角「导出 USD 场景…」按钮（`.with_export_panel("import_model.usda")`，Popup 层）：
  点中唤起系统「另存为」（`geom23_platform::dialogs::save_file_detailed`，Windows `IFileSaveDialog` /
  `04_common/12_dialogs.rs`，默认过滤 `*.usda`），选好落点后 `stage::write_usda` 写整份舞台；
- **贴图随层落地**：`write_usda` 把舞台引用的贴图拷到层旁边 `<层名>.textures/`（按文件名去重），
  层里 `inputs:file` 改写为 `@./<层名>.textures/<文件名>@`——整份 `.usda` 连同 `.textures/` 目录一起搬走，
  别的软件（Blender / usdview）打开后贴图还在（`release/import_model.usda` + `release/import_model.textures/`）。

## 已知缺口（V3 当前）

- 三台渲染器 × 三条执行链全部接入，但 V3 暂无 Vulkan / GLES GPU 后端：两条 GPU 链按 CPU 基线等价兜底，
  面板「链上后端」如实标注；
- glTF 的 `KHR_materials_transmission`（玻璃透射）与 `alphaMode = BLEND` 未导入：玻璃那件按不透明出
  （`UsdPreviewSurface` 无透射输入，与 V2 同口径）；`KHR_materials_clearcoat` / `emissive` 的导入通路已写，
  本案资产未用到；清漆法线贴图（`UsdPreviewSurface` 无对应输入）不进材质；
- 导出对话框只有 `.usda` 一种过滤（V3 SDK 未迁 `.usdz` 打包写出）；导出的 `.usda` 文本里的贴图引用是相对本层的
  路径（`./<层名>.textures/…`），搬走时要连同 `.textures/` 目录一起搬。
