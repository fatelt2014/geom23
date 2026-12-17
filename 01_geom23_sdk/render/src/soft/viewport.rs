// USD 符合性待核：未过契约 §21 三闸
//! 是什么：CPU 视口渲染器参考实现。
//! 参数和返回：SoftViewport 的创建、逐帧渲染与 surface() 交出像素；egin_sky(camera, sky) 开帧并铺天空
//!   （光栅档的「天空 = 背景」，逐像素反解 VP），set_sky 只换环境光方向色（天球两色）。
//! 一般用法：案例拿到像素后自己上屏，适合无 GPU 环境。
//! 用在案例：3D 案例 的 CPU 档
//! 公式：透视除法 ndc = (x/w, y/w, z/w)；屏幕 sx = (ndc.x·0.5+0.5)·W，sy = (1−(ndc.y·0.5+0.5))·H；重心插值 p = λ0p0 + λ1p1 + λ2p2，λi = A_i/A
//! 符号：W、H 目标像素尺寸；x、y、z、w 裁剪空间坐标；A 三角形有符号面积；A_i 对顶点 i 的子三角形面积；λi 重心权重（均 ≥ 0 即在三角形内）
//! 核心思想：CPU 参考实现把变换、裁剪、填充三步照 GPU 语义写死，保证同参数下与 GPU 通路可逐像素对照；内外判定与插值共用一组边函数，避免逐点除法

use geom23_core::math::color::Color;
use geom23_core::math::{Mat4, Viewport};
use geom23_core::view::Driver;

use crate::light::Light;
use crate::pipeline::{
    RenderFrame, RenderOutcome, RendererId, SceneItem, TargetRef, ViewportRenderer,
};
use crate::soft::{Cull, MeshView, SoftRenderer};

/// 稳定短名。案例侧 `select(RendererId::from_static(SOFT_VIEWPORT_ID))` 用的是同一个字面量。
pub const SOFT_VIEWPORT_ID: &str = "geom23";

/// 默认清屏色：深底，保证「一帧什么都没画」也看得出画面边界。
const DEFAULT_CLEAR: Color = Color::from_hex(0x101418);
/// 没带基色表的实例用这一色。
const DEFAULT_BASE: Color = Color::from_hex(0xB0B8C4);
/// 一条 CPU 视口渲染器：一块软光栅目标 + 一套本帧绘制口径。
#[derive(Clone, Debug)]
pub struct SoftViewport {
    soft: SoftRenderer,
    viewport: Viewport,
    clear: Color,
    /// 场景天空（`Scene::sky` 的副本）：`Some` 时环境项带方向色，`None` 只用 `DomeLight` 的均匀辐照度。
    sky: Option<crate::scene::Sky>,
    base: Color,
    /// 按实例序号取基色；比实例数短的下标落回 [`Self::base`]。
    bases: Vec<Color>,
    /// 平行光表，空表 = 只有环境光。
    lights: Vec<Light>,
    /// 本帧是否已由调用方 [`Self::begin`] 清过屏（真 = `render()` 不再清一次）。
    begun: bool,
}

impl SoftViewport {
    /// 是什么：按像素尺寸建一条渲染器，闭合体按背面剔除。
    /// 参数：`width` / `height`，像素，最小按 1 处理。
    /// 返回：未注册的实例；要进 `Renderers` 得先 `register`。
    /// 用在哪：装配点。
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let mut soft = SoftRenderer::new(w, h);
        // 闭合体背面不可见，剔除背面省一半三角形。
        soft.set_cull(Cull::Back);
        Self {
            soft,
            viewport: Viewport::full(w, h),
            clear: DEFAULT_CLEAR,
            sky: None,
            base: DEFAULT_BASE,
            bases: Vec::new(),
            lights: Vec::new(),
            begun: false,
        }
    }

    // SDK已补: 交出 &mut SoftRenderer + begin() 独立清屏 —— 以后案例按「begin → grid → render → outline/bounds/gizmo → surface()」顺序画
    /// 是什么：开本帧（清屏 + 统计归零），之后案例可以先往同一块目标上画取景。
    /// 参数：无。
    /// 返回：无。
    /// 用在哪：案例每帧第一句；`render()` 见 `begun` 为真就不再清第二次。
    pub fn begin(&mut self) {
        self.soft.begin_frame(self.clear);
        self.begun = true;
    }

    /// 是什么：开本帧并**先把天空铺满**（光栅档的「天空 = 背景」）。
    /// 参数：`camera` 本帧相机（用它反解每个像素的视线方向）；`sky` 场景天空两色（`scene.sky`）。
    /// 返回：无。
    /// 用在哪：装配点每帧第一句，**代替** `begin()`；光追档不需要（它自己按射线求天空）。
    /// 注意：只写颜色不写深度，之后画的几何、取景网格、阴影层照常叠上去。
    /// 同时把天空两色设为环境光的方向色（`SoftRenderer::set_sky_tint`），
    /// 保证「天是蓝的、朝上的面也偏蓝」这件事只有一个颜色来源。
    pub fn begin_sky(&mut self, camera: &crate::camera::Camera, sky: crate::scene::Sky) {
        self.sky = Some(sky);
        self.soft.set_sky_tint(Some((sky.zenith, sky.horizon)));
        self.begin();
        let vp = *camera.view_projection();
        crate::sky::fill_soft(self.soft.target_mut(), &vp, camera.eye(), sky);
    }

    /// 是什么：设 / 清场景天空（只影响环境光方向色，不铺背景——背景由 [`Self::begin_sky`] 铺）。
    /// 参数：`sky` 天空两色，`None` 退回单标量环境光。
    /// 返回：无。
    /// 用在哪：已经走过 `begin()` 的调用方（案例自己清屏的那些）也要方向色时。
    pub fn set_sky(&mut self, sky: Option<crate::scene::Sky>) {
        self.sky = sky;
        self.soft.set_sky_tint(sky.map(|k| (k.zenith, k.horizon)));
    }

    /// 是什么：改清屏色。
    /// 参数：`color` 底色。
    /// 返回：无。
    /// 用在哪：装配点（案例把自己的底色写进来，SDK 不替它定主题色）。
    pub fn set_clear(&mut self, color: Color) {
        self.clear = color;
    }

    /// 是什么：改默认基色（基色表缺项时用它）。
    /// 参数：`color` 基色。
    /// 返回：无。
    /// 用在哪：装配点。
    pub fn set_base(&mut self, color: Color) {
        self.base = color;
    }

    /// 是什么：写入按实例序号对齐的基色表。
    /// 参数：`bases` 基色列表，长度可与实例数不等（短的落回默认基色）。
    /// 返回：无。
    /// 用在哪：装配点或实例增删后重设。
    pub fn set_bases(&mut self, bases: Vec<Color>) {
        self.bases = bases;
    }

    /// 是什么：写入平行光表。
    /// 参数：`lights` 已折成 soft 口径的平行光（业务层换算完再递进来）。
    /// 返回：无。
    /// 用在哪：太阳参数变动后、每帧渲染前。
    pub fn set_lights(&mut self, lights: Vec<Light>) {
        self.lights = lights;
    }

    /// 是什么：改背面剔除策略。
    /// 参数：`cull` 策略。
    /// 返回：无。
    /// 用在哪：装配点；线框模式想看到背面时改成 `Cull::None`。
    pub fn set_cull(&mut self, cull: Cull) {
        self.soft.set_cull(cull);
    }

    /// 是什么：读当前的剔除档。
    /// 参数：无。
    /// 返回：本帧正在用的 `Cull`。
    /// 用在哪：任何「临时改一批状态、画完必须还原」的叠加层（描边掩码 pass 就是这种）。
    pub fn cull(&self) -> Cull {
        self.soft.cull()
    }

    /// 是什么：本帧像素（与 `surface()` 同一块）。
    /// 参数：无。
    /// 返回：`0xAARRGGBB` 行优先缓冲。
    /// 用在哪：需要直接读像素的验收/截图，不用于上屏（上屏走 `surface()`）。
    pub fn pixels(&self) -> &[u32] {
        self.soft.target().pixels()
    }

    /// 是什么：交出可写像素（屏幕空间后处理用：描边环、叠加、校验标记）。
    /// 参数：无。
    /// 返回：`0x00RRGGBB` 的整块缓冲，长度 = 宽 × 高。
    /// 用在哪：`01_renderer/viewport` 的描边合成；**只改颜色，不改深度**。
    pub fn pixels_mut(&mut self) -> &mut [u32] {
        self.soft.target_mut().pixels_mut()
    }

    /// 是什么：本帧深度缓冲（reverse-Z，`0` 最远、`1` 最近）。
    /// 参数：无。
    /// 返回：行优先 `f32`，长度 = 宽 × 高。
    /// 用在哪：装配点拿**上一帧**深度建 Hi-Z（`3D::culling::Hiz`，传 `1 − z` 换成远者为大）。
    pub fn depth(&self) -> &[f32] {
        self.soft.target().depth()
    }

    /// 是什么：本帧软光栅统计。
    /// 参数：无。
    /// 返回：`(triangles, pixels, culled)`。
    /// 用在哪：面板读数与基线比对。
    pub fn stats(&self) -> (usize, usize, usize) {
        let s = self.soft.stats();
        (s.triangles as usize, s.pixels as usize, s.culled as usize)
    }

    fn base_for(&self, index: usize) -> Color {
        self.bases.get(index).copied().unwrap_or(self.base)
    }

    /// 画一条实例：**这里只有一条通路**——环境光 + 灯逐像素求和（光照）。
    ///
    /// 线框 / 纹理这类「显示模式」不是 SDK 的语义：它们是渲染器实现自己的事，实现方
    /// 直接调 [`SoftRenderer::draw_mesh_wire`] / [`SoftRenderer::draw_mesh_unlit`] 即可
    /// （`03_geom23_demo/demo_render` 的内置视口渲染器就是这么做的）。
    /// **没有任何一条读阴影贴图**：阴影是「阴影贴图」渲染器的大类，不是视口的事。
    fn draw_item(&mut self, item: &SceneItem<'_>, base: Color, vp: &Mat4, viewport: &Viewport) {
        let _ = viewport;
        self.draw_mesh(&item.mesh, item, base, vp);
    }

    /// 用指定的网格视图画一条实例（换视图 = 只换索引区间，顶点/法线与材质照旧）。
    fn draw_mesh(&mut self, mesh: &MeshView<'_>, item: &SceneItem<'_>, base: Color, vp: &Mat4) {
        // USD规范要求：环境照明只来自灯表里的 `DomeLight`（规范 §10.4），没有场景级标量形参。
        self.soft.draw_mesh_surface(
            mesh,
            &item.model,
            vp,
            &self.lights,
            base,
            item.surface,
        );
    }

    /// 目标尺寸跟不上视口就改尺寸（拖动窗口每帧都会走到，容量在 `SoftTarget::resize` 里复用）。
    fn fit(&mut self, viewport: Viewport) {
        self.viewport = viewport;
        let (w, h) = (viewport.width.max(1), viewport.height.max(1));
        if self.soft.target().width() != w || self.soft.target().height() != h {
            self.soft.resize(w, h);
        }
    }
}

impl Default for SoftViewport {
    fn default() -> Self {
        Self::new(1, 1)
    }
}

impl ViewportRenderer for SoftViewport {
    fn id(&self) -> RendererId {
        RendererId::from_static(SOFT_VIEWPORT_ID)
    }

    fn display_name(&self) -> &'static str {
        "geom23"
    }

    /// 实际执行者：CPU 软光栅。
    fn driver(&self) -> Driver {
        Driver::Cpu
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        self.fit(Viewport::full(width, height));
    }

    fn render(&mut self, frame: RenderFrame<'_>) -> RenderOutcome {
        // 单变体枚举：软目标由本实例自持，调用方交来的引用只是「这帧画在哪儿」的声明。
        match &frame.target {
            TargetRef::Soft(_) => {}
        }
        self.fit(frame.viewport);
        // 案例调过 `begin()` 就已经清过屏（还可能画了网格/包围盒），这里再清一次会把那些擦掉。
        if self.begun {
            self.begun = false;
        } else {
            self.soft.begin_frame(self.clear);
        }

        // 唯一一条通路：环境光 + 灯逐像素求和（显示模式归渲染器实现，SDK 只给原语）。
        let vp = *frame.camera.view_projection();
        // BRDF 的 `v` 从相机来：不给这一句，光栅档的观察方向就停在默认值，
        // 与光追档的高光位置对不上。
        self.soft.set_eye(frame.camera.eye());
        // 间接路径：有批次就按**命令流**执行，不再按 `scene` 顺序——两边的绘制调用完全同一份，
        // 所以画面必须逐像素一致（`render::indirect` 的测试就是拿这一点验收的）。
        if let Some(batch) = frame.batch {
            for i in 0..batch.commands.len() {
                let Some((item, base, cmd)) = batch.resolve(i) else {
                    continue;
                };
                if cmd.index_count == 0 {
                    continue;
                }
                // 命令里的 `first_index/index_count` 是**真的索引区间**，不是装饰：
                // 补齐这一段，簇级（meshlet）命令流才能在同一份顶点缓冲上按簇画。
                let mesh = index_span(&item.mesh, cmd.first_index, cmd.index_count);
                self.draw_mesh(&mesh, &item, base, &vp);
            }
            let s = self.soft.stats();
            let mut outcome = RenderOutcome::ok(Driver::Cpu);
            outcome.triangles = s.triangles as usize;
            outcome.pixels = s.pixels as usize;
            outcome.culled = s.culled as usize;
            return outcome;
        }
        for (index, item) in frame.scene.iter().enumerate() {
            let base = self.base_for(index);
            self.draw_item(item, base, &vp, &frame.viewport);
        }

        let s = self.soft.stats();
        let mut outcome = RenderOutcome::ok(Driver::Cpu);
        outcome.triangles = s.triangles as usize;
        outcome.pixels = s.pixels as usize;
        outcome.culled = s.culled as usize;
        outcome
    }

    fn surface(&self) -> Option<(u32, u32, &[u32])> {
        let target = self.soft.target();
        Some((target.width(), target.height(), target.pixels()))
    }
    // SDK已补: 覆写 soft_mut，交出同一块软光栅（取景绘件与实例绘制必须落在一块目标上）—— 以后案例别自建第二份 SoftRenderer
    fn soft_mut(&mut self) -> Option<&mut SoftRenderer> {
        Some(&mut self.soft)
    }

    /// CPU 档的叠加层就是主目标本身：像素画上去即是最终画面，没有「合成」这一步。
    ///
    /// 返回同一块 `SoftRenderer` 而不是另起一块，是因为 CPU 档没有两层可混——
    /// 造一块再逐像素混合，等于把矩形自己画两遍。GPU 档才有必要分两层（见 trait 文档）。
    fn overlay_mut(&mut self) -> Option<&mut SoftRenderer> {
        Some(&mut self.soft)
    }

    /// 契约入口转发到固有方法：案例只拿得到 `&mut dyn ViewportRenderer`，
    /// 所以「清屏 + 记 `begun`」必须能从 trait 侧调到。
    fn begin(&mut self) {
        SoftViewport::begin(self);
    }

    /// 契约入口喂灯：整表替换，下一帧 `render()` 按新表着色。
    // SDK已补: viewport.rs:248 覆写 set_lights —— 以后案例经 active_mut() 换灯，灯不变就别调
    fn set_lights(&mut self, lights: &[Light]) {
        self.lights = lights.to_vec();
    }

    /// 契约入口喂基色：整表替换，短表落回 [`DEFAULT_BASE`]。
    // SDK已补: viewport.rs:254 覆写 set_bases —— 以后案例经 active_mut() 换球色，色不变就别调
    fn set_bases(&mut self, bases: &[Color]) {
        self.bases = bases.to_vec();
    }

    /// 天空：本档真铺（逐像素反解 VP，见 `crate::sky::fill_soft`）。
    fn begin_sky(&mut self, camera: &crate::camera::Camera, sky: crate::scene::Sky) {
        SoftViewport::begin_sky(self, camera, sky);
    }

    /// 天空：只换环境光方向色，不重铺背景。
    fn set_sky(&mut self, sky: Option<crate::scene::Sky>) {
        SoftViewport::set_sky(self, sky);
    }

    /// 清屏色：交给软光栅的 `begin`。
    fn set_clear(&mut self, color: Color) {
        SoftViewport::set_clear(self, color);
    }
}

/// 从一份网格视图里取「索引区间」：`first_index` 起、`index_count` 个。
///
/// 顶点与法线表整份带着（索引是绝对顶点号），只换索引切片——所以簇级命令能共用同一份
/// 顶点缓冲，不必为每个簇复制几何。范围越界一律夹紧（起点越界给空视图），不 panic：
/// 命令流来自别的层，越界是对方的错，不该把主机打崩。
fn index_span<'a>(
    mesh: &MeshView<'a>,
    first_index: u32,
    index_count: u32,
) -> MeshView<'a> {
    let len = mesh.indices.len();
    let start = (first_index as usize).min(len);
    let end = start.saturating_add(index_count as usize).min(len);
    MeshView::new(mesh.positions, mesh.normals, &mesh.indices[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    use geom23_core::math::vec::Vec3;

    use crate::Camera;
    use crate::pipeline::SceneItem;
    use crate::soft::MeshView;

    /// 索引区间：全量时原样返回（不建新视图），子区间按 `first/index_count` 切片并夹在范围内。
    #[test]
    fn index_span_slices_and_clamps() {
        let pos = [[0.0f32; 3]; 4];
        let nrm = [[0.0f32; 3]; 4];
        let idx = [0u32, 1, 2, 3, 0, 2];
        let full = MeshView::new(&pos, &nrm, &idx);
        assert_eq!(index_span(&full, 0, 6).indices.len(), 6, "全量不改");
        let part = index_span(&full, 3, 3);
        assert_eq!(part.indices, &[3, 0, 2], "按区间取，索引是绝对顶点号");
        assert_eq!(part.positions.len(), 4, "顶点表整份带着");
        let over = index_span(&full, 4, 99);
        assert_eq!(over.indices, &[0, 2], "尾越界夹到末位，不 panic");
        assert!(index_span(&full, 9, 3).indices.is_empty(), "起点越界给空");
    }

    /// 一块面向相机的小三角形：三个顶点都在原点附近。
    const P: [[f32; 3]; 3] = [[-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.0, 0.5, 0.0]];
    const N: [[f32; 3]; 3] = [[0.0, 0.0, 1.0]; 3];
    const I: [u32; 3] = [0, 1, 2];

    fn camera() -> Camera {
        // 站在 z=3 看向原点，长宽比 2:1（与 64×32 的视口一致）。
        Camera::from_eye_target(
            Vec3::new(0.0, 0.0, 3.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            2.0,
        )
    }

    fn frame<'a>(
        target: &'a mut crate::soft::SoftTarget,
        camera: &'a Camera,
        scene: &'a [SceneItem<'a>],
    ) -> RenderFrame<'a> {
        RenderFrame {
            target: TargetRef::Soft(target),
            camera,
            viewport: Viewport::new(64, 32),
            scale: 1.0,
            scene,
            batch: None,
        }
    }

    #[test]
    fn contract_identity_is_geom23_on_cpu() {
        let v = SoftViewport::new(64, 32);
        assert_eq!(v.id(), RendererId::from_static("geom23"));
        assert_eq!(v.display_name(), "geom23");
        assert_eq!(
            v.driver(),
            Driver::Cpu,
            "软光栅就是 CPU 执行，不许写本该由谁执行"
        );
        assert!(v.supports(geom23_core::view::Path::Viewport3d));
        let (w, h, px) = v.surface().expect("CPU 渲染器必须交像素");
        assert_eq!((w, h, px.len()), (64, 32, 64 * 32));
    }

    #[test]
    fn empty_scene_clears_and_reports_zero_pixels() {
        let mut v = SoftViewport::new(64, 32);
        v.set_clear(Color::rgba(9, 9, 9, 255));
        let mut target = crate::soft::SoftTarget::new(64, 32);
        let cam = camera();
        let scene: [SceneItem<'_>; 0] = [];
        let out = v.render(frame(&mut target, &cam, &scene));
        assert_eq!(out.pixels, 0, "空场景只清屏，不算画了像素");
        assert_eq!(out.triangles, 0);
        assert!(!out.contradicts_itself());
        assert_eq!(v.surface().map(|(w, h, _)| (w, h)), Some((64, 32)));
    }

    #[test]
    fn shaded_scene_writes_pixels_and_reports_stats() {
        let mut v = SoftViewport::new(64, 32);
        v.set_cull(Cull::None);
        v.set_base(Color::from_hex(0xE8E8E8));
        let mut target = crate::soft::SoftTarget::new(64, 32);
        let cam = camera();
        let mesh = MeshView::new(&P, &N, &I);
        let scene = [SceneItem {
            mesh,
            model: geom23_core::math::mat::Mat4::IDENTITY,
            selected: false,
            surface: Default::default(),
        }];
        let out = v.render(frame(&mut target, &cam, &scene));
        assert!(out.pixels > 0, "三角形在视锥内，必须写着色像素");
        assert_eq!(out.triangles, 1, "一个三角形算一个 triangles");
        assert_eq!(out.driver, Driver::Cpu);
        assert_eq!(v.stats(), (out.triangles, out.pixels, out.culled));
    }

    #[test]
    fn resize_follows_frame_viewport() {
        let mut v = SoftViewport::new(64, 32);
        v.on_resize(80, 40);
        assert_eq!(v.surface().map(|(w, h, _)| (w, h)), Some((80, 40)));
        // 视口比目标大时自己跟上，不留给调用方补 resize。
        let mut target = crate::soft::SoftTarget::new(1, 1);
        let cam = camera();
        let scene: [SceneItem<'_>; 0] = [];
        let mut f = frame(&mut target, &cam, &scene);
        f.viewport = Viewport::new(96, 48);
        v.render(f);
        assert_eq!(v.surface().map(|(w, h, _)| (w, h)), Some((96, 48)));
    }

    #[test]
    fn bases_are_index_aligned_with_fallback() {
        let mut v = SoftViewport::new(8, 8);
        v.set_base(Color::from_hex(0xB0B8C4));
        v.set_bases(vec![Color::from_hex(0xFF0000), Color::from_hex(0x00FF00)]);
        assert_eq!(v.base_for(0), Color::from_hex(0xFF0000));
        assert_eq!(v.base_for(1), Color::from_hex(0x00FF00));
        assert_eq!(
            v.base_for(5),
            Color::from_hex(0xB0B8C4),
            "超出基色表落回默认基色"
        );
    }

    #[test]
    fn begin_then_case_strokes_survive_render() {
        let mut v = SoftViewport::new(64, 32);
        v.set_cull(Cull::None);
        v.begin();
        let cam = camera();
        {
            let soft = v.soft_mut().expect("CPU 实现必须交句柄");
            soft.draw_line3(
                Vec3::new(-0.6, 0.0, 0.0),
                Vec3::new(0.6, 0.0, 0.0),
                &geom23_core::math::mat::Mat4::IDENTITY,
                cam.view_projection(),
                Color::from_hex(0xFF0000),
            );
        }
        let painted = v.stats().1;
        assert!(painted > 0, "取景先画的那条线必须有像素");
        let mut target = crate::soft::SoftTarget::new(64, 32);
        let scene: [SceneItem<'_>; 0] = [];
        let out = v.render(frame(&mut target, &cam, &scene));
        assert!(
            out.pixels >= painted,
            "render 不许把案例先画的像素清掉（begin 之后不再清屏）"
        );
    }

    #[test]
    fn renderers_active_soft_forwards_to_the_concrete_type() {
        let mut r = crate::pipeline::Renderers::new();
        assert!(r.active_soft().is_none(), "空表没有软光栅");
        assert!(r.register(Box::new(SoftViewport::new(8, 8))));
        r.select(RendererId::from_static(SOFT_VIEWPORT_ID))
            .expect("已注册");
        assert!(r.active_soft().is_some(), "CPU 实现必须交出同一块目标");
    }

    #[test]
    fn trait_begin_is_the_case_entry_point() {
        let mut r = crate::pipeline::Renderers::new();
        assert!(r.register(Box::new(SoftViewport::new(64, 32))));
        r.select(RendererId::from_static(SOFT_VIEWPORT_ID))
            .expect("已注册");
        let cam = camera();
        // 案例的形状：经 registry 的 `&mut dyn` 调 `begin()`，不是直调具体类型。
        r.active_mut().expect("已选中").begin();
        {
            let soft = r.active_soft().expect("CPU 实现");
            soft.draw_line3(
                Vec3::new(-0.6, 0.0, 0.0),
                Vec3::new(0.6, 0.0, 0.0),
                &geom23_core::math::mat::Mat4::IDENTITY,
                cam.view_projection(),
                Color::from_hex(0xFF0000),
            );
        }
        let mut target = crate::soft::SoftTarget::new(64, 32);
        let scene: [SceneItem<'_>; 0] = [];
        let out = r
            .active_mut()
            .expect("已选中")
            .render(frame(&mut target, &cam, &scene));
        assert!(
            out.pixels > 0,
            "trait 侧 begin 必须真的清屏（走默认空实现的话 begun 仍为假，render 会再清一次、把线擦掉）"
        );
    }

    // SDK已补: viewport.rs 加 trait_setters_reach_the_boxed_viewport 单测 —— 以后改 set_lights/set_bases 的落表逻辑，这条必须仍绿（装箱后经 &mut dyn 换灯换色要真到像素）
    #[test]
    fn trait_setters_reach_the_boxed_viewport() {
        let mut r = crate::pipeline::Renderers::new();
        assert!(r.register(Box::new(SoftViewport::new(64, 32))));
        r.select(RendererId::from_static(SOFT_VIEWPORT_ID))
            .expect("已注册");

        // 案例的形状：装箱之后只剩 `&mut dyn`，灯与球色必须还能逐帧改。
        {
            let api = r.active_mut().expect("已选中");
            api.soft_mut().expect("CPU 实现").set_cull(Cull::None);
            api.set_lights(&[Light::Distant(crate::light::Distant::new(
                Vec3::new(0.0, 0.0, 1.0),
                Color::WHITE,
                1.0,
            ))]);
            api.set_bases(&[Color::from_hex(0xFF0000)]);
        }

        let mut target = crate::soft::SoftTarget::new(64, 32);
        let cam = camera();
        let mesh = MeshView::new(&P, &N, &I);
        let scene = [SceneItem {
            mesh,
            model: geom23_core::math::mat::Mat4::IDENTITY,
            selected: false,
            surface: Default::default(),
        }];
        let out = r
            .active_mut()
            .expect("已选中")
            .render(frame(&mut target, &cam, &scene));
        assert!(out.pixels > 0, "正面三角形必须写着色像素");

        let api = r.active_mut().expect("已选中");
        let (w, h, px) = api.surface().expect("CPU 实现");
        let center = px[(h / 2 * w + w / 2) as usize];
        let (red, green, blue) = ((center >> 16) & 0xFF, (center >> 8) & 0xFF, center & 0xFF);
        assert!(
            red > 0 && red > green && red > blue,
            "trait 侧 set_bases 没落到像素：中心 {center:#010X}"
        );
    }

    /// trait 侧 `set_lights` 里的 `DomeLight` 必须真到像素：没有 Dome 时背光面比有 Dome 时暗。
    ///
    /// 这条是「案例只拿得到 `&mut dyn`」那条路的验收面：环境照明只能来自 `Dome`（§10.4）。
    #[test]
    fn dome_light_in_the_table_reaches_the_pixels() {
        fn center_luma(level: Option<f32>) -> u32 {
            let mut r = crate::pipeline::Renderers::new();
            assert!(r.register(Box::new(SoftViewport::new(32, 32))));
            r.select(RendererId::from_static(SOFT_VIEWPORT_ID))
                .expect("已注册");
            {
                let api = r.active_mut().expect("已选中");
                api.soft_mut().expect("CPU 实现").set_cull(Cull::None);
                // 一条朝 +z 的灯，相机也在 +z：三角形正对光源，Dome 越亮越白。
                let mut lights = vec![Light::Distant(crate::light::Distant::new(
                    Vec3::new(0.0, 0.0, 1.0),
                    Color::WHITE,
                    0.3,
                ))];
                if let Some(a) = level {
                    lights.push(Light::Dome(crate::light::Dome::new(Color::WHITE, a)));
                }
                api.set_lights(&lights);
                api.set_bases(&[Color::from_hex(0x808080)]);
            }
            let mut target = crate::soft::SoftTarget::new(32, 32);
            let cam = camera();
            let mesh = MeshView::new(&P, &N, &I);
            let scene = [SceneItem {
                mesh,
                model: geom23_core::math::mat::Mat4::IDENTITY,
                selected: false,
                surface: Default::default(),
            }];
            r.active_mut()
                .expect("已选中")
                .render(frame(&mut target, &cam, &scene));
            let (w, h, px) = r.active().expect("已选中").surface().expect("CPU 实现");
            let c = px[(h / 2 * w + w / 2) as usize];
            ((c >> 16) & 0xFF) + ((c >> 8) & 0xFF) + (c & 0xFF)
        }

        let dark = center_luma(Some(0.0));
        let bright = center_luma(Some(1.0));
        let none = center_luma(None);
        assert!(
            bright > dark,
            "DomeLight 必须真的进着色：0.0 → {dark}，1.0 → {bright}"
        );
        assert_eq!(dark, none, "没有 DomeLight 就没有环境项（不再有默认标量 ambient）");
    }

    /// CPU 档的叠加层就是主目标本身：`overlay_mut` 与 `soft_mut` 必须指向同一块像素。
    #[test]
    fn overlay_is_the_main_target_on_cpu() {
        let mut v = SoftViewport::new(8, 8);
        let by_soft = v.soft_mut().expect("CPU 实现").target().pixels().as_ptr();
        let by_overlay = v
            .overlay_mut()
            .expect("CPU 档必须有叠加层（就是主目标）")
            .target()
            .pixels()
            .as_ptr();
        assert_eq!(by_soft, by_overlay, "CPU 档不该另起一块层再混一遍");
    }

    /// 一块只有 6 个顶点被引用的 2000 顶点表 + 一条按三角形切段的命令流。
    ///
    /// 这是问题 14 的最小现场：簇级命令流每一段只碰自己那几个顶点，
    /// 但 `index_span` 把整张顶点表原样带进去，旧实现于是每条命令都全表投影一遍。
    fn span_batch<'a>(
        items: &'a [SceneItem<'a>],
        bases: &'a [Color],
    ) -> crate::indirect::Batch<'a> {
        use crate::indirect::{Batch, DrawCommand};
        let mut batch = Batch::from_scene(items, bases);
        batch.commands = vec![
            DrawCommand::new(3, 0, 0, 0),
            DrawCommand::new(3, 3, 0, 0),
        ];
        batch
    }

    /// deepseek发现问题-20261215：问题 14 的回归——**顶点次数必须跟着引用走，不跟表长走**。
    ///
    /// 判据取 `SoftStats::vertices`（本帧真正算过的顶点次数）：两条各 3 个索引的命令，
    /// 只该算 6 次；旧实现是「命令数 × 顶点表长度」= 2 × 2000 = 4000 次。
    #[test]
    fn span_commands_only_transform_the_vertices_they_reference() {
        // 前 6 个顶点是需要画的三角形，后面 1994 个是「远端垃圾」，任何命令都不引用。
        let mut positions = vec![[40.0f32, 40.0, -900.0]; 2000];
        let quad = [
            [-0.5f32, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.0, 0.5, 0.0],
            [-0.5, -0.5, -0.2],
            [0.5, -0.5, -0.2],
            [0.0, 0.5, -0.2],
        ];
        positions[..6].copy_from_slice(&quad);
        let normals = vec![[0.0f32, 0.0, 1.0]; 2000];
        let indices = [0u32, 1, 2, 3, 4, 5];

        let mut v = SoftViewport::new(64, 32);
        v.set_cull(Cull::None);
        let mesh = MeshView::new(&positions, &normals, &indices);
        let items = [SceneItem {
            mesh,
            model: geom23_core::math::mat::Mat4::IDENTITY,
            selected: false,
            surface: Default::default(),
        }];
        let bases = [Color::from_hex(0xE8E8E8)];
        let batch = span_batch(&items, &bases);
        let mut target = crate::soft::SoftTarget::new(64, 32);
        let cam = camera();
        let mut f = frame(&mut target, &cam, &items);
        f.batch = Some(&batch);
        let out = v.render(f);

        assert_eq!(out.triangles, 2, "两条命令各一个三角形，都得画出来");
        assert!(out.pixels > 0, "画面不许因为改缓存而空掉");
        let seen = v.soft_mut().expect("CPU 实现").stats().vertices;
        assert_eq!(
            seen, 6,
            "两条 3 索引命令只该算 6 个顶点；算成 {} 说明还在按整张表投影",
            seen
        );
    }

    /// 同一份网格、同一套变换，命令流走两遍也不该重算（顶点账本按「代」复用）。
    #[test]
    fn repeated_commands_on_one_mesh_reuse_the_same_vertices() {
        use crate::indirect::{Batch, DrawCommand};
        let mut positions = vec![[40.0f32, 40.0, -900.0]; 512];
        positions[..3].copy_from_slice(&P);
        let normals = vec![[0.0f32, 0.0, 1.0]; 512];

        let mut v = SoftViewport::new(64, 32);
        v.set_cull(Cull::None);
        // 索引表里三个三角形指向同一批顶点：算一次就够。
        let indices = [0u32, 1, 2, 0, 2, 1, 1, 0, 2];
        let mesh = MeshView::new(&positions, &normals, &indices);
        let items = [SceneItem {
            mesh,
            model: geom23_core::math::mat::Mat4::IDENTITY,
            selected: false,
            surface: Default::default(),
        }];
        let bases = [Color::from_hex(0xE8E8E8); 3];
        let mut batch = Batch::from_scene(&items, &bases);
        batch.commands = vec![
            DrawCommand::new(3, 0, 0, 0),
            DrawCommand::new(3, 3, 0, 0),
            DrawCommand::new(3, 6, 0, 0),
        ];
        let mut target = crate::soft::SoftTarget::new(64, 32);
        let cam = camera();
        let mut f = frame(&mut target, &cam, &items);
        f.batch = Some(&batch);
        v.render(f);

        let seen = v.soft_mut().expect("CPU 实现").stats().vertices;
        assert_eq!(seen, 3, "三条命令指着同一批顶点，只该算 3 次，实际 {seen}");
    }
}
