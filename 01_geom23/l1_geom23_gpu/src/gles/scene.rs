// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：GLES 档的场景通路——一份合并网格 + 实例表，逐实例改 uniform 后 `glDrawElements`。
//! 参数和返回：入口是 [`SceneProgram::build`] / [`SceneProgram::draw`]。
//! 一般用法：`GlesPresenter` 建上下文后建一次程序，每帧 `draw(mesh, instances)`。
//! 用在案例：3D 案例 的「GPU(GLES)」档画真场景。

use std::io;

use crate::gles::ffi;
use crate::gles::ffi::Gl;
use crate::scene::{LightTable, PushConstants, SceneInstance, SceneMesh, TextureSource, VERTEX_STRIDE};
use crate::texture::AddressMode;

/// 逐实例提交的 GL 调用计数（台账 #8）。
///
/// UBO 路径（ES 3.00）：每个实例 1 次 `glBufferSubData` 覆盖实例块（binding 0），
/// 灯表每帧 1 次 `glBufferSubData` 整表覆盖（binding 1）；每实例 1 次 `glDrawElements`。
/// 旧的逐实例 `glUniform*` 直传已由两块真 UBO 替代。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneSubmitCounters {
  /// 本帧累计的 UBO `glBufferSubData` 次数（实例块 × `instances` + 灯表 × 1）。
  pub uniformCalls: u64,
  /// 本帧累计的 draw 调用次数（每实例一次 `glDrawElements`）。
  pub drawCalls: u64,
}

/// 每个实例写实例 UBO 的一次 `glBufferSubData`（替代旧路径 13 个逐实例 uniform 槽）。
pub const UBO_SUBDATA_PER_INSTANCE: u64 = 1;

/// 每帧灯表 UBO 一次 `glBufferSubData`（整表 [`LightTable::BYTE_SIZE`]）。
pub const UBO_SUBDATA_PER_FRAME: u64 = 1;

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
  aPos: ffi::GlInt,
  uInvVp: ffi::GlInt,
  /// `rgb` = 天顶色，`a` = 暖调权重。
  uZen: ffi::GlInt,
  /// `rgb` = 地平色。
  uHor: ffi::GlInt,
}

impl SkyProgram {
  // - 作用：是什么
  // - 参数：（&Gl，gl：借用）
  // - 返回：（io::Result<Self>，值结果）
  // - 常见使用方法：`scene::build(gl)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn build(gl: &Gl) -> io::Result<Self> {
    // SAFETY: 当前上下文由调用方保证；字符串以 NUL 结尾，槽位名都是着色器里真有的。
    unsafe {
      let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::SKY_VERT_GLSL)?;
      let fs = super::compile(gl, ffi::GL_FRAGMENT_SHADER, ffi::SKY_FRAG_GLSL)?;
      let program = (gl.createProgram)();
      (gl.attachShader)(program, vs);
      (gl.attachShader)(program, fs);
      (gl.linkProgram)(program);
      let mut ok = 0i32;
      (gl.getProgramiv)(program, ffi::GL_LINK_STATUS, &mut ok);
      if ok == 0 {
        return Err(io::Error::other("GLES 天空程序链接失败"));
      }
      let aPos = (gl.getAttribLocation)(program, c"a_pos".as_ptr());
      let uInvVp = (gl.getUniformLocation)(program, c"u_inv_vp".as_ptr());
      let uZen = (gl.getUniformLocation)(program, c"u_zen".as_ptr());
      let uHor = (gl.getUniformLocation)(program, c"u_hor".as_ptr());
      if aPos < 0 || uInvVp < 0 || uZen < 0 || uHor < 0 {
        return Err(io::Error::other("GLES 天空程序缺槽位"));
      }
      Ok(Self {
        program,
        aPos,
        uInvVp,
        uZen,
        uHor,
      })
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&Gl，gl：借用）；（&crate::scene::SkyPush，push：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::draw(self, gl, push)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn draw(&self, gl: &Gl, push: &crate::scene::SkyPush) {
    // SAFETY: 上下文由调用方保证；`SKY_QUAD` 在调用期间被驱动直读，生命周期覆盖整次绘制。
    unsafe {
      (gl.useProgram)(self.program);
      (gl.uniformMatrix4fv)(self.uInvVp, 1, 0, push.inv_vp.as_ptr());
      (gl.uniform4fv)(self.uZen, 1, push.zenith.as_ptr());
      (gl.uniform4fv)(self.uHor, 1, push.horizon.as_ptr());
      (gl.enableVertexAttribArray)(self.aPos as u32);
      (gl.vertexAttribPointer)(self.aPos as u32, 2, ffi::GL_FLOAT, 0, 0, SKY_QUAD.as_ptr() as *const _);
      (gl.drawArrays)(ffi::GL_TRIANGLE_STRIP, 0, 4);
      // 不复位属性数组：`SKY_QUAD` 是 `'static`，指针不会失效；场景程序每次 draw
      // 都自己重设属性指针与开关，所以留着这个开着的槽位不会被它读到错数据。
    }
  }
}
/// 每个实例的 draw 次数（逐实例 `glDrawElements`）。
pub const DRAW_CALLS_PER_INSTANCE: u64 = 1;

pub fn submitCalls(instances: usize) -> SceneSubmitCounters {
  let frameLevel = if instances == 0 { 0 } else { UBO_SUBDATA_PER_FRAME };
  SceneSubmitCounters {
    uniformCalls: UBO_SUBDATA_PER_INSTANCE * instances as u64 + frameLevel,
    drawCalls: DRAW_CALLS_PER_INSTANCE * instances as u64,
  }
}

// ---------------------------------------------------------------------------
// 实例块 std140 布局（与 GLSL `InstanceBlock` 逐字段对齐；偏移写死在常量里）
// ---------------------------------------------------------------------------

/// 一个实例块在 UBO 里的字节数：`mat4`(64) + 13 个 `vec4`(各 16) = 272 B。
///
/// | 偏移 | 大小 | 字段 |
/// | --- | --- | --- |
/// | 0   | 64 | `mvp` mat4（模型/视图/投影） |
/// | 64  | 16 | `light` vec4（`.x` = ior 源） |
/// | 80  | 16 | `base` vec4（rgb 基色，`.a` 金属度） |
/// | 96  | 16 | `params` vec4（`.x` 环境光，`.y` Dome 漫反射权重） |
/// | 112 | 16 | `extra` vec4（`.x` 粗糙度，`yzw` 眼睛位置） |
/// | 128 | 16 | `anim` vec4（t / 振幅 / 相位 / w） |
/// | 144 | 16 | `model[0]` vec4 |
/// | 160 | 16 | `model[1]` vec4 |
/// | 176 | 16 | `model[2]` vec4（`.w` 平移；`nmat*.w` 借位放天顶色） |
/// | 192 | 16 | `nmat[0]` vec4 |
/// | 208 | 16 | `nmat[1]` vec4 |
/// | 224 | 16 | `nmat[2]` vec4 |
/// | 240 | 16 | `sky` vec4（rgb 地平色，`.a` 方向/双面/镜面三位编码） |
/// | 256 | 16 | `spec` vec4（rgb = specularColor，`.a` 镜面工作流位） |
/// | 272 | 16 | `emissive` vec4（rgb = `emissiveColor × emissiveStrength`，`.a` 有无发光 0/1） |
pub const INSTANCE_BLOCK_BYTES: usize = 288;

/// 灯表 UBO 字节数（与 [`LightTable::BYTE_SIZE`] 同源；表头 16 B + 8 槽 × 80 B = 656 B）。
pub const LIGHT_UBO_BYTES: usize = LightTable::BYTE_SIZE;

const OFF_MVP: usize = 0;
const OFF_LIGHT: usize = 64;
const OFF_BASE: usize = 80;
const OFF_PARAMS: usize = 96;
const OFF_EXTRA: usize = 112;
const OFF_ANIM: usize = 128;
const OFF_MODEL: usize = 144;
const OFF_NMAT: usize = 192;
const OFF_SKY: usize = 240;
const OFF_SPEC: usize = 256;
const OFF_EMISSIVE: usize = 272;

/// std140 实例块的 CPU 侧镜像（字段顺序与 GLSL `InstanceBlock` 一一对应）。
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
  pub sky: [f32; 4],
  pub spec: [f32; 4],
  pub emissive: [f32; 4],
}

pub fn workflowFlag(p: &PushConstants) -> f32 {
  if p.sky[3].is_finite() && (p.sky[3] as u32 & 4) != 0 {
    1.0
  } else {
    0.0
  }
}

impl InstanceBlock {
  pub fn fromPush(p: &PushConstants, specular_color: [f32; 3], workflow: f32, emissive: [f32; 4]) -> Self {
    Self {
      mvp: p.mvp,
      light: p.light,
      base: p.base,
      params: p.params,
      extra: p.extra,
      anim: p.anim,
      model: p.model,
      nmat: p.nmat,
      sky: p.sky,
      spec: [specular_color[0], specular_color[1], specular_color[2], workflow],
      emissive,
    }
  }

  pub fn writeLe(&self, out: &mut [u8]) {
    debug_assert_eq!(out.len(), INSTANCE_BLOCK_BYTES);
    let mut put = |off: usize, vals: &[f32]| {
      for (i, v) in vals.iter().enumerate() {
        out[off + i * 4..off + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
      }
    };
    put(OFF_MVP, &self.mvp);
    put(OFF_LIGHT, &self.light);
    put(OFF_BASE, &self.base);
    put(OFF_PARAMS, &self.params);
    put(OFF_EXTRA, &self.extra);
    put(OFF_ANIM, &self.anim);
    for row in 0..3 {
      put(OFF_MODEL + row * 16, &self.model[row]);
    }
    for row in 0..3 {
      put(OFF_NMAT + row * 16, &self.nmat[row]);
    }
    put(OFF_SKY, &self.sky);
    put(OFF_SPEC, &self.spec);
    put(OFF_EMISSIVE, &self.emissive);
  }
}

pub fn packInstanceBlocks(instances: &[SceneInstance], out: &mut Vec<u8>) {
  out.clear();
  out.reserve(instances.len() * INSTANCE_BLOCK_BYTES);
  let mut block = [0u8; INSTANCE_BLOCK_BYTES];
  for inst in instances {
    let workflow = workflowFlag(&inst.push);
    InstanceBlock::fromPush(&inst.push, inst.specular_color, workflow, inst.emissive).writeLe(&mut block);
    out.extend_from_slice(&block);
  }
}

/// UBO/VAO 改造涉及的 GL 调用（无 GL 上下文也能在单测里断言调用序列）。
///
/// FFI 入口（`glGenBuffers`/`glGetUniformBlockIndex`/`glUniformBlockBinding`/
/// `glBindBufferBase`/`glBufferSubData`）已在 `gles/ffi.rs` 声明，场景着色器是
/// GLSL ES 3.00 的两个 std140 uniform block；本枚举把调用序列钉成可测规格。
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

pub fn vaoSetupCalls() -> Vec<GlesCall> {
  vec![
    GlesCall::GenVertexArrays,
    GlesCall::BindVertexArray,
    GlesCall::EnableVertexAttribArray,
    GlesCall::VertexAttribPointer,
    GlesCall::EnableVertexAttribArray,
    GlesCall::VertexAttribPointer,
  ]
}

pub fn uboSetupCalls() -> Vec<GlesCall> {
  vec![
    GlesCall::GenBuffers,
    GlesCall::GetUniformBlockIndex,
    GlesCall::UniformBlockBinding,
    GlesCall::BindBufferBase,
    GlesCall::BufferData,
  ]
}

pub fn uboFramePlan(instances: usize) -> (usize, Vec<GlesCall>) {
  (
    instances * INSTANCE_BLOCK_BYTES + LIGHT_UBO_BYTES,
    vec![GlesCall::BufferSubData],
  )
}

/// 着色程序 + 两块真 UBO（实例块 binding 0、灯表 binding 1；ES 3.00 std140）。
pub struct SceneProgram {
  program: ffi::GlUint,
  aPos: ffi::GlInt,
  aNormal: ffi::GlInt,
  /// 顶点 UV 属性槽位（交错格式第三段，偏移 24）。
  aUv: ffi::GlInt,
  /// 基色贴图采样器槽位；每帧绑到纹理单元 0，逐实例换图不换单元。
  uTex: ffi::GlInt,
  /// 基色贴图表：0 号恒为 1×1 白，`k >= 1` = 第 `k-1` 张 `TextureSource`。
  texIds: Vec<ffi::GlUint>,
  /// 表指纹（表长 + 每张地址/像素数/尺寸/wrap），与 Vulkan `ScenePass::set_textures` 同口径：
  /// 整表没变就整段返回，不重传贴图。
  texFingerprint: Vec<u8>,
  /// 实例块 UBO（binding 0）：一块 [`INSTANCE_BLOCK_BYTES`]，每实例 `glBufferSubData` 覆盖。
  instanceUbo: ffi::GlUint,
  /// 灯表 UBO（binding 1）：[`LIGHT_UBO_BYTES`]，每帧 `glBufferSubData` 整表覆盖。
  lightUbo: ffi::GlUint,
  /// 台账 #8：最近一次 `draw` 的 UBO 子数据 / draw 调用计数（每帧 draw 前清零）。
  counters: SceneSubmitCounters,
  /// 台账 #8：最近一帧 UBO 计划上传字节数（`instances × INSTANCE_BLOCK_BYTES + LIGHT_UBO_BYTES`）。
  plannedUboUploadBytes: u64,
  /// 几何 VBO 句柄（交错 `pos+normal+uv`，32 字节/顶点）；0 = 尚未建。
  vbo: ffi::GlUint,
  /// 几何 IBO 句柄（`u32` 下标）；0 = 尚未建。
  ibo: ffi::GlUint,
  /// 上一次上传的几何身份；相同则本帧不再 `glBufferData`（键不变不重灌）。
  lastMesh: Option<MeshIdentity>,
  /// 交错顶点暂存（复用，避免每帧分配）；`SceneMesh::interleaved_into` 的输出。
  staging: Vec<u8>,
  /// 实例块字节暂存（复用，避免每帧分配）；`InstanceBlock::write_le` 的输出。
  blockBytes: [u8; INSTANCE_BLOCK_BYTES],
  /// 本帧真实几何上传批次（几何变化时 1 次，与 Vulkan arena 同口径）。
  geometryUploads: u32,
  /// 本帧真实上传字节（交错顶点 + 下标），供 `FrameCounters.uploaded_bytes`。
  geometryBytes: u64,
}

/// 几何缓冲的缓存身份。
///
/// 键与 render 侧 `ensure_shape` 的几何键**同源**：生产路径上 render 把摊平后的
/// `Shape`（`positions`/`normals`/`indices` 三个 `Vec`）按 `geometry_key` 缓存，
/// 键不变就复用同一块分配，因此这里用三个切片的**数据指针 + 长度**即可判定
/// 「同一份摊平几何」，不在 GLES 侧另算一遍内容哈希（规范 §16：一处实现）。
///
/// 若调用方持有 render 的 `u64` 几何键，经 [`SceneProgram::draw`] 的 `mesh_key` 显式传入
/// （`explicit`）；此时**只认键**：地址被复用但键变了要重灌，键没变而地址变了（摊平缓冲
/// 每次重建都会换地址）不得重灌。两侧都没键时退化为分配身份。
#[derive(Clone, Copy, Debug, Eq)]
struct MeshIdentity {
  /// render `geometry_key`（显式传入时）；`None` 表示用分配身份。
  explicit: Option<u64>,
  posPtr: usize,
  normPtr: usize,
  idxPtr: usize,
  verts: usize,
  indices: usize,
}

impl PartialEq for MeshIdentity {
  /// 两侧都有显式键时**只比键 + 两个长度**（键是内容与修订号的唯一来源，地址无关）；
  /// 任一侧没键时比「三指针 + 长度」这套分配身份。长度永远参与判定：
  /// 键相同却长度不同说明上游键算漏了字段，此时宁可重灌也不往缓冲里写错长度的数据。
  fn eq(&self, other: &Self) -> bool {
    if self.verts != other.verts || self.indices != other.indices {
      return false;
    }
    match (self.explicit, other.explicit) {
      (Some(a), Some(b)) => a == b,
      _ => self.posPtr == other.posPtr && self.normPtr == other.normPtr && self.idxPtr == other.idxPtr,
    }
  }
}

impl MeshIdentity {
  fn of(mesh: &SceneMesh<'_>, explicit: Option<u64>) -> Self {
    Self {
      explicit,
      posPtr: mesh.positions.as_ptr() as usize,
      normPtr: mesh.normals.as_ptr() as usize,
      idxPtr: mesh.indices.as_ptr() as usize,
      verts: mesh.positions.len(),
      indices: mesh.indices.len(),
    }
  }
}

/// 一次几何重灌的真实字节数：交错顶点（24B/顶点）+ `u32` 下标。
///
/// 用在哪：[`SceneProgram::draw`] 上传与 `FrameCounters.uploaded_bytes`；
/// 纯函数便于单测钉住「上传量按顶点/下标实算，不是 0 假账」。
fn geometryUploadBytes(vertexCount: usize, index_count: usize) -> u64 {
  (vertexCount as u64) * (VERTEX_STRIDE as u64) + (index_count as u64) * 4
}

impl SceneProgram {
  // - 作用：是什么
  // - 参数：（&Gl，gl：借用）；（&ffi::Gl3，gl3：借用）
  // - 返回：（io::Result<Self>，值结果）
  // - 常见使用方法：`scene::build(gl, gl3)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn build(gl: &Gl, gl3: &ffi::Gl3) -> io::Result<Self> {
    // SAFETY: 当前上下文由调用方保证；字符串以 NUL 结尾，block 名都是着色器里真有的。
    unsafe {
      let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::SCENE_VERT_GLSL)?;
      let fs = super::compile(gl, ffi::GL_FRAGMENT_SHADER, ffi::SCENE_FRAG_GLSL)?;
      let program = (gl.createProgram)();
      (gl.attachShader)(program, vs);
      (gl.attachShader)(program, fs);
      (gl.linkProgram)(program);
      let mut ok = 0i32;
      (gl.getProgramiv)(program, ffi::GL_LINK_STATUS, &mut ok);
      if ok == 0 {
        return Err(io::Error::other("GLES 场景程序链接失败"));
      }
      let aPos = (gl.getAttribLocation)(program, c"a_pos".as_ptr());
      let aNormal = (gl.getAttribLocation)(program, c"a_normal".as_ptr());
      let aUv = (gl.getAttribLocation)(program, c"a_uv".as_ptr());
      if aPos < 0 || aNormal < 0 || aUv < 0 {
        return Err(io::Error::other("GLES 场景程序缺顶点属性"));
      }
      // 基色贴图采样器：连同表 0 号（1×1 白）在 [`Self::set_textures`] 里落表；
      // 未贴图的实例绑 0 号，乘白 = 不变，所以着色器里没有分支。
      let uTex = (gl.getUniformLocation)(program, c"u_tex".as_ptr());
      if uTex < 0 {
        return Err(io::Error::other("GLES 场景程序缺 u_tex 采样器"));
      }

      // 查两个 std140 block 索引，固定到 binding 0（实例块）/ 1（灯表）。
      let instIdx = (gl3.getUniformBlockIndex)(program, c"InstanceBlock".as_ptr());
      let lightIdx = (gl3.getUniformBlockIndex)(program, c"LightBlock".as_ptr());
      if instIdx < 0 || lightIdx < 0 {
        return Err(io::Error::other("GLES 场景程序缺 uniform block"));
      }
      (gl3.uniformBlockBinding)(program, instIdx, 0);
      (gl3.uniformBlockBinding)(program, lightIdx, 1);

      // 实例块 UBO：一块 272 B，每实例 `glBufferSubData` 覆盖。
      let mut instanceUbo = 0u32;
      (gl.genBuffers)(1, &mut instanceUbo);
      (gl.bindBuffer)(ffi::GL_UNIFORM_BUFFER, instanceUbo);
      (gl.bufferData)(
        ffi::GL_UNIFORM_BUFFER,
        INSTANCE_BLOCK_BYTES as isize,
        core::ptr::null(),
        ffi::GL_DYNAMIC_DRAW,
      );
      // 灯表 UBO：整表 656 B，每帧 `glBufferSubData` 覆盖。
      let mut lightUbo = 0u32;
      (gl.genBuffers)(1, &mut lightUbo);
      (gl.bindBuffer)(ffi::GL_UNIFORM_BUFFER, lightUbo);
      (gl.bufferData)(
        ffi::GL_UNIFORM_BUFFER,
        LIGHT_UBO_BYTES as isize,
        core::ptr::null(),
        ffi::GL_DYNAMIC_DRAW,
      );

      Ok(Self {
        program,
        aPos,
        aNormal,
        aUv,
        uTex,
        texIds: Vec::new(),
        texFingerprint: Vec::new(),
        instanceUbo,
        lightUbo,
        counters: SceneSubmitCounters::default(),
        plannedUboUploadBytes: 0,
        vbo: 0,
        ibo: 0,
        lastMesh: None,
        staging: Vec::new(),
        blockBytes: [0u8; INSTANCE_BLOCK_BYTES],
        geometryUploads: 0,
        geometryBytes: 0,
      })
    }
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&ffi::Gl3，gl3：借用）；（&[TextureSource<'_>]，sources：借用）
  // - 返回：（io::Result<()>，值结果）
  // - 常见使用方法：`scene::setTextures(self, gl3, sources)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setTextures(&mut self, gl3: &ffi::Gl3, sources: &[TextureSource<'_>]) -> io::Result<()> {
    for source in sources {
      let pixels = source.width as u64 * source.height as u64;
      if pixels == 0 || source.px.len() as u64 != pixels {
        return Err(io::Error::other("贴图像素数必须等于 width * height"));
      }
    }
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
    if fingerprint == self.texFingerprint {
      return Ok(());
    }
    // 换表就是整表重建：句柄一次性全删再全建（表长逐帧会变，逐张复用句柄的记账成本
    // 抵不上省下的那几次 `glTexImage2D`）。重建失败要把这一批句柄全删掉，不留半张表。
    let count = sources.len() + 1;
    let mut ids = vec![0u32; count];
    // SAFETY: 上下文由调用方保证；`ids` 在调用期间存活，句柄只在本函数里建。
    unsafe {
      if !self.texIds.is_empty() {
        (gl3.deleteTextures)(self.texIds.len() as i32, self.texIds.as_ptr());
        self.texIds.clear();
      }
      (gl3.genTextures)(count as i32, ids.as_mut_ptr());
    }
    let mut failed: Option<io::Error> = None;
    // 0 号：1×1 白。未贴图的实例绑它，`base * 白` 原样通过——着色器里因此没有分支。
    if let Err(err) = self.uploadTexture(gl3, ids[0], 1, 1, &[255, 255, 255, 255], [AddressMode::ClampToEdge; 2]) {
      failed = Some(err);
    }
    if failed.is_none() {
      // 线性 f32 → u8：与 Vulkan 档同一句换算（`(clamp*255).round()`）。
      // 多张贴图跨图并行换算；1024²×5 串行要十几毫秒，并行约等于最慢一张。
      let converted: Vec<Vec<u8>> = if sources.len() > 1 {
        std::thread::scope(|scope| {
          let handles: Vec<_> = sources
            .iter()
            .map(|source| {
              scope.spawn(move || {
                if let Some(linear8) = source.linear8 {
                  return linear8.to_vec();
                }
                let mut bytes = Vec::with_capacity(source.px.len() * 4);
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
        sources
          .iter()
          .map(|source| {
            if let Some(linear8) = source.linear8 {
              return linear8.to_vec();
            }
            let mut bytes = Vec::with_capacity(source.px.len() * 4);
            for pixel in source.px {
              for channel in pixel {
                bytes.push((channel.clamp(0.0, 1.0) * 255.0).round() as u8);
              }
            }
            bytes
          })
          .collect()
      };
      for (index, source) in sources.iter().enumerate() {
        let bytes = &converted[index];
        if let Err(err) = self.uploadTexture(gl3, ids[index + 1], source.width, source.height, bytes, source.wrap) {
          failed = Some(err);
          break;
        }
      }
    }
    if let Some(err) = failed {
      // SAFETY: 句柄是上面刚生成的，尚未记进 `self.tex_ids`。
      unsafe { (gl3.deleteTextures)(count as i32, ids.as_ptr()) };
      return Err(err);
    }
    self.texIds = ids;
    self.texFingerprint = fingerprint;
    Ok(())
  }

  /// 一张 `RGBA8` 贴图：`glTexImage2D` + 包裹/过滤，绑在纹理单元 0 的当前绑定上。
  ///
  /// 为什么是 `RGBA8` 而不是 `RGBA32F`：ES 3.0 核心里浮点纹理不可线性过滤
  /// （要 `OES_texture_float_linear`），而 Vulkan 档用的就是 `Rgba8Unorm`——
  /// 同口径的 u8 表示两侧都不会有第二套色域。
  fn uploadTexture(
    &self,
    gl3: &ffi::Gl3,
    id: ffi::GlUint,
    width: u32,
    height: u32,
    bytes: &[u8],
    wrap: [AddressMode; 2],
  ) -> io::Result<()> {
    let wrapGl = |mode: AddressMode| match mode {
      AddressMode::Repeat => ffi::GL_REPEAT,
      AddressMode::ClampToEdge => ffi::GL_CLAMP_TO_EDGE,
      AddressMode::MirroredRepeat => ffi::GL_MIRRORED_REPEAT,
      // ES 3.0 核心没有 `GL_CLAMP_TO_BORDER`：USD 的 `black` 退回 clamp-to-edge。
      AddressMode::ClampToBorder => ffi::GL_CLAMP_TO_EDGE,
    };
    // SAFETY: 上下文由调用方保证；`bytes` 是调用方存活到返回的切片，上传是同步拷贝。
    unsafe {
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, id);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_LINEAR);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_LINEAR);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_S, wrapGl(wrap[0]));
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_T, wrapGl(wrap[1]));
      // 行对齐钉成 4：`RGBA8` 一行本来就是 4 的倍数，不依赖客户端默认值。
      (gl3.pixelStorei)(ffi::GL_UNPACK_ALIGNMENT, 4);
      (gl3.texImage2d)(
        ffi::GL_TEXTURE_2D,
        0,
        ffi::GL_RGBA8 as ffi::GlInt,
        width as i32,
        height as i32,
        0,
        ffi::GL_RGBA,
        ffi::GL_UNSIGNED_BYTE,
        bytes.as_ptr().cast(),
      );
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, 0);
    }
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&Gl，gl：借用）；（&ffi::Gl3，gl3：借用）；（&SceneMesh<'_>，mesh：借用）；（&[SceneInstance]，instances：借用）；（&LightTable，lights：借用）；（Option<u64>，meshKey：可选值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`scene::draw(self, gl, gl3, mesh, instances, lights, meshKey)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn draw( &mut self, gl: &Gl, gl3: &ffi::Gl3, mesh: &SceneMesh<'_>, instances: &[SceneInstance], lights: &LightTable, meshKey: Option<u64>, ) {
    // 每帧从空表起计数（与 Presenter::drain_frame_counters 同思路）。
    self.counters = SceneSubmitCounters::default();
    self.geometryUploads = 0;
    self.geometryBytes = 0;
    // 本帧 UBO 计划上传量：实例块 × 实例数 + 灯表整表。空表为 0。
    self.plannedUboUploadBytes = uboFramePlan(instances.len()).0 as u64;
    if mesh.positions.is_empty() || instances.is_empty() {
      return;
    }

    // —— 几何持久缓冲：身份不变则跳过 glBufferData（每帧全量下发的旧路径收口）——
    let identity = MeshIdentity::of(mesh, meshKey);
    let needUpload = self.vbo == 0 || self.ibo == 0 || self.lastMesh.as_ref() != Some(&identity);
    if needUpload {
      // 交错成 32B/顶点（pos+normal+uv），与 Vulkan 侧 `interleaved_into` 同布局。
      self.staging.clear();
      mesh.interleavedInto(&mut self.staging);
      let vertexBytes = self.staging.len() as isize;
      let indexBytes = (mesh.indices.len() * 4) as isize;
      // SAFETY: 上下文由调用方保证；`staging` 与 `indices` 在本次调用期间存活，
      // 上传是同步拷贝（glBufferData 立即复制），指针只在这两次调用内有效。
      unsafe {
        if self.vbo == 0 {
          let mut vbo = 0u32;
          (gl.genBuffers)(1, &mut vbo);
          self.vbo = vbo;
        }
        if self.ibo == 0 {
          let mut ibo = 0u32;
          (gl.genBuffers)(1, &mut ibo);
          self.ibo = ibo;
        }
        (gl.bindBuffer)(ffi::GL_ARRAY_BUFFER, self.vbo);
        (gl.bufferData)(
          ffi::GL_ARRAY_BUFFER,
          vertexBytes,
          self.staging.as_ptr().cast(),
          ffi::GL_STATIC_DRAW,
        );
        (gl.bindBuffer)(ffi::GL_ELEMENT_ARRAY_BUFFER, self.ibo);
        (gl.bufferData)(
          ffi::GL_ELEMENT_ARRAY_BUFFER,
          indexBytes,
          mesh.indices.as_ptr().cast(),
          ffi::GL_STATIC_DRAW,
        );
      }
      self.lastMesh = Some(identity);
      // 与 Vulkan arena 同口径：一次几何重灌计 1 个上传批次，字节为顶点+下标。
      self.geometryUploads = 1;
      self.geometryBytes = geometryUploadBytes(mesh.positions.len(), mesh.indices.len());
    }

    // 属性布局在 VBO 上只设一次：a_pos 偏移 0、a_normal 偏移 12、a_uv 偏移 24，步长 32。
    // 注意：sky 程序在本帧之前画，它用客户端数组；这里绑定 VBO 后其指针语义
    // 才是「缓冲内偏移」，画完在循环外解绑 ARRAY_BUFFER，把客户端数组状态还给 sky。
    // SAFETY: VBO/IBO 已在上面建好并绑定；偏移是字节数，类型与着色器属性一致。
    unsafe {
      (gl.bindBuffer)(ffi::GL_ARRAY_BUFFER, self.vbo);
      (gl.enableVertexAttribArray)(self.aPos as u32);
      (gl.enableVertexAttribArray)(self.aNormal as u32);
      (gl.vertexAttribPointer)(
        self.aPos as u32,
        3,
        ffi::GL_FLOAT,
        0,
        VERTEX_STRIDE as i32,
        core::ptr::null::<core::ffi::c_void>(),
      );
      (gl.vertexAttribPointer)(
        self.aNormal as u32,
        3,
        ffi::GL_FLOAT,
        0,
        VERTEX_STRIDE as i32,
        12usize as *const core::ffi::c_void,
      );
      // UV 是交错格式第三段（偏移 24，`vec2`）：offset 12 是法线，UV 在它后面。
      (gl.enableVertexAttribArray)(self.aUv as u32);
      (gl.vertexAttribPointer)(
        self.aUv as u32,
        2,
        ffi::GL_FLOAT,
        0,
        VERTEX_STRIDE as i32,
        24usize as *const core::ffi::c_void,
      );
      (gl.bindBuffer)(ffi::GL_ELEMENT_ARRAY_BUFFER, self.ibo);
    }
    // 灯表 UBO（binding 1）：**每帧一次**整表覆盖，不随实例重复。空槽 CPU 侧已清零，
    // 着色器按 `l_count.x` 提前退出，不会读到脏槽。
    let lightBytes = lights.bytes();
    // SAFETY: 上下文由调用方保证；`light_bytes` 是本帧栈上 Vec，生命周期覆盖本次子数据。
    unsafe {
      (gl.useProgram)(self.program);
      // 采样器固定在纹理单元 0：逐实例只换绑图，不换单元、不重设 `u_tex`。
      (gl3.activeTexture)(ffi::GL_TEXTURE0);
      (gl3.uniform1i)(self.uTex, 0);
      (gl.bindBuffer)(ffi::GL_UNIFORM_BUFFER, self.lightUbo);
      (gl3.bindBufferBase)(ffi::GL_UNIFORM_BUFFER, 1, self.lightUbo);
      (gl3.bufferSubData)(
        ffi::GL_UNIFORM_BUFFER,
        0,
        lightBytes.len() as isize,
        lightBytes.as_ptr().cast(),
      );
      self.counters.uniformCalls += UBO_SUBDATA_PER_FRAME;

      // 实例块 UBO（binding 0）：每实例一次 `glBufferSubData` 覆盖同一块。
      (gl3.bindBufferBase)(ffi::GL_UNIFORM_BUFFER, 0, self.instanceUbo);
      // 剔除按材质逐实例选（规范 §29.2）：缺省剔背面，双面那件临时关掉，画完还原。
      // 只在**换类**时改状态——同一批材质连着好几件，每件都改一次等于白写命令。
      let mut boundTwo: Option<bool> = None;
      for instance in instances {
        if boundTwo != Some(instance.twoSided) {
          if instance.twoSided {
            (gl.disable)(ffi::GL_CULL_FACE);
          } else {
            (gl.enable)(ffi::GL_CULL_FACE);
          }
          boundTwo = Some(instance.twoSided);
        }
        let workflow = workflowFlag(&instance.push);
        InstanceBlock::fromPush(&instance.push, instance.specular_color, workflow, instance.emissive)
          .writeLe(&mut self.blockBytes);
        (gl.bindBuffer)(ffi::GL_UNIFORM_BUFFER, self.instanceUbo);
        (gl3.bufferSubData)(
          ffi::GL_UNIFORM_BUFFER,
          0,
          INSTANCE_BLOCK_BYTES as isize,
          self.blockBytes.as_ptr().cast(),
        );
        self.counters.uniformCalls += UBO_SUBDATA_PER_INSTANCE;
        // IBO 已绑定：`indices` 参数是下标起始的**字节偏移**（first_index*4），
        // 不再是客户端数组指针。render 摊平后 `vertex_offset` 恒为 0，
        // 顶点区间从 0 起（见 render `Shape::instances`），ES2 无 base-vertex 扩展。
        // 非零 vertex_offset 在本后端无法表达（属性指针只在缓冲起点设一次），
        // 显式失败而不是静默画错；若 render 将来按帧槽拆顶点区间，需先迁 ES3
        // 或在属性指针上按实例重设（见汇报「缺口」）。
        debug_assert_eq!(
          instance.vertexOffset, 0,
          "GLES ES2 不支持 base-vertex，render 摊平后 vertex_offset 必须为 0"
        );
        let firstByte = (instance.firstIndex as usize * 4) as *const core::ffi::c_void;
        // 基色贴图：`instance.texture` 是 render 侧贴图表里偏移过的槽号
        // （`0` = 无贴图 → 1×1 白），下标越界一律退回 0 号，不画错图。
        let slot = (instance.texture as usize).min(self.texIds.len().saturating_sub(1));
        (gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.texIds.get(slot).copied().unwrap_or(0));
        (gl.drawElements)(
          ffi::GL_TRIANGLES,
          instance.index_count as i32,
          ffi::GL_UNSIGNED_INT,
          firstByte,
        );
        self.counters.drawCalls += DRAW_CALLS_PER_INSTANCE;
      }
      // 画完还原缺省剔背面（规范 §29.2）：双面件会在循环里临时 `glDisable(CULL_FACE)`，
      // 不还原会把关闭态泄漏给同上下文后续绘制；下一帧 `draw_scene_inner` 也会重设，
      // 这里显式恢复，让 `draw` 自身的 GL 状态契约闭合。
      (gl.enable)(ffi::GL_CULL_FACE);
      // 解绑 VBO/IBO：下一帧 sky 用客户端数组，若 ARRAY_BUFFER 仍绑定，
      // 其顶点指针会被当成缓冲内偏移而读错。
      (gl.bindBuffer)(ffi::GL_ARRAY_BUFFER, 0);
      (gl.bindBuffer)(ffi::GL_ELEMENT_ARRAY_BUFFER, 0);
    }
  }

  pub fn takeGeometryUpload(&mut self) -> (u32, u64) {
    let uploads = self.geometryUploads;
    let bytes = self.geometryBytes;
    self.geometryUploads = 0;
    self.geometryBytes = 0;
    (uploads, bytes)
  }

  pub fn submitCounters(&self) -> SceneSubmitCounters {
    self.counters
  }

  pub fn takeSubmitCounters(&mut self) -> SceneSubmitCounters {
    core::mem::take(&mut self.counters)
  }

  pub fn plannedUboUploadBytes(&self) -> u64 {
    self.plannedUboUploadBytes
  }

  // - 作用：销毁程序
  // - 参数：（self，入参）；（&Gl，gl：借用）；（&ffi::Gl3，gl3：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`SceneProgram::destroy(gl, gl3)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
    pub fn destroy(self, gl: &Gl, gl3: &ffi::Gl3) {
    // SAFETY: 上下文由调用方保证；句柄只在这里被释放一次。
    unsafe {
      if self.instanceUbo != 0 {
        (gl.deleteBuffers)(1, &self.instanceUbo);
      }
      if self.lightUbo != 0 {
        (gl.deleteBuffers)(1, &self.lightUbo);
      }
      if self.vbo != 0 {
        (gl.deleteBuffers)(1, &self.vbo);
      }
      if self.ibo != 0 {
        (gl.deleteBuffers)(1, &self.ibo);
      }
      if !self.texIds.is_empty() {
        (gl3.deleteTextures)(self.texIds.len() as i32, self.texIds.as_ptr());
      }
      (gl3.deleteProgram)(self.program);
    }
  }
}

#[cfg(test)]
#[path = "../../tests_src/gles/scene__tests.rs"]
mod tests;
