# 01_animation — 程序化 USD：贴图立方体 + 绕 Y 自转

V3 迁移版（等价 V2 `03_product/example/01_animation`）。一个 1 m 立方体每面切 65×65 格（50,700 三角），
贴 `07_assets/logotexture.png`（经 `defs/logo.sdr` 的 `base_color_map`），暖白平行主光 + 冷蓝穹顶灯，
双机位（`Cam` 28° 活动 / `Close` 50° 备用），绕 +Y 轴 288 帧（24 fps，12 s）自转循环，真窗口出图。
像素全部来自「舞台声明 → 引擎 `geom23_studio` 渲染器」这条单向路，案例侧声明式、不碰像素缓冲。

## 文件

| 文件 | 内容 |
|---|---|
| `src/main.rs` | 一句话启动：`Studio::new → .size → .with_perf_panel → .stage(stage::build_stage) → .renderer(..) → .export(..) → .shot(..) → .keys([..]) → .boot(shell::CubeCase::new)` |
| `src/shell.rs` | 壳：`impl App`，一帧一句 `studio.tick(frame)` |
| `src/stage.rs` | 舞台声明：立方体 + 细分 + 材质 `geom23Logo` + 主光 / 穹顶灯 + 双相机 + 旋转关键帧 + 时间范围 |
| `defs/logo.sdr` | 着色器定义：白基色 + `base_color_map` 贴图路径 |
| `07_assets/logotexture.png` | 贴图素材（PNG） |
| `Cargo.toml` | 包 `geom23-example-animation`，bin 同名；依赖只列 `geom23_studio` / SDK |

## 跑法

```powershell
cargo run -p geom23-example-animation --offline --release
```

| 环境变量 | 作用 |
|---|---|
| `GEOM23_FRAMES` | 跑满 N 帧自动关窗（冒烟 / CI 用） |
| `GEOM23_SNAPSHOT` | 退出时把最后一帧（含面板）编码 PNG 写到该路径 |
| `GEOM23_STEP_LOG=1` | 逐帧向 stderr 打原始步骤耗时行（交 `03_engine/00_studio/04_tools/05_step_log --file/--stdin` 聚合） |
| `GEOM23_PANEL_DUMP=N` | 画到第 N 帧把面板行清单打到终端 |
| `GEOM23_HOLD_TIME=1` | 冻结动画在起始帧（收敛出图用） |
| `GEOM23_RENDERER` / `GEOM23_CHAIN` | 起手渲染器 `viewport\|raster\|raytrace` / 执行链 `cpu\|vulkan\|gles`（运行期 `Q/W/E`、`1/2/3` 也可切） |

## 交互（引擎 `13_interaction3d`）

活动摄像机：**Alt + 左键拖动平移、Alt + 右键拖动旋转、滚轮推进拉远**（指针在面板内滚面板）；
兼容旧口径：左键拖动空白旋转、右键（或中键）拖动平移、Shift + 左键拖动平移；
单击实体选中（蓝色包围盒 + 三轴把手 X 红 / Y 绿 / Z 蓝，`G` 移动 / `T` 旋转 / `S` 缩放 / `Tab` 循环）；
压住轴把手拖动改变换（X/Z 旋转与缩放折进网格顶点并同步法线）；压住黄色灯光图标拖动 = 拖平行光光源点；
`C` 切换多相机 rig（`Cam` ⇄ `Close`）；`R` 复位机位；`Esc` / 关窗退出。

## USD 与已知缺口

- 开窗时引擎把舞台导出为 `release/draw_cube.usda`（贴图 `UsdUVTexture` 连接 / `DomeLight` /
  `xformOp:rotateXYZ` 含 `timeSamples` 旋转关键帧 / `startTimeCode`·`endTimeCode`）；累计样本达标（16 spp）
  后落 `release/draw_cube.png`。案例代码不直接碰 USD 类型。
- 三台渲染器（内置视口 / 光栅化 / 路径追踪）× 三条执行链（CPU / Vulkan / GLES）全部接入；V3 暂无
  Vulkan / GLES GPU 后端，两条 GPU 链按 CPU 基线等价兜底，面板「链上后端」如实标注。