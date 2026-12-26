# `geom23_usd` 设计
目录：`01_geom23\l1_geom23_usd`，层级 L1。
## 1. 定位
USD 层。**以 OpenUSD 为准**，负责 USD 文件的读写、场景数据的表示和时间采样，供 3D 场景、网格和文件读写使用。
一句话：只回答“USD 里有什么、怎么读出来、怎么写回去”，不负责场景逻辑、渲染、业务。
## 2. 依据
| 内容 | 依据 |
|---|---|
| 文件格式、合成、场景结构 | OpenUSD |
| 网格、变换、相机、灯光等数据定义 | OpenUSD 的几何模式 |
| 数值计算 | `geom23_math`（原设计稿写的 `geom23_num` 未建包） |
## 3. 实现方式（已定）
**采用方案 B（2026-12-25 已定）：用 Rust 自己实现，不绑定 OpenUSD 库。**
- `.usda` 文本层读写、组合（引用 / 继承 / 变体）、时间采样、schema（网格 / 变换 / 相机 / 灯光 / 材质）与 `Stage` 已落地；`02_API` 当前 27 模块 / 263 函数，0 条骨架。
- `.usdc` 二进制与 `.usdz` 包明确返回 `Unsupported`，不静默降级。
- 路径 / 值域在 `geom23_contracts::usd` 定义一份，本 crate 只实现与再导出。
## 4. 架构
```
scene3d ──读场景、改属性、保存──▶
┌──────────────────── geom23_usd ────────────────────┐
│  stage     打开、保存、场景的增删改查                  │
│  prim      节点、属性、关系                           │
│  compose   引用、继承、变体、层                        │
│  time      时间采样                                 │
│  schema    网格、变换、相机、灯光等类型的数据读写       │
│  notify    变更通知                                 │
└──────┬──────────────────────┬───────────────────────┘
       │                      │
   geom23_math          geom23_mesh（只使用数据类型）
```
## 5. 模块划分
| 模块 | 职责 |
|---|---|
| `stage` | 打开、新建、保存场景；设置默认时间范围 |
| `prim` | 节点的增删改查、层级遍历、按名称和类型查找 |
| `attr` | 属性的读写、类型、数组值 |
| `compose` | 引用、内部继承、变体的切换与查询、层的编辑目标 |
| `time` | 按时间取值、写入时间采样、列出已有采样时间 |
| `schema` | 网格、变换、相机、灯光、材质的读写 |
| `notify` | 监听场景变化，通知调用方哪些节点变了 |
| `convert` | USD 类型与契约类型互转 |
## 6. 接口
```rust
pub struct Stage { /* 自研层栈与 `.usda` 解析器 */ }
impl Stage {
    pub fn open(path: &str) -> Result<Stage>;
    pub fn create() -> Result<Stage>;
    pub fn save(&self) -> Result<()>;
    pub fn root(&self) -> Prim;
    pub fn define_prim(&mut self, path: &str, type_name: &str) -> Result<Prim>;
    pub fn time_range(&self) -> Option<(f64, f64)>;
    pub fn set_time(&mut self, seconds: f64);
    pub fn subscribe(&mut self, f: Box<dyn Fn(Change)>) -> ChangeHandle;
}
```
- 场景可修改的操作统一在 `Stage` 上，读取通过 `Prim` 进行；
- 所有读写都返回契约里对应的错误类型，不暴露 OpenUSD 的异常；
- 时间单位对外统一为秒。
## 7. 数据约定
| 内容 | 约定 |
|---|---|
| 坐标 | USD 默认的右手系、Y 向上，与 3D 画布约定一致 |
| 单位 | 以场景声明的单位为准，读出时换算为米 |
| 网格 | 直接对应 USD 的网格定义，属性命名不变 |
| 色彩 | 线性空间；特性文件由 `geom23_image` 的 ICC 模块处理 |
| 数值 | 对外用 f64 |
## 8. 变更通知
- 外部修改场景后，由 `notify` 汇总为“哪些节点的新增、删除、属性变化”再通知；
- 同一批修改只通知一次；
- 通知里只给节点路径和变化类型，不携带整份数据。
## 9. 依赖
- `geom23_contracts`、`geom23_math`；
- 零第三方 OpenUSD 依赖（方案 B 自研 `.usda` 读写）。
不依赖 scene3d、render、kernel、mesh、image。
## 10. 与相邻 crate 的边界
| 相邻 crate | 归属 |
|---|---|
| `scene3d` | 场景的组织逻辑、节点与网格的对应、编辑规则 |
| `geom23_mesh` | 网格的编辑与建模；与 USD 网格数据的互转放在它的 `convert` 模块 |
| `geom23_anim` | 曲线求值；本 crate 只负责读写时间采样 |
| `geom23_image` | 纹理像素与 ICC |
| `geom23_io` | PSD 等非 USD 文件的读写 |
| `geom23_platform` | 文件路径、文件监听 |
这里要更正上一轮的一个说法：我当时写的是“与 USD 互转验收”放在网格模块里，并且“文件读写属 `geom23_io`”。现在有了专门的 `geom23_usd`，USD 文件的读写归它，网格模块只负责数据类型的互转。
## 11. 层级问题（已定）
网格数据类型放进契约层：`geom23_contracts::mesh` 定义 `Mesh` / `Orientation` / primvar / 细分方案，
`geom23_mesh` 与 `geom23_usd` 都只再导出，两个 crate 都留在 L1 且互不依赖。
## 12. 不包含
场景的编辑规则、渲染、网格建模、动画曲线求值、非 USD 文件格式、业务语义。
## 13. 验收
1. 打开 OpenUSD 自带的示例场景，节点数、属性值与官方工具一致；
2. 新建场景写入网格、变换、相机后保存，再用官方工具打开无差异；
3. 引用、变体切换后的结果与官方工具一致；
4. 时间采样读写往返无损失；
5. 文件损坏、路径不存在、类型不匹配时返回明确错误，不崩溃；
6. 在鸿蒙构建目标上无第三方 OpenUSD 依赖即可编译与跑通 `.usda` 往返。
## 14. 当前状态（2026-12-26）
- 已完成：stage / prim / attr / schema / time / compose / notify / convert；`.usda` 读写、引用与变体、时间采样、材质 13 贴图槽与 USD 导出已通。
- 未支持：`.usdc` / `.usdz`（显式 `Unsupported`）。
- `geom23_mesh` 与 `geom23_usd` 的共享数据类型在 `geom23_contracts::mesh`，两个 crate 互不依赖。