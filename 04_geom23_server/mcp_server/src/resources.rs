// USD 符合性待核：未过契约 §21 三闸
//! resources：可读取的数据。
//!
//! 判断标准只有一句：**会改东西的是 `tools`，只读的是 `resources`。**
//! 把「读场景」做成 tool 的错误在于：很多客户端对 tools 会要求用户确认，
//! AI 每读一次就要弹一次窗，用户会在第三次点击时放弃使用。
//!
//! ## 计划 API
//!
//! ```text
//! pub struct ResourceTable { roots: Vec<PathBuf> }
//!
//! impl ResourceTable {
//!     pub fn list(&self, cursor: Option<&str>) -> ListPage;
//!     pub fn read(&self, uri: &str) -> Result<Vec<ResourceContents>, RpcError>;
//! }
//! ```
//!
//! ## URI 方案
//!
//! | URI | 内容 | 是否会变 |
//! |---|---|---|
//! | `geom23://scene/summary` | 场景概览：对象数、包围盒、材质数 | 随编辑变 |
//! | `geom23://scene/nodes?page=N` | 对象列表，分页 | 随编辑变 |
//! | `geom23://node/<id>` | 单个对象的属性 | 随编辑变 |
//! | `geom23://project/meta` | 工程元信息：格式版本、单位、坐标系 | 基本不变 |
//! | `geom23://assets/<hash>` | 资产原字节（`blob`） | 不变（内容寻址） |
//!
//! **URI 一旦发布就不能改语义**。改名可以，改含义不行——AI 侧可能把 URI 写进了提示词，
//! 语义漂移会让「同一句话在不同版本里指不同东西」。
//!
//! ## 分页是硬要求
//!
//! `scene/nodes` 必须分页（默认 200 条）。一个大场景几千个对象，一次吐完会：
//!
//! - 撑爆上下文（AI 侧有 token 上限，截断后它看到的是「前半段场景」，会得出错误结论）；
//! - 让客户端解析卡顿；
//! - 触发 `--max-result-bytes` 后变成引用，反而多一轮往返。
//!
//! 游标用**不透明字符串**（`page=2` 只是当前实现），不要暴露序号，便于以后换实现。
//!
//! ## 路径安全
//!
//! `geom23://assets/<hash>` 之外，还有一类「按路径读文件」的能力（导入的图片、模型）。
//! 所有路径必须：
//!
//! 1. 规范化（`..`、软链接都解开）；
//! 2. **按路径分段**判断是否在 `--workspace` 内（字符串前缀比较会把 `/a/bc` 判成
//!    `/a/b` 的子路径）；
//! 3. 拒绝一切绝对路径与盘符路径。
//!
//! ## 明确不做
//!
//! - **不做 `resources/subscribe`**：需要推送由工程变更触发，而变更通知的语义
//!   （合并、批量撤销）还没定。先不声明这个能力。
//! - **不做写资源的 `resources/write`**：写就是改状态，必须走 `tools` 的确认与幂等。

// TODO(M5): ResourceTable、ListPage、URI 解析与 workspace 边界检查。