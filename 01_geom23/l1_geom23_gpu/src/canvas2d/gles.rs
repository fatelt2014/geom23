// 代码风格鸿蒙化
// 三维/USD 未涉及：二维离屏画布（GLES 档）
//! 是什么：GLES 档的二维离屏画布——借 `GlesPresenter::for_offscreen` 作上下文宿主，自己建
//!   「2× 超采样绘制 FBO（颜色渲染缓冲）→ `glBlitFramebuffer` 解析到 1× RGBA8 纹理 FBO → `glReadPixels`」
//!   这条离屏链，把顶点色三角形画成紧排 RGBA8（首行在上、线性预乘色）。
//! 为什么是超采样而不是 MSAA：本仓 GLES 入口表没有 `glRenderbufferStorageMultisample`；2× 超采样
//!   用现成的 `glRenderbufferStorage` + `glBlitFramebuffer` 就有和 Vulkan 4× MSAA / CPU 16 子扫描线
//!   同量级的边缘抗锯齿，且**放大**绘制再降采样，不是降分辨率换帧率。
//! 用在哪：`03_product/renderer_2d` 的 GPU 档在 Vulkan 不可用（或指定 GLES）时选它。

use std::ffi::CString;
use std::os::raw::c_void;
use std::sync::{Mutex, MutexGuard};

use crate::gles::GlesPresenter;
use crate::gles::ffi;

use super::Vertex2d;

/// `GL_READ_FRAMEBUFFER` / `GL_DRAW_FRAMEBUFFER` / `GL_PACK_ALIGNMENT` / `GL_MAX_RENDERBUFFER_SIZE`。
const GL_READ_FRAMEBUFFER: u32 = 0x8CA8;
const GL_DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const GL_PACK_ALIGNMENT: u32 = 0x0D05;
const GL_MAX_RENDERBUFFER_SIZE: u32 = 0x84E8;
/// 顶点字节步长：`[f32;2]` + `[f32;4]` = 24。
const STRIDE: i32 = 24;

// GL 的 NDC +Y 朝上、Vulkan 的 NDC +Y 朝下：这里把 y 取反，两档的屏幕方向口径一致
// （输入 pos.y = -1 是画面顶行；回读后再翻行，输出首行 = 画面顶行）。
const VERT_SRC: &str = r#"attribute vec2 a_pos;
attribute vec4 a_col;
varying vec4 v_col;
void main() {
    gl_Position = vec4(a_pos.x, -a_pos.y, 0.0, 1.0);
    v_col = a_col;
}
"#;
const FRAG_SRC: &str = r#"precision mediump float;
varying vec4 v_col;
void main() {
    gl_FragColor = vec4(v_col.rgb * v_col.a, v_col.a);
}
"#;
/// `GL_ONE`：预乘源色混合的源因子（`ONE / ONE_MINUS_SRC_ALPHA`，RGB 与 A 同式）。
const GL_ONE: u32 = 1;
/// `GL_SCISSOR_TEST`：按区域清屏/绘制（只重绘脏区域，区域外像素保留）。
const GL_SCISSOR_TEST: u32 = 0x0C11;

/// 进程级串行锁：ANGLE 的默认 EGLDisplay 全进程共享，多个线程同时建/拆离屏上下文或同时
/// `eglInitialize` 会踩坏堆（测试并行跑多个 GLES 目标时实测 STATUS_HEAP_CORRUPTION）。
/// 离屏二维画布的整段生命周期串行化；单实例正常使用时无竞争、零开销。
static GLES_SERIAL: Mutex<()> = Mutex::new(());

/// 是什么：一块 GLES 离屏二维画布（隐藏窗口 + EGL/GLES3 上下文 + 超采样 FBO + 解析 FBO）。
pub struct GlesCanvas {
  /// 串行锁守卫（持有到画布销毁；字段放在最后，先释放 GL 资源再解锁）。
  _serial: Option<MutexGuard<'static, ()>>,
  presenter: GlesPresenter,
  program: ffi::GlUint,
  attrPos: ffi::GlInt,
  attrCol: ffi::GlInt,
  vbo: ffi::GlUint,
  /// 顶点缓冲已分配容量（顶点数）；够用就走 `glBufferSubData`，不再每帧 `glBufferData` 重配。
  vboCap: usize,
  fboSs: ffi::GlUint,
  rboColor: ffi::GlUint,
  fboRs: ffi::GlUint,
  texRs: ffi::GlUint,
  width: u32,
  height: u32,
  ss: u32,
  renderer: String,
}

fn ioErr(context: &str, e: std::io::Error) -> String {
  format!("{context}: {e}")
}

impl GlesCanvas {
  // - 作用：是什么
  // - 参数：（u32，width：整数）；（u32，height：整数）
  // - 返回：（Result<Self, String>，结果结果）
  // - 常见使用方法：`gles::open(width, height)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn open(width: u32, height: u32) -> Result<Self, String> {
    if width == 0 || height == 0 {
      return Err("GLES 二维画布尺寸为 0".into());
    }
    let serial = GLES_SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut presenter =
      GlesPresenter::forOffscreen(width, height).map_err(|e| ioErr("GlesPresenter::for_offscreen", e))?;
    presenter.ensureCurrent().map_err(|e| ioErr("ensure_current", e))?;
    let (gl, gl3) = {
      let (a, b) = presenter.canvasGl();
      (*a, b.copied())
    };
    let gl3 = match gl3 {
      Some(g) => g,
      None => {
        presenter.destroy();
        return Err("GLES 上下文只有 ES2 入口表（缺 FBO/读回所需 ES3 入口）".into());
      }
    };
    // 适配器名（日志/面板用）。
    let renderer = unsafe {
      let p = (gl.getString)(ffi::GL_RENDERER);
      if p.is_null() {
        String::from("GLES")
      } else {
        std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
      }
    };

    // 程序：a_pos / a_col。
    let program = unsafe {
      let vs = crate::gles::compile(&gl, ffi::GL_VERTEX_SHADER, VERT_SRC).map_err(|e| ioErr("GLES 顶点着色器", e))?;
      let fs = match crate::gles::compile(&gl, ffi::GL_FRAGMENT_SHADER, FRAG_SRC) {
        Ok(fs) => fs,
        Err(e) => {
          (gl3.deleteShader)(vs);
          return Err(ioErr("GLES 片元着色器", e));
        }
      };
      let prog = (gl.createProgram)();
      (gl.attachShader)(prog, vs);
      (gl.attachShader)(prog, fs);
      (gl.linkProgram)(prog);
      let mut ok = 0i32;
      (gl.getProgramiv)(prog, ffi::GL_LINK_STATUS, &mut ok);
      (gl3.deleteShader)(vs);
      (gl3.deleteShader)(fs);
      if ok == 0 {
        (gl3.deleteProgram)(prog);
        presenter.destroy();
        return Err("GLES 二维程序链接失败".into());
      }
      prog
    };
    let loc = |name: &str| -> ffi::GlInt {
      let c = CString::new(name).unwrap();
      unsafe { (gl.getAttribLocation)(program, c.as_ptr()) }
    };
    let attrPos = loc("a_pos");
    let attrCol = loc("a_col");

    // 超采样倍数：2×（尺寸超 4096 或渲染缓冲上限不够时退 1×，绝不降分辨率、也不超上限）。
    let maxRb = unsafe {
      let mut v = 0i32;
      (gl3.getIntegerv)(GL_MAX_RENDERBUFFER_SIZE, &mut v);
      if v <= 0 { 4096 } else { v as u32 }
    };
    let ss = if width * 2 <= maxRb && height * 2 <= maxRb {
      2
    } else {
      1
    };
    let (sw, sh) = (width * ss, height * ss);

    // FBO_ss：超采样绘制目标（颜色渲染缓冲 RGBA8）；FBO_rs：解析目标（RGBA8 纹理，读回源）。
    let mut vbo = 0u32;
    let buildFbos = || -> Result<(u32, u32, u32, u32), String> {
      unsafe {
        let mut fbo = 0u32;
        let mut rbo = 0u32;
        (gl3.genFramebuffers)(1, &mut fbo);
        (gl3.genRenderbuffers)(1, &mut rbo);
        (gl3.bindRenderbuffer)(ffi::GL_RENDERBUFFER, rbo);
        (gl3.renderbufferStorage)(ffi::GL_RENDERBUFFER, ffi::GL_RGBA8, sw as i32, sh as i32);
        (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, fbo);
        (gl3.framebufferRenderbuffer)(
          ffi::GL_FRAMEBUFFER,
          ffi::GL_COLOR_ATTACHMENT0,
          ffi::GL_RENDERBUFFER,
          rbo,
        );
        let status = (gl3.checkFramebufferStatus)(ffi::GL_FRAMEBUFFER);
        if status != ffi::GL_FRAMEBUFFER_COMPLETE {
          (gl3.deleteFramebuffers)(1, &fbo);
          (gl3.deleteRenderbuffers)(1, &rbo);
          return Err(format!("GLES 超采样 FBO 不完整（0x{status:X}）"));
        }
        let mut fbo2 = 0u32;
        let mut tex = 0u32;
        (gl3.genFramebuffers)(1, &mut fbo2);
        (gl3.genTextures)(1, &mut tex);
        (gl3.bindTexture)(ffi::GL_TEXTURE_2D, tex);
        (gl3.texImage2d)(
          ffi::GL_TEXTURE_2D,
          0,
          ffi::GL_RGBA8 as i32,
          width as i32,
          height as i32,
          0,
          ffi::GL_RGBA,
          ffi::GL_UNSIGNED_BYTE,
          std::ptr::null(),
        );
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_NEAREST);
        (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_NEAREST);
        (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, fbo2);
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
          (gl3.deleteFramebuffers)(1, &fbo2);
          (gl3.deleteTextures)(1, &tex);
          (gl3.deleteFramebuffers)(1, &fbo);
          (gl3.deleteRenderbuffers)(1, &rbo);
          return Err(format!("GLES 解析 FBO 不完整（0x{status:X}）"));
        }
        Ok((fbo, rbo, fbo2, tex))
      }
    };
    let built = buildFbos();
    let (fboSs, rboColor, fboRs, texRs) = match built {
      Ok(v) => v,
      Err(e) => {
        // SAFETY: 上下文当前，程序刚链接完由本处回收。
        unsafe { (gl3.deleteProgram)(program) };
        presenter.destroy();
        return Err(e);
      }
    };
    unsafe {
      (gl.genBuffers)(1, &mut vbo);
    }
    Ok(Self {
      _serial: Some(serial),
      presenter,
      program,
      attrPos,
      attrCol,
      vbo,
      vboCap: 0,
      fboSs,
      rboColor,
      fboRs,
      texRs,
      width,
      height,
      ss,
      renderer,
    })
  }

  // - 作用：是什么
  // - 参数：（&mut self，self：借用）；（[f32; 4]，clear：定长数组）；（&[Vertex2d]，verts：借用）；（super::Region，region：值）；（&mut [u8]，out：借用）
  // - 返回：（Result<(), String>，结果结果）
  // - 常见使用方法：`gles::render(self, clear, verts, region, out)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn render( &mut self, clear: [f32; 4], verts: &[Vertex2d], region: super::Region, out: &mut [u8], ) -> Result<(), String> {
    if region.isEmpty() {
      return Ok(());
    }
    if region.x + region.w > self.width || region.y + region.h > self.height {
      return Err(format!(
        "重绘区域越界：({}, {}) {}×{} > 画幅 {}×{}",
        region.x, region.y, region.w, region.h, self.width, self.height
      ));
    }
    let need = region.byteLen();
    if out.len() < need {
      return Err(format!("回读缓冲太小：{} < {need}", out.len()));
    }
    self.presenter.ensureCurrent().map_err(|e| ioErr("ensure_current", e))?;
    let (gl, gl3) = {
      let (a, b) = self.presenter.canvasGl();
      (*a, b.copied().ok_or_else(|| "GLES 缺 ES3 入口表".to_string())?)
    };
    let (sw, sh) = (self.width * self.ss, self.height * self.ss);
    // 区域在 GL 坐标系（左下原点）下的矩形：SS 帧缓冲与解析帧缓冲各一份。
    let (rx, ry, rw, rh) = (region.x, region.y, region.w, region.h);
    let ssX = (rx * self.ss) as i32;
    let ssY = (sh - (ry + rh) * self.ss) as i32;
    let ssW = (rw * self.ss) as i32;
    let ssH = (rh * self.ss) as i32;
    let rsX = rx as i32;
    let rsY = (self.height - (ry + rh)) as i32;
    unsafe {
      // 1) 只清/只画 `region`（GL 剪刀，左下原点）。
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, self.fboSs);
      (gl.viewport)(0, 0, sw as i32, sh as i32);
      (gl.disable)(ffi::GL_DEPTH_TEST);
      (gl.disable)(ffi::GL_CULL_FACE);
      (gl.enable)(GL_SCISSOR_TEST);
      (gl3.scissor)(ssX, ssY, ssW, ssH);
      (gl.clearColor)(clear[0], clear[1], clear[2], clear[3]);
      (gl.clear)(ffi::GL_COLOR_BUFFER_BIT);
      if !verts.is_empty() {
        (gl.useProgram)(self.program);
        (gl.bindBuffer)(ffi::GL_ARRAY_BUFFER, self.vbo);
        let bytes = (verts.len() * 24) as isize;
        if verts.len() > self.vboCap {
          let mut cap = self.vboCap.max(4096);
          while cap < verts.len() {
            cap *= 2;
          }
          (gl.bufferData)(ffi::GL_ARRAY_BUFFER, (cap * 24) as isize, std::ptr::null(), ffi::GL_DYNAMIC_DRAW);
          self.vboCap = cap;
        }
        (gl3.bufferSubData)(ffi::GL_ARRAY_BUFFER, 0, bytes, verts.as_ptr() as *const c_void);
        (gl.enableVertexAttribArray)(self.attrPos as u32);
        (gl.vertexAttribPointer)(self.attrPos as u32, 2, ffi::GL_FLOAT, 0, STRIDE, std::ptr::null());
        (gl.enableVertexAttribArray)(self.attrCol as u32);
        (gl.vertexAttribPointer)(self.attrCol as u32, 4, ffi::GL_FLOAT, 0, STRIDE, 8 as *const c_void);
        (gl.enable)(ffi::GL_BLEND);
        (gl.blendFunc)(GL_ONE, ffi::GL_ONE_MINUS_SRC_ALPHA);
        (gl.drawArrays)(ffi::GL_TRIANGLES, 0, verts.len() as i32);
        (gl.disable)(ffi::GL_BLEND);
      }
      (gl.disable)(GL_SCISSOR_TEST);
      // 2) 只解析 `region`：超采样时 blit 这块到 1× 纹理 FBO（区域外像素原样保留）。
      if self.ss > 1 {
        (gl3.bindFramebuffer)(GL_READ_FRAMEBUFFER, self.fboSs);
        (gl3.bindFramebuffer)(GL_DRAW_FRAMEBUFFER, self.fboRs);
        (gl3.blitFramebuffer)(
          ssX,
          ssY,
          ssX + ssW,
          ssY + ssH,
          rsX,
          rsY,
          rsX + rw as i32,
          rsY + rh as i32,
          ffi::GL_COLOR_BUFFER_BIT,
          ffi::GL_NEAREST as u32,
        );
        (gl3.bindFramebuffer)(GL_READ_FRAMEBUFFER, self.fboRs);
      } else {
        (gl3.bindFramebuffer)(GL_READ_FRAMEBUFFER, self.fboSs);
      }
      // 3) 只读回 `region`（GL 行自下而上 → 读后按区域内翻行）。
      (gl3.pixelStorei)(GL_PACK_ALIGNMENT, 1);
      (gl3.readPixels)(
        if self.ss > 1 { rsX } else { ssX },
        if self.ss > 1 { rsY } else { ssY },
        rw as i32,
        rh as i32,
        ffi::GL_RGBA,
        ffi::GL_UNSIGNED_BYTE,
        out.as_mut_ptr() as *mut c_void,
      );
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
    }
    let row = (rw as usize) * 4;
    let h = rh as usize;
    let out = &mut out[..h * row];
    let half = h / 2;
    if half > 0 {
      let (upper, rest) = out.split_at_mut(half * row);
      let lowerStart = rest.len() - half * row;
      let lower = &mut rest[lowerStart..];
      for y in 0..half {
        let top = &mut upper[y * row..(y + 1) * row];
        let bottom = &mut lower[(half - 1 - y) * row..(half - y) * row];
        top.swap_with_slice(bottom);
      }
    }
    Ok(())
  }

  // - 作用：适配器/渲染器名
  // - 参数：（&self，self：借用）
  // - 返回：（&str，借用结果）
  // - 常见使用方法：`gles::adapter(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn adapter(&self) -> &str {
    &self.renderer
  }

  // - 作用：估算显存占用
  // - 参数：（&self，self：借用）
  // - 返回：（u64，整数结果）
  // - 常见使用方法：`gles::vramBytes(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn vramBytes(&self) -> u64 {
    let sw = (self.width * self.ss) as u64;
    let sh = (self.height * self.ss) as u64;
    sw * sh * 4 + (self.width as u64) * (self.height as u64) * 4 + 65536
  }

  fn release(&mut self) {
    if self.program == 0 && self.fboSs == 0 && self.fboRs == 0 {
      self.presenter.destroy();
      return;
    }
    let _ = self.presenter.ensureCurrent();
    let (gl, gl3) = {
      let (a, b) = self.presenter.canvasGl();
      (*a, b.copied())
    };
    unsafe {
      if self.vbo != 0 {
        (gl.deleteBuffers)(1, &self.vbo);
        self.vbo = 0;
      }
      if let Some(gl3) = gl3 {
        if self.fboRs != 0 {
          (gl3.deleteFramebuffers)(1, &self.fboRs);
          self.fboRs = 0;
        }
        if self.texRs != 0 {
          (gl3.deleteTextures)(1, &self.texRs);
          self.texRs = 0;
        }
        if self.fboSs != 0 {
          (gl3.deleteFramebuffers)(1, &self.fboSs);
          self.fboSs = 0;
        }
        if self.rboColor != 0 {
          (gl3.deleteRenderbuffers)(1, &self.rboColor);
          self.rboColor = 0;
        }
        if self.program != 0 {
          (gl3.deleteProgram)(self.program);
          self.program = 0;
        }
      }
    }
    self.presenter.destroy();
  }

  // - 作用：显式释放
  // - 参数：（mut self，self：值）
  // - 返回：（()，无返回值）
  // - 常见使用方法：`gles::destroy(self)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn destroy(mut self) {
    self.release();
  }
}

impl Drop for GlesCanvas {
  fn drop(&mut self) {
    self.release();
  }
}
