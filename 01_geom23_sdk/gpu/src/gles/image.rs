// USD 符合性待核：未过契约 §21 三闸
//! 是什么：ES 3.0 的**图像内核**——参数表纹理进、RGBA32F 纹理出，一次全屏三角形 = 一次派发。
//! 参数和返回：`new(gl, gl3, 扩展, 宽, 高, 源码)` → `run(参数表) -> Vec<f32>`（每像素 4 个）。
//! 一般用法：光追这类「一像素一工作项、要读一张大参数表、要回三通道」的内核走这条路；
//!   `compute::Es3Compute` 那条是「同尺寸 R32F 进、R32F 出」的梯度口径，两者别混。
//! 用在案例：`gfx` 的 GPU(GLES) 光追档。

use core::ffi::{c_void, CStr};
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
/// 4. **不要**假设有 `u_scale` / `u_bias` / 分辨率 uniform：尺寸一律从参数表拿；
/// 5. 像素坐标 `ivec2(gl_FragCoord.xy)` 即输出 texel（第 0 行 = 读回的第 0 行）。
pub struct ImageKernelEs3<'a> {
    /// 名字，只用于诊断打印。
    pub name: &'a str,
    /// 片元着色器源码（完整文本，含 `#version`）。
    pub fragment: &'a str,
}

/// 一块可派发的 ES 3.0 图像目标：参数表纹理 + RGBA32F 输出纹理 + FBO + 全屏三角形程序。
pub struct Es3ImageKernel {
    gl: Gl,
    gl3: Gl3,
    width: u32,
    height: u32,
    program: ffi::GlUint,
    u_params: ffi::GlInt,
    /// 参数表纹理（`R32F`，宽 [`PARAMS_TEX_W`]、高 = 行数，见 [`Self::upload_full`]）。
    params: ffi::GlUint,
    /// 输出纹理（`RGBA32F`，同时是 FBO 的 `COLOR_ATTACHMENT0`）。
    dst: ffi::GlUint,
    fbo: ffi::GlUint,
    /// 参数表当前容量（texel 数；不够就重建纹理）。
    params_cap: u32,
    /// 参数表上传用的 2D 补齐缓冲（按 [`PARAMS_TEX_W`] 对齐到整行，复用避免每帧分配）。
    pad: Vec<f32>,
    /// 上一次 [`Self::upload`] 失败的原因（`None` = 成功）：`dispatch` 先看它。
    upload_error: Option<String>,
}

impl Es3ImageKernel {
    /// 是什么：建参数表纹理、输出纹理、完整 FBO，并编好「全屏三角形 + 内核」程序。
    /// 参数：`gl` / `gl3` 当前上下文入口表；`extensions` 扩展名表（判浮点可渲染）；
    ///   `width` / `height` 输出像素；`kernel` 内核源码。
    /// 返回：可派发目标；缺 `EXT_color_buffer_float`、尺寸越界、着色器或 FBO 不完整给 `io::Error`。
    /// 用在哪：`GlesPresenter::image_kernel` 的首次调用。
    pub fn new(
        gl: &Gl,
        gl3: &Gl3,
        extensions: &[String],
        width: u32,
        height: u32,
        kernel: &ImageKernelEs3<'_>,
    ) -> io::Result<Self> {
        if width == 0 || height == 0 {
            return Err(io::Error::other(format!("输出尺寸非法：{width}x{height}")));
        }
        let float_color = extensions
            .iter()
            .any(|e| e == "GL_EXT_color_buffer_float" || e == "EXT_color_buffer_float");
        if !float_color {
            return Err(io::Error::other(
                "ES 3.0 缺 EXT_color_buffer_float：RGBA32F 不可渲染，图像内核不可用",
            ));
        }
        // 尺寸在这里按设备上限校验；查询失败（上下文未 current / GL 报错）直接返回，
        // 不把读到的 0 当成真实上限继续建纹理。
        let limit = super::query_max_texture_size(gl, gl3, "图像内核建纹理")?;
        if width > limit || height > limit {
            return Err(io::Error::other(format!(
                "输出 {width}x{height} 超过 GL_MAX_TEXTURE_SIZE={limit}"
            )));
        }
        // SAFETY: 调用方保证当前线程有 ES 3.0 上下文；上面的上限查询已确认上下文可用。
        unsafe {

            let mut textures = [0 as ffi::GlUint; 2];
            (gl3.gen_textures)(2, textures.as_mut_ptr());
            // 0 = 参数表（R32F），1 = 输出（RGBA32F）。
            for (slot, internal) in [(0usize, ffi::GL_R32F), (1usize, ffi::GL_RGBA32F)]
                .into_iter()
            {
                (gl3.bind_texture)(ffi::GL_TEXTURE_2D, textures[slot]);
                (gl3.tex_image_2d)(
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
                (gl3.tex_parameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_NEAREST);
                (gl3.tex_parameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_NEAREST);
                (gl3.tex_parameteri)(
                    ffi::GL_TEXTURE_2D,
                    ffi::GL_TEXTURE_WRAP_S,
                    ffi::GL_CLAMP_TO_EDGE as ffi::GlInt,
                );
                (gl3.tex_parameteri)(
                    ffi::GL_TEXTURE_2D,
                    ffi::GL_TEXTURE_WRAP_T,
                    ffi::GL_CLAMP_TO_EDGE as ffi::GlInt,
                );
            }

            let mut fbo = 0 as ffi::GlUint;
            (gl3.gen_framebuffers)(1, &mut fbo);
            (gl3.bind_framebuffer)(ffi::GL_FRAMEBUFFER, fbo);
            (gl3.framebuffer_texture_2d)(
                ffi::GL_FRAMEBUFFER,
                ffi::GL_COLOR_ATTACHMENT0,
                ffi::GL_TEXTURE_2D,
                textures[1],
                0,
            );
            let status = (gl3.check_framebuffer_status)(ffi::GL_FRAMEBUFFER);
            if status != ffi::GL_FRAMEBUFFER_COMPLETE {
                (gl3.delete_framebuffers)(1, &fbo);
                (gl3.delete_textures)(2, textures.as_ptr());
                return Err(io::Error::other(format!(
                    "FBO 不完整：status=0x{status:X}（RGBA32F 不可渲染）"
                )));
            }
            (gl3.bind_framebuffer)(ffi::GL_FRAMEBUFFER, 0);

            let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::FULLSCREEN_VS)?;
            let fs = match super::compile(gl, ffi::GL_FRAGMENT_SHADER, glsl_body(kernel.fragment)) {
                Ok(fs) => fs,
                Err(err) => {
                    (gl3.delete_framebuffers)(1, &fbo);
                    (gl3.delete_textures)(2, textures.as_ptr());
                    return Err(io::Error::other(format!(
                        "图像内核 {} 编译失败：{err}",
                        kernel.name
                    )));
                }
            };
            let program = (gl.create_program)();
            (gl.attach_shader)(program, vs);
            (gl.attach_shader)(program, fs);
            (gl.link_program)(program);
            let mut ok = 0i32;
            (gl.get_programiv)(program, ffi::GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                (gl3.delete_framebuffers)(1, &fbo);
                (gl3.delete_textures)(2, textures.as_ptr());
                (gl3.delete_program)(program);
                return Err(io::Error::other(format!(
                    "图像内核 {} 链接失败",
                    kernel.name
                )));
            }
            let u_params = location(gl3, program, c"u_params")?;

            Ok(Self {
                gl: *gl,
                gl3: *gl3,
                width,
                height,
                program,
                u_params,
                params: textures[0],
                dst: textures[1],
                fbo,
                // 初始 1×1 只是占位；首次 `run` / `run_prefix` 按参数个数重建 2D 纹理。
                params_cap: 0,
                pad: Vec::new(),
                upload_error: None,
            })
        }
    }

    /// 是什么：输出尺寸（texel）。
    pub fn extent(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// 是什么：一次完整派发——上传参数表、画一遍、读回 RGBA。
    /// 参数：`params` 参数表（f32；长度任意，纹理按长度重建或复用）。
    /// 返回：`宽 × 高 × 4` 个 f32（`.a` 恒 1）；上传/派发/读回失败给 `io::Error`。
    /// 用在哪：`GpuViewport::compute_image` 的 GLES 半边。
    pub fn run(&mut self, params: &[f32]) -> io::Result<Vec<f32>> {
        if params.is_empty() {
            return Err(io::Error::other("参数表为空"));
        }
        let n = params.len();
        self.upload(params, n);
        self.dispatch()
    }

    /// 是什么：同 [`Self::run`]，但只写参数表的**前缀**——贴图常驻区留在纹理里不动。
    /// 参数：`prefix` 这一帧要更新的前段（长度 ≤ `full_len`）；`full_len` 整表长度（f32 个数）。
    /// 返回：同 `run`。
    /// 用在哪：`GpuViewport::compute_image_prefix` 的 GLES 半边（光追每帧只改表头 / 图元 / 结点）。
    pub fn run_prefix(&mut self, prefix: &[f32], full_len: usize) -> io::Result<Vec<f32>> {
        if prefix.is_empty() {
            return Err(io::Error::other("参数表前缀为空"));
        }
        if full_len < prefix.len() {
            return Err(io::Error::other(format!(
                "参数表前缀 {} 个 f32 超过整表长度 {}",
                prefix.len(),
                full_len
            )));
        }
        self.upload(prefix, full_len);
        self.dispatch()
    }

    /// 是什么：把参数表（或其前缀）写进 2D 参数表纹理（宽 [`PARAMS_TEX_W`]）。
    /// 参数：`prefix` 要写的数据；`full_len` 整表长度（决定纹理总行数）。
    /// 说明：容量不够就按 `rows × PARAMS_TEX_W` 用 `texImage2D` 建一次（尾部补 0）；
    ///   够就只 `texSubImage2D` 覆盖 `prefix` 占的那几行（不重分配显存）。
    fn upload(&mut self, prefix: &[f32], full_len: usize) {
        let full = full_len.max(prefix.len()).max(1) as u32;
        let rows = full.div_ceil(PARAMS_TEX_W);
        let write_rows = (prefix.len() as u32).div_ceil(PARAMS_TEX_W).max(1);
        // 按整行对齐补齐（最后一行的尾巴补 0，免得把上一帧的残值当参数读）。
        let aligned = (write_rows * PARAMS_TEX_W) as usize;
        self.pad.clear();
        self.pad.resize(aligned, 0.0);
        self.pad[..prefix.len()].copy_from_slice(prefix);
        // 设备上限查询：上下文未 current / 查询报错 / 读到 0 都在这里明确失败，
        // 不把 0 当上限继续折行（`query_max_texture_size` 内部清积压错误并查 glGetError）。
        let limit = match super::query_max_texture_size(&self.gl, &self.gl3, "参数表上传") {
            Ok(v) => v,
            Err(e) => {
                self.upload_error = Some(e.to_string());
                return;
            }
        };
        if rows > limit {
            self.upload_error = Some(format!(
                "参数表 {full} 个 f32 按宽 {PARAMS_TEX_W} 折成 {rows} 行，超过设备上限 GL_MAX_TEXTURE_SIZE={limit}"
            ));
            return;
        }
        self.upload_error = None;
        // SAFETY: 上下文由 `GlesPresenter` 保证 current；长度与行数在这里对齐。
        unsafe {
            (self.gl3.bind_texture)(ffi::GL_TEXTURE_2D, self.params);
            if let Err(e) = super::labeled_error(&self.gl, "参数表纹理绑定") {
                self.upload_error = Some(e.to_string());
                return;
            }
            (self.gl3.pixel_storei)(ffi::GL_UNPACK_ALIGNMENT, 1);
            if full > self.params_cap {
                let texels = (rows * PARAMS_TEX_W) as usize;
                self.pad.resize(texels, 0.0);
                (self.gl3.tex_image_2d)(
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
                if let Err(e) = super::labeled_error(&self.gl, "参数表纹理上传 texImage2D") {
                    self.upload_error = Some(e.to_string());
                    return;
                }
                self.params_cap = full;
            } else {
                (self.gl3.tex_sub_image_2d)(
                    ffi::GL_TEXTURE_2D,
                    0,
                    0,
                    0,
                    PARAMS_TEX_W as i32,
                    write_rows as i32,
                    ffi::GL_RED,
                    ffi::GL_FLOAT,
                    self.pad.as_ptr().cast::<c_void>(),
                );
                if let Err(e) = super::labeled_error(&self.gl, "参数表纹理更新 texSubImage2D") {
                    self.upload_error = Some(e.to_string());
                    return;
                }
            }
        }
    }

    /// 是什么：参数表已就位后，画一遍全屏三角形并把 RGBA 读回。
    fn dispatch(&mut self) -> io::Result<Vec<f32>> {
        if let Some(why) = self.upload_error.take() {
            return Err(io::Error::other(format!("参数表上传失败：{why}")));
        }
        // SAFETY: 上下文由 `GlesPresenter` 保证 current；纹理与 FBO 在 `new` 里建好。
        unsafe {
            // 先吃掉上一轮残留的 GL 错误（诊断时只报本轮新发生的）。
            if super::diagnostics_enabled() {
                while (self.gl.get_error)() != 0 {}
            }
            // 每一步单独取错并打标签：0x502 能指名是 FBO 附着、uniform 还是读回被拒，
            // 而不是帧末一句「纹理/FBO/uniform 哪一步」。
            (self.gl3.bind_framebuffer)(ffi::GL_FRAMEBUFFER, self.fbo);
            (self.gl3.framebuffer_texture_2d)(
                ffi::GL_FRAMEBUFFER,
                ffi::GL_COLOR_ATTACHMENT0,
                ffi::GL_TEXTURE_2D,
                self.dst,
                0,
            );
            super::labeled_error(&self.gl, "FBO 绑定/颜色附着")?;
            (self.gl.viewport)(0, 0, self.width as i32, self.height as i32);
            (self.gl.use_program)(self.program);
            super::labeled_error(&self.gl, "视口/程序切换")?;
            (self.gl3.active_texture)(ffi::GL_TEXTURE0);
            (self.gl3.bind_texture)(ffi::GL_TEXTURE_2D, self.params);
            (self.gl3.uniform1i)(self.u_params, 0);
            super::labeled_error(&self.gl, "参数纹理绑定/uniform 设置")?;
            (self.gl.draw_arrays)(ffi::GL_TRIANGLES, 0, 3);
            super::labeled_error(&self.gl, "全屏三角形绘制")?;
            (self.gl.finish)();

            (self.gl3.pixel_storei)(ffi::GL_PACK_ALIGNMENT, 1);
            let mut out = vec![0.0f32; (self.width * self.height * 4) as usize];
            (self.gl3.read_pixels)(
                0,
                0,
                self.width as i32,
                self.height as i32,
                ffi::GL_RGBA,
                ffi::GL_FLOAT,
                out.as_mut_ptr().cast::<c_void>(),
            );
            super::labeled_error(&self.gl, "结果像素读回")?;
            (self.gl3.bind_framebuffer)(ffi::GL_FRAMEBUFFER, 0);
            Ok(out)
        }
    }

    /// 是什么：释放纹理、FBO 与程序（重复调用安全）。
    pub fn destroy(&mut self) {
        if self.fbo != 0 {
            // SAFETY: 句柄来自本实例，置空后不会二次删除。
            unsafe {
                (self.gl3.delete_framebuffers)(1, &self.fbo);
                self.fbo = 0;
            }
        }
        if self.params != 0 || self.dst != 0 {
            let textures = [self.params, self.dst];
            // SAFETY: 同 `take`。
            unsafe {
                (self.gl3.delete_textures)(2, textures.as_ptr());
            }
            self.params = 0;
            self.dst = 0;
        }
        if self.program != 0 {
            // SAFETY: 句柄来自本实例。
            unsafe {
                (self.gl3.delete_program)(self.program);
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

/// 把内核源码裁到从 `#version` 那一行开始。
///
/// GLSL 的硬规定是 `#version` **必须是第一行**（前面连空行都不行）；但内核资产前面要写
/// 中文注释（算法口径、参数表下标都在那里，删了就没人看得懂）。所以这里统一裁一刀：
/// 资产保持可读，编译前再对齐到驱动的口味。
pub fn glsl_body(source: &str) -> &str {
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
    let slot = unsafe { (gl3.get_uniform_location)(program, name.as_ptr()) };
    if slot < 0 {
        return Err(io::Error::other(format!(
            "图像内核缺少 uniform {}",
            name.to_string_lossy()
        )));
    }
    Ok(slot)
}

#[cfg(test)]
mod tests {
    use super::glsl_body;

    #[test]
    fn comment_header_before_version_is_stripped() {
        // 资产前面写中文注释是常态；`#version` 必须是驱动看到的第一行。
        let source = "// 前言\n// `#version 310 es` 也不行\n#version 300 es\nvoid main() {}\n";
        let body = glsl_body(source);
        assert!(body.starts_with("#version 300 es"), "裁完必须从 version 行开始");
        assert!(body.contains("void main"), "正文不能丢");
        assert!(!body.contains("前言"), "前言要裁掉");
    }

    #[test]
    fn source_without_version_is_kept_as_is() {
        let source = "void main() {}\n";
        assert_eq!(glsl_body(source), source);
    }

    #[test]
    fn indented_version_line_still_counts() {
        let source = "\n\n   #version 300 es\nvoid main() {}\n";
        assert!(glsl_body(source).starts_with("#version 300 es"));
    }
}
