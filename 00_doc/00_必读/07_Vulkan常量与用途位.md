# Vulkan 常量与用途位（隐秘错误清单）

是什么：一份「照着手抄常量 → 驱动不报错 → 画面看着还行但功能是假的」的排查清单。核心只有一句：**Vulkan 里最贵的错误不是崩溃，是静默降级**。

为什么单独立一篇：这类错误没有日志、没有返回码、没有校验层提示（无校验层时），唯一证据是画面和一个能自己读像素的探针。E34（远景盖近景）五轮没抓到，就是因为全程在“读代码 + 看截图”，没在“对常量”。

---

## 一、先记住这几条判据

1. **`VK_SUCCESS` 只说明参数被接受，不说明参数表达了你的意图**。用途位不足、`sType` 错位、附件格式不匹配，驱动一律容忍；它会在真正用到时才“悄悄不生效”。
2. **`usage` 只出现在 `vkCreateImage`**。render pass 的 `VkAttachmentDescription` 里**没有** `usage` 字段。所以“render pass 建成功 + framebuffer 建成功 + 管线建成功”这三件事，**都不能证明用途位是对的**。
3. **状态设了但行为像没设** → 第一嫌疑是**资源描述符 / 结构体类型常量**，不是管线状态本身。`depthTestEnable = 1` 写了却不生效，先查深度图有没有拿到 `DEPTH_STENCIL_ATTACHMENT_BIT`。
4. **一位之差不会报错，只会“换个说法”出画面**。`0x10` 与 `0x20` 的差别是“深度图像变成了第二张颜色图”，症状是遮挡关系退化成“谁后提交谁盖谁”。

---

## 二、`VkImageUsageFlagBits` 对照表

### 2.1 Vulkan 1.0 核心八位

| 常量 | 值 | 含义 | 写错时的典型症状 |
|---|---|---|---|
| `TRANSFER_SRC_BIT` | `0x01` | 传输（复制）的源 | 截图 / 回读拿不到内容 |
| `TRANSFER_DST_BIT` | `0x02` | 传输的目标 | 上传 / 清屏无效 |
| `SAMPLED_BIT` | `0x04` | 着色器可采样 | 纹理全黑；阴影贴图采样不到 |
| `STORAGE_BIT` | `0x08` | 存储图像（可读写） | compute 写不进去 |
| `COLOR_ATTACHMENT_BIT` | `0x10` | 颜色附件（渲染目标） | **被误当成深度位时的元凶** |
| `DEPTH_STENCIL_ATTACHMENT_BIT` | `0x20` | 深度 / 模板附件 | **写成 `0x10` → 深度测试整块失效 → 远盖近** |
| `TRANSIENT_ATTACHMENT_BIT` | `0x40` | 允许惰性分配内存 | 无（只是“允许”，不是“一定”） |
| `INPUT_ATTACHMENT_BIT` | `0x80` | 输入附件（片元着色器读） | 读不到上一 subpass 结果 |

### 2.2 1.1 之后新增（手抄表若只抄上面八个，遇到视频 / VRS 就漏）

| 常量 | 值 |
|---|---|
| `FRAGMENT_SHADING_RATE_ATTACHMENT_BIT`（旧名 `SHADING_RATE_IMAGE_BIT`） | `0x100` |
| `FRAGMENT_DENSITY_MAP_BIT_EXT` | `0x200` |
| `VIDEO_DECODE_DST / SRC / DPB_BIT_KHR`（并入 1.3） | `0x400` / `0x800` / `0x1000` |
| `VIDEO_ENCODE_DST / SRC / DPB_BIT_KHR` | `0x2000` / `0x4000` / `0x8000` |

### 2.3 三处语义陷阱（比数值更容易错）

1. **深度附件 ≠ 可采样深度**。要做阴影采样必须 `DEPTH_STENCIL_ATTACHMENT_BIT | SAMPLED_BIT`。只写前者，阴影贴图全黑；只写后者，深度测试不生效。
2. **`TRANSIENT_ATTACHMENT_BIT` 是“允许”**，不是“不占内存”。它必须配合 `LAZILY_ALLOCATED` 内存才算数。
3. **`INPUT_ATTACHMENT_BIT` 只对片元着色器可读**，且必须在 subpass 里声明为 input reference，光加用途位不生效。

---

## 三、`sType` 是同一类错误的第二个高发区

`VkStructureType` 是手抄表里最容易错位的一段：数值相邻、名字相似、写错了驱动只当“这是个我不认识的结构”。本仓已修正并钉住六处：

| 结构体 | 错值 → 正值 |
|---|---|
| `PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO` | 27 → 25 |
| `PIPELINE_RASTERIZATION_STATE_CREATE_INFO` | 22 → 23 |
| `PIPELINE_VIEWPORT_STATE_CREATE_INFO` | 23 → 22 |
| `PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO` | 20 → 19 |
| `PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO` | 21 → 20 |
| `PIPELINE_LAYOUT_CREATE_INFO` | 17 → 30 |
| `PIPELINE_CACHE_CREATE_INFO` | 37 → 17 |
| `IMAGE_VIEW_CREATE_INFO` | 14 → 15 |

注意 22/23 与 20/21 是**互换**关系：抄错一次会让两个结构互相串位，症状是“某个状态完全不起作用”，且两个错互相掩盖。

---

## 四、怎么证明“它真的生效了”（唯一可信的方式）

1. **做二元可判读的探针**：近红远蓝两颗同心球、**先近后远**提交、离屏渲染、直接读回像素计数。判据一句话：红像素为 0 ⇒ 深度测试没参与。
2. **拿算子做反证**：把 `depthCompareOp` 依次覆盖成 `NEVER` / `ALWAYS` / `LESS` / `GREATER_OR_EQUAL`。如果 `NEVER` 也能画出东西，说明深度状态被整块忽略——这一条比任何代码阅读都硬。
3. **不要用截图当判据**：窗口抢前台、DPI 缩放、面板遮挡、旧进程残留窗口，任何一条都能让截图骗人。
4. **不要用“创建成功”当判据**：见 §一 条 2。

本仓的落地物：`tools/gpu_probe` 的 `--stage depth`（离屏 + 计数，不经过案例层），以及 `GEOM23_GPU_DEPTH_OP` 覆盖开关（诊断用，出问题才开）。

---

## 五、防复发：把常量钉死在单测里

- `01_geom23_sdk/gpu/src/pipeline.rs` 的单测 `ffi_constant_tables_match_the_spec`：用途位、格式码、布局码、整张 `sType` 表逐项断言。
- 原则：**手抄的常量表必须有一条测试，断言的是“规范值”而不是“我的代码当时写的值”**。否则测试只是把 bug 又抄了一遍。
- 新增任何一个 FFI 常量，同一轮补断言；不补等于给自己留一个静默失败点。

---

## 六、相关文档

- 事故全过程与五轮抓不到的原因：`00_doc/00_必读/03_geom23 USD 规范.md` **E34**
- “创建成功 ≠ 功能生效”的同一类教训：同文件 **E35**（UI 只接画没接喂）
- 深度范围与反向 Z 的约定：`00_doc/00_必读/03_geom23 USD 规范.md §27`
- GPU 后端层级与职责：`00_doc/00_必读/03_geom23 USD 规范.md`
