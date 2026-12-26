//! 滤镜图执行（`图像.md` §4 `filter`；`geom23_svg` §7 的 `evaluate_pixels` 交接口）。
//!
//! # 为什么需要「图」而不是一堆 `apply`
//!
//! SVG 的 `<filter>` 是**原语序列**（`feGaussianBlur` → `feColorMatrix` → `feBlend` …），
//! 且原语可以有 `in` / `in2` 两个输入、可以引用前面原语的 `result`。`geom23_svg` 只出
//! 结构与参数（`07_effects/02_filter.rs`），像素求值按看板裁定归本 crate；本模块就是
//! 那张图的执行器：**一串步骤，每步一个原语 + 一到两路输入，输出是最后一步的位图**。
//!
//! # 输入口径
//!
//! - [`FilterInput::Source`]：图的输入位图（SVG `SourceGraphic`）；
//! - [`FilterInput::Previous`]：上一步的结果（第一步时等同 `Source`）；
//! - [`FilterInput::Step(i)`]：第 `i` 步的结果（SVG `result` 引用），必须 `i < 当前步`。
//!
//! 所有中间结果与源**同尺寸、同通道布局**：本层不做区域裁剪（SVG `filter region` 是结构与
//! 区域问题，由 `geom23_svg` 的 `Region` 与调用方负责），也不补边（`feOffset` 空出来的
//! 区域是透明，不是复制边缘）。
//!
//! # 覆盖的原语
//!
//! `feGaussianBlur`（各向异性）/ `feColorMatrix`（4×5 与三种预设）/ `feBlend`（27 模式全通，
//! 走 [`crate::blend`]）/ `feOffset` / `feFlood` / `feComposite`（Porter-Duff 五算子）/
//! `feMerge`（两路 `over`）。`feTurbulence` / `feMorphology` 之类不在本图里：
//! 湍流要分形 Perlin 噪声（本层只有均匀噪声），形态学已有 [`crate::morphology`] 的独立算子，
//! 两者都按「调用方直接用对应模块」处理，不往图里塞半成品。

use geom23_contracts::base::Color4;

use crate::blend::blend;
use crate::blend_context::BlendContext;
use crate::blend_mode::PixelBlendMode;
use crate::blur::gaussian_blur_sigma;
use crate::buffer::{ImageBuffer, ImageDesc};
use crate::error::{ImageError, Result};
use crate::porter_duff::{composite_porter_duff, PorterDuff};

/// 颜色的仿射变换预设（与 SVG `feColorMatrix type` 一一对应）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorMatrixKind {
    /// 直接给 20 个数（`type="matrix"`，行主序 4×5）。
    Matrix([f32; 20]),
    /// 饱和度（`type="saturate"`，`0` 变灰、`1` 不变）。
    Saturate(f32),
    /// 色相旋转（`type="hueRotate"`，角度制）。
    HueRotate(f32),
    /// 亮度转 alpha（`type="luminanceToAlpha"`）。
    LuminanceToAlpha,
}

impl ColorMatrixKind {
    /// 展开成 4×5 矩阵（公式照 W3C Filter Effects 1 §10.10）。
    pub fn to_matrix(self) -> [f32; 20] {
        match self {
            Self::Matrix(values) => values,
            Self::Saturate(s) => crate::adjust::ColorMatrix::saturate(s).values,
            Self::HueRotate(degrees) => crate::adjust::ColorMatrix::hue_rotate(degrees).values,
            Self::LuminanceToAlpha => crate::adjust::ColorMatrix::luminance_to_alpha().values,
        }
    }
}

/// 图中的一个原语。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FilterPrimitive {
    /// 各向异性高斯模糊，`[σx, σy]`（像素）。
    GaussianBlur {
        /// 两轴标准差。
        sigma: [f32; 2],
    },
    /// 颜色矩阵。
    ColorMatrix {
        /// 矩阵形态。
        kind: ColorMatrixKind,
    },
    /// 混合（`in` 在底，`in2` 在上）。
    Blend {
        /// 混合模式。
        mode: PixelBlendMode,
        /// 不透明度 `0..=1`。
        opacity: f32,
    },
    /// 平移（空出来的区域透明）。
    Offset {
        /// X 位移，像素。
        dx: f32,
        /// Y 位移，像素。
        dy: f32,
    },
    /// 铺一层纯色（`color` 与 `opacity` 相乘得 alpha）。
    Flood {
        /// 颜色（线性）。
        color: Color4,
        /// 不透明度 `0..=1`。
        opacity: f32,
    },
    /// 与 `in2` 做 Porter-Duff 合成（`in` 是底）。
    Composite {
        /// 算子。
        op: PorterDuff,
    },
    /// 两路按 `over` 叠加（`in` 在底，`in2` 在上；SVG `feMerge` 的两路情形）。
    Merge,
}

/// 一路输入。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterInput {
    /// 图的源位图（SVG `SourceGraphic`）。
    Source,
    /// 上一步的结果（第一步时等同 [`FilterInput::Source`]）。
    Previous,
    /// 第 `i` 步的结果（SVG `result="…"` 引用）。
    Step(usize),
}

/// 一个图步骤：原语 + 主输入 + 可选第二输入。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterStep {
    /// 原语。
    pub primitive: FilterPrimitive,
    /// 主输入（`in`；`Offset` / `Flood` 之外的算子都要它）。
    pub input: FilterInput,
    /// 第二输入（`in2`；只有 `Blend` / `Composite` / `Merge` 用）。
    pub backdrop: Option<FilterInput>,
}

impl FilterStep {
    /// 建一步：输入默认是上一步，无第二输入。
    pub fn new(primitive: FilterPrimitive) -> Self {
        Self {
            primitive,
            input: FilterInput::Previous,
            backdrop: None,
        }
    }

    /// 改主输入。
    pub fn with_input(mut self, input: FilterInput) -> Self {
        self.input = input;
        self
    }

    /// 改第二输入。
    pub fn with_backdrop(mut self, input: FilterInput) -> Self {
        self.backdrop = Some(input);
        self
    }
}

/// 滤镜图：一串步骤，执行到哪一步就取哪一步的结果。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilterGraph {
    steps: Vec<FilterStep>,
}

impl FilterGraph {
    /// 空图（`run` 原样返回源）。
    pub fn new() -> Self {
        Self { steps: Vec::new() }
    }

    /// 追加一步（链式风格）：输入是上一步。
    pub fn push(&mut self, primitive: FilterPrimitive) -> &mut Self {
        self.steps.push(FilterStep::new(primitive));
        self
    }

    /// 追加一整步（要指定输入或第二输入时用）。
    pub fn push_step(&mut self, step: FilterStep) -> &mut Self {
        self.steps.push(step);
        self
    }

    /// 步骤数。
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// 是否空图。
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// 步骤只读视图。
    pub fn steps(&self) -> &[FilterStep] {
        &self.steps
    }

    /// 执行整张图，返回最后一步的位图（空图返回源的副本）。
    ///
    /// 每步都检查输入下标合法与尺寸/布局一致：图写错是**调用方的错**，一律
    /// `Unsupported` 报出来，不静默取源。
    pub fn run(&self, source: &ImageBuffer) -> Result<ImageBuffer> {
        if self.steps.is_empty() {
            return Ok(source.clone());
        }
        let mut results: Vec<ImageBuffer> = Vec::with_capacity(self.steps.len());
        for (index, step) in self.steps.iter().enumerate() {
            let input = self.resolve(step.input, index, source, &results)?.clone();
            let result = match step.primitive {
                FilterPrimitive::GaussianBlur { sigma } => {
                    let mut buf = input;
                    gaussian_blur_sigma(&mut buf, sigma[0], sigma[1])?;
                    buf
                }
                FilterPrimitive::ColorMatrix { kind } => {
                    let mut buf = input;
                    let matrix = kind.to_matrix();
                    crate::adjust::apply_color_matrix(&mut buf, &matrix)?;
                    buf
                }
                FilterPrimitive::Offset { dx, dy } => offset(&input, dx, dy)?,
                FilterPrimitive::Flood { color, opacity } => flood(&input, color, opacity)?,
                FilterPrimitive::Blend { mode, opacity } => {
                    let backdrop = self.backdrop(step, index, source, &results)?;
                    let mut buf = backdrop.clone();
                    blend(&mut buf, &input, &BlendContext::isolated(opacity, mode))?;
                    buf
                }
                FilterPrimitive::Composite { op } => {
                    let backdrop = self.backdrop(step, index, source, &results)?;
                    composite_porter_duff(backdrop, &input, op)?
                }
                FilterPrimitive::Merge => {
                    let backdrop = self.backdrop(step, index, source, &results)?;
                    let mut buf = backdrop.clone();
                    blend(&mut buf, &input, &BlendContext::normal())?;
                    buf
                }
            };
            if result.size() != source.size() || result.desc().layout != source.desc().layout {
                return Err(ImageError::ShapeMismatch {
                    context: "滤镜图: 步骤输出与源不同形",
                    expected: source.desc().samples(),
                    got: result.desc().samples(),
                });
            }
            results.push(result);
        }
        results
            .pop()
            .ok_or(ImageError::Unsupported("滤镜图: 没有步骤结果"))
    }

    /// 执行到第 `index` 步（含）的中间结果——给调用方逐段检查用。
    pub fn run_until(&self, source: &ImageBuffer, index: usize) -> Result<ImageBuffer> {
        if index >= self.steps.len() {
            return Err(ImageError::Unsupported("滤镜图: 步骤下标越界"));
        }
        let mut prefix = FilterGraph::new();
        prefix.steps = self.steps[..=index].to_vec();
        prefix.run(source)
    }

    /// 解析主输入。
    fn resolve<'a>(
        &self,
        input: FilterInput,
        index: usize,
        source: &'a ImageBuffer,
        results: &'a [ImageBuffer],
    ) -> Result<&'a ImageBuffer> {
        match input {
            FilterInput::Source => Ok(source),
            FilterInput::Previous => {
                if index == 0 {
                    Ok(source)
                } else {
                    Ok(&results[index - 1])
                }
            }
            FilterInput::Step(step) => {
                if step < index {
                    Ok(&results[step])
                } else {
                    Err(ImageError::Unsupported(
                        "滤镜图: 引用了尚未求值的步骤（只能是更早的步骤）",
                    ))
                }
            }
        }
    }

    /// 解析第二输入（必须显式给）。
    fn backdrop<'a>(
        &self,
        step: &FilterStep,
        index: usize,
        source: &'a ImageBuffer,
        results: &'a [ImageBuffer],
    ) -> Result<&'a ImageBuffer> {
        match step.backdrop {
            Some(input) => self.resolve(input, index, source, results),
            None => Err(ImageError::Unsupported(
                "滤镜图: 该算子需要第二输入（in2 / backdrop），步骤里没给",
            )),
        }
    }
}

/// 平移：`(x, y)` 取源 `(x - dx, y - dy)` 的双线性值，越界为透明。
fn offset(src: &ImageBuffer, dx: f32, dy: f32) -> Result<ImageBuffer> {
    if !dx.is_finite() || !dy.is_finite() {
        return Err(ImageError::Unsupported("滤镜图位移必须是有限数"));
    }
    let width = src.width() as usize;
    let height = src.height() as usize;
    let channels = src.channels() as usize;
    let mut out = ImageBuffer::new(*src.desc());
    if width == 0 || height == 0 {
        return Ok(out);
    }
    let data = src.data();
    let out_data = out.data_mut();
    for y in 0..height {
        for x in 0..width {
            let sx = x as f32 - dx;
            let sy = y as f32 - dy;
            let at = (y * width + x) * channels;
            if sx < -0.5 || sy < -0.5 || sx > width as f32 - 0.5 || sy > height as f32 - 0.5 {
                continue;
            }
            let x0 = sx.floor();
            let y0 = sy.floor();
            let fx = sx - x0;
            let fy = sy - y0;
            for channel in 0..channels {
                let sample = |ix: f32, iy: f32| -> f32 {
                    if ix < 0.0 || iy < 0.0 || ix > width as f32 - 1.0 || iy > height as f32 - 1.0 {
                        0.0
                    } else {
                        let index = (iy as usize * width + ix as usize) * channels + channel;
                        data[index]
                    }
                };
                let top = sample(x0, y0) * (1.0 - fx) + sample(x0 + 1.0, y0) * fx;
                let bottom = sample(x0, y0 + 1.0) * (1.0 - fx) + sample(x0 + 1.0, y0 + 1.0) * fx;
                out_data[at + channel] = top * (1.0 - fy) + bottom * fy;
            }
        }
    }
    Ok(out)
}

/// 铺一层纯色：整幅填充 `color`，alpha = `color.a × opacity`。
fn flood(src: &ImageBuffer, color: Color4, opacity: f32) -> Result<ImageBuffer> {
    let alpha = (color.a * opacity).clamp(0.0, 1.0);
    let layout = src.desc().layout;
    let desc =
        ImageDesc::new(src.size(), layout, src.desc().depth).with_space(src.desc().color.space);
    let mut out = ImageBuffer::new(desc);
    let channels = layout.channels() as usize;
    let alpha_index = layout.alpha_index();
    let pixel: Vec<f32> = match channels {
        1 => vec![color.r],
        2 => vec![color.r, alpha],
        3 => vec![color.r, color.g, color.b],
        _ => vec![color.r, color.g, color.b, alpha],
    };
    let pixels = src.size().width as usize * src.size().height as usize;
    let data = out.data_mut();
    for index in 0..pixels {
        let at = index * channels;
        data[at..at + channels].copy_from_slice(&pixel);
        if let Some(alpha_index) = alpha_index {
            data[at + alpha_index] = alpha;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ChannelLayout;
    use crate::mode::BitDepth;
    use geom23_contracts::base::Extent2D;

    fn rgba(width: u32, height: u32, pixels: Vec<f32>) -> ImageBuffer {
        let desc = ImageDesc::new(
            Extent2D { width, height },
            ChannelLayout::Rgba,
            BitDepth::F32,
        );
        ImageBuffer::from_pixels(desc, pixels).expect("rgba")
    }

    fn solid(width: u32, height: u32, color: [f32; 4]) -> ImageBuffer {
        let mut pixels = Vec::with_capacity((width * height) as usize * 4);
        for _ in 0..width * height {
            pixels.extend_from_slice(&color);
        }
        rgba(width, height, pixels)
    }

    fn pixel(buffer: &ImageBuffer, index: usize) -> [f32; 4] {
        let px = &buffer.data()[index * 4..index * 4 + 4];
        [px[0], px[1], px[2], px[3]]
    }

    #[test]
    fn empty_graph_returns_the_source() {
        let source = solid(1, 1, [0.2, 0.4, 0.6, 1.0]);
        let out = FilterGraph::new().run(&source).expect("run");
        assert_eq!(out, source);
    }

    #[test]
    fn saturate_zero_turns_the_pixel_gray() {
        let source = solid(1, 1, [1.0, 0.0, 0.0, 1.0]);
        let mut graph = FilterGraph::new();
        graph.push(FilterPrimitive::ColorMatrix {
            kind: ColorMatrixKind::Saturate(0.0),
        });
        let px = pixel(&graph.run(&source).expect("run"), 0);
        // W3C saturate(0)：三通道都等于 0.213·R + 0.715·G + 0.072·B
        let luma = 0.213;
        assert!((px[0] - luma).abs() < 1e-4, "{px:?}");
        assert!((px[1] - luma).abs() < 1e-4, "{px:?}");
        assert!((px[2] - luma).abs() < 1e-4, "{px:?}");
        assert!((px[3] - 1.0).abs() < 1e-6, "{px:?}");
    }

    #[test]
    fn blur_spreads_a_single_bright_pixel() {
        // 3×1：[亮, 0, 0] 高斯之后中间像素不再是 0
        let source = rgba(
            3,
            1,
            vec![1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        );
        let mut graph = FilterGraph::new();
        graph.push(FilterPrimitive::GaussianBlur { sigma: [1.0, 1.0] });
        let out = graph.run(&source).expect("run");
        assert!(out.data()[4] > 0.01, "中间像素应被照亮：{:?}", out.data());
        assert!(out.data()[4] < 1.0);
    }

    #[test]
    fn offset_moves_pixels_and_leaves_transparency() {
        let source = rgba(2, 1, vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let mut graph = FilterGraph::new();
        graph.push(FilterPrimitive::Offset { dx: 1.0, dy: 0.0 });
        let out = graph.run(&source).expect("run");
        assert!(out.data()[3] < 1e-6, "左格空出来应是透明：{:?}", out.data());
        assert!((out.data()[4] - 1.0).abs() < 1e-6, "{:?}", out.data());
    }

    #[test]
    fn flood_paints_the_whole_buffer() {
        let source = solid(2, 1, [0.0, 0.0, 0.0, 1.0]);
        let mut graph = FilterGraph::new();
        graph.push(FilterPrimitive::Flood {
            color: Color4 {
                r: 0.0,
                g: 0.5,
                b: 0.0,
                a: 1.0,
            },
            opacity: 0.4,
        });
        let out = graph.run(&source).expect("run");
        let px = pixel(&out, 1);
        assert!((px[1] - 0.5).abs() < 1e-6, "{px:?}");
        assert!((px[3] - 0.4).abs() < 1e-6, "{px:?}");
    }

    #[test]
    fn blend_needs_a_second_input_and_uses_it() {
        let source = solid(1, 1, [1.0, 0.0, 0.0, 1.0]);
        let mut missing = FilterGraph::new();
        missing.push(FilterPrimitive::Blend {
            mode: PixelBlendMode::Normal,
            opacity: 1.0,
        });
        assert!(matches!(
            missing.run(&source),
            Err(ImageError::Unsupported(_))
        ));

        // 两段式：第 0 步 Flood 当底，第 1 步把源半透明混上去
        let mut graph = FilterGraph::new();
        graph.push(FilterPrimitive::Flood {
            color: Color4 {
                r: 0.0,
                g: 0.0,
                b: 1.0,
                a: 1.0,
            },
            opacity: 1.0,
        });
        graph.push_step(
            FilterStep::new(FilterPrimitive::Blend {
                mode: PixelBlendMode::Normal,
                opacity: 0.5,
            })
            .with_input(FilterInput::Source)
            .with_backdrop(FilterInput::Step(0)),
        );
        let out = graph.run(&source).expect("run");
        let px = pixel(&out, 0);
        // 蓝底 + 50% 红 → 各半
        assert!((px[0] - 0.5).abs() < 1e-5, "{px:?}");
        assert!((px[2] - 0.5).abs() < 1e-5, "{px:?}");
    }

    #[test]
    fn composite_in_keeps_the_source_shape() {
        // 底（源）是半透明蓝；上面铺一整幅不透明红，再按 `in` 合成 →
        // 红只出现在蓝的不透明处，alpha 被蓝的 0.5 裁住。
        let backdrop = solid(1, 1, [0.0, 0.0, 1.0, 0.5]);
        let mut graph = FilterGraph::new();
        graph.push(FilterPrimitive::Flood {
            color: Color4 {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            opacity: 1.0,
        });
        graph.push_step(
            FilterStep::new(FilterPrimitive::Composite { op: PorterDuff::In })
                .with_input(FilterInput::Step(0))
                .with_backdrop(FilterInput::Source),
        );
        let out = graph.run(&backdrop).expect("run");
        let px = pixel(&out, 0);
        assert!((px[0] - 1.0).abs() < 1e-5, "{px:?}");
        assert!((px[3] - 0.5).abs() < 1e-5, "{px:?}");
    }

    #[test]
    fn forward_references_and_bad_indices_are_rejected() {
        let source = solid(1, 1, [1.0, 1.0, 1.0, 1.0]);
        let mut graph = FilterGraph::new();
        graph.push_step(
            FilterStep::new(FilterPrimitive::GaussianBlur { sigma: [0.0, 0.0] })
                .with_input(FilterInput::Step(2)),
        );
        assert!(matches!(
            graph.run(&source),
            Err(ImageError::Unsupported(_))
        ));
        assert!(matches!(
            graph.run_until(&source, 5),
            Err(ImageError::Unsupported(_))
        ));
    }

    #[test]
    fn run_until_exposes_intermediate_results() {
        let source = solid(1, 1, [1.0, 0.0, 0.0, 1.0]);
        let mut graph = FilterGraph::new();
        graph.push(FilterPrimitive::ColorMatrix {
            kind: ColorMatrixKind::Saturate(0.0),
        });
        graph.push(FilterPrimitive::Offset { dx: 0.0, dy: 0.0 });
        let first = graph.run_until(&source, 0).expect("first");
        let px = pixel(&first, 0);
        assert!(px[0] < 0.5, "第一步应已去色：{px:?}");
        assert_eq!(graph.len(), 2);
        assert!(!graph.is_empty());
    }
}
