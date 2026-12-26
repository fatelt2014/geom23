// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：着色器模块装载。
//! 参数和返回：ShaderModule 由 SPIR-V 字节创建，阶段由调用方指定。
//! 一般用法：着色器在构建期编译并内嵌，运行期只做创建。
//! 用在案例：3D 案例 的视口着色器

// 落地状态（M2）：`ShaderModule` 已可创建/销毁；SPIR-V 输入是 `&[u32]`（构建期产物）。
// 产物怎么来的：本机没有 `glslc`（Vulkan SDK 装不上：`winget` 要交互式提权），
// Windows SDK 的 `dxc.exe` 是未编 SPIR-V codegen 的版本。所以内核走仓库既定做法：
// **源码 + 手写指令表生成器 + 产物三者同时入库**（`shader/gen_spirv.py` → `compute/gradient.spv`）。
// 改内核 = 改 `compute/gradient.comp`、改生成器的指令表、重跑脚本——三处不一致就是驱动报错。

use core::ptr;

use crate::GpuError;
use crate::device::Device;
use crate::ffi::vulkan::{
  DeviceFns, VK_SHADER_STAGE_COMPUTE_BIT, VK_SHADER_STAGE_FRAGMENT_BIT, VK_SHADER_STAGE_VERTEX_BIT,
  VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, VK_SUCCESS, VkDevice, VkShaderModule, VkShaderModuleCreateInfo,
};

/// 着色器阶段（建管线时用；图形与计算共用一套）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderStage {
  Vertex,
  Fragment,
  Compute,
}

impl ShaderStage {
  // - 作用：VkShaderStageFlagBits 的位值
  // - 参数：（self，self：值）
  // - 返回：（i32，整数结果）
  // - 常见使用方法：`shader::bits(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn bits(self) -> i32 {
    match self {
      Self::Vertex => VK_SHADER_STAGE_VERTEX_BIT,
      Self::Fragment => VK_SHADER_STAGE_FRAGMENT_BIT,
      Self::Compute => VK_SHADER_STAGE_COMPUTE_BIT,
    }
  }
}

/// SPIR-V 模块。**没有 `Drop`**，显式 [`ShaderModule::destroy`]（与 `Device` 同口径）。
pub struct ShaderModule {
  handle: VkShaderModule,
  device: VkDevice,
  fns: DeviceFns,
}

impl ShaderModule {
  // - 作用：是什么
  // - 参数：（&Device，device：借用）；（&[u32]，words：借用）
  // - 返回：（Result<Self, GpuError>，结果结果）
  // - 常见使用方法：`shader::create(device, words)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn create(device: &Device, words: &[u32]) -> Result<Self, GpuError> {
    if words.is_empty() {
      return Err(GpuError::Unsupported("SPIR-V 为空"));
    }
    if words[0] != 0x0723_0203 {
      return Err(GpuError::Unsupported("不是 SPIR-V（魔数不对）"));
    }
    let info = VkShaderModuleCreateInfo {
      sType: VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO,
      pNext: ptr::null(),
      flags: 0,
      codeSize: words.len() * 4,
      pCode: words.as_ptr(),
    };
    let mut handle = VkShaderModule::NULL;
    let fns = device.fns();
    // SAFETY: `info` 是本栈上的完整结构体（40 字节有断言）；`p_code` 指向 `words`，
    // 活到调用结束；`handle` 是合法出参。
    let code = unsafe { (fns.createShaderModule)(device.raw(), &info, ptr::null(), &mut handle) };
    if code != VK_SUCCESS {
      return Err(GpuError::Vk(code));
    }
    if handle.is_null() {
      return Err(GpuError::Unsupported("vkCreateShaderModule 报成功但句柄为空"));
    }
    Ok(Self {
      handle,
      device: device.raw(),
      fns: *fns,
    })
  }

  // - 作用：底层句柄
  // - 参数：（&self，self：借用）
  // - 返回：（VkShaderModule，值结果）
  // - 常见使用方法：`shader::handle(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn handle(&self) -> VkShaderModule {
    self.handle
  }

  // - 作用：是什么
  // - 参数：（self，入参）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`ShaderModule::destroy()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self) {
    // SAFETY: 句柄由本结构创建且未销毁过。
    unsafe { (self.fns.destroyShaderModule)(self.device, self.handle, ptr::null()) };
  }
}

/// M4 三角形的顶点着色器（SPIR-V 二进制，`shader/triangle.vert.spv`）。
///
/// 是什么：三个 `gl_VertexIndex` → `gl_Position`，位置用整数多项式算（不出现 bool/OpSelect）：
///   `X2 = 7*i - 3*i*i - 2`、`YI = i*i - i - 1`、`pos = (X2*0.3, YI*0.6)`。
/// 从哪来：本机没有 glslangValidator / glslc / dxc，仓库也不带 shaderc，所以由
///   `gen_spirv.py`（手写指令表）生成，产物随仓库提交；生成脚本的说明与顶点公式同源。
/// 怎么改：改位置/公式要重跑生成脚本再覆盖 `shader/triangle.vert.spv`；
///   改完用 `cargo test -p geom23-gpu` 的 `spirv_assets_are_well_formed` 兜底。
pub const TRIANGLE_VERTEX_SPV: &[u8] = include_bytes!("shader/triangle.vert.spv");

/// M4 三角形的片元着色器（SPIR-V 二进制，`shader/triangle.frag.spv`）。
///
/// 是什么：固定输出橙 `(1.0, 0.45, 0.1, 1.0)`（等价 `#FF7319` 附近），写 `Location 0`。
/// 从哪来/怎么改：同 [`TRIANGLE_VERTEX_SPV`]。
pub const TRIANGLE_FRAGMENT_SPV: &[u8] = include_bytes!("shader/triangle.frag.spv");

/// M2 计算冒烟内核（SPIR-V 二进制，`shader/compute/gradient.spv`）。
///
/// 是什么：`dst[i] = src[i] * 2.0 + 1.0`，`local_size_x = 64`，
///   `set 0 / binding 0` = 只读 SSBO，`binding 1` = 只写 SSBO。
/// 从哪来：`shader/compute/gradient.comp` 是**给人看的语义**，二进制由
///   `shader/gen_spirv.py`（手写指令表）生成；两者必须同步改。
/// 怎么改：先改 `.comp` 的式子，再改生成器里的指令表，重跑脚本，最后跑
///   `gpu_probe --stage compute` 与 `cargo test -p geom23-gpu` 兜底。
pub const COMPUTE_GRADIENT_SPV: &[u8] = include_bytes!("shader/compute/gradient.spv");

/// M5 场景顶点着色器（SPIR-V 二进制，`shader/scene.vert.spv`）。
///
/// 是什么：`location 0` = 位置、`location 1` = 法线、`location 2` = UV（`vec2`，交错步长
///   32 字节），用 256 字节推送常量做一次兰伯特着色 + 环境光，结果经 `location 0` 交给片元；
///   `location 1` 出参 `v_uv` 把顶点 UV **原样透传**给片元——不翻 V、不做任何变换（契约 §27.5）。
///   推送常量布局见 [`crate::scene::PushConstants`]：`mat4 mvp | vec4 light | vec4 base | vec4 params | …`。
/// 从哪来：同 [`TRIANGLE_VERTEX_SPV`]——`gen_spirv.py::build_scene_vert` 生成，产物入库。
/// 怎么改：改式子先改 `build_scene_vert` 的 docstring（那是唯一语义来源），再重跑脚本。
pub const SCENE_VERTEX_SPV: &[u8] = include_bytes!("shader/scene.vert.spv");
/// 属性动画 S1 的 GPU 求值内核（`shader/compute/anim_eval.spv`）。
///
/// 是什么：输入 SSBO = `[t, n] + 12 条通道数组`，输出 SSBO = 三轴位置；`local_size_x = 64`，
///   每个线程算一个节点的三条轴。布局的唯一来源是 `gpu::anim_eval::AnimEvalJob::channel_offset`。
/// 从哪来：`shader/gen_spirv.py::build_anim_eval`（docstring 里是等价 GLSL），产物入库。
/// 怎么改：改式子先改那个 docstring，再重跑脚本，跑 `gpu_probe --stage anim` 验收
///   （判据是与 `geom23-anim` 的 CPU 求值逐元素误差 < 1e-5）。
pub const COMPUTE_ANIM_EVAL_SPV: &[u8] = include_bytes!("shader/compute/anim_eval.spv");

/// M5 场景片元着色器（SPIR-V 二进制，`shader/scene.frag.spv`）。
///
/// 是什么：入参 `location 0` `v_color`、`location 1` `v_uv`；`set 1 / binding 0` 的
///   combined image sampler `u_tex` 按 `v_uv` 采样，逐通道 `v_color.k × t.k` 后各自做一次
///   sRGB 编码（`enc()` 与顶点侧同式，IEC 61966-2-1），alpha 原样写 `location 0`。
/// 为什么仍然一句推送常量都不读：本机 AMD 驱动只要片元读推送常量，
///   `vkCreateGraphicsPipelines` 就 `0xC0000005` 崩进程（最小复现是只有三个 `vec4`
///   推送成员的片元模块）；片元读描述符（set 1）是允许的。所以贴图坐标只走 varying
///   `v_uv`，片元不碰推送常量。`u_tex` 是 `UniformConstant`，不进 `OpEntryPoint`
///   接口表（SPIR-V 1.0 口径）。
/// 从哪来/怎么改：同 [`SCENE_VERTEX_SPV`]。
pub const SCENE_FRAGMENT_SPV: &[u8] = include_bytes!("shader/scene.frag.spv");

/// 天空顶点着色器（`shader/sky.vert.spv`）：不取顶点缓冲，用 `gl_VertexIndex` 铺满全屏。
///
/// 是什么：出一条覆盖整个裁剪体的大三角形（`(-1,-1) (3,-1) (-1,3)`），**在这里**用
///   `inv_vp`（推送常量，96 字节）把两个 NDC 点 `(x,y,0)`/`(x,y,1)` 反解成世界点，
///   再把「远点、近点、两端色」四个 varying 交给片元。
/// 为什么逆矩阵乘法放在顶点：本机 AMD 驱动只要**片元**读推送常量，`vkCreateGraphicsPipelines`
///   就 `0xC0000005` 崩进程（最小复现是只有三个 `vec4` 推送成员的片元模块）。所以片元一句
///   推送常量都不读，只吃 varying。
/// 为什么 `gl_Position` 的 y 原样写、不自己取反：交进来的 `inv_vp` 已经是 `(flip_y · VP)⁻¹`
///   （`gpu/viewport.rs` 每帧 `flip_y() * camera.view_projection()`），Y 翻转折在矩阵里；
///   再取反一次就是「上下颠倒的天空」（2026-12-16 实测过一版，已回退）。
/// 从哪来：`gen_spirv.py::build_sky_vert`（docstring 是等价 GLSL）。
/// 怎么改：改语义先改那个 docstring，再重跑脚本；产物入库，跑 `spirv_assets_are_well_formed`。
pub const SKY_VERTEX_SPV: &[u8] = include_bytes!("shader/sky.vert.spv");

/// 天空片元着色器（`shader/sky.frag.spv`）：逐像素反解视线算渐变，替代「一色清屏」。
///
/// 是什么：`dir = normalize(v_far - v_near)`、`t = max(dir.z,0)^0.45` → 天顶↔地平插值 →
///   暖调权重 → sRGB 编码，与 CPU `SkyGradient::color` + `Rgba::to_srgb8` 逐项同式。
/// **两个已经踩过的坑，改这个模块前必须先读**：
/// 1. 这里不能读推送常量（AMD 崩管线，见 [`SKY_VERTEX_SPV`]）；
/// 2. `OpConstant` 必须落在模块全局区——`gen_spirv.py::Assembler` 会把「函数体内就地
///    `const(...)`」自动挪到第一条 `OpFunction` 之前；常量留在函数体里时驱动不报错、
///    但读到的是 0，现象是整幅天空算成纯黑（2026-12-16 定位）。
/// 从哪来/怎么改：同 [`SKY_VERTEX_SPV`]（`gen_spirv.py::build_sky_frag`）。
pub const SKY_FRAGMENT_SPV: &[u8] = include_bytes!("shader/sky.frag.spv");

/// 生成器自检内核 A（`shader/compute/selfcheck.spv`）：`out[i] = in[i] * 2.0 + 1.0`。
///
/// 是什么：与 [`COMPUTE_GRADIENT_SPV`] 同式**但由 `spirv.py` 生成器出**，用途只有一条：
///   证明生成器的类型登记、常量缓存与 SSBO 索引是对的（手写指令表那条证明不了生成器）。
/// 从哪来：`shader/selftest_spirv.py::build_selfcheck`。
/// 怎么改：改式子要同时改那个脚本并重跑；跑 `gpu_probe --stage builder` 验收。
pub const COMPUTE_SELFCHECK_SPV: &[u8] = include_bytes!("shader/compute/selfcheck.spv");

/// 生成器自检内核 B（`shader/compute/loopcheck.spv`）：循环 8 次累加 + 一条条件块 + `sqrt`。
///
/// 是什么：`out[0] = Σ_{i<8} 0.5i (+ 1 若 in[0] > 0)`、`out[1] = sqrt(16)`，
///   覆盖 `spirv.py` 的 `loop` / `if_` / 扩展集三条路径。控制流写错的代价是驱动崩进程或
///   设备丢失，所以它单独一条内核，不和算术自检混在一起。
/// 从哪来：`shader/selftest_spirv.py::build_loopcheck`。
/// 怎么改：同上，跑 `gpu_probe --stage builder` 验收。
pub const COMPUTE_LOOPCHECK_SPV: &[u8] = include_bytes!("shader/compute/loopcheck.spv");

/// 二维 GPU 档顶点着色器（`shader/canvas2d.vert.spv`）：`in vec2 pos (loc 0) + in vec4 col (loc 1)`
///   → `gl_Position = vec4(pos, 0, 1)` + `out vec4 v_col (loc 0)`。
/// 从哪来：`shader/gen_canvas2d.py`（直接按 SPIR-V 二进制指令表手写，无第三方编译器）。
pub const CANVAS2D_VERTEX_SPV: &[u8] = include_bytes!("shader/canvas2d.vert.spv");
/// 二维 GPU 档片元着色器（`shader/canvas2d.frag.spv`）：`in vec4 v_col → out vec4 o_color = v_col`。
/// 混合走管线固定功能（`SRC_ALPHA / ONE_MINUS_SRC_ALPHA`）；从哪来：`shader/gen_canvas2d.py`。
pub const CANVAS2D_FRAGMENT_SPV: &[u8] = include_bytes!("shader/canvas2d.frag.spv");

/// V2 GPU 多弹射路径追踪 compute 内核（迁自 V2 `03_product/renderer/raytrace/shaders/raytrace_v2.spv`）。
///
/// 是什么：与 CPU 积分器同式的 Vulkan compute 内核（Cook-Torrance / NEE + MIS / 多弹射 / RR /
/// firefly 抑制；参数表布局与 `shader/raytrace/gen_v2.py` 一一对应）。
/// 从哪来/怎么改：`shader/raytrace/gen_v2.py`（依赖同目录上层 `spirv.py`），产出
/// `shader/raytrace/raytrace_v2.spv` 与本常量，GLES 回退源码为 `shader/raytrace/raytrace_v2_gles.glsl`。
pub const RAYTRACE_V2_SPV: &[u8] = include_bytes!("shader/raytrace/raytrace_v2.spv");
/// 同上内核的 GLES ES 3.0 片元着色器源码（`drawScene` 之外的 compute 回退路径）。
pub const RAYTRACE_V2_GLES: &str = include_str!("shader/raytrace/raytrace_v2_gles.glsl");

#[cfg(test)]
#[path = "../tests_src/shader__tests.rs"]
mod tests;
