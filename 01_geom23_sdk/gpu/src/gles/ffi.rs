// USD 符合性待核：未过契约 §21 三闸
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

/// `GL_ELEMENT_ARRAY_BUFFER`（本仓库索引走客户端数组，仅备查）。
pub const GL_ELEMENT_ARRAY_BUFFER: GlEnum = 0x8893;
/// `GL_UNSIGNED_INT`（下标类型；`u32` 是 ES 3.0 核心，ES 2.0 需 `OES_element_index_uint`）。
pub const GL_UNSIGNED_INT: GlEnum = 0x1405;
/// `GL_UNSIGNED_SHORT`。
pub const GL_UNSIGNED_SHORT: GlEnum = 0x1403;
/// `GL_UNSIGNED_BYTE`（`glReadPixels` 的像素类型）。
pub const GL_UNSIGNED_BYTE: GlEnum = 0x1401;
/// `GL_DEPTH_TEST`。
pub const GL_DEPTH_TEST: GlEnum = 0x0B71;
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

/// 场景顶点着色器（GLSL ES 1.00，ES 2.0/3.0 上下文通用）。
///
/// 公式与 CPU 档逐项同式（`00_doc/00_必读/03_geom23 USD 规范.md` §二十五）：Cook-Torrance，
/// `f_d = (1-F_avg)(1-m)·diffuse_color/π`、`f_s = F·D·G/(4(n·l)(n·v))`，
/// 唯一 Rust 实现在 `geom23_render::brdf`，这里逐行复刻。
/// 方向与符号约定：`u_light.xyz` 是**指向光源**的单位向量，所以 `n·l` 直接取 `max(0, ·)`，不取负；
/// `u_extra.yzw` 是**眼睛位置（世界空间）**，`v = normalize(u_extra.yzw − p_w)`；
/// `u_model0..2` / `u_nmat0..2` 把顶点与法线换到世界空间（deepseek发现问题-20161215：问题 3）；
/// `u_mvp` 已含模型/视图/投影（本档不做 Y 翻转），着色器里不再翻任何轴。
pub const SCENE_VERT_GLSL: &str = "#version 100\n\
precision highp float;\n\
// 精度分级（台账 #10）：位置/深度走 highp，颜色/法线走 mediump。\n\
// 顶点位置决定裁剪空间，必须 highp；法线只用于方向与光照，mediump 足够。\n\
attribute highp vec3 a_pos;\n\
attribute mediump vec3 a_normal;\n\
uniform mat4 u_mvp;\n\
// 灯表（规范 §29.3）：`u_lcount.x` = 盏数，`u_lights[i*5 .. i*5+4]` = 第 i 盏的五个 vec4\n\
// （place+kind / color+intensity / axis+num / cone+flags / diffuse+specular），布局与 Vulkan UBO\n\
// `lights.items[i]`（80 字节槽，见 `gpu::scene::LIGHT_SLOT_BYTES`）逐字段相同。**每帧上传一次**，不随实例重复。\n\
// ES 1.00 不能用变量下标取 uniform 数组？——可以：循环变量本身是\n\
// `constant-index-expression`（ES 1.00 附录 A），所以这里用常量上界的 `for` + 循环变量下标。\n\
uniform vec4 u_lcount;\n\
uniform vec4 u_lights[40];\n\
uniform vec4 u_base;\n\
uniform vec4 u_params;\n\
uniform vec4 u_extra;\n\
uniform vec4 u_anim;\n\
// deepseek发现问题-20161215：问题 3，模型矩阵三行（平移在 .w）+ 逆转置法线矩阵三行，\n\
// 顶点与法线换到世界空间后再同世界灯向比（ES 1.00 没有 push constant，只能逐 uniform 递）。\n\
uniform vec4 u_model0;\n\
uniform vec4 u_model1;\n\
uniform vec4 u_model2;\n\
uniform vec4 u_nmat0;\n\
uniform vec4 u_nmat1;\n\
uniform vec4 u_nmat2;\n\
// 环境项两端色：`rgb` = 地平色，`a` = 「方向色」+「双面」两位
// （`a = dir + 2·two`，与 Vulkan 推送常量同一编码，见 `gpu::scene::PushConstants::sky`）。
// 天顶色不走这里，借 `u_nmat*.w` 三条递（那三个分量本来空着，和 Vulkan 推送常量同一手）。
uniform vec4 u_sky;\n\
// 材质两路 F0 的镜面工作流色（`u_spec.rgb` = specularColor）与标志（`u_spec.a` = 1 表示镜面工作流）。\n\
// 硬件无 push constant，只能多两个 uniform 槽；逐实例递。\n\
uniform vec4 u_spec;\n\
varying mediump vec3 v_color;\n\
const float PI = 3.141592653589793;\n\
float ggx_d(float nh, float alpha) {\n\
    float a2 = alpha * alpha;\n\
    float d = nh * nh * (a2 - 1.0) + 1.0;\n\
    return a2 / max(PI * d * d, 1.0e-8);\n\
}\n\
float smith_g1(float nx, float alpha) {\n\
    float a2 = alpha * alpha;\n\
    float c = clamp(nx, 0.0, 1.0);\n\
    return 2.0 * c / max(c + sqrt(a2 + (1.0 - a2) * c * c), 1.0e-6);\n\
}\n\
void main() {\n\
    // deepseek发现问题-20161215：问题 3，旧版拿模型空间的 `a_pos` / `a_normal` 去点乘世界空间\n\
    // 灯向：模型带旋转时「朝光面」整块转走（实测旋转 30° 后球面均匀变暗），非等比缩放时法线\n\
    // 也不是逆转置；解决方案：先把顶点与法线换到世界空间——位置用带平移的三行模型矩阵、\n\
    // 法线用逆转置法线矩阵——N/L/V 三个方向全在世界空间里算。\n\
    vec3 p_m = a_pos;\n\
    // 浮动位移仍在模型空间做，位移后的点同时决定世界坐标与裁剪坐标（两处不会各算一份）。\n\
    p_m.y += u_anim.y * sin(u_anim.x * u_anim.w + u_anim.z);\n\
    vec3 p_w = vec3(dot(u_model0, vec4(p_m, 1.0)),\n\
                    dot(u_model1, vec4(p_m, 1.0)),\n\
                    dot(u_model2, vec4(p_m, 1.0)));\n\
    vec3 n_raw = vec3(dot(u_nmat0, vec4(a_normal, 0.0)),\n\
                      dot(u_nmat1, vec4(a_normal, 0.0)),\n\
                      dot(u_nmat2, vec4(a_normal, 0.0)));\n\
    // 双面（规范 §27.3 / §29.2）：`u_sky.a` 的高位是 `doubleSided`（`a = dir + 2·two + 4·spec`，
    // 与 Vulkan 推送常量同一编码，见 `PushConstants::sky_flag_with_spec`）。判据与 CPU
    // `draw_mesh_surface` / Vulkan 顶点着色器逐字相同：`n·(eye − p) < 0` 就把法线取反——
    // 不是画两遍，也不是各写一套符号。位 2 是镜面工作流（`u_gles.z` 另行解出，见下）。
    float spec_bit = step(3.5, u_sky.a);
    float sky_a2 = u_sky.a - 4.0 * spec_bit;
    float two = step(1.5, sky_a2);
    float sky_dir = clamp(sky_a2 - 2.0 * two, 0.0, 1.0);\n\
    float facing = dot(n_raw, u_extra.yzw - p_w);\n\
    vec3 n = normalize(n_raw * ((two > 0.5 && facing < 0.0) ? -1.0 : 1.0));\n\
    // 直接光改为灯表逐盏累加，单个 `u_light` 通道已废（见下方循环）。\n\
    // deepseek发现问题-20161215：问题 2，取眼睛位置时写成 `u_extra.xyz`——`extra.x` 是粗糙度、
    // 眼睛在 `yzw`，于是 `v` 变成「粗糙度 − 顶点」这种无意义向量，`n·v` 大面积 ≤ 0，
    // 着色器里那段 `if (nl > 0 && nv > 0)` 整块被跳过：GLES 只剩环境光、灯完全不参与
    //（实测环境光 0.0 时整球全黑、0.6 时四象限亮度完全相同）；解决方案：改成 `u_extra.yzw`，
    // 与 Vulkan 顶点着色器取 index 1/2/3、与 CPU 的「眼睛位置在世界空间」逐项同式。\n\
    vec3 v = normalize(u_extra.yzw - p_w);\n\
    float m = clamp(u_base.a, 0.0, 1.0);\n\
    float r = clamp(u_extra.x, 0.0, 1.0);\n\
    float nv = clamp(dot(n, v), 0.0, 1.0);\n\
    vec3 diffuse_color = u_base.rgb;\n\
    float alpha = max(r * r, 1.0e-3);\n\
    float a2 = alpha * alpha;\n\
    // 唯一派生式 `brdf::f0_of`（规范 §8）：金属工作流 F0 = ((n−1)/(n+1))² 混向基色，\n\
    // 镜面工作流 F0 = 0.08·specularColor；`u_gles.y` = ior（`PushConstants::light.x`）、\n\
    // `u_gles.z` = 镜面工作流位、`u_gles.w` = Dome 漫反射权重（`PushConstants::params.y`）。\n\
    // 三档参数都从逐实例的 `u_gles` 读：旧版把 ior 硬写成 1.5、工作流位写成 `u_spec.a`\n\
    // （`scene.rs` 里恒为 0）、Dome 权重反过来取 `u_params.w`，与 Vulkan 是两套口径。\n\
    float ior = max(u_gles.y, 1.0);\n\
    float r = max(ior - 1.0, 0.0) / max(ior + 1.0, 1.0e-6);\n\
    float r2 = r * r;\n\
    vec3 f0_dielectric = vec3(r2);\n\
    vec3 f0_metal = mix(f0_dielectric, diffuse_color, m);\n\
    vec3 f0 = mix(f0_metal, 0.08 * u_spec.rgb, step(0.5, u_gles.z));\n\
    vec3 direct = vec3(0.0);\n\
    int light_count = int(u_lcount.x + 0.5);\n\
    // 8 槽：常量上界的循环 + 循环变量下标（ES 1.00 的 constant-index-expression），\n\
    // 与 Vulkan 侧「8 段展开 + `mask`」是同一组算式，只是那边手写 SPIR-V 不能写循环。\n\
    for (int i = 0; i < 8; i++) {\n\
        if (i >= light_count) { break; }\n\
        vec4 place = u_lights[i * 5];\n\
        vec4 color = u_lights[i * 5 + 1];\n\
        vec4 number = u_lights[i * 5 + 2];\n\
        vec4 flags = u_lights[i * 5 + 3];\n\
        vec4 dspec = u_lights[i * 5 + 4];\n\
        float kind = place.w;\n\
        vec3 axis = number.xyz;\n\
        vec3 to_light = place.xyz - p_w;\n\
        float d2 = max(dot(to_light, to_light), 1.0e-6);\n\
        vec3 neg_l = -normalize(to_light);\n\
        float face_cos = max(dot(axis, neg_l), 0.0);\n\
        float soft = max(number.w, 1.0e-6);\n\
        // 球：软形式因子 `num/(num+d²)`（`d = r` 时 0.5）；面/盘/柱：`min(num/d²,1)` × 面朝向。\n\
        float sphere_atten = clamp(soft / (soft + d2), 0.0, 1.0);\n\
        float body_atten = min(number.w / d2, 1.0) * (flags.z > 0.5 ? face_cos : 1.0);\n\
        // 种类码（与 `gpu::scene::LIGHT_KIND_*` 同一组）：0 平行光、1 球、2..4 面/盘/柱。\n\
        float atten = kind < 0.5 ? 1.0 : (kind < 1.5 ? sphere_atten : body_atten);\n\
        // 锥形只对非平行光生效（CPU `Distant::incident` 不吃 shaping）。\n\
        float cone_gate = flags.w * (kind > 0.5 ? 1.0 : 0.0);\n\
        float span = max(flags.y - flags.x, 1.0e-6);\n\
        float ct = clamp((face_cos - flags.x) / span, 0.0, 1.0);\n\
        float cone_amt = cone_gate > 0.0 ? ct * ct * (3.0 - 2.0 * ct) : 1.0;\n\
        // 方向：平行光的位置字段存「指向光源」的单位向量，其余存灯心。\n\
        vec3 l = kind > 0.5 ? normalize(to_light) : normalize(place.xyz);\n\
        float nl = max(dot(n, l), 0.0);\n\
        vec3 h = normalize(v + l);\n\
        float nh = max(dot(n, h), 0.0);\n\
        float vh = clamp(dot(v, h), 0.0, 1.0);\n\
        float dd = nh * nh * (a2 - 1.0) + 1.0;\n\
        float common = (a2 / max(PI * dd * dd, 1.0e-8)) * smith_g1(nv, alpha)\n\
            * smith_g1(nl, alpha) / max(4.0 * nv * nl, 1.0e-6);\n\
        vec3 f = f0 + (vec3(1.0) - f0) * pow(1.0 - vh, 5.0);\n\
        vec3 f_s = f * common;\n\
        float f_avg = (f.r + f.g + f.b) / 3.0;\n\
        vec3 f_d = (1.0 - f_avg) * (1.0 - m) * diffuse_color / PI;\n\
        float irr = nl * color.w * atten * cone_amt;\n\
        // USD `inputs:diffuse` / `inputs:specular` 两路各收各的权重。\n\
        direct += (f_d * dspec.x + f_s * dspec.y) * color.rgb * irr;\n\
    }\n\
    // deepseek发现问题-20161215：问题 2，环境项原来只有 `diffuse_color · ambient`：既没乘 (1−m)，\n\
    // 也漏了 `F0 · ambient` 镜面项（金属球因此被染成哑光基色，与 CPU / Vulkan 不一致）；\n\
    // 解决方案：两项都按 `pbr::dome_diffuse_term` + `pbr::dome_specular_term` 补上。\n\
    // 方向环境项（与 CPU `soft/mod.rs` 的 `amb_irr`、Vulkan 同式）：\n\
    // 天顶色与地平色按法线 z 插值 → 按 Rec.709 亮度归一 → 乘回标量环境光。\n\
    // `sky_dir == 0`（天光关 / 案例没给两端色）或亮度退化时退回纯标量。\n\
    vec3 zen = vec3(u_nmat0.w, u_nmat1.w, u_nmat2.w);\n\
    float t_sky = clamp(0.5 + 0.5 * n.z, 0.0, 1.0);\n\
    vec3 env_rgb = mix(u_sky.rgb, zen, t_sky);\n\
    float env_lum = dot(env_rgb, vec3(0.2126, 0.7152, 0.0722));\n\
    vec3 env = vec3(u_params.x);\n\
    if (sky_dir > 0.5 && env_lum > 1.0e-6) {\n\
        env = env_rgb * (u_params.x / env_lum);\n\
    }\n\
    // 环境项两路权重（灯表 Dome 的 diffuse/specular）：`u_gles.w` = Dome 漫反射权重（与
    // Vulkan `params.y` 同源，`viewport.rs` 的 `Look::dome_weights`），镜面权重 = 1 − 它。\n\
    float dome_diff_w = clamp(u_gles.w, 0.0, 1.0);\n\
    float dome_spec_w = 1.0 - dome_diff_w;\n\
    vec3 dome_diff = diffuse_color * (1.0 - m) * env + f0 * env;\n\
    v_color = dome_diff * dome_diff_w + f0 * env * dome_spec_w + direct;\n\
    gl_Position = u_mvp * vec4(p_m, 1.0);\n\
}\n";

/// 场景片元着色器：把顶点算好的**线性**颜色做 sRGB 编码后上屏。
///
/// deepseek发现问题-20161215：问题 2，旧版把线性值原样写进 8bit 附件（sRGB 当线性上屏，
/// 画面整体偏暗）；解决方案：编码只在这一处做，与 CPU `Rgba::to_srgb8`、Vulkan
/// `scene.frag` 的同一段分段函数逐项同式（插值仍留在线性空间）。
pub const SCENE_FRAG_GLSL: &str = "#version 100\nprecision mediump float;\n\
varying mediump vec3 v_color;\n\
float enc(float c) {\n\
    return c > 0.0031308 ? 1.055 * pow(max(c, 0.0), 1.0 / 2.4) - 0.055 : 12.92 * c;\n\
}\n\
void main() {\n\
    gl_FragColor = vec4(enc(v_color.r), enc(v_color.g), enc(v_color.b), 1.0);\n\
}\n";

// ---------------------------------------------------------------------------
// 天空渐变：全屏四边形 + 逐像素反解视线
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
    gl_FragColor = vec4(enc(c.r), enc(c.g), enc(c.b), 1.0);\n\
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
/// `GL_CLAMP_TO_EDGE`。
pub const GL_CLAMP_TO_EDGE: GlInt = 0x812F;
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

type PfnGetDisplay = unsafe extern "system" fn(native_display: *mut c_void) -> EglDisplay;
type PfnInitialize =
    unsafe extern "system" fn(dpy: EglDisplay, major: *mut EglInt, minor: *mut EglInt) -> EglBoolean;
type PfnBindApi = unsafe extern "system" fn(api: u32) -> EglBoolean;
type PfnChooseConfig = unsafe extern "system" fn(
    dpy: EglDisplay,
    attribs: *const EglInt,
    configs: *mut EglConfig,
    config_size: EglInt,
    num_config: *mut EglInt,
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
type PfnMakeCurrent = unsafe extern "system" fn(
    dpy: EglDisplay,
    draw: EglSurface,
    read: EglSurface,
    ctx: EglContext,
) -> EglBoolean;
type PfnSwapBuffers = unsafe extern "system" fn(dpy: EglDisplay, surface: EglSurface) -> EglBoolean;
type PfnDestroySurface = unsafe extern "system" fn(dpy: EglDisplay, surface: EglSurface) -> EglBoolean;
type PfnDestroyContext = unsafe extern "system" fn(dpy: EglDisplay, ctx: EglContext) -> EglBoolean;
type PfnTerminate = unsafe extern "system" fn(dpy: EglDisplay) -> EglBoolean;
type PfnGetError = unsafe extern "system" fn() -> EglInt;
/// `eglGetProcAddress`：GLES 入口的第二个来源（ANGLE 也直接从 `libGLESv2` 导出）。
pub type PfnGetProcAddress = unsafe extern "system" fn(name: *const c_char) -> *mut c_void;

type PfnViewport = unsafe extern "system" fn(x: GlInt, y: GlInt, w: GlSizei, h: GlSizei);
type PfnClearColor = unsafe extern "system" fn(r: GlFloat, g: GlFloat, b: GlFloat, a: GlFloat);
type PfnClear = unsafe extern "system" fn(mask: GlBitfield);
type PfnCreateShader = unsafe extern "system" fn(kind: GlEnum) -> GlUint;
type PfnShaderSource =
    unsafe extern "system" fn(shader: GlUint, count: GlSizei, src: *const *const c_char, len: *const GlInt);
type PfnCompileShader = unsafe extern "system" fn(shader: GlUint);
type PfnGetShaderiv = unsafe extern "system" fn(shader: GlUint, pname: GlEnum, out: *mut GlInt);
type PfnGetShaderInfoLog = unsafe extern "system" fn(
    shader: GlUint,
    buf_size: GlSizei,
    length: *mut GlSizei,
    info: *mut c_char,
);
type PfnCreateProgram = unsafe extern "system" fn() -> GlUint;
type PfnAttachShader = unsafe extern "system" fn(program: GlUint, shader: GlUint);
type PfnLinkProgram = unsafe extern "system" fn(program: GlUint);
type PfnGetProgramiv = unsafe extern "system" fn(program: GlUint, pname: GlEnum, out: *mut GlInt);
type PfnUseProgram = unsafe extern "system" fn(program: GlUint);
type PfnGetAttribLocation =
    unsafe extern "system" fn(program: GlUint, name: *const c_char) -> GlInt;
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
type PfnDrawElements =
    unsafe extern "system" fn(mode: GlEnum, count: GlSizei, kind: GlEnum, indices: *const c_void);
type PfnEnable = unsafe extern "system" fn(cap: GlEnum);
type PfnDisable = unsafe extern "system" fn(cap: GlEnum);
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
    internal_format: GlInt,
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
type PfnFramebufferTexture2D = unsafe extern "system" fn(
    target: GlEnum,
    attachment: GlEnum,
    textarget: GlEnum,
    texture: GlUint,
    level: GlInt,
);
type PfnCheckFramebufferStatus = unsafe extern "system" fn(target: GlEnum) -> GlEnum;
type PfnGetUniformLocation =
    unsafe extern "system" fn(program: GlUint, name: *const c_char) -> GlInt;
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
    pub get_display: PfnGetDisplay,
    pub initialize: PfnInitialize,
    pub bind_api: PfnBindApi,
    pub choose_config: PfnChooseConfig,
    pub create_window_surface: PfnCreateWindowSurface,
    pub create_context: PfnCreateContext,
    pub make_current: PfnMakeCurrent,
    pub swap_buffers: PfnSwapBuffers,
    pub destroy_surface: PfnDestroySurface,
    pub destroy_context: PfnDestroyContext,
    pub terminate: PfnTerminate,
    pub get_error: PfnGetError,
    /// `eglGetProcAddress`：GLES 入口的备用来源（ANGLE 也直接从 `libGLESv2` 导出）。
    pub get_proc_address: PfnGetProcAddress,
}

/// GLES 2.0 入口表。
///
/// 可 `Copy`：字段全是函数指针，复制一份与借用同一份等价（`gles::compute` 就是这么拿的）。
#[derive(Clone, Copy)]
pub struct Gl {
    pub viewport: PfnViewport,
    pub clear_color: PfnClearColor,
    pub clear: PfnClear,
    pub create_shader: PfnCreateShader,
    pub shader_source: PfnShaderSource,
    pub compile_shader: PfnCompileShader,
    pub get_shaderiv: PfnGetShaderiv,
    pub get_shader_info_log: PfnGetShaderInfoLog,
    pub create_program: PfnCreateProgram,
    pub attach_shader: PfnAttachShader,
    pub link_program: PfnLinkProgram,
    pub get_programiv: PfnGetProgramiv,
    pub use_program: PfnUseProgram,
    pub get_attrib_location: PfnGetAttribLocation,
    pub enable_vertex_attrib_array: PfnEnableVertexAttribArray,
    pub vertex_attrib_pointer: PfnVertexAttribPointer,
    pub draw_arrays: PfnDrawArrays,
    pub draw_elements: PfnDrawElements,
    pub enable: PfnEnable,
    pub disable: PfnDisable,
    pub depth_func: PfnDepthFunc,
    /// 剔除口径（规范 §27.3）：`glCullFace` / `glFrontFace` 与 `glEnable(GL_CULL_FACE)` 配套。
    pub cull_face: PfnCullFace,
    pub front_face: PfnFrontFace,
    pub clear_depthf: PfnClearDepthf,
    pub uniform_matrix4fv: PfnUniformMatrix4fv,
    pub uniform4fv: PfnUniform4fv,
    pub uniform3fv: PfnUniform3fv,
    /// `glGetUniformLocation`（ES 2.0 就有；[`Gl3`] 里那份给计算通路用，各自独立）。
    pub get_uniform_location: PfnGetUniformLocation,
    pub finish: PfnFinish,
    pub get_error: PfnGlGetError,
    pub get_string: PfnGetString,
}

/// 从已加载的库里按名字取一个函数指针；缺失即报错，不做静默降级。
///
/// # Safety
///
/// 调用方必须保证 `T` 与库里真实导出签名逐项一致（ABI 责任由本模块承担）。
pub unsafe fn take<T: Copy>(
    lib: &geom23_platform::dynamic_lib::Library,
    name: &str,
) -> std::io::Result<T> {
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
    pub gen_textures: PfnGenTextures,
    pub delete_textures: PfnDeleteTextures,
    pub bind_texture: PfnBindTexture,
    pub active_texture: PfnActiveTexture,
    pub tex_image_2d: PfnTexImage2D,
    pub tex_sub_image_2d: PfnTexSubImage2D,
    pub tex_parameteri: PfnTexParameteri,
    pub gen_framebuffers: PfnGenFramebuffers,
    pub delete_framebuffers: PfnDeleteFramebuffers,
    pub bind_framebuffer: PfnBindFramebuffer,
    pub framebuffer_texture_2d: PfnFramebufferTexture2D,
    pub check_framebuffer_status: PfnCheckFramebufferStatus,
    pub get_uniform_location: PfnGetUniformLocation,
    pub uniform1i: PfnUniform1i,
    pub uniform1f: PfnUniform1f,
    pub pixel_storei: PfnPixelStorei,
    pub read_pixels: PfnReadPixels,
    pub get_integerv: PfnGetIntegerv,
    pub get_stringi: PfnGetStringi,
    pub delete_program: PfnDeleteProgram,
    pub delete_shader: PfnDeleteShader,
}

/// 从库里取一个 ES 3.0 入口；库里没有就问 `eglGetProcAddress`（两者都缺才算缺）。
///
/// # Safety
///
/// 同 [`take`]：`T` 必须与目标符号的真实签名逐项一致。
pub unsafe fn take3<T: Copy>(
    lib: &geom23_platform::dynamic_lib::Library,
    get_proc: PfnGetProcAddress,
    name: &str,
) -> std::io::Result<T> {
    if let Some(raw) = lib.symbol(name) {
        // SAFETY: 指针来自导出表；签名责任见函数文档。
        return Ok(unsafe { core::mem::transmute_copy::<*const (), T>(&raw) });
    }
    let cname = std::ffi::CString::new(name).map_err(|_| std::io::Error::other("符号名含 NUL"))?;
    // SAFETY: 传入的是 NUL 结尾的静态生命周期字符串；返回空指针表示没有这个入口。
    let raw = unsafe { get_proc(cname.as_ptr()) };
    if raw.is_null() {
        return Err(std::io::Error::other(format!("缺少符号 {name}")));
    }
    // SAFETY: 非空指针来自驱动；签名责任见函数文档。
    Ok(unsafe { core::mem::transmute_copy::<*mut c_void, T>(&raw) })
}
