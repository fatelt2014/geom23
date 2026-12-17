# shadow 案例 · 收编状态复核（第二轮）

- 复核对象：`03_geom23_demo/demo_win/examples/shadow/`（`main.rs` 49 947 B / 1262 行，2026-12-12 14:51:28；`README.md` 12 424 B，14:55:42）
- 复核口径：只读，未改目录内任何文件，未跑 `cargo fmt`，未删产物；库侧现成件以 `01`/`02` 仓当前源码为准。
- 对照基线：`.check/shadow_归属清单.md`（行号已过期，仅作归属结论对照）。
- 总结论：**仍站在「已收编」状态**。14:51 那次 +398 行（864 → 1262）几乎全是参数表 / 滑条行 / 面板读数，没有回长出算法、几何、状态机或数据层；只发现 **2 处薄重复**（命中谓词、轨道反推比例），均不涉及画面。`maps_spec` 状态行属案例面板文案，不进库。

---

## 1. 行数与结构现状

- 现行数：**1262 行**（`[System.IO.File]::ReadAllLines` 计数；`Measure-Object -Line` 因空行口径报 1169，以 1262 为准）。
- 规模变化：收编后 864 行 → 现 1262 行，**+398 行**；README §7 第 169 行已自述「加滑条面板后 1262 行」，与实测一致。
- 依赖自查：`use` 仅见 `geom23_core / geom23_render / geom23_platform / geom23_3d / geom23_engine` 与 `common`，**未直接 `use geom23_ui`**，分层方向合规。

### 顶层项归属判定

| 行号 | 项 | 类别 | 归属判定 | 说明 |
|---|---|---|---|---|
| 55 | `mod common` | 模块挂接 | 案例该有 | 共用件挂接，非实现 |
| 66–72 | `BG/PANEL_BG/…FOCUS` | 常量 | 案例该有 | 引用 `common::theme` 的配色别名 |
| 74 | `KNOB` | 常量 | 案例该有 | 手柄色，轨道皮在库里 |
| 76–78 | `GRID/AXIS_X/AXIS_Z` | 常量 | 案例该有 | 网格配色 |
| 81 | `GROUND` | 常量 | 案例该有 | 地面基色（产品材质口味） |
| 83 | `SHADOW_ALBEDO` | 常量 | 案例该有 | 阴影最深处基色，非最终像素色 |
| 85–86 | `PLANAR_COLOR/PENUMBRA_OUTER` | 常量 | 案例该有 | 几何族两端色，库只出 `tone` |
| 89 | `BALLS` | 常量 | 案例该有 | 两球配色 |
| 92–93 | `SEGMENTS/RINGS` | 常量 | 案例该有 | 球细分档位（样本数口径） |
| 96–102 | `PLANE_Y/GROUND_Y/GROUND_HALF/GROUND_CELLS` | 常量 | 案例该有 | 场景布局 / 切块数 |
| 105 | `MAX_LAYERS` | 常量 | 案例该有 | 滑条上限 |
| 108 | `PIVOT` | 常量 | 案例该有 | 场景枢轴（布局） |
| 111–112 | `GRID_STYLE` | 常量 | 案例该有 | 网格规格 |
| 115–116 | `ORBIT_LIMITS` | 常量 | 案例该有 | 相机边界 |
| 119–127 | `PANEL_* / TRACK_GAP` | 常量 | 案例该有 | 面板 pt 版式 |
| 133–172 | `struct Params` | 结构体 | 案例该有 | 产品可调参数集合；字段是规格不是算法 |
| 174–198 | `impl Default for Params` | impl | 案例该有 | 默认值口径 |
| 200–220 | `impl Params`（`layers_usize` 等 5 个换算） | impl | 案例该有 | 滑条值 → 库入参的取整/钳制，参数口径 |
| 224–244 | `enum Knob` | 枚举 | 案例该有 | 滑条身份清单（产品项） |
| 246–415 | `impl Knob`（`ALL/label/range/get/set/text/active/frac`） | impl | 案例该有 | 文案、范围、禁用规则、读数格式，全是产品口径；178 行为本次膨胀主体 |
| 424–432 | `enum Scheme` | 枚举 | 案例该有 | 方案名 / 顺序是产品口径，库只认 `Coverage`/`MapSpec`/层数 |
| 434–513 | `impl Scheme`（`ALL/name/coverage/specs/cascade_split/layers/next/from_env`） | impl | 案例该有 | 方案 ↔ 库口径的映射、env 别名；无算法 |
| 518–522 | `struct Caster` | 结构体 | 案例该有 | 投射体的案例侧持有（网格 + 模型 + 基色） |
| 525–530 | `fn shadow_casters` | 函数 | 案例该有 | 把 `Caster` 借成库认的 `ShadowCaster`，纯适配 |
| 535–542 | `enum Row` | 枚举 | 案例该有 | 面板行种类（开关/滑条/读数），版式 |
| 547–587 | `struct ShadowDemo` | 结构体 | 案例该有 | 案例状态机字段（生命周期归案例装配） |
| 589–652 | `impl ShadowDemo::new` | impl | 案例该有 | 装配、env 解析、首帧重建 |
| 655–657 | `fn sun_dir` | 函数 | 案例该有 | 转调 `Light::direction_from`（common → `3d::light::sun`） |
| 660–664 | `fn active_layers` | 函数 | 案例该有 | 方案层数与缓冲上限取小，口径裁决 |
| 667–711 | `fn rebuild_shadow` | 函数 | 案例该有 | 调库 `PlanarShadow/ShadowMaps/DecalSet` 的生命周期编排；建/清缓冲决策在案例装配层 |
| 714–720 | `fn shadow_triangles` | 函数 | 案例该有 | 面板读数选源（贴片 vs 几何层） |
| 723–740 | `fn map_note` | 函数 | 案例该有 | 规格读数的文案拼装（详见 §4） |
| 743–756 | `fn hit_knob` | 函数 | 案例该有（含 1 处薄重复，见 §2.5） | 事件命中编排；反推比例一段与库 `SliderTrack::frac_at` 口径重叠 |
| 759–836 | `fn apply_events` | 函数 | 案例该有 | 键位 / 鼠标事件折进状态 |
| 839–843 | `fn hit_row` | 函数 | **薄重复**（见 §2.5） | 仅转调 `Metrics::row_rect` 后自己再写一遍边界谓词，库已有 `ParamPanel::hit_row` |
| 846–863 | `fn rows` | 函数 | 案例该有 | 面板行清单与读数 |
| 866–941 | `fn draw_panel` | 函数 | 案例该有 | 经 `common::panel` / `common::slider_track` 排版绘制 |
| 944–959 | `impl App::start` | impl | 案例该有 | 视口装配、清屏色、环境光、`Cull::None` 声明 |
| 961–1130 | `impl App::frame` | impl | 案例该有 | 帧编排：事件 → 自转 → 重建 → 出图 → 呈现 → 面板 → 状态行/采样 |
| 1139–1147 | `struct Grips` | 结构体 | 案例该有 | 自由函数借用分组（绕借用冲突的工程结构） |
| 1150–1213 | `fn draw_grips` | 函数 | 案例该有 | 地面/网格/贴片/几何层的落笔顺序与取色；着色全交给 `draw_mesh_lit` |
| 1218–1220 | `fn model_matrix` | 函数 | 案例该有 | 球的等比缩放+平移，场景布局便利件 |
| 1223–1233 | `fn scheme_code` | 函数 | 案例该有 | 状态签名编码（诊断用） |
| 1236–1238 | `fn panel_metrics` | 函数 | 案例该有 | 用 `common::panel::Metrics`（= `ParamPanel` 别名）组装面板几何 |
| 1240–1262 | `fn main` | 函数 | 案例该有 | env 解析、`EngineConfig`、runner 启动 |

> 未发现属于「算法 / 几何 / 状态机 / 数据层」却落在案例里的顶层项。

---

## 2. 「第二份」核对

判据：库里已有公开件，案例仍写本地实现 → 记「有」；并给本地件名、行号、现成件全路径、口径差异。

| # | 核对点 | 结论 | 案例行号 | 现成件 | 口径差异 / 是否改画面 |
|---|---|---|---|---|---|
| 2.1 | 世界→屏幕投影 | **无第二份** | —（案例不做投影；未 `use soft::project`） | `geom23_render::soft::project(mvp,p,width,height) -> Option<ScreenVertex>`（`01/render/src/soft/mod.rs:681`，已 pub） | 案例把顶点交给库 `ShadowMaps/PlanarShadow` 与渲染管线，本地无 NDC/透视除零代码；grep 无 `/w`、`ndc`、`project(`。无需在案例补调 `project`。 |
| 2.2 | 光照公式手算 | **无第二份** | 992–993、1152–1159、1176–1183、1204–1211 | `DirLight::diffuse_irradiance(normal,visibility)` / `irradiance(normal,visibility,ambient)`（`01/render/src/soft/mod.rs:261/282`） | 案例只构造 `DirLight`（经 `common::scene::light::Light::sun/to_dir_light`）并把灯表交给 `draw_mesh_lit`；grep 无 `.dot`、`irradiance`、漫反射手算。库内着色式未被抄一遍。 |
| 2.3 | 射线 × 球求交 | **无第二份** | — | `geom23_core::math::Ray::intersects_sphere`（`01/core/src/math/ray.rs:107`） | grep 无 `Ray`、`intersects_sphere`、`intersect`。案例场景里也没有射线拾取需求。 |
| 2.4 | 平面投影 / 正交基 | **无第二份** | — | `3d::render::shadow`（`LightView` 等）；`core::math::{Plane, Ray}`；`3d::geom::primitive::plane` | 地面用 `primitive::plane`（627–631）；方向基由 `3d::light::sun::from_elevation_azimuth` 出（`common/scene/light.rs:44`）；grep 无 `cross`、`normalize`、`Plane`、手写基。未回长出被否决合并的 `basis`。 |
| 2.5 | 参数面板行版式与命中 | **薄重复 1 处**（命中谓词）；行几何本身已走库 | 行几何：750、841、919、1236–1238；谓词：**839–843** | `geom23_engine::layout::ParamPanel::{row_rect, track_rect, hit_row, panel_rect, row_y, height}`（`02/engine/src/layout.rs:543/551/562/568`）；`common::panel::Metrics` 即其别名（`common/panel.rs:27`） | 案例 `hit_row` 自己取 `row_rect` 再写 `x>=rx && x<=rx+rw && y>=ry && y<=ry+rh`，与 `ParamPanel::hit_row(index,x,y)`（layout.rs:562–565）逐字同口径。**改成调 `m.hit_row(index,x_pt,y_pt)` 不改变命中结果，不改画面**；属冗余不是分叉。 |
| 2.6 | 滑条轨道三段矩形 | **绘制无第二份**；命中反推比例有薄重复 1 处 | 绘制：920–928（经 `common::slider_track::draw_track`）；反推：**751** | `geom23_engine::widget::slider::SliderTrack::{bar_rect, fill_rect, knob_rect, frac_at}`（`01/ui/src/widget/slider.rs:150/155/164/178`，engine `widget.rs:30` 转发）；`common/slider_track.rs:36–55` 内部已调它 | 绘制三段矩形全在 `draw_track` 内走 `SliderTrack`。`hit_knob` 在 751 手写 `((x-tx)/tw.max(1.0)).clamp(0,1)`；`frac_at`（slider.rs:178）另带非有限 / 零宽守卫。本案例轨道宽恒为 `PANEL_W-2*PANEL_PAD=302pt`，零宽不触发，**两口径在当前画面下等价**；改调 `frac_at` 需在命中处按同一皮参数构造 `SliderTrack`，对齐守卫，不改变正常拖拽手感。 |

> 其余面板几何：`panel_metrics` 用别名 `Metrics::new(...)`，未本地重算行高/缩进；`track_rect` 经 `common::panel::track_rect`（panel.rs:113–114）转发到 `ParamPanel::track_rect`，无第二份。

---

## 3. 收编后库 API 使用点

### 3.1 `3d::render::shadow` 各件调用点

| 库件 | 案例使用行号 | 用法 | 备注 |
|---|---|---|---|
| `Coverage` | 39（导入）、394、458–463 | `Scheme::coverage()` 映射 `Hard/Pcf/Variance` | 齐全 |
| `ShadowCaster` | 39、525、528 | `shadow_casters` 适配 | 齐全 |
| `MapSpec` | 39、468–475 | `Scheme::specs` 构 1~2 张图规格 | 齐全 |
| `ShadowMaps` | 39、562、634、675?（见下）、690、698–704、708、1061、1116 | 构造 / `rebuild` / `clear` / `len` | 齐全 |
| `DecalSet` | 39、566、636、694、705、709、1143、1165 | 构造 / `rebuild(&maps,…)` / `clear` / `len` / `levels` | 齐全 |
| `PlanarShadow` | 39、558、619、675、681–682、1141、1188 | 构造 / `rebuild` / `layers` / `len` / `triangle_count` | 齐全 |
| `LightView` | 未导入、未直接引用 | 案例经 `ShadowMaps/DecalSet` 间接使用 | **正确**：`LightView` 是库内部件，案例不该直连 |
| `ShadowMap` | 未导入、未直接引用 | 同上，经 `ShadowMaps` 管 | **正确** |
| `Decal` | 未导入；1165 经 `decals.levels()` 拿 `&[Decal]` | 只读访问 | **正确** |
| `PlanarLayer` | 未导入；1188 经 `planar.layers()` 拿层，访问 `is_valid/tone/lift/positions/normals/indices` | 只读访问 | **正确** |

> 675 行是 `PlanarShadow::new`（重开几何族缓冲），不是 `ShadowMaps`。

### 3.2 其余收编件

| 库件 | 案例使用行号 | 备注 |
|---|---|---|
| `3d::geom::primitive::plane(half,cells,y)` | 101（注释）、627–631 | 地面铺设走库图元，**未自己写顶点网格**；无「自己又铺一遍地面」 |
| `core::math::wrap_deg` | 41（导入）、371、978、1062 | 三处角度折回，齐全 |

### 3.3 该用而没用的项

- 未发现案例自写地面顶点 / 投影 / 求交 / 基。
- 两个薄重复（§2.5、§2.6）属于「可转调库件但仍本地算了一段」，不是缺一个整条链路。

---

## 4. 新增 `maps_spec` 状态行判定

- 来源：`main.rs:1081` 在 `state:` 行（1074–1085）里打印 `self.map_note()`；占位名 `maps_spec`。
- 计算内容：`map_note()`（723–740）按方案拼读数：
  - `Off` → `-`；`Planar/Penumbra` → `顶点投影`；
  - `Map/Pcf/Vsm` → `{res}² ±{half}m`（730）；
  - `Pssm` → `{near_res}²±{near_half} {far_res}²±{far_half}`（732–738）。
  - 数值取自 `Params`（`map_res_u32/map_half/near_*/far_*`），与构 `MapSpec` 用的是同一份参数。
- **判定：留案例，属面板/控制台文案，不进库。**
  1. 数字本身（分辨率、覆盖半长）是案例产品口径的滑条规格；库 `MapSpec` 只存 `(half,res)`，不认识「²」「±m」「近/远叠写」这套显示格式。
  2. 文案分支（`-` / `顶点投影` / 单图 / 级联）随 `Scheme` 产品命名走，换个应用的方案划分不会复用这段字符串。
  3. 它没有重算任何深度 / 覆盖 / 投影，只是把已构进 `specs` 的参数换个格式读出来，**不是数据层读数**。
- 备注：字符串里 `maps_spec` 这个键名与 `MapSpec` 类型同名，易误读为「库出的规格对象」；实际是文案行。是否把控制台键名改成 `map_note` 以免歧义，列入待裁决 §8.3。

---

## 5. README 与代码一致性

### 5.1 仍对得上的部分

- 七种方案表（§0 行 13–19）与 `Scheme` 七变体一致；`S` / 方案行轮换、`Space` 自转、`R` 复位、拖拽/滚轮、`< BACK`（§1 行 35–41）与 `apply_events` 760–833 一致。
- 19 根滑条（§1 行 43）= `Knob::ALL` 19 项（247–267）；范围 / 默认值抽查：仰角 5..85/45、方位 0..360/305、强度 0..10/7.5、环境 0..0.6/0.16、视半径 0..15/9、层数 1..8/8、抬升 0..0.004/0.0006、档数 2..48/24、贴片抬升 0..0.01/0.0015、单图覆盖 ±2..12/±8、单图分辨率 64..512/256、偏移 0..0.08/0.01、近图 ±1..8/±4.5、近分辨率 64..512/320、远图 ±4..16/±12、远分辨率 32..256/128、切换 0..12/4、深度半宽 ±2..16/±8、自转 0..2/0.2 —— 与 `Params::default`（177–195）及 `Knob::range`（295–313）逐项一致。
- env 四件都在代码里：`GEOM23_SCHEME`（592）、`GEOM23_SPIN`（596）、`GEOM23_FRAMES`（1241）、`GEOM23_SHOT`（1086）。
- §5 三条 SDK 缺口（无逐像素回调、无近平面裁剪、无 alpha 混合）与代码注释 34–36、101、110 口径一致，仍成立。

### 5.2 过期 / 对不上处

| README 位置 | 现状 | 代码对照 | 性质 |
|---|---|---|---|
| 行 81 `GEOM23_SPIN`：「`0` 关自转、`1` 开（**默认开**）」 | 默认是**关** | 596–599 `.unwrap_or(false)` | 过期：默认值写反 |
| 行 93 状态行示例：`state: scheme 阴影贴图 maps 1 shadow_tris 2084 sun(azim 305 elev 45) tris 9054 pixels 3245909 culled 0` | 现格式多一段 `maps_spec`，共 9 个占位 | 1075 格式串：`scheme/maps/shadow_tris/sun(azim elev)/maps_spec/tris/pixels/culled`；`map_note()` 在 1081 | 过期：示例缺 `maps_spec {…}` 一段 |
| 行 37 交互表：「`Space` … **两球绕枢轴公转**开关」 | 自转改的是**太阳方位角**，不是球公转 | 977–979 只推进 `params.azim`；球模型矩阵不在帧内转 | 文案漂移：对象写错 |
| 行 116 `rebuild_decals()`、`DECAL_LEVELS = 24`、`DECAL_LIFT` | 库方法名是 `DecalSet::rebuild`（shadow.rs:672）；档数/抬升现在是 `Params.levels/decal_lift`，已无编译期常量名 | 694、705、184–185 | 命名漂移：常量名与旧函数名残留；数值仍对（24 / 0.0015） |
| 行 119 `ShadowDemo::lit_at()` / `CASCADE_SPLIT` | 案例无 `lit_at` 方法；级联选图在库 `ShadowMaps::rebuild` 内，切分半径经 `Scheme::cascade_split`（482–484）传入 | 702 | 过期：方法/常量名是收编前的 |
| 行 121 `MAP_RES / NEAR_RES / FAR_RES`、行 148 `MAP_HALF=8.0`、`FAR_HALF=12.0`、行 151 `DECAL_LIFT=0.0015`、行 128 `SUN_ELEV/SUN_AZIM` | 这些编译期常量已并入 `Params` 字段（`map_res/near_res/far_res/map_half/far_half/decal_lift/elev/azim`） | 133–197 | 命名漂移：旧常量名残留；默认数值仍一致 |
| 行 21「`Scheme::ALL` 的顺序即上面表格顺序」 | 表格首行是 `Off`；`ALL`（435–443）轮换首项是 `Planar`，`Off` 在末位 | 435–443 | 小漂移：顺序描述与表序差一个位置 |

> §3 行 112–115 提到的 `LightView / ShadowMap::build·raster / finish_variance / ShadowMap::lit / ground_point` 与库当前源码（shadow.rs:118/263/296/344/396/564）对得上，属库内部实现说明，不算过期。

---

## 6. 产物卫生

- 目录递归列举：**仅 `main.rs`、`README.md` 两个文件**。
- 未发现 `*.ppm` / `*.png` / `*.jpg` / `*.bmp` / `*.py` 等不该进版本库的残留。
- 注意：`GEOM23_SHOT`（1086–1095）运行时会按前缀写 `*_{帧号}.ppm`；当前目录无历史截图，属正常。若无人值守验收跑过，产物应在仓库外前缀路径，提交前需复查。

---

## 7. 风险红线复查

| 红线 | 现状 | 行号 | 结论 |
|---|---|---|---|
| 七方案可切换 | `Scheme` 七变体齐全；`ALL` 轮换 7 项；`next()` 取模回绕 | 424–432、435–443、495–498 | 未破坏 |
| 切族清缓冲 | 非贴图族分支显式 `maps.clear()` + `decals.clear()`；几何族缓冲按抬升重建 | 706–710、673–677 | 未破坏 |
| 烘焙与实时走同一式光照 | 地面（1152）、贴片（1176）都把同一 `lights` + `ambient` 交给 `draw_mesh_lit`；着色式只有 SDK 一份 | 1152–1159、1162–1185 | 未破坏 |
| `Cull::None` | 启动时 `viewport.set_cull(Cull::None)`，投影后面片可能翻面 | 951 | 未破坏 |
| `raw` 不乘反照率 | 几何族分支灯表传空、环境 1.0，直接给 `PLANAR_COLOR`/`PENUMBRA_OUTER` 成品色，不再被光照乘 | 1204–1211 | 未破坏 |
| 方案切换不留旧族残留 | 贴图族 `specs` 按方案重建；`decals` 档数不符才重开；切走即清 | 685–710、693–695 | 未破坏 |
| 禁用滑条不误改参数 | `Knob::active` 按方案判灰；`hit_knob` 跳过未激活项 | 393–408、747 | 未破坏 |

> 14:51 改动（`maps_spec` 读数行）只新增一行控制台输出与 `map_note` 分支，未触碰枚举、缓冲清理、光照或剔除设置。

---

## 8. 待裁决项

### 8.1 `hit_row` 薄重复是否转调库件
- **选项 A（建议）**：把 839–843 改成 `m.hit_row(index, x_pt, y_pt)`（`ParamPanel::hit_row`）。后果：删掉一段同口径谓词；命中结果不变，**不改画面**。
- **选项 B**：保留本地包装。后果：现状可用，但谓词与库各写一份，后续库改命中规则（如边距）时案例可能漏跟。

### 8.2 `hit_knob` 反推比例是否转调 `SliderTrack::frac_at`
- **选项 A**：命中处按 `draw_track` 同一皮参数构造 `SliderTrack`，用 `frac_at(x_pt)` 取比例。后果：与绘制几何同一份反推，零宽/非有限守卫对齐；需确认皮参数（bar/knob 尺寸、shift）与 `common::slider_track` 一致，**正常拖拽手感不变**。
- **选项 B（现状）**：保留 751 手写 `(x-tx)/tw.max(1.0)`。后果：轨道宽恒 302pt 时行为等价；仅在极端零宽轨道上守卫略不同，本案例不触发。

### 8.3 `maps_spec` 键名是否改名以免与 `MapSpec` 类型混淆
- **选项 A（建议）**：控制台键名改成 `map_note`（或 `map`），数值仍是 `map_note()`。后果：仅诊断文案变化，不影响画面与库。
- **选项 B**：保留 `maps_spec`。后果：与类型名 `MapSpec` 字面相近，读日志时易误以为是库对象。

### 8.4 README 过期项本轮是否修
- **选项 A（建议，配合只读约束）**：本轮只在本报告标注，不动 README；等另一会话释放仓库后再统一改（默认 SPIN、状态行示例、自转对象、旧常量/方法名残留）。后果：文档短期与代码有偏差。
- **选项 B**：顺手修 README 行 37/81/93/116/119/121/128/148/151/21。后果：文档立即对齐，但可能与正在动仓库的另一会话冲突。

### 8.5 是否跑一次离线编译验证
- **选项 A**：本轮只读，未编译。后果：归属与红线结论来自源码静态核对，未过编译器。
- **选项 B**：在仓库根跑 `cargo build -p geom23-demo-win --example shadow --offline` 验证。后果：多一条编译通过证据；会写 `target/`，需在可写环境执行。

---

## 附：复核未覆盖 / 局限

- 未跑编译（见 8.5）；未运行案例核对帧内读数。
- `common/` 共用件（`panel.rs` / `slider_track.rs` / `scene::light`）按已收编前提引用，未逐行复查其内部归属。
- 基线 `.check/shadow_归属清单.md` 行号已过期，未逐条复用其行号。
