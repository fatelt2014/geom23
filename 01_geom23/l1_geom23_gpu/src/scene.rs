// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：场景几何 pass——顶点/索引缓冲 + 推送常量 + 手写 scene.vert/frag 的索引绘制。
//! 参数和返回：`ScenePass::build` 建管线；`upload` 灌网格；`record` 每帧录一段；`destroy` 收。
//! 一般用法：GPU 档画真场景取代「冒烟三角形」；一批实例 = 一次 bind + N 次 `push_constants + draw_indexed`。
//! 用在案例：3D 案例 的 GPU 档（`03_product/renderer/viewport` 的 `geom23_viewport::GpuViewport` 调）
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

use crate::GpuError;
use crate::buffer::{ArenaSlice, Buffer, BufferArena, BufferDesc, BufferUsage, MemoryUsage};
use crate::command::{CommandBuffer, CommandPool};
use crate::descriptor::{BindingDesc, DescriptorKind, DescriptorPool, DescriptorSet, DescriptorSetLayout};
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_ACCESS_SHADER_READ_BIT, VK_ACCESS_TRANSFER_WRITE_BIT, VK_FORMAT_R32G32_SFLOAT,
  VK_FORMAT_R32G32B32_SFLOAT, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
  VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, VK_IMAGE_LAYOUT_UNDEFINED, VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
  VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
  VK_SHADER_STAGE_FRAGMENT_BIT, VK_SHADER_STAGE_VERTEX_BIT,
};
use crate::pipeline::{
  CullMode, DepthCompare, DepthState, GraphicsPipeline, GraphicsPipelineDesc, PipelineCache, PushConstantRange,
  VertexInputAttribute, VertexBinding,
};
use crate::shader::{SCENE_FRAGMENT_SPV, SCENE_VERTEX_SPV, SKY_FRAGMENT_SPV, SKY_VERTEX_SPV};
use crate::swapchain::Swapchain;
use crate::sync::{Fence, MAX_FRAMES_IN_FLIGHT};
use crate::targets::Targets;
use crate::texture::{
  AddressMode, Filter, Format, Sampler, SamplerDesc, Texture, TextureDesc, TextureUsage, TextureView, descriptorImage,
};

/// 一个顶点在缓冲里的字节步长：`vec3 位置 + vec3 法线 + vec2 UV`（8 个 f32 紧挨）。
pub const VERTEX_STRIDE: u32 = 32;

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
  /// 模型 × 视图 × 投影，**列主序** 16 个 f32（与 `geom23::core::Mat4::cols` 同布局）。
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
  // - 作用：天空项 a 的**唯一编码点**
  // - 参数：（bool，directional：布尔）；（bool，twoSided：布尔）
  // - 返回：（f32，数值结果）
  // - 常见使用方法：`scene::skyFlag(directional, twoSided)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn skyFlag(directional: bool, twoSided: bool) -> f32 {
    Self::skyFlagWithSpec(directional, twoSided, false)
  }

  // - 作用：三位编码
  // - 参数：（bool，directional：布尔）；（bool，twoSided：布尔）；（bool，specularWorkflow：布尔）
  // - 返回：（f32，数值结果）
  // - 常见使用方法：`scene::skyFlagWithSpec(directional, twoSided, specularWorkflow)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn skyFlagWithSpec(directional: bool, twoSided: bool, specularWorkflow: bool) -> f32 {
    Self::skyFlagFull(directional, twoSided, specularWorkflow, 0, false)
  }

  // - 作用：完整标志编码（方向 / 双面 / 镜面工作流 / 贴图包裹码 / 原始基色模式）
  // - 参数：（bool，directional）；（bool，twoSided）；（bool，specularWorkflow）；（u8，wrapCode：wrapU + 4·wrapV）；（bool，rawMode：内置视口旧基色通路）
  // - 返回：（f32，数值结果）
  // - 常见使用方法：`scene::skyFlagFull(dir, two, spec, wrap, false)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn skyFlagFull(directional: bool, twoSided: bool, specularWorkflow: bool, wrapCode: u8, rawMode: bool) -> f32 {
    (directional as u32
      + 2 * (twoSided as u32)
      + 4 * (specularWorkflow as u32)
      + 8 * ((wrapCode & 0x0f) as u32)
      + if rawMode { 128 } else { 0 }) as f32
  }

  // - 作用：字节视图
  // - 参数：（&self，入参）
  // - 返回：（&[u8]，借用结果）
  // - 常见使用方法：`PushConstants::as_bytes()`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
    pub fn as_bytes(&self) -> &[u8] {
    // SAFETY: `PushConstants` 是 `#[repr(C)]` 的纯 f32 聚合，无填充、无指针、无别名问题；
    // 返回的切片借用 `self`，生命周期不会超过它。
    unsafe { core::slice::from_raw_parts((self as *const Self).cast::<u8>(), core::mem::size_of::<Self>()) }
  }
}

/// 一个实例（一次 `draw_indexed`）的绘制参数 + 它在共享网格里的区间。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneInstance {
  /// 推送常量（MVP / 光照 / 基色 / 环境光）。
  pub push: PushConstants,
  /// 从索引缓冲第几个下标开始（下标单位）。
  pub firstIndex: u32,
  /// 画几个下标（必须是 3 的倍数）。
  pub index_count: u32,
  /// 加在每个下标上的顶点基址（顶点单位）。
  pub vertexOffset: i32,
  /// 这件要不要走**双面**管线（USD `doubleSided`，规范 §27.3 / §29.2）。
  ///
  /// 与 `push.sky[3]` 的整数位是**同一件事的两种表达**：这个布尔选管线（剔 / 不剔），
  /// 那个位告诉顶点着色器「法线按 `n·(eye−p) < 0` 翻转」。两处必须同一个来源
  /// （`SurfaceParams::double_sided`），只改一处＝一面画得出来、明暗不对。
  pub twoSided: bool,
  /// 材质 `inputs:specularColor`（线性 0–1，缺省 `[0.5; 3]`，规范 §8）。
  ///
  /// 镜面工作流下 `F0 = 0.08·s`（`brdf::f0_of`）是逐通道的，必须随实例走；Vulkan 档的
  /// `PushConstants` 已经 256 字节封顶、塞不进第四个分量，GLES 档没有推送常量限制，
  /// 所以放在实例上，由 GLES 场景程序填自己的 `u_spec.rgb`。**不改** `PushConstants` 布局：
  /// 它的 256 字节与着色器偏移被 `push_constants_layout_matches_the_shader` 钉死。
  pub specular_color: [f32; 3],
  /// 用 `Presenter::set_textures` 表的第几张（**0 = 默认白**，未贴图实例填 0）。
  /// 越界按 0 处理，不 panic。
  pub texture: u32,
  /// USD `inputs:emissiveColor × inputs:emissiveStrength`：`rgb` 自发光色（线性），
  /// `a` 强度（0 = 不发光）。
  ///
  /// 为什么单独一个 `vec4` 而不塞进推送常量：Vulkan 的 `PushConstants` 已 256 字节封顶
  /// （布局被 `push_constants_layout_matches_the_shader` 钉死），再塞就要挪全部偏移。
  /// 谁消费：GLES 场景程序把它写进实例块 `i_emissive`，顶点阶段直接加进颜色（不受光）；
  /// Vulkan 侧顶点着色器还没这条通路（`09_问题清单` 已登记），值进去不改变画面。
  /// 光晕（bloom）取种子也读它：`a > 0` 的像素才是「发光件」。
  pub emissive: [f32; 4],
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
  pub firstIndex: u32,
  /// 顶点基址（顶点单位，可为负）。
  pub vertexOffset: i32,
  /// 首实例号：指向实例通道里这一条命令对应的模型 / 配色。
  pub firstInstance: u32,
}

// 布局断言：与 Vulkan 结构体不一致时编译期失败，而不是等 GPU 读错偏移。
const _: () = assert!(core::mem::size_of::<IndirectCommand>() == 20);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, instance_count) == 4);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, firstIndex) == 8);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, vertexOffset) == 12);
const _: () = assert!(core::mem::offset_of!(IndirectCommand, firstInstance) == 16);

/// 一个脏块在顶点段 / 索引段里的字节区间（台账 #19 分块增量上传）。
///
/// 偏移都相对各自的 arena 段起点（顶点段是 24 B/顶点的紧密交错字节，
/// 索引段是 4 B/索引的 `u32` 数组）。只有「块数、每块顶点/索引数、顺序」
/// 都没变时才允许给出这种区间——长度一变，后续块的偏移整体平移，
/// 必须整份重灌（见 render 侧 `ChunkUploadLedger` 的 `Full` 决策）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirtyRange {
  /// 顶点字节在顶点段内的起点。
  pub vertexOffset: u64,
  /// 顶点字节数（`顶点数 × 24`）。
  pub vertexBytes: u64,
  /// 索引字节在索引段内的起点。
  pub indexOffset: u64,
  /// 索引字节数（`索引数 × 4`）。
  pub indexBytes: u64,
}

impl DirtyRange {
  // - 作用：该块需要上载的总字节
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`scene::bytes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bytes(&self) -> u64 {
    self.vertexBytes.saturating_add(self.indexBytes)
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

  // - 作用：从一帧实例表建批
  // - 参数：（&[SceneInstance]，instances：借用）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`scene::from_scene(instances)`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
  pub fn from_scene(instances: &[SceneInstance]) -> Self {
    let mut commands = Vec::new();
    for (index, instance) in instances.iter().enumerate() {
      if instance.index_count == 0 {
        continue;
      }
      commands.push(IndirectCommand {
        index_count: instance.index_count,
        instance_count: 1,
        firstIndex: instance.firstIndex,
        vertexOffset: instance.vertexOffset,
        firstInstance: index as u32,
      });
    }
    Self { commands }
  }

  // - 作用：命令条数
  // - 参数：（&self，self：借用）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`scene::commandCount(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn commandCount(&self) -> usize {
    self.commands.len()
  }

  // - 作用：命令流字节
  // - 参数：（&self，self：借用）
  // - 返回：（Vec<u8>，序列结果）
  // - 常见使用方法：`scene::bytes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bytes(&self) -> Vec<u8> {
    let mut out = Vec::with_capacity(self.commands.len() * IndirectCommands::STRIDE as usize);
    for cmd in &self.commands {
      out.extend_from_slice(&cmd.index_count.to_le_bytes());
      out.extend_from_slice(&cmd.instance_count.to_le_bytes());
      out.extend_from_slice(&cmd.firstIndex.to_le_bytes());
      out.extend_from_slice(&cmd.vertexOffset.to_le_bytes());
      out.extend_from_slice(&cmd.firstInstance.to_le_bytes());
    }
    out
  }

  // - 作用：反解命令流
  // - 参数：（&[u8]，bytes：借用）
  // - 返回：（Vec<IndirectCommand>，序列结果）
  // - 常见使用方法：`scene::parse(bytes)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn parse(bytes: &[u8]) -> Vec<IndirectCommand> {
    bytes
      .chunks_exact(IndirectCommands::STRIDE as usize)
      .map(|s| IndirectCommand {
        index_count: u32::from_le_bytes(s[0..4].try_into().unwrap()),
        instance_count: u32::from_le_bytes(s[4..8].try_into().unwrap()),
        firstIndex: u32::from_le_bytes(s[8..12].try_into().unwrap()),
        vertexOffset: i32::from_le_bytes(s[12..16].try_into().unwrap()),
        firstInstance: u32::from_le_bytes(s[16..20].try_into().unwrap()),
      })
      .collect()
  }

  // - 作用：间接路径每帧的 draw 次数
  // - 参数：（&[SceneInstance]，instances：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`scene::drawCount(instances)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn drawCount(instances: &[SceneInstance]) -> u32 {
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
/// 与 `geom23_3d::light::Light` 的六种一一对应，除了 `Dome`（不进直接光表，见 [`LIGHT_CAP`]）。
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
/// 折进来的量必须与 `geom23_3d::light` 的 `Light::incident` 同式同序，
/// 否则 CPU 与 GPU 的同一盏灯会给出两个亮度（§29 第 1 条）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuLight {
  /// `xyz` = 灯位（`Distant` 存**指向光源**的单位向量 `L`，其余存 `center`）；
  /// `w` = 种类码（见 `LIGHT_KIND_*`）。
  pub placeKind: [f32; 4],
  /// `rgb` = 线性颜色（**不乘强度**，与旧推送常量的 `params.yzw` 同口径）；
  /// `a` = 有效强度（已含 `normalize` / `exposure`，即 `Light::intensity()`）。
  pub colorInt: [f32; 4],
  /// `xyz` = 发射轴（世界单位向量，灯局部 `−Z`；`Distant` 与 `Sphere` 可为 0）；
  /// `w` = 衰减分子 `num`（球 = `r²`、盘 = `r²`、面 = `wh/π`、柱 = `2rh`；平行光 = 1）。
  pub axisNum: [f32; 4],
  /// `x` = 锥外角余弦、`y` = 锥内角余弦、`z` = 面光标志（1 = 要乘 `max(axis·(−L), 0)`）、
  /// `w` = 有锥标志（1 = 要乘 `smoothstep(cos_out, cos_in, axis·(−L))`）。
  pub coneFlags: [f32; 4],
  /// USD 灯输入 `inputs:diffuse` / `inputs:specular`（0..1，默认 1.0）：灯表第 5 槽。
  /// `x` = `diffuse`（收漫反射项）、`y` = `specular`（收镜面项）、`zw` 保留 0。
  /// 光栅（Vulkan SPIR-V / GLES 着色器）与光追（`gen_v2.py` 的 `L_PARAM` 槽）读同一份。
  pub diffuseSpecular: [f32; 4],
}

/// 槽内偏移断言：驱动按字节偏移读，写错一位就是「灯亮在别处」。
const _: () = assert!(core::mem::size_of::<GpuLight>() == 80);
const _: () = assert!(core::mem::offset_of!(GpuLight, colorInt) == 16);
const _: () = assert!(core::mem::offset_of!(GpuLight, axisNum) == 32);
const _: () = assert!(core::mem::offset_of!(GpuLight, coneFlags) == 48);
const _: () = assert!(core::mem::offset_of!(GpuLight, diffuseSpecular) == 64);

/// 一帧的灯表：表头（`x` = 盏数）+ 定长灯槽。GPU 侧按它逐盏累加，CPU 侧不吃这份。
///
/// 为什么要一个结构而不是 `Vec<f32>`：`count` 与 `items` 必须同时生产、同时消费，
/// 拆成两个参数就有「传了 3 盏却只写 2 个槽」的空档。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightTable {
  items: Vec<GpuLight>,
  dropped: u32,
  /// Dome 漫反射的 SH9 权重（已乘 `SH_A`，`sh[k][rgb]`）；零表 = 未提供，着色器回退旧环境式。
  envSh: [[f32; 3]; 9],
  hasEnvSh: bool,
}

impl LightTable {
  // - 作用：一张空表
  // - 参数：（无）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`scene::new()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new() -> Self {
    Self {
      items: Vec::new(),
      dropped: 0,
      envSh: [[0.0; 3]; 9],
      hasEnvSh: false,
    }
  }

  // - 作用：设 Dome 漫反射 SH9 权重
  // - 参数：（&mut self，self：借用）；（[[f32; 3]; 9]，coeffs：定长数组）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::setEnvSh(self, coeffs)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setEnvSh(&mut self, coeffs: [[f32; 3]; 9]) {
    self.envSh = coeffs;
    self.hasEnvSh = true;
  }

  // - 作用：从一盏一盏的槽位建表
  // - 参数：（&[GpuLight]，slots：借用）
  // - 返回：（Self，值结果）
  // - 常见使用方法：`scene::fromSlots(slots)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fromSlots(slots: &[GpuLight]) -> Self {
    let take = slots.len().min(LIGHT_CAP);
    Self {
      items: slots[..take].to_vec(),
      dropped: (slots.len() - take) as u32,
      envSh: [[0.0; 3]; 9],
      hasEnvSh: false,
    }
  }

  // - 作用：追加一盏
  // - 参数：（&mut self，self：借用）；（GpuLight，slot：值）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`scene::push(self, slot)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn push(&mut self, slot: GpuLight) -> bool {
    if self.items.len() >= LIGHT_CAP {
      self.dropped += 1;
      return false;
    }
    self.items.push(slot);
    true
  }

  // - 作用：表里有几盏
  // - 参数：（&self，self：借用）
  // - 返回：（usize，整数结果）
  // - 常见使用方法：`scene::len(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn len(&self) -> usize {
    self.items.len()
  }

  // - 作用：空表
  // - 参数：（&self，self：借用）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`scene::is_empty(self)`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
  pub fn is_empty(&self) -> bool {
    self.items.is_empty()
  }

  // - 作用：装不下的盏数
  // - 参数：（&self，self：借用）
  // - 返回：（u32，整数结果）
  // - 常见使用方法：`scene::dropped(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn dropped(&self) -> u32 {
    self.dropped
  }

  // - 作用：表里的槽位
  // - 参数：（&self，self：借用）
  // - 返回：（&[GpuLight]，借用结果）
  // - 常见使用方法：`scene::items(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn items(&self) -> &[GpuLight] {
    &self.items
  }

  // - 作用：上传字节
  // - 参数：（&self，self：借用）
  // - 返回：（Vec<u8>，序列结果）
  // - 常见使用方法：`scene::bytes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn bytes(&self) -> Vec<u8> {
    let mut out = vec![0u8; Self::BYTE_SIZE];
    let count = self.items.len() as f32;
    out[0..4].copy_from_slice(&count.to_le_bytes());
    if self.hasEnvSh {
      out[4..8].copy_from_slice(&1.0f32.to_le_bytes());
      let envBase = 16 + LIGHT_CAP * LIGHT_SLOT_BYTES;
      for (k, rgb) in self.envSh.iter().enumerate() {
        let at = envBase + k * 16;
        for ch in 0..3 {
          out[at + ch * 4..at + ch * 4 + 4].copy_from_slice(&rgb[ch].to_le_bytes());
        }
      }
    }
    for (index, slot) in self.items.iter().enumerate() {
      let base = 16 + index * LIGHT_SLOT_BYTES;
      for (field, values) in [
        &slot.placeKind,
        &slot.colorInt,
        &slot.axisNum,
        &slot.coneFlags,
        &slot.diffuseSpecular,
      ]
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
  pub const BYTE_SIZE: usize = 16 + LIGHT_CAP * LIGHT_SLOT_BYTES + 9 * 16;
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
  /// 逐顶点 UV（`primvars:st`）；空切片 = 没有 `st`，按 §7 回退成 (0,0)。
  pub uvs: &'a [[f32; 2]],
  /// 三角形下标（每 3 个一组）。
  pub indices: &'a [u32],
}

impl SceneMesh<'_> {
  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（Result<(), &'static str>，结果结果）
  // - 常见使用方法：`scene::validate(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn validate(&self) -> Result<(), &'static str> {
    if self.positions.len() != self.normals.len() {
      return Err("位置与法线数量不一致");
    }
    if !self.uvs.is_empty() && self.uvs.len() != self.positions.len() {
      return Err("UV 数量与位置数量不一致");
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

  // - 作用：交错后的顶点字节
  // - 参数：（&self，self：借用）
  // - 返回：（Vec<u8>，序列结果）
  // - 常见使用方法：`scene::interleaved(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn interleaved(&self) -> Vec<u8> {
    let mut bytes = Vec::new();
    self.interleavedInto(&mut bytes);
    bytes
  }

  // - 作用：同 Self::interleaved
  // - 参数：（&self，self：借用）；（&mut Vec<u8>，bytes：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::interleavedInto(self, bytes)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn interleavedInto(&self, bytes: &mut Vec<u8>) {
    bytes.clear();
    bytes.reserve(self.positions.len() * VERTEX_STRIDE as usize);
    for index in 0..self.positions.len() {
      let position = &self.positions[index];
      let normal = &self.normals[index];
      // 没有 `st` 的网格按 §7 回退 (0,0)：与 CPU `soft` 的 `mesh.uvs.get(i).copied().unwrap_or([0.0,0.0])` 同口径。
      let uv = self.uvs.get(index).copied().unwrap_or([0.0, 0.0]);
      for value in position.iter().chain(normal.iter()).chain(uv.iter()) {
        bytes.extend_from_slice(&value.to_le_bytes());
      }
    }
  }
}

/// 一块网格要塞进 arena 时的三段字节数：`(顶点段, 索引段, 总容量)`。
///
/// 顶点段按 [`VERTEX_ALIGN`] 起、索引段按 [`INDEX_ALIGN`] 起，两段之间会有对齐补白，
/// 所以容量在原量上再加 1/8 余量并抬到 256 的倍数：网格小幅长大时不必重建整块缓冲。
fn arenaPlan(vertices: usize, indices: usize) -> (u64, u64, u64) {
  let vertexBytes = vertices as u64 * VERTEX_STRIDE as u64;
  let indexBytes = indices as u64 * 4;
  let raw = vertexBytes + indexBytes;
  let slack = raw / 8 + 256;
  let capacity = (raw + slack).div_ceil(256) * 256;
  (vertexBytes, indexBytes, capacity)
}

/// arena 里那两段：顶点在前、索引在后，同属一块缓冲。
struct MeshArena {
  arena: BufferArena,
  vertex: ArenaSlice,
  index: ArenaSlice,
}

/// 一张要进 GPU 的基色贴图（线性 RGBA，行 0 = V=0）。**tint 已折进 rgb**（契约 §5）。
pub struct TextureSource<'a> {
  /// 宽（像素）。
  pub width: u32,
  /// 高（像素）。
  pub height: u32,
  /// 逐像素 RGBA（`width * height` 条，行 0 = V=0 那一行）。
  ///
  /// 与 `geom23::core::image::Image::px` **同一份布局**：渲染层把自己的
  /// `Image` 直接借进来，两边都不摊平、不重排，避免每帧为一张图再拷一遍。
  pub px: &'a [[f32; 4]],
  /// 可选的预量化 RGBA8（线性、行序同 `px`）；有就直传，免去逐像素 `f32 → u8`。
  pub linear8: Option<&'a [u8]>,
  /// U / V 两轴的越界档（USD `wrapS` / `wrapT`）。
  pub wrap: [AddressMode; 2],
}

/// 一张 GPU 贴图的三件套：图 + 视图 + 采样器，同生同灭。
///
/// 为什么拆开持有而不是塞进一个 `Texture`：视图与采样器是独立 Vulkan 对象，
/// 销毁顺序必须先视图、后图；采样器与图互不为所有者。
struct TexEntry {
  image: Texture,
  view: TextureView,
  sampler: Sampler,
}

/// 越界贴图号按 0（白兜底）：表长 0 时也返回 0，调用方据此绑描述符集，不做下标解引用。
fn resolveTexture(texture: u32, tableLen: usize) -> u32 {
  if (texture as usize) < tableLen { texture } else { 0 }
}

/// 回收一张贴图的三件套 + 暂存缓冲：先视图、后采样器、后图，最后暂存缓冲。
fn destroyEntry(entry: TexEntry, staging: Buffer, device: &Device) {
  entry.view.destroy(device);
  entry.sampler.destroy(device);
  entry.image.destroy(device);
  staging.destroy();
}

/// 建一张贴图：f32 RGBA 折成 `Rgba8Unorm` → 暂存缓冲 → 一次性命令缓冲上传 → 屏障到
/// `SHADER_READ_ONLY_OPTIMAL` → 视图 + 采样器。
///
/// `upload_cmd` / `upload_fence` 是整表替换复用的那一套；本方法提交后 `wait` 掉围栏，
/// 返回时暂存缓冲已可回收（GPU 已读完）。
fn buildTextureEntry(
  device: &Device,
  uploadCmd: &CommandBuffer,
  uploadFence: &Fence,
  source: &TextureSource,
  bytes: &[u8],
) -> Result<(TexEntry, Buffer), GpuError> {
  let mut staging = Buffer::create(
    device,
    BufferDesc::new(bytes.len() as u64, BufferUsage::TRANSFER_SRC, MemoryUsage::CpuToGpu),
  )?;
  staging.write(0, bytes)?;

  let image = Texture::new(
    device,
    TextureDesc::new2d(
      source.width,
      source.height,
      Format::Rgba8Unorm,
      TextureUsage::SAMPLED.union(TextureUsage::TRANSFER_DST),
    ),
  )?;

  uploadCmd.begin()?;
  uploadCmd.barrierImage(
    image.handle(),
    VK_IMAGE_LAYOUT_UNDEFINED,
    VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
    VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,
    VK_PIPELINE_STAGE_TRANSFER_BIT,
    0,
    VK_ACCESS_TRANSFER_WRITE_BIT,
  );
  uploadCmd.copyBufferToImage(
    staging.handle(),
    image.handle(),
    VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
    (source.width, source.height),
  );
  uploadCmd.barrierImage(
    image.handle(),
    VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
    VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
    VK_PIPELINE_STAGE_TRANSFER_BIT,
    VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,
    VK_ACCESS_TRANSFER_WRITE_BIT,
    VK_ACCESS_SHADER_READ_BIT,
  );
  uploadCmd.end()?;
  uploadFence.reset()?;
  device.submit(
    &[uploadCmd.handle()],
    None,
    VK_PIPELINE_STAGE_TRANSFER_BIT,
    None,
    Some(uploadFence),
  )?;
  uploadFence.wait()?;

  let view = match image.view(device, Format::Rgba8Unorm.vkAspect(), 1) {
    Ok(view) => view,
    Err(err) => {
      image.destroy(device);
      staging.destroy();
      return Err(err);
    }
  };
  let sampler = match Sampler::create(
    device,
    &SamplerDesc {
      magFilter: Filter::Linear,
      minFilter: Filter::Linear,
      mipmapMode: Filter::Linear,
      addressU: source.wrap[0],
      addressV: source.wrap[1],
      anisotropy: 1,
      nearestOnlyForData: false,
    },
  ) {
    Ok(sampler) => sampler,
    Err(err) => {
      view.destroy(device);
      image.destroy(device);
      staging.destroy();
      return Err(err);
    }
  };
  Ok((TexEntry { image, view, sampler }, staging))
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
  // - 作用：字节视图
  // - 参数：（&self，入参）
  // - 返回：（&[u8]，借用结果）
  // - 常见使用方法：`SkyPush::as_bytes()`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
    pub fn as_bytes(&self) -> &[u8] {
    // SAFETY: `SkyPush` 是 `repr(C)` 的纯 f32 聚合，任何位型都是合法值，长度按字节算得准。
    unsafe { core::slice::from_raw_parts(self as *const Self as *const u8, core::mem::size_of::<Self>()) }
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
  solidTwo: GraphicsPipeline,
  /// 选中高亮（把手）用的管线：同 shader，**剔正面 + 不写深度**。
  outline: GraphicsPipeline,
  /// 天空管线：全屏三角形、不取顶点缓冲、不测深度（只铺底色）。
  /// **可以是 `None`**（`GEOM23_SKY=0` 或建管线失败时），此时整帧退回一色清屏（地平色）。
  ///
  /// 为什么不是「建不起来就整个视口失败」：这条管线是手写 SPIR-V（`sky.vert/frag.spv`），
  /// 驱动（AMD 尤其）在 `vkCreateGraphicsPipelines` 里可能直接崩进程——连 `Err` 都拿不到。
  /// 所以留一个可关的开关：先让案例能跑，天空那一层由清屏兜着，问题单独查。
  sky: Option<GraphicsPipeline>,
  /// 每个帧槽一份几何 arena（顶点/索引）。
  ///
  /// 为什么按槽：两帧在飞时，槽 s 的命令缓冲可能还在读 arena s，另一槽的上传不能覆盖它；
  /// 槽数只认 [`MAX_FRAMES_IN_FLIGHT`]。各槽键见 `Presenter::mesh_keys`。
  // 临时：无规范依据，本处自定 —— 几何/灯/深度按帧槽复制是多帧在飞的通用组织。
  arenas: Vec<Option<MeshArena>>,
  /// 各槽当前顶点/索引数（仅上传时写，供诊断；与 [`Self::arenas`] 同下标）。
  vertexCounts: Vec<u32>,
  indexCounts: Vec<u32>,
  /// 交错顶点的中转字节（跨帧复用，稳态一次分配都没有）。
  ///
  /// 它只是 CPU 侧摊平缓冲、不进 GPU，上传在本槽围栏等待之后发生，故单份即可。
  scratch: Vec<u8>,
  /// 每个帧槽一份 L0 间接命令缓冲（`BufferUsage::INDIRECT`）。
  /// 与 arena 同理：录制期 GPU 还在读，另一槽不能原地覆盖。
  indirects: Vec<Option<Buffer>>,
  /// 各槽间接缓冲里现存的命令条数（`draw_indexed_indirect` 的 `count`）。
  indirectCounts: Vec<u32>,
  /// 灯表的描述符布局（set 0：一条 `binding 0 / UniformBuffer / 顶点阶段可见`）。
  ///
  /// 为什么单独持有：它的生命期必须**长于**三条图形管线（管线布局里存的是它的句柄），
  /// 且销毁顺序是「管线 → 池/集 → 布局」。
  lightLayout: DescriptorSetLayout,
  /// 灯表的描述符池（池里有 [`MAX_FRAMES_IN_FLIGHT`] 个集，每槽一个）。
  lightPool: DescriptorPool,
  /// 每槽一个灯表描述符集，各自指向 [`Self::light_buffers`] 同槽的 UBO。
  lightSets: Vec<DescriptorSet>,
  /// 每槽一个灯表 UBO 本体（`LIGHT_TABLE_BYTES = 656`，帧首等本槽围栏后原地重写）。
  lightBuffers: Vec<Buffer>,
  /// 贴图表的描述符布局（set 1 / binding 0 / `CombinedImageSampler` / **只片元阶段可见**）。
  ///
  /// 生命期必须长于三条图形管线（管线布局里存的是它的句柄），销毁顺序与灯表布局同：
  /// 管线 → 池/集 → 布局。
  texLayout: DescriptorSetLayout,
  /// 贴图表的描述符池（集数 = 表长，一集一张贴图）。
  ///
  /// 用 `Option` 是因为 [`DescriptorPool::destroy`] 取的是 `self`（句柄只能销一次）：
  /// 整表替换 / 收口时 `take()` 出来销毁，销毁后置 `None`，「没有池」这一态在类型上就说得清。
  texPool: Option<DescriptorPool>,
  /// 每张贴图一个描述符集，各自指向 [`Self::tex_entries`] 同下标的图 + 采样器。
  texSets: Vec<DescriptorSet>,
  /// 贴图本体：图 + 视图 + 采样器三件（下标 0 = 1×1 白兜底）。
  texEntries: Vec<TexEntry>,
  /// 上传用的暂存缓冲（`CpuToGpu / TRANSFER_SRC`），随整表替换回收重建。
  texStaging: Vec<Buffer>,
  /// 贴图整表替换用的一次性命令池 / 命令缓冲 / 围栏（复用，不每帧分配）。
  uploadPool: CommandPool,
  uploadCmd: CommandBuffer,
  uploadFence: Fence,
  /// 上一次整表的内容指纹（尺寸 + wrap + 像素）；相同则整段跳过重建。
  texFingerprint: Vec<u8>,
}

/// 灯表 UBO 的字节数：与 [`LightTable::BYTE_SIZE`] 同源，独立成常量只为在建缓冲时不依赖实例。
pub const LIGHT_TABLE_BYTES: u64 = LightTable::BYTE_SIZE as u64;

impl ScenePass {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&Swapchain，swapchain：借用）；（&PipelineCache，cache：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`scene::build(device, swapchain, cache)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn build(device: &Device, swapchain: &Swapchain, cache: &PipelineCache) -> Result<Self, GpuError> {
    let extent = swapchain.info().extent;
    let frameCount = MAX_FRAMES_IN_FLIGHT as usize;
    let targets = Targets::build(
      device,
      swapchain,
      VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
      true,
      frameCount,
    )?;

    // 取数：一个绑定（步长 24）、两个属性（位置@0、法线@12）。
    let bindings = [VertexBinding {
      binding: 0,
      stride: VERTEX_STRIDE,
      perInstance: false,
    }];
    let attributes = [
      VertexInputAttribute {
        location: 0,
        binding: 0,
        format: VK_FORMAT_R32G32B32_SFLOAT,
        offset: 0,
      },
      VertexInputAttribute {
        location: 1,
        binding: 0,
        format: VK_FORMAT_R32G32B32_SFLOAT,
        offset: 12,
      },
      VertexInputAttribute {
        location: 2,
        binding: 0,
        format: VK_FORMAT_R32G32_SFLOAT,
        offset: 24,
      },
    ];
    let push = [PushConstantRange {
      stages: PUSH_STAGES,
      offset: 0,
      size: core::mem::size_of::<PushConstants>() as u32,
    }];
    // 灯表进顶点与片元两个阶段（set 0 / binding 0）：全通道 PBR 片元逐像素读灯表。
    let lightLayout =
      match DescriptorSetLayout::create(device, &[BindingDesc::vertexFragment(0, DescriptorKind::UniformBuffer)]) {
        Ok(layout) => layout,
        Err(err) => {
          targets.destroy(device);
          return Err(err);
        }
      };
    // 每槽一个灯 UBO 与一个描述符集：池的 max_sets 与 UBO 描述符数都按帧槽数。
    let lightPool = match DescriptorPool::create(
      device,
      frameCount as u32,
      &[(DescriptorKind::UniformBuffer, frameCount as u32)],
    ) {
      Ok(pool) => pool,
      Err(err) => {
        lightLayout.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };
    let mut lightBuffers: Vec<Buffer> = Vec::with_capacity(frameCount);
    let mut lightDescriptorSets: Vec<DescriptorSet> = Vec::with_capacity(frameCount);
    for _ in 0..frameCount {
      let lightBuffer = match Buffer::create(
        device,
        BufferDesc::new(
          LIGHT_TABLE_BYTES,
          BufferUsage::UNIFORM.union(BufferUsage::TRANSFER_DST),
          MemoryUsage::CpuToGpu,
        ),
      ) {
        Ok(buffer) => buffer,
        Err(err) => {
          for buffer in lightBuffers {
            buffer.destroy();
          }
          lightPool.destroy();
          lightLayout.destroy();
          targets.destroy(device);
          return Err(err);
        }
      };
      let lightSet = match lightPool.allocate(&lightLayout) {
        Ok(set) => set,
        Err(err) => {
          lightBuffer.destroy();
          for buffer in lightBuffers {
            buffer.destroy();
          }
          lightPool.destroy();
          lightLayout.destroy();
          targets.destroy(device);
          return Err(err);
        }
      };
      // 集只在建时写一次（缓冲句柄此后不变，内容每帧按槽原地改）。
      lightSet.writeBufferAs(
        0,
        lightBuffer.handle(),
        0,
        LIGHT_TABLE_BYTES,
        DescriptorKind::UniformBuffer,
      );
      lightBuffers.push(lightBuffer);
      lightDescriptorSets.push(lightSet);
    }
    // 贴图上传用的一次性命令池 / 缓冲 / 围栏：整表替换时复用这一套，`destroy` 里收。
    let uploadPool = match CommandPool::create(device) {
      Ok(pool) => pool,
      Err(err) => {
        lightPool.destroy();
        lightLayout.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };
    let uploadCmd = match uploadPool.allocate(device) {
      Ok(cmd) => cmd,
      Err(err) => {
        uploadPool.destroy();
        lightPool.destroy();
        lightLayout.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };
    let uploadFence = match Fence::create(device, true) {
      Ok(fence) => fence,
      Err(err) => {
        uploadCmd.free();
        uploadPool.destroy();
        lightPool.destroy();
        lightLayout.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };
    // 贴图进片元阶段的唯一一条绑定（set 1 / binding 0 / CombinedImageSampler）。
    let texLayout = match DescriptorSetLayout::create(
      device,
      &[BindingDesc::fragment(0, DescriptorKind::CombinedImageSampler)],
    ) {
      Ok(layout) => layout,
      Err(err) => {
        uploadFence.destroy();
        uploadCmd.free();
        uploadPool.destroy();
        lightPool.destroy();
        lightLayout.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };
    // 初始表只有下标 0 的 1×1 白兜底；`set_textures` 整表替换时重建图/视图/采样器/集。
    let whiteSource = TextureSource {
      width: 1,
      height: 1,
      px: &[[1.0, 1.0, 1.0, 1.0]],
      linear8: None,
      wrap: [AddressMode::ClampToEdge; 2],
    };
    let (white_entry, whiteStaging) =
      match buildTextureEntry(device, &uploadCmd, &uploadFence, &whiteSource, &[255, 255, 255, 255]) {
        Ok(pair) => pair,
        Err(err) => {
          texLayout.destroy();
          uploadFence.destroy();
          uploadCmd.free();
          uploadPool.destroy();
          lightPool.destroy();
          lightLayout.destroy();
          targets.destroy(device);
          return Err(err);
        }
      };
    let texPool = match DescriptorPool::create(device, 1, &[(DescriptorKind::CombinedImageSampler, 1)]) {
      Ok(pool) => pool,
      Err(err) => {
        destroyEntry(white_entry, whiteStaging, device);
        texLayout.destroy();
        uploadFence.destroy();
        uploadCmd.free();
        uploadPool.destroy();
        lightPool.destroy();
        lightLayout.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };
    let whiteSet = match texPool.allocate(&texLayout) {
      Ok(set) => set,
      Err(err) => {
        texPool.destroy();
        destroyEntry(white_entry, whiteStaging, device);
        texLayout.destroy();
        uploadFence.destroy();
        uploadCmd.free();
        uploadPool.destroy();
        lightPool.destroy();
        lightLayout.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };
    whiteSet.writeImage(
      0,
      descriptorImage(&white_entry.view, &white_entry.sampler),
      DescriptorKind::CombinedImageSampler,
    );
    let texEntries = vec![white_entry];
    let texStaging = vec![whiteStaging];
    let texSets = vec![whiteSet];

    // 三条实体管线带两套布局：灯表在前（set 0）、贴图在后（set 1）；两条管线只差两处状态，
    // 其余（着色器 / 取数 / 拓扑 / 附件 / 推送常量）逐字段同源——「描边怎么着色」与
    // 「球怎么着色」因此共用同一份数学，不会各自漂移。
    let entityLayouts = [&lightLayout, &texLayout];
    // 两条管线只差两处状态，其余（着色器 / 取数 / 拓扑 / 附件 / 推送常量）逐字段同源——
    // 「描边怎么着色」与「球怎么着色」因此共用同一份数学，不会各自漂移。
    let desc = |cull: CullMode, depth: Option<DepthState>| GraphicsPipelineDesc {
      vertexSpv: SCENE_VERTEX_SPV,
      fragmentSpv: SCENE_FRAGMENT_SPV,
      bindings: &bindings,
      attributes: &attributes,
      topology: VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
      extent,
      cull,
      depth,
      // 半透明材质（opacity < 1）需要标准 alpha 混合；不透明件 alpha = 1，
      // 混合结果仍等于直接覆盖，内置视口的既有出图不受影响。
      blend: true,
      blendPremul: false,
      colorAttachments: 1,
      samples: 1,
      pushConstants: &push,
      setLayouts: &entityLayouts,
      pipeline_cache: Some(cache),
      renderPass: targets.renderPass(),
      subpass: 0,
    };

    if std::env::var_os("GEOM23_VK_LOG").is_some() { eprintln!("[scene] 建实体管线"); }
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
    let solidTwo = match GraphicsPipeline::create(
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
        solidTwo.destroy();
        solid.destroy();
        targets.destroy(device);
        return Err(err);
      }
    };

    if std::env::var_os("GEOM23_VK_LOG").is_some() { eprintln!("[scene] 三条场景管线完成"); }
    // 天空：全屏三角形、双面、不测深度不写深度（先画，几何再压上来）。
    // 推送常量给**顶点**阶段（`sky.vert` 里算逆投影 × NDC），范围写「顶点|片元」以与
    // 录制时推的阶段一致；片元一句推送常量都不读（`sky.frag` 的注释说明了为什么）。
    let skyPush = [PushConstantRange {
      stages: PUSH_STAGES,
      offset: 0,
      size: core::mem::size_of::<SkyPush>() as u32,
    }];
    // 开关：**默认建**，`GEOM23_SKY=0` 关掉。曾经的「默认关」是因为手写 SPIR-V 让
    // `vkCreateGraphicsPipelines` 崩进程（`0xC0000005`），缺陷已定位并改掉——
    // **片元着色器读推送常量**是触发条件（本机 AMD 实测，最小复现是一个只有
    // 三个 `vec4` 推送成员的片元模块），所以逆投影乘法已搬到顶点阶段。
    let skyOn = std::env::var("GEOM23_SKY").ok().as_deref() != Some("0");
    let sky = if skyOn {
      match GraphicsPipeline::create(
        device,
        &GraphicsPipelineDesc {
          vertexSpv: SKY_VERTEX_SPV,
          fragmentSpv: SKY_FRAGMENT_SPV,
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
          blendPremul: false,
          colorAttachments: 1,
          samples: 1,
          pushConstants: &skyPush,
          setLayouts: &[],
          pipeline_cache: Some(cache),
          renderPass: targets.renderPass(),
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
      solidTwo,
      outline,
      sky,
      arenas: (0..frameCount).map(|_| None).collect(),
      vertexCounts: vec![0; frameCount],
      indexCounts: vec![0; frameCount],
      scratch: Vec::new(),
      indirects: (0..frameCount).map(|_| None).collect(),
      indirectCounts: vec![0; frameCount],
      lightLayout,
      lightPool,
      lightSets: lightDescriptorSets,
      lightBuffers,
      texLayout,
      texPool: Some(texPool),
      texSets,
      texEntries,
      texStaging,
      uploadPool,
      uploadCmd,
      uploadFence,
      texFingerprint: Vec::new(),
    })
  }

  pub(crate) fn setLights(&mut self, slot: usize, table: &LightTable) -> Result<(), GpuError> {
    let bytes = table.bytes();
    debug_assert_eq!(bytes.len() as u64, LIGHT_TABLE_BYTES);
    self.lightBuffers[slot].write(0, &bytes)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&Device，device：借用）；（&[TextureSource<'_>]，sources：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`scene::setTextures(self, device, sources)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn setTextures(&mut self, device: &Device, sources: &[TextureSource<'_>]) -> Result<(), GpuError> {
    for source in sources {
      let pixels = source.width as u64 * source.height as u64;
      if pixels == 0 {
        return Err(GpuError::Unsupported("贴图尺寸不能为 0"));
      }
      if source.px.len() as u64 != pixels {
        return Err(GpuError::Unsupported("贴图像素数必须等于 width * height"));
      }
    }
    // 表指纹：表长 + 每张的**身份**（`px` 的地址 / 像素数）+ 尺寸 + wrap。
    //
    // 为什么不再逐像素折 f32 位模式：那是每帧 O(像素) 的活，一张 1024² 就要
    // 4 M 次 `to_bits` + 16 MB 字节追加（实测 18 ms/帧，比整帧提交还贵）。
    // 用法契约（与借用规则一致）：`TextureSource.px` 是**只读借用**，同一张图上传后
    // 不许原地改内容——换图请换一个新 `Image`（地址随新分配变，指纹自会变）。
    // 唯一会漏的情形是「旧图释放、新图恰好分到同一地址且尺寸/wrap 全同」，概率极低，
    // 且只在整表重建语义下才可能（那时表长或内容通常已变）；出现错的画面时用
    // `Presenter::set_textures` 换一个尺寸不同的占位图强制重建即可。
    let mut fingerprint = Vec::new();
    fingerprint.extend_from_slice(&(sources.len() as u32).to_le_bytes());
    for source in sources {
      fingerprint.extend_from_slice(&(source.px.as_ptr() as usize as u64).to_le_bytes());
      fingerprint.extend_from_slice(&(source.px.len() as u64).to_le_bytes());
      fingerprint.extend_from_slice(&source.width.to_le_bytes());
      fingerprint.extend_from_slice(&source.height.to_le_bytes());
      fingerprint.push(source.wrap[0] as u8);
      fingerprint.push(source.wrap[1] as u8);
    }
    let vklog = std::env::var_os("GEOM23_VK_LOG").is_some();
    if vklog { eprintln!("[vktex] 进入 setTextures sources={}", sources.len()); }
    if fingerprint == self.texFingerprint {
      return Ok(());
    }
    self.teardownTextures(device);
    if vklog { eprintln!("[vktex] teardown 完成"); }

    let white = TextureSource {
      width: 1,
      height: 1,
      px: &[[1.0, 1.0, 1.0, 1.0]],
      linear8: None,
      wrap: [AddressMode::ClampToEdge; 2],
    };
    let mut targets: Vec<&TextureSource> = Vec::with_capacity(sources.len() + 1);
    targets.push(&white);
    targets.extend(sources.iter());

    if vklog { eprintln!("[vktex] targets={}", targets.len()); }
    let mut entries: Vec<TexEntry> = Vec::with_capacity(targets.len());
    let mut staging: Vec<Buffer> = Vec::with_capacity(targets.len());
    // 多张贴图跨图并行做 f32→u8 换算，避免 5×1024² 串行十几毫秒。
    let converted: Vec<Vec<u8>> = if targets.len() > 1 {
      std::thread::scope(|scope| {
        let handles: Vec<_> = targets
          .iter()
          .map(|source| {
            scope.spawn(move || {
              let mut bytes = Vec::with_capacity(source.px.len() * 4);
              if let Some(linear8) = source.linear8 {
                bytes.extend_from_slice(linear8);
                return bytes;
              }
              for pixel in source.px {
                for channel in pixel {
                  bytes.push((channel.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
              }
              bytes
            })
          })
          .collect();
        handles
          .into_iter()
          .map(|handle| handle.join().expect("贴图换算线程"))
          .collect()
      })
    } else {
      targets
        .iter()
        .map(|source| {
          let mut bytes = Vec::with_capacity(source.px.len() * 4);
          if let Some(linear8) = source.linear8 {
            bytes.extend_from_slice(linear8);
            return bytes;
          }
          for pixel in source.px {
            for channel in pixel {
              bytes.push((channel.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
          }
          bytes
        })
        .collect()
    };
    if vklog { eprintln!("[vktex] 换算完成 targets={}", targets.len()); }
    for (source, bytes) in targets.iter().zip(converted.iter()) {
      if vklog { eprintln!("[vktex] 开始上传 {}x{} bytes={}", source.width, source.height, bytes.len()); }
      let (entry, buffer) = buildTextureEntry(device, &self.uploadCmd, &self.uploadFence, source, bytes)?;
      if vklog { eprintln!("[vktex] 单张完成"); }
      entries.push(entry);
      staging.push(buffer);
    }
    if vklog { eprintln!("[vktex] 全部单张完成，建池"); }
    let count = entries.len() as u32;
    let pool = match DescriptorPool::create(device, count, &[(DescriptorKind::CombinedImageSampler, count)]) {
      Ok(pool) => pool,
      Err(err) => {
        for (entry, buffer) in entries.into_iter().zip(staging) {
          destroyEntry(entry, buffer, device);
        }
        return Err(err);
      }
    };
    let mut sets: Vec<DescriptorSet> = Vec::with_capacity(entries.len());
    for entry in &entries {
      match pool.allocate(&self.texLayout) {
        Ok(set) => {
          set.writeImage(
            0,
            descriptorImage(&entry.view, &entry.sampler),
            DescriptorKind::CombinedImageSampler,
          );
          sets.push(set);
        }
        Err(err) => {
          pool.destroy();
          for (entry, buffer) in entries.into_iter().zip(staging) {
            destroyEntry(entry, buffer, device);
          }
          return Err(err);
        }
      }
    }
    self.texPool = Some(pool);
    self.texSets = sets;
    self.texEntries = entries;
    self.texStaging = staging;
    self.texFingerprint = fingerprint;
    Ok(())
  }

  /// 回收整张贴图表：视图 → 采样器 → 图 → 暂存缓冲 → 集/池。布局留在 `destroy` 末尾收。
  fn teardownTextures(&mut self, device: &Device) {
    for (entry, buffer) in self.texEntries.drain(..).zip(self.texStaging.drain(..)) {
      destroyEntry(entry, buffer, device);
    }
    self.texSets.clear();
    // 池是按「集数」建的，集的句柄随池一起消失：先清集，再销池（顺序反了就是悬空集）。
    if let Some(pool) = self.texPool.take() {
      pool.destroy();
    }
  }

  pub(crate) fn upload(&mut self, slot: usize, device: &Device, mesh: &SceneMesh<'_>) -> Result<(), GpuError> {
    mesh.validate().map_err(GpuError::Unsupported)?;
    let (vertexBytes, indexBytes, capacity) = arenaPlan(mesh.positions.len(), mesh.indices.len());
    let fits = self.arenas[slot]
      .as_ref()
      .map(|mesh| mesh.vertex.size() >= vertexBytes && mesh.index.size() >= indexBytes)
      .unwrap_or(false);
    if fits {
      // 字段级借用：`self.scratch` 与 `self.arenas[slot]` 是不同字段，互不冲突。
      mesh.interleavedInto(&mut self.scratch);
      let arena = self.arenas[slot].as_mut().expect("上面刚保证非空");
      arena.arena.write(arena.vertex, &self.scratch)?;
      arena.arena.write(arena.index, mesh.indices)?;
      self.vertexCounts[slot] = mesh.positions.len() as u32;
      self.indexCounts[slot] = mesh.indices.len() as u32;
      return Ok(());
    }
    // 一遍分配：顶点与索引共用一块 `VkBuffer`，用途位取并集。
    let usage = BufferUsage::VERTEX
      .union(BufferUsage::INDEX)
      .union(BufferUsage::TRANSFER_DST);
    let mut arena = BufferArena::new(device, capacity, usage, MemoryUsage::CpuToGpu)?;
    let vertex = arena
      .alloc(vertexBytes, VERTEX_ALIGN)
      .ok_or(GpuError::Unsupported("arena 切不出顶点段"))?;
    let index = arena
      .alloc(indexBytes, INDEX_ALIGN)
      .ok_or(GpuError::Unsupported("arena 切不出索引段"))?;
    mesh.interleavedInto(&mut self.scratch);
    arena.write(vertex, &self.scratch)?;
    arena.write(index, mesh.indices)?;
    // 走到这里说明本槽围栏已等过，旧块没人再用了（另一槽是独立的一块，不能在这里动）。
    if let Some(old) = self.arenas[slot].take() {
      old.arena.destroy();
    }
    self.vertexCounts[slot] = mesh.positions.len() as u32;
    self.indexCounts[slot] = mesh.indices.len() as u32;
    self.arenas[slot] = Some(MeshArena { arena, vertex, index });
    Ok(())
  }

  // - 作用：只把若干脏块的顶点/索
  // - 参数：（&mut self，self：借用）；（usize，slot：整数）；（&Device，device：借用）；（&SceneMesh<'_>，mesh：借用）；（&[DirtyRange]，ranges：借用）
  // - 返回：（Result<bool, GpuError>，结果结果）
  // - 常见使用方法：`scene::uploadRanges(self, slot, device, mesh, ranges)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn uploadRanges( &mut self, slot: usize, device: &Device, mesh: &SceneMesh<'_>, ranges: &[DirtyRange], ) -> Result<bool, GpuError> {
    let fits = self.arenas[slot]
      .as_ref()
      .map(|arena| {
        let (vertexBytes, indexBytes, _) = arenaPlan(mesh.positions.len(), mesh.indices.len());
        arena.vertex.size() >= vertexBytes && arena.index.size() >= indexBytes
      })
      .unwrap_or(false);
    if !fits {
      return Ok(false);
    }

    // 顶点仍是整份交错（CPU 侧摊平省不掉），但只把脏区间拷进 GPU 段。
    mesh.interleavedInto(&mut self.scratch);
    let arena = self.arenas[slot].as_mut().expect("fits 检查通过后 arena 必然存在");

    for range in ranges {
      if range.vertexBytes > 0 {
        let start = range.vertexOffset as usize;
        let end = start.saturating_add(range.vertexBytes as usize);
        if end > self.scratch.len() {
          return Err(GpuError::Unsupported(
            "脏顶点区间超出交错顶点缓冲（块布局可能已变，应整份重灌）",
          ));
        }
        arena
          .arena
          .writeAt(arena.vertex, range.vertexOffset, &self.scratch[start..end])?;
      }
      if range.indexBytes > 0 {
        let start = (range.indexOffset / 4) as usize;
        let count = (range.indexBytes / 4) as usize;
        let end = start.saturating_add(count);
        if end > mesh.indices.len() {
          return Err(GpuError::Unsupported(
            "脏索引区间超出索引表（块布局可能已变，应整份重灌）",
          ));
        }
        arena
          .arena
          .writeAt(arena.index, range.indexOffset, &mesh.indices[start..end])?;
      }
    }
    // device 与 upload 同形（当前 arena 为 CPU 可见内存，write 直接映射）。
    let _ = device;
    Ok(true)
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（usize，slot：整数）；（&CommandBuffer，cmd：借用）；（u32，imageIndex：整数）；（[f32; 4]，clear：定长数组）；（&[SceneInstance]，instances：借用）；（&[SceneInstance]，overlays：借用）；（Option<&SkyPush>，sky：可选值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::record(self, slot, cmd, imageIndex, clear, instances, overlays, sky)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn record( &self, slot: usize, cmd: &CommandBuffer, imageIndex: u32, clear: [f32; 4], instances: &[SceneInstance], overlays: &[SceneInstance], sky: Option<&SkyPush>, ) {
    let (Some(framebuffer), Some(mesh)) = (self.targets.framebuffer(slot, imageIndex), self.arenas[slot].as_ref())
    else {
      return;
    };
    self.targets.begin(cmd, framebuffer, clear);
    if let Some(sky) = sky {
      self.recordSky(cmd, sky);
    }
    // 两段同属一块缓冲：绑一次缓冲、各带自己的偏移。
    cmd.bindVertexBuffer(mesh.arena.handle(), mesh.vertex.offset());
    cmd.bindIndexBuffer(mesh.arena.handle(), mesh.index.offset());
    // 先画叠加层：它只写颜色、不写深度，先画就能让实体把「球前面那半圈」盖掉。
    if !overlays.is_empty() {
      self.bind(cmd, &self.outline);
      self.bindLights(slot, cmd, &self.outline);
      let mut lastTex: Option<u32> = None;
      for instance in overlays {
        if instance.index_count == 0 {
          continue;
        }
        self.bindTextures(cmd, &self.outline, instance.texture, &mut lastTex);
        cmd.pushConstants(self.outline.layout(), PUSH_STAGES, 0, instance.push.as_bytes());
        cmd.drawIndexed(instance.index_count, instance.firstIndex, instance.vertexOffset);
      }
    }
    // 实体：逐实例按材质选管线——`two_sided` 走不剔的那条，其余走剔背面。
    // 只在**换类**时 `bind`：同一批材质通常连着好几件，每件都绑一次等于白写命令。
    let mut boundTwo: Option<bool> = None;
    let mut lastTex: Option<u32> = None;
    for instance in instances {
      if instance.index_count == 0 {
        continue;
      }
      if boundTwo != Some(instance.twoSided) {
        let pipe = if instance.twoSided { &self.solidTwo } else { &self.solid };
        self.bind(cmd, pipe);
        self.bindLights(slot, cmd, pipe);
        // 换管线后两套描述符集都要重绑：贴图号记成「未绑过」，下面按实例重绑。
        lastTex = None;
        boundTwo = Some(instance.twoSided);
      }
      let pipe = if instance.twoSided { &self.solidTwo } else { &self.solid };
      self.bindTextures(cmd, pipe, instance.texture, &mut lastTex);
      cmd.pushConstants(pipe.layout(), PUSH_STAGES, 0, instance.push.as_bytes());
      cmd.drawIndexed(instance.index_count, instance.firstIndex, instance.vertexOffset);
    }
    self.targets.end(cmd);
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（usize，slot：整数）；（&Device，device：借用）；（&[SceneInstance]，instances：借用）
  // - 返回：（Result<(), GpuError>，结果结果）
  // - 常见使用方法：`scene::uploadIndirect(self, slot, device, instances)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn uploadIndirect( &mut self, slot: usize, device: &Device, instances: &[SceneInstance], ) -> Result<(), GpuError> {
    let cmds = IndirectCommands::from_scene(instances);
    let bytes = cmds.bytes();
    self.indirectCounts[slot] = cmds.commandCount() as u32;
    let fits = self.indirects[slot]
      .as_ref()
      .map(|buffer| buffer.size() >= bytes.len() as u64)
      .unwrap_or(false);
    if fits {
      let buffer = self.indirects[slot].as_mut().expect("上面刚保证非空");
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
    if let Some(old) = self.indirects[slot].take() {
      old.destroy();
    }
    self.indirects[slot] = Some(buffer);
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（usize，slot：整数）；（&CommandBuffer，cmd：借用）；（u32，imageIndex：整数）；（[f32; 4]，clear：定长数组）；（&[SceneInstance]，overlays：借用）；（Option<&SkyPush>，sky：可选值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::recordIndirect(self, slot, cmd, imageIndex, clear, overlays, sky)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn recordIndirect( &self, slot: usize, cmd: &CommandBuffer, imageIndex: u32, clear: [f32; 4], overlays: &[SceneInstance], sky: Option<&SkyPush>, ) {
    let (Some(framebuffer), Some(mesh), Some(indirect)) = (
      self.targets.framebuffer(slot, imageIndex),
      self.arenas[slot].as_ref(),
      self.indirects[slot].as_ref(),
    ) else {
      return;
    };
    self.targets.begin(cmd, framebuffer, clear);
    if let Some(sky) = sky {
      self.recordSky(cmd, sky);
    }
    // 两段同属一块缓冲：绑一次缓冲、各带自己的偏移。
    cmd.bindVertexBuffer(mesh.arena.handle(), mesh.vertex.offset());
    cmd.bindIndexBuffer(mesh.arena.handle(), mesh.index.offset());
    // 叠加层（选中/把手）量小，仍走 L1 逐实例；实例通道接入后再统一切间接。
    if !overlays.is_empty() {
      self.bind(cmd, &self.outline);
      self.bindLights(slot, cmd, &self.outline);
      let mut lastTex: Option<u32> = None;
      for instance in overlays {
        if instance.index_count == 0 {
          continue;
        }
        self.bindTextures(cmd, &self.outline, instance.texture, &mut lastTex);
        cmd.pushConstants(self.outline.layout(), PUSH_STAGES, 0, instance.push.as_bytes());
        cmd.drawIndexed(instance.index_count, instance.firstIndex, instance.vertexOffset);
      }
    }
    self.bind(cmd, &self.solid);
    self.bindLights(slot, cmd, &self.solid);
    // 间接批次不带逐实例贴图号：整批绑白兜底（tex 0），与不带贴图实例逐字节一致。
    let mut lastTex: Option<u32> = None;
    self.bindTextures(cmd, &self.solid, 0, &mut lastTex);
    if self.indirectCounts[slot] > 0 {
      // 整批一条间接命令：`count` 条 × 20 B，一次派发画完所有块。
      cmd.drawIndexedIndirect(
        indirect.handle(),
        0,
        self.indirectCounts[slot],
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
  fn recordSky(&self, cmd: &CommandBuffer, sky: &SkyPush) {
    // 没有天空管线（被开关关掉 / 建失败）就什么都不画：清色继续当底色，
    // 画面不会因此花掉，只是少了渐变。
    let Some(pipe) = self.sky.as_ref() else {
      return;
    };
    self.bind(cmd, pipe);
    cmd.pushConstants(pipe.layout(), PUSH_STAGES, 0, sky.as_bytes());
    // SAFETY: 命令缓冲在录制中、正处于渲染通道内，管线由本结构持有；顶点全在着色器里生成。
    unsafe {
      (self.fns.cmdDraw)(cmd.handle(), 3, 1, 0, 0);
    }
  }

  /// 绑本槽灯表（set 0 / binding 0）到**这条管线**的布局上。
  ///
  /// 为什么不放进 [`Self::bind`]：天空管线的布局是零个 set（它不读灯表），
  /// 往它上面绑描述符集是非法用法；所以只有读灯表的三条实体管线各绑一次。
  fn bindLights(&self, slot: usize, cmd: &CommandBuffer, pipeline: &GraphicsPipeline) {
    cmd.bindDescriptorSetGraphics(pipeline.layout(), self.lightSets[slot].handle());
  }

  /// 按实例贴图号绑 set 1（binding 0 / `CombinedImageSampler`）。
  ///
  /// 越界按 0（白兜底）；与上一个绑过的号相同则不重复绑。`last_tex` 记录本管线当前
  /// 已绑的表下标，换管线后由调用方置 `None` 重绑。
  fn bindTextures(&self, cmd: &CommandBuffer, pipeline: &GraphicsPipeline, texture: u32, lastTex: &mut Option<u32>) {
    let resolved = resolveTexture(texture, self.texSets.len());
    if *lastTex == Some(resolved) {
      return;
    }
    cmd.bindDescriptorSetGraphicsAt(pipeline.layout(), 1, self.texSets[resolved as usize].handle());
    *lastTex = Some(resolved);
  }

  /// 绑一条图形管线（`vkCmdBindPipeline` 的唯一出口，避免两处写错绑定点的拿错）。
  fn bind(&self, cmd: &CommandBuffer, pipeline: &GraphicsPipeline) {
    // SAFETY: 命令缓冲在录制中且处于上面开的渲染通道内；管线由本结构持有。
    unsafe {
      (self.fns.cmdBindPipeline)(cmd.handle(), GraphicsPipeline::bindPoint(), pipeline.handle());
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（usize，slot：整数）；（&CommandBuffer，cmd：借用）；（u32，imageIndex：整数）；（[f32; 4]，clear：定长数组）；（Option<&SkyPush>，sky：可选值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::recordClear(self, slot, cmd, imageIndex, clear, sky)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn recordClear( &self, slot: usize, cmd: &CommandBuffer, imageIndex: u32, clear: [f32; 4], sky: Option<&SkyPush>, ) {
    let Some(framebuffer) = self.targets.framebuffer(slot, imageIndex) else {
      return;
    };
    self.targets.begin(cmd, framebuffer, clear);
    // 空场景也要有天空：这一帧没有几何，但底色不能因此从「渐变」跳回「纯色」。
    if let Some(sky) = sky {
      self.recordSky(cmd, sky);
    }
    self.targets.end(cmd);
  }

  // - 作用：渲染通道退出布局
  // - 参数：（&self，self：借用）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`scene::finalLayout(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn finalLayout(&self) -> i32 {
    self.targets.finalLayout()
  }

  // - 作用：逆创建顺序销毁
  // - 参数：（mut self，self：值）；（&Device，device：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::destroy(self, device)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub(crate) fn destroy(mut self, device: &Device) {
    for mesh in self.arenas.iter_mut() {
      if let Some(mesh) = mesh.take() {
        mesh.arena.destroy();
      }
    }
    for indirect in self.indirects.iter_mut() {
      if let Some(indirect) = indirect.take() {
        indirect.destroy();
      }
    }
    if let Some(pipe) = self.sky.take() {
      pipe.destroy();
    }
    self.outline.destroy();
    self.solid.destroy();
    self.solidTwo.destroy();
    // 贴图：管线先死（它们引用布局），然后视图 → 采样器 → 图 → 暂存缓冲，集随池一起销毁，最后布局。
    for (entry, buffer) in self.texEntries.drain(..).zip(self.texStaging.drain(..)) {
      destroyEntry(entry, buffer, device);
    }
    self.texSets.clear();
    if let Some(pool) = self.texPool.take() {
      pool.destroy();
    }
    self.texLayout.destroy();
    // 灯表：管线先死（它们引用布局），然后集随池一起销毁，最后布局与各槽缓冲。
    self.lightPool.destroy();
    self.lightLayout.destroy();
    for buffer in self.lightBuffers {
      buffer.destroy();
    }
    // 上传用的一次性命令：先还缓冲再拆池，围栏最后收。
    self.uploadCmd.free();
    self.uploadPool.destroy();
    self.uploadFence.destroy();
    self.targets.destroy(device);
  }
}

#[cfg(test)]
#[path = "../tests_src/scene__tests.rs"]
mod tests;
