# shadow 案例只读归属检查清单

- 检查对象：`03_geom23_demo\demo_win\examples\shadow\main.rs`（1415 行）与同目录 `README.md`（§5 五条缺口）。
- 检查性质：**只读**。本次未修改仓库任何源码/文档；本报告是 `.check\` 下唯一新增物。
- 判据出处：
  - `82_功能实现边界.md` §1（落位优先 SDK → toolkit → demo）、§1.1（三类判据表：算法/数据 → sdk/toolkit；版式/文案/数量 → 留案例进业务常量块；生命周期语义 → toolkit 数据层；反向约束「第二个应用也会用这个值吗」）、§6.5.1（已定下沉清单）、§6.5.2（已定留案例清单）。
  - `04_架构与依赖规则.md` §2 第 7 条（`03 → 02 → 01` 单向，demo 只消费）、§2 第 8 条（业务对象归属裁定）。
  - 一级判据：「换个应用还要不要」——要 → 下沉；只有本案例要 → 留案例。
  - `common` 判据：是否被**两个及以上案例**共用；只被 shadow 用的不进 common。
  - 硬约束（`82` §3、`02` §3）：不新增第三方依赖、不开新 crate、不复制 SDK 已有能力再改一份。
- 现状基准（已读源码确认，避免重复实现判断）：
  - SDK `render::soft`：`SoftRenderer` 现有 `draw_mesh` / `draw_mesh_lit` / `draw_triangle` / `draw_line3` / `draw_line2d` / `draw_mesh_wire`；明文无阴影、无逐像素回调、无 alpha 混合、无近平面裁剪（`soft/mod.rs` 已知简化 1–3）。
  - toolkit 已被本案例调用：`3d::render::grid::{GridStyle, draw}`、`3d::camera::controller::OrbitLimits`、`3d::light::sun::from_elevation_azimuth`、`3d::light::gizmo`、`3d::geom::primitive::uv_sphere`、`3d::render::outline`。
  - common 已被本案例消费：`theme` / `panel` / `nav` / `perf` / `scene::camera` / `scene::light` / `scene::model`（`MeshData`、`sphere`、`Light`、`orbit`/`CameraRig`）。
  - 同类案例 `examples\geometry\main.rs` 已复用上述 common 件与 toolkit 件；shadow 私有的阴影算法在 geometry 中不存在。

---

## 1. 逐项归属表

类别列：**SDK**（`01_geom23_sdk`）、**toolkit**（`02_geom23_toolkit`）、**common**（`examples/common`）、**留案例**（`shadow/main.rs` 内 `mod spec` 业务块）。

### 1.1 业务常量（main.rs 60–154 行）

| 条目（行号 / 名） | 内容一句话 | 类别 | 目标落点 | 判据（条款 + 理由） | 非回归风险 |
|---|---|---|---|---|---|
| 63–69 `BG/PANEL_BG/PANEL_ROW/LABEL/VALUE/DIM/FOCUS` | 主题色别名，逐位引自 `common::theme` | 留案例 | 已存在 `common::theme`；案例侧只留别名 | §6.5.2「黑色背景/读数块配色」留案例；别名不构成第二来源 | 无；保持与 theme 同值 |
| 71 `GRID` | 网格普通线色 | 留案例 | 数值留案例，喂给 `GridStyle.minor` | §6.5.2「网格颜色与间距」留案例；grid 算法已在 toolkit | 无 |
| 72 `AXIS_X` / 73 `AXIS_Z` | 两条中线轴色 | 留案例 | 同上，`GridStyle.axis_x/axis_z` | §6.5.2 同上 | 无 |
| 76 `GROUND` | 地面基色（受光材质色） | 留案例 | 案例 spec | §1.1 三类表「版式/文案/数量 → 留案例」；产品配色，第二个应用不会沿用 | 无 |
| 78 `SHADOW_ALBEDO` | 贴片最深档地面基色（光照仍由 SDK 乘一次） | 留案例 | 案例 spec | §1.1 同上；是案例材质口味 | 无；改它只改贴片最深色 |
| 80 `PLANAR_COLOR` | 几何族平面阴影原色（不吃光照的像素色） | 留案例 | 案例 spec | §6.5.2 配色留案例 | 无 |
| 81 `PENUMBRA_OUTER` | 半影最外层原色 | 留案例 | 案例 spec | §6.5.2 配色留案例 | 无 |
| 84 `BALLS[2]` | 两颗投射体基色（一亮一暗便于辨认归属） | 留案例 | 案例 spec | §1.1 产品决策 | 无 |
| 87 `SEGMENTS` / 88 `RINGS` | 球经纬分段/环数（≈3 千面） | 留案例 | 数值留案例；生成算法在 `3d::geom::primitive::uv_sphere` | §6.5.2「5 万这个数字（分段数/环数）」留案例；§6.5.1 uv_sphere 算法下沉 | 无；面数变化只影响三角形计数读数 |
| 91 `AMBIENT` | 环境光系数（与 `SoftViewport` 默认 0.16 一致） | 留案例 | 案例装配点写 `set_ambient` | §1.1 场景级光照口径；值是案例口味。注意 `Light` 语义（强度/颜色/环境）归 toolkit `3d::light::sun` 方向，环境光数值留案例 | 无 |
| 93 `SUN_INTENSITY` | 太阳强度（`Light` 的 0..=10 口径） | 留案例 | 案例 `Light::sun(..)` | §6.5.1「太阳强度/颜色物理语义」归 toolkit；**数值**是案例决策，§1.1 反向约束 | 无 |
| 96 `PLANE_Y` | 阴影接收面/地面网格高度 | 留案例 | 案例 spec（场景布局） | §1.1 场景布局是产品决策；第二个应用接收面不一定是 y=0 | 低；与 `GROUND_Y`/抬升值配套，勿单独改 |
| 98 `GROUND_Y` | 地面网格实际高度（压网格线下 1 cm 防共面） | 留案例 | 案例 spec | §1.1 防共面调参，产品口味 | 低；改动可能引发网格线 z-fight |
| 100 `GROUND_HALF` | 地面半边长（米） | 留案例 | 案例 spec | §1.1 场景尺寸；第二个应用不会沿用 12 m | 无 |
| 102 `GROUND_CELLS` | 地面切块数（24 格） | 留案例 | 案例 spec；切块现状是绕开 SDK 近平面裁剪缺口（见 §2 G1） | §1.1「数量 → 留案例」；G1 补齐后可复核是否仍需这么多块 | 低；G1 落地前改小会整块地面消失（README §4 第一条） |
| 105 `LIFT_STEP` | 几何族层间抬升（防同深度层互相压制） | 留案例 | 案例 spec | §1.1 深度缓冲精度调参，产品口味 | 中；改小层间打架，改大看出浮空 |
| 107 `DECAL_LIFT` | 贴片相对地面抬升（米） | 留案例 | 案例 spec | §1.1 同上，防压网格线又防浮空 | 中；README §6 已注明贴地极限视角仍可能 z 抖 |
| 110 `SOFT_LAYERS` | 半影层数（8 层 = 8 级灰阶） | 留案例 | 数值留案例；分层算法下沉 toolkit 半影模块 | §6.5.2「数量」留案例；§1.1 第二个应用不会沿用 8 层 | 低；层数只涨三角形，不改变其它方案 |
| 112 `SUN_RADIUS_DEG` | 太阳视半径（度，放大到 9° 才看得清） | 留案例（数值）/ toolkit（参数槽） | toolkit 半影 builder 暴露 `radius_rad: f32`；案例 spec 给 9.0 | 双重判据：视半径是半影算法的物理参数（可下沉为形参），**取值**是案例放大口径（§1.1 反向约束：真实太阳 ≈0.27°） | 低 |
| 115 `DECAL_LEVELS` | 覆盖率量化档数（24 档） | 留案例 | 案例 spec；仅在 SDK 缺逐像素回调（§2 G2）期间作为临时补偿存在 | §1.1「数量」留案例；README §5.1 / §3 已注明 G2 落地后档数与档位阶梯一起消失 | 低；档数决定软影细腻度与 draw call 数 |
| 119 `MAP_HALF` / 120 `MAP_RES` / 121 `MAP_BIAS` | 单图覆盖半宽 / 分辨率 / 常量偏移（米） | 留案例（数值）/ toolkit（构造形参） | `ShadowMap::new(..)` 形参；案例 spec 给值 | §1.1 覆盖范围/分辨率是案例质量口径；bias 是深度偏移调参，第二个应用不会沿用 1 cm | 低；bias 改小 peter-panning/改大 acne，属画面调参 |
| 123 `NEAR_HALF` / 124 `NEAR_RES` / 125 `FAR_HALF` / 126 `FAR_RES` | 级联近/远图覆盖与分辨率 | 留案例（数值）/ toolkit（`CascadeMap` 形参） | 同上 | §1.1 级联划分是案例质量决策；§6.5.1 未把级联分辨率固化进库 | 低；改分辨率只影响近锐远粗的观感 |
| 128 `CASCADE_SPLIT` | 级联切换半径（米，到枢轴 XZ 距离） | 留案例（数值）/ toolkit（选图阈值形参） | `CascadeMap::coverage(..)` 形参 | §1.1 拆分阈值是产品口径；sun.rs 文档也注明 practical split 由应用给 λ | 低；交界位置观感 |
| 130 `DEPTH_HALF` | 光源空间沿光线深度半宽（米） | 留案例（数值）/ toolkit（`LightView` 形参） | `LightView::new(..)` 形参 | §1.1 光视锥范围由案例场景决定 | 无 |
| 134 `SUN_ELEV` / 135 `SUN_AZIM` | 开场仰角/方位（度；方位特意选相机左后方） | 留案例 | 案例 spec | §1.1 场景布局/机位决策；README §4 第二条：方位正对相机影子被球自挡 | 无 |
| 137 `SPIN_STEP_DEG` | 自转每帧方位推进（度） | 留案例 | 案例 spec | §1.1 交互速度是产品口味 | 无 |
| 140 `GRID_STYLE` | 网格样式装配（10 格 ×1 m + 轴色） | 留案例（数值）/ toolkit（类型与绘制） | 复用 `3d::render::grid::GridStyle` | §6.5.1 网格线生成下沉 toolkit；§6.5.2 格数/颜色留案例 | 无 |
| 144 `ORBIT_LIMITS` | 轨道相机边界（俯仰 ±1.45 rad、距离 3..24 m） | 留案例（数值）/ toolkit（类型） | 复用 `3d::camera::controller::OrbitLimits` | §6.5.1 相机导航下沉 toolkit；边界数值留案例 | 无 |
| 148–154 `PANEL_X/PANEL_W/PANEL_PAD/PANEL_LINE/PANEL_PX/PANEL_GAP` | 业务面板几何（pt）与面板间距 | 留案例 | `common::panel::Metrics::new(..)` 形参；数值留案例 | §6.5.2「读数块位置（12pt / 左上角）」「灯光行排版与删除按钮位置」留案例；§1.1 版式 | 无 |

### 1.2 类型与函数（main.rs 156–1392 行）

| 条目（行号 / 名） | 内容一句话 | 类别 | 目标落点 | 判据（条款 + 理由） | 非回归风险 |
|---|---|---|---|---|---|
| 159–168 `Scheme` 枚举 | 七种方案（Off/Planar/Penumbra/Map/Pcf/Pssm/Vsm） | 留案例 | 案例本体；是案例级开关集合 | §6.5.2「渲染管线下拉的选项文字」「选中集合本身」留案例；§2 第 8 条业务对象归案例 | 无；枚举顺序/文案/别名不动（见 §6） |
| 171–179 `Scheme::ALL` | 轮换顺序表 | 留案例 | 案例 | §1.1 交互顺序是产品决策 | 中；顺序一变，按键轮换与 README 对照表失守 |
| 181–191 `name()` | 方案中文名 | 留案例 | 案例 | §6.5.2 选项文字留案例 | 无 |
| 194–196 `is_map()` | 是否贴图族（要建光源空间深度图） | 留案例（标签）/ toolkit（分类可复用） | 案例包装；toolkit 阴影模块可提供等价 `family` 分类 | §1.1 算法分类可单测无 UI；但挂在案例枚举上的分派留案例 | 低 |
| 199–205 `layers()` | 几何族层数（Planar=1，Penumbra=SOFT_LAYERS） | 留案例（标签） | 案例 | §1.1 层数取值留案例（见 110） | 低 |
| 208–217 `map_note()` | 面板「贴图」一行口径说明文案 | 留案例 | 案例 | §6.5.2 选项文字/读数文案留案例 | 无 |
| 219–222 `next()` | 按 `ALL` 轮换下一方案 | 留案例 | 案例 | §1.1 交互逻辑 | 无 |
| 225–236 `from_env()` | `GEOM23_SCHEME` 环境变量解析（含别名 off/hard/soft/…） | 留案例 | 案例装配/验收钩子 | §1.1 案例自动化钩子；七个取值与别名是验收口径 | 中；别名表删一个会导致对应 `GEOM23_SCHEME` 跑不进指定方案 |
| 244–252 `ShadowLayer` | 一层投影阴影：顶点/法线/索引 + 颜色 + 抬升 + 成立标志；构造时定长、帧内改写 | toolkit | `3d::render::shadow::planar::Layer` | §1.1「生命周期语义：谁创建谁销毁、空集合行为」→ toolkit **数据层**，不是 UI 层；缓冲预分配与帧内复用是数据结构语义 | 低；下沉时保留「定长预分配、只改写内容」的口径，不每帧重建 |
| 261–269 `LightView` | 光源空间正交投影：center/right/up/forward/half/depth_half/res | toolkit | `3d::render::shadow::LightView` | §1.1 算法/数据：可单测、无 UI、无产品决策；**不是 SDK render**（任务硬约束：纯数学是 3D 语义，落 toolkit `3d`）。§2 第 7 条 `02` 可依赖 `core`/`render` | 低；投影公式逐位等价搬迁 |
| 272–296 `LightView::new` | 由指向光源方向 + 枢轴 + 覆盖/深度半宽 + 分辨率建正交框；退化基向量兜底 | toolkit | 同上 `LightView::new` | §1.1 算法；基向量退化兜底是正确性逻辑 | 低 |
| 299–306 `project` | 世界点 → (u, v, s)，u/v∈0..1，s 沿光线世界距离（米） | toolkit | 同上 `LightView::project` | §1.1 纯函数 | 低 |
| 309–319 `ground_point` | 贴图坐标 + 地面高度 → 沿光线与 y=plane_y 交点；平行地面返回 None | toolkit | 同上 `LightView::ground_point` | §1.1 纯函数；光平行地面的退化处理是正确性兜底 | 低 |
| 321–329 `texel` | (u,v) → texel 下标；越界 None | toolkit | 同上 `LightView::texel` | §1.1 纯函数 | 无 |
| 336–346 `ShadowMap` | 一张光源空间深度图：最近深度 + 一阶/二阶矩 + 方差模糊结果缓冲 | toolkit | `3d::render::shadow::ShadowMap` | §1.1 算法/数据 + 生命周期（缓冲谁建谁清、空 texel=+∞ 语义）→ toolkit 数据层；同 `LightView`，**不进 SDK render** | 低；缓冲组合同帧复用、切方案不重建的口径保留 |
| 349–360 `ShadowMap::new` | 分配 min_s / sum_s / sum_s2 / count / mean1 / mean2 | toolkit | 同上 `ShadowMap::new` | §1.1 数据层 | 无 |
| 363–392 `build` | 清空缓冲 + 逐三角把投射体写进光空间深度与矩，收尾算方差 | toolkit | 同上 `ShadowMap::build` | §1.1 算法；遍历 casters 的数据组装是数据层语义 | 低 |
| 395–440 `raster` | 重心坐标扫 texel，维护最近深度与一阶/二阶矩 | toolkit | 同上 `ShadowMap`（私有） | §1.1 纯 CPU 光空间光栅化，与屏幕空间 `soft` 是两条通路；不是第二份 `SoftRenderer` | 低 |
| 443–489 `finish_variance` | 矩 → 均值/方差，3×3 覆盖数加权模糊（VSM 半影来源） | toolkit | 同上 `ShadowMap`（私有） | §1.1 统计算法；空 texel 不拉成 NaN 是正确性兜底 | 低；**不得**在 toolkit 默认补最小方差钳制/light-bleed reduction（见 §6） |
| 492–526 `lit` | 按方案求覆盖率：hard / 3×3 PCF / Chebyshev；视锥外按受光 | toolkit | 同上 `ShadowMap::coverage(method, p)` | §1.1 采样算法；方法由案例以枚举/参数传入，toolkit 不持有「七种方案」开关 | 低；PCF 3×3 邻域、视锥外回落 1.0 的口径保留 |
| 529–535 `hard` | 单次比较：遮挡深度差超 bias 即阴影里 | toolkit | 同上（私有） | §1.1 算法；bias 由调用方传入 | 无 |
| 538–551 `chebyshev` | 切比雪夫不等式估受光比例；方差下限钳 1e-6 | toolkit | 同上（私有） | §1.1 统计算法；钳制值是数值兜底，留 toolkit 实现细节 | 低 |
| 558–562 `Decal` | 一档覆盖率贴片网格：位置/法线/索引累积缓冲 | toolkit | `3d::render::shadow::decal::DecalMesh` | §1.1 生命周期（贴片累积、按档清空）→ toolkit 数据层 | 低 |
| 565–569 `clear` | 清空一档贴片 | toolkit | 同上 `DecalMesh::clear` | §1.1 数据层 | 无 |
| 571–573 `triangle_count` | 该档三角形数 | toolkit | 同上 `DecalMesh::triangle_count` | §1.1 数据层计数 | 无 |
| 576–584 `push_quad` | 追加贴地四边形（法线朝上常量；索引绕序固定） | toolkit | 同上 `DecalMesh::push_quad` | §1.1 几何组装算法 | 低 |
| 590–594 `Caster` | 一个投射体：摊平网格 + 模型矩阵 + 基色 | toolkit | `3d::render::shadow::Caster<'a>`；网格视图**复用** SDK `render::soft::MeshView<'a>`，不另造摊平结构 | §1.1 数据层视图；`82` §1 已有 API 必须复用、不重造轮子；`MeshData` 已在 common，toolkit 只收切片视图 | 无 |
| 597–628 `ShadowDemo` | 案例本体：renderers/rig/perf/地面/投射体/层/图/贴片/方案/太阳状态/脏标记/读数字段 | 留案例 | 案例本体 | §1.1 案例是 SDK 用户与体检表；帧状态、句柄持有、事件态归案例 | 无 |
| 631–681 `new` | 装配：env 解析、球网格播两份、caster 摆放、缓冲预分配、首帧重建阴影 | 留案例 | 案例；其中阴影缓冲预分配下沉 toolkit 调用点 | §1.1 装配/场景摆放留案例；`82` §1.1 案例只调用不实现 | 低；caster 坐标/缩放是场景布局 |
| 684–686 `sun_dir` | 面板角度 → 指向太阳单位向量 | 留案例（调用点）/ toolkit（换算） | 复用 `common::scene::light::Light::direction_from` → `3d::light::sun::from_elevation_azimuth` | §6.5.1 太阳方位→方向归 toolkit；案例不重写角度数学 | 无 |
| 689–691 `active_layers` | 本帧几何族层数（方案层数 ∩ 已建层数） | 留案例 | 案例包装 `Scheme::layers` | §1.1 分派留案例 | 无 |
| 694–696 `pivot` | 阴影枢轴（两球中心附近的固定世界坐标） | 留案例 | 案例 spec | §1.1 场景布局坐标；第二个应用枢轴不同 | 无 |
| 699–713 `rebuild_shadow` | 脏标记分派：几何族投顶点 / 贴图族光栅化 + 生成贴片；切族时清空旧图与贴片 | 留案例（编排）/ toolkit（被调算法） | 案例持脏标记与分派；`rebuild_layers`/`rebuild_maps`/`rebuild_decals` 的算法下沉 | §1.1 谁创建谁销毁、帧内失效重建的生命周期语义归 toolkit 数据层；案例编排留案例 | 中；「切族清旧图/旧贴片」的口径必须保留，否则残留贴片叠到别的方案上 |
| 719–769 `rebuild_layers` | 几何族：分层抖动投影；层颜色在内外原色间线性插值；抬升按层递增；光近平行地面整层作废 | toolkit（算法主体）/ 留案例（参数与颜色） | `3d::render::shadow::planar::build_layers(..)` + `penumbra` 抖动基；案例传层数/半径/双原色/抬升步长 | §1.1 投影几何与抖动算法下沉；颜色、层数、抬升步长是案例口味（见 §1.1 常量行） | 中；退化兜底（`travel.y < -1e-3`、投影点非有限则整层无效）必须随算法下沉 |
| 772–789 `rebuild_maps` | 贴图族：按方案选 1~2 张光空间深度图；规格变了才重建 | toolkit（图管理）/ 留案例（规格选择） | `ShadowMap` / `CascadeMap` 构造与重建；near/far 规格留案例 | §1.1 缓冲生命周期（长度不符才重建）归 toolkit 数据层；覆盖/分辨率规格留案例 | 低 |
| 792–810 `lit_at` | 按方案求某点覆盖率：PSSM 按到枢轴 XZ 距离选近/远图，其余用唯一图；选图失败回落受光 | toolkit（查询）/ 留案例（选图规则参数） | `ShadowMap::coverage` / `CascadeMap::coverage`；split 阈值留案例 | §1.1 遮挡查询是算法；级联选图的距离阈值是案例口径 | 低；出界/缺图回落 1.0（按受光）的口径保留 |
| 816–869 `rebuild_decals` | 逐 texel 反求地面接收点 → 覆盖率 → 量化分档 → 拼四边形（角外扩 0.75 texel 防缝）；地面之外不铺 | toolkit（贴片生成）/ 留案例（档数/半宽/抬升/颜色） | `3d::render::shadow::decal::build_decals(view, lit_fn, plane_y, ground_half, levels)`；案例留 `DECAL_LEVELS`/`GROUND_HALF`/`DECAL_LIFT`/配色 | §1.1 算法下沉；档数与覆盖半宽是案例数量/布局（见 §1.1 常量行） | 中；0.75 texel 外扩防缝、coverage≤0.5/levels 跳过、level 下标减一的口径保留 |
| 872–883 `shadow_triangles` | 本帧阴影三角形数（面板读数） | 留案例（**待仲裁**） | 案例面板读数 | §1.1 读数不许案例自算（§88 §2.1 唯一出处表）；但阴影贴片/层是案例自有几何，SDK `SoftStats` 不含它们。建议：读数仍由案例几何计数提供，登记缺口待 `engine::stats` 接纳阴影几何口径；不就此下沉 | 低；只影响面板与日志数字 |
| 886–946 `apply_events` | 鼠标/键盘/指针丢失事件折进状态：返回按钮 → 方案行 → 自转行 → 画布拖拽；S/Space/R 键 | 留案例 | 案例 | §6.5.2「鼠标键位映射」「DEL 键语义」留案例；§1.1 交互归属案例 | 中；键位与命中顺序不动（见 §6） |
| 949–953 `hit_row` | 面板第 index 行命中（用上一帧排版几何） | 留案例 | 包装 `common::panel::Metrics::row_rect` | §1.1 版式命中；面板几何已在 common | 无 |
| 956–970 `rows` | 面板行：(标签, 值, 是否可点)；值取自本案例真实状态 | 留案例 | 案例 | §6.5.2 读数行文案/置灰策略留案例 | 无 |
| 973–1006 `draw_panel` | 性能面板 + 业务面板绘制；配色/行态交给 common::panel | 留案例 | 复用 `common::perf::PerfPanel` / `common::panel` | §6.5.2 面板排版留案例；common 件已是案例级脚手架 | 无 |
| 1010–1024 `start` | 装配点：建软视口、写底色/环境光/剔除、登记进表并选中 | 留案例 | 案例装配；SDK 侧只经 `SoftViewport` 公开 API | §2 第 7 条 demo 只消费；`82` §1.1 装配留案例 | 低；`Cull::None` 是本案例阴影翻面的必需设置（见 §6） |
| 1026–1190 `frame` | 帧循环：尺寸同步、事件、自转、脏标记重建、组灯/基色、取景绘件、实例 render、上屏、面板、返回钮、状态日志与验收采样 | 留案例 | 案例帧编排 | §1.1 帧阶段与装配留案例；其中取景绘件下沉 toolkit 调用点 | 中；出图顺序固定（见 §6） |
| 1199–1205 `Grips` | 取景借用结构：地面/层/层数/贴片/是否用贴片，解决 `&mut self` 借用冲突 | 留案例（参数形状）/ 可随绘件下沉 | 案例自由函数参数；若绘件下沉 toolkit，可改为 toolkit 上下文或保留案例调用点 | §1.1 这是借用组织方式，不是算法；当前自由函数写法有 README §4 踩坑记录，搬迁时保留借用口径 | 低 |
| 1208–1269 `draw_grips` | 地面 + 网格 + 贴片/层落笔（实例之前）；贴片按档 lerp 基色、抬升；几何族层环境光 1.0 + 空灯出原色 | toolkit（地面/网格/贴片/层绘制件）/ 留案例（顺序、颜色、抬升、光照口径） | 地面走 `3d::geom::primitive::plane`；网格走 `3d::render::grid::draw`；贴片/层走 toolkit shadow 绘件；案例保留绘制顺序与原色口径 | §6.5.1 网格生成下沉；§1.1 算法下沉；颜色/抬升/环境光口径留案例 | **高**：绘制顺序、几何族不吃光照的口径、抬升值都不能改（见 §6） |
| 1282–1307 `ground_data` | 朝上地面按 cells×cells 切块（2·cells² 三角）；切块是绕开 soft 无近平面裁剪的现状 | toolkit | `3d::geom::primitive::plane(half: f32, cells: u32, y: f32) -> Mesh`（对齐 `uv_sphere` 口径） | §1.1 几何生成算法/数据，可单测无 UI；README 1273 行缺口注释已点名；§6.5.1 图元生成归 toolkit `geom::primitive` | 低；G1（近平面裁剪）落地前切块数不能减 |
| 1310–1331 `shadow_layers` | 按投射体顶点总数预分配几何族各层缓冲，索引按块偏移拼一次 | toolkit | `3d::render::shadow::planar::build_layers` 的预分配部分 | §1.1 生命周期语义（定长缓冲、帧内改写、索引偏移拼装）→ toolkit 数据层 | 低；预分配口径保留 |
| 1334–1343 `project_onto_plane` | 世界点沿光线行进方向打到 y=plane_y；光上行/交点非有限/反向返回 None | toolkit | `3d::render::shadow::planar::project_onto_plane` | §1.1 纯投影几何；退化兜底是正确性逻辑 | 低 |
| 1346–1351 `jitter_basis` | 垂直于 light 的一对单位向量（抖动基） | toolkit | `3d::render::shadow::penumbra::basis` | §1.1 纯向量几何 | 低 |
| 1354–1362 `jitter` | 把指向光源方向在锥面内转 angle 弧度、方位 phi；退化归一化兜底 | toolkit | `3d::render::shadow::penumbra::jitter` | §1.1 纯向量几何 | 低 |
| 1365–1367 `model_matrix` | 等比缩放 + 平移的模型矩阵薄包装 | 不进库（删除包装，直调 SDK） | 案例直调 `Mat4::from_trs(translation, Quat::IDENTITY, Vec3::splat(scale))` | §1 同一换算只允许一处；`geometry` 案例已收口到直调（其 README 分片记录），`render/geom23_render` 仍有同款薄包装，属第二来源。本案例不新增 helper | 无 |
| 1370–1373 `wrap_deg` | 方位角折回 0..360（面板不出现 480°） | 留案例（**待仲裁**） | 当前仅 shadow 一处；不进 common | common 判据：≥2 案例才进；`82` §1 单位/格式换算只一处，但 core 依赖表为空（`02` §2 第 4 条），不为此往 core 加。待第二个案例出现方位角显示再提 `common::scene::light` | 无 |
| 1376–1386 `scheme_code` | 方案 → 状态签名 u8 编码（控制台去重日志用） | 留案例 | 案例调试/验收 | §1.1 案例诊断逻辑；不对外 | 无 |
| 1389–1391 `panel_metrics` | 业务面板几何包装（顶边由性能面板底边算） | 留案例 | 包装 `common::panel::Metrics::new` | §1.1 版式 | 无 |
| 1393–1415 `main` | `EngineConfig` 装配（标题/尺寸/3D 视口/帧数/呈现模式）+ runner 启动 + 平台跳过开窗分支 | 留案例 | 案例入口 | §1.1 案例装配；`02` §2 第 7 条 demo 只消费 engine/SDK | 无 |

---

## 2. SDK 侧单独一节：真实缺口与 API 建议

> 归属原则：SDK 只收内核/平台/光栅基础能力；阴影的**算法与 3D 语义**归 toolkit（见 §3）。下列四条才是 `geom23-render::soft` 自身的缺口，对应 README §5 缺口 1/2/3。README §5 缺口 4/5 不在 SDK。

### G1 近平面裁剪（对应 README §5.2；`soft/mod.rs` 已知简化 1）

- 现状：`draw_mesh_lit`（mod.rs 387–390）、`draw_line3` 投影（646–648）、`draw_triangle` 退化检查（442–449）中，任一顶点 `w ≤ W_EPSILON` 就**整三角形/整条线段丢弃**；地面必须靠切块绕开（main.rs 102/1282，README §4 第一条）。
- 期望 API 签名（落点 `geom23-render::soft`，可新文件 `soft/clip.rs`）：
  - `fn clip_near(verts: [ScreenVertex; 3], near_w: f32) -> Option<Vec<ScreenVertex>>`（Sutherland–Hodgman 对近平面裁剪，返回裁剪后凸多边形顶点；退化返回 None）；
  - 或在 `SoftRenderer::draw_mesh_lit` 内先裁剪再逐边调用 `draw_triangle`，线段走 `draw_line2d` 重投影。
- 落哪个 crate::module：`geom23-render::soft`（`render/src/soft/mod.rs` / `soft/clip.rs`）。
- 已通过案例行为是否改变：**视锥内三角形逐位不变**；跨近平面三角形由「整丢」变「裁剪后填充」，属补齐已知简化。现有钉住等价性的单测（单灯白光逐位相同、reverse-Z、cull 两绕序）必须仍绿。
- 是否属「改 SDK 既有语义」：**否**。`soft/mod.rs` 已知简化 1 明文把这条列为有意为之的限制，不是被规格钉死的行为；补齐后要按 `84` §5 同步 mod.rs 头注释的已知简化清单。
- 影响案例：shadow（地面切块）、geometry / geom23-demo-win（贴地视角缺块）。

### G2 逐像素着色回调 / 片段级钩子（对应 README §5.1）

- 现状：着色入口只有「整块网格 + 一个基色」，顶点 Gouraud 插值（mod.rs 359–416、483–489）；没有逐像素回调，也没有后处理 pass。贴图族只能把覆盖率量化成贴片（main.rs 29–37、115、816–869）。
- 期望 API 签名（落点 `geom23-render::soft`），二选一或并存：
  - 顶点/片段回调重载：`pub fn draw_mesh_lit_shaded(&mut self, mesh: &MeshView, model: &Mat4, vp: &Mat4, ambient: f32, lights: &[DirLight], base: Color, fragment: &dyn Fn(Fragment<'_>) -> Color)`，其中 `Fragment { pos: Vec3, normal: Vec3, bary: (f32,f32,f32), uv: Option<Vec2> }`；
  - 或后处理 pass：`pub fn apply_pass(&mut self, pass: &dyn Fn(&SoftTarget, x: u32, y: u32) -> Color)`。
- 落哪个 crate::module：`geom23-render::soft`。
- 已通过案例行为是否改变：**不改变**。纯新增重载/pass，`draw_mesh_lit` 既有签名与像素路径保留；现有 14 条单测不回归。
- 是否属「改 SDK 既有语义」：**否**（纯新增能力）。
- 说明：这是消除案例 `DECAL_LEVELS` 档位量化与「一档一个 draw call」临时补偿的前提（README §5.1、§3）；回调落地前，贴片口径继续留在案例。

### G3 alpha 混合（对应 README §5.3）

- 现状：`draw_triangle` 写死 `pack(Color::rgba(r, g, b, 255))`（mod.rs 489），无混合；半影只能靠「错位 + 变色」叠画，不能真半透明叠加。
- 期望 API 签名（落点 `geom23-render::soft`）：
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub enum BlendMode { Opaque, Alpha }`；
  - `pub fn set_blend(&mut self, blend: BlendMode)`（与现有 `set_depth_write` 同位置、同生命周期）；混合公式按 `02` §5 egui 预乘口径预留，第一版可做标准 alpha over。
- 落哪个 crate::module：`geom23-render::soft`。
- 已通过案例行为是否改变：**不透明路径逐位不变**。默认 `Opaque`，现有钉住「单灯白光逐位相同」的单测继续成立；只有显式切到 `Alpha` 的调用点走混合。
- 是否属「改 SDK 既有语义」：**否**（新增状态开关）。
- 说明：与 G2 配合后，贴图族/半影可改逐像素半透明叠加；当前贴片方案不改。

### G4 光源空间投影 / 深度图工具 —— **不在 SDK**

- README §5.4 列的 `LightView`、深度图光栅化属 3D 阴影语义，按任务口径与 `82` §1.1 三类表，落 **toolkit `geom23-3d::render::shadow`**，SDK `render` 不收（理由见 §3 边界）。SDK 侧无动作。

### G5 遮挡查询 API —— **不在 SDK**

- README §5.5「这一点在不在影里」是 toolkit 阴影层对外查询：`coverage(point) -> f32` / `is_occluded(point) -> bool`，落 §3 的 `ShadowMap` / `CascadeMap`。SDK 不提供遮挡查询原语。

### SDK 侧明确**不做**的事

- 不在 `render::soft` 里内置阴影算法（planar/penumbra/PCF/VSM 等）：那是 3D 算法，归 toolkit；`soft` 只收世界空间顶点 + 矩阵，吐像素（mod.rs 边界 9–12 行）。
- 不改 `draw_mesh_lit` 既有签名、不改 reverse-Z 深度约定、不改 cull 两绕序语义（`82` §1.1「不允许为了让案例跑通而修改 SDK 既有语义」）。
- 不为阴影案例新增第三方依赖或新 crate（`82` §3、`02` §3）。

---

## 3. toolkit 侧单独一节：模块切分与边界

### 3.1 建议新增模块：`geom23-3d::render::shadow`

文件级切分（挂在现有 `3D/src/render/mod.rs` 下，与 `grid.rs` / `outline.rs` / `bounds.rs` 同级）：

```text
3D/src/render/shadow/
  mod.rs      模块边界、类型再导出
  planar.rs   平面投影阴影 + 分层半影（LightView 正交框？见下）
  map.rs      光源空间深度图：最近深度 + 矩 + PCF / Chebyshev + 级联
  decal.rs    覆盖率贴片网格累积与生成
```

> 落点备选：`3d::light::shadow`（阴影挂在灯模块下）。本报告倾向 `3d::render::shadow`，理由：现有 `render/` 已放「不进场景树也要画」的网格/描边/包围盒三条通路，贴片/层同属取景绘件；`light/mod.rs` 现状只收灯本体语义与方向换算。**此点标待仲裁**，由 toolkit owner 定目录，类型与签名不变。

#### 3.1.1 对外类型与函数签名

**`LightView`（光空间正交投影）**

```rust
pub struct LightView {
    center: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    half: f32,
    depth_half: f32,
    res: u32,
}

impl LightView {
    /// dir_toward_light: 从表面指向光源的单位向量；center: 正交框枢轴；
    /// half: 覆盖半宽（米）；depth_half: 沿光线深度半宽（米）；res: 贴图分辨率。
    pub fn new(dir_toward_light: Vec3, center: Vec3, half: f32, depth_half: f32, res: u32) -> Self;
    /// 世界点 → (u, v, s)；u/v∈0..1，s 沿光线行进方向世界距离（米）。
    pub fn project(&self, p: Vec3) -> (f32, f32, f32);
    /// 贴图坐标 + 地面高度 → 沿光线与 y=plane_y 交点；光平行地面返回 None。
    pub fn ground_point(&self, u: f32, v: f32, plane_y: f32) -> Option<Vec3>;
    /// (u, v) → texel 下标；越界 None。
    pub fn texel(&self, u: f32, v: f32) -> Option<usize>;
    pub fn resolution(&self) -> u32;
}
```

**`Caster<'a>`（投射体视图）**

```rust
/// 网格视图复用 SDK `render::soft::MeshView<'a>`，不另造摊平结构。
pub struct Caster<'a> {
    pub mesh: geom23_render::soft::MeshView<'a>,
    pub model: Mat4,
    pub color: Color,
}
```

**`ShadowMap`（单张光空间深度图）**

```rust
#[derive(Clone, Copy, Debug)]
pub enum ShadowSample { Hard, Pcf, Chebyshev }

pub struct ShadowMap { /* view, min_s, sum_s, sum_s2, count, mean1, mean2 */ }

impl ShadowMap {
    pub fn new(dir: Vec3, center: Vec3, half: f32, depth_half: f32, res: u32) -> Self;
    /// 清空缓冲 + 逐三角写深度与矩 + 收尾方差模糊。
    pub fn build(&mut self, casters: &[Caster<'_>]);
    /// 某点覆盖率：1.0=受光，0.0=全遮挡；视锥外/缺 texel 回落 1.0。
    pub fn coverage(&self, method: ShadowSample, p: Vec3) -> f32;
}
// hard / pcf / chebyshev / finish_variance / raster 保持私有。
```

**级联（PSSM）**

```rust
pub struct CascadeMap {
    near: ShadowMap,
    far: ShadowMap,
    split: f32, // 到枢轴 XZ 距离阈值（米），由案例给
}

impl CascadeMap {
    pub fn new(near: ShadowMap, far: ShadowMap, split: f32) -> Self;
    /// 按枢轴 XZ 距离选近/远图；缺图回落受光。两图内部均走 PCF 口径。
    pub fn coverage(&self, pivot: Vec3, p: Vec3) -> f32;
}
```

**平面投影 + 分层半影（planar / penumbra）**

```rust
pub struct Layer {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub color: Color,
    pub lift: f32,
    pub valid: bool,
}

/// 沿光线行进方向打到 y=plane_y；光上行/交点非有限/反向返回 None。
pub fn project_onto_plane(p: Vec3, travel: Vec3, plane_y: f32) -> Option<Vec3>;

/// 垂直于 light 的一对单位向量（抖动基）。
pub fn jitter_basis(light: Vec3) -> (Vec3, Vec3);
/// 在锥面内转 angle 弧度、方位 phi；退化归一化兜底。
pub fn jitter(light: Vec3, u: Vec3, v: Vec3, angle: f32, phi: f32) -> Vec3;

/// 预分配并填充分层投影；count=层数、radius_rad=太阳视半径、
/// lift_step=层间抬升、colors=(内层原色, 外层原色) 均由案例给。
pub fn build_layers(
    casters: &[Caster<'_>],
    light: Vec3,
    count: usize,
    radius_rad: f32,
    plane_y: f32,
    lift_step: f32,
    colors: [Color; 2],
) -> Vec<Layer>;
```

**贴片（decal）**

```rust
#[derive(Default)]
pub struct DecalMesh { /* positions, normals, indices */ }

impl DecalMesh {
    pub fn clear(&mut self);
    pub fn triangle_count(&self) -> usize;
    pub fn push_quad(&mut self, corners: [Vec3; 4]);
}

/// 逐 texel 反求地面接收点 → 调 lit_fn 求覆盖率 → 分档 → 拼四边形；
/// ground_half 之外不铺；levels=量化档数（案例给）。
pub fn build_decals(
    view: &LightView,
    lit_fn: &dyn Fn(Vec3) -> f32,
    plane_y: f32,
    ground_half: f32,
    levels: usize,
) -> Vec<DecalMesh>;
```

**图元补全：平面**

```rust
// 3d::geom::primitive（与 uv_sphere 同模块）
/// 朝上平面，half=半边长（米），cells=切块数，y=高度；返回 toolkit Mesh。
pub fn plane(half: f32, cells: u32, y: f32) -> Mesh;
```

### 3.2 与既有 toolkit / SDK 件的边界（不许另写一份）

| 既有件 | 归属 | shadow 模块必须复用的部分 | 不许做的事 |
|---|---|---|---|
| `3d::render::grid::{GridStyle, draw}` | toolkit | 地面网格线绘制与世界空间端点 | 不在 shadow 模块重算网格线端点 / 投影 / 深度（`grid.rs` 边界：投影光栅全委托 `soft`） |
| `3d::light::sun::from_elevation_azimuth` | toolkit | 仰角/方位 → 光线传播方向（含退化兜底） | 不第二份角度→方向换算；shadow 模块只收方向向量 |
| `3d::geom::primitive::uv_sphere` / `Mesh` | toolkit | 球体生成与 `Mesh` 摊平接口 | 不重写球生成；`Caster` 只借 `MeshView` 切片 |
| `render::soft::{SoftRenderer, MeshView, DirLight, draw_mesh_lit, draw_line3}` | SDK | 屏幕空间光栅、灯光、网格视图、深度/剔除通路 | 不在 toolkit 复制一份屏幕软光栅；光空间深度缓冲是 shadow 自有数据，不伪装成第二份 `SoftRenderer` |
| `3d::render::outline` | toolkit | 描边壳（本案例未用） | 不混用描边外扩口径做阴影 |
| `3d::light::gizmo` | toolkit | 太阳方向标记（本案例未用） | 不在 shadow 内重画太阳标记 |

### 3.3 边界判据备忘

- toolkit 件只收**算法/数据/生命周期**：投影、深度图、矩与方差、贴片累积、层缓冲；不固化案例色值、档数、分辨率、覆盖半宽、偏移（`82` §1.1 反向约束：第二个应用也会用这个值吗）。
- `ShadowMap` 缓冲的创建/清空/帧内复用属数据层生命周期（`82` §1.1 第三类），落 toolkit；不落到任何 UI 层。
- 依赖方向：`geom23-3d` 可 `use geom23-core` / `geom23-render`（`02` §1 crate 依赖表）；shadow 模块不反向依赖 demo，不引入三方库。

---

## 4. common 侧单独一节

### 4.1 已在 common 且本案例继续复用（不重复建设）

| common 件 | 本案例用途 | 判据 |
|---|---|---|
| `common::theme` | 面板/标签/值/弱色/聚焦色 | geometry、hello_window、geom23-demo-win 共用（common README B13-7） |
| `common::panel` | 面板 `Metrics` / `Colors` / `RowState` / `draw_bg` / `draw_row` | geometry、hello_window、geom23-demo-win 共用（B13-3） |
| `common::nav` | `< BACK` 命中/绘制/退出 | 三个有窗口案例共用（B13-8） |
| `common::perf::PerfPanel` | 左上角性能面板 | 三案例共用（B13-9） |
| `common::scene::camera::{orbit, CameraRig}` | 轨道相机 rig | geometry、geom23-demo-win 共用（B13-5） |
| `common::scene::light::Light` | 太阳参数与 `DirLight` 唯一构造 | geometry、geom23-demo-win 共用（B13-5） |
| `common::scene::model::{sphere, MeshData}` | 球生成 + 摊平数据/视图 | geometry、geom23-demo-win 共用（B13-5） |

### 4.2 不进 common 的项（只被 shadow 用）

- 阴影算法全部（`LightView` / `ShadowMap` / `Layer` / `DecalMesh` / 投影与抖动）：落 toolkit，不是 common（§3）。
- `Scheme` 枚举、方案文案、轮换顺序、`GEOM23_SCHEME/SPIN/FRAMES/SHOT` 钩子：案例级。
- 面板六行（方案/自转/贴图/阴影三角/球三角/太阳）与置灰状态：案例级。
- 键位映射（S / Space / R）：§6.5.2 留案例。
- 状态签名编码 `scheme_code`、帧 2/60 验收采样日志：案例诊断。

### 4.3 候选与待仲裁

| 条目 | 现状 | 建议 | 判据 |
|---|---|---|---|
| `wrap_deg(deg) -> f32`（方位角 0..360 归一化） | 仅 shadow 一处（main.rs 1370） | **暂不进 common**；待 geometry/render 案例也出现方位角显示，再提 `common::scene::light` | common 判据 ≥2 案例；`82` §1 换算只一处，但不为此往 core 加（core 依赖表为空，`02` §2 第 4 条） |
| `model_matrix` 薄包装 | shadow、geom23-demo-win 各一份；geometry 已收口直调 | 不进 common；案例直调 `Mat4::from_trs`；render 案例同款建议另批收口 | `82` §1 同一换算只一处；薄包装是第二来源 |
| 地面平面生成器 `plane(half, cells, y)` | 仅 shadow 需要 | 落 toolkit `3d::geom::primitive`（§3.1），**不落 common** | §1.1 几何生成是算法/数据；common 只放案例级脚手架，不放算法 |

### 4.4 本案例不新增 common 文件

按 common 判据，shadow 没有产出「另一个案例也要」的共用脚手架；`examples/common/` 本轮不新增文件、不改既有件。

---

## 5. 留案例一节：必须留在 `mod spec` 的业务常量

> 口径：下列常量全部留在案例顶部业务块（`82` §1.1「业务常量集中一处」），不下沉 SDK/toolkit；toolkit 件只通过形参接收其中的数值。

### 5.1 配色（产品口味，§6.5.2）

| 常量 | 值/口径 | 判定理由 |
|---|---|---|
| `GRID` / `AXIS_X` / `AXIS_Z` | 网格普通线 + 两中线轴色 | §6.5.2 网格颜色留案例 |
| `GROUND` | 地面基色 | 案例材质色，第二应用不沿用 |
| `SHADOW_ALBEDO` | 贴片最深档地面基色 | 案例材质口味 |
| `PLANAR_COLOR` / `PENUMBRA_OUTER` | 几何族阴影原色 | 案例配色 |
| `BALLS[2]` | 投射体基色（一亮一暗） | 案例配色 |
| 主题别名 `BG/PANEL_BG/…` | 引自 `common::theme` | 别名留案例，色值归 theme |

### 5.2 数量与分辨率（案例质量口径，§1.1 版式/数量）

| 常量 | 判定 | 备注 |
|---|---|---|
| `SEGMENTS` / `RINGS` | 留案例 | §6.5.2 分段/环数；算法在 `uv_sphere` |
| `SOFT_LAYERS` | 留案例 | 半影层数；分层算法下沉 toolkit |
| `DECAL_LEVELS` | 留案例 | 量化档数；G2（逐像素回调）落地后可整体退役 |
| `MAP_HALF` / `MAP_RES` / `MAP_BIAS` | 留案例（数值）/ toolkit 形参 | 覆盖/分辨率/偏移是案例质量调参 |
| `NEAR_HALF` / `NEAR_RES` / `FAR_HALF` / `FAR_RES` | 留案例（数值）/ toolkit 形参 | 级联划分口径 |
| `CASCADE_SPLIT` | 留案例（数值）/ toolkit 形参 | 级联选图阈值 |
| `DEPTH_HALF` | 留案例（数值）/ toolkit 形参 | 光视锥深度范围 |
| `GROUND_HALF` / `GROUND_CELLS` | 留案例 | 场景尺寸；切块数绕开 G1，G1 落地后复核 |

### 5.3 场景布局与光照口径（产品决策）

| 常量 | 判定理由 |
|---|---|
| `PLANE_Y` / `GROUND_Y` | 接收面与网格高度，场景布局 |
| `LIFT_STEP` / `DECAL_LIFT` | 防共面/防浮空抬升，深度精度调参；配套使用，勿单改 |
| `AMBIENT` / `SUN_INTENSITY` | 场景环境光与太阳强度数值；光语义归 toolkit，数值留案例 |
| `SUN_ELEV` / `SUN_AZIM` | 开场太阳位置；方位为影子可见而选（README §4 第二条） |
| `SPIN_STEP_DEG` | 自转速度，交互口味 |
| `pivot`（694–696） | 阴影枢轴世界坐标，场景布局 |
| `SUN_RADIUS_DEG` | 取值 9° 留案例；视半径作为 toolkit 半影形参（真实太阳 ≈0.27°） |

### 5.4 版式与键位（§6.5.2）

| 常量/项 | 判定理由 |
|---|---|
| `PANEL_X/PANEL_W/PANEL_PAD/PANEL_LINE/PANEL_PX/PANEL_GAP` | 面板 pt 几何与留白，版式 |
| `GRID_STYLE` / `ORBIT_LIMITS` | 类型在 toolkit，格数/边界数值留案例 |
| `Scheme` 全系列（`ALL`/`name`/`map_note`/`from_env`/`next`） | 案例开关、选项文字、环境别名 |
| 键位 `S` / `Space` / `R` | §6.5.2 键位映射留案例 |
| `GEOM23_SCHEME/SPIN/FRAMES/SHOT` 解析 | 案例自动化验收钩子 |

### 5.5 逐个判：`DECAL_LEVELS` 与 `MAP_RES` 是算法参数还是产品口味

- `DECAL_LEVELS`：**产品/质量数量**。它不是阴影算法的固有参数（真实逐像素采样无档数概念），只是 SDK 缺逐像素回调时的离散补偿（README §5.1、§3）。判留案例；G2 落地后随贴片方案一起退役。
- `MAP_RES`（及近/远图分辨率）：**产品质量口径**。分辨率决定 texel 阶梯与 fill rate，是案例在「清晰度 vs 帧率」上的取舍；算法本身不绑定 256/320/128。判留案例数值，toolkit 构造接收形参。
- `MAP_BIAS`：**产品调参**（深度偏移防 acne / peter-panning），随场景尺寸调；留案例数值。
- `DEPTH_HALF`：**光视锥范围**，形式上是算法视锥参数，取值由案例场景包围盒决定；按形参下沉、取值留案例。
- `SUN_RADIUS_DEG`：**半影物理参数 + 案例放大口径**；形参下沉、取值留案例（见 5.3）。

---

## 6. 风险与不建议动的项（七种方案可切换 + 画面不回归）

### 6.1 可切换性红线

1. **`Scheme` 枚举、`ALL` 顺序、中文名、`from_env` 别名表不动**。搬迁后案例仍是七种方案的持有者；toolkit 只按传入的采样方法/层数量工作。验收：`GEOM23_SCHEME` 七个取值（`off/planar/penumbra/map/pcf/pssm/vsm` 及别名）都能启动，`S` 键与面板「方案」行按 `ALL` 顺序轮换。
2. **切族清空口径保留**：`rebuild_shadow` 在贴图族 ↔ 几何族切换时必须清空旧 `maps` 与旧 `decals`（main.rs 707–712）；否则上一族的贴片/深度图残留叠到新方案上。
3. **方案分派标签不外移**：`is_map()` / `layers()` 的语义留在案例枚举；toolkit 不持有「七种方案」开关集合。

### 6.2 画面不回归红线

4. **绘制顺序固定**：地面 → 网格 → 贴片（贴图族）/ 层（几何族）→ 实例球。取景绘件必须在实例 `render()` 之前落笔（README §2、main.rs 1064–1088）；顺序乱了球遮不住贴片/层。
5. **几何族阴影不吃光照**：层绘制用 `ambient=1.0` + 空灯表，出来的就是 `layer.color` 原色（main.rs 1250–1268）；不得改成走 `draw_mesh_lit` 带灯着色，否则 Planar/Penumbra 颜色回归。
6. **`Cull::None` 保留**：投影后多边形朝向可能翻面，案例装配点显式 `set_cull(Cull::None)`（main.rs 1016）；不得回到默认背面剔除。
7. **抬升值不动**：`LIFT_STEP` / `DECAL_LIFT` 是防共面打架的现行口径；改动会引发层间压制或贴片浮空（README §6）。
8. **算法公式逐位等价搬迁**：PCF 固定 3×3 邻域、Chebyshev 方差下限 1e-6、视锥外/缺 texel 回落受光 1.0、贴片角外扩 0.75 texel、coverage 阈值 `0.5/levels` 与 level 下标减一——这些口径随代码下沉，不在 toolkit 里「顺手优化」。
9. **VSM 漏光保留**：不补 light-bleed reduction（多级矩 / 最小方差钳制）。漏光是本案例 Vsm 方案的教具价值（README §6、§0 表）；加钳制会改变 Vsm 基线画面。
10. **texel 阶梯是可见特征**：`map` 的最近邻硬边 + texel 级阶梯是方案存在的意义（README §0、§3）；下沉后不得改双线性过滤或平滑掉阶梯。

### 6.3 SDK 改动红线（`82` §1.1 既有语义禁区）

11. **新增能力必须 additive**：G1 近平面裁剪、G2 逐像素回调、G3 alpha 混合一律以新重载/新状态开关落地；`draw_mesh_lit` 既有签名、reverse-Z 深度约定、cull 两绕序、单灯白光逐位等价测试不得改。
12. **不改 SDK 既有行为来迁就案例**：若某阴影效果需要松动 SDK 规格（如改深度约定、改剔除默认），按 §1.1 提单，不反向改 SDK。
13. **硬约束**：不新增第三方依赖、不开新 crate、不复制 SDK 已有能力（grid / sun / uv_sphere / soft 通路 / MeshView）再改一份。

### 6.4 不建议本轮动的项

- `common::scene` 场景树 / 材质 / 纹理那套（`node.rs` / `material.rs` / `texture.rs`）：与本案例无关，`02` §2 第 8 条冻结裁定不动。
- `perf.rs` 行集：读数行集由 `engine::stats::TelemetryView` 决定，common 只排版；本案例不扩行集。
- 验收采样（帧 2/60 三点像素 + 状态日志）：留案例诊断，不下沉。
- `render/geom23_render` 的同款 `model_matrix` 薄包装：属第二来源，建议另批收口，不在 shadow 改动范围内连带修改。

---

## 7. 待仲裁项汇总

| # | 项 | 现状 | 待仲裁点 |
|---|---|---|---|
| A1 | `ShadowMap` / `LightView` 模块目录 | 建议 `3d::render::shadow`，备选 `3d::light::shadow` | toolkit owner 定目录；类型与签名不变（§3.1） |
| A2 | `shadow_triangles` 读数出处 | 案例自有几何计数，SDK `SoftStats` 不含贴片/层 | 按 §88 §2.1 读数唯一出处表，是否由 `engine::stats` 接纳阴影几何口径；当前留案例 |
| A3 | `wrap_deg` 落点 | 仅 shadow 一处 | 第二个案例出现方位角显示前不进 common；是否进 core math 待裁（core 依赖表为空） |
| A4 | G2 逐像素回调形状 | 回调重载 vs 后处理 pass | SDK owner 定 API 形状；两条都能消除贴片量化补偿 |
| A5 | G3 混合公式口径 | 第一版标准 alpha over；预乘口径参考 `02` §5 egui 隔离节 | SDK owner 定混合模式枚举与公式 |

## 8. 与 README §5 缺口清单的归属映射

| README §5 缺口 | 归属 | 落点 | 处置 |
|---|---|---|---|
| 1. 无阴影能力、无逐像素回调 | SDK G2 | `geom23-render::soft` 片段回调 / 后处理 pass | 提单新增；落地前贴片与 `DECAL_LEVELS` 继续留案例 |
| 2. 无近平面裁剪 | SDK G1 | `geom23-render::soft` 近平面裁剪 | 提单补齐；落地前 `GROUND_CELLS` 切块继续留案例 |
| 3. `draw_triangle` 无 alpha 混合 | SDK G3 | `geom23-render::soft` 混合状态 | 提单新增；不透明路径行为不变 |
| 4. 无光源空间投影 / 深度图工具 | toolkit | `3d::render::shadow`（`LightView` / `ShadowMap` / `CascadeMap` / planar / decal） | 按 §3.1 签名收编；案例只留参数与调用点 |
| 5. 无遮挡查询 API | toolkit | `3d::render::shadow` 的 `coverage` / `is_occluded` 查询 | 随 §3 模块一并落地 |

## 9. 搬迁后案例侧留什么（可执行口径）

- 案例保留：`mod spec` 全部常量（§5）、`Scheme` 开关与文案、事件/键位、面板行与读数、帧编排与装配、env 钩子、验收日志。
- 案例调用点：`ShadowMap::new/build/coverage`、`CascadeMap::new/coverage`、`build_layers`、`build_decals`、`project_onto_plane`、`plane(half, cells, y)`；传入案例 spec 的数值。
- 搬迁验收：`cargo build -p geom23-demo-win --example shadow` 通过；`GEOM23_SCHEME` 七个取值均可跑；`S` 键七种方案轮换；帧 2/60 采样像素与搬迁前基线一致（七方案各留一份 PPM 比对）。
