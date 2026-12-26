// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：一次「上传 → 派发 → 读回」的计算作业（计算管线 + 描述符 + 两条缓冲 + 命令池）。
//! 参数和返回：`ComputeJob::new(device, spv, in_len, out_len)` → `run(device, 输入, 工作组数)` → `Vec<f32>`。
//! 一般用法：同一个内核反复跑（每帧一次）就复用同一个 `ComputeJob`，别每次重建管线。
//! 用在案例：`gpu_probe --stage compute` 的梯度自检与 toolkit 光追内核的 Vulkan 档。

use crate::GpuError;
use crate::buffer::{Buffer, BufferDesc, BufferUsage, MemoryUsage};
use crate::command::CommandPool;
use crate::descriptor::{BindingDesc, DescriptorKind, DescriptorPool, DescriptorSet, DescriptorSetLayout};
use crate::device::Device;
use crate::ffi::vulkan::{
  VK_ACCESS_HOST_READ_BIT, VK_ACCESS_HOST_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT, VK_ACCESS_SHADER_WRITE_BIT,
  VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, VK_WHOLE_SIZE,
};
use crate::pipeline::{ComputePipeline, PipelineLayout};
use crate::shader::ShaderModule;
use crate::sync::Fence;

/// 一组能跑计算的设备资源。描述符固定：binding 0 = 输入、binding 1 = 输出，
/// 之后每个 binding = 一份**附加只读缓冲**（大而少变，比如光追的几何表；见 `new_with_extras`）。
///
/// 为什么不让调用方自己拼描述符：光追/梯度这类「单遍计算」的骨架完全一样，
/// 每个内核复制一遍 40 行容易在屏障上写错（写错的表现是主机读到计算前的值，独显才复现）。
pub struct ComputeJob {
  layout: DescriptorSetLayout,
  pool: DescriptorPool,
  set: DescriptorSet,
  pipelineLayout: PipelineLayout,
  pipeline: ComputePipeline,
  cmdPool: CommandPool,
  input: Buffer,
  output: Buffer,
  /// binding `2 + i` 的附加缓冲（`write_extra` 写、每次派发前主机写 → 计算读屏障）。
  extras: Vec<Buffer>,
}

impl ComputeJob {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&[u32]，words：借用）；（u64，inputLen：整数）；（u64，outputLen：整数）；（&str，entry：借用）
  // - 返回：（core::result::Result<Self, GpuError>，值结果）
  // - 常见使用方法：`compute::new(device, words, inputLen, outputLen, entry)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new( device: &Device, words: &[u32], inputLen: u64, outputLen: u64, entry: &str, ) -> core::result::Result<Self, GpuError> {
    Self::newWithExtras(device, words, inputLen, outputLen, &[], entry)
  }

  // - 作用：与 Self::new 同
  // - 参数：（&Device，device：借用）；（&[u32]，words：借用）；（u64，inputLen：整数）；（u64，outputLen：整数）；（&[u64]，extraLens：借用）；（&str，entry：借用）
  // - 返回：（core::result::Result<Self, GpuError>，值结果）
  // - 常见使用方法：`compute::newWithExtras(device, words, inputLen, outputLen, extraLens, entry)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn newWithExtras( device: &Device, words: &[u32], inputLen: u64, outputLen: u64, extraLens: &[u64], entry: &str, ) -> core::result::Result<Self, GpuError> {
    let input = Buffer::create(
      device,
      BufferDesc::new(inputLen, BufferUsage::STORAGE, MemoryUsage::CpuToGpu).withLabel("compute-in"),
    )?;
    let output = Buffer::create(
      device,
      BufferDesc::new(outputLen, BufferUsage::STORAGE, MemoryUsage::CpuToGpu).withLabel("compute-out"),
    )?;
    let mut extras: Vec<Buffer> = Vec::with_capacity(extraLens.len());
    for &len in extraLens.iter() {
      // 0 字节的 SSBO 不合法（驱动直接拒）：按一只 f32 兜底（数据区永远至少 4 f32，见 `GpuGeo`）。
      let len = len.max(core::mem::size_of::<f32>() as u64);
      extras.push(Buffer::create(
        device,
        BufferDesc::new(len, BufferUsage::STORAGE, MemoryUsage::CpuToGpu).withLabel("compute-extra"),
      )?);
    }

    let mut bindings: Vec<BindingDesc> = Vec::with_capacity(2 + extras.len());
    for i in 0..(2 + extras.len()) as u32 {
      bindings.push(BindingDesc::one(i, DescriptorKind::StorageBuffer));
    }
    let layout = DescriptorSetLayout::create(device, &bindings)?;
    let pool = DescriptorPool::create(device, 1, &[(DescriptorKind::StorageBuffer, (2 + extras.len()) as u32)])?;
    let set = pool.allocate(&layout)?;
    set.writeWholeBuffer(0, input.handle());
    set.writeWholeBuffer(1, output.handle());
    for (i, buf) in extras.iter().enumerate() {
      set.writeWholeBuffer(2 + i as u32, buf.handle());
    }

    let pipelineLayout = PipelineLayout::create(device, &[&layout])?;
    let module = ShaderModule::create(device, words)?;
    let pipeline = ComputePipeline::create(device, &pipelineLayout, &module, entry)?;
    module.destroy();

    let cmdPool = CommandPool::create(device)?;
    Ok(Self {
      layout,
      pool,
      set,
      pipelineLayout,
      pipeline,
      cmdPool,
      input,
      output,
      extras,
    })
  }

  // - 作用：附加缓冲条数
  // - 参数：（&self，self：借用）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`compute::extraCount(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn extraCount(&self) -> usize {
    self.extras.len()
  }

  // - 作用：第 idx 条附加缓冲的字节
  // - 参数：（&self，self：借用）；（usize，idx：整数）
  // - 返回：（Option<u64>，可选值结果）
  // - 常见使用方法：`compute::extraSize(self, idx)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn extraSize(&self, idx: usize) -> Option<u64> {
    self.extras.get(idx).map(|b| b.size())
  }

  // - 作用：写第 idx 条附加缓冲
  // - 参数：（&mut self，self：借用）；（&Device，_device：借用）；（usize，idx：整数）；（&[f32]，data：借用）
  // - 返回：（core::result::Result<(), GpuError>，值结果）
  // - 常见使用方法：`compute::writeExtra(self, _device, idx, data)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn writeExtra(&mut self, _device: &Device, idx: usize, data: &[f32]) -> core::result::Result<(), GpuError> {
    let bytes = (data.len() * core::mem::size_of::<f32>()) as u64;
    let Some(buf) = self.extras.get_mut(idx) else {
      return Err(GpuError::Unsupported("附加缓冲下标越界（建作业时没留这么多条）"));
    };
    if bytes != buf.size() {
      return Err(GpuError::Unsupported(
        "附加缓冲写入长度与建作业时的尺寸不符（尺寸变了要重建作业）",
      ));
    }
    buf.write(0, data)
  }

  /// 给所有附加缓冲下「主机写 → 计算读」屏障。附加表不常变，但屏障是幂等的、很便宜。
  fn barrierExtras(&self, cmd: &crate::command::CommandBuffer) {
    for buf in &self.extras {
      cmd.barrierBuffer(
        buf.handle(),
        0,
        VK_WHOLE_SIZE,
        VK_PIPELINE_STAGE_HOST_BIT,
        VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
        VK_ACCESS_HOST_WRITE_BIT,
        VK_ACCESS_SHADER_READ_BIT,
      );
    }
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&Device，device：借用）；（&[f32]，input：借用）；（(u32, u32, u32)，groups：值）
  // - 返回：（core::result::Result<Vec<f32>, GpuError>，值结果）
  // - 常见使用方法：`compute::run(self, device, input, groups)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn run( &mut self, device: &Device, input: &[f32], groups: (u32, u32, u32), ) -> core::result::Result<Vec<f32>, GpuError> {
    let bytes = (input.len() * core::mem::size_of::<f32>()) as u64;
    if bytes != self.input.size() {
      return Err(GpuError::Unsupported(
        "计算输入长度与作业建好时的缓冲尺寸不符（重建作业，不要改输入长度）",
      ));
    }
    self.runInner(device, input, groups)
  }

  pub fn runPrefix(
    &mut self,
    device: &Device,
    prefix: &[f32],
    groups: (u32, u32, u32),
  ) -> core::result::Result<Vec<f32>, GpuError> {
    let bytes = (prefix.len() * core::mem::size_of::<f32>()) as u64;
    if bytes > self.input.size() {
      return Err(GpuError::Unsupported(
        "计算输入前缀比缓冲还大（缓冲按建作业时的尺寸分配）",
      ));
    }
    self.runInner(device, prefix, groups)
  }

  /// 真正跑一次：写输入 → 派发 → 等 GPU → 读回（`run` 与 `run_prefix` 共用）。
  fn runInner(
    &mut self,
    device: &Device,
    input: &[f32],
    groups: (u32, u32, u32),
  ) -> core::result::Result<Vec<f32>, GpuError> {
    let bytes = (input.len() * core::mem::size_of::<f32>()) as u64;
    let _ = bytes;
    self.input.write(0, input)?;

    let cmd = self.cmdPool.allocate(device)?;
    cmd.begin()?;
    // 主机写 → 计算读；计算写 → 主机读。两条屏障都不能省：
    // 少了后一条，主机可能读到计算前的值（独显上才复现，本机集显看不出来）。
    cmd.barrierBuffer(
      self.input.handle(),
      0,
      VK_WHOLE_SIZE,
      VK_PIPELINE_STAGE_HOST_BIT,
      VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
      VK_ACCESS_HOST_WRITE_BIT,
      VK_ACCESS_SHADER_READ_BIT,
    );
    self.barrierExtras(&cmd);
    cmd.bindComputePipeline(self.pipeline.handle());
    cmd.bindDescriptorSet(self.pipelineLayout.handle(), self.set.handle());
    cmd.dispatch(groups);
    cmd.barrierBuffer(
      self.output.handle(),
      0,
      VK_WHOLE_SIZE,
      VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
      VK_PIPELINE_STAGE_HOST_BIT,
      VK_ACCESS_SHADER_WRITE_BIT,
      VK_ACCESS_HOST_READ_BIT,
    );
    cmd.end()?;

    let fence = Fence::create(device, false)?;
    device.submit(&[cmd.handle()], None, 0, None, Some(&fence))?;
    fence.wait()?;
    cmd.free();
    fence.destroy();

    let count = (self.output.size() / 4) as usize;
    let mut out = vec![0.0f32; count];
    self.output.read(0, &mut out)?;
    Ok(out)
  }

  // - 作用：分批派发
  // - 参数：（&mut self，self：借用）；（&Device，device：借用）；（&[f32]，prefix：借用）；（usize，baseSlot：整数）；（usize，pixels：整数）；（usize，batch：整数）；（u32，local：整数）
  // - 返回：（core::result::Result<Vec<f32>, GpuError>，值结果）
  // - 常见使用方法：`compute::runPrefixTiled(self, device, prefix, baseSlot, pixels, batch, local)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn runPrefixTiled( &mut self, device: &Device, prefix: &[f32], baseSlot: usize, pixels: usize, batch: usize, local: u32, ) -> core::result::Result<Vec<f32>, GpuError> {
    let bytes = (prefix.len() * core::mem::size_of::<f32>()) as u64;
    if bytes > self.input.size() {
      return Err(GpuError::Unsupported(
        "计算输入前缀比缓冲还大（缓冲按建作业时的尺寸分配）",
      ));
    }
    let baseOff = (baseSlot * core::mem::size_of::<f32>()) as u64;
    if baseOff + 4 > bytes {
      return Err(GpuError::Unsupported("分批派发的批起始槽位不在这次写入的前缀里"));
    }
    if pixels == 0 {
      return Err(GpuError::Unsupported("分批派发的元素总数为 0"));
    }
    let batch = batch.max(1);

    // 前缀（含整个参数表的头/图元/结点）只写一次，后面每批只改写 4 字节。
    self.input.write(0, prefix)?;

    for (base, count) in tiles(pixels, batch) {
      self.input.write(baseOff, &[base as f32])?;

      let cmd = self.cmdPool.allocate(device)?;
      cmd.begin()?;
      // 主机刚改写了批起始槽：写 → 计算读的屏障每批都要重新下（少了它，驱动可以
      // 合法地把「改写」排到派发之后，结果每批都从第 0 个元素开始画，图只出左上角一块）。
      cmd.barrierBuffer(
        self.input.handle(),
        0,
        VK_WHOLE_SIZE,
        VK_PIPELINE_STAGE_HOST_BIT,
        VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
        VK_ACCESS_HOST_WRITE_BIT,
        VK_ACCESS_SHADER_READ_BIT,
      );
      self.barrierExtras(&cmd);
      cmd.bindComputePipeline(self.pipeline.handle());
      cmd.bindDescriptorSet(self.pipelineLayout.handle(), self.set.handle());
      cmd.dispatch(groupsFor2d(count, local));
      cmd.end()?;

      let fence = Fence::create(device, false)?;
      device.submit(&[cmd.handle()], None, 0, None, Some(&fence))?;
      fence.wait()?;
      cmd.free();
      fence.destroy();
    }

    // 计算写 → 主机读：全部批跑完之后下一次屏障就够（输出区间互不重叠）。
    let cmd = self.cmdPool.allocate(device)?;
    cmd.begin()?;
    cmd.barrierBuffer(
      self.output.handle(),
      0,
      VK_WHOLE_SIZE,
      VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
      VK_PIPELINE_STAGE_HOST_BIT,
      VK_ACCESS_SHADER_WRITE_BIT,
      VK_ACCESS_HOST_READ_BIT,
    );
    cmd.end()?;
    let fence = Fence::create(device, false)?;
    device.submit(&[cmd.handle()], None, 0, None, Some(&fence))?;
    fence.wait()?;
    cmd.free();
    fence.destroy();

    let count = (self.output.size() / 4) as usize;
    let mut out = vec![0.0f32; count];
    self.output.read(0, &mut out)?;
    Ok(out)
  }

  // - 作用：派发一段像素区间并只
  // - 参数：（&mut self，self：借用）；（&Device，device：借用）；（&[f32]，prefix：借用）；（usize，baseSlot：整数）；（usize，pixels：整数）；（usize，base：整数）；（usize，count：整数）；（u32，channels：整数）；（u32，local：整数）
  // - 返回：（core::result::Result<Vec<f32>, GpuError>，值结果）
  // - 常见使用方法：`compute::runPrefixSlice(self, device, prefix, baseSlot, pixels, base, count, channels, local)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn runPrefixSlice( &mut self, device: &Device, prefix: &[f32], baseSlot: usize, pixels: usize, base: usize, count: usize, channels: u32, local: u32, ) -> core::result::Result<Vec<f32>, GpuError> {
    let bytes = (prefix.len() * core::mem::size_of::<f32>()) as u64;
    if bytes > self.input.size() {
      return Err(GpuError::Unsupported(
        "计算输入前缀比缓冲还大（缓冲按建作业时的尺寸分配）",
      ));
    }
    let baseOff = (baseSlot * core::mem::size_of::<f32>()) as u64;
    if baseOff + 4 > bytes {
      return Err(GpuError::Unsupported("分批派发的批起始槽位不在这次写入的前缀里"));
    }
    if pixels == 0 || count == 0 || base >= pixels || base + count > pixels {
      return Err(GpuError::Unsupported("切片派发的像素区间越界"));
    }
    let ch = channels.max(1) as usize;
    let outBytes = self.output.size() as usize;
    if (base + count) * ch * 4 > outBytes {
      return Err(GpuError::Unsupported("切片读回区间越过输出缓冲"));
    }
    self.input.write(0, prefix)?;
    self.input.write(baseOff, &[base as f32])?;

    let cmd = self.cmdPool.allocate(device)?;
    cmd.begin()?;
    cmd.barrierBuffer(
      self.input.handle(),
      0,
      VK_WHOLE_SIZE,
      VK_PIPELINE_STAGE_HOST_BIT,
      VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
      VK_ACCESS_HOST_WRITE_BIT,
      VK_ACCESS_SHADER_READ_BIT,
    );
    self.barrierExtras(&cmd);
    cmd.bindComputePipeline(self.pipeline.handle());
    cmd.bindDescriptorSet(self.pipelineLayout.handle(), self.set.handle());
    cmd.dispatch(groupsFor2d(count, local));
    cmd.barrierBuffer(
      self.output.handle(),
      0,
      VK_WHOLE_SIZE,
      VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
      VK_PIPELINE_STAGE_HOST_BIT,
      VK_ACCESS_SHADER_WRITE_BIT,
      VK_ACCESS_HOST_READ_BIT,
    );
    cmd.end()?;

    let fence = Fence::create(device, false)?;
    device.submit(&[cmd.handle()], None, 0, None, Some(&fence))?;
    fence.wait()?;
    cmd.free();
    fence.destroy();

    let mut out = vec![0.0f32; count * ch];
    let readOff = (base * ch * 4) as u64;
    self.output.read(readOff, &mut out)?;
    Ok(out)
  }

  // - 作用：是什么
  // - 参数：（self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`compute::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(self) {
    self.cmdPool.destroy();
    self.pipeline.destroy();
    self.pipelineLayout.destroy();
    self.pool.destroy();
    self.layout.destroy();
    for buf in self.extras {
      buf.destroy();
    }
    self.input.destroy();
    self.output.destroy();
  }
}

// - 作用：把 pixels 个元素切成每批不
// - 参数：（usize，pixels：整数）；（usize，batch：整数）
// - 返回：（Tiles，值结果）
// - 常见使用方法：`compute::tiles(pixels, batch)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn tiles(pixels: usize, batch: usize) -> Tiles {
  Tiles {
    base: 0,
    pixels,
    batch: batch.max(1),
  }
}

/// [`tiles`] 的迭代器（`base` 是下一批的起始号）。
pub struct Tiles {
  base: usize,
  pixels: usize,
  batch: usize,
}

impl Iterator for Tiles {
  type Item = (usize, usize);

  fn next(&mut self) -> Option<(usize, usize)> {
    if self.base >= self.pixels {
      return None;
    }
    let count = self.batch.min(self.pixels - self.base);
    let first = self.base;
    self.base += count;
    Some((first, count))
  }
}

// - 作用：元素总数按本地工作组
// - 参数：（usize，total：整数）；（u32，local：整数）
// - 返回：（(u32, u32, u32)，值结果）
// - 常见使用方法：`compute::groupsFor(total, local)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn groupsFor(total: usize, local: u32) -> (u32, u32, u32) {
  let local = local.max(1) as usize;
  let groups = total.div_ceil(local).max(1);
  (groups as u32, 1, 1)
}

/// `maxComputeWorkGroupCount` 的 x 上限（Vulkan 规范保证的最小值，恒可用的保守数）。
pub const MAX_WORKGROUP_COUNT_X: u32 = 65_535;

// - 作用：与 groups_for 同义
// - 参数：（usize，total：整数）；（u32，local：整数）
// - 返回：（(u32, u32, u32)，值结果）
// - 常见使用方法：`compute::groupsFor2d(total, local)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn groupsFor2d(total: usize, local: u32) -> (u32, u32, u32) {
  let local = local.max(1) as usize;
  let groups = total.div_ceil(local).max(1) as u64;
  let gx = groups.min(MAX_WORKGROUP_COUNT_X as u64);
  let gy = groups.div_ceil(gx);
  (gx as u32, gy as u32, 1)
}

#[cfg(test)]
#[path = "../tests_src/compute__tests.rs"]
mod tests;
