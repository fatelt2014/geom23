# 00_scene 边界文档

> 定位：本段是**场景真值**的唯一持有者——回答「场景里有什么、各在哪、这帧的灯和天光是什么样」。
> 一句话判据：**本段不画一个像素，也不做一次几何运算。**
> 配套：`README.md`（目录速查）、`00_doc/00_必读/03_geom23 USD 规范.md`（场景树 §4 / 变换树 §5 / 可见性 §6 / 场景根 §13 / 光 §10）、`00_doc/00_必读/11_新增案例规范.md`（案例怎么接本段）。

## 一、管什么（In scope）

| 段目录 | 管的事 | 对外出口 |
|---|---|---|
| `00_model/` | 模型侧的全部真值：**一份 `geom23_usd::Stage` 是唯一真值**（`stage.rs` 的 `ModelStage`），网格 / 材质是它的派生缓存；`Material`（`geom23_usd::Surface`）与 `Generator`（形状 → 写进舞台）各管一段 | `ModelStage::{new, from_stage, push_mesh, push_material, models, draws, model, model_count, total_triangles, set_display_name, display_name, export_usda, import_usda}`、`Model::{path, name, world, position, scale, visible, purpose, mesh, material}`、`Generator::push`、`Material::{WHITE_ROUGH, WHITE_METAL, new, from_surface, surface, folded, render_surface}`（`surface()` 是 `geom23_usd::Surface`，`render_surface()` 是渲染器参数唯一转换点） |
| `01_light/` | 灯与天光的**唯一装配点**：太阳 / 点 / 聚 / 面 + 天空曲线 + 环境光 | `Lighting::{apply, fold, spec, apply_actions, frame, lamp_handles, hud}` |
| `02_camera/` | 机位与视窗操作：`Shot`（静态快照）+ `Rig`（左键旋转 / 右键平移 / 滚轮推拉 / 复位） | `Rig::{begin, drag_to, wheel, reset, camera, shot}` |
| `03_anim/` | 帧动画：`Frame{index, time, dt, rounds}` + 每帧求值 | `anim::frame::Frame`、`anim::eval` |
| `04_sky/` | 天空与背景的**模型**：把场景真值（`world.sky` 两色）包成一个梯度交给渲染器，提供采样入口 | `Sky::{of, gradient_of, gradient, tint, sample}`（颜色曲线仍由 `01_light::SkyLight` 写进 `world.sky`，本段只转手 `SkyGradient`） |
| `05_input/` | **全仓唯一的鼠标 / 键盘事件维护点** | `Input::{pump, just_pressed, is_held, just_released, moved_pt, wheel_lines, key_pressed, modifiers, …}` |
| `06_select/` | **全仓唯一的选中集**：存 `ObjId`、不认种类 | `Selection::{apply, active, ids, retain}`、`Anchor{origin, half, size, mode}` |
| `07_handle/` | 把手层**装配** + 默认手感：选中集 + 锚点表 → 一帧的 `Handler` | `handle::{build, gizmo, size_for}`、`Anchors` trait |
| `prompt.rs` | 生成式提示词（归场景，不进渲染器） | — |
| `image_import.rs` | 图片导入：PNG / JPEG / SVG / PPM → `Image` → quad 模型 | — |
| `snapshot.rs` | 一帧一份快照，同帧所有渲染器读到逐位相同的数据 | — |
| `example/demo_mini/` | 最小装配样例：白平面 + 白立方体 + 材质 + 一层天光 + 一颗太阳 → 相机 → 选中 → 把手 → `01_renderer` 内置视口 | `demo_mini::run`（自身边界见 `example/demo_mini/BOUNDARY.md`） |

## 二、不管什么（Out of scope）

以下任何一条出现在本段，按 `21` §一 的口径记 **P0**：

1. **不画像素**：光栅 / GPU 调度 / 抗锯齿 / 曝光 / 色调 / 后期链都不在这里（`01_renderer`、`02_post`）。本段只把 `Plan` 拼好交出去，而且只拼一次：本段 `MiniScene::plan(...)`（壳与测试都调它，`21` §五 条 4）。
2. **不开 / 不放 GPU 资源**：本段不 `use` 图形后端，不建纹理、不建缓冲、不读显存。
3. **不做几何运算**：布尔 / 细分 / 重拓扑 / UV 展开 / 法线重算归 `05_geo`（几何管线）；本段只**持有**别人算完的 `Mesh`。
4. **不做编辑运算**：点 / 线 / 面级选择、挤出、雕刻、变换求解归 `03_edit`。
   边界注意：**对象级**选中集在本段（`06_select`，它是场景数据，链外也要用）；**元素级**选择在 `03_edit`。两者不许互相长成对方。
5. **不做文件 IO**：OBJ / FBX / glTF 读写、贴图解码落盘归 `04_io`；本段只接收 `Mesh` / `TextureSet`。
6. **不定义把手几何**：盒棱线、锥头、环、圆盘只在 `02_geom23_toolkit/handler`；本段 `07_handle` 只做**装配**（摆在哪、多大、什么色、哪些轴），不写一条几何公式。
7. **不定义拾取数学**：屏幕射线与逐实例求交在 `02_geom23_toolkit/3D/src/picking.rs`；本段只把「有哪些实例 + 谁的模型阵」递过去（`demo_mini::pick_id`）。
8. **不画面板、不排版控件**：面板数据只交 `spec()` / 收 `actions`（`Lighting` 已经是这个形状）；`Section` / `Row` 的绘制归 `demo_ui`。
9. **不读面板、不读环境变量、不 `match` 渲染器名**：装配点规则（`12` §7.3 条 4）。本段给的是场景真值，不是某个渲染器的默认值。
10. **不持有窗口、事件循环、时钟**：`App` / `Frame` 归 `02_geom23_toolkit/engine` 与 `01_geom23_sdk/platform`；本段只被 `frame()` 调用。
11. **不定义相机以外的"导航"**：所有相机共用 `02_camera::Rig` 一份（`12` §7.11）；本段任何文件不许再出现自己的 `yaw / pitch / distance` 三件套。

## 三、依赖方向

```text
01_geom23_sdk/{core, platform, render, ui, gpu}
02_geom23_toolkit/{3D, engine, handler, 2D}
03_geom23_demo/{demo_ui, 01_renderer}
        ↑
    00_scene            ← 本段（叶子之上的装配层，不依赖任何"段"）
        ↑
02_post / 03_edit / 05_geo/cases / demo_perf / demo_win   （它们可以依赖本段，反之不行）
```

判据：本段 `Cargo.toml` 里出现 `geom23-demo-aa` / `geom23-demo-editmod` / `geom23-demo-geometry-plan` / `geom23-render-case` 中任何一个，即成环，记 P0。

## 四、已知越界（待收编，不是许可）

| 现状 | 为什么算越界 | 收编方向 |
|---|---|---|
| `01_light::Lighting::selected: usize` | 第二份选中集（灯自己的下标） | 改读 `06_select` 的 `Selection`，`selected_lamp` 走「主选 → 号的锚点」 |
| `03_edit::Scene::active: Option<usize>` | 第三份选中集 | 同上；`03_edit` 的元素级选择保留，只把对象级换掉 |
| `02_post/example/scene.rs` 自带 `OrbitController` | 第二份视窗导航（无平移） | 改用 `02_camera::Rig` |

已收编（留档，别再长回来）：`demo_mini::Material` → `00_model::Material`；`demo_mini` 的手柄尺寸 / `opening_sky` / `sky_tint` / 壳里自带的点击判据 → 各自归段（详见 `example/demo_mini/BOUNDARY.md` 第五节）；`04_sky/` 空目录 → 已补最小 `Sky` 天空模型（`Sky::of(&world, tint)`，曲线仍在 `01_light::SkyLight`，不搬第二份）。

## 五、自检（改动本段后逐条过）

1. `cargo test --offline -p geom23-demo-light` 全绿。
2. `match Event` / `match MouseEvent` 只在 `05_input/` 出现；壳里一个都没有（`21` 条 16）。
3. `box_edges` / `TransformHandles::build` 只在 `handler` 与 `07_handle/` 出现；`demo_mini` 里没有（`21` 条 13、17）。
4. 案例里没有 `selected: Option<...>` 字段，也没有「每类对象一个 selected 下标」（`21` 条 17）。
5. `Light::Sun(` / `scene.ambient =` / `scene.lights.push(` 只在 `01_light` 出现（`21` 条 1）。
6. 有把手的帧，`Kind` 显示 GPU 也不许走 GPU 直出：GPU 链没有「无深度 + unlit」的 overlay 批次，把手会被模型挡住（`12` §7.5 条 6）。
7. 导出路径装配 `Handler::for_export()` 或 `handles: None`——终图不许带把手（`21` 条 14）。
8. 模型侧不许出现第二份场景：`00_model` 之外没有任何 `Vec<Model>` / `Vec<Mesh>` 的「对象表」；要读场景一律 `ModelStage::{models, draws, model}`（一个真值只许一份）。
9. `00_model` 以外的文件不许拼 `.usda` 路径、不许调 `geom23_usd_io`：读写只经 `ModelStage::{export_usda, import_usda}`。
10. 名字只当 `displayName`：代码里不许用名字定位（`find_node` 只吃 `ScenePath`），改名不许换路径、不许换身份。
