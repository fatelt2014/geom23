// USD 符合性待核：未过契约 §21 三闸
//! 是什么：GLES 呈现通路（含片元着色器模拟计算）。
//! 参数和返回：GlesPresenter 的创建、呈现与 compute。
//! 一般用法：Vulkan 建不起来时按顺序回退到这里。
//! 用在案例：3D 案例 的回退路径

pub mod compute;
pub mod ffi;
pub mod image;
pub mod scene;

use core::ffi::{c_char, c_void};
use std::io;
use std::path::{Path, PathBuf};

use geom23_platform::dynamic_lib::Library;

use ffi::{
    EGL_ALPHA_SIZE, EGL_BLUE_SIZE, EGL_CONTEXT_CLIENT_VERSION, EGL_DEFAULT_DISPLAY,
    EGL_DEPTH_SIZE, EGL_GREEN_SIZE, EGL_NONE, EGL_NO_HANDLE, EGL_OPENGL_ES_API, EGL_RED_SIZE,
    EGL_RENDERABLE_TYPE, EGL_SURFACE_TYPE, EGL_WINDOW_BIT, FRAGMENT_GLSL, GL_COLOR_BUFFER_BIT,
    GL_COMPILE_STATUS, GL_DEPTH_BUFFER_BIT, GL_FLOAT, GL_FRAGMENT_SHADER, GL_GEQUAL,
    GL_LINK_STATUS, GL_TRIANGLES, GL_VERTEX_SHADER, TRIANGLE_NDC, VERTEX_GLSL,
};

/// 环境变量：直接指定 ANGLE 目录（含 `libEGL.dll` 与 `libGLESv2.dll`）。
pub const ANGLE_DIR_ENV: &str = "GEOM23_ANGLE_DIR";

/// 诊断开关（台账 #9）：debug 构建开（逐调用 `glGetError` / `glFinish` 排错），
/// **release 构建默认关**——release 下不做逐调用错误查询，也不做同步等待。
///
/// 判据：开关默认值由 `cfg!(debug_assertions)` 定；release（`--release`，该 cfg 为假）
/// 下 `checkpoint` 直接返回、`glFinish` 不调用，面板的 `last_gl_error()` 也回 0。
pub(crate) const fn diagnostics_enabled() -> bool {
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
        unsafe extern "system" {
            fn GetModuleHandleW(name: *const u16) -> isize;
            fn CreateWindowExW(
                ex_style: u32,
                class: *const u16,
                title: *const u16,
                style: u32,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                parent: isize,
                menu: isize,
                instance: isize,
                param: *const core::ffi::c_void,
            ) -> isize;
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
                0,
                0,
                GetModuleHandleW(core::ptr::null()),
                core::ptr::null(),
            )
        };
        if hwnd == 0 {
            return Err(io::Error::other("建不出 GLES 宿主窗口"));
        }
        Ok(Self(hwnd))
    }

    /// 改宿主窗口客户区尺寸。
    ///
    /// EGL 窗口表面绑定的是这个原生窗口：只改 `glViewport` 而不 resize 窗口，
    /// 表面后备缓冲仍是旧尺寸，放大后的视口会被裁掉。窗口隐藏，位置不变。
    fn resize(&self, width: u32, height: u32) {
        unsafe extern "system" {
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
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
                self.0,
                0,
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
            fn DestroyWindow(hwnd: isize) -> i32;
        }
        // SAFETY: 句柄来自本结构体的 `create`，只销毁一次。
        unsafe {
            DestroyWindow(self.0);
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
        if has_pair(&dir) {
            return Some((dir, RuntimeSource::EnvDir));
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent().map(Path::to_path_buf)
        && has_pair(&dir)
    {
        return Some((dir, RuntimeSource::Shipped));
    }
    for root in browser_roots() {
        if let Some(dir) = newest_subdir_with_pair(&root) {
            return Some((dir, RuntimeSource::Borrowed));
        }
    }
    // 浏览器目录里可能只有 32 位那一份（本机 Chrome 就是），此时往已装的其它 Chromium 应用里找。
    for root in app_roots() {
        if let Some(dir) = shallow_scan_with_pair(&root) {
            return Some((dir, RuntimeSource::Borrowed));
        }
    }
    None
}

/// 目录里是否同时有 EGL 与 GLESv2 两份库，**且位数与本进程一致**。
///
/// 位数不符时 `LoadLibraryExW` 会失败并回 `ERROR_BAD_EXE_FORMAT(193)`，
/// 所以必须在挑选阶段就按 PE 头挡掉，否则「有库但加载不了」会伪装成「后端坏了」。
fn has_pair(dir: &Path) -> bool {
    let egl = dir.join("libEGL.dll");
    let gl = dir.join("libGLESv2.dll");
    if !egl.is_file() || !gl.is_file() {
        return false;
    }
    matches!(pe_machine(&egl), Some(m) if m == target_machine())
}

/// 本进程对应的 PE 机器码。
fn target_machine() -> u16 {
    if cfg!(target_pointer_width = "64") {
        0x8664
    } else {
        0x014C
    }
}

/// 读 PE 头的 `Machine` 字段（`0x8664` x64 / `0x014C` x86 / `0xAA64` ARM64）。
fn pe_machine(path: &Path) -> Option<u16> {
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
fn shallow_scan_with_pair(root: &Path) -> Option<PathBuf> {
    let level1 = std::fs::read_dir(root).ok()?;
    for entry in level1.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        if has_pair(&dir) {
            return Some(dir);
        }
        let Ok(level2) = std::fs::read_dir(&dir) else {
            continue;
        };
        for child in level2.flatten() {
            let child = child.path();
            if child.is_dir() && has_pair(&child) {
                return Some(child);
            }
        }
    }
    None
}

/// 已装 Chromium 应用的根目录：这类应用都自带一份 ANGLE。
fn app_roots() -> Vec<PathBuf> {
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
fn browser_roots() -> Vec<PathBuf> {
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
fn newest_subdir_with_pair(root: &Path) -> Option<PathBuf> {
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
            has_pair(&path).then_some((key, path))
        })
        .collect();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions.into_iter().next().map(|(_, p)| p)
}

/// 是什么：真正把两份库加载进来。
/// 参数：无。
/// 返回：入口表可用的 [`Runtime`]；找不到目录或符号缺失给 `io::Error`。
/// 用在哪：`GlesPresenter::for_window` 与 `ready()`。
fn load_runtime() -> io::Result<Runtime> {
    let (dir, source) = locate().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("未找到 ANGLE 运行库（可用 {ANGLE_DIR_ENV} 指定目录）"),
        )
    })?;
    let egl_path = dir.join("libEGL.dll");
    let gl_path = dir.join("libGLESv2.dll");
    let egl = Library::open_from_path(&egl_path.display().to_string())?;
    let gl = Library::open_from_path(&gl_path.display().to_string())?;
    Ok(Runtime {
        egl,
        gl,
        dir,
        source,
    })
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
unsafe fn open_context(
    egl: &ffi::Egl,
    display: ffi::EglDisplay,
    hwnd: isize,
    renderable: ffi::EglInt,
    client_version: i32,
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
        if (egl.choose_config)(display, attribs.as_ptr(), &mut config, 1, &mut count) == 0
            || count == 0
        {
            return Err(io::Error::other(format!(
                "eglChooseConfig 没有可用配置（renderable=0x{renderable:X}）"
            )));
        }

        let surface =
            (egl.create_window_surface)(display, config, hwnd as *mut c_void, core::ptr::null());
        if surface.is_null() {
            return Err(io::Error::other(format!(
                "eglCreateWindowSurface 失败（renderable=0x{renderable:X}）"
            )));
        }
        let ctx_attribs = [EGL_CONTEXT_CLIENT_VERSION, client_version, EGL_NONE];
        let context = (egl.create_context)(
            display,
            config,
            EGL_NO_HANDLE as ffi::EglContext,
            ctx_attribs.as_ptr(),
        );
        if context.is_null() {
            (egl.destroy_surface)(display, surface);
            return Err(io::Error::other(format!(
                "eglCreateContext 失败（client_version={client_version}）"
            )));
        }
        if (egl.make_current)(display, surface, surface, context) == 0 {
            (egl.destroy_context)(display, context);
            (egl.destroy_surface)(display, surface);
            return Err(io::Error::other("eglMakeCurrent 失败"));
        }
        Ok((config, surface, context))
    }
}

/// 是什么：把 ES 3.0 子集入口一条条取出来（库导出优先，其次 `eglGetProcAddress`）。
/// 参数：`lib` 已加载的 `libGLESv2`；`get_proc` `eglGetProcAddress`。
/// 返回：可用的 [`ffi::Gl3`]；任一入口缺失给 `io::Error`（缺一条就不用这一档，不半开）。
/// 用在哪：[`GlesPresenter::for_window`] 在版本 ≥ 3.0 时。
fn load_gl3(
    lib: &Library,
    get_proc: ffi::PfnGetProcAddress,
) -> io::Result<ffi::Gl3> {
    // SAFETY: 每个 `T` 都对应一条真实 GLES 3.0 入口，签名按 ES 3.0 规范逐项声明（见 `ffi`）。
    unsafe {
        Ok(ffi::Gl3 {
            gen_textures: ffi::take3(lib, get_proc, "glGenTextures")?,
            delete_textures: ffi::take3(lib, get_proc, "glDeleteTextures")?,
            bind_texture: ffi::take3(lib, get_proc, "glBindTexture")?,
            active_texture: ffi::take3(lib, get_proc, "glActiveTexture")?,
            tex_image_2d: ffi::take3(lib, get_proc, "glTexImage2D")?,
            tex_sub_image_2d: ffi::take3(lib, get_proc, "glTexSubImage2D")?,
            tex_parameteri: ffi::take3(lib, get_proc, "glTexParameteri")?,
            gen_framebuffers: ffi::take3(lib, get_proc, "glGenFramebuffers")?,
            delete_framebuffers: ffi::take3(lib, get_proc, "glDeleteFramebuffers")?,
            bind_framebuffer: ffi::take3(lib, get_proc, "glBindFramebuffer")?,
            framebuffer_texture_2d: ffi::take3(lib, get_proc, "glFramebufferTexture2D")?,
            check_framebuffer_status: ffi::take3(lib, get_proc, "glCheckFramebufferStatus")?,
            get_uniform_location: ffi::take3(lib, get_proc, "glGetUniformLocation")?,
            uniform1i: ffi::take3(lib, get_proc, "glUniform1i")?,
            uniform1f: ffi::take3(lib, get_proc, "glUniform1f")?,
            pixel_storei: ffi::take3(lib, get_proc, "glPixelStorei")?,
            read_pixels: ffi::take3(lib, get_proc, "glReadPixels")?,
            get_integerv: ffi::take3(lib, get_proc, "glGetIntegerv")?,
            get_stringi: ffi::take3(lib, get_proc, "glGetStringi")?,
            delete_program: ffi::take3(lib, get_proc, "glDeleteProgram")?,
            delete_shader: ffi::take3(lib, get_proc, "glDeleteShader")?,
        })
    }
}

/// 是什么：本机 GLES 档能不能真的出图。
/// 参数：无。
/// 返回：能定位并加载 ANGLE（两份库齐、`eglGetDisplay` 可用）给 `true`。
/// 用在哪：三档可用性的 `gles` 位。
pub fn ready() -> bool {
    static READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *READY.get_or_init(|| load_runtime().is_ok())
}

/// 运行库所在目录与来源（诊断与面板提示用）。
pub fn runtime_location() -> Option<(PathBuf, RuntimeSource)> {
    locate()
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
    attrib_pos: ffi::GlInt,
    /// 运行库目录，`Drop` 时打印诊断要用。
    dir: PathBuf,
    source: RuntimeSource,
    /// 本帧被 GL 拒绝的调用（诊断用，正常为空）。
    last_errors: Vec<(&'static str, u32)>,
    /// 实际拿到的 ES 版本（`glGetString(GL_VERSION)` 解析结果）。
    es: (u32, u32),
    /// ES 3.0 上下文没建成时的原因；拿到了 3.0 就是 `None`。
    es3_error: Option<String>,
    /// ES 3.0 子集入口表；只有版本 ≥ 3.0 才有。
    gl3: Option<ffi::Gl3>,
    /// 上下文扩展名（ES 3.0 走 `glGetStringi`，ES 2.0 走 `glGetString`）。
    extensions: Vec<String>,
    /// ES 3.0 的计算通路（首次调用 [`Self::compute`] 时才建）。
    compute: Option<compute::Es3Compute>,
    /// ES 3.0 的图像内核（首次调用 [`Self::image_kernel`] 时才建；键是内核名 + 尺寸）。
    image: Option<(String, (u32, u32), image::Es3ImageKernel)>,
    /// 场景程序（GLSL ES 1.00，ES 2.0 就能跑；建不出来只是「画不了网格」，不影响三角形冒烟）。
    scene: Option<scene::SceneProgram>,
    /// 天空渐变程序：与场景程序一起建；本帧要铺渐变时才画。
    sky_program: Option<scene::SkyProgram>,
    /// 本帧的天空（`set_sky` 给；`None` = 只清一色）。
    sky: Option<crate::scene::SkyPush>,
    /// 本帧的灯表（`set_lights` 给；`None` = 空表，只剩环境项）。
    ///
    /// 规范 §29.3：灯表整表进 GPU。这里是 GLES 档的落点——每帧一次
    /// `glUniform4fv(u_lights, 32, …)` 把 8 槽全递上去，与 Vulkan 侧 528 B UBO 同一份
    /// [`crate::scene::LightTable`] 字节。
    lights: Option<crate::scene::LightTable>,
    /// 场景程序建不起来时的原因（`None` = 可用或还没试过）。
    scene_error: Option<String>,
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
    /// 用在哪：`render::GpuViewport` 的 GLES 档——GPU 算完的结果由 GDI 贴主窗口，
    ///   EGL 表面绑主窗口就会把贴图挡掉一块，所以 GLES 一律建在宿主窗口上。
    pub fn for_offscreen(width: u32, height: u32) -> io::Result<Self> {
        let host = HostWindow::create(width, height)?;
        let mut presenter = Self::for_window(host.0, width, height)?;
        presenter.host = Some(host);
        Ok(presenter)
    }

    /// 是什么：为窗口建 EGL 表面与 GLES 2.0 上下文，并编好三角形管线。
    /// 参数：`hwnd` 客户区窗口句柄；`width` / `height` 客户区物理像素。
    /// 返回：可上屏的 presenter；运行库缺失、配置无解或编译失败都返回 `io::Error`。
    /// 用在哪：`render::GpuViewport` 在 Vulkan 失败后按 `GpuGles` 档调用。
    pub fn for_window(hwnd: isize, width: u32, height: u32) -> io::Result<Self> {
        let rt = load_runtime()?;
        // SAFETY: 以下指针全部来自刚加载的库，签名与 `ffi` 里声明的一致。
        unsafe {
            let egl = ffi::Egl {
                get_display: ffi::take(&rt.egl, "eglGetDisplay")?,
                initialize: ffi::take(&rt.egl, "eglInitialize")?,
                bind_api: ffi::take(&rt.egl, "eglBindAPI")?,
                choose_config: ffi::take(&rt.egl, "eglChooseConfig")?,
                create_window_surface: ffi::take(&rt.egl, "eglCreateWindowSurface")?,
                create_context: ffi::take(&rt.egl, "eglCreateContext")?,
                make_current: ffi::take(&rt.egl, "eglMakeCurrent")?,
                swap_buffers: ffi::take(&rt.egl, "eglSwapBuffers")?,
                destroy_surface: ffi::take(&rt.egl, "eglDestroySurface")?,
                destroy_context: ffi::take(&rt.egl, "eglDestroyContext")?,
                terminate: ffi::take(&rt.egl, "eglTerminate")?,
                get_error: ffi::take(&rt.egl, "eglGetError")?,
                get_proc_address: ffi::take(&rt.egl, "eglGetProcAddress")?,
            };
            let gl = ffi::Gl {
                viewport: ffi::take(&rt.gl, "glViewport")?,
                clear_color: ffi::take(&rt.gl, "glClearColor")?,
                clear: ffi::take(&rt.gl, "glClear")?,
                create_shader: ffi::take(&rt.gl, "glCreateShader")?,
                shader_source: ffi::take(&rt.gl, "glShaderSource")?,
                compile_shader: ffi::take(&rt.gl, "glCompileShader")?,
                get_shaderiv: ffi::take(&rt.gl, "glGetShaderiv")?,
                get_shader_info_log: ffi::take(&rt.gl, "glGetShaderInfoLog")?,
                create_program: ffi::take(&rt.gl, "glCreateProgram")?,
                attach_shader: ffi::take(&rt.gl, "glAttachShader")?,
                link_program: ffi::take(&rt.gl, "glLinkProgram")?,
                get_programiv: ffi::take(&rt.gl, "glGetProgramiv")?,
                use_program: ffi::take(&rt.gl, "glUseProgram")?,
                get_attrib_location: ffi::take(&rt.gl, "glGetAttribLocation")?,
                enable_vertex_attrib_array: ffi::take(&rt.gl, "glEnableVertexAttribArray")?,
                vertex_attrib_pointer: ffi::take(&rt.gl, "glVertexAttribPointer")?,
                draw_arrays: ffi::take(&rt.gl, "glDrawArrays")?,
                draw_elements: ffi::take(&rt.gl, "glDrawElements")?,
                enable: ffi::take(&rt.gl, "glEnable")?,
                disable: ffi::take(&rt.gl, "glDisable")?,
                depth_func: ffi::take(&rt.gl, "glDepthFunc")?,
                cull_face: ffi::take(&rt.gl, "glCullFace")?,
                front_face: ffi::take(&rt.gl, "glFrontFace")?,
                clear_depthf: ffi::take(&rt.gl, "glClearDepthf")?,
                uniform_matrix4fv: ffi::take(&rt.gl, "glUniformMatrix4fv")?,
                uniform4fv: ffi::take(&rt.gl, "glUniform4fv")?,
                uniform3fv: ffi::take(&rt.gl, "glUniform3fv")?,
                get_uniform_location: ffi::take(&rt.gl, "glGetUniformLocation")?,
                finish: ffi::take(&rt.gl, "glFinish")?,
                get_error: ffi::take(&rt.gl, "glGetError")?,
                get_string: ffi::take(&rt.gl, "glGetString")?,
            };

            let display = (egl.get_display)(EGL_DEFAULT_DISPLAY);
            if display.is_null() {
                return Err(io::Error::other("eglGetDisplay 返回空"));
            }
            let mut major = 0i32;
            let mut minor = 0i32;
            if (egl.initialize)(display, &mut major, &mut minor) == 0 {
                return Err(io::Error::other("eglInitialize 失败"));
            }
            (egl.bind_api)(EGL_OPENGL_ES_API as u32);

            // 版本协商：先要 ES 3.0（能拿它就跑「片元着色器模拟计算」），要不到再退 ES 2.0（只出图）。
            // 两次都失败才报错，错误文案取最后一次——第一次失败通常只是「本机没有 ES3 配置」。
            let mut opened = None;
            let mut last_error = io::Error::other("EGL 未尝试任何配置");
            let mut es3_error: Option<String> = None;
            for (renderable, client_version) in [
                (ffi::EGL_OPENGL_ES3_BIT, 3i32),
                (ffi::EGL_OPENGL_ES2_BIT, 2i32),
            ] {
                match open_context(&egl, display, hwnd, renderable, client_version) {
                    Ok(triple) => {
                        opened = Some(triple);
                        break;
                    }
                    Err(err) => {
                        if client_version == 3 {
                            es3_error = Some(err.to_string());
                        }
                        last_error = err;
                    }
                }
            }
            let Some((config, surface, context)) = opened else {
                (egl.terminate)(display);
                return Err(last_error);
            };
            let _ = config;

            let mut presenter = Self {
                egl,
                gl,
                display,
                surface,
                context,
                extent: (width.max(1), height.max(1)),
                program: 0,
                attrib_pos: -1,
                dir: rt.dir,
                source: rt.source,
                last_errors: Vec::new(),
                es: (2, 0),
                es3_error,
                gl3: None,
                extensions: Vec::new(),
                compute: None,
                image: None,
                scene: None,
                sky_program: None,
                sky: None,
                lights: None,
                scene_error: None,
                host: None,
                // `open_context` 里刚 `eglMakeCurrent` 成功。
                current: true,
            };
            presenter.es = presenter.detect_version();
            if presenter.es.0 >= 3 {
                // ES 3.0 的入口在 ANGLE 里既有导出也有 `eglGetProcAddress`，`take3` 两条都试。
                let get_proc = presenter.egl.get_proc_address;
                presenter.gl3 = Some(load_gl3(&rt.gl, get_proc)?);
            }
            presenter.extensions = presenter.enumerate_extensions();
            let (program, attrib) = presenter.build_program()?;
            presenter.program = program;
            presenter.attrib_pos = attrib;
            presenter.apply_viewport();
            // 场景程序是**可选加强**：本机着色器编不出来时只降级为「只能出三角形」，
            // 不让整个 GLES 档陪葬（错误留在 `scene_error` 里供面板如实显示）。
            match scene::SceneProgram::build(&presenter.gl) {
                Ok(program) => presenter.scene = Some(program),
                Err(err) => presenter.scene_error = Some(err.to_string()),
            }
            // 天空同理：编不出来就不铺渐变（清屏色兜底），不让整档陪葬。
            if let Ok(program) = scene::SkyProgram::build(&presenter.gl) {
                presenter.sky_program = Some(program);
            }
            Ok(presenter)
        }
    }

    /// 编译并链接三角形管线；失败把驱动给的 info log 带进错误里。
    fn build_program(&self) -> io::Result<(ffi::GlUint, ffi::GlInt)> {
        let gl = &self.gl;
        // SAFETY: 当前上下文在本实例里且已 `make_current`；字符串以 NUL 结尾。
        unsafe {
            let vs = compile(gl, GL_VERTEX_SHADER, VERTEX_GLSL)?;
            let fs = compile(gl, GL_FRAGMENT_SHADER, FRAGMENT_GLSL)?;
            let program = (gl.create_program)();
            (gl.attach_shader)(program, vs);
            (gl.attach_shader)(program, fs);
            (gl.link_program)(program);
            let mut ok = 0i32;
            (gl.get_programiv)(program, GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                return Err(io::Error::other("GLES 程序链接失败"));
            }
            let name = c"a_pos";
            let attrib = (gl.get_attrib_location)(program, name.as_ptr());
            if attrib < 0 {
                return Err(io::Error::other("GLES 程序里没有 a_pos"));
            }
            Ok((program, attrib))
        }
    }

    /// 把当前视口设成整块客户区。
    fn apply_viewport(&self) {
        // SAFETY: 调用在已 `make_current` 的上下文里。
        unsafe {
            (self.gl.viewport)(0, 0, self.extent.0 as i32, self.extent.1 as i32);
        }
    }

    /// 是什么：清底色 + 画一块橙色三角形 + 上屏。
    /// 参数：`bg` 清屏色（RGBA，0–1）。
    /// 返回：`eglSwapBuffers` 成功给 `Ok(())`，失败给 `io::Error`（本帧不出图）。
    /// 用在哪：`render::GpuViewport::render` 的 GLES 分支。
    pub fn draw_triangle(&mut self, bg: [f32; 4]) -> io::Result<()> {
        self.last_errors.clear();
        // SAFETY: 上下文在本实例里；`make_current` 失败会让后续调用无上下文，先挡掉。
        unsafe {
            if (self.egl.make_current)(
                self.display,
                self.surface,
                self.surface,
                self.context,
            ) == 0
            {
                return Err(io::Error::other("eglMakeCurrent 失败"));
            }
            self.checkpoint("make_current");
            (self.gl.viewport)(0, 0, self.extent.0 as i32, self.extent.1 as i32);
            self.checkpoint("viewport");
            (self.gl.clear_color)(bg[0], bg[1], bg[2], bg[3]);
            (self.gl.clear)(GL_COLOR_BUFFER_BIT);
            self.checkpoint("clear");
            (self.gl.use_program)(self.program);
            self.checkpoint("use_program");
            (self.gl.enable_vertex_attrib_array)(self.attrib_pos as u32);
            self.checkpoint("enable_attrib");
            // ES2 允许客户端顶点数组：直接把常量数组交给驱动，不建 VBO。
            (self.gl.vertex_attrib_pointer)(
                self.attrib_pos as u32,
                2,
                GL_FLOAT,
                0,
                0,
                TRIANGLE_NDC.as_ptr().cast(),
            );
            self.checkpoint("attrib_pointer");
            (self.gl.draw_arrays)(GL_TRIANGLES, 0, TRIANGLE_NDC.len() as i32);
            self.checkpoint("draw_arrays");
            // `glFinish` 是同步等待，只在诊断构建开；release 不做这次同步。
            if diagnostics_enabled() {
                (self.gl.finish)();
            }
            self.checkpoint("finish");
            if (self.egl.swap_buffers)(self.display, self.surface) == 0 {
                let code = (self.egl.get_error)();
                return Err(io::Error::other(format!("eglSwapBuffers 失败：0x{code:X}")));
            }
        }
        Ok(())
    }

    /// 记一次 GL 错误：`glGetError` 有码就把调用名压进 `last_errors`（诊断用）。
    /// release 构建（`diagnostics_enabled() == false`）直接返回：不做逐调用错误查询。
    fn checkpoint(&mut self, name: &'static str) {
        if !diagnostics_enabled() {
            return;
        }
        // SAFETY: 上下文在本实例里。
        let code = unsafe { (self.gl.get_error)() };
        if code != 0 {
            self.last_errors.push((name, code));
        }
    }

    /// 是什么：喂本帧的天空渐变（`None` = 不铺渐变，只清一色）。
    /// 参数：`sky` 与 Vulkan 档同一份 `SkyPush`（逆 VP + 两端色 + 暖调权重）。
    /// 用在哪：`render::GpuViewport` 每帧绘制前调一次。
    pub fn set_sky(&mut self, sky: Option<crate::scene::SkyPush>) {
        self.sky = sky;
    }

    /// 是什么：喂本帧的灯表（`None` = 空表，只剩环境项）。
    /// 参数：`lights` 与 Vulkan 档同一份 [`crate::scene::LightTable`]（§29.3 唯一转换点产）。
    /// 用在哪：`render::GpuViewport` 每帧绘制前调一次，与 `set_sky` 同位。
    pub fn set_lights(&mut self, lights: Option<crate::scene::LightTable>) {
        self.lights = lights;
    }

    /// 是什么：本帧当前持有的灯表（诊断/读数用；`None` = 没设过）。
    pub fn lights(&self) -> Option<&crate::scene::LightTable> {
        self.lights.as_ref()
    }

    /// 是什么：清底色 + 深度 + 按实例表画整份网格 + 上屏（GPU(GLES) 档的真场景）。
    /// 参数：`bg` 清屏色；`mesh` 合并网格；`instances` 实例表（空表 = 只清屏）。
    /// 返回：`Ok(())` 已上屏；场景程序没建起来给 `Unsupported`；`eglSwapBuffers` 失败给 `Other`。
    /// 用在哪：`render::GpuViewport::render` 的 GLES 分支。
    pub fn draw_scene(
        &mut self,
        bg: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
    ) -> io::Result<()> {
        self.draw_scene_inner(bg, mesh, instances, None)
    }

    fn draw_scene_inner(
        &mut self,
        bg: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
        out: Option<&mut Vec<u8>>,
    ) -> io::Result<()> {
        if self.scene.is_none() {
            let why = self
                .scene_error
                .clone()
                .unwrap_or_else(|| "GLES 场景程序不可用".to_string());
            return Err(io::Error::other(why));
        }
        self.last_errors.clear();
        // SAFETY: 上下文在本实例里；`make_current` 失败前不碰任何 GL 入口。
        unsafe {
            if (self.egl.make_current)(
                self.display,
                self.surface,
                self.surface,
                self.context,
            ) == 0
            {
                return Err(io::Error::other("eglMakeCurrent 失败"));
            }
            self.checkpoint("make_current");
            (self.gl.viewport)(0, 0, self.extent.0 as i32, self.extent.1 as i32);
            (self.gl.clear_color)(bg[0], bg[1], bg[2], bg[3]);
            // 反向 Z（core 的 `Perspective` 近 = 1、远 = 0）：清成 0，比较用 `GEQUAL`。
            // 方向与符号约定：GLES 的 NDC `+Y` 朝上，与 core 一致，所以**不做 Y 翻转**；
            // 深度必须清 0 配 `GEQUAL`（大 = 近），改成 `LEQUAL` 会与 CPU/Vulkan 两档反向。
            (self.gl.clear_depthf)(0.0);
            (self.gl.clear)(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
            self.checkpoint("clear");
            (self.gl.enable)(ffi::GL_DEPTH_TEST);
            (self.gl.depth_func)(GL_GEQUAL);
            // 绕序约定（规范 §27.3）：**正面 = 世界 CCW**。GLES 的 NDC `+Y` 朝上、不清翻转，
            // 所以 `GL_CCW` + `GL_BACK` 与 Vulkan 侧「折过 Y 翻转再 `CullMode::Back`」保留的是
            // **同一组三角形**——两个后端不许各自取反（§27.3 末条）。
            // 默认开：与 CPU / Vulkan 的「缺省剔背面」同口径；双面材质由 `SceneProgram::draw`
            // 逐实例 `glDisable(GL_CULL_FACE)` 覆盖，画完还原。
            (self.gl.enable)(ffi::GL_CULL_FACE);
            (self.gl.cull_face)(ffi::GL_BACK);
            (self.gl.front_face)(ffi::GL_CCW);
            self.checkpoint("state");
            // 天空在最底下：先关深度（它不该和几何抢 Z），铺完再开回去。
            if let (Some(program), Some(push)) = (self.sky_program.as_ref(), self.sky.as_ref()) {
                (self.gl.disable)(ffi::GL_DEPTH_TEST);
                program.draw(&self.gl, push);
                (self.gl.enable)(ffi::GL_DEPTH_TEST);
                self.checkpoint("sky");
            }
            if let Some(program) = self.scene.as_mut() {
                // 灯表与天空同位：一帧一份，不随实例（§29.3）。没设过就传空表——
                // 与 Vulkan 侧 `lights.clone().unwrap_or_default()` 同口径，不沿用上一帧的灯。
                let table = self.lights.clone().unwrap_or_default();
                program.draw(&self.gl, mesh, instances, &table);
            }
            self.checkpoint("draw_elements");
            // `glFinish` 是同步等待，只在诊断构建开；release 不做这次同步。
            if diagnostics_enabled() {
                (self.gl.finish)();
            }
            self.checkpoint("finish");
        }
        // 读回必须在 `swap_buffers` **之前**：交换之后后备缓冲内容未定义。
        if let Some(out) = out {
            self.read_pixels(out)?;
        }
        // SAFETY: 上下文仍在本实例里。
        if unsafe { (self.egl.swap_buffers)(self.display, self.surface) } == 0 {
            let code = unsafe { (self.egl.get_error)() };
            return Err(io::Error::other(format!("eglSwapBuffers 失败：0x{code:X}")));
        }
        Ok(())
    }

    /// 把客户区读回成 `RGBA8`、首行在顶（翻掉 GL 的底行在前）。
    fn read_pixels(&mut self, out: &mut Vec<u8>) -> io::Result<()> {
        out.clear();
        let Some(gl3) = self.gl3 else {
            return Err(io::Error::other("本机 GLES 无 ES 3.0 子集，无法读回"));
        };
        let (w, h) = (self.extent.0 as usize, self.extent.1 as usize);
        let mut raw = vec![0u8; w * h * 4];
        // SAFETY: 上下文在本实例里；`raw` 正好 `w * h * 4` 字节，与 RGBA/UNSIGNED_BYTE 匹配。
        unsafe {
            (gl3.pixel_storei)(ffi::GL_PACK_ALIGNMENT, 1);
            (gl3.read_pixels)(
                0,
                0,
                w as i32,
                h as i32,
                0x1908, // GL_RGBA
                ffi::GL_UNSIGNED_BYTE,
                raw.as_mut_ptr().cast(),
            );
        }
        self.checkpoint("read_pixels");
        out.resize(w * h * 4, 0);
        for y in 0..h {
            let src = (h - 1 - y) * w * 4;
            let dst = y * w * 4;
            out[dst..dst + w * 4].copy_from_slice(&raw[src..src + w * 4]);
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
    pub fn draw_scene_capture(
        &mut self,
        bg: [f32; 4],
        mesh: &crate::scene::SceneMesh<'_>,
        instances: &[crate::scene::SceneInstance],
        out: &mut Vec<u8>,
    ) -> io::Result<()> {
        self.draw_scene_inner(bg, mesh, instances, Some(out))
    }

    /// 是什么：本帧被 GL 拒绝的调用（调用名 + 错误码）。
    /// 参数：无。
    /// 返回：按发生顺序排列的列表；空表表示本帧没有 GL 错误。
    /// 用在哪：`gpu_probe --stage gles` 定位「清了屏但没出三角形」。
    pub fn error_stages(&self) -> &[(&'static str, u32)] {
        &self.last_errors
    }

    /// 是什么：`a_pos` 的属性槽位（`glGetAttribLocation` 的结果）。
    /// 参数：无。
    /// 返回：`>= 0` 为有效槽位。
    /// 用在哪：探针排查「属性槽位非法导致 `glEnableVertexAttribArray` 被拒」。
    pub fn attribute_index(&self) -> i32 {
        self.attrib_pos
    }

    /// 是什么：后端短名。
    /// 参数：无。
    /// 返回：固定 `"gles"`。
    /// 用在哪：面板与 `RenderOutcome` 的 `api` 段。
    pub fn backend_name(&self) -> &'static str {
        "gles"
    }

    /// 是什么：当前交换区尺寸。
    /// 参数：无。
    /// 返回：`(宽, 高)`，px。
    /// 用在哪：`render::GpuViewport` 比对窗口尺寸，变了才 `resize`。
    pub fn requested_extent(&self) -> (u32, u32) {
        self.extent
    }

    /// 是什么：本帧之后 GL 里残留的错误码（`glGetError`）。
    /// 参数：无。
    /// 返回：`0` 表示无错；其余为 GL 错误枚举（例如 `0x502` = `GL_INVALID_OPERATION`）。
    /// 用在哪：`gpu_probe --stage gles` 定位「清了屏但没出三角形」这类问题。
    pub fn gl_error(&self) -> u32 {
        // release 构建不做逐调用查询：直接回 0，不再调 `glGetError`。
        if !diagnostics_enabled() {
            return 0;
        }
        // SAFETY: 上下文在本实例里。
        unsafe { (self.gl.get_error)() }
    }

    /// 是什么：驱动自报的实现信息（`GL_VENDOR` / `GL_RENDERER` / `GL_VERSION`）。
    /// 参数：无。
    /// 返回：三段字符串，缺项给空串。
    /// 用在哪：探针打印「借的哪份 ANGLE、跑在什么后端上」。
    pub fn implementation(&self) -> (String, String, String) {
        // SAFETY: 上下文在本实例里；`glGetString` 返回静态 NUL 结尾串。
        unsafe {
            let read = |name| {
                let p = (self.gl.get_string)(name);
                if p.is_null() {
                    String::new()
                } else {
                    std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            };
            (
                read(ffi::GL_VENDOR),
                read(ffi::GL_RENDERER),
                read(ffi::GL_VERSION),
            )
        }
    }

    /// 是什么：改交换区尺寸。
    /// 参数：`width` / `height` 新的客户区物理像素。
    /// 返回：`eglMakeCurrent` 失败给 `Err`（旧实现吞掉失败仍返回 `Ok`，上层会以为 resize 成功）。
    /// 用在哪：窗口尺寸变化（`render::GpuViewport` 的 `capture`/`render`）。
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
        let ok = unsafe {
            (self.egl.make_current)(self.display, self.surface, self.surface, self.context)
        };
        if ok == 0 {
            let code = unsafe { (self.egl.get_error)() };
            return Err(io::Error::other(format!(
                "eglMakeCurrent 失败（resize {w}x{h}）：0x{code:X}"
            )));
        }
        self.current = true;
        if let Some(host) = &self.host {
            host.resize(w, h);
        }
        self.extent = (w, h);
        self.apply_viewport();
        Ok(())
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
    fn detect_version(&self) -> (u32, u32) {
        // SAFETY: 上下文在本实例里。
        let text = unsafe {
            let p = (self.gl.get_string)(ffi::GL_VERSION);
            if p.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        };
        parse_es_version(&text).unwrap_or((2, 0))
    }

    /// 是什么：枚举当前上下文的扩展名。
    /// 参数：无。
    /// 返回：扩展名列表；ES 3.0 走 `glGetStringi`（ES 3.0 起 `glGetString(GL_EXTENSIONS)` 会报错）。
    /// 用在哪：[`Self::compute_path`] 判 `EXT_color_buffer_float`。
    fn enumerate_extensions(&self) -> Vec<String> {
        // SAFETY: 上下文在本实例里；`glGetStringi` 返回静态 NUL 结尾串。
        unsafe {
            if let Some(gl3) = self.gl3 {
                let mut count = 0i32;
                (gl3.get_integerv)(ffi::GL_NUM_EXTENSIONS, &mut count);
                let mut names = Vec::with_capacity(count.max(0) as usize);
                for index in 0..count.max(0) as u32 {
                    let p = (gl3.get_stringi)(ffi::GL_EXTENSIONS, index);
                    if !p.is_null() {
                        names.push(std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned());
                    }
                }
                return names;
            }
            let p = (self.gl.get_string)(ffi::GL_EXTENSIONS);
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
    pub fn es_version(&self) -> (u32, u32) {
        self.es
    }

    /// 是什么：按本档实测结果给出能力表。
    /// 参数：无。
    /// 返回：[`crate::caps::Caps`]——ES ≥ 3.1 记原生 compute，ES 3.0 + 浮点可渲染记模拟 compute。
    /// 用在哪：上层拿它做门禁（不要自己拼 `supports_compute`）。
    pub fn caps(&self) -> crate::caps::Caps {
        crate::caps::Caps::gles_runtime(
            self.es,
            self.has_extension("EXT_color_buffer_float"),
        )
    }

    /// 台账 #7：按本机 GLES 实测能力选档（L0~L4）。
    ///
    /// 这是 `Caps::select_tier` 在真实 GLES 上下文上的生产入口；窗口档/探针
    /// 可据此报告当前能力阶梯。Vulkan 侧的物理设备 limits 探测尚未接入
    /// （见 `device.rs` 与 `caps.rs` 的落地注释），故 Vulkan 档暂无对应方法。
    pub fn tier(&self) -> crate::caps::Tier {
        self.caps().select_tier()
    }

    /// 台账 #8：最近一次场景绘制的逐实例 uniform/draw 调用计数。
    /// 场景程序尚未建立（首帧/驱动失败）时返回全 0。
    pub fn scene_submit_counters(&self) -> scene::SceneSubmitCounters {
        self.scene
            .as_ref()
            .map(|s| s.submit_counters())
            .unwrap_or_default()
    }

    /// 是什么：ES 3.0 上下文没建成的原因（拿到了 3.0 就是 `None`）。
    /// 参数：无。
    /// 返回：失败文案，例如「eglChooseConfig 没有可用配置（renderable=0x40）」。
    /// 用在哪：探针打印「为什么退到了 ES 2.0」——不猜，直接给 EGL 的原话。
    pub fn es3_error(&self) -> Option<&str> {
        self.es3_error.as_deref()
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
    pub fn has_extension(&self, name: &str) -> bool {
        let short = name.strip_prefix("GL_").unwrap_or(name);
        self.extensions
            .iter()
            .any(|e| e.strip_prefix("GL_").unwrap_or(e) == short)
    }

    /// 是什么：这一档能跑哪种计算。
    /// 参数：无。
    /// 返回：[`ComputePath::EmulatedEs30`]（版本 ≥ 3.0 且浮点纹理可渲染）或 [`ComputePath::Unavailable`]。
    /// 用在哪：三个案例的后端选择行、探针的阶段打印。
    pub fn compute_path(&self) -> ComputePath {
        let es30 = self.es.0 >= 3;
        if es30 && self.gl3.is_some() && self.has_extension("EXT_color_buffer_float") {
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
        if self.compute_path() == ComputePath::Unavailable {
            return Err(io::Error::other(format!(
                "本档计算不可用：ES {}.{} · 扩展 {} 条 · compute 表 {}",
                self.es.0,
                self.es.1,
                self.extensions.len(),
                if self.gl3.is_some() { "已装" } else { "未装" }
            )));
        }
        let gl3 = self
            .gl3
            .ok_or_else(|| io::Error::other("缺 ES 3.0 入口表"))?;
        if let Some(existing) = self.compute.as_ref()
            && existing.extent() != (width.max(1), height.max(1))
        {
            self.compute = None;
        }
        if self.compute.is_none() {
            // SAFETY: 上下文在本实例里（`for_window` 已 `make_current` 过），这里只是确保它仍是当前。
            let current = unsafe {
                (self.egl.make_current)(self.display, self.surface, self.surface, self.context)
            };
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
        self.compute
            .as_mut()
            .ok_or_else(|| io::Error::other("计算目标未建立"))
    }

    /// 是什么：取（或首次建）ES 3.0 的**图像内核**——参数表纹理进、RGBA32F 出。
    /// 参数：`width` / `height` 输出像素；`kernel` 内核（名字参与缓存键，换内核就重建）。
    /// 返回：可派发的 [`image::Es3ImageKernel`]；本档 `Unavailable` 或缺浮点渲染给 `io::Error`。
    /// 用在哪：`GpuViewport::compute_image` 的 GLES 半边（光追档）。
    pub fn image_kernel(
        &mut self,
        width: u32,
        height: u32,
        kernel: &image::ImageKernelEs3<'_>,
    ) -> io::Result<&mut image::Es3ImageKernel> {
        if self.compute_path() == ComputePath::Unavailable {
            return Err(io::Error::other(format!(
                "本档图像内核不可用：ES {}.{} · 扩展 {} 条 · compute 表 {}",
                self.es.0,
                self.es.1,
                self.extensions.len(),
                if self.gl3.is_some() { "已装" } else { "未装" }
            )));
        }
        let gl3 = self
            .gl3
            .ok_or_else(|| io::Error::other("缺 ES 3.0 入口表"))?;
        let want = (width.max(1), height.max(1));
        let stale = self
            .image
            .as_ref()
            .is_some_and(|(name, extent, _)| name != kernel.name || *extent != want);
        if stale {
            // 旧内核的纹理挂在**当前**上下文上：先确保上下文是本的，再让它 drop（删 GL 对象）。
            self.ensure_current()?;
            self.image = None;
        }
        // 每帧用到都确保一次：同一线程里别的 presenter 拆掉/换绑会把线程绑成无上下文，
        // 内核已建好也不代表现在能直接派发。
        self.ensure_current()?;
        if self.image.is_none() {
            let built = image::Es3ImageKernel::new(
                &self.gl,
                &gl3,
                &self.extensions,
                want.0,
                want.1,
                kernel,
            )?;
            self.image = Some((kernel.name.to_string(), want, built));
        }
        self.image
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
    pub fn ensure_current(&mut self) -> io::Result<()> {
        if self.current {
            return Ok(());
        }
        // SAFETY: display / surface / context 都是本实例持有的有效句柄。
        let ok = unsafe {
            (self.egl.make_current)(self.display, self.surface, self.surface, self.context)
        };
        if ok == 0 {
            return Err(io::Error::other("eglMakeCurrent 失败"));
        }
        self.current = true;
        Ok(())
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
        // SAFETY: 句柄来自本实例；置空后再调用会被下面的空值判断挡住。
        unsafe {
            if !self.display.is_null() {
                if self.current {
                    (self.egl.make_current)(
                        self.display,
                        EGL_NO_HANDLE as ffi::EglSurface,
                        EGL_NO_HANDLE as ffi::EglSurface,
                        EGL_NO_HANDLE as ffi::EglContext,
                    );
                    self.current = false;
                }
                if !self.context.is_null() {
                    (self.egl.destroy_context)(self.display, self.context);
                    self.context = core::ptr::null_mut();
                }
                if !self.surface.is_null() {
                    (self.egl.destroy_surface)(self.display, self.surface);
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

/// 编一支着色器，失败把 info log 带出来。
///
/// # Safety
///
/// 调用时必须有当前 GLES 上下文。
pub(super) unsafe fn compile(gl: &ffi::Gl, kind: ffi::GlEnum, source: &str) -> io::Result<ffi::GlUint> {
    let shader = unsafe { (gl.create_shader)(kind) };
    let c_src = std::ffi::CString::new(source)
        .map_err(|_| io::Error::other("着色器源码含 NUL"))?;
    let ptr = c_src.as_ptr();
    let len = source.len() as i32;
    // SAFETY: 一个源串，指针与长度一致，调用期间存活。
    unsafe {
        (gl.shader_source)(shader, 1, &ptr as *const *const c_char, &len);
        (gl.compile_shader)(shader);
        let mut ok = 0i32;
        (gl.get_shaderiv)(shader, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut log = [0 as c_char; 512];
            let mut wrote = 0i32;
            (gl.get_shader_info_log)(shader, log.len() as i32, &mut wrote, log.as_mut_ptr());
            let text = std::ffi::CStr::from_ptr(log.as_ptr())
                .to_string_lossy()
                .into_owned();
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
pub(super) fn query_max_texture_size(
    gl: &ffi::Gl,
    gl3: &ffi::Gl3,
    where_: &str,
) -> io::Result<u32> {
    // SAFETY: 上下文 current；`value` 是合法可写的单个 i32。
    unsafe {
        // 先清掉上一轮积压错误，避免把旧错误算到本次查询头上。
        while (gl.get_error)() != 0 {}
        let mut value = 0i32;
        (gl3.get_integerv)(ffi::GL_MAX_TEXTURE_SIZE, &mut value);
        let code = (gl.get_error)();
        if code != 0 {
            return Err(io::Error::other(format!(
                "{where_}：glGetIntegerv(GL_MAX_TEXTURE_SIZE) 失败，GL 错误 0x{code:X}（常见原因：当前线程没有 current 的 GLES 上下文）"
            )));
        }
        if value <= 0 {
            return Err(io::Error::other(format!(
                "{where_}：GL_MAX_TEXTURE_SIZE={value}（读到 0 或负值）；上下文可能未 current 或驱动未报告上限，拒绝按 0 折行/建纹理"
            )));
        }
        Ok(value as u32)
    }
}

/// 逐调用取一次 GL 错误并打上调用标签（仅 debug 构建查询，开关同 [`diagnostics_enabled`]）。
///
/// 为什么不等到帧末统一查：GL 错误是粘性的，帧末只能拿到第一个错误，无法区分
/// 是纹理上传、FBO 附着还是 uniform 设置越界（台账 0x502 定位要求）。
///
/// # Safety
///
/// 调用方保证当前线程有 current 的 GLES 上下文。
pub(super) fn labeled_error(gl: &ffi::Gl, label: &str) -> io::Result<()> {
    if !diagnostics_enabled() {
        return Ok(());
    }
    // SAFETY: 上下文 current。
    let code = unsafe { (gl.get_error)() };
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "GLES {label} 后 GL 错误 0x{code:X}"
        )))
    }
}

/// 是什么：从 `OpenGL ES 3.0 (ANGLE ...)` 这类串里取 `(主, 次)`。
/// 参数：`text` `glGetString(GL_VERSION)` 的原文。
/// 返回：解析成功给 `(主, 次)`；没有 `OpenGL ES ` 前缀或数字不合法给 `None`。
/// 用在哪：[`GlesPresenter::detect_version`]。
fn parse_es_version(text: &str) -> Option<(u32, u32)> {
    let rest = text.split_once("OpenGL ES ").map(|(_, rest)| rest)?;
    let number = rest.split_whitespace().next()?;
    // ANGLE 报的是三段（`3.0.0`），核心规范报两段（`3.0`）——两种都要认，只取前两段。
    let mut parts = number.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts
        .next()
        .and_then(|minor| minor.parse::<u32>().ok())
        .unwrap_or(0);
    Some((major, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 版本串两种写法都要认：ANGLE 报三段（`3.0.0`），核心规范报两段（`3.0`）。
    #[test]
    fn version_string_parses_two_and_three_components() {
        assert_eq!(
            parse_es_version("OpenGL ES 3.0.0 (ANGLE 2.1.22318)"),
            Some((3, 0))
        );
        assert_eq!(parse_es_version("OpenGL ES 3.1"), Some((3, 1)));
        assert_eq!(parse_es_version("OpenGL ES 2.0 (ANGLE)"), Some((2, 0)));
        assert_eq!(parse_es_version("Vulkan 1.3.302"), None);
        // 只有主版本号时按 0 次版处理，不当作解析失败。
        assert_eq!(parse_es_version("OpenGL ES 3"), Some((3, 0)));
    }

    /// 定位逻辑不许 panic：找不到就是 `None`，找到了必须两份库齐。
    #[test]
    fn locate_returns_a_complete_pair() {
        if let Some((dir, _)) = locate() {
            assert!(dir.join("libEGL.dll").is_file());
            assert!(dir.join("libGLESv2.dll").is_file());
        }
    }

    /// 版本号排序把 125 > 99（按数字段比，不按字符串）。
    #[test]
    fn version_order_is_numeric() {
        let mut versions: Vec<(Vec<u32>, PathBuf)> = vec![
            (vec![99, 0, 0, 0], PathBuf::from("a")),
            (vec![125, 0, 0, 0], PathBuf::from("b")),
        ];
        versions.sort_by(|a, b| b.0.cmp(&a.0));
        assert_eq!(versions[0].1, PathBuf::from("b"));
    }

    /// #9：诊断开关默认值钉在 `cfg!(debug_assertions)`——release 为假，逐调用查询/同步默认关。
    #[test]
    fn diagnostics_default_tracks_debug_assertions() {
        assert_eq!(diagnostics_enabled(), cfg!(debug_assertions));
    }
}
