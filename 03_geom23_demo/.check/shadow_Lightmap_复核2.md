# shadow_Lightmap 复核2 —— 最新快照归属清单（只读）

- 复核对象：`03_geom23_demo\demo_win\examples\shadow_Lightmap\main.rs`
- 快照：**1981 行 / 76 025 B**，mtime 2026-12-12 15:09:23；`README.md` 7 851 B，mtime 14:56:04。
- 性质：**只读**，未改动 `shadow_Lightmap\` 内任何文件。旧报告 `shadow_Lightmap_归属清单.md` 保留作对照，本文件不覆盖它。
- 判据：`82_功能实现边界.md` §1 / §1.1（三类判据表 + 反向约束「第二个应用也会用这个值吗」）/ §6.5.1（下沉清单）/ §6.5.2（留案例清单）；`04_架构与依赖规则.md` §2 第 7 条（`03→02→01` 单向，demo 只消费）、第 8 条（业务对象归属）。一级判据：换个应用还要不要。硬约束：不加三方依赖、不开新 crate、不复制 SDK 已有能力再改一份。
- 库侧本轮已核对的现成件（全路径）：
  - `geom23_render::soft::project`（`01_geom23_sdk\render\src\soft\mod.rs:681`，**已 pub**）；`ScreenVertex::new`（:96）；`pack`（:633）。
  - `DirLight::diffuse_irradiance(normal, visibility)`（mod.rs:261）、`DirLight::irradiance(normal, visibility, ambient)`（:282）。
  - `geom23_core::math::Ray::intersects_sphere(center, radius) -> Option<f32>`（`01_geom23_sdk\core\src\math\ray.rs:107`）、`intersects_plane`（:128）。
  - `Rgba::to_srgb8`（`01_geom23_sdk\core\src\math\color.rs:130`）、`from_srgb8`（:118）、`linear_to_srgb`（:354）。
  - `geom23_engine::layout::ParamPanel`（`02_geom23_toolkit\engine\src\layout.rs:495`，height/row_y/row_rect/track_rect/hit_row/panel_rect）、`CellMatrix`（:588，size/step/cell_rect/hit）；`geom23_engine::widget::slider::SliderTrack`（`engine\src\widget.rs:30` 再导出，bar_rect/fill_rect/knob_rect/frac_at）。
  - `common::panel::Metrics = ParamPanel` 别名（`examples\common\panel.rs:27`）；`common::panel::track_rect`（:113）；`common::slider_track::draw_track`（内部已改调 `SliderTrack`）。
  - toolkit `3d::render::shadow::{ShadowMaps, ShadowCaster, MapSpec, DecalSet, Coverage}`（`02_geom23_toolkit\3D\src\render\shadow.rs`）；`3d::geom::primitive::plane`；`3d::light::sun`；`light::area.rs` 仍是文档空壳（无采样实现）；`picking.rs` 只做网格拾取，无球解析求交。
- 已确认：本案例**没有**引用旧名 `CellGrid`（该类型已撤回改名 `CellMatrix`），案例侧无需改名。

---

## 1. 快照行数与顶层项归属

### 1.1 总览

| 项 | 行号 | 类别 | 落点 / 处置 |
|---|---|---|---|
| `main.rs` 总行数 | 1–1981 | — | 1981 行 |
| 业务常量块 | 69–152 | 留案例 | 配色 / 数量 / 场景 / 面板 pt / 预览档位 / 预算上限 |
| `Params` + `Default` + 归一化 + `stamp` | 158–263 | 留案例（参数集/默认/范围）；`stamp` 一致性判定可下沉 toolkit 数据层 | 案例持有脏标记；版本戳 helper 随 lightmap 入库 |
| `Knob` 注册表（label/range/get/set/text/bake/realtime/frac） | 267–433 | 留案例 | 滑条标识、范围、文案、重烘分派标签全部案例级 |
| `Mode` 四口径（ALL/name/code/next/realtime/albedo/indirect/from_env） | 439–506 | 留案例 | 业务枚举与 env 钩子 |
| `Caster` + `model` + `albedo` + `shadow_casters` | 514–542 | 案例装配；几何数据随库 | 实时视图复用 `ShadowCaster::new`；解析求交球描述符进 toolkit lightmap |
| `LightMap` 缓冲与全部方法 | 550–981 | **本应在 toolkit**（数据层 + 烘焙算法） | 新建 `3d::render::lightmap`（§3） |
| `quad_screen` / `linear_color` / `vertex` / `project_point` | 984–1030 | 见 §2 D1/D5/D6/D8 | 多数是第二份或薄包装 |
| `BakeCtx` / `shade_point` / `corner_world` / `snap_pow2` / `big` | 1035–1142 | 算法下沉；滑条量化与读数格式化留案例 | 见 §2、§3 |
| `basis` / `disk_sample` / `scruff` / `occluded` / `ray_hits_sphere` / `bounce_irradiance` | 1145–1214 | 见 §2 D3/D4/D7 | 求交复用 core Ray；采样与弹射随库 |
| `Row` 面板行枚举 | 1219–1226 | 留案例 | 面板装配件 |
| `LightmapDemo` 状态机与装配 | 1230–1353 | 留案例 | 帧状态、句柄持有、事件态、场景摆放 |
| 光照/过期/重烘/实时重建/读数/公转/命中/事件/面板行/绘制 | 1356–1693 | 编排留案例；算法与数据层下沉 | 见 §1.2、§5 |
| `App::start / App::frame` | 1695–1903 | 留案例 | 帧阶段编排与验收采样 |
| `draw_realtime_ground` | 1906–1938 | 待 toolkit 适配器（候选），配色/抬升留案例 | 见 §3.3、仲裁 A4 |
| `mode_code` / `panel_metrics` / `main` | 1941–1981 | 留案例；`panel_metrics` 薄包装可删 | 见 §2 D10 |

### 1.2 逐项归类（留案例 / 本应在库）

#### 留案例（配色 · 文案 · 数量 · 场景 · 滑条范围 · 面板 pt · env 钩子）

| 条目 | 行号 | 判据（条款） | 说明 |
|---|---|---|---|
| `BG/PANEL_BG/PANEL_ROW/LABEL/VALUE/DIM/FOCUS` | 69–75 | §6.5.2 配色留案例；色值源 `common::theme` | 别名留案例 |
| `KNOB` | 77 | §6.5.2 配色 | 滑条手柄色；轨道由 `slider_track` 画 |
| `GRID/AXIS_X/AXIS_Z` | 79–81 | §1.1 版式/数量 | 数值喂 `GridStyle` |
| `GROUND` / `SHADOW_ALBEDO` / `BALLS` | 84–89 | §1.1 产品材质决策；第二应用不沿用 | `GROUND` 兼反照率与贴片基色，勿拆 |
| `SEGMENTS/RINGS` | 92–93 | §6.5.2 分段/环数留案例；球生成在 `uv_sphere` | — |
| `PLANE_Y/GROUND_Y/GROUND_HALF/GROUND_CELLS/DECAL_LIFT/DECAL_LEVELS` | 96–106 | §1.1 场景布局 + 防共面调参；档数是 G2 缺口期间的补偿 | 数值留案例；接收面高度/抬升作入库形参 |
| `RAY_EPS` | 109 | §1.1 安全余量（形参下沉，数值留案例） | 防自遮挡 |
| `PIVOT` | 112 | §1.1 场景布局 | 公转枢轴 / 机位目标 |
| `GRID_STYLE` / `ORBIT_LIMITS` | 115–120 | §6.5.1 类型在库；边界数值留案例 | — |
| `PANEL_X/PANEL_W/PANEL_PAD/PANEL_LINE/PANEL_PX/PANEL_GAP/TRACK_GAP` | 123–130 | §6.5.2 面板 pt 几何与留白 | 喂 `ParamPanel::new` |
| `ATLAS_PX/ATLAS_MARGIN` | 133–134 | §1.1 版式/像素数量 | 预览小方图；**不得**判成烘焙算法常量 |
| `PREVIEW_RES_MIN/PREVIEW_DIV/PREVIEW_RES_MAX` | 137–141 | §1.1 数量口径（预览质量折中） | 交互降采样策略编排留案例 |
| `RES_MAX/CELLS_MAX/SMOOTH_MAX_RES/BAKE_BUDGET_MS` | 145–152 | §1.1 数量/性能上限；预算是案例编排口径 | 8K 上限、512 格上限、1024 去噪阈值、12 ms 帧预算 |
| `Params` 全部字段默认值（195–210） | 192–212 | §1.1 产品默认值；反向约束：第二个应用默认值不同 | 库件只按形参取值 |
| `res_u32/map_res_u32/cells_u32/samples_usize/threads_usize` | 216–236 | §1.1 取整与 clamp 边界是案例质量策略 | — |
| `Knob::ALL/label/range/text` | 286–322、324–342、387–405 | §6.5.2 选项文字 + §1.1 数量范围 | 滑条上下限是案例口味，不塞库 |
| `Knob::bake()/realtime()` 分派标签 | 408–426 | §1.1 分派留案例 | 哪些参数触发重烘/重算由案例定 |
| `Mode` 枚举名/中文名/短名/env 别名表 | 439–505 | §6.5.2 选项集合与文案；§2 第 8 条业务对象归案例 | `rt/direct/gi/indirect` 别名表不动 |
| `Row` 三态 | 1219–1226 | §1.1 面板装配件 | common 只出绘制/命中原语 |
| `snap_pow2` | 1129–1132 | §1.1 滑条量化刻度（pow2） | 无现成件；留案例 |
| `big` | 1135–1142 | §1.1 读数格式化 | 射线数 K/M/G 文案 |
| `orbit_balls` 公转种子与角度推进 | 1432–1443 | §1.1 交互/场景动画 | 自转不自动重烘是教案口径 |
| 键位 M/T/Space/B/R 与命中顺序 | 1487–1569 | §6.5.2 键位映射 | — |
| env 钩子 `GEOM23_MODE/ATLAS/SPIN/FRAMES/SHOT/RES/CELLS/THREADS` | 1276–1299、1860–1869、1961–1964 | §1.1 案例自动化钩子 | — |
| 帧 2 验收采样（center/floor/shadow 像素 + 状态日志） | 1873–1899 | §1.1 案例诊断读数 | 不下沉 |

#### 本应在库（算法 · 几何 · 状态机 · 数据层）

| 条目 | 行号 | 目标落点 | 判据（条款） |
|---|---|---|---|
| `LightMap` 缓冲：direct/bounce/visibility/screen + 进度/计时/版本戳 | 550–581 | `3d::render::lightmap::LightMap` | §1.1 算法/数据 + 生命周期（缓冲谁建谁清、过期版本号）→ toolkit 数据层；不是 SDK render |
| `new/side/cell_side/texel/triangle_count/resize/set_cells/cell_at/progress` | 584–667 | 同上 | §1.1 纯几何与数据层构造 |
| `bake_begin/bake_step/bake_finish`（切片烘焙 + 多线程 + 收尾去噪统计） | 670–796 | 同上 | §1.1 可单测、无 UI、无产品决策；线程并行是同一份算法的并行版 |
| `smooth` 3×3 加权去噪 | 799–839 | 模块私有 | §1.1 去噪算法；权重口径待仲裁 A6 |
| `project` 格点→屏幕缓存 | 843–852 | 同上；投影复用 SDK `soft::project` | §1.1 投影数据层 |
| `corner_color` / `sample` 双线性查表（解耦贴图分辨率 res 与绘制格数 cells） | 855–903 | 库出 `direct_at/bounce_at/visibility_at`；口径叠合（叠弹射、乘反照率）留案例 | §1.1 数据读取出库；`Mode` 分派留案例 |
| `draw` 铺地面两三角 | 906–935 | 库出格点取数；提交 SDK soft 的边界见 §3.3 | §2 第 7 条 toolkit 可依赖 render |
| `BakeCtx`（方向/基/视半径正切/采样数/ndl） | 1035–1062 | 随烘焙模块私有 | §1.1 烘焙不变量 |
| `shade_point`（预选剔除 + 太阳盘采样 + 可见性 + 直接光 + 弹射） | 1065–1116 | 同上 | §1.1 核心算法 |
| `corner_world` | 1119–1126 | 同上（格点世界坐标） | §1.1 纯几何 |
| `disk_sample` / `scruff` | 1153–1165 | toolkit 采样原语（`3d::light::area` 或 lightmap 模块私有） | §1.1 采样算法可单测；`light::area` 现空壳，是第一件入库采样 |
| `occluded` / `ray_hits_sphere` | 1168–1184 | 复用 `core::math::Ray`；可见性测试随 bake 下沉 | §1 已有求交不另写 |
| `bounce_irradiance` 一次弹射近似 | 1190–1214 | 同上模块私有 | §1.1 GI 近似算法；模型范围待仲裁 A7 |
| `Params::stamp` 版本戳一致性判定 | 239–262 | 库出 `stamp(casters, relevant: &[f32]) -> u64`；脏标记留案例 | §1.1 生命周期语义 → toolkit 数据层 |

---

## 2. 「第二份」专项核对（D 系列）

> 口径：有现成件 → 判「删本地改调用」；现成件已公开 → 直接删；现成件私有 → 先提公开再删；无现成 → 不判新增库函数之外的重复项。**标注「改了会改画面」的项，本轮不建议动。**

| # | 本地件（行号） | 现成件（全路径） | 有/无 | 口径差异与是否改画面 | 案例侧动作 |
|---|---|---|---|---|---|
| D1 | `project_point` 1016–1030 | `geom23_render::soft::project(mvp, p, width, height) -> Option<ScreenVertex>`（`01_geom23_sdk\render\src\soft\mod.rs:681`，已 pub） | **有** | 投影式逐位一致：`w ≤ W_EPSILON(1e-6)` 整点丢弃、inv_w、NDC、y 翻转、z clamp 0..1。差异仅：SDK 返回 `ScreenVertex{color: WHITE}`，本地返回 `(x,y,z)` 且先把 `p.y` 压到 `min_y`。**不会改画面** | 删本地；调用前压 `p.y = min_y`，调 `soft::project(vp, p, w, h)`，取 `.x/.y/.z`；注意 SDK 入参宽高为 `u32`，本地 `w/h: f32` 需转换 |
| D2 | `shade_point` 内直接光公式 1110–1114 | `DirLight::irradiance(normal, visibility, ambient)`（mod.rs:282）；`diffuse_irradiance`（:261） | **有** | 本地 `ambient + diffuse·vis·ndl·(color/255)`；库内部 `normal·dir.max(0)`、visibility clamp 0..1、ambient clamp、`diffuse ≤ 0` 短路返回 `[0,0,0]` 后再加 ambient。地面法线朝上，`ndl = dir.y.max(0)` 已在本地算过。**画面基本一致**；边界情形（diffuse 非有限、vis 越界）库更稳，低风险 | 删本地三通道手算，改 `sun.irradiance(Vec3::Y, vis, sun.ambient)`；`ndl` 常数优化可保留在调用层 |
| D3 | `ray_hits_sphere` 1175–1184；`occluded` 1168–1172 | `core::math::Ray::intersects_sphere(center, radius) -> Option<f32>`（`core\src\math\ray.rs:107`） | **有** | 本地几何半弦法：`t - half_chord > RAY_EPS`（起点贴球/在球内不算挡）；core 解二次方程，返回最近正距离（`t0 ≥ 0` 取 `t0`，否则 `t1 ≥ 0` 取 `t1`）。**边界差异**：起点在球内时 core 仍可能返回 `t1`，本地判 `false`；烘焙起点在地面、球在上方，不触发。场景内判定一致；边界口径待仲裁 A3 | 删本地；`Ray::new(origin, dir).intersects_sphere(center, radius).filter(|&t| t > RAY_EPS).is_some()`；`RAY_EPS` 过滤留调用点 |
| D4 | `disk_sample` 1153–1157；`scruff` 1160–1165 | 无现成（`3d::light::area.rs` 仅文档空壳；`picking.rs` 无球/圆盘采样） | **无** | 不是第二份；是新采样原语。向日葵螺旋 + √ 半径分布 + 哈希抖动 | 下沉 toolkit 采样原语；`scruff` 随之为模块私有；不进任何读数 |
| D5 | `linear_color` 1000–1006 | `Rgba::to_srgb8()`（`core\src\math\color.rs:130`，饱和 + `linear_to_srgb` + 量化 8） | **有现成但口径不全** | 本地 `clamp(0,1)·255·round`，**未走 sRGB 传递函数**；库件含 gamma 曲线。**换了会改画面**（中间亮度区间值会变），本轮不建议动；待仲裁 A1 | 维持现状；颜色口径专项复测基线像素后再搬，不在烘焙收编时夹带改色 |
| D6 | `quad_screen` 984–997 | 无公开屏幕矩形件；顶点拼装复用 `ScreenVertex::new`（mod.rs:96） | **无（半个第二份）** | 矩形两三角布局无现成件；顶点结构未另造 | 本轮留案例；第二个消费者出现再提 SDK soft 公开 `draw_rect2d` |
| D7 | `basis` 1145–1149 | shadow.rs 私有 `jitter_basis`（`3D\src\render\shadow.rs:910`），**未公开** | **有同源件，未公开** | **符号约定不同**：本地 `tangent = up×dir`、`bitangent = dir×tangent`；库 `u = light×up`、`v = light×u`（两轴符号均与本地相反）；退化阈值 `0.99` vs `0.95`；兜底 `normalized` vs `try_normalized`。圆盘采样各向同性，两轴反向 180° 不改变均匀分布，画面大概率不变；**不许悄悄改**。落点待仲裁 A2 | 先把库内那份提为公开 `perpendicular_basis`，对齐符号/阈值/兜底后，案例再删本地改调 |
| D8 | `vertex` 1008–1010 | `ScreenVertex::new`（mod.rs:96） | **有（薄包装）** | 仅封一层；无画面风险 | 删函数，调用点内联 `ScreenVertex::new(x, y, z, color)` |
| D9 | `Caster::model` 522–524；`Caster::albedo` 527–533 | `Mat4::from_trs`；`Rgba::from_srgb8`（color.rs:118） | **部分有** | `model` 是薄包装；`albedo` 的 `/255` 拆分与 D5 同属颜色口径问题——若 `Color` 通道是 sRGB 8-bit，正确线性拆分应走 `Rgba::from_srgb8`。**改口径会影响反弹光偏色**，待仲裁 A1 | `model` 删方法体直调 `Mat4::from_trs`；`albedo` 随 A1 一并处理 |
| D10 | `panel_metrics` 1951–1953 | `common::panel::Metrics::new`（= `ParamPanel`，panel.rs:27） | **有（薄包装）** | 仅封一层面板几何；无画面风险 | 删函数，调用点直写 `Metrics::new(PANEL_X, top, PANEL_W, PANEL_PAD, PANEL_LINE, PANEL_PX)` |
| D11 | `shade_point` 预选剔除 1081–1090 | 无现成 | **无** | 烘焙加速：整个太阳盘都挡不到则跳过样本射线；算法优化，随 bake 下沉 | 随 `shade_point` 入库；阈值口径（`radius + tan_r·t`）属算法 |
| D12 | `snap_pow2` 1129–1132 | 无现成 | **无** | 滑条 pow2 量化刻度，案例口味 | 留案例 |
| D13 | `big` 1135–1142 | 无现成 | **无** | 读数单位格式化，案例文案 | 留案例 |
| D14 | `LightMap::project` 843–852 内调 `project_point` | 同 D1 | 随 D1 | D1 落地后一并改调 SDK `project` | 与 D1 同批改 |
| D15 | `shade_triangles` 1423–1429 | 无现成；SDK `SoftStats` 不含案例自有几何计数 | **无** | 贴片/贴图三角数是案例几何计数；出处待仲裁 A4 | 本轮留案例读数 |

### 2.1 版式 / 命中 / 轨道矩形是否又抄了一份

核对结论：**没有新增第二份**。
- 行命中：`hit_row` 1445–1449 调 `Metrics::row_rect`；`hit_knob` 1452–1465 调 `common::panel::track_rect`；`draw_panel` 1625–1670 全部走 `row_rect / track_rect / draw_track`。
- 三段矩形（bar/fill/knob）已由 `SliderTrack` 提供，`common::slider_track` 封装后案例只传比例与颜色。
- 案例未自写行高、轨道留白、手柄宽高的第二段几何。

---

## 3. SDK / toolkit / common 归属结论

### 3.1 SDK 侧缺口（现状复核）

| 编号 | 缺口 | 现状 | 期望 API | 是否改既有语义 |
|---|---|---|---|---|
| G1 | 近平面裁剪 | 仍开放；案例地面靠 `GROUND_CELLS` 切块绕开（102、1013–1017 旧口径，现 cells 由滑条给）；`project_point` 注释 1012 明确「不做近平面裁剪」 | `soft/clip.rs` 近平面多边形裁剪，`draw_mesh_lit`/线段先裁剪再填；落点 `geom23-render::soft` | 否（已知简化补齐；钉住等价性单测须仍绿） |
| G2 | 逐像素着色回调 / 片段钩子 / 后处理 pass | 仍开放；贴图取样落点是顶点（37–40 注释），地面按 cells 切格、格点色插值等价双线性查表 | 片段回调重载或后处理 pass；落点 soft | 否（纯 additive） |
| G3 | alpha 混合 | 仍开放；贴片仍靠分档量化叠画，无真半透明 | `BlendMode::{Opaque, Alpha}` + `set_blend`；落点 soft | 否（新增状态，默认 Opaque） |
| G4 | 公开世界→屏幕投影件 | **已闭环**：`soft::project` 已 pub（mod.rs:681） | — | — |
| G5 | 辐照度公式复用 | **已闭环**：`irradiance/diffuse_irradiance` 公开；案例手算属第二份（D2） | — | — |

SDK 侧明确不做：lightmap 烘焙 / GI / 采样原语（归 toolkit）；不内置 shadow 方案；不改 `draw_mesh_lit` 既有签名、reverse-Z、cull 两绕序、单灯白光等价测试（`82` §1.1 既有语义禁区）。

### 3.2 toolkit 建议模块：`3d::render::lightmap`（备选 `3d::light::lightmap`，仲裁 A5）

边界：只算 3D 光照语义（格点烘焙、可见性、圆盘采样、一次弹射、贴图缓冲与版本戳）；不排版、不选色、不画像素；屏幕提交委托 `render::soft`；产品数字全部入参；颜色不进模块。

**对外类型**

```rust
// 解析遮挡球（烘焙通路）；实时视图另经 ShadowCaster 给 SDK 通路
pub struct LightCaster {
    pub center: Vec3,
    pub radius: f32,
    pub albedo: [f32; 3], // 线性空间 0..1（颜色口径见仲裁 A1）
}

pub struct BakeOptions {
    pub plane_y: f32,        // 接收面高度（米）
    pub ray_eps: f32,        // 射线起点抬升（米）
    pub sun_radius_rad: f32, // 太阳视半径（弧度）
    pub sun_samples: usize,   // 每格点样本数
    pub bounce_gain: f32,    // 一次弹射系数（0 = 不算反弹）
}

pub struct LightMap { /* res, cells, half, direct/bounce/visibility/screen, 进度与自检读数, stamp */ }
```

**对外方法（按现状三分解耦：贴图分辨率 res / 绘制格数 cells / 覆盖 half）**

```rust
impl LightMap {
    pub fn new(res: u32, cells: u32, half: f32) -> Self;
    pub fn res(&self) -> u32;
    pub fn cells(&self) -> u32;
    pub fn half(&self) -> f32;
    pub fn side(&self) -> usize;          // res + 1
    pub fn cell_side(&self) -> usize;    // cells + 1
    pub fn texel(&self) -> f32;          // 2·half/res（米）
    pub fn triangle_count(&self) -> usize; // cells²·2
    pub fn resize(&mut self, res: u32, cells: u32, half: f32) -> bool; // true = 缓冲重开、贴图作废
    pub fn set_cells(&mut self, cells: u32); // 只重开屏幕缓存，烘焙结果保留
    pub fn cell_at(&self, cx: usize, cy: usize) -> Vec3;
    pub fn progress(&self) -> f32;
    pub fn stamp(&self) -> u64;

    pub fn bake_begin(&mut self, stamp: u64);
    /// 每次最多花 budget_ms 毫秒；threads>1 按行块并行（结果与单线程逐位一致）。返回是否烘完。
    pub fn bake_step(&mut self, budget_ms: f32, threads: usize,
                     sun: &DirLight, casters: &[LightCaster], opts: &BakeOptions) -> bool;
    pub fn bake_finish(&mut self);

    pub fn project(&mut self, vp: &Mat4, ground_y: f32, w: u32, h: u32);

    // 只读取数（线性空间，未乘反照率）；叠弹射/乘反照率的口径由案例 Mode 决定
    pub fn direct_at(&self, i: usize) -> [f32; 3];
    pub fn bounce_at(&self, i: usize) -> [f32; 3];
    pub fn visibility_at(&self, i: usize) -> f32;
    pub fn vis_min(&self) -> f32;
    pub fn dark_count(&self) -> usize;
    pub fn bake_ms(&self) -> f32;
    pub fn rays(&self) -> u64;
}

pub fn stamp(casters: &[LightCaster], relevant: &[f32]) -> u64;
```

**模块私有**：`smooth`、`disk_sample`、`scruff`、`bounce_irradiance`、`shade_point`、预选剔除、`BakeCtx`。

**必须走既有库、不许另写一份的边界**

| 既有件 | 复用 | 禁止 |
|---|---|---|
| `3d::render::shadow::{ShadowMaps, ShadowCaster, MapSpec, DecalSet, Coverage}` | 实时对照组全走；`shadow_casters` 映射复用 `ShadowCaster::new` | 不另写深度图/覆盖率/贴片几何 |
| `3d::render::grid::draw / GridStyle` | 地面网格线 | 不重算网格端点/投影 |
| `3d::light::sun::from_elevation_azimuth` / `common::scene::light::Light` | 仰角/方位 → 方向 | 不第二份角度数学 |
| `3d::geom::primitive::plane` | 地面切块网格 | 不重写平面生成 |
| `render::soft::{SoftRenderer, MeshView, DirLight, irradiance}` | 光栅、灯光、辐照度公式、网格视图 | 不复制软光栅；光照公式不手算第二份 |
| `core::math::{Ray, Plane, Mat4, wrap_deg, Rgba/Color}` | 求交、矩阵、角度归一、颜色换算 | 不另抄求交/投影式（D1/D3/D5） |
| `3d::picking` | 无关 | 不混用网格拾取通路做解析球遮挡 |

### 3.3 common 侧

- **已复用、不重复建设**：`theme`、`panel`（Metrics/Colors/RowState/draw_bg/draw_row/track_rect）、`slider_track::draw_track`、`nav`、`perf::PerfPanel`、`scene::camera::{orbit, CameraRig}`、`scene::light::Light`、`scene::model::{sphere, MeshData}`。
- **本轮不新增 common 文件**：本案例没有产出「另一个案例也要」的新脚手架。
- 不进 common 的项：lightmap 烘焙/缓冲/采样/弹射（落 toolkit）；`Mode`/`Knob`/`Row` 注册表与文案；env 钩子；面板开关与置灰；键位；`mode_code`；实时贴片提交块（候选 toolkit 适配器，仲裁 A4）。

### 3.4 留案例项（汇总）

- **配色**：`GROUND/SHADOW_ALBEDO/BALLS/KNOB/GRID/AXIS_*` 及主题别名。
- **数量/分辨率/样本数/线程/格数**：`SEGMENTS/RINGS`、res 档位与上限、cells 档位与上限、samples、threads、decals 档数、map_half/map_res/map_bias、half、预览三档（MIN/DIV/MAX）、去噪阈值、帧预算。
- **场景布局与光照口径数值**：`PLANE_Y/GROUND_Y/GROUND_HALF/GROUND_CELLS/DECAL_LIFT/PIVOT`、ambient/intensity/radius/bounce/ray_eps 数值、开场太阳、自转速度与公转种子。
- **版式/键位/文案**：面板 pt 六件套 + `TRACK_GAP`、`ATLAS_PX/ATLAS_MARGIN`、`Mode` 全系列、`Knob` 全系列、`Row` 三态、键位、env 钩子、贴图预览视图、`big` 格式化、验收采样日志。
- **逐个判**：`res/cells/samples/threads` 档位与默认是产品口径（形参下沉）；`bake` 逐 texel 打 N 光 + 一次弹射是纯算法（归库）；`ATLAS_MARGIN` 是版式；`bounce_gain/ray_eps` 是形参 + 案例数值；`PREVIEW_DIV/MIN/MAX` 是交互折中档（留案例）。

---

## 4. README 与代码一致性逐条核对

| # | README 位置 | README 说法 | 代码现状（行号） | 判定 |
|---|---|---|---|---|
| R1 | §2 标题「13 根滑条」；滑条表 | 13 根，缺「烘焙线程」「绘制格数」 | `Knob::ALL` 共 **15** 根（286–302）：`Threads`(313)、`Cells`(315) 在内；范围 1..16 默认 8（333）、16..512 默认 128（335、204） | **过期**：滑条数改 15，补两行 |
| R2 | §2 表「贴图分辨率 32..256」 | 上限 256 | `Knob::Res` range 32..`RES_MAX`（334）；`RES_MAX = 8192`（145）；默认 128 一致 | **过期**：上限改 8192 |
| R3 | §2 行尾读数（73 行） | 烘焙 / 阴影三角 / 贴图 texel / 烘焙射线 / 最暗可见 | 实际 5 行读数，另有「贴图格点」（1601–1604，`side²`） | **过期**：补「贴图格点」 |
| R4 | §1 env 表（42–48） | 列 `GEOM23_MODE/ATLAS/SPIN/FRAMES/SHOT` | 代码另解析 `GEOM23_RES`（1276）、`GEOM23_CELLS`（1281）、`GEOM23_THREADS`（1286） | **过期**：env 表补三条 |
| R5 | §1 交互表「自转：太阳方位自转开关」 | 自转被描述成太阳方位 | `orbit_balls` 是两球绕 `PIVOT` 在 XZ 公转（1432–1443）；太阳方位不随自转变 | **过期**：文案改为「两球公转」 |
| R6 | §3 步骤 2 `SUN_SAMPLES`；§4 `SUN_RADIUS_DEG`、`BOUNCE_GAIN` | 旧常量名 | 代码无这些常量；对应 `Params.samples`(172) / `Params.radius`(168) / `Params.bounce`(170) | **过期**：常量名改字段名 |
| R7 | §5 缺口 4「`soft::project` 是私有的…建议公开」 | 未闭环 | 已 pub（mod.rs:681）；案例本地 `project_point` 仍是待删第二份（D1） | **已闭环**：条目标记已落地或删除；补一句「本地副本待删」 |
| R8 | §7 对照表「4 开关 + 13 滑条 + 5 读数」；「两份 main.rs 都在 1200~1650 行」 | 滑条数与行数 | 本案例 **15 滑条 / 1981 行** | **过期**：改 15；行数范围改到覆盖 1981 或删去行数断言 |
| R9 | §6「开『自转』时是实时重烘，帧率掉到个位数」 | 易被读成贴图跟着自转重烘 | 自转只置 `shadow_dirty`（1429、1726–1730）；烘焙组**故意不重烘**（1727 注释），贴图保持过期可见 | **表述不清**：改为「自转只重算实时阴影，烘焙贴图保持过期」；帧率说法待复测 |
| R10 | §3 步骤 3 实测基线 89,95,107 vs 87,93,105 | 历史像素基线 | 本次未跑图复核（只读检查） | **历史基线**：标注「待等价性复测」，不要当成现行数值 |
| R11 | §5 缺口 1/2/3（逐像素回调、近平面裁剪、alpha 混合） | 开放 | 与代码现状一致（G1/G2/G3） | **一致**，仍开放 |
| R12 | §7 shadow 侧「2 开关 + 19 滑条 + 3 读数」 | 对照数字 | 本次未复核 `shadow/main.rs`（现 1262 行） | **待核**：不在本报告范围 |
| R13 | 代码内注释 1955–1958 | 提到 `Params::stamp / rebake` | 实际方法名 `start_bake`（1377），无 `rebake` | **注释过期**：改名对齐 |

---

## 5. 产物卫生（目录内 4 个 `_*` 文件）

判据：`90` §14.1（临时截图/文件用完即彻底删除，不进回收站）、§14.2（`03_*` 下 `.ppm`/`shots/`/临时 `.png` 不许常驻；残留计数为 0）、§14.3（本仓不存位图，证据只留读数）、§3（临时代码不落 `src/`）；`80` §104（本仓不存任何位图）。

| 文件 | 大小 | 性质 | 结论 | 理由 / 处置 |
|---|---|---|---|---|
| `_v_1.ppm` | 12 288 017 B | 调试 dump 位图 | **删** | `90` §14.2/14.3、`80` §104；位图不是证据。等价性读数（center/floor/shadow 像素）应落成文本进 README 收编记录或 `86` 条目 |
| `_v_1.png` | 271 938 B | 截图位图 | **删** | 同上；本仓不存位图 |
| `_ppm2png.py` | 1 392 B | 临时 PPM→PNG 转换脚本 | **删** | `90` §14.1 临时文件；`82` §3 临时代码不落案例目录。若确有跨案例复用价值，应移到独立工具目录并登记 `86` 迁回条件，不许留在 `examples/` |
| `_stat.py` | 693 B | 临时像素探针（暗像素/直方图） | **删** | `90` §14.1；其统计口径（`lum<60` 暗像素数、亮度分桶）落成文本读数进验收段 |

**处置要求**：删除用 `Remove-Item -LiteralPath -Force`，不进回收站；删后按 `90` §14.2 跑 `Get-ChildItem -Recurse -Include *.ppm` 与 `shots/` 计数，须为 0。源码侧 `GEOM23_SHOT` 前缀为空/未设时不落盘（现状 1860 已是「有前缀才写」，保留该口径）。本报告未代为删除（只读约束）。

---

## 6. 风险红线（动了会失守「四口径可切换 + 画面不回归」）

1. **`Mode` 枚举、`ALL` 顺序、中文名、`code()`、env 别名表不动**（439–505）。验收：`GEOM23_MODE` 四取值（`realtime/rt`、`baked/direct`、`baked+gi/gi/indirect`、`raw`）都能启动，`M` 键与面板「方案」行按 `ALL` 轮换。
2. **切族清空口径保留**：非 realtime 时 `maps.clear() + decals.clear()`（1407–1408），否则上一实时组贴片残留叠到烘焙口径。
3. **`Mode.albedo/indirect/realtime` 分派标签不外移**；`Knob.bake()/realtime()` 触发分派留案例。
4. **出图顺序固定**：贴图预览（先画占深度）→ 地面/网格/阴影 → 球 → 上屏（1771–1782）；取景绘件必须在实例 render 之前落笔。
5. **烘焙与实时同式**：直接光必须走 `DirLight::irradiance`（D2），不得在库内另起一套亮度公式。
6. **`Cull::None` 保留**（1702）：贴图地面/投影几何朝向可能翻面，不回默认背面剔除。
7. **抬升值不动**：`DECAL_LIFT/RAY_EPS/GROUND_Y` 是现行防共面/防自遮挡口径；改动引发贴片打架、自遮挡 acne 或浮空。
8. **算法口径逐位等价搬迁**：圆盘螺旋采样、`t > eps` 球交判定、3×3 平滑权重、可视比回退受光、格心四角平均；不在 toolkit 里「顺手优化」。
9. **一次弹射近似保留**：单跳、不追多次弹射、不算两球互遮；`baked+gi` 的蓝冷/橙暖偏色是教案特征，入库不改模型（仲裁 A7）。
10. **`raw` 口径不乘反照率**：`corner_color` 的 albedo 开关随案例 `Mode` 留案例；库只出线性光强。
11. **自转不自动重烘**：1727–1730 是刻意教案口径（过期可见），不得改成公转触发全质重烘。
12. **预览降采样口径保留**：拖动中 `res÷PREVIEW_DIV`（夹在 `PREVIEW_RES_MIN..PREVIEW_RES_MAX`）预览，松手全质；预览档位不固化进库。
13. **SDK 新增能力必须 additive**：G1/G2/G3 以新重载/新公开件落地；既有签名、reverse-Z、cull 两绕序、单灯等价测试不动（`82` §1.1 禁区）。
14. **颜色口径未裁前不动 `linear_color` / `Caster::albedo`**（D5/D9）：换 sRGB 正确口径会改画面，专项复测基线后再搬。
15. **硬约束**：不加三方依赖、不开新 crate、不复制 SDK 已有能力（grid/sun/uv_sphere/plane/soft 通路/Ray 求交/光照公式/MeshView）再改一份。

---

## 7. 待仲裁项（需库 owner / 用户拍板）

| # | 项 | 选项 | 后果 |
|---|---|---|---|
| A1 | 颜色换算口径：`linear_color` 1000–1006、`Caster::albedo` 527–533 | ① 维持现 `clamp×255` 直出，画面不动；② 改走 `Rgba::to_srgb8 / from_srgb8` 正确 sRGB 口径 | ②中间亮度区间像素会变，必须重跑四口径基线像素核对；①保留欠校正，后续 lightmap/贴图导出会一直带这段偏差 |
| A2 | 共享基向量 `perpendicular_basis` 落点与符号约定 | ① `core::math` 通用 helper；② `3d::render::shadow` 提 pub | ①扩 core 依赖面、复用面最广；②留在 3D 内部。无论哪边，先对齐 `jitter_basis` 与本地 `basis` 的叉积顺序、阈值（0.95/0.99）、兜底归一化，否则采样盘会转 180° |
| A3 | 射线-球求交边界口径：起点在球内 | ① 对齐 core `intersects_sphere`（起点内返回 t1 即判挡）；② 包一层起点内排除 + eps 过滤 | ①实现最省，但自遮挡判定可能把贴地起点误判；②保留现行为，需在 toolkit 可见性测试里补边界分支 |
| A4 | `shade_triangles` 读数出处；实时贴片提交块是否抽 toolkit 适配器 | ①案例自持计数（现状），提交块留案例；②计数进 `engine::stats/TelemetryView`，提交块抽 `shadow` 适配器（库出几何、案例给色/抬升/ambient） | ②面板读数与 SDK 统计口径统一，但适配器边界要划清；①两个案例继续各留一份贴片提交循环（shadow 与本案例同形） |
| A5 | lightmap 模块目录 | ① `3d::render::lightmap`（与 shadow.rs 同级）；② `3d::light::lightmap` | ①与「渲染期光照数据结构」定位一致；②归光照族。类型与签名不变 |
| A6 | 平滑权重 10 / 0.25 / 对角 0 | ①算法口径固化库内；②权重入参可调 | ①第二应用换滤波核要改库；②留形参，但案例默认值仍在案例侧 |
| A7 | 一次弹射模型范围 | ①单跳发光盘近似保留为 `BakeOptions.bounce` 一档；②GI 另立模块，lightmap 只留直接光 | ①案例教案特征完整搬入；②lightmap 更纯，但反弹光效果需等后续 GI 模块 |

---

## 8. 缺口清单闭环状态（对照 README §5 与代码 1955–1958 自陈注释）

| 自陈缺口 | 状态 | 落地路径 |
|---|---|---|
| 逐像素回调 / 纹理采样（G2） | 开放 | SDK soft 片段回调落地前，维持「切格 + 格点色插值」通路 |
| 近平面裁剪（G1） | 开放 | SDK soft 裁剪件落地 |
| alpha 混合（G3） | 开放 | SDK soft 混合状态 |
| `soft::project` 公开（G4） | **已闭环** | 本地 `project_point` 待删（D1） |
| 光照公式复用（G5） | **已闭环** | 本地手算待删（D2） |
| lightmap 整段（格点烘焙/盘采样/弹射/去噪/查表） | 待新建 toolkit `3d::render::lightmap`（§3.2） | 收编后案例只留档位、视半径、弹射增益等样式参数 |
| 「按需重烘 + 降采样预览」脏标记口径 | 部分可入库：版本戳一致性判定随库；脏标记、拖动态、预览倍率/下限与全质触发留案例 | 库出一致性数据，案例持有 dirty/preview 状态 |

## 9. 搬迁后案例侧保留与调用点（可执行口径）

- **保留**：`mod spec` 全部常量（§3.4）、`Params` 默认值与滑条范围、`Mode/Knob/Row` 开关与文案、事件/键位、面板行与读数、帧编排与装配、贴图预览 `draw_atlas`、验收日志、`Caster` 装配与摆放、拖动预览状态、`snap_pow2/big` 格式化。
- **调用点**：`LightMap::new/resize/set_cells/bake_begin/bake_step/bake_finish/project/direct_at/bounce_at/visibility_at`；`BakeOptions` 填案例数值；`ShadowMaps::rebuild / DecalSet::rebuild / shadow_casters` 复用既有 toolkit；球/网格/灯/相机走 common 件。
- **删除本地件**：`project_point`（待 D1）、`ray_hits_sphere/occluded`（改 Ray）、`basis`（改公开基件，A2）、光照手算公式（改 `irradiance`）、`vertex/panel_metrics/Caster::model` 薄包装；`disk_sample/scruff/bounce_irradiance/smooth/shade_point/预选剔除/stamp` 随模块下沉。
- **验收**：`cargo build -p geom23-demo-win --example shadow_Lightmap` 通过；`GEOM23_MODE` 四取值均可跑；`M` 键四口径轮换；帧 2/60 采样像素与搬迁前基线一致（四口径各留一份文本读数，不存位图）。
