// USD 符合性待核：未过契约 §21 三闸
//! 是什么：帧图：pass 依赖、资源别名与屏障推导（纯 CPU 部分）。
//! 参数和返回：构建 pass 节点与资源依赖，编译出执行顺序与屏障表。
//! 一般用法：一帧编一次，同一拓扑可复用编译结果。
//! 用在案例：暂无

use geom23_core::error::{Error, Result};
// sdk · geom23_core::mem::align::align_up_u64(value: u64, align: u64) -> u64
//   任意 align，align <= 1 直通；本模块原先自带一份（判 `align == 0`），已收口
//   来源 01_geom23_sdk/core/src/mem/align.rs
use geom23_core::mem::align::align_up_u64;

/// pass 句柄。由 `add_pass` 按声明顺序分配。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PassId(u32);

impl PassId {
    /// 声明顺序（也是同层拓扑排序的 tie-break 依据）。
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// 资源句柄。由 `import` / `transient` 按声明顺序分配。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ResourceId(u32);

impl ResourceId {
    /// 声明顺序。
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// 资源类别。只影响别名槽位的对齐粒度，不影响屏障。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResourceKind {
    /// 顶点 / 索引 / UBO / SSBO / staging。
    Buffer,
    /// 颜色附件、深度附件、采样纹理。
    Texture,
}

impl ResourceKind {
    /// 别名槽位的对齐要求。
    ///
    /// 缓冲按 256（`minUniformBufferOffsetAlignment` 的常见上限），纹理按 4096
    /// （块压缩纹理的块大小与多数驱动的行对齐都能被它整除）。
    /// 取偏大只浪费几 KB；取偏小会踩到「同一块显存被两个资源以不同对齐解读」。
    pub const fn align(self) -> u64 {
        match self {
            Self::Buffer => 256,
            Self::Texture => 4096,
        }
    }
}

/// 一次资源访问的语义。**写访问**串行化前后所有访问，读访问之间可以并行。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    /// 顶点缓冲读取。
    VertexRead,
    /// 索引缓冲读取。
    IndexRead,
    /// 间接绘制 / 间接分派参数读取。
    IndirectRead,
    /// UBO 读取。
    UniformRead,
    /// SSBO / 存储纹理读取。
    StorageRead,
    /// SSBO / 存储纹理写入。
    StorageWrite,
    /// 作为拷贝源读取（staging 回读、mip 生成）。
    TransferRead,
    /// 作为拷贝目标写入（staging 上传）。
    TransferWrite,
    /// 颜色附件写入。
    ColorWrite,
    /// 深度 / 模板附件读写（深度测试天生既读又写）。
    DepthReadWrite,
    /// 交给呈现引擎。只出现在导入资源的最后一次访问上。
    Present,
}

impl Access {
    /// 是否写访问。
    pub const fn is_write(self) -> bool {
        matches!(
            self,
            Self::StorageWrite | Self::TransferWrite | Self::ColorWrite | Self::DepthReadWrite
        )
    }

    /// 对应的 stage 与 access 位。屏障的两端就是它们的差分。
    pub const fn state(self) -> AccessState {
        match self {
            Self::VertexRead => {
                AccessState::new(StageMask::VERTEX_INPUT, AccessMask::INDEX_VERTEX_READ)
            }
            Self::IndexRead => {
                AccessState::new(StageMask::INDEX_INPUT, AccessMask::INDEX_VERTEX_READ)
            }
            Self::IndirectRead => {
                AccessState::new(StageMask::DRAW_INDIRECT, AccessMask::INDIRECT_READ)
            }
            Self::UniformRead => AccessState::new(
                StageMask::VERTEX_SHADER
                    .union(StageMask::FRAGMENT_SHADER)
                    .union(StageMask::COMPUTE),
                AccessMask::UNIFORM_READ,
            ),
            Self::StorageRead => AccessState::new(SHADER_STAGES, AccessMask::STORAGE_READ),
            Self::StorageWrite => AccessState::new(SHADER_STAGES, AccessMask::STORAGE_WRITE),
            Self::TransferRead => AccessState::new(StageMask::TRANSFER, AccessMask::TRANSFER_READ),
            Self::TransferWrite => {
                AccessState::new(StageMask::TRANSFER, AccessMask::TRANSFER_WRITE)
            }
            Self::ColorWrite => {
                AccessState::new(StageMask::COLOR_ATTACHMENT, AccessMask::COLOR_WRITE)
            }
            Self::DepthReadWrite => AccessState::new(
                StageMask::EARLY_FRAGMENT.union(StageMask::LATE_FRAGMENT),
                AccessMask::DEPTH_STENCIL_READ.union(AccessMask::DEPTH_STENCIL_WRITE),
            ),
            Self::Present => AccessState::new(StageMask::BOTTOM_OF_PIPE, AccessMask::NONE),
        }
    }

    /// 调试用短名。
    pub const fn name(self) -> &'static str {
        match self {
            Self::VertexRead => "vertex",
            Self::IndexRead => "index",
            Self::IndirectRead => "indirect",
            Self::UniformRead => "uniform",
            Self::StorageRead => "storage-read",
            Self::StorageWrite => "storage-write",
            Self::TransferRead => "xfer-read",
            Self::TransferWrite => "xfer-write",
            Self::ColorWrite => "color",
            Self::DepthReadWrite => "depth",
            Self::Present => "present",
        }
    }
}

const SHADER_STAGES: StageMask = StageMask::VERTEX_SHADER
    .union(StageMask::FRAGMENT_SHADER)
    .union(StageMask::COMPUTE);

/// 管线阶段位。与 Vulkan 的 `VkPipelineStageFlagBits` 一一对应，但映射动作在 `pass` 里做。
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct StageMask(u32);

impl StageMask {
    /// 空集（未定义状态）。
    pub const NONE: Self = Self(0);
    /// 顶点输入。
    pub const VERTEX_INPUT: Self = Self(1 << 0);
    /// 索引输入。
    pub const INDEX_INPUT: Self = Self(1 << 1);
    /// 间接绘制 / 间接分派参数。
    pub const DRAW_INDIRECT: Self = Self(1 << 2);
    /// 顶点着色。
    pub const VERTEX_SHADER: Self = Self(1 << 3);
    /// 早期深度测试。
    pub const EARLY_FRAGMENT: Self = Self(1 << 4);
    /// 后期深度测试。
    pub const LATE_FRAGMENT: Self = Self(1 << 5);
    /// 片元着色。
    pub const FRAGMENT_SHADER: Self = Self(1 << 6);
    /// 计算。
    pub const COMPUTE: Self = Self(1 << 7);
    /// 拷贝 / 清除。
    pub const TRANSFER: Self = Self(1 << 8);
    /// 颜色附件。
    pub const COLOR_ATTACHMENT: Self = Self(1 << 9);
    /// 管线末尾：只用于「之前的全部工作」这一端。
    pub const BOTTOM_OF_PIPE: Self = Self(1 << 10);

    /// 并集。
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// 是否包含 `other` 的全部位。
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// 是否为空。
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// 原始位。
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// 访存位。与 Vulkan 的 `VkAccessFlagBits` 一一对应。
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct AccessMask(u32);

impl AccessMask {
    /// 空集。
    pub const NONE: Self = Self(0);
    /// 间接参数读取。
    pub const INDIRECT_READ: Self = Self(1 << 0);
    /// 索引 / 顶点读取。
    pub const INDEX_VERTEX_READ: Self = Self(1 << 1);
    /// UBO 读取。
    pub const UNIFORM_READ: Self = Self(1 << 2);
    /// SSBO 读取。
    pub const STORAGE_READ: Self = Self(1 << 3);
    /// SSBO 写入。
    pub const STORAGE_WRITE: Self = Self(1 << 4);
    /// 拷贝源。
    pub const TRANSFER_READ: Self = Self(1 << 5);
    /// 拷贝目标。
    pub const TRANSFER_WRITE: Self = Self(1 << 6);
    /// 颜色附件写入。
    pub const COLOR_WRITE: Self = Self(1 << 7);
    /// 深度 / 模板读取。
    pub const DEPTH_STENCIL_READ: Self = Self(1 << 8);
    /// 深度 / 模板写入。
    pub const DEPTH_STENCIL_WRITE: Self = Self(1 << 9);

    /// 并集。
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// 是否包含 `other` 的全部位。
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// 原始位。
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// 资源在某一时刻的「阶段 + 访存」状态，屏障两端就是这个类型。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AccessState {
    /// 管线阶段。
    pub stage: StageMask,
    /// 访存类型。
    pub access: AccessMask,
}

impl AccessState {
    /// 构造。
    pub const fn new(stage: StageMask, access: AccessMask) -> Self {
        Self { stage, access }
    }

    /// 「未定义」：资源首次使用、或交换链图像刚取到时的样子。
    pub const UNDEFINED: Self = Self::new(StageMask::NONE, AccessMask::NONE);

    /// 是否需要屏障。stage 或 access 任一不同就要发，全同则跳过（省一次 barrier）。
    pub const fn differs_from(self, other: Self) -> bool {
        self.stage.bits() != other.stage.bits() || self.access.bits() != other.access.bits()
    }

    /// 是否等于未定义状态。
    pub const fn is_undefined(self) -> bool {
        self.stage.is_empty() && self.access.bits() == 0
    }
}

/// 一条屏障：`at_pass` 处、`resource` 从 `before` 迁到 `after`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Barrier {
    /// 被同步的资源。
    pub resource: ResourceId,
    /// 屏障插在这个 pass 之前。
    pub at_pass: PassId,
    /// 之前的状态。
    pub before: AccessState,
    /// 之后的状态。
    pub after: AccessState,
}

impl Barrier {
    /// 是否同时是内存屏障（访存位变了）。只变 stage 的是执行屏障，可以更便宜。
    pub const fn is_memory_barrier(&self) -> bool {
        self.before.access.bits() != self.after.access.bits()
    }
}

/// 别名槽位：一组生命周期互不重叠的临时资源，共用 `bytes` 字节。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AliasSlot {
    /// 槽位字节数（已按成员的最大对齐向上取整）。
    pub bytes: u64,
    /// 共用这块显存的资源。
    pub members: Vec<ResourceId>,
}

impl AliasSlot {
    /// 成员资源的调试名，顺序与 `members` 一致。
    pub fn member_labels(&self, graph: &FrameGraph) -> Vec<&'static str> {
        self.members
            .iter()
            .map(|id| graph.resource_label(*id).unwrap_or("<invalid>"))
            .collect()
    }
}

/// 编译结果。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompiledGraph {
    order: Vec<PassId>,
    barriers: Vec<Barrier>,
    slots: Vec<AliasSlot>,
    transient_bytes: u64,
    unaliased_bytes: u64,
}

impl CompiledGraph {
    /// 执行顺序。
    pub fn order(&self) -> &[PassId] {
        &self.order
    }

    /// 全部屏障，按执行顺序。
    pub fn barriers(&self) -> &[Barrier] {
        &self.barriers
    }

    /// 某个 pass 入口的屏障，按资源声明顺序。
    pub fn barriers_at(&self, pass: PassId) -> impl Iterator<Item = &Barrier> {
        self.barriers.iter().filter(move |b| b.at_pass == pass)
    }

    /// 别名槽位。
    pub fn slots(&self) -> &[AliasSlot] {
        &self.slots
    }

    /// 别名之后临时资源占用的字节数。
    pub fn transient_bytes(&self) -> u64 {
        self.transient_bytes
    }

    /// 别名省下的字节数。
    pub fn aliasing_saved_bytes(&self) -> u64 {
        self.unaliased_bytes.saturating_sub(self.transient_bytes)
    }

    /// 编译摘要，便于日志与断言。
    pub fn summary(&self) -> GraphSummary {
        GraphSummary {
            passes: self.order.len() as u32,
            barriers: self.barriers.len() as u32,
            alias_slots: self.slots.len() as u32,
            transient_bytes: self.transient_bytes,
            aliasing_saved_bytes: self.aliasing_saved_bytes(),
        }
    }

    /// 人类可读的转储，用于排查「为什么这里没发屏障」。
    pub fn dump(&self, graph: &FrameGraph) -> String {
        let mut out = String::new();
        out.push_str("order:\n");
        for (i, pass) in self.order.iter().enumerate() {
            out.push_str(&format!(
                "  {i}. [{}] {}\n",
                pass.index(),
                graph.pass_label(*pass).unwrap_or("<invalid>")
            ));
            for b in self.barriers_at(*pass) {
                out.push_str(&format!(
                    "      barrier {} : {} -> {}\n",
                    graph.resource_label(b.resource).unwrap_or("<invalid>"),
                    describe_state(b.before),
                    describe_state(b.after)
                ));
            }
        }
        out.push_str("aliases:\n");
        for slot in &self.slots {
            out.push_str(&format!(
                "  {} bytes <- {:?}\n",
                slot.bytes,
                slot.member_labels(graph)
            ));
        }
        out
    }
}

fn describe_state(state: AccessState) -> String {
    if state.is_undefined() {
        return "undefined".to_string();
    }
    format!(
        "stage={:#x}/access={:#x}",
        state.stage.bits(),
        state.access.bits()
    )
}

/// 编译摘要。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct GraphSummary {
    /// pass 数。
    pub passes: u32,
    /// 屏障数。
    pub barriers: u32,
    /// 别名槽位数。
    pub alias_slots: u32,
    /// 别名后临时资源字节数。
    pub transient_bytes: u64,
    /// 别名省下的字节数。
    pub aliasing_saved_bytes: u64,
}

#[derive(Clone, Copy, Debug)]
struct Use {
    resource: ResourceId,
    access: Access,
}

#[derive(Clone, Debug)]
struct PassNode {
    label: &'static str,
    uses: Vec<Use>,
    extra_deps: Vec<PassId>,
}

#[derive(Clone, Debug)]
struct ResourceNode {
    label: &'static str,
    kind: ResourceKind,
    size_bytes: u64,
    imported: bool,
    first_use: usize,
    last_use: usize,
}

/// 帧图构建器。
#[derive(Clone, Debug, Default)]
pub struct FrameGraph {
    passes: Vec<PassNode>,
    resources: Vec<ResourceNode>,
}

impl FrameGraph {
    /// 空图。
    pub fn new() -> Self {
        Self::default()
    }

    /// 清空以复用容量。每帧重编一张图时用，避免每帧重新分配。
    pub fn clear(&mut self) {
        self.passes.clear();
        self.resources.clear();
    }

    /// 导入一个外部资源：交换链图像、跨帧常驻的顶点缓冲、上一帧的 TAA 历史。
    ///
    /// 导入资源**不参与别名**——它的生命周期不归帧图管。
    pub fn import(
        &mut self,
        label: &'static str,
        kind: ResourceKind,
        size_bytes: u64,
    ) -> ResourceId {
        self.push_resource(label, kind, size_bytes, true)
    }

    /// 声明一个图内临时资源（G-Buffer、模糊中间纹理）。生命周期不重叠的会被别名到同一块显存。
    pub fn transient(
        &mut self,
        label: &'static str,
        kind: ResourceKind,
        size_bytes: u64,
    ) -> ResourceId {
        self.push_resource(label, kind, size_bytes, false)
    }

    fn push_resource(
        &mut self,
        label: &'static str,
        kind: ResourceKind,
        size_bytes: u64,
        imported: bool,
    ) -> ResourceId {
        let id = ResourceId(self.resources.len() as u32);
        self.resources.push(ResourceNode {
            label,
            kind,
            size_bytes,
            imported,
            first_use: usize::MAX,
            last_use: 0,
        });
        id
    }

    /// 声明一个 pass。闭包里声明它读什么、写什么、必须排在谁后面。
    ///
    /// 声明顺序即同层执行顺序；真正的先后由资源依赖推出，不需要手工排。
    pub fn add_pass(
        &mut self,
        label: &'static str,
        declare: impl FnOnce(&mut PassBuilder<'_>),
    ) -> PassId {
        let id = PassId(self.passes.len() as u32);
        self.passes.push(PassNode {
            label,
            uses: Vec::new(),
            extra_deps: Vec::new(),
        });
        let mut builder = PassBuilder {
            graph: self,
            pass: id,
        };
        declare(&mut builder);
        id
    }

    /// pass 数。
    pub fn pass_count(&self) -> usize {
        self.passes.len()
    }

    /// 资源数。
    pub fn resource_count(&self) -> usize {
        self.resources.len()
    }

    /// pass 的调试名。
    pub fn pass_label(&self, pass: PassId) -> Option<&'static str> {
        self.passes.get(pass.0 as usize).map(|p| p.label)
    }

    /// 资源的调试名。
    pub fn resource_label(&self, resource: ResourceId) -> Option<&'static str> {
        self.resources.get(resource.0 as usize).map(|r| r.label)
    }

    /// 资源是否导入（不参与别名）。句柄无效时返回 `None`。
    pub fn is_imported(&self, resource: ResourceId) -> Option<bool> {
        self.resources.get(resource.0 as usize).map(|r| r.imported)
    }

    /// 编译：推依赖、定序、推屏障、算别名。
    ///
    /// 编译会就地记录每个资源的生命周期区间，因此取 `&mut self`；重复编译是幂等的。
    ///
    /// 返回 `Err(InvalidArgument)` 的两种情形：句柄越界、依赖成环。两者都属于调用方的
    /// 编程错误（见 `core::error` 的分层约定），不是运行期可恢复状态。
    pub fn compile(&mut self) -> Result<CompiledGraph> {
        self.validate_refs()?;
        let order = self.topological_order()?;
        self.record_lifetimes(&order);
        let barriers = self.derive_barriers(&order);
        let (slots, transient_bytes, unaliased_bytes) = self.plan_aliases();
        Ok(CompiledGraph {
            order,
            barriers,
            slots,
            transient_bytes,
            unaliased_bytes,
        })
    }

    fn validate_refs(&self) -> Result<()> {
        let pass_count = self.passes.len() as u32;
        for pass in &self.passes {
            for dep in &pass.extra_deps {
                if dep.0 >= pass_count {
                    return Err(Error::InvalidArgument);
                }
            }
            for use_ in &pass.uses {
                if use_.resource.0 as usize >= self.resources.len() {
                    return Err(Error::InvalidArgument);
                }
            }
        }
        Ok(())
    }

    /// Kahn 拓扑排序，同层按 `PassId` 升序出队 → 结果确定。
    fn topological_order(&self) -> Result<Vec<PassId>> {
        let n = self.passes.len();
        let mut indegree = vec![0u32; n];
        let mut successors: Vec<Vec<u32>> = vec![Vec::new(); n];
        // 边去重：同一对 pass 可能因多个资源产生多条边；重复入度会让它们永远出不了队。
        let mut edges = vec![0u8; n * n];
        let mut push_edge =
            |from: u32, to: u32, successors: &mut Vec<Vec<u32>>, indegree: &mut Vec<u32>| {
                if from == to {
                    return;
                }
                let key = from as usize * n + to as usize;
                if edges[key] == 1 {
                    return;
                }
                edges[key] = 1;
                successors[from as usize].push(to);
                indegree[to as usize] += 1;
            };

        // 资源级 hazard：写 → 后续所有读写；读 → 后续写。
        let mut last_write: Vec<Option<u32>> = vec![None; self.resources.len()];
        let mut readers: Vec<Vec<u32>> = vec![Vec::new(); self.resources.len()];
        for (i, pass) in self.passes.iter().enumerate() {
            let cur = i as u32;
            for use_ in &pass.uses {
                let res = use_.resource.0 as usize;
                if use_.access.is_write() {
                    if let Some(w) = last_write[res] {
                        push_edge(w, cur, &mut successors, &mut indegree);
                    }
                    for r in readers[res].drain(..) {
                        push_edge(r, cur, &mut successors, &mut indegree);
                    }
                    last_write[res] = Some(cur);
                } else {
                    if let Some(w) = last_write[res] {
                        push_edge(w, cur, &mut successors, &mut indegree);
                    }
                    readers[res].push(cur);
                }
            }
            for dep in &pass.extra_deps {
                push_edge(dep.0, cur, &mut successors, &mut indegree);
            }
        }

        let mut order = Vec::with_capacity(n);
        let mut ready: std::collections::BinaryHeap<std::cmp::Reverse<u32>> = indegree
            .iter()
            .enumerate()
            .filter(|(_, d)| **d == 0)
            .map(|(i, _)| std::cmp::Reverse(i as u32))
            .collect();
        while let Some(std::cmp::Reverse(next)) = ready.pop() {
            order.push(PassId(next));
            for s in &successors[next as usize] {
                indegree[*s as usize] -= 1;
                if indegree[*s as usize] == 0 {
                    ready.push(std::cmp::Reverse(*s));
                }
            }
        }

        if order.len() != n {
            return Err(Error::InvalidArgument);
        }
        Ok(order)
    }

    fn record_lifetimes(&mut self, order: &[PassId]) {
        for res in &mut self.resources {
            res.first_use = usize::MAX;
            res.last_use = 0;
        }
        for (i, pass) in order.iter().enumerate() {
            for use_ in &self.passes[pass.0 as usize].uses {
                let res = &mut self.resources[use_.resource.0 as usize];
                res.first_use = res.first_use.min(i);
                res.last_use = res.last_use.max(i);
            }
        }
    }

    fn derive_barriers(&self, order: &[PassId]) -> Vec<Barrier> {
        let mut state = vec![AccessState::UNDEFINED; self.resources.len()];
        let mut barriers = Vec::new();
        for pass in order {
            for use_ in &self.passes[pass.0 as usize].uses {
                let res = use_.resource.0 as usize;
                let next = use_.access.state();
                let before = state[res];
                if before.differs_from(next) {
                    barriers.push(Barrier {
                        resource: use_.resource,
                        at_pass: *pass,
                        before,
                        after: next,
                    });
                    state[res] = next;
                }
            }
        }
        barriers
    }

    /// 临时资源按生命周期贪心装箱。返回 `(槽位, 别名后总字节, 无别名总字节)`。
    fn plan_aliases(&self) -> (Vec<AliasSlot>, u64, u64) {
        struct Slot {
            bytes: u64,
            intervals: Vec<(usize, usize)>,
            members: Vec<ResourceId>,
        }

        let mut candidates: Vec<(usize, u64, u64, usize, usize)> = self
            .resources
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.imported && r.first_use != usize::MAX)
            .map(|(i, r)| {
                (
                    i,
                    align_up_u64(r.size_bytes, r.kind.align()),
                    r.kind.align(),
                    r.first_use,
                    r.last_use,
                )
            })
            .collect();
        let unaliased: u64 = candidates.iter().map(|c| c.1).sum();

        // 大的先放，槽位数更少。
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

        let mut slots: Vec<Slot> = Vec::new();
        for (idx, bytes, _align, first, last) in candidates {
            let mut placed = false;
            for slot in &mut slots {
                // 闭区间重叠判断：首尾相接也算重叠。
                let overlaps = slot
                    .intervals
                    .iter()
                    .any(|(f, l)| !(last < *f || first > *l));
                if overlaps {
                    continue;
                }
                if bytes > slot.bytes {
                    slot.bytes = bytes;
                }
                slot.intervals.push((first, last));
                slot.members.push(ResourceId(idx as u32));
                placed = true;
                break;
            }
            if !placed {
                slots.push(Slot {
                    bytes,
                    intervals: vec![(first, last)],
                    members: vec![ResourceId(idx as u32)],
                });
            }
        }

        let total: u64 = slots.iter().map(|s| s.bytes).sum();
        let slots = slots
            .into_iter()
            .map(|s| AliasSlot {
                bytes: s.bytes,
                members: s.members,
            })
            .collect();
        (slots, total, unaliased)
    }
}

/// pass 声明器。只在 `add_pass` 的闭包里可见。
pub struct PassBuilder<'a> {
    graph: &'a mut FrameGraph,
    pass: PassId,
}

impl PassBuilder<'_> {
    /// 声明读。
    pub fn read(&mut self, resource: ResourceId, access: Access) {
        self.push(resource, access);
    }

    /// 声明写。
    pub fn write(&mut self, resource: ResourceId, access: Access) {
        self.push(resource, access);
    }

    /// 声明既读又写（深度附件、累积缓冲）。**不要**拆成一次 `read` 一次 `write`。
    pub fn read_write(&mut self, resource: ResourceId, access: Access) {
        self.push(resource, access);
    }

    /// 附加一条与资源无关的顺序依赖（例如「必须排在呈现之后」）。
    pub fn after(&mut self, dependency: PassId) {
        self.graph.passes[self.pass.0 as usize]
            .extra_deps
            .push(dependency);
    }

    fn push(&mut self, resource: ResourceId, access: Access) {
        self.graph.passes[self.pass.0 as usize]
            .uses
            .push(Use { resource, access });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kb(n: u64) -> u64 {
        n * 1024
    }

    #[test]
    fn linear_chain_keeps_declaration_order() {
        let mut g = FrameGraph::new();
        let color = g.import("swapchain", ResourceKind::Texture, kb(8));
        let shadow = g.transient("shadow", ResourceKind::Texture, kb(64));
        let p0 = g.add_pass("shadow", |p| {
            p.write(shadow, Access::DepthReadWrite);
        });
        let p1 = g.add_pass("main", |p| {
            p.read(shadow, Access::StorageRead);
            p.write(color, Access::ColorWrite);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.order(), &[p0, p1]);
    }

    #[test]
    fn read_declared_before_write_reads_first() {
        let mut g = FrameGraph::new();
        let rt = g.transient("rt", ResourceKind::Texture, kb(16));
        // 先声明读、后声明写：推出的是「读在前」（读上一帧内容），而不是反过来。
        let consumer = g.add_pass("composite", |p| {
            p.read(rt, Access::StorageRead);
        });
        let producer = g.add_pass("blur", |p| {
            p.write(rt, Access::StorageWrite);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.order(), &[consumer, producer]);
    }

    #[test]
    fn explicit_after_reorders_passes() {
        let mut g = FrameGraph::new();
        let rt = g.transient("rt", ResourceKind::Texture, kb(16));
        let consumer = g.add_pass("composite", |p| {
            p.read(rt, Access::StorageRead);
        });
        let producer = g.add_pass("blur", |p| {
            p.write(rt, Access::StorageWrite);
            p.after(consumer);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.order(), &[consumer, producer]);
    }

    #[test]
    fn cycle_is_rejected() {
        let mut g = FrameGraph::new();
        let a = g.transient("a", ResourceKind::Buffer, kb(1));
        let b = g.transient("b", ResourceKind::Buffer, kb(1));
        let p0 = g.add_pass("p0", |p| {
            p.read(b, Access::UniformRead);
            p.write(a, Access::StorageWrite);
        });
        let p1 = g.add_pass("p1", |p| {
            p.read(a, Access::UniformRead);
            p.write(b, Access::StorageWrite);
        });
        // 再加一条反向显式依赖，构成 0→1 与 1→0。
        g.passes[p0.0 as usize].extra_deps.push(p1);
        assert_eq!(g.compile(), Err(Error::InvalidArgument));
    }

    #[test]
    fn first_use_emits_barrier_from_undefined() {
        let mut g = FrameGraph::new();
        let tex = g.import("tex", ResourceKind::Texture, kb(4));
        let p0 = g.add_pass("sample", |p| {
            p.read(tex, Access::UniformRead);
        });
        let compiled = g.compile().unwrap();
        let first = compiled.barriers_at(p0).next().unwrap();
        assert_eq!(first.before, AccessState::UNDEFINED);
        assert!(first.is_memory_barrier());
    }

    #[test]
    fn read_to_read_with_new_stage_needs_barrier() {
        let mut g = FrameGraph::new();
        let tex = g.import("tex", ResourceKind::Texture, kb(4));
        let p0 = g.add_pass("sample", |p| {
            p.read(tex, Access::UniformRead);
        });
        let p1 = g.add_pass("copy", |p| {
            p.read(tex, Access::TransferRead);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.barriers_at(p0).count(), 1);
        assert_eq!(compiled.barriers_at(p1).count(), 1);
    }

    #[test]
    fn repeated_same_access_needs_no_barrier() {
        let mut g = FrameGraph::new();
        let ubo = g.import("camera_ubo", ResourceKind::Buffer, 256);
        let p0 = g.add_pass("a", |p| {
            p.read(ubo, Access::UniformRead);
        });
        let p1 = g.add_pass("b", |p| {
            p.read(ubo, Access::UniformRead);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.barriers_at(p0).count(), 1);
        assert_eq!(compiled.barriers_at(p1).count(), 0);
    }

    #[test]
    fn write_after_read_emits_barrier() {
        let mut g = FrameGraph::new();
        let staging = g.transient("staging", ResourceKind::Buffer, kb(2));
        g.add_pass("readback", |p| {
            p.read(staging, Access::TransferRead);
        });
        let p1 = g.add_pass("upload", |p| {
            p.write(staging, Access::TransferWrite);
        });
        let compiled = g.compile().unwrap();
        let barrier = compiled.barriers_at(p1).next().unwrap();
        assert!(barrier.is_memory_barrier());
        assert_eq!(barrier.before.access, AccessMask::TRANSFER_READ);
        assert_eq!(barrier.after.access, AccessMask::TRANSFER_WRITE);
    }

    #[test]
    fn aliasing_reuses_memory_for_disjoint_lifetimes() {
        let mut g = FrameGraph::new();
        let a = g.transient("blur_a", ResourceKind::Texture, kb(64));
        let b = g.transient("blur_b", ResourceKind::Texture, kb(64));
        let out = g.import("out", ResourceKind::Texture, kb(8));
        // a 用在 pass0/1，b 用在 pass2/3 → 生命周期不重叠，可以共用一块。
        g.add_pass("down", |p| {
            p.write(a, Access::ColorWrite);
        });
        g.add_pass("mix", |p| {
            p.read(a, Access::UniformRead);
        });
        g.add_pass("up", |p| {
            p.write(b, Access::ColorWrite);
        });
        g.add_pass("present", |p| {
            p.read(b, Access::UniformRead);
            p.write(out, Access::ColorWrite);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.slots().len(), 1, "{:?}", compiled.slots());
        assert_eq!(compiled.slots()[0].members.len(), 2);
        assert_eq!(compiled.transient_bytes(), kb(64));
        assert_eq!(compiled.aliasing_saved_bytes(), kb(64));
    }

    #[test]
    fn overlapping_lifetimes_are_not_aliased() {
        let mut g = FrameGraph::new();
        let a = g.transient("a", ResourceKind::Texture, kb(32));
        let b = g.transient("b", ResourceKind::Texture, kb(32));
        // 同一个 pass 同时用两张 → 首尾相接也算重叠。
        g.add_pass("both", |p| {
            p.read(a, Access::UniformRead);
            p.read(b, Access::UniformRead);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.slots().len(), 2);
        assert_eq!(compiled.aliasing_saved_bytes(), 0);
    }

    #[test]
    fn imported_resources_are_never_aliased() {
        let mut g = FrameGraph::new();
        let a = g.import("swap_a", ResourceKind::Texture, kb(8));
        let b = g.import("swap_b", ResourceKind::Texture, kb(8));
        g.add_pass("p0", |p| {
            p.write(a, Access::ColorWrite);
        });
        g.add_pass("p1", |p| {
            p.write(b, Access::ColorWrite);
        });
        let compiled = g.compile().unwrap();
        assert!(compiled.slots().is_empty());
        assert_eq!(compiled.transient_bytes(), 0);
    }

    #[test]
    fn slot_bytes_respect_alignment() {
        let mut g = FrameGraph::new();
        let small = g.transient("odd", ResourceKind::Buffer, 100);
        let big = g.transient("b", ResourceKind::Texture, kb(11));
        // 同一个 pass 同时用两件 → 生命周期重叠，必须各占一个槽位。
        g.add_pass("both", |p| {
            p.write(small, Access::StorageWrite);
            p.write(big, Access::ColorWrite);
        });
        let compiled = g.compile().unwrap();
        // 100 → 256；11 KB → 12 KB（4096 向上取整）。
        assert_eq!(compiled.slots().len(), 2);
        assert_eq!(compiled.transient_bytes(), 256 + 12 * 1024);
    }

    #[test]
    fn small_buffer_can_share_slot_with_texture() {
        let mut g = FrameGraph::new();
        let small = g.transient("odd", ResourceKind::Buffer, 100);
        let big = g.transient("b", ResourceKind::Texture, kb(11));
        // 生命周期不重叠：小缓冲直接塞进大纹理的槽位，不额外占一块。
        g.add_pass("p0", |p| {
            p.write(small, Access::StorageWrite);
        });
        g.add_pass("p1", |p| {
            p.write(big, Access::ColorWrite);
        });
        let compiled = g.compile().unwrap();
        assert_eq!(compiled.slots().len(), 1);
        assert_eq!(compiled.transient_bytes(), 12 * 1024);
    }

    #[test]
    fn determinism_same_graph_same_output() {
        let build = || {
            let mut g = FrameGraph::new();
            let r0 = g.transient("r0", ResourceKind::Texture, kb(4));
            let r1 = g.transient("r1", ResourceKind::Texture, kb(4));
            g.add_pass("a", |p| {
                p.write(r1, Access::ColorWrite);
            });
            g.add_pass("b", |p| {
                p.write(r0, Access::ColorWrite);
            });
            g.add_pass("c", |p| {
                p.read(r0, Access::UniformRead);
                p.read(r1, Access::UniformRead);
            });
            g.compile().unwrap()
        };
        assert_eq!(build(), build());
    }

    #[test]
    fn invalid_handle_is_rejected() {
        let mut g = FrameGraph::new();
        let bogus = ResourceId(42);
        g.add_pass("bad", |p| {
            p.write(bogus, Access::ColorWrite);
        });
        assert_eq!(g.compile(), Err(Error::InvalidArgument));
    }

    #[test]
    fn dump_contains_pass_and_barrier_lines() {
        let mut g = FrameGraph::new();
        let rt = g.transient("rt", ResourceKind::Texture, kb(4));
        g.add_pass("draw", |p| {
            p.write(rt, Access::ColorWrite);
        });
        let compiled = g.compile().unwrap();
        let text = compiled.dump(&g);
        assert!(text.contains("draw"), "{text}");
        assert!(text.contains("undefined"), "{text}");
    }
}
