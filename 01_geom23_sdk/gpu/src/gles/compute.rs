// USD 符合性待核：未过契约 §21 三闸
//! 是什么：用片元着色器在浮点纹理上模拟计算。
//! 参数和返回：一次全屏三角形即一次派发。
//! 一般用法：只在拿到 ES 3.0 上下文时启用。
//! 用在案例：3D 案例 的回退路径

use core::ffi::{c_void, CStr};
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
    u_src: ffi::GlInt,
    u_scale: ffi::GlInt,
    u_bias: ffi::GlInt,
    /// 输入纹理。
    src: ffi::GlUint,
    /// 输出纹理（同时是 FBO 的 `COLOR_ATTACHMENT0`）。
    dst: ffi::GlUint,
    fbo: ffi::GlUint,
    scale: f32,
    bias: f32,
}

impl Es3Compute {
    /// 是什么：建两张浮点纹理、一个完整 FBO，并编好「全屏三角形 + 内核」的程序。
    /// 参数：`gl` / `gl3` 当前上下文的入口表；`extensions` 当前上下文的扩展名表（判浮点可渲染）；
    /// `width` / `height` 纹理尺寸（texel）；`kernel` 片元着色器内核。
    /// 返回：可派发的目标；缺 `EXT_color_buffer_float`、尺寸越界、着色器或 FBO 不完整都给 `io::Error`。
    /// 用在哪：`GlesPresenter::compute` 的首次调用。
    pub fn new(
        gl: &Gl,
        gl3: &Gl3,
        extensions: &[String],
        width: u32,
        height: u32,
        kernel: &KernelEs3<'_>,
    ) -> io::Result<Self> {
        if width == 0 || height == 0 {
            return Err(io::Error::other(format!("纹理尺寸非法：{width}x{height}")));
        }
        // ES 3.0 的 R32F 只在开了 EXT_color_buffer_float 时才能当渲染目标。
        // 没有这条扩展就不硬上：读回会是未定义内容，比报错更难查。
        let float_color = extensions
            .iter()
            .any(|e| e == "GL_EXT_color_buffer_float" || e == "EXT_color_buffer_float");
        if !float_color {
            return Err(io::Error::other(
                "ES 3.0 缺 EXT_color_buffer_float：浮点纹理不可渲染，计算模拟不可用",
            ));
        }
        // 上限查询失败（上下文未 current / GL 报错 / 读到 0）直接报错，不按 0 建纹理。
        let limit = super::query_max_texture_size(gl, gl3, "计算内核建纹理")?;
        if width > limit || height > limit {
            return Err(io::Error::other(format!(
                "纹理 {width}x{height} 超过 GL_MAX_TEXTURE_SIZE={limit}"
            )));
        }
        // SAFETY: 调用方保证当前线程有 ES 3.0 上下文；上面的上限查询已确认上下文可用。
        unsafe {

            let mut textures = [0 as ffi::GlUint; 2];
            (gl3.gen_textures)(2, textures.as_mut_ptr());
            for texture in textures {
                (gl3.bind_texture)(ffi::GL_TEXTURE_2D, texture);
                (gl3.tex_image_2d)(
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
                (gl3.tex_parameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MIN_FILTER, ffi::GL_NEAREST);
                (gl3.tex_parameteri)(ffi::GL_TEXTURE_2D, ffi::GL_TEXTURE_MAG_FILTER, ffi::GL_NEAREST);
                (gl3.tex_parameteri)(
                    ffi::GL_TEXTURE_2D,
                    ffi::GL_TEXTURE_WRAP_S,
                    ffi::GL_CLAMP_TO_EDGE,
                );
                (gl3.tex_parameteri)(
                    ffi::GL_TEXTURE_2D,
                    ffi::GL_TEXTURE_WRAP_T,
                    ffi::GL_CLAMP_TO_EDGE,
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
                    "FBO 不完整：status=0x{status:X}（多半是浮点纹理不可渲染）"
                )));
            }
            (gl3.bind_framebuffer)(ffi::GL_FRAMEBUFFER, 0);

            let vs = super::compile(gl, ffi::GL_VERTEX_SHADER, ffi::FULLSCREEN_VS)?;
            let fs = match super::compile(gl, ffi::GL_FRAGMENT_SHADER, kernel.fragment) {
                Ok(fs) => fs,
                Err(err) => {
                    (gl3.delete_framebuffers)(1, &fbo);
                    (gl3.delete_textures)(2, textures.as_ptr());
                    return Err(io::Error::other(format!("内核 {} 编译失败：{err}", kernel.name)));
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
                return Err(io::Error::other(format!("内核 {} 链接失败", kernel.name)));
            }

            let u_src = location(gl3, program, c"u_src")?;
            let u_scale = location(gl3, program, c"u_scale")?;
            let u_bias = location(gl3, program, c"u_bias")?;

            Ok(Self {
                gl: *gl,
                gl3: *gl3,
                width,
                height,
                program,
                u_src,
                u_scale,
                u_bias,
                src: textures[0],
                dst: textures[1],
                fbo,
                scale: 1.0,
                bias: 0.0,
            })
        }
    }

    /// 是什么：纹理尺寸（texel）。
    /// 参数：无。
    /// 返回：`(宽, 高)`。
    /// 用在哪：调用方按它算元素数与越界检查。
    pub fn extent(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// 是什么：一次完整派发——上传输入、画一遍、读回输出。
    /// 参数：`input` 长度必须等于 `宽 × 高`（texel 数）；`scale` / `bias` 是内核的两个标量入参。
    /// 返回：读回的 `f32`，长度与输入相同；上传/FBO/读回任一失败给 `io::Error`。
    /// 用在哪：`gpu_probe --stage gles-compute` 与案例里的「GPU 跑软光追」批处理。
    pub fn run(&mut self, input: &[f32], scale: f32, bias: f32) -> io::Result<Vec<f32>> {
        let count = (self.width * self.height) as usize;
        if let Some(text) = length_error(self.width, self.height, input.len()) {
            return Err(io::Error::other(text));
        }
        self.scale = scale;
        self.bias = bias;
        // SAFETY: 上下文在 `GlesPresenter` 里 `make_current`；纹理尺寸与 `input` 长度已校验。
        unsafe {
            (self.gl3.bind_texture)(ffi::GL_TEXTURE_2D, self.src);
            (self.gl3.tex_image_2d)(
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
            super::labeled_error(&self.gl, "输入纹理上传 texImage2D")?;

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
            (self.gl3.active_texture)(ffi::GL_TEXTURE0);
            (self.gl3.bind_texture)(ffi::GL_TEXTURE_2D, self.src);
            (self.gl3.uniform1i)(self.u_src, 0);
            (self.gl3.uniform1f)(self.u_scale, self.scale);
            (self.gl3.uniform1f)(self.u_bias, self.bias);
            super::labeled_error(&self.gl, "纹理/uniform 设置")?;
            (self.gl.draw_arrays)(ffi::GL_TRIANGLES, 0, 3);
            super::labeled_error(&self.gl, "全屏三角形绘制")?;
            (self.gl.finish)();

            (self.gl3.pixel_storei)(ffi::GL_PACK_ALIGNMENT, 1);
            let mut out = vec![0.0f32; count];
            (self.gl3.read_pixels)(
                0,
                0,
                self.width as i32,
                self.height as i32,
                ffi::GL_RED,
                ffi::GL_FLOAT,
                out.as_mut_ptr().cast::<c_void>(),
            );
            super::labeled_error(&self.gl, "结果像素读回")?;
            (self.gl3.bind_framebuffer)(ffi::GL_FRAMEBUFFER, 0);
            Ok(out)
        }
    }

    /// 是什么：只上传输入，不派发（多遍内核的第一遍用）。
    /// 参数：`input` 长度 = texel 数。
    /// 返回：上传成功给 `Ok(())`。
    /// 用在哪：多趟派发；单趟请直接用 [`Self::run`]。
    pub fn upload(&self, input: &[f32]) -> io::Result<()> {
        if let Some(text) = length_error(self.width, self.height, input.len()) {
            return Err(io::Error::other(text));
        }
        // SAFETY: 同 `run`。
        unsafe {
            (self.gl3.bind_texture)(ffi::GL_TEXTURE_2D, self.src);
            (self.gl3.tex_image_2d)(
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

    /// 是什么：释放纹理、FBO 与程序（重复调用安全）。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：`GlesPresenter::destroy`。
    pub fn destroy(&mut self) {
        if self.fbo != 0 {
            // SAFETY: 句柄来自本实例，置空后不会二次删除。
            unsafe {
                (self.gl3.delete_framebuffers)(1, &self.fbo);
                self.fbo = 0;
            }
        }
        if self.src != 0 || self.dst != 0 {
            let textures = [self.src, self.dst];
            // SAFETY: 同 `take`：句柄来自本实例。
            unsafe {
                (self.gl3.delete_textures)(2, textures.as_ptr());
            }
            self.src = 0;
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

impl Drop for Es3Compute {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// 输入长度与 `宽 × 高` 对不上时给出文案（对得上给 `None`）。
///
/// 单独抽出来是为了能测：真调 GL 时长度错了会读越界内存，这条检查必须在任何 FFI 之前。
fn length_error(width: u32, height: u32, len: usize) -> Option<String> {
    let count = (width as usize) * (height as usize);
    (len != count).then(|| format!("输入 {len} 个 f32，但 {width}x{height} 需要 {count} 个"))
}

/// 第 `index` 个元素在纹理里的 texel 坐标（行优先，第 0 行在**下**，与 `glReadPixels` 同口径）。
///
/// 只在单测里用：运行时不需要反算——上传按行优先原样贴、读回按行优先原样取，两端一致。
#[cfg(test)]
fn texel_of(index: usize, width: u32) -> (u32, u32) {
    let width = width.max(1) as usize;
    ((index % width) as u32, (index / width) as u32)
}

/// 取一个 uniform 的位置；拿不到就是内核源码里没有这个名字（不静默给 -1）。
fn location(gl3: &Gl3, program: ffi::GlUint, name: &CStr) -> io::Result<ffi::GlInt> {
    // SAFETY: 程序已链接；名字是静态 NUL 结尾串。
    let slot = unsafe { (gl3.get_uniform_location)(program, name.as_ptr()) };
    if slot < 0 {
        return Err(io::Error::other(format!(
            "内核缺少 uniform {}",
            name.to_string_lossy()
        )));
    }
    Ok(slot)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 输入长度 ≠ texel 数时必须报错，且错误文案带上三个数（好查是谁算错了）。
    #[test]
    fn length_mismatch_names_the_numbers() {
        let text = length_error(4, 4, 15).expect("15 与 4x4 不符");
        assert!(text.contains("15"), "{text}");
        assert!(text.contains("4x4"), "{text}");
        assert_eq!(length_error(4, 4, 16), None);
    }

    /// 元素下标到 texel 坐标的映射：行优先、第 0 个在左下角（与 `glReadPixels` 同口径）。
    #[test]
    fn index_maps_row_major_from_bottom_left() {
        assert_eq!(texel_of(0, 16), (0, 0));
        assert_eq!(texel_of(15, 16), (15, 0));
        assert_eq!(texel_of(16, 16), (0, 1));
        assert_eq!(texel_of(255, 16), (15, 15));
    }
}