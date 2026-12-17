// USD 符合性待核：未过契约 §21 三闸
//! 是什么：场景几何 pass——顶点/索引缓冲 + 推送常量 + 手写 scene.vert/frag 的索引绘制。
//! 参数和返回：`ScenePass::build` 建管线；`upload` 灌网格；`record` 每帧录一段；`destroy` 收。
//! 一般用法：GPU 档画真场景取代「冒烟三角形」；一批实例 = 一次 bind + N 次 `push_constants + draw_indexed`。
//! 用在案例：3D 案例 的 GPU 档（`01_geom23_sdk/render` 的 `GpuViewport` 调）
//!
//! # 本文件已经只剩「组合」（12-14 P0-3 迁移）
//! 原先「14 个状态结构体 + 两次 `vkCreateGraphicsPipelines`」那约 500 行样板已上收：
//! 两条管线各自是一份 `GraphicsPipelineDesc`，只写**这条管线自己的差异**——实体与描边
//! 只差两项（剔哪一面、写不写深度），其余逐字段同源，不会各自漂移。
//! 顶点与索引也不再是两块缓冲：`BufferArena` 里一块（一次 `vkAllocateMemory`）切两段，
//! 容量够就原地重写，不够才整块重建。
//!
//! # 为什么数学不在着色器里
//! 顶点着色器只做 `mvp * vec4(pos,1)` 与一次 `dot(normal, light)`：模型/视图/投影矩阵、
//! 光照方向、基色全部由 CPU 侧算好经推送常量递进来。这样 CPU 档与 GPU 档共用同一份
//! `Mat4` / `DirLight` 公式（`geom23-core` 与 `geom23-render` 的既有实现），GPU 档不可能
//! 悄悄算出另一套几何——两家画面不一致时，问题必定在提交/着色链，不在数学。
//!
//! # 深度与剔除（两条管线的唯一差别在这一节）
//! 实体管线：`cull = BACK` + 深度测试开、写开、反向 Z 的 `GREATER_OR_EQUAL`。
//! 描边管线：`cull = FRONT` + 深度测试开、**写关**——放大一圈的外壳剔掉正面后只剩背面，
//! 落在物体轮廓外的部分就是一圈描边；不写深度是为了不污染实体写下的深度
//! （读深度照常做，被球挡住的那半圈自然消失）。
//!
//! 符号：`mvp` 模型×视图×投影（**已把裁剪空间 Y 取反**，见 `render` 侧）；`light.xyz` 指向光源的
//! 单位向量；`light.w` 漫反射强度；`base.rgb` 基色；`params.x` 环境光。

use crate::buffer::{ArenaSlice, Buffer, BufferArena, BufferDesc, BufferUsage, MemoryUsage};
use crate::command::CommandBuffer;
use crate::descriptor::{BindingDesc, DescriptorKind, DescriptorPool, DescriptorSet, DescriptorSetLayout};
use crate::device::Device;
use crate::ffi::vulkan::{
    DeviceFns, VK_FORMAT_R32G32B32_SFLOAT, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
    VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, VK_SHADER_STAGE_FRAGMENT_BIT, VK_SHADER_STAGE_VERTEX_BIT,
};
use crate::pipeline::{
    CullMode, DepthCompare, DepthState, GraphicsPipeline, GraphicsPipelineDesc, PipelineCache,
    PushConstantRange, VertexAttribute, VertexBinding,
};
use crate::shader::{
    SCENE_FRAGMENT_SPV, SCENE_VERTEX_SPV, SKY_FRAGMENT_SPV, SKY_VERTEX_SPV,
};
use crate::swapchain::Swapchain;
use crate::targets::Targets;
use crate::GpuError;

/// 一个顶点在缓冲里的字节步长：`vec3 位置 + vec3 法线`（两个 f32 三元组紧挨）。
pub const VERTEX_STRIDE: u32 = 24;

/// 顶点段在 arena 里的对齐：属性是 `3 × f32`（只要求 4），取 16 是给「以后加 `vec4` 属性」
/// 留位置——那时属性格式变、段的起址仍然对齐，不用重新切块。
const VERTEX_ALIGN: u64 = 16;

/// 索引段对齐：`u32` 下标，Vulkan 要求绑定偏移是下标宽度的整数倍。
const INDEX_ALIGN: u64 = 4;

/// 推送常量声明的阶段。**必须与录制时 `push_constants` 传的阶段完全一致**：
/// 往范围外的阶段推，在部分实现上整次推送会被吞掉（`gl_Position` 拿到全零 → 全裁掉，
/// 只剩清色，且不报任何错）。
const PUSH_STAGES: u32 = (VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT) as u32;

/// 推送常量：与 `scene.vert.spv` 的 `layout(push_constant)` 逐字段对应（共 256 字节）。
///
/// 字段顺序**不能动**：着色器按字节偏移取值（0 / 64 / 80 / 96 / 112 / 128 / 144 / 160 / 176 /
/// 192 / 208 / 224 / 240），改顺序＝MVP 读到环境光。
///
/// 256 字节超过 Vulkan 保证的最小 128：设备至少要到 256 才走这条顶点通路
/// （桌面 Vulkan 普遍报 256，`caps::max_push_constant_size` 可查；不够就整帧回落 CPU，
/// 要求「显式回落」而不是悄悄少送一项）。
/// deepseek发现问题-20161215：问题 3，后面 6 个 `vec4` 是为「世界空间着色」加的——
/// `model` 三行把顶点换到世界（平移塞在 `.w`），`nmat` 三行是逆转置法线矩阵。
/// 旧版只有模型空间的法线与位置，却拿世界空间灯向去点乘，模型一带旋转就整片偏暗、
/// 非等比缩放时法线长度也不对。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PushConstants {
    /// 模型 × 视图 × 投影，**列主序** 16 个 f32（与 `geom23_core::Mat4::cols` 同布局）。
    pub mvp: [f32; 16],
    /// `xyz` 指向光源的单位向量（世界空间，已归一化）；`w` 漫反射强度（0–1）。
    ///
    /// 材质两路额外参数（推送常量必须停 256 字节，没有空 vec4）：`x` = ior（≥1，`brdf::f0_of` 的来源）、
    /// `y` = 镜面工作流位（1.0 = 镜面工作流）；`z`/`w` 仍是指向光源的单位向量（世界空间）。
    pub light: [f32; 4],
    /// `rgb` 基色（0–1）；`a` 金属度（0–1，与 CPU 软光栅同一个 `SurfaceParams::metallic`）。
    pub base: [f32; 4],
    /// `x` 环境光（0–1）；`y` Dome 漫反射权重（灯表 Dome 的 `diffuse`，镜面权重 = 1 − `y`）；
    /// `zw` 光的颜色（Vulkan 档用；GLES 档灯色走灯表）。
    pub params: [f32; 4],
    /// `x` 粗糙度（0–1）；`yzw` 眼睛位置（**世界空间**）。
    /// deepseek发现问题-20161215：问题 3，旧版这里放的是模型空间眼位，着色却拿世界空间灯向
    /// 一起用；改成世界眼位后 N/L/V 才在同一个空间里。
    pub extra: [f32; 4],
    /// 顶点着色器里的浮动位移：`y += anim.y · sin(anim.x·anim.w + anim.z)`。
    /// `x` 时间（秒）、`y` 振幅（米）、`z` 相位（弧度）、`w` 角速度。
    /// 三项全零 = 不位移，老调用方不填这个字段也仍然是原来的静态行为。
    pub anim: [f32; 4],
    /// 模型矩阵三行（平移在 `.w`）：`w_pos = (dot(r0,(p,1)), dot(r1,(p,1)), dot(r2,(p,1)))`。
    /// deepseek发现问题-20161215：问题 3，顶点要换到世界空间才能和世界灯向比。
    pub model: [[f32; 4]; 3],
    /// 逆转置法线矩阵三行：非等比缩放时 `Mat3::from_mat4(model)` 会把法线拉歪，
    /// 必须用 `inverse(M3).transpose()`。
    /// `w` 分量放**天顶色**的分量（red/green/blue 分别在三行）——这三分本来没用，
    /// 借来运方向环境色的天顶端，避免把推送常量撑到 272 字节。
    /// deepseek发现问题-20161215：问题 3。
    pub nmat: [[f32; 4]; 3],
    /// `xyz` 天空**地平色**（线性，已折暖调）；`a` = 方向环境色 + 双面 + 镜面工作流三位编码。
    ///
    /// **`a = dir + 2·two + 4·spec`**（各取 0 或 1，取值 0..7）：
    /// 顶点着色器先解各位，再分别用于「法线翻不翻」「环境项走半球两色还是纯标量」
    /// 「F0 走镜像工作流（0.08·specularColor）还是金属工作流（由 ior 派生）」。
    /// 写成一位拼装是因为推送常量正好 256 字节（桌面 Vulkan 的 `maxPushConstantsSize` 上限），
    /// 没有额外 `vec4` 可加；三件事都必须逐实例、逐顶点知道（见 §29.2）。
    pub sky: [f32; 4],
}

impl PushConstants {
    /// 天空项 `a` 的**唯一编码点**：`a = dir + 2·two + 4·spec_bit`（见 [`PushConstants::sky`]）。
    ///
    /// 着色器按 `two = a > 1`、`dir = a − 2·two` 解码；生产端只许调这里，
    /// 别处直接写 0/1 会让双面材质的法线永远翻不过来（或方向环境色恒开）。
    pub fn sky_flag(directional: bool, two_sided: bool) -> f32 {
        Self::sky_flag_with_spec(directional, two_sided, false)
    }

    /// 三位编码：位 0 = 方向环境色，位 1 = 双面，位 2 = 镜面工作流（0.08·specularColor）。
    /// 镜面工作流位占 `sky.a` 的第 3 位（值 4）：F0 派生只需一个位，推送常量不再膨胀。
    pub fn sky_flag_with_spec(directional: bool, two_sided: bool, specular_workflow: bool) -> f32 {
        (directional as u8 + 2 * (two_sided as u8) + 4 * (specular_workflow as u8)) as f32
    }

    /// 字节视图：`push_constants` 要 `&[u8]`，这里做一次零拷贝转换。
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: `PushConstants` 是 `#[repr(C)]` 的纯 f32 聚合，无填充、无指针、无别名问题；
        // 返回的切片借用 `self`，生命周期不会超过它。
        unsafe {
            core::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                core::mem::size_of::<Self>(),
            )
        }
    }
}

/// 一个实例（一次 `draw_indexed`）的绘制参数 + 它在共享网格里的区间。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneInstance {
    /// 推送常量（MVP / 光照 / 基色 / 环境光）。
    pub push: PushConstants,
    /// 从索引缓冲第几个下标开始（下标单位）。
    pub first_index: u32,
    /// 画几个下标（必须是 3 的倍数）。
    pub index_count: u32,
    /// 加在每个下标上的顶点基址（顶点单位）。
    pub vertex_offset: i32,
    /// 这件要不要走**双面**管线（USD `doubleSided`，规范 §27.3 / §29.2）。
    ///
    /// 与 `push.sky[3]` 的整数位是**同一件事的两种表达**：这个布尔选管线（剔 / 不剔），
    /// 那个位告诉顶点着色器「法线按 `n·(eye−p) < 0` 翻转」。两处必须同一个来源
    /// （`SurfaceParams::double_sided`），只改一处＝一面画得出来、明暗不对。
    pub two_sided: bool,
    /// 材质 `inputs:specularColor`（线性 0–1，缺省 `[0.5; 3]`，规范 §8）。
    ///
    /// 镜面工作流下 `F0 = 0.08·s`（`brdf::f0_of`）是逐通道的，必须随实例走；Vulkan 档的
    /// `PushConstants` 已经 256 字节封顶、塞不进第四个分量，GLES 档没有推送常量限制，
    /// 所以放在实例上，由 GLES 场景程序填自己的 `u_spec.rgb`。**不改** `PushConstants` 布局：
    /// 它的 256 字节与着色器偏移被 `push_constants_layout_matches_the_shader` 钉死。
    pub specular_color: [f32; 3],
}

/// 一条 `VkDrawIndexedIndirectCommand`：逐字节对齐 Vulkan 布局，20 字节。
///
/// 字段顺序就是驱动读到的字节偏移（0 / 4 / 8 / 12 / 16），改顺序＝驱动把顶点基址读成首索引。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndirectCommand {
    /// 本次画几个索引。
    pub index_count: u32,
    /// 实例数（本工程按「一实例一条命令」生成，恒为 1）。
    pub instance_count: u32,
    /// 该实例网格里的首索引（下标单位）。
    pub first_index: u32,
    /// 顶点基址（顶点单位，可为负）。
    pub vertex_offset: i32,
    /// 首实例号：指向实例通道里这一条命令对应的模型 / 配色。
    pub first_instance: u32,
}

// 布局断言：与 Vulkan 结构体不一致时编译期失败，而不是等 GPU 读错偏移。
const _: () = assert!(core::mem::size_of::<IndirectCommand>() == 20);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, instance_count) == 4);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, first_index) == 8);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, vertex_offset) == 12);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, first_instance) == 16);

/// 一个脏块在顶点段 / 索引段里的字节区间（台账 #19 分块增量上传）。
///
/// 偏移都相对各自的 arena 段起点（顶点段是 24 B/顶点的紧密交错字节，
/// 索引段是 4 B/索引的 `u32` 数组）。只有「块数、每块顶点/索引数、顺序」
/// 都没变时才允许给出这种区间——长度一变，后续块的偏移整体平移，
/// 必须整份重灌（见 render 侧 `ChunkUploadLedger` 的 `Full` 决策）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirtyRange {
    /// 顶点字节在顶点段内的起点。
    pub vertex_offset: u64,
    /// 顶点字节数（`顶点数 × 24`）。
    pub vertex_bytes: u64,
    /// 索引字节在索引段内的起点。
    pub index_offset: u64,
    /// 索引字节数（`索引数 × 4`）。
    pub index_bytes: u64,
}

impl DirtyRange {
    /// 该块需要上载的总字节（顶点 + 索引）。
    pub fn bytes(&self) -> u64 {
        self.vertex_bytes.saturating_add(self.index_bytes)
    }
}

/// 一批间接绘制命令：**循环外建一次**，帧内只做一次 `draw_indexed_indirect` 派发。
///
/// 与 L1 逐实例提交（`record`）并存：L0 是整批一条间接命令，L1 是兜底档。
/// 命令流是「画什么」的唯一真相——CPU 侧计数与 GPU 侧缓冲读同一份字节。
#[derive(Clone, Debug, Default)]
pub struct IndirectCommands {
    /// 命令表，按提交顺序。
    pub commands: Vec<IndirectCommand>,
}

impl IndirectCommands {
    /// 每条命令的字节步长（`vkCmdDrawIndexedIndirect` 的 `stride` 必须是这个值）。
    pub const STRIDE: u32 = 20;

    /// 从一帧实例表建批：`index_count == 0` 的空实例不产生命令（与直接路径同口径）。
    pub fn from_scene(instances: &[SceneInstance]) -> Self {
        let mut commands = Vec::new();
        for (index, instance) in instances.iter().enumerate() {
            if instance.index_count == 0 {
                continue;
            }
            commands.push(IndirectCommand {
                index_count: instance.index_count,
                instance_count: 1,
                first_index: instance.first_index,
                vertex_offset: instance.vertex_offset,
                first_instance: index as u32,
            });
        }
        Self { commands }
    }

    /// 命令条数（一有效实例一条；空表为 0）。
    pub fn command_count(&self) -> usize {
        self.commands.len()
    }

    /// 命令流字节（可直接 `write` 进 `BufferUsage::INDIRECT` 缓冲）。
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.commands.len() * IndirectCommands::STRIDE as usize);
        for cmd in &self.commands {
            out.extend_from_slice(&cmd.index_count.to_le_bytes());
            out.extend_from_slice(&cmd.instance_count.to_le_bytes());
            out.extend_from_slice(&cmd.first_index.to_le_bytes());
            out.extend_from_slice(&cmd.vertex_offset.to_le_bytes());
            out.extend_from_slice(&cmd.first_instance.to_le_bytes());
        }
        out
    }

    /// 反解命令流（调试与「字节真能读回来」的验收用）；尾部不足一条的字节丢弃。
    pub fn parse(bytes: &[u8]) -> Vec<IndirectCommand> {
        bytes
            .chunks_exact(IndirectCommands::STRIDE as usize)
            .map(|s| IndirectCommand {
                index_count: u32::from_le_bytes(s[0..4].try_into().unwrap()),
                instance_count: u32::from_le_bytes(s[4..8].try_into().unwrap()),
                first_index: u32::from_le_bytes(s[8..12].try_into().unwrap()),
                vertex_offset: i32::from_le_bytes(s[12..16].try_into().unwrap()),
                first_instance: u32::from_le_bytes(s[16..20].try_into().unwrap()),
            })
            .collect()
    }

    /// 间接路径每帧的 draw 次数：整批一条间接命令，**非空 = 1，空 = 0**。
    ///
    /// 这是 L0 与 L1 的计数分水岭：L1 按有效实例数逐条提交，L0 不管多少块都只记一次派发。
    pub(crate) fn draw_count(instances: &[SceneInstance]) -> u32 {
        if instances.iter().any(|i| i.index_count > 0) {
            1
        } else {
            0
        }
    }
}

/// GPU 灯表容量：**直接光**最多几盏能同时进着色（`Dome` 不进这张表，它是环境项）。
///
/// 为什么是 8 而不是 2：早期只能塞「一盏平行光 + 一盏 Dome」到推送常量里，多灯场景的
/// 第二盏太阳被静默丢掉（`09_问题清单` 第 58 条）。现在整表走 UBO（`16 + 80×8 = 656 B`），
/// 每条路径按这张表逐盏累加；8 是「够用且着色器不至于膨胀成一片」的折中，
/// 超了由 [`LightTable::dropped`] 如实报数（**不静默**，规范 §29.3）。
pub const LIGHT_CAP: usize = 8;

/// 灯槽的种类码（写进 [`GpuLight::place_kind`] 的 `w`）：着色器按它选衰减式，是**唯一**解码点。
///
/// 与 `geom23_render::light::Light` 的六种一一对应，除了 `Dome`（不进直接光表，见 [`LIGHT_CAP`]）。
pub const LIGHT_KIND_DISTANT: f32 = 0.0;
/// `SphereLight`：`num / (num + d²)` 的软球形式因子（`d = r` 时正好 0.5）。
pub const LIGHT_KIND_SPHERE: f32 = 1.0;
/// `RectLight` / `DiskLight` / `CylinderLight`：`min(num / d², 1)` + 面朝向因子。
pub const LIGHT_KIND_RECT: f32 = 2.0;
pub const LIGHT_KIND_DISK: f32 = 3.0;
pub const LIGHT_KIND_CYLINDER: f32 = 4.0;

/// 一个灯槽（80 B = 5 × `vec4`，std140 布局，与 `scene.vert` 的 `Lights.items[i]` 逐字段对应）。
///
/// 为什么把「跟点无关的量」全在 CPU 侧折好：着色器每顶点要跑满整张表，逐盏再算
/// `r²`、`area/π`、`2πrh/π` 是白花；这里只留**点相关**的那几步（距离、朝向、锥）。
/// 折进来的量必须与 `geom23_render::light` 的 `Light::incident` 同式同序，
/// 否则 CPU 与 GPU 的同一盏灯会给出两个亮度（§29 第 1 条）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuLight {
    /// `xyz` = 灯位（`Distant` 存**指向光源**的单位向量 `L`，其余存 `center`）；
    /// `w` = 种类码（见 `LIGHT_KIND_*`）。
    pub place_kind: [f32; 4],
    /// `rgb` = 线性颜色（**不乘强度**，与旧推送常量的 `params.yzw` 同口径）；
    /// `a` = 有效强度（已含 `normalize` / `exposure`，即 `Light::intensity()`）。
    pub color_int: [f32; 4],
    /// `xyz` = 发射轴（世界单位向量，灯局部 `−Z`；`Distant` 与 `Sphere` 可为 0）；
    /// `w` = 衰减分子 `num`（球 = `r²`、盘 = `r²`、面 = `wh/π`、柱 = `2rh`；平行光 = 1）。
    pub axis_num: [f32; 4],
    /// `x` = 锥外角余弦、`y` = 锥内角余弦、`z` = 面光标志（1 = 要乘 `max(axis·(−L), 0)`）、
    /// `w` = 有锥标志（1 = 要乘 `smoothstep(cos_out, cos_in, axis·(−L))`）。
    pub cone_flags: [f32; 4],
    /// USD 灯输入 `inputs:diffuse` / `inputs:specular`（0..1，默认 1.0）：灯表第 5 槽。
    /// `x` = `diffuse`（收漫反射项）、`y` = `specular`（收镜面项）、`zw` 保留 0。
    /// 光栅（Vulkan SPIR-V / GLES 着色器）与光追（`gen_v2.py` 的 `L_PARAM` 槽）读同一份。
    pub diffuse_specular: [f32; 4],
}

/// 槽内偏移断言：驱动按字节偏移读，写错一位就是「灯亮在别处」。
const _: () = assert!(core::mem::size_of::<GpuLight>() == 80);
const _: () = assert!(core::mem::offset_of!(GpuLight, color_int) == 16);
const _: () = assert!(core::mem::offset_of!(GpuLight, axis_num) == 32);
const _: () = assert!(core::mem::offset_of!(GpuLight, cone_flags) == 48);
const _: () = assert!(core::mem::offset_of!(GpuLight, diffuse_specular) == 64);

/// 一帧的灯表：表头（`x` = 盏数）+ 定长灯槽。GPU 侧按它逐盏累加，CPU 侧不吃这份。
///
/// 为什么要一个结构而不是 `Vec<f32>`：`count` 与 `items` 必须同时生产、同时消费，
/// 拆成两个参数就有「传了 3 盏却只写 2 个槽」的空档。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightTable {
    items: Vec<GpuLight>,
    dropped: u32,
}

impl LightTable {
    /// 一张空表（= 这一帧没有直接光，只剩环境项）。
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            dropped: 0,
        }
    }

    /// 从一盏一盏的槽位建表：**超出 [`LIGHT_CAP`] 的部分记进 `dropped`**，不静默截断。
    pub fn from_slots(slots: &[GpuLight]) -> Self {
        let take = slots.len().min(LIGHT_CAP);
        Self {
            items: slots[..take].to_vec(),
            dropped: (slots.len() - take) as u32,
        }
    }

    /// 追加一盏；返回 `false` = 表已满（该盏记进 `dropped`）。
    pub fn push(&mut self, slot: GpuLight) -> bool {
        if self.items.len() >= LIGHT_CAP {
            self.dropped += 1;
            return false;
        }
        self.items.push(slot);
        true
    }

    /// 表里有几盏（≤ [`LIGHT_CAP`]）。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 空表（本帧没有直接光）。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 装不下的盏数（`0` = 整表都进去了）。读数行必须把它说出来。
    pub fn dropped(&self) -> u32 {
        self.dropped
    }

    /// 表里的槽位（测试与调试用）。
    pub fn items(&self) -> &[GpuLight] {
        &self.items
    }

    /// 上传字节：`16 + 80 × LIGHT_CAP`，表头 `x` = 盏数，空槽清零。
    ///
    /// 定长而不是「有多少传多少」：UBO 的尺寸在着色器里是常量（`items[8]`），
    /// 每帧给的字节数一变就要重建缓冲；空槽清零后，着色器读到的是 intensity=0 的死槽。
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = vec![0u8; Self::BYTE_SIZE];
        let count = self.items.len() as f32;
        out[0..4].copy_from_slice(&count.to_le_bytes());
        for (index, slot) in self.items.iter().enumerate() {
            let base = 16 + index * LIGHT_SLOT_BYTES;
            for (field, values) in [&slot.place_kind, &slot.color_int, &slot.axis_num, &slot.cone_flags, &slot.diffuse_specular]
                .into_iter()
                .enumerate()
            {
                for (lane, value) in values.iter().enumerate() {
                    let at = base + field * 16 + lane * 4;
                    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
        }
        out
    }

    /// 上传字节数（UBO 建缓冲与 `as_bytes` 同源）。
    pub const BYTE_SIZE: usize = 16 + LIGHT_CAP * LIGHT_SLOT_BYTES;
}

/// 单个灯槽的字节数（`5 × vec4` = 80 B，含 `diffuse_specular` 槽）。
pub const LIGHT_SLOT_BYTES: usize = 80;

/// 一份可上传的网格：三份并列数组，长度自洽由 [`Self::validate`] 检查。
#[derive(Clone, Copy, Debug)]
pub struct SceneMesh<'a> {
    /// 顶点位置（世界/模型空间，由 `mvp` 决定）。
    pub positions: &'a [[f32; 3]],
    /// 顶点法线（单位向量；CPU 侧保证，着色器不再归一化）。
    pub normals: &'a [[f32; 3]],
    /// 三角形下标（每 3 个一组）。
    pub indices: &'a [u32],
}

impl SceneMesh<'_> {
    /// 是什么：自检三份数组是否自洽。
    /// 参数：无。
    /// 返回：`Ok` 可上传；`Err(原因)` 说明哪一条不成立。
    /// 用在哪：`upload` 的第一句——下标越界在 GPU 上是读越界而不是报错。
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.positions.len() != self.normals.len() {
            return Err("位置与法线数量不一致");
        }
        if self.positions.is_empty() {
            return Err("网格一个顶点都没有");
        }
        if self.indices.is_empty() || self.indices.len() % 3 != 0 {
            return Err("下标数量必须是 3 的正整数倍");
        }
        let limit = self.positions.len() as u32;
        if self.indices.iter().any(|index| *index >= limit) {
            return Err("有下标越过了顶点表末尾");
        }
        Ok(())
    }

    /// 交错后的顶点字节（`pos.xyz, normal.xyz` 重复）。
    pub fn interleaved(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.interleaved_into(&mut bytes);
        bytes
    }

    /// 同 [`Self::interleaved`]，但写进调用方给的缓冲（先 `clear`）：**跨帧复用同一块内存**。
    ///
    /// 为什么要这一版：早期案例 一帧 13.9 万顶点 = 3.3 MB，每帧新建一块再丢，
    /// 分配器上就是白花的时间；复用之后稳态只剩 `clear + 拷`。
    pub fn interleaved_into(&self, bytes: &mut Vec<u8>) {
        bytes.clear();
        bytes.reserve(self.positions.len() * VERTEX_STRIDE as usize);
        for (position, normal) in self.positions.iter().zip(self.normals.iter()) {
            for value in position.iter().chain(normal.iter()) {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
}

/// 一块网格要塞进 arena 时的三段字节数：`(顶点段, 索引段, 总容量)`。
///
/// 顶点段按 [`VERTEX_ALIGN`] 起、索引段按 [`INDEX_ALIGN`] 起，两段之间会有对齐补白，
/// 所以容量在原量上再加 1/8 余量并抬到 256 的倍数：网格小幅长大时不必重建整块缓冲。
fn arena_plan(vertices: usize, indices: usize) -> (u64, u64, u64) {
    let vertex_bytes = vertices as u64 * VERTEX_STRIDE as u64;
    let index_bytes = indices as u64 * 4;
    let raw = vertex_bytes + index_bytes;
    let slack = raw / 8 + 256;
    let capacity = (raw + slack).div_ceil(256) * 256;
    (vertex_bytes, index_bytes, capacity)
}

/// arena 里那两段：顶点在前、索引在后，同属一块缓冲。
struct MeshArena {
    arena: BufferArena,
    vertex: ArenaSlice,
    index: ArenaSlice,
}

/// 天空 pass 的推送常量（96 B，`sky.frag.spv` 的 `Push` 块）。
///
/// 是什么：视图投影的逆（NDC → 世界）+ 两端色 + 暖调权重。
/// 用在哪：`ScenePass::record` 开完渲染通道后先画它，再画实体——天空永远在最底下，
///   且不写深度、不测深度，所以它不会和几何抢 Z。
/// 为什么逆矩阵放这里而不是回读相机：片段着色器要的是「像素 → 世界射线」，
///   只有逆 VP 能给；CPU 档 `sky::fill_soft` 用的也是同一件事（逐像素反解）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyPush {
    /// 视图投影矩阵的逆（列主序 16 个 f32）。
    pub inv_vp: [f32; 16],
    /// `rgb` = 天顶色（线性），`a` = 暖调权重（`SkyGradient::tint`）。
    pub zenith: [f32; 4],
    /// `rgb` = 地平色（线性），`a` = 未用。
    pub horizon: [f32; 4],
}

impl SkyPush {
    /// 交给 `vkCmdPushConstants` 的原始字节（`repr(C)` + `f32` 数组，无 padding）。
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: `SkyPush` 是 `repr(C)` 的纯 f32 聚合，任何位型都是合法值，长度按字节算得准。
        unsafe {
            core::slice::from_raw_parts(
                self as *const Self as *const u8,
                core::mem::size_of::<Self>(),
            )
        }
    }
}

/// 场景几何 pass：两条图形管线（实体 / 选中描边）+ 一条天空管线 + 一块网格 arena。
pub(crate) struct ScenePass {
    fns: DeviceFns,
    targets: Targets,
    /// 实体管线：剔背面、深度读写。
    solid: GraphicsPipeline,
    /// 双面实体管线：`CullMode::None`，其余状态与 [`Self::solid`] 逐字段相同。
    ///
    /// 为什么是**两条管线**而不是「实体管线开双面」：剔除是管线状态、不是推送常量，而
    /// `doubleSided` 是**材质字段**（规范 §8 / §29.2）——同一帧里可以既有单面又有双面。
    /// 逐实例换管线只是循环里多一次 `bind`；画两遍（Front 一遍 + Back 一遍）会让法线
    /// 翻不开，明暗是错的，规范明令禁止。
    solid_two: GraphicsPipeline,
    /// 选中高亮（把手）用的管线：同 shader，**剔正面 + 不写深度**。
    outline: GraphicsPipeline,
    /// 天空管线：全屏三角形、不取顶点缓冲、不测深度（只铺底色）。
    /// **可以是 `None`**（`GEOM23_SKY=0` 或建管线失败时），此时整帧退回一色清屏（地平色）。
    ///
    /// 为什么不是「建不起来就整个视口失败」：这条管线是手写 SPIR-V（`sky.vert/frag.spv`），
    /// 驱动（AMD 尤其）在 `vkCreateGraphicsPipelines` 里可能直接崩进程——连 `Err` 都拿不到。
    /// 所以留一个可关的开关：先让案例能跑，天空那一层由清屏兜着，问题单独查。
    sky: Option<GraphicsPipeline>,
    arena: Option<MeshArena>,
    vertex_count: u32,
    index_count: u32,
    /// 交错顶点的中转字节（跨帧复用，稳态一次分配都没有）。
    scratch: Vec<u8>,
    /// L0 间接命令缓冲（`BufferUsage::INDIRECT`）：命令流循环外建一次，帧内只读。
    indirect: Option<Buffer>,
    /// 间接缓冲里现存的命令条数（`draw_indexed_indirect` 的 `count`）。
    indirect_count: u32,
    /// 灯表的描述符布局（set 0：一条 `binding 0 / UniformBuffer / 顶点阶段可见`）。
    ///
    /// 为什么单独持有：它的生命期必须**长于**三条图形管线（管线布局里存的是它的句柄），
    /// 且销毁顺序是「管线 → 池/集 → 布局」。
    light_layout: DescriptorSetLayout,
    /// 灯表的描述符池与集（池里只有这一个集；集指向 [`Self::light_buffer`]）。
    light_pool: DescriptorPool,
    light_set: DescriptorSet,
    /// 灯表 UBO 本体（`LIGHT_TABLE_BYTES = 656`，每帧 [`Self::set_lights`] 原地重写）。
    light_buffer: Buffer,
}

/// 灯表 UBO 的字节数：与 [`LightTable::BYTE_SIZE`] 同源，独立成常量只为在建缓冲时不依赖实例。
pub const LIGHT_TABLE_BYTES: u64 = LightTable::BYTE_SIZE as u64;

impl ScenePass {
    /// 是什么：建写目标（退出布局固定 `TRANSFER_SRC_OPTIMAL`，见下）+ 两条图形管线。
    /// 参数：`device` 逻辑设备；`swapchain` 交换链；
    ///   `cache` 管线缓存（`Presenter` 持有，`resize` 重建时继续用它，省两次全量编译）。
    /// 返回：`Ok`；失败码原样上报。
    /// 用在哪：`Presenter::draw_scene` 的首次调用。
    ///
    /// 退出布局选 `TRANSFER_SRC_OPTIMAL` 而不是 `PRESENT_SRC_KHR`：这样同一 pass
    /// 既能上屏又能被 `copy_image_to_buffer` 读回（取证/逐像素比对），上屏前只多一条
    /// `TRANSFER_SRC → PRESENT_SRC` 的屏障（代价可忽略，见 `Presenter::draw_scene`）。
    pub(crate) fn build(
        device: &Device,
        swapchain: &Swapchain,
        cache: &PipelineCache,
    ) -> Result<Self, GpuError> {
        let extent = swapchain.info().extent;
        let targets = Targets::build(device, swapchain, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, true)?;

        // 取数：一个绑定（步长 24）、两个属性（位置@0、法线@12）。
        let bindings = [VertexBinding {
            binding: 0,
            stride: VERTEX_STRIDE,
            per_instance: false,
        }];
        let attributes = [
            VertexAttribute {
                location: 0,
                binding: 0,
                format: VK_FORMAT_R32G32B32_SFLOAT,
                offset: 0,
            },
            VertexAttribute {
                location: 1,
                binding: 0,
                format: VK_FORMAT_R32G32B32_SFLOAT,
                offset: 12,
            },
        ];
        let push = [PushConstantRange {
            stages: PUSH_STAGES,
            offset: 0,
            size: core::mem::size_of::<PushConstants>() as u32,
        }];
        // 灯表进顶点阶段的唯一一条绑定（set 0 / binding 0）。三条实体管线与天空管线的布局
        // 因此分成两种：实体带这一套，天空**不带**（它不读灯表，绑了反而多一次依赖）。
        let light_layout = match DescriptorSetLayout::create(
            device,
            &[BindingDesc::vertex(0, DescriptorKind::UniformBuffer)],
        ) {
            Ok(layout) => layout,
            Err(err) => {
                targets.destroy(device);
                return Err(err);
            }
        };
        let light_pool = match DescriptorPool::create(device, 1, &[(DescriptorKind::UniformBuffer, 1)]) {
            Ok(pool) => pool,
            Err(err) => {
                light_layout.destroy();
                targets.destroy(device);
                return Err(err);
            }
        };
        let light_set = match light_pool.allocate(&light_layout) {
            Ok(set) => set,
            Err(err) => {
                light_pool.destroy();
                light_layout.destroy();
                targets.destroy(device);
                return Err(err);
            }
        };
        let light_buffer = match Buffer::create(
            device,
            BufferDesc::new(
                LIGHT_TABLE_BYTES,
                BufferUsage::UNIFORM.union(BufferUsage::TRANSFER_DST),
                MemoryUsage::CpuToGpu,
            ),
        ) {
            Ok(buffer) => buffer,
            Err(err) => {
                light_pool.destroy();
                light_layout.destroy();
                targets.destroy(device);
                return Err(err);
            }
        };
        // 集只在建时写一次（缓冲句柄此后不变，内容每帧原地改）。
        light_set.write_buffer_as(
            0,
            light_buffer.handle(),
            0,
            LIGHT_TABLE_BYTES,
            DescriptorKind::UniformBuffer,
        );
        let light_sets = [&light_layout];
        // 两条管线只差两处状态，其余（着色器 / 取数 / 拓扑 / 附件 / 推送常量）逐字段同源——
        // 「描边怎么着色」与「球怎么着色」因此共用同一份数学，不会各自漂移。
        let desc = |cull: CullMode, depth: Option<DepthState>| GraphicsPipelineDesc {
            vertex_spv: SCENE_VERTEX_SPV,
            fragment_spv: SCENE_FRAGMENT_SPV,
            bindings: &bindings,
            attributes: &attributes,
            topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
            extent,
            cull,
            depth,
            blend: false,
            color_attachments: 1,
            samples: 1,
            push_constants: &push,
            set_layouts: &light_sets,
            pipeline_cache: Some(cache),
            render_pass: targets.render_pass(),
            subpass: 0,
        };

        // 实体：剔背面 + 深度读写。反向 Z（`11` §四）：近平面 1、远平面 0，
        // 比较算子必须是 `GREATER_OR_EQUAL`、清屏值必须是 0（最远）。写成 `LESS` 会让
        // 「更远」的片元覆盖「更近」的，画家排序一撤就露馅。
        let solid = match GraphicsPipeline::create(
            device,
            &desc(
                CullMode::Back,
                Some(DepthState {
                    write: true,
                    compare: DepthCompare::GreaterOrEqual,
                }),
            ),
        ) {
            Ok(pipeline) => pipeline,
            Err(err) => {
                targets.destroy(device);
                return Err(err);
            }
        };
        // 双面实体：只把剔除改成「不剔」，深度与着色器逐字段同 [`Self::solid`]（§29.2）。
        let solid_two = match GraphicsPipeline::create(
            device,
            &desc(
                CullMode::None,
                Some(DepthState {
                    write: true,
                    compare: DepthCompare::GreaterOrEqual,
                }),
            ),
        ) {
            Ok(pipeline) => pipeline,
            Err(err) => {
                solid.destroy();
                targets.destroy(device);
                return Err(err);
            }
        };
        // 描边：剔正面 + 只读不写深度。
        let outline = match GraphicsPipeline::create(
            device,
            &desc(
                CullMode::Front,
                Some(DepthState {
                    write: false,
                    compare: DepthCompare::GreaterOrEqual,
                }),
            ),
        ) {
            Ok(pipeline) => pipeline,
            Err(err) => {
                solid_two.destroy();
                solid.destroy();
                targets.destroy(device);
                return Err(err);
            }
        };

        // 天空：全屏三角形、双面、不测深度不写深度（先画，几何再压上来）。
        // 推送常量给**顶点**阶段（`sky.vert` 里算逆投影 × NDC），范围写「顶点|片元」以与
        // 录制时推的阶段一致；片元一句推送常量都不读（`sky.frag` 的注释说明了为什么）。
        let sky_push = [PushConstantRange {
            stages: PUSH_STAGES,
            offset: 0,
            size: core::mem::size_of::<SkyPush>() as u32,
        }];
        // 开关：**默认建**，`GEOM23_SKY=0` 关掉。曾经的「默认关」是因为手写 SPIR-V 让
        // `vkCreateGraphicsPipelines` 崩进程（`0xC0000005`），缺陷已定位并改掉——
        // **片元着色器读推送常量**是触发条件（本机 AMD 实测，最小复现是一个只有
        // 三个 `vec4` 推送成员的片元模块），所以逆投影乘法已搬到顶点阶段。
        let sky_on = std::env::var("GEOM23_SKY").ok().as_deref() != Some("0");
        let sky = if sky_on {
            match GraphicsPipeline::create(
                device,
                &GraphicsPipelineDesc {
                    vertex_spv: SKY_VERTEX_SPV,
                    fragment_spv: SKY_FRAGMENT_SPV,
                    bindings: &[],
                    attributes: &[],
                    topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
                    extent,
                    cull: CullMode::None,
                    // 深度状态**必须挂**：这个 render pass 的子通道带深度附件，
                    // `p_depth_stencil_state = NULL` 属于非法用法——AMD 驱动在
                    // `vkCreateGraphicsPipelines` 里直接 `0xC0000005` 崩进程（本机实测）。
                    // 天空要的是「不测也不写」，用 `write: false` + 反向 Z 的
                    // `GreaterOrEqual` 表达：深度缓冲清成 0（远），天空的 z 也是 0，
                    // `0 >= 0` 恒过，等于不测；不写则后面画的几何照样压上来。
                    depth: Some(DepthState {
                        write: false,
                        compare: DepthCompare::GreaterOrEqual,
                    }),
                    blend: false,
                    color_attachments: 1,
                    samples: 1,
                    push_constants: &sky_push,
                    set_layouts: &[],
                    pipeline_cache: Some(cache),
                    render_pass: targets.render_pass(),
                    subpass: 0,
                },
            ) {
                Ok(pipeline) => Some(pipeline),
                // 拿得到 `Err` 就**降级**而不是整台失败：天空缺一层，别的照画。
                Err(_) => None,
            }
        } else {
            None
        };

        Ok(Self {
            fns: *device.fns(),
            targets,
            solid,
            solid_two,
            outline,
            sky,
            arena: None,
            vertex_count: 0,
            index_count: 0,
            scratch: Vec::new(),
            indirect: None,
            indirect_count: 0,
            light_layout,
            light_pool,
            light_set,
            light_buffer,
        })
    }

    /// 是什么：把这一帧的灯表写进 UBO（整表，盏数 + 8 个槽）。
    /// 参数：`table` 灯表（`LightTable::bytes` 已定长）。
    /// 返回：`Ok`；写失败原样上报。
    /// 用在哪：`Presenter::set_lights` → `draw_scene_*` 之前，**每帧一次**。
    ///
    /// 为什么不在 `record` 里写：`record` 拿的是 `&self`（命令录制期不该等映射），
    /// 而写 UBO 要 `&mut`；分成两个入口后「这一帧的灯」在建命令前就定下来了。
    pub(crate) fn set_lights(&mut self, table: &LightTable) -> Result<(), GpuError> {
        let bytes = table.bytes();
        debug_assert_eq!(bytes.len() as u64, LIGHT_TABLE_BYTES);
        self.light_buffer.write(0, &bytes)
    }

    /// 是什么：把一份网格灌进 arena 的两段。**段够长就原地写**，只有装不下才整块重建。
    /// 参数：`device` 逻辑设备；`mesh` 网格（先过 [`SceneMesh::validate`]）。
    /// 返回：`Ok`；网格不自洽或建缓冲失败时给原因。
    /// 用在哪：`Presenter::draw_scene`（每帧一次）。
    ///
    /// 为什么复用：每帧新建几 MB 再销毁，等于把帧率钉在分配器上（实测 20 fps 时约
    /// 320 MB/s 的建/毁/拷）。复用后稳态只剩一次 `memcpy`，缓冲句柄不变。
    pub(crate) fn upload(&mut self, device: &Device, mesh: &SceneMesh<'_>) -> Result<(), GpuError> {
        mesh.validate().map_err(GpuError::Unsupported)?;
        let (vertex_bytes, index_bytes, capacity) = arena_plan(mesh.positions.len(), mesh.indices.len());
        let fits = self
            .arena
            .as_ref()
            .map(|mesh| mesh.vertex.size() >= vertex_bytes && mesh.index.size() >= index_bytes)
            .unwrap_or(false);
        if fits {
            // 字段级借用：`self.scratch` 与 `self.arena` 是两个字段，互不冲突。
            mesh.interleaved_into(&mut self.scratch);
            let arena = self.arena.as_mut().expect("上面刚保证非空");
            arena.arena.write(arena.vertex, &self.scratch)?;
            arena.arena.write(arena.index, mesh.indices)?;
            self.vertex_count = mesh.positions.len() as u32;
            self.index_count = mesh.indices.len() as u32;
            return Ok(());
        }
        // 一遍分配：顶点与索引共用一块 `VkBuffer`，用途位取并集。
        let usage = BufferUsage::VERTEX
            .union(BufferUsage::INDEX)
            .union(BufferUsage::TRANSFER_DST);
        let mut arena = BufferArena::new(device, capacity, usage, MemoryUsage::CpuToGpu)?;
        let vertex = arena
            .alloc(vertex_bytes, VERTEX_ALIGN)
            .ok_or(GpuError::Unsupported("arena 切不出顶点段"))?;
        let index = arena
            .alloc(index_bytes, INDEX_ALIGN)
            .ok_or(GpuError::Unsupported("arena 切不出索引段"))?;
        mesh.interleaved_into(&mut self.scratch);
        arena.write(vertex, &self.scratch)?;
        arena.write(index, mesh.indices)?;
        // 走到这里说明调用方已经等过上一帧的围栏，旧块没人再用了。
        if let Some(old) = self.arena.take() {
            old.arena.destroy();
        }
        self.vertex_count = mesh.positions.len() as u32;
        self.index_count = mesh.indices.len() as u32;
        self.arena = Some(MeshArena {
            arena,
            vertex,
            index,
        });
        Ok(())
    }

    /// 只把若干脏块的顶点/索引区间写进已有 arena（台账 #19 增量上传）。
    ///
    /// 返回 `Ok(true)` 表示区间已写入；`Ok(false)` 表示 arena 还没建或容量
    /// 不够（首帧 / 块长度变化导致布局平移），调用方必须回退到整份
    /// [`ScenePass::upload`]。区间合法性（不越段、不越交错缓冲）在这里
    /// 再挡一次，因为上层的块版本账只在「布局不变」时才给区间。
    pub(crate) fn upload_ranges(
        &mut self,
        device: &Device,
        mesh: &SceneMesh<'_>,
        ranges: &[DirtyRange],
    ) -> Result<bool, GpuError> {
        let fits = self
            .arena
            .as_ref()
            .map(|arena| {
                let (vertex_bytes, index_bytes, _) =
                    arena_plan(mesh.positions.len(), mesh.indices.len());
                arena.vertex.size() >= vertex_bytes && arena.index.size() >= index_bytes
            })
            .unwrap_or(false);
        if !fits {
            return Ok(false);
        }

        // 顶点仍是整份交错（CPU 侧摊平省不掉），但只把脏区间拷进 GPU 段。
        mesh.interleaved_into(&mut self.scratch);
        let arena = self
            .arena
            .as_mut()
            .expect("fits 检查通过后 arena 必然存在");

        for range in ranges {
            if range.vertex_bytes > 0 {
                let start = range.vertex_offset as usize;
                let end = start.saturating_add(range.vertex_bytes as usize);
                if end > self.scratch.len() {
                    return Err(GpuError::Unsupported(
                        "脏顶点区间超出交错顶点缓冲（块布局可能已变，应整份重灌）",
                    ));
                }
                arena.arena.write_at(
                    arena.vertex,
                    range.vertex_offset,
                    &self.scratch[start..end],
                )?;
            }
            if range.index_bytes > 0 {
                let start = (range.index_offset / 4) as usize;
                let count = (range.index_bytes / 4) as usize;
                let end = start.saturating_add(count);
                if end > mesh.indices.len() {
                    return Err(GpuError::Unsupported(
                        "脏索引区间超出索引表（块布局可能已变，应整份重灌）",
                    ));
                }
                arena.arena.write_at(
                    arena.index,
                    range.index_offset,
                    &mesh.indices[start..end],
                )?;
            }
        }
        // device 与 upload 同形（当前 arena 为 CPU 可见内存，write 直接映射）。
        let _ = device;
        Ok(true)
    }

    /// 是什么：往命令缓冲里录「清 + 叠加层 + N 个实例」一段（不含 begin/end、不含提交）。
    /// 参数：`cmd` 命令缓冲；`image_index` 本帧图像下标；`clear` 清色；`instances` 实例表；
    ///   `overlays` 叠加层（选中高亮/把手，用描边管线画，先于实例——被挡住的半圈由深度测试消掉）。
    /// 返回：无（下标越界或未上传网格时不录任何命令）。
    /// 用在哪：`Presenter::draw_scene`。
    pub(crate) fn record(
        &self,
        cmd: &CommandBuffer,
        image_index: u32,
        clear: [f32; 4],
        instances: &[SceneInstance],
        overlays: &[SceneInstance],
        sky: Option<&SkyPush>,
    ) {
        let (Some(framebuffer), Some(mesh)) = (self.targets.framebuffer(image_index), self.arena.as_ref())
        else {
            return;
        };
        self.targets.begin(cmd, framebuffer, clear);
        if let Some(sky) = sky {
            self.record_sky(cmd, sky);
        }
        // 两段同属一块缓冲：绑一次缓冲、各带自己的偏移。
        cmd.bind_vertex_buffer(mesh.arena.handle(), mesh.vertex.offset());
        cmd.bind_index_buffer(mesh.arena.handle(), mesh.index.offset());
        // 先画叠加层：它只写颜色、不写深度，先画就能让实体把「球前面那半圈」盖掉。
        if !overlays.is_empty() {
            self.bind(cmd, &self.outline);
            self.bind_lights(cmd, &self.outline);
            for instance in overlays {
                if instance.index_count == 0 {
                    continue;
                }
                cmd.push_constants(self.outline.layout(), PUSH_STAGES, 0, instance.push.as_bytes());
                cmd.draw_indexed(instance.index_count, instance.first_index, instance.vertex_offset);
            }
        }
        // 实体：逐实例按材质选管线——`two_sided` 走不剔的那条，其余走剔背面。
        // 只在**换类**时 `bind`：同一批材质通常连着好几件，每件都绑一次等于白写命令。
        let mut bound_two: Option<bool> = None;
        for instance in instances {
            if instance.index_count == 0 {
                continue;
            }
            if bound_two != Some(instance.two_sided) {
                let pipe = if instance.two_sided {
                    &self.solid_two
                } else {
                    &self.solid
                };
                self.bind(cmd, pipe);
                self.bind_lights(cmd, pipe);
                bound_two = Some(instance.two_sided);
            }
            let pipe = if instance.two_sided {
                &self.solid_two
            } else {
                &self.solid
            };
            cmd.push_constants(pipe.layout(), PUSH_STAGES, 0, instance.push.as_bytes());
            cmd.draw_indexed(instance.index_count, instance.first_index, instance.vertex_offset);
        }
        self.targets.end(cmd);
    }

    /// 是什么：把实例表编成 L0 间接命令流并灌进 `INDIRECT` 缓冲（容量够就原地重写）。
    /// 参数：`device`；`instances` 实例表。
    /// 返回：`Ok`；建缓冲失败原样上报。
    /// 用在哪：间接派发分支，`record_indirect` 之前调一次。
    ///
    /// 现状（#6 落地中段）：命令流（画哪些块、各多大一段索引）已进缓冲；**逐实例的模型 / 配色
    /// 通道还没绑成 instanced 源**——着色器目前仍从推送常量取每实例数据。等实例缓冲 + 图形段
    /// 描述符 + 顶点 SPV 重生在真机上验过，这条间接通路才出图。在此之前 `record_indirect` 不进
    /// 活动路径，L1 `record` 仍是兜底档。
    pub(crate) fn upload_indirect(
        &mut self,
        device: &Device,
        instances: &[SceneInstance],
    ) -> Result<(), GpuError> {
        let cmds = IndirectCommands::from_scene(instances);
        let bytes = cmds.bytes();
        self.indirect_count = cmds.command_count() as u32;
        let fits = self
            .indirect
            .as_ref()
            .map(|buffer| buffer.size() >= bytes.len() as u64)
            .unwrap_or(false);
        if fits {
            let buffer = self.indirect.as_mut().expect("上面刚保证非空");
            if !bytes.is_empty() {
                buffer.write(0, &bytes)?;
            }
            return Ok(());
        }
        let usage = BufferUsage::INDIRECT.union(BufferUsage::TRANSFER_DST);
        let mut buffer = Buffer::create(
            device,
            BufferDesc::new(bytes.len().max(256) as u64, usage, MemoryUsage::CpuToGpu),
        )?;
        if !bytes.is_empty() {
            buffer.write(0, &bytes)?;
        }
        if let Some(old) = self.indirect.take() {
            old.destroy();
        }
        self.indirect = Some(buffer);
        Ok(())
    }

    /// 是什么：录 L0 间接派发一段——绑共享网格 → 叠加层走 L1 → 实体一条 `draw_indexed_indirect`
    /// 画完全部块（不再逐实例 `push_constants + draw_indexed`）。
    /// 参数：`cmd`；`image_index`；`clear` 清色；`overlays` 叠加层。
    /// 返回：无（无网格 / 无间接缓冲时不录任何命令）。
    /// 用在哪：`Presenter` 的间接派发分支。
    pub(crate) fn record_indirect(
        &self,
        cmd: &CommandBuffer,
        image_index: u32,
        clear: [f32; 4],
        overlays: &[SceneInstance],
        sky: Option<&SkyPush>,
    ) {
        let (Some(framebuffer), Some(mesh), Some(indirect)) = (
            self.targets.framebuffer(image_index),
            self.arena.as_ref(),
            self.indirect.as_ref(),
        ) else {
            return;
        };
        self.targets.begin(cmd, framebuffer, clear);
        if let Some(sky) = sky {
            self.record_sky(cmd, sky);
        }
        // 两段同属一块缓冲：绑一次缓冲、各带自己的偏移。
        cmd.bind_vertex_buffer(mesh.arena.handle(), mesh.vertex.offset());
        cmd.bind_index_buffer(mesh.arena.handle(), mesh.index.offset());
        // 叠加层（选中/把手）量小，仍走 L1 逐实例；实例通道接入后再统一切间接。
        if !overlays.is_empty() {
            self.bind(cmd, &self.outline);
            self.bind_lights(cmd, &self.outline);
            for instance in overlays {
                if instance.index_count == 0 {
                    continue;
                }
                cmd.push_constants(self.outline.layout(), PUSH_STAGES, 0, instance.push.as_bytes());
                cmd.draw_indexed(instance.index_count, instance.first_index, instance.vertex_offset);
            }
        }
        self.bind(cmd, &self.solid);
        self.bind_lights(cmd, &self.solid);
        if self.indirect_count > 0 {
            // 整批一条间接命令：`count` 条 × 20 B，一次派发画完所有块。
            cmd.draw_indexed_indirect(
                indirect.handle(),
                0,
                self.indirect_count,
                IndirectCommands::STRIDE,
            );
        }
        self.targets.end(cmd);
    }

    /// 是什么：在**已开的**渲染通道里先铺一层天空渐变（全屏三角形，3 个顶点，不取缓冲）。
    /// 参数：`cmd` 录制中的命令缓冲；`sky` 逆 VP + 两端色。
    /// 返回：无。
    /// 用在哪：`record` / `record_indirect` / `record_clear` 三条路径的 `targets.begin` 之后。
    /// 为什么必须先画：它不写深度、只写颜色；后画的实体带深度测试，正序天然覆盖在上面。
    fn record_sky(&self, cmd: &CommandBuffer, sky: &SkyPush) {
        // 没有天空管线（被开关关掉 / 建失败）就什么都不画：清色继续当底色，
        // 画面不会因此花掉，只是少了渐变。
        let Some(pipe) = self.sky.as_ref() else {
            return;
        };
        self.bind(cmd, pipe);
        cmd.push_constants(
            pipe.layout(),
            PUSH_STAGES,
            0,
            sky.as_bytes(),
        );
        // SAFETY: 命令缓冲在录制中、正处于渲染通道内，管线由本结构持有；顶点全在着色器里生成。
        unsafe {
            (self.fns.cmd_draw)(cmd.handle(), 3, 1, 0, 0);
        }
    }

    /// 绑灯表（set 0 / binding 0）到**这条管线**的布局上。
    ///
    /// 为什么不放进 [`Self::bind`]：天空管线的布局是零个 set（它不读灯表），
    /// 往它上面绑描述符集是非法用法；所以只有读灯表的三条实体管线各绑一次。
    fn bind_lights(&self, cmd: &CommandBuffer, pipeline: &GraphicsPipeline) {
        cmd.bind_descriptor_set_graphics(pipeline.layout(), self.light_set.handle());
    }

    /// 绑一条图形管线（`vkCmdBindPipeline` 的唯一出口，避免两处写错绑定点的拿错）。
    fn bind(&self, cmd: &CommandBuffer, pipeline: &GraphicsPipeline) {        // SAFETY: 命令缓冲在录制中且处于上面开的渲染通道内；管线由本结构持有。
        unsafe {
            (self.fns.cmd_bind_pipeline)(
                cmd.handle(),
                GraphicsPipeline::bind_point(),
                pipeline.handle(),
            );
        }
    }

    /// 是什么：只清屏不画几何（空场景 / 换场景的过渡帧）。
    /// 参数：`cmd`；`image_index`；`clear` 清色。
    /// 返回：无（下标越界不录任何命令）。
    /// 用在哪：`Presenter::draw_scene_inner` 的 `instances.is_empty()` 分支。
    pub(crate) fn record_clear(
        &self,
        cmd: &CommandBuffer,
        image_index: u32,
        clear: [f32; 4],
        sky: Option<&SkyPush>,
    ) {
        let Some(framebuffer) = self.targets.framebuffer(image_index) else {
            return;
        };
        self.targets.begin(cmd, framebuffer, clear);
        // 空场景也要有天空：这一帧没有几何，但底色不能因此从「渐变」跳回「纯色」。
        if let Some(sky) = sky {
            self.record_sky(cmd, sky);
        }
        self.targets.end(cmd);
    }

    /// 渲染通道退出布局（上屏前要从它转到 `PRESENT_SRC_KHR`）。
    pub(crate) fn final_layout(&self) -> i32 {
        self.targets.final_layout()
    }

    /// 逆创建顺序销毁：网格 arena → 间接命令缓冲 → 管线（各含 layout 与模块）→ 灯表的集/池/布局/缓冲 → 写目标。
    pub(crate) fn destroy(mut self, device: &Device) {
        if let Some(mesh) = self.arena.take() {
            mesh.arena.destroy();
        }
        if let Some(indirect) = self.indirect.take() {
            indirect.destroy();
        }
        if let Some(pipe) = self.sky.take() {
            pipe.destroy();
        }
        self.outline.destroy();
        self.solid.destroy();
        self.solid_two.destroy();
        // 灯表：管线先死（它们引用布局），然后集随池一起销毁，最后布局与缓冲。
        self.light_pool.destroy();
        self.light_layout.destroy();
        self.light_buffer.destroy();
        self.targets.destroy(device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_mesh() -> ([[f32; 3]; 3], [[f32; 3]; 3], [u32; 3]) {
        (
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [[0.0, 0.0, 1.0]; 3],
            [0, 1, 2],
        )
    }

    /// 灯槽 80 B、表头 16 B、整表定长：这些数是 `scene.vert` 里 `Lights` 块的字节口径。
    #[test]
    fn light_table_bytes_are_the_shader_block() {
        let slot = GpuLight {
            place_kind: [1.0, 2.0, 3.0, LIGHT_KIND_SPHERE],
            color_int: [0.25, 0.5, 0.75, 2.0],
            axis_num: [0.0, -1.0, 0.0, 4.0],
            cone_flags: [0.5, 0.9, 0.0, 0.0],
            diffuse_specular: [1.0, 1.0, 0.0, 0.0],
        };
        let table = LightTable::from_slots(&[slot]);
        let bytes = table.bytes();
        assert_eq!(bytes.len(), LightTable::BYTE_SIZE);
        assert_eq!(LightTable::BYTE_SIZE, 16 + LIGHT_SLOT_BYTES * LIGHT_CAP);
        // 表头：盏数写成 f32。
        assert_eq!(&bytes[0..4], &1.0f32.to_le_bytes());
        // 第 0 槽：place_kind 16..32、color_int 32..48、axis_num 48..64、cone 64..80、
        // diffuse_specular 80..96（第 5 个 vec4，USD `inputs:diffuse`/`inputs:specular`）。
        assert_eq!(&bytes[16..20], &1.0f32.to_le_bytes());
        assert_eq!(&bytes[28..32], &LIGHT_KIND_SPHERE.to_le_bytes());
        assert_eq!(&bytes[32..36], &0.25f32.to_le_bytes());
        assert_eq!(&bytes[44..48], &2.0f32.to_le_bytes());
        assert_eq!(&bytes[60..64], &4.0f32.to_le_bytes());
        assert_eq!(&bytes[64..68], &0.5f32.to_le_bytes());
        // 空槽全零：着色器读到 intensity = 0 的死槽，不贡献任何亮度。
        assert_eq!(&bytes[80..84], &1.0f32.to_le_bytes());
        assert_eq!(bytes[96..].iter().filter(|b| **b != 0).count(), 0, "槽 1..7 全零（灯槽 80 B，槽 1 从 96 起）");
    }

    /// 超上限**不许静默截断**（规范 §29.3）：进表的盏数封顶，剩下的记进 `dropped`。
    #[test]
    fn light_table_caps_loudly_instead_of_dropping_silently() {
        let slot = GpuLight {
            place_kind: [0.0, 1.0, 0.0, LIGHT_KIND_DISTANT],
            color_int: [1.0, 1.0, 1.0, 1.0],
            axis_num: [0.0, 0.0, 0.0, 1.0],
            cone_flags: [0.0, 0.0, 0.0, 0.0],
            diffuse_specular: [1.0, 1.0, 0.0, 0.0],
        };
        let many = vec![slot; LIGHT_CAP + 3];
        let table = LightTable::from_slots(&many);
        assert_eq!(table.len(), LIGHT_CAP, "进表的最多 LIGHT_CAP 盏");
        assert_eq!(table.dropped(), 3, "装不下的必须报数");
        assert_eq!(table.bytes()[0..4], 8.0f32.to_le_bytes());

        // 逐个 push 与整批给是同一个口径。
        let mut one_by_one = LightTable::new();
        for _ in 0..(LIGHT_CAP + 3) {
            one_by_one.push(slot);
        }
        assert_eq!(one_by_one.len(), table.len());
        assert_eq!(one_by_one.dropped(), table.dropped());
        assert_eq!(one_by_one.bytes(), table.bytes());

        // 空表：盏数 0、字节全零，不是「一盏黑灯」。
        let empty = LightTable::new();
        assert!(empty.is_empty());
        assert_eq!(empty.dropped(), 0);
        assert!(empty.bytes().iter().all(|b| *b == 0));
    }

    /// 推送常量必须是 256 字节、字段偏移 0/64/80/96/112/128/144/160/176/192/208/224/240——这些数
    /// 是着色器的字节口径。
    /// deepseek发现问题-20161215：问题 3，新增 `model` / `nmat` 各三行，144 → 240。
    /// `2026-12-16`：环境项改成分半球两色，末尾加 `sky` 一个 vec4。
    #[test]
    fn push_constants_layout_matches_the_shader() {
        use core::mem::{align_of, size_of};
        assert_eq!(size_of::<PushConstants>(), 256);
        assert_eq!(align_of::<PushConstants>(), 4);
        assert_eq!(core::mem::offset_of!(PushConstants, mvp), 0);
        assert_eq!(core::mem::offset_of!(PushConstants, light), 64);
        assert_eq!(core::mem::offset_of!(PushConstants, base), 80);
        assert_eq!(core::mem::offset_of!(PushConstants, params), 96);
        assert_eq!(core::mem::offset_of!(PushConstants, extra), 112);
        // 第 6 个 vec4：浮动位移的 t / 振幅 / 相位 / 角速度。
        assert_eq!(core::mem::offset_of!(PushConstants, anim), 128);
        // 第 7–9 个 vec4：模型矩阵三行（平移在 `.w`）。
        assert_eq!(core::mem::offset_of!(PushConstants, model), 144);
        // 第 10–12 个 vec4：逆转置法线矩阵三行（`.w` 运天顶色）。
        assert_eq!(core::mem::offset_of!(PushConstants, nmat), 192);
        // 第 13 个 vec4：地平色 + 方向色开关。
        assert_eq!(core::mem::offset_of!(PushConstants, sky), 240);
    }

    /// `as_bytes` 的长度必须与 `size_of` 一致，且逐字节能对上第一个字段。
    #[test]
    fn push_constants_bytes_are_the_struct_bytes() {
        let push = PushConstants {
            mvp: core::array::from_fn(|i| i as f32),
            light: [0.0, 0.0, 1.0, 0.75],
            base: [1.0, 0.5, 0.25, 1.0],
            params: [0.16, 0.0, 0.0, 0.0],
            extra: [0.0, 0.0, 0.0, 0.0],
            anim: [1.5, 0.4, 2.0, 1.1],
            model: [[1.0, 0.0, 0.0, 2.5], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 1.0, 4.0]],
            nmat: [[0.5, 0.0, 0.0, 0.0], [0.0, 0.25, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            sky: [0.0, 0.0, 0.0, 0.0],
        };
        let bytes = push.as_bytes();
        assert_eq!(bytes.len(), 256);
        assert_eq!(&bytes[0..4], &0.0f32.to_le_bytes());
        assert_eq!(&bytes[4..8], &1.0f32.to_le_bytes());
        // 64 字节处是 light，最后一个字是 w。
        assert_eq!(&bytes[76..80], &0.75f32.to_le_bytes());
        // 128 字节处是 anim，前三字是 t / 振幅 / 相位。
        assert_eq!(&bytes[128..132], &1.5f32.to_le_bytes());
        assert_eq!(&bytes[132..136], &0.4f32.to_le_bytes());
        assert_eq!(&bytes[136..140], &2.0f32.to_le_bytes());
        // 144 字节处是 model 第 0 行，最后一个字是平移 x；192 字节处是 nmat 第 0 行。
        assert_eq!(&bytes[156..160], &2.5f32.to_le_bytes());
        assert_eq!(&bytes[192..196], &0.5f32.to_le_bytes());
    }

    /// 顶点交错：每个顶点 24 字节，先位置三字、再法线三字。
    #[test]
    fn interleaved_vertices_are_twenty_four_bytes_each() {
        let (positions, normals, _) = tiny_mesh();
        let mesh = SceneMesh {
            positions: &positions,
            normals: &normals,
            indices: &[0, 1, 2],
        };
        let bytes = mesh.interleaved();
        assert_eq!(bytes.len(), 3 * VERTEX_STRIDE as usize);
        assert_eq!(&bytes[0..4], &0.0f32.to_le_bytes());
        assert_eq!(&bytes[12..16], &0.0f32.to_le_bytes());
        assert_eq!(&bytes[20..24], &1.0f32.to_le_bytes());
    }

    /// 校验拦三类错误：数量不等、下标越界、下标不是 3 的倍数。
    #[test]
    fn validate_catches_broken_meshes() {
        let (positions, normals, indices) = tiny_mesh();
        let good = SceneMesh {
            positions: &positions,
            normals: &normals[..2],
            indices: &indices,
        };
        assert!(good.validate().is_err(), "位置与法线数量不等必须拦");
        let good = SceneMesh {
            positions: &positions,
            normals: &normals,
            indices: &[0, 1, 9],
        };
        assert!(good.validate().is_err(), "下标越界必须拦");
        let good = SceneMesh {
            positions: &positions,
            normals: &normals,
            indices: &[0, 1],
        };
        assert!(good.validate().is_err(), "下标数不是 3 的倍数必须拦");
        let good = SceneMesh {
            positions: &positions,
            normals: &normals,
            indices: &indices,
        };
        assert!(good.validate().is_ok());
    }

    /// arena 的三段账必须自洽：两段长度都是对齐的整数倍，对齐补白之后的总量装得进容量。
    ///
    /// 这条错了的表现不是「报错」而是**索引读到顶点数据或越界**——`vkCmdBindIndexBuffer`
    /// 只查「偏移是不是 4 的倍数」，越界要到校验层才出声。
    #[test]
    fn arena_plan_fits_after_alignment_padding() {
        for &(vertices, indices) in &[(3usize, 3usize), (561, 3072), (138_912, 824_112), (1, 3)] {
            let (vertex_bytes, index_bytes, capacity) = arena_plan(vertices, indices);
            assert_eq!(vertex_bytes % 4, 0);
            assert_eq!(index_bytes % 4, 0);
            let padded = vertex_bytes.div_ceil(VERTEX_ALIGN) * VERTEX_ALIGN + index_bytes;
            assert!(
                padded <= capacity,
                "顶点 {vertices} / 索引 {indices}：对齐后要 {padded} 字节，容量只有 {capacity}"
            );
            assert_eq!(capacity % 256, 0, "容量要对齐到 256，否则 arena 会白抬一次");
        }
    }

    fn zero_push() -> PushConstants {
        PushConstants {
            mvp: [0.0; 16],
            light: [0.0; 4],
            base: [0.0; 4],
            params: [0.0; 4],
            extra: [0.0; 4],
            anim: [0.0; 4],
            model: [[0.0; 4]; 3],
            nmat: [[0.0; 4]; 3],
            sky: [0.0; 4],
        }
    }

    fn instance(index_count: u32, first_index: u32, vertex_offset: i32) -> SceneInstance {
        SceneInstance {
            push: zero_push(),
            first_index,
            index_count,
            vertex_offset,
            two_sided: false,
            specular_color: [0.5; 3],
        }
    }

    /// 245 块的场景：命令流 245 条 × 20 B，字节能反解回来，字段逐一对上。
    #[test]
    fn indirect_stream_count_bytes_and_roundtrip_match_blocks() {
        const BLOCKS: usize = 245;
        let instances: Vec<SceneInstance> = (0..BLOCKS)
            .map(|k| instance(3072, k as u32, 0))
            .collect();
        let cmds = IndirectCommands::from_scene(&instances);
        assert_eq!(cmds.command_count(), BLOCKS);
        let bytes = cmds.bytes();
        assert_eq!(bytes.len(), BLOCKS * IndirectCommands::STRIDE as usize);
        let parsed = IndirectCommands::parse(&bytes);
        assert_eq!(parsed, cmds.commands);
        for (k, cmd) in parsed.iter().enumerate() {
            assert_eq!(cmd.index_count, 3072);
            assert_eq!(cmd.instance_count, 1);
            assert_eq!(cmd.first_index, k as u32);
            assert_eq!(cmd.vertex_offset, 0);
            assert_eq!(cmd.first_instance, k as u32);
        }
    }

    /// `index_count == 0` 的空块不产生命令；间接路径非空记 1、全空记 0。
    #[test]
    fn indirect_empty_blocks_are_skipped_and_draw_count_split() {
        let mixed = vec![instance(0, 0, 0), instance(3072, 1, 0), instance(0, 2, 0)];
        let cmds = IndirectCommands::from_scene(&mixed);
        assert_eq!(cmds.command_count(), 1);
        assert_eq!(cmds.commands[0].first_instance, 1);
        assert_eq!(IndirectCommands::draw_count(&mixed), 1);

        let all_empty = vec![instance(0, 0, 0), instance(0, 1, 0)];
        let cmds_empty = IndirectCommands::from_scene(&all_empty);
        assert_eq!(cmds_empty.command_count(), 0);
        assert_eq!(IndirectCommands::draw_count(&all_empty), 0);
        assert!(IndirectCommands::parse(&[]).is_empty());
    }

    /// L1 vs L0 的计数分水岭：245 块在直接路径提交 245 次，间接路径整批只记 1 次派发。
    #[test]
    fn direct_submits_245_but_indirect_submits_one() {
        const BLOCKS: usize = 245;
        let instances: Vec<SceneInstance> = (0..BLOCKS)
            .map(|k| instance(3072, k as u32, 0))
            .collect();
        // L1：按有效实例数逐条 `draw_indexed`。
        let direct_draws = instances.iter().filter(|i| i.index_count > 0).count() as u32;
        // L0：整批一条 `draw_indexed_indirect`。
        let indirect_draws = IndirectCommands::draw_count(&instances);
        assert_eq!(direct_draws, BLOCKS as u32);
        assert_eq!(indirect_draws, 1);
        assert_ne!(direct_draws, indirect_draws);
    }
}
