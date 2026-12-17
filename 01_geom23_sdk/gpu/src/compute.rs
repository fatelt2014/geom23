// USD 符合性待核：未过契约 §21 三闸
//! 是什么：一次「上传 → 派发 → 读回」的计算作业（计算管线 + 描述符 + 两条缓冲 + 命令池）。
//! 参数和返回：`ComputeJob::new(device, spv, in_len, out_len)` → `run(device, 输入, 工作组数)` → `Vec<f32>`。
//! 一般用法：同一个内核反复跑（每帧一次）就复用同一个 `ComputeJob`，别每次重建管线。
//! 用在案例：`gpu_probe --stage compute` 的梯度自检与 toolkit 光追内核的 Vulkan 档。

use crate::buffer::{Buffer, BufferDesc, BufferUsage, MemoryUsage};
use crate::command::CommandPool;
use crate::descriptor::{BindingDesc, DescriptorKind, DescriptorPool, DescriptorSet, DescriptorSetLayout};
use crate::device::Device;
use crate::ffi::vulkan::{
    VK_ACCESS_HOST_READ_BIT, VK_ACCESS_HOST_WRITE_BIT, VK_ACCESS_SHADER_READ_BIT,
    VK_ACCESS_SHADER_WRITE_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT,
    VK_WHOLE_SIZE,
};
use crate::pipeline::{ComputePipeline, PipelineLayout};
use crate::shader::ShaderModule;
use crate::sync::Fence;
use crate::GpuError;

/// 一组能跑计算的设备资源。描述符固定两个 storage 缓冲：binding 0 = 输入、binding 1 = 输出。
///
/// 为什么不让调用方自己拼描述符：光追/梯度这类「单遍计算」的骨架完全一样，
/// 每个内核复制一遍 40 行容易在屏障上写错（写错的表现是主机读到计算前的值，独显才复现）。
pub struct ComputeJob {
    layout: DescriptorSetLayout,
    pool: DescriptorPool,
    set: DescriptorSet,
    pipeline_layout: PipelineLayout,
    pipeline: ComputePipeline,
    cmd_pool: CommandPool,
    input: Buffer,
    output: Buffer,
}

impl ComputeJob {
    /// 是什么：按 SPIR-V 建好整套计算资源（布局 / 池 / 集 / 管线 / 命令池 / 两条缓冲）。
    /// 参数：`device`；`words` 是已 4 字节对齐的 SPIR-V 字表；`input_len` / `output_len` 是两条
    ///   缓冲的字节数（f32 元素数 × 4，调用方自己乘）。
    /// 返回：就绪的作业；着色器、管线或缓冲任一步失败都给 `GpuError`。
    /// 用在哪：`ComputeJob::new` 只在装配时调一次，之后复用 `run`。
    pub fn new(
        device: &Device,
        words: &[u32],
        input_len: u64,
        output_len: u64,
        entry: &str,
    ) -> core::result::Result<Self, GpuError> {
        let input = Buffer::create(
            device,
            BufferDesc::new(input_len, BufferUsage::STORAGE, MemoryUsage::CpuToGpu)
                .with_label("compute-in"),
        )?;
        let output = Buffer::create(
            device,
            BufferDesc::new(output_len, BufferUsage::STORAGE, MemoryUsage::CpuToGpu)
                .with_label("compute-out"),
        )?;

        let layout = DescriptorSetLayout::create(
            device,
            &[
                BindingDesc::one(0, DescriptorKind::StorageBuffer),
                BindingDesc::one(1, DescriptorKind::StorageBuffer),
            ],
        )?;
        let pool = DescriptorPool::create(device, 1, &[(DescriptorKind::StorageBuffer, 2)])?;
        let set = pool.allocate(&layout)?;
        set.write_whole_buffer(0, input.handle());
        set.write_whole_buffer(1, output.handle());

        let pipeline_layout = PipelineLayout::create(device, &[&layout])?;
        let module = ShaderModule::create(device, words)?;
        let pipeline = ComputePipeline::create(device, &pipeline_layout, &module, entry)?;
        module.destroy();

        let cmd_pool = CommandPool::create(device)?;
        Ok(Self {
            layout,
            pool,
            set,
            pipeline_layout,
            pipeline,
            cmd_pool,
            input,
            output,
        })
    }

    /// 是什么：写输入 → 派发一次 → 等 GPU → 读回输出。
    /// 参数：`device`；`input` 是 f32 输入（长度 × 4 必须等于建作业时的 `input_len`，多退少补由缓冲校验）；
    ///   `groups` 是工作组数（`x, y, z`），一般用 [`groups_for`] 算。
    /// 返回：读回的 `f32`，长度按输出缓冲；长度不符、提交失败或读回失败给 `GpuError`。
    /// 用在哪：每帧一次的计算（光追一张图、梯度一遍）。
    pub fn run(
        &mut self,
        device: &Device,
        input: &[f32],
        groups: (u32, u32, u32),
    ) -> core::result::Result<Vec<f32>, GpuError> {
        let bytes = (input.len() * core::mem::size_of::<f32>()) as u64;
        if bytes != self.input.size() {
            return Err(GpuError::Unsupported(
                "计算输入长度与作业建好时的缓冲尺寸不符（重建作业，不要改输入长度）",
            ));
        }
        self.run_inner(device, input, groups)
    }

    /// 与 [`Self::run`] 相同，但**只写输入缓冲的前缀**（后半段保留上一次的内容）。
    ///
    /// 为什么需要：光追的参数表里绝大部分是**不常变**的资产（4 套 256² 贴图 ≈ 9.4 MB），
    /// 每帧真正变的只有头槽 / 图元 / 结点（前缀几百 KB）。整表上传 = 每帧 9.6 MB 的
    /// 主机写入 + 显存拷贝，全是白搬；只写前缀后那 9.4 MB 一次上传就够。
    ///
    /// 前缀长度必须 ≤ 缓冲大小（超了报错）；缓冲按建作业时的尺寸分配，不受前缀长度影响。
    pub fn run_prefix(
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
        self.run_inner(device, prefix, groups)
    }

    /// 真正跑一次：写输入 → 派发 → 等 GPU → 读回（`run` 与 `run_prefix` 共用）。
    fn run_inner(
        &mut self,
        device: &Device,
        input: &[f32],
        groups: (u32, u32, u32),
    ) -> core::result::Result<Vec<f32>, GpuError> {
        let bytes = (input.len() * core::mem::size_of::<f32>()) as u64;
        let _ = bytes;
        self.input.write(0, input)?;

        let cmd = self.cmd_pool.allocate(device)?;
        cmd.begin()?;
        // 主机写 → 计算读；计算写 → 主机读。两条屏障都不能省：
        // 少了后一条，主机可能读到计算前的值（独显上才复现，本机集显看不出来）。
        cmd.barrier_buffer(
            self.input.handle(),
            0,
            VK_WHOLE_SIZE,
            VK_PIPELINE_STAGE_HOST_BIT,
            VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
            VK_ACCESS_HOST_WRITE_BIT,
            VK_ACCESS_SHADER_READ_BIT,
        );
        cmd.bind_compute_pipeline(self.pipeline.handle());
        cmd.bind_descriptor_set(self.pipeline_layout.handle(), self.set.handle());
        cmd.dispatch(groups);
        cmd.barrier_buffer(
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

    /// 是什么：释放整套计算资源（顺序与创建相反）。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：装配方 `destroy`；`Drop` 不会替你调（句柄归 `Device`，释放顺序要显式）。
    pub fn destroy(self) {
        self.cmd_pool.destroy();
        self.pipeline.destroy();
        self.pipeline_layout.destroy();
        self.pool.destroy();
        self.layout.destroy();
        self.input.destroy();
        self.output.destroy();
    }
}

/// 元素总数按本地工作组大小折算成派发组数（向上取整；`local == 0` 按 1 处理）。
///
/// 单独抽出来是因为「取整方向」是这类内核最容易错的一处：向下取整会漏掉尾巴上的元素，
/// 而漏掉的那几个在图上就是最右一列黑边。
pub fn groups_for(total: usize, local: u32) -> (u32, u32, u32) {
    let local = local.max(1) as usize;
    let groups = total.div_ceil(local).max(1);
    (groups as u32, 1, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_round_up_so_no_tail_is_left_behind() {
        assert_eq!(groups_for(256, 64), (4, 1, 1));
        assert_eq!(groups_for(257, 64), (5, 1, 1), "尾巴上那一个也要覆盖");
        assert_eq!(groups_for(1, 64), (1, 1, 1));
        assert_eq!(groups_for(0, 64), (1, 1, 1), "空作业也要给一次合法派发");
        assert_eq!(groups_for(100, 0), (100, 1, 1), "工作组大小 0 按 1 兜底");
    }
}

