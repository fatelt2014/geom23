// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：ES 3.0 的**图像内核**——参数表纹理进、RGBA32F 纹理出，一次全屏三角形 = 一次派发。
//! 参数和返回：`new(gl, gl3, 扩展, 宽, 高, 源码)` → `run(参数表) -> Vec<f32>`（每像素 4 个）。
//! 一般用法：光追这类「一像素一工作项、要读一张大参数表、要回三通道」的内核走这条路；
//!   `compute::Es3Compute` 那条是「同尺寸 R32F 进、R32F 出」的梯度口径，两者别混。
//! 用在案例：`gfx` 的 GPU(GLES) 光追档。

use core::ffi::{CStr, c_void};
use std::io;

use super::ffi::{self, Gl, Gl3};

/// 参数表纹理的宽度（texel）：一维参数表按每行 [`PARAMS_TEX_W`] 个 texel 折成 2D 纹理。
///
/// 为什么要折：光追参数表约 242 万 f32（9.7 MB），单行宽度早超 `GL_MAX_TEXTURE_SIZE`（常见 16384）；
/// 内核读第 i 个参数统一写 `texelFetch(u_params, ivec2(i % 1024, i / 1024), 0).r`。
pub const PARAMS_TEX_W: u32 = 1024;

/// 一个图像内核：只是片元着色器源码 + 名字。
///
/// 约定（写内核的人要守，违反的表现是编译失败或无输出）：
/// 1. `#version 300 es`，`precision highp float; precision highp sampler2D;`；
/// 2. 参数表从 `uniform sampler2D u_params` 用
///    `texelFetch(u_params, ivec2(i % 1024, i / 1024), 0).r` 读（2D 折行，宽恒为 [`PARAMS_TEX_W`]）；
/// 3. 输出 `out vec4 frag_color`，前三个通道是结果（`.a` 读回后丢弃）；
/// 4. 需要第二张表（大而少变的附加表，如光追几何表）时：`uniform sampler2D u_params1`（第 2 张）、
///    `u_params2`… 依次编号；格式恒 `RGBA32F`、宽 [`PARAMS_TEX_W`]，第 i 个 f32 在
///    `texelFetch(u_paramsN, ivec2((i/4) % 1024, (i/4) / 1024), 0)[i % 4]`（内核按 4 对齐整只 vec4 读）；
/// 5. **不要**假设有 `u_scale` / `u_bias` / 分辨率 uniform：尺寸一律从参数表拿；
/// 单次 `glDrawArrays` 最多覆盖的像素数：光追那一支单像素很贵，整幅一次画要几秒，
/// 超过 Windows 的 TDR 死线（单次 GPU 提交约 2 秒）设备被摘、读回全黑。
/// 与 Vulkan 档的 `TILE_PIXELS` 同一个量级（0.26 Mpx ≈ 0.3–0.5 秒）：按行带用 `glScissor`
/// 切开，每带 `glFinish` 单独提交，行带互不重叠、输出纹理不清理、最后一次性读回。
const MAX_PIXELS_PER_DRAW: usize = 1 << 18;

/// 6. 像素坐标 `ivec2(gl_FragCoord.xy)` 即输出 texel（第 0 行 = 读回的第 0 行）。
pub struct ImageKernelEs3<'a> {
  /// 名字，只用于诊断打印。
  pub name: &'a str,
  /// 片元着色器源码（完整文本，含 `#version`）。
  pub fragment: &'a str,
  /// 源码里额外声明了几张附加表（`u_params1..u_params{extra_tables}`）；0 = 只有 `u_params`。
  pub extraTables: u32,
}

/// 一张附加表（`RGBA32F` 纹理，4 个 f32 / texel，宽 [`PARAMS_TEX_W`]）。
struct ExtraTex {
  tex: ffi::GlUint,
  rows: u32,
  /// 上传用的 2D 补齐缓冲（复用避免每帧分配）。
  pad: Vec<f32>,
}

/// 一块可派发的 ES 3.0 图像目标：参数表纹理 + RGBA32F 输出纹理 + FBO + 全屏三角形程序。
pub struct Es3ImageKernel {
  gl: Gl,
  gl3: Gl3,
  width: u32,
  height: u32,
  program: ffi::GlUint,
  uParams: ffi::GlInt,
  /// 附加表（`u_params1` 起）的 uniform 位置，按声明顺序。
  uExtra: Vec<ffi::GlInt>,
  /// 附加表的纹理（`u_extra[i]` 对应 `extras[i]`；`tex == 0` = 还没建）。
  extras: Vec<ExtraTex>,
  /// 参数表纹理（`R32F`，宽 [`PARAMS_TEX_W`]、高 = 行数，见 [`Self::upload_full`]）。
  params: ffi::GlUint,
  /// 输出纹理（`RGBA32F`，同时是 FBO 的 `COLOR_ATTACHMENT0`）。
  dst: ffi::GlUint,
  fbo: ffi::GlUint,
  /// 参数表当前容量（texel 数；不够就重建纹理）。
  paramsCap: u32,
  /// 参数表上传用的 2D 补齐缓冲（按 [`PARAMS_TEX_W`] 对齐到整行，复用避免每帧分配）。
  pad: Vec<f32>,
  /// 上一次 [`Self::upload`] 失败的原因（`None` = 成功）：`dispatch` 先看它。
  uploadError: Option<String>,
}

impl Es3ImageKernel {
  // - 作用：是什么
  // - 参数：（&Gl，gl：借用）；（&Gl3，gl3：借用）；（&[String]，extensions：借用）；（u32，width：整数）；（u32，height：整数）；（&ImageKernelEs3<'_>，kernel：借用）
  // - 返回：（io::Result<Self>，值结果）
  // - 常见使用方法：`image::new(gl, gl3, extensions, width, height, kernel)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new( gl: &Gl, gl3: &Gl3, extensions: &[String], width: u32, height: u32, kernel: &ImageKernelEs3<'_>, ) -> io::Result<Self> {
    Self::validate(gl, gl3, extensions, width, height)?;
    // SAFETY: 调用方保证当前线程有 ES 3.0 上下文；上面的校验已确认上下文可用。
    let targets = unsafe { Self::makeTargets(gl3, width, height)? };
    let (program, uParams, uExtra) = match unsafe { Self::makeProgram(gl, gl3, kernel) } {
      Ok(v) => v,
      Err(err) => {
        unsafe { Self::freeTargets(gl3, &targets) };
        return Err(err);
      }
    };
    let extraN = uExtra.len();
    let mut extras: Vec<ExtraTex> = Vec::with_capacity(extraN);
    for _ in 0..extraN {
      extras.push(ExtraTex {
        tex: 0,
        rows: 0,
        pad: Vec::new(),
      });
    }
    Ok(Self {
      gl: *gl,
      gl3: *gl3,
      width,
      height,
      program,
      uParams,
      uExtra,
      extras,
      params: targets.0,
      dst: targets.1,
      fbo: targets.2,
      // 初始 1×1 只是占位；首次 `run` / `run_prefix` 按参数个数重建 2D 纹理。
      paramsCap: 0,
      pad: Vec::new(),
      uploadError: None,
    })
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（usize，idx：整数）；（&[f32]，data：借用）
  // - 返回：（io::Result<()>，值结果）
  // - 常见使用方法：`image::setExtra(self, idx, data)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setExtra(&mut self, idx: usize, data: &[f32]) -> io::Result<()> {
    if idx >= self.extras.len() {
      return Err(io::Error::other(format!(
        "图像内核只有 {} 张附加表，够不到第 {} 张",
        self.extras.len(),
        idx
      )));
    }
    let texels = data.len().div_ceil(4).max(1) as u32;
    let rows = texels.div_ceil(PARAMS_TEX_W).max(1);
    let limit = super::queryMaxTextureSize(&self.gl, &self.gl3, "附加表上传")?;
    if rows > limit {
      return Err(io::Error::other(format!(
        "附加表 {} 个 f32 按 RGBA32F 宽 {PARAMS_TEX_W} 折成 {rows} 行，超过设备上限 GL_MAX_TEXTURE_SIZE={limit}",
        data.len()
      )));
    }
    let tex = &mut self.extras[idx];
    // texImage2D 按整行读：补齐缓冲必须铺满 `rows × PARAMS_TEX_W × 4` 个 f32，
    // 只按 `data.len()` 补会越过缓冲尾读（GPU 侧块上传时行尾不保证对齐）。
    tex.pad.clear();
    tex.pad.resize((rows * PARAMS_TEX_W * 4) as usize, 0.0);
    tex.pad[..data.len()].copy_from_slice(data);
    // SAFETY: 上下文由 `GlesPresenter` 保证 current；长度已对齐到整 texel / 整行。
    unsafe {
      if tex.tex == 0 {
        let mut one = [0 as ffi::GlUint; 1];
        (self.gl3.genTextures)(1, one.as_mut_ptr());
        tex.tex = one[0];
        (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, tex.tex);
        (self.gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_NEAREST);
        (self.gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_NEAREST);
        (self.gl3.texParameteri)(
          ffi::GL_TEXTURE_2D,
          ffi::GL_TEXTURE_WRAP_S,
          ffi::GL_CLAMP_TO_EDGE as ffi::GlInt,
        );
        (self.gl3.texParameteri)(
          ffi::GL_TEXTURE_2D,
          ffi::GL_TEXTURE_WRAP_T,
          ffi::GL_CLAMP_TO_EDGE as ffi::GlInt,
        );
      } else {
        (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, tex.tex);
      }
      (self.gl3.pixelStorei)(ffi::GL_UNPACK_ALIGNMENT, 1);
      (self.gl3.texImage2d)(
        ffi::GL_TEXTURE_2D,
        0,
        ffi::GL_RGBA32F,
        PARAMS_TEX_W as i32,
        rows as i32,
        0,
        ffi::GL_RGBA,
        ffi::GL_FLOAT,
        tex.pad.as_ptr().cast::<c_void>(),
      );
      if let Err(e) = super::labeledError(&self.gl, "附加表纹理上传 texImage2D") {
        return Err(io::Error::other(e.to_string()));
      }
    }
    self.extras[idx].rows = rows;
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（u32，width：整数）；（u32，height：整数）
  // - 返回：（io::Result<()>，值结果）
  // - 常见使用方法：`image::resize(self, width, height)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
    let (w, h) = (width.max(1), height.max(1));
    if (w, h) == (self.width, self.height) {
      return Ok(());
    }
    let limit = super::queryMaxTextureSize(&self.gl, &self.gl3, "图像内核换尺寸")?;
    if w > limit || h > limit {
      return Err(io::Error::other(format!(
        "输出 {w}x{h} 超过 GL_MAX_TEXTURE_SIZE={limit}"
      )));
    }
    // SAFETY: 上下文由 `GlesPresenter` 保证 current；新目标建成功才丢旧的。
    unsafe {
      let targets = Self::makeTargets(&self.gl3, w, h)?;
      let old = (self.params, self.dst, self.fbo);
      Self::freeTargets(&self.gl3, &old);
      self.params = targets.0;
      self.dst = targets.1;
      self.fbo = targets.2;
    }
    self.width = w;
    self.height = h;
    // 参数表纹理是新建的（1×1 占位），容量账归零，首次 `upload` 重新 texImage2D。
    self.paramsCap = 0;
    self.pad.clear();
    self.uploadError = None;
    Ok(())
  }

  /// 建之前的三道闸：尺寸、浮点可渲染、设备上限。
  fn validate(gl: &Gl, gl3: &Gl3, extensions: &[String], width: u32, height: u32) -> io::Result<()> {
    if width == 0 || height == 0 {
      return Err(io::Error::other(format!("输出尺寸非法：{width}x{height}")));
    }
    let floatColor = extensions
      .iter()
      .any(|e| e == "GL_EXT_color_buffer_float" || e == "EXT_color_buffer_float");
    if !floatColor {
      return Err(io::Error::other(
        "ES 3.0 缺 EXT_color_buffer_float：RGBA32F 不可渲染，图像内核不可用",
      ));
    }
    // 尺寸在这里按设备上限校验；查询失败（上下文未 current / GL 报错）直接返回，
    // 不把读到的 0 当成真实上限继续建纹理。
    let limit = super::queryMaxTextureSize(gl, gl3, "图像内核建纹理")?;
    if width > limit || height > limit {
      return Err(io::Error::other(format!(
        "输出 {width}x{height} 超过 GL_MAX_TEXTURE_SIZE={limit}"
      )));
    }
    Ok(())
  }

  /// 建两张纹理（参数表 `R32F`、输出 `RGBA32F`）与完整 FBO。
  ///
  /// # Safety
  ///
  /// 调用时必须有当前 GLES 上下文。
  unsafe fn makeTargets(gl3: &Gl3, width: u32, height: u32) -> io::Result<(ffi::GlUint, ffi::GlUint, ffi::GlUint)> {
    unsafe {
      let mut textures = [0 as ffi::GlUint; 2];
      (gl3.genTextures)(2, textures.as_mut_ptr());
      // 0 = 参数表（R32F），1 = 输出（RGBA32F）。
      for (slot, internal) in [(0usize, ffi::GL_R32F), (1usize, ffi::GL_RGBA32F)].into_iter() {
        (gl3.bindTexture)(ffi::GL_TEXTURE_2D, textures[slot]);
        (gl3.texImage2d)(
          ffi::GL_TEXTURE_2D,
          0,
          internal,
          if slot == 0 { 1 } else { width as i32 },
          if slot == 0 { 1 } else { height as i32 },
          0,
          if slot == 0 { ffi::GL_RED } else { ffi::GL_RGBA },
          ffi::GL_FLOAT,
          core::ptr::null(),
        );
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_NEAREST);
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_NEAREST);
        (gl3.texParameteri)(
          ffi::GL_TEXTURE_2D,
          ffi::GL_TEXTURE_WRAP_S,
          ffi::GL_CLAMP_TO_EDGE as ffi::GlInt,
        );
        (gl3.texParameteri)(
          ffi::GL_TEXTURE_2D,
          ffi::GL_TEXTURE_WRAP_T,
          ffi::GL_CLAMP_TO_EDGE as ffi::GlInt,
        );
      }

      let mut fbo = 0 as ffi::GlUint;
      (gl3.genFramebuffers)(1, &mut fbo);
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, fbo);
      (gl3.framebufferTexture2d)(
        ffi::GL_FRAMEBUFFER,
        ffi::GL_COLOR_ATTACHMENT0,
        ffi::GL_TEXTURE_2D,
        textures[1],
        0,
      );
      let status = (gl3.checkFramebufferStatus)(ffi::GL_FRAMEBUFFER);
      if status != ffi::GL_FRAMEBUFFER_COMPLETE {
        (gl3.deleteFramebuffers)(1, &fbo);
        (gl3.deleteTextures)(2, textures.as_ptr());
        return Err(io::Error::other(format!(
          "FBO 不完整：status=0x{status:X}（RGBA32F 不可渲染）"
        )));
      }
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
      Ok((textures[0], textures[1], fbo))
    }
  }

  /// 丢一组目标（FBO + 两张纹理）。
  ///
  /// # Safety
  ///
  /// 调用时必须有当前 GLES 上下文，且 `targets` 来自 [`Self::make_targets`]。
  unsafe fn freeTargets(gl3: &Gl3, targets: &(ffi::GlUint, ffi::GlUint, ffi::GlUint)) {
    unsafe {
      (gl3.deleteFramebuffers)(1, &targets.2);
      let textures = [targets.0, targets.1];
      (gl3.deleteTextures)(2, textures.as_ptr());
    }
  }

  /// 编「全屏三角形 + 内核」程序，取 `u_params` 位置。
  ///
  /// # Safety
  ///
  /// 调用时必须有当前 GLES 上下文。
  unsafe fn makeProgram(
    gl: &Gl,
    gl3: &Gl3,
    kernel: &ImageKernelEs3<'_>,
  ) -> io::Result<(ffi::GlUint, ffi::GlInt, Vec<ffi::GlInt>)> {
    unsafe {
      let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::FULLSCREEN_VS)?;
      let fs = super::compile(gl, ffi::GL_FRAGMENT_SHADER, glslBody(kernel.fragment))
        .map_err(|err| io::Error::other(format!("图像内核 {} 编译失败：{err}", kernel.name)))?;
      let program = (gl.createProgram)();
      (gl.attachShader)(program, vs);
      (gl.attachShader)(program, fs);
      (gl.linkProgram)(program);
      let mut ok = 0i32;
      (gl.getProgramiv)(program, ffi::GL_LINK_STATUS, &mut ok);
      if ok == 0 {
        (gl3.deleteProgram)(program);
        return Err(io::Error::other(format!("图像内核 {} 链接失败", kernel.name)));
      }
      let uParams = match location(gl3, program, c"u_params") {
        Ok(slot) => slot,
        Err(err) => {
          (gl3.deleteProgram)(program);
          return Err(err);
        }
      };
      // 附加表 `u_params1..u_params{extra_tables}`：源码声明几张就取几个位置，缺一张即报错。
      let mut uExtra: Vec<ffi::GlInt> = Vec::with_capacity(kernel.extraTables as usize);
      for i in 1..=kernel.extraTables {
        let name = std::ffi::CString::new(format!("u_params{i}")).expect("uniform 名不含 NUL");
        match location(gl3, program, name.as_c_str()) {
          Ok(slot) => uExtra.push(slot),
          Err(err) => {
            (gl3.deleteProgram)(program);
            return Err(err);
          }
        }
      }
      Ok((program, uParams, uExtra))
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（(u32, u32)，值结果）
  // - 常见使用方法：`image::extent(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn extent(&self) -> (u32, u32) {
    (self.width, self.height)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&[f32]，params：借用）
  // - 返回：（io::Result<Vec<f32>>，值结果）
  // - 常见使用方法：`image::run(self, params)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn run(&mut self, params: &[f32]) -> io::Result<Vec<f32>> {
    if params.is_empty() {
      return Err(io::Error::other("参数表为空"));
    }
    let n = params.len();
    self.upload(params, n);
    self.dispatch()
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&[f32]，prefix：借用）；（usize，fullLen：整数）
  // - 返回：（io::Result<Vec<f32>>，值结果）
  // - 常见使用方法：`image::runPrefix(self, prefix, fullLen)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn runPrefix(&mut self, prefix: &[f32], fullLen: usize) -> io::Result<Vec<f32>> {
    if prefix.is_empty() {
      return Err(io::Error::other("参数表前缀为空"));
    }
    if fullLen < prefix.len() {
      return Err(io::Error::other(format!(
        "参数表前缀 {} 个 f32 超过整表长度 {}",
        prefix.len(),
        fullLen
      )));
    }
    self.upload(prefix, fullLen);
    self.dispatch()
  }

  /// 是什么：把参数表（或其前缀）写进 2D 参数表纹理（宽 [`PARAMS_TEX_W`]）。
  /// 参数：`prefix` 要写的数据；`full_len` 整表长度（决定纹理总行数）。
  /// 说明：容量不够就按 `rows × PARAMS_TEX_W` 用 `texImage2D` 建一次（尾部补 0）；
  ///   够就只 `texSubImage2D` 覆盖 `prefix` 占的那几行（不重分配显存）。
  fn upload(&mut self, prefix: &[f32], fullLen: usize) {
    let full = fullLen.max(prefix.len()).max(1) as u32;
    let rows = full.div_ceil(PARAMS_TEX_W);
    let writeRows = (prefix.len() as u32).div_ceil(PARAMS_TEX_W).max(1);
    // 按整行对齐补齐（最后一行的尾巴补 0，免得把上一帧的残值当参数读）。
    let aligned = (writeRows * PARAMS_TEX_W) as usize;
    self.pad.clear();
    self.pad.resize(aligned, 0.0);
    self.pad[..prefix.len()].copy_from_slice(prefix);
    // 设备上限查询：上下文未 current / 查询报错 / 读到 0 都在这里明确失败，
    // 不把 0 当上限继续折行（`query_max_texture_size` 内部清积压错误并查 glGetError）。
    let limit = match super::queryMaxTextureSize(&self.gl, &self.gl3, "参数表上传") {
      Ok(v) => v,
      Err(e) => {
        self.uploadError = Some(e.to_string());
        return;
      }
    };
    if rows > limit {
      self.uploadError = Some(format!(
        "参数表 {full} 个 f32 按宽 {PARAMS_TEX_W} 折成 {rows} 行，超过设备上限 GL_MAX_TEXTURE_SIZE={limit}"
      ));
      return;
    }
    self.uploadError = None;
    // SAFETY: 上下文由 `GlesPresenter` 保证 current；长度与行数在这里对齐。
    unsafe {
      (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.params);
      if let Err(e) = super::labeledError(&self.gl, "参数表纹理绑定") {
        self.uploadError = Some(e.to_string());
        return;
      }
      (self.gl3.pixelStorei)(ffi::GL_UNPACK_ALIGNMENT, 1);
      if full > self.paramsCap {
        let texels = (rows * PARAMS_TEX_W) as usize;
        self.pad.resize(texels, 0.0);
        (self.gl3.texImage2d)(
          ffi::GL_TEXTURE_2D,
          0,
          ffi::GL_R32F,
          PARAMS_TEX_W as i32,
          rows as i32,
          0,
          ffi::GL_RED,
          ffi::GL_FLOAT,
          self.pad.as_ptr().cast::<c_void>(),
        );
        if let Err(e) = super::labeledError(&self.gl, "参数表纹理上传 texImage2D") {
          self.uploadError = Some(e.to_string());
          return;
        }
        self.paramsCap = full;
      } else {
        (self.gl3.texSubImage2d)(
          ffi::GL_TEXTURE_2D,
          0,
          0,
          0,
          PARAMS_TEX_W as i32,
          writeRows as i32,
          ffi::GL_RED,
          ffi::GL_FLOAT,
          self.pad.as_ptr().cast::<c_void>(),
        );
        if let Err(e) = super::labeledError(&self.gl, "参数表纹理更新 texSubImage2D") {
          self.uploadError = Some(e.to_string());
          return;
        }
      }
    }
  }

  /// 是什么：参数表已就位后，画一遍全屏三角形并把 RGBA 读回。
  fn dispatch(&mut self) -> io::Result<Vec<f32>> {
    if let Some(why) = self.uploadError.take() {
      return Err(io::Error::other(format!("参数表上传失败：{why}")));
    }
    // SAFETY: 上下文由 `GlesPresenter` 保证 current；纹理与 FBO 在 `new` 里建好。
    unsafe {
      // 先吃掉上一轮残留的 GL 错误（诊断时只报本轮新发生的）。
      if super::diagnosticsEnabled() {
        while (self.gl.getError)() != 0 {}
      }
      // 每一步单独取错并打标签：0x502 能指名是 FBO 附着、uniform 还是读回被拒，
      // 而不是帧末一句「纹理/FBO/uniform 哪一步」。
      (self.gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, self.fbo);
      (self.gl3.framebufferTexture2d)(
        ffi::GL_FRAMEBUFFER,
        ffi::GL_COLOR_ATTACHMENT0,
        ffi::GL_TEXTURE_2D,
        self.dst,
        0,
      );
      super::labeledError(&self.gl, "FBO 绑定/颜色附着")?;
      (self.gl.viewport)(0, 0, self.width as i32, self.height as i32);
      (self.gl.useProgram)(self.program);
      super::labeledError(&self.gl, "视口/程序切换")?;
      (self.gl3.activeTexture)(ffi::GL_TEXTURE0);
      (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.params);
      (self.gl3.uniform1i)(self.uParams, 0);
      // 附加表：纹理单元 1..，`u_params{i+1}` 指向单元 `i+1`。一张都没上传过（tex==0）
      // 就跳过绑定——内核没被调用到那条读取分支时无害；真读到 0 号纹理会读黑，另由
      // `set_extra` 的调用方保证「先传后派发」。
      for i in 0..self.extras.len() {
        let tex = self.extras[i].tex;
        if tex == 0 {
          continue;
        }
        (self.gl3.activeTexture)(ffi::GL_TEXTURE0 + 1 + i as ffi::GlEnum);
        (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, tex);
        (self.gl3.uniform1i)(self.uExtra[i], 1 + i as ffi::GlInt);
      }
      super::labeledError(&self.gl, "参数纹理绑定/uniform 设置")?;
      // 分批绘制：像素数超过单次上限就按整行切成若干横带（`glScissor` 只放行这一带，
      // `gl_FragCoord` 仍是整幅窗口坐标 ⇒ 内核的 `y*W+x` 像素号不用改）。
      let (w, h) = (self.width as usize, self.height.max(1) as usize);
      let bandRows = if w * h > MAX_PIXELS_PER_DRAW {
        (MAX_PIXELS_PER_DRAW / w.max(1)).max(1)
      } else {
        h
      };
      let bands = h.div_ceil(bandRows);
      if bands > 1 {
        (self.gl.enable)(ffi::GL_SCISSOR_TEST);
      }
      for b in 0..bands {
        let y0 = b * bandRows;
        let rows = bandRows.min(h - y0);
        if bands > 1 {
          (self.gl3.scissor)(0, y0 as i32, w as i32, rows as i32);
        }
        (self.gl.drawArrays)(ffi::GL_TRIANGLES, 0, 3);
        // 每带单独收尾：先让这一带真正跑完再起下一带，单次提交才压得住 TDR 死线。
        (self.gl.finish)();
        super::labeledError(&self.gl, "全屏三角形绘制（分批）")?;
      }
      if bands > 1 {
        (self.gl.disable)(ffi::GL_SCISSOR_TEST);
      }
      (self.gl3.activeTexture)(ffi::GL_TEXTURE0);

      (self.gl3.pixelStorei)(ffi::GL_PACK_ALIGNMENT, 1);
      let mut out = vec![0.0f32; (self.width * self.height * 4) as usize];
      (self.gl3.readPixels)(
        0,
        0,
        self.width as i32,
        self.height as i32,
        ffi::GL_RGBA,
        ffi::GL_FLOAT,
        out.as_mut_ptr().cast::<c_void>(),
      );
      super::labeledError(&self.gl, "结果像素读回")?;
      (self.gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
      Ok(out)
    }
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`image::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(&mut self) {
    if self.fbo != 0 {
      // SAFETY: 句柄来自本实例，置空后不会二次删除。
      unsafe {
        (self.gl3.deleteFramebuffers)(1, &self.fbo);
        self.fbo = 0;
      }
    }
    if self.params != 0 || self.dst != 0 {
      let textures = [self.params, self.dst];
      // SAFETY: 同 `take`。
      unsafe {
        (self.gl3.deleteTextures)(2, textures.as_ptr());
      }
      self.params = 0;
      self.dst = 0;
    }
    for extra in &mut self.extras {
      if extra.tex != 0 {
        // SAFETY: 句柄来自本实例，置空后不会二次删除。
        unsafe {
          (self.gl3.deleteTextures)(1, &extra.tex);
        }
        extra.tex = 0;
      }
    }
    if self.program != 0 {
      // SAFETY: 句柄来自本实例。
      unsafe {
        (self.gl3.deleteProgram)(self.program);
      }
      self.program = 0;
    }
  }
}

impl Drop for Es3ImageKernel {
  fn drop(&mut self) {
    self.destroy();
  }
}

// - 作用：glslBody
// - 参数：（&str，source：借用）
// - 返回：（&str，借用结果）
// - 常见使用方法：`image::glslBody(source)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub fn glslBody(source: &str) -> &str {
  let mut offset = 0usize;
  for line in source.split_inclusive('\n') {
    let trimmed = line.trim_start();
    if trimmed.starts_with("#version") {
      // 连行首缩进一起裁掉：`#version` 要顶在最前面，别指望驱动宽容。
      return &source[offset + (line.len() - trimmed.len())..];
    }
    offset += line.len();
  }
  source
}

/// 取一个 uniform 的位置；拿不到就是内核源码里没有这个名字（不静默给 -1）。
fn location(gl3: &Gl3, program: ffi::GlUint, name: &CStr) -> io::Result<ffi::GlInt> {
  // SAFETY: 程序已链接；名字是静态 NUL 结尾串。
  let slot = unsafe { (gl3.getUniformLocation)(program, name.as_ptr()) };
  if slot < 0 {
    return Err(io::Error::other(format!(
      "图像内核缺少 uniform {}",
      name.to_string_lossy()
    )));
  }
  Ok(slot)
}

#[cfg(test)]
#[path = "../../tests_src/gles/image__tests.rs"]
mod tests;
