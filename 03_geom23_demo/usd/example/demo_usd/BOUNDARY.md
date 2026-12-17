# demo_usd 边界文档

> 定位：`03_geom23_demo/usd/example/demo_usd` 是**样例**，不是段。它存在的唯一理由是
> **用一个能跑、能看、能导入导出的最小场景把 USD 规范讲清楚**：
> 一份 `Stage`（两个 `Mesh` + 两份贴图 `UsdPreviewSurface` + 一台 `Camera` + 一套 `RenderSettings`）
> → 求值成 `DrawItem` → 拼 `Plan` → `01_renderer` 内置视口出图 → 一块性能读数卡 → 「导入导出面板」→
> 导出成一份能读、能看、Blender 能开的 `.usda`，也能把同一份 `.usda` 读回来重建场景；
> 同一扇面板上另有三对格式（FBX / glTF 2.0 / OBJ）的导入导出——八颗按钮，编解码全在
> `geom23_3d::loader` 与 `geom23_usd_io`，本目录只做「舞台 ↔ `RawMesh`」的转接。
> 一句话判据：**场景真值只有一份 USD `Stage`；除它以外的每一样东西（网格、贴图、材质、灯、机位、天空）
> 都只能在它或它对应的段里，不许在本目录里另写第二份。**

## 〇、目录与外壳（对 `10_新增案例规范` 的唯一一处偏差）

| 文件 | 角色 | 只该出现 |
|---|---|---|
| `main.rs` | 入口 | 一行 `run()`，没有逻辑 |
| `mod.rs` | **本案例的场景** `DemoScene` | USD `Stage` 的搭建（`build_stage`）、`Stage` → 网格 / 贴图 / 材质派生（`render_mesh` / `render_texture` / `render_material`）、`items()` / `camera()` / `lights()` / `sky()` / `plan()`、相机位姿写回文档（`sync_document`）、`export_usda` / `import_usda`、导入时按资产路径回磁盘补贴图像素（`load_texture_for`）、`ImportReport`、测试 |
| `io_panel.rs` | **面板数据 + 落地**「导入导出面板」 | `BUTTONS`（八颗：四格式 × 导入 / 导出）、`spec(note) -> PanelSpec`（转手 `demo_ui::io`：标题 / 两列网格 / 「提示信息」组）、`apply(scene, acts, size, owner, pick) -> Option<String>`（点了哪颗 → 弹系统文件夹框 → 真读写盘）、`export` / `import`（给定路径的纯落地）、`export_via_picker` / `import_via_picker`（弹框 + 落地，面板按钮与 `S` / `I` 键共用）、7 个测试（八颗版式 / 四颗导出全写盘 / USD 往返 / 空目录说明扩展名 / 取消 / 外来键 / 键与按钮同一入口）。**不写坐标、不画像素、不写格式语法** |
| `formats.rs` | **舞台 ↔ `RawMesh` 的转接** | `ORDER` / `label` / `exts` / `filename` / `newest`（格式与落盘名）、`DemoScene::{export_model, import_model}`、`stage_to_raw_mesh` / `stage_from_raw`（求值 → 顶点表；一段一 `part`，材质同 ID 复用）、`raw_material` / `material_asset` 等纯函数，4 个测试。**格式语法一个字都不在这里**（走 `geom23_3d::loader` 与 `geom23_usd_io`） |
| `shell.rs` | **壳** `UsdCase` + `run()` | 窗口尺寸（**先 `resize` 再 `pump`**）、指针 → `Rig`、`Plan` 拼装（调用）、上屏、读数卡的 `Snapshot`、`Overlay` 会话与面板贴层（`ui()`）、启动时导出一次 `.usda` |
| `keys.rs` | **按键表** `apply(input, scene, view, switch, panel, owner, size) -> Option<String>` | 键 → 入口的映射（R 复位 / T 切显示模式 / P 打印相机参数 / S 导出（弹框选目录）/ I 导入（弹框选目录里最新的 `.usda`）/ Tab 收起 / 展开面板 / 1 2 3 换执行链）；S / I 与面板按钮调**同一个** `io_panel::export_via_picker` / `import_via_picker` |
| `BOUNDARY.md` | 本文件 | 管什么 / 不管什么归谁 / 验收 |
| `README.md` | 使用说明 | 怎么跑、看什么 |

贴图资产在 `example/assets/`（不在案例目录里）：`logotexture.png`（立方体）、`horse.png`（小球）。

**偏差说明**：规范要求"案例目录里不放 `lib.rs`、案例挂在所在段的 crate 上"。但
`03_geom23_demo/usd/` 本身不是 workspace member、也没有 `Cargo.toml`（它是"一个路径"，不是段）。
因此在其**上一级**新建了一个只做门面的包 `geom23-demo-usd`（`usd/Cargo.toml` + `usd/lib.rs`，
`lib.rs` 只做一件事：`#[path = "example/demo_usd/mod.rs"] pub mod demo_usd;`）。
案例目录 `example/demo_usd/` 内**没有** `lib.rs`，`main.rs` 仍是一行 `geom23_demo_usd::demo_usd::run();`。
`usd/lib.rs` 与 `usd/Cargo.toml` 不属于案例，属于"让案例能作为 `[[bin]]` 存在的壳"。

## 一、管什么（In scope）

1. **搭一份合规的 USD 文档**（本案例的全部真值）：
   - `StageMeta`：`upAxis = "Z"`、`metersPerUnit = 1`、`defaultPrim = /World`（默认值，不显式改）；
   - `/World`（Group）→ `/World/Looks/{Mat_Logo, Mat_Horse}`、`/World/Assets/{Cube, Sphere}`、`/World/Cameras/Cam`、`/World/Render`；
     节点表**拓扑序**（`parent < self`），便于 `Stage::validate` 与读回。
2. **新建一个立方体**：`geom23_3d::cube(0.5)`（24 顶点 / 每面 UV 0..1），转成 `MeshAsset` 挂 `/World/Assets/Cube`。
3. **新建一个小球**：`SphereDesc{segments: 24, rings: 16, radius: 0.42}`，转成 `MeshAsset` 挂 `/World/Assets/Sphere`。
4. **一个 Mesh 一份贴图材质**：
   - `/World/Looks/Mat_Logo` → 立方体：`UsdUVTexture` 的 `inputs:file = @example/assets/logotexture.png@`（1024×1024）；
   - `/World/Looks/Mat_Horse` → 小球：`UsdUVTexture` 的 `inputs:file = @example/assets/horse.png@`（1045×1583）；
   - 两份都是 `diffuse_color = Source::Tex { texture, channel: Rgb, space: Srgb }`、`metallic = 0.0`、`roughness = 0.55`；
     两个 prim 各写一条 `Binding::weaker`（`Cube → MaterialId(0)`、`Sphere → MaterialId(1)`）。
     资产路径都是**严格相对路径**、不含 `..`（`AssetPath::new` 构造即判，§25.5.7）。
5. **接入相机**（接入点②）：`00_scene/02_camera::Rig` 是唯一一份导航 / 限位 / 方向；本案例只给四元组参数
   （`pivot` / `dist = 3.4` / `yaw = −58°` / `pitch = 22°`）。每帧把 `rig.shot()` 折成 USD 的
   `xformOp:translate + xformOp:orient`（四元数 `[w,x,y,z]`）写回 `Camera` 的 `Xform`，把
   `rig.fov_y_deg()` 经 `Lens::focal_from_fov_y(DEFAULT_V_APERTURE, …)` 写进 `focalLength`，片基宽 `h_aperture`
   按视口纵横比配平（`renderResolution` 同步为视口尺寸）。
6. **接入天空**（接入点④）：`00_scene/04_sky::Sky` 是唯一一份天空模型；本案例只从 `world.sky` 派生
   `Sky::of(&world, SKY_TINT_NEUTRAL)`，`plan()` 里把 `sky.gradient()` 与 `sky.tint()` 交给 `Plan`。
7. **接入灯与天光**（接入点①）：`00_scene/01_light::Lighting` 是唯一装配点；本案例只调
   `Lighting::new` → `clear_lamps` → `set_sky_light(daylight(42°, 305°))` → `set_sky_on(true)`；
   `folded_lights()` 调 `Lighting::fold`，`Plan.skylight` 读 `Lighting::sky_on`。
8. **USD 材质 → 渲染器字段**（接入点③）：`render_material` 是唯一转换点——`Material::new(WHITE, metallic, roughness)`，
   `diffuse_color` / `render_surface()` 由 `00_scene/00_model::Material` 折；贴图材质由
   `stage.materials[draw.material].surface.diffuse_color` 的 `Source::Tex { texture, .. }` 取 `TextureId`，
   再从 `self.textures[texture.index()]` 取 `&TextureImage` 填 `Item.texture`（`evaluate_stage` 对带贴图的材质
   给 `surface = None`，这里补全）。
9. **拼一张 `Plan` 交出去**（接入点⑥、⑨）：`DemoScene::plan()` 是唯一拼装点；壳只调用。
   `handles: None`、`handles_on_top: true`、`cull` 按默认。
10. **呈现权交给内置视口**（接入点⑩）：默认 `BuiltinViewport::new(Kind::default_kind(), (1,1))`；
    `view.draw(frame, &plan)` 成功即上屏，失败才 `frame.present_bgra(target.pixels(), …)` 贴软目标，并只报一次回落原因。
11. **输入与按键**：事件只进 `05_input::Input`（接入点⑦，壳的 `pump` 里不出现 `match Event`）；
    指针 → `Rig`（左键转 / 右键平移 / 滚轮缩放 / 失焦 `end()`），压在 UI 上（读数卡 / 面板）时不落到相机
    （`ui_hit`：`Overlay::blocks` + `Panel::hit` + `Card::blocks`）；键位全在 `keys.rs`（壳里不出现 `Key::`）。
12. **交一份读数**（接入点⑪）：`Snapshot` 由壳填（模型数 = Mesh 节点数、总面数 = 各 `MeshAsset` 三角形之和、
    画出的面数、灯数 = `folded_lights().len()`、剔除数 0、三段耗时、驱动标签、是否软目标）；排版在 `demo_perf::Card`。
13. **「导入导出面板」（`demo_ui::io` 版式 + 覆盖层）**：**全案例只有一扇面板**（`Panel`，默认展开、
    自动贴视窗右侧，尺寸 370×402 pt 由 `demo_ui::io::PANEL_SIZE` 定）。面板摆**八颗**——
    四种格式 × 导入 / 导出（行序 USD → FBX → glTF 2.0 → OBJ，左导入右导出，`io_panel::BUTTONS`
    与 `formats::ORDER` 同序，有测试钉住），版式（两列网格 / 14.5·6 的间距 / 「提示信息」组）由
    `demo_ui::io::spec` 出，案例不自绘坐标。
    壳只 `Overlay::feed/run/present` + `draw_panels`，面板数据归 `io_panel::spec`，点击动作 `Action::Click`
    归 `io_panel::apply`；贴层在 3D 整帧与读数卡之后（先 `draw` → `perf.present` → `ui`），顺序反了面板会被整帧盖掉。
    **为什么是四格式而不是只有 USD**：用户 12-17 定「只要接入导入导出面板，都是 4 个格式的导入导出」。
    编解码仍然只有一份——obj / glTF / FBX 走 `geom23_3d::loader`，`.usda` 走 `geom23_usd_io`；
    本案例只加「舞台 ↔ `RawMesh`」这一层转接（`formats.rs`），不抄格式语法。
14. **导出 `.usda`**（面板「导出USD」/ `S` 键 / 启动时自动）：`io_panel::export_via_picker`（或给定路径的
    `io_panel::export`）→ `DemoScene::export_usda`：先 `sync_document`
    把机位 / 镜头 / 分辨率写进文档，再 `geom23_usd_io::file::save` 写盘。**落点由用户在系统文件夹框里选**
    （写到该目录下的 `geom23-demo-usd.usda`）；启动那一份写默认落点
    `03_geom23_demo/usd/demo_usd.usda`（与 crate 同层；`GEOM23_USD_OUT` 可覆盖）——文档与 `example/assets/`
    同在 crate 根这棵树下，资产路径 `example/assets/logotexture.png` / `example/assets/horse.png`
    既**是合法相对路径**（不含 `..`），又**相对文档真实可解**。
15. **导入 `.usda`**（面板「导入USD」/ `I` 键）：`io_panel::import_via_picker`（或给定路径的
    `io_panel::import`）→ `DemoScene::import_usda`：`geom23_usd_io::file::load`
    读回舞台 → 过 `Stage::validate` 与 `is_topo_ordered` → **按资产路径回磁盘补贴图像素**（见下条）→
    按**与建场景同一条派生路**重建网格 / 贴图 / 材质（`render_mesh` / `render_texture` / `render_material`）→
    **先建后换**（全部成立才换进 `self`）。
    失败（读不了 / 校验不过 / 非拓扑序 / 贴图或网格坏）返回 `Err` 与一句原因，**旧场景一个字段都不动**；
    成功返回 `ImportReport`（nodes / meshes / materials / textures / cameras / triangles），状态行写「已导入：…」。
    边界：只换「舞台说了算」的部分；灯与天光仍归 `01_light::Lighting`、机位导航仍归 `02_camera::Rig`
    （文档里的相机 / 灯 prim 原样留在 `stage`，再导出照写，但不改这两段状态）。
16. **贴图读盘失败时退化**：不 panic、不静默——哪张缺就只让那份材质退化为 `ConstColor([0.82, 0.84, 0.88])`，
    `note` 记原因，启动时打出来；舞台其余部分（另一张贴图 / 两个网格 / 相机）照建，文档仍可导出。
17. **导入必须把贴图像素带回来**（`.usda` 只记路径、不带像素，§8.4.2）：
    `usda::import` 造出来的 `TextureAsset.image` 是 **0×0 空图**，而 `ImageRef::is_valid()` 对空图返回
    `true`（`0 == 0×0×4`）—— 空图会被当成有效贴图收下，于是 `texture_from_rgba8(0, 0, …)` 产出一张
    **1×1 纯黑图**，立方体和小球一起变黑（材质也跟着「丢了」：反照率全在那张黑图里）。
    所以导入时必须按资产路径**回磁盘补像素**：`load_texture_for(doc_path, asset)` 先按
    **文档所在目录**解（§8.4.2：资产路径相对文档），再按 crate 根兜底（`GEOM23_USD_OUT` 指到别处时也接得上）。
    补不上的（文件不在旁边）放一张 1×1 **白**占位：下标必须占住（`TextureId` 按下标索引，错位就全乱），
    而白色至少不像「贴图丢了变黑块」；**不让整次导入失败**（一份文档里缺一张图，不该把整份文档都丢掉）。
18. **面板收起后有明路**：面板的**标题条单击 = 收起整扇面板**（`demo_ui` 的既有交互）。用户第一次点
    「导出USD」时若指针落在标题条上，面板当场收走，只剩屏幕底部一颗标签 —— 于是「导出 / 导入都点不动」。
    `Tab` 键给一条明路（`keys.rs` 调 `Panel::toggle_min`），启动提示写明「标题条点一下 = 收起，
    按 Tab 或点底部标签展开」。
19. **选目录只认系统的文件夹选择框**：`geom23_platform::dialogs::pick_folder(title, owner)`（Windows 走
    手写 COM `IFileOpenDialog` + `FOS_PICKFOLDERS`；非 Windows 恒 `None`）。它是**模态**的：只许在
    「点按钮 / 按下 `S`·`I`」的那一帧调一次，父窗口句柄从 `frame.native_handle()` 取（对话框要跟着
    本窗口最小化）。取消 → `None` → 状态行「已取消（没有选文件夹）」，场景与磁盘一个字节都不动。
    **同一目录里多份 `.usda`**：导入取**最新**的那份（按修改时间，同时间按名字），不问用户——系统弹窗
    选的是文件夹，一个目录里通常就一份导出的 `.usda`（`formats::newest`）。
    早先「目录框 + 子目录 / 文件下拉 + 转到 / 上一级 / 刷新 / 导入所选」那套**自绘浏览器已整扇删除**
    （`ui.rs` / `browse.rs` 不再存在），不再有第二份列目录实现。


## 二、不管什么（Out of scope）

| 不许在这里出现 | 归谁 |
|---|---|
| USD 文档的内存结构、校验规则、求值 | `01_geom23_sdk/usd`（`Stage` / `evaluate_stage` / `Stage::validate`）；本案例只填 |
| `.usda` 的字面格式（`#usda 1.0`、`xformOpOrder`、`rel material:binding` 怎么写） | `01_geom23_sdk/usd_io::file::{load, save}` |
| 资产路径是否合法（不许 `..` / 绝对路径） | `geom23_usd` 的 `AssetPath::new`（构造即判） |
| 立方体 / 球的顶点、法线、UV、三角形索引 | `geom23_3d::{cube, uv_sphere, SphereDesc}` |
| 网格 → `MeshAsset` 与 `MeshAsset` → 渲染网格的字段搬运规则 | 本案例的两个纯函数 `mesh_asset` / `render_mesh`（只做搬运，不做几何） |
| `TextureAsset` → 线性贴图（sRGB → 线性 / 数据态原样、行序） | `geom23_3d::loader::{texture_from_rgba8, texture_from_rgba8_linear}`；本案例只在 `render_texture` 一处按 `space` 分派 |
| PNG 解码、翻行 | `geom23_2d::image::decode`；翻行只发生在 `load_texture`（解码处） |
| 材质类型语义（金属度 / 粗糙度怎么进着色） | `00_scene/00_model::Material`、`01_renderer` |
| 机位导航、限位、方向符号、fov ↔ 焦距换算 | `00_scene/02_camera::Rig`；焦距换算 `geom23_usd::Lens::focal_from_fov_y` |
| 灯 / 天光 / 太阳角的构造 | `00_scene/01_light::{Lighting, daylight}` |
| 天空梯度公式（天顶 / 地平线插值） | `00_scene/04_sky`（包 `geom23_render::sky::SkyGradient`，不写第二份公式） |
| 事件结构、按住状态、滚轮行数 | `00_scene/05_input::Input` |
| 面板窗壳（位置 / 尺寸 / 拖动 / 折叠 / 滚动）、按钮外观、下拉框 / 输入框的画法、贴层像素、按键命中 | `03_geom23_demo/demo_ui`（`Overlay` / `Panel` / `draw_panels` / `Row::Select` / `Row::TextField`）；案例只交 `PanelSpec`、只收 `Vec<Action>` |
| 列目录、读文件、路径规范化 | `01_geom23_sdk/platform::fs`（`read` / `canonicalize`）与 `std::fs::read_dir`（**只在 `formats::newest` 一处**，找目录里最新的那份该格式文件）；案例不自己拼第二套路径规则 |
| 系统原生文件夹选择框 | `01_geom23_sdk/platform::dialogs::pick_folder`（Windows：手写 COM `IFileOpenDialog` + `FOS_PICKFOLDERS`；非 Windows 恒 `None`）；案例只在一处调（`io_panel`） |
| 画像素、GPU 资源、执行链回落、显示模式实现 | `01_renderer`（`BuiltinViewport`） |
| `Plan` / `Item` 的字段形状 | `01_renderer::viewport` |
| 读数卡的位置 / 宽 / 字号 / 行序 | `03_geom23_demo/demo_perf::Card` + `demo_ui::perf` |
| 窗口 / 事件循环 / 上屏 | `geom23_engine`（`App` + `runner::run`） |
| SDK 与 toolkit 的任何一行 | **只读**，不改 |

另有一条硬边界：**本目录是 `example` + `[[bin]]`，任何 crate 都不许依赖 `geom23-demo-usd`。** 被依赖即说明"样例"在冒充"库"。

## 三、两张表（场景真值）

**节点表**（拓扑序，`Stage.nodes`）：

| 号 | 路径 | 父 | 类型 | 说明 |
|---|---|---|---|---|
| 0 | `/World` | — | `Group` | 默认根 prim（`defaultPrim`） |
| 1 | `/World/Looks` | 0 | `Group` | 材质作用域（`Mat_Logo` / `Mat_Horse`） |
| 2 | `/World/Assets` | 0 | `Group` | 几何作用域 |
| 3 | `/World/Assets/Cube` | 2 | `Mesh(0)` | `trs([-0.62, 0, 0.5], [0,0,18°], 1)`，绑 `Mat_Logo`（贴图 0 = logotexture.png） |
| 4 | `/World/Assets/Sphere` | 2 | `Mesh(1)` | `trs([0.66, 0, 0.44], 0, 1)`，绑 `Mat_Horse`（贴图 1 = horse.png） |
| 5 | `/World/Cameras` | 0 | `Group` | 相机作用域 |
| 6 | `/World/Cameras/Cam` | 5 | `Camera(0)` | 每帧由 `Rig::shot()` 写回位姿与镜头 |
| 7 | `/World/Render` | 0 | `Group` | `renderCamera` / `renderResolution` 的落点 |

**姿势 / 参数**（都是案例自己的选择，不是可复用实现）：

| 项 | 值 | 出处 |
|---|---|---|
| 立方体 | `half = 0.5`，中心 `(-0.62, 0, 0.5)`，yaw `18°` | `CUBE_*` |
| 球 | `segments 24` / `rings 16` / `radius 0.42`，中心 `(0.66, 0, 0.44)` | `SPHERE_*` |
| 材质 | 两份：`metallic 0.0`、`roughness 0.55`、反照率 = 各自贴图 | `MATERIAL_*` + `push_material` |
| 贴图（立方体） | `example/assets/logotexture.png`，1024×1024，`ColorSpace::Srgb`，wrap `Repeat` | `CUBE_TEXTURE_ASSET` |
| 贴图（小球） | `example/assets/horse.png`，1045×1583，`ColorSpace::Srgb`，wrap `Repeat` | `SPHERE_TEXTURE_ASSET` |
| 导出 / 导入落点 | 启动那一份：`03_geom23_demo/usd/demo_usd.usda`（`GEOM23_USD_OUT` 可覆盖）；按钮 / 键：用户选的目录 | `EXPORT_NAME` + `io_panel::FILE_STEM` |
| 太阳 | `daylight(42°, 305°)`，附加灯 0 盏，天光开 | `SUN_*` |
| 机位 | pivot `(0,0,0.46)` / dist `3.4` / yaw `−58°` / pitch `22°`，限位 `1.2–12 m`、pitch ±85° | `DemoScene::new` |
| 初始视口 | `1280 × 800`（`GEOM23_WINDOW` 可覆盖） | `START_SIZE` |
| 面板 | 一扇「导入导出面板」，370×402 pt（`demo_ui::io::PANEL_SIZE`），默认展开、自动贴右 | `shell::UsdCase::new` + `io_panel::spec` |

## 四、验收（改动后逐条过）

1. `cargo test --offline -p geom23-demo-usd --target-dir D:\g23_target` 全绿（当前 25 条：23 lib + 2 blender_load）；
   `cargo test --offline -p geom23-demo-ui --target-dir D:\g23_target` 全绿（当前 66 条，含 `Row::Select` 两条 + 组合一条）；
   `cargo test --offline -p geom23-demo-light --target-dir D:\g23_target` 全绿（当前 131 条，含 `sky::tests` 2 条）。
2. `main.rs` 只有一行；案例目录里没有 `lib.rs`；`shell.rs` 里 `match Event` 为 0、`Key::` 为 0、`frame.rect(` / `frame.text(` 为 0；
   `Overlay::new` 在壳里恰好 1 次（读数卡的 `Overlay` 在 `demo_perf::Card` 里，不在案例里）。
3. 场景只有一份真值：`build_stage` 之外没有手写 `Mesh` / `Material` / `Camera` / `Light` 结构体当第二份源；
   `items()` 从 `stage.evaluate` 派生，不另列对象表；导入也走同一批派生函数（`render_mesh` / `render_texture` / `render_material`）。
4. 资产路径 `CUBE_TEXTURE_ASSET` / `SPHERE_TEXTURE_ASSET` 不含 `..`、不以 `/` 开头（`AssetPath::new` 构造即判；测试
   `each_mesh_prim_has_its_own_textured_preview_surface` 钉住 `is_valid_relative()`）。
5. 一个 Mesh 一份材质：`Cube → MaterialId(0) → TextureId(0)`、`Sphere → MaterialId(1) → TextureId(1)`，各一条 `weaker` 绑定；
   `draws.len() == 2`、`draw.surface.is_none()`、两条 `Item` 各带自己那张贴图（1024×1024 与 1045×1583）
   （`each_mesh_prim_has_its_own_textured_preview_surface` / `evaluation_derives_two_textured_items`）。
6. 相机局部 −Z 为视线、+Y 朝上；`lens.fov_y_rad()` 等于 `Rig::fov_y_deg()`；片基比等于视口纵横比；
   `stage.render.camera == Some(CameraId(0))`（`camera_prim_uses_usd_axes_and_the_rig_fov`）。
7. 导出的 `.usda` 含两条 `asset inputs:file`（logotexture / horse）与 `Mat_Logo` / `Mat_Horse`，
   能被 `geom23_usd_io::file::load` 读回、网格 / 材质 / 贴图数均为 2（`usda_export_roundtrips_through_the_usd_io_reader`）。
8. 导入真的以文件为准：改了文件里的 `metallic` 再导入，舞台值跟着文件走（`import_rebuilds_the_scene_from_the_file`）；
   坏文件 / 不存在只报错、不动旧场景（`a_broken_import_leaves_the_scene_untouched`）。
9. 面板的按钮与 `S` / `I` 键走同一对落地函数：`io.export.usd` / `S` → `io_panel::export_via_picker`；
   `io.import.usd` / `I` → `io_panel::import_via_picker`；点导出真写盘、点导入真读回
   （`io_panel::tests::every_export_button_writes_its_file`、
   `io_panel::tests::usd_round_trips_through_the_buttons`），别的键安静跳过
   （`io_panel::tests::foreign_keys_never_open_the_picker`）。
9.1. **面板是八颗按钮（四格式 × 导入 / 导出），版式来自 `demo_ui::io`**：两列网格、标题「导入导出面板」、
   带「提示信息」组，行序与 `formats::ORDER` 同序、每行左导入右导出
   （`io_panel::tests::the_panel_is_eight_buttons_in_the_shared_grid_layout`）；取消不动场景
   （`io_panel::tests::cancelling_changes_nothing`）；目录里没有该格式文件要说清「找哪些扩展名」
   （`io_panel::tests::importing_an_empty_folder_says_which_extensions_it_looked_for`）。
9.2. **自绘浏览器已不存在**：`ui.rs` / `browse.rs` 不在目录里，`mod.rs` 不再 `mod browse; pub mod ui;`，
   全案例列目录只有 `formats::newest` 一处；`04_io` 那套八颗只作为「业务清单长什么样」的参照，不被复制过来。
9.3. **四格式往返**：`formats::tests` 钉住「两段两材质 → `RawMesh` → 回舞台」
   （`the_stage_becomes_two_parts_with_two_materials`）与三种外部格式（`.fbx` / `.gltf` / `.obj`）的写读往返
   （`every_format_writes_and_reads_back`）、认不出的扩展名要说清楚（`an_unknown_extension_says_so`）、
   目录里挑文件只认该格式的扩展名（`newest_picks_the_matching_extension`）。
   外部格式带来的贴图**不带进来**，只在状态行附「导入时未带入 N 张贴图」。
10. **导入往返后贴图像素仍在**：两张贴图的尺寸与导入前**逐字相同**（1024×1024 与 1045×1583），
    舞台里的 `TextureAsset.image` 也非空（`import_restores_the_texture_pixels_from_the_asset_paths`）。
    这条钉的是「`.usda` 只记路径」这条根因：漏了回磁盘补像素，两张图就退化成 1×1 黑图。
11. **面板收起有明路**：`Tab` 能收起也能展开（`keys::tests::tab_toggles_the_panel_so_a_minimized_one_can_be_brought_back`）；
    启动提示写明 `Tab` 与「标题条点一下 = 收起」。
12. 接入点编号与规范一致：①灯 ②机位 ③材质 ④天空 ⑥`Plan` ⑦输入 ⑨拼装 ⑩呈现 ⑪读数卡；**⑤拾取 / ⑧把手刻意不接**
    （本案例没有可点对象、没有把手，已在 `mod.rs` 文件头声明），改动时不许悄悄留半截。
13. `Plan` 只在 `DemoScene::plan()` 里拼一次；壳与测试都调它。
14. 贴层顺序：`draw`（3D 整帧 / GPU 直出）→ `perf.present`（读数卡）→ `ui`（面板）→ `frame_ms`；
    压在面板 / 读数卡上的指针不转相机、不滚轮。
15. `GEOM23_FRAMES=3` 冒烟干净退出（exit 0、stderr 为空），stdout 报「2 份材质 · 2 张贴图」并导出
    `03_geom23_demo/usd/demo_usd.usda`；`release\geom23-demo-usd.exe` 与实际代码同版。
16. **Blender 能加载**：`03_geom23_demo/usd/tests/blender_load.rs` 两条——
    ① 静态口径（`geom23-dcc` 的 Blender 体检器：无逗号分隔的关系元数据、无 `inputs:geom23:*`、
    `useSpecularWorkflow` 是 int、`outputs:surface` 与贴图 output 都已声明、出图设置落在
    `def RenderSettings "Render"` 上而非层元数据）；
    ② 真 Blender 加载（设 `GEOM23_BLENDER` 指向 `blender.exe` 时启用）：Blender 读成 2 网格 +
    2 Principled BSDF + 2 张有像素的贴图，UV 齐全。已用 Blender 4.2.1 LTS 实测通过。
