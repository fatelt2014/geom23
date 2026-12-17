// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GLES 档的场景通路——一份合并网格 + 实例表，逐实例改 uniform 后 `glDrawElements`。
//! 参数和返回：入口是 [`SceneProgram::build`] / [`SceneProgram::draw`]。
//! 一般用法：`GlesPresenter` 建上下文后建一次程序，每帧 `draw(mesh, instances)`。
//! 用在案例：3D 案例 的「GPU(GLES)」档画真场景。

use std::io;

use crate::gles::ffi;
use crate::gles::ffi::Gl;
use crate::scene::{SceneInstance, SceneMesh};

/// 逐实例提交的 GL 调用计数（台账 #8）。
///
/// 现状（ES 2.0 客户端数组路径）：每个实例 1 次 `glUniformMatrix4fv`（`u_mvp`）
/// + 11 次 `glUniform4fv`（`u_base/u_params/u_extra/u_anim/u_sky` 与
/// `u_model0..2`/`u_nmat0..2`）= 12 个 uniform 槽位各写一次 + 1 次 `glDrawElements`；
/// 另有每帧 2 次（灯表表头 `u_lcount` + 灯表本体 `u_lights`，见 [`UNIFORM_CALLS_PER_FRAME`]）。
/// UBO 化后这些逐实例 uniform 写应被一次缓冲子数据更新 + 一次绑定替代，
/// 该计数用于在窗口档/旁路读数里对照改造前后的调用密度。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneSubmitCounters {
    /// 本帧累计的 uniform 写入次数（`instances × 12` + 每帧 2）。
    pub uniform_calls: u64,
    /// 本帧累计的 draw 调用次数（每实例一次 `glDrawElements`）。
    pub draw_calls: u64,
}

/// 每个实例的 uniform 槽位数：`u_mvp/u_base/u_params/u_extra/u_anim/u_sky/u_spec` 加
/// `u_model0..2` / `u_nmat0..2`（问题 3 的世界空间着色），共 13 个。
/// `u_sky` 是环境项的地平色 + 开关，逐实例递——与 Vulkan 推送常量同位。
///
/// **灯表不在逐实例里**（规范 §29.3）：它一帧一份，走 [`UNIFORM_CALLS_PER_FRAME`]。
/// 改造前这里有 13 个（多一个单灯通道 `u_light`），灯表整表进 GPU 后那一格被 32 个
/// `vec4` 的 `u_lights` 取代——按调用次数算是每帧 2 次，不随实例增长。
pub const UNIFORM_SLOTS_PER_INSTANCE: u64 = 13;

/// 每帧**一次**的 uniform 调用数：`u_lcount`（1 次）+ `u_lights`（`glUniform4fv` 一次写 40 个 `vec4`）。
pub const UNIFORM_CALLS_PER_FRAME: u64 = 2;

/// 本档天空渐变的四个角（三角形带，NDC）：覆盖整个裁剪体。
const SKY_QUAD: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];

/// GLES 档的天空渐变程序。
///
/// 是什么：一个独立的小程序 —— 全屏四边形 + 逐像素反解视线。
/// 用在哪：`GlesPresenter::draw_scene_inner` 清屏之后、场景之前调 [`SkyProgram::draw`]。
/// 为什么单独一个程序而不是塞进场景着色器：场景是逐顶点着色，天空必须逐像素
/// （只有像素才知道自己对应哪条视线），两者没法共用一条顶点着色路径。
pub struct SkyProgram {
    program: ffi::GlUint,
    a_pos: ffi::GlInt,
    u_inv_vp: ffi::GlInt,
    /// `rgb` = 天顶色，`a` = 暖调权重。
    u_zen: ffi::GlInt,
    /// `rgb` = 地平色。
    u_hor: ffi::GlInt,
}

impl SkyProgram {
    /// 是什么：编译链接天空程序并取齐三个 uniform 槽位。
    /// 参数：`gl` 已 `make_current` 的入口表。
    /// 返回：程序句柄 + 槽位；编译/链接失败带驱动 info log。
    /// 用在哪：`GlesPresenter::build`（建上下文之后，与场景程序并列）。
    pub fn build(gl: &Gl) -> io::Result<Self> {
        // SAFETY: 当前上下文由调用方保证；字符串以 NUL 结尾，槽位名都是着色器里真有的。
        unsafe {
            let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::SKY_VERT_GLSL)?;
            let fs = super::compile(gl, ffi::GL_FRAGMENT_SHADER, ffi::SKY_FRAG_GLSL)?;
            let program = (gl.create_program)();
            (gl.attach_shader)(program, vs);
            (gl.attach_shader)(program, fs);
            (gl.link_program)(program);
            let mut ok = 0i32;
            (gl.get_programiv)(program, ffi::GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                return Err(io::Error::other("GLES 天空程序链接失败"));
            }
            let a_pos = (gl.get_attrib_location)(program, c"a_pos".as_ptr());
            let u_inv_vp = (gl.get_uniform_location)(program, c"u_inv_vp".as_ptr());
            let u_zen = (gl.get_uniform_location)(program, c"u_zen".as_ptr());
            let u_hor = (gl.get_uniform_location)(program, c"u_hor".as_ptr());
            if a_pos < 0 || u_inv_vp < 0 || u_zen < 0 || u_hor < 0 {
                return Err(io::Error::other("GLES 天空程序缺槽位"));
            }
            Ok(Self {
                program,
                a_pos,
                u_inv_vp,
                u_zen,
                u_hor,
            })
        }
    }

    /// 是什么：画一层全屏渐变（调用方负责清屏与深度状态；本函数不动深度）。
    /// 参数：`gl`；`push` 逆视图投影 + 两端色（与 Vulkan 推送常量同一份数据）。
    /// 返回：无（GL 错误由调用方 `checkpoint` 收）。
    pub fn draw(&self, gl: &Gl, push: &crate::scene::SkyPush) {
        // SAFETY: 上下文由调用方保证；`SKY_QUAD` 在调用期间被驱动直读，生命周期覆盖整次绘制。
        unsafe {
            (gl.use_program)(self.program);
            (gl.uniform_matrix4fv)(self.u_inv_vp, 1, 0, push.inv_vp.as_ptr());
            (gl.uniform4fv)(self.u_zen, 1, push.zenith.as_ptr());
            (gl.uniform4fv)(self.u_hor, 1, push.horizon.as_ptr());
            (gl.enable_vertex_attrib_array)(self.a_pos as u32);
            (gl.vertex_attrib_pointer)(
                self.a_pos as u32,
                2,
                ffi::GL_FLOAT,
                0,
                0,
                SKY_QUAD.as_ptr() as *const _,
            );
            (gl.draw_arrays)(ffi::GL_TRIANGLE_STRIP, 0, 4);
            // 不复位属性数组：`SKY_QUAD` 是 `'static`，指针不会失效；场景程序每次 draw
            // 都自己重设属性指针与开关，所以留着这个开着的槽位不会被它读到错数据。
        }
    }
}
/// 每个实例的 draw 次数（逐实例 `glDrawElements`）。
pub const DRAW_CALLS_PER_INSTANCE: u64 = 1;

/// 纯算术：给定有效实例数，返回该路径每帧的 uniform/draw 调用数。
///
/// 与 [`SceneProgram::draw`] 循环里的真实自增同口径；b_submit 等无 GL 上下文的
/// 旁路读数也用它，避免另写一份会漂移的公式。
pub fn submit_calls(instances: usize) -> SceneSubmitCounters {
    let frame_level = if instances == 0 { 0 } else { UNIFORM_CALLS_PER_FRAME };
    SceneSubmitCounters {
        uniform_calls: UNIFORM_SLOTS_PER_INSTANCE * instances as u64 + frame_level,
        draw_calls: DRAW_CALLS_PER_INSTANCE * instances as u64,
    }
}

/// 一个实例在 std140 UBO 块里的字节数：`mat4`(64) + 11 个 `vec4`(各 16) = 240 B，
/// 全部 16 字节对齐，与 [`crate::scene::PushConstants`] 同序。
///
/// 台账 #8：UBO 化后每帧只需一次整块（或脏区间）上传，替代每实例 13 次 uniform 写。
/// deepseek发现问题-20161215：问题 3，新增 `model` / `nmat` 各三个 `vec4`（世界空间着色），
/// 块从 144 长到 240。
/// 注意：`PushConstants` 现在多了末尾 `sky`（256 B），这条 UBO 计划路径**还是 240**——
/// 它尚未接 FFI，真实上传走的是逐实例 `u_sky`。将来真接 UBO 要一并改 256 并补 `sky` 字段。
pub const INSTANCE_BLOCK_STRIDE: usize = 240;

/// std140 实例块的 CPU 侧镜像（字段顺序与 `PushConstants` 一致）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanceBlock {
    pub mvp: [f32; 16],
    pub light: [f32; 4],
    pub base: [f32; 4],
    pub params: [f32; 4],
    pub extra: [f32; 4],
    pub anim: [f32; 4],
    pub model: [[f32; 4]; 3],
    pub nmat: [[f32; 4]; 3],
}

impl InstanceBlock {
    /// 从逐实例推送常量构造 UBO 块。
    pub fn from_push(p: &crate::scene::PushConstants) -> Self {
        Self {
            mvp: p.mvp,
            light: p.light,
            base: p.base,
            params: p.params,
            extra: p.extra,
            anim: p.anim,
            model: p.model,
            nmat: p.nmat,
        }
    }

    /// 小端写入 `out`（长度必须 ≥ [`INSTANCE_BLOCK_STRIDE`]）。
    pub fn write_le(&self, out: &mut [u8]) {
        let mut off = 0;
        let mut slices: Vec<&[f32]> = vec![
            self.mvp.as_slice(),
            self.light.as_slice(),
            self.base.as_slice(),
            self.params.as_slice(),
            self.extra.as_slice(),
            self.anim.as_slice(),
        ];
        for row in &self.model {
            slices.push(row.as_slice());
        }
        for row in &self.nmat {
            slices.push(row.as_slice());
        }
        for slice in slices {
            for v in slice {
                out[off..off + 4].copy_from_slice(&v.to_le_bytes());
                off += 4;
            }
        }
        debug_assert_eq!(off, INSTANCE_BLOCK_STRIDE);
    }
}

/// 把 N 个实例打包成连续 UBO 字节（复用调用方缓冲，避免每帧分配）。
pub fn pack_instance_blocks(instances: &[SceneInstance], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(instances.len() * INSTANCE_BLOCK_STRIDE);
    let mut block = [0u8; INSTANCE_BLOCK_STRIDE];
    for inst in instances {
        InstanceBlock::from_push(&inst.push).write_le(&mut block);
        out.extend_from_slice(&block);
    }
}

/// UBO/VAO 改造涉及的 GL 调用（无 GL 上下文也能在单测里断言调用序列）。
///
/// 真实 FFI 入口（`glGenVertexArrays`/`glBindVertexArray`/`glGetUniformBlockIndex`/
/// `glUniformBlockBinding`/`glBindBufferBase`/`glBufferSubData` 等）当前未在
/// `gles/ffi.rs` 声明，且场景着色器仍是 GLSL ES 1.00 逐 uniform 路径；因此本枚举
/// 是「接线前的可执行规格」，不是已下发的 GL 调用（台账 #8 维持 ◐）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlesCall {
    /// 一次性：生成并绑定 VAO，固化 pos/normal 两个属性。
    GenVertexArrays,
    BindVertexArray,
    EnableVertexAttribArray,
    VertexAttribPointer,
    /// 一次性：生成 UBO、查块索引、绑定到固定 binding point、分配存储。
    GenBuffers,
    GetUniformBlockIndex,
    UniformBlockBinding,
    BindBufferBase,
    BufferData,
    /// 每帧：把实例块字节上传到 UBO（或脏区间子数据）。
    BufferSubData,
    /// 每帧：一次（或按块的）索引绘制。
    DrawElements,
}

/// 静态网格的 VAO 建立序列：1 次生成/绑定，pos、normal 各一次 enable+pointer。
pub fn vao_setup_calls() -> Vec<GlesCall> {
    vec![
        GlesCall::GenVertexArrays,
        GlesCall::BindVertexArray,
        GlesCall::EnableVertexAttribArray,
        GlesCall::VertexAttribPointer,
        GlesCall::EnableVertexAttribArray,
        GlesCall::VertexAttribPointer,
    ]
}

/// 程序级 UBO 建立序列（每程序一次）。`block_index` 来自 `glGetUniformBlockIndex`，
/// `binding_point` 是 `glUniformBlockBinding` 与 `glBindBufferBase` 共用的槽位。
pub fn ubo_setup_calls() -> Vec<GlesCall> {
    vec![
        GlesCall::GenBuffers,
        GlesCall::GetUniformBlockIndex,
        GlesCall::UniformBlockBinding,
        GlesCall::BindBufferBase,
        GlesCall::BufferData,
    ]
}

/// 一帧 UBO 上传的字节数与每帧调用序列。
///
/// 替代旧路径的 `6 × instances` 次 uniform 写：UBO 化后每帧一次 `BufferSubData`
/// （脏区间时可只传变化段），绘制仍按块/实例组织。
pub fn ubo_frame_plan(instances: usize) -> (usize, Vec<GlesCall>) {
    (
        instances * INSTANCE_BLOCK_STRIDE,
        vec![GlesCall::BufferSubData],
    )
}

/// 着色程序 + 槽位表。ES 2.0 就能跑（着色器是 GLSL ES 1.00，索引走客户端数组）。
pub struct SceneProgram {
    program: ffi::GlUint,
    a_pos: ffi::GlInt,
    a_normal: ffi::GlInt,
    u_mvp: ffi::GlInt,
    /// 灯表表头：`x` = 盏数（每帧一次）。
    u_lcount: ffi::GlInt,
    /// 灯表本体：40 个 `vec4` = 8 槽 × 5（每帧一次，`glUniform4fv(count = 40)`）。
    u_lights: ffi::GlInt,
    u_base: ffi::GlInt,
    u_params: ffi::GlInt,
    /// `x` = 粗糙度（与 CPU 档 `SurfaceParams::roughness` 同一个数，`gain = (1−r)²` 在着色器里算）。
    u_extra: ffi::GlInt,
    /// 浮动位移：`x` 秒 / `y` 振幅 / `z` 相位（与 Vulkan 档同一个 `PushConstants::anim`）。
    u_anim: ffi::GlInt,
    /// 模型矩阵三行（平移在 `.w`）与逆转置法线矩阵三行。
    /// deepseek发现问题-20161215：问题 3，着色改到世界空间后必须把这两个矩阵递进去。
    u_model: [ffi::GlInt; 3],
    u_nmat: [ffi::GlInt; 3],
    /// 环境项：`rgb` = 地平色、`a` = 方向色 + 双面 + 镜面工作流三位（同 Vulkan
    /// `PushConstants::sky_flag_with_spec`；天顶色借 `u_nmat*.w` 走）。
    u_sky: ffi::GlInt,
    /// 材质镜面工作流色：`rgb` = `specularColor`（`SceneInstance::specular_color`，
    /// 镜面工作流 F0 = 0.08·rgb）；`.a` 与 `u_gles.z` 同一位（兼容保留）。
    u_spec: ffi::GlInt,
    /// GLES 专用参数槽：`x` 环境光、`y` ior、`z` 镜面工作流位、`w` Dome 漫反射权重。
    /// 推送常量的 `params` 第四分量放的是灯色，GLES 逐灯色走的是灯表，两者不能共用一槽。
    u_gles: ffi::GlInt,
    /// 台账 #8：最近一次 `draw` 的逐实例 GL 调用计数（每帧 draw 前清零）。
    counters: SceneSubmitCounters,
    /// 台账 #8：最近一帧按 UBO 块布局**计划上传**的字节数（`instances*144`）。
    /// 真实 `glBufferSubData` 尚未接 FFI，这里先把可测的上传量与打包路径接到
    /// 每帧调用点；窗口档/旁路读数可据此对照旧 uniform 路径的 34 MB/帧通道量。
    planned_ubo_upload_bytes: u64,
}

impl SceneProgram {
    /// 是什么：编译链接场景程序并取齐全部槽位。
    /// 参数：`gl` 已 `make_current` 的入口表。
    /// 返回：程序句柄 + 槽位；编译/链接失败带驱动 info log。
    /// 用在哪：`GlesPresenter::for_window`（建上下文之后）。
    pub fn build(gl: &Gl) -> io::Result<Self> {
        // SAFETY: 当前上下文由调用方保证；字符串以 NUL 结尾，槽位名都是本文件里的着色器里真有的。
        unsafe {
            let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::SCENE_VERT_GLSL)?;
            let fs = super::compile(gl, ffi::GL_FRAGMENT_SHADER, ffi::SCENE_FRAG_GLSL)?;
            let program = (gl.create_program)();
            (gl.attach_shader)(program, vs);
            (gl.attach_shader)(program, fs);
            (gl.link_program)(program);
            let mut ok = 0i32;
            (gl.get_programiv)(program, ffi::GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                return Err(io::Error::other("GLES 场景程序链接失败"));
            }
            let a_pos = (gl.get_attrib_location)(program, c"a_pos".as_ptr());
            let a_normal = (gl.get_attrib_location)(program, c"a_normal".as_ptr());
            let u_mvp = (gl.get_uniform_location)(program, c"u_mvp".as_ptr());
            let u_lcount = (gl.get_uniform_location)(program, c"u_lcount".as_ptr());
            let u_lights = (gl.get_uniform_location)(program, c"u_lights".as_ptr());
            let u_base = (gl.get_uniform_location)(program, c"u_base".as_ptr());
            let u_params = (gl.get_uniform_location)(program, c"u_params".as_ptr());
            let u_extra = (gl.get_uniform_location)(program, c"u_extra".as_ptr());
            let u_anim = (gl.get_uniform_location)(program, c"u_anim".as_ptr());
            // deepseek发现问题-20161215：问题 3，世界空间着色要的三行模型矩阵与三行逆转置法线矩阵。
            let u_model = [
                (gl.get_uniform_location)(program, c"u_model0".as_ptr()),
                (gl.get_uniform_location)(program, c"u_model1".as_ptr()),
                (gl.get_uniform_location)(program, c"u_model2".as_ptr()),
            ];
            let u_nmat = [
                (gl.get_uniform_location)(program, c"u_nmat0".as_ptr()),
                (gl.get_uniform_location)(program, c"u_nmat1".as_ptr()),
                (gl.get_uniform_location)(program, c"u_nmat2".as_ptr()),
            ];
            let u_sky = (gl.get_uniform_location)(program, c"u_sky".as_ptr());
            let u_spec = (gl.get_uniform_location)(program, c"u_spec".as_ptr());
            let u_gles = (gl.get_uniform_location)(program, c"u_gles".as_ptr());
            if a_pos < 0 || a_normal < 0 {
                return Err(io::Error::other("GLES 场景程序缺顶点属性"));
            }
            if u_mvp < 0 || u_lcount < 0 || u_lights < 0 || u_base < 0 || u_params < 0 || u_extra < 0 || u_anim < 0 {
                return Err(io::Error::other("GLES 场景程序缺 uniform"));
            }
            if u_model.iter().any(|&l| l < 0) || u_nmat.iter().any(|&l| l < 0) {
                return Err(io::Error::other("GLES 场景程序缺矩阵 uniform"));
            }
            if u_sky < 0 {
                return Err(io::Error::other("GLES 场景程序缺环境项 uniform"));
            }
            if u_spec < 0 {
                return Err(io::Error::other("GLES 场景程序缺材质镜面 uniform"));
            }
            if u_gles < 0 {
                return Err(io::Error::other("GLES 场景程序缺参数槽 uniform"));
            }
            Ok(Self {
                program,
                a_pos,
                a_normal,
                u_mvp,
                u_lcount,
                u_lights,
                u_base,
                u_params,
                u_extra,
                u_anim,
                u_model,
                u_nmat,
                u_sky,
                u_spec,
                u_gles,
                counters: SceneSubmitCounters::default(),
                planned_ubo_upload_bytes: 0,
            })
        }
    }

    /// 是什么：按实例表把整份网格画一遍（调用方负责清屏/清深度与 `swap_buffers`）。
    /// 参数：`gl`；`mesh` 共享网格（已合并）；`instances` 每项一次 draw。
    /// 返回：无（GL 错误由调用方 `checkpoint` 收）。
    /// 用在哪：`GlesPresenter::draw_scene`。
    ///
    /// 顶点与下标都走**客户端数组**：`positions` / `indices` 在调用期间被驱动直接读，
    /// 不建 VBO/IBO，省掉一整套缓冲生命周期。
    pub fn draw(
        &mut self,
        gl: &Gl,
        mesh: &SceneMesh<'_>,
        instances: &[SceneInstance],
        lights: &crate::scene::LightTable,
    ) {
        // 每帧从空表起计数（与 Presenter::drain_frame_counters 同思路）。
        self.counters = SceneSubmitCounters::default();
        // 台账 #8：无论走旧 uniform 路径还是将来的 UBO 路径，都先算出本帧 UBO
        // 计划上传量（真实下发待 FFI/ES3 着色器接通）。空表为 0。
        self.planned_ubo_upload_bytes =
            ubo_frame_plan(instances.len()).0 as u64;
        if mesh.positions.is_empty() || instances.is_empty() {
            return;
        }
        // 灯表：**每帧一次**，不随实例重复（这是「整表进 GPU」在 GLES 侧的落点）。
        // `u_lights` 是 `vec4[40]`，一次 `glUniform4fv(count = 40)` 把 8 槽 × 5 vec4 全递上去；
        // 空槽在 CPU 侧已清零，着色器按 `u_lcount.x` 提前退出，不会读到脏槽。
        let light_bytes = lights.bytes();
        let mut light_rows = [0.0f32; 40 * 4];
        for (index, row) in light_rows.iter_mut().enumerate() {
            let at = 16 + index * 4;
            *row = f32::from_le_bytes([
                light_bytes[at],
                light_bytes[at + 1],
                light_bytes[at + 2],
                light_bytes[at + 3],
            ]);
        }
        let light_count = [lights.len() as f32, 0.0, 0.0, 0.0];
        // SAFETY: 上下文由调用方保证；两个指针指向 `mesh` 的切片，生命周期覆盖整个调用。
        unsafe {
            (gl.use_program)(self.program);
            (gl.uniform4fv)(self.u_lcount, 1, light_count.as_ptr());
            (gl.uniform4fv)(self.u_lights, 40, light_rows.as_ptr());
            self.counters.uniform_calls += UNIFORM_CALLS_PER_FRAME;
            // 剔除按材质逐实例选（规范 §29.2）：缺省剔背面，双面那件临时关掉，画完还原。
            // 只在**换类**时改状态——同一批材质连着好几件，每件都改一次等于白写命令。
            let mut bound_two: Option<bool> = None;
            for instance in instances {
                if bound_two != Some(instance.two_sided) {
                    if instance.two_sided {
                        (gl.disable)(ffi::GL_CULL_FACE);
                    } else {
                        (gl.enable)(ffi::GL_CULL_FACE);
                    }
                    bound_two = Some(instance.two_sided);
                }
                let push = &instance.push;
                (gl.uniform_matrix4fv)(self.u_mvp, 1, 0, push.mvp.as_ptr());
                (gl.uniform4fv)(self.u_base, 1, push.base.as_ptr());
                (gl.uniform4fv)(self.u_extra, 1, push.extra.as_ptr());
                // `u_gles`：`x` 环境光（同 `params.x`）、`y` ior（`light.x`）、`z` 镜面工作流位
                // （`sky.a` 的第 3 位，与 Vulkan 同一位）、`w` Dome 漫反射权重（`params.y`，
                // 镜面权重 = 1 − 它；与 Vulkan `params.y` 同源）。
                // `u_spec`：`rgb` = `specularColor`（实例字段，来自 `SurfaceParams::specular_color`；
                // 镜面工作流 F0 = 0.08·rgb）。`.a` 保留为标志位（0 = 金属工作流）。
                let ior = if push.light[0].is_finite() { push.light[0].clamp(1.0, 4.0) } else { 1.5 };
                let workflow = if push.sky[3].is_finite() && (push.sky[3] as u32 & 4) != 0 { 1.0 } else { 0.0 };
                let dome_diff = if push.params[1].is_finite() { push.params[1].clamp(0.0, 1.0) } else { 1.0 };
                let gles = [push.params[0], ior, workflow, dome_diff];
                (gl.uniform4fv)(self.u_gles, 1, gles.as_ptr());
                let s = instance.specular_color;
                let spec = [s[0], s[1], s[2], workflow];
                (gl.uniform4fv)(self.u_spec, 1, spec.as_ptr());
                // 浮动位移的三元组（t / 振幅 / 相位），位置与 Vulkan 档的推送常量同一口径。
                (gl.uniform4fv)(self.u_anim, 1, push.anim.as_ptr());
                // deepseek发现问题-20161215：问题 3，模型矩阵三行 + 逆转置法线矩阵三行，
                // 顶点着色器据此把顶点/法线换到世界空间（ES 1.00 没有 push constant，只能逐
                // uniform 递；六个槽位与 Vulkan 推送常量的 144..240 段一一对应）。
                for slot in 0..3 {
                    (gl.uniform4fv)(self.u_model[slot], 1, push.model[slot].as_ptr());
                    (gl.uniform4fv)(self.u_nmat[slot], 1, push.nmat[slot].as_ptr());
                }
                // 环境项的地平色与开关（天顶色已在 `push.nmat[*].w` 里跟着上面三条递上去）。
                (gl.uniform4fv)(self.u_sky, 1, push.sky.as_ptr());
                self.counters.uniform_calls += UNIFORM_SLOTS_PER_INSTANCE;
                (gl.enable_vertex_attrib_array)(self.a_pos as u32);
                (gl.enable_vertex_attrib_array)(self.a_normal as u32);
                (gl.vertex_attrib_pointer)(
                    self.a_pos as u32,
                    3,
                    ffi::GL_FLOAT,
                    0,
                    0,
                    mesh.positions.as_ptr().cast(),
                );
                (gl.vertex_attrib_pointer)(
                    self.a_normal as u32,
                    3,
                    ffi::GL_FLOAT,
                    0,
                    0,
                    mesh.normals.as_ptr().cast(),
                );
                let first = instance.first_index as usize;
                (gl.draw_elements)(
                    ffi::GL_TRIANGLES,
                    instance.index_count as i32,
                    ffi::GL_UNSIGNED_INT,
                    mesh.indices[first..].as_ptr().cast(),
                );
                self.counters.draw_calls += DRAW_CALLS_PER_INSTANCE;
            }
            // 画完还原缺省剔背面（规范 §29.2）：双面件会在循环里临时 `glDisable(CULL_FACE)`，
            // 不还原会把关闭态泄漏给同上下文后续绘制；下一帧 `draw_scene_inner` 也会重设，
            // 这里显式恢复，让 `draw` 自身的 GL 状态契约闭合。
            (gl.enable)(ffi::GL_CULL_FACE);
        }
    }

    /// 最近一次 [`SceneProgram::draw`] 的逐实例 GL 调用计数（不清零）。
    pub fn submit_counters(&self) -> SceneSubmitCounters {
        self.counters
    }

    /// 取走计数并清零（窗口档/旁路读数用）。
    pub fn take_submit_counters(&mut self) -> SceneSubmitCounters {
        core::mem::take(&mut self.counters)
    }

    /// 最近一帧的 UBO 计划上传字节数（台账 #8；尚未真实下发 GL）。
    pub fn planned_ubo_upload_bytes(&self) -> u64 {
        self.planned_ubo_upload_bytes
    }

    /// 销毁程序（上下文尚在时调用；`glDeleteProgram` 在 ES 3.0 子集表里）。
    pub fn destroy(self, gl3: &ffi::Gl3) {
        // SAFETY: 上下文由调用方保证；句柄只在这里被释放一次。
        unsafe {
            (gl3.delete_program)(self.program);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 计数公式必须与 `draw` 循环里的自增同口径：每实例 12 个 uniform 槽位、1 次 draw。
    #[test]
    fn submit_counts_match_per_instance_loop() {
        assert_eq!(
            submit_calls(0),
            SceneSubmitCounters {
                uniform_calls: 0,
                draw_calls: 0
            }
        );
        let c = submit_calls(245);
        assert_eq!(c.draw_calls, 245 * DRAW_CALLS_PER_INSTANCE);
        // 13 个逐实例槽位 + 每帧 2 次（灯表表头 `u_lcount` + 灯表本体 `u_lights[40]`）。
        assert_eq!(c.uniform_calls, 245 * 13 + UNIFORM_CALLS_PER_FRAME);
        assert_eq!(c.uniform_calls, 3187);
        assert_eq!(c.draw_calls, 245);
    }

    #[test]
    fn instance_block_is_240_bytes_and_roundtrips_le() {
        // deepseek发现问题-20161215：问题 3，块里多了 model / nmat 各三行，144 → 240。
        assert_eq!(INSTANCE_BLOCK_STRIDE, 240);
        let b = InstanceBlock {
            mvp: [1.0; 16],
            light: [2.0, 3.0, 4.0, 5.0],
            base: [6.0; 4],
            params: [7.0; 4],
            extra: [8.0; 4],
            anim: [9.0; 4],
            model: [[10.0; 4], [11.0; 4], [12.0; 4]],
            nmat: [[13.0; 4], [14.0; 4], [15.0; 4]],
        };
        let mut bytes = [0u8; INSTANCE_BLOCK_STRIDE];
        b.write_le(&mut bytes);
        // 小端首字节：1.0f32 = 0x3f800000。
        assert_eq!(&bytes[0..4], &[0x00, 0x00, 0x80, 0x3f]);
        // anim 最后一个分量 9.0f32 = 0x41100000，落在 140..144（世界空间矩阵从这里开始）。
        assert_eq!(&bytes[140..144], &[0x00, 0x00, 0x10, 0x41]);
        // model 第 0 行末字 10.0f32 = 0x41200000 → 156..160；nmat 末行末字 15.0f32 → 236..240。
        assert_eq!(&bytes[156..160], &[0x00, 0x00, 0x20, 0x41]);
        assert_eq!(&bytes[236..240], &[0x00, 0x00, 0x70, 0x41]);
    }

    #[test]
    fn ubo_frame_uploads_one_block_per_instance_and_replaces_uniform_loop() {
        let (bytes, ops) = ubo_frame_plan(245);
        assert_eq!(bytes, 245 * INSTANCE_BLOCK_STRIDE);
        // deepseek发现问题-20161215：问题 3，块 144 → 240（多了 model / nmat 六行）：245 × 240。
        assert_eq!(bytes, 58800);
        // 每帧只有一次缓冲子数据上传，而不是 245×13+2=3187 次 uniform 写（`u_spec` 多一格）。
        assert_eq!(ops, vec![GlesCall::BufferSubData]);
        assert_eq!(submit_calls(245).uniform_calls, 3187);
    }

    #[test]
    fn ubo_and_vao_setup_sequences_cover_required_gl_calls() {
        let ubo = ubo_setup_calls();
        for need in [
            GlesCall::GenBuffers,
            GlesCall::GetUniformBlockIndex,
            GlesCall::UniformBlockBinding,
            GlesCall::BindBufferBase,
            GlesCall::BufferData,
        ] {
            assert!(ubo.contains(&need), "UBO 建立缺 {need:?}");
        }
        let vao = vao_setup_calls();
        assert_eq!(vao.first(), Some(&GlesCall::GenVertexArrays));
        assert_eq!(vao.get(1), Some(&GlesCall::BindVertexArray));
        assert_eq!(
            vao.iter().filter(|c| **c == GlesCall::EnableVertexAttribArray).count(),
            2
        );
        assert_eq!(
            vao.iter().filter(|c| **c == GlesCall::VertexAttribPointer).count(),
            2
        );
    }
}
