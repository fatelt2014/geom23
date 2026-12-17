# demo_mini 边界文档

> 定位：`00_scene/example/demo_mini` 是**样例**，不是段。它存在的唯一理由是证明这条链路通：
> 两个模型 + 材质 → 相机 → 点选 → 把手 → `01_renderer` 内置视口出图 → 一块性能读数卡。
> 一句话判据：**这里只留"这一帧画什么、谁在动"，任何可被第二个案例复用的东西都不许留在这里。**
> 配套：`../../BOUNDARY.md`（整段边界）、`00_doc/00_必读/11_新增案例规范.md`（从本目录抄出来的新增案例流程）、
> `00_doc/00_必读/03_geom23 USD 规范.md`（每样东西怎么接）。
> 本目录也是「新案例该长什么样」的**唯一在册样本**（`demo_min` / `demo_all` 已删除）。

## 一、七个源文件各管什么

| 文件 | 角色 | 只该出现 |
|---|---|---|
| `mod.rs` | **本案例的场景** `MiniScene` | 两个网格、两份材质参数、一台机位参数、一层天空 + 一颗太阳、对象表（号 / 网格 / 模型阵 / 材质 / 朝向来源 / 能力集）、锚点表、按号查询（`model_of` / `mesh_of` / `center_of` / `pick_id`）。**没有一个写入口，也没有一个名字**；机位字段私有，只经 `rig()` / `rig_mut()` 与 `camera()` / `shot()` 出去 |
| `edit.rs` | **案例内部的写入口** | 拖平移 / 拖旋转 / 换朝向来源（`drag` / `turn` / `set_aim`）+ 数值校验。**不是** `03_edit` 的公共出口：`03_edit` 管元素级编辑与撤销栈，两者互不调用 |
| `names.rs` | **名字便利层** `Names` | `Obj` ↔ 号的对照表（由 `new()` 在发号那一刻建好，表里存**号**不存行号）、`model_of` / `mesh_of` / `center_of` / `pick_object` 的按名字转发 |
| `shell.rs` | **壳** `MiniCase` + `run()` | 窗口尺寸（**先 `resize` 再 `pump`**）、`Plan` 拼装（调用）、输入 → 动作的顺序（先把手、再视角、点击才改选中）、上屏、读数卡的 `Snapshot` |
| `keys.rs` | **按键表** `apply(input, scene, view)` | 键 → 入口的映射（R 复位 / V H T Z 翻方向 / P 打印相机参数 / 1 2 3 换执行链 / 4 6 换渲染器），改完报一句读数 |
| `raytrace.rs` | **D 档光追通路**（键 `6`，默认档） | 摊 `pass::Input` 交给货架 `RaytraceV2`（完整路径追踪），再叠 3D 把手层。**不积分、不建 BVH、不做后期** |
| `main.rs` | 入口 | 一行 `run()`，没有逻辑 |

## 二、管什么（In scope）

1. **选一个最小场景**：`PLANE_HALF = 1.0` / `CUBE_HALF = 0.5` 的白平面 + 白立方体，一个全粗糙、一个光滑金属——「材质属性真的接上了」要在这里看得出来。
2. **选一套默认环境**：一层天空 + 一颗太阳（45° / 305°），附加灯 0 盏。案例有资格选环境，但没有资格造环境（见第三节）。
3. **选一台机位**：3.5 m、yaw −50° / pitch 26°，绕立方体中下部。机位归 `02_camera::Rig`，这里只给参数。
4. **答「我这个场景有哪些对象」**：两个号（`ObjId`）、各自的网格 / 模型阵 / 材质 / 朝向来源（`Aim`）/ 能出哪几把（`HandleSet`）。这是 `Anchors` 的实现，也是拾取要的实例表。
5. **示范交互顺序**：左键按下先问把手（命中则抓轴、视角不许转），不中才转；抬手且位移 < 3 pt 才算点击，点击才改选中。**顺序**在这里，**判据**在别人那里（见第三节）。
6. **示范按键的两种职责**：方向偏好（`Rig` 的 `NavPrefs`）与执行链档位（`BuiltinViewport::set_kind`）。键位表在 `keys.rs`，壳不认识具体键。
7. **拼一张 `Plan` 交出去**：`plan(...)` 是唯一拼装点（`items` / `lights` / `ambient` / `sky` / `sky_tint` / `skylight` / `handles` / `handles_on_top` 各字段从场景真值取），壳里不乘系数、不筛灯、不手搓字段。
8. **交一份读数**：`Snapshot` 十四个字段由壳填（模型数 / 总面数 / 画出的面数 / 灯数 / 被剔除数 / 三段耗时 / 帧耗时 / 驱动 / 是否 GPU 直出 / 是否离屏读回），排版与位置全在 `demo_perf::Card`。

对象表（本案例的全部对象，加一盏灯或一台相机就是加一行 `parts` + 在 `Names::of` 里多一对）：

| 号 | 网格 | 模型阵 | 材质 | 朝向来源 | 能力集 | 锚点（原点 / 半边 / 大小 = `07_handle::size_for`） |
|---|---|---|---|---|---|
| `plane_id` | `plane(1.0, 0.0)` | 单位阵 | 白、metallic 0、roughness 0.9 | `Aim::Free` | `MOVE \\| ROTATE` | 平面中心 / (1,1,0) / 0.9（夹到上限） |
| `cube_id` | `cube(0.5)` | 抬到 `z = 0.5` | 白、metallic 1、roughness 0.35 | `Aim::Free` | `MOVE \\| ROTATE` | 体心 `(0,0,0.5)` / (0.5,0.5,0.5) / 0.85（参考档） |

**两项扩展项都是对象自己的属性**，不是 `anchor()` 里选的：
- `handles` 说「能出哪几把」（可多选）：本案例两件都能拖能转；没实现 `drag_scale` 就不声明 `SCALE`。
- `aim` 说「朝向从哪儿来」：本案例两件都是 `Aim::Free`（矩阵旋转即真值）；灯 / 相机接进来写 `Aim::LookAt { target }`。
`anchor()` 一字不改（测试 `handle_caps_come_from_the_object_table_not_from_anchor` 钉住）。

「这一刻画哪一把」是壳的 `tool`（现在固定 `Mode::Move`）：工具 ∩ 能力在 `07_handle::tool_of` 取交，
工具不可用就退到能力集第一把——**不许画一把拖不动的环**（测试 `the_tool_falls_back_to_what_the_object_can_do`）。

## 三、不管什么（Out of scope）

| 不许在这里出现 | 归谁 |
|---|---|
| 材质类型 / 金属粗糙度的语义 | `00_scene/00_model`（`Material`） |
| 把手多大、箭头多长（`CUBE_HALF * 1.7` 这类手感） | `00_scene/07_handle`（默认尺寸策略） |
| 这个对象能出哪几把、朝向从哪儿来 | 对象表那一行（`Part::handles` / `Part::aim`）；`anchor()` 只转发 |
| 这一刻画哪一把（工具切换、W/E/R 键位） | 壳的 `tool: Mode`；`07_handle::tool_of` 取交 |
| 屏幕像素 → 世界位移的换算 | 壳的 `drag_selected`（透视 `2·d·tan(fov/2)/h`）；几何与写回在 `edit::drag` / `edit::turn` |
| 渲染器字段的形状包装（如把 `SkyGradient` 摊成 `Plan.sky_tint` 的 `([f32;3],[f32;3])`） | 壳直接从 `sky()` 取 `zenith/horizon`；形状属 `01_renderer` 的 `Plan` |
| 默认白天的构造（`from_sun_angles + drive_sun`） | `00_scene/01_light`（一处出厂默认） |
| 选中集与「单选 / Shift 切换 / 点空白清空」的规则 | `00_scene/06_select`（`Selection::apply`） |
| 把手的盒棱线、锥头、颜色 | `02_geom23_toolkit/handler`；装配在 `00_scene/07_handle` |
| 选中描边（外扩壳）的几何与原色 | `02_geom23_toolkit/handler/outline.rs`（宽度 `theme::OUTLINE_WIDTH_PX`）；装配在 `mod.rs::outline_of`（要网格 + 模型矩阵，只有场景真值有） |
| 屏幕射线与逐实例求交 | `02_geom23_toolkit/3D/src/picking.rs` |
| 事件结构、按住状态、点击/拖拽判据（`CLICK_SLOP_PT`） | `00_scene/05_input`（`Input::clicked_pt` / `is_dragging`） |
| 方向符号（上下 / 水平 / 平移 / 缩放往哪边） | `02_camera/nav`（`NavPrefs` + `Sense`）；`keys.rs` 只调 `flipped()` / `toggle_*()` |
| 「这台机器能不能上 GLES」 | `01_renderer`（`Kind::usable()`）；`keys.rs` 只调 `set_kind` |
| 画像素、GPU 资源、AA、曝光 | `01_renderer` / `02_post` |
| 读数卡的位置 / 宽 / 字号 / 底色 / 行序 | `03_geom23_demo/demo_perf`（`Card` + `INSET/WIDTH/GAP`）与 `demo_ui::perf`（`Perf` 排版） |
| 面板、控件（本案例只带一块卡，不带面板） | `demo_ui`（`Panel` / `PanelSpec`） |
| **UI 覆盖层的像素**（读数卡、面板、将来的 egui / ArkUI） | 宿主：3D 出图**之后**贴；**绝不参与渲染管线**（`viewport/layer.rs`，`12` §7.12）。本案例不往 `soft_mut()` 画 UI |
| OBJ / glTF / 贴图读写 | `04_io` |
| 第二张模型表（`items()` 一份、拾取实例表又一份） | 场景内应只有一份 `parts`，五个出口都从它派生 |

另有一条硬边界：**本目录是 `example` + `[[bin]]`，任何 crate 都不许依赖它。** 被依赖即说明「样例」正在冒充「库」。

## 四、验收（改动后逐条过）

1. `cargo test --offline -p geom23-demo-light --lib --target-dir D:\g23_target` 全绿（当前 149 条）。
2. `shell.rs` 里 `match Event` 为 0；点击判据不是壳自己算的（用 `input.clicked_pt()`）。
3. `mod.rs` 里 `box_edges` / `TransformHandles` 为 0；`anchor()` 里没有 `Mode::`（能力来自 `part.handles`）。
4. `mod.rs` 里没有 `selected` 字段——选中只在 `Selection`。
5. `items()` 与拾取用的是**同一张对象表**（`parts`，加第三个对象只改 `parts` 一行 + `Names::of` 一对）。
6. 有把手的帧不许 GPU 直出（`handles_on_top = true` 时整帧走 CPU，`12` §7.5 条 6）。
7. 导出路径装配 `Handler::for_export()`，终图不带把手（`21` 条 14）。
8. `Plan` 只在 `MiniScene::plan()` 里拼一次；壳与测试都调它，不各自手搓。
9. `shell.rs` 里不出现 `Key::`（键全在 `keys.rs`）；`keys.rs` 里不出现方向符号与 `usable()` 判断。
10. `GEOM23_FRAMES=2` 冒烟干净退出；`release\geom23-demo-mini.exe` 与实际代码同版。
11. 天空 pass **默认开**（GPU 档铺一层地平→天顶渐变），只有 `GEOM23_SKY=0` 才关；关掉时整帧退回一色清屏（色 = 地平色，不是黑）。
12. 剔除按材质：缺省剔背面（`SurfaceParams::double_sided = false` ⇒ `Cull::Back` / `CullMode::Back` / `GL_CULL_FACE+GL_BACK+GL_CCW`），双面件由材质单独关剔除并翻法线。`Plan.cull` 只当整帧排障覆盖，不许拿它给单件改口径（`03` §29.2）。
13. 灯表**整表**进 GPU：容量 `LIGHT_CAP = 8`（`render::light::GPU_LIGHT_CAP`），B 走 528 B UBO、C 走 `u_lights[32]` uniform 数组，两档逐盏累加；`Dome` 折进环境项不进直接光表。超 8 盏由面板读数「· 灯表少 N 盏（上限 8）」照实报出，不许静默少灯（`03` §29.3）。
14. **四条出图路径都出得来**（`03` §29 的 A/B/C/D）：键 `1/2/3` 选执行链、键 `4` / `6` 选渲染器（内置视口 / 光线追踪，键位与切换归渲染器货架 `geom23_pipeline::shortcut::Switch`）；`GEOM23_MIN_KIND=cpu|vulkan|gles` × `GEOM23_MIN_RENDERER=viewport|raytrace` 组合 `cargo run` 干净退出（当前：A `exit=0`、B `exit=0`、C `exit=0`、D `exit=0`）。读数卡抬头必须跟着换（「内置视口-光照模式」/「光线追踪渲染器」，由 `Switch::profile()` 给），切换后仍写旧名字就是读数说谎。货架第三台（光栅化渲染器）**不接**：§29 只冻结四条路径，它不在其中，接进来就是第五条不同口径的纹路（§29.4 白名单没有它）。
15. **抓图验收必须同帧态**：三档比对时设 `GEOM23_MIN_FREEZE=1`（第二帧起不读指针 / 按键）。不设的话窗口被抢到前台时，光标落在窗口里的一次误触就能把相机转偏——本轮实测同一档两次抓图 `maxdiff=234`，那种比对是假的。当前同帧态实测（1800×1200，场景区 x500..1780 / y120..1150）：A↔B 与 A↔C `maxdiff=108`（集中在两个球的内部着色，几何轮廓与地台完全重合）· B↔C `maxdiff=1`、`>1 的点 = 0`。

## 五、本轮收编结果（原「当前差距」已清零）

| 原差距 | 落地 |
|---|---|
| `Material` 定义在 `mod.rs` | 已搬 `00_model::Material`（含 `WHITE_ROUGH` / `WHITE_METAL` / `surface()`；真值是 `geom23_usd::Surface`，渲染器参数走 `render_surface()`） |
| `handle_size_of` 写在 `mod.rs` | 已搬 `07_handle::size_for(half)`（`REFERENCE_SIZE` + 上下夹） |
| `sky_tint()` 包装渲染器字段 | 已删；`plan()` 里从 `sky()` 取 `zenith/horizon` |
| `opening_sky()` + 两个太阳角 | 已改 `01_light::daylight(elev, azim)`；`02_post`、`demo_perf` 两处同样写法一并切过去 |
| `items()` 与 `pick_object()` 各列一遍对象 | 已合成 `parts: Vec<Part>`，`items` / 拾取 / 锚点 / 面数全从它派生 |
| 测试里两次手搓 `Plan` | 已合成 `MiniScene::plan(...)`，壳与两条渲染测试共用 |
| 壳里的 `press_pt` / `dragged` / `CLICK_SLOP_PT` | 已删，改用 `05_input::Input::clicked_pt()` + `is_dragging()` |
| `Part` 带 `obj: Obj`（数据表知道自己叫什么） | 已拆：`parts` 只认号，名字 ↔ 号挂 `names::Names`（表里存号）；测试 `names_and_ids_stay_aligned` |
| `anchor()` 里写死 `Mode::Move` | 已改读对象表；后续升级为 `Part::handles` 能力集 + `Part::aim` 朝向来源 |
| `pump()` 里塞 9 个按键 | 已拆出 `keys.rs`（80 行），`pump` 只剩指针 + 一句调用 |
| 本案例不带读数 | 已接 `demo_perf::Card`（接入点⑪）：黑底 240pt、距视口左上 4pt、12pt 白字，只印性能参数 |
| `MiniScene` 同时持有 `world` 与 `lighting` 快照，三个天空 getter 各读一处 | 已删快照字段：`sky()` / `ambient()` 读 `world`、`sky_on()` 读 `Lighting`（各读其所有者），新增 `sky_and_ambient_read_the_scene_not_a_snapshot` |

仍留在这里的「看起来该搬走」的东西，都是**案例自己的选择**（不是可复用实现）：
网格尺寸、机位四元组、天空角、两个材质预设选档、`Obj` 名字枚举、两行的朝向来源与能力集。
