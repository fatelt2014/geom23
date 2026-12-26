// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：用片元着色器在浮点纹理上模拟计算。
//! 参数和返回：一次全屏三角形即一次派发。
//! 一般用法：只在拿到 ES 3.0 上下文时启用。
//! 用在案例：3D 案例 的回退路径

use core::ffi::{CStr, c_void};
use std::io;

use super::ffi::{self, Gl, Gl3};

/// 一个 ES 3.0 内核：只是片元着色器源码 + 给人看的名字。
///
/// 约定（写内核的人要守）：
/// 1. `#version 300 es`，`precision highp float`；
/// 2. 输入统一从 `uniform sampler2D u_src` 取，用 `texelFetch`（不要 `texture`：那会带过滤）；
/// 3. 输出写进 `out vec4 frag_color`，**只用 `.r` 通道**（其余通道本实现不回收）。
pub struct KernelEs3<'a> {
  /// 名字，只用于诊断打印。
  pub name: &'a str,
  /// 片元着色器源码（完整文本，含 `#version`）。
  pub fragment: &'a str,
}

/// 是什么：一块可派发的 ES 3.0 计算目标——两张 `R32F` 纹理 + 一个 FBO + 一支全屏三角形程序。
/// 用在哪：`GlesPresenter::compute` 持有；`run` 一次 = 上传输入 → 画一遍 → 读回输出。
pub struct Es3Compute {
  gl: Gl,
  gl3: Gl3,
  width: u32,
  height: u32,
  program: ffi::GlUint,
  uSrc: ffi::GlInt,
  uScale: ffi::GlInt,
  uBias: ffi::GlInt,
  /// 输入纹理。
  src: ffi::GlUint,
  /// 输出纹理（同时是 FBO 的 `COLOR_ATTACHMENT0`）。
  dst: ffi::GlUint,
  fbo: ffi::GlUint,
  scale: f32,
  bias: f32,
}

impl Es3Compute {
  // - 作用：是什么
  // - 参数：（&Gl，gl：借用）；（&Gl3，gl3：借用）；（&[String]，extensions：借用）；（u32，width：整数）；（u32，height：整数）；（&KernelEs3<'_>，kernel：借用）
  // - 返回：（io::Result<Self>，值结果）
  // - 常见使用方法：`compute::new(gl, gl3, extensions, width, height, kernel)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn new( gl: &Gl, gl3: &Gl3, extensions: &[String], width: u32, height: u32, kernel: &KernelEs3<'_>, ) -> io::Result<Self> {
    if width == 0 || height == 0 {
      return Err(io::Error::other(format!("纹理尺寸非法：{width}x{height}")));
    }
    // ES 3.0 的 R32F 只在开了 EXT_color_buffer_float 时才能当渲染目标。
    // 没有这条扩展就不硬上：读回会是未定义内容，比报错更难查。
    let floatColor = extensions
      .iter()
      .any(|e| e == "GL_EXT_color_buffer_float" || e == "EXT_color_buffer_float");
    if !floatColor {
      return Err(io::Error::other(
        "ES 3.0 缺 EXT_color_buffer_float：浮点纹理不可渲染，计算模拟不可用",
      ));
    }
    // 上限查询失败（上下文未 current / GL 报错 / 读到 0）直接报错，不按 0 建纹理。
    let limit = super::queryMaxTextureSize(gl, gl3, "计算内核建纹理")?;
    if width > limit || height > limit {
      return Err(io::Error::other(format!(
        "纹理 {width}x{height} 超过 GL_MAX_TEXTURE_SIZE={limit}"
      )));
    }
    // SAFETY: 调用方保证当前线程有 ES 3.0 上下文；上面的上限查询已确认上下文可用。
    unsafe {
      let mut textures = [0 as ffi::GlUint; 2];
      (gl3.genTextures)(2, textures.as_mut_ptr());
      for texture in textures {
        (gl3.bindTexture)(ffi::GL_TEXTURE_2D, texture);
        (gl3.texImage2d)(
          ffi::GL_TEXTURE_2D,
          0,
          ffi::GL_R32F,
          width as i32,
          height as i32,
          0,
          ffi::GL_RED,
          ffi::GL_FLOAT,
          core::ptr::null(),
        );
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_NEAREST);
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_NEAREST);
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_S, ffi::GL_CLAMP_TO_EDGE);
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_T, ffi::GL_CLAMP_TO_EDGE);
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
          "FBO 不完整：status=0x{status:X}（多半是浮点纹理不可渲染）"
        )));
      }
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);

      let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::FULLSCREEN_VS)?;
      let fs = match super::compile(gl, ffi::GL_FRAGMENT_SHADER, kernel.fragment) {
        Ok(fs) => fs,
        Err(err) => {
          (gl3.deleteFramebuffers)(1, &fbo);
          (gl3.deleteTextures)(2, textures.as_ptr());
          return Err(io::Error::other(format!("内核 {} 编译失败：{err}", kernel.name)));
        }
      };
      let program = (gl.createProgram)();
      (gl.attachShader)(program, vs);
      (gl.attachShader)(program, fs);
      (gl.linkProgram)(program);
      let mut ok = 0i32;
      (gl.getProgramiv)(program, ffi::GL_LINK_STATUS, &mut ok);
      if ok == 0 {
        (gl3.deleteFramebuffers)(1, &fbo);
        (gl3.deleteTextures)(2, textures.as_ptr());
        return Err(io::Error::other(format!("内核 {} 链接失败", kernel.name)));
      }

      let uSrc = location(gl3, program, c"u_src")?;
      let uScale = location(gl3, program, c"u_scale")?;
      let uBias = location(gl3, program, c"u_bias")?;

      Ok(Self {
        gl: *gl,
        gl3: *gl3,
        width,
        height,
        program,
        uSrc,
        uScale,
        uBias,
        src: textures[0],
        dst: textures[1],
        fbo,
        scale: 1.0,
        bias: 0.0,
      })
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）
  // - 返回：（(u32, u32)，值结果）
  // - 常见使用方法：`compute::extent(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn extent(&self) -> (u32, u32) {
    (self.width, self.height)
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（&[f32]，input：借用）；（f32，scale：数值）；（f32，bias：数值）
  // - 返回：（io::Result<Vec<f32>>，值结果）
  // - 常见使用方法：`compute::run(self, input, scale, bias)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn run(&mut self, input: &[f32], scale: f32, bias: f32) -> io::Result<Vec<f32>> {
    let count = (self.width * self.height) as usize;
    if let Some(text) = lengthError(self.width, self.height, input.len()) {
      return Err(io::Error::other(text));
    }
    self.scale = scale;
    self.bias = bias;
    // SAFETY: 上下文在 `GlesPresenter` 里 `make_current`；纹理尺寸与 `input` 长度已校验。
    unsafe {
      (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.src);
      (self.gl3.texImage2d)(
        ffi::GL_TEXTURE_2D,
        0,
        ffi::GL_R32F,
        self.width as i32,
        self.height as i32,
        0,
        ffi::GL_RED,
        ffi::GL_FLOAT,
        input.as_ptr().cast::<c_void>(),
      );
      super::labeledError(&self.gl, "输入纹理上传 texImage2D")?;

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
      (self.gl3.activeTexture)(ffi::GL_TEXTURE0);
      (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.src);
      (self.gl3.uniform1i)(self.uSrc, 0);
      (self.gl3.uniform1f)(self.uScale, self.scale);
      (self.gl3.uniform1f)(self.uBias, self.bias);
      super::labeledError(&self.gl, "纹理/uniform 设置")?;
      (self.gl.drawArrays)(ffi::GL_TRIANGLES, 0, 3);
      super::labeledError(&self.gl, "全屏三角形绘制")?;
      (self.gl.finish)();

      (self.gl3.pixelStorei)(ffi::GL_PACK_ALIGNMENT, 1);
      let mut out = vec![0.0f32; count];
      (self.gl3.readPixels)(
        0,
        0,
        self.width as i32,
        self.height as i32,
        ffi::GL_RED,
        ffi::GL_FLOAT,
        out.as_mut_ptr().cast::<c_void>(),
      );
      super::labeledError(&self.gl, "结果像素读回")?;
      (self.gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
      Ok(out)
    }
  }

  // - 作用：是什么
  // - 参数：（&self，self：借用）；（&[f32]，input：借用）
  // - 返回：（io::Result<()>，值结果）
  // - 常见使用方法：`compute::upload(self, input)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn upload(&self, input: &[f32]) -> io::Result<()> {
    if let Some(text) = lengthError(self.width, self.height, input.len()) {
      return Err(io::Error::other(text));
    }
    // SAFETY: 同 `run`。
    unsafe {
      (self.gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.src);
      (self.gl3.texImage2d)(
        ffi::GL_TEXTURE_2D,
        0,
        ffi::GL_R32F,
        self.width as i32,
        self.height as i32,
        0,
        ffi::GL_RED,
        ffi::GL_FLOAT,
        input.as_ptr().cast::<c_void>(),
      );
    }
    Ok(())
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`compute::destroy(self)`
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
    if self.src != 0 || self.dst != 0 {
      let textures = [self.src, self.dst];
      // SAFETY: 同 `take`：句柄来自本实例。
      unsafe {
        (self.gl3.deleteTextures)(2, textures.as_ptr());
      }
      self.src = 0;
      self.dst = 0;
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

impl Drop for Es3Compute {
  fn drop(&mut self) {
    self.destroy();
  }
}

/// 输入长度与 `宽 × 高` 对不上时给出文案（对得上给 `None`）。
///
/// 单独抽出来是为了能测：真调 GL 时长度错了会读越界内存，这条检查必须在任何 FFI 之前。
fn lengthError(width: u32, height: u32, len: usize) -> Option<String> {
  let count = (width as usize) * (height as usize);
  (len != count).then(|| format!("输入 {len} 个 f32，但 {width}x{height} 需要 {count} 个"))
}

/// 第 `index` 个元素在纹理里的 texel 坐标（行优先，第 0 行在**下**，与 `glReadPixels` 同口径）。
///
/// 只在单测里用：运行时不需要反算——上传按行优先原样贴、读回按行优先原样取，两端一致。
#[cfg(test)]
fn texelOf(index: usize, width: u32) -> (u32, u32) {
  let width = width.max(1) as usize;
  ((index % width) as u32, (index / width) as u32)
}

/// 取一个 uniform 的位置；拿不到就是内核源码里没有这个名字（不静默给 -1）。
fn location(gl3: &Gl3, program: ffi::GlUint, name: &CStr) -> io::Result<ffi::GlInt> {
  // SAFETY: 程序已链接；名字是静态 NUL 结尾串。
  let slot = unsafe { (gl3.getUniformLocation)(program, name.as_ptr()) };
  if slot < 0 {
    return Err(io::Error::other(format!("内核缺少 uniform {}", name.to_string_lossy())));
  }
  Ok(slot)
}

#[cfg(test)]
#[path = "../../tests_src/gles/compute__tests.rs"]
mod tests;
