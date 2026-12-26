// 代码风格鸿蒙化
// 符合USD标准：内置视口 GLES 档的自发光光晕（bloom）—— 规范 §29（GPU 后处理）/ §31.7.3（照实报链）
//! 是什么：场景已经画进离屏 FBO 之后，在**显存内**跑三步全屏片元，把发光件的光晕叠回画面。
//!
//! 为什么在 GPU 里做而不是搬回 CPU：整幅 1920×1200 的往返是每帧 9 MB×2，而这三步只是
//! 几个全屏三角形——显存里跑完就完，CPU 一次像素都不碰（用户明确否决「降分辨率换帧率」，
//! 这里换的是「在哪儿算」，不是「算多少像素」）。
//!
//! 三步（与 CPU 软光栅 `raster::delegate` 的 `bloom_over` 同口径，参数见 [`BloomCfg`]）：
//! 1. 种子 + 下采样到**半分辨率**（4 tap）：自发光件（alpha > 0.5）整流留作种子，
//!    其余像素只留高亮（`smoothstep` 抬阈值），避免亮墙糊成一团；
//! 2. 可分离高斯模糊：H 一趟、V 一趟，9 tap / σ=2.5，在**半分辨率**上做（成本 1/4）；
//! 3. 合成：`base + halo × strength` 写进第三张全尺寸纹理（与场景图同尺寸，读完即上屏/回读）。
//!
//! 为什么必须有第三张全尺寸纹理：GL 里同一张纹理不能既当采样源又当颜色附件
//! （未定义行为），而光晕必须叠在**原图**上，所以合成目的另开一张。

use std::io;

use crate::gles::ffi;
use crate::gles::ffi::Gl;

/// 光晕参数：一帧一份，调用方（案例 / 视口）给，链内部不派生。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BloomCfg {
  /// 强度：`halo × strength` 加到原图上（CPU 软光栅缺省 `0.85`）。
  pub strength: f32,
  /// 半径：**全分辨率像素**（CPU 软光栅缺省 `16`）。半分辨率上按一半给。
  pub radius: u32,
}

impl Default for BloomCfg {
  fn default() -> Self {
    Self {
      strength: 0.85,
      radius: 16,
    }
  }
}

/// 半分辨率边长（不小于 1）：降采样目标与模糊都在这个尺寸上跑。
fn halfExtent(w: u32, h: u32) -> (u32, u32) {
  ((w / 2).max(1), (h / 2).max(1))
}

/// 一张颜色纹理 + 它的 FBO（只有颜色附件，没有深度：全屏后处理不吃深度）。
struct ColorTarget {
  tex: ffi::GlUint,
  fbo: ffi::GlUint,
  width: u32,
  height: u32,
}

impl ColorTarget {
  /// 建一张 `RGBA8` 颜色纹理并挂到新 FBO 上；`GL_LINEAR` + clamp（模糊要跨像素取平均）。
  ///
  /// # Safety
  ///
  /// 调用方保证上下文 current。
  unsafe fn create(gl3: &ffi::Gl3, width: u32, height: u32, label: &str) -> io::Result<Self> {
    unsafe {
      let mut tex = 0u32;
      (gl3.genTextures)(1, &mut tex);
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, tex);
      (gl3.texImage2d)(
        ffi::GL_TEXTURE_2D,
        0,
        ffi::GL_RGBA8 as ffi::GlInt,
        width as i32,
        height as i32,
        0,
        ffi::GL_RGBA,
        ffi::GL_UNSIGNED_BYTE,
        core::ptr::null(),
      );
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_LINEAR);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_LINEAR);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_S, ffi::GL_CLAMP_TO_EDGE);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_T, ffi::GL_CLAMP_TO_EDGE);
      let mut fbo = 0u32;
      (gl3.genFramebuffers)(1, &mut fbo);
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, fbo);
      (gl3.framebufferTexture2d)(
        ffi::GL_FRAMEBUFFER,
        ffi::GL_COLOR_ATTACHMENT0,
        ffi::GL_TEXTURE_2D,
        tex,
        0,
      );
      let status = (gl3.checkFramebufferStatus)(ffi::GL_FRAMEBUFFER);
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
      if status != ffi::GL_FRAMEBUFFER_COMPLETE {
        (gl3.deleteFramebuffers)(1, &fbo);
        (gl3.deleteTextures)(1, &tex);
        return Err(io::Error::other(format!(
          "光晕目标 {label} 不完整：status=0x{status:X}（{width}x{height} RGBA8）"
        )));
      }
      Ok(Self {
        tex,
        fbo,
        width,
        height,
      })
    }
  }

  /// # Safety
  ///
  /// 调用方保证上下文 current 且句柄只由本结构持有（只删一次）。
  unsafe fn destroy(self, gl3: &ffi::Gl3) {
    unsafe {
      (gl3.deleteFramebuffers)(1, &self.fbo);
      (gl3.deleteTextures)(1, &self.tex);
    }
  }
}

/// 一支全屏片元程序（顶点着色器共用 [`ffi::BLOOM_VERT_GLSL`]）。
struct FullscreenProgram {
  program: ffi::GlUint,
}

impl FullscreenProgram {
  /// # Safety
  ///
  /// 调用方保证上下文 current。
  unsafe fn build(gl: &Gl, frag: &str, label: &str) -> io::Result<Self> {
    unsafe {
      let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::BLOOM_VERT_GLSL)?;
      let fs = super::compile(gl, ffi::GL_FRAGMENT_SHADER, frag)?;
      let program = (gl.createProgram)();
      (gl.attachShader)(program, vs);
      (gl.attachShader)(program, fs);
      (gl.linkProgram)(program);
      let mut ok = 0i32;
      (gl.getProgramiv)(program, ffi::GL_LINK_STATUS, &mut ok);
      if ok == 0 {
        return Err(io::Error::other(format!("光晕 {label} 程序链接失败")));
      }
      Ok(Self { program })
    }
  }

  /// 取一个 uniform 槽；缺槽就是「改着色器忘了改取槽」——如实报错，不静默画错。
  ///
  /// # Safety
  ///
  /// 调用方保证上下文 current；`name` 是 NUL 结尾的静态串。
  unsafe fn slot(&self, gl3: &ffi::Gl3, name: &core::ffi::CStr) -> io::Result<ffi::GlInt> {
    // SAFETY: 句柄来自本结构，名字静态。
    let loc = unsafe { (gl3.getUniformLocation)(self.program, name.as_ptr()) };
    if loc < 0 {
      return Err(io::Error::other(format!("光晕程序缺槽位 {}", name.to_string_lossy())));
    }
    Ok(loc)
  }

  /// 画一个覆盖全屏的三角形（三个顶点，无 VBO：顶点由 `gl_VertexID` 造）。
  ///
  /// # Safety
  ///
  /// 调用方保证上下文 current、目标 FBO 已绑、视口按目标尺寸设好。
  unsafe fn draw(&self, gl: &Gl) {
    unsafe {
      (gl.useProgram)(self.program);
      (gl.drawArrays)(ffi::GL_TRIANGLES, 0, 3);
    }
  }

  /// # Safety
  ///
  /// 调用方保证上下文 current。
  unsafe fn destroy(self, gl3: &ffi::Gl3) {
    unsafe { (gl3.deleteProgram)(self.program) }
  }
}

/// 光晕链：三支程序 + 三张目标（两张半分辨率 ping-pong + 一张全尺寸合成目的）。
pub struct BloomChain {
  down: FullscreenProgram,
  blur: FullscreenProgram,
  comp: FullscreenProgram,
  /// 半分辨率 ping-pong：`down` 写 `a`，`blur` H 写 `b`，`blur` V 写回 `a`。
  a: ColorTarget,
  b: ColorTarget,
  /// 全尺寸合成目的：调用方从这里读回像素 / blit 到窗口。
  out: ColorTarget,
  cfg: BloomCfg,
}

impl BloomChain {
  // - 作用：建链
  // - 参数：（&Gl，gl：借用）；（&ffi::Gl3，gl3：借用）；（u32，w：整数）；（u32，h：整数）；（BloomCfg，cfg：值）
  // - 返回：（io::Result<Self>，值结果）
  // - 常见使用方法：`bloom::build(gl, gl3, w, h, cfg)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub unsafe fn build(gl: &Gl, gl3: &ffi::Gl3, w: u32, h: u32, cfg: BloomCfg) -> io::Result<Self> {
    unsafe {
      let down = FullscreenProgram::build(gl, ffi::BLOOM_DOWN_GLSL, "种子")?;
      let blur = FullscreenProgram::build(gl, ffi::BLOOM_BLUR_GLSL, "模糊")?;
      let comp = FullscreenProgram::build(gl, ffi::BLOOM_COMP_GLSL, "合成")?;
      let (hw, hh) = halfExtent(w, h);
      let a = ColorTarget::create(gl3, hw, hh, "半分辨率 A")?;
      let b = ColorTarget::create(gl3, hw, hh, "半分辨率 B")?;
      let out = ColorTarget::create(gl3, w, h, "合成目的")?;
      Ok(Self {
        down,
        blur,
        comp,
        a,
        b,
        out,
        cfg,
      })
    }
  }

  // - 作用：尺寸是否已是这一画幅
  // - 参数：（&self，self：借用）；（u32，w：整数）；（u32，h：整数）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`bloom::fits(self, w, h)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn fits(&self, w: u32, h: u32) -> bool {
    self.out.width == w && self.out.height == h
  }

  // - 作用：合成目的那张全尺寸纹
  // - 参数：（&self，self：借用）
  // - 返回：（ffi::GlUint，值结果）
  // - 常见使用方法：`bloom::outFbo(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn outFbo(&self) -> ffi::GlUint {
    self.out.fbo
  }

  // - 作用：改参数
  // - 参数：（&mut self，self：借用）；（BloomCfg，cfg：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`bloom::setCfg(self, cfg)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn setCfg(&mut self, cfg: BloomCfg) {
    self.cfg = cfg;
  }

  // - 作用：取配置
  // - 参数：（无）
  // - 返回：（BloomCfg，返回值）
  // - 常见使用方法：`BloomChain::cfg()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn cfg(&self) -> BloomCfg {
    self.cfg
  }

  // - 作用：跑完整条链
  // - 参数：（&self，self：借用）；（&Gl，gl：借用）；（&ffi::Gl3，gl3：借用）；（ffi::GlUint，src：值）
  // - 返回：（io::Result<()>，值结果）
  // - 常见使用方法：`bloom::run(self, gl, gl3, src)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub unsafe fn run(&self, gl: &Gl, gl3: &ffi::Gl3, src: ffi::GlUint) -> io::Result<()> {
    unsafe {
      // 后处理不测深度、不剔面、不混色：透镜三步都是「每像素独立算一个色」。
      (gl.disable)(ffi::GL_DEPTH_TEST);
      (gl.disable)(ffi::GL_CULL_FACE);
      (gl3.activeTexture)(ffi::GL_TEXTURE0);

      // ① 种子 + 下采样：全分辨率 → 半分辨率 A。
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, self.a.fbo);
      (gl.viewport)(0, 0, self.a.width as i32, self.a.height as i32);
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, src);
      (gl.useProgram)(self.down.program);
      let uSrc = self.down.slot(gl3, c"u_src")?;
      let uTx = self.down.slot(gl3, c"u_tx")?;
      let uTy = self.down.slot(gl3, c"u_ty")?;
      (gl3.uniform1i)(uSrc, 0);
      // 4 tap 的偏移取**源图**一个纹素：半分辨率像素正好盖 2×2 源像素，取四角即可。
      let (sw, sh) = self.sourceExtent();
      (gl3.uniform1f)(uTx, 0.5 / sw.max(1) as f32);
      (gl3.uniform1f)(uTy, 0.5 / sh.max(1) as f32);
      self.down.draw(gl);

      // ② 可分离模糊 H：A → B。
      let radiusHalf = (self.cfg.radius as f32 * 0.5).max(1.0);
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, self.b.fbo);
      (gl.viewport)(0, 0, self.b.width as i32, self.b.height as i32);
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.a.tex);
      (gl.useProgram)(self.blur.program);
      let bSrc = self.blur.slot(gl3, c"u_src")?;
      let bDx = self.blur.slot(gl3, c"u_dx")?;
      let bDy = self.blur.slot(gl3, c"u_dy")?;
      let bRadius = self.blur.slot(gl3, c"u_radius")?;
      (gl3.uniform1i)(bSrc, 0);
      (gl3.uniform1f)(bDx, 1.0 / self.a.width.max(1) as f32);
      (gl3.uniform1f)(bDy, 0.0);
      (gl3.uniform1f)(bRadius, radiusHalf);
      self.blur.draw(gl);

      // ③ 可分离模糊 V：B → A。
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, self.a.fbo);
      (gl.viewport)(0, 0, self.a.width as i32, self.a.height as i32);
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.b.tex);
      (gl3.uniform1f)(bDx, 0.0);
      (gl3.uniform1f)(bDy, 1.0 / self.a.height.max(1) as f32);
      self.blur.draw(gl);

      // ④ 合成：原图 + 光晕 × 强度 → 全尺寸目的。
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, self.out.fbo);
      (gl.viewport)(0, 0, self.out.width as i32, self.out.height as i32);
      (gl3.activeTexture)(ffi::GL_TEXTURE0);
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, src);
      (gl3.activeTexture)(ffi::GL_TEXTURE0 + 1);
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, self.a.tex);
      (gl.useProgram)(self.comp.program);
      let cBase = self.comp.slot(gl3, c"u_base")?;
      let cHalo = self.comp.slot(gl3, c"u_halo")?;
      let cStrength = self.comp.slot(gl3, c"u_strength")?;
      (gl3.uniform1i)(cBase, 0);
      (gl3.uniform1i)(cHalo, 1);
      (gl3.uniform1f)(cStrength, self.cfg.strength.clamp(0.0, 4.0));
      self.comp.draw(gl);

      // 采样器单元还回去：后续读回/其它绘制默认都认 0 号单元。
      (gl3.activeTexture)(ffi::GL_TEXTURE0);
    }
    Ok(())
  }

  /// 源图尺寸 = 合成目的尺寸（两者同画幅；`run` 里 4 tap 偏移要用）。
  fn sourceExtent(&self) -> (u32, u32) {
    (self.out.width, self.out.height)
  }

  // - 作用：# Safety
  // - 参数：（self，self：值）；（&ffi::Gl3，gl3：借用）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`bloom::destroy(self, gl3)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub unsafe fn destroy(self, gl3: &ffi::Gl3) {
    unsafe {
      self.down.destroy(gl3);
      self.blur.destroy(gl3);
      self.comp.destroy(gl3);
      self.a.destroy(gl3);
      self.b.destroy(gl3);
      self.out.destroy(gl3);
    }
  }
}
