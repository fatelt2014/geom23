// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：GLES 呈现通路（含片元着色器模拟计算）。
//! 参数和返回：GlesPresenter 的创建、呈现与 compute。
//! 一般用法：Vulkan 建不起来时按顺序回退到这里。
//! 用在案例：3D 案例 的回退路径

pub mod bloom;
pub mod compute;
pub mod ffi;
pub mod image;
pub mod scene;

pub use bloom::{BloomCfg, BloomChain};

use core::ffi::{c_char, c_void};
use std::io;
use std::path::{Path, PathBuf};

use crate::dynamic_lib::Library;

use crate::presenter::FrameCounters;

use ffi::{
  EGL_ALPHA_SIZE, EGL_BLUE_SIZE, EGL_CONTEXT_CLIENT_VERSION, EGL_DEFAULT_DISPLAY, EGL_DEPTH_SIZE, EGL_GREEN_SIZE,
  EGL_NO_HANDLE, EGL_NONE, EGL_OPENGL_ES_API, EGL_RED_SIZE, EGL_RENDERABLE_TYPE, EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
  FRAGMENT_GLSL, GL_COLOR_BUFFER_BIT, GL_COMPILE_STATUS, GL_DEPTH_BUFFER_BIT, GL_FLOAT, GL_FRAGMENT_SHADER, GL_GEQUAL,
  GL_LINK_STATUS, GL_TRIANGLES, GL_VERTEX_SHADER, TRIANGLE_NDC, VERTEX_GLSL,
};

/// 环境变量：直接指定 ANGLE 目录（含 `libEGL.dll` 与 `libGLESv2.dll`）。
pub const ANGLE_DIR_ENV: &str = "GEOM23_ANGLE_DIR";

/// 诊断开关（台账 #9）：debug 构建开（逐调用 `glGetError` / `glFinish` 排错），
/// **release 构建默认关**——release 下不做逐调用错误查询，也不做同步等待。
///
/// 判据：开关默认值由 `cfg!(debug_assertions)` 定；release（`--release`，该 cfg 为假）
/// 下 `checkpoint` 直接返回、`glFinish` 不调用，面板的 `last_gl_error()` 也回 0。
pub(crate) const fn diagnosticsEnabled() -> bool {
  cfg!(debug_assertions)
}

/// GLES 的私有宿主窗口（隐藏、不出屏）。
///
/// 为什么需要：EGL 的窗口表面会占住它绑定的那个 HWND，而案例要**用 GDI 把整幅位图贴到主窗口**
/// （GPU 算、CPU 呈现）。两者抢同一个 HWND 时，GDI 贴图会被 GL 的窗口表面挡掉一块，
/// 表现是画面局部变成清屏色。所以 GLES 只在自己的隐藏窗口上建上下文，主窗口留给 GDI。
struct HostWindow(isize);

impl HostWindow {
  fn create(width: u32, height: u32) -> io::Result<Self> {
    // 与 `native_hidden` 的 Win32 声明保持同一签名（同 crate 内同名 extern 会合并）。
    unsafe extern "system" {
      fn GetModuleHandleW(name: *const u16) -> *mut c_void;
      fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
      ) -> *mut c_void;
    }
    // `STATIC` 是系统预注册类，不需要自己 RegisterClassW；WS_POPUP + 不 ShowWindow 即隐藏。
    const WS_POPUP: u32 = 0x8000_0000;
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "geom23 gl host\0".encode_utf16().collect();
    // SAFETY: 类名与标题都以 NUL 结尾且在调用期间存活；句柄由系统持有到 DestroyWindow。
    let hwnd = unsafe {
      CreateWindowExW(
        0,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        0,
        0,
        width.max(1) as i32,
        height.max(1) as i32,
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        GetModuleHandleW(core::ptr::null()),
        core::ptr::null_mut(),
      )
    };
    if hwnd.is_null() {
      return Err(io::Error::other("建不出 GLES 宿主窗口"));
    }
    Ok(Self(hwnd as isize))
  }

  /// 改宿主窗口客户区尺寸。
  ///
  /// EGL 窗口表面绑定的是这个原生窗口：只改 `glViewport` 而不 resize 窗口，
  /// 表面后备缓冲仍是旧尺寸，放大后的视口会被裁掉。窗口隐藏，位置不变。
  fn resize(&self, width: u32, height: u32) {
    // 与 `native_hidden` 的 Win32 声明保持同一签名（同 crate 内同名 extern 会合并）。
    unsafe extern "system" {
      fn SetWindowPos(
        hwnd: *mut c_void,
        hwnd_insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
      ) -> i32;
    }
    // SWP_NOMOVE=0x2 保持位置；SWP_NOZORDER=0x4 不动 Z 序；SWP_NOACTIVATE=0x10 不抢焦点。
    const FLAGS: u32 = 0x0002 | 0x0004 | 0x0010;
    // SAFETY: 句柄来自 [`Self::create`]，窗口存活；尺寸已在调用处取正。
    unsafe {
      SetWindowPos(
        self.0 as *mut c_void,
        core::ptr::null_mut(),
        0,
        0,
        width.max(1) as i32,
        height.max(1) as i32,
        FLAGS,
      );
    }
  }
}

impl Drop for HostWindow {
  fn drop(&mut self) {
    unsafe extern "system" {
      fn DestroyWindow(hwnd: *mut c_void) -> i32;
    }
    // SAFETY: 句柄来自本结构体的 `create`，只销毁一次。
    unsafe {
      DestroyWindow(self.0 as *mut c_void);
    }
  }
}

/// 是从别处借来的运行库（浏览器自带），还是就在本程序目录。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeSource {
  /// 程序自身目录（随程序分发）。
  Shipped,
  /// 系统里已装浏览器自带的 ANGLE。
  Borrowed,
  /// `GEOM23_ANGLE_DIR` 指定的目录。
  EnvDir,
}

/// 一组 ANGLE 运行库。
struct Runtime {
  egl: Library,
  gl: Library,
  dir: PathBuf,
  source: RuntimeSource,
}

/// 是什么：找一个能同时拿到 `libEGL` 与 `libGLESv2` 的目录。
/// 参数：无。
/// 返回：`(目录, 来源)`；找不到给 `None`。
/// 用在哪：`load_runtime` 与 `ready()`。
fn locate() -> Option<(PathBuf, RuntimeSource)> {
  if let Ok(dir) = std::env::var(ANGLE_DIR_ENV) {
    let dir = PathBuf::from(dir);
    if hasPair(&dir) {
      return Some((dir, RuntimeSource::EnvDir));
    }
  }
  if let Ok(exe) = std::env::current_exe() {
    if let Some(dir) = exe.parent().map(Path::to_path_buf) {
      if hasPair(&dir) {
        return Some((dir, RuntimeSource::Shipped));
      }
    }
  }
  for root in browserRoots() {
    if let Some(dir) = newestSubdirWithPair(&root) {
      return Some((dir, RuntimeSource::Borrowed));
    }
  }
  // 浏览器目录里可能只有 32 位那一份（本机 Chrome 就是），此时往已装的其它 Chromium 应用里找。
  for root in appRoots() {
    if let Some(dir) = shallowScanWithPair(&root) {
      return Some((dir, RuntimeSource::Borrowed));
    }
  }
  None
}

/// 目录里是否同时有 EGL 与 GLESv2 两份库，**且位数与本进程一致**。
///
/// 位数不符时 `LoadLibraryExW` 会失败并回 `ERROR_BAD_EXE_FORMAT(193)`，
/// 所以必须在挑选阶段就按 PE 头挡掉，否则「有库但加载不了」会伪装成「后端坏了」。
fn hasPair(dir: &Path) -> bool {
  let egl = dir.join("libEGL.dll");
  let gl = dir.join("libGLESv2.dll");
  if !egl.is_file() || !gl.is_file() {
    return false;
  }
  matches!(peMachine(&egl), Some(m) if m == targetMachine())
}

/// 本进程对应的 PE 机器码。
fn targetMachine() -> u16 {
  if cfg!(target_pointer_width = "64") {
    0x8664
  } else {
    0x014C
  }
}

/// 读 PE 头的 `Machine` 字段（`0x8664` x64 / `0x014C` x86 / `0xAA64` ARM64）。
fn peMachine(path: &Path) -> Option<u16> {
  use std::io::{Read, Seek, SeekFrom};
  let mut file = std::fs::File::open(path).ok()?;
  let mut lfanew = [0u8; 4];
  file.seek(SeekFrom::Start(0x3C)).ok()?;
  file.read_exact(&mut lfanew).ok()?;
  let offset = u32::from_le_bytes(lfanew) as u64;
  file.seek(SeekFrom::Start(offset + 4)).ok()?;
  let mut machine = [0u8; 2];
  file.read_exact(&mut machine).ok()?;
  Some(u16::from_le_bytes(machine))
}

/// 在根目录下按深度 2 找第一个带齐同位数 ANGLE 的目录（`Vendor\App` 这一层）。
fn shallowScanWithPair(root: &Path) -> Option<PathBuf> {
  let level1 = std::fs::read_dir(root).ok()?;
  for entry in level1.flatten() {
    let dir = entry.path();
    if !dir.is_dir() {
      continue;
    }
    if hasPair(&dir) {
      return Some(dir);
    }
    let Ok(level2) = std::fs::read_dir(&dir) else {
      continue;
    };
    for child in level2.flatten() {
      let child = child.path();
      if child.is_dir() && hasPair(&child) {
        return Some(child);
      }
    }
  }
  None
}

/// 已装 Chromium 应用的根目录：这类应用都自带一份 ANGLE。
fn appRoots() -> Vec<PathBuf> {
  let mut roots = Vec::new();
  for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
    if let Some(base) = std::env::var_os(key).map(PathBuf::from) {
      roots.push(base.clone());
      roots.push(base.join("Programs"));
    }
  }
  roots
}

/// 浏览器安装根目录（Windows 上 ANGLE 随 Chromium 一起发）。
fn browserRoots() -> Vec<PathBuf> {
  let mut roots = Vec::new();
  let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
  let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
  let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
  for base in [local.as_ref(), pf.as_ref(), pf86.as_ref()].into_iter().flatten() {
    roots.push(base.join("Google").join("Chrome").join("Application"));
    roots.push(base.join("Microsoft").join("Edge").join("Application"));
  }
  roots
}

/// 在根目录下按版本号从新到旧找第一个带齐两份库的子目录。
fn newestSubdirWithPair(root: &Path) -> Option<PathBuf> {
  let mut versions: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(root)
    .ok()?
    .filter_map(|e| e.ok())
    .filter(|e| e.path().is_dir())
    .filter_map(|e| {
      let name = e.file_name().to_string_lossy().into_owned();
      let key: Vec<u32> = name
        .split('.')
        .map(|p| p.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
      let path = e.path();
      hasPair(&path).then_some((key, path))
    })
    .collect();
  versions.sort_by(|a, b| b.0.cmp(&a.0));
  versions.into_iter().next().map(|(_, p)| p)
}

/// 是什么：真正把两份库加载进来。
/// 参数：无。
/// 返回：入口表可用的 [`Runtime`]；找不到目录或符号缺失给 `io::Error`。
/// 用在哪：`GlesPresenter::for_window` 与 `ready()`。
fn loadRuntime() -> io::Result<Runtime> {
  let (dir, source) = locate().ok_or_else(|| {
    io::Error::new(
      io::ErrorKind::NotFound,
      format!("未找到 ANGLE 运行库（可用 {ANGLE_DIR_ENV} 指定目录）"),
    )
  })?;
  let eglPath = dir.join("libEGL.dll");
  let glPath = dir.join("libGLESv2.dll");
  let egl = Library::openFromPath(&eglPath.display().to_string())?;
  let gl = Library::openFromPath(&glPath.display().to_string())?;
  Ok(Runtime { egl, gl, dir, source })
}

/// 是什么：按给定的可渲染类型位与上下文版本，做「选配置 → 建窗口表面 → 建上下文 → make current」。
/// 参数：`egl` 入口表；`display` 已初始化的显示；`hwnd` 客户区窗口句柄；
/// `renderable` 例如 `EGL_OPENGL_ES2_BIT` / `EGL_OPENGL_ES3_BIT`；`client_version` 2 或 3。
/// 返回：`(配置, 表面, 上下文)`；中途失败会把自己建的那点东西删干净再报错。
/// 用在哪：[`GlesPresenter::for_window`] 的版本协商（先 3 后 2）。
///
/// # Safety
///
/// `display` 必须由 `eglInitialize` 成功初始化过；`hwnd` 必须是有效 Win32 窗口句柄。
unsafe fn openContext(
  egl: &ffi::Egl,
  display: ffi::EglDisplay,
  hwnd: isize,
  renderable: ffi::EglInt,
  clientVersion: i32,
) -> io::Result<(ffi::EglConfig, ffi::EglSurface, ffi::EglContext)> {
  // SAFETY: 由调用方保证 display / hwnd 有效；参数数组以 `EGL_NONE` 结尾。
  unsafe {
    let attribs = [
      EGL_SURFACE_TYPE,
      EGL_WINDOW_BIT,
      EGL_RENDERABLE_TYPE,
      renderable,
      EGL_RED_SIZE,
      8,
      EGL_GREEN_SIZE,
      8,
      EGL_BLUE_SIZE,
      8,
      EGL_ALPHA_SIZE,
      8,
      // 深度位必须显式要：配置不给深度，`GL_DEPTH_TEST` 就是空转（画面里前后颠倒）。
      EGL_DEPTH_SIZE,
      24,
      EGL_NONE,
    ];
    let mut config: ffi::EglConfig = core::ptr::null_mut();
    let mut count = 0i32;
    if (egl.chooseConfig)(display, attribs.as_ptr(), &mut config, 1, &mut count) == 0 || count == 0 {
      return Err(io::Error::other(format!(
        "eglChooseConfig 没有可用配置（renderable=0x{renderable:X}）"
      )));
    }

    let surface = (egl.createWindowSurface)(display, config, hwnd as *mut c_void, core::ptr::null());
    if surface.is_null() {
      return Err(io::Error::other(format!(
        "eglCreateWindowSurface 失败（renderable=0x{renderable:X}）"
      )));
    }
    let ctxAttribs = [EGL_CONTEXT_CLIENT_VERSION, clientVersion, EGL_NONE];
    let context = (egl.createContext)(display, config, EGL_NO_HANDLE as ffi::EglContext, ctxAttribs.as_ptr());
    if context.is_null() {
      (egl.destroySurface)(display, surface);
      return Err(io::Error::other(format!(
        "eglCreateContext 失败（client_version={clientVersion}）"
      )));
    }
    if (egl.makeCurrent)(display, surface, surface, context) == 0 {
      (egl.destroyContext)(display, context);
      (egl.destroySurface)(display, surface);
      return Err(io::Error::other("eglMakeCurrent 失败"));
    }
    Ok((config, surface, context))
  }
}

/// 是什么：把 ES 3.0 子集入口一条条取出来（库导出优先，其次 `eglGetProcAddress`）。
/// 参数：`lib` 已加载的 `libGLESv2`；`get_proc` `eglGetProcAddress`。
/// 返回：可用的 [`ffi::Gl3`]；任一入口缺失给 `io::Error`（缺一条就不用这一档，不半开）。
/// 用在哪：[`GlesPresenter::for_window`] 在版本 ≥ 3.0 时。
fn loadGl3(lib: &Library, getProc: ffi::PfnGetProcAddress) -> io::Result<ffi::Gl3> {
  // SAFETY: 每个 `T` 都对应一条真实 GLES 3.0 入口，签名按 ES 3.0 规范逐项声明（见 `ffi`）。
  unsafe {
    Ok(ffi::Gl3 {
      genTextures: ffi::take3(lib, getProc, "glGenTextures")?,
      deleteTextures: ffi::take3(lib, getProc, "glDeleteTextures")?,
      bindTexture: ffi::take3(lib, getProc, "glBindTexture")?,
      activeTexture: ffi::take3(lib, getProc, "glActiveTexture")?,
      texImage2d: ffi::take3(lib, getProc, "glTexImage2D")?,
      texSubImage2d: ffi::take3(lib, getProc, "glTexSubImage2D")?,
      texParameteri: ffi::take3(lib, getProc, "glTexParameteri")?,
      genFramebuffers: ffi::take3(lib, getProc, "glGenFramebuffers")?,
      deleteFramebuffers: ffi::take3(lib, getProc, "glDeleteFramebuffers")?,
      bindFramebuffer: ffi::take3(lib, getProc, "glBindFramebuffer")?,
      framebufferTexture2d: ffi::take3(lib, getProc, "glFramebufferTexture2D")?,
      checkFramebufferStatus: ffi::take3(lib, getProc, "glCheckFramebufferStatus")?,
      getUniformLocation: ffi::take3(lib, getProc, "glGetUniformLocation")?,
      scissor: ffi::take3(lib, getProc, "glScissor")?,
      uniform1i: ffi::take3(lib, getProc, "glUniform1i")?,
      uniform1f: ffi::take3(lib, getProc, "glUniform1f")?,
      pixelStorei: ffi::take3(lib, getProc, "glPixelStorei")?,
      readPixels: ffi::take3(lib, getProc, "glReadPixels")?,
      getIntegerv: ffi::take3(lib, getProc, "glGetIntegerv")?,
      getStringi: ffi::take3(lib, getProc, "glGetStringi")?,
      deleteProgram: ffi::take3(lib, getProc, "glDeleteProgram")?,
      deleteShader: ffi::take3(lib, getProc, "glDeleteShader")?,
      bufferSubData: ffi::take3(lib, getProc, "glBufferSubData")?,
      bindBufferBase: ffi::take3(lib, getProc, "glBindBufferBase")?,
      getUniformBlockIndex: ffi::take3(lib, getProc, "glGetUniformBlockIndex")?,
      uniformBlockBinding: ffi::take3(lib, getProc, "glUniformBlockBinding")?,
      genRenderbuffers: ffi::take3(lib, getProc, "glGenRenderbuffers")?,
      deleteRenderbuffers: ffi::take3(lib, getProc, "glDeleteRenderbuffers")?,
      bindRenderbuffer: ffi::take3(lib, getProc, "glBindRenderbuffer")?,
      renderbufferStorage: ffi::take3(lib, getProc, "glRenderbufferStorage")?,
      framebufferRenderbuffer: ffi::take3(lib, getProc, "glFramebufferRenderbuffer")?,
      blitFramebuffer: ffi::take3(lib, getProc, "glBlitFramebuffer")?,
    })
  }
}

/// 是什么：本机 GLES 档能不能真的出图。
/// 参数：无。
/// 返回：能定位并加载 ANGLE（两份库齐、`eglGetDisplay` 可用）给 `true`。
/// 用在哪：三档可用性的 `gles` 位。
pub fn ready() -> bool {
  static READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
  *READY.get_or_init(|| loadRuntime().is_ok())
}

/// 运行库所在目录与来源（诊断与面板提示用）。
pub fn runtimeLocation() -> Option<(PathBuf, RuntimeSource)> {
  locate()
}

/// 是什么：把**当前线程**的调度优先级提一档（Windows 下 `ABOVE_NORMAL`，别的平台空操作）。
/// 参数：无。
/// 返回：无。
/// 用在哪：后台编 GLES 内核的那条线程开头。
///
/// 为什么要提：那一段是 ANGLE 的单线程昂价翻译（1.39 万行、十几处 `while (true)`），
/// 而同一时间主线程正拿满核跑 CPU 兜底的路径追踪。不提一档，实测同一份内核的编完时间
/// 在 61 秒到 171 秒以上之间飘；提一档让这条线程先拿到时间片，等待才回到一分钟量级。
pub fn boostCurrentThread() {
  #[cfg(windows)]
  {
    unsafe extern "system" {
      fn GetCurrentThread() -> isize;
      fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
    // SAFETY: 伪句柄无需释放；优先级常量取自 Windows 头文件。
    unsafe {
      SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
  }
}

/// C 档场景离屏目标：颜色纹理（RGBA8，供 `glReadPixels`）+ 深度渲染缓冲。
///
/// 尺寸与 `GlesPresenter::extent` 一致；`resize` 后按新尺寸重建。
struct SceneFbo {
  fbo: ffi::GlUint,
  color: ffi::GlUint,
  depth: ffi::GlUint,
  width: u32,
  height: u32,
}

impl SceneFbo {
  /// 释放 FBO 与其两个附件（上下文仍 current 时调用）。
  fn destroy(self, gl3: &ffi::Gl3) {
    // SAFETY: 句柄由本结构独占，且调用时上下文 current；只删一次。
    unsafe {
      (gl3.deleteFramebuffers)(1, &self.fbo);
      (gl3.deleteTextures)(1, &self.color);
      (gl3.deleteRenderbuffers)(1, &self.depth);
    }
  }
}

/// GLES 上屏器：一个窗口表面 + 一个 GLES 2.0 上下文 + 一支三角形管线。
pub struct GlesPresenter {
  egl: ffi::Egl,
  gl: ffi::Gl,
  display: ffi::EglDisplay,
  surface: ffi::EglSurface,
  context: ffi::EglContext,
  extent: (u32, u32),
  program: ffi::GlUint,
  attribPos: ffi::GlInt,
  /// 运行库目录，`Drop` 时打印诊断要用。
  dir: PathBuf,
  source: RuntimeSource,
  /// 本帧被 GL 拒绝的调用（诊断用，正常为空）。
  lastErrors: Vec<(&'static str, u32)>,
  /// 实际拿到的 ES 版本（`glGetString(GL_VERSION)` 解析结果）。
  es: (u32, u32),
  /// ES 3.0 上下文没建成时的原因；拿到了 3.0 就是 `None`。
  es3Error: Option<String>,
  /// ES 3.0 子集入口表；只有版本 ≥ 3.0 才有。
  gl3: Option<ffi::Gl3>,
  /// 上下文扩展名（ES 3.0 走 `glGetStringi`，ES 2.0 走 `glGetString`）。
  extensions: Vec<String>,
  /// ES 3.0 的计算通路（首次调用 [`Self::compute`] 时才建）。
  compute: Option<compute::Es3Compute>,
  /// ES 3.0 的图像内核（首次调用 [`Self::image_kernel`] 时才建；键是内核名 + 尺寸）。
  image: Option<(String, (u32, u32), image::Es3ImageKernel)>,
  /// 场景程序（GLSL ES 3.00，两块 std140 UBO；建不出来只是「画不了网格」，不影响三角形冒烟）。
  scene: Option<scene::SceneProgram>,
  /// 天空渐变程序：与场景程序一起建；本帧要铺渐变时才画。
  skyProgram: Option<scene::SkyProgram>,
  /// 本帧的天空（`set_sky` 给；`None` = 只清一色）。
  sky: Option<crate::scene::SkyPush>,
  /// 场景绘制是否开标准 alpha 混合（`set_scene_blend`；光栅产品半透明件用，缺省关）。
  sceneBlend: bool,
  /// 本帧的灯表（`set_lights` 给；`None` = 空表，只剩环境项）。
  ///
  /// 规范 §29.3：灯表整表进 GPU。这里是 GLES 档的落点——每帧一次 `glBufferSubData`
  /// 把整表写进 binding 1 的灯表 UBO，与 Vulkan 侧 UBO 同一份
  /// [`crate::scene::LightTable`] 字节。
  lights: Option<crate::scene::LightTable>,
  /// 场景程序建不起来时的原因（`None` = 可用或还没试过）。
  sceneError: Option<String>,
  /// C 档离屏场景 FBO（颜色纹理 + 深度渲染缓冲）；`None` = 还没建或 ES3 不可用。
  ///
  /// 规范 §29 对 C 的定义是「离屏画完回读进软目标」：场景画进自己的 FBO，
  /// 读回从 FBO 颜色附件走，隐藏宿主窗口的默认帧缓冲不参与出图链。
  sceneFbo: Option<SceneFbo>,
  /// 自发光光晕链（`Some` = 开着且已建好）：尺寸随画幅，画完场景后在显存里跑三步。
  ///
  /// 参数在 [`Self::set_bloom_cfg`] 里改，开关在 [`Self::set_bloom`] 里改——
  /// 两件事分开：改强度不该重建三张目标，开关也不该顺手丢掉已经建好的程序。
  bloom: Option<BloomChain>,
  /// 光晕参数（`None` = 关）。开着但链还没建（首帧 / 刚 resize）时按它建。
  bloomCfg: Option<BloomCfg>,
  /// 本帧提交/上传计数（`drain_frame_counters` 取出后清零），口径与 Vulkan 一致。
  frameCounters: FrameCounters,
  /// 私有宿主窗口：只有 [`Self::for_offscreen`] 建成的那条有；`None` 表示表面绑在调用方窗口上。
  host: Option<HostWindow>,
  /// 本实例的上下文是否**当前**绑在本线程（`eglMakeCurrent` 成功过、且没被 `destroy` 解绑）。
  ///
  /// 为什么要自己记（而不是每次都盲目 `eglMakeCurrent`）：`eglMakeCurrent` 换掉的是整个
  /// 线程的绑定，拿不到真正的失败原因；而「这线程有别的上下文刚被 `destroy` 解绑过」
  /// 是常态（切档 / 重建视口），盲调拿不到区分。记个布尔：解绑后第一次用到才重新绑。
  current: bool,
}

/// 本机 GLES 档能跑哪一种计算。
///
/// 命名口径：**没有 `Native` 这一档**——ES 3.1 的 `glDispatchCompute` 本仓库还没实现，
/// 所以即便设备报 3.1 也走模拟，不拿未实现的路径冒充原生 dispatch。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComputePath {
  /// 跑不了：版本 < 3.0，或缺 `EXT_color_buffer_float`（浮点纹理不可渲染）。
  Unavailable,
  /// ES 3.0 模拟：内核写成片元着色器，数据在 `R32F` 纹理里，一次全屏三角形 = 一次派发。
  EmulatedEs30,
}

impl ComputePath {
  /// 面板上的短语（只描述事实，不承诺「硬件光追」这类档位没有的能力）。
  // - 作用：取标签
  // - 参数：（无）
  // - 返回：（&'static str，返回值）
  // - 常见使用方法：`ComputePath::label()`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn label(self) -> &'static str {
    match self {
      Self::Unavailable => "不可用",
      Self::EmulatedEs30 => "ES 3.0 模拟（片元着色器）",
    }
  }
}

impl GlesPresenter {
  /// 是什么：在一扇**隐藏宿主窗口**上建 EGL 表面与 GLES 上下文（不吃主窗口）。
  /// 参数：`width` / `height` 宿主窗口尺寸（与主窗口客户区同量级即可）。
  /// 返回：可跑图像内核的 presenter；宿主窗口或上下文建不起来给 `io::Error`。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport` 的 GLES 档——GPU 算完的结果由 GDI 贴主窗口，
  ///   EGL 表面绑主窗口就会把贴图挡掉一块，所以 GLES 一律建在宿主窗口上。
  pub fn forOffscreen(width: u32, height: u32) -> io::Result<Self> {
    let host = HostWindow::create(width, height)?;
    let mut presenter = Self::forWindow(host.0, width, height)?;
    presenter.host = Some(host);
    Ok(presenter)
  }

  /// 是什么：为窗口建 EGL 表面与 GLES 2.0 上下文，并编好三角形管线。
  /// 参数：`hwnd` 客户区窗口句柄；`width` / `height` 客户区物理像素。
  /// 返回：可上屏的 presenter；运行库缺失、配置无解或编译失败都返回 `io::Error`。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport` 在 Vulkan 失败后按 `GpuGles` 档调用。
  pub fn forWindow(hwnd: isize, width: u32, height: u32) -> io::Result<Self> {
    let _t_prof = std::time::Instant::now();
    let prof = std::env::var_os("GEOM23_GPU_PROF").is_some();
    let rt = loadRuntime()?;
    if prof {
      eprintln!("[gles-init] 运行库 {:.0} ms", _t_prof.elapsed().as_secs_f64() * 1e3);
    }
    // SAFETY: 以下指针全部来自刚加载的库，签名与 `ffi` 里声明的一致。
    unsafe {
      let egl = ffi::Egl {
        getDisplay: ffi::take(&rt.egl, "eglGetDisplay")?,
        initialize: ffi::take(&rt.egl, "eglInitialize")?,
        bindApi: ffi::take(&rt.egl, "eglBindAPI")?,
        chooseConfig: ffi::take(&rt.egl, "eglChooseConfig")?,
        createWindowSurface: ffi::take(&rt.egl, "eglCreateWindowSurface")?,
        createContext: ffi::take(&rt.egl, "eglCreateContext")?,
        makeCurrent: ffi::take(&rt.egl, "eglMakeCurrent")?,
        swapBuffers: ffi::take(&rt.egl, "eglSwapBuffers")?,
        destroySurface: ffi::take(&rt.egl, "eglDestroySurface")?,
        destroyContext: ffi::take(&rt.egl, "eglDestroyContext")?,
        terminate: ffi::take(&rt.egl, "eglTerminate")?,
        getError: ffi::take(&rt.egl, "eglGetError")?,
        getProcAddress: ffi::take(&rt.egl, "eglGetProcAddress")?,
      };
      let gl = ffi::Gl {
        viewport: ffi::take(&rt.gl, "glViewport")?,
        clearColor: ffi::take(&rt.gl, "glClearColor")?,
        clear: ffi::take(&rt.gl, "glClear")?,
        createShader: ffi::take(&rt.gl, "glCreateShader")?,
        shaderSource: ffi::take(&rt.gl, "glShaderSource")?,
        compileShader: ffi::take(&rt.gl, "glCompileShader")?,
        getShaderiv: ffi::take(&rt.gl, "glGetShaderiv")?,
        getShaderInfoLog: ffi::take(&rt.gl, "glGetShaderInfoLog")?,
        createProgram: ffi::take(&rt.gl, "glCreateProgram")?,
        attachShader: ffi::take(&rt.gl, "glAttachShader")?,
        linkProgram: ffi::take(&rt.gl, "glLinkProgram")?,
        getProgramiv: ffi::take(&rt.gl, "glGetProgramiv")?,
        useProgram: ffi::take(&rt.gl, "glUseProgram")?,
        getAttribLocation: ffi::take(&rt.gl, "glGetAttribLocation")?,
        enableVertexAttribArray: ffi::take(&rt.gl, "glEnableVertexAttribArray")?,
        vertexAttribPointer: ffi::take(&rt.gl, "glVertexAttribPointer")?,
        drawArrays: ffi::take(&rt.gl, "glDrawArrays")?,
        drawElements: ffi::take(&rt.gl, "glDrawElements")?,
        enable: ffi::take(&rt.gl, "glEnable")?,
        disable: ffi::take(&rt.gl, "glDisable")?,
        blendFunc: ffi::take(&rt.gl, "glBlendFunc")?,
        depthFunc: ffi::take(&rt.gl, "glDepthFunc")?,
        cullFace: ffi::take(&rt.gl, "glCullFace")?,
        frontFace: ffi::take(&rt.gl, "glFrontFace")?,
        clearDepthf: ffi::take(&rt.gl, "glClearDepthf")?,
        uniformMatrix4fv: ffi::take(&rt.gl, "glUniformMatrix4fv")?,
        uniform4fv: ffi::take(&rt.gl, "glUniform4fv")?,
        uniform3fv: ffi::take(&rt.gl, "glUniform3fv")?,
        getUniformLocation: ffi::take(&rt.gl, "glGetUniformLocation")?,
        finish: ffi::take(&rt.gl, "glFinish")?,
        getError: ffi::take(&rt.gl, "glGetError")?,
        getString: ffi::take(&rt.gl, "glGetString")?,
        genBuffers: ffi::take(&rt.gl, "glGenBuffers")?,
        deleteBuffers: ffi::take(&rt.gl, "glDeleteBuffers")?,
        bindBuffer: ffi::take(&rt.gl, "glBindBuffer")?,
        bufferData: ffi::take(&rt.gl, "glBufferData")?,
      };

      let display = (egl.getDisplay)(EGL_DEFAULT_DISPLAY);
      if display.is_null() {
        return Err(io::Error::other("eglGetDisplay 返回空"));
      }
      let mut major = 0i32;
      let mut minor = 0i32;
      if (egl.initialize)(display, &mut major, &mut minor) == 0 {
        return Err(io::Error::other("eglInitialize 失败"));
      }
      (egl.bindApi)(EGL_OPENGL_ES_API as u32);

      // 版本协商：先要 ES 3.0（能拿它就跑「片元着色器模拟计算」），要不到再退 ES 2.0（只出图）。
      // 两次都失败才报错，错误文案取最后一次——第一次失败通常只是「本机没有 ES3 配置」。
      let mut opened = None;
      let mut lastError = io::Error::other("EGL 未尝试任何配置");
      let mut es3Error: Option<String> = None;
      for (renderable, clientVersion) in [(ffi::EGL_OPENGL_ES3_BIT, 3i32), (ffi::EGL_OPENGL_ES2_BIT, 2i32)] {
        match openContext(&egl, display, hwnd, renderable, clientVersion) {
          Ok(triple) => {
            opened = Some(triple);
            break;
          }
          Err(err) => {
            if clientVersion == 3 {
              es3Error = Some(err.to_string());
            }
            lastError = err;
          }
        }
      }
      let Some((config, surface, context)) = opened else {
        (egl.terminate)(display);
        return Err(lastError);
      };
      let _ = config;
      if prof {
        eprintln!("[gles-init] EGL 上下文 {:.0} ms", _t_prof.elapsed().as_secs_f64() * 1e3);
      }

      let mut presenter = Self {
        egl,
        gl,
        display,
        surface,
        context,
        extent: (width.max(1), height.max(1)),
        program: 0,
        attribPos: -1,
        dir: rt.dir,
        source: rt.source,
        lastErrors: Vec::new(),
        es: (2, 0),
        es3Error,
        gl3: None,
        extensions: Vec::new(),
        compute: None,
        image: None,
        scene: None,
        skyProgram: None,
        sky: None,
        sceneBlend: false,
        lights: None,
        sceneError: None,
        sceneFbo: None,
        bloom: None,
        bloomCfg: None,
        frameCounters: FrameCounters::default(),
        host: None,
        // `open_context` 里刚 `eglMakeCurrent` 成功。
        current: true,
      };
      presenter.es = presenter.detectVersion();
      if presenter.es.0 >= 3 {
        // ES 3.0 的入口在 ANGLE 里既有导出也有 `eglGetProcAddress`，`take3` 两条都试。
        let getProc = presenter.egl.getProcAddress;
        presenter.gl3 = Some(loadGl3(&rt.gl, getProc)?);
      }
      presenter.extensions = presenter.enumerateExtensions();
      let (program, attrib) = presenter.buildProgram()?;
      presenter.program = program;
      presenter.attribPos = attrib;
      presenter.applyViewport();
      if prof {
        eprintln!("[gles-init] 三角形程序 {:.0} ms", _t_prof.elapsed().as_secs_f64() * 1e3);
      }
      // 场景程序是**可选加强**：本机着色器编不出来时只降级为「只能出三角形」，
      // 不让整个 GLES 档陪葬（错误留在 `scene_error` 里供面板如实显示）。
      // 场景通路两块真 UBO 需要 ES 3.0 子集：`gl3` 缺失时不建，记缺口。
      match presenter.gl3 {
        None => presenter.sceneError = Some("无 ES 3.0 子集，UBO 场景程序不可用".to_string()),
        Some(ref gl3) => match scene::SceneProgram::build(&presenter.gl, gl3) {
          Ok(program) => {
            presenter.scene = Some(program);
            if prof {
              eprintln!("[gles-init] 场景程序 {:.0} ms", _t_prof.elapsed().as_secs_f64() * 1e3);
            }
          }
          Err(err) => presenter.sceneError = Some(err.to_string()),
        },
      }
      // 天空同理：编不出来就不铺渐变（清屏色兜底），不让整档陪葬。
      if let Ok(program) = scene::SkyProgram::build(&presenter.gl) {
        presenter.skyProgram = Some(program);
      }
      Ok(presenter)
    }
  }

  /// 编译并链接三角形管线；失败把驱动给的 info log 带进错误里。
  fn buildProgram(&self) -> io::Result<(ffi::GlUint, ffi::GlInt)> {
    let gl = &self.gl;
    // SAFETY: 当前上下文在本实例里且已 `make_current`；字符串以 NUL 结尾。
    unsafe {
      let vs = compile(gl, GL_VERTEX_SHADER, VERTEX_GLSL)?;
      let fs = compile(gl, GL_FRAGMENT_SHADER, FRAGMENT_GLSL)?;
      let program = (gl.createProgram)();
      (gl.attachShader)(program, vs);
      (gl.attachShader)(program, fs);
      (gl.linkProgram)(program);
      let mut ok = 0i32;
      (gl.getProgramiv)(program, GL_LINK_STATUS, &mut ok);
      if ok == 0 {
        return Err(io::Error::other("GLES 程序链接失败"));
      }
      let name = c"a_pos";
      let attrib = (gl.getAttribLocation)(program, name.as_ptr());
      if attrib < 0 {
        return Err(io::Error::other("GLES 程序里没有 a_pos"));
      }
      Ok((program, attrib))
    }
  }

  /// 把当前视口设成整块客户区。
  fn applyViewport(&self) {
    // SAFETY: 调用在已 `make_current` 的上下文里。
    unsafe {
      (self.gl.viewport)(0, 0, self.extent.0 as i32, self.extent.1 as i32);
    }
  }

  /// 按当前 `extent` 建/重建场景离屏 FBO（RGBA8 颜色纹理 + 24 位深度渲染缓冲）。
  ///
  /// 尺寸不变且已存在时直接返回；尺寸变化（`resize`）或首次创建时先删旧附件再建新的。
  /// 用在哪：`resize` 与 `draw_scene_inner`（防御性自愈：即使漏了 resize 也能对齐）。
  /// 失败（无 ES3 入口 / FBO 不完整）如实上报，不静默退回默认帧缓冲。
  fn ensureSceneFbo(&mut self) -> io::Result<()> {
    let Some(gl3) = self.gl3 else {
      return Err(io::Error::other(
        "GLES 无 ES3 入口，不能建离屏场景 FBO（C 档离屏回读需要 ES3）",
      ));
    };
    let (w, h) = self.extent;
    if let Some(f) = &self.sceneFbo {
      if f.width == w && f.height == h {
        return Ok(());
      }
    }
    if let Some(old) = self.sceneFbo.take() {
      old.destroy(&gl3);
    }
    // 光晕目标与画幅同命：全尺寸合成目的、半分辨率 ping-pong 都写死了尺寸，一起重建。
    if let Some(old) = self.bloom.take() {
      // SAFETY: 上面刚取了 `gl3`，上下文由调用方保证 current；链只在这里析构一次。
      unsafe { old.destroy(&gl3) };
    }
    // SAFETY: 调用方保证上下文 current；以下调用都作用于本线程当前上下文。
    unsafe {
      let mut color = 0u32;
      (gl3.genTextures)(1, &mut color);
      (gl3.bindTexture)(ffi::GL_TEXTURE_2D, color);
      (gl3.texImage2d)(
        ffi::GL_TEXTURE_2D,
        0,
        ffi::GL_RGBA8 as ffi::GlInt,
        w as i32,
        h as i32,
        0,
        ffi::GL_RGBA,
        ffi::GL_UNSIGNED_BYTE,
        core::ptr::null(),
      );
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_NEAREST);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_NEAREST);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_S, ffi::GL_CLAMP_TO_EDGE);
      (gl3.texParameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_WRAP_T, ffi::GL_CLAMP_TO_EDGE);

      let mut depth = 0u32;
      (gl3.genRenderbuffers)(1, &mut depth);
      (gl3.bindRenderbuffer)(ffi::GL_RENDERBUFFER, depth);
      (gl3.renderbufferStorage)(ffi::GL_RENDERBUFFER, ffi::GL_DEPTH_COMPONENT24, w as i32, h as i32);

      let mut fbo = 0u32;
      (gl3.genFramebuffers)(1, &mut fbo);
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, fbo);
      (gl3.framebufferTexture2d)(
        ffi::GL_FRAMEBUFFER,
        ffi::GL_COLOR_ATTACHMENT0,
        ffi::GL_TEXTURE_2D,
        color,
        0,
      );
      (gl3.framebufferRenderbuffer)(
        ffi::GL_FRAMEBUFFER,
        ffi::GL_DEPTH_ATTACHMENT,
        ffi::GL_RENDERBUFFER,
        depth,
      );
      let status = (gl3.checkFramebufferStatus)(ffi::GL_FRAMEBUFFER);
      (gl3.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
      if status != ffi::GL_FRAMEBUFFER_COMPLETE {
        (gl3.deleteFramebuffers)(1, &fbo);
        (gl3.deleteTextures)(1, &color);
        (gl3.deleteRenderbuffers)(1, &depth);
        return Err(io::Error::other(format!(
          "场景 FBO 不完整：status=0x{status:X}（{w}x{h}，RGBA8+DEPTH24）"
        )));
      }
      self.sceneFbo = Some(SceneFbo {
        fbo,
        color,
        depth,
        width: w,
        height: h,
      });
    }
    Ok(())
  }

  /// 场景绘制是否开标准 alpha 混合（缺省关）。光栅产品有半透明材质时打开；
  /// 内置视口保持关闭，避免旧路径里 alpha=光晕掩码被当成混合权重。
  pub fn setSceneBlend(&mut self, on: bool) {
    self.sceneBlend = on;
  }

  /// 开 / 关自发光光晕（`None` = 关）。开着的帧在场景画完之后于显存里跑三步全屏后处理。
  ///
  /// 为什么按帧给而不在构造时定死：同一台视口既要在「看得见光晕」下出图，也要能一键对照
  /// 「没有光晕」的原样——开关进 env / 面板，渲染器只认这一次设置。
  pub fn setBloom(&mut self, cfg: Option<BloomCfg>) {
    self.bloomCfg = cfg;
    if let (Some(chain), Some(cfg)) = (self.bloom.as_mut(), cfg) {
      // 已建链（画幅没变）：只换参数，不重建目标、不碰 GL（这里可能没有 current 上下文）。
      chain.setCfg(cfg);
    }
    // 关掉时不在这里销毁：`glDeleteTextures` 要求上下文 current，而本方法可能从
    // 消息泵里调。真正的回收放在 `apply_bloom`（每帧都在 current 上下文内）。
  }

  /// 当前光晕参数（`None` = 关）。
  pub fn bloomCfg(&self) -> Option<BloomCfg> {
    self.bloomCfg
  }

  /// 跑一次自发光光晕，返回「结果在哪张 FBO」（`None` = 没开 / 没链可建）。
  ///
  /// 建链时机：开着但链还没建、或画幅变了——三张目标把尺寸写死，画画幅一变整链重来。
  /// 建链失败**不吞**：光晕是这一帧画面的一部分，建不起来就如实报错（上层记 `gpu-error`），
  /// 而不是悄悄少一层光晕让人以为「就是这样」。
  fn applyBloom(&mut self, hasEmissive: bool) -> io::Result<Option<ffi::GlUint>> {
    let Some(gl3) = self.gl3 else {
      return Ok(None);
    };
    if self.bloomCfg.is_none() || !hasEmissive {
      // 关着 / 本帧没有发光件：顺手回收上一轮的目标（此处上下文 current，删除是安全的）。
      if let Some(old) = self.bloom.take() {
        // SAFETY: 上下文 current（`draw_scene_inner` 已 make_current）；链只析构一次。
        unsafe { old.destroy(&gl3) };
      }
      return Ok(None);
    }
    let Some(cfg) = self.bloomCfg else {
      return Ok(None);
    };
    let Some(scene) = self.sceneFbo.as_ref() else {
      return Ok(None);
    };
    let (w, h) = (scene.width, scene.height);
    let src = scene.color;
    let stale = self.bloom.as_ref().map(|chain| !chain.fits(w, h)).unwrap_or(true);
    if stale {
      if let Some(old) = self.bloom.take() {
        // SAFETY: 上下文 current（`draw_scene_inner` 已 make_current）；链只析构一次。
        unsafe { old.destroy(&gl3) };
      }
      // SAFETY: 同上；`build` 里只碰当前上下文的纹理/FBO/程序。
      let chain = unsafe { BloomChain::build(&self.gl, &gl3, w, h, cfg) }?;
      self.bloom = Some(chain);
    } else if let Some(chain) = self.bloom.as_mut() {
      chain.setCfg(cfg);
    }
    let Some(chain) = self.bloom.as_ref() else {
      return Ok(None);
    };
    // SAFETY: 上下文 current；`src` 是场景 FBO 的颜色纹理（此刻没被当作附件绑定）。
    unsafe { chain.run(&self.gl, &gl3, src)? };
    Ok(Some(chain.outFbo()))
  }

  /// 当前场景 FBO 尺寸；未建（ES2/尚未绘制）为 `None`。
  ///
  /// 与 [`Self::requested_extent`]、读回缓冲尺寸三者应一致，resize 后由测试/探针复核。
  pub fn sceneFboExtent(&self) -> Option<(u32, u32)> {
    self.sceneFbo.as_ref().map(|f| (f.width, f.height))
  }

  /// 是什么：清底色 + 画一块橙色三角形 + 上屏。
  /// 参数：`bg` 清屏色（RGBA，0–1）。
  /// 返回：`eglSwapBuffers` 成功给 `Ok(())`，失败给 `io::Error`（本帧不出图）。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport::render` 的 GLES 分支。
  pub fn drawTriangle(&mut self, bg: [f32; 4]) -> io::Result<()> {
    self.lastErrors.clear();
    // SAFETY: 上下文在本实例里；`make_current` 失败会让后续调用无上下文，先挡掉。
    unsafe {
      if (self.egl.makeCurrent)(self.display, self.surface, self.surface, self.context) == 0 {
        return Err(io::Error::other("eglMakeCurrent 失败"));
      }
      self.checkpoint("make_current");
      (self.gl.viewport)(0, 0, self.extent.0 as i32, self.extent.1 as i32);
      self.checkpoint("viewport");
      (self.gl.clearColor)(bg[0], bg[1], bg[2], bg[3]);
      (self.gl.clear)(GL_COLOR_BUFFER_BIT);
      self.checkpoint("clear");
      (self.gl.useProgram)(self.program);
      self.checkpoint("use_program");
      (self.gl.enableVertexAttribArray)(self.attribPos as u32);
      self.checkpoint("enable_attrib");
      // ES2 允许客户端顶点数组：直接把常量数组交给驱动，不建 VBO。
      (self.gl.vertexAttribPointer)(self.attribPos as u32, 2, GL_FLOAT, 0, 0, TRIANGLE_NDC.as_ptr().cast());
      self.checkpoint("attrib_pointer");
      (self.gl.drawArrays)(GL_TRIANGLES, 0, TRIANGLE_NDC.len() as i32);
      self.checkpoint("draw_arrays");
      // `glFinish` 是同步等待，只在诊断构建开；release 不做这次同步。
      if diagnosticsEnabled() {
        (self.gl.finish)();
      }
      self.checkpoint("finish");
      if (self.egl.swapBuffers)(self.display, self.surface) == 0 {
        let code = (self.egl.getError)();
        return Err(io::Error::other(format!("eglSwapBuffers 失败：0x{code:X}")));
      }
    }
    Ok(())
  }

  /// 记一次 GL 错误：`glGetError` 有码就把调用名压进 `last_errors`（诊断用）。
  /// release 构建（`diagnostics_enabled() == false`）直接返回：不做逐调用错误查询。
  fn checkpoint(&mut self, name: &'static str) {
    if !diagnosticsEnabled() {
      return;
    }
    // SAFETY: 上下文在本实例里。
    let code = unsafe { (self.gl.getError)() };
    if code != 0 {
      self.lastErrors.push((name, code));
    }
  }

  /// 是什么：喂本帧的天空渐变（`None` = 不铺渐变，只清一色）。
  /// 参数：`sky` 与 Vulkan 档同一份 `SkyPush`（逆 VP + 两端色 + 暖调权重）。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport` 每帧绘制前调一次。
  pub fn setSky(&mut self, sky: Option<crate::scene::SkyPush>) {
    self.sky = sky;
  }

  /// 是什么：喂本帧的灯表（`None` = 空表，只剩环境项）。
  /// 参数：`lights` 与 Vulkan 档同一份 [`crate::scene::LightTable`]（§29.3 唯一转换点产）。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport` 每帧绘制前调一次，与 `set_sky` 同位。
  pub fn setLights(&mut self, lights: Option<crate::scene::LightTable>) {
    self.lights = lights;
  }

  /// 是什么：本帧当前持有的灯表（诊断/读数用；`None` = 没设过）。
  pub fn lights(&self) -> Option<&crate::scene::LightTable> {
    self.lights.as_ref()
  }

  /// 是什么：整表替换基色贴图表（表内 0 号恒为 1×1 白，`sources` 从 1 号起排）。
  /// 参数：`sources` 与 Vulkan 档同一份 [`crate::scene::TextureSource`]（线性 RGBA）。
  /// 返回：`Ok(())` 已落表；尺寸不自洽给 `io::Error`；场景程序没建起来给 `Unsupported`。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport` 的 GLES 分支每帧在 `draw_scene*` 之前调一次——
  ///   与 Vulkan 档 `Presenter::set_textures` 同一位置、同一份表。
  ///
  /// 为什么这里可以「每帧调」：`SceneProgram::set_textures` 先比表指纹，
  /// 整表没变就整段返回；真正贵的 `glTexImage2D` 只在换图那一帧发生。
  pub fn setTextures(&mut self, sources: &[crate::scene::TextureSource<'_>]) -> io::Result<()> {
    // 纹理入口全在 ES3 子集表上（`Gl3`）：没有它就没有 `glTexImage2D`，如实报错。
    let Some(gl3) = self.gl3.as_ref() else {
      return Err(io::Error::other("GLES 缺 ES3 子集入口表，无法上传贴图"));
    };
    match self.scene.as_mut() {
      Some(scene) => scene.setTextures(gl3, sources),
      None => Err(io::Error::other(
        self
          .sceneError
          .clone()
          .unwrap_or_else(|| "GLES 场景程序不可用".to_string()),
      )),
    }
  }

  /// 是什么：清底色 + 深度 + 按实例表画整份网格 + 上屏（GPU(GLES) 档的真场景）。
  /// 参数：`bg` 清屏色；`mesh` 合并网格；`instances` 实例表（空表 = 只清屏）。
  /// 返回：`Ok(())` 已上屏；场景程序没建起来给 `Unsupported`；`eglSwapBuffers` 失败给 `Other`。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport::render` 的 GLES 分支。
  pub fn drawScene(
    &mut self,
    bg: [f32; 4],
    mesh: &crate::scene::SceneMesh<'_>,
    instances: &[crate::scene::SceneInstance],
  ) -> io::Result<()> {
    self.drawSceneInner(bg, mesh, instances, None, None)
  }

  /// 是什么：同 [`Self::draw_scene`]，但把 render 侧的几何键透传下来。
  /// 参数：`mesh_key` 是 `render::gpu::geometry_key`（同源几何键）；`None` 退化为摊平切片身份。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport` 的 GLES 提交点（与 Vulkan 的 `draw_scene_keyed` 同口径）。
  ///
  /// 为什么要有：键透传前 GLES 侧只能按「摊平切片的分配身份」判几何变没变，
  /// 摊平缓冲每次重摊都换地址 ⇒ 键恒定不变时仍会重灌 VBO/IBO（台账「几何键透传未接」）。
  pub fn drawSceneKeyed(
    &mut self,
    bg: [f32; 4],
    mesh: &crate::scene::SceneMesh<'_>,
    instances: &[crate::scene::SceneInstance],
    meshKey: Option<u64>,
  ) -> io::Result<()> {
    self.drawSceneInner(bg, mesh, instances, None, meshKey)
  }

  fn drawSceneInner(
    &mut self,
    bg: [f32; 4],
    mesh: &crate::scene::SceneMesh<'_>,
    instances: &[crate::scene::SceneInstance],
    out: Option<&mut Vec<u8>>,
    meshKey: Option<u64>,
  ) -> io::Result<()> {
    if self.scene.is_none() {
      let why = self
        .sceneError
        .clone()
        .unwrap_or_else(|| "GLES 场景程序不可用".to_string());
      return Err(io::Error::other(why));
    }
    self.lastErrors.clear();
    self.frameCounters = FrameCounters::default();
    // SAFETY: 上下文在本实例里；`make_current` 失败前不碰任何 GL 入口。
    let madeCurrent = unsafe { (self.egl.makeCurrent)(self.display, self.surface, self.surface, self.context) != 0 };
    if !madeCurrent {
      return Err(io::Error::other("eglMakeCurrent 失败"));
    }
    self.current = true;
    self.checkpoint("make_current");

    // C 档（带读回）必须有自己的离屏 FBO；窗口上屏档在 ES3 下也走 FBO 再 blit，
    // 只有 ES2 无 FBO 入口时才退回默认帧缓冲（此时本就无法读回）。
    let capturing = out.is_some();
    let useFbo = if capturing || self.gl3.is_some() {
      self.ensureSceneFbo()?;
      true
    } else {
      false
    };
    let fboId = if useFbo {
      self.sceneFbo.as_ref().map(|f| f.fbo).unwrap_or(0)
    } else {
      0
    };
    let gl3 = self.gl3;
    // 这一帧的像素最后在哪张 FBO：默认是场景 FBO；开了光晕就换成链的合成目的。
    let mut presentFbo = fboId;

    unsafe {
      if useFbo {
        // 场景画进自建 FBO（颜色+深度），不碰隐藏宿主窗口的默认帧缓冲。
        (gl3.expect("FBO 路径需要 ES3 入口").bindFramebuffer)(ffi::GL_FRAMEBUFFER, fboId);
      }
      (self.gl.viewport)(0, 0, self.extent.0 as i32, self.extent.1 as i32);
      (self.gl.clearColor)(bg[0], bg[1], bg[2], 0.0);
      // 反向 Z（core 的 `Perspective` 近 = 1、远 = 0）：清成 0，比较用 `GEQUAL`。
      // 方向与符号约定：GLES 的 NDC `+Y` 朝上，与 core 一致，所以**不做 Y 翻转**；
      // 深度必须清 0 配 `GEQUAL`（大 = 近），改成 `LEQUAL` 会与 CPU/Vulkan 两档反向。
      (self.gl.clearDepthf)(0.0);
      (self.gl.clear)(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
      self.checkpoint("clear");
      (self.gl.enable)(ffi::GL_DEPTH_TEST);
      (self.gl.depthFunc)(GL_GEQUAL);
      // 绕序约定（规范 §27.3）：**正面 = 世界 CCW**。GLES 的 NDC `+Y` 朝上、不清翻转，
      // 所以 `GL_CCW` + `GL_BACK` 与 Vulkan 侧「折过 Y 翻转再 `CullMode::Back`」保留的是
      // **同一组三角形**——两个后端不许各自取反（§27.3 末条）。
      // 默认开：与 CPU / Vulkan 的「缺省剔背面」同口径；双面材质由 `SceneProgram::draw`
      // 逐实例 `glDisable(GL_CULL_FACE)` 覆盖，画完还原。
      (self.gl.enable)(ffi::GL_CULL_FACE);
      (self.gl.cullFace)(ffi::GL_BACK);
      (self.gl.frontFace)(ffi::GL_CCW);
      self.checkpoint("state");
      // 天空在最底下：先关深度（它不该和几何抢 Z），铺完再开回去。
      if let (Some(program), Some(push)) = (self.skyProgram.as_ref(), self.sky.as_ref()) {
        (self.gl.disable)(ffi::GL_DEPTH_TEST);
        program.draw(&self.gl, push);
        (self.gl.enable)(ffi::GL_DEPTH_TEST);
        self.checkpoint("sky");
      }
      if let Some(program) = self.scene.as_mut() {
        // 半透明材质走标准 alpha 混合；开关也负责恢复缺省，避免泄漏给后续绘制。
        if self.sceneBlend {
          (self.gl.enable)(ffi::GL_BLEND);
          (self.gl.blendFunc)(ffi::GL_SRC_ALPHA, ffi::GL_ONE_MINUS_SRC_ALPHA);
        } else {
          (self.gl.disable)(ffi::GL_BLEND);
        }
        // 灯表与天空同位：一帧一份，不随实例（§29.3）。没设过就传空表——
        // 与 Vulkan 侧 `lights.clone().unwrap_or_default()` 同口径，不沿用上一帧的灯。
        let table = self.lights.clone().unwrap_or_default();
        // mesh_key 是 render 侧 `geometry_key`（同源几何键）：键不变就跳过 VBO/IBO 重灌；
        // 走 [`Self::draw_scene`] 时是 `None`，退化为摊平切片的分配身份（见 `scene::MeshIdentity`）。
        let gl3 = self.gl3.as_ref().expect("场景通路需要 ES3 子集");
        program.draw(&self.gl, gl3, mesh, instances, &table, meshKey);
        (self.gl.disable)(ffi::GL_BLEND);
      }
      self.checkpoint("draw_elements");
      // `glFinish` 是同步等待，只在诊断构建开；release 不做这次同步。
      if diagnosticsEnabled() {
        (self.gl.finish)();
      }
      self.checkpoint("finish");
      // 自发光光晕：场景已画进 FBO 颜色附件，在显存里跑三步后处理（种子/模糊/合成）。
      // 结果在链自己的全尺寸纹理里——同一张纹理不能既当采样源又当颜色附件，
      // 所以读回与 blit 都改从那张走（`present_fbo`）。
      if useFbo {
        // 只有场景真的含发光件才跑光晕；没有发光件时整条链跳过（也回收旧链）。
        let hasEmissive = instances.iter().any(|i| i.emissive[3] > 0.0);
        presentFbo = self.applyBloom(hasEmissive)?.unwrap_or(fboId);
      }
    }

    // 真实几何上传量与 draw call 计入本帧 FrameCounters（键不变的帧 uploads=0）。
    if let Some(program) = self.scene.as_mut() {
      let (uploads, bytes) = program.takeGeometryUpload();
      self.frameCounters.uploads = uploads;
      self.frameCounters.uploadedBytes = bytes;
      // 台账是 u64（累计口径），`FrameCounters` 是 u32（单帧口径）：一帧画不到 42 亿次，
      // 饱和转换即可，不让类型差异逼出一个永远不会触发的错误分支。
      self.frameCounters.drawCalls = u32::try_from(program.submitCounters().drawCalls).unwrap_or(u32::MAX);
    }

    if capturing {
      // 读回必须在 FBO 仍绑定时进行（从颜色附件读）；交换后备缓冲的旧路径已移除。
      // 开了光晕时像素在链的合成目的里（`apply_bloom` 已把那个 FBO 绑上），
      // 所以只在「没换过 FBO」时才需要自己绑。
      if let Some(g) = gl3 {
        if presentFbo != fboId {
          unsafe {
            (g.bindFramebuffer)(ffi::GL_FRAMEBUFFER, presentFbo);
          }
        }
      }
      if let Some(buf) = out {
        self.readPixels(buf)?;
      }
      if let Some(g) = gl3 {
        // 读完解绑 FBO，把默认帧缓冲还给窗口表面（本档不 swap，窗口是隐藏宿主）。
        unsafe {
          (g.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
        }
      }
      return Ok(());
    }

    // 窗口上屏档（无读回）：把 FBO 颜色 blit 到默认帧缓冲，再 swap。
    if useFbo {
      if let Some(g) = gl3 {
        let (w, h) = self.extent;
        unsafe {
          (g.bindFramebuffer)(ffi::GL_READ_FRAMEBUFFER, presentFbo);
          (g.bindFramebuffer)(ffi::GL_DRAW_FRAMEBUFFER, 0);
          (g.blitFramebuffer)(
            0,
            0,
            w as i32,
            h as i32,
            0,
            0,
            w as i32,
            h as i32,
            GL_COLOR_BUFFER_BIT,
            // `GL_NEAREST` 是 `GlInt`（GL 常量表按 int 声明），blit 的 filter 要 `GlEnum`。
            ffi::GL_NEAREST as ffi::GlEnum,
          );
          (g.bindFramebuffer)(ffi::GL_FRAMEBUFFER, 0);
        }
      }
    }
    // SAFETY: 上下文仍在本实例里。
    if unsafe { (self.egl.swapBuffers)(self.display, self.surface) } == 0 {
      let code = unsafe { (self.egl.getError)() };
      return Err(io::Error::other(format!("eglSwapBuffers 失败：0x{code:X}")));
    }
    Ok(())
  }

  /// 把客户区读回成 `RGBA8`、首行在顶（翻掉 GL 的底行在前）。
  fn readPixels(&mut self, out: &mut Vec<u8>) -> io::Result<()> {
    out.clear();
    let Some(gl3) = self.gl3 else {
      return Err(io::Error::other("本机 GLES 无 ES 3.0 子集，无法读回"));
    };
    let (w, h) = (self.extent.0 as usize, self.extent.1 as usize);
    let need = w * h * 4;
    // 直接读进 `out`：以前先读一张同尺寸 `raw` 再整份搬到 `out`，等于每帧多一张
    // 2.4 MB 的临时缓冲（一趟分配 + 一趟读 + 一趟写）。尺寸一样，直接落 `out` 即可。
    //
    // 读回会写满整段，因此用 `reserve` + `set_len` 而不是 `resize(.., 0)`：
    // 复用容量时 `clear` 后的 `resize` 仍会把整段重新清零，而 glReadPixels 立刻覆盖它，
    // 稳态下这是每帧一次的无效 1.9MB 写。viewport 路径的 `Vec` 虽每帧新建，
    // 首帧也不必先清零（失败回填见下）。
    out.reserve(need);
    // SAFETY: `reserve` 后容量 ≥ need；随后的 glReadPixels 写满 `[0, need)`。
    unsafe { out.set_len(need) };
    // SAFETY: 上下文在本实例里；`out` 正好 `w * h * 4` 字节，与 RGBA/UNSIGNED_BYTE 匹配。
    unsafe {
      (gl3.pixelStorei)(ffi::GL_PACK_ALIGNMENT, 1);
      (gl3.readPixels)(
        0,
        0,
        w as i32,
        h as i32,
        0x1908, // GL_RGBA
        ffi::GL_UNSIGNED_BYTE,
        out.as_mut_ptr().cast(),
      );
    }
    // 诊断构建沿用 `checkpoint` 的错误查询开关：glReadPixels 失败时回填零并记录，
    // 保持旧实现「先清零、失败也不暴露未初始化内存」的行为。
    if diagnosticsEnabled() {
      let code = unsafe { (self.gl.getError)() };
      if code != 0 {
        out.fill(0);
        self.lastErrors.push(("read_pixels", code));
      }
    }
    // 原地翻行（`glReadPixels` 第 0 行是屏幕底边）：成对交换，只碰半个缓冲，
    // 不再为翻行另开目的地。
    for y in 0..h / 2 {
      let (lo, hi) = out.split_at_mut((h - 1 - y) * w * 4);
      lo[y * w * 4..y * w * 4 + w * 4].swap_with_slice(&mut hi[..w * 4]);
    }
    Ok(())
  }

  /// 是什么：同 [`Self::draw_scene`]，但把这一帧的客户区像素读回 `out`（RGBA8，逐行紧排、首行是顶）。
  /// 参数：`out` 会被清空再填满 `宽 × 高 × 4` 字节。
  /// 返回：同 `draw_scene`；读回要求 ES 3.0 子集（`glReadPixels` 在 [`ffi::Gl3`]），没有给 `Unsupported`。
  /// 用在哪：`gpu_probe --stage gles-scene` 的「GPU 画面 vs CPU 预期」取证。
  ///
  /// 为什么要翻行：`glReadPixels` 第 0 行是**屏幕底边**，而 Vulkan 回读与 CPU 光栅都是顶行在前。
  /// 不翻就是上下颠倒的两张图在比差异。
  pub fn drawSceneCapture(
    &mut self,
    bg: [f32; 4],
    mesh: &crate::scene::SceneMesh<'_>,
    instances: &[crate::scene::SceneInstance],
    out: &mut Vec<u8>,
  ) -> io::Result<()> {
    self.drawSceneInner(bg, mesh, instances, Some(out), None)
  }

  /// 是什么：同 [`Self::draw_scene_capture`]，但把 render 侧的几何键透传下来。
  /// 参数：`mesh_key` 意义同 [`Self::draw_scene_keyed`]；`out` 会被清空再填满 `宽 × 高 × 4` 字节。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport::draw_capture` 的 GLES 分支（读回帧也要共用同一个几何键）。
  pub fn drawSceneCaptureKeyed(
    &mut self,
    bg: [f32; 4],
    mesh: &crate::scene::SceneMesh<'_>,
    instances: &[crate::scene::SceneInstance],
    meshKey: Option<u64>,
    out: &mut Vec<u8>,
  ) -> io::Result<()> {
    self.drawSceneInner(bg, mesh, instances, Some(out), meshKey)
  }

  /// 是什么：本帧被 GL 拒绝的调用（调用名 + 错误码）。
  /// 参数：无。
  /// 返回：按发生顺序排列的列表；空表表示本帧没有 GL 错误。
  /// 用在哪：`gpu_probe --stage gles` 定位「清了屏但没出三角形」。
  pub fn errorStages(&self) -> &[(&'static str, u32)] {
    &self.lastErrors
  }

  /// 是什么：`a_pos` 的属性槽位（`glGetAttribLocation` 的结果）。
  /// 参数：无。
  /// 返回：`>= 0` 为有效槽位。
  /// 用在哪：探针排查「属性槽位非法导致 `glEnableVertexAttribArray` 被拒」。
  pub fn attributeIndex(&self) -> i32 {
    self.attribPos
  }

  /// 是什么：后端短名。
  /// 参数：无。
  /// 返回：固定 `"gles"`。
  /// 用在哪：面板与 `RenderOutcome` 的 `api` 段。
  pub fn backendName(&self) -> &'static str {
    "gles"
  }

  /// 是什么：当前交换区尺寸。
  /// 参数：无。
  /// 返回：`(宽, 高)`，px。
  /// 用在哪：`geom23_viewport::render::viewport::GpuViewport` 比对窗口尺寸，变了才 `resize`。
  pub fn requestedExtent(&self) -> (u32, u32) {
    self.extent
  }

  /// 是什么：本帧之后 GL 里残留的错误码（`glGetError`）。
  /// 参数：无。
  /// 返回：`0` 表示无错；其余为 GL 错误枚举（例如 `0x502` = `GL_INVALID_OPERATION`）。
  /// 用在哪：`gpu_probe --stage gles` 定位「清了屏但没出三角形」这类问题。
  pub fn glError(&self) -> u32 {
    // release 构建不做逐调用查询：直接回 0，不再调 `glGetError`。
    if !diagnosticsEnabled() {
      return 0;
    }
    // SAFETY: 上下文在本实例里。
    unsafe { (self.gl.getError)() }
  }

  /// 是什么：驱动自报的实现信息（`GL_VENDOR` / `GL_RENDERER` / `GL_VERSION`）。
  /// 参数：无。
  /// 返回：三段字符串，缺项给空串。
  /// 用在哪：探针打印「借的哪份 ANGLE、跑在什么后端上」。
  pub fn implementation(&self) -> (String, String, String) {
    // SAFETY: 上下文在本实例里；`glGetString` 返回静态 NUL 结尾串。
    unsafe {
      let read = |name| {
        let p = (self.gl.getString)(name);
        if p.is_null() {
          String::new()
        } else {
          std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
        }
      };
      (read(ffi::GL_VENDOR), read(ffi::GL_RENDERER), read(ffi::GL_VERSION))
    }
  }

  /// 是什么：改交换区尺寸。
  /// 参数：`width` / `height` 新的客户区物理像素。
  /// 返回：`eglMakeCurrent` 失败给 `Err`（旧实现吞掉失败仍返回 `Ok`，上层会以为 resize 成功）。
  /// 用在哪：窗口尺寸变化（`geom23_viewport::render::viewport::GpuViewport` 的 `capture`/`render`）。
  ///
  /// 尺寸变化的三处落点：
  /// 1. 隐藏宿主窗口用 `SetWindowPos` 跟着改——EGL 窗口表面绑定原生窗口，
  ///    不 resize 窗口、只设 viewport，放大后的画面会被旧后备缓冲裁掉；
  /// 2. `glViewport` 设成新尺寸；
  /// 3. 计算内核的 FBO/纹理按输出尺寸缓存（[`Self::image_kernel`] / [`Self::compute`]
  ///    的 extent 键），下次取内核发现尺寸变化会自动重建，这里不主动拆。
  ///
  /// EGL 窗口表面不需要在 resize 时 `eglDestroySurface`/重建：表面随原生窗口尺寸走，
  /// 重建只在换窗口/换配置时才需要。
  pub fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
    let (w, h) = (width.max(1), height.max(1));
    // SAFETY: display/surface/context 都是本实例持有的有效句柄。
    let ok = unsafe { (self.egl.makeCurrent)(self.display, self.surface, self.surface, self.context) };
    if ok == 0 {
      let code = unsafe { (self.egl.getError)() };
      return Err(io::Error::other(format!(
        "eglMakeCurrent 失败（resize {w}x{h}）：0x{code:X}"
      )));
    }
    self.current = true;
    if let Some(host) = &self.host {
      host.resize(w, h);
    }
    self.extent = (w, h);
    self.applyViewport();
    // FBO/视口/读回尺寸必须一起对齐：尺寸变了就按新尺寸重建颜色+深度附件，
    // 否则读回仍按旧 extent 分配、FBO 却是新尺寸（或反之），会越界/留黑边。
    if self.gl3.is_some() {
      self.ensureSceneFbo()?;
    }
    Ok(())
  }

  /// 取走本帧提交/上传计数并清零（与 Vulkan `drain_frame_counters` 同名同口径）。
  ///
  /// 用在哪：render GLES 提交点（当前该点仍内联写 0，见汇报「跨 crate 剩余」）；
  /// gpu crate 单测/探针可直接读真实 `uploads`/`uploaded_bytes`。
  pub fn drainFrameCounters(&mut self) -> FrameCounters {
    core::mem::take(&mut self.frameCounters)
  }

  /// 是什么：运行库目录与来源（诊断打印）。
  /// 参数：无。
  /// 返回：`(目录, 来源)`。
  /// 用在哪：`tools/gpu_probe` 的 GLES 阶段打印「借的哪份库」。
  pub fn runtime(&self) -> (&Path, RuntimeSource) {
    (self.dir.as_path(), self.source)
  }

  /// 是什么：解析 `glGetString(GL_VERSION)` 里的 `OpenGL ES <主>.<次>`。
  /// 参数：无（用当前上下文）。
  /// 返回：`(主, 次)`；串解析不了给 `(2, 0)`（保守：按最低档处理）。
  /// 用在哪：`for_window` 里判断要不要装 ES 3.0 子集入口。
  fn detectVersion(&self) -> (u32, u32) {
    // SAFETY: 上下文在本实例里。
    let text = unsafe {
      let p = (self.gl.getString)(ffi::GL_VERSION);
      if p.is_null() {
        String::new()
      } else {
        std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
      }
    };
    parseEsVersion(&text).unwrap_or((2, 0))
  }

  /// 是什么：枚举当前上下文的扩展名。
  /// 参数：无。
  /// 返回：扩展名列表；ES 3.0 走 `glGetStringi`（ES 3.0 起 `glGetString(GL_EXTENSIONS)` 会报错）。
  /// 用在哪：[`Self::compute_path`] 判 `EXT_color_buffer_float`。
  fn enumerateExtensions(&self) -> Vec<String> {
    // SAFETY: 上下文在本实例里；`glGetStringi` 返回静态 NUL 结尾串。
    unsafe {
      if let Some(gl3) = self.gl3 {
        let mut count = 0i32;
        (gl3.getIntegerv)(ffi::GL_NUM_EXTENSIONS, &mut count);
        let mut names = Vec::with_capacity(count.max(0) as usize);
        for index in 0..count.max(0) as u32 {
          let p = (gl3.getStringi)(ffi::GL_EXTENSIONS, index);
          if !p.is_null() {
            names.push(std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned());
          }
        }
        return names;
      }
      let p = (self.gl.getString)(ffi::GL_EXTENSIONS);
      if p.is_null() {
        return Vec::new();
      }
      std::ffi::CStr::from_ptr(p)
        .to_string_lossy()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
    }
  }

  /// 是什么：实际的 GLES 版本。
  /// 参数：无。
  /// 返回：`(主, 次)`，例如 `(3, 0)`。
  /// 用在哪：探针打印、面板「这一档是什么」的说明。
  pub fn esVersion(&self) -> (u32, u32) {
    self.es
  }

  /// 是什么：借出本实例的函数表（ES2 基线 + 可选 ES3 入口），只给同 crate 的
  ///   二维离屏画布（`crate::canvas2d::gles`）用——它把本实例当上下文宿主，自己建 FBO 画三角形。
  /// 参数：无。
  /// 返回：`(&Gl, Option<&Gl3>)`。调用前须先 `ensure_current()`（上下文要在当前线程才能下 GL 调用）。
  pub(crate) fn canvasGl(&self) -> (&ffi::Gl, Option<&ffi::Gl3>) {
    (&self.gl, self.gl3.as_ref())
  }

  /// 是什么：按本档实测结果给出能力表。
  /// 参数：无。
  /// 返回：[`crate::caps::Caps`]——ES ≥ 3.1 记原生 compute，ES 3.0 + 浮点可渲染记模拟 compute。
  /// 用在哪：上层拿它做门禁（不要自己拼 `supports_compute`）。
  pub fn caps(&self) -> crate::caps::Caps {
    crate::caps::Caps::glesRuntime(self.es, self.hasExtension("EXT_color_buffer_float"))
  }

  /// 台账 #7：按本机 GLES 实测能力选档（L0~L4）。
  ///
  /// 这是 `Caps::select_tier` 在真实 GLES 上下文上的生产入口；窗口档/探针
  /// 可据此报告当前能力阶梯。Vulkan 侧的物理设备 limits 探测尚未接入
  /// （见 `device.rs` 与 `caps.rs` 的落地注释），故 Vulkan 档暂无对应方法。
  pub fn tier(&self) -> crate::caps::Tier {
    self.caps().selectTier()
  }

  /// 台账 #8：最近一次场景绘制的逐实例 uniform/draw 调用计数。
  /// 场景程序尚未建立（首帧/驱动失败）时返回全 0。
  pub fn sceneSubmitCounters(&self) -> scene::SceneSubmitCounters {
    self.scene.as_ref().map(|s| s.submitCounters()).unwrap_or_default()
  }

  /// 是什么：ES 3.0 上下文没建成的原因（拿到了 3.0 就是 `None`）。
  /// 参数：无。
  /// 返回：失败文案，例如「eglChooseConfig 没有可用配置（renderable=0x40）」。
  /// 用在哪：探针打印「为什么退到了 ES 2.0」——不猜，直接给 EGL 的原话。
  pub fn es3Error(&self) -> Option<&str> {
    self.es3Error.as_deref()
  }

  /// 是什么：扩展名列表（只读）。    /// 参数：无。
  /// 返回：上下文自报的扩展名。
  /// 用在哪：诊断打印「有没有 `EXT_color_buffer_float`」。
  pub fn extensions(&self) -> &[String] {
    &self.extensions
  }

  /// 是什么：有没有某条扩展（带不带 `GL_` 前缀都认）。
  /// 参数：`name` 扩展名。
  /// 返回：有给 `true`。
  /// 用在哪：[`Self::compute_path`]。
  pub fn hasExtension(&self, name: &str) -> bool {
    let short = name.strip_prefix("GL_").unwrap_or(name);
    self
      .extensions
      .iter()
      .any(|e| e.strip_prefix("GL_").unwrap_or(e) == short)
  }

  /// 是什么：这一档能跑哪种计算。
  /// 参数：无。
  /// 返回：[`ComputePath::EmulatedEs30`]（版本 ≥ 3.0 且浮点纹理可渲染）或 [`ComputePath::Unavailable`]。
  /// 用在哪：三个案例的后端选择行、探针的阶段打印。
  pub fn computePath(&self) -> ComputePath {
    let es30 = self.es.0 >= 3;
    if es30 && self.gl3.is_some() && self.hasExtension("EXT_color_buffer_float") {
      ComputePath::EmulatedEs30
    } else {
      ComputePath::Unavailable
    }
  }

  /// 是什么：取（或首次建）ES 3.0 计算目标——`width × height` 个 texel 的浮点暂存。
  /// 参数：`width` / `height` 纹理尺寸（texel）；内核固定为「渐变」（`dst = src * scale + bias`）。
  /// 返回：可派发的 [`compute::Es3Compute`]；本档 `Unavailable` 或缺浮点渲染给 `io::Error`。
  /// 用在哪：`gpu_probe --stage gles-compute`；案例里「GPU 跑软光追」的批处理。
  pub fn compute(&mut self, width: u32, height: u32) -> io::Result<&mut compute::Es3Compute> {
    if self.computePath() == ComputePath::Unavailable {
      return Err(io::Error::other(format!(
        "本档计算不可用：ES {}.{} · 扩展 {} 条 · compute 表 {}",
        self.es.0,
        self.es.1,
        self.extensions.len(),
        if self.gl3.is_some() { "已装" } else { "未装" }
      )));
    }
    let gl3 = self.gl3.ok_or_else(|| io::Error::other("缺 ES 3.0 入口表"))?;
    if let Some(existing) = self.compute.as_ref() {
      if existing.extent() != (width.max(1), height.max(1)) {
        self.compute = None;
      }
    }
    if self.compute.is_none() {
      // SAFETY: 上下文在本实例里（`for_window` 已 `make_current` 过），这里只是确保它仍是当前。
      let current = unsafe { (self.egl.makeCurrent)(self.display, self.surface, self.surface, self.context) };
      if current == 0 {
        return Err(io::Error::other("eglMakeCurrent 失败"));
      }
      let kernel = compute::KernelEs3 {
        name: "gradient",
        fragment: ffi::GRADIENT_FS,
      };
      self.compute = Some(compute::Es3Compute::new(
        &self.gl,
        &gl3,
        &self.extensions,
        width.max(1),
        height.max(1),
        &kernel,
      )?);
    }
    self.compute.as_mut().ok_or_else(|| io::Error::other("计算目标未建立"))
  }

  /// 是什么：取（或首次建）ES 3.0 的**图像内核**——参数表纹理进、RGBA32F 出。
  /// 参数：`width` / `height` 输出像素；`kernel` 内核（名字参与缓存键，换内核就重建）。
  /// 返回：可派发的 [`image::Es3ImageKernel`]；本档 `Unavailable` 或缺浮点渲染给 `io::Error`。
  /// 用在哪：`geom23_viewport::GpuViewport::compute_image` 的 GLES 半边（光追档）。
  pub fn imageKernel(
    &mut self,
    width: u32,
    height: u32,
    kernel: &image::ImageKernelEs3<'_>,
  ) -> io::Result<&mut image::Es3ImageKernel> {
    if self.computePath() == ComputePath::Unavailable {
      return Err(io::Error::other(format!(
        "本档图像内核不可用：ES {}.{} · 扩展 {} 条 · compute 表 {}",
        self.es.0,
        self.es.1,
        self.extensions.len(),
        if self.gl3.is_some() { "已装" } else { "未装" }
      )));
    }
    let gl3 = self.gl3.ok_or_else(|| io::Error::other("缺 ES 3.0 入口表"))?;
    let want = (width.max(1), height.max(1));
    // 换了内核才整份重建（源码变了，程序必须重编）；**换尺寸只换目标**——
    // 光追那支内核在 GLES 上编一次是 45 秒量级，窗口拖动绝不能再来一遍。
    let stale = self.image.as_ref().is_some_and(|(name, _, _)| name != kernel.name);
    if stale {
      // 旧内核的纹理挂在**当前**上下文上：先确保上下文是本的，再让它 drop（删 GL 对象）。
      self.ensureCurrent()?;
      self.image = None;
    }
    // 每帧用到都确保一次：同一线程里别的 presenter 拆掉/换绑会把线程绑成无上下文，
    // 内核已建好也不代表现在能直接派发。
    self.ensureCurrent()?;
    if let Some((_, extent, built)) = self.image.as_mut() {
      if *extent != want {
        built.resize(want.0, want.1)?;
        *extent = want;
      }
    } else {
      let built = image::Es3ImageKernel::new(&self.gl, &gl3, &self.extensions, want.0, want.1, kernel)?;
      self.image = Some((kernel.name.to_string(), want, built));
    }
    self
      .image
      .as_mut()
      .map(|(_, _, kernel)| kernel)
      .ok_or_else(|| io::Error::other("图像内核未建立"))
  }

  /// 是什么：保证本实例的上下文是**本线程当前**的上下文（不是才 `eglMakeCurrent`）。
  /// 参数：无。
  /// 返回：已当前（或刚绑成）给 `Ok(())`；`eglMakeCurrent` 失败给 `io::Error`。
  /// 用在哪：`image_kernel` 首次建内核、以及每帧派发前（`run_prefix` / `run`）。
  ///
  /// 为什么要有这一步：GLES 的上下文是**绑定在线程上**的，而本仓库同一线程里会先后
  /// 建/拆多个 presenter（切档、重建视口、测试里 CPU→GPU 交替）。拆掉一个 presenter
  /// 时 `destroy` 会把线程绑成「无上下文」，之后新的 presenter 就算建好了也不一定是
  /// 当前的——GL 调用会静默变成 `GL_INVALID_OPERATION` / `GL_MAX_TEXTURE_SIZE=0`。
  pub fn ensureCurrent(&mut self) -> io::Result<()> {
    // 为什么**每次都绑**（不再信 `current` 早退）：`current` 只记得「本实例绑过」，
    // 记不住「现在绑的还是不是本实例」——同一线程里另建/另拆一个 presenter（光追离屏宿主、
    // 重建视口）都会把它顶掉，而它自己不知道。靠标志早退，本帧的 GL 调用就落在
    // 「当前无上下文」上：轻则 `GL_MAX_TEXTURE_SIZE=0`，重则死在这一帧（实测卡死/崩溃）。
    // `eglMakeCurrent` 重绑已经是当前上下文时是空操作，代价远小于一次 GL 调用。
    if self.display.is_null() {
      return Ok(());
    }
    // SAFETY: display / surface / context 都是本实例持有的有效句柄。
    let ok = unsafe { (self.egl.makeCurrent)(self.display, self.surface, self.surface, self.context) };
    if ok == 0 {
      self.current = false;
      return Err(io::Error::other("eglMakeCurrent 失败"));
    }
    self.current = true;
    Ok(())
  }

  /// 是什么：把本实例的上下文从**当前线程**解绑（`eglMakeCurrent` 换成无表面无上下文）。
  /// 参数：无。
  /// 返回：无。
  /// 用在哪：后台线程编完内核要把它交回主线程之前（见 `geom23_viewport::GpuViewport::start_gles_warm`）。
  ///
  /// 为什么要有：EGL 的上下文绑在线程上，一个上下文同一时刻只能在一个线程里 current。
  /// 后台线程编完就解绑，主线程后面每帧派发时 `ensure_current` 会重新绑到自己身上——
  /// 这条「用完就交还」的约定是 [`Self`] 能跨线程移交的前提。
  pub fn releaseCurrent(&mut self) {
    if !self.current || self.display.is_null() {
      return;
    }
    // SAFETY: display 是本实例持有的有效句柄；换成 NO_SURFACE/NO_CONTEXT 即解绑本线程。
    unsafe {
      (self.egl.makeCurrent)(
        self.display,
        EGL_NO_HANDLE as ffi::EglSurface,
        EGL_NO_HANDLE as ffi::EglSurface,
        EGL_NO_HANDLE as ffi::EglContext,
      );
    }
    self.current = false;
  }

  /// 是什么：释放上下文与表面（重复调用安全）。
  /// 参数：无。
  /// 返回：无。
  /// 用在哪：`Drop` 与案例切回 CPU 档。
  ///
  /// **不调 `eglTerminate`**：`eglGetDisplay(EGL_DEFAULT_DISPLAY)` 全进程只有一个 display，
  /// 多个 presenter（主窗口 + 离屏宿主、或前后两代视口）共用它；先释放的那个一旦
  /// `eglTerminate`，别人手里的上下文与表面就一起作废（表现为后续 GL 调用全返
  /// `GL_INVALID_OPERATION`、`GL_MAX_TEXTURE_SIZE` 读回 0）。EGL 进程退出时自然会收，
  /// 这里只解绑 + 销毁本实例自己的 context / surface。
  pub fn destroy(&mut self) {
    // 计算目标先于上下文释放：它的纹理/FBO 都挂在这个上下文上。
    if let Some((_, _, mut kernel)) = self.image.take() {
      kernel.destroy();
    }
    if let Some(mut compute) = self.compute.take() {
      compute.destroy();
    }
    // 场景 FBO 与 VBO/IBO/程序挂在本上下文上，必须在解绑/销毁上下文前释放。
    if let Some(fbo) = self.sceneFbo.take() {
      if let Some(gl3) = self.gl3 {
        fbo.destroy(&gl3);
      }
    }
    if let Some(scene) = self.scene.take() {
      if let Some(gl3) = self.gl3 {
        scene.destroy(&self.gl, &gl3);
      }
    }
    // SAFETY: 句柄来自本实例；置空后再调用会被下面的空值判断挡住。
    unsafe {
      if !self.display.is_null() {
        if self.current {
          (self.egl.makeCurrent)(
            self.display,
            EGL_NO_HANDLE as ffi::EglSurface,
            EGL_NO_HANDLE as ffi::EglSurface,
            EGL_NO_HANDLE as ffi::EglContext,
          );
          self.current = false;
        }
        if !self.context.is_null() {
          (self.egl.destroyContext)(self.display, self.context);
          self.context = core::ptr::null_mut();
        }
        if !self.surface.is_null() {
          (self.egl.destroySurface)(self.display, self.surface);
          self.surface = core::ptr::null_mut();
        }
        self.display = core::ptr::null_mut();
      }
    }
  }
}

impl Drop for GlesPresenter {
  fn drop(&mut self) {
    self.destroy();
  }
}

// SAFETY: 本结构体只持有 EGL / GL 句柄、入口表函数指针与自己的缓冲，**没有**指向线程栈的借用。
// 跨线程移交的纪律由调用方守（`geom23_viewport::GpuViewport::start_gles_warm`）：
// 一个实例同一时刻只在一个线程里 current——后台编完 `release_current` 才交回主线程，
// 主线程每帧派发前由 `ensure_current` 重新绑。EGL 允许上下文这样换线程绑定，
// 但不允许两个线程同时 current 同一个上下文；这条纪律写在这里，谁再移交都得照办。
unsafe impl Send for GlesPresenter {}

/// 编一支着色器，失败把 info log 带出来。
///
/// # Safety
///
/// 调用时必须有当前 GLES 上下文。
pub(super) unsafe fn compile(gl: &ffi::Gl, kind: ffi::GlEnum, source: &str) -> io::Result<ffi::GlUint> {
  let shader = unsafe { (gl.createShader)(kind) };
  let cSrc = std::ffi::CString::new(source).map_err(|_| io::Error::other("着色器源码含 NUL"))?;
  let ptr = cSrc.as_ptr();
  let len = source.len() as i32;
  // SAFETY: 一个源串，指针与长度一致，调用期间存活。
  unsafe {
    (gl.shaderSource)(shader, 1, &ptr as *const *const c_char, &len);
    (gl.compileShader)(shader);
    let mut ok = 0i32;
    (gl.getShaderiv)(shader, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
      let mut log = [0 as c_char; 512];
      let mut wrote = 0i32;
      (gl.getShaderInfoLog)(shader, log.len() as i32, &mut wrote, log.as_mut_ptr());
      let text = std::ffi::CStr::from_ptr(log.as_ptr()).to_string_lossy().into_owned();
      return Err(io::Error::other(format!("GLES 着色器编译失败：{text}")));
    }
  }
  Ok(shader)
}

/// 查 `GL_MAX_TEXTURE_SIZE`，把「查询失败 / 上下文未 current」与「设备真的只报 0」分开。
///
/// `glGetIntegerv` 在 C 里没有返回值：上下文未 current 时它不写 `params` 并产生
/// `GL_INVALID_OPERATION`，所以查询后必须再取一次 `glGetError`。返回 `Err` 时调用方
/// 不许按 0 折行或建纹理（台账：参数表折 2350 行、上限读 0 必失败）。
///
/// 用在哪：`image::Es3ImageKernel::new` / `upload`、`compute::Es3Compute::new` 三处。
///
/// # Safety
///
/// 调用方保证当前线程有 current 的 GLES 上下文（`GlesPresenter::ensure_current`）。
pub(super) fn queryMaxTextureSize(gl: &ffi::Gl, gl3: &ffi::Gl3, where_: &str) -> io::Result<u32> {
  // SAFETY: 上下文 current；`value` 是合法可写的单个 i32。
  unsafe {
    // 先清掉上一轮积压错误，避免把旧错误算到本次查询头上。
    while (gl.getError)() != 0 {}
    let mut value = 0i32;
    (gl3.getIntegerv)(ffi::GL_MAX_TEXTURE_SIZE, &mut value);
    let code = (gl.getError)();
    if let Some(message) = classifyLimitQuery(code, value, where_) {
      return Err(io::Error::other(message));
    }
    Ok(value as u32)
  }
}

/// 把一次上限查询的结果分成三种可区分的失败（纯函数，便于单测钉死因）。
///
/// - `code != 0`（典型 `0x502 = GL_INVALID_OPERATION`）：查询本身被 GL 拒绝，
///   最常见是**当前线程没有 current 的 GLES 上下文**（另一 presenter `destroy`
///   解绑后、或查询早于 `eglMakeCurrent`）；
/// - `code == 0` 但 `value <= 0`：调用没报错却读到 0/负，可能是上下文未 current
///   （`glGetIntegerv` 未写 `params`）或驱动确实不报告，二者都拒绝按 0 继续；
/// - 否则 `None`：上限有效。
///
/// 用在哪：[`query_max_texture_size`]；测试 `limit_query_classification`。
fn classifyLimitQuery(code: u32, value: i32, where_: &str) -> Option<String> {
  if code != 0 {
    return Some(format!(
      "{where_}：glGetIntegerv(GL_MAX_TEXTURE_SIZE) 失败，GL 错误 0x{code:X}（常见原因：当前线程没有 current 的 GLES 上下文，或查询早于 eglMakeCurrent）"
    ));
  }
  if value <= 0 {
    return Some(format!(
      "{where_}：GL_MAX_TEXTURE_SIZE={value}（读到 0 或负值）；上下文可能未 current（glGetIntegerv 未写回）或驱动未报告上限，拒绝按 0 折行/建纹理"
    ));
  }
  None
}

/// 逐调用取一次 GL 错误并打上调用标签（仅 debug 构建查询，开关同 [`diagnostics_enabled`]）。
///
/// 为什么不等到帧末统一查：GL 错误是粘性的，帧末只能拿到第一个错误，无法区分
/// 是纹理上传、FBO 附着还是 uniform 设置越界（台账 0x502 定位要求）。
///
/// # Safety
///
/// 调用方保证当前线程有 current 的 GLES 上下文。
pub(super) fn labeledError(gl: &ffi::Gl, label: &str) -> io::Result<()> {
  if !diagnosticsEnabled() {
    return Ok(());
  }
  // SAFETY: 上下文 current。
  let code = unsafe { (gl.getError)() };
  if code == 0 {
    Ok(())
  } else {
    Err(io::Error::other(format!("GLES {label} 后 GL 错误 0x{code:X}")))
  }
}

/// 是什么：从 `OpenGL ES 3.0 (ANGLE ...)` 这类串里取 `(主, 次)`。
/// 参数：`text` `glGetString(GL_VERSION)` 的原文。
/// 返回：解析成功给 `(主, 次)`；没有 `OpenGL ES ` 前缀或数字不合法给 `None`。
/// 用在哪：[`GlesPresenter::detect_version`]。
fn parseEsVersion(text: &str) -> Option<(u32, u32)> {
  let rest = text.split_once("OpenGL ES ").map(|(_, rest)| rest)?;
  let number = rest.split_whitespace().next()?;
  // ANGLE 报的是三段（`3.0.0`），核心规范报两段（`3.0`）——两种都要认，只取前两段。
  let mut parts = number.split('.');
  let major = parts.next()?.parse::<u32>().ok()?;
  let minor = parts.next().and_then(|minor| minor.parse::<u32>().ok()).unwrap_or(0);
  Some((major, minor))
}

#[cfg(test)]
#[path = "../../tests_src/gles/mod__tests.rs"]
mod tests;
