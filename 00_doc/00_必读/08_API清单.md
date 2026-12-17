# 08 API 清单（SDK / Toolkit 两大类）

> **全仓唯一一份 API 总账**。两大类别：**SDK**（`01_geom23_sdk` 运行期渲染核心及其上层契约）与 **Toolkit**（`02_geom23_toolkit` 工具链，含 `engine` 工程层）。类别内再分门别类，每条给四件事：**是否完成、函数 / 模块名、中文翻译、传参与返回**，外加落点。
> 契约章按**调用面**归到某一类，落点写明真实文件在哪个 crate；最后一节是**模块底账**，按 crate 逐个文件判「有实现 / 骨架」，由 `tools/gen-api-inventory.py` 在标记间生成，勿手改。
> **最近核对 2026-12-17**：按重构后的仓库重扫一遍——`03_geom23_demo` 已拆成 `00_scene` / `01_renderer` / `02_post` / `03_edit` / `04_io` / `usd`；SDK 新增 `usd` / `usd_io` 两个 crate（现九个）；`render/src/scene/` 目录并回单文件 `scene.rs`；`3D/src/render/raytrace/{tracer,shade,frame,bvh}.rs` 四文件已并入 `integrator.rs` / `material.rs` / `pipeline.rs` / `accel.rs` + `gpu_bvh.rs`。本节三态即按这一轮落点重判，底账由生成器重跑。另外按 USD 标准补了 A3 的八条数据接口（`usd` / `usd_io`），并给**每条**加了「怎么用」一行（≤ 50 字）。

## 图例

- **✅** 已实现，函数名与清单一致，能指到具体文件
- **◐** 有实现，但接口没成（落点会列出同域的现成函数，名字对不上参考名）
- **✗** 没有实现。落点括号分三种，一看就知道缺到哪一步：
  - `（骨架：四行头 + 注释签名，未实现）` —— 签名已按标准留在文件里，动手照着填；
  - `（骨架文件：四行头在，这条还没签名）` —— 文件建好了，这一条签名还没写；
  - `（无签名，未实现）` —— 落点模块也还是空的。
- 三态是**静态判定**（比对真实 `pub fn` 名 / 同域函数 / 骨架签名），不代表跑通或压测过；真要动手以落点文件为准
- 模块底账里的 **✅ / ✗** 更硬：✅ 只代表文件里有真实代码（不等于功能完备），✗ 是骨架文件，不可调用

## 怎么用

- **要复用**：先在最后一节按路径或关键词找文件，命中 ✅ 就直接用 SDK / Toolkit 里的东西，不在上层重写（见 `05_AI代理规则契约.md`）。
- **命中 ✗（骨架）**：说明没有这个能力。按 `03` 号契约先上报——缺哪个 crate / 模块、期望签名、落在哪层，等确认再动手，不许写临时代码顶上。
- **要排期**：`◐` 的成本在封装（实现齐、接口没抽）；`✗` 的成本在算法（真缺东西）。两类不能混着排。
- **渲染器集合**（2026-12-17）：全仓渲染器只有 `00_必读/03` §29 表的四条出图路径——内置视口 · CPU 软光栅（A）/ Vulkan（B）/ GLES（C）+ 光线追踪（D）。`03_geom23_demo/01_renderer/raster`（`geom23_render_raster`，阴影贴图 / 光照贴图）是内置视口系的**内部件**，不列成本清单的一门、也不算一台渲染器（案例不许拿它出图，见 `03` §29.8）。

---

# 第一部分　SDK（运行期渲染核心）

按调用顺序分十三门。**A1–A10 与参考清单的十节一一对应、逐函数展开（一个函数一行，不合并）**：设备 → 资源与内存 → 场景与数据契约 → 着色模型与 BRDF 库 → 可插拔积分器 → 可见性与加速结构 → 帧图与 Pass → 着色器系统 → 后处理与输出 → 调试与验证；A11 / A12 是本仓独有的编辑器交互与文档纪律，A13 是生成器写的模块底账。

## A1　设备、上下文、命令

> 按参考清单第 1 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：起手 `Instance::enumerate_adapters()` 挑适配器、`Adapter::create_device()` 建设备（`gpu/src/{instance,adapter}.rs`），出图是 `Swapchain::create` → `acquire_next_image()` → 录制 → `present`。⚠ `present` / `resize` / 命令录制只到「同域有实现、没按参考名」那一层，按落点调 `create` 一类函数；`DestroyDevice` / `QueryDeviceCapabilities` / 同步原语（栅栏、信号量）都**调不到**，别在案例里自造。

- **✅ `CreateDevice`** — 创建渲染设备，初始化后端
  - 传参：`self`
  - 返回：`Result<crate::device::Device, GpuError>`
  - 落点：`01_geom23_sdk/gpu/src/adapter.rs`
  - 怎么用：`create_device()` 一步建；失败收 `GpuError`，别重试。

- **✗ `DestroyDevice`** — 销毁设备，释放后端资源
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/device.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✅ `EnumerateAdapters`** — 枚举可用 GPU/适配器
  - 传参：`self`
  - 返回：`Result<Vec<Adapter>, GpuError>`
  - 落点：`01_geom23_sdk/gpu/src/instance.rs`
  - 怎么用：启动时调一次，取可用适配器再建设备。

- **✗ `QueryDeviceCapabilities`** — 查询设备特性支持情况
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/device.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `QueryRayTracingSupport`** — 查询硬件光追支持
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/caps.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateQueue`** — 创建图形/计算/拷贝队列
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `CreateCommandBuffer`** — 创建命令缓冲区
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：走落点 `create`；一帧一个，别跨帧复用。

- **◐ `BeginCommandBuffer`** — 开始录制命令
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：与 `End` 成对；录制前必调，不许嵌套。

- **◐ `EndCommandBuffer`** — 结束录制命令
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：提交前必调；漏调则这一帧整体无效。

- **◐ `SubmitCommandBuffer`** — 提交命令缓冲区到队列
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：`End` 之后调，一帧一次；提交完才 `acquire`。

- **✗ `WaitQueueIdle`** — 等待队列空闲
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateFence`** — 创建同步栅栏
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `WaitFence`** — 等待栅栏信号
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateSemaphore`** — 创建信号量
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `SignalSemaphore`** — 发出信号量
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `WaitSemaphore`** — 等待信号量
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `CreateSwapchain`** — 创建交换链
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/swapchain.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：窗口建好后调一次；尺寸变化走 `resize`。

- **✅ `AcquireNextImage`** — 获取下一帧交换链图像
  - 传参：`mut self, device, semaphore`
  - 返回：`Result<u32, GpuError>`
  - 落点：`01_geom23_sdk/gpu/src/swapchain.rs`
  - 怎么用：每帧开头调，拿索引；重建交换链后要重调。

- **◐ `PresentSwapchain`** — 提交交换链图像到屏幕
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/swapchain.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：帧末调；present 前必须已 `acquire` 过。

- **◐ `ResizeSwapchain`** — 调整交换链尺寸
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/swapchain.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：缩放后随 `acquire` 一起重建，别只改尺寸。

## A2　资源与内存

> 按参考清单第 2 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：真正能直调的是 `CopyBuffer`（`gpu/src/command.rs`）；建缓冲 / 建贴图 / 映射 / 上传全部是 `◐`，走落点同域的 `create`，逐帧临时资源一律先进池（`render/src/resource/{buffer_pool,texture_cache,frame_pools}.rs`），别每帧新建——池子已经按 `ResourceKind` 分好类，绕开它只会把显存打满。

- **◐ `CreateBuffer`** — 创建缓冲区
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/buffer.rs`（有实现、接口没抽：同域现成函数 `create` / `new` / `with_label`，没按参考名对外暴露）
  - 怎么用：走落点 `create`；优先从 `buffer_pool` 借，不新建。

- **◐ `CreateTexture`** — 创建纹理
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/texture.rs`（有实现、接口没抽：同域现成函数 `new_2d` / `with_label` / `with_mips`，没按参考名对外暴露）
  - 怎么用：走 `texture_cache`，同一张图别重复上传。

- **◐ `CreateTextureView`** — 创建纹理视图
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/texture.rs`（有实现、接口没抽：同域现成函数 `new_2d` / `with_label` / `with_mips`，没按参考名对外暴露）
  - 怎么用：跟贴图一起建；采样前必须已有 view。

- **✗ `CreateSampler`** — 创建采样器
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/descriptor.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateRenderTarget`** — 创建渲染目标
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/targets.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateDepthStencilTarget`** — 创建深度模板目标
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/depth.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateShaderResource`** — 创建着色器资源视图
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/descriptor.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateUnorderedAccessResource`** — 创建无序访问资源
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/descriptor.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `MapBuffer`** — 映射缓冲区到 CPU
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/buffer.rs`（有实现、接口没抽：同域现成函数 `create` / `new` / `with_label`，没按参考名对外暴露）
  - 怎么用：只给上传用；`unmap` 之前别提交命令。

- **◐ `UnmapBuffer`** — 解除缓冲区映射
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/buffer.rs`（有实现、接口没抽：同域现成函数 `create` / `new` / `with_label`，没按参考名对外暴露）
  - 怎么用：写完立刻调，漏调会读到旧内容。

- **◐ `UpdateBuffer`** — 更新缓冲区数据
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/buffer.rs`（有实现、接口没抽：同域现成函数 `create` / `new` / `with_label`，没按参考名对外暴露）
  - 怎么用：逐帧小改用它，别每帧重建整个 buffer。

- **◐ `UpdateTexture`** — 更新纹理数据
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/texture.rs`（有实现、接口没抽：同域现成函数 `new_2d` / `with_label` / `with_mips`，没按参考名对外暴露）
  - 怎么用：改局部区域用它，整图替换才重建。

- **✅ `CopyBuffer`** — 拷贝缓冲区
  - 传参：`self, src, dst, regions`
  - 返回：`()`
  - 落点：`01_geom23_sdk/gpu/src/command.rs`
  - 怎么用：`gpu/src/command.rs`；拷完先插屏障再读。

- **◐ `CopyTexture`** — 拷贝纹理
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/texture.rs`（有实现、接口没抽：同域现成函数 `new_2d` / `with_label` / `with_mips`，没按参考名对外暴露）
  - 怎么用：同尺寸同格式才走它，否则改用 `blit`。

- **◐ `BlitTexture`** — 纹理 blit
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/texture.rs`（有实现、接口没抽：同域现成函数 `new_2d` / `with_label` / `with_mips`，没按参考名对外暴露）
  - 怎么用：缩放或换格式用它，采样器另配。

- **✗ `GenerateMipmaps`** — 生成 mipmap 链
  - 传参：`tex`
  - 返回：`Result<()>`
  - 落点：`01_geom23_sdk/gpu/src/mips.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `AliasResource`** — 资源内存别名复用
  - 传参：`a, b`
  - 返回：`Result<()>`
  - 落点：`01_geom23_sdk/gpu/src/alias.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `InsertBarrier`** — 插入资源屏障
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `TransitionResource`** — 资源状态转换
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `ResolveMSAA`** — 解析多重采样
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/render/src/aa/msaa.rs`（有实现、接口没抽：同域现成函数 `new`，没按参考名对外暴露）
  - 怎么用：开 MSAA 时帧末调，结果进单采样目标。

- **✗ `DestroyResource`** — 销毁资源
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/allocator.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

## A3　场景与数据契约

> 按参考清单第 3 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。
> 2026-12-17 核对：`render/src/scene/` 目录已并回单文件 `scene.rs`（现为 `Vec<Object>` + `usize` 下标，无句柄 / 抽屉 / 版本号），所以本节「场景运行时」那批 `✗` 的落点写的是 **M1 待建位置**，不是现存文件；`Create*` 六条的 `◐` 指 **USD 层已有等价资产**（`01_geom23_sdk/usd/src/`），运行期签名仍未成。

**怎么用（本门）**：造场景先走 USD 层——`Stage` + `MeshAsset` / `MaterialAsset` / `LightAsset` / `CameraAsset`（`01_geom23_sdk/usd/src/`），这是目前唯一有结构、能导出 `.usda` 的场景真值；渲染侧只能手搓 `render::Scene::new(objects, lights, dome)`（`render/src/scene.rs`），没有句柄、抽屉、命令流。⚠ `17` 号那套 `Handle` / `Drawer` / `Scene::apply` 一条都没实现，落点写的是 M1 待建位置，别按参考名调。

- **◐ `CreateScene`** — 创建场景
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/usd/src/stage.rs`（USD 层等价：`Stage` 在；运行期 `CreateScene` 签名仍未成）
  - 怎么用：用 `Stage::new()`；舞台才是场景真值。

- **◐ `CreateMesh`** — 创建静态网格
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/usd/src/geom.rs`（USD 层等价：`MeshAsset` 在；运行期签名仍未成）
  - 怎么用：`MeshAsset` 装 points/拓扑/`primvars:st`，挂 `Assets`。

- **✗ `CreateSkinnedMesh`** — 创建蒙皮网格
  - 传参：`desc`
  - 返回：`Mesh`
  - 落点：`02_geom23_toolkit/3D/src/geom/skinned.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `CreateInstancedMesh`** — 创建实例化网格
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/usd/src/instancing.rs`（USD 层等价：`Instancer` 在；运行期签名仍未成）
  - 怎么用：`Instancer` + `Collection`；原型挂 `PROTOTYPES_ROOT`。

- **◐ `CreateMaterial`** — 创建材质
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/usd/src/material.rs`（USD 层等价：`MaterialAsset` 在，16 个输入齐；运行期签名仍未成）
  - 怎么用：`MaterialAsset` 填 16 个输入，挂 `/World/Looks`。

- **✗ `CreateMaterialInstance`** — 创建材质实例
  - 传参：`base, overrides`
  - 返回：`MaterialInstance`
  - 落点：`02_geom23_toolkit/3D/src/material/instance.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `SetMaterialParam`** — 设置材质参数
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/material/mod.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `SetMaterialTexture`** — 设置材质纹理
  - 传参：`mat, slot, tex`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/3D/src/material/instance.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ConvertMetalRoughToSpecGloss`** — 金属度粗糙度转高光光泽度
  - 传参：`mat, dir`
  - 返回：`Material`
  - 落点：`02_geom23_toolkit/3D/src/material/instance.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `RegisterShadingModel`** — 注册自定义着色模型
  - 传参：`id, shader`
  - 返回：`ModelId`
  - 落点：`02_geom23_toolkit/3D/src/material/instance.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `CreateLight`** — 创建光源
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/usd/src/light.rs`（USD 层等价：`LightAsset` 在，六类灯齐；运行期签名仍未成）
  - 怎么用：`LightAsset` 六类择一，写 `/World/Lights`。

- **✗ `SetLightParam`** — 设置光源参数
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/light/mod.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `SampleAreaLight`** — 采样面光源
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/light.rs`（有实现、接口没抽：`Emitter::sample` 的 `Rect` / `Disk` / `Cylinder` 分支，没按参考名对外暴露）
  - 怎么用：面灯走 `Emitter::sample`；`Cylinder` 目前仍是点光。

- **◐ `ComputeLightAttenuation`** — 计算光源距离衰减
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/light.rs`（有实现、接口没抽：`Sphere` 分支把 `1/d²` 折进辐亮度；光栅侧同口径见 `01_geom23_sdk/render/src/light.rs`）
  - 怎么用：点灯 `1/d²` 折在辐亮度里，别再除一次 pdf。

- **◐ `CreateCamera`** — 创建相机
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/usd/src/camera.rs`（USD 层等价：`CameraAsset` 在；运行期签名仍未成）
  - 怎么用：`CameraAsset` 带 `Lens`，写 `/World/Cameras`，舞台挂相机关系。

- **✗ `SetCameraParam`** — 设置相机参数
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/camera/mod.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✅ `SetViewport`** — 设置视口
  - 传参：`self, extent, u32`
  - 返回：`()`
  - 落点：`01_geom23_sdk/gpu/src/command.rs`
  - 怎么用：在案例 `viewport::Plan` 里设，别直接改 `SoftRenderer`。

- **✗ `CreateEnvironmentMap`** — 创建环境贴图
  - 传参：`desc`
  - 返回：`EnvMap`
  - 落点：`02_geom23_toolkit/3D/src/scene/envmap.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `CreateVolumeMaterial`** — 创建体积材质
  - 传参：`desc`
  - 返回：`VolumeMaterial`
  - 落点：`02_geom23_toolkit/3D/src/material/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `CreateSplatMaterial`** — 创建高斯 splat 材质
  - 传参：`desc`
  - 返回：`SplatMaterial`
  - 落点：`02_geom23_toolkit/3D/src/material/splat.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

### A3·附　场景运行时（`00_doc/00_必读/03_geom23 USD 规范.md` 口径，M1 起落 `geom23-render` 的 `scene\` 子模块）

> 这一组是 `17` 号定的场景运行时 API，**签名与实现口径一律以 `17` §十四 为准**（那里有可编译骨架与 3 条验收测试）。本节只做台账：全部 ✗，落点写「现 `scene.rs` 的什么形态」，动手时按 `17` §14.12 的顺序替换。

- **✗ `Handle::new` / `Handle::index` / `Handle::generation`** — 句柄构造与拆解
  - 传参：`index: u32, generation: u32`
  - 返回：`Handle`（8 字节，`Copy`；`Handle::NONE` 表示无效）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1 新建；现无此类型，对象只按 `usize` 下标引用）
  - 怎么用：M1 待建；现在用 `usize` 下标取 `Scene.objects`。

- **✗ `UidAlloc::alloc` / `UidAlloc::observe`** — 稳定身份发号
  - 传参：— / `uid: Uid`
  - 返回：`Uid`（`u64` 单调递增、永不复用）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1 新建；读档后 `observe` 续号）
  - 怎么用：M1 待建；没有稳定 ID，别拿下标当身份。

- **✗ `Drawer::insert`** — 抽屉放入载荷
  - 传参：`payload: T, code: TypeCode, uid: Uid`
  - 返回：`Handle`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（无抽屉：现为 `Vec<Object>` + `usize` 下标；M1 待建）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `Drawer::get` / `Drawer::get_mut`** — 按句柄取载荷
  - 传参：`h: Handle`
  - 返回：`Option<&T>` / `Option<&mut T>`（`generation` 不匹配或已死为 `None`，不 panic）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（无抽屉：现为 `Vec<Object>` + `usize` 下标，各处 `objects[i]`；M1 待建）
  - 怎么用：M1 待建；现在直接遍历 `Scene.objects`。

- **✗ `Drawer::mark_dead`** — 第一段销毁（只标记）
  - 传参：`h: Handle`
  - 返回：`bool`（是否成功标记）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（无两段销毁；M1 待建）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `Drawer::reclaim`** — 第二段销毁（只在安全点调）
  - 传参：`h: Handle`
  - 返回：`Option<T>`（交还载荷，槽归 `Free`、`generation + 1`、meta 清空）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（无安全点回收；M1 待建）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `Drawer::iter` / `Drawer::iter_alive` / `Drawer::dead_handles`** — 三种遍历
  - 传参：—
  - 返回：`impl Iterator<Item = (Handle, &T)>` / 同上 / `impl Iterator<Item = Handle>`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（只有 `visible()` / `receiver()` 两种取用；M1 待建）
  - 怎么用：M1 待建；取用只有 `visible()` / `receiver()`。

- **✗ `SceneVersion::bump_topology` / `bump_asset` / `bump_world` / `stamp`** — 三个版本号与缓存键
  - 传参：— 
  - 返回：`()` / `u64`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1 新建；取代案例侧 `World::scene_stamp()`，语义不变：变则变）
  - 怎么用：M1 待建；没有缓存键，改场景就全量重取。

- **✗ `Scene::add_object`** — 加对象并登记身份
  - 传参：`object: Object`
  - 返回：`Handle`（内部 `UidAlloc::alloc` + 双向索引 + `bump_topology`）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（现只有 `Scene::new(objects, lights, ambient)` 一次性构造）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `Scene::set_transform` / `set_visible` / `set_material`** — 改对象（唯一合法入口）
  - 传参：`h: Handle, transform/visible/material`
  - 返回：`bool`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1；内部 bump 对应版本号，禁业务直接 `get_mut` 改）
  - 怎么用：M1 待建；现在直接改 `Object` 字段。

- **✗ `Scene::remove_object`** — 第一段销毁
  - 传参：`h: Handle`
  - 返回：`bool`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1；案例侧现在直接 `objects.remove(i)`）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `Scene::sweep`** — 安全点回收
  - 传参：`at: SafePoint, gpu: &mut GpuRetireQueue`
  - 返回：`SweepReport { reclaimed, gpu_released }`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1；帧末 present 之后调一次）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `Scene::objects` / `Scene::alive` / `Scene::visible`** — 三种取用
  - 传参：—
  - 返回：`impl Iterator<Item = (Handle, &Object)>`（依次：含 `Dead` / 只 `Occupied` / 只 `Occupied` 且 `visible`）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（现 `visible()` 返回 `(usize, &Object)`，M1 换成 `Handle`）
  - 怎么用：现在用 `visible()` / `receiver()`，其余 M1 补。

- **✗ `Scene::uid_of` / `Scene::handle_of`** — 身份互查
  - 传参：`h: Handle` / `uid: Uid`
  - 返回：`Option<Uid>` / `Option<Handle>`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1；命令与存档只走这两个）
  - 怎么用：M1 待建；身份互查暂无替代。

- **✗ `Scene::stamp` / `Scene::publish`** — 缓存键与快照
  - 传参：—
  - 返回：`u64` / `Arc<SceneSnapshot>`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1 拷贝发布；M2 起资源 `Arc` 化后只拷指针）
  - 怎么用：M1 待建；快照就是 `Scene` 克隆。

- **✗ `SceneCommand`（`SetTransform` / `SetVisible` / `SetMaterial` / `AddObject` / `RemoveObject`）** — 场景命令
  - 传参：全部按 `uid` 寻址
  - 返回：—
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1 建类型，M4 接日志与落盘）
  - 怎么用：M1 待建；命令流暂无，直接改结构体。

- **✗ `command::encode` / `command::decode`** — 命令编解码
  - 传参：`cmd: &SceneCommand, out: &mut Vec<u8>` / `bytes: &[u8]`
  - 返回：写入字节数 / `Option<(SceneCommand, usize)>`（未知 `op` 也要能按 `len` 跳过）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（`encode` 已能编译，`decode` 是 `todo!`）
  - 怎么用：M1 待建；没有命令编解码。

- **✗ `Scene::apply` / `Scene::apply_pending`** — 命令落地
  - 传参：`cmd: &SceneCommand` / —
  - 返回：`bool` / 已应用条数
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M1；UI 编辑与日志重放共用这一份）
  - 怎么用：M1 待建；改场景即时生效。

- **✗ `Journal::push` / `Journal::drain`** — 命令日志攒与抽
  - 传参：`cmd: &SceneCommand` / `out: &mut Vec<SceneCommand>`
  - 返回：`Result<usize, usize>`（满时返回还欠的字节数，不丢命令）/ `(消费字节数, 条数)`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M4；默认环形 64 KB）
  - 怎么用：M1 待建；撤销 / 重做得自己记。

- **✗ `Quota::class_bytes` / `Quota::target_percent`** — 四类配额与内存档目标
  - 传参：`class: Class` / `level: MemoryLevel`
  - 返回：`u64` 字节 / `u64` 百分比（100 / 60 / 30）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M5；几何 40 / 纹理 40 / RT 15 / 缓存 5）
  - 怎么用：M1 待建；显存按各池现状统计。

- **✗ `GpuRetireQueue::retire` / `GpuRetireQueue::drain`** — GPU 延迟释放
  - 传参：`handle_key: u64, frames: u8, now_frame: u64` / `now_frame: u64`
  - 返回：`()` / `Vec<u64>`（到期可删）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M3；队列宽度 = swapchain 图像数 + 1）
  - 怎么用：M1 待建；删除后等一帧再释放。

- **✗ `Registry::register` / `Registry::node` / `Registry::note_unknown`** — 类型注册（4 回调）
  - 传参：`info: &'static NodeTypeInfo` / `code: TypeCode` / `code: TypeCode`
  - 返回：`()` / `Option<&'static NodeTypeInfo>` / `()`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M2；未知 code 跳过并计数，不整档失败）
  - 怎么用：M1 待建；类型靠 `TypeCode` 手传。

- **✗ `archive::write_object` / `read_object` / `write_material` / `read_material`** — 对象与材质编码
  - 传参：`object/material, w: &mut Writer` / `r: &mut Reader`
  - 返回：`()` / `Result<T, ArchiveError>`
  - 落点：`01_geom23_sdk/render/src/scene.rs`（M4；存档与 `AddObject` 命令共用一份）
  - 怎么用：M1 待建；存读走 USD 的 `Stage`。

- **✗ `Projection::fill`** — 给 ArkTS 的只读行投影
  - 传参：`scene: &Scene, visible_only: bool`
  - 返回：写入行数（`#[repr(C)]` POD 行 + 名字块）
  - 落点：`01_geom23_sdk/render/src/scene.rs`（无投影行；`01_geom23_sdk/usd/src/camera.rs` 只有 `CameraAsset`）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

**A3·USD 数据接口（2026-12-17 按 USD 标准补）**：这八条是「USD 文件 / 舞台」真正的出入口，全部 `✅`，跑在 `01_geom23_sdk/usd` 与 `usd_io` 两个 crate 上；上面那批 `Create*` 的 USD 等价物就是它们。

- **✅ `LoadUsd`** — 读 USD 文件成舞台
  - 传参：`path: &Path, limits: &Limits`
  - 返回：`Result<Loaded, IoError>`（`Loaded` 带 `Stage` 与诊断）
  - 落点：`01_geom23_sdk/usd_io/src/file.rs::load`（另有 `load_bytes` 吃内存）
  - 怎么用：`file::load(path, &Limits::default())`，舞台与诊断一起回。

- **✅ `SaveUsd`** — 舞台写回 USD 文件
  - 传参：`path: &Path, stage: &Stage, sidecar: Option<Sidecar>`
  - 返回：`Result<Saved, IoError>`（`.usdz` 走 `save_usdz`）
  - 落点：`01_geom23_sdk/usd_io/src/file.rs::save`
  - 怎么用：`file::save(path, &stage, None)`；带贴图就传 sidecar。

- **✅ `ImportUsda`** — 从文本解析 `.usda`
  - 传参：`src: &str, limits: &Limits, diags: &mut Diagnostics`
  - 返回：`Result<Stage, IoError>`
  - 落点：`01_geom23_sdk/usd_io/src/usda/mod.rs::import`
  - 怎么用：内存有文本就调它；失败先看 `diags` 再看 IoError。

- **✅ `ExportUsda`** — 舞台序列化成 `.usda` 文本
  - 传参：`stage: &Stage`
  - 返回：`String`
  - 落点：`01_geom23_sdk/usd_io/src/usda/mod.rs::export`
  - 怎么用：`usda::export(&stage)` 直接落盘，别自己拼语法。

- **✅ `ValidateStage`** — 舞台自检
  - 传参：`diags: &mut Diagnostics`
  - 返回：`bool`（无错为真，警告不算错）
  - 落点：`01_geom23_sdk/usd/src/stage.rs::Stage::validate`
  - 怎么用：入库与导出前各调一次，有错就不写文件。

- **✅ `EvaluateStage`** — 舞台求值成绘制项
  - 传参：`stage: &Stage, time: f64, diags: &mut Diagnostics`
  - 返回：`Option<DrawScene>`（`None` 表示被诊断拒掉）
  - 落点：`01_geom23_sdk/usd/src/eval.rs::evaluate_stage`
  - 怎么用：出图前调一次，`DrawScene` 就是渲染侧唯一输入。

- **✅ `ResolveBinding`** — 沿父链解析材质 / 子集绑定
  - 传参：`node: NodeId, subset: Option<&str>, stage: &Stage, purpose: Option<Purpose>`
  - 返回：`Option<Binding>`（弱到强，最近的赢）
  - 落点：`01_geom23_sdk/usd/src/binding.rs::resolve_binding`
  - 怎么用：取材质走它，别自己沿父链找绑定。

- **✅ `XformCacheWorld`** — 世界矩阵缓存
  - 传参：`nodes: &[Node], time: f64`
  - 返回：逐节点 `Mat4`（`op_order` 与 `resetXformStack` 已算进）
  - 落点：`01_geom23_sdk/usd/src/stage.rs::XformCache::{update, world}`
  - 怎么用：`update` 一次再逐节点 `world(i)`，别自己乘父链。

## A4　着色模型与 BRDF 库

> 按参考清单第 4 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：所有着色只调 `render/src/brdf.rs::brdf` 与 `render/src/pbr.rs`（`ggx_d` / `smith_g1` / `fresnel` / `mis_weight` / `rr_probability`）；光追侧经 `raytrace/material.rs` 的 `Material` trait 转调，不另写一份。要加新着色模型就加在 `brdf.rs`，再让 GPU 内核逐式复刻。⚠ IBL 一族（`CreateIBL` 那批）仍是 `✗`，别看到 `ibl.rs` 就以为有了。

- **◐ `EvalBRDF`** — 求值 BRDF
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/render/src/brdf.rs::brdf`（全库唯一实现）；`02_geom23_toolkit/3D/src/render/raytrace/material.rs` 的 `Material::eval` 转调它，没按参考名对外暴露
  - 怎么用：只调 `brdf::brdf`；GPU 内核逐式复刻，不另写。
  - 收编：`02_geom23_toolkit/3D/src/render/raytrace/material.rs` 的 `Material::{eval, eval_direct, sample, pdf}` 调 SDK `brdf` / `pbr` 求值（2026-12-15 20:16 收编；`brdf.rs` 仍为唯一公式实现）

- **◐ `EvalDiffuseLambert`** — Lambert 漫反射
  - 传参 / 返回：—（没按参考名成接口）
  - 落点：`01_geom23_sdk/render/src/brdf.rs::brdf` 的漫反射支；`raytrace/material.rs` 的 `Material::eval` 转调
  - 怎么用：`brdf` 的漫反射支，已扣金属与菲涅耳。

- **◐ `EvalSpecularCookTorrance`** — Cook-Torrance 镜面反射
  - 传参 / 返回：—（没按参考名成接口）
  - 落点：`01_geom23_sdk/render/src/brdf.rs::brdf` 的镜面支；`raytrace/material.rs` 的 `Material::eval` 转调
  - 怎么用：`brdf` 的镜面支，`D/G/F` 一概从 `pbr` 取。

- **✅ `EvalGGX_D`** — GGX 法线分布函数
  - 传参：`ggx_d(n_dot_h: f32, alpha: f32) -> f32`
  - 落点：`01_geom23_sdk/render/src/pbr.rs::ggx_d`（`brdf.rs` 内联同一份）；`raytrace/material.rs` 的 `Material::eval` 转调
  - 怎么用：调 `pbr::ggx_d`；`α = roughness²` 不许自己算。

- **◐ `EvalSmith_G`** — Smith 几何遮蔽函数
  - 传参 / 返回：—（没按参考名成接口）
  - 落点：`01_geom23_sdk/render/src/pbr.rs::smith_g1`；`raytrace/material.rs` 的 `Material::eval` 转调
  - 怎么用：调 `pbr::smith_g1`，合成取 `G₁(v)·G₁(l)`。

- **◐ `EvalSchlick_F`** — Schlick 菲涅尔近似
  - 传参 / 返回：—（没按参考名成接口）
  - 落点：`01_geom23_sdk/render/src/brdf.rs::fresnel`；`raytrace/material.rs` 的 `Material::eval` 转调
  - 怎么用：调 `brdf::fresnel`，`F₀` 由 `f0_of` 给。

- **◐ `ComputeF0`** — 计算基础反射率 F0
  - 传参 / 返回：—（没按参考名成接口）
  - 落点：`01_geom23_sdk/render/src/brdf.rs` 的 `f0_of`（金属度混基色，见公式清单第 5 条）
  - 怎么用：`f0_of` 按金属度混基色；`ior≠1.5` 要换口径。

- **◐ `ComputeDiffuseWeight`** — 计算漫反射能量权重 1-F
  - 传参 / 返回：—（没按参考名成接口）
  - 落点：`01_geom23_sdk/render/src/brdf.rs::brdf` 的 `f_d = (1−F̄)(1−m)·base/π` 一段
  - 怎么用：`(1−F̄)(1−m)` 在 `brdf` 里算，别另写一遍。

- **✗ `EvalNPRToonStep`** — 卡通色阶化着色
  - 传参：`ndl, steps`
  - 返回：`f32`
  - 落点：`02_geom23_toolkit/3D/src/material/npr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EvalNPRRamp`** — Ramp 贴图着色
  - 传参：`ndl, ramp`
  - 返回：`[f32; 3]`
  - 落点：`02_geom23_toolkit/3D/src/material/npr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EvalNPROutline`** — NPR 描边
  - 传参：`mesh, mvp, width`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/3D/src/material/npr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EvalNPRRimLight`** — NPR 边缘光
  - 传参：`n, v, power`
  - 返回：`f32`
  - 落点：`02_geom23_toolkit/3D/src/material/npr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EvalNPRCustom`** — 自定义 NPR 着色
  - 传参：`model, ctx`
  - 返回：`[f32; 3]`
  - 落点：`02_geom23_toolkit/3D/src/material/npr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EvalVolumeMaterial`** — 体积材质求值
  - 传参：`mat, p`
  - 返回：`[f32; 3]`
  - 落点：`02_geom23_toolkit/3D/src/material/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EvalSplatMaterial`** — 高斯 splat 材质求值
  - 传参：`mat, dir`
  - 返回：`[f32; 3]`
  - 落点：`02_geom23_toolkit/3D/src/material/splat.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `GenerateBRDFLUT`** — 生成 BRDF LUT
  - 传参：`size`
  - 返回：`Texture`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `GenerateIrradianceMap`** — 生成辐照度图
  - 传参：`env, size`
  - 返回：`Texture`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `GeneratePrefilteredEnvMap`** — 生成预过滤环境贴图
  - 传参：`env, mips`
  - 返回：`Texture`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ProjectSH`** — 投影球谐系数
  - 传参：`env, order`
  - 返回：`[f32; 9]`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EvalSH`** — 求值球谐光照
  - 传参：`coef, n`
  - 返回：`[f32; 3]`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `SampleIrradianceMap`** — 采样辐照度图
  - 传参：`map, n`
  - 返回：`[f32; 3]`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `SampleLightmap`** — 采样 Lightmap
  - 传参：`map, uv`
  - 返回：`[f32; 3]`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `SampleReflectionProbe`** — 采样反射探针
  - 传参：`probe, r, rough`
  - 返回：`[f32; 3]`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

## A5　可插拔积分器

> 按参考清单第 5 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：追图只有一条路——`raytrace::integrator::trace(scene, ray, params, rng)` 出 `PathResult`，多轮靠 `accum::V2Accum` 累积，参数装 `TraceParams`，GPU 侧同口径走 `gpu_v2`；MIS 权重调 `pbr::mis_weight`，轮盘赌调 `pbr::rr_probability`。⚠ 没有 `TracePath` / `TraceRay` / `Integrate*` 这些分项函数，采样与 NEE 都在 `trace` 里内联，别按参考名拆着调。

- **✗ `CreateRasterIntegrator`** — 创建光栅化积分器
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/integrators.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CreateRayTracingIntegrator`** — 创建光线追踪积分器
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/integrators.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `CreatePathTracingIntegrator`** — 创建路径追踪积分器
  - 传参：`id`
  - 返回：`Box<dyn Renderer>`（工厂形态未抽；现为直接调用 `trace(...)`，2026-12-15 20:14 收编）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs::trace` + `accum::V2Accum`（CPU）+ `gpu_v2::GpuTable`（Vulkan）；案例适配 `03_geom23_demo/01_renderer/raytrace_v2/plugin.rs`
  - 怎么用：`trace(scene, ray, params, rng)` 一路到底，多轮靠累积。

- **✗ `CreateHybridIntegrator`** — 创建光栅+光追混合积分器
  - 传参：`id`
  - 返回：`Box<dyn Renderer>`
  - 落点：`02_geom23_toolkit/3D/src/render/integrators.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `CreateVolumeIntegrator`** — 创建体积积分器
  - 传参：`id`
  - 返回：`Box<dyn Renderer>`
  - 落点：`02_geom23_toolkit/3D/src/render/integrators.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `CreateGaussianSplatIntegrator`** — 创建高斯 splat 积分器
  - 传参：`id`
  - 返回：`Box<dyn Renderer>`
  - 落点：`02_geom23_toolkit/3D/src/render/integrators.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `RenderFrame`** — 渲染一帧
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/render/src/pipeline.rs`（有实现、接口没抽：`RenderFrame` 结构与 `aspect()` 在，没按参考名对外暴露）
  - 怎么用：装好 `RenderFrame` 交 presenter，别自己排帧。

- **✗ `IntegrateDirectLighting`** — 积分直接光照
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/light/mod.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `IntegrateShadowedDirect`** — 积分带阴影直接光
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`（直接光的 MIS 段在 `trace` 内联，见公式清单第 30~31 条）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `IntegrateIBLDiffuse`** — 积分 IBL 漫反射
  - 传参：`albedo, n, ao`
  - 返回：`[f32; 3]`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `IntegrateIBLSpecular`** — 积分 IBL 镜面反射
  - 传参：`r, roughness, f0`
  - 返回：`[f32; 3]`
  - 落点：`01_geom23_sdk/render/src/ibl.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `IntegrateSSR`** — 积分屏幕空间反射
  - 传参：`p, n, depth`
  - 返回：`[f32; 3]`
  - 落点：`01_geom23_sdk/render/src/ssr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `IntegrateSSAO`** — 积分屏幕空间环境光遮蔽
  - 传参：`p, n, depth`
  - 返回：`f32`
  - 落点：`01_geom23_sdk/render/src/ssr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `IntegratePath`** — 积分路径追踪
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs::trace`（路径即 `PathResult`，没有单独的 Integrate 步骤）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `SampleBSDF`** — 按 BSDF 采样方向
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/material.rs`（有实现、接口没抽：`Material::sample`，返回 `BsdfSample`）
  - 怎么用：调 `Material::sample`，连 `BsdfSample` 与 pdf 一起拿。

- **◐ `EvalBSDF`** — 求值 BSDF
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/material.rs`（有实现、接口没抽：`Material::eval` / `eval_direct`）
  - 怎么用：调 `Material::eval`；NEE 用 `eval_direct`。

- **◐ `PdfBSDF`** — 求值 BSDF 概率密度
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/material.rs`（有实现、接口没抽：`Material::pdf`）
  - 怎么用：调 `Material::pdf`，与采样共用 `branch_split`。

- **◐ `SampleLight`** — 采样光源
  - 传参：`LightSample::sun(dir, radiance, visibility) -> LightSample`；`pbr::sun_disk_dir(sun, t, b, tan_radius, xi) -> Vec3`
  - 返回：入射光样本（`wi / radiance / pdf / visibility`）或方向
  - 落点：`01_geom23_sdk/render/src/pbr.rs`（解析光与圆盘采样已实现；面光/聚光的面积采样未接）
  - 怎么用：灯表逐盏 `Emitter::sample`，再除以盏数。

- **◐ `NextEventEstimation`** — 下一事件估计直接光
  - 传参：`pbr::direct(&Material, n, v, &LightSample) -> [f32;3]`
  - 返回：线性 RGB
  - 落点：`01_geom23_sdk/render/src/pbr.rs::direct`；光追里由 `tracer.rs::radiance` 组装样本并乘面板裁出的那一支
  - 怎么用：在 `trace` 直接光段里，权重按公式清单第 30 条。

- **✅ `ComputeMISWeight`** — 计算多重重要性采样权重
  - 传参：`mis_weight(pdf_a: f32, pdf_b: f32) -> f32`
  - 落点：`01_geom23_sdk/render/src/pbr.rs::mis_weight`（`3D/.../raytrace/mis.rs` 仍是骨架，调用点用 SDK 这份）
  - 怎么用：`pbr::mis_weight(a,b)` 不平方；三路要补全分母。

- **✅ `RussianRoulette`** — 俄罗斯轮盘赌终止路径
  - 传参：`rr_probability(luminance: f32, min: f32, max: f32) -> f32`
  - 落点：`01_geom23_sdk/render/src/pbr.rs::rr_probability`；`tracer.rs::radiance` 里按它判存活并除回 `q`
  - 怎么用：`pbr::rr_probability` 取存活率，过了起始深度才开。

- **✗ `TracePath`** — 追踪完整路径
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`（无同名函数；续径在 `trace` 主循环内联）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `TraceReflectionRay`** — 追踪反射光线
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`（无同名函数；镜面续径在 `trace` 主循环内联）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✓ `refract`** — 求折射方向 + Fresnel 权重（界面几何，不是一次性追完整条路径）
  - 传参：`incident: Vec3, normal: Vec3, ior_from: f32, ior_to: f32`
  - 返回：`Refraction { dir: Option<Vec3>, fresnel: f32, total_internal: bool }`（`dir = None` 即全内反射）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/refract.rs`；调用点 `tracer.rs::radiance` 的 `glass`
    支（反射 + 折射**两支都追**，按 \(F\) 加权，不抽签）

- **✗ `TraceGIRay`** — 追踪全局光照光线
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`（无同名函数；间接光在 `trace` 主循环内联）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `IntegrateVolume`** — 积分体积渲染
  - 传参：`ray, depth`
  - 返回：`[f32; 3]`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `RaymarchVolume`** — 体积光线步进
  - 传参：`ray, step`
  - 返回：`[f32; 3]`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `IntegrateSplat`** — 积分高斯 splat
  - 传参：`ray, gaussians`
  - 返回：`[f32; 3]`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `SortGaussians`** — 按深度排序高斯
  - 传参：`gaussians, view`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ProjectGaussians`** — 投影高斯到屏幕
  - 传参：`gaussians, view_proj`
  - 返回：`Vec<Projected>`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `SplatGaussians`** — 屏幕空间 splatting
  - 传参：`target, projected`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/volume.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

## A6　可见性与加速结构

> 按参考清单第 6 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：剔除调 `3D/src/culling.rs`（`cull_frustum` / `cull_frustum_into` / `Hiz::occluded`，深度是反 Z，见公式清单第 10 条）；求交与加速结构用 `raytrace/accel.rs::SceneAccel`（CPU 拾取/遮蔽）与 `gpu_bvh.rs::GpuBvh`（GPU），底层 AABB / BVH 在 `01_geom23_sdk/bvh`。⚠ 阴影贴图那两条是 `◐`，用前先看落点。

- **◐ `BuildBVH`** — 构建 BVH
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/accel.rs::SceneAccel::build`（CPU 拾取/遮蔽）；GPU 侧 `gpu_bvh.rs::GpuBvh::build`
  - 怎么用：CPU 用 `SceneAccel::build`，GPU 用 `GpuBvh::build`。

- **✗ `RefitBVH`** — 增量更新 BVH
  - 传参：`bvh, moved`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/accel.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `BuildBLAS`** — 构建底层加速结构
  - 传参：`scene`
  - 返回：`Accel`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/accel.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `BuildTLAS`** — 构建顶层加速结构
  - 传参：`scene`
  - 返回：`Accel`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/accel.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `UpdateTLAS`** — 更新顶层加速结构
  - 传参：`tlas, scene`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/accel.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `TraceRay`** — 光线求交
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`（无同名函数；只有 `trace(scene, ray, params, rng) -> PathResult` 一个总入口）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `TraceShadowRay`** — 阴影光线求交
  - 传参 / 返回：—（未实现）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`（无同名函数；遮蔽在 `trace` 的直接光段内联）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **◐ `BuildShadowMap`** — 构建阴影贴图
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/shadow.rs`（有实现、接口没抽：同域现成函数 `build` / `new`，没按参考名对外暴露）
  - 怎么用：阴影贴图在 `3D/src/light`；先建灯再出图。

- **◐ `SampleShadowMap`** — 采样阴影贴图
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`02_geom23_toolkit/3D/src/render/shadow.rs`（有实现、接口没抽：同域现成函数 `build` / `new`，没按参考名对外暴露）
  - 怎么用：用落点同域采样；深度反 Z，比较方向别写反。

- **✗ `BuildHiZ`** — 构建 Hi-Z 层级深度
  - 传参：`depth`
  - 返回：`HiZ`
  - 落点：`01_geom23_sdk/render/src/ssr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `QueryHiZ`** — Hi-Z 遮挡查询
  - 传参：`hiz, bounds`
  - 返回：`bool`
  - 落点：`01_geom23_sdk/render/src/ssr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ScreenSpaceRayMarch`** — 屏幕空间光线步进
  - 传参：`p, r, depth`
  - 返回：`Option<Hit>`
  - 落点：`01_geom23_sdk/render/src/ssr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✅ `FrustumCull`** — 视锥剔除（对象级 + 块级）
  - 传参：`items: &[(u32, Aabb3)]`, `frustum: &Frustum`；块级 `cull_chunks(chunks, model, frustum)`
  - 返回：`CullResult { visible: Vec<u32>, culled: u32 }`；块级 `Vec<u32>`
  - 落点：`02_geom23_toolkit/3D/src/culling.rs`（`cull_frustum` / `cull_chunks` / `transform_aabb`）
  - 怎么用：`cull_frustum(items, frustum)` 逐帧调，别缓存结果。

- **✅ `OcclusionCull`** — 遮挡剔除（Hi-Z）
  - 传参：`Hiz::from_depth(depth, w, h, bias)` 建金字塔；`occluded(rect: ScreenRect, nearest_depth: f32)`
  - 返回：`bool`
  - 落点：`02_geom23_toolkit/3D/src/culling.rs`（`Hiz`，含 4 条单测）
  - 怎么用：先建 `Hiz` 再 `occluded(rect, nearest)`，顺序反则全遮挡。
  - 口径：深度来源是软目标 `SoftTarget::depth()`（reverse-Z），GPU 档暂无深度回读
  - 说明：`01_geom23_sdk/render/src/ssr.rs` 里那份是屏幕空间反射的 HiZ，与本条不是一件事

## A7　帧图与 Pass 组合

> 按参考清单第 7 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：`FrameGraph::new()` → `import` / `transient` 登记资源 → `add_pass(label, 闭包)` 里 `read` / `write` / `after` 声明依赖 → `compile()` 拿 `CompiledGraph`（`order` / `barriers` / `slots`），别名与屏障的编译段在 `graph_compile.rs`。⚠ `ExecuteRenderGraph` 还是 `◐`：真执行在案例的 presenter 里，别以为调完 `compile` 就出图。

- **◐ `CreateRenderGraph`** — 创建帧图
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/render/src/graph.rs`（有实现、接口没抽：同域现成函数 `new`，没按参考名对外暴露）
  - 怎么用：`FrameGraph::new()` 一帧一图，跨帧别复用。

- **✅ `AddRenderPass`** — 添加渲染 Pass
  - 传参：`label: &'static str, build: impl FnOnce(&mut PassBuilder) -> Result<()>`
  - 返回：`Result<PassId>`
  - 落点：`01_geom23_sdk/render/src/graph.rs`（`FrameGraph::add_pass`；同域还有 `pass_count` / `pass_label`。**原先登记的 `pass.rs` 已在 12-14 P0-3 删除**：pass 的模型——注册、输入输出、依赖边、编译——只在 `graph.rs` 一处，`pass.rs` 是它的空壳副本）
  - 怎么用：`add_pass(label, 闭包)` 里声明读写与 `after`。

- **✅ `SetPassInput`** — 设置 Pass 输入
  - 传参：`PassBuilder::read(resource, access)` / `read_write(resource, access)`
  - 返回：`()`
  - 落点：`01_geom23_sdk/render/src/graph.rs`（`Access` 已按读写分类，`compile` 据此推屏障）
  - 怎么用：闭包里 `read(res, access)`；没读的别写。

- **✅ `SetPassOutput`** — 设置 Pass 输出
  - 传参：`PassBuilder::write(resource, access)`；资源本身由 `import`（外部）或 `transient`（帧内临时）登记
  - 返回：`()`
  - 落点：`01_geom23_sdk/render/src/graph.rs`
  - 怎么用：闭包里 `write(res, access)`，屏障由编译器补。

- **✗ `CompileRenderGraph`** — 编译帧图
  - 传参：`graph`
  - 返回：`CompiledGraph`
  - 落点：`01_geom23_sdk/render/src/graph_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `ExecuteRenderGraph`** — 执行帧图
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/render/src/graph.rs`（有实现、接口没抽：同域现成函数 `new`，没按参考名对外暴露）
  - 怎么用：`compile()` 出 `order`/`barriers`；执行仍在 presenter。

- **✗ `CullRenderGraphPasses`** — 剔除无效 Pass
  - 传参：`graph`
  - 返回：`()`
  - 落点：`01_geom23_sdk/render/src/graph_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `OptimizeRenderGraph`** — 优化帧图资源与顺序
  - 传参：`graph`
  - 返回：`()`
  - 落点：`01_geom23_sdk/render/src/graph_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `InsertBarrier`** — 插入屏障
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `TransitionResource`** — 资源状态转换
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `AliasResource`** — 资源内存别名
  - 传参：`a, b`
  - 返回：`Result<()>`
  - 落点：`01_geom23_sdk/gpu/src/alias.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `ResolveMSAA`** — 解析多重采样
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/render/src/aa/msaa.rs`（有实现、接口没抽：同域现成函数 `new`，没按参考名对外暴露）
  - 怎么用：开 MSAA 时帧末调，结果进单采样目标。

## A8　着色器系统

> 按参考清单第 8 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

>
> 注（2026-12-15 20:16）：`01_geom23_sdk/gpu/src/shader/spirv.py` 已用 V2 增强版整体替换（生成期类型自检 + `u_lt` 修复，唯一一份，由 `3D/src/render/raytrace/shaders/gen_v2.py` 与 `gpu/src/shader/` 共用），仍属**构建期**生成器，不构成运行期 `CompileShader`。

**怎么用（本门）**：着色器是**构建期**产物——改 `gpu/src/shader/spirv.py` 或 `3D/src/render/raytrace/shaders/gen_v2.py` 再重跑生成，运行期只 `create_shader_module`（落点同域）。⚠ 运行期没有 `CompileShader` / `SpecializeShader`，别把 SPIR-V 手搓进运行期代码；两档共用同一份生成器，改一处要两处一起重生成。

- **✗ `CompileShader`** — 编译普通着色器
  - 传参：`src, stage`
  - 返回：`Result<Shader>`
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `CompileRayTracingShader`** — 编译光追着色器
  - 传参：`src`
  - 返回：`Result<Shader>`
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `CreateShaderVariant`** — 创建着色器变体
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/shader.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：改生成器（`spirv.py`/`gen_v2.py`）重跑，不在运行期建。

- **✗ `BindMaterialToShader`** — 绑定材质到着色器
  - 传参：`mat, shader`
  - 返回：`Result<()>`
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ReloadShader`** — 热重载着色器
  - 传参：`shader`
  - 返回：`Result<()>`
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `GetShaderParamLocation`** — 获取着色器参数位置
  - 传参：`shader, name`
  - 返回：`Option<u32>`
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `SetShaderParam`** — 设置着色器参数
  - 传参：`shader, name, value`
  - 返回：`Result<()>`
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ReflectShader`** — 反射着色器接口
  - 传参：`shader`
  - 返回：`Reflect`
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `SpecializeShader`** — 特化着色器常量
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/shader.rs`（有实现、接口没抽：同域现成函数 `create`，没按参考名对外暴露）
  - 怎么用：常量走参数表 `P_*`，别改 SPIR-V 里的常量。

## A9　后处理与输出

> 按参考清单第 9 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：出图链是 `render::post::Chain`（默认全关）+ `render/src/aa/*`（fxaa / msaa / ssaa / taa / par）+ `present`；降噪走 `raytrace/denoise.rs`（默认 `NoDenoise` 直通）。两档对账时链子必须保持全关，否则色调映射会把差异放大（公式清单第 49 条）。⚠ `TAA` / `Denoise` 是 `◐`，落点里是现成结构不是参考名。

- **◐ `CreateDenoiser`** — 创建降噪器
  - 传参 / 返回：—（没按参考名成接口；现为 `Denoiser` trait + 具体类型）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/denoise.rs::{Denoiser, NoDenoise, BilateralDenoise}`（2026-12-15 20:16 收编；工厂函数未抽）
  - 怎么用：默认 `NoDenoise`；要双边就换 `BilateralDenoise`。

- **◐ `Denoise`** — 执行降噪
  - 传参：`linear: &mut [[f32; 3]], w: usize, h: usize`
  - 返回：`()`（原地改写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/denoise.rs::Denoiser::denoise`（`NoDenoise` 直通 / `BilateralDenoise` 双边示例，挂在 `V2Accum::resolve` 之后，2026-12-15 20:16 收编）
  - 怎么用：在 `resolve` 之后、编码之前调一次。

- **✗ `ToneMap`** — 色调映射
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/render/src/post.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `Bloom`** — 泛光
  - 传参：`hdr, threshold, radius`
  - 返回：`Image`
  - 落点：`01_geom23_sdk/render/src/post.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `TAA`** — 时间性抗锯齿
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/render/src/aa/taa.rs`（有实现、接口没抽：同域现成函数 `new`，没按参考名对外暴露）
  - 怎么用：要历史缓冲；两档对账时一律关掉。

- **✗ `ColorGrade`** — 色彩分级
  - 传参：`img, lut`
  - 返回：`Image`
  - 落点：`01_geom23_sdk/render/src/post.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ResolveHDR`** — HDR 解析
  - 传参：`hdr, target`
  - 返回：`Image`
  - 落点：`01_geom23_sdk/render/src/post.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ColorSpaceConvert`** — 色彩空间转换
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/render/src/post.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✅ `Present`** — 呈现到屏幕
  - 传参：`mut self, device, wait, image_index`
  - 返回：`Result<(), GpuError>`
  - 落点：`01_geom23_sdk/gpu/src/swapchain.rs`
  - 怎么用：帧末调；先 `resolve` 再 present。

- **✗ `SubmitXRFrame`** — 提交 XR 帧
  - 传参：`frame`
  - 返回：`()`
  - 落点：`01_geom23_sdk/gpu/src/xr.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

## A10　SDK 调试与验证

> 按参考清单第 10 节逐函数展开，一事一行；`✅` 名字能对上真实 `pub fn`；`◐` 模块有代码但没按这个名对外暴露；`✗` 是没实现，落点括号说明签名有没有。

**怎么用（本门）**：本门基本是空的——只有 `render/src/stats.rs`（帧统计）与 `gpu/src/debug_ext.rs`（注释签名，不可调）。要埋点先读 `stats.rs` 的现成计数，别自建一套计数器；RenderDoc 抓帧、资源泄漏检查都还没接。

- **✗ `ValidateRenderState`** — 验证渲染状态合法性
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/render/src/stats.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `DebugMarkerBegin`** — 调试标记开始
  - 传参：`cb, label`
  - 返回：`()`
  - 落点：`01_geom23_sdk/gpu/src/debug_ext.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `DebugMarkerEnd`** — 调试标记结束
  - 传参：`cb`
  - 返回：`()`
  - 落点：`01_geom23_sdk/gpu/src/debug_ext.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `CaptureRenderDocFrame`** — 抓取 RenderDoc 帧
  - 传参 / 返回：—（没按参考名成接口，实际签名见落点模块）
  - 落点：`01_geom23_sdk/gpu/src/debug_ext.rs`（骨架：只留注释签名 `pub fn capture_renderdoc_frame`）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `QueryGPUProfiler`** — 查询 GPU 性能计数器
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/query.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

- **✗ `CheckResourceLeak`** — 检查资源泄漏
  - 传参：`()`
  - 返回：`Vec<Leak>`
  - 落点：`01_geom23_sdk/gpu/src/debug_ext.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `AssertPipelineState`** — 断言管线状态
  - 传参：`expected`
  - 返回：`()`
  - 落点：`01_geom23_sdk/gpu/src/debug_ext.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `DumpRenderTarget`** — 导出渲染目标
  - 传参 / 返回：—（未实现）
  - 落点：`01_geom23_sdk/gpu/src/targets.rs`（无签名，未实现）
  - 怎么用：空模块；先按签名补落点，再决定谁来调。

## A11　编辑器与交互

> 通用引擎 API 目录里没有这一类：它长在本仓的 `ui` / `3D` / 案例侧，是「能干活」与「只能出图」的分水岭。

**怎么用（本门）**：十三条全部 `✅`，但都是工具/案例层的现成函数：拾取与描边在 `3D` crate（`picking.rs` / `render/outline.rs`），面板控件在 `ui/win/backend.rs`，轨道相机在 `00_scene/02_camera` 的控制器，场景树在 `3D/src/scene/{hierarchy,visibility}.rs`。按落点直调即可；⚠ 它们**不是 SDK 契约**，正式版要在 `render` / `ui` 里另立接口，别把案例函数签名当稳定 API。

- **✅ `Pick`** — 屏幕点拾取球 / 太阳标记
  - 传参：`x_px, y_px, cam, viewport`
  - 返回：`Option<usize>`
  - 落点：`3D\src\picking.rs`、`world.pick`
  - 怎么用：屏幕坐标进 `picking.rs` 发射线，命中给实例号。

- **✅ `GizmoTranslate` / `GizmoRotate` / `GizmoScale`** — 三轴手柄
  - 传参：`drag, axis, delta`
  - 返回：`Transform`
  - 落点：`3D\src\gizmo\`
  - 怎么用：三轴手柄在 `3D/src/gizmo`，选中后画。

- **✅ `DrawOutline`** — 选中描边（只画壳、保深度写）
  - 传参：`mesh, mvp, style`
  - 返回：`bool`
  - 落点：`3D\src\render\outline.rs`
  - 怎么用：选中后调 `outline.rs`；哨兵色平涂别太薄。

- **✅ `OrbitRotate`** — 左键拖动绕目标旋转
  - 传参：`dx, dy, viewport_h`
  - 返回：`()`
  - 落点：`camera\controller.rs::rotate`
  - 怎么用：拖动时给 `controller::rotate` 传像素增量。

- **✅ `OrbitPan`** — **中键/右键拖动平移**（抓画面）
  - 传参：`dx, dy, viewport_h`
  - 返回：`()`
  - 落点：`OrbitNav::pan`，`delta=(-right·dx+up·dy)·world_per_px`
  - 怎么用：中键拖动调 `OrbitNav::pan`，按屏幕空间移。

- **✅ `OrbitZoom`** — 滚轮推拉（限幅 ±0.35）
  - 传参：`delta, lines`
  - 返回：`()`
  - 落点：`zoom_by`
  - 怎么用：滚轮调 `zoom_by`，用指数步进不要线性。

- **✅ `PointerOnPanel`** — 指针是否落在面板上（事件归属仲裁）
  - 传参：`x_pt, y_pt`
  - 返回：`bool`
  - 落点：`main.rs::pointer_on_panel`；面板优先，视口不吃
  - 怎么用：先判 `pointer_on_panel` 再进场景，免误拖。

- **✅ `PanelSliderRow`** — 参数面板滑条行（自绘 4pt 轨道 + 白心手柄）
  - 传参：`label, value, min, max, text, row_h, track_dx, track_w`
  - 返回：`changed: bool`
  - 落点：`ui\win\backend.rs::slider_row`
  - 怎么用：面板一行滑杆由 `slider_row` 画，返回是否改动。

- **✅ `PanelValueColumn`** — **值列右对齐**（滑条行 / 开关行共用一列）
  - 传参：`text, row`
  - 返回：`()`
  - 落点：`slider_row` 与 `row_kv` 都右对齐到 `row.right()`
  - 怎么用：数值列复用 `slider_row`，别另起控件。

- **✅ `PanelScroll`** — 面板滚动（target/off 双量，按本帧事件消费）
  - 传参：`delta`
  - 返回：`()`
  - 落点：`backend.rs::pad`；`GEOM23_SCROLL_DEBUG`
  - 怎么用：长面板套滚动区加 `pad`，别手算偏移。

- **✅ `PanelGroups`** — 参数面板按 13 步分组标题
  - 传参：`groups`
  - 返回：`()`
  - 落点：`case\ui\panel_live.rs::left_column`
  - 怎么用：左栏分组调 `left_column`，按组折叠。

- **✅ `SceneHierarchy`** — 场景层级与可见性
  - 传参：`node, visible`
  - 返回：`()`
  - 落点：`3D\src\scene\{hierarchy,visibility}.rs`
  - 怎么用：场景树走 `hierarchy.rs`，可见性用 `visibility.rs`。

- **✅ `FrameStatsOverlay`** — 性能浮层（CPU/GPU/VRAM/帧时）
  - 传参：`stats, rect`
  - 返回：`()`
  - 落点：`panel_performance`；黑底 `rgba(0,0,0,204)`
  - 怎么用：`panel_performance` 出帧统计浮层。

## A12　文档与验收纪律

> 每个领域一个唯一口径文档；公式只有一个出处；验收清单每条都要能回答是/否。

**怎么用（本门）**：三条都是纪律项，不是代码——文档单一来源（`00_doc/00_必读/00_文档索引.md`）、公式唯一口径（`00_doc/知识库/渲染基本公式.md`）、验收清单（`12`）。交付前逐条自查，新增文档先登记索引再写内容。

- **✅ `DocSingleSource`** — 每个领域只有一个「唯一口径」文档，别处只许引用
  - 传参：`domain`
  - 返回：`doc_id`
  - 落点：`00_必读\00_文档索引.md`
  - 怎么用：新文档先登记 `00_文档索引.md`，再写正文。

- **✅ `FormulaSource`** — 公式唯一出处（光追与光栅同一套 \(f_r\)）
  - 传参：`()`
  - 返回：`12` 第三编
  - 落点：`00_doc/00_必读/03_geom23 USD 规范.md` §二十四–§三十
  - 怎么用：公式先进 `渲染基本公式.md`，实现跟着它走。

- **✅ `AcceptanceList`** — 验收清单（每条都能回答是/否）
  - 传参：`()`
  - 返回：`Vec<Check>`
  - 落点：`12` 第三编 §十九、`12` 第三编 §三十
  - 怎么用：验收项按 `12` 列；改动行为就同步改清单。

## A13　模块底账 · SDK 九个 crate

<!-- BEGIN GEN:mod-sdk -->
共 9 个 crate、265 个模块：**✅ 有实现 201 / ✗ 骨架 64**（可调用率 76%）。

> `✅` 只代表文件里有真实代码，**不等于功能完备**；`✗` 是骨架文件（除注释与 `pub mod` / `use` / 属性外没有代码），不可调用。
> 「传参 / 返回」取自文件头 `参数和返回：`，按 `->` 与「返回」拆开；拆不出来就整体留在传参。

### `geom23-anim`（`01_geom23_sdk/anim`）

共 5 个模块：✅ 4 / ✗ 1（80%）。

- **✅ `bank`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/anim/src/bank.rs`
- **✅ `buffer`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/anim/src/buffer.rs`
- **✅ `channel`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/anim/src/channel.rs`
- **✅ `eval`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/anim/src/eval.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/anim/src/lib.rs`

### `geom23-bvh`（`01_geom23_sdk/bvh`）

共 6 个模块：✅ 6 / ✗ 0（100%）。

- **✅ `accel`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/bvh/src/accel.rs`
- **✅ `build`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/bvh/src/build.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/bvh/src/lib.rs`
- **✅ `maintain`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/bvh/src/maintain.rs`
- **✅ `query`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/bvh/src/query.rs`
- **✅ `tri`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/bvh/src/tri.rs`

### `geom23-core`（`01_geom23_sdk/core`）

共 59 个模块：✅ 51 / ✗ 8（86%）。

- **✅ `codec::base64`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/codec/base64.rs`
- **✅ `codec::inflate`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/codec/inflate.rs`
- **✅ `container::arena`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/container/arena.rs`
- **✅ `container::pool`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/container/pool.rs`
- **✅ `container::ring`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/container/ring.rs`
- **✅ `container::small_vec`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/container/small_vec.rs`
- **✅ `diag::collect`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/diag/collect.rs`
- **✅ `diag::warning`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/diag/warning.rs`
- **✅ `dirty`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/dirty.rs`
- **✅ `error::context`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/error/context.rs`
- **✅ `error::kind`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/error/kind.rs`
- **✅ `error`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/error/mod.rs`
- **✅ `id::generational`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/id/generational.rs`
- **✅ `id::handle`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/id/handle.rs`
- **✅ `json::parse`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/json/parse.rs`
- **✅ `json::query`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/json/query.rs`
- **✅ `json::stream`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/json/stream.rs`
- **✅ `json::value`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/json/value.rs`
- **✅ `json::write`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/json/write.rs`
- **✅ `math::bounds`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/bounds.rs`
- **✅ `math::color`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/color.rs`
- **✅ `math::half`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/half.rs`
- **✅ `math::lens`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/lens.rs`
- **✅ `math::mat`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/mat.rs`
- **✅ `math`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/mod.rs`
- **✅ `math::projection`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/projection.rs`
- **✅ `math::quat`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/quat.rs`
- **✅ `math::rand`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/rand.rs`
- **✅ `math::ray`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/ray.rs`
- **✅ `math::rect`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/rect.rs`
- **✅ `math::scalar`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/scalar.rs`
- **✅ `math::transform`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/transform.rs`
- **✅ `math::vec`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/vec.rs`
- **✅ `math::viewport`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/math/viewport.rs`
- **✅ `mem::align`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/mem/align.rs`
- **✅ `mem::bytes`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/mem/bytes.rs`
- **✅ `mem::pod`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/mem/pod.rs`
- **✅ `profile`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/profile/mod.rs`
- **✅ `profile::scope`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/profile/scope.rs`
- **✅ `secure::constant_time`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/secure/constant_time.rs`
- **✅ `secure::redact`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/secure/redact.rs`
- **✅ `text`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/text/mod.rs`
- **✅ `time::clock`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/clock.rs`
- **✅ `time::code`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/code.rs`
- **✅ `time::framestat`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/framestat.rs`
- **✅ `time`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/mod.rs`
- **✅ `time::probe`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/probe.rs`
- **✅ `time::range`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/range.rs`
- **✅ `time::rate`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/rate.rs`
- **✅ `time::tick`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/time/tick.rs`
- **✅ `view`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/core/src/view/mod.rs`
- **✗ `codec`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/codec/mod.rs`
- **✗ `container`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/container/mod.rs`
- **✗ `diag`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/diag/mod.rs`
- **✗ `id`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/id/mod.rs`
- **✗ `json`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/json/mod.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/lib.rs`
- **✗ `mem`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/mem/mod.rs`
- **✗ `secure`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/core/src/secure/mod.rs`

### `geom23-gpu`（`01_geom23_sdk/gpu`）

共 44 个模块：✅ 35 / ✗ 9（80%）。

- **✅ `adapter`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/adapter.rs`
- **✅ `allocator`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/allocator.rs`
- **✅ `anim_eval`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/anim_eval.rs`
- **✅ `backend`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/backend.rs`
- **✅ `buffer`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/buffer.rs`
- **✅ `caps`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/caps.rs`
- **✅ `command`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`
- **✅ `compress::format`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/compress/format.rs`
- **✅ `compress::ktx2`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/compress/ktx2.rs`
- **✅ `compress::support`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/compress/support.rs`
- **✅ `compute`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/compute.rs`
- **✅ `depth`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/depth.rs`
- **✅ `descriptor`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/descriptor.rs`
- **✅ `device`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/device.rs`
- **✅ `ffi::vulkan`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/ffi/vulkan.rs`
- **✅ `gles::compute`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/gles/compute.rs`
- **✅ `gles::ffi`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/gles/ffi.rs`
- **✅ `gles::image`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/gles/image.rs`
- **✅ `gles`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/gles/mod.rs`
- **✅ `gles::scene`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/gles/scene.rs`
- **✅ `headless`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/headless.rs`
- **✅ `info`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/info.rs`
- **✅ `instance`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/instance.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/lib.rs`
- **✅ `pipeline`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/pipeline.rs`
- **✅ `presenter`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/presenter.rs`
- **✅ `query`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/query.rs`
- **✅ `scene`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/scene.rs`
- **✅ `shader`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/shader.rs`
- **✅ `surface`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/surface.rs`
- **✅ `swapchain`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/swapchain.rs`
- **✅ `sync`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/sync.rs`
- **✅ `targets`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/targets.rs`
- **✅ `texture`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/texture.rs`
- **✅ `triangle`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/gpu/src/triangle.rs`
- **✗ `alias`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/alias.rs`
- **✗ `compress`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/compress/mod.rs`
- **✗ `debug_ext`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/debug_ext.rs`
- **✗ `ffi::gles`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/ffi/gles.rs`
- **✗ `ffi::loader`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/ffi/loader.rs`
- **✗ `ffi`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/ffi/mod.rs`
- **✗ `mips`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/mips.rs`
- **✗ `shader_compile`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/shader_compile.rs`
- **✗ `xr`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/gpu/src/xr.rs`

### `geom23-platform`（`01_geom23_sdk/platform`）

共 50 个模块：✅ 27 / ✗ 23（54%）。

- **✅ `dpi`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/dpi.rs`
- **✅ `dynamic_lib`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/dynamic_lib.rs`
- **✅ `event::key`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/event/key.rs`
- **✅ `event`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/event/mod.rs`
- **✅ `event::mouse`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/event/mouse.rs`
- **✅ `fs`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/fs.rs`
- **✅ `info::cpu`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/info/cpu.rs`
- **✅ `info::gpu`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/info/gpu.rs`
- **✅ `info::memory`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/info/memory.rs`
- **✅ `info`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/info/mod.rs`
- **✅ `info::screen`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/info/screen.rs`
- **✅ `input::keyboard`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/input/keyboard.rs`
- **✅ `input`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/input/mod.rs`
- **✅ `input::mouse`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/input/mouse.rs`
- **✅ `ohos::drawing`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/ohos/drawing.rs`
- **✅ `ohos::native_window`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/ohos/native_window.rs`
- **✅ `thread`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/thread.rs`
- **✅ `time`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/time.rs`
- **✅ `win::display`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/display.rs`
- **✅ `win::event_loop`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/event_loop.rs`
- **✅ `win::ffi`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/ffi.rs`
- **✅ `win::gdi`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/gdi.rs`
- **✅ `win::info`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/info.rs`
- **✅ `win`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/mod.rs`
- **✅ `win::overlay`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/overlay.rs`
- **✅ `win::window`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/win/window.rs`
- **✅ `window`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/platform/src/window.rs`
- **✗ `clipboard`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/clipboard.rs`
- **✗ `dialogs`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/dialogs.rs`
- **✗ `dnd`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/dnd.rs`
- **✗ `info::time`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/info/time.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/lib.rs`
- **✗ `mac::info`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/mac/info.rs`
- **✗ `mac`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/mac/mod.rs`
- **✗ `mac::objc`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/mac/objc.rs`
- **✗ `mac::window`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/mac/window.rs`
- **✗ `monitor`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/monitor.rs`
- **✗ `net::error`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/net/error.rs`
- **✗ `net`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/net/mod.rs`
- **✗ `net::ohos`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/net/ohos.rs`
- **✗ `net::request`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/net/request.rs`
- **✗ `net::stream`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/net/stream.rs`
- **✗ `net::win`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/net/win.rs`
- **✗ `ohos::info`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/ohos/info.rs`
- **✗ `ohos`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/ohos/mod.rs`
- **✗ `ohos::napi`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/ohos/napi.rs`
- **✗ `secure`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/secure/mod.rs`
- **✗ `secure::ohos`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/secure/ohos.rs`
- **✗ `secure::secret`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/secure/secret.rs`
- **✗ `secure::win`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/platform/src/secure/win.rs`

### `geom23-render`（`01_geom23_sdk/render`）

共 39 个模块：✅ 33 / ✗ 6（85%）。

- **✅ `aa::fxaa`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/aa/fxaa.rs`
- **✅ `aa::msaa`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/aa/msaa.rs`
- **✅ `aa::par`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/aa/par.rs`
- **✅ `aa::policy`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/aa/policy.rs`
- **✅ `aa::ssaa`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/aa/ssaa.rs`
- **✅ `aa::stage`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/aa/stage.rs`
- **✅ `aa::taa`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/aa/taa.rs`
- **✅ `brdf`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/brdf.rs`
- **✅ `camera`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/camera.rs`
- **✅ `gpu`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/gpu/mod.rs`
- **✅ `gpu::viewport`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/gpu/viewport.rs`
- **✅ `graph`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/graph.rs`
- **✅ `ibl`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/ibl.rs`
- **✅ `indirect`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/indirect.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/lib.rs`
- **✅ `light`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/light.rs`
- **✅ `material`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/material/mod.rs`
- **✅ `material::texture`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/material/texture.rs`
- **✅ `mesh::codec`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/mesh/codec.rs`
- **✅ `mesh::generate`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/mesh/generate.rs`
- **✅ `mesh`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/mesh/mod.rs`
- **✅ `pbr`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/pbr.rs`
- **✅ `pipeline`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/pipeline.rs`
- **✅ `pipeline_cache`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/pipeline_cache.rs`
- **✅ `post`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/post.rs`
- **✅ `resource::buffer_pool`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/resource/buffer_pool.rs`
- **✅ `resource::frame_pools`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/resource/frame_pools.rs`
- **✅ `scene`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/scene.rs`
- **✅ `sky`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/sky.rs`
- **✅ `soft`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/soft/mod.rs`
- **✅ `soft::viewport`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/soft/viewport.rs`
- **✅ `ssr`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/ssr.rs`
- **✅ `stats`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/render/src/stats.rs`
- **✗ `aa`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/render/src/aa/mod.rs`
- **✗ `batch`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/render/src/batch.rs`
- **✗ `graph_compile`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/render/src/graph_compile.rs`
- **✗ `resource`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/render/src/resource/mod.rs`
- **✗ `resource::texture_cache`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/render/src/resource/texture_cache.rs`
- **✗ `target`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/render/src/target.rs`

### `geom23-ui`（`01_geom23_sdk/ui`）

共 34 个模块：✅ 17 / ✗ 17（50%）。

- **✅ `animation`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/animation.rs`
- **✅ `frame::commit`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/frame/commit.rs`
- **✅ `frame::diff`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/frame/diff.rs`
- **✅ `frame::dirty`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/frame/dirty.rs`
- **✅ `model::snapshot`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/model/snapshot.rs`
- **✅ `model::state`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/model/state.rs`
- **✅ `overlay::buffer`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/overlay/buffer.rs`
- **✅ `overlay::raster`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/overlay/raster.rs`
- **✅ `overlay::registry`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/overlay/registry.rs`
- **✅ `paint`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/paint.rs`
- **✅ `panel`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/panel.rs`
- **✅ `theme`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/theme.rs`
- **✅ `widget::slider`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/widget/slider.rs`
- **✅ `win::backend`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/win/backend.rs`
- **✅ `win::bridge`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/win/bridge.rs`
- **✅ `win::input_bridge`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/win/input_bridge.rs`
- **✅ `win::session`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/ui/src/win/session.rs`
- **✗ `event`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/event.rs`
- **✗ `frame`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/frame/mod.rs`
- **✗ `layout`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/layout.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/lib.rs`
- **✗ `mac`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/mac/mod.rs`
- **✗ `model`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/model/mod.rs`
- **✗ `ohos::arkui_bridge`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/ohos/arkui_bridge.rs`
- **✗ `ohos::bind`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/ohos/bind.rs`
- **✗ `ohos`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/ohos/mod.rs`
- **✗ `overlay`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/overlay/mod.rs`
- **✗ `widget::button`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/widget/button.rs`
- **✗ `widget::label`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/widget/label.rs`
- **✗ `widget`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/widget/mod.rs`
- **✗ `widget::panel`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/widget/panel.rs`
- **✗ `widget::scroll`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/widget/scroll.rs`
- **✗ `widget::text_input`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/widget/text_input.rs`
- **✗ `win`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`01_geom23_sdk/ui/src/win/mod.rs`

### `geom23-usd`（`01_geom23_sdk/usd`）

共 17 个模块：✅ 17 / ✗ 0（100%）。

- **✅ `bag`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/bag.rs`
- **✅ `binding`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/binding.rs`
- **✅ `camera`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/camera.rs`
- **✅ `composition`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/composition.rs`
- **✅ `diag`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/diag.rs`
- **✅ `eval`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/eval.rs`
- **✅ `geom`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/geom.rs`
- **✅ `instancing`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/instancing.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/lib.rs`
- **✅ `light`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/light.rs`
- **✅ `limits`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/limits.rs`
- **✅ `material`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/material.rs`
- **✅ `render`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/render.rs`
- **✅ `stage`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/stage.rs`
- **✅ `time`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/time.rs`
- **✅ `types`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/types.rs`
- **✅ `usd`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd/src/usd.rs`

### `geom23-usd-io`（`01_geom23_sdk/usd_io`）

共 11 个模块：✅ 11 / ✗ 0（100%）。

- **✅ `file`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/file.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/lib.rs`
- **✅ `sha256`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/sha256.rs`
- **✅ `sidecar`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/sidecar.rs`
- **✅ `usda::ast`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/usda/ast.rs`
- **✅ `usda::convert`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/usda/convert.rs`
- **✅ `usda::lexer`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/usda/lexer.rs`
- **✅ `usda`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/usda/mod.rs`
- **✅ `usda::parser`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/usda/parser.rs`
- **✅ `usda::writer`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/usda/writer.rs`
- **✅ `usdz`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`01_geom23_sdk/usd_io/src/usdz.rs`
<!-- END GEN:mod-sdk -->

---

# 第二部分　Toolkit（工具链）

`02_geom23_toolkit` 下面六个带 `src` 的 crate：`2D` / `3D` / `audio` / `video` / `engine` / `dcc`（另有一个 `handler` 目录尚无 `src`，不计）。按 2026-12-17 的文件实测：`3D` 108 个文件里 93 个有代码，`engine` 116 里 52，`2D` 49 里 16（图像编解码已落地），`audio` 26 里 8、`video` 30 里 7、`dcc` 7 里 7。

## B1　工程层（`engine`）

> 主循环、调度、播放、工程与设置、加载、通知、插件、容错、安全、输入、协作、云端、AI、导出。全部是 ◐：零件在，接口没抽成公共 API。

**怎么用（本门）**：`engine` 是工程层壳子——`Runner` 起循环、`Scheduler` 排任务、`Plugin` 注册插件、`Loading` / `Notify` / `Fault` 管状态机，全部 `◐`（有实现、签名没抽）。按落点调用；⚠ 别自己起线程池或另写一套调度，`engine` 已经有了，绕开会出现两套时钟。

- **◐ `Engine::run`** — 主循环（事件 → 渲染 → 呈现）
  - 传参：`app`
  - 返回：`()`
  - 落点：`engine\src\runner.rs`、`app.rs`
  - 怎么用：`engine` 的 `Runner` 起循环；案例别自建主循环。

- **◐ `Scheduler`** — 任务调度
  - 传参：`jobs`
  - 返回：`()`
  - 落点：`engine\src\scheduler.rs`
  - 怎么用：任务进 `Scheduler`，别自己起线程池。

- **◐ `Playback` / `Sequence`** — 播放与时间轴
  - 传参：`t`
  - 返回：`()`
  - 落点：`playback.rs`、`sequence\`
  - 怎么用：`engine` 已有实现，按落点同域函数接。

- **◐ `Project` / `Settings` / `Layout`** — 工程 / 设置 / 布局
  - 传参：`path`
  - 返回：`()`
  - 落点：`project\`、`settings\`、`layout.rs`
  - 怎么用：`engine` 工程图层；案例别自存配置。

- **◐ `Loading`** — 加载与进度
  - 传参：`assets`
  - 返回：`()`
  - 落点：`loading\`
  - 怎么用：异步加载走 `loading`，列表态由它维护。

- **◐ `Notify`** — 通知
  - 传参：`msg`
  - 返回：`()`
  - 落点：`notify.rs`
  - 怎么用：提示走 `notify`，别在案例里自绘 toast。

- **◐ `Plugin`** — 插件注册
  - 传参：`manifest`
  - 返回：`()`
  - 落点：`plugin\`
  - 怎么用：插件实现 `plugin` 的 trait 后注册到 engine。

- **◐ `Fault`** — 容错（异常不崩）
  - 传参：`err`
  - 返回：`Recovered`
  - 落点：`fault\`
  - 怎么用：错误统一进 `fault` 汇总，别只 `eprintln`。

- **◐ `Secure`** — 权限与安全
  - 传参：`policy`
  - 返回：`()`
  - 落点：`secure\`
  - 怎么用：权限与加密走 `secure`，别自造密钥管理。

- **◐ `Input`** — 输入映射
  - 传参：`event`
  - 返回：`Action`
  - 落点：`input\`
  - 怎么用：输入事件先过 engine `input`，再分发到视口。

- **◐ `Collab`** — 协作
  - 传参：`session`
  - 返回：`()`
  - 落点：`collab\`、`geom23-collab.exe`
  - 怎么用：协同走 `collab`，本地改动先进命令流。

- **◐ `Cloud`** — 云端
  - 传参：`client`
  - 返回：`()`
  - 落点：`cloud\`
  - 怎么用：云同步走 `cloud`；离线时排队，别丢改动。

- **◐ `AI`** — AI 接入
  - 传参：`prompt`
  - 返回：`()`
  - 落点：`ai\`；`geom23-mcp.exe` 是外部入口
  - 怎么用：AI 能力走 `ai` 网关，别在案例里直连模型。

- **◐ `Export`** — 导出（预设 / 分段）
  - 传参：`preset`
  - 返回：`()`
  - 落点：`export\{preset,segment}.rs`
  - 怎么用：导出走 `export` 预设，格式细节交给它。

## B2　工具链（材质 / 着色器图 / 烘焙 / 性能 / 导入导出 / CLI）

> 这是「编辑器级能力」，本仓目前几乎是空白：✗ 的都是整族未做。

**怎么用（本门）**：能用的集中在网格这一支——`03_geom23_demo/04_io` 的 `import*` / `export*` 走 `3D/src/loader`（`◐`），几何处理是 `GenerateLOD` / `WeldVertices` / `OptimizeMeshOrder` / `ChunkMesh` / `BuildMeshlets` / `StreamMesh` 六条 `✅`（`3D/src/geom/`）。⚠ 材质预览、着色器图、烘焙、性能剖析共 40 条仍是 `✗`，别按名字调；用例先看 `03_geom23_demo/04_io` 怎么拼。

- **✗ `OpenMaterialEditor` / `CreateMaterialGraph` / `AddMaterialNode` / `ConnectMaterialNode` / `CompileMaterialGraph`** — 材质编辑器与节点图
  - 传参：`kind, from, to, graph`
  - 返回：`Editor` / `Graph` / `NodeId` / `()` / `Material`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：材质图整套未实现；先用 `MaterialAsset` 手填。

- **◐ `PreviewMaterial`** — 材质预览
  - 传参：`mat`
  - 返回：`Image`
  - 落点：案例右栏改材质即时重渲染，可算预览
  - 怎么用：`engine/toolchain` 的材质预览；先有 `MaterialAsset`。

- **✗ `BakeMaterialToTexture` / `ConvertMaterialWorkflow` / `ValidateMaterial` / `ExportMaterial` / `ImportMaterial`** — 材质烘焙与转换
  - 传参：`mat, size, to, path`
  - 返回：`Texture` / `Material` / `Vec<Issue>` / `Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/bake.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：烘焙全缺；环境照明用常量 Dome 兜底。

- **✗ `OpenShaderGraph` / `AddShaderNode` / `ConnectShaderNode` / `CompileShaderGraph` / `CrossCompileShader`** — 着色器图与跨后端编译
  - 传参：`kind, from, to, graph, shader, backend`
  - 返回：`Editor` / `NodeId` / `()` / `Shader`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：着色器图未实现；改 `spirv.py` 重生成。

- **✗ `GenerateShaderVariant`** — 生成着色器变体：按宏组合展开成具体变体
  - 传参：`shader: &Shader, macros: &[(&str, &str)]`
  - 返回：`Shader`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ValidateShader`** — 验证着色器：检查入口点 / 绑定槽 / 常量缓冲大小
  - 传参：`shader: &Shader`
  - 返回：`Vec<Issue>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `HotReloadShader`** — 热重载着色器：改完源串不重启就换掉
  - 传参：`shader: &mut Shader`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `DebugShader`** — 调试着色器：逐通道输出中间量（N·L、F、G 等）
  - 传参：`shader: &Shader, channel: u32`
  - 返回：`Image`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExportShaderPackage`** — 导出着色器包：源码 + 变体 + 反射信息打成一包
  - 传参：`shader: &Shader, path: &str`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `BakeIrradianceMap` / `BakePrefilteredEnvMap` / `BakeBRDFLUT` / `BakeLightmap` / `BakeReflectionProbe` / `BakeSH` / `ValidateLightmapUV`** — IBL 与烘焙全链
  - 传参：`env, size, mips, scene, pos, mesh`
  - 返回：`Texture` / `Lightmap` / `[f32;9]` / `Vec<Issue>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/bake.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `PlaceLight` / `EditLightParam` / `PreviewIBL`** — 放置光源 / 编辑 / 预览
  - 传参：`light, param`
  - 返回：`()`
  - 落点：案例右栏「增加灯光 / 方位 / 高度 / 强度 / 颜色」已可用
  - 怎么用：灯用 `LightAsset` 直改；IBL 预览还没有。

- **✗ `OpenLightingTool`** — 打开光照工具：一盏盏摆灯、看贡献
  - 传参：`scene: &mut Scene`
  - 返回：`Editor`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/bake.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExportLightingData`** — 导出光照数据：灯参数 + 烘焙结果
  - 传参：`scene: &Scene, path: &str`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/bake.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `OpenNPRTool`** — 打开 NPR 风格工具面板
  - 传参：`()`
  - 返回：`Editor`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EditToonRamp`** — 编辑卡通 Ramp：把 N·L 映射到渐变带（色阶数量 / 断点 / 颜色）
  - 传参：`ramp: &mut Ramp, steps: u32`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EditOutlineParam`** — 编辑描边参数：开关 / 宽度 / 颜色（NPR 描边，不是选中描边）
  - 传参：`enabled: bool, width: f32, color: [f32; 3]`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `EditRimLightParam`** — 编辑边缘光参数：强度 / 幂次 / 颜色
  - 传参：`intensity: f32, power: f32, color: [f32; 3]`
  - 返回：`()`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `PreviewToonShading`** — 预览卡通着色：小窗渲一颗球，改参数立刻看到色阶变化
  - 传参：`material: &Material, size: u32`
  - 返回：`Image`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `PreviewOutline`** — 预览描边：只渲描边层，便于调宽度
  - 传参：`material: &Material, size: u32`
  - 返回：`Image`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `BakeNPRRampTexture`** — 烘焙 NPR Ramp 贴图：把渐变色阶烘成一张 1D/2D 贴图
  - 传参：`ramp: &Ramp, width: u32`
  - 返回：`Texture`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExportNPRPreset`** — 导出 NPR 预设：把上面这套风格存成一份预设文件
  - 传参：`preset: &NprPreset, path: &str`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ValidateNPRMaterial`** — 验证 NPR 材质：检查缺 ramp / 描边宽度为 0 / 边缘光越界
  - 传参：`material: &Material`
  - 返回：`Vec<Issue>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `OpenRayTracingDebugger`** — 打开光追调试器：单像素 / 单光线取图，看反弹链
  - 传参：`scene: &Scene, pixel: (u32, u32)`
  - 返回：`Editor`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/inspect.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `VisualizeShadowRay` / `VisualizeGIRay` / `VisualizePath` / `InspectBSDFSample` / `CompareDenoiserResult` / `ExportPathTraceReference`** — 光追调试
  - 传参：`seed`
  - 返回：`Image`
  - 落点：部分有：`RT_DUMP` 导参考图、`RT_VERIFY` 对照校验、S99 差异热图；路径可视化未做
  - 怎么用：按落点同域可视化函数，未成接口。

- **✗ `VisualizeBVH` / `VisualizeTLAS` / `InspectMISWeight`** — BVH/TLAS/MIS 可视化
  - 传参：`bvh, tlas, pdf_a, pdf_b`
  - 返回：`Image`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/inspect.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：无 BVH 可视化；靠 `accel` 计数自查。

- **✗ `OpenRenderGraphViewer` 及 7 个帧图工具** — 帧图查看与重排
  - 传参：`graph, pass, id, from, to, on, path`
  - 返回：`Editor` / `NodeId` / `()` / `Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/inspect.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `InspectPassResource` / `ProfilePass` / `ReorderRenderPass`** — Pass 级检查与重排
  - 传参：`graph, id, to`
  - 返回：`Report` / `()`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/inspect.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：无 pass 剖析；用 `CompiledGraph::summary`。

- **✗ `ValidateRenderGraph` / `ExportRenderGraph` / `ImportRenderGraph`** — 帧图存读与校验
  - 传参：`graph, path`
  - 返回：`Vec<Issue>` / `Result<()>` / `Result<Graph>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/inspect.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：帧图无存读；`compile()` 报错即校验。

- **◐ `OpenGPUProfiler` / `MeasurePassTime` / `MeasureGPUTime` / `GeneratePerformanceReport`** — 性能分析
  - 传参：`()`
  - 返回：`Report`
  - 落点：浮层有帧时 p50/p99 与 GPU 时间；无 pass 级计时、无报告导出
  - 怎么用：`engine/toolchain` 有实现，按落点接。

- **✗ `CaptureFrame` / `ReplayFrame` / `InspectDrawCall` / `InspectPipelineState` / `InspectResourceUsage` / `ExportProfileTrace`** — 抓帧回放
  - 传参：`frame, list, i, path`
  - 返回：`Frame` / `()` / `Report` / `Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/inspect.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：抓帧未接；RenderDoc 只有注释签名。

- **✗ `OpenMaterialPreview`** — 打开材质预览：材质球单独一个窗口，不占视口
  - 传参：`material: &Material`
  - 返回：`Editor`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **◐ `OpenScenePreview` / `RenderPreviewFrame`** — 场景预览
  - 传参：`cam`
  - 返回：`Image`
  - 落点：案例本身就是实时预览
  - 怎么用：预览走案例 viewport，不是独立 API。

- **✗ `BatchRender` / `RenderTurntable` / `RenderLightmapPreview`** — 批渲染 / 转台 / Lightmap 预览
  - 传参：`scene, frames, jobs`
  - 返回：`Report` / `Image`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/batch.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：批渲染未实现；先单帧出图。

- **✗ `RunCLI` / `ParseCLIArgs` / `ExecuteRenderScript`** — 正式渲染 CLI
  - 传参：`args, path`
  - 返回：`i32` / `Cli` / `Report`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/batch.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：CLI 未实现；参数走 `tools/render_case`。

- **◐ `ImportMesh` / `ImportTexture` / `ImportMaterial`** — 导入
  - 传参：`path`
  - 返回：`Asset` / `RawMesh（模型几何中立层）`
  - 落点：`3D/src/loader/{obj,gltf,fbx}` 网格导入导出已落地（`loader::{detect, import, import_as, export}`、`ModelFormat`、`RawMesh`，2026-12-15 20:10 收编，OT 用 `loader::export`）；2026-12-15 20:24 补 `11` §七 唯一转换点（Y-up→Z-up `(x,y,z)→(x,−z,y)` + UV 翻 V，导出反向）及缺失法线按面重建；**2026-12-15 21:05** 起材质与基色贴图已并入：`RawMaterial`（name / base_color 线性 RGBA / metallic / roughness / base_color_texture）/ `MeshPart`（按材质子网格）/ `RawMesh::{material, part_slices, add_material}`；`2D/src/image`（PNG 8/16 位全色彩类型 + JPEG 基线）解码，贴图按 `10` 色彩规范 sRGB↔线性；`UpAxis` 上报源轴（OBJ/glTF=Y，FBX 读 GlobalSettings）在唯一转换点统一到 Z-up，FBX UnitScaleFactor 归一到米。GPU 视口仍无 UV/贴图采样（带贴图实例由 `BuiltinViewport` 整帧回落 CPU）
  - 怎么用：导入走 `loader::import_as`，贴图材质同一入口。

- **◐ `ConvertMeshFormat`** — 网格格式转换（48B 交错 → 16B 紧凑，与压缩落盘）
  - 传参：`Vertex3DCompact::encode(&Vertex3D, lo, hi)`；批量 `compress::encode(mesh)`
  - 返回：`Vertex3DCompact`（16B）/ `Vec<u8>`（`G23M` 容器）
  - 落点：`02_geom23_toolkit/3D/src/geom/vertex_compact.rs`、`geom/compress.rs`
  - 怎么用：`loader::import_as` + `export`，别自己解析格式。
  - 未接：导入/导出工具链还没调它（`engine/toolchain/convert.rs` 仍是骨架）；案例侧 `ball.g23` 落盘即为 `G23M` 压缩格式

- **✅ `GenerateLOD`** — LOD 链
  - 传参：`LodChain::build(mesh, &[1.0, 0.5, 0.25])`；选层 `select(eye, aabb, viewport_h, fov_y, tolerance_px)`
  - 返回：`LodChain`（`levels()` / `select() -> usize`）
  - 落点：`02_geom23_toolkit/3D/src/geom/lod.rs`（`cluster` / `decimate_to` 顶点聚类 + 二分定档）
  - 怎么用：`geom/lod` 降面；先 `WeldVertices` 再做 LOD。
  - 案例：`case/common/sence/world.rs` 的 `lod` 字段 + `lod_level_for`，每球按屏幕误差选层，面板报「LOD 0:n 1:m」

- **✅ `WeldVertices`** — 顶点焊接（位置+法线+UV 三键量化去重）
  - 传参：`weld(mesh, eps)`
  - 返回：`(Mesh, WeldStats { before, after, merged })`
  - 落点：`02_geom23_toolkit/3D/src/geom/optimize.rs`
  - 怎么用：导入后先焊接，再算顶点法线与 LOD。

- **✅ `OptimizeMeshOrder`** — 三角形重排（顶点缓存优化，ACMR 度量）
  - 传参：`reorder(mesh, cache)`；量 `acmr(indices, cache)`
  - 返回：`(Mesh, CacheStats { acmr_before, acmr_after, cache })`
  - 落点：`02_geom23_toolkit/3D/src/geom/optimize.rs`
  - 怎么用：出图前重排索引，提升缓存命中。

- **✅ `ChunkMesh`** — 空间分块（三角形按格桶连续化，产出块表）
  - 传参：`chunk(mesh, cells)`
  - 返回：`(Vec<u32> 重排索引, Vec<Chunk { aabb, first, count }>)`
  - 落点：`02_geom23_toolkit/3D/src/geom/chunk.rs`（配合 `culling::cull_chunks` 做块级剔除）
  - 怎么用：大网格切块，配 `cull_chunks` 逐块剔除。

- **✅ `BuildMeshlets`** — meshlet / cluster 切分（≤64 顶点 / ≤126 三角，带法线锥）
  - 传参：`meshlet::build(mesh, max_verts, max_tris)`；`Meshlet::backfacing(view)`
  - 返回：`Vec<Meshlet { vertices, triangles, aabb, cone_axis, cone_cos }>`
  - 落点：`02_geom23_toolkit/3D/src/geom/meshlet.rs`
  - 怎么用：间接绘制前建 meshlet，配 `DrawIndexedIndirect`。

- **✅ `DrawIndexedIndirect`** — 间接索引绘制（命令流 + CPU 光栅执行）
  - 传参：`CommandBuffer::draw_indexed_indirect(buffer, offset, count, stride)`；命令表 `indirect::build(&[DrawIndexedIndirectCommand])`
  - 返回：无（`count == 0` 由调用方跳过）
  - 落点：`01_geom23_sdk/gpu/src/command.rs`（FFI `vkCmdDrawIndexedIndirect` 已解析）、`3D/src/render/indirect.rs`（20B 命令布局断言）
  - 怎么用：一次提交多批；绘制参数在 GPU 侧写。
  - 案例：`01_geom23_sdk/render/src/indirect.rs`（`Batch` / `bytes` / `parse`，20B 命令 + 实例表）→ `RenderFrame::batch` → `SoftViewport::render` 按命令流执行；案例 `case/gfx/render.rs` 每帧建批（`GEOM23_INDIRECT=0` 退回逐实例）
  - 待办：GPU 场景 Pass 仍逐实例 `push_constants + draw_indexed`，要真 `vkCmdDrawIndexedIndirect` 需先把 per-instance 参数搬进缓冲 + 合并索引

- **✅ `StreamMesh`** — 流式加载（按字节预算逐块读 + 解码）
  - 传参：`Streamer::open(path, 预算)`；每帧 `poll()`
  - 返回：`usize`（本次完成块数）；`take_ready() -> Vec<(u64, Mesh)>`
  - 落点：`02_geom23_toolkit/3D/src/geom/stream.rs`（清单 + 负载布局由 `compress::pack` 生成）
  - 怎么用：大场景流式加载，按块进出显存。
  - 案例：`case/common/sence/world.rs` 的 `open_ball_asset`（缺 `assets/ball.g23` 就用 `compress::pack` 现生成）/ `poll_stream`（每帧按 1MB 预算推进，首块到手即换网格并重建 LOD）
- **✗ `ConvertTextureFormat`** — 纹理格式转换
  - 传参：`tex, fmt`
  - 返回：`Texture`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架未实现；KTX2/BC 压缩在 `01_geom23_sdk/gpu/src/compress.rs`）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `GenerateMipChain`** — 生成 mip 链
  - 传参：`tex, levels`
  - 返回：`Vec<Texture>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ValidateTexture` / `ValidateMesh` / `ValidateScene`** — 资产验证
  - 传参：`asset`
  - 返回：`Vec<Issue>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：资产校验缺；导入时先看 `loader` 诊断。

- **◐ `ExportScene` / `ExportRenderBundle`** — 导出场景 / 渲染包
  - 传参：`path`
  - 返回：`()`
  - 落点：`engine\src\export\`
  - 怎么用：场景导出走 `usd_io::file::save`。

- **✗ `BindSDKToPython`** — 绑定 SDK 到 Python：把渲染核心暴露给脚本
  - 传参：`()`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `BindToolkitToPython`** — 绑定 Toolkit 到 Python：工具链侧入口
  - 传参：`()`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `RegisterScriptCommand`** — 注册脚本命令：给 CLI / 脚本加一条新命令
  - 传参：`name: &str, arity: u32`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExecuteScript`** — 执行脚本：跑一段脚本并回结果
  - 传参：`path: &str`
  - 返回：`Result<Script>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExposeRenderAPI`** — 暴露渲染 API：帧图 / pass / 呈现
  - 传参：`()`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExposeMaterialAPI`** — 暴露材质 API：材质 / 参数 / 贴图槽
  - 传参：`()`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExposeLightingAPI`** — 暴露光照 API：灯 / 环境光 / 烘焙查表
  - 传参：`()`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

- **✗ `ExposeProfilerAPI`** — 暴露性能分析 API：帧时 / pass 时 / 计数
  - 传参：`()`
  - 返回：`Result<()>`
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`（骨架：四行头 + 注释签名，未实现）
  - 怎么用：只有注释签名；按落点补实现后再接，别当已存在。

## B3　2D / 音频 / 视频

> 三个目录（49 / 26 / 30 个文件）全是骨架，连一个实现都没有，写进代码会编译失败。能力未成 API，先别当它们存在。

**怎么用（本门）**：2D / 音频 / 视频三块的 `src` 都在，真正有代码的是 2D 的图像编解码（`geom23-2d::image`，PNG 解码/编码 + JPEG 基线）与 `3D` 的部分能力；音频 / 视频多是骨架。本门只有 1 条整片记录，具体文件是否可调用一律回 A13 / B4 底账核。

- **✗ `2D` / `Audio` / `Video`** — 2D 绘制 / 音频 / 视频工具链
  - 传参 / 返回：—（整族未做，无设计签名）
  - 落点：`02_geom23_toolkit\{2D,audio,video}` 目录在，能力未成 API
  - 怎么用：2D 图像可用；音视频基本骨架，别当已实现。

## B4　模块底账 · Toolkit 六个 crate

<!-- BEGIN GEN:mod-toolkit -->
共 6 个 crate、337 个模块：**✅ 有实现 132 / ✗ 骨架 205**（可调用率 39%）。

> `✅` 只代表文件里有真实代码，**不等于功能完备**；`✗` 是骨架文件（除注释与 `pub mod` / `use` / 属性外没有代码），不可调用。
> 「传参 / 返回」取自文件头 `参数和返回：`，按 `->` 与「返回」拆开；拆不出来就整体留在传参。

### `geom23-2d`（`02_geom23_toolkit/2D`）

共 49 个模块：✅ 5 / ✗ 44（10%）。

- **✅ `image::jpeg::decode`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/2D/src/image/jpeg/decode.rs`
- **✅ `image::jpeg::encode`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/2D/src/image/jpeg/encode.rs`
- **✅ `image`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/2D/src/image/mod.rs`
- **✅ `image::png::decode`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/2D/src/image/png/decode.rs`
- **✅ `image::png::encode`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/2D/src/image/png/encode.rs`
- **✗ `animation`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/animation/mod.rs`
- **✗ `animation::property`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/animation/property.rs`
- **✗ `canvas::dirty`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/dirty.rs`
- **✗ `canvas`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/mod.rs`
- **✗ `canvas::nav`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/nav/mod.rs`
- **✗ `canvas::nav::pan`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/nav/pan.rs`
- **✗ `canvas::nav::zoom`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/nav/zoom.rs`
- **✗ `canvas::surface`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/surface.rs`
- **✗ `canvas::tile`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/tile.rs`
- **✗ `canvas::viewport`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/canvas/viewport.rs`
- **✗ `clip`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/clip.rs`
- **✗ `fill`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/fill.rs`
- **✗ `filter::blend`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/filter/blend.rs`
- **✗ `filter::blur`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/filter/blur.rs`
- **✗ `filter::color`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/filter/color.rs`
- **✗ `filter`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/filter/mod.rs`
- **✗ `filter::noise`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/filter/noise.rs`
- **✗ `filter::stylize`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/filter/stylize.rs`
- **✗ `flatten`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/flatten.rs`
- **✗ `font`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/font/mod.rs`
- **✗ `font::outline`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/font/outline.rs`
- **✗ `font::shape`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/font/shape.rs`
- **✗ `handle::bbox`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/handle/bbox.rs`
- **✗ `handle`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/handle/mod.rs`
- **✗ `handle::node`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/handle/node.rs`
- **✗ `image::jpeg`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/image/jpeg/mod.rs`
- **✗ `image::png`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/image/png/mod.rs`
- **✗ `layer`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/layer.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/lib.rs`
- **✗ `paint`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/paint.rs`
- **✗ `path`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/path.rs`
- **✗ `pdf::export`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/pdf/export.rs`
- **✗ `pdf::import`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/pdf/import.rs`
- **✗ `pdf`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/pdf/mod.rs`
- **✗ `raster`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/raster.rs`
- **✗ `stroke`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/stroke.rs`
- **✗ `svg`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/svg.rs`
- **✗ `tessellate`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/tessellate.rs`
- **✗ `text`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/text.rs`
- **✗ `tool::eraser`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/tool/eraser.rs`
- **✗ `tool`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/tool/mod.rs`
- **✗ `tool::pen`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/tool/pen.rs`
- **✗ `tool::pencil`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/tool/pencil.rs`
- **✗ `tool::shape`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/2D/src/tool/shape.rs`

### `geom23-3d`（`02_geom23_toolkit/3D`）

共 109 个模块：✅ 87 / ✗ 22（80%）。

- **✅ `camera::controller`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/camera/controller.rs`
- **✅ `camera::nav::dolly`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/camera/nav/dolly.rs`
- **✅ `camera::nav`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/camera/nav/mod.rs`
- **✅ `camera::nav::orbit`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/camera/nav/orbit.rs`
- **✅ `camera::nav::pan`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/camera/nav/pan.rs`
- **✅ `camera::nav::prefs`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/camera/nav/prefs.rs`
- **✅ `culling`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/culling.rs`
- **✅ `geom::batch`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/batch.rs`
- **✅ `geom::chunk`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/chunk.rs`
- **✅ `geom::compress`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/compress.rs`
- **✅ `geom::edit::ops::edge_face_add`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/ops/edge_face_add.rs`
- **✅ `geom::edit::ops::extrude_region`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/ops/extrude_region.rs`
- **✅ `geom::edit::ops::inset`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/ops/inset.rs`
- **✅ `geom::edit::ops`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/ops/mod.rs`
- **✅ `geom::edit::ops::poke`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/ops/poke.rs`
- **✅ `geom::edit::ops::subdivide_face`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/ops/subdivide_face.rs`
- **✅ `geom::edit::ops::triangulate`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/ops/triangulate.rs`
- **✅ `geom::edit::params`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/params.rs`
- **✅ `geom::edit::registry`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/registry.rs`
- **✅ `geom::edit::selection`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/selection.rs`
- **✅ `geom::edit::sketch`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/sketch.rs`
- **✅ `geom::edit::topology`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/topology.rs`
- **✅ `geom::lod`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/lod.rs`
- **✅ `geom::mesh`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/mesh.rs`
- **✅ `geom::meshlet`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/meshlet.rs`
- **✅ `geom`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/mod.rs`
- **✅ `geom::ops::bevel`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/bevel.rs`
- **✅ `geom::ops::build`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/build.rs`
- **✅ `geom::ops::extrude`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/extrude.rs`
- **✅ `geom::ops`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/mod.rs`
- **✅ `geom::ops::prism`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/prism.rs`
- **✅ `geom::ops::sphere`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/sphere.rs`
- **✅ `geom::ops::subdivide`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/subdivide.rs`
- **✅ `geom::ops::topology`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/ops/topology.rs`
- **✅ `geom::optimize`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/optimize.rs`
- **✅ `geom::primitive`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/primitive.rs`
- **✅ `geom::spatial`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/spatial.rs`
- **✅ `geom::stream`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/stream.rs`
- **✅ `geom::vertex`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/vertex.rs`
- **✅ `geom::vertex_compact`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/geom/vertex_compact.rs`
- **✅ `gizmo`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/gizmo/mod.rs`
- **✅ `gizmo::pick`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/gizmo/pick.rs`
- **✅ `gizmo::rotate`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/gizmo/rotate.rs`
- **✅ `gizmo::scale`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/gizmo/scale.rs`
- **✅ `gizmo::translate`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/gizmo/translate.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/lib.rs`
- **✅ `light::gizmo`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/light/gizmo.rs`
- **✅ `light::set`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/light/set.rs`
- **✅ `light::sun`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/light/sun.rs`
- **✅ `loader::fbx::binary`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/fbx/binary.rs`
- **✅ `loader::fbx::export`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/fbx/export.rs`
- **✅ `loader::fbx::import`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/fbx/import.rs`
- **✅ `loader::fbx`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/fbx/mod.rs`
- **✅ `loader::gltf::export`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/gltf/export.rs`
- **✅ `loader::gltf::import`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/gltf/import.rs`
- **✅ `loader`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/mod.rs`
- **✅ `loader::obj::export`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/obj/export.rs`
- **✅ `loader::obj::import`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/obj/import.rs`
- **✅ `loader::usd`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/loader/usd.rs`
- **✅ `material::pbr`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/material/pbr.rs`
- **✅ `material::sampler`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/material/sampler.rs`
- **✅ `material::texture`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/material/texture.rs`
- **✅ `picking`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/picking.rs`
- **✅ `render::assemble`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/assemble.rs`
- **✅ `render::bounds`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/bounds.rs`
- **✅ `render::grid`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/grid.rs`
- **✅ `render::indirect`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/indirect.rs`
- **✅ `render::outline`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/outline.rs`
- **✅ `render::raytrace::accel`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/accel.rs`
- **✅ `render::raytrace::accum`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/accum.rs`
- **✅ `render::raytrace::denoise`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/denoise.rs`
- **✅ `render::raytrace::geometry`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/geometry.rs`
- **✅ `render::raytrace::gpu_bvh`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/gpu_bvh.rs`
- **✅ `render::raytrace::gpu_v2`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/gpu_v2.rs`
- **✅ `render::raytrace::integrator`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/integrator.rs`
- **✅ `render::raytrace::light`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/light.rs`
- **✅ `render::raytrace::material`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/material.rs`
- **✅ `render::raytrace::refract`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/refract.rs`
- **✅ `render::raytrace::scene`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/scene.rs`
- **✅ `render::raytrace`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace.rs`
- **✅ `render::shadow`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/render/shadow.rs`
- **✅ `scene::hierarchy`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/scene/hierarchy.rs`
- **✅ `scene`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/scene/mod.rs`
- **✅ `scene::node`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/scene/node.rs`
- **✅ `scene::visibility`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/scene/visibility.rs`
- **✅ `stats`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/stats.rs`
- **✅ `visibility`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/3D/src/visibility.rs`
- **✗ `camera`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/camera/mod.rs`
- **✗ `camera::projection`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/camera/projection.rs`
- **✗ `geom::edge`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/geom/edge.rs`
- **✗ `geom::edit`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/geom/edit/mod.rs`
- **✗ `geom::face`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/geom/face.rs`
- **✗ `geom::skinned`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/geom/skinned.rs`
- **✗ `geom::uv`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/geom/uv.rs`
- **✗ `light`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/light/mod.rs`
- **✗ `loader::gltf`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/loader/gltf/mod.rs`
- **✗ `loader::obj`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/loader/obj/mod.rs`
- **✗ `material::instance`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/material/instance.rs`
- **✗ `material`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/material/mod.rs`
- **✗ `material::npr`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/material/npr.rs`
- **✗ `material::splat`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/material/splat.rs`
- **✗ `material::volume`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/material/volume.rs`
- **✗ `render::drawlist`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/render/drawlist.rs`
- **✗ `render::integrators`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/render/integrators.rs`
- **✗ `render`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/render/mod.rs`
- **✗ `render::raytrace::mis`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/mis.rs`
- **✗ `render::raytrace::volume`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/render/raytrace/volume.rs`
- **✗ `render::submit`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/render/submit.rs`
- **✗ `scene::envmap`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/3D/src/scene/envmap.rs`

### `geom23-audio`（`02_geom23_toolkit/audio`）

共 26 个模块：✅ 0 / ✗ 26（0%）。

- **✗ `codec::aac::decode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/aac/decode.rs`
- **✗ `codec::aac::encode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/aac/encode.rs`
- **✗ `codec::aac`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/aac/mod.rs`
- **✗ `codec::flac::decode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/flac/decode.rs`
- **✗ `codec::flac::encode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/flac/encode.rs`
- **✗ `codec::flac`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/flac/mod.rs`
- **✗ `codec`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/mod.rs`
- **✗ `codec::mp3::decode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/mp3/decode.rs`
- **✗ `codec::mp3::encode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/mp3/encode.rs`
- **✗ `codec::mp3`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/mp3/mod.rs`
- **✗ `codec::wav::decode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/wav/decode.rs`
- **✗ `codec::wav::encode`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/wav/encode.rs`
- **✗ `codec::wav`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/codec/wav/mod.rs`
- **✗ `edit::envelope`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/edit/envelope.rs`
- **✗ `edit`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/edit/mod.rs`
- **✗ `edit::waveform`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/edit/waveform.rs`
- **✗ `effect`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/effect.rs`
- **✗ `format`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/format.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/lib.rs`
- **✗ `mix`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/mix.rs`
- **✗ `output::audiounit`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/output/audiounit.rs`
- **✗ `output`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/output/mod.rs`
- **✗ `output::ohaudio`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/output/ohaudio.rs`
- **✗ `output::wasapi`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/output/wasapi.rs`
- **✗ `resample`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/resample.rs`
- **✗ `timeline`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/audio/src/timeline.rs`

### `geom23-dcc`（`02_geom23_toolkit/dcc`）

共 7 个模块：✅ 7 / ✗ 0（100%）。

- **✅ `blender`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/dcc/src/blender/mod.rs`
- **✅ `blender::script`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/dcc/src/blender/script.rs`
- **✅ `blender::validate`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/dcc/src/blender/validate.rs`
- **✅ `c4d`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/dcc/src/c4d/mod.rs`
- **✅ `houdini`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/dcc/src/houdini/mod.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/dcc/src/lib.rs`
- **✅ `maya`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/dcc/src/maya/mod.rs`

### `geom23-engine`（`02_geom23_toolkit/engine`）

共 116 个模块：✅ 33 / ✗ 83（28%）。

- **✅ `app`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/app.rs`
- **✅ `config`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/config.rs`
- **✅ `edit::coalesce`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/edit/coalesce.rs`
- **✅ `edit::command`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/edit/command.rs`
- **✅ `edit::history`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/edit/history.rs`
- **✅ `edit::undo`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/edit/undo.rs`
- **✅ `layout`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/layout.rs`
- **✅ `overlay`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/overlay.rs`
- **✅ `playback`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/playback.rs`
- **✅ `plugin::builtin`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/plugin/builtin.rs`
- **✅ `plugin::context`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/plugin/context.rs`
- **✅ `plugin::cost`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/plugin/cost.rs`
- **✅ `plugin::lifecycle`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/plugin/lifecycle.rs`
- **✅ `plugin::manifest`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/plugin/manifest.rs`
- **✅ `plugin::registry`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/plugin/registry.rs`
- **✅ `plugin::trait_def`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/plugin/trait_def.rs`
- **✅ `project::budget`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/project/budget.rs`
- **✅ `quality::resolve`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/quality/resolve.rs`
- **✅ `quality::tier`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/quality/tier.rs`
- **✅ `render_state`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/render_state.rs`
- **✅ `renderer`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/renderer/mod.rs`
- **✅ `renderer::pass`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/renderer/pass.rs`
- **✅ `resource::ledger`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/resource/ledger.rs`
- **✅ `resource`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/resource/mod.rs`
- **✅ `resource::readout`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/resource/readout.rs`
- **✅ `resource::runtime`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/resource/runtime.rs`
- **✅ `runner`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/runner.rs`
- **✅ `scheduler`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/scheduler.rs`
- **✅ `stats`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/stats.rs`
- **✅ `widget::groups`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/widget/groups.rs`
- **✅ `widget`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/widget/mod.rs`
- **✅ `widget::nav`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/widget/nav.rs`
- **✅ `widget::theme`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`02_geom23_toolkit/engine/src/widget/theme.rs`
- **✗ `ai::mcp`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/mcp.rs`
- **✗ `ai`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/mod.rs`
- **✗ `ai::policy`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/policy.rs`
- **✗ `ai::provider::capability`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/capability.rs`
- **✗ `ai::provider::error`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/error.rs`
- **✗ `ai::provider`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/mod.rs`
- **✗ `ai::provider::native`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/native.rs`
- **✗ `ai::provider::openai_compat`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/openai_compat.rs`
- **✗ `ai::provider::registry`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/registry.rs`
- **✗ `ai::provider::request`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/request.rs`
- **✗ `ai::provider::stream`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/provider/stream.rs`
- **✗ `ai::tools`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/tools.rs`
- **✗ `ai::usage::budget`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/usage/budget.rs`
- **✗ `ai::usage::cost`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/usage/cost.rs`
- **✗ `ai::usage::ledger`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/usage/ledger.rs`
- **✗ `ai::usage`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/usage/mod.rs`
- **✗ `ai::usage::record`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/ai/usage/record.rs`
- **✗ `cloud::asset`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/cloud/asset.rs`
- **✗ `cloud::cache`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/cloud/cache.rs`
- **✗ `cloud::client`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/cloud/client.rs`
- **✗ `cloud::endpoint`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/cloud/endpoint.rs`
- **✗ `cloud`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/cloud/mod.rs`
- **✗ `cloud::sync`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/cloud/sync.rs`
- **✗ `cloud::telemetry`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/cloud/telemetry.rs`
- **✗ `collab`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/collab/mod.rs`
- **✗ `collab::permission`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/collab/permission.rs`
- **✗ `collab::presence`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/collab/presence.rs`
- **✗ `collab::session`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/collab/session.rs`
- **✗ `collab::sync`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/collab/sync.rs`
- **✗ `collab::transport`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/collab/transport.rs`
- **✗ `edit::clipboard`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/edit/clipboard.rs`
- **✗ `edit::drop`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/edit/drop.rs`
- **✗ `edit`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/edit/mod.rs`
- **✗ `edit::transform`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/edit/transform.rs`
- **✗ `export`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/export/mod.rs`
- **✗ `export::preset`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/export/preset.rs`
- **✗ `export::segment`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/export/segment.rs`
- **✗ `fault::classify`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/fault/classify.rs`
- **✗ `fault`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/fault/mod.rs`
- **✗ `fault::panic`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/fault/panic.rs`
- **✗ `fault::recover`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/fault/recover.rs`
- **✗ `fault::retry`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/fault/retry.rs`
- **✗ `input::keymap`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/input/keymap.rs`
- **✗ `input`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/input/mod.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/lib.rs`
- **✗ `loading::job`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/loading/job.rs`
- **✗ `loading`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/loading/mod.rs`
- **✗ `loading::progress`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/loading/progress.rs`
- **✗ `loading::queue`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/loading/queue.rs`
- **✗ `notify`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/notify.rs`
- **✗ `plugin::abi`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/plugin/abi.rs`
- **✗ `plugin::config`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/plugin/config.rs`
- **✗ `plugin::loader`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/plugin/loader.rs`
- **✗ `plugin`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/plugin/mod.rs`
- **✗ `project::autosave`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/project/autosave.rs`
- **✗ `project::doc`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/project/doc.rs`
- **✗ `project::format`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/project/format.rs`
- **✗ `project::io`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/project/io.rs`
- **✗ `project::migrate`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/project/migrate.rs`
- **✗ `project`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/project/mod.rs`
- **✗ `project::recent`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/project/recent.rs`
- **✗ `quality`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/quality/mod.rs`
- **✗ `secure::credential`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/secure/credential.rs`
- **✗ `secure`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/secure/mod.rs`
- **✗ `secure::policy`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/secure/policy.rs`
- **✗ `secure::sign`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/secure/sign.rs`
- **✗ `secure::token`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/secure/token.rs`
- **✗ `sequence`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/sequence/mod.rs`
- **✗ `sequence::snapping`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/sequence/snapping.rs`
- **✗ `settings::apply`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/settings/apply.rs`
- **✗ `settings::migrate`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/settings/migrate.rs`
- **✗ `settings`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/settings/mod.rs`
- **✗ `settings::override_store`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/settings/override_store.rs`
- **✗ `settings::registry`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/settings/registry.rs`
- **✗ `settings::schema`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/settings/schema.rs`
- **✗ `tool`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/tool/mod.rs`
- **✗ `tool::session`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/tool/session.rs`
- **✗ `toolchain::bake`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/toolchain/bake.rs`
- **✗ `toolchain::batch`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/toolchain/batch.rs`
- **✗ `toolchain::convert`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/toolchain/convert.rs`
- **✗ `toolchain::inspect`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/toolchain/inspect.rs`
- **✗ `toolchain::material_graph`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/toolchain/material_graph.rs`
- **✗ `toolchain`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/engine/src/toolchain/mod.rs`

### `geom23-video`（`02_geom23_toolkit/video`）

共 30 个模块：✅ 0 / ✗ 30（0%）。

- **✗ `clip`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/clip.rs`
- **✗ `composite`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/composite.rs`
- **✗ `container::avi::demux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/avi/demux.rs`
- **✗ `container::avi`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/avi/mod.rs`
- **✗ `container::avi::mux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/avi/mux.rs`
- **✗ `container::mkv::demux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mkv/demux.rs`
- **✗ `container::mkv`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mkv/mod.rs`
- **✗ `container::mkv::mux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mkv/mux.rs`
- **✗ `container`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mod.rs`
- **✗ `container::mov::demux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mov/demux.rs`
- **✗ `container::mov`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mov/mod.rs`
- **✗ `container::mov::mux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mov/mux.rs`
- **✗ `container::mp4::demux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mp4/demux.rs`
- **✗ `container::mp4`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mp4/mod.rs`
- **✗ `container::mp4::mux`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/container/mp4/mux.rs`
- **✗ `decoder`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/decoder.rs`
- **✗ `encoder`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/encoder.rs`
- **✗ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/lib.rs`
- **✗ `marker`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/marker.rs`
- **✗ `operation::link`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/operation/link.rs`
- **✗ `operation`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/operation/mod.rs`
- **✗ `operation::retime`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/operation/retime.rs`
- **✗ `operation::slip`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/operation/slip.rs`
- **✗ `operation::split`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/operation/split.rs`
- **✗ `operation::trim`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/operation/trim.rs`
- **✗ `selection`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/selection.rs`
- **✗ `sync`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/sync.rs`
- **✗ `timeline`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/timeline.rs`
- **✗ `track`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/track.rs`
- **✗ `transition`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`02_geom23_toolkit/video/src/transition.rs`
<!-- END GEN:mod-toolkit -->

---

# 附录　服务端 crate 模块底账

> `04_geom23_server` 与渲染无关，但同属「有没有代码」这件事，放这里备查。

<!-- BEGIN GEN:mod-server -->
共 2 个 crate、17 个模块：**✅ 有实现 6 / ✗ 骨架 11**（可调用率 35%）。

> `✅` 只代表文件里有真实代码，**不等于功能完备**；`✗` 是骨架文件（除注释与 `pub mod` / `use` / 属性外没有代码），不可调用。
> 「传参 / 返回」取自文件头 `参数和返回：`，按 `->` 与「返回」拆开；拆不出来就整体留在传参。

### `geom23-collab-server`（`04_geom23_server/collab_server`）

共 9 个模块：✅ 3 / ✗ 6（33%）。

- **✅ `config`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`04_geom23_server/collab_server/src/config.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`04_geom23_server/collab_server/src/lib.rs`
- **✅ `main`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`04_geom23_server/collab_server/src/main.rs`
- **✗ `assets`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/collab_server/src/assets.rs`
- **✗ `ordering`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/collab_server/src/ordering.rs`
- **✗ `permission`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/collab_server/src/permission.rs`
- **✗ `protocol`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/collab_server/src/protocol.rs`
- **✗ `session`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/collab_server/src/session.rs`
- **✗ `snapshot`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/collab_server/src/snapshot.rs`

### `geom23-mcp-server`（`04_geom23_server/mcp_server`）

共 8 个模块：✅ 3 / ✗ 5（38%）。

- **✅ `config`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`04_geom23_server/mcp_server/src/config.rs`
- **✅ `(crate 根)`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`04_geom23_server/mcp_server/src/lib.rs`
- **✅ `main`** — （无注释）
  - 传参 / 返回：—（文件头未写）
  - 落点：`04_geom23_server/mcp_server/src/main.rs`
- **✗ `dispatch`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/mcp_server/src/dispatch.rs`
- **✗ `lifecycle`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/mcp_server/src/lifecycle.rs`
- **✗ `resources`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/mcp_server/src/resources.rs`
- **✗ `stdio`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/mcp_server/src/stdio.rs`
- **✗ `tools`** — （无注释）
  - 传参 / 返回：—（骨架，不可调用）
  - 落点：`04_geom23_server/mcp_server/src/tools.rs`
<!-- END GEN:mod-server -->

---

# 收编记录

- **2026-12-17**　渲染器集合收口：本清单**不再把 `03_geom23_demo/01_renderer/raster`（`ID = geom23_render_raster`，阴影贴图 / 光照贴图 / 无阴影三个大类）列成一台渲染器**。全仓渲染器 = `00_必读/03` §29 表的 A/B/C/D 四条出图路径；`raster` 判为内置视口系（A）的内部件（出图方式与 A 相同、差别只在阴影覆盖层是烘还是算），留在 `01_renderer` 里给 `tools/render_case` 材质球阵与自检用，案例不许拿它出图（`03` §29.8）。
- **2026-12-15 20:10**　`demo_model_io` 候选区收编：`01_geom23_sdk/core/src/codec/`（base64 / DEFLATE·zlib）、`02_geom23_toolkit/3D/src/loader/`（`obj` / `gltf` / `fbx` 读写 + `RawMesh` 中立层 + `detect/import/export`）→ B2 `ImportMesh`；候选区 `sdk/`、`toolkit/` 与暂存副本已删除，案例侧只留 `io::Format` 展示名、示例几何与往返报告。
- **2026-12-15 20:14**　`demo_render`（今 `03_geom23_demo/01_renderer` / crate `geom23-pipeline`）V2 候选区收编：`01_geom23_sdk/render/src/material/`（程序化贴图 `Image / TextureSet / MaterialKind`）、`01_geom23_sdk/render/src/mesh/`（`MeshData` 球体生成 + GM2M 编解码）、`01_geom23_sdk/gpu/src/shader/spirv.py`（生成期类型自检增强）、`02_geom23_toolkit/3D/src/render/raytrace/{geometry,material,light,scene,integrator,accum,denoise,gpu_v2}.rs` + `shaders/{gen_v2.py,raytrace_v2.spv}` → A4 / A5 / A8 / A9；候选区 `sdk/`、`toolkit/` 与暂存副本已删除，案例侧只留 `plugin.rs`、`assets.rs`。
- **2026-12-15 20:16**　清单同步：A4 `Eval*` / `Compute*` 六条按 `brdf.rs` 实际实现改 `◐`；A9 `CreateDenoiser` / `Denoise` 按 `denoise.rs` 改 `◐`；A5 `CreatePathTracingIntegrator` 已在 20:14 改 `◐`；统计同步重算。
- **2026-12-15 20:24**　修正导入模型朝向 / 法线：`loader::{import, import_as, export}` 统一做 Y-up↔Z-up 与 UV 翻 V（`11` §七 唯一转换点），缺失法线不再填常量 `+Z`，改按三角面面积加权重建；案例 `io::import::{obj,gltf,fbx}` 改走 `loader::import_as`。贴图仍缺（loader 只存几何、`BuiltinViewport` 无 UV/贴图采样）。
- **2026-12-17**　按 USD 标准补 A3 的八条数据接口（`LoadUsd` / `SaveUsd` / `ImportUsda` / `ExportUsda` / `ValidateStage` / `EvaluateStage` / `ResolveBinding` / `XformCacheWorld`，全部 `✅`，落点 `usd` / `usd_io`），并给**全部 285 条**加「怎么用」一行（≤ 50 字：可用项写起手函数与配对，缺项写替代或「按落点补签名」）。
- **2026-12-17**　按重构后的仓库校一遍三态与落点：`usd` / `usd_io` 两个 crate 进 SDK（A13 现九个 crate、265 个模块，✅ 201 / ✗ 64）；A3 的 `CreateScene` / `CreateMesh` / `CreateInstancedMesh` / `CreateMaterial` / `CreateLight` / `CreateCamera` 六条按 USD 层已有资产改 `◐`（运行期签名仍未成），`SampleAreaLight` / `ComputeLightAttenuation` 改 `◐`（`raytrace/light.rs` 的 `Emitter`），`SampleBSDF` / `EvalBSDF` / `PdfBSDF` 改 `◐`（`raytrace/material.rs` 的 `Material` trait），`BuildBVH` 改 `◐`（`accel.rs::SceneAccel::build`），`RenderFrame` 改 `◐`（`render/src/pipeline.rs`），`CaptureRenderDocFrame` 退回 `✗`（`gpu/src/debug_ext.rs` 只有注释签名）；`scene/*.rs` 与 `raytrace/{tracer,shade,frame,bvh}.rs` 的落点全部改指现存文件；统计按条目重算。
- **2026-12-15 21:05**　材质 / 贴图全链路 + 坐标轴对齐 + 渲染贴图通路：
  1. 2D 图像补实现：`geom23-2d::image`（PNG 解码/编码、JPEG 基线解码，sRGB↔线性按 `10`）；
  2. 3D loader：`RawMaterial` / `MeshPart` / `UpAxis`，三格式导入导出都带 PBR 基色材质与基色贴图（OBJ+MTL+PNG、glTF pbrMetallicRoughness + 节点层级 + 多 primitive + data URI PNG、FBX ASCII GlobalSettings/UV 层/材质/贴图连接）；坐标轴在 `normalize_import` 唯一转换点按 `UpAxis` 统一到 Z-up，FBX 单位按 UnitScaleFactor 归米，导出恒 Y-up；
  3. 渲染贴图通路：软光栅 `MeshView::uvs`、`ScreenVertex::uv`、`TexPaint` 逐像素双线性采样；新增 `SoftRenderer::draw_mesh_surface_textured / draw_mesh_unlit_textured`（`lit` = 逐顶点光照 × 贴图反照率，`tex` = 纯贴图 × 基色因子）；`Mesh::view()` 摊平 UV；视口 `Item` 增 `texture` / `tint`，`Mode::Tex` 真采样贴图；带贴图帧在 GPU 档整帧回落 CPU（GPU 顶点格式暂无 UV/贴图）；`demo_model_io` 按子网格逐材质绘制并显示材质/贴图计数。

---

# 统计

## 契约章逐门计数

- **A1 设备、上下文、命令**：✅ 3 · ◐ 7 · ✗ 10（共 20 条）
- **A2 资源与内存**：✅ 1 · ◐ 10 · ✗ 10（共 21 条）
- **A3 场景与数据契约**：✅ 9 · ◐ 8 · ✗ 35（共 52 条，含 8 条 USD 数据接口）
- **A4 着色模型与 BRDF 库**：✅ 1 · ◐ 7 · ✗ 15（共 23 条）
- **A5 可插拔积分器**：✅ 2 · ◐ 7 · ✗ 21（共 30 条）
- **A6 可见性与加速结构**：✅ 2 · ◐ 3 · ✗ 9（共 14 条）
- **A7 帧图与 Pass 组合**：✅ 3 · ◐ 3 · ✗ 6（共 12 条）
- **A8 着色器系统**：✅ 0 · ◐ 2 · ✗ 7（共 9 条）
- **A9 后处理与输出**：✅ 1 · ◐ 3 · ✗ 6（共 10 条）
- **A10 SDK 调试与验证**：✅ 0 · ◐ 0 · ✗ 8（共 8 条）
- **A11 编辑器与交互**：✅ 13 · ◐ 0 · ✗ 0（共 13 条）
- **A12 文档与验收纪律**：✅ 3 · ◐ 0 · ✗ 0（共 3 条）
- **B1 工程层（`engine`）**：✅ 0 · ◐ 14 · ✗ 0（共 14 条）
- **B2 工具链（材质 / 着色器图 / 烘焙 / 性能 / 导入导出 / CLI）**：✅ 7 · ◐ 8 · ✗ 40（共 55 条）
- **B3 2D / 音频 / 视频**：✗ 1（整片骨架，不计实现）

- **SDK 合计**：✅ 38 · ◐ 50 · ✗ 127（共 215 条）
- **Toolkit 合计**：✅ 7 · ◐ 22 · ✗ 41（共 70 条，含 B3 那 1 条整片骨架）
- **总计**：✅ 45 · ◐ 72 · ✗ 168（285 条，每条都带「怎么用」，≤ 50 字）

**读法**：数字是正文条目的直接统计（2026-12-17 重算）；A1 / A2 / A6 多为「实现齐、接口没抽」，A3 / A4 / A5 / A7 / A8 / A9 多为「缺东西」，成本在算法。

## 契约章与模块底账怎么对

- 一行契约可以对应底账里好几个文件（`EvalBRDF` ↔ `shade.rs`），也可能一个都对不上（✗ 只有设计签名）。
- 底账 ✅ 却不进契约的，是纯内部件（`container::arena`、`json::parse`、`mem::pod`）——它们不需要对外签名。
- 契约 ✗ 而底账里某 crate 一片 ✅，说明能力在别的层面（如 A4 的 IBL 全族 ✗，但 `gpu/src/compress/` 是 ✅）——别看到一片 ✅ 就以为 IBL 有了。
