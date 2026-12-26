# 06_shader — 五个球 · 五张材质 · 三条快速档 + 两份着色器

V3 迁移版（等价 V2 `03_product/example/06_shader`）。程序生成器吐五个一样的球，五张材质正好走完「表面」这一格
的全部写法：`Preview::pbr` / `Preview::lambert` / `Preview::emissive` 三条快速档 + 加载一份着色器产物 +
加载一份定义 id。引擎 `geom23_studio` 三维视口出图，真窗口运行；舞台静态无动画。

## 文件

| 文件 | 内容 |
|---|---|
| `src/main.rs` | 一句话启动：`Studio::new → .size → .with_perf_panel → .stage(stage::build_stage) → .export(..) → .shot(..) → .keys([..]) → .boot(shell::GlowCase::new)` |
| `src/shell.rs` | 壳：`impl App`，一帧一句 `studio.tick(frame)` |
| `src/stage.rs` | 舞台声明：五球五材质 + 主光 / 补光 + 相机（V3 契约 Y 上） |
| `src/shader.rs` | 着色器名字声明（`geom23Glow` / `geom23Custom` + 产物路径）；定义在 `defs/` 的 `.sdr` 文件 |
| `defs/glow.sdr`、`defs/custom.sdr` | 着色器定义：输入表 + 默认值（本案加载的两份）；`glow.sdr` 声明 10 张贴图（基础色 / 自发光 / 法线 / 金属粗糙度打包 / 遮蔽 / 清漆打包 / 不透明度打包 / 镜面色 / 折射率 / 置换）+ 常量 `ior = 1.45` 兜底 |
| `07_assets/glow_*.png` | ④ Glow 球的程序生成贴图资产（256×256）：`glow_base / glow_emissive / glow_normal / glow_metal_rough / glow_occlusion / glow_clearcoat / glow_opacity / glow_specular / glow_ior / glow_displacement`，实图覆盖 UsdPreviewSurface 全部 13 个贴图槽（`ior` 8 位 PNG 用 R = (ior−1)/3 编码、读盘解码回 1..4；置换贴图 RGB 解码 `(c−1)·2`，z 起伏 ±0.02 m） |
| `shader/*.frag`、`shader/glow.vert` | 着色器审阅产物（GLSL ES 3.00，由着色语言链路产出；CPU 档不吃 GLSL） |
| `性能*.md`、`每一步耗时统计_2026-12-26.md` | 本案例的性能实测与三执行链 × 三渲染器接入记录 |
| `Cargo.toml` | 包 `geom23-example-shader`，bin 同名 |

## 跑法

```powershell
cargo run -p geom23-example-shader --offline --release
```

| 环境变量 | 作用 |
|---|---|
| `GEOM23_FRAMES` | 跑满 N 帧自动关窗（冒烟 / CI 用） |
| `GEOM23_SNAPSHOT` | 退出时把最后一帧（含面板）编码 PNG 写到该路径 |
| `GEOM23_STEP_LOG=1` | 逐帧向 stderr 打原始步骤耗时行 |
| `GEOM23_PANEL_DUMP=N` | 画到第 N 帧把面板行清单打到终端 |
| `GEOM23_RENDERER` / `GEOM23_CHAIN` | 起手档 `viewport\|raster\|raytrace` / `cpu\|vulkan\|gles`（运行期 `Q/W/E`、`1/2/3` 切换） |
| `GEOM23_SHADER_DIR` | 指定 `defs/*.sdr` 查找目录（缺省按当前目录 / 仓库根候选） |

## 交互（引擎 `13_interaction3d`）

活动摄像机：**Alt + 左键拖动平移、Alt + 右键拖动旋转、滚轮推进拉远**（面板内滚面板）；
兼容旧口径：左键拖动空白旋转、右键（或中键）拖动平移、Shift + 左键拖动平移；
单击实体选中（包围盒 + 三轴把手，`G` / `T` / `S` / `Tab`）；压住黄色灯光图标拖动 = 拖灯光光源点
（UsdLux 六种灯把手：平行光 / 球光 / 矩形面光 / 圆盘面光 / 柱面光 / 穹顶环境标；本案 `Key` 平行光、`Fill` 球光）；
`R` 复位机位；`Esc` / 关窗退出。相机在动时按快画质（缩小预览画幅 + 单样本）跟手，停下后回全画幅渐进累积到目标轮数。

## USD 与已知缺口

- 开窗时引擎把舞台导出为 `release/glow_cube.usda`；累计样本达标（16 spp）后落 `release/glow_cube.png`。
- 三台渲染器 × 三条执行链全部接入：内置视口 / 光栅化的 Vulkan / GLES 链走 `geom23_gpu` 原生离屏场景管线
  （SPIR-V / ES 3.0，失败自动回落 CPU 并如实标注）；光追的 Vulkan / GLES compute 执行体未接，按 CPU 渐进累积兜底。
- 光晕只做屏幕空间扩散（自发光光晕），不是 HDR 阈值 + 多级降采样的真 bloom 链。