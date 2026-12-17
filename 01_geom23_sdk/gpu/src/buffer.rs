// USD 符合性待核：未过契约 §21 三闸
//! 是什么：顶点、索引、常量与存储缓冲。
//! 参数和返回：BufferUsage 枚举；BufferDesc{size, usage, memory, label}；Buffer 的映射与写入。
//! 一般用法：静态数据建一次，每帧变化的走映射写。
//! 用在案例：3D 案例 的网格与相机常量

// 落地状态（M2）：描述类型与校验之上，`Buffer::create` / `write` / `read` / `destroy`
// 已接真实 `vkCreateBuffer` → `vkAllocateMemory` → `vkBindBufferMemory` → `vkMapMemory`。
// 选类型走 `vkGetPhysicalDeviceMemoryProperties`（`Device` 建设备时查一次），
// 非 `HOST_COHERENT` 的内存在 `write` 后 flush、`read` 前 invalidate。
//
// 仍未做：一块 `VkDeviceMemory` 切给多个缓冲（子分配，`allocator` 的块账本还没挂上来），
// 现在是**一个缓冲一次分配**——冒烟够用，批量资源会撞 `maxMemoryAllocationCount`（常见 4096）。

use core::fmt;
use core::ptr;

use geom23_core::mem::pod::{byte_len, Pod};

use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VkBuffer, VkBufferCreateInfo, VkDeviceMemory, VkDevice, VkMappedMemoryRange,
    VkMemoryAllocateInfo, VkMemoryRequirements, VkPhysicalDeviceMemoryProperties,
    VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, VK_MEMORY_PROPERTY_HOST_CACHED_BIT,
    VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
    VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, VK_SUCCESS, VK_WHOLE_SIZE,
};
use crate::GpuError;

/// 缓冲用途。**可组合**（一个缓冲常常既是 `TRANSFER_DST` 又是 `VERTEX`），
/// 所以用位集而不是计划里的单一枚举。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferUsage(u32);

impl BufferUsage {
    pub const VERTEX: Self = Self(1 << 0);
    pub const INDEX: Self = Self(1 << 1);
    pub const UNIFORM: Self = Self(1 << 2);
    pub const STORAGE: Self = Self(1 << 3);
    pub const INDIRECT: Self = Self(1 << 4);
    pub const TRANSFER_SRC: Self = Self(1 << 5);
    pub const TRANSFER_DST: Self = Self(1 << 6);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// 内存驻留方式。决定选哪种显存类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryUsage {
    /// 只在 GPU 上用（`DEVICE_LOCAL`）：顶点、索引、纹理。
    GpuOnly,
    /// CPU 每帧写、GPU 每帧读（`HOST_VISIBLE | HOST_COHERENT`）：UBO、动态顶点。
    CpuToGpu,
    /// GPU 写、CPU 偶尔读回（回读用）：截图、查询结果。
    GpuToCpu,
}

impl MemoryUsage {
    /// 是否可以从 CPU 写入。
    pub const fn cpu_writable(self) -> bool {
        matches!(self, Self::CpuToGpu | Self::GpuToCpu)
    }

    /// 是否需要每帧刷新/无效化（非一致性内存）。
    pub const fn needs_flush(self) -> bool {
        matches!(self, Self::CpuToGpu | Self::GpuToCpu)
    }
}

/// 创建缓冲的描述。
#[derive(Clone, Copy, Debug)]
pub struct BufferDesc {
    pub size: u64,
    pub usage: BufferUsage,
    pub memory: MemoryUsage,
    pub label: Option<&'static str>,
}

impl BufferDesc {
    pub fn new(size: u64, usage: BufferUsage, memory: MemoryUsage) -> Self {
        Self {
            size,
            usage,
            memory,
            label: None,
        }
    }

    pub fn with_label(mut self, label: &'static str) -> Self {
        self.label = Some(label);
        self
    }

    /// 校验参数自洽。
    pub fn validate(&self) -> Result<(), BufferError> {
        if self.size == 0 {
            return Err(BufferError::Empty);
        }
        if self.usage.is_empty() {
            return Err(BufferError::NoUsage);
        }
        Ok(())
    }

    /// 作为顶点缓冲时需要 4 字节对齐（`f32` 分量的边界）。
    pub fn is_valid_size_for(&self, usage: BufferUsage) -> bool {
        if usage.contains(BufferUsage::INDEX) {
            self.size.is_multiple_of(2)
        } else {
            true
        }
    }
}

/// 缓冲参数错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferError {
    Empty,
    NoUsage,
}

impl BufferError {
    /// 一句静态文案（`GpuError::Unsupported` 只收 `&'static str`，所以不在这里格式化）。
    pub const fn text(self) -> &'static str {
        match self {
            Self::Empty => "缓冲大小不能为 0",
            Self::NoUsage => "必须至少指定一种用途",
        }
    }
}

impl fmt::Display for BufferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

impl std::error::Error for BufferError {}

/// 一次写入的偏移与长度（`write` 的真实参数，见模块文档）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteRange {
    pub offset: u64,
    pub len: u64,
}

impl WriteRange {
    /// 校验写入是否落在缓冲内。**越界写入必须在这里被挡住**，
    /// 而不是交给驱动（驱动可能直接崩或者静默丢弃）。
    pub fn fits(&self, buffer_size: u64) -> bool {
        self.len > 0
            && self
                .offset
                .checked_add(self.len)
                .map(|end| end <= buffer_size)
                .unwrap_or(false)
    }

    /// 写入是否满足动态 UBO 偏移对齐。
    pub fn aligned(&self, alignment: u64) -> bool {
        alignment == 0 || self.offset.is_multiple_of(alignment)
    }
}

/// 用途位 → Vulkan 位集（`BufferUsage` 的私有翻译，模块外不暴露）。
///
/// 一一对应，不做「顺便加 TRANSFER_DST」这种贴心：用途位决定驱动怎么排布内存与是否允许
/// 后续绑定；替调用方多要一位，换来的是「这个缓冲为什么不能绑成 uniform」查不出来。
fn usage_bits(usage: BufferUsage) -> u32 {
    use crate::ffi::vulkan::{
        VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT, VK_BUFFER_USAGE_INDEX_BUFFER_BIT,
        VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, VK_BUFFER_USAGE_TRANSFER_DST_BIT,
        VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT,
        VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,
    };

    let mut bits = 0;
    if usage.contains(BufferUsage::VERTEX) {
        bits |= VK_BUFFER_USAGE_VERTEX_BUFFER_BIT;
    }
    if usage.contains(BufferUsage::INDEX) {
        bits |= VK_BUFFER_USAGE_INDEX_BUFFER_BIT;
    }
    if usage.contains(BufferUsage::UNIFORM) {
        bits |= VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT;
    }
    if usage.contains(BufferUsage::STORAGE) {
        bits |= VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;
    }
    if usage.contains(BufferUsage::INDIRECT) {
        bits |= VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT;
    }
    if usage.contains(BufferUsage::TRANSFER_SRC) {
        bits |= VK_BUFFER_USAGE_TRANSFER_SRC_BIT;
    }
    if usage.contains(BufferUsage::TRANSFER_DST) {
        bits |= VK_BUFFER_USAGE_TRANSFER_DST_BIT;
    }
    bits
}

/// 驻留方式 → 必须满足的内存属性位。
///
/// `GpuToCpu` 要 `HOST_CACHED` **只作为优选**（见 [`find_memory_type`]）：不可缓存但可读
/// 的回读内存在集显上很常见，硬要求它会让「读回」在核显上直接不可用。
fn required_flags(memory: MemoryUsage) -> u32 {
    match memory {
        MemoryUsage::GpuOnly => VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
        MemoryUsage::CpuToGpu => VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
        MemoryUsage::GpuToCpu => VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT,
    }
}

/// 从内存类型表里挑一个类型号：**驱动允许的位（`bits`）与需要的属性位求交**。
///
/// 第一轮先找「带 `HOST_CACHED`」的（回读更快），找不到再退到只要必需位的。
/// 一个都没有就返回 `None`——调用方必须报错，不许去试第 0 个类型。
fn find_memory_type(
    bits: u32,
    required: u32,
    props: &VkPhysicalDeviceMemoryProperties,
) -> Option<u32> {
    let usable = |index: usize, ty: &crate::ffi::vulkan::VkMemoryType| {
        bits & (1 << index) != 0 && ty.property_flags & required == required
    };

    // 优选：回读缓冲尽量落在可缓存内存上。
    let prefer_cached = required & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT != 0;
    if prefer_cached {
        for (index, ty) in props.types().iter().enumerate() {
            if usable(index, ty) && ty.property_flags & VK_MEMORY_PROPERTY_HOST_CACHED_BIT != 0 {
                return Some(index as u32);
            }
        }
    }

    for (index, ty) in props.types().iter().enumerate() {
        if usable(index, ty) {
            return Some(index as u32);
        }
    }
    None
}

/// 一块显存上的缓冲（顶点 / 索引 / UBO / SSBO / 间接参数 / 回读）。
///
/// 是什么：`VkBuffer` + 它独占的 `VkDeviceMemory` + 可选持久映射，三件一起才是一个可用缓冲。
/// 参数：由 [`Buffer::create`] 建；不要直接构造。
/// 返回：无（对象）。
/// 用在哪：`command` 的绑定与拷贝、`descriptor` 的 buffer info、案例里的上传/回读。
///
/// 生命周期：**没有 `Drop`**，显式 [`Buffer::destroy`]，与 `Device` 同口径——
/// 销毁顺序必须在调用方手里，否则「设备先没了，缓冲还活着」是未定义行为。
pub struct Buffer {
    handle: VkBuffer,
    memory: VkDeviceMemory,
    device: VkDevice,
    fns: DeviceFns,
    /// 逻辑大小（调用方要的字节数）；真实分配大小可能更大（对齐后），单独存。
    size: u64,
    allocation_size: u64,
    /// 持久映射的基址；`GpuOnly` 恒 null。
    mapped: *mut u8,
    /// 非 `HOST_COHERENT` 时要手动 flush / invalidate。
    needs_flush: bool,
    usage: BufferUsage,
    memory_usage: MemoryUsage,
    label: Option<&'static str>,
}

impl Buffer {
    /// 是什么：建一块缓冲，并把它绑到一块**独占**的显存上（CPU 可写的同时持久映射）。
    /// 参数：`device` 逻辑设备；`desc` 大小 / 用途 / 驻留方式（`label` 只用于读数）。
    /// 返回：`Ok(Buffer)`；`GpuError::Unsupported(..)` = 描述非法或找不到内存类型；
    ///   `GpuError::Vk(code)` = 创建 / 分配 / 绑定 / 映射失败码。
    /// 用在哪：所有要上传或回读数据的地方；`gpu_probe --stage buffer` 的冒烟。
    ///
    /// 任何一步失败都**先回收前面建出来的部分**再返回：半成品 `VkBuffer` 泄漏在
    /// 长跑进程里会攒成「显存越用越多，但面板说没在用」。
    pub fn create(device: &Device, desc: BufferDesc) -> Result<Buffer, GpuError> {
        desc.validate().map_err(|err| GpuError::Unsupported(err.text()))?;

        let fns = device.fns();
        let raw = device.raw();

        let create_info = VkBufferCreateInfo {
            s_type: VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
            p_next: ptr::null(),
            flags: 0,
            size: desc.size,
            usage: usage_bits(desc.usage),
            // EXCLUSIVE：本仓还没有跨队列共享的资源，CONCURRENT 只会让驱动白加内部同步。
            sharing_mode: 0,
            queue_family_index_count: 0,
            p_queue_family_indices: ptr::null(),
        };
        let mut handle = VkBuffer::NULL;
        // SAFETY: `raw` 是本设备句柄；`create_info` 是本栈上的完整结构体（56 字节有断言）；
        // 分配器传 null（默认）；`handle` 是合法出参。
        let code = unsafe { (fns.create_buffer)(raw, &create_info, ptr::null(), &mut handle) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        if handle.is_null() {
            return Err(GpuError::Unsupported("vkCreateBuffer 报成功但句柄为空"));
        }

        let mut requirements = VkMemoryRequirements::default();
        // SAFETY: `handle` 刚建出来且非空；`requirements` 是 24 字节的合法出参。
        unsafe { (fns.get_buffer_memory_requirements)(raw, handle, &mut requirements) };

        let props = device.memory_properties();
        let type_index = match find_memory_type(
            requirements.memory_type_bits,
            required_flags(desc.memory),
            props,
        ) {
            Some(index) => index,
            None => {
                // SAFETY: 同上，`handle` 有效且尚未绑定任何内存。
                unsafe { (fns.destroy_buffer)(raw, handle, ptr::null()) };
                return Err(GpuError::Unsupported(
                    "没有满足要求的内存类型（GpuOnly 要 DEVICE_LOCAL，回读要 HOST_VISIBLE）",
                ));
            }
        };

        let alloc_info = VkMemoryAllocateInfo {
            s_type: VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            p_next: ptr::null(),
            allocation_size: requirements.size,
            memory_type_index: type_index,
        };
        let mut memory = VkDeviceMemory::NULL;
        // SAFETY: `alloc_info` 是本栈上的完整结构体（32 字节有断言）；`memory` 是合法出参。
        let code = unsafe { (fns.allocate_memory)(raw, &alloc_info, ptr::null(), &mut memory) };
        if code != VK_SUCCESS {
            // SAFETY: `handle` 有效且未绑定内存，销毁它是唯一正确的收尾。
            unsafe { (fns.destroy_buffer)(raw, handle, ptr::null()) };
            return Err(GpuError::Vk(code));
        }
        if memory.is_null() {
            // SAFETY: 同上。
            unsafe { (fns.destroy_buffer)(raw, handle, ptr::null()) };
            return Err(GpuError::Unsupported("vkAllocateMemory 报成功但句柄为空"));
        }

        // SAFETY: `memory` 非空且大小 ≥ `requirements.size`；偏移 0 是驱动要求的对齐起点。
        let code = unsafe { (fns.bind_buffer_memory)(raw, handle, memory, 0) };
        if code != VK_SUCCESS {
            // SAFETY: 绑定失败时缓冲与内存都还是独立的，两个都要回收。
            unsafe {
                (fns.free_memory)(raw, memory, ptr::null());
                (fns.destroy_buffer)(raw, handle, ptr::null());
            }
            return Err(GpuError::Vk(code));
        }

        // 持久映射：能 CPU 写的用法一次映射到销毁，避免每帧 map/unmap（那会走内核态）。
        let mut mapped: *mut u8 = ptr::null_mut();
        let mut needs_flush = false;
        if desc.memory.cpu_writable() {
            let mut raw_ptr: *mut core::ffi::c_void = ptr::null_mut();
            // SAFETY: `memory` 已绑定；`VK_WHOLE_SIZE` 表示整段；`raw_ptr` 是合法出参。
            let code = unsafe {
                (fns.map_memory)(raw, memory, 0, VK_WHOLE_SIZE, 0, &mut raw_ptr)
            };
            if code != VK_SUCCESS || raw_ptr.is_null() {
                // SAFETY: 映射失败，内存与缓冲仍在，回收后返回。
                unsafe {
                    (fns.free_memory)(raw, memory, ptr::null());
                    (fns.destroy_buffer)(raw, handle, ptr::null());
                }
                return Err(GpuError::Vk(code));
            }
            mapped = raw_ptr.cast::<u8>();
            let coherent = props
                .types()
                .get(type_index as usize)
                .map(|ty| ty.property_flags & VK_MEMORY_PROPERTY_HOST_COHERENT_BIT != 0)
                .unwrap_or(false);
            needs_flush = !coherent;
        }

        Ok(Self {
            handle,
            memory,
            device: raw,
            fns: *fns,
            size: desc.size,
            allocation_size: requirements.size,
            mapped,
            needs_flush,
            usage: desc.usage,
            memory_usage: desc.memory,
            label: desc.label,
        })
    }

    /// 是什么：逻辑大小（调用方要的字节数）。
    /// 参数：无。
    /// 返回：`u64`。
    /// 用在哪：`write` / `read` 的越界判据；描述符的 `range`。
    pub fn size(&self) -> u64 {
        self.size
    }

    /// 真实分配大小（对齐后，通常 ≥ `size()`）。面板「显存占用」按它算。
    pub fn allocation_size(&self) -> u64 {
        self.allocation_size
    }

    /// 用途位集（绑定时按它判「能不能当 vertex 用」）。
    pub fn usage(&self) -> BufferUsage {
        self.usage
    }

    /// 驻留方式（决定 CPU 能不能读写）。
    pub fn memory_usage(&self) -> MemoryUsage {
        self.memory_usage
    }

    /// 标签（读数用；`None` = 未命名）。
    pub fn label(&self) -> Option<&'static str> {
        self.label
    }

    /// 底层句柄（`vkCmdCopyBuffer` / 描述符 buffer info 要它）。
    pub fn handle(&self) -> VkBuffer {
        self.handle
    }

    /// 是否已持久映射（`GpuOnly` 恒 `false`）。
    pub fn is_mapped(&self) -> bool {
        !self.mapped.is_null()
    }

    /// 是什么：把 CPU 上的 `data` 写进缓冲（仅 `CpuToGpu` / `GpuToCpu` 可用）。
    /// 参数：`offset` 字节偏移；`data` 任意 `Pod` 切片（`f32` / `Vec3` / `[f32; 4]` 都行）。
    /// 返回：`Ok(())`；`Unsupported` = 这块缓冲不可 CPU 写 / 越界；`Vk(code)` = flush 失败。
    /// 用在哪：UBO 填充、SSBO 初值、`gpu_probe --stage buffer` 的写入校验。
    ///
    /// 一次 `copy_nonoverlapping` 完成，不做逐元素循环：`T` 是 `Pod`，按字节复制语义明确。
    pub fn write<T: Pod>(&mut self, offset: u64, data: &[T]) -> Result<(), GpuError> {
        if self.mapped.is_null() {
            return Err(GpuError::Unsupported(
                "这块缓冲不是 CPU 可写的（GpuOnly 没有映射）",
            ));
        }
        let len = byte_len::<T>(data.len()) as u64;
        let range = WriteRange { offset, len };
        if !range.fits(self.size) {
            return Err(GpuError::Unsupported("写入越界（offset + len > size）"));
        }
        if len == 0 {
            return Ok(());
        }
        // SAFETY: `fits` 已保证 `[offset, offset+len)` 落在映射区间内；源切片 `data` 长
        // `len` 字节且不与映射区重叠（映射区在显存，`data` 在栈/堆上）。
        unsafe {
            ptr::copy_nonoverlapping(data.as_ptr().cast::<u8>(), self.mapped.add(offset as usize), len as usize);
        }
        if self.needs_flush {
            self.flush(offset, len)?;
        }
        Ok(())
    }

    /// 是什么：把缓冲里的内容读回 CPU 的 `out`（仅 `GpuToCpu` / `CpuToGpu` 可用）。
    /// 参数：`offset` 字节偏移；`out` 任意 `Pod` 切片，**长度决定读多少**。
    /// 返回：`Ok(())`；`Unsupported` = 不可读 / 越界；`Vk(code)` = invalidate 失败。
    /// 用在哪：compute 结果回读、截图读数、CPU/GPU 逐元素比对。
    ///
    /// 读之前必须 invalidate（非一致内存）：否则读到的是 CPU 缓存里的旧值，
    /// 现象是「GPU 明明写了，读回来还是 0」——这类 bug 在独显上才复现。
    pub fn read<T: Pod>(&self, offset: u64, out: &mut [T]) -> Result<(), GpuError> {
        if self.mapped.is_null() {
            return Err(GpuError::Unsupported(
                "这块缓冲不是 CPU 可读的（GpuOnly 没有映射）",
            ));
        }
        let len = byte_len::<T>(out.len()) as u64;
        let range = WriteRange { offset, len };
        if !range.fits(self.size) {
            return Err(GpuError::Unsupported("读取越界（offset + len > size）"));
        }
        if len == 0 {
            return Ok(());
        }
        if self.needs_flush {
            self.invalidate(offset, len)?;
        }
        // SAFETY: 同 `write`，区间已校验；目标切片独占且长度匹配。
        unsafe {
            ptr::copy_nonoverlapping(self.mapped.add(offset as usize), out.as_mut_ptr().cast::<u8>(), len as usize);
        }
        Ok(())
    }

    /// flush 一段映射区间（`vkFlushMappedMemoryRanges`，`[offset, offset+len)`）。
    fn flush(&self, offset: u64, len: u64) -> Result<(), GpuError> {
        let range = VkMappedMemoryRange {
            s_type: VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
            p_next: ptr::null(),
            memory: self.memory,
            offset,
            size: len,
        };
        // SAFETY: `memory` 已映射；`range` 是本栈上的完整结构体（40 字节有断言）。
        let code = unsafe { (self.fns.flush_mapped_memory_ranges)(self.device, 1, &range) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }

    /// invalidate 一段映射区间（读之前调）。
    fn invalidate(&self, offset: u64, len: u64) -> Result<(), GpuError> {
        let range = VkMappedMemoryRange {
            s_type: VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE,
            p_next: ptr::null(),
            memory: self.memory,
            offset,
            size: len,
        };
        // SAFETY: 同 `flush`。
        let code = unsafe { (self.fns.invalidate_mapped_memory_ranges)(self.device, 1, &range) };
        if code != VK_SUCCESS {
            return Err(GpuError::Vk(code));
        }
        Ok(())
    }

    /// 是什么：销毁缓冲：先解映射，再销毁句柄，最后释放显存。
    /// 参数：`self`（按值，用完即失效）。
    /// 返回：无。
    /// 用在哪：案例收尾、`gpu_probe` 的 teardown。
    ///
    /// 顺序不能换：映射着就释放内存是规范禁止的；先 free 内存再 destroy 缓冲区，
    /// 校验层会直接报 `VUID-vkDestroyBuffer-buffer-00922`。
    pub fn destroy(self) {
        if !self.mapped.is_null() {
            // SAFETY: `mapped` 非空说明这块内存是映射状态、且属于本设备。
            unsafe { (self.fns.unmap_memory)(self.device, self.memory) };
        }
        // SAFETY: 句柄由本设备创建、非空、且未被销毁过（`self` 按值，只能走一次）。
        unsafe {
            (self.fns.destroy_buffer)(self.device, self.handle, ptr::null());
            (self.fns.free_memory)(self.device, self.memory, ptr::null());
        }
    }
}

// ===================== 跨缓冲子分配：BufferArena =====================
//
// 「一块大缓冲切成多段，各段当一个独立缓冲用」——这就是 Vulkan 里最省分配次数的做法。
// 边界要说清：这里切的是**一个 `VkBuffer`**（一次 `vkAllocateMemory`），
// 不是「一块 `VkDeviceMemory` 切给多个 `VkBuffer`」。后者要拼 `VkBindBufferMemory`
// 的别名与对齐规则，本仓还没到那一步；前者已经能消掉「每张小表一次分配」的
// `maxMemoryAllocationCount`（常见 4096）风险。
//
// 区间账本用 `allocator::Allocator`（纯 CPU，不碰驱动）：
// 它已经做了首次适配、对齐、合并回收，这里只负责「把区间映射到那块真实缓冲上」。

/// 一块大缓冲里切出来的一段。
///
/// 只带区间不带缓冲句柄：段本身没有所有权，缓冲由 [`BufferArena`] 持有。
/// 这样「段比缓冲活得久」这种情况在类型上就写不出来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArenaSlice(crate::allocator::Allocation);

impl ArenaSlice {
    /// 段在那块大缓冲里的字节偏移（绑顶点/索引/描述符时传它）。
    pub fn offset(&self) -> u64 {
        self.0.offset
    }

    /// 段的字节长度。
    pub fn size(&self) -> u64 {
        self.0.size
    }

    /// 偏移区间（`offset..offset+size`），给 `DescriptorSet::write_buffer` 的 `range` 用。
    pub fn range(&self) -> core::ops::Range<u64> {
        self.0.range()
    }
}

/// 一块真实缓冲 + 一个区间分配器：把「多次小分配」压成「一次大分配」。
///
/// 用法：
/// 1. `BufferArena::new(device, 容量, 用途, 内存方式)`；
/// 2. `alloc(大小, 对齐)` 拿 `ArenaSlice`，用 `arena.write(slice, data)` 灌数据；
/// 3. 绑定时用 `arena.handle()` + `slice.offset()`；
/// 4. 不用了 `free(slice)` 还回去（区间会与相邻空闲块合并）。
///
/// 注意：`write` 要求这块缓冲的内存是 CPU 可写的（`CpuToGpu` / `GpuToCpu`）。
/// `GpuOnly` 的段只能靠 `vkCmdCopyBuffer` 灌，`write` 会返回错。
pub struct BufferArena {
    buffer: Buffer,
    allocator: crate::allocator::Allocator,
    capacity: u64,
}

impl BufferArena {
    /// 是什么：建一块容量为 `capacity` 的缓冲，并把区间账本初始化为「一整块空闲」。
    /// 参数：`capacity` 字节（小于 256 会被抬到 256——比这更小的块不值得切）；
    ///   `usage` / `memory` 与普通 `Buffer` 同义。
    /// 返回：`Ok`；驱动建缓冲失败原样上报。
    /// 用在哪：每帧变化的一批小表（实例数据、骨骼矩阵、UI 顶点）共用一块。
    pub fn new(
        device: &Device,
        capacity: u64,
        usage: BufferUsage,
        memory: MemoryUsage,
    ) -> Result<Self, GpuError> {
        let capacity = capacity.max(256);
        let buffer = Buffer::create(
            device,
            BufferDesc::new(capacity, usage, memory).with_label("buffer.arena"),
        )?;
        // 单块账本：块大小 = 容量，块数上限 1，所以「切超了」会直接失败而不是偷偷多开一块。
        // retire 帧数设 0：arena 的段由调用方显式 `free`，不跟帧号走。
        let mut allocator = crate::allocator::Allocator::with_config(capacity, 1);
        allocator.set_retire_frames(0);
        Ok(Self {
            buffer,
            allocator,
            capacity,
        })
    }

    /// 是什么：切一段出来。
    /// 参数：`size` 字节；`alignment` 字节（必须是 2 的幂；顶点/索引给 4，UBO 给
    ///   `minUniformBufferOffsetAlignment`，存储缓冲给 `minStorageBufferOffsetAlignment`）。
    /// 返回：`Some(slice)`；剩余空间不够或对齐非法给 `None`。
    /// 用在哪：建表之前；`None` 就是「该开第二块 arena 了」的信号，不要在这里自动扩容——
    /// 自动扩容会让「一块缓冲」这个前提消失，绑定点句柄也跟着变。
    pub fn alloc(&mut self, size: u64, alignment: u64) -> Option<ArenaSlice> {
        if size == 0 || alignment == 0 || !alignment.is_power_of_two() {
            return None;
        }
        // 先挡一次越界：分配器开块时按容量建，请求超容量会失败在它那里，
        // 但错误信息（TooManyBlocks）不如这里直白。
        if size > self.remaining() {
            return None;
        }
        let desc = crate::allocator::AllocDesc::new(size, alignment, self.buffer.memory_usage());
        self.allocator.alloc(desc).ok().map(ArenaSlice)
    }

    /// 归还一段（区间会与相邻空闲块合并）。
    // deepseek发现问题-20161215：问题 23（块号稳定前提：arena 缓存的 Allocation 不会因回收错位）
    // 理由：本 arena 只有一个块（max_blocks=1）且 retire_frames=0，块槽仅在「最后一个存活段
    // free 且无延迟项」时才置空；只要调用方还持有未归还的 `ArenaSlice`，该槽恒为 Some、块号
    // 不变，因此存活段不会拿到失效块号。前提是 alloc/free 一一配对、free 之后不再使用该段
    // （free 后再用属于调用方 use-after-free；重复 free 会被代际校验拒绝，不会误释放到新段）。
    // 另外块回收只清 CPU 区间账本，不销毁真实 `VkBuffer`；物理缓冲仍由 `BufferArena::destroy`
    // 按其自身生命周期释放，二者不耦合。
    pub fn free(&mut self, slice: ArenaSlice) {
        // 失败只可能是「这段不是本 arena 发的」——那是调用方 bug，不该 panic 在渲染线程上。
        let _ = self.allocator.free(slice.0);
    }

    /// 把数据写进某一段（`offset` 自动带上段的偏移）。
    ///
    /// 返回 `Err` 的两种常见原因：内存是 `GpuOnly`（映射不到）、`data` 字节数超过段长。
    pub fn write<T: Pod>(&mut self, slice: ArenaSlice, data: &[T]) -> Result<(), GpuError> {
        if byte_len::<T>(data.len()) as u64 > slice.size() {
            return Err(GpuError::Unsupported("写入字节数超过这一段 arena 的长度"));
        }
        self.buffer.write(slice.offset(), data)
    }

    /// 写某一段内部的一个子区间（台账 #19：只重灌变更块，而不是整段）。
    ///
    /// `offset_in_slice` 相对该段起点；`data` 长度与偏移之和不得越过段尾。
    /// 与 [`BufferArena::write`] 的区别只是起点可在段内任意位置——分块上传时
    /// 每个脏块的顶点/索引字节落在段内不同偏移。
    pub fn write_at<T: Pod>(
        &mut self,
        slice: ArenaSlice,
        offset_in_slice: u64,
        data: &[T],
    ) -> Result<(), GpuError> {
        let bytes = byte_len::<T>(data.len()) as u64;
        let end = offset_in_slice
            .checked_add(bytes)
            .ok_or_else(|| GpuError::Unsupported("子区间写入偏移溢出"))?;
        if end > slice.size() {
            return Err(GpuError::Unsupported(
                "子区间写入越过 arena 段尾（块长度变化时应整份重灌）",
            ));
        }
        self.buffer.write(slice.offset() + offset_in_slice, data)
    }

    /// 那块真实缓冲的句柄（`vkCmdBindVertexBuffers` / `bind_index_buffer` 用）。
    pub fn handle(&self) -> VkBuffer {
        self.buffer.handle()
    }

    /// 底层缓冲（要读元信息时用）。
    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// 总容量（字节）。
    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    /// 已切出去的字节数。
    pub fn used(&self) -> u64 {
        // deepseek发现问题-20161215：问题 23（allocator.allocated 改名 live，同步调用点）
        self.allocator.live()
    }

    /// 还能切多少字节（不保证连续；连续可用量要看分配器自己的碎片情况）。
    pub fn remaining(&self) -> u64 {
        self.capacity.saturating_sub(self.used())
    }

    /// 销毁底层缓冲与它的显存。
    pub fn destroy(self) {
        self.buffer.destroy();
    }
}

#[cfg(test)]
mod arena_tests {
    use super::*;

    /// 段的对齐与偏移必须自洽：`offset % alignment == 0`，且不越界。
    /// 这里用「假分配器」直接测 `Allocator` 的行为（不建真缓冲，无需 GPU）。
    #[test]
    fn slices_respect_alignment_and_bounds() {
        let mut allocator = crate::allocator::Allocator::with_config(1024, 1);
        allocator.set_retire_frames(0);
        let a = allocator
            .alloc(crate::allocator::AllocDesc::new(100, 16, MemoryUsage::CpuToGpu))
            .expect("首段必成");
        assert_eq!(a.offset % 16, 0);
        assert_eq!(a.size, 100);
        let b = allocator
            .alloc(crate::allocator::AllocDesc::new(200, 64, MemoryUsage::CpuToGpu))
            .expect("第二段必成");
        assert_eq!(b.offset % 64, 0);
        assert!(b.offset + b.size <= 1024);
        // 两段不重叠。
        assert!(a.range().end <= b.range().start || b.range().end <= a.range().start);
        // 还回去之后总量回到 0。
        allocator.free(a).unwrap();
        allocator.free(b).unwrap();
        // deepseek发现问题-20161215：问题 23（allocated() 改名 live()，同步断言）
        assert_eq!(allocator.live(), 0);
    }

    /// 切超容量必须失败（单块上限 1，不开第二块）。
    ///
    /// 注意分配器自己的上界是**块数**不是容量：首个请求会把块建成
    /// `max(block_size, 对齐后的请求)`，所以「第一次就超容量」并不会失败。
    /// 真正挡住越界的是 [`BufferArena::alloc`] 里那句 `size > self.remaining()`——
    /// 这条测试盯的是分配器这一侧：块满了必须报错，而不是偷偷再开一块。
    #[test]
    fn over_capacity_request_fails() {
        let mut allocator = crate::allocator::Allocator::with_config(256, 1);
        allocator.set_retire_frames(0);
        assert!(
            allocator
                .alloc(crate::allocator::AllocDesc::new(100, 4, MemoryUsage::CpuToGpu))
                .is_ok()
        );
        // 第二笔放不进 256 的块，且不允许开新块。
        assert!(
            allocator
                .alloc(crate::allocator::AllocDesc::new(300, 4, MemoryUsage::CpuToGpu))
                .is_err()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_flags_combine() {
        let usage = BufferUsage::VERTEX.union(BufferUsage::TRANSFER_DST);
        assert!(usage.contains(BufferUsage::VERTEX));
        assert!(usage.contains(BufferUsage::TRANSFER_DST));
        assert!(!usage.contains(BufferUsage::STORAGE));
        assert!(!BufferUsage::empty().contains(BufferUsage::VERTEX));
    }

    #[test]
    fn descriptions_are_validated() {
        let ok = BufferDesc::new(
            1024,
            BufferUsage::VERTEX.union(BufferUsage::TRANSFER_DST),
            MemoryUsage::GpuOnly,
        );
        assert!(ok.validate().is_ok());

        assert_eq!(
            BufferDesc::new(0, BufferUsage::VERTEX, MemoryUsage::GpuOnly)
                .validate()
                .unwrap_err(),
            BufferError::Empty
        );
        assert_eq!(
            BufferDesc::new(16, BufferUsage::empty(), MemoryUsage::GpuOnly)
                .validate()
                .unwrap_err(),
            BufferError::NoUsage
        );
    }

    #[test]
    fn memory_usage_properties() {
        assert!(!MemoryUsage::GpuOnly.cpu_writable());
        assert!(MemoryUsage::CpuToGpu.cpu_writable());
        assert!(MemoryUsage::GpuToCpu.cpu_writable());
        assert!(MemoryUsage::CpuToGpu.needs_flush());
    }

    #[test]
    fn write_ranges_are_bounds_checked() {
        assert!(WriteRange { offset: 0, len: 16 }.fits(16));
        assert!(WriteRange { offset: 8, len: 8 }.fits(16));
        assert!(!WriteRange { offset: 8, len: 9 }.fits(16));
        assert!(!WriteRange { offset: 0, len: 0 }.fits(16));
        // 溢出不能回绕成「合法」。
        assert!(
            !WriteRange {
                offset: u64::MAX,
                len: 2
            }
            .fits(1024)
        );
    }

    #[test]
    fn dynamic_offset_alignment_is_checked() {
        assert!(
            WriteRange {
                offset: 256,
                len: 64
            }
            .aligned(256)
        );
        assert!(
            !WriteRange {
                offset: 100,
                len: 64
            }
            .aligned(256)
        );
        assert!(
            WriteRange {
                offset: 100,
                len: 64
            }
            .aligned(0)
        );
    }

    /// 七个用途位必须一位不差地翻译过去——多给一位是「为什么不让我绑」查不出来的那类 bug。
    #[test]
    fn usage_bits_translate_one_to_one() {
        use crate::ffi::vulkan::{
            VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT, VK_BUFFER_USAGE_INDEX_BUFFER_BIT,
            VK_BUFFER_USAGE_STORAGE_BUFFER_BIT, VK_BUFFER_USAGE_TRANSFER_DST_BIT,
            VK_BUFFER_USAGE_TRANSFER_SRC_BIT, VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT,
            VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,
        };

        assert_eq!(usage_bits(BufferUsage::VERTEX), VK_BUFFER_USAGE_VERTEX_BUFFER_BIT);
        assert_eq!(usage_bits(BufferUsage::INDEX), VK_BUFFER_USAGE_INDEX_BUFFER_BIT);
        assert_eq!(usage_bits(BufferUsage::UNIFORM), VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT);
        assert_eq!(usage_bits(BufferUsage::STORAGE), VK_BUFFER_USAGE_STORAGE_BUFFER_BIT);
        assert_eq!(usage_bits(BufferUsage::INDIRECT), VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT);
        assert_eq!(
            usage_bits(BufferUsage::TRANSFER_SRC),
            VK_BUFFER_USAGE_TRANSFER_SRC_BIT
        );
        assert_eq!(
            usage_bits(BufferUsage::TRANSFER_DST),
            VK_BUFFER_USAGE_TRANSFER_DST_BIT
        );
        // 组合位是或，不是最后一个覆盖前面。
        let both = BufferUsage::STORAGE.union(BufferUsage::TRANSFER_SRC);
        assert_eq!(
            usage_bits(both),
            VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT
        );
        assert_eq!(usage_bits(BufferUsage::empty()), 0);
    }

    /// 选类型：只在「驱动允许的位」里挑，且必须满足属性位求交。
    #[test]
    fn memory_type_respects_allowed_bits_and_flags() {
        use crate::ffi::vulkan::{
            VkMemoryHeap, VkMemoryType, VkPhysicalDeviceMemoryProperties,
            VK_MAX_MEMORY_HEAPS, VK_MAX_MEMORY_TYPES,
        };

        let mut props = VkPhysicalDeviceMemoryProperties::zeroed();
        // 0：DEVICE_LOCAL（独显的显存）  1：HOST_VISIBLE|HOST_COHERENT（上传）
        // 2：HOST_VISIBLE|HOST_COHERENT|HOST_CACHED（回读优选）
        props.memory_types[0] = VkMemoryType {
            property_flags: VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT,
            heap_index: 0,
        };
        props.memory_types[1] = VkMemoryType {
            property_flags: VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT
                | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT,
            heap_index: 1,
        };
        props.memory_types[2] = VkMemoryType {
            property_flags: VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT
                | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT
                | VK_MEMORY_PROPERTY_HOST_CACHED_BIT,
            heap_index: 1,
        };
        props.memory_type_count = 3;
        props.memory_heaps[0] = VkMemoryHeap {
            size: 8 << 30,
            flags: 0,
        };
        props.memory_heaps[1] = VkMemoryHeap {
            size: 16 << 30,
            flags: 0,
        };
        props.memory_heap_count = 2;
        assert_eq!(props.types().len(), 3);
        assert_eq!(props.heaps().len(), 2);
        assert_eq!(
            core::mem::size_of::<VkPhysicalDeviceMemoryProperties>(),
            4 + 8 * VK_MAX_MEMORY_TYPES + 4 + 16 * VK_MAX_MEMORY_HEAPS
        );

        // GpuOnly：只接受 DEVICE_LOCAL。
        assert_eq!(
            find_memory_type(0b111, required_flags(MemoryUsage::GpuOnly), &props),
            Some(0)
        );
        // CpuToGpu：优选可缓存的那个（2 号），而不是先撞上 1 号。
        assert_eq!(
            find_memory_type(0b110, required_flags(MemoryUsage::CpuToGpu), &props),
            Some(2)
        );
        // 驱动只允许 1 号（无 HOST_CACHED）：退到 1 号，不能报失败。
        assert_eq!(
            find_memory_type(0b010, required_flags(MemoryUsage::CpuToGpu), &props),
            Some(1)
        );
        // 驱动只允许 0 号（DEVICE_LOCAL，不可映射）：GpuOnly 能要，回读必须失败。
        assert_eq!(
            find_memory_type(0b001, required_flags(MemoryUsage::GpuOnly), &props),
            Some(0)
        );
        assert_eq!(
            find_memory_type(0b001, required_flags(MemoryUsage::GpuToCpu), &props),
            None
        );
        // 一个类型都没有（空表）：`None`，绝不去试 0 号。
        assert_eq!(
            find_memory_type(0b111, required_flags(MemoryUsage::GpuOnly), &VkPhysicalDeviceMemoryProperties::zeroed()),
            None
        );
    }
}