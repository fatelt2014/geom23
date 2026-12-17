# USD 整改清单

> 依据：`00_doc/00_必读/03_geom23 USD 规范.md`
> 范围：全仓自有 `.rs`（不含 `vendor/` 第三方）。
> 记录日期：2026-12-16
> 内容：逐文件对照 USD 语义后登记的不符项与整改结果；整改已完成，逐项打钩（✅）。

## 读法

- **位置**写作 `文件:行`，可直接跳转。
- **规范**给出 `03_geom23 USD 规范.md` 的条款号。
- 整改完一项，把该条勾掉；改完后再保留首行 `// 符合USD标准`。
- A–D 是**根因文件**（模型 / 命名 / 接口定义处）；E 是**受影响的调用点**（随根因一起改，本身不另立语义）。

## 标记状态说明

上一轮逐文件检查时，给自有 `.rs` 首行统一加了 `// 符合USD标准`。下列文件曾存在本清单所记的语义不符；本轮已按清单逐项整改完成，首行标记保留，语义以本清单与 USD 规范为准。

## 汇总

| 类别 | 文件数 | 主要规范 |
|---|---:|---|
| A 灯光模型（四类简化 vs 六种灯 + Shaping） | 5 | §10、§18、§27.2 |
| B 场景级 ambient 与自建天空（应为 DomeLight） | 7 | §10.4、§13 |
| C 材质 / 透射 / albedo 命名 | 11 | §8、§18 |
| D 光追侧灯光与环境光传递 | 4 | §10、§27.2 |
| E 受影响的调用点（间接） | 20 | — |
| F Blender 加载失败专项 | 8 | §8、§12、§13、§27.9 |

---

## A. 灯光模型（§10 / §18 / §27.2）

### ✅ A1 `01_geom23_sdk/render/src/light.rs`
- `Light` 只有 `Sun / Point / Spot / Area` 四类（`L165`），缺 USD 六种灯中的 `Dome`、`Disk`、`Cylinder`。
- 把「聚光」做成独立 `Spot` 类型并自带 `inner_deg / outer_deg` 半角（`L91–101`）；USD 没有单独聚光灯类型，是**任意灯 + `Shaping { cone_angle_deg, cone_softness, focus }`**。
- `Point/Spot.falloff_radius`（`L73`、`L98`）是求值衰减参考半径，不是 USD `inputs:radius`（发光体半径）；类型里没有 USD `LightAsset` 的 `exposure` / `normalize` 语义，`intensity` 只是 `0..=INTENSITY_MAX` 相对滑条。
- 规范：§10（六种灯 / `Shaping` / `radius` 定义 / 强度归一化）、§18、§27.2。
- 建议：求值层改名为非 USD 概念（如 `EvalLight`），或直接消费 `geom23_usd::light::LightAsset`；不要保留与 USD 同名却不同义的简化类型。

### ✅ A2 `02_geom23_toolkit/handler/light.rs`
- `LampShape` 只有四类 `Sun / Point / Spot / Area`（`L25` 起），命名 `Sun`、`Spot`、`Area` 不对应 USD 的 `DistantLight`、`Shaping`、`RectLight`；缺 `Dome / Disk / Cylinder`。
- `Area { half: (f32, f32) }` 用半长，不是 USD `width/height` 全长；`Spot { inner_deg, outer_deg }` 用内外半角，不是 `Shaping` 的 `cone_angle_deg/cone_softness`。
- 规范：§10、§18。
- 建议：把手模型按 USD 灯种类 + `Shaping` 重构，或改名为纯 UI 术语并与 USD 字段断开联想。

### ✅ A3 `02_geom23_toolkit/3D/src/light/set.rs`（及 `light/mod.rs` 导出）
- 类型 `LightSet<L>` 与 USD 已废弃的 `LightSet{lights,targets}` 同名；规范 §22.17 要求灯链接一律用 `CollectionAPI:lightLink`。这里虽只是 UI 容量列表，但同名会被当作 USD 语义。
- 规范：§22.17、§4.2（命名不得占用 USD 概念）。
- 建议：改名（如 `LampList`）或在文档/类型名上明确与 USD 灯组无关。

### ✅ A4 `03_geom23_demo/00_scene/01_light/mod.rs`
- `LampKind` 只有四类（`L70`）：`Sun / Point / Spot / Area`；缺 `Dome / Disk / Cylinder` 与 `Shaping`。
- `Lamp` 用并集字段表达各灯参数，含自造朝向 `aim_deg: (f32, f32)`（`L91`）；USD 要求朝向只由节点变换（`xform`）决定，**禁止另设朝向字段**（§10.1）。
- `Lamp.half` 是半长，不是 `RectLight.inputs:width/height` 全长。
- `Lighting::apply` 把天空求值结果写进 `scene.ambient`（`L559` 起），违反 §10.4。
- 规范：§10.1、§10.4、§18、§27.2。

### ✅ A5 `03_geom23_demo/00_scene/01_light/params.rs`
- 面板参数表按四类灯组织：`LampField::InnerDeg / OuterDeg / HalfW / HalfH`（`L27` 起），无 `Shaping`、`Dome`、`Disk`、`Cylinder` 对应项。
- `LampField::Radius` 面板标签「半径」对应的是求值衰减半径，不是 USD 发光体半径，易混。
- 文件头仍引用已收口的「§5.5（四种灯语义）」。
- 规范：§10、§18。

---

## B. 场景级 ambient 与自建天空（§10.4）

### ✅ B1 `01_geom23_sdk/render/src/scene.rs`
- `Scene.ambient: f32`（`L352`）是场景级环境光标量，§10.4 **明确禁止**（环境照明必须是 `Dome`）。
- `Sky { horizon, zenith }`（`L317`）与 `Object/Material` 一起构成自建场景模型，环境照明不是 USD `DomeLight`。
- `Material.transmission: f32`（`L131`）不是 `UsdPreviewSurface` 输入（§8 禁止用 transmit 冒充 `opacity`）；同时缺 `opacity` / `opacityThreshold` / `emissiveColor` 等 USD 输入。
- 规范：§10.4、§8、§13、§18。

### ✅ B2 `01_geom23_sdk/render/src/sky.rs`
- 自建整套天空/大气/环境光模型：`SunState`、`SunDesc`、`AtmosphereDesc`、`AmbientLighting`（`L519`）、`AmbientDesc`（`L533`）、`SkyLight::apply_scene`（`L764`）把结果写入 `scene.ambient` / `scene.sky`。
- 环境照明不是从 `DomeLight` 资产来的，而是 `AmbientDesc` 三图权重 + 标量辐照度；违反 §10.4「环境照明必须是 `Dome`」。
- 规范：§10.4、§13。
- 建议：程序天空可作为 `DomeLight` 的实现细节，但场景真值应是 `DomeLight` 资产，渲染器只从 USD 资产取环境光。

### ✅ B3 `01_geom23_sdk/render/src/soft/mod.rs`
- 软光栅着色入口带 `ambient` 形参、直接吃 `Vec<Light>` 简化枚举（`Sun/Point/Spot/Area`）与 `scene.ambient`。
- 规范：§10、§10.4。

### ✅ B4 `01_geom23_sdk/render/src/soft/viewport.rs`
- `SoftViewport.ambient: f32`（`L37`）、`set_ambient`（`L119`）以标量环境光为一等接口。
- 规范：§10.4。

### ✅ B5 `01_geom23_sdk/render/src/gpu/viewport.rs`
- `Look.ambient: f32`（`L297`）、`set_ambient`（`L1406`）、`GPU_AMBIENT` 与着色器环境项都按标量 ambient 传。
- 规范：§10.4。

### ✅ B6 `01_geom23_sdk/render/src/pipeline.rs`
- `ViewportRenderer::set_ambient(&mut self, _ambient: f32)`（`L384`）把场景级环境光写进渲染器接口。
- `Shading { metallic, roughness }`（`L59`）是简化表面参数，不是 `UsdPreviewSurface` 节点树（§8）。
- 规范：§10.4、§8。

### ✅ B7 `01_geom23_sdk/render/src/ibl.rs`
- `ambient_diffuse`（`L88`）/ `ambient_specular`（`L104`）以场景级 ambient 命名并作形参；USD 侧环境辐射应来自 `DomeLight`。
- 参数名 `albedo`（`L89`、`L128`）与 USD `diffuseColor` 命名不一致。
- 规范：§10.4、§18。

---

## C. 材质 / 透射 / albedo 命名（§8 / §18）

### ✅ C1 `01_geom23_sdk/render/src/pbr.rs`
- `Material.albedo`（`L26`）字段名是 `albedo`，与 `scene.rs` 自述「禁止再出现 `albedo`」及 §18 的 `diffuseColor` 不一致；`Material::new(albedo, ...)`、`f0_of(metallic, albedo)` 同步受影响。
- `Material.transmission` 是渲染器私有透射标记（`L34`），不是 `UsdPreviewSurface` 输入；`ambient_term`（`L192`）/`specular_ambient`（`L219`）直接吃场景级 ambient。
- 规范：§8、§18（`Surface.diffuse_color → inputs:diffuseColor`、`opacity` 非 transmit）。

### ✅ C2 `02_geom23_toolkit/3D/src/material/pbr.rs`
- `PbrParams.albedo`（`L17`）应为 USD `diffuseColor` 语义命名；`PbrError::AlbedoOutOfRange`、`PbrError::AoOutOfRange`（`L31–38`）中 `Ao` 是旧名，字段已叫 `occlusion`，错误名与 USD `occlusion` 不一致。
- 规范：§18、§27.8（命名自查）。

### ✅ C3 `02_geom23_toolkit/3D/src/render/raytrace.rs`
- 光追自建材质/图元模型：`Sphere`、`Cube`、`Triangle`、`Ground` 字段用 `albedo`、`spec`、`transmission`；`Material`（`L349`）也是 `albedo/metallic/roughness/ior/transmission` 扁平结构，不是 `UsdPreviewSurface`。
- `RaytraceParams.ambient: f32`（L368）是场景级环境光标量（§10.4）。
- 规范：§8、§10.4、§18。

### ✅ C4 `02_geom23_toolkit/3D/src/render/raytrace/material.rs`
- 材质求值直接消费 `transmission`、`occlusion` 等扁平字段；`transmission` 透射语义非 USD `opacity`（§8）。
- 规范：§8、§18。

### ✅ C5 `02_geom23_toolkit/3D/src/render/raytrace/bvh.rs`
- BVH 命中记录携带 `albedo` / `transmission`（`L251–279`），是简化材质模型的传导点。
- 规范：§8、§18。

### ✅ C6 `02_geom23_toolkit/3D/src/render/raytrace/refract.rs`
- 以 `transmission` 作为是否折射的开关（与 USD `opacity` / 透射扩展无关）。
- 规范：§8（禁止 transmit 冒充 opacity）。

### ✅ C7 `02_geom23_toolkit/3D/src/render/raytrace/tracer.rs`
- 使用 `albedo` / `transmission` / `params.ambient` 直接求值。
- 规范：§8、§10.4、§18。

### ✅ C8 `02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`
- `pub ambient: [f32; 3]`（`L108`）以场景级环境项作为积分器入参。
- 规范：§10.4。

### ✅ C9 `02_geom23_toolkit/engine/src/renderer/pass.rs`
- `albedo`（`L194`）、`ambient: f32`（`L252`）、`ground_albedo`（`L262`）为自建通道结构，非 USD 材质/环境光语义。
- 规范：§18、§10.4。

### ✅ C10 `03_geom23_demo/00_scene/00_model/mod.rs`
- 复核修正（2026-12-16）：案例 `Material` 改为直接持有 `geom23_usd::Surface`（16 个 `UsdPreviewSurface` 输入齐备），不再自建 `diffuse_color / metallic / roughness / tint`；`surface()` 返回 `&geom23_usd::Surface`，新增 `folded()`（`geom23_usd::fold_surface`）与 `render_surface()`（唯一折成渲染器 `SurfaceParams` 的转换点）；`tint` 删除；折射参数见 C11。
- 规范：§8、§18。

### ✅ C11 `03_geom23_demo/00_scene/00_model/materials.rs`
- 复核修正（2026-12-16）：删除 `needs_refraction()` 自报开关；玻璃预设改为携带真实透射参数——USD `inputs:ior = 1.5`（`GLASS_IOR`）+ 渲染器私有 `refraction = 0.9`（`GLASS_REFRACTION`，**不是** `inputs:opacity`）；光追案例直接读 `Material::ior()` / `Material::refraction()`，不再硬编码 `TRANSMIT_GLASS`；文档统一用 `occlusion` 等 USD 命名。
- 规范：§8、§18。

---

## D. 光追侧灯光与环境光传递（§10 / §27.2）

### ✅ D1 `02_geom23_toolkit/3D/src/render/raytrace/light.rs`
- 直接 match 简化枚举 `Light::{Sun,Point,Spot,Area}`；`area_half()` 由 `width/2`、`height/2` 反推半长；`Spot` 用 `inner_deg/outer_deg` 算锥体，未走 USD `Shaping`。
- `Point/Spot` 用 `falloff_radius` 做衰减，容易与 USD 发光半径混。
- 规范：§10、§18。

### ✅ D2 `02_geom23_toolkit/3D/src/render/raytrace/gpu.rs`
- 把 `params.ambient` 写进 uniform `t[18]`（`L66`），环境光仍是标量。
- 规范：§10.4。

### ✅ D3 `02_geom23_toolkit/3D/src/render/raytrace/gpu_v2.rs`
- 同一份简化灯光/环境光编码：`Light::Spot` / `Light::Area` 分支写 `travel` + 半长参数；文件另带 `albedo`（`L27`）与 `ground_albedo`（`L47`）字段。
- 规范：§10、§10.4、§18。

### ✅ D4 `02_geom23_toolkit/3D/src/render/raytrace/shade.rs`
- `ambient(params)`（`L36–41`）无方向信息时退回 `[params.ambient; 3]` 标量环境光。
- 规范：§10.4。

---

## E. 受影响的调用点（随根因一并改，不单独定义语义）

### 灯光 / 环境光调用点
- ✅ `03_geom23_demo/00_scene/00_model/library/example/raytrace.rs`（`scene.ambient()`、`transmission`）
- ✅ `03_geom23_demo/00_scene/00_model/library/example/showcase.rs`（`ambient()`、`Lighting`）
- ✅ `03_geom23_demo/00_scene/example/demo_mini/mod.rs`（大气写场景 `ambient()`）
- ✅（历史，案例 12-17 下线）`03_geom23_demo/demo_win/case/common/sence/stage.rs`（`ambient: 0.0`、`SkyLight`、`Light::Sun`）
- ✅（历史，案例 12-17 下线）`03_geom23_demo/demo_win/case/common/sence/mod.rs`（`world.ambient()` 测试、`transmission`）
- ✅（历史，案例 12-17 下线）`03_geom23_demo/demo_win/case/common/sence/world.rs`
- ✅（历史，案例 12-17 下线）`03_geom23_demo/demo_win/case/gfx/render.rs`（`begin(..., ambient)`、`set_ambient`、`Light::Sun`）
- ✅（历史，案例 12-17 下线）`03_geom23_demo/demo_win/src/lib.rs`（`transmission`）
- ✅ `03_geom23_demo/01_renderer/raytrace_v2/plugin.rs`（`input.ambient`、`transmission`、简化灯）
- ✅ `03_geom23_demo/01_renderer/raytrace_v2/plugin.rs`（`view.ambient`）
- ✅ `03_geom23_demo/01_renderer/raster/plugin.rs`（`input.ambient`）
- ✅ `03_geom23_demo/01_renderer/raster/lightmap.rs`（`ambient` 光照片）
- ✅ `03_geom23_demo/01_renderer/viewport/mod.rs`（`Ambient` 视图结构、`Light::Sun`）
- ✅ `03_geom23_demo/01_renderer/viewport/gpu.rs`（`ambient`、`set_ambient`）
- ✅ `03_geom23_demo/02_post/example/scene.rs`（`ambient()`、`Light::Sun`）
- ✅ `03_geom23_demo/02_post/example/mod.rs`
- ✅ `03_geom23_demo/demo_performancetest/src/bin/e_render.rs`（`Light::Sun`）
- ✅ `tools/render_case/src/main.rs`（`ambient`、`Light::Sun`、`transmission`；该文件另有既有 `post_*` 编译错误）
- ✅ `tools/gpu_probe/src/main.rs`（`ambient` / 灯光）

---

## F. Blender 加载失败专项（2026-12-17）

> 起因：`03_geom23_demo/usd` 导出的 `.usda` **Blender 加载不了**，而仓库里手写的
> `03_geom23_demo/aseets/farm_scene.usda` 能加载。逐条比对后定位到下列根因，逐条修完并用
> **Blender 4.2.1 LTS 实测**（真导入 + 真渲染）确认。

### ✅ F1 绑定关系元数据用逗号分隔 —— 整层被拒

- 位置：`01_geom23_sdk/usd_io/src/usda/writer.rs`（`rel material:binding = <...> ( bindMaterialAs = "...", strength = 0 )`）
- 症状：`strength` **不是 USD 的关系元数据**，且与 `bindMaterialAs` 用逗号并列——
  OpenUSD 的 usda 解析器只接受空白或换行分隔，直接**拒绝整个文件**（Blender 同样拒绝）。
- 修法：只写标准 `bindMaterialAs`；`strength` 不再进文件（绑定强度是本仓内部概念）。

### ✅ F2 Shader 输出未声明 —— 材质图解析不到来源

- 位置：`01_geom23_sdk/usd_io/src/usda/writer.rs`
- 症状：`token outputs:surface`（PreviewSurface）、`float3 outputs:rgb` / `float outputs:r|g|b|a`
  （UsdUVTexture）、`float2 outputs:result`（UsdPrimvarReader_float2）、`float3 outputs:result`（数学节点）
  都没声明，`Material.outputs:surface.connect` 与贴图连接**取不到来源**——Blender 里就是灰模。
- 修法：按 USD 规范补齐各 shader 的输出声明。

### ✅ F3 输入类型与官方定义不符

- `bool inputs:useSpecularWorkflow` → **`int`**（`UsdPreviewSurface` 的官方定义是 int）。
- `float inputs:scale` / `float inputs:bias`（UsdUVTexture）→ **`float4`**（标量写法 Blender 侧不按四通道解读）。
- `color3f inputs:normal` → **`normal3f`**。
- 位置：`01_geom23_sdk/usd_io/src/usda/writer.rs`；读回侧（`convert.rs`）同步兼容 float4 元组。

### ✅ F4 自造 `inputs:geom23:occlusionStrength`

- `UsdPreviewSurface` 没有 `occlusionStrength` 输入，自造 `inputs:geom23:*` 非法输入名。
- 修法：按规范 §8 写进 Shader 的 `customData`（`customData = { float occlusionStrength = 1 }`），
  读回侧（`convert.rs`）从 `customData` 读回。

### ✅ F5 出图设置写进层元数据 —— 被静默丢弃

- 位置：`01_geom23_sdk/usd_io/src/usda/writer.rs`（层头写 `renderCamera` / `renderResolution`）
- 症状：**USD 层没有这两个字段**，OpenUSD（Blender 的同源解析器）会把它们**静默丢弃**——
  文件能打开，但出图设置（相机关系 / 分辨率）等于没导出。
- 修法：按规范 §12 / §13 落在 `/World/Render` 这个 **`RenderSettings` prim** 上：
  `rel camera = </World/Cameras/Cam>` + `int2 resolution = (1280, 800)`；
  读回侧（`convert.rs`）同步支持（`TYPE_RENDER_SETTINGS` 常量见 `01_geom23_sdk/usd/src/usd.rs`）。

### ✅ F6 usda 解析器不认 OpenUSD 的带类型字典

- 位置：`01_geom23_sdk/usd_io/src/usda/parser.rs`
- 症状：OpenUSD 写的 `customData = { float occlusionStrength = 1 }`（类型 + 键 = 值）
  是标准写法，旧解析器只认 `"键": 值`，读不回来。
- 修法：解析器同时接受两种写法。

### ✅ F7 属性声明（无赋值）解析不了

- 位置：`01_geom23_sdk/usd_io/src/usda/parser.rs`
- 症状：`token outputs:surface` 这种「只声明不赋值」的合法 USDA 写法让解析器卡在等号上。
- 修法：属性允许省略 `= 值`。

### ✅ F8 DCC 适配层把上述坑全部钉住

- `02_geom23_toolkit/dcc/src/blender/validate.rs`：新增「层元数据里写 `renderCamera` / `renderResolution`」
  与「缺 `RenderSettings` prim」两条检查。
- `03_geom23_demo/usd/tests/blender_load.rs`：静态口径 + **真 Blender 加载**两层回归
  （设 `GEOM23_BLENDER` 指向 `blender.exe` 时启用，没装自动跳过）。

### 实测结论（Blender 4.2.1 LTS）

| 导出物 | Blender 读成 | 结论 |
|---|---|---|
| `03_geom23_demo/usd/demo_usd.usda` | 2 网格 + 2 Principled BSDF + 2 张带像素的贴图（UV 齐全），并**渲染出图** | ✅ |
| `00_scene` 的 showcase 导出 | 18 网格 + 13 材质，零问题 | ✅ |

---

## 附：本次已确认符合、**不在清单内**的部分

- `01_geom23_sdk/usd/**`：六种灯 + `Shaping`、`LightAsset`、`Surface` 与 `UsdPreviewSurface` 对照、`Stage` 元数据 `upAxis="Z"` / `metersPerUnit=1.0`、`instancing` / `Collection`、`Bag` 保留未知属性 —— 与规范 §10、§18、§20、§21、§22、§27 一致。
- `01_geom23_sdk/usd_io/**`：`usda` 读写、`usdz`、sidecar、导入边界做上轴/单位换算（`normalize_world`）—— 13 项验收测试通过。
- `02_geom23_toolkit/3D/src/loader/**`：OBJ / glTF 2.0 / FBX / USD 四格式；USD 不做轴交换，UV 转换只在边界；`RawMaterial` 字段已是 USD 命名（`diffuse_color` / `diffuse_color_texture`）。
- `01_geom23_sdk/core/src/math/**`：右手系、列主序、相机局部 `−Z` 前向、法线 `(M⁻¹)ᵀ`、`rotateXYZ ≡ Rz·Ry·Rx`、`upAxis` 由上层固定为 `Z`。
- 相机朝向相关：`00_scene/00_model` 的 `Aim::look_at_quat`、`render/src/camera.rs`、`00_scene/02_camera/mod.rs` 已按局部 `−Z` 视线 / `+Y` 上修正。

> 整改状态：A–E 全部完成（2026-12-16 复核：`cargo check --workspace --tests` 除 `tools/render_case` 既有 `post_*` 错误外全绿）。
> F 段（Blender 加载失败专项）完成于 2026-12-17：Blender 4.2.1 LTS 实测加载 + 渲染通过。
