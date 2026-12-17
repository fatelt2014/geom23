# demo_usd — USD 规范小案例

一个立方体（六面贴 `example/assets/logotexture.png`）+ 一个小球（整个球面贴 `example/assets/horse.png`），
各绑一份 `UsdPreviewSurface`；灯 / 机位 / 天空 / 渲染器全部走段里的唯一入口，默认用 `01_renderer` 的
**内置视口渲染器**出图。右侧一扇「导入导出面板」：**四种格式 × 导入 / 导出 = 八颗按钮**
（USD / FBX / glTF 2.0 / OBJ），点任何一颗都弹**操作系统的文件夹选择框**。

## 怎么跑

```powershell
cargo run --offline -p geom23-demo-usd --bin geom23-demo-usd --target-dir D:\g23_target
# 或直接跑已打包的：release\geom23-demo-usd.exe
# 冒烟（不弹窗不等人）：
$env:GEOM23_FRAMES=2; .\release\geom23-demo-usd.exe
```

- `GEOM23_WINDOW=1280x800` 改初始视口；`GEOM23_USD_OUT=<路径>` 改导出的 `.usda` 落点
  （默认 `03_geom23_demo/usd/demo_usd.usda`；文档里贴图路径是 `example/assets/logotexture.png` 与
  `example/assets/horse.png`，相对文档所在层可解）。

## 导入导出：八颗按钮，只走系统的文件夹选择框

面板就是 `demo_ui::io` 那一套版式（2 列 × 4 行，左导入右导出），落地在 `io_panel.rs`，
「舞台 ↔ `RawMesh`」的转接只在 `formats.rs` 一份：

| 按钮 | 干什么 |
|---|---|
| **导入USD / 导出USD** | `.usda` 走 `geom23_usd_io`（导出含机位 / 镜头 / 分辨率；导入重建几何 / 材质 / 贴图，灯与机位仍归 `01_light` / `02_camera`） |
| **导入FBX / 导出FBX** | `.fbx` 走 `geom23_3d::loader`（二进制 FBX；导出前统一转 Z-up、补法线 / UV） |
| **导入glTF2.0 / 导出glTF2.0** | `.gltf`（+ 外部 `.bin` / 贴图）走 `geom23_3d::loader` |
| **导入OBJ / 导出OBJ** | `.obj` 走 `geom23_3d::loader`（材质写成 `.mtl` 同行落盘） |

- 导出：弹「选文件夹」框 → 写到该目录下的 `geom23-demo-usd.<扩展名>`。
- 导入：弹「选文件夹」框 → 读该目录里**最新**的那份该格式文件（同时间按名字）。
- 取消 = 什么都不动，状态行写「已取消（没有选文件夹）」；目录里没有该格式文件就说清「找哪些扩展名」。
- **已知取舍**：外部格式（FBX / glTF / OBJ）里的贴图**不**带进舞台（`AssetPath` 只收相对路径，
  不往用户目录拷图），状态行会附「导入时未带入 N 张贴图」；基色 / 金属度 / 粗糙度照抄。
- 键位：`R` 机位复位 · `T` 切显示模式（光照 / 纹理 / 线框）· `P` 打印相机参数 ·
  `S` 导出 `.usda`（弹框选目录）· `I` 导入（弹框选目录里最新的 `.usda`）· `Tab` 收起 / 展开面板 ·
  `1/2/3` 换执行链（CPU / Vulkan / GLES）。左键转、右键平移、滚轮缩放。
- `S` / `I` 与面板上的 USD 那两颗（`io.export.usd` / `io.import.usd`）调**同一个**落地函数
  （`io_panel::{export_via_picker, import_via_picker}`），文案只有一份。
- **面板标题条点一下 = 收起整扇面板**（`demo_ui` 的既有交互）：收起后只剩屏幕底部一颗标签，
  按钮就都点不到了 —— 按 `Tab` 或点底部那颗标签就能展开。

> 早先那套自绘文件浏览器（目录输入框 + 子目录 / 文件两个下拉 + 转到 / 上一级 / 刷新）连同它那扇
> 「USD 文档」面板已经整扇删掉（`ui.rs` / `browse.rs` 不再存在）：要的是系统的弹窗，不是自己画一个。

## 贴图为什么在导出后再导入还在

`.usda` 是**纯文本**格式，贴图那一行只记**路径**（`asset inputs:file = @example/assets/horse.png@`），
**不带像素**。所以导入时必须按资产路径**回磁盘把像素补回来**：

- 路径按**文档所在目录**解（§8.4.2）——`.usda` 落在 `03_geom23_demo/usd/`，贴图在同级的
  `example/assets/`，两条路径都能对上；
- 补不上（文件不在旁边）时放一张 1×1 白占位：贴图池的下标必须占住（`TextureId` 按下标索引），
  而白色至少不像「贴图丢了变黑块」，**也不让整次导入失败**。

漏掉这一步的后果很直观：立方体和小球会一起变成黑块 —— 贴图退化成 1×1 纯黑图，
材质也就跟着「丢了」（反照率全在那张图里）。回归测试
`import_restores_the_texture_pixels_from_the_asset_paths` 钉住这条。

## 看什么

- 启动时 stdout 打出舞台统计：`8 个 prim / 2 个 Mesh / 2 份材质 / 2 张贴图 / 1 台相机 / 732 三角形`；
- 方块六个面满铺 logo 贴图，球面铺 horse 贴图（球面 UV 两极收敛、立方体每面 0..1）；
- 左上角一块黑底读数卡：面数、灯数、三段耗时、当前驱动；右侧一扇「导入导出面板」（可拖 / 可拉 / 可最小化）；
- 导出的 `demo_usd.usda` 用文本编辑器或 Blender 打开都能看：`#usda 1.0`、两份 `UsdPreviewSurface` /
  `UsdUVTexture`、`primvars:st`、`def Camera`、`def RenderSettings "Render"`（`rel camera` + `int2 resolution`）。

## Blender 兼容性

导出的 `.usda` **能被 Blender 正确加载**——已用 Blender 4.2.1 LTS 实测：Blender 自己的 USD 导入器
把它读成 2 个网格 + 2 个 Principled BSDF 材质 + 2 张带真实像素的贴图（UV 已挂），并能渲染出图
（立方体上是 logo 贴图、小球是 horse 贴图）。

两个要点（写坏了 Blender 就直接拒绝加载或丢材质）：

- **出图设置落在 `/World/Render` 这个 `RenderSettings` prim 上**（`rel camera` + `int2 resolution`），
  不是层元数据——USD 层没有 `renderCamera` / `renderResolution` 字段，OpenUSD（Blender 的同源解析器）
  会**静默丢弃**它们。
- **贴图路径是相对路径** `example/assets/xxx.png`，按「层所在目录」解析。所以 `.usda` 必须落在
  `03_geom23_demo/usd/` 这一层（贴图在同级的 `example/assets/`），换目录导出贴图就会找不到。

回归测试：`03_geom23_demo/usd/tests/blender_load.rs`——静态口径（`geom23-dcc` 的 Blender 体检器）
+ 真 Blender 加载（设 `GEOM23_BLENDER` 指向 `blender.exe` 时启用，没装就自动跳过）。

```powershell
$env:GEOM23_BLENDER="C:\Program Files\Blender Foundation\Blender 4.2\blender.exe"
cargo test -p geom23-demo-usd --test blender_load
```

边界与验收见 `BOUNDARY.md`。
