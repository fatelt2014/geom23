// USD 符合性待核：未过契约 §21 三闸
//! 是什么：软件光栅入口：CPU 兜底通路。
//! 参数和返回：无导出函数；转发 viewport 与光照、网格视图等类型。
//! 一般用法：GPU 不可用或需要确定性输出时走这条。
//! 用在案例：3D 案例 的 CPU 档
//! 方向与符号约定：世界右手系（标准口径 `+Z` 向上，见 `00_doc/00_必读/03_geom23 USD 规范.md` §一）；屏幕 `y` 向下；
//! 深度反向 Z（`1` 近 `0` 远）；世界 CCW 为正面，但屏幕有向面积为正的是背面；
//! 光照只认 [`crate::light::Light`]（本模块**没有**自己的灯类型），`Light::incident` 给的 `L` 指向光源

use geom23_core::math::Viewport;
use geom23_core::math::color::Color;
use geom23_core::math::mat::{Mat3, Mat4};
use geom23_core::math::vec::{Vec3, Vec4};

use crate::light::Light;
use crate::material::texture::Image as TextureImage;

pub mod viewport;

// SDK已补: 新建 soft/viewport.rs，RendererId="geom23"，surface() 返 Some((w,h,px)) —— 以后案例经 Renderers 装配，勿直调 SoftRenderer
pub use viewport::{SOFT_VIEWPORT_ID, SoftViewport};

/// `w` 小于它就当顶点在相机背后（`project`/`draw_line3` 的屏幕换算口径）。
/// 规范：`00_doc/00_必读/03_geom23 USD 规范.md` §27.4（`w ≤ ε`，`ε = 1e-6`）。
/// 注意：网格三角形的近/远裁剪不再用它整块丢弃——`w<=eps` 的顶点仍保留 `clip`
/// 坐标用于求交（见 `clip_near_far`），只有线段/公开投影接口沿用这个下限。
const W_EPSILON: f32 = 1e-6;

/// 背面朝向的剔除策略。
///
/// 屏幕坐标是 **y 向下**（与 DIB / GDI 一致），所以「朝前的三角形」在屏幕空间里是
/// **顺时针（有向面积为负）**。这与「世界空间 CCW 为正面」的直觉相反，因此：
/// 缺省 [`Cull::Back`]（规范 `00_doc/00_必读/03_geom23 USD 规范.md` §27.3：正面 = 世界 CCW，
/// **默认剔背面**；双面由材质 `doubleSided` 单独关掉，见 §8 / §29.2）。
/// 要临时两面都画只能用 [`Cull::None`] 显式覆盖，并同时用画面确认没有把正面剔掉。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cull {
    /// 不剔除，两面都画。深度缓冲保证结果正确。
    None,
    /// 剔除屏幕空间有向面积为正（背面）的三角形，即保留世界空间 CCW 的正面。**缺省档**（§27.3）。
    #[default]
    Back,
    /// 剔除正面（保留屏幕空间有向面积为正的背面），用于看内壁与反面。
    ///
    /// 描边壳（`3d::render::outline` 的 inverted hull）**不要**换成这一档：它的索引在生成时
    /// 已经反向，对壳来说"屏幕 CCW 面"就是原网格的远侧，继续用 [`Cull::Back`] 才能只画那层壳；
    /// 换成 `Front` 会得到给模型套一层实心外壳。口径见 `00_doc/00_必读/03_geom23 USD 规范.md` §27（绕序与朝向）。
    Front,
}

/// 一个可以交给光栅器的顶点：屏幕坐标 + 反向 Z 深度 + 顶点属性，外加未除 `w` 的裁剪坐标。
///
/// `clip` 只在网格通路的近/远平面裁剪与透视校正里用：相机后方或近平面外的顶点
/// `w <= 0`，其屏幕坐标无意义（`x/y/z` 置 0），但裁剪求交仍要靠 `clip` 插值，
/// 所以顶点阶段不丢弃它（规范 `00_doc/00_必读/03_geom23 USD 规范.md` §27.4）。
/// 直接在屏幕空间构造的顶点（[`ScreenVertex::new`]/[`ScreenVertex::with_uv`]）取
/// `w=1`、`clip.z=z`，等价正交投影或无裁剪的屏幕图元。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenVertex {
    /// 屏幕坐标（像素，`0..width`），`x` 向右、`y` 向下，像素中心在 `+0.5`。
    pub x: f32,
    pub y: f32,
    /// 深度，**反向 Z：`1.0` 最近、`0.0` 最远**（与 [`SoftTarget`] 同向）；等于 `clip.z / clip.w`。
    pub z: f32,
    /// 已算好光照的顶点色（8 位 sRGB）。**不是**插值域：见 `lin`。
    pub color: Color,
    /// 线性光颜色（可 **> 1**，不夹取）：光照通路真正拿去插值的那一份。
    ///
    /// 为什么单独一个字段：插值必须发生在线性值上，sRGB 编码只能做一次（在像素阶段）。
    /// 顶点阶段就编 sRGB 再插值是**另一个函数**——球面高光跨三角形时会整段掉下来
    /// （规范 `00_doc/00_必读/03_geom23 USD 规范.md` §27.4「颜色的插值域」；GPU 侧同口径：
    /// `scene.vert` 输出线性 `v_color`、`scene.frag` 逐像素编码）。`None` = 这条图元没有
    /// 光照（线框 / 屏幕空间图元 / 外部直接构造的顶点），沿用 `color` 的 8 位插值口径。
    pub lin: Option<[f32; 3]>,
    /// 贴图坐标（源格式 V 已在导入边界翻好，行 0 在顶）；无贴图时保持 `[0, 0]`。
    pub uv: [f32; 2],
    /// 裁剪空间坐标（`mvp * p`，未做透视除法）。`clip.w` 是透视校正分母；
    /// 反向 Z、深度 `0..1` 下近平面口径 `clip.z <= clip.w`、远平面口径 `clip.z >= 0`
    /// （`00_doc/00_必读/03_geom23 USD 规范.md` §27.4；矩阵见 `core/src/math/projection.rs`）。
    pub clip: Vec4,
}

impl ScreenVertex {
    pub const fn new(x: f32, y: f32, z: f32, color: Color) -> Self {
        Self { x, y, z, color, lin: None, uv: [0.0, 0.0], clip: Vec4::new(0.0, 0.0, z, 1.0) }
    }

    /// 带 UV 构造（贴图通路用）。
    pub const fn with_uv(x: f32, y: f32, z: f32, color: Color, uv: [f32; 2]) -> Self {
        Self { x, y, z, color, lin: None, uv, clip: Vec4::new(0.0, 0.0, z, 1.0) }
    }

    /// 线性光色 → 8 位 sRGB（与像素阶段**同一个**编码内核：`linear_to_srgb8` 查表）。
    ///
    /// 顶点色与像素色都走这一处，平三角形快路径与逐像素路径才不会差一级。
    fn encode_linear(lin: [f32; 3]) -> Color {
        Color::rgba(
            geom23_core::math::color::linear_to_srgb8(lin[0]),
            geom23_core::math::color::linear_to_srgb8(lin[1]),
            geom23_core::math::color::linear_to_srgb8(lin[2]),
            255,
        )
    }

    /// 由裁剪空间坐标做透视除法得到屏幕顶点；`w <= eps` 或 `x/y` 非有限时屏幕值置 0，
    /// 但 `clip` 原样保留（近/远平面求交要用）。
    fn from_clip(clip: Vec4, width: u32, height: u32) -> Self {
        let (x, y, z) = if clip.w > W_EPSILON
            && clip.x.is_finite()
            && clip.y.is_finite()
        {
            let inv_w = 1.0 / clip.w;
            let ndc_x = clip.x * inv_w;
            let ndc_y = clip.y * inv_w;
            (
                (ndc_x * 0.5 + 0.5) * width as f32,
                // 方向与符号约定：NDC `+Y` 向上、屏幕行号向下，所以这里减号只出现一次；全仓投影/屏幕换算只有本函数一份。
                (0.5 - ndc_y * 0.5) * height as f32,
                // 方向与符号约定：反向 Z，`clip.z / w` 直接当深度（近 = 1），不取反。
                (clip.z * inv_w).clamp(0.0, 1.0),
            )
        } else {
            (0.0, 0.0, 0.0)
        };
        Self { x, y, z, color: Color::WHITE, lin: None, uv: [0.0, 0.0], clip }
    }
}

/// 一帧的光栅统计。
///
/// 这三项是「便宜且能定位问题」的三个数：提交了多少、剔掉了多少、真正写了多少像素。
/// 想再加计数器时先问「它会让哪一类 bug 变得可观测」，答不上来就别加。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoftStats {
    /// 送进光栅器的三角形数（含被剔除的）。
    pub triangles: u64,
    /// 因朝向/退化被丢弃的三角形数。
    pub culled: u64,
    /// 通过深度测试并写入的像素数。
    pub pixels: u64,
    /// 本帧真正做了投影/着色的**顶点次数**（不是顶点表长度）。
    ///
    /// 为什么值得单列一个数：簇级命令流最容易出的不是画面错，而是「每条命令都把整张
    /// 顶点表算一遍」——1628 簇 × 25 万顶点就是数亿次，画面还完全正确，只有这个数会喊。
    /// 它应当收敛到「被命令引用到的顶点数」，而不是「命令数 × 表长」。
    pub vertices: u64,
}

/// 一块 CPU 像素缓冲 + 深度缓冲。
///
/// **深度约定是 reverse-Z：`0.0` 是最远、`1.0` 是最近**，与 `render::Camera` 的
/// `Perspective`（`camera.rs` 的 `near.z > far.z` 断言就是这条约定）一致。
/// 一旦反向，遮挡会变成「远处的面盖住近处的面」——球体看不出来（球是对称的），
/// 但地面网格会透过球体画在球面上，所以这条必须与 `Camera` 同向，不能各写一套。
///
/// 两个 `Vec` 的容量在 [`SoftTarget::resize`] 里复用：窗口拖动时尺寸每帧都在变，
/// 每帧重建缓冲会让「稳态零分配」无从谈起。
#[derive(Clone, Debug)]
pub struct SoftTarget {
    width: u32,
    height: u32,
    color: Vec<u32>,
    depth: Vec<f32>,
}

impl SoftTarget {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            color: vec![0xFF00_0000; (w as usize) * (h as usize)],
            depth: vec![0.0; (w as usize) * (h as usize)],
        }
    }

    /// 改尺寸。**复用已有容量**：`clear()` + `resize()` 是每帧都会走的路。
    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        self.width = w;
        self.height = h;
        let len = (w as usize) * (h as usize);
        self.color.clear();
        self.color.resize(len, 0xFF00_0000);
        self.depth.clear();
        self.depth.resize(len, 0.0);
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// 深度缓冲（reverse-Z：`0.0` 最远、`1.0` 最近），行优先、自上而下，与 [`Self::width`] × [`Self::height`] 同序。
    ///
    /// 给「拿上一帧深度建 Hi-Z 做遮挡剔除」用（`3D::culling::Hiz` 吃的是**远者为大**的口径，
    /// 调用方要传 `1 − z`）；渲染器内部只读，别拿它当第二份深度源。
    pub fn depth(&self) -> &[f32] {
        &self.depth
    }

    /// 像素缓冲，`0xAARRGGBB`，行优先，**自上而下**（第 0 行是屏幕顶行）。
    /// 把当前缓冲写成 P6 PPM：`P6\n<宽> <高>\n255\n` + 每像素 RGB 三字节。
    ///
    /// 给「无 GPU 也要留画面证据」的场景用（CI、远程桌面、案例的截图钩子）：PPM 是零依赖的
    /// 位图格式，任何解码器都读得懂，也不会为了存一张图把编码器拖进依赖树。
    pub fn write_ppm(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        use std::io::Write;
        let mut out = std::io::BufWriter::new(std::fs::File::create(path.as_ref())?);
        write!(out, "P6\n{} {}\n255\n", self.width, self.height)?;
        for &p in &self.color {
            out.write_all(&[
                ((p >> 16) & 0xFF) as u8,
                ((p >> 8) & 0xFF) as u8,
                (p & 0xFF) as u8,
            ])?;
        }
        out.flush()
    }

    /// 有多少像素的三个通道都落在 `color` 的容差内（**开区间**：通道差 `< tolerance` 才算）。
    ///
    /// 用于「没有肉眼也要断言画面里确实有这块颜色」：描边像素数、纯色底、高亮行都靠它数。
    /// 容差取开区间是为了让「±1」的边界抖动不至于把 0 容差悄悄变成 3 容差；
    /// `tolerance = 0` 表示永不计入，调用方想要「完全相等」也说得清。
    ///
    /// 容差是**验收口径**，所以不给默认值——由调用方写明，跨轮次才可比。
    pub fn count_near(&self, color: Color, tolerance: u8) -> usize {
        let (wr, wg, wb) = (color.r as i32, color.g as i32, color.b as i32);
        let tol = tolerance as i32;
        self.color
            .iter()
            .filter(|p| {
                let r = ((*p >> 16) & 0xFF) as i32;
                let g = ((*p >> 8) & 0xFF) as i32;
                let b = (*p & 0xFF) as i32;
                (r - wr).abs() < tol && (g - wg).abs() < tol && (b - wb).abs() < tol
            })
            .count()
    }

    pub fn pixels(&self) -> &[u32] {
        &self.color
    }

    /// 可变像素缓冲（`0xAARRGGBB`）。给「已经算好一张图、只想按 over 贴上去」的通路用：
    /// 走三角形管线要按像素做插值/深度/裁剪，一整屏 UI 就是几千万次逐像素调用，
    /// 而 UI 本来就该在 CPU 上直接合成（见 `01_geom23_sdk/ui/overlay`）。
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.color
    }

    /// 把半开区间 `[x0,x1) × [y0,y1)` 填成一个颜色（越界自动裁掉，不 panic）。
    ///
    /// 逐行 `fill` 而不是逐像素写：光追贴屏一次要铺四千块，逐像素写就是把
    /// 色缓冲摸四百万遍，缓存全打散。
    pub fn fill_rect(&mut self, color: Color, x0: u32, y0: u32, x1: u32, y1: u32) {
        let packed = pack(color);
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for y in y0..y1 {
            let row = (y as usize) * (self.width as usize) + x0 as usize;
            let end = (y as usize) * (self.width as usize) + x1 as usize;
            if let Some(slice) = self.color.get_mut(row..end) {
                slice.fill(packed);
            }
        }
    }

    /// 把颜色清成 `color`，深度清成「最远」（0.0，见 [`SoftTarget`] 的深度约定）。
    pub fn clear(&mut self, color: Color) {
        let packed = pack(color);
        self.color.fill(packed);
        self.depth.fill(0.0);
    }

    /// 只清深度（颜色缓冲留给调用方整屏覆写）。
    ///
    /// 给「背景会把每个像素都写一遍」的调用方用：一帧省一次整缓冲写，
    /// 2560×1600 上实测约 0.45 ms。**调用方必须先确认自己真的写满整屏**，
    /// 否则会看到上一帧的残留。
    pub fn clear_depth(&mut self) {
        self.depth.fill(0.0);
    }

    /// 是什么：按**线性下标**写一个像素（`index = y * width + x`）。
    /// 参数：`index` 越界时静默丢弃（天空填充与像素回写都用它，越界不该 panic）。
    /// 返回：无。
    /// 用在哪：`sky::fill_soft` 的天空填充、以及任何「按索引批量写色」的通路。
    pub fn write_color(&mut self, index: usize, color: Color) {
        if let Some(slot) = self.color.get_mut(index) {
            *slot = pack(color);
        }
    }

    /// 读一个像素（取不到返回 `None`，不 panic——窗口尺寸变化时坐标可能越界）。
    pub fn pixel(&self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize) * (self.width as usize) + (x as usize);
        self.color.get(index).copied()
    }
}

/// 要被画的一份网格（借用调用方的数组，不复制）。
///
/// `positions` / `normals` 是逐顶点的世界空间（或对象空间，由 `model` 决定）坐标，
/// `indices` 是三角形列表（每 3 个一组）。与 3D 的 `Mesh` 类型解耦：本层不认识半边结构，
/// 案例/工具层负责把网格摊平成这两个数组（摊平只做一次，别每帧做）。
#[derive(Clone, Copy, Debug)]
pub struct MeshView<'a> {
    pub positions: &'a [[f32; 3]],
    pub normals: &'a [[f32; 3]],
    pub indices: &'a [u32],
    /// 逐顶点 UV（`uv0`）；空切片 = 没有 UV（贴图通路按 `[0, 0]` 采样）。
    pub uvs: &'a [[f32; 2]],
    /// 几何版本号（deepseek发现问题-20261215：问题 17）。
    ///
    /// `0` = **未知/可变**：下游任何跨帧缓存都必须按内容重算，不许拿指针或首末顶点当「没变」的证据；
    /// `>0` = 提供方保证「这一版里这三组数组没被原地改过」，每次改动换一个新值。
    ///
    /// 为什么单独要一个号：原地改 `Vec` 里的数值，指针与长度都不变，只看这两样永远看不出变化。
    pub rev: u64,
}

impl<'a> MeshView<'a> {
    pub const fn new(
        positions: &'a [[f32; 3]],
        normals: &'a [[f32; 3]],
        indices: &'a [u32],
    ) -> Self {
        Self {
            positions,
            normals,
            indices,
            uvs: &[],
            rev: 0,
        }
    }

    /// 带上逐顶点 UV（贴图通路用）。
    pub const fn with_uvs(mut self, uvs: &'a [[f32; 2]]) -> Self {
        self.uvs = uvs;
        self
    }

    /// 带上几何版本号（`rev > 0` 才能被下游缓存；`0` 等于「不知道」，按可变处理）。
    pub const fn with_rev(mut self, rev: u64) -> Self {
        self.rev = rev;
        self
    }

    /// 顶点数（`positions` / `normals` 应等长；不等的部分按下标取不到就跳过）。
    pub fn vertex_count(&self) -> usize {
        self.positions.len().min(self.normals.len())
    }

    /// 三角形数。
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// CPU 光栅器：一块 [`SoftTarget`] + 一帧统计。
#[derive(Clone, Debug)]
pub struct SoftRenderer {
    target: SoftTarget,
    stats: SoftStats,
    cull: Cull,
    depth_write: bool,
    /// 眼睛位置（世界空间）。Cook-Torrance 的 `v` 由它算，不设就按「沿 +Z 远处正对着看」。
    eye: Vec3,
    /// 一帧三角形清单的暂存（跨调用复用，稳态零分配）。
    ///
    /// 为什么留成字段：一份 10 万三角形的网格每帧要收集三遍（地面 + 覆盖层），
    /// 每次现 `Vec::with_capacity` 就是几十 MB 的分配/释放，光分配本身就能吃掉十几毫秒。
    tris: Vec<Tri>,
    /// 行带并行用的线程数（`1` = 串行）。`0` 表示「按逻辑核数自动」。
    ///
    /// 这是**参数**不是常量：核数、超线程、后台占用都会让最优值不同，
    /// 调它不需要改代码——[`SoftRenderer::set_threads`] 或环境变量 `GEOM23_SOFT_THREADS`。
    threads: usize,
    /// 天空环境光的**方向色**（天顶, 地平），`None` = 单一标量环境光（旧口径）。
    /// 只当**色调**用：亮度仍由灯表里的 `DomeLight` 决定，所以开与不开平均亮度一致。
    sky_tint: Option<([f32; 3], [f32; 3])>,
    /// 行带装箱：第 `b` 条只列「覆盖到第 `b` 带」的三角形下标（跨调用复用）。
    ///
    /// 为什么装箱而不是每带扫全表：地面网格是十万个**小**三角形，扫全表会把
    /// 「三角形逐条开支」乘以线程数——实测 16 线程不装箱比单线程还慢 5 倍。
    bins: Vec<Vec<u32>>,
    /// 顶点缓存：本帧每个顶点变换/着色后的屏幕顶点（跨调用复用，稳态零分配）。
    ///
    /// 为什么留成字段：一个顶点被 6 个三角形共用，逐三角形重算是 6 倍冗余；
    /// 逐顶点算一次既省 6 倍顶点运算，也让顶点阶段能整段并行。
    verts: Vec<ScreenVertex>,
    /// 与 `verts` 一一对应：该顶点是否投影成功（在相机前面）。
    vert_ok: Vec<bool>,
    /// 与 `verts` 一一对应：该槽位是**哪一代**算的（问题 14 的顶点复用账本）。
    ///
    /// 变换参数（模型矩阵、材质、灯）一变就换一代，旧代槽位视为脏；同一帧里再画同一份
    /// 顶点表、同一套变换，只补算还没算过的顶点——簇级命令流（1628 簇 × 25 万顶点）
    /// 由此从「每簇全表投影」掉到「全表投影一次」。
    vert_epoch: Vec<u32>,
    /// 当前代（每帧、每次参数变更 +1；`u32` 回绕时靠等值比较，不靠大小）。
    epoch: u32,
    /// 当前代对应的变换指纹：顶点表地址 + 表长 + 变换/材质/灯的摘要。
    epoch_key: Option<(usize, usize, u64)>,
    /// 本次命令真正要算的顶点号（跨调用复用，稳态零分配）。
    todo: Vec<u32>,
}

/// 环境变量：软光栅行带并行的线程数（`1` = 串行，不设 = 自动取逻辑核数）。
pub const SOFT_THREADS_ENV: &str = "GEOM23_SOFT_THREADS";

/// `vert_epoch` 的「这一槽从没算过」哨兵。`epoch` 永远不会取到它（`new_epoch` 会跳开）。
const NEVER: u32 = u32::MAX;

/// 环境变量：一条线程至少要摊到多少（包围盒）像素才值得起——不足就减少线程数。
pub const SOFT_PX_PER_THREAD_ENV: &str = "GEOM23_SOFT_PX_PER_THREAD";

/// 高度少于这么多行也走串行：带太薄，切出来的收益不抵开销。
const PARALLEL_MIN_ROWS: usize = 64;
/// 顶点数少于这个值就不给顶点阶段起线程（小网格一个线程算完更划算）。
const PARALLEL_MIN_VERTS: usize = 2048;
/// 行带高度（行）的默认值。
///
/// 定成 32 行（不是「屏高 ÷ 线程数」）有两个理由：①负载不均时带越细越接近均分，
/// 一个只盖住下半屏的地面不会让上半屏那几条线程整帧空转；②带与带之间没有依赖，
/// 分配方式只是「第 `i` 带归第 `i % 线程数` 条线程」，不需要锁也不需要原子计数。
/// 可被 [`SOFT_BAND_ROWS_ENV`] 覆盖。
const DEFAULT_BAND_ROWS: usize = 32;

/// 环境变量：行带高度（行）。带越细越平衡，但「每带 × 每三角形」的登记开支越高。
pub const SOFT_BAND_ROWS_ENV: &str = "GEOM23_SOFT_BAND_ROWS";

/// 读一次 [`SOFT_BAND_ROWS_ENV`] 并缓存（环境变量只在启动时读，不每帧读）。
fn band_rows() -> usize {
    use std::sync::OnceLock;
    static CACHE: OnceLock<usize> = OnceLock::new();
    *CACHE.get_or_init(|| {
        std::env::var(SOFT_BAND_ROWS_ENV)
            .ok()
            .and_then(|t| t.trim().parse::<usize>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(DEFAULT_BAND_ROWS)
    })
}

/// 每线程最少摊到的像素数（默认值，可被 [`SOFT_PX_PER_THREAD_ENV`] 覆盖）。
///
/// 来源：本机实测 `std::thread::scope` 起一条线程约 0.1 ms（Defender 在挂钩子）。
/// 取 120 k 时整窗负载会摊到全部逻辑核（16 条），实测反而最慢：2560×1600 整窗
/// 8 线程 3.38 ms、16 线程 4.35–4.6 ms——多出的线程只贡献启动开销和更碎的缓存访问。
/// 所以默认值抬到 240 k，让 2.3 M 像素这一档正好落在 8 条线程上。
const DEFAULT_PX_PER_THREAD: u64 = 240_000;

/// 读一次 [`SOFT_PX_PER_THREAD_ENV`] 并缓存（环境变量只在启动时读，不每帧读）。
fn px_per_thread() -> u64 {
    use std::sync::OnceLock;
    static CACHE: OnceLock<u64> = OnceLock::new();
    *CACHE.get_or_init(|| {
        std::env::var(SOFT_PX_PER_THREAD_ENV)
            .ok()
            .and_then(|t| t.trim().parse::<u64>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(DEFAULT_PX_PER_THREAD)
    })
}

/// 线程数：显式设过就用设的，否则读环境变量，再否则取**物理核数**（逻辑核数的一半）。
///
/// 为什么不用逻辑核数：填充是内存密集的，SMT 兄弟线程抢同一份执行单元和缓存，
/// 实测反而更慢——8 核 16 线程本机、1464×1600 裁块档：8 线程 3.4–3.8 ms、
/// 16 线程 4.3–4.7 ms。按「逻辑核数一半」估物理核，对没有 SMT 的机器是保守的
/// （少用几条线程），对有的机器正好；要覆盖就设 `GEOM23_SOFT_THREADS`。
fn resolve_threads(explicit: usize) -> usize {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    // 物理核估计：>2 个逻辑核时按一半算（SMT 的机器占绝大多数），至少 1 条。
    let physical = if cores > 2 { cores / 2 } else { cores };
    if explicit > 0 {
        return explicit.min(cores.max(1));
    }
    match std::env::var(SOFT_THREADS_ENV) {
        // `1` 是明确要串行，不能再被 `max(1)` 抬上去；`0`/空 = 自动。
        Ok(text) => match text.trim().parse::<usize>() {
            Ok(0) | Err(_) => physical,
            Ok(n) => n.min(cores.max(1)),
        },
        Err(_) => physical,
    }
}

impl SoftRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            target: SoftTarget::new(width, height),
            stats: SoftStats::default(),
            cull: Cull::default(),
            depth_write: true,
            eye: Vec3::new(0.0, 0.0, 1.0e3),
            tris: Vec::new(),
            threads: resolve_threads(0),
            sky_tint: None,
            bins: Vec::new(),
            verts: Vec::new(),
            vert_ok: Vec::new(),
            vert_epoch: Vec::new(),
            epoch: 0,
            epoch_key: None,
            todo: Vec::new(),
        }
    }

    /// 设行带并行的线程数（`0` = 自动、`1` = 串行）。调用点：案例的档位切换 / 调参面板。
    pub fn set_threads(&mut self, threads: usize) {
        self.threads = resolve_threads(threads);
    }

    /// 当前线程数（`1` 表示串行）。
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// 设眼睛位置（世界空间）。案例每帧从相机给一次，`v` 才与光追档同向。
    /// 是什么：给环境光一个**方向色**（天顶色 / 地平色，线性 RGB）。
    /// 参数：两色取自 `scene.sky`（`sky::SkyLight` 写的同一份，不许自己造）；`None` 退回单标量。
    /// 返回：无。
    /// 用在哪：装配点在 `begin_frame` 之后按场景天空设一次；每个法线按 `n.z` 在两色间插值。
    /// 公式：`tint(n) = lerp(horizon, zenith, 0.5 + 0.5 n.z)`，按 Rec.709 亮度归一到 1，再乘 `Dome` 辐照度。
    pub fn set_sky_tint(&mut self, tint: Option<([f32; 3], [f32; 3])>) {
        self.sky_tint = tint.map(|(z, h)| (sanitize_rgb(z), sanitize_rgb(h)));
    }

    pub fn set_eye(&mut self, eye: Vec3) {
        if eye.is_finite() {
            self.eye = eye;
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.target.resize(width, height);
    }

    pub fn target(&self) -> &SoftTarget {
        &self.target
    }

    /// 可变目标。给「已经算好整屏颜色、只想把像素砸进去」的路径用（案例层的光追贴屏）：
    /// 走一遍三角形管线要按像素做插值/深度/裁剪，一张 2560×1600 的贴片就是几千万次
    /// 逐像素调用，几十毫秒全耗在管线上；直接写色缓冲是同一个结果的零头。
    pub fn target_mut(&mut self) -> &mut SoftTarget {
        &mut self.target
    }

    pub fn set_cull(&mut self, cull: Cull) {
        self.cull = cull;
    }

    pub fn cull(&self) -> Cull {
        self.cull
    }

    /// 深度写入开关（默认开）。描边壳要关掉它：描边只「贴在画面最前面」，
    /// 不参与后续遮挡判断，否则描边会把壳里的东西挡掉。
    pub fn set_depth_write(&mut self, write: bool) {
        self.depth_write = write;
    }

    /// 清深度缓冲但保留颜色：给「置顶叠加层」（如把手）重新打开深度测试用
    /// （反向 Z 的最远值 = `0.0`，与 `begin_frame` 的清法相同）。
    pub fn clear_depth(&mut self) {
        self.target.depth.fill(0.0);
    }

    pub fn stats(&self) -> SoftStats {
        self.stats
    }

    /// 开新的一帧：清屏 + 统计归零。统计是**每帧**的，不是累计的（累计会让人以为一帧画了十万个三角形）。
    pub fn begin_frame(&mut self, clear: Color) {
        self.clear_buffers(Some(clear));
        self.stats = SoftStats::default();
        self.new_epoch();
    }

    /// 开新的一帧，但**不清颜色**（深度照清）。
    ///
    /// 只给「背景/天空会把整屏每个像素都写一遍」的场景用——那种情况下清屏色一个像素都留不下，
    /// 却要实打实写一遍 4.1M 像素（2560×1600 实测约 0.45 ms）。**调用方必须自行保证写满整屏**，
    /// 写不满就会看到上一帧残留（04 案例用 `inverse_view_projection` 是否可用作前置条件）。
    pub fn begin_frame_keep_color(&mut self) {
        self.clear_buffers(None);
        self.stats = SoftStats::default();
        self.new_epoch();
    }

    /// 换一代：`verts` 里所有槽位作废，下一份网格从零算（问题 14，见 `vert_epoch`）。
    fn new_epoch(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        // 跳过哨兵值，保证「`vert_epoch` 等于当前代」永远只代表「这一代真的算过」。
        if self.epoch == NEVER {
            self.epoch = 1;
        }
        self.epoch_key = None;
    }

    /// 清色 + 清深度（`color = None` 只清深度），**按行带并行**。
    ///
    /// 为什么值得为一次 `memset` 起线程：这两块缓冲在 2560×1600 上是 16 MB 写
    /// （彩色 6.6 MB + 深度 6.6 MB，裁块后 1.65 M 像素），单线程 memset 要 0.9–1.2 ms，
    /// 而这一帧的**光栅总额**才 4 ms——清屏占了四分之一。行带互不重叠，
    /// 各线程只碰自己的连续行，结果与串行逐字节相同。
    fn clear_buffers(&mut self, color: Option<Color>) {
        let w = self.target.width as usize;
        let h = self.target.height as usize;
        if w == 0 || h == 0 {
            return;
        }
        let packed = color.map(pack);
        let threads = self.threads.max(1);
        // 每线程至少 128 行：比这更细，线程启动（本机约 0.1 ms/条）比 memset 本身贵。
        let rows = (h.div_ceil(threads)).max(128).min(h);
        let bands = h.div_ceil(rows);
        if threads < 2 || bands < 2 {
            clear_band(&mut self.target.color, &mut self.target.depth, packed);
            return;
        }
        let mut colors = self.target.color.chunks_mut(rows * w);
        let mut depths = self.target.depth.chunks_mut(rows * w);
        std::thread::scope(|scope| {
            for _ in 0..bands {
                let (Some(col), Some(dep)) = (colors.next(), depths.next()) else {
                    break;
                };
                scope.spawn(move || clear_band(col, dep, packed));
            }
        });
    }

    /// 画一份网格，单灯（`draw_mesh_lit(.., &[light], ..)` 的短写）。
    pub fn draw_mesh(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        view_projection: &Mat4,
        light: Light,
        base: Color,
    ) {
        self.draw_mesh_lit(mesh, model, view_projection, &[light], base);
    }

    /// 画一份网格，多灯叠加：`model` 是对象到世界，`view_projection` 是世界到裁剪空间。
    ///
    /// 光照按顶点算（Gouraud）：法线用 `transpose(inverse(3×3))`（`Mat3::normal_matrix`）变换，
    /// 非等比缩放也是对的。
    /// 逐通道叠加：`base * (环境项 + Σ Light::diffuse_irradiance)`。
    /// 环境项只来自灯表里的 `Light::Dome`（USD `DomeLight`，§10.4），不再有场景级标量 `ambient`。
    ///
    /// 灯是 [`crate::light::Light`] 而不是本模块自造的平行光：点光 / 聚光 / 面光都要知道
    /// **被照的那个点**才能算衰减，所以着色时把顶点世界坐标一路递到 `Light::incident`。
    pub fn draw_mesh_lit(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        view_projection: &Mat4,
        lights: &[Light],
        base: Color,
    ) {
        // `Surface::default()` = 完全粗糙的电介质，着色结果与旧式逐位一致。
        self.draw_mesh_surface(
            mesh,
            model,
            view_projection,
            lights,
            base,
            crate::pipeline::SurfaceParams::default(),
        );
    }

    /// 画一份网格，**带表面反射参数**（金属度/粗糙度真的参与计算）。
    ///
    /// 逐通道公式与 GPU 视口（`shader/scene.vert.spv`，源码见 `gen_spirv.py`）、
    /// 光追（`integrator.rs` 的积分器）**同一条口径**——都只调 `geom23_render::pbr`：
    ///
    /// ```text
    /// f_r    = f_d + f_s                                  // brdf.rs，全库唯一实现
    /// f_d    = (1 − F_avg)(1 − m) · diffuse_color / π
    /// f_s    = F · D · G / (4(n·l)(n·v))，F = F_0 + (1 − F_0)(1 − v·h)⁵
    /// F_0    = 0.04 + (diffuse_color − 0.04) · m                 // 金属高光带基色
    /// 直接光 = f_r × E（E 已含 n·l 与衰减，π 在 f_d 里，不再除）
    /// 环境项 = diffuse_color·(1 − m)·E_amb + F_0·E_amb           // 漫反射那份金属为 0
    /// out    = 环境项 + Σ 直接光
    /// ```
    ///
    /// 两点约定：①光栅没有弹射支路，金属的环境反射由 `F_0·E_amb` 兜底（有环境贴图后换成
    /// `Irradiance(reflect)` 采样，签名不变）；②`m = 0` 时 \(F_0 = 0.04\)，整条公式退化为
    /// 「Lambert + 4% 菲涅耳镜面」——这就是旧式漫反射画面多出来的那 4% 高光，不是另加的亮度。
    pub fn draw_mesh_surface(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        view_projection: &Mat4,
        lights: &[Light],
        base: Color,
        surface: crate::pipeline::SurfaceParams,
    ) {
        // sdk · Mat4::mul_vec4(&self, v: Vec4) -> Vec4｜来源 01_geom23_sdk/core/src/math/mat.rs
        //   列主序右乘（`mvp * p`）；本模块「世界 → 裁剪」只走这一条，不另写一套矩阵乘法。
        let mvp = *view_projection * *model;
        // sdk · Mat3::normal_matrix(m: &Mat4) -> Mat3｜来源 01_geom23_sdk/core/src/math/mat.rs
        //   deepseek发现问题-20161215：问题 3，旧版直接取左上 3×3 当法线矩阵，只对等比缩放
        //   成立——非等比缩放（如 `scale(1, 2, 1)`）时法线会被拉向长轴，光照整片偏；
        //   解决方案：改用 `transpose(inverse(3×3))`，与 GPU 推送的 `nmat` 三行同一条定义。
        let normal_matrix = Mat3::normal_matrix(model);
        // 顶点阶段一次、三角形阶段一次，两段都收在下面两个私有方法里：
        // **光栅只有一份**，模式之间差的只是 `shade` 这个闭包（光照模式走 `shade_surface_linear`，
        // 纹理模式直接给基色），不抄第二套半空间填充。
        let sky_tint = self.sky_tint;
        let eye = self.eye;
        // 双面（USD `doubleSided`，规范 §8 / §27.3 / §29.2）：**不剔背面 + 按 `n·(eye − p) < 0`
        // 翻法线**，不是「画两遍」。剔除是材质口径，所以在这件网格上临时覆盖，画完立刻还回去
        // ——否则一件双面材质会把它后面所有件都变成两面全画。
        let two_sided = surface.double_sided;
        let prev_cull = self.cull;
        if two_sided {
            self.cull = Cull::None;
        }
        self.transform_vertices(
            mesh,
            model,
            &mvp,
            base,
            Some(&normal_matrix),
            |normal, at| {
                // 顶点世界坐标 `at` 必须一起递给着色：点光 / 聚光 / 面光的衰减只在「哪个点」上才有定义。
                let to_eye = eye - *at;
                // 背面朝观察者时翻法线（§27.3 末条）：`dot < 0` = 法线与视线相反。
                let n = if two_sided && normal.dot(to_eye) < 0.0 {
                    -*normal
                } else {
                    *normal
                };
                shade_surface_linear(base, sky_tint, lights, n, *at, to_eye, surface)
            },
        );
        self.rasterize_mesh(mesh, None);
        self.cull = prev_cull;
    }

    /// 画一份网格，**纹理模式**：只把基色铺上去（不吃灯、不吃环境光、不吃阴影）。
    ///
    /// 这就是 `GEOM23_MODES` 里 `tex` 那条的基准图：「这个物体是什么颜色」。
    /// 与光照模式共用同一条半空间光栅与同一条深度测试，差别只有一处——顶点阶段不算法线、
    /// 不算观察方向、不进灯循环，颜色就是 `base`。所以它不仅结果更「素」，也确实更便宜。
    pub fn draw_mesh_unlit(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        view_projection: &Mat4,
        base: Color,
    ) {
        let mvp = *view_projection * *model;
        // `normal_matrix = None` → 顶点阶段跳过法线变换与观察方向（那两个量只对光照有用）。
        // 基色按线性进（`from_srgb8`）：插值域与光照通路同一条，三顶点同色时仍走平三角形快路径。
        let lin = geom23_core::math::color::Rgba::from_srgb8(base);
        let base_lin = [lin.r, lin.g, lin.b];
        self.transform_vertices(mesh, model, &mvp, base, None, |_, _| base_lin);
        self.rasterize_mesh(mesh, None);
    }

    /// 画一份**带基色贴图**的网格，光照口径同 [`Self::draw_mesh_surface`]。
    ///
    /// 软光栅是 Gouraud（逐顶点光照）：顶点阶段按白基色算光照（线性、可 > 1），像素阶段
    /// 采样 `texture(uv) × tint`（`tint` 为线性 RGB 的材质基色因子），**两步都在线性空间相乘**，
    /// 最后编一次 sRGB——不是「先编 sRGB 再乘」。
    /// 颜色与 UV 都做透视校正（`attr/w` 与 `1/w` 屏幕插值后相除，见 [`fill_band`]）；
    /// 正交投影 `w` 恒定，校正退化为屏幕重心线性插值。
    pub fn draw_mesh_surface_textured(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        view_projection: &Mat4,
        lights: &[Light],
        tint: [f32; 3],
        surface: crate::pipeline::SurfaceParams,
        texture: &TextureImage,
    ) {
        let mvp = *view_projection * *model;
        let normal_matrix = Mat3::normal_matrix(model);
        let sky_tint = self.sky_tint;
        let eye = self.eye;
        let white = Color::rgba(255, 255, 255, 255);
        self.transform_vertices(
            mesh,
            model,
            &mvp,
            white,
            Some(&normal_matrix),
            |normal, at| {
                shade_surface_linear(white, sky_tint, lights, *normal, *at, eye - *at, surface)
            },
        );
        let paint = TexPaint { image: texture, tint, modulate: true };
        self.rasterize_mesh(mesh, Some(paint));
    }

    /// 画一份**带基色贴图**的网格，无光照（`tex` 模式）：像素 = `texture(uv) × tint`（线性乘积后编 sRGB）。
    pub fn draw_mesh_unlit_textured(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        view_projection: &Mat4,
        tint: [f32; 3],
        texture: &TextureImage,
    ) {
        let mvp = *view_projection * *model;
        let white = Color::rgba(255, 255, 255, 255);
        // 顶点只带「白光照」的线性值（= 1），像素 = `texture × tint × 1`，编一次 sRGB。
        self.transform_vertices(mesh, model, &mvp, white, None, |_, _| [1.0, 1.0, 1.0]);
        let paint = TexPaint { image: texture, tint, modulate: false };
        self.rasterize_mesh(mesh, Some(paint));
    }

    /// 顶点阶段：把每个顶点投到屏幕并算好颜色，结果进 `self.verts` / `self.vert_ok`。
    ///
    /// 为什么单独成段：一个顶点平均被 6 个三角形共用，逐三角形重算就是 6 倍冗余；
    /// 案例里 5 个球 × 10 万三角 = 150 万次顶点运算，而顶点本身只有 25 万个。
    /// 这一段还能整段并行：每个线程只写自己那段槽位。
    ///
    /// `normal_matrix` 是 `None` 时这条模式**不吃灯**（纹理模式）：法线变换与观察方向都省掉，
    /// `shade` 收到的是两个零向量，通常直接返回基色的线性值。
    ///
    /// `shade` 返回**线性光色**（可 > 1）：顶点阶段只负责算，不编码——编码在像素阶段做一次
    /// （`fill_band`），这是 `lin` 字段存在的理由，也是 GPU 片元那一段的同口径。
    fn transform_vertices<F>(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        mvp: &Mat4,
        base: Color,
        normal_matrix: Option<&Mat3>,
        shade: F,
    ) where
        F: Fn(&Vec3, &Vec3) -> [f32; 3] + Sync,
    {
        let vertex_count = mesh.vertex_count();
        let (width, height) = (self.target.width, self.target.height);

        // ── 问题 14：只算「这条命令真的引用到、且这一代还没算过」的顶点 ──
        //
        // 旧实现的毛病不是「逐顶点算」而是「按顶点表算」：`index_span` 只切索引区间、整张
        // 顶点表原样带过来，于是 1628 条簇命令每条都把 25 万顶点全投影一遍（数亿次）。
        // 现在按索引收「待算清单」，同一帧同一份表 + 同一套变换只补差额。
        // 变换指纹含顶点表地址/长度与模型、材质基色：任一变了就换一代，旧槽位一律当脏。
        let key = (mesh.positions.as_ptr() as usize, vertex_count, {
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            let mut feed = |x: u64| {
                h ^= x;
                h = h.wrapping_mul(0x100_0000_01b3);
            };
            for row in mvp.cols.iter().chain(model.cols.iter()) {
                for v in row.iter() {
                    feed(u64::from(v.to_bits()));
                }
            }
            feed(u64::from(u32::from_be_bytes([base.r, base.g, base.b, base.a])));
            feed(if normal_matrix.is_some() { 1 } else { 0 });
            feed(mesh.uvs.as_ptr() as usize as u64);
            feed(mesh.uvs.len() as u64);
            h
        });
        if self.epoch_key != Some(key) {
            self.new_epoch();
            self.epoch_key = Some(key);
        }

        // 槽位不够就补齐（新槽位一律标 `NEVER`，不许被当成「本代已算」）：
        // 注意这里**不能** `clear()`——复用靠的正是上一份命令算好的值还留在槽里。
        if self.verts.len() < vertex_count {
            self.verts
                .resize(vertex_count, ScreenVertex::new(0.0, 0.0, 0.0, base));
            self.vert_ok.resize(vertex_count, false);
            self.vert_epoch.resize(vertex_count, NEVER);
        } else {
            self.verts.truncate(vertex_count);
            self.vert_ok.truncate(vertex_count);
            self.vert_epoch.truncate(vertex_count);
        }

        let mut todo = std::mem::take(&mut self.todo);
        todo.clear();
        for &i in mesh.indices {
            let i = i as usize;
            if i < vertex_count && self.vert_epoch[i] != self.epoch {
                self.vert_epoch[i] = self.epoch;
                todo.push(i as u32);
            }
        }
        if todo.is_empty() {
            self.todo = todo;
            return;
        }
        self.stats.vertices += todo.len() as u64;

        let shade_vertex = |slot: &mut ScreenVertex, ok: &mut bool, index: usize| {
            let p = mesh.positions[index];
            // 世界 → 裁剪：与 [`project`] 同一次 `mvp * p`，NDC→屏幕走 [`ScreenVertex::from_clip`]
            // （同一换算只允许一份）。网格通路要保留未除 `w` 的 `clip`：近/远裁剪在三角形
            // 阶段做，所以 `w<=eps`（相机后/近平面外）不再在这里丢弃，只在坐标非有限时判失败。
            let clip = mvp.mul_vec4(Vec4::new(p[0], p[1], p[2], 1.0));
            if !clip.x.is_finite()
                || !clip.y.is_finite()
                || !clip.z.is_finite()
                || !clip.w.is_finite()
            {
                return;
            }
            let mut v = ScreenVertex::from_clip(clip, width, height);
            v.uv = mesh.uvs.get(index).copied().unwrap_or([0.0, 0.0]);
            // 世界点：只在吃灯的模式下要（观察方向要从它算），纹理模式整个跳过。
            let lin = if let Some(nm) = normal_matrix {
                let n = mesh.normals[index];
                let normal = nm
                    .mul_vec3(Vec3::new(n[0], n[1], n[2]))
                    .normalized_or_zero();
                let world = model.mul_vec4(Vec4::new(p[0], p[1], p[2], 1.0));
                shade(&normal, &Vec3::new(world.x, world.y, world.z))
            } else {
                shade(&Vec3::ZERO, &Vec3::ZERO)
            };
            // 顶点阶段记**线性**色（像素阶段插值+编码），8 位 sRGB 只是同一份值的旁路，
            // 给平三角形快路径与外部读数用——两处编码都走 `encode_linear`。
            v.lin = Some(lin);
            v.color = ScreenVertex::encode_linear(lin);
            *slot = v;
            *ok = true;
        };

        // 待算清单几乎是整张表时走并行（小清单并行不划算：起线程比算 200 个顶点贵）。
        let threads = self.threads.max(1);
        let nearly_all = todo.len() * 4 >= vertex_count * 3;
        if threads < 2 || !nearly_all || vertex_count < PARALLEL_MIN_VERTS {
            for &i in &todo {
                let i = i as usize;
                let slot = &mut self.verts[i];
                let ok = &mut self.vert_ok[i];
                shade_vertex(slot, ok, i);
            }
        } else {
            // 整表并行：各线程只碰自己那段连续槽位，与「逐条命令收清单」的结果逐顶点相同。
            let span = vertex_count.div_ceil(threads);
            let verts = &mut self.verts;
            let oks = &mut self.vert_ok;
            let f = &shade_vertex;
            std::thread::scope(|scope| {
                let mut handles = Vec::with_capacity(vertex_count.div_ceil(span));
                let mut start = 0usize;
                for (slots, band_ok) in verts.chunks_mut(span).zip(oks.chunks_mut(span)) {
                    let len = slots.len();
                    handles.push(scope.spawn(move || {
                        for (k, (slot, ok)) in slots.iter_mut().zip(band_ok.iter_mut()).enumerate() {
                            f(slot, ok, start + k);
                        }
                    }));
                    start += len;
                }
                for handle in handles {
                    let _ = handle.join();
                }
            });
            for slot in self.vert_epoch.iter_mut() {
                *slot = self.epoch;
            }
        }
        self.todo = todo;
    }

    /// 三角形阶段：裁好、收集、按行带并行填充。顶点阶段的结果由 `self.verts` 带进来。
    fn rasterize_mesh(&mut self, mesh: &MeshView<'_>, paint: Option<TexPaint<'_>>) {
        let vertex_count = mesh.vertex_count();
        for tri in mesh.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= vertex_count || i1 >= vertex_count || i2 >= vertex_count {
                continue;
            }
            // 任一顶点坐标非有限（无法求交）→ 整条不画。相机后方/近平面外的顶点
            // `w<=eps` 不再算失败：它们的 clip 坐标留给近/远裁剪求交。
            if !(self.vert_ok[i0] && self.vert_ok[i1] && self.vert_ok[i2]) {
                continue;
            }
            let (a, b, c) = (self.verts[i0], self.verts[i1], self.verts[i2]);
            // 近/远平面裁剪：跨近平面（相机贴到/穿过表面）或超出远平面的三角形先在
            // clip 空间裁成 3/4 顶点多边形，再按原绕序扇形拆回三角形；不再因一个顶点
            // `w<=eps` 就整块丢弃（规范 §27.4「透视除法与近平面」，本版改为裁剪）。
            let mut poly = [a; CLIP_POLY_CAP];
            let n = clip_near_far(
                a,
                b,
                c,
                self.target.width,
                self.target.height,
                &mut poly,
            );
            if n < 3 {
                // 完全在近/远平面外（含整三角在相机后）：没有可光栅的扇形。
                continue;
            }
            for k in 1..n - 1 {
                let (p0, p1, p2) = (poly[0], poly[k], poly[k + 1]);
                self.stats.triangles += 1;
                match Tri::clip(p0, p1, p2, self.cull, self.target.width, self.target.height) {
                    Some(t) => self.tris.push(t),
                    None => self.stats.culled += 1,
                }
            }
        }
        // 先收集、后填充：填充那一半按行带并行。
        // 暂存缓冲借出去再还回来，稳态零分配。
        let mut tris = std::mem::take(&mut self.tris);
        self.fill_tris(&tris, paint);
        // **必须清空再还回去**：`tris` 是「本次这份网格的三角形清单」，
        // 不清就会把上一次（乃至上一帧）的三角形一直留着，每次调用都把历史三角形再画一遍。
        // 症状不是慢一点：同一批三角形以**旧深度**反复覆写，画面会变成碎片，
        // 且 `stats.pixels` 随帧数线性增长（`04` 案例实测第 2 帧 260 万 → 第 43 帧 1600 万）。
        tris.clear();
        self.tris = tris;
    }

    /// 画一个三角形。屏幕坐标、已带颜色与深度。
    ///
    /// 半空间光栅：用有向面积归一化后的重心坐标，所以**两种绕序都能正确填充**，
    /// 是否剔除只由 [`Cull`] 决定。
    pub fn draw_triangle(&mut self, a: ScreenVertex, b: ScreenVertex, c: ScreenVertex) {
        self.stats.triangles += 1;
        let Some(t) = Tri::clip(a, b, c, self.cull, self.target.width, self.target.height) else {
            self.stats.culled += 1;
            return;
        };
        // 单个三角形不并行：一条活拆到 16 个线程，启动开销比填充本身还大。
        let written = fill_band(
            &t,
            self.target.width as usize,
            0,
            &mut self.target.color,
            &mut self.target.depth,
            self.depth_write,
            None,
        );
        self.stats.pixels += written;
    }

    /// 把一帧的三角形清单填进色/深度缓冲：**按行带并行**。
    ///
    /// 为什么这样切：每个线程独占一段连续的行（自己的色缓冲与深度缓冲切片），
    /// 对同一像素的三角形提交顺序与单线程完全一致，所以**逐像素结果与串行完全相同**
    /// （不是「差不多」——深度比较与覆盖顺序都没变）。
    ///
    /// 线程数取逻辑核数；活太少（三角形少于 64 或高度不足 64 行）时退回串行，
    /// 免得线程启动（单条十几微秒）把收益吃光。
    fn fill_tris(&mut self, tris: &[Tri], paint: Option<TexPaint<'_>>) {
        let (w, h) = (self.target.width as usize, self.target.height as usize);
        if w == 0 || h == 0 || tris.is_empty() {
            return;
        }
        let write_depth = self.depth_write;
        let threads = self.threads.max(1);
        let band = band_rows().min(h);
        let bands = h.div_ceil(band);
        // 该不该并行，看的**不是三角形个数，而是覆盖面**。
        //
        // 旧口径「三角形 < 64 条就串行」在 04 案例上直接判错：立方体只有 12 条三角形，
        // 却盖住 30 万像素（实测串行 7 ms）——条数少不等于活少。
        // 反过来，几千条 1 像素的三角形也不值得起线程。
        let work: u64 = tris
            .iter()
            .map(|t| {
                if t.min_x > t.max_x || t.min_y > t.max_y {
                    0
                } else {
                    ((t.max_x - t.min_x + 1) as u64) * ((t.max_y - t.min_y + 1) as u64)
                }
            })
            .sum();
        // 线程启动在本机实测约 0.1 ms/条（Defender 在挂钩子），所以每条线程要摊到足够多的
        // 像素才划算；阈值是参数（`GEOM23_SOFT_PX_PER_THREAD`），不是写死的常量。
        let want = ((work / px_per_thread()).max(1) as usize)
            .min(threads)
            .min(bands);
        if want < 2 || h < PARALLEL_MIN_ROWS {
            let mut written = 0;
            for t in tris {
                written += fill_band(
                    t,
                    w,
                    0,
                    &mut self.target.color,
                    &mut self.target.depth,
                    write_depth,
                    paint,
                );
            }
            self.stats.pixels += written;
            return;
        }
        let color = &mut self.target.color;
        let depth = &mut self.target.depth;
        // 行带按固定高度切（最后一条可能短一点）：这样能用 `chunks_mut` 拿到互不重叠的切片。
        // 带**故意切细**（[`BAND_ROWS`]）且按「模线程数」分给线程：屏幕纵向覆盖常常一头空一头满
        // （04 案例的地面只在下半屏），粗带会让一半线程整帧空转。
        let mut bins = std::mem::take(&mut self.bins);
        bins.resize_with(bands, Vec::new);
        for bin in bins.iter_mut() {
            bin.clear();
        }
        for (i, t) in tris.iter().enumerate() {
            if t.min_x > t.max_x || t.min_y > t.max_y {
                continue;
            }
            let first = (t.min_y.max(0) as usize) / band;
            let last = ((t.max_y.max(0) as usize) / band).min(bands - 1);
            for bin in &mut bins[first..=last] {
                bin.push(i as u32);
            }
        }
        let mut jobs: Vec<Vec<(usize, &mut [u32], &mut [f32])>> =
            (0..want).map(|_| Vec::new()).collect();
        // 注意 `chunks_mut` 的长度单位是**元素**（像素），所以要乘上屏宽；
        // 传 `band` 进去会切出「32 个像素」的带，行号立刻越界。
        let stride = band * w;
        for (index, (band_color, band_depth)) in color
            .chunks_mut(stride)
            .zip(depth.chunks_mut(stride))
            .enumerate()
        {
            jobs[index % want].push((index, band_color, band_depth));
        }
        let bins_ref = &bins;
        let mut total = 0u64;
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(jobs.len());
            for job in jobs {
                let bins = bins_ref;
                handles.push(scope.spawn(move || {
                    let mut written = 0u64;
                    for (index, band_color, band_depth) in job {
                        let y0 = index * band;
                        for &i in &bins[index] {
                            written += fill_band(
                                &tris[i as usize],
                                w,
                                y0,
                                &mut *band_color,
                                &mut *band_depth,
                                write_depth,
                                paint,
                            );
                        }
                    }
                    written
                }));
            }
            for handle in handles {
                // 行带线程 panic 是内部 bug，不能被 `unwrap_or(0)` 吞成「这带没画东西」。
                total += handle.join().expect("行带线程 panic");
            }
        });
        self.bins = bins;
        self.stats.pixels += total;
    }

    /// 画一条世界空间的线段（网格线用）。
    ///
    /// 屏幕空间 DDA + 沿线段线性插值深度；端点落在相机背后时按 `w` 平面裁剪到相机前，
    /// 不再整段丢弃（穿相机的线框边仍保留可见段）。
    pub fn draw_line3(
        &mut self,
        from: Vec3,
        to: Vec3,
        model: &Mat4,
        view_projection: &Mat4,
        color: Color,
    ) {
        let mvp = *view_projection * *model;
        let ca = mvp.mul_vec4(Vec4::new(from.x, from.y, from.z, 1.0));
        let cb = mvp.mul_vec4(Vec4::new(to.x, to.y, to.z, 1.0));
        // 裁剪面取 2·eps，裁出的端点 w 仍严格大于 `project` 的下限。
        let w_min = W_EPSILON * 2.0;
        let lerp = |a: Vec4, b: Vec4, t: f32| {
            Vec4::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
                a.w + (b.w - a.w) * t,
            )
        };
        let (ca, cb) = match (ca.w > w_min, cb.w > w_min) {
            (true, true) => (ca, cb),
            (false, false) => return,
            (true, false) => {
                let t = (w_min - ca.w) / (cb.w - ca.w);
                (ca, lerp(ca, cb, t))
            }
            (false, true) => {
                let t = (w_min - ca.w) / (cb.w - ca.w);
                (lerp(ca, cb, t), cb)
            }
        };
        let width = self.target.width;
        let height = self.target.height;
        let (Some(a), Some(b)) = (
            screen_vertex(ca, width, height),
            screen_vertex(cb, width, height),
        ) else {
            return;
        };
        self.draw_line2d(a, b, color);
    }

    /// 画一份网格的**线框**：每条三角形边画一条线段，不填面，深度测试沿用 [`Self::draw_line3`]。
    ///
    /// 为什么在 SDK 里而不是让案例自己循环：要求「模式声明了就画得出」，
    /// `wire` 是模式表里的一条，就必须由这里给出基准图。索引按三角形三点成对取边，
    /// 退化三角形（重复下标）会画出零长度线段，被 `draw_line2d` 的 `steps <= 0` 直接丢掉。
    ///
    /// `viewport` 目前只用于「目标为空就别画」的早退：真正的裁剪（scissor）等视口裁剪
    /// 落地后再接，这里不假装支持。
    pub fn draw_mesh_wire(
        &mut self,
        mesh: &MeshView<'_>,
        model: &Mat4,
        view_projection: &Mat4,
        viewport: &Viewport,
        color: Color,
    ) {
        if viewport.width == 0
            || viewport.height == 0
            || self.target.width == 0
            || self.target.height == 0
        {
            return;
        }
        let vertex_count = mesh.vertex_count();
        for tri in mesh.indices.chunks_exact(3) {
            let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            if idx.iter().any(|i| *i >= vertex_count) {
                continue;
            }
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let pa = mesh.positions[idx[a]];
                let pb = mesh.positions[idx[b]];
                self.draw_line3(
                    Vec3::new(pa[0], pa[1], pa[2]),
                    Vec3::new(pb[0], pb[1], pb[2]),
                    model,
                    view_projection,
                    color,
                );
            }
        }
    }

    /// 画一条屏幕空间直线，深度线性插值。
    pub fn draw_line2d(&mut self, a: ScreenVertex, b: ScreenVertex, color: Color) {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let steps = dx.abs().max(dy.abs()).ceil() as i64;
        if steps <= 0 {
            return;
        }
        let width = self.target.width as usize;
        let height = self.target.height as usize;
        let packed = pack(color);
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let x = a.x + dx * t;
            let y = a.y + dy * t;
            if x < 0.0 || y < 0.0 {
                continue;
            }
            let (xi, yi) = (x as usize, y as usize);
            if xi >= width || yi >= height {
                continue;
            }
            let z = a.z + (b.z - a.z) * t;
            let index = yi * width + xi;
            // 与 `draw_triangle` 同一条 reverse-Z 约定：z 越大越近。
            if z <= self.target.depth[index] {
                continue;
            }
            if self.depth_write {
                self.target.depth[index] = z;
            }
            self.target.color[index] = packed;
            self.stats.pixels += 1;
        }
    }
}

/// `Color` → `0xAARRGGBB`。这是本模块与平台层之间**唯一**的像素格式约定。
pub const fn pack(color: Color) -> u32 {
    ((color.a as u32) << 24) | ((color.r as u32) << 16) | ((color.g as u32) << 8) | (color.b as u32)
}

/// 线性光色 → `0xAARRGGBB`：每通道 `linear_to_srgb8`（4096 项查表，线性侧半格误差，
/// 8 位下 ≤ 0.4 级），HDR 值（> 1）由它夹到 255。
///
/// 为什么不是每像素 `powf`：1920×1080 一张图是 660 万次编码，`powf` 要吃掉一百多毫秒；
/// 这张表是**全仓唯一**的线性→sRGB 编码内核，光追出图与软光栅像素阶段都走它
/// （`00_doc/00_必读/03_geom23 USD 规范.md` §29.1「同一换算只有一份」）。
#[inline]
fn pack_linear(r: f32, g: f32, b: f32) -> u32 {
    use geom23_core::math::color::linear_to_srgb8 as enc;
    0xFF00_0000 | ((enc(r) as u32) << 16) | ((enc(g) as u32) << 8) | enc(b) as u32
}

/// 已是 8 位口径（`0..255`）的通道值 → `0xAARRGGBB`：只夹取，不编码（原行为）。
#[inline]
fn pack_levels(r: f32, g: f32, b: f32) -> u32 {
    0xFF00_0000
        | ((r.clamp(0.0, 255.0) as u32) << 16)
        | ((g.clamp(0.0, 255.0) as u32) << 8)
        | (b.clamp(0.0, 255.0) as u32)
}

/// 带材质的着色：`ambient 项 + Σ 灯辐照度 × f_r`，`f_r` 取自 [`crate::brdf::brdf`]。
///
/// 公式出处：`00_doc/00_必读/03_geom23 USD 规范.md` §二十四 / §二十五。这里**不再有**「`0.04+(base-0.04)m`
/// 加 \((n·l)^2\) 高光」那套近似——那是另一条公式，已按 §八 删掉：光栅与光追现在算同一件事。
///
/// `at` 是**顶点世界坐标**（点光 / 聚光 / 面光的衰减要用它），`to_eye` 是「世界点 → 眼睛」的向量（未归一），
/// `surface` 是材质的金属度 / 粗糙度。
/// 环境项取单一标量版本请传 `sky_tint = None`；本模块内部只用 [`shade_surface_linear`]。
#[allow(dead_code)]
fn shade_surface(
    base: Color,
    lights: &[Light],
    normal: Vec3,
    at: Vec3,
    to_eye: Vec3,
    surface: crate::pipeline::SurfaceParams,
) -> Color {
    shade_surface_sky(base, None, lights, normal, at, to_eye, surface)
}

/// 非负有限化（天空色来自曲线，这里只挡 NaN / 负数）。
fn sanitize_rgb(c: [f32; 3]) -> [f32; 3] {
    let f = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    [f(c[0]), f(c[1]), f(c[2])]
}

/// 带天空方向色的着色：环境项按法线取色，其余与 [`shade_surface`] 逐项相同。
///
/// 为什么亮度不变：取到的颜色先按 Rec.709 亮度归一，再乘 `DomeLight` 的标量辐照度——开不开方向色，
/// 平均亮度都来自同一盏 `Dome`，变的只是「朝上的面偏天顶、朝下的面偏地平」这一层方向感。
///
/// 只作 8 位口径的兼容入口：光栅自己走 [`shade_surface_linear`]（顶点阶段不编码）。
#[allow(dead_code)]
fn shade_surface_sky(
    base: Color,
    sky_tint: Option<([f32; 3], [f32; 3])>,
    lights: &[Light],
    normal: Vec3,
    at: Vec3,
    to_eye: Vec3,
    surface: crate::pipeline::SurfaceParams,
) -> Color {
    shade_surface_body(base, sky_tint, lights, normal, at, to_eye, surface)
}

/// 真实实现（原 `shade_surface` 的函数体原样搬过来，只多了环境项取色）。
///
/// 返回值是**线性光色**（可 > 1，不夹取、不编码）：顶点阶段只算到这里，编码在像素阶段
/// 由 [`fill_band`] 做一次（与 GPU `scene.frag` 同口径）。要 8 位色的调用方走
/// [`shade_surface_body`]。
fn shade_surface_linear(
    base: Color,
    sky_tint: Option<([f32; 3], [f32; 3])>,
    lights: &[Light],
    normal: Vec3,
    at: Vec3,
    to_eye: Vec3,
    surface: crate::pipeline::SurfaceParams,
) -> [f32; 3] {
    use crate::pbr;
    let s = surface.clamped();
    // USD规范要求：环境照明只能来自 `DomeLight`（规范 §10.4），
    // 所以环境辐照度从灯表里的 `Light::Dome` 取，不再接受场景级标量 `ambient`。
    let dome_irr = lights
        .iter()
        .find_map(|l| match l {
            Light::Dome(d) => Some(d.irradiance()),
            _ => None,
        })
        .unwrap_or([0.0; 3]);
    // Dome 的两路权重（USD `inputs:diffuse` / `inputs:specular`）：环境漫反射乘 diffuse、
    // 环境镜面兜底乘 specular；没有 Dome 时两路权重取 1（全 0 的辐照度下无害）。
    let (dome_diff_w, dome_spec_w) = lights
        .iter()
        .find_map(|l| match l {
            Light::Dome(d) => Some((d.diffuse, d.specular)),
            _ => None,
        })
        .unwrap_or((1.0, 1.0));
    let amb = (0.2126 * dome_irr[0] + 0.7152 * dome_irr[1] + 0.0722 * dome_irr[2])
        .clamp(0.0, 1.0);
    let n = normal.normalized_or_zero();
    let v = to_eye.normalized_or_zero();
    // `v` 退化（点正好落在眼上）时退回法线本身：`n·v = 1`，等价「正对着看」。
    let v = if v.length_squared() > 1.0e-12 { v } else { n };
    // 材质语义走 SDK 的统一结构：光栅与光追拿的是同一个 `Material`，不是两套字段。
    //
    // deepseek发现问题-20161215：问题 2，着色没在线性空间做——`base` 是 8bit sRGB，旧代码直接
    // `/255` 当 diffuse_color，算完再把这串数当 8bit 写回；中间所有乘加都跑在 gamma 空间里，暗部
    // 过亮、亮部平掉，且与光追（线性）不是同一幅图，违反 「sRGB→线性只经
    // `Rgba8::to_linear`」；解决方案：入口经 `Rgba::from_srgb8` 转线性再进 `pbr::Material`，
    // 出口经 `Rgba::to_srgb8` 统一编码，中间的 BRDF/环境项/灯项一律在线性空间。
    let base_lin = geom23_core::math::color::Rgba::from_srgb8(base);
    let material = pbr::Material {
        diffuse_color: [base_lin.r, base_lin.g, base_lin.b],
        metallic: s.metallic,
        roughness: s.roughness,
        ior: s.ior,
        specular_color: s.specular_color,
        use_specular_workflow: s.use_specular_workflow,
        ..pbr::Material::default()
    }
    .clamped();
    // 环境光：与光追同口径（`diffuse_color × ambient`，`ambient` 视作 Dome 已含 1/π 的辐照度）。
    // 环境项：有天空方向色就按法线取（天顶↔地平），否则仍是单标量。
    let amb_irr = match sky_tint {
        None => [amb; 3],
        Some((zenith, horizon)) => {
            let t = 0.5 + 0.5 * n.z.clamp(-1.0, 1.0);
            let mut c = [
                horizon[0] + (zenith[0] - horizon[0]) * t,
                horizon[1] + (zenith[1] - horizon[1]) * t,
                horizon[2] + (zenith[2] - horizon[2]) * t,
            ];
            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            if l > 1.0e-6 {
                c = [c[0] / l * amb, c[1] / l * amb, c[2] / l * amb];
            } else {
                c = [amb; 3];
            }
            c
        }
    };
    // 环境项两项：漫反射按 `(1-m)` 给（金属为 0），镜面按 `F0` 给——光栅没有弹射支路，
    // 金属的环境反射只能靠这条常量环境兜底（`pbr::dome_specular_term` 的口径说明）。
    let diff_amb = pbr::dome_diffuse_term(&material, [
        amb_irr[0] * dome_diff_w,
        amb_irr[1] * dome_diff_w,
        amb_irr[2] * dome_diff_w,
    ]);
    let spec_amb = pbr::dome_specular_term(&material, [
        amb_irr[0] * dome_spec_w,
        amb_irr[1] * dome_spec_w,
        amb_irr[2] * dome_spec_w,
    ]);
    let mut out = [
        diff_amb[0] + spec_amb[0],
        diff_amb[1] + spec_amb[1],
        diff_amb[2] + spec_amb[2],
    ];
    for light in lights {
        // 灯的方向与权重只在「被照的点」上有定义：点光/聚光/面光按 `at` 算衰减，太阳恒为 1。
        let (dir, weight) = light.incident(at);
        if weight <= 0.0 || !weight.is_finite() {
            continue;
        }
        let dir = dir.normalized_or_zero();
        let lam = n.dot(dir).max(0.0);
        if !lam.is_finite() || lam <= 0.0 {
            continue;
        }
        // 灯辐照度：`color × intensity × 衰减 × max(0, n·l)`，**不除 π**——π 在 `f_d` 里。
        // `diffuse_irradiance` 已含 `inputs:diffuse`（灯的两路权重各收各的），这里再乘
        // `inputs:specular` 的镜面那一路：`L_o = f_d·E + f_s·E·specular`。
        let irr = light.diffuse_irradiance(at, n, 1.0);
        let lit = pbr::direct_from_irradiance_weighted(&material, n, v, dir, irr, 1.0, light.specular());
        for c in 0..3 {
            out[c] += lit[c];
        }
    }
    // 出口只交线性值：编码归像素阶段（`fill_band` 的 `lin` 分支），中间量线性、可超 1，
    // 由编码那一步负责夹到 0..1 再量化（`linear_to_srgb8` 自带夹取）。
    // deepseek发现问题-20161215：问题 2，旧写法 `(out * 255).round()` 把线性值当 sRGB 写，
    // 等于漏了一次编码；解决方案：走同一处 sRGB 编码（`ScreenVertex::encode_linear`）。
    out
}

/// 8 位版本：给「只要一个颜色值」的调用方（测试、平三角形快路径的对账）。
fn shade_surface_body(
    base: Color,
    sky_tint: Option<([f32; 3], [f32; 3])>,
    lights: &[Light],
    normal: Vec3,
    at: Vec3,
    to_eye: Vec3,
    surface: crate::pipeline::SurfaceParams,
) -> Color {
    let lin = shade_surface_linear(base, sky_tint, lights, normal, at, to_eye, surface);
    let enc = ScreenVertex::encode_linear(lin);
    Color::rgba(enc.r, enc.g, enc.b, base.a)
}

/// 有向面积的两倍（同时是半空间函数在第三个点上的取值）。
fn edge(a: ScreenVertex, b: ScreenVertex, c: ScreenVertex) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// 亚像素剔除阈值（`edge` 是面积的两倍，故默认 `1.0` = 真实面积 0.5 px²）。
///
/// 为什么做成开关：这条判据按**像素面积**算，所以它丢掉的三角数**强依赖分辨率**——
/// 2560×1600 下约 5%，1280×800 下能到 50% 以上。想分离「三角数效应」和「像素效应」
/// （比如判断该优化投影还是该优化内层像素循环），必须能把这条关掉再比。
/// `GEOM23_SOFT_MIN_AREA=0` 关闭；其它值按面积两倍解释。
fn min_tri_area() -> f32 {
    static V: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *V.get_or_init(|| {
        std::env::var("GEOM23_SOFT_MIN_AREA")
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .unwrap_or(0.0)
    })
}

/// 光栅阶段要用的贴图参数：贴图 + 线性基色因子 + 是否乘到顶点光照色上。
///
/// `modulate = true`：光照模式，像素 = 顶点光照色 × diffuse_color；`false`：`tex` 模式，像素 = diffuse_color。
#[derive(Clone, Copy)]
struct TexPaint<'a> {
    image: &'a TextureImage,
    tint: [f32; 3],
    modulate: bool,
}

/// 一个**已通过剔除与边界裁剪**、只差覆盖测试的三角形。
///
/// 把剔除（面积/朝向/非有限坐标）与填充拆成两半，是为了让「投影 + 剔除」串行做一次，
/// 「填充」按行带并行做——剔除只跑一遍，统计里的 `culled` 不会被线程数放大。
#[derive(Clone, Copy, Debug)]
struct Tri {
    a: ScreenVertex,
    b: ScreenVertex,
    c: ScreenVertex,
    inv_area: f32,
    min_x: i64,
    max_x: i64,
    min_y: i64,
    max_y: i64,
}

impl Tri {
    /// 剔除 + 求包围盒。`None` = 被剔除或退化（调用方计 `culled`）；
    /// 包围盒为空（完全在屏幕外）返回 `Some`，填充时写 0 像素——与串行版一致（那种不算剔除）。
    fn clip(
        a: ScreenVertex,
        b: ScreenVertex,
        c: ScreenVertex,
        cull: Cull,
        width: u32,
        height: u32,
    ) -> Option<Self> {
        let area = edge(a, b, c);
        if !area.is_finite() || area == 0.0 {
            return None;
        }
        // 亚像素三角：`edge` 是**面积的两倍**，`|area| < 1.0` 即真实面积 < 0.5 px²。
        //
        // 这种三角形在 2560×1600 下几乎必然写 0 个像素，却照样要做一遍边方程求值、
        // 包围盒与逐行跨度求解。实测场景里 274496 个三角只覆盖 3.2M 像素（平均 11 px/个），
        // 说明这类极小的三角占比不低——它们的装配成本是纯浪费。
        // 放在朝向判断**之前**：背面/正面都不必再算一遍。
        if area.abs() < min_tri_area() {
            return None;
        }
        // 屏幕空间 y 向下时，正面（世界 CCW）的有向面积为负。
        // 方向与符号约定：`Cull::Back` 剔 `area > 0`（世界 CW，即背面），`Cull::Front` 剔 `area < 0`（正面）；
        // 描边壳因索引已反向，仍用 `Cull::Back` 才只画那层壳（`11` §三）。
        match cull {
            Cull::Back if area > 0.0 => return None,
            Cull::Front if area < 0.0 => return None,
            _ => {}
        }
        if !(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite()) {
            return None;
        }
        if !(c.x.is_finite() && c.y.is_finite()) {
            return None;
        }
        Some(Self {
            a,
            b,
            c,
            inv_area: 1.0 / area,
            min_x: a.x.min(b.x).min(c.x).floor().max(0.0) as i64,
            max_x: (a.x.max(b.x).max(c.x).ceil() as i64).min(width as i64 - 1),
            min_y: a.y.min(b.y).min(c.y).floor().max(0.0) as i64,
            max_y: (a.y.max(b.y).max(c.y).ceil() as i64).min(height as i64 - 1),
        })
    }
}

/// 把 `t` 填进 `[band_y0, band_y0 + 行数)` 这段行带；返回写入的像素数。
///
/// `color` / `depth` 从 `band_y0` 那一行开始，长度必须是 `宽度 × 行数`。
/// 清一段行带的两块缓冲：`packed = None` 时只清深度（「天光会整屏覆写颜色」那一档）。
///
/// 同一段行的颜色与深度一起清：两条缓冲的顺序写各自连续，一趟过完比「先整幅清色、
/// 再整幅清深度」少一次 6.6 MB 的往返（TLB 与缓存行只碰一遍）。
fn clear_band(color: &mut [u32], depth: &mut [f32], packed: Option<u32>) {
    if let Some(p) = packed {
        color.fill(p);
    }
    depth.fill(0.0);
}

fn fill_band(
    t: &Tri,
    width: usize,
    band_y0: usize,
    color: &mut [u32],
    depth: &mut [f32],
    write_depth: bool,
    paint: Option<TexPaint<'_>>,
) -> u64 {
    if t.min_x > t.max_x || t.min_y > t.max_y || width == 0 {
        return 0;
    }
    let rows = color.len() / width;
    let y0 = t.min_y.max(band_y0 as i64);
    let y1 = t.max_y.min(band_y0 as i64 + rows as i64 - 1);
    if y0 > y1 || rows == 0 {
        return 0;
    }
    let inv_area = t.inv_area;
    let (a, b, c) = (t.a, t.b, t.c);
    // ── 插值域：有线性色就插线性色，没有才插 8 位 sRGB ──
    //
    // 光照通路的顶点带 `lin`（线性、可 > 1）。**必须**在线性空间插值、像素阶段编一次 sRGB，
    // 与 GPU 同口径（`scene.vert` 输出线性 `v_color` → 光栅插值 → `scene.frag` 编码一次）；
    // 顶点阶段先编 sRGB 再插值是**另一个函数**：球面高光跨三角形时整段掉，且顶点处
    // 被夹到 1.0 的 HDR 值再也拉不回来（规范 `00_doc/00_必读/03_geom23 USD 规范.md` §27.4「颜色的插值域」）。
    // 没有 `lin` 的图元（线框 / 屏幕空间图元 / 外部直接构造的顶点）沿用 8 位口径，行为不变。
    let linear = match (a.lin, b.lin, c.lin) {
        (Some(x), Some(y), Some(z)) => Some((x, y, z)),
        _ => None,
    };
    let (ar, ag, ab, br, bg, bb, cr, cg, cb) = match linear {
        Some((x, y, z)) => (x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2]),
        None => (
            a.color.r as f32,
            a.color.g as f32,
            a.color.b as f32,
            b.color.r as f32,
            b.color.g as f32,
            b.color.b as f32,
            c.color.r as f32,
            c.color.g as f32,
            c.color.b as f32,
        ),
    };
    // 透视校正的出处：规范 `00_doc/00_必读/03_geom23 USD 规范.md` §27.4「像素级属性插值」。
    // 屏幕重心 λ 下 `attr = Σλ(attr_i/w_i) / Σλ(1/w_i)`；`1/w` 与各属性的 `attr/w`
    // 在屏幕空间都是仿射函数，所以仍按边方程逐像素步进，像素阶段用 `1/iw` 还原。
    // 深度 `z` 存的是 `z_ndc = z_clip/w`，它本身就是公式里的 `attr/w` 项（`attr=z_clip`），
    // 因而在屏幕空间线性、直接累加即可，像素阶段不再除 `1/w`；若对 `z_ndc` 再做一次
    // `attr/w` 除法反而错（`z_ndc` 不是视图空间线性属性）。
    let (iw0, iw1, iw2) = (1.0 / a.clip.w, 1.0 / b.clip.w, 1.0 / c.clip.w);
    let (rw0, gw0, bw0) = (ar * iw0, ag * iw0, ab * iw0);
    let (rw1, gw1, bw1) = (br * iw1, bg * iw1, bb * iw1);
    let (rw2, gw2, bw2) = (cr * iw2, cg * iw2, cb * iw2);
    let (uw0, vw0) = (a.uv[0] * iw0, a.uv[1] * iw0);
    let (uw1, vw1) = (b.uv[0] * iw1, b.uv[1] * iw1);
    let (uw2, vw2) = (c.uv[0] * iw2, c.uv[1] * iw2);
    // 三条边都化成 `px` 的一次函数，行内就不用再逐像素算叉积了。
    let e = [
        EdgeLine::new(b, c),
        EdgeLine::new(c, a),
        EdgeLine::new(a, b),
    ];
    // 行内步进：`px` 每 +1 时三个权重各加多少。
    let dw0 = inv_area * e[0].g;
    let dw1 = inv_area * e[1].g;
    let dw2 = inv_area * e[2].g;
    // 深度（z_ndc）与各透视校正累加项都是重心坐标的仿射函数，每像素加一个常数。
    let dz = dw0 * a.z + dw1 * b.z + dw2 * c.z;
    let diw = dw0 * iw0 + dw1 * iw1 + dw2 * iw2;
    let drw = dw0 * rw0 + dw1 * rw1 + dw2 * rw2;
    let dgw = dw0 * gw0 + dw1 * gw1 + dw2 * gw2;
    let dbw = dw0 * bw0 + dw1 * bw1 + dw2 * bw2;
    let duw = dw0 * uw0 + dw1 * uw1 + dw2 * uw2;
    let dvw = dw0 * vw0 + dw1 * vw1 + dw2 * vw2;
    let mut written = 0u64;
    for y in y0..=y1 {
        let py = y as f32 + 0.5;
        // 这一行在三角形内的像素区间：解析解 + 端点校验（见 [`span_x`]）。
        let Some((lo, hi)) = span_x(&e, inv_area, py) else {
            continue;
        };
        // 解析区间两端各留 1 个像素余量，再夹到包围盒；随后用真值向内收紧，
        // 保证覆盖集合与「逐像素判定」一致（浮点在边界上可能差一个像素）。
        let mut x0 = ((lo - 0.5).ceil() as i64 - 1).max(t.min_x);
        let mut x1 = ((hi - 0.5).floor() as i64 + 1).min(t.max_x);
        if x0 > x1 {
            continue;
        }
        let inside = |x: i64| {
            let px = x as f32 + 0.5;
            !(inv_area * e[0].at(px, py) < 0.0
                || inv_area * e[1].at(px, py) < 0.0
                || inv_area * e[2].at(px, py) < 0.0)
        };
        while x0 <= x1 && !inside(x0) {
            x0 += 1;
        }
        while x1 >= x0 && !inside(x1) {
            x1 -= 1;
        }
        if x0 > x1 {
            continue;
        }
        let row = (y as usize - band_y0) * width;
        // 行首用真值算一次，之后整行只做加法：误差被限制在一行（≤ 屏宽）之内。
        let px0 = x0 as f32 + 0.5;
        let w0 = inv_area * e[0].at(px0, py);
        let w1 = inv_area * e[1].at(px0, py);
        let w2 = inv_area * e[2].at(px0, py);
        let mut z = w0 * a.z + w1 * b.z + w2 * c.z;
        // 透视校正累加项：行首算一次，行内每像素加常数；像素阶段再除以 `iw`。
        let mut iw = w0 * iw0 + w1 * iw1 + w2 * iw2;
        let mut rw = w0 * rw0 + w1 * rw1 + w2 * rw2;
        let mut gw = w0 * gw0 + w1 * gw1 + w2 * gw2;
        let mut bw = w0 * bw0 + w1 * bw1 + w2 * bw2;
        let mut uw = w0 * uw0 + w1 * uw1 + w2 * uw2;
        let mut vw = w0 * vw0 + w1 * vw1 + w2 * vw2;
        // 走切片而不是 `下标 = row + x`：这样内层没有边界检查，也不会每像素再算一次乘法。
        let start = row + x0 as usize;
        let end = row + x1 as usize + 1;
        let Some(depth_row) = depth.get_mut(start..end) else {
            continue;
        };
        let Some(color_row) = color.get_mut(start..end) else {
            continue;
        };
        // 三顶点同色 = 这个三角形是平的，行内颜色不用插值，直接存一个常量。
        //
        // 这一条在真实场景里命中率很高：平面、方盒的每个面、带硬边法线的图元，顶点色本来就一样
        // （Gouraud 的颜色由法线算，法线一样颜色就一样）。命中后每个像素省掉 4 次加法、6 次夹取
        // 和 3 次浮点转整数——2560×1600 的整屏地面，这一项就是内层循环的一半。
        let flat = match linear {
            // 线性色相同的三角形：编一次就够，走 `pack_linear`（与逐像素路径同一内核）。
            Some((x, y, z)) if x == y && y == z => Some(pack_linear(x[0], x[1], x[2])),
            Some(_) => None,
            None if a.color == b.color && b.color == c.color => Some(pack(a.color)),
            None => None,
        };
        if let Some(paint) = paint {
            // 贴图通路：`texture(uv) × tint` 与顶点光照**都线性相乘**，最后编一次 sRGB。
            let tint = paint.tint;
            for (d, c) in depth_row.iter_mut().zip(color_row.iter_mut()) {
                if !(z <= *d) {
                    if write_depth {
                        *d = z;
                    }
                    // 透视还原：`attr = (attr/w) / (1/w)`；`iw` 为屏幕重心累加的 1/w。
                    let inv_w = if iw > 0.0 { 1.0 / iw } else { 0.0 };
                    let r = rw * inv_w;
                    let g = gw * inv_w;
                    let b_ = bw * inv_w;
                    let u = uw * inv_w;
                    let v_uv = vw * inv_w;
                    let s = paint.image.sample([u, v_uv]);
                    let tex = [
                        (s[0] * tint[0]).clamp(0.0, 1.0),
                        (s[1] * tint[1]).clamp(0.0, 1.0),
                        (s[2] * tint[2]).clamp(0.0, 1.0),
                    ];
                    // 顶点光照为线性值才参与相乘；没有线性值的图元（本模块不出这条）按 1 算。
                    let light = if linear.is_some() && paint.modulate {
                        [r, g, b_]
                    } else {
                        [1.0, 1.0, 1.0]
                    };
                    *c = pack_linear(light[0] * tex[0], light[1] * tex[1], light[2] * tex[2]);
                    written += 1;
                }
                z += dz;
                iw += diw;
                rw += drw;
                gw += dgw;
                bw += dbw;
                uw += duw;
                vw += dvw;
            }
        } else if let Some(packed) = flat {
            // 平三角形：内层只剩「深度比较 + 存常量」。
            for (d, c) in depth_row.iter_mut().zip(color_row.iter_mut()) {
                if !(z <= *d) {
                    if write_depth {
                        *d = z;
                    }
                    *c = packed;
                    written += 1;
                }
                z += dz;
            }
        } else {
            for (d, c) in depth_row.iter_mut().zip(color_row.iter_mut()) {
                // reverse-Z：z 越大越近，所以「不大于已有深度」就丢掉。
                // 方向与符号约定：深度缓冲清 `0`（最远）、比较「大 = 近」；写成「小 = 近」会让远处盖住近处。
                if !(z <= *d) {
                    if write_depth {
                        *d = z;
                    }
                    // 透视还原：`r/g/b = (attr/w) / (1/w)`；平三角形走上面的 flat 快路径，
                    // 到这里的都是三顶点颜色不同、必须逐像素校正的三角形。
                    let inv_w = if iw > 0.0 { 1.0 / iw } else { 0.0 };
                    let r = rw * inv_w;
                    let g = gw * inv_w;
                    let b_ = bw * inv_w;
                    // 线性三角形在这里编一次 sRGB（分支整个三角形恒定，预测器吃掉）。
                    *c = if linear.is_some() {
                        pack_linear(r, g, b_)
                    } else {
                        pack_levels(r, g, b_)
                    };
                    written += 1;
                }
                z += dz;
                iw += diw;
                rw += drw;
                gw += dgw;
                bw += dbw;
            }
        }
    }
    written
}

/// 一条边化成 `px` 的一次函数：`f(px) = k + h·py + g·px`（**未乘** `inv_area`）。
///
/// 为什么能这样拆：半空间函数 `edge(a→b, px, py) = (b.x−a.x)(py−a.y) − (b.y−a.y)(px−a.x)`
/// 对 `px` 线性、对 `py` 也线性，系数可以直接从两个端点读出来，不用每个像素重算叉积。
struct EdgeLine {
    k: f32,
    h: f32,
    g: f32,
}

impl EdgeLine {
    fn new(p: ScreenVertex, q: ScreenVertex) -> Self {
        let (u, v) = (q.x - p.x, q.y - p.y);
        Self {
            k: v * p.x - u * p.y,
            h: u,
            g: -v,
        }
    }

    #[inline]
    fn at(&self, px: f32, py: f32) -> f32 {
        self.k + self.h * py + self.g * px
    }
}

/// 解出「这一行里三个半空间都 ≥ 0」的 `px` 区间（屏幕像素坐标，未取整）。
///
/// 每条边在固定行上是 `inv_area × (P + Q·px)`，`Q` 的符号决定它是左界还是右界；
/// 三条边的区间相交（三角形是凸的，所以交集是一段）。空行返回 `None`。
fn span_x(e: &[EdgeLine; 3], inv_area: f32, py: f32) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY);
    for edge in e {
        let p = inv_area * (edge.k + edge.h * py);
        let q = inv_area * edge.g;
        // 不等式是 `p + q·px ≥ 0`：`q > 0` 给的是**下界**，`q < 0` 除过去要变号，给的是**上界**。
        if q > 0.0 {
            lo = lo.max(-p / q);
        } else if q < 0.0 {
            hi = hi.min(-p / q);
        } else if p < 0.0 {
            // 这条边与当前行平行，且整行都在它的外侧。
            return None;
        }
    }
    if lo > hi {
        return None;
    }
    Some((lo, hi))
}

// 原先这里的 `edge_xy`（逐像素半空间叉积）已删除：内层改成按行解出跨度 + 行内增量推进
// （见 [`fill_band`]），逐像素不再算叉积，那份实现也不再有任何调用点。

// 原先这里有一份本地 4×4 乘法（`Mat4` 没有 `Mul` 时的临时替代）。`core::math::Mat4` 已补
// `impl Mul for Mat4`，两处调用点改为 `*view_projection * *model`，本函数已删除。

/// 把一个世界空间点投影成屏幕顶点；在相机背后时返回 `None`。
///
/// 光栅器内部与「自己攒几何来画」的调用方（离线烘焙的地面格点、屏幕空间贴图预览）
/// 共用这一处：手写一遍 `mvp * (x,y,z,1)` 再除 `w` 的结果差一个 `w` 符号或一个 `0.5`
/// 就会整块错位，且不报错。
pub fn project(mvp: Mat4, p: Vec3, width: u32, height: u32) -> Option<ScreenVertex> {
    let clip = mvp.mul_vec4(Vec4::new(p.x, p.y, p.z, 1.0));
    screen_vertex(clip, width, height)
}

/// 裁剪空间点 → 屏幕顶点（`w <= eps` 或坐标非有限返回 `None`）。
///
/// `project` 与 `draw_line3` 的裁剪端点共用这一处 NDC→屏幕换算，不另写第二份。
/// 网格通路需要保留 `w<=eps` 顶点的 `clip` 做近平面求交，走 [`ScreenVertex::from_clip`]。
fn screen_vertex(clip: Vec4, width: u32, height: u32) -> Option<ScreenVertex> {
    if !clip.w.is_finite() || clip.w <= W_EPSILON {
        return None;
    }
    let v = ScreenVertex::from_clip(clip, width, height);
    if !v.x.is_finite() || !v.y.is_finite() {
        return None;
    }
    Some(v)
}

/// 一个三角形被近、远两个平行平面裁剪后，多边形顶点数的上界。
///
/// 三角形与一个半空间相交至多增加 1 个顶点；两个平行平面（近+远）的交集仍是凸多边形，
/// 实际至多 4 个顶点。留 6 是 Sutherland–Hodgman 单平面通用上界，避免边界退化时越界。
const CLIP_POLY_CAP: usize = 6;

/// 近/远平面裁剪：把三角形在裁剪空间裁成凸多边形，输出按原绕序排列的顶点。
///
/// 返回写入 `out` 的顶点数：`3` = 未被裁，`4` = 被近/远平面切出一个四边形，
/// `0`/`1`/`2` = 完全在近或远平面外（含整三角在相机后）。
///
/// 口径（反向 Z、深度 `0..1`，规范 `00_doc/00_必读/03_geom23 USD 规范.md` §27.4）：
/// - 近平面：`z_ndc <= 1` ⇔ `z_clip <= w`，有符号距离 `d = w - z`，内侧 `d >= 0`；
/// - 远平面：`z_ndc >= 0` ⇔ `z_clip >= 0`，有符号距离 `d = z`，内侧 `d >= 0`。
///
/// 投影矩阵的具体系数见 `core/src/math/projection.rs`（有限远：
/// `z_clip = znear/(zfar-znear)·z_view + znear·zfar/(zfar-znear)`、`w = -z_view`，
/// 故近平面 `z_clip=w`、远平面 `z_clip=0`；无限远时远平面恒在 `z=0` 之外，裁剪为空操作）。
/// 注意 `DepthRange::MinusOneToOne` 的远平面是 `z_clip >= -w`，但软目标深度固定 `0..1`
/// （[`SoftTarget`] 清 0、[`ScreenVertex::z`] 夹到 `[0,1]`），不使用该变体。
fn clip_near_far(
    a: ScreenVertex,
    b: ScreenVertex,
    c: ScreenVertex,
    width: u32,
    height: u32,
    out: &mut [ScreenVertex; CLIP_POLY_CAP],
) -> usize {
    let src = [a, b, c, a, b, c];
    let mut mid = [a; CLIP_POLY_CAP];
    // 近平面。
    let n1 = clip_plane(&src, 3, &mut mid, |v| v.clip.w - v.clip.z, width, height);
    // 远平面。
    clip_plane(&mid, n1, out, |v| v.clip.z, width, height)
}

/// Sutherland–Hodgman 单平面裁剪：对每条边按有符号距离 `dist` 判内外，
/// 内→外/外→内时在边上求交点，交点与属性用同一参数 `t` 线性插值。
///
/// `poly` 是上一轮的多边形（前 `n` 个有效），结果写入 `out`，返回顶点数。
fn clip_plane(
    poly: &[ScreenVertex],
    n: usize,
    out: &mut [ScreenVertex],
    dist: impl Fn(&ScreenVertex) -> f32,
    width: u32,
    height: u32,
) -> usize {
    if n == 0 {
        return 0;
    }
    let mut m = 0usize;
    let mut prev = poly[n - 1];
    let mut prev_d = dist(&prev);
    let mut prev_in = prev_d >= 0.0;
    for i in 0..n {
        let cur = poly[i];
        let cur_d = dist(&cur);
        let cur_in = cur_d >= 0.0;
        if cur_in {
            if !prev_in {
                // 外→内：先加边与平面的交点，再加当前内点。
                let t = prev_d / (prev_d - cur_d);
                out[m] = clip_intersect(prev, cur, t, width, height);
                m += 1;
            }
            out[m] = cur;
            m += 1;
        } else if prev_in {
            // 内→外：只加交点。
            let t = prev_d / (prev_d - cur_d);
            out[m] = clip_intersect(prev, cur, t, width, height);
            m += 1;
        }
        prev = cur;
        prev_d = cur_d;
        prev_in = cur_in;
    }
    m
}

/// 边上参数 `t`（`0=prev`、`1=cur`）处的裁剪交点：clip 坐标、颜色、UV 同参线性插值，
/// 再透视除法得到屏幕坐标。交点必在近/远平面上（`w>0`），除法安全。
fn clip_intersect(
    a: ScreenVertex,
    b: ScreenVertex,
    t: f32,
    width: u32,
    height: u32,
) -> ScreenVertex {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    let clip = Vec4::new(
        lerp(a.clip.x, b.clip.x),
        lerp(a.clip.y, b.clip.y),
        lerp(a.clip.z, b.clip.z),
        lerp(a.clip.w, b.clip.w),
    );
    let channel = |x: u8, y: u8| {
        (lerp(x as f32, y as f32).round().clamp(0.0, 255.0)) as u8
    };
    let mut v = ScreenVertex::from_clip(clip, width, height);
    v.color = Color::rgba(
        channel(a.color.r, b.color.r),
        channel(a.color.g, b.color.g),
        channel(a.color.b, b.color.b),
        channel(a.color.a, b.color.a),
    );
    v.uv = [
        lerp(a.uv[0], b.uv[0]),
        lerp(a.uv[1], b.uv[1]),
    ];
    // 线性色同样按 `t` 插值（裁剪点也是顶点，插值域必须与其余顶点一致）；
    // 两端都是线性才有交点色，否则保持 `None`（8 位口径，行为不变）。
    v.lin = match (a.lin, b.lin) {
        (Some(x), Some(y)) => Some([
            lerp(x[0], y[0]),
            lerp(x[1], y[1]),
            lerp(x[2], y[2]),
        ]),
        _ => None,
    };
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::rgb(255, 0, 0);
    const WHITE: Color = Color::WHITE;
    const BLACK: Color = Color::BLACK;

    #[test]
    fn irradiance_is_the_same_formula_the_raster_uses() {
        // 白光正上方、强度 0.5：可见比例 0.5 → 单通道 0.25；环境光另加。
        let white = Light::Distant(crate::light::Distant::new(Vec3::Y, WHITE, 0.5));
        let d = white.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 0.5);
        assert!((d[0] - 0.25).abs() < 1e-6 && (d[2] - 0.25).abs() < 1e-6);
        let dome = crate::light::Dome::new(WHITE, 0.3);
        let t = white.irradiance(Vec3::ZERO, Vec3::Y, 0.5, &dome);
        assert!((t[0] - 0.55).abs() < 1e-6, "总辐照度 = 环境光 + 漫反射项");

        // 背光面：漫反射项为 0，只剩 Dome 环境光（= 光栅器画出来的底色）。
        assert_eq!(white.irradiance(Vec3::ZERO, -Vec3::Y, 1.0, &dome), [0.3, 0.3, 0.3]);
        assert_eq!(
            white.diffuse_irradiance(Vec3::ZERO, -Vec3::Y, 1.0),
            [0.0, 0.0, 0.0]
        );

        // 可见比例被夹到 0..1；颜色按通道乘进漫反射项。
        let orange = Light::Distant(crate::light::Distant::new(Vec3::Y, Color::rgb(255, 0, 0), 1.0));
        let d = orange.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 2.0);
        assert!(
            (d[0] - 1.0).abs() < 1e-6 && d[1] == 0.0,
            "可见比例 >1 时按 1 算"
        );

        // 单灯白光、可见比例 1 时，着色只剩「环境光 + 灯项 × f_r」：`f_r` 走 `brdf`，
        // 漫反射里带 1/π，镜面另有一小项（F0 = 0.04）。
        let lamp = white.diffuse_irradiance(Vec3::ZERO, Vec3::Y, 1.0);
        let s = crate::pipeline::SurfaceParams {
            metallic: 0.0,
            roughness: 1.0,
            ..Default::default()
        };
        let shade = shade_surface(
            WHITE,
            &[white, Light::Dome(crate::light::Dome::new(WHITE, 0.2))],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::Z * 1.0e3,
            s,
        );
        let px = pack(shade);
        let red = ((px >> 16) & 0xFF) as f32 / 255.0;
        let amb = 0.2;
        // 只按「漫反射量级」核对：必须比纯环境光亮，且远小于「环境光 + 灯项」的线性叠加
        // （少了 1/π 就会超过后者，这正是光栅曾经比光追亮三倍多的原因）。
        assert!(red >= amb, "有灯时必须比纯环境光亮：{red}");
        assert!(
            red < (amb + lamp[0]).min(1.0),
            "1/π 必须真的除进去：{red} vs {}",
            (amb + lamp[0]).min(1.0)
        );
    }

    fn tri(
        a: (f32, f32, f32),
        b: (f32, f32, f32),
        c: (f32, f32, f32),
        color: Color,
    ) -> [ScreenVertex; 3] {
        [
            ScreenVertex::new(a.0, a.1, a.2, color),
            ScreenVertex::new(b.0, b.1, b.2, color),
            ScreenVertex::new(c.0, c.1, c.2, color),
        ]
    }

    /// 顶点缓存（每顶点只变换/着色一次）不得改变画面：同一几何「索引网格」与
    /// 「每三角形三个顶点（顶点重复）」画出来必须逐像素、逐深度相同。
    #[test]
    fn indexed_mesh_matches_duplicated_vertices() {
        let n = 12usize;
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        for gy in 0..=n {
            for gx in 0..=n {
                let x = -0.8 + 1.6 * gx as f32 / n as f32;
                let y = -0.8 + 1.6 * gy as f32 / n as f32;
                // 抖一点 z 和法线，避免整块平面让深度比较退化。
                let z = 0.5 + 0.02 * ((gx * 13 + gy * 7) % 5) as f32 / 5.0;
                positions.push([x, y, z]);
                normals.push([0.1 * (gx as f32 / n as f32), 0.1, 1.0]);
            }
        }
        let mut indices = Vec::new();
        for gy in 0..n {
            for gx in 0..n {
                let i = (gy * (n + 1) + gx) as u32;
                let (right, down) = (i + 1, i + (n as u32 + 1));
                indices.extend_from_slice(&[i, right, down, right, down + 1, down]);
            }
        }
        // 展开版：每个三角形自带三个顶点。
        let mut dup_pos = Vec::new();
        let mut dup_nor = Vec::new();
        let mut dup_idx = Vec::new();
        for tri in indices.chunks_exact(3) {
            for &i in tri {
                dup_pos.push(positions[i as usize]);
                dup_nor.push(normals[i as usize]);
                dup_idx.push((dup_pos.len() - 1) as u32);
            }
        }
        let light = Light::Distant(crate::light::Distant::default());
        let identity = Mat4::IDENTITY;

        let mut a = SoftRenderer::new(96, 96);
        a.set_threads(1);
        a.begin_frame(BLACK);
        let with_dome = [light, Light::Dome(crate::light::Dome::new(WHITE, 0.18))];
        a.draw_mesh_lit(
            &MeshView::new(&positions, &normals, &indices),
            &identity,
            &identity,
            &with_dome,
            RED,
        );

        let mut b = SoftRenderer::new(96, 96);
        b.set_threads(1);
        b.begin_frame(BLACK);
        b.draw_mesh_lit(
            &MeshView::new(&dup_pos, &dup_nor, &dup_idx),
            &identity,
            &identity,
            &with_dome,
            RED,
        );

        assert_eq!(a.stats().triangles, b.stats().triangles, "三角形数不同");
        assert!(a.stats().pixels > 0, "必须真的画出东西");
        assert_eq!(a.target().pixels(), b.target().pixels(), "顶点缓存改了像素");
        assert_eq!(
            a.target().depth_output(),
            b.target().depth_output(),
            "顶点缓存改了深度"
        );
    }

    /// 行带并行必须与串行**逐像素一致**：同样的三角形、同样的顺序，深度比较不能因为
    /// 「谁先跑」而变。这条测试就是防止以后有人把行带切成「按三角形分派」。
    #[test]
    fn banded_fill_matches_serial_fill_exactly() {
        let (w, h) = (160usize, 128usize);
        // 200 个互相重叠的大三角形：既踩覆盖，也踩深度比较（后画的更近/更远都有）。
        let mut tris = Vec::new();
        let mut seed = 0x1234_5678u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        for i in 0..200 {
            let (x0, y0) = (next() * w as f32 * 0.8, next() * h as f32 * 0.8);
            let (x1, y1) = (x0 + next() * w as f32 * 0.5, y0 + next() * h as f32 * 0.5);
            let (x2, y2) = (x0 + next() * w as f32 * 0.5, y0 - next() * h as f32 * 0.3);
            let z = 0.2 + next() * 0.7;
            let color = Color::rgb((i % 256) as u8, ((i * 7) % 256) as u8, 32);
            if let Some(t) = Tri::clip(
                ScreenVertex::new(x0, y0, z, color),
                ScreenVertex::new(x1, y1, z, color),
                ScreenVertex::new(x2, y2, z, color),
                Cull::None,
                w as u32,
                h as u32,
            ) {
                tris.push(t);
            }
        }
        assert!(tris.len() > 64, "测试自己要够多三角形，才会走并行那条路");

        // 串行参考：逐个三角形、从头到尾一遍。
        let mut ref_color = vec![0xFF00_0000u32; w * h];
        let mut ref_depth = vec![0f32; w * h];
        for t in &tris {
            fill_band(t, w, 0, &mut ref_color, &mut ref_depth, true, None);
        }

        // 并行：同一批三角形、同一块缓冲，从同样的初值出发。
        let mut r = SoftRenderer::new(w as u32, h as u32);
        r.target.color = ref_color.clone();
        r.target.depth = ref_depth.clone();
        r.fill_tris(&tris, None);

        assert_eq!(r.target.color, ref_color, "色缓冲必须逐像素相同");
        assert_eq!(r.target.depth, ref_depth, "深度缓冲必须逐像素相同");
    }

    /// 案例同量级的一次绘制：2560×1600 目标、50 万三角形（≈ 每三角形 6 像素，与
    /// 「5 个球 × 10 万三角」的案例同一个比例，因此顶点阶段与填充阶段各占多少能看出来）。
    ///
    /// 跑法：`cargo test -p geom23-render --release --lib bench_case_draw -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_case_draw() {
        let (w, h) = (2560u32, 1600u32);
        let n = 500usize; // 500×500 格 = 50 万三角形、50.1 万顶点（顶点被 6 个三角共用）
        let mut positions = Vec::with_capacity((n + 1) * (n + 1));
        let mut normals = Vec::with_capacity((n + 1) * (n + 1));
        for gy in 0..=n {
            for gx in 0..=n {
                let x = -1.0 + 2.0 * gx as f32 / n as f32;
                let y = -1.0 + 2.0 * gy as f32 / n as f32;
                positions.push([x, y, 0.5]);
                normals.push([0.0, 0.0, 1.0]);
            }
        }
        let mut indices = Vec::with_capacity(n * n * 6);
        for gy in 0..n {
            for gx in 0..n {
                let i = (gy * (n + 1) + gx) as u32;
                let (right, down) = (i + 1, i + (n as u32 + 1));
                indices.extend_from_slice(&[i, right, down, right, down + 1, down]);
            }
        }
        let mesh = MeshView::new(&positions, &normals, &indices);
        let light = Light::Distant(crate::light::Distant::default());
        let lit = [light, Light::Dome(crate::light::Dome::new(WHITE, 0.18))];

        for threads in [1usize, 2, 4, 8, 16] {
            let mut r = SoftRenderer::new(w, h);
            r.set_threads(threads);
            // 预热一遍（首遍含缓冲分配）。
            r.begin_frame(BLACK);
            r.draw_mesh_lit(&mesh, &Mat4::IDENTITY, &Mat4::IDENTITY, &lit, WHITE);
            let start = std::time::Instant::now();
            r.begin_frame(BLACK);
            r.draw_mesh_lit(&mesh, &Mat4::IDENTITY, &Mat4::IDENTITY, &lit, WHITE);
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            println!(
                "threads {threads:>2}: {ms:8.1} ms  ({} 三角形 / {} 像素)",
                r.stats().triangles,
                r.stats().pixels
            );
        }
    }

    /// 行带并行的吞吐基准（不进常规测试：要几十秒）。
    ///
    /// 跑法：`cargo test -p geom23-render --release --lib bench_banded_fill -- --ignored --nocapture`
    ///
    /// 为什么要它：窗口里那套「实测帧时间」会被自重绘、切档、别处的编译抢核污染，
    /// 想判断线程数该取几得在纯光栅化上量。
    #[test]
    #[ignore]
    fn bench_banded_fill() {
        // 与案例同量级：2560×1600 目标，9 遍绘制（地面 + 8 个覆盖层），每遍约 6 万个三角形。
        let (w, h) = (2560u32, 1600u32);
        let n = 173usize; // 173×173 格 ≈ 5.98 万三角形
        let mut meshes = Vec::new();
        for layer in 0..9 {
            let z = 0.50 + layer as f32 * 0.01;
            let mut positions = Vec::with_capacity((n + 1) * (n + 1));
            let mut normals = Vec::with_capacity((n + 1) * (n + 1));
            for gy in 0..=n {
                for gx in 0..=n {
                    let x = -1.0 + 2.0 * gx as f32 / n as f32;
                    let y = -1.0 + 2.0 * gy as f32 / n as f32;
                    positions.push([x, y, z]);
                    normals.push([0.0, 0.0, 1.0]);
                }
            }
            let mut indices = Vec::with_capacity(n * n * 6);
            for gy in 0..n {
                for gx in 0..n {
                    let i = (gy * (n + 1) + gx) as u32;
                    let right = i + 1;
                    let down = i + (n as u32 + 1);
                    let down_right = down + 1;
                    indices.extend_from_slice(&[i, right, down, right, down_right, down]);
                }
            }
            meshes.push((positions, normals, indices));
        }
        let views: Vec<MeshView<'_>> = meshes
            .iter()
            .map(|(p, nrm, idx)| MeshView::new(p, nrm, idx))
            .collect();

        println!("meshes built: {} 层", views.len());
        for threads in [1usize, 2, 4, 8, 16] {
            let mut r = SoftRenderer::new(w, h);
            r.set_threads(threads);
            println!("warmup threads {threads}");
            // 预热一次（首遍包含缓冲分配）。
            r.begin_frame(BLACK);
            for view in &views {
                r.draw_mesh_surface(
                    view,
                    &Mat4::IDENTITY,
                    &Mat4::IDENTITY,
                    &[Light::Dome(crate::light::Dome::new(WHITE, 0.5))],
                    WHITE,
                    crate::pipeline::SurfaceParams::default(),
                );
            }
            let start = std::time::Instant::now();
            r.begin_frame(BLACK);
            for view in &views {
                r.draw_mesh_surface(
                    view,
                    &Mat4::IDENTITY,
                    &Mat4::IDENTITY,
                    &[Light::Dome(crate::light::Dome::new(WHITE, 0.5))],
                    WHITE,
                    crate::pipeline::SurfaceParams::default(),
                );
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            println!(
                "threads {threads:>2}: {ms:8.1} ms  ({} 三角形 / {} 像素)",
                r.stats().triangles,
                r.stats().pixels
            );
        }
    }

    #[test]
    fn textured_draw_samples_image_per_pixel() {
        // 2×1 贴图：左红右绿（线性）；全屏四边形 UV 0..1，tex 模式应左右出不同色。
        let mut img = TextureImage::new(2, 1);
        img.px[0] = [1.0, 0.0, 0.0, 1.0];
        img.px[1] = [0.0, 1.0, 0.0, 1.0];
        let positions = [
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let indices = [0u32, 1, 2, 0, 2, 3];
        let mesh = MeshView::new(&positions, &normals, &indices).with_uvs(&uvs);
        let mut r = SoftRenderer::new(16, 16);
        r.begin_frame(BLACK);
        let id = Mat4::IDENTITY;
        r.draw_mesh_unlit_textured(&mesh, &id, &id, [1.0, 1.0, 1.0], &img);
        let left = r.target().pixel(3, 8).unwrap();
        let right = r.target().pixel(12, 8).unwrap();
        let (lr, lg) = (((left >> 16) & 0xFF) as u32, ((left >> 8) & 0xFF) as u32);
        let (rr, rg) = (((right >> 16) & 0xFF) as u32, ((right >> 8) & 0xFF) as u32);
        assert!(lr > 200 && lg < 80, "左侧应为红色，得到 {lr},{lg}");
        assert!(rr < 80 && rg > 200, "右侧应为绿色，得到 {rr},{rg}");

        // 光照贴图通路：同样能画出像素（至少不崩、不空）。
        let mut lit = SoftRenderer::new(16, 16);
        lit.begin_frame(BLACK);
        lit.set_eye(Vec3::new(0.0, 0.0, 5.0));
        lit.draw_mesh_surface_textured(
            &mesh,
            &id,
            &id,
            &[
                Light::Distant(crate::light::Distant::default()),
                Light::Dome(crate::light::Dome::new(WHITE, 0.5)),
            ],
            [1.0, 1.0, 1.0],
            crate::pipeline::SurfaceParams::default(),
            &img,
        );
        assert!(lit.stats().pixels > 0);
    }

    #[test]
    fn clear_paints_every_pixel_and_resets_depth() {
        let mut target = SoftTarget::new(4, 3);
        target.depth[0] = 0.5;
        target.clear(RED);
        assert_eq!(target.pixels().len(), 12);
        assert!(target.pixels().iter().all(|p| *p == pack(RED)));
        // 清成「最远」＝ 0.0（reverse-Z，与 `render::Camera` 同向）。
        assert!(target.depth_output().iter().all(|d| *d == 0.0));
    }

    #[test]
    fn one_triangle_covers_its_interior() {
        let mut r = SoftRenderer::new(16, 16);
        r.begin_frame(BLACK);
        // 这条只验覆盖，不验剔除：§27.3 的缺省是 `Cull::Back`，这里显式放开两面，
        // 免得测试三角形换个绕序就变成「测剔除」。
        r.set_cull(Cull::None);
        // 覆盖左上角 (0,0)-(8,8) 的下半三角。
        let [a, b, c] = tri((0.0, 0.0, 0.5), (8.0, 0.0, 0.5), (0.0, 8.0, 0.5), WHITE);
        r.draw_triangle(a, b, c);

        // 三角形内部：贴着斜边的左下侧。
        assert_eq!(r.target().pixel(1, 1), Some(pack(WHITE)));
        // 斜边另一侧不应被写。
        assert_eq!(r.target().pixel(7, 7), Some(pack(BLACK)));
        assert!(r.stats().pixels > 0);
        assert_eq!(r.stats().triangles, 1);
    }

    #[test]
    fn depth_test_keeps_the_nearer_fragment_regardless_of_order() {
        // reverse-Z：0.9 近、0.2 远。这条必须能区分方向——旧版本对两种约定都通过，
        // 等于没测（两条路径都只剩最后一个画的），所以这里断言「近的赢」而不是「白的赢」。
        let near = tri((0.0, 0.0, 0.9), (8.0, 0.0, 0.9), (0.0, 8.0, 0.9), RED);
        let far = tri((0.0, 0.0, 0.2), (8.0, 0.0, 0.2), (0.0, 8.0, 0.2), WHITE);

        let mut r = SoftRenderer::new(8, 8);
        r.begin_frame(BLACK);
        r.set_cull(Cull::None);
        r.draw_triangle(near[0], near[1], near[2]);
        r.draw_triangle(far[0], far[1], far[2]);
        assert_eq!(r.target().pixel(1, 1), Some(pack(RED)), "远的不能盖住近的");

        let mut r = SoftRenderer::new(8, 8);
        r.begin_frame(BLACK);
        r.set_cull(Cull::None);
        r.draw_triangle(far[0], far[1], far[2]);
        r.draw_triangle(near[0], near[1], near[2]);
        assert_eq!(r.target().pixel(1, 1), Some(pack(RED)), "近的必须覆盖远的");
    }

    #[test]
    fn degenerate_triangle_is_counted_and_writes_nothing() {
        let mut r = SoftRenderer::new(8, 8);
        r.begin_frame(BLACK);
        let before = r.stats();
        r.draw_triangle(
            ScreenVertex::new(1.0, 1.0, 0.5, WHITE),
            ScreenVertex::new(4.0, 4.0, 0.5, WHITE),
            ScreenVertex::new(7.0, 7.0, 0.5, WHITE),
        );
        assert_eq!(r.stats().culled, before.culled + 1);
        assert_eq!(r.stats().pixels, 0);
        assert_eq!(r.target().pixel(4, 4), Some(pack(BLACK)));
    }

    #[test]
    fn offscreen_triangle_does_not_write_out_of_bounds() {
        let mut r = SoftRenderer::new(8, 8);
        r.begin_frame(BLACK);
        let [a, b, c] = tri(
            (-4096.0, -4096.0, 0.5),
            (64.0, -4096.0, 0.5),
            (-4096.0, 64.0, 0.5),
            WHITE,
        );
        // 不该 panic；覆盖到的像素都合法。
        r.draw_triangle(a, b, c);
        assert_eq!(r.target().pixels().len(), 64);
    }

    #[test]
    fn back_cull_drops_exactly_one_winding() {
        let mut r = SoftRenderer::new(16, 16);
        r.begin_frame(BLACK);
        let [a, b, c] = tri((0.0, 0.0, 0.5), (8.0, 0.0, 0.5), (0.0, 8.0, 0.5), WHITE);
        r.set_cull(Cull::Back);
        // 两个绕序里恰好一个是背面：屏幕 y 向下时正面有向面积为负，这条约定不许靠记忆，
        // 所以断言只写「有一个被剔、另一个真的写了像素」。
        r.draw_triangle(a, b, c);
        r.draw_triangle(c, b, a);
        assert_eq!(r.stats().culled, 1, "两个绕序里必须恰好剔掉一个");
        assert!(r.stats().pixels > 0, "留下来的那个绕序必须真的画出像素");
    }

    #[test]
    fn mesh_view_reports_counts_and_skips_out_of_range_indices() {
        let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let normals = [[0.0, 0.0, 1.0]; 3];
        let indices = [0u32, 1, 2, 0, 1, 99];
        let mesh = MeshView::new(&positions, &normals, &indices);
        assert_eq!(mesh.vertex_count(), 3);
        assert_eq!(mesh.triangle_count(), 2);

        // 全屏清成黑，画一个 1×1 视口大小的三角形；越界索引那个三角形应被跳过。
        let mut r = SoftRenderer::new(2, 2);
        r.begin_frame(BLACK);
        let identity = Mat4::IDENTITY;
        r.draw_mesh(
            &mesh,
            &identity,
            &identity,
            Light::Distant(crate::light::Distant::default()),
            WHITE,
        );
        // 第二个三角形索引越界被跳过，所以只提交了一个三角形。
        assert_eq!(r.stats().triangles, 1);
    }

    #[test]
    fn resize_reuses_buffers_and_keeps_size_consistent() {
        let mut target = SoftTarget::new(4, 4);
        let capacity = target.pixels().len();
        target.resize(4, 4);
        assert_eq!(
            target.pixels().len(),
            capacity,
            "同尺寸 resize 不应重建缓冲"
        );
        target.resize(8, 2);
        assert_eq!(target.width(), 8);
        assert_eq!(target.height(), 2);
        assert_eq!(target.pixels().len(), 16);
        target.clear(RED);
        assert!(target.pixels().iter().all(|p| *p == pack(RED)));
    }

    #[test]
    fn single_white_light_matches_the_old_single_light_path() {
        // 加多灯以后老案例画面必须逐位不变：白光单灯走 `draw_mesh` 与走 `draw_mesh_lit`
        // 得到同一块像素。这条是「扩展不改变既有行为」的唯一证据，别删。
        let positions = [[-0.6, -0.6, 0.5], [0.6, -0.6, 0.5], [0.0, 0.6, 0.5]];
        let normals = [[0.0, 0.0, 1.0]; 3];
        let indices = [0u32, 1, 2];
        let mesh = MeshView::new(&positions, &normals, &indices);
        let identity = Mat4::IDENTITY;
        let light = Light::Distant(crate::light::Distant::default());

        let mut a = SoftRenderer::new(32, 32);
        a.begin_frame(BLACK);
        a.draw_mesh(&mesh, &identity, &identity, light, RED);

        let mut b = SoftRenderer::new(32, 32);
        b.begin_frame(BLACK);
        b.draw_mesh_lit(&mesh, &identity, &identity, &[light], RED);

        assert_eq!(a.target().pixels(), b.target().pixels());
        assert!(
            a.stats().pixels > 0,
            "三角形必须真的画出来，否则这条测试是空转"
        );
    }

    #[test]
    fn depth_write_off_paints_but_keeps_depth() {
        let mut r = SoftRenderer::new(8, 8);
        r.begin_frame(BLACK);
        r.set_cull(Cull::None);
        r.set_depth_write(false);
        let [a, b, c] = tri((0.0, 0.0, 0.9), (8.0, 0.0, 0.9), (0.0, 8.0, 0.9), RED);
        r.draw_triangle(a, b, c);
        assert_eq!(r.target().pixel(1, 1), Some(pack(RED)), "颜色照写");
        assert!(
            r.target().depth_output().iter().all(|d| *d == 0.0),
            "深度不写"
        );
    }

    #[test]
    fn cull_front_keeps_the_world_ccw_winding() {
        let mut r = SoftRenderer::new(16, 16);
        r.begin_frame(BLACK);
        let [a, b, c] = tri((0.0, 0.0, 0.5), (8.0, 0.0, 0.5), (0.0, 8.0, 0.5), WHITE);
        r.set_cull(Cull::Front);
        r.draw_triangle(a, b, c);
        assert_eq!(r.stats().culled, 0, "正绕序在 Cull::Front 下必须留下");
        assert!(r.stats().pixels > 0);
        r.draw_triangle(c, b, a);
        assert_eq!(r.stats().culled, 1, "反绕序在 Cull::Front 下必须被剔");
    }

    /// 规范 §29.2 / §19 的 `double_sided_keeps_the_same_visible_set_on_every_path`：
    /// 双面 = **关剔除 + 按 `n·(eye − p) < 0` 翻法线**，不是「画两遍」；两档可见三角形相同。
    #[test]
    fn double_sided_keeps_the_same_visible_set_on_every_path() {
        use crate::pipeline::SurfaceParams;
        // 同一个三角形两种绕序（屏幕 y 向下）：`[0,1,2]` 是正面（有向面积为负），`[0,2,1]` 是背面。
        // 法线随绕序自洽——背面的法线朝背离观察者，这正是真实网格的形态；
        // 若拿「绕序反面 + 法线朝观察者」这种自相矛盾的网格去测，翻法线会把光算反。
        let positions = [[-0.6f32, -0.6, 0.5], [0.6, -0.6, 0.5], [0.0, 0.6, 0.5]];
        let front_normals = [[0.0f32, 0.0, 1.0]; 3];
        let back_normals = [[0.0f32, 0.0, -1.0]; 3];
        let front_idx = [0u32, 1, 2];
        let back_idx = [0u32, 2, 1];
        let front = MeshView::new(&positions, &front_normals, &front_idx);
        let back = MeshView::new(&positions, &back_normals, &back_idx);
        let light = [Light::Distant(crate::light::Distant::new(
            Vec3::Y, WHITE, 0.6,
        ))];
        let id = Mat4::IDENTITY;
        let eye = Vec3::new(0.0, 0.0, 5.0);

        // 单面：正面留下，背面被剔（缺省 `Cull::Back`，§27.3）。
        let mut single = SoftRenderer::new(32, 32);
        single.set_eye(eye);
        single.begin_frame(BLACK);
        single.draw_mesh_surface(
            &front,
            &id,
            &id,
            &light,
            WHITE,
            SurfaceParams::default(),
        );
        assert!(single.stats().pixels > 0, "正面单面必须画出来");
        assert_eq!(single.stats().culled, 0, "正面单面不许被剔");
        let front_color = single.target().color.clone();

        single.begin_frame(BLACK);
        single.draw_mesh_surface(&back, &id, &id, &light, WHITE, SurfaceParams::default());
        assert_eq!(single.stats().culled, 1, "背面单面必须被剔");
        assert_eq!(single.stats().pixels, 0, "被剔的三角形一个像素都不许写");

        // 双面：背面不剔，法线翻回观察者后逐像素与「单面正面」一致。
        let two_sided = SurfaceParams::default().with_double_sided(true);
        let mut two = SoftRenderer::new(32, 32);
        two.set_eye(eye);
        two.begin_frame(BLACK);
        two.draw_mesh_surface(&back, &id, &id, &light, WHITE, two_sided);
        assert_eq!(two.stats().culled, 0, "双面不许剔背面");
        assert_eq!(
            two.target().color,
            front_color,
            "翻法线后必须与正面逐像素一致（两档同一幅画）"
        );

        // 覆盖只活这一件：同一帧里下一件走单面，必须还按缺省剔背面。
        two.begin_frame(BLACK);
        two.draw_mesh_surface(&back, &id, &id, &light, WHITE, two_sided);
        two.draw_mesh_surface(&back, &id, &id, &light, WHITE, SurfaceParams::default());
        assert_eq!(two.cull(), Cull::Back, "双面覆盖必须还给单面口径");
        assert_eq!(two.stats().culled, 1, "第二遍是单面，必须按缺省剔背面");
    }

    #[test]
    fn write_ppm_emits_p6_header_and_one_triple_per_pixel() {
        let mut target = SoftTarget::new(4, 2);
        target.clear(Color::rgba(10, 20, 30, 255));
        let path = std::env::temp_dir().join("geom23_soft_ppm_test.ppm");
        target.write_ppm(&path).expect("写 PPM");
        let bytes = std::fs::read(&path).expect("读回");
        let _ = std::fs::remove_file(&path);
        assert!(bytes.starts_with(b"P6\n4 2\n255\n"), "头部必须带宽高");
        assert_eq!(bytes.len(), "P6\n4 2\n255\n".len() + 4 * 2 * 3);
        assert_eq!(&bytes[bytes.len() - 3..], &[10, 20, 30], "通道顺序是 RGB");
    }

    #[test]
    fn count_near_counts_every_matching_pixel_and_respects_open_interval() {
        let mut target = SoftTarget::new(3, 2);
        target.clear(Color::rgba(10, 20, 30, 255));
        assert_eq!(target.count_near(Color::rgba(10, 20, 30, 255), 1), 6);
        // 开区间：容差 0 一个都不算；通道差恰好等于容差时也不算。
        assert_eq!(target.count_near(Color::rgba(10, 20, 30, 255), 0), 0);
        assert_eq!(target.count_near(Color::rgba(11, 20, 30, 255), 1), 0);
        assert_eq!(target.count_near(Color::rgba(11, 20, 30, 255), 2), 6);
    }

    #[test]
    fn line3_draws_somewhere_and_respects_depth() {
        let mut r = SoftRenderer::new(16, 16);
        r.begin_frame(BLACK);
        let identity = Mat4::IDENTITY;
        // 两个点都在 NDC 里，投影后落在视口内。
        r.draw_line3(
            Vec3::new(-1.0, 0.0, 0.5),
            Vec3::new(1.0, 0.0, 0.5),
            &identity,
            &identity,
            WHITE,
        );
        assert!(r.stats().pixels > 0, "线段应至少写入一个像素");
    }

    #[test]
    fn wire_draws_edges_and_leaves_the_interior_empty() {
        // 32×32 里放一个大三角形（NDC 顶点，视图投影取单位阵），线框只该落在三条边上。
        let positions = [[-0.8f32, -0.8, 0.5], [0.8, -0.8, 0.5], [0.0, 0.8, 0.5]];
        let normals = [[0.0f32, 0.0, 1.0]; 3];
        let indices = [0u32, 1, 2];
        let mesh = MeshView::new(&positions, &normals, &indices);
        let viewport = Viewport::new(32, 32);
        let identity = Mat4::IDENTITY;

        let mut r = SoftRenderer::new(32, 32);
        r.begin_frame(BLACK);
        r.draw_mesh_wire(&mesh, &identity, &identity, &viewport, WHITE);

        assert!(
            r.stats().pixels > 0,
            "线框必须真的落像素，否则 wire 模式就是声明了画不出"
        );
        // 重心附近远离三条边，必须是空的：填面说明画成了 shaded。
        assert_eq!(r.target().pixel(16, 20), Some(pack(BLACK)), "线框不填面");
    }

    /// 构造一个屏幕坐标与裁剪坐标独立的顶点：`cz` 是裁剪空间 z（可在近/远平面外），
    /// `w` 是裁剪 w；屏幕深度按 `cz/w` 夹到 `[0,1]`，与 `from_clip` 同口径。
    fn clip_vert(x: f32, y: f32, cz: f32, w: f32, color: Color) -> ScreenVertex {
        let z = (cz / w).clamp(0.0, 1.0);
        let mut v = ScreenVertex::new(x, y, z, color);
        v.clip = Vec4::new(x, y, cz, w);
        v
    }

    /// 跨近平面的三角形必须被裁成四边形（两条边各一个近平面交点），而不是整块丢弃。
    /// 反向 Z 近平面口径 `z_clip = w`（规范 §27.4）。
    #[test]
    fn near_plane_clips_crossing_triangle_into_quad() {
        // A 在近平面外（z>w），B/C 在近平面内（z<w）。
        let a = clip_vert(0.0, 0.0, 0.20, 0.05, RED);
        let b = clip_vert(10.0, 0.0, 0.50, 1.0, RED);
        let c = clip_vert(0.0, 10.0, 0.30, 2.0, RED);
        let mut poly = [a; CLIP_POLY_CAP];
        let n = clip_near_far(a, b, c, 64, 64, &mut poly);
        assert_eq!(n, 4, "跨近平面的三角形应得到 4 个顶点（原 B/C + 两个交点）");
        let mut on_near = 0;
        for i in 0..n {
            let v = &poly[i];
            assert!(v.clip.w > 0.0, "裁剪后顶点必须在相机前（w>0）");
            if (v.clip.z - v.clip.w).abs() < 1e-4 {
                on_near += 1;
            }
        }
        assert_eq!(on_near, 2, "AB、AC 两条边各与近平面交于一点");
    }

    /// 超出远平面的三角形同样被裁：远平面口径 `z_clip = 0`（规范 §27.4）。
    #[test]
    fn far_plane_clips_beyond_far_triangle_into_quad() {
        // A 在远平面外（z<0），B/C 在远平面内（z>0）。
        let a = clip_vert(0.0, 0.0, -0.20, 1.0, RED);
        let b = clip_vert(10.0, 0.0, 0.50, 1.0, RED);
        let c = clip_vert(0.0, 10.0, 0.30, 2.0, RED);
        let mut poly = [a; CLIP_POLY_CAP];
        let n = clip_near_far(a, b, c, 64, 64, &mut poly);
        assert_eq!(n, 4, "超远平面的三角形应得到 4 个顶点");
        let mut on_far = 0;
        for i in 0..n {
            let v = &poly[i];
            assert!(v.clip.w > 0.0);
            if v.clip.z.abs() < 1e-4 {
                on_far += 1;
            }
        }
        assert_eq!(on_far, 2, "AB、AC 两条边各与远平面交于一点");
    }

    /// 整三角在相机后（w<0、近平面外）时裁剪结果为空，不产生扇形。
    #[test]
    fn fully_behind_camera_triangle_is_fully_clipped() {
        let a = clip_vert(0.0, 0.0, 0.2, -1.0, RED);
        let b = clip_vert(10.0, 0.0, 0.3, -2.0, RED);
        let c = clip_vert(0.0, 10.0, 0.4, -3.0, RED);
        let mut poly = [a; CLIP_POLY_CAP];
        let n = clip_near_far(a, b, c, 64, 64, &mut poly);
        assert!(n < 3, "整三角在相机后不应留下可光栅的多边形，实际 {n} 点");
    }

    /// 透视校正数值断言：直角三角形 (0,0)-(6,0)-(0,6)，像素 (2,2) 中心 (2.5,2.5)
    /// 的屏幕重心为 λ_A=1/6、λ_B=5/12、λ_C=5/12；w=1/2/4、红通道 0/120/240。
    /// 正确值 = Σλ(r/w) / Σλ(1/w) = 50 / (23/48) ≈ 104.35；
    /// 朴素屏幕重心线性插值是 150，二者必须明显不同。
    #[test]
    fn perspective_correct_color_interpolation_uses_attr_over_w() {
        let mut r = SoftRenderer::new(16, 16);
        r.set_cull(Cull::None);
        r.begin_frame(BLACK);
        let a = clip_vert(0.0, 0.0, 0.5, 1.0, Color::rgb(0, 0, 0));
        let b = clip_vert(6.0, 0.0, 0.5, 2.0, Color::rgb(120, 0, 0));
        let c = clip_vert(0.0, 6.0, 0.5, 4.0, Color::rgb(240, 0, 0));
        r.draw_triangle(a, b, c);

        let px = r.target().pixel(2, 2).expect("像素 (2,2) 应在三角形内");
        let red = ((px >> 16) & 0xFF) as f32;
        assert!(
            (red - 104.35).abs() < 2.0,
            "透视校正红通道应≈104，实际 {red}"
        );
        assert!(
            (red - 150.0).abs() > 20.0,
            "若结果仍≈150 说明没做透视校正（朴素线性），实际 {red}"
        );
    }

    /// 正交退化：三顶点 w 恒为 1 时，`attr/w` 与 `1/w` 相除退化为普通重心线性插值
    /// （同一组 λ 下红通道 = 150）。这是「正交输出与改动前一致」的数值证据。
    #[test]
    fn orthographic_w_constant_degenerates_to_linear_barycentric() {
        let mut r = SoftRenderer::new(16, 16);
        r.set_cull(Cull::None);
        r.begin_frame(BLACK);
        let a = clip_vert(0.0, 0.0, 0.5, 1.0, Color::rgb(0, 0, 0));
        let b = clip_vert(6.0, 0.0, 0.5, 1.0, Color::rgb(120, 0, 0));
        let c = clip_vert(0.0, 6.0, 0.5, 1.0, Color::rgb(240, 0, 0));
        r.draw_triangle(a, b, c);

        let px = r.target().pixel(2, 2).expect("像素 (2,2) 应在三角形内");
        let red = ((px >> 16) & 0xFF) as f32;
        assert!(
            (red - 150.0).abs() < 2.0,
            "w 恒定时透视校正必须等于线性插值 150，实际 {red}"
        );
    }

    /// 端到端：相机贴到/穿过表面——一个顶点在相机后（z=6，眼在 z=5），另两个在前方，
    /// 近平面裁剪后前方可见部分必须真正画出（改动前整三角因一个顶点 w<=eps 被丢弃）。
    #[test]
    fn mesh_crossing_near_plane_still_rasterizes_visible_part() {
        let positions = [
            [0.0, 0.0, 6.0],
            [-2.0, -2.0, 0.0],
            [2.0, -2.0, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 3];
        let indices = [0u32, 1, 2];
        let mesh = MeshView::new(&positions, &normals, &indices);
        let proj = geom23_core::math::projection::Perspective::new(1.0, 1.0, 0.1, 100.0)
            .to_mat4();
        let view = Mat4::look_at_rh(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
        );
        let vp = proj * view;

        let mut r = SoftRenderer::new(64, 64);
        r.set_threads(1);
        r.set_cull(Cull::None);
        r.begin_frame(BLACK);
        r.draw_mesh_unlit(&mesh, &Mat4::IDENTITY, &vp, RED);

        assert!(
            r.stats().triangles >= 1,
            "跨近平面的三角形应被裁成扇形提交，实际 triangles={}",
            r.stats().triangles
        );
        assert!(
            r.stats().pixels > 0,
            "近平面前方的可见部分必须画出，实际 pixels=0（整块被丢弃）"
        );
        assert!(
            r.target().count_near(RED, 16) > 0,
            "画面里应有红色像素"
        );
    }

    // 只给测试用的深度只读入口：不把它做成公开 API，避免案例绕过 `pixel()` 读深度。
    impl SoftTarget {
        fn depth_output(&self) -> &[f32] {
            &self.depth
        }
    }

    /// 顶点带线性色（`lin`）的同形三角形：几何与
    /// [`perspective_correct_color_interpolation_uses_attr_over_w`] 一致（λ = 1/6、5/12、5/12）。
    fn linear_tri(la: f32, lb: f32, lc: f32) -> [ScreenVertex; 3] {
        let mut verts = [
            clip_vert(0.0, 0.0, 0.5, 1.0, BLACK),
            clip_vert(6.0, 0.0, 0.5, 1.0, BLACK),
            clip_vert(0.0, 6.0, 0.5, 1.0, BLACK),
        ];
        for (v, l) in verts.iter_mut().zip([la, lb, lc]) {
            v.lin = Some([l, 0.0, 0.0]);
            v.color = ScreenVertex::encode_linear([l, 0.0, 0.0]);
        }
        verts
    }

    /// 插值域：线性色必须**先插值、后编码**。
    ///
    /// 同一像素上两种做法差得很远——本例 λ 下线性插值给 0.8333 → 编码 235，
    /// 而「先编码再插值」给 `255 × (5/12 + 5/12) = 212`。GPU 侧（`scene.vert` 输出线性
    /// `v_color`、`scene.frag` 逐像素编码）就是前者；差 23 级正是球面高光区那段偏差的来源
    /// （`00_doc/00_必读/09_问题清单.md`「球面内部着色差」）。
    #[test]
    fn linear_vertex_color_is_interpolated_before_encoding() {
        let mut r = SoftRenderer::new(16, 16);
        r.set_cull(Cull::None);
        r.begin_frame(BLACK);
        let [a, b, c] = linear_tri(0.0, 1.0, 1.0);
        r.draw_triangle(a, b, c);

        let px = r.target().pixel(2, 2).expect("像素 (2,2) 应在三角形内");
        let red = ((px >> 16) & 0xFF) as f32;
        let expect = geom23_core::math::color::linear_to_srgb8(10.0 / 12.0) as f32;
        assert!(
            (red - expect).abs() <= 1.0,
            "线性插值后编码应≈{expect}（= encode(0.8333)），实际 {red}"
        );
        assert!(
            (red - 212.0).abs() > 8.0,
            "若≈212 说明又回到「先编 sRGB 再插值」，实际 {red}"
        );
    }

    /// 顶点阶段的 HDR 值**不许**被夹到 1.0：镜面峰值可以 > 1，夹取只能发生在像素阶段编码时。
    ///
    /// 本例线性插值给 3.33（→ 255），「顶点先夹再插值」只能给 `255 × 10/12 = 212`。
    #[test]
    fn hdr_vertex_color_is_not_clamped_at_the_vertex_stage() {
        let mut r = SoftRenderer::new(16, 16);
        r.set_cull(Cull::None);
        r.begin_frame(BLACK);
        let [a, b, c] = linear_tri(0.0, 4.0, 4.0);
        r.draw_triangle(a, b, c);

        let px = r.target().pixel(2, 2).expect("像素 (2,2) 应在三角形内");
        let red = ((px >> 16) & 0xFF) as f32;
        assert_eq!(red, 255.0, "线性插值 3.33 编码后应是满值 255，实际 {red}");
    }

    /// 光照通路的顶点必须带着**线性**色离场（`lin` 有值、`color` 是它的编码），
    /// 且低粗糙度金属的镜面峰值真的会 > 1 —— 这是上两条在真实网格上的证据。
    #[test]
    fn lit_mesh_vertices_carry_linear_color_and_keep_hdr() {
        use crate::pipeline::SurfaceParams;
        let positions = [[-0.6f32, -0.6, 0.5], [0.6, -0.6, 0.5], [0.0, 0.6, 0.5]];
        let normals = [[0.0f32, 0.0, 1.0]; 3];
        let indices = [0u32, 1, 2];
        let mesh = MeshView::new(&positions, &normals, &indices);
        let id = Mat4::IDENTITY;
        // `LIGHT_INTENSITY_SCALE = 1/50_000`（§10）：强度给满才是 1.0 辐照度，
        // 近镜面（α = 1e-3）单点才会把线性值推过 1。
        let lights = [Light::Distant(crate::light::Distant::new(
            Vec3::Z,
            WHITE,
            50_000.0,
        ))];
        let mirror = SurfaceParams {
            metallic: 1.0,
            roughness: 0.02,
            ..Default::default()
        };

        let mut r = SoftRenderer::new(16, 16);
        r.set_eye(Vec3::new(0.0, 0.0, 5.0));
        r.begin_frame(BLACK);
        r.draw_mesh_surface(&mesh, &id, &id, &lights, WHITE, mirror);

        let mut hdr = 0;
        for i in 0..3 {
            let v = r.verts[i];
            let lin = v.lin.unwrap_or_else(|| panic!("顶点 {i} 必须带线性色（lin）"));
            assert_eq!(
                v.color,
                ScreenVertex::encode_linear(lin),
                "顶点 {i} 的 8 位色必须是线性色的同一次编码"
            );
            if lin[0] > 1.0 {
                hdr += 1;
            }
        }
        assert!(
            hdr > 0,
            "近镜面金属的顶点线性值必须出现 > 1（证明顶点阶段没有夹取）"
        );
    }
}
