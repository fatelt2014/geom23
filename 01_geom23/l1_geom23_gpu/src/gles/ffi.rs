// 代码风格鸿蒙化
// 部分符合USD标准：差在 组合(LIVRPS)/schema 表/usda 语法覆盖，见 00_doc/00_必读/09_USD符合性整改清单.md
//! 是什么：EGL 1.4 与 GLES 2.0 的最小函数表。
//! 参数和返回：只声明本仓库真正调用的入口。
//! 一般用法：由 GlesPresenter 从运行库取指针后填入。
//! 用在案例：3D 案例 的回退路径

use core::ffi::{c_char, c_void};

/// EGL 显示连接（`EGLDisplay`）。
pub type EglDisplay = *mut c_void;
/// EGL 绘制表面（`EGLSurface`）。
pub type EglSurface = *mut c_void;
/// EGL 上下文（`EGLContext`）。
pub type EglContext = *mut c_void;
/// EGL 帧缓冲配置（`EGLConfig`）。
pub type EglConfig = *mut c_void;

/// `EGL_TRUE` / `EGL_FALSE` 的载体类型（`EGLBoolean`）。
pub type EglBoolean = u32;
/// EGL 整型（`EGLint`）。
pub type EglInt = i32;

/// GL 枚举（`GLenum`）。
pub type GlEnum = u32;
/// GL 对象名（`GLuint`）。
pub type GlUint = u32;
/// GL 整型（`GLint`）。
pub type GlInt = i32;
/// GL 尺寸（`GLsizei`）。
pub type GlSizei = i32;
/// GL 位掩码（`GLbitfield`）。
pub type GlBitfield = u32;
/// GL 浮点（`GLfloat`）。
pub type GlFloat = f32;

/// 默认显示连接（`EGL_DEFAULT_DISPLAY`）。
pub const EGL_DEFAULT_DISPLAY: EglDisplay = core::ptr::null_mut();
/// 无上下文 / 无表面（`EGL_NO_CONTEXT`、`EGL_NO_SURFACE`）。
pub const EGL_NO_HANDLE: *mut c_void = core::ptr::null_mut();
/// `EGL_OPENGL_ES_API`。
pub const EGL_OPENGL_ES_API: EglInt = 0x30A0;
/// `EGL_SURFACE_TYPE`。
pub const EGL_SURFACE_TYPE: EglInt = 0x3033;
/// `EGL_WINDOW_BIT`。
pub const EGL_WINDOW_BIT: EglInt = 0x0004;
/// `EGL_RENDERABLE_TYPE`。
pub const EGL_RENDERABLE_TYPE: EglInt = 0x3040;
/// `EGL_OPENGL_ES2_BIT`。
pub const EGL_OPENGL_ES2_BIT: EglInt = 0x0004;
/// `EGL_RED_SIZE`。
pub const EGL_RED_SIZE: EglInt = 0x3024;
/// `EGL_GREEN_SIZE`。
pub const EGL_GREEN_SIZE: EglInt = 0x3023;
/// `EGL_BLUE_SIZE`。
pub const EGL_BLUE_SIZE: EglInt = 0x3022;
/// `EGL_ALPHA_SIZE`。
pub const EGL_ALPHA_SIZE: EglInt = 0x3021;
/// 属性列表结尾（`EGL_NONE`）。
pub const EGL_NONE: EglInt = 0x3038;
/// `EGL_CONTEXT_CLIENT_VERSION`。
pub const EGL_CONTEXT_CLIENT_VERSION: EglInt = 0x3098;
/// `EGL_DEPTH_SIZE`：不要它，配置给的表面就没有深度位，`GL_DEPTH_TEST` 等于白开。
pub const EGL_DEPTH_SIZE: EglInt = 0x3025;
/// `EGL_OPENGL_ES3_BIT`（ES 3.0 的可渲染类型位）。
pub const EGL_OPENGL_ES3_BIT: EglInt = 0x0040;

/// `GL_COLOR_BUFFER_BIT`。
pub const GL_COLOR_BUFFER_BIT: GlBitfield = 0x0000_4000;
/// `GL_TRIANGLES`。
pub const GL_TRIANGLES: GlEnum = 0x0004;
/// `GL_TRIANGLE_STRIP`：天空那一层全屏四边形用它（4 个顶点一条带，比两个三角形省一半顶点）。
pub const GL_TRIANGLE_STRIP: GlEnum = 0x0005;
/// `GL_FLOAT`。
pub const GL_FLOAT: GlEnum = 0x1406;
/// `GL_ARRAY_BUFFER`（ES2 允许客户端顶点数组，本仓库不建 VBO，仅留常量备查）。
pub const GL_ARRAY_BUFFER: GlEnum = 0x8892;
/// `GL_VERTEX_SHADER`。
pub const GL_VERTEX_SHADER: GlEnum = 0x8B31;
/// `GL_FRAGMENT_SHADER`。
pub const GL_FRAGMENT_SHADER: GlEnum = 0x8B30;
/// `GL_COMPILE_STATUS`。
pub const GL_COMPILE_STATUS: GlEnum = 0x8B81;
/// `GL_LINK_STATUS`。
pub const GL_LINK_STATUS: GlEnum = 0x8B82;

/// 顶点着色器：三顶点直接进裁剪空间（GLSL ES 1.00）。
pub const VERTEX_GLSL: &str = "attribute vec2 a_pos;\nvoid main() {\n    gl_Position = vec4(a_pos, 0.0, 1.0);\n}\n";
/// 片元着色器：固定橙色，与 Vulkan 通路同色。
pub const FRAGMENT_GLSL: &str =
  "precision mediump float;\nvoid main() {\n    gl_FragColor = vec4(1.0, 0.45, 0.1, 1.0);\n}\n";

/// 三角形三顶点（NDC，`x` 右 `y` 上；顶点在屏幕外也能画出屏幕内的部分）。
pub const TRIANGLE_NDC: [[f32; 2]; 3] = [[-0.7, -0.6], [0.7, -0.6], [0.0, 0.8]];

// ---------------------------------------------------------------------------
// 场景通路常量（全是 ES 2.0 核心枚举，ES 2.0/3.0 上下文都能用）
// ---------------------------------------------------------------------------

/// `GL_ELEMENT_ARRAY_BUFFER`（IBO 绑定目标）。
pub const GL_ELEMENT_ARRAY_BUFFER: GlEnum = 0x8893;
/// `GL_STATIC_DRAW`：VBO/IBO 一次性上传、驱动常驻的用法。
pub const GL_STATIC_DRAW: GlEnum = 0x88E4;
/// `GL_DYNAMIC_DRAW`：UBO 每帧/每实例 `glBufferSubData` 覆盖、驱动提示可反复改写的用法。
pub const GL_DYNAMIC_DRAW: GlEnum = 0x88E8;
/// `GL_UNIFORM_BUFFER`：uniform block 的缓冲绑定目标（ES 3.0 核心）。
pub const GL_UNIFORM_BUFFER: GlEnum = 0x8A11;
/// `GL_RENDERBUFFER`：FBO 深度附件的存储目标。
pub const GL_RENDERBUFFER: GlEnum = 0x8D41;
/// `GL_DEPTH_ATTACHMENT`：FBO 的深度附件点。
pub const GL_DEPTH_ATTACHMENT: GlEnum = 0x8D00;
/// `GL_DEPTH_COMPONENT24`：ES 3.0 核心的 24 位深度格式（与 EGL 配置的 24 位深度同口径）。
pub const GL_DEPTH_COMPONENT24: GlEnum = 0x81A6;
/// `GL_RGBA8`：FBO 颜色附件的内部格式（8 位 RGBA，读回与默认帧缓冲同格式）。
pub const GL_RGBA8: GlEnum = 0x8058;
/// `GL_UNSIGNED_INT`（下标类型；`u32` 是 ES 3.0 核心，ES 2.0 需 `OES_element_index_uint`）。
pub const GL_UNSIGNED_INT: GlEnum = 0x1405;
/// `GL_UNSIGNED_SHORT`。
pub const GL_UNSIGNED_SHORT: GlEnum = 0x1403;
/// `GL_UNSIGNED_BYTE`（`glReadPixels` 的像素类型）。
pub const GL_UNSIGNED_BYTE: GlEnum = 0x1401;
/// `GL_DEPTH_TEST`。
pub const GL_DEPTH_TEST: GlEnum = 0x0B71;

/// `GL_SCISSOR_TEST`（裁剪盒：光追 GLES 片元内核按行带分批绘制，压单次提交时长）。
pub const GL_SCISSOR_TEST: GlEnum = 0x0C11;
/// `GL_CULL_FACE`。
pub const GL_CULL_FACE: GlEnum = 0x0B44;
/// `GL_BACK` / `GL_FRONT`（`glCullFace` 的参数）。
pub const GL_FRONT: GlEnum = 0x0404;
pub const GL_BACK: GlEnum = 0x0405;
/// `GL_CW` / `GL_CCW`（`glFrontFace` 的参数）。
pub const GL_CW: GlEnum = 0x0900;
pub const GL_CCW: GlEnum = 0x0901;
/// `GL_DEPTH_BUFFER_BIT`。
pub const GL_DEPTH_BUFFER_BIT: GlBitfield = 0x0000_0100;
/// `GL_GEQUAL`（反向 Z：近 = 1、远 = 0，所以「更近」= 更大）。
pub const GL_GEQUAL: GlEnum = 0x0206;
/// `GL_BLEND` 与标准 alpha 混合因子（`glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA)`）。
pub const GL_BLEND: GlEnum = 0x0BE2;
pub const GL_SRC_ALPHA: GlEnum = 0x0302;
pub const GL_ONE_MINUS_SRC_ALPHA: GlEnum = 0x0303;

/// 场景顶点着色器（GLSL ES 3.00，两块 std140 uniform block）。
///
/// 公式与 CPU 档逐项同式（`00_doc/00_必读/03_数据模型.md` §二十五）：Cook-Torrance，
/// `f_d = (1-F_avg)(1-m)·diffuse_color/π`、`f_s = F·D·G/(4(n·l)(n·v))`，
/// 唯一 Rust 实现在 `geom23_3d::brdf`，这里逐行复刻。
/// 逐实例推送块在 binding 0（`InstanceBlock`），灯表在 binding 1（`LightBlock`）；
/// `i_extra.yzw` 是眼睛位置（世界空间），`i_model[3]`/`i_nmat[3]` 把顶点与法线换到世界空间；
/// `i_mvp` 已含模型/视图/投影（本档不做 Y 翻转），着色器里不再翻任何轴。
pub const SCENE_VERT_GLSL: &str = include_str!("../shader/scene_pbr_gles.vert");

/// 场景片元着色器：把顶点算好的**线性**颜色做 sRGB 编码后上屏。
///
/// deepseek发现问题-20161215：问题 2，旧版把线性值原样写进 8bit 附件（sRGB 当线性上屏，
/// 画面整体偏暗）；解决方案：编码只在这一处做，与 CPU `Rgba::to_srgb8`、Vulkan
/// `scene.frag` 的同一段分段函数逐项同式（插值仍留在线性空间）。
pub const SCENE_FRAG_GLSL: &str = include_str!("../shader/scene_pbr_gles.frag");

// ---------------------------------------------------------------------------
// 自发光光晕（bloom）：全屏三角形 + 三步片元（种子 / 可分离模糊 / 合成）
// ---------------------------------------------------------------------------

/// 光晕链共用的顶点着色器（GLSL ES 3.00）：一个覆盖全屏的三角形，顶点由 `gl_VertexID` 造。
///
/// 为什么不给 VBO：三个片元步骤都只画一次全屏，顶点数据恒为同一组三个点——
/// 为它建 VBO/VAO 是每帧一次多余的绑定，而 ES 3.00 有 `gl_VertexID`，造点不用缓冲。
/// 为什么是三角形不是四边形：四边形要对角切两刀，公共边上的像素会被两次着色（
/// 对称采样下结果一样但白算一遍）；整屏三角形没有内部边。
pub const BLOOM_VERT_GLSL: &str = "#version 300 es\n\
out highp vec2 v_uv;\n\
void main() {\n\
    // 三个顶点 (0,0) (2,0) (0,2) 覆盖 [-1,1]² 之外;裁到屏内正好铺满,\n\
    // uv 同时就是 [0,1]² 的图坐标(与像素中心对齐由采样器负责)。\n\
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));\n\
    v_uv = p;\n\
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);\n\
}\n";

/// 光晕第一步：**取种子 + 下采样到半分辨率**（一次 4 tap）。
///
/// 种子只有自发光件（USD `emissiveColor`，`.a > 0.5`）——不再吃亮度阈值，避免亮面材质整场泛光。
///
/// 为什么在降采样这一步就取种子：种子只在下采样后的图上用，先降采样再取要多存一张全尺寸种子。
pub const BLOOM_DOWN_GLSL: &str = "#version 300 es\n\
precision highp float;\n\
in highp vec2 v_uv;\n\
uniform sampler2D u_src;\n\
uniform float u_tx;\n\
uniform float u_ty;\n\
out vec4 frag_color;\n\
void main() {\n\
    vec4 c = texture(u_src, v_uv);\n\
    vec3 s = c.rgb * 0.4;\n\
    s += texture(u_src, v_uv + vec2( u_tx,  u_ty)).rgb * 0.15;\n\
    s += texture(u_src, v_uv + vec2(-u_tx,  u_ty)).rgb * 0.15;\n\
    s += texture(u_src, v_uv + vec2( u_tx, -u_ty)).rgb * 0.15;\n\
    s += texture(u_src, v_uv + vec2(-u_tx, -u_ty)).rgb * 0.15;\n\
    float glow = step(0.5, c.a);\n\
    frag_color = vec4(s * glow, 1.0);\n\
}\n";

/// 光晕第二步：**可分离高斯模糊**（同一支程序跑两趟，方向由 `u_dx/u_dy` 定）。
///
/// 9 tap / σ=2.5 的定长核：份量写成编译期常数，省掉一遍动态权重表。
/// 半径（`u_radius`，单位是**半分辨率像素**）只缩放步长——放到 4 倍以上时 tap 之间会露缝，
/// 所以调用方按「全分辨率半径 / 2」给，不再往上加。
pub const BLOOM_BLUR_GLSL: &str = "#version 300 es\n\
precision highp float;\n\
in highp vec2 v_uv;\n\
uniform sampler2D u_src;\n\
uniform float u_dx;\n\
uniform float u_dy;\n\
uniform float u_radius;\n\
out vec4 frag_color;\n\
void main() {\n\
    vec3 sum = vec3(0.0);\n\
    float wsum = 0.0;\n\
    float step_px = u_radius * 0.25;\n\
    for (int i = -4; i <= 4; i++) {\n\
        float fi = float(i);\n\
        float w = exp(-0.5 * fi * fi / 6.25);\n\
        vec2 off = vec2(u_dx, u_dy) * (fi * step_px);\n\
        sum += texture(u_src, v_uv + off).rgb * w;\n\
        wsum += w;\n\
    }\n\
    frag_color = vec4(sum / max(wsum, 1.0e-5), 1.0);\n\
}\n";

/// 光晕第三步：**把光晕加性叠回原图**（`base + halo × strength`，截到 1）。
///
/// 为什么不用混合状态叠：目标就是原图本身，用 `GL_ONE/GL_ONE` 混合要读改写同一张纹理
/// （同一附件既采样又混合在 GL 里是未定义行为）。这里显式采两张图写第三张，语义干净。
pub const BLOOM_COMP_GLSL: &str = "#version 300 es\n\
precision highp float;\n\
in highp vec2 v_uv;\n\
uniform sampler2D u_base;\n\
uniform sampler2D u_halo;\n\
uniform float u_strength;\n\
out vec4 frag_color;\n\
void main() {\n\
    vec3 b = texture(u_base, v_uv).rgb;\n\
    vec3 h = texture(u_halo, v_uv).rgb;\n\
    frag_color = vec4(min(b + h * u_strength, vec3(1.0)), 1.0);\n\
}\n";

/// 天空渐变：全屏四边形 + 逐像素反解视线
// ---------------------------------------------------------------------------

/// 天空顶点着色器（GLSL ES 1.00）：不取样任何几何，四个角直接是 NDC。
///
/// 为什么不用「整屏三角形 + `gl_VertexID`」：ES 1.00 没有 `gl_VertexID`，
/// 要顶点位置只能给属性；客户端数组是本档已有的唯一通路（VBO 一条没接）。
pub const SKY_VERT_GLSL: &str = "#version 100\n\
attribute vec2 a_pos;\n\
varying mediump vec2 v_ndc;\n\
void main() {\n\
    v_ndc = a_pos;\n\
    gl_Position = vec4(a_pos, 0.0, 1.0);\n\
}\n";

/// 天空片元着色器（GLSL ES 1.00）：与 Vulkan `sky.frag` / CPU `SkyGradient::color` 同式。
///
/// 反向 Z：`u_inv_vp` 吃的是本档几何用的同一个 VP（近 = 1、远 = 0），
/// 所以「远点」取 `z = 0`、「近点」取 `z = 1`。
pub const SKY_FRAG_GLSL: &str = "#version 100\nprecision mediump float;\n\
varying mediump vec2 v_ndc;\n\
uniform mat4 u_inv_vp;\n\
uniform vec4 u_zen;\n\
uniform vec4 u_hor;\n\
float enc(float c) {\n\
    return c > 0.0031308 ? 1.055 * pow(max(c, 0.0), 1.0 / 2.4) - 0.055 : 12.92 * c;\n\
}\n\
void main() {\n\
    vec4 far4 = u_inv_vp * vec4(v_ndc, 0.0, 1.0);\n\
    vec4 near4 = u_inv_vp * vec4(v_ndc, 1.0, 1.0);\n\
    vec3 dir = normalize(far4.xyz / far4.w - near4.xyz / near4.w);\n\
    float t = pow(max(dir.z, 0.0), 0.45);\n\
    vec3 base = u_hor.rgb + (u_zen.rgb - u_hor.rgb) * t;\n\
    vec3 w = vec3(1.0 + 0.35 * u_zen.a, 1.0 + 0.08 * u_zen.a, 1.0 - 0.20 * u_zen.a);\n\
    vec3 c = base * w;\n\
    vec3 e = vec3(enc(c.r), enc(c.g), enc(c.b));\n    vec3 rgb = u_hor.a > 0.5 ? c : (u_hor.a < -0.5 ? e.bgr : e);
    gl_FragColor = vec4(rgb, 1.0);\n\
}\n";

// ---------------------------------------------------------------------------
// ES 3.0 子集（纹理 / FBO / 读回 / uniform）
//
// 这些入口在 ES 2.0 的库里**不存在**，所以不进 [`Gl`]，单独一张 [`Gl3`]：
// 版本协商到 3.0 才建，建不出来就是「本机没有 ES3 子集」，而不是「函数指针为空」。
// ---------------------------------------------------------------------------

/// `GL_TEXTURE_2D`。
pub const GL_TEXTURE_2D: GlEnum = 0x0DE1;
/// `GL_TEXTURE0`。
pub const GL_TEXTURE0: GlEnum = 0x84C0;
/// `GL_TEXTURE_MIN_FILTER` / `GL_TEXTURE_MAG_FILTER`。
pub const GL_TEXTURE_MIN_FILTER: GlEnum = 0x2801;
/// `GL_TEXTURE_MAG_FILTER`。
pub const GL_TEXTURE_MAG_FILTER: GlEnum = 0x2800;
/// `GL_TEXTURE_WRAP_S` / `GL_TEXTURE_WRAP_T`。
pub const GL_TEXTURE_WRAP_S: GlEnum = 0x2802;
/// `GL_TEXTURE_WRAP_T`。
pub const GL_TEXTURE_WRAP_T: GlEnum = 0x2803;
/// `GL_NEAREST`。
pub const GL_NEAREST: GlInt = 0x2600;
/// `GL_LINEAR`（基色贴图的采样：`RGBA8` 在 ES 3.0 里可线性过滤）。
pub const GL_LINEAR: GlInt = 0x2601;
/// `GL_CLAMP_TO_EDGE`。
pub const GL_CLAMP_TO_EDGE: GlInt = 0x812F;
/// `GL_MIRROR_REPEAT`（USD `mirror` 包裹模式）。
pub const GL_MIRRORED_REPEAT: GlInt = 0x8370;
/// `GL_REPEAT`（USD 缺省 `repeat` 包裹模式）。
pub const GL_REPEAT: GlInt = 0x2901;
/// `GL_R32F`（单通道 32 位浮点纹理，ES 3.0 核心格式；可渲染需 `EXT_color_buffer_float`）。
pub const GL_R32F: GlInt = 0x822E;
/// `GL_RGBA32F`（四通道 32 位浮点纹理，图像内核的输出格式；可渲染需 EXT_color_buffer_float）。
pub const GL_RGBA32F: GlInt = 0x8814;
/// `GL_RGBA`（像素格式：四通道，与 GL_RGBA32F 配对）。
pub const GL_RGBA: GlEnum = 0x1908;
/// `GL_RED`。
pub const GL_RED: GlEnum = 0x1903;
/// `GL_FRAMEBUFFER`。
pub const GL_FRAMEBUFFER: GlEnum = 0x8D40;
/// `GL_READ_FRAMEBUFFER`（blit 源）。
pub const GL_READ_FRAMEBUFFER: GlEnum = 0x8CA8;
/// `GL_DRAW_FRAMEBUFFER`（blit 目标）。
pub const GL_DRAW_FRAMEBUFFER: GlEnum = 0x8CA9;
/// `GL_COLOR_ATTACHMENT0`。
pub const GL_COLOR_ATTACHMENT0: GlEnum = 0x8CE0;
/// `GL_FRAMEBUFFER_COMPLETE`。
pub const GL_FRAMEBUFFER_COMPLETE: GlEnum = 0x8CD5;
/// `GL_PACK_ALIGNMENT`。
pub const GL_PACK_ALIGNMENT: GlEnum = 0x0D05;
/// `GL_UNPACK_ALIGNMENT`（`texImage2D` / `texSubImage2D` 读客户端内存时的行对齐）。
pub const GL_UNPACK_ALIGNMENT: GlEnum = 0x0CF5;
/// `GL_MAX_TEXTURE_SIZE`。
pub const GL_MAX_TEXTURE_SIZE: GlEnum = 0x0D33;
/// `GL_NUM_EXTENSIONS`。
pub const GL_NUM_EXTENSIONS: GlEnum = 0x821D;
/// `GL_EXTENSIONS`（ES 2.0 的取法；ES 3.0 起必须走 `glGetStringi`）。
pub const GL_EXTENSIONS: GlEnum = 0x1F03;

/// 顶点着色器（ES 3.00）：靠 `gl_VertexID` 出一个覆盖全屏的三角形，不需要顶点属性与 VBO。
pub const FULLSCREEN_VS: &str = "#version 300 es\nvoid main() {\n    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));\n    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);\n}\n";

/// 渐变内核的片元着色器（ES 3.00）：`dst = src * u_scale + u_bias`，与 Vulkan 内核同一语义。
pub const GRADIENT_FS: &str = "#version 300 es\nprecision highp float;\nprecision highp sampler2D;\n\nuniform highp sampler2D u_src;\nuniform float u_scale;\nuniform float u_bias;\n\nout vec4 frag_color;\n\nvoid main() {\n    float v = texelFetch(u_src, ivec2(gl_FragCoord.xy), 0).r;\n    frag_color = vec4(v * u_scale + u_bias, 0.0, 0.0, 1.0);\n}\n";

type PfnGetDisplay = unsafe extern "system" fn(nativeDisplay: *mut c_void) -> EglDisplay;
type PfnInitialize = unsafe extern "system" fn(dpy: EglDisplay, major: *mut EglInt, minor: *mut EglInt) -> EglBoolean;
type PfnBindApi = unsafe extern "system" fn(api: u32) -> EglBoolean;
type PfnChooseConfig = unsafe extern "system" fn(
  dpy: EglDisplay,
  attribs: *const EglInt,
  configs: *mut EglConfig,
  configSize: EglInt,
  numConfig: *mut EglInt,
) -> EglBoolean;
type PfnCreateWindowSurface = unsafe extern "system" fn(
  dpy: EglDisplay,
  config: EglConfig,
  native_window: *mut c_void,
  attribs: *const EglInt,
) -> EglSurface;
type PfnCreateContext = unsafe extern "system" fn(
  dpy: EglDisplay,
  config: EglConfig,
  share: EglContext,
  attribs: *const EglInt,
) -> EglContext;
type PfnMakeCurrent =
  unsafe extern "system" fn(dpy: EglDisplay, draw: EglSurface, read: EglSurface, ctx: EglContext) -> EglBoolean;
type PfnSwapBuffers = unsafe extern "system" fn(dpy: EglDisplay, surface: EglSurface) -> EglBoolean;
type PfnDestroySurface = unsafe extern "system" fn(dpy: EglDisplay, surface: EglSurface) -> EglBoolean;
type PfnDestroyContext = unsafe extern "system" fn(dpy: EglDisplay, ctx: EglContext) -> EglBoolean;
type PfnTerminate = unsafe extern "system" fn(dpy: EglDisplay) -> EglBoolean;
type PfnGetError = unsafe extern "system" fn() -> EglInt;
/// `eglGetProcAddress`：GLES 入口的第二个来源（ANGLE 也直接从 `libGLESv2` 导出）。
pub type PfnGetProcAddress = unsafe extern "system" fn(name: *const c_char) -> *mut c_void;

type PfnViewport = unsafe extern "system" fn(x: GlInt, y: GlInt, w: GlSizei, h: GlSizei);
type PfnScissor = unsafe extern "system" fn(x: GlInt, y: GlInt, w: GlSizei, h: GlSizei);
type PfnClearColor = unsafe extern "system" fn(r: GlFloat, g: GlFloat, b: GlFloat, a: GlFloat);
type PfnClear = unsafe extern "system" fn(mask: GlBitfield);
type PfnCreateShader = unsafe extern "system" fn(kind: GlEnum) -> GlUint;
type PfnShaderSource =
  unsafe extern "system" fn(shader: GlUint, count: GlSizei, src: *const *const c_char, len: *const GlInt);
type PfnCompileShader = unsafe extern "system" fn(shader: GlUint);
type PfnGetShaderiv = unsafe extern "system" fn(shader: GlUint, pname: GlEnum, out: *mut GlInt);
type PfnGetShaderInfoLog =
  unsafe extern "system" fn(shader: GlUint, bufSize: GlSizei, length: *mut GlSizei, info: *mut c_char);
type PfnCreateProgram = unsafe extern "system" fn() -> GlUint;
type PfnAttachShader = unsafe extern "system" fn(program: GlUint, shader: GlUint);
type PfnLinkProgram = unsafe extern "system" fn(program: GlUint);
type PfnGetProgramiv = unsafe extern "system" fn(program: GlUint, pname: GlEnum, out: *mut GlInt);
type PfnUseProgram = unsafe extern "system" fn(program: GlUint);
type PfnGetAttribLocation = unsafe extern "system" fn(program: GlUint, name: *const c_char) -> GlInt;
type PfnEnableVertexAttribArray = unsafe extern "system" fn(index: GlUint);
type PfnVertexAttribPointer = unsafe extern "system" fn(
  index: GlUint,
  size: GlInt,
  kind: GlEnum,
  normalized: u8,
  stride: GlSizei,
  ptr: *const c_void,
);
type PfnDrawArrays = unsafe extern "system" fn(mode: GlEnum, first: GlInt, count: GlSizei);
/// `glDrawElements`：下标走客户端数组（`indices` 非空即可，不建 IBO）。
type PfnDrawElements = unsafe extern "system" fn(mode: GlEnum, count: GlSizei, kind: GlEnum, indices: *const c_void);
type PfnEnable = unsafe extern "system" fn(cap: GlEnum);
type PfnDisable = unsafe extern "system" fn(cap: GlEnum);
type PfnBlendFunc = unsafe extern "system" fn(sfactor: GlEnum, dfactor: GlEnum);
type PfnDepthFunc = unsafe extern "system" fn(func: GlEnum);
type PfnCullFace = unsafe extern "system" fn(mode: GlEnum);
type PfnFrontFace = unsafe extern "system" fn(mode: GlEnum);
type PfnClearDepthf = unsafe extern "system" fn(depth: GlFloat);
type PfnUniformMatrix4fv =
  unsafe extern "system" fn(location: GlInt, count: GlSizei, transpose: u8, value: *const GlFloat);
type PfnUniform4fv = unsafe extern "system" fn(location: GlInt, count: GlSizei, value: *const GlFloat);
type PfnUniform3fv = unsafe extern "system" fn(location: GlInt, count: GlSizei, value: *const GlFloat);
type PfnFinish = unsafe extern "system" fn();
type PfnGlGetError = unsafe extern "system" fn() -> GlEnum;
type PfnGetString = unsafe extern "system" fn(name: GlEnum) -> *const c_char;

type PfnGenTextures = unsafe extern "system" fn(n: GlSizei, out: *mut GlUint);
type PfnDeleteTextures = unsafe extern "system" fn(n: GlSizei, names: *const GlUint);
type PfnBindTexture = unsafe extern "system" fn(target: GlEnum, texture: GlUint);
type PfnActiveTexture = unsafe extern "system" fn(unit: GlEnum);
type PfnTexImage2D = unsafe extern "system" fn(
  target: GlEnum,
  level: GlInt,
  internalFormat: GlInt,
  width: GlSizei,
  height: GlSizei,
  border: GlInt,
  format: GlEnum,
  kind: GlEnum,
  pixels: *const c_void,
);
type PfnTexSubImage2D = unsafe extern "system" fn(
  target: GlEnum,
  level: GlInt,
  xoffset: GlInt,
  yoffset: GlInt,
  width: GlSizei,
  height: GlSizei,
  format: GlEnum,
  kind: GlEnum,
  pixels: *const c_void,
);
type PfnTexParameteri = unsafe extern "system" fn(target: GlEnum, pname: GlEnum, param: GlInt);
type PfnGenFramebuffers = unsafe extern "system" fn(n: GlSizei, out: *mut GlUint);
type PfnDeleteFramebuffers = unsafe extern "system" fn(n: GlSizei, names: *const GlUint);
type PfnBindFramebuffer = unsafe extern "system" fn(target: GlEnum, framebuffer: GlUint);
type PfnFramebufferTexture2D =
  unsafe extern "system" fn(target: GlEnum, attachment: GlEnum, textarget: GlEnum, texture: GlUint, level: GlInt);
type PfnCheckFramebufferStatus = unsafe extern "system" fn(target: GlEnum) -> GlEnum;
type PfnGetUniformLocation = unsafe extern "system" fn(program: GlUint, name: *const c_char) -> GlInt;
type PfnUniform1i = unsafe extern "system" fn(location: GlInt, value: GlInt);
type PfnUniform1f = unsafe extern "system" fn(location: GlInt, value: GlFloat);
type PfnPixelStorei = unsafe extern "system" fn(pname: GlEnum, param: GlInt);
type PfnReadPixels = unsafe extern "system" fn(
  x: GlInt,
  y: GlInt,
  width: GlSizei,
  height: GlSizei,
  format: GlEnum,
  kind: GlEnum,
  pixels: *mut c_void,
);
type PfnGetIntegerv = unsafe extern "system" fn(pname: GlEnum, out: *mut GlInt);
type PfnGetStringi = unsafe extern "system" fn(name: GlEnum, index: GlUint) -> *const c_char;
type PfnDeleteProgram = unsafe extern "system" fn(program: GlUint);
type PfnDeleteShader = unsafe extern "system" fn(shader: GlUint);

// —— 缓冲对象（VBO/IBO）：ES 2.0 核心，libGLESv2 导出 ——

type PfnGenBuffers = unsafe extern "system" fn(n: GlSizei, buffers: *mut GlUint);
type PfnDeleteBuffers = unsafe extern "system" fn(n: GlSizei, buffers: *const GlUint);
type PfnBindBuffer = unsafe extern "system" fn(target: GlEnum, buffer: GlUint);
type PfnBufferData =
  unsafe extern "system" fn(target: GlEnum, size: isize, data: *const core::ffi::c_void, usage: GlEnum);
/// `glBufferSubData`：把一段字节覆盖进已分配的缓冲（UBO 每帧/每实例上传走它）。
type PfnBufferSubData =
  unsafe extern "system" fn(target: GlEnum, offset: isize, size: isize, data: *const core::ffi::c_void);
/// `glBindBufferBase`：把整个缓冲绑到指定 uniform block 绑定点（ES 3.0 核心）。
type PfnBindBufferBase = unsafe extern "system" fn(target: GlEnum, index: GlUint, buffer: GlUint);
/// `glGetUniformBlockIndex`：按 block 名取块索引（供 `glUniformBlockBinding`）。
type PfnGetUniformBlockIndex = unsafe extern "system" fn(program: GlUint, name: *const core::ffi::c_char) -> GlInt;
/// `glUniformBlockBinding`：把程序里的块索引固定到一个 binding point。
type PfnUniformBlockBinding = unsafe extern "system" fn(program: GlUint, blockIndex: GlInt, bindingPoint: GlUint);

// —— 渲染缓冲（FBO 深度附件）与帧缓冲 blit：ES 3.0 入口，走 take3 ——

type PfnGenRenderbuffers = unsafe extern "system" fn(n: GlSizei, renderbuffers: *mut GlUint);
type PfnDeleteRenderbuffers = unsafe extern "system" fn(n: GlSizei, renderbuffers: *const GlUint);
type PfnBindRenderbuffer = unsafe extern "system" fn(target: GlEnum, renderbuffer: GlUint);
type PfnRenderbufferStorage =
  unsafe extern "system" fn(target: GlEnum, internalformat: GlEnum, width: GlSizei, height: GlSizei);
type PfnFramebufferRenderbuffer =
  unsafe extern "system" fn(target: GlEnum, attachment: GlEnum, renderbuffertarget: GlEnum, renderbuffer: GlUint);
type PfnBlitFramebuffer = unsafe extern "system" fn(
  srcX0: GlInt,
  srcY0: GlInt,
  srcX1: GlInt,
  srcY1: GlInt,
  dstX0: GlInt,
  dstY0: GlInt,
  dstX1: GlInt,
  dstY1: GlInt,
  mask: GlBitfield,
  filter: GlEnum,
);

/// `GL_NO_ERROR`。
pub const GL_NO_ERROR: GlEnum = 0;
/// `GL_VENDOR`。
pub const GL_VENDOR: GlEnum = 0x1F00;
/// `GL_RENDERER`。
pub const GL_RENDERER: GlEnum = 0x1F01;
/// `GL_VERSION`。
pub const GL_VERSION: GlEnum = 0x1F02;

/// EGL 入口表。
pub struct Egl {
  pub getDisplay: PfnGetDisplay,
  pub initialize: PfnInitialize,
  pub bindApi: PfnBindApi,
  pub chooseConfig: PfnChooseConfig,
  pub createWindowSurface: PfnCreateWindowSurface,
  pub createContext: PfnCreateContext,
  pub makeCurrent: PfnMakeCurrent,
  pub swapBuffers: PfnSwapBuffers,
  pub destroySurface: PfnDestroySurface,
  pub destroyContext: PfnDestroyContext,
  pub terminate: PfnTerminate,
  pub getError: PfnGetError,
  /// `eglGetProcAddress`：GLES 入口的备用来源（ANGLE 也直接从 `libGLESv2` 导出）。
  pub getProcAddress: PfnGetProcAddress,
}

/// GLES 2.0 入口表。
///
/// 可 `Copy`：字段全是函数指针，复制一份与借用同一份等价（`gles::compute` 就是这么拿的）。
#[derive(Clone, Copy)]
pub struct Gl {
  pub viewport: PfnViewport,
  pub clearColor: PfnClearColor,
  pub clear: PfnClear,
  pub createShader: PfnCreateShader,
  pub shaderSource: PfnShaderSource,
  pub compileShader: PfnCompileShader,
  pub getShaderiv: PfnGetShaderiv,
  pub getShaderInfoLog: PfnGetShaderInfoLog,
  pub createProgram: PfnCreateProgram,
  pub attachShader: PfnAttachShader,
  pub linkProgram: PfnLinkProgram,
  pub getProgramiv: PfnGetProgramiv,
  pub useProgram: PfnUseProgram,
  pub getAttribLocation: PfnGetAttribLocation,
  pub enableVertexAttribArray: PfnEnableVertexAttribArray,
  pub vertexAttribPointer: PfnVertexAttribPointer,
  pub drawArrays: PfnDrawArrays,
  pub drawElements: PfnDrawElements,
  pub enable: PfnEnable,
  pub disable: PfnDisable,
  /// `glBlendFunc`：半透明件走标准 alpha 混合（仅光栅产品开，视口不动）。
  pub blendFunc: PfnBlendFunc,
  pub depthFunc: PfnDepthFunc,
  /// 剔除口径（规范 §27.3）：`glCullFace` / `glFrontFace` 与 `glEnable(GL_CULL_FACE)` 配套。
  pub cullFace: PfnCullFace,
  pub frontFace: PfnFrontFace,
  pub clearDepthf: PfnClearDepthf,
  pub uniformMatrix4fv: PfnUniformMatrix4fv,
  pub uniform4fv: PfnUniform4fv,
  pub uniform3fv: PfnUniform3fv,
  /// `glGetUniformLocation`（ES 2.0 就有；[`Gl3`] 里那份给计算通路用，各自独立）。
  pub getUniformLocation: PfnGetUniformLocation,
  pub finish: PfnFinish,
  pub getError: PfnGlGetError,
  pub getString: PfnGetString,
  // —— VBO/IBO 持久缓冲（ES 2.0 核心）——
  pub genBuffers: PfnGenBuffers,
  pub deleteBuffers: PfnDeleteBuffers,
  pub bindBuffer: PfnBindBuffer,
  pub bufferData: PfnBufferData,
}

// - 作用：从已加载的库里按名字
// - 参数：（&crate::dynamic_lib::Library，lib：借用）；（&str，name：借用）
// - 返回：（std::io::Result<T>，值结果）
// - 常见使用方法：`ffi::take(lib, name)`
// - 是否符合鸿蒙代码风格：符合
// - 是否涉及USD：非USD
pub unsafe fn take<T: Copy>(lib: &crate::dynamic_lib::Library, name: &str) -> std::io::Result<T> {
  let raw = lib
    .symbol(name)
    .ok_or_else(|| std::io::Error::other(format!("缺少符号 {name}")))?;
  // SAFETY: 指针来自目标库的导出表，签名由调用方的 `T` 声明，责任见函数文档。
  Ok(unsafe { core::mem::transmute_copy::<*const (), T>(&raw) })
}
/// ES 3.0 入口表：纹理 / FBO / 读回 / uniform。
///
/// 只在上下文版本 ≥ 3.0 时由 [`take3`] 建出来；建不出来就说明本机 GLES 库没有这套入口
/// （典型是只发 ES 2.0 的老驱动），此时计算通路如实报不可用，不静默补齐。
#[derive(Clone, Copy)]
pub struct Gl3 {
  pub genTextures: PfnGenTextures,
  pub deleteTextures: PfnDeleteTextures,
  pub bindTexture: PfnBindTexture,
  pub activeTexture: PfnActiveTexture,
  pub texImage2d: PfnTexImage2D,
  pub texSubImage2d: PfnTexSubImage2D,
  pub texParameteri: PfnTexParameteri,
  pub genFramebuffers: PfnGenFramebuffers,
  pub deleteFramebuffers: PfnDeleteFramebuffers,
  pub bindFramebuffer: PfnBindFramebuffer,
  pub framebufferTexture2d: PfnFramebufferTexture2D,
  pub checkFramebufferStatus: PfnCheckFramebufferStatus,
  pub getUniformLocation: PfnGetUniformLocation,
  pub scissor: PfnScissor,
  pub uniform1i: PfnUniform1i,
  pub uniform1f: PfnUniform1f,
  pub pixelStorei: PfnPixelStorei,
  pub readPixels: PfnReadPixels,
  pub getIntegerv: PfnGetIntegerv,
  pub getStringi: PfnGetStringi,
  pub deleteProgram: PfnDeleteProgram,
  pub deleteShader: PfnDeleteShader,
  // —— UBO（uniform block）：ES 3.0 核心，场景逐实例块与灯表走这两条 ——
  pub bufferSubData: PfnBufferSubData,
  pub bindBufferBase: PfnBindBufferBase,
  pub getUniformBlockIndex: PfnGetUniformBlockIndex,
  pub uniformBlockBinding: PfnUniformBlockBinding,
  // —— 场景 FBO 深度附件与离屏→默认帧缓冲 blit（ES 3.0）——
  pub genRenderbuffers: PfnGenRenderbuffers,
  pub deleteRenderbuffers: PfnDeleteRenderbuffers,
  pub bindRenderbuffer: PfnBindRenderbuffer,
  pub renderbufferStorage: PfnRenderbufferStorage,
  pub framebufferRenderbuffer: PfnFramebufferRenderbuffer,
  pub blitFramebuffer: PfnBlitFramebuffer,
}

pub unsafe fn take3<T: Copy>(
  lib: &crate::dynamic_lib::Library,
  getProc: PfnGetProcAddress,
  name: &str,
) -> std::io::Result<T> {
  if let Some(raw) = lib.symbol(name) {
    // SAFETY: 指针来自导出表；签名责任见函数文档。
    return Ok(unsafe { core::mem::transmute_copy::<*const (), T>(&raw) });
  }
  let cname = std::ffi::CString::new(name).map_err(|_| std::io::Error::other("符号名含 NUL"))?;
  // SAFETY: 传入的是 NUL 结尾的静态生命周期字符串；返回空指针表示没有这个入口。
  let raw = unsafe { getProc(cname.as_ptr()) };
  if raw.is_null() {
    return Err(std::io::Error::other(format!("缺少符号 {name}")));
  }
  // SAFETY: 非空指针来自驱动；签名责任见函数文档。
  Ok(unsafe { core::mem::transmute_copy::<*mut c_void, T>(&raw) })
}

