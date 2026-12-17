# shadow_Lightmap 案例只读归属检查清单

- 检查对象：`03_geom23_demo\demo_win\examples\shadow_Lightmap\main.rs`（快照 1629 行 / 62.1 KB）。
- 检查性质：**只读**。本会话未改写 `shadow_Lightmap\` 内任何源码/脚本/位图；目录正被另一会话实时改写（行数与产物在检查期间持续变动），本清单按读到的 1629 行快照归属，行号以该快照为准。产物处置建议见 §7。本报告是 `.check\` 下唯一新增物。
- 判据出处（与上一份 `shadow_归属清单.md` 同一套）：
  - `82_功能实现边界.md` §1（落位优先 SDK → toolkit → demo）、§1.1（三类判据表：算法/数据 → sdk/toolkit；版式/文案/数量 → 留案例进业务常量块；生命周期语义 → toolkit 数据层；反向约束「第二个应用也会用这个值吗」）、§6.5.1（已定下沉清单）、§6.5.2（已定留案例清单）。
  - `04_架构与依赖规则.md` §2 第 7 条（`03 → 02 → 01` 单向，demo 只消费）、§2 第 8 条（业务对象归属裁定）。
  - 一级判据：「换个应用还要不要」——要 → 下沉；只有本案例要 → 留案例。
  - `common` 判据：被**两个及以上案例**共用才进；只被 shadow_Lightmap 用的不进 common。
  - 硬约束（`82` §3、`02` §3）：不新增第三方依赖、不开新 crate、不复制 SDK 已有能力再改一份。
- 本轮新核对的现状（已读源码确认）：
  - 上一轮收编结果已落地：toolkit `3d::render::shadow` 导出 `Coverage` / `DecalSet` / `MapSpec` / `ShadowCaster` / `ShadowMap` / `ShadowMaps` / `PlanarShadow` / `PlanarLayer`；`3d::geom::primitive::plane(half, cells, y)` 已存在；SDK `core::math::wrap_deg` 已存在。
  - 本案例 42–54 行 use 清单：`ShadowCaster/MapSpec/SINGLE_MAP/DecalSet/ShadowMaps` 确为消费新库（见 §1.2、§8 复用核对）；同时在本地另抄了一批求交/采样/投影/颜色换算（§6 第二份清单）。
  - SDK `render::soft::DirLight` 已有 `diffuse_irradiance(normal, visibility) -> [f32;3]` 与 `irradiance(normal, visibility, ambient) -> [f32;3]`（soft/mod.rs 261–290），文档明文：离线烘焙把 `visibility` 换成自己算的可见比例即可与实时逐项同式。
  - SDK `core::math::Ray` 已有 `intersects_sphere(center, radius) -> Option<f32>`、`intersects_plane(&Plane) -> Option<f32>`（ray.rs 107–135）；`core::math::Color` / `Rgba` 有线性→sRGB8 量化通道。
  - toolkit `light::area` 仍是文档空壳（无圆盘采样实现）；`picking` 只做网格拾取，不含球解析求交。
  - common 已提供 `panel::track_rect` 与 `slider_track::draw_track`（本案例滑条已复用）。
  - 同类案例 `shadow\main.rs`（收编后 864 行）与本案例的重复面见 §8。

---

## 1. 逐项归属表

类别列：**SDK**（`01_geom23_sdk`）、**toolkit**（`02_geom23_toolkit`）、**common**（`examples/common`）、**留案例**（`shadow_Lightmap/main.rs` 内业务块）。
「案例侧动作」列直接给：删什么、改成什么调用。

### 1.1 业务常量（main.rs 69–139）

| 条目（行号 / 名） | 内容一句话 | 类别 | 目标落点 | 判据（条款 + 理由） | 案例侧动作 / 非回归风险 |
|---|---|---|---|---|---|
| 69–75 `BG/PANEL_BG/PANEL_ROW/LABEL/VALUE/DIM/FOCUS` | 主题色别名，引自 `common::theme` | 留案例 | 已存在 `common::theme`；别名留案例 | §6.5.2 背景/读数配色留案例 | 无；保持同值 |
| 77 `KNOB` | 滑条手柄色（轨道由 `slider_track` 画） | 留案例 | 案例 spec | §6.5.2 配色留案例 | 无 |
| 79 `GRID` / 80 `AXIS_X` / 81 `AXIS_Z` | 网格普通线 + 两中线轴色 | 留案例 | 数值留案例，喂 `GridStyle` | §6.5.2 网格颜色与间距留案例 | 无 |
| 84 `GROUND` | 地面反照率（贴图存光，画时乘它） | 留案例 | 案例 spec | §1.1 材质口味；第二个应用不沿用 | 无；它同时是贴片基色与反照率分子，勿拆 |
| 86 `SHADOW_ALBEDO` | 实时一组贴片暗版基色 | 留案例 | 案例 spec | §6.5.2 配色留案例 | 无 |
| 89 `BALLS[2]` | 两球基色（兼反弹光来源色） | 留案例 | 案例 spec | §1.1 产品决策 | 无；改色同时改反弹光偏色 |
| 92 `SEGMENTS` / 93 `RINGS` | 球经纬分段/环数 | 留案例 | 数值留案例；生成在 `uv_sphere` | §6.5.2 分段/环数留案例；§6.5.1 球生成下沉 | 无 |
| 96 `PLANE_Y` | 接收面/烘焙地面高度 0.0（米） | 留案例（数值）/ toolkit（形参） | 进 `BakeOptions.plane_y` | §1.1 场景布局是产品决策；接收面高度作形参 | 低；与 `GROUND_Y`、抬升配套，勿单改 |
| 98 `GROUND_Y` | 网格实际高度（压网格线下 1 cm） | 留案例 | 案例 spec | §1.1 防共面调参 | 低；改小引发网格线 z-fight |
| 100 `GROUND_HALF` | 地面半边长 12 m | 留案例 | 案例 spec | §1.1 场景尺寸 | 无 |
| 102 `GROUND_CELLS` | 地面切块数 24 | 留案例 | 喂 `primitive::plane(..)` | §1.1 数量留案例；切块绕 SDK 近平面裁剪缺口（§2 G1） | 低；SDK 裁剪补齐前不能减 |
| 104 `DECAL_LIFT` | 实时贴片抬升 0.0015 m | 留案例 | 案例 spec | §1.1 深度精度调参 | 中；改小贴片打架、改大看出浮空 |
| 106 `DECAL_LEVELS` | 实时贴片档数 24 | 留案例 | `DecalSet::new(levels)` | §6.5.2 数量留案例；档数是 SDK 缺逐像素回调期间的补偿 | 低 |
| 109 `RAY_EPS` | 射线起点沿法线抬升 0.002 m | 留案例（数值）/ toolkit（形参） | `BakeOptions.ray_eps` | §1.1 自遮挡防共面调参；算法用 eps 作形参 | 中；改小自遮挡 acne、改大地面与阴影脱开 |
| 112 `PIVOT` | 公转枢轴世界坐标 | 留案例 | 案例 spec | §1.1 场景布局 | 无 |
| 115–116 `GRID_STYLE` | 网格样式 | 留案例（数值）/ toolkit（类型） | 复用 `GridStyle` | §6.5.1 网格生成下沉；格数/颜色留案例 | 无 |
| 119–120 `ORBIT_LIMITS` | 轨道相机边界 | 留案例（数值）/ toolkit（类型） | 复用 `OrbitLimits` | §6.5.1 相机导航下沉；边界数值留案例 | 无 |
| 123–128 `PANEL_X/PANEL_W/PANEL_PAD/PANEL_LINE/PANEL_PX/PANEL_GAP` | 业务面板 pt 几何与间距 | 留案例 | `panel::Metrics::new(..)` 形参 | §6.5.2 读数块位置/排版留案例 | 无 |
| 130 `TRACK_GAP` | 滑条轨道相对行底留白（pt） | 留案例 | 案例 spec，喂 `panel::track_rect` | §1.1 版式留白 | 无 |
| 133 `ATLAS_PX` / 134 `ATLAS_MARGIN` | 贴图预览小方图边长/页边距（像素） | 留案例 | 案例 spec | §1.1 版式/数量，纯 UI 口味；**不得**判成 lightmap 算法常量 | 无；预览本身留案例（§1.2 `draw_atlas`） |
| 137 `PREVIEW_RES_MIN` | 交互预览分辨率下限 16 | 留案例 | 案例 spec | §1.1 数量口径：预览质量下限是产品折中；「降采样预览」策略编排留案例 | 低；改太小预览只剩马赛克 |
| 139 `PREVIEW_DIV` | 交互预览：设定分辨率 ÷ 4 | 留案例 | 案例 spec | §1.1 数量口径；预览/全质的折中档是案例口味 | 低 |

### 1.2 可调参数注册表（`Params` / `Knob` / `Row`，main.rs 141–389、918–928）

> 快照把上一版散落的常量收进了 `Params` 结构 + `Knob` 注册表。归属总判：**参数集合、默认值、滑条范围、读数文案、重烘/重算分派标签全部留案例**；参数背后的算法（烘焙、采样、弹射、求交）随 §3 下沉。

| 条目（行号 / 名） | 内容一句话 | 类别 | 目标落点 | 判据（条款 + 理由） | 案例侧动作 / 非回归风险 |
|---|---|---|---|---|---|
| 145–172 `Params` 结构 | 本案例全部可调参数：仰角/方位/强度/环境光/视半径/弹射/采样/分辨率/覆盖/自转速度/实时覆盖/分辨率/偏移 | 留案例业务参数块 | 案例本体；向 toolkit 传值时拆成 `BakeOptions` / `MapSpec` / `Light` 形参 | §1.1 这些是案例口味数值集合；§1.1 反向约束：第二个应用默认值与范围都不同。结构本身不进库 | 无；库件只按形参取值，不持有这套默认值 |
| 174–192 `Params::default()` | 默认值：45°/305°/7.5/0.16/1.5°/0.35/24/128/12/0.35/8/256/0.01 | 留案例 | 案例 spec | §1.1 产品默认值；与 §5 各常量同判 | 无 |
| 196–198 `res_u32()` | 分辨率取整 + 下限兜底 | 留案例 | 案例归一化 | §1.1 数量口径；取整与 clamp 边界是案例质量策略 | 无 |
| 200–202 `map_res_u32()` | 实时分辨率取整 + 下限 32 | 留案例 | 案例归一化 | §1.1 同上 | 无 |
| 204–206 `samples_usize()` | 采样数取整 + clamp 1..128 | 留案例 | 案例归一化 | §1.1 数量口径；上下限是案例口味 | 无 |
| 209–232 `Params::stamp()` | 参数 + 投射体几何版本号 FNV 哈希 | 部分下沉 toolkit / 留案例触发 | 库可提供 `stamp(casters, relevant: &[f32]) -> u64`；案例持有脏标记 | §1.1 生命周期语义（缓冲谁建谁清、失效重建）→ toolkit 数据层；「一动就重烘」编排留案例 | 低；哈希口径随库下沉，案例 `stale()` 调库 |
| 237–251 `Knob` 枚举 | 13 根滑条标识 | 留案例 | 案例参数注册表 | §1.1 案例交互件；与 `Mode` 同属业务枚举 | 无 |
| 254–268 `Knob::ALL` | 滑条顺序表 | 留案例 | 案例 | §1.1 面板顺序产品决策 | 无 |
| 270–286 `label()` | 滑条中文名 | 留案例 | 案例 | §6.5.2 选项文字 | 无 |
| 288–304 `range()` | 每根滑条上下限（度/米/档数等） | 留案例 | 案例 spec | §1.1 数量/范围是产品口味；第二个应用范围不同。**不得**把滑条区间塞入库 | 低；区间与读数文案绑定 |
| 306–322 `get()` | 读参数 | 留案例 | 案例 | §1.1 参数注册表访问 | 无 |
| 324–342 `set()` | 写参数（按范围 clamp；样本/分辨率取整） | 留案例 | 案例 | §1.1 取值归一化策略留案例 | 无 |
| 345–361 `text()` | 行尾读数格式 | 留案例 | 案例 | §6.5.2 读数文案/单位留案例 | 无 |
| 364–377 `bake()` | 改它要不要重烘贴图 | 留案例（分派标签） | 案例 | §1.1 分派留案例；哪些参数影响烘焙是案例口径 | 低 |
| 380–382 `realtime()` | 改它要不要重算实时阴影图 | 留案例（分派标签） | 案例 | §1.1 同上 | 低 |
| 385–388 `frac()` | 当前值在轨道上的比例 | 留案例 | 案例 | §1.1 滑条交互几何 | 无 |
| 921–928 `Row` 枚举 | 面板行：Toggle 开关 / Knob 滑条 / Read 只读 | 留案例 | 案例 | §1.1 面板装配件；common 只提供 `draw_row/track_rect/draw_track` | 无 |

### 1.3 方案、投射体与光照贴图（main.rs 393–916）

| 条目（行号 / 名） | 内容一句话 | 类别 | 目标落点 | 判据（条款 + 理由） | 案例侧动作 / 非回归风险 |
|---|---|---|---|---|---|
| 395–404 `Mode` 枚举 | 四口径：Realtime/Baked/BakedIndirect/Raw | 留案例 | 案例本体 | §6.5.2 选项集合与文案留案例；§2 第 8 条业务对象归案例 | 无；枚举名/顺序/env 别名不动（§9） |
| 407–412 `Mode::ALL` | 轮换顺序表 | 留案例 | 案例 | §1.1 交互顺序产品决策 | 中；顺序一变轮换与面板对照表失守 |
| 414–421 `name()` | 方案中文名 | 留案例 | 案例 | §6.5.2 选项文字 | 无 |
| 424–431 `code()` | 控制台短名 | 留案例 | 案例 | §6.5.2 文案/诊断 | 无 |
| 433–436 `next()` | 按 `ALL` 轮换 | 留案例 | 案例 | §1.1 交互逻辑 | 无 |
| 439–441 `realtime()` | 是否每帧重算实时阴影 | 留案例（标签） | 案例 | §1.1 分派留案例 | 低 |
| 444–446 `albedo()` | 是否乘地面反照率（raw 不乘） | 留案例（标签） | 案例 | §1.1 口径分派留案例 | 低 |
| 449–451 `indirect()` | 是否叠一次弹射 | 留案例（标签） | 案例 | §1.1 同上 | 低 |
| 453–461 `from_env()` | `GEOM23_MODE` 解析（含 rt/direct/gi/indirect 别名） | 留案例 | 案例装配/验收钩子 | §1.1 案例自动化钩子 | 中；别名表删一个会导致对应 env 跑不进指定口径 |
| 470–475 `Caster` | 投射体：摊平网格 + 球心 + 半径 + 基色 | 案例描述符；部分下沉 | toolkit `lightmap::LightCaster`（center/radius/albedo）；`data: MeshData` 留案例装配 | §1.1 求交/反弹所需几何数据是算法输入；摊平网格是案例装配。与 shadow 案例 `Caster{data,model,color}` 形状不同，见 §8 待仲裁 A4 | 案例保留 `MeshData` 与摆放；球心/半径/反照率借成 `LightCaster` |
| 478–480 `Caster::model()` | 由球心/半径出模型矩阵 | 留案例 | 直调 `Mat4::from_trs` | §1 同一换算只一处；`Mat4::from_trs` 已是 SDK 直调 | 删方法体，调用点直写 `Mat4::from_trs(self.center, Quat::IDENTITY, Vec3::splat(self.radius))` |
| 483–489 `Caster::albedo()` | 线性空间反照率 0..1 | toolkit（取值）/ 留案例（来源色） | 进 `LightCaster.albedo: [f32;3]`；换算复用 `Rgba` 通道 | §1.1 算法输入数据；颜色→线性换算已有 `Rgba::from_srgb8`，不另写 | 删本地 `/255` 拆分；色值仍来自案例 `BALLS` |
| 493–498 `shadow_casters()` | 借成 toolkit `ShadowCaster`（不复制顶点） | 留案例 glue / 待仲裁 common | 复用 `ShadowCaster::new` | §1 已有 API 复用；是否提 common 见 §8 | 保留映射循环；不得新建第二套摊平视图 |
| 506–527 `LightMap` | 烘焙贴图：直接光/弹射/可见比/屏幕缓存 + 自检读数 + 版本戳 | toolkit | `3d::render::lightmap::LightMap`（见 §3.1） | §1.1 算法/数据 + 生命周期（缓冲谁建谁清、帧内复用、过期版本号）→ toolkit 数据层；不是 SDK render | 整段下沉；案例只持有 `LightMap` 实例与参数 |
| 530–546 `new()` | 按 res/half 分配 `(res+1)²` 缓冲 | toolkit | `LightMap::new(half: f32, res: u32)` | §1.1 数据层构造；half 由案例给 | 构造签名去掉对案例常量的隐式依赖 |
| 548–550 `side()` | 每边格点数 = res+1 | toolkit | `LightMap::side()` | §1.1 纯几何数据 | 无 |
| 553–555 `texel()` | 格心边长（米）= 2·half/res | toolkit | `LightMap::texel()` | §1.1 纯派生几何 | 无 |
| 558–560 `triangle_count()` | 三角数 = res²·2 | toolkit | `LightMap::triangle_count()` | §1.1 数据层计数 | 无 |
| 563–568 `resize()` | 换分辨率/覆盖：规格变了缓冲重开、贴图作废 | toolkit | `LightMap::resize(res: u32, half: f32) -> bool` | §1.1 缓冲生命周期归 toolkit；案例「重烘」编排留案例 | 下沉；案例拿到重开信号后调 `rebake` |
| 571–578 `corner_at()` | 格点世界坐标（地面高度取 `PLANE_Y`） | toolkit | `LightMap::corner_at(ix, iy) -> Vec3`；`plane_y` 进 options | §1.1 纯几何映射 | 下沉；`PLANE_Y` 作形参 |
| 584–634 `bake()` | 逐格点太阳盘射线求直接光 + 一次弹射 + 3×3 平滑 + 自检读数 | **toolkit（纯算法，必须下沉）** | `LightMap::bake(&mut self, sun: &DirLight, casters: &[LightCaster], opts: &BakeOptions, stamp: u64)` | §1.1 算法/数据可单测无 UI；§6.5.1 模式。**重点判据**：「逐 texel 向太阳打 N 条光线 + 一次弹射」是纯算法，归库；N、视半径、弹射增益、eps 是形参（§1.1 反向约束）。不得留在案例 | 案例删整段；本地手算光照公式（613–617）改调 `sun.irradiance(Vec3::Y, vis, sun.ambient)`（§6 D2）；`bounce_irradiance` 一并下沉 |
| 637–677 `smooth()` | 3×3 加权平滑（只平滑光强，不动可见比） | toolkit | `LightMap::smooth()`（私有） | §1.1 去噪算法；权重 10/0.25/0 是算法口径还是口味见 §3.3 A1 | 下沉；边界「不平滑 visibility」保留 |
| 680–689 `project()` | 本帧把格点投到屏幕一次，缓存 `(x,y,z)` | toolkit | `LightMap::project(&mut self, vp: &Mat4, ground_y: f32, w: u32, h: u32)` | §1.1 投影数据层；`GROUND_Y` 作形参。投影公式复用 SDK 公开投影（§6 D1） | 下沉；案例每帧在非 realtime 口径下调一次 |
| 692–709 `corner_color()` | 某格点最终线性色（按口径叠弹射、乘反照率） | toolkit（数据拆分）/ 留案例（口径选择） | 库暴露 `direct_at(i)` / `bounce_at(i)` / `visibility_at(i)`；叠弹射与乘反照率的口径由案例 `Mode` 决定 | §1.1 数据读取出库；`Mode.albedo/indirect` 分派留案例。反照率值来自案例 `GROUND` | 拆成三个只读取数；组合逻辑留案例 |
| 712–738 `draw()` | 铺地面：每格两三角，顶点色取格点，插值交光栅 | toolkit（几何提交）/ 留案例（颜色口径） | 按 `shadow.rs` 边界：库出格点色与地面网格，提交 `SoftRenderer` 的适配器形态见 §3.2；不把 `SoftRenderer` 类型绑死进库内部 | §1.1 投影/光栅委托 SDK（与 grid/outline/shadow 同路子）；§2 第 7 条 toolkit 可依赖 render | 案例保留绘制调用顺序；库提供格点→屏幕三角的取数 |
| 744–791 `draw_atlas()` | 右下角贴图预览：中央一半区域、一格一屏幕方块 + 底衬 | **留案例** | 案例 UI；`quad_screen` 见 §6 D6 | §1.1 版式（px、margin、截取区域）与调试视图留案例；「格心色=四角平均」是 trivial 取数，可随 `corner_color` 出库 | 预览整体留案例；不得把 `ATLAS_PX/ATLAS_MARGIN` 或预览截取口径判进 lightmap 库 |
| 795–808 `quad_screen()` | 屏幕空间实心矩形（两三角） | 待仲裁（当前留案例） | 候选：SDK `soft` 公开 `draw_rect2d` / toolkit 渲染适配器 | §1.1 屏幕矩形是通用 2D 叠加件，但当前仅本案例预览使用；先不新增库函数。第二案例再用时提 SDK soft 公开件 | 本轮不删；若下沉，复用 `ScreenVertex`，不另造顶点结构 |
| 811–817 `linear_color()` | 线性 RGB（可 >1）→ 顶点色 | 复用 SDK 已有换算 | `Rgba::new(r,g,b,1.0).to_srgb8()`（color.rs 127–134） | §1 同一换算只一处；现有 `Rgba::to_srgb8` 做饱和 + 线性→sRGB + 量化。**注意行为差异**：现本地口径是直接 clamp×255（未做 sRGB 传递函数），换库函数会改画面，见 §6 D5 | 删本地；换用前按 §9 基线核对像素；若本轮保画面，标待仲裁不硬搬 |
| 819–821 `vertex()` | 线性色 + 屏幕三元组 → `ScreenVertex` | 留案例（薄包装，可内联） | `ScreenVertex::new(x,y,z,color)` | §1 薄包装不构成第二来源；`ScreenVertex::new` 已是 SDK 公开 | 删函数，调用点内联 `ScreenVertex::new(..)` |
| 827–841 `project_point()` | 世界点 → `(屏幕 x, 屏幕 y, 深度)`；`w≤EPS` 整点丢弃 | SDK（补公开投影件）/ 留案例（y 覆盖） | `soft` 公开投影（§2 G4）；案例把 `p.y` 压到 `GROUND_Y` 后调用 | §1 同一投影换算只一处：与 soft/mod.rs 私有 `project`（644–661）是同一份公式。现状 `project` 不公开，属 SDK 缺口，不是案例该另抄的理由 | 案例删本地投影式；y 覆盖（`Vec3::new(p.x, min_y, p.z)`）保留在调用点 |
| 846–850 `basis()` | 以 `dir` 为轴的正交基（切向/副切向） | toolkit（提为公开共享件） | 把 shadow.rs 私有 `jitter_basis`（shadow.rs 910–915）提为 `pub fn perpendicular_basis(dir: Vec3) -> (Vec3, Vec3)`，放 shadow.rs 或新 math 工具 | §1 同一换算只一处；本函数与 `shadow.rs` 内那份是第二份（交叉积顺序/退化兜底略有差异，需对齐）。core math 暂无基向量件 | 案例删本地 `basis`；改调公开件。归属目录待仲裁 A2 |
| 854–858 `disk_sample()` | 太阳盘第 k 点（向日葵螺旋，半径 √ 分布，盘面均匀） | toolkit | `3d::light::area::disk_sample(k: usize, n: usize, jitter: f32) -> (f32, f32)`（与 area.rs 文档承诺的分层/低差异采样同位置） | §1.1 采样算法可单测；面光软阴影后续复用。`light::area` 现无实现，这是第一件入库的采样原语 | 下沉；采样数/螺旋口径属算法，`n` 由案例给 |
| 861–867 `scruff()` | 便宜哈希抖动 0..1，打散采样图案 | toolkit（随采样件私有） | 同 `disk_sample` 模块私有 | §1.1 采样配套伪随机；不进任何读数 | 下沉为模块私有；不对外暴露 |
| 870–874 `occluded()` | 任一球挡住即遮挡 | toolkit（随 bake）/ 复用 core Ray | 调 `Ray::new(origin, dir).intersects_sphere(center, radius)`，eps 过滤 | §1 已有求交不另写；判据见 §6 D3 | 删本地遍历封装；求交判定下沉进 bake 的可见性测试 |
| 877–886 `ray_hits_sphere()` | 射线×球解析求交，`t>RAY_EPS` 才算挡 | **删本地，改调 SDK** | `core::math::Ray::intersects_sphere(center, radius) -> Option<f32>`（ray.rs 107–125）；`RAY_EPS` 过滤留在调用点 | §1.1 求交算法归 SDK core；本函数是第二份。注意 core 版返回最近正距离，本地 `t - half_chord > eps` 口径需对齐（§6 D3） | 案例删函数；`Ray::new(origin, dir).intersects_sphere(..).filter(|&t| t > ray_eps).is_some()` |
| 892–916 `bounce_irradiance()` | 一次弹射：球当有面积发光盘，立体角 × 余弦 × 反照率 × 增益 | toolkit | `3d::render::lightmap` 内 `bounce_irradiance(p, casters, sun, gain) -> [f32;3]` | §1.1 GI 近似算法；第二应用烘 lightmap 会复用。增益/是否多弹射是案例口径 | 下沉；`BOUNCE_GAIN`、「不追多次弹射、不算两球互遮」的口径注释随算法走，数值留案例 |

### 1.4 案例本体（main.rs 932–1601）

| 条目（行号 / 名） | 内容一句话 | 类别 | 目标落点 | 判据（条款 + 理由） | 案例侧动作 / 非回归风险 |
|---|---|---|---|---|---|
| 932–972 `LightmapDemo` | 案例本体：renderers/rig/perf/地面/casters/实时图与贴片/贴图/参数/口径/预览/自转/脏标记/拖动态/读数字段 | 留案例 | 案例本体 | §1.1 案例是 SDK 用户与体检表；帧状态、句柄持有、事件态归案例 | 无 |
| 975–1039 `new()` | 装配：env 解析、球网格播两份、caster 摆放、缓冲预分配、首烘（预览/全质） | 留案例（装配）/ toolkit（缓冲） | 案例装配点；`LightMap::new` / `ShadowMaps::new` / `DecalSet::new` 下沉 | §1.1 装配/场景摆放留案例；预分配口径随库 | 低；caster 坐标/缩放是场景布局 |
| 1042–1044 `sun_dir()` | 面板角度 → 指向太阳单位向量 | 留案例调用点 / 复用 toolkit | `Light::direction_from` → `sun::from_elevation_azimuth` | §6.5.1 角度→方向归 toolkit；案例不重写角度数学 | 无（现状已复用） |
| 1047–1054 `sun()` | 本帧太阳 `DirLight`（烘焙与实时同一份参数） | 留案例装配 | `Light::sun(..).to_dir_light(dir)` | §1.1 灯装配留案例；同式口径由 SDK `irradiance` 保证 | 无 |
| 1057–1059 `stale()` | 贴图是否过期（脏标记或戳不一致） | 留案例编排 / 库读数 | `LightMap::stamp()` 取数；比较留案例 | §1.1 过期判定是数据层；脏标记驱动留案例 | 低 |
| 1062–1073 `rebake(preview)` | 重烘：预览按 res÷4 降采样、松手全质；resize 后调 `bake` | 留案例编排 / toolkit（bake 算法） | 调 `LightMap::resize` + `bake` | §1.1 帧内失效重建的触发与预览策略留案例；算法在库 | 低；预览/全质切换口径保留 |
| 1076–1093 `rebuild_realtime()` | 实时：重算深度图 + 贴片；切烘焙放掉实时缓冲 | 留案例编排 / 复用 toolkit | `ShadowMaps::rebuild` / `DecalSet::rebuild`（已消费） | §1.1 分派留案例；清缓冲口径（切族不留残留）保留 | 低；切族清图/清贴片必须保留，否则残留叠到烘焙口径 |
| 1096–1102 `shade_triangles()` | 本帧阴影/贴图三角数 | 留案例读数（**待仲裁**） | 案例面板读数 | §88 §2.1 读数唯一出处；贴片/贴图三角是案例自有几何，SDK `SoftStats` 不含。同 shadow 案例 `shadow_triangles` 待裁 | 低；只影响面板与日志 |
| 1105–1116 `orbit_balls()` | 球绕枢轴 XZ 公转，置脏实时 | 留案例 | 案例交互/场景动画 | §1.1 交互与场景运动归案例；公转种子相对坐标是布局 | 低；烘焙故意不随公转重烘（过期可见），这是教案口径，勿改成自动重烘 |
| 1118–1122 `hit_row()` | 面板第 index 行命中 | 留案例 | 包装 `panel::Metrics::row_rect` | §1.1 版式命中 | 无 |
| 1125–1138 `hit_knob()` | 命中哪根滑条 + 轨道比例 | 留案例 | 案例；复用 `panel::track_rect` | §1.1 滑条交互几何；命中判定留案例 | 无 |
| 1141–1153 `set_knob()` | 一次值变更：置脏重烘/重算、记拖动态 | 留案例 | 案例编排 | §1.1 变更分派留案例 | 无 |
| 1156–1237 `apply_events()` | 事件折进状态：返回→滑条→方案行→预览→自转→重烘→画布；键 M/T/Space/B/R | 留案例 | 案例 | §6.5.2 键位映射/行命中留案例；§1.1 交互归案例 | 中；命中顺序与键位不动（§9） |
| 1140–1272 `rows()` | 面板行：4 开关 + 13 滑条 + 只读读数（过期/三角/texel/射线/最暗可见） | 留案例 | 案例 | §6.5.2 读数行文案/置灰策略留案例 | 无 |
| 1274–1353 `draw_panel()` | 性能面板 + 业务面板（开关/滑条/只读三类）装配 | 留案例 | 复用 `PerfPanel` / `common::panel` / `slider_track` | §6.5.2 面板排版留案例；common 件已是案例级脚手架 | 无 |
| 1357–1371 `start()` | 装配点：软视口、底色/环境光/剔除、登记选图 | 留案例 | 案例装配；SDK 只经 `SoftViewport` 公开 API | §2 第 7 条 demo 只消费 | 低；`Cull::None` 是翻面投影/贴图地面的必需设置（§9） |
| 1373–1550 `frame()` | 帧循环：尺寸同步、事件、公转、脏标记重建、预览判定、投影缓存、组灯/基色、取景绘件、实例 render、上屏、面板、返回钮、状态日志与验收采样 | 留案例帧编排 | 案例 | §1.1 帧阶段与装配留案例；库件只提供取数与算法 | 中；出图顺序固定（§9） |
| 1554–1586 `draw_realtime_ground()` | 实时地面：`draw_mesh_lit` 着色 + 网格 + 贴片按档 lerp 基色、抬升模型 | 待仲裁 toolkit 绘件 / 当前留案例 | 候选 toolkit `shadow` 适配器：提交贴片到 soft；与 shadow 案例 `draw_grips` 766–787 同块重复（§8） | §1.1 提交光栅是 SDK 通路；配色两端点是案例口味。是否抽库见 §8 A3；**不进 common**（渲染胶水，非产品无关脚手架） | 本轮保留；抽库时 `GROUND/SHADOW_ALBEDO/DECAL_LIFT/AMBIENT` 仍由案例给 |
| 1589–1596 `mode_code()` | 口径 → 状态签名 u8 | 留案例 | 案例诊断 | §1.1 案例诊断逻辑，不对外 | 无 |
| 1599–1601 `panel_metrics()` | 面板几何包装（顶边由性能面板底边算） | 留案例（薄包装，可内联） | 直调 `panel::Metrics::new` | §1 薄包装不重复；与 shadow 案例 838 行同款重复（§8） | 删函数，调用点直写 `Metrics::new(PANEL_X, top, PANEL_W, PANEL_PAD, PANEL_LINE, PANEL_PX)` |
| 1609–1629 `main()` | `EngineConfig` 装配 + runner + 平台跳过开窗分支 | 留案例 | 案例入口 | §1.1 案例装配；§2 第 7 条 demo 只消费 engine/SDK | 无 |

---

## 2. SDK 侧单独一节：真实缺口与 API 建议

> 与上一份口径一致：SDK 只收内核/平台/光栅基础能力；lightmap 烘焙算法与 3D 语义归 toolkit（§3）。本案例暴露的 SDK 缺口仍沿用上一份 `shadow` 清单的 G1–G3，外加一处公开投影件缺口。

### G1 近平面裁剪（沿用 shadow 清单；README §5.2 同源）

- 现状：soft 内部 `project`（mod.rs 644–661）与 `draw_mesh_lit` 投影（387–390）任一顶点 `w ≤ W_EPSILON` 整三角丢弃；本案例地面仍靠 `GROUND_CELLS` 切块绕开（102、1013–1017）。
- 期望 API：`soft/clip.rs` 提供近平面多边形裁剪，`draw_mesh_lit` / 线段绘制先裁剪再填；落点 `geom23-render::soft`。
- 行为影响：视锥内三角形逐位不变；跨近平面三角形由整丢变裁剪填充。现有钉住等价性单测必须仍绿。
- 是否改 SDK 既有语义：**否**（已知简化 #1 的补齐，非规格钉死行为）；`84` 同步 mod.rs 已知简化清单。
- 本案例关联：切块数 `GROUND_CELLS` 是绕路参数，G1 落地后可复核。

### G2 逐像素着色回调 / 片段钩子（沿用 shadow 清单；README §5.1）

- 现状：着色入口只有「整块网格 + 基色」，顶点 Gouraud 插值；本案例贴图取样只能落顶点（main.rs 37–40 自述），地面切 `res×res` 格、格点色取贴图值，靠光栅插值等价双线性查表。
- 期望 API：片段回调重载或后处理 pass（签名见上一份清单 §2 G2），落点 `geom23-render::soft`。
- 行为影响：纯新增，`draw_mesh_lit` 既有签名与像素路径不动。
- 是否改既有语义：**否**（纯 additive）。
- 本案例关联：G2 落地后，「按贴图分辨率切格 + 格点缓存」的查表通路可退化为真逐像素取样；`res` 档位随之失去性能对照意义。

### G3 alpha 混合（沿用 shadow 清单；README §5.3）

- 现状：`draw_triangle` 写死不透明；本案例贴片仍靠分档量化叠画，不能真半透明叠加。
- 期望 API：`BlendMode::{Opaque, Alpha}` + `set_blend(..)`（与 `set_depth_write` 同位置），落点 soft。
- 行为影响：默认 Opaque，现有钉住单测继续成立。
- 是否改既有语义：**否**（新增状态）。

### G4 公开世界→屏幕投影件（本轮新发现）

- 现状：soft 的 `project(mvp, p, w, h) -> Option<ScreenVertex>` 是**私有自由函数**（mod.rs 644）。本案例 827–841 在本地另抄了一份投影式（clip → inv_w → NDC → y 翻转 → z clamp）。
- 期望 API（二选一，落点 `geom23-render::soft`）：
  - 公开自由函数：`pub fn project_point(mvp: Mat4, p: Vec3, width: u32, height: u32) -> Option<ScreenVertex>`；
  - 或 `SoftRenderer::project(&self, mvp: &Mat4, p: Vec3) -> Option<ScreenVertex>`。
- 行为影响：把私有公式原样提公开，不改任何既有像素；本案例 `project_point` 的 y 覆盖（把格点压到 `GROUND_Y`）留在调用点。
- 是否改既有语义：**否**（可见性提升，公式不变）。
- 判据：`82` §1「已有 API 必须复用、不重造轮子」；`82` §1.1 同一换算只一处。

### G5 光照辐照度公式已有公开件——案例重复调用（不是 SDK 缺口）

- 现状：`DirLight::irradiance(normal, visibility, ambient)` / `diffuse_irradiance(..)` 已公开（mod.rs 261–290），文档明文供离线烘焙复用。本案例 `bake` 613–617 手算了一遍 `ambient + diffuse·vis·ndl·(color/255)`。
- 处置：**删本地公式，改调 `sun.irradiance(Vec3::Y, vis, sun.ambient)`**；地面法线朝上、`n·l` 对整块地面是常数这一优化可在调用层保留。
- 是否改 SDK：否，SDK 不动；属案例侧第二份公式（§6 D2）。

### SDK 侧明确不做的事

- 不在 soft 内置 lightmap / 烘焙 / GI：那是 3D 光照算法，归 toolkit（§3）。
- 不把 lightmap 格点色、圆盘采样、球解析求交塞进 render：求交属 core::math，采样与烘焙属 toolkit。
- 不改 `draw_mesh_lit` 既有签名、reverse-Z、cull 两绕序、单灯白光等价测试（`82` §1.1 既有语义禁区）。
- 不加三方依赖、不开新 crate。

---

## 3. toolkit 侧单独一节：`3d::render::lightmap` 模块切分与边界

### 3.1 建议新增模块

- 目录：`02_geom23_toolkit\3D\src\render\lightmap\`（与 `shadow.rs` 同级；shadow.rs 已落 `render/`，lightmap 同属「渲染期光照数据结构」，挂这里最一致）。
- 备选：`3d::light::lightmap`。**待仲裁 A2**：库 owner 定目录；类型与签名不变。
- 模块边界（对齐 shadow.rs 文件头口径）：
  - **只算 3D 光照语义**：格点烘焙、可见性、圆盘采样、一次弹射、贴图缓冲与版本戳。不排版、不选色、不画像素；屏幕提交仍委托 `render::soft`。
  - **产品数字全部入参**：覆盖半宽、分辨率、样本数、太阳视半径、弹射增益、射线 eps、反照率。判据 `82` §1.1 反向约束：第二个应用会换 64/256、会换增益，所以是入参不是常量。
  - **颜色不进模块**：库只输出线性光强 `[f32;3]` 与可见比 `0..1`；端点色/反照率由案例给。

#### 对外类型与函数签名

```rust
// 3d::render::lightmap

/// 一个参与烘焙的解析遮挡物（球）。网格视图另经 ShadowCaster 给实时通路；
/// 烘焙通路用球心/半径做解析求交，反照率取线性通道。
pub struct LightCaster {
    pub center: Vec3,
    pub radius: f32,
    pub albedo: [f32; 3], // 线性空间 0..1
}

/// 烘焙参数（全部产品口径，由案例给）。
pub struct BakeOptions {
    pub plane_y: f32,        // 接收面高度（米）
    pub ray_eps: f32,        // 射线起点沿法线抬升（米），防自遮挡
    pub sun_radius_rad: f32, // 太阳视半径（弧度）
    pub sun_samples: usize,  // 每格点太阳盘样本数
    pub bounce_gain: f32,    // 一次弹射强度系数（0 = 不算反弹）
}

/// 一张烘焙光照贴图：`(res+1)²` 格点的直接光 / 弹射 / 可见比。
#[derive(Clone, Debug)]
pub struct LightMap { /* half, res, direct, bounce, visibility, screen, stamp, 自检读数 */ }

impl LightMap {
    /// 建空贴图；half=覆盖半边长（米），res=每边格数（格心边长 = 2·half/res）。
    pub fn new(half: f32, res: u32) -> Self;

    pub fn res(&self) -> u32;
    pub fn half(&self) -> f32;
    pub fn side(&self) -> usize;                 // res+1
    pub fn texel(&self) -> f32;                  // 格心边长（米）
    pub fn triangle_count(&self) -> usize;       // res²·2
    pub fn stamp(&self) -> u64;

    /// 换分辨率/覆盖：规格变了缓冲重开（返回 true = 已重开、贴图作废需重烘）。
    pub fn resize(&mut self, res: u32, half: f32) -> bool;

    /// 格点世界坐标（高度取 options.plane_y）。
    pub fn corner_at(&self, ix: usize, iy: usize) -> Vec3;

    /// 烘焙：逐格点太阳盘可见性 + 直接光 + 一次弹射 + 去噪平滑。
    /// `sun` 与实时通路同一盏 `DirLight`；`stamp` 由调用方给版本号。
    pub fn bake(&mut self, sun: &DirLight, casters: &[LightCaster], opts: &BakeOptions, stamp: u64);

    /// 每帧把格点投到屏幕一次（ground_y 是落地高度，米；w/h 像素）。
    pub fn project(&mut self, vp: &Mat4, ground_y: f32, w: u32, h: u32);

    /// 只读取数（线性空间，未乘反照率）。
    pub fn direct_at(&self, i: usize) -> [f32; 3];
    pub fn bounce_at(&self, i: usize) -> [f32; 3];
    pub fn visibility_at(&self, i: usize) -> f32;

    /// 自检读数：最低可见比、近黑格点数、烘焙耗时（毫秒）、射线数。
    pub fn vis_min(&self) -> f32;
    pub fn dark_count(&self) -> usize;
    pub fn bake_ms(&self) -> f32;
    pub fn rays(&self) -> u64;
}

/// 通用版本戳：由投射体几何与烘焙相关参数出一个 u64，一致即贴图仍有效。
pub fn stamp(casters: &[LightCaster], relevant: &[f32]) -> u64;
```

#### 模块私有件（不对外）

- `smooth(&mut self)`：3×3 加权去噪；权重口径见 §3.3 A1。
- `disk_sample(k, n, jitter) -> (f32, f32)`：向日葵圆盘采样（§6 D4）；`scruff(a, b)` 哈希抖动随之为私有。
- `bounce_irradiance(p, casters, sun, gain) -> [f32;3]`：一次弹射近似。
- 可见性测试：`Ray::new(origin, dir).intersects_sphere(..)` + eps 过滤。

#### 交互降采样预览（留案例编排，不进库）

- 现 `rebake(preview)`：拖动滑条按 `res ÷ PREVIEW_DIV`（下限 `PREVIEW_RES_MIN`）烘预览，松手全质。这套「交互降采样、结束全质」是烘焙器通用交互模式，但**预览档倍率与下限是案例口味**：
  - 库按给定 `res` 烘（`LightMap::resize` + `bake`），不内置预览档位；
  - 案例持有 `drag_knob` 状态、算预览分辨率、决定何时全质重烘。
- 判据：§1.1 数量口径留案例；§1.1 反向约束：第二个应用的预览倍率/下限不同。

### 3.2 与既有库件的边界（不许另写一份）

| 既有件 | 归属 | lightmap 必须复用 | 不许做 |
|---|---|---|---|
| `3d::render::shadow::{ShadowMaps, ShadowCaster, MapSpec, DecalSet, Coverage}` | toolkit | 实时对照组全部走这套；`shadow_casters` 映射复用 `ShadowCaster::new` | 不另写深度图/覆盖率/贴片几何；本案例 `rebuild_realtime` 已是正确消费 |
| `3d::render::grid::draw/GridStyle` | toolkit | 地面网格线 | 不在 lightmap 重算网格端点/投影 |
| `3d::light::sun::from_elevation_azimuth` / `common::scene::light::Light` | toolkit | 仰角/方位 → 方向 | 不第二份角度数学 |
| `3d::geom::primitive::plane(half, cells, y)` | toolkit | 地面切块网格 | 不重写平面生成（现状 1013–1017 已复用） |
| `render::soft::{SoftRenderer, MeshView, DirLight, irradiance, MeshView}` | SDK | 屏幕光栅、灯光、辐照度公式、网格视图 | 不复制软光栅；光照公式不手算第二份（§6 D2） |
| `core::math::{Ray, Plane, Mat4, wrap_deg, Rgba/Color}` | SDK | 球/平面求交、矩阵、角度归一、颜色换算 | 不另抄求交公式与投影式（§6 D1/D3/D5） |
| `3d::picking` | toolkit | 无关 | 不混用网格拾取通路做解析球遮挡 |

### 3.3 待仲裁（toolkit 侧）

- **A1 平滑权重**：现 `smooth` 中心 10、正交邻 0.25、对角 0（注释：只抹采样噪声，不把 2~3 格黑影芯与亮区搅成灰）。这组权重是算法口径还是案例口味？若第二个应用换 3×3 高斯/双边滤波，权重应入参；当前判「算法口径随库」，权重常量化在库内，标记待裁。
- **A2 模块目录**：`3d::render::lightmap` vs `3d::light::lightmap`；以及共享基向量 `perpendicular_basis` 归 `core::math` 还是 `3d::render::shadow`。
- **A3 弹射模型**：现一次弹射把球当「有面积发光盘」（立体角 πr²/d² × 余弦 × 反照率 × 增益），不追多次弹射、不算两球互遮。这是近似教案模型；入库时是否保留为 `BakeOptions.bounce` 的一档，还是只留直接光、GI 另立模块，待裁。

---

## 4. common 侧单独一节

### 4.1 已在 common 且本案例继续复用（不重复建设）

| common 件 | 本案例用途 | 共用判据 |
|---|---|---|
| `common::theme` | 面板/标签/值/弱色/聚焦色 | shadow、geometry、hello_window、geom23-demo-win 共用 |
| `common::panel` | `Metrics` / `Colors` / `RowState` / `draw_bg` / `draw_row` / `track_rect` | 四案例共用；`track_rect` 供滑条轨道定位 |
| `common::slider_track::draw_track` | 滑条轨道 + 手柄绘制 | 与面板滑条配套，本案例 1331–1340 已复用 |
| `common::nav` | `< BACK` 命中/绘制/退出 | 三案例共用 |
| `common::perf::PerfPanel` | 左上角性能面板 | 三案例共用 |
| `common::scene::camera::{orbit, CameraRig}` | 轨道相机 rig | geometry、render、shadow 共用 |
| `common::scene::light::Light` | 太阳参数与 `DirLight` 唯一构造 | 同上 |
| `common::scene::model::{sphere, MeshData}` | 球生成 + 摊平数据/视图 | 同上 |

### 4.2 不进 common 的项

- lightmap 烘焙算法、贴图缓冲、采样、弹射：落 toolkit（§3），不是 common。
- `Mode` 枚举、方案文案、轮换顺序、`GEOM23_MODE/ATLAS/SPIN` 钩子、预览开关：案例级。
- `Params` 参数注册表、`Knob` 滑条标识/范围/文案、`Row` 行类型：案例级。
- 面板开关/滑条/只读行与置灰：案例级。
- 键位 M/T/Space/B/R：§6.5.2 留案例。
- `mode_code` 状态签名、帧 2 验收采样日志：案例诊断。
- 实时贴片提交块（`draw_realtime_ground`）：渲染胶水，候选 toolkit 适配器（§8 A3），**不进 common**。

### 4.3 候选与待仲裁

| 条目 | 现状 | 建议 | 判据 |
|---|---|---|---|
| `Caster` 描述符（data/center/radius/color → `ShadowCaster`） | shadow 与本案例各一份，字段形状不同（shadow 存 model；本案例存 center/radius） | 暂留案例；待两案例描述符统一后再提 `common::scene::caster` | common 判据 ≥2 案例共用；现在字段不对齐，硬提会把光求交数据塞进纯视图 |
| `panel_metrics(top)` 薄包装 | shadow 838、本案例 1599 各一份 | 不进 common；删包装直调 `Metrics::new`（面板常量仍留案例） | §1 薄包装不构成第二来源；`Metrics::new` 已是 common 公开件 |
| 地面铺设 `MeshData::from_mesh(&plane(half, cells, y))` | 两案例各一行调用 | 不提 common；一行装配不必抽 | §1.1 trivial 胶水；`plane` 已在 toolkit |
| `wrap_deg` | 本案例 1106/348、shadow 668/510 已用 SDK `core::math::wrap_deg` | 已复用，无需动作 | 现已是 SDK 直调 |

### 4.4 本轮不新增 common 文件

按 common 判据，本案例没有产出「另一个案例也要」的新脚手架；`examples/common/` 本轮不新增文件、不改既有件。

---

## 5. 留案例一节：必须留在业务参数块的项

### 5.1 配色（产品口味，§6.5.2）

`GRID/AXIS_X/AXIS_Z`、`GROUND`（兼反照率）、`SHADOW_ALBEDO`、`BALLS[2]`、`KNOB`、主题别名 `BG/…/FOCUS`。判据：案例材质色，第二应用不沿用。

### 5.2 数量 / 分辨率 / 样本数（案例质量口径，§1.1 三类表）

| 常量/字段 | 判定 | 说明 |
|---|---|---|
| `SEGMENTS/RINGS` | 留案例 | 分段/环数；算法在 `uv_sphere` |
| `Params.res`（档位由滑条 32..256） | 留案例（数值）/ 形参 | 贴图分辨率；库按给定 res 烘，档位与默认 128 是案例口径 |
| `Params.samples`（滑条 4..64，默认 24） | 留案例（数值）/ 形参 | 样本数是质量×耗时权衡；采样算法在库 |
| `DECAL_LEVELS` | 留案例 | 实时贴片档数；G2 逐像素回调落地后可退 |
| `Params.map_half/map_res/map_bias` | 留案例（数值）/ 形参 | 实时对照组覆盖/分辨率/偏移 |
| `Params.half`（贴图覆盖半宽） | 留案例（数值）/ 形参 | 覆盖范围由案例场景决定 |
| `PREVIEW_RES_MIN` / `PREVIEW_DIV` | 留案例 | 交互预览降采样下限与倍率 |

### 5.3 场景布局与光照口径

| 常量/字段 | 判定理由 |
|---|---|
| `PLANE_Y` / `GROUND_Y` | 接收面与网格高度，场景布局 + 防共面调参 |
| `GROUND_HALF` / `GROUND_CELLS` | 地面尺寸与切块数；切块绕 G1 近平面裁剪缺口 |
| `DECAL_LIFT` | 贴片抬升，深度精度调参 |
| `Params.ambient` / `Params.intensity` | 环境光与太阳强度数值；光语义归 toolkit |
| `Params.elev` / `Params.azim` / `Params.spin` / `PIVOT` | 开场太阳位置、自转速度、公转枢轴，场景布局与交互口味 |
| `Params.radius`（太阳视半径） | 取值留案例；形参下沉（真实 ≈0.27°，本案例默认 1.5°） |
| `Params.bounce` | 弹射强弱系数，案例口径；形参下沉 |
| `RAY_EPS` | 自遮挡抬升，数值留案例；形参下沉 |

### 5.4 版式与键位（§6.5.2）

`PANEL_*` 六件套、`TRACK_GAP`、`ATLAS_PX/ATLAS_MARGIN`（预览像素版式）、`GRID_STYLE/ORBIT_LIMITS`（类型在库、数值留案例）、`Mode` 全系列（`ALL/name/code/from_env`）、`Knob` 全系列（标识/标签/范围/文案/分派）、`Row` 行类型、键位 M/T/Space/B/R、`GEOM23_*` env 钩子、`mode_code` 与验收采样日志。

### 5.5 逐个判：哪些是算法参数、哪些是产品口径

| 项 | 判定 | 理由 |
|---|---|---|
| `Params.res` 可滑范围 32..256 | **产品口径（数值+范围）** | 选项集合，第二个应用档位不同；不是算法固有参数 |
| `Params.samples`（射线数） | **产品口径（数值）** | 质量×耗时权衡；采样算法在库，样本数入参。与 shadow 案例 `DECAL_LEVELS` 同性质 |
| `ATLAS_MARGIN`（预览边距） | **产品口径（版式）** | 纯 UI 像素，与烘焙算法无关 |
| `Params.radius`（视半径） | 物理参数（形参）+ 案例放大取值 | 半影宽度由视半径决定；1.5° 是教案放大口径 |
| `Params.bounce`（弹射增益） | **产品口径（数值）** | 反弹光强弱口味；弹射模型在库 |
| `RAY_EPS`（射线抬升） | 算法安全余量（形参）+ 案例数值 | 防自遮挡的兜底参数，具体值随场景尺度 |
| `Params.map_bias`（深度偏移） | **产品口径（调参）** | 防 acne/peter-panning 的案例调参 |
| `PREVIEW_DIV/MIN`（预览档） | **产品口径（数量）** | 交互降采样折中；策略编排留案例 |
| `bake`（逐 texel 打 N 光 + 一次弹射） | **纯算法 → 归库** | 可单测、无 UI、无产品决策；与上面的数量参数严格分开 |

---

## 6. 「第二份」实现专项核对（有现成的判「删本地改调用」）

| # | 本地件（行号） | 重复对象（现成件） | 核对结论 | 案例侧动作 | 风险/备注 |
|---|---|---|---|---|---|
| D1 | `project_point`（827–841） | soft 私有 `project`（mod.rs 644–661） | **第二份投影式**。clip→inv_w→NDC→y 翻转→z clamp 完全同形；差异仅本地把 `p.y` 覆盖成 `min_y` | SDK 先把投影提公开（§2 G4）；案例删本地投影式，y 覆盖留在调用点 | 投影口径必须与 SDK 逐位一致；w≤EPS 整点丢弃的现状沿用，不借这份补裁剪 |
| D2 | `bake` 内直接光公式（613–617） | `DirLight::irradiance(normal, visibility, ambient)`（mod.rs 282–290） | **第二份光照公式**。现本地手算 `ambient + diffuse·vis·ndl·(color/255)`；库件已保证与实时逐项同式 | 删本地三通道手算，改 `sun.irradiance(Vec3::Y, vis, sun.ambient)` | 地面法线朝上，`ndl` 常数优化可保留；换公式后按基线核对亮度 |
| D3 | `ray_hits_sphere`（877–886）、`occluded`（870–874） | `Ray::intersects_sphere`（ray.rs 107–125） | **第二份球求交**。本地投影法（oc、perp2、half_chord）与 core 解析球交同形；core 返回最近正距离 | 删本地函数；`Ray::new(origin, dir).intersects_sphere(center, radius).filter(|&t| t > ray_eps).is_some()`；`occluded` 遍历随 bake 下沉 toolkit | 口径对齐：core 版 `t0<0` 时取 `t1`；本地用 `t - half_chord > eps`，需确认等价，注意起点贴球面不算遮挡 |
| D4 | `disk_sample`（854–858） | 无现成圆盘采样（`light::area` 是空壳文档） | **不是第二份**，是新采样原语。但属通用算法 → 下沉 toolkit（§3.1），不留案例 | 随 lightmap/area 模块入库；`scruff` 哈希抖动随之为私有 | 向日葵螺旋 + √ 半径分布是算法口径；`n` 由案例给 |
| D5 | `linear_color`（811–817） | `Rgba::to_srgb8()`（color.rs 127–134） | **第二份颜色量化**，且口径不全：本地 clamp×255 直出，未做线性→sRGB 传递函数；库件做饱和 + `linear_to_srgb` + 量化8 | 删本地，换 `Rgba::new(r,g,b,1.0).to_srgb8()`；**行为有差异，先标待仲裁**，换前跑 §9 基线像素核对 | 若本轮保画面，不硬搬；色彩空间口径问题另批处理，勿在烘焙搬迁时夹带改色 |
| D6 | `quad_screen`（795–808） | soft 无公开屏幕矩形件；`ScreenVertex::new` 已有 | **半个第二份**：顶点拼装用了现成 `ScreenVertex`，矩形两三角布局无现成件 | 本轮留案例；第二案例再用时提 SDK soft 公开 `draw_rect2d`（§3.2 边界） | 预览专属；不新增库函数 |
| D7 | `basis`（846–850） | shadow.rs 私有 `jitter_basis`（shadow.rs 910–915） | **第二份正交基**。两份退化兜底轴与叉积顺序略有差异，需对齐 | 把库内那份提为公开 `perpendicular_basis`（§3.1）；案例删本地改调 | 归属目录待仲裁 A2 |
| D8 | `vertex`（819–821） | `ScreenVertex::new`（mod.rs 96–98） | **薄包装**，不是第二份算法 | 删函数，内联 `ScreenVertex::new(x,y,z,color)` | 无 |
| D9 | `Caster::model()`（478–480）、`Caster::albedo()`（483–489） | `Mat4::from_trs`；`Rgba` 通道换算 | **薄包装 / 第二份拆分** | 删方法体，矩阵直调；反照率进 `LightCaster.albedo`，换算复用 `Rgba::from_srgb8` | 无 |
| D10 | `panel_metrics`（1599–1601） | `panel::Metrics::new` | **薄包装**，shadow 案例同款重复 | 删函数，调用点直写 `Metrics::new(..)` | 面板常量留案例 |

> 备注：`project_point` 重复的是 SDK **私有**件——处置顺序是先补 SDK 公开件（§2 G4），再删案例副本；不允许为了消重而把私有公式再抄进 toolkit。

---

## 7. 产物卫生（目录内临时脚本与截图）

> 依据：`90` §14.1–14.4（临时截图/文件用完即彻底删除，不进回收站；`03_*` 下 `.ppm`/`shots/`/临时 `.png` 不许常驻版本库；位图不是证据、读数才是；写盘路径必须显式）；`80` §104（本仓不存任何位图）；`85` §132（收尾 `*.ppm` 与 `shots/` 计数为 0）。

快照清点（检查时目录内，源码仅 `main.rs`）：

| 类别 | 现状 | 处置建议 |
|---|---|---|
| `_*_1.ppm`（6 个，各约 12.3 MB） | 调试 dump 位图 | **彻底删除**（`Remove-Item -LiteralPath -Force`，不进回收站）；等价性读数（center/floor/shadow 像素值）落成文本行进案例 README 收编记录或 `86` 条目 |
| `_*.png`（11 个，0.21–0.27 MB；含 `_crop`/`_gi*`/`_raw`/`_rt`/`_sliders`） | 位图截图 | **彻底删除**；本仓不存位图（`80` §104、`90` §14.3） |
| `_ppm2png.py`、`_probe*.py`、`_crop.py`（6 个） | 临时格式转换 / 像素探针脚本 | **删除**；属探测/对比脚本（`90` §14.1 范围）。若确有复用价值，应进独立工具目录并在文档说明用途——不允许以「以后可能有用」留在案例目录 |

- 清理后按 `90` §14.2 跑两条计数命令，`*.ppm` 与 `shots/` 目录计数必须为 0。
- 源码侧对应口径：`GEOM23_SHOT` 前缀为空/未设时不得落盘（main.rs 1508–1517 现状已是「有前缀才写」，保留；补一行「无前缀跳过 dump」的显式分支，不许退化到写当前目录）。
- 另：main.rs 头注释称「`GEOM23_*` 钩子见 `README.md`」，但本目录**无 README.md**（其余案例均有）。建议补一份案例 README：四种口径说明、滑条与 env 钩子、收编记录与文本基线读数；位图不进 README。
- 本报告未代为删除上述任何文件（只读约束 + 目录正被另一会话改写）；删除动作由后续改动轮次执行。

---

## 8. 与 `shadow` 案例的重复面（哪些进 common、哪些各留各的）

| 重复面 | shadow 现状 | lightmap 现状 | 归属判定 |
|---|---|---|---|
| 地面平面铺设 | `primitive::plane(GROUND_HALF, GROUND_CELLS, GROUND_Y)` | 1013–1017 同一调用 | **toolkit 已覆盖**；案例侧各留一行装配，不进 common |
| 投射体视图 → `ShadowCaster` | `Caster{data,model,color}` + `shadow_casters`（268–280） | `Caster{data,center,radius,color}` + `shadow_casters`（470–498） | **待仲裁 common**（A4）：两案例都做这层映射，但字段形状不同。统一描述符前提是把「实时视图」与「解析求交球」分开；未统一前各留案例 |
| 实时贴片提交块 | `draw_grips` 766–787：地面 lit → 网格 → 贴片按档 lerp 色 → 抬升模型 | `draw_realtime_ground` 1562–1585：同形同序 | **候选 toolkit 适配器**（A3），不进 common。配色两端点、抬升、环境光仍由案例给；库可提供 `submit_decals(soft, vp, lights, decals, ground, shadow_color, lift, ambient)` |
| 方案/口径面板 | `Scheme` 七方案 + 面板行 | `Mode` 四口径 + 13 滑条 + 面板行 | **各留各的**：文案、选项集合、置灰策略不同（§6.5.2）；不抽 common |
| 面板几何包装 | `panel_metrics`（838） | `panel_metrics`（1599） | **删薄包装直调** `Metrics::new`；不进 common |
| 主题色别名 | 60–66 同名别名 | 69–75 同名别名 | 各留案例别名；色值源在 `common::theme` |
| 轨道 rig / 灯 / 球生成 | `common::scene::camera/light/model` | 同 | **已在 common**，继续复用 |
| 实时深度图 + 贴片 | `ShadowMaps` / `DecalSet`（toolkit） | 同 | **已在 toolkit**，本案例正确消费 |
| 烘焙贴图通路 | 无 | `LightMap` 整段 | **本案例独有**，落 toolkit `render::lightmap`；shadow 不需要 |

---

## 9. 风险与不建议动的项

### 9.1 可切换性红线

1. **`Mode` 枚举、`ALL` 顺序、中文名、`code()`、`from_env` 别名表不动**。搬迁后案例仍是四口径持有者；toolkit 只按传入参数工作。验收：`GEOM23_MODE` 四个取值（`realtime/rt`、`baked/direct`、`baked+gi/gi/indirect`、`raw`）都能启动，`M` 键与面板「方案」行按 `ALL` 轮换。
2. **切族清空口径保留**：`rebuild_realtime` 切到烘焙时必须 `maps.clear()` + `decals.clear()`（1080–1081）；否则上一实时组贴片/深度图残留叠到烘焙口径。
3. **`Mode.albedo/indirect/realtime` 分派标签不外移**：口径选择留案例枚举。
4. **滑条注册表不外移**：`Knob` 的范围/文案/重烘分派是案例口径；库件只收形参值。

### 9.2 画面不回归红线

5. **出图顺序固定**：贴图预览（先画占深度）→ 地面/网格/阴影 → 球 → 上屏（1419–1429）。取景绘件必须在实例 render 之前落笔。
6. **烘焙与实时同式**：直接光必须走 `DirLight::irradiance`（D2），保证烘出的地面与实时画的地面是同一条曲线；不得在库内另起一套亮度公式。
7. **`Cull::None` 保留**：贴图地面/投影几何朝向可能翻面，装配点显式关闭剔除（1363）；不回默认背面剔除。
8. **抬升值不动**：`DECAL_LIFT`、`RAY_EPS`、`GROUND_Y` 是现行防共面/防自遮挡口径；改动会引发贴片打架、自遮挡 acne 或浮空。
9. **算法口径逐位等价搬迁**：圆盘螺旋采样、`t>eps` 球交判定、3×3 平滑权重、可视比回退受光、格心四角平均——这些随代码下沉，不在 toolkit 里「顺手优化」。
10. **一次弹射近似保留**：不追多次弹射、不算两球互遮、不补 GI 降噪；`baked+gi` 与 `raw` 的偏色表现是教案特征（蓝球压冷、橙球压暖），入库不改模型。
11. **`raw` 口径不乘反照率**：`corner_color` 的 albedo 开关随案例 `Mode` 留案例；库只出线性光强。
12. **烘焙过期可见**：自转时烘焙组**故意不重烘**（1387–1390 注释），让「贴图过期」看得见；不得改成公转自动重烘。
13. **预览降采样口径保留**：拖动中 `res÷PREVIEW_DIV` 预览、松手全质；搬迁不把预览档位固化进库。

### 9.3 SDK / 库改动红线

14. **SDK 新增能力必须 additive**：G1 裁剪、G2 回调、G3 混合、G4 公开投影一律以新重载/新公开件落地；`draw_mesh_lit` 既有签名、reverse-Z、cull 两绕序、单灯白光等价测试不动（`82` §1.1 既有语义禁区）。
15. **不为迁就案例松动 SDK 规格**：需要改深度约定/剔除默认才能跑通的效果，按 §1.1 提单，不反向改 SDK。
16. **硬约束**：不加三方依赖、不开新 crate、不复制 SDK 已有能力（grid/sun/uv_sphere/plane/soft 通路/Ray 求交/光照公式/MeshView）再改一份。
17. **色彩口径未裁前不动 `linear_color`**：D5 换 `Rgba::to_srgb8` 会改像素；本轮若保画面，维持现口径并标待仲裁，不在烘焙搬迁时夹带 gamma 改动。

### 9.4 不建议本轮动的项

- `common::scene` 场景树 / 材质 / 纹理（node/material/texture）：与本案例无关，冻结裁定不动。
- `perf.rs` 行集：读数行集由 `engine::stats::TelemetryView` 决定，common 只排版；本案例不扩行集。
- 验收采样（帧 2 三点像素 + 状态日志）：留案例诊断，不下沉。
- 探针/位图产物：见 §7，删除归清理轮次，不随代码搬迁保留。

---

## 10. 待仲裁项汇总

| # | 项 | 现状 | 待仲裁点 |
|---|---|---|---|
| A1 | lightmap 平滑权重 | 中心 10 / 邻 0.25 / 对角 0 | 算法口径（随库常量化）还是案例口味（入参）；是否支持其它滤波核 |
| A2 | lightmap 模块目录 + 共享基向量归属 | 候选 `render::lightmap` / `light::lightmap`；`perpendicular_basis` 候选 `core::math` / `render::shadow` | 库 owner 定目录；core 依赖表现状为空，新 math 原语需评估 |
| A3 | 实时贴片提交适配器 | shadow 与 lightmap 重复同一块；现各留案例 | 是否抽 toolkit `shadow` 提交件；边界（库出几何、案例给色/抬升） |
| A4 | 投射体描述符是否进 common | 两案例 `Caster` 字段形状不同 | 先统一「实时视图 + 解析求交球」两段，再提 `common::scene`；未统一前各留案例 |
| A5 | `shade_triangles` 读数出处 | 案例自有几何计数，SDK `SoftStats` 不含 | 是否由 `engine::stats` 接纳阴影/贴图几何口径（同 shadow 案例待裁项） |
| A6 | `linear_color` 色彩换算 | 本地 clamp×255，未走 sRGB 传递函数；`Rgba::to_srgb8` 为正确口径 | 换库函数会改画面；色彩空间口径另批，基线像素核对通过后再搬 |
| A7 | 一次弹射模型范围 | 球当发光盘的解析近似，单跳、不互遮 | 入库保留为 `BakeOptions.bounce` 一档，还是 GI 另立模块 |

## 11. 自陈缺口（1603–1606）能否被现有库满足

| 自陈内容 | 归属判定 | 落地路径 |
|---|---|---|
| `LightMap` 整段（格点烘焙、太阳盘采样、一次弹射、按分辨率铺格、3×3 去噪）在案例里 | **现有库不满足，需新建 toolkit `3d::render::lightmap`**（§3.1）；非 SDK、非 common | 按 §3.1 签名收编；案例只留分辨率档、视半径、弹射增益、样本数等样式参数 |
| 「按需重烘 + 降采样预览」脏标记口径：过期判定与预览分辨率靠案例自算（`Params::stamp` / `rebake`） | **部分可入库**：`stamp` 版本戳一致性判定下沉 toolkit；脏标记、拖动态、预览倍率/下限与全质触发留案例（§3.1、§3.3 预览段） | 库出一致性判定数据，案例持有 dirty/preview 状态 |
| 逐像素查表能力 | 依赖 SDK G2 逐像素回调（§2 G2）；落地前维持「切格 + 格点色插值」通路 | G2 补齐后再退化为真逐像素取样 |
| 面光圆盘采样复用 | 新采样原语随 lightmap 入库；后续 `light::area` 可复用同一 `disk_sample` | 落点待 A2 目录仲裁 |

## 12. 搬迁后案例侧留什么（可执行口径）

- **案例保留**：`mod spec` 全部常量（§5）、`Params` 默认值与滑条范围、`Mode`/`Knob`/`Row` 开关与文案、事件/键位、面板行与读数、帧编排与装配、预览视图、验收日志、`Caster` 装配与摆放、拖动预览状态。
- **案例调用点**：`LightMap::new/resize/bake/project/direct_at/bounce_at/visibility_at`；`BakeOptions` 填案例数值；`ShadowMaps::rebuild` / `DecalSet::rebuild` / `shadow_casters` 复用既有 toolkit；球/网格/灯/相机走 common 件。
- **删除的本地件**：`project_point` 投影式（待 G4）、`ray_hits_sphere`/`occluded` 求交（改 Ray）、`basis`（改公开基件）、光照手算公式（改 `irradiance`）、`vertex`/`panel_metrics`/`Caster::model` 薄包装；`disk_sample`/`scruff`/`bounce_irradiance`/`smooth`/`stamp` 随模块下沉。
- **搬迁验收**：`cargo build -p geom23-demo-win --example shadow_Lightmap` 通过；`GEOM23_MODE` 四个取值均可跑；`M` 键四口径轮换；帧 2/60 采样像素与搬迁前基线一致（四口径各留一份文本读数，不存位图）。
