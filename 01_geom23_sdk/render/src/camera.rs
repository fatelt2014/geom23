// USD 符合性待核：未过契约 §21 三闸
//! 是什么：相机：视图与投影的组合、视锥、屏幕射线。
//! 参数和返回：Camera 的构造、view/proj 矩阵、鼠标射线生成、视锥平面提取。
//! 一般用法：视口交互改相机参数，每帧取一次矩阵即可。
//! 用在案例：3D 案例 的视角控制
//! 公式：view = look_at(eye, center, up)；clip = P·V·p；屏幕点反投影射线 d = normalize((P·V)⁻¹·ndc)
//! 符号：eye 相机位置；center 注视点；up 相机局部 +Y 的提示；P 投影矩阵；V 视图矩阵；p 世界坐标；ndc 归一化设备坐标；⁻¹ 矩阵求逆
//! 核心思想：视图矩阵由 right、up、forward 三个正交基构造（右手系、视线朝 −Z）；视锥 6 个平面直接从 VP 矩阵的行组合提取，省掉逐平面求逆
//! 方向与符号约定：相机自身 **`−Z` 是视线、`+Y` 是上**；**世界 up 恒为 `+Z`**（`00_doc/00_必读/03_geom23 USD 规范.md` §一，
//! 相机空间与世界空间是两套轴，不许互相顶替）；屏幕 `y` 向下

use geom23_core::math::{
    Aabb3, DepthRange, Frustum, Intersect, Lens, Mat4, Perspective, Ray, Vec2, Vec3, YFlip,
    DEFAULT_LENS,
};

/// 默认垂直视场角（60°）。
///
/// 这是历史口径常量；渲染相机的镜头真值是 [`DEFAULT_LENS`]（片基取 USD 默认、
/// 焦距由 60° 反算），二者一致性由 `geom23-core` 的
/// `default_lens_fov_matches_legacy_60_deg` 测试钉住。新代码不要把它当可留存的
/// 相机字段，只在「入参 fov 立刻折算焦距」的构造路径上用。
pub const DEFAULT_FOV_Y: f32 = core::f32::consts::FRAC_PI_3;
/// 默认近平面。
pub const DEFAULT_ZNEAR: f32 = 0.1;
/// 默认远平面。**不要默认无限远**：无限远会让 Z 精度全挤在近处，
/// 百万面场景的远景 z-fighting 会明显到以为模型坏了。
pub const DEFAULT_ZFAR: f32 = 1000.0;

/// 视图 + 投影 + 视锥的快照。
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    view: Mat4,
    projection: Mat4,
    view_projection: Mat4,
    eye: Vec3,
    /// 镜头真值：焦距 + 片基（§11.1）。垂直/水平 FOV 都由它派生，
    /// 本结构**没有**可独立设置并留存的 `fov_y` 字段。
    lens: Lens,
    /// 宽高比 `width / height`（§11.2）；`set_aspect` / `set_resolution` 维护。
    aspect: f32,
    znear: f32,
    zfar: f32,
    depth_range: DepthRange,
    y_flip: YFlip,
    /// 投影参数派生缓存：每次 [`Self::recompute`] 由 `lens` + `aspect` + 裁剪面
    /// 重算。它不是独立真值——`set_perspective` 入参里的 fov 会先折算成焦距写进
    /// `lens`，再由 `recompute` 覆盖这份缓存，外部无法绕过 `lens` 单独改 FOV。
    perspective: Perspective,
    /// 亚像素抖动（NDC，-1..1）：只进 `view_projection`，不改 `projection` 本身。
    ///
    /// 抗锯齿（TAA / 抖动超采样）靠它把同一像素的多个子样本摊到不同亚像素位置；
    /// 这是**相机属性**，不是渲染器属性，所以两种渲染器、两种后端都吃同一条。
    jitter: Vec2,
}

impl Camera {
    /// 用现成的视图矩阵与投影参数构造。
    ///
    /// `eye` 从 `view` 反推（视图矩阵的逆的平移列），失败时取原点——
    /// 只有传入一个奇异视图矩阵才会发生，属于调用方错误。
    pub fn new(perspective: &Perspective, view: Mat4) -> Self {
        let eye = view
            .inverse()
            .map(|inv| inv.transform_point3(Vec3::ZERO))
            .unwrap_or(Vec3::ZERO);
        Self::with_eye(*perspective, view, eye)
    }

    /// 从 eye / target / up 构造（右手系，`look_at_rh`）。
    // USD规范要求：世界 up 恒为 +Z（§27.1），相机局部 −Z 为视线、+Y 为上（§11）；
    //   `up` 只是给相机局部 +Y 的提示（俯视时须取与视线不共线的向量），视线方向由 eye→target 给出。
    pub fn from_look_at(eye: Vec3, target: Vec3, up: Vec3, perspective: &Perspective) -> Self {
        let view = Mat4::look_at_rh(eye, target, up);
        Self::with_eye(*perspective, view, eye)
    }

    /// 只给 eye / target / up / 宽高比的快捷构造，镜头取产品默认（60° 垂直视场，
    /// 见 [`DEFAULT_LENS`]），远近平面用默认值。
    pub fn from_eye_target(eye: Vec3, target: Vec3, up: Vec3, aspect: f32) -> Self {
        Self::from_lens(eye, target, up, &DEFAULT_LENS, aspect)
    }

    /// 用镜头真值（焦距 + 片基）构造（§11.1）。FOV 由 `lens` 派生，
    /// 宽高比单独给（§11.2）；远近平面取 [`DEFAULT_ZNEAR`] / [`DEFAULT_ZFAR`]。
    pub fn from_lens(eye: Vec3, target: Vec3, up: Vec3, lens: &Lens, aspect: f32) -> Self {
        let view = Mat4::look_at_rh(eye, target, up);
        let mut camera = Self {
            view,
            projection: Mat4::IDENTITY,
            view_projection: Mat4::IDENTITY,
            eye,
            lens: *lens,
            aspect,
            znear: DEFAULT_ZNEAR,
            zfar: DEFAULT_ZFAR,
            depth_range: DepthRange::ZeroToOne,
            y_flip: YFlip::None,
            perspective: Perspective::new(
                lens.fov_y_rad(),
                aspect,
                DEFAULT_ZNEAR,
                DEFAULT_ZFAR,
            ),
            jitter: Vec2::ZERO,
        };
        camera.recompute();
        camera
    }

    /// 屏幕空间相机：`view_projection()` 恒为**单位矩阵**——网格顶点直接按 NDC 给（`z` 取 0.5，
    /// 两种深度约定都过得去），不经相机变换。
    ///
    /// 用来把一张图铺成全屏贴片（光追档、离线出图回显）：此时「相机」没有意义，
    /// 顶点本身就是裁剪空间坐标。构造后不要再调任何会触发 `recompute` 的 setter
    /// （`set_view` / `set_perspective` / `set_lens` / `set_aspect` 等都会把单位阵覆盖掉），
    /// 要改就重新 `Camera::screen_space()`。
    pub fn screen_space() -> Self {
        let mut camera = Self::with_eye(
            Perspective::new(DEFAULT_FOV_Y, 1.0, DEFAULT_ZNEAR, 1.0),
            Mat4::IDENTITY,
            Vec3::ZERO,
        );
        camera.projection = Mat4::IDENTITY;
        camera.view_projection = Mat4::IDENTITY;
        camera.znear = 0.0;
        camera
    }

    /// 由一份 `Perspective` 与视图矩阵构造。
    ///
    /// `Perspective.fov_y_rad` 是入参而不是留存真值：这里用 USD 默认垂直片基
    /// 把它折算成焦距写进 `lens`；片基没有别的来源（`Perspective` 不携带片基）。
    /// 横向片基由 [`Self::recompute`] 按宽高比补齐，这里不用管。
    fn with_eye(perspective: Perspective, view: Mat4, eye: Vec3) -> Self {
        let mut lens = Lens::default();
        if perspective.fov_y_rad.is_finite()
            && perspective.fov_y_rad > 0.0
            && perspective.fov_y_rad < core::f32::consts::PI
        {
            lens.focal_length =
                Lens::focal_from_fov_y(lens.v_aperture, perspective.fov_y_rad);
        }
        let mut camera = Self {
            view,
            projection: Mat4::IDENTITY,
            view_projection: Mat4::IDENTITY,
            eye,
            lens,
            aspect: perspective.aspect,
            znear: perspective.znear,
            zfar: perspective.zfar,
            depth_range: perspective.depth_range,
            y_flip: perspective.y_flip,
            perspective,
            jitter: Vec2::ZERO,
        };
        camera.recompute();
        camera
    }

    fn recompute(&mut self) {
        // §11.2：宽高比的唯一来源是分辨率，横向片基随它派生 —— 只有**焦距与垂直片基**
        // 是镜头里可独立设置的真值。放在这里而不是各 setter 里，是为了让「任何写入路径」
        // （`set_lens` / `set_focal_length` / `set_fov_y` / 兼容构造）都过同一道闸，
        // 否则 `lens().fov_x_rad()` 与 `perspective().fov_x_rad()` 会各报一个水平视角。
        if self.aspect.is_finite() && self.aspect > 0.0 {
            self.lens.h_aperture = self.lens.v_aperture * self.aspect;
        }
        // FOV 不是存的真值：每次由 `lens` 现算，再拼 `Perspective` 出矩阵。
        self.perspective = Perspective {
            fov_y_rad: self.lens.fov_y_rad(),
            aspect: self.aspect,
            znear: self.znear,
            zfar: self.zfar,
            depth_range: self.depth_range,
            y_flip: self.y_flip,
        };
        self.projection = self.perspective.to_mat4();
        // 抖动只在裁剪空间平移 `x`/`y`：`w` 行不变，所以透视除法之后正好等于 NDC 偏移。
        let shift = Mat4::from_trs(
            Vec3::new(self.jitter.x, self.jitter.y, 0.0),
            geom23_core::math::Quat::IDENTITY,
            Vec3::ONE,
        );
        self.view_projection = shift * self.projection * self.view;
    }

    /// 亚像素抖动（NDC）。`Vec2::ZERO` = 不抖动。
    pub fn jitter(&self) -> Vec2 {
        self.jitter
    }

    /// 设置亚像素抖动（NDC）。抗锯齿的抖动序列由 `aa::stage` 给，本类型只负责让它生效。
    pub fn set_jitter(&mut self, jitter: Vec2) {
        if jitter.x.is_finite() && jitter.y.is_finite() {
            self.jitter = jitter;
            self.recompute();
        }
    }

    /// 带抖动的一份副本（`Camera` 是 `Copy`，原相机不动）。
    pub fn jittered(&self, jitter: Vec2) -> Self {
        let mut camera = *self;
        camera.set_jitter(jitter);
        camera
    }

    /// 视图矩阵。
    pub fn view(&self) -> &Mat4 {
        &self.view
    }

    /// 投影矩阵。
    pub fn projection(&self) -> &Mat4 {
        &self.projection
    }

    /// 视图投影组合矩阵（缓存值）。
    pub fn view_projection(&self) -> &Mat4 {
        &self.view_projection
    }

    /// 相机位置。
    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    /// 近平面距离。
    pub fn znear(&self) -> f32 {
        self.znear
    }

    /// 投影参数快照（`fov_y_rad` 由 [`Self::lens`] 派生，是只读缓存）。
    ///
    /// 要改视角请用 [`Self::set_fov_y`] / [`Self::set_focal_length`] /
    /// [`Self::set_lens`]；直接改返回值不会影响相机（共享引用也改不动）。
    pub fn perspective(&self) -> &Perspective {
        &self.perspective
    }

    /// 镜头真值（焦距 + 片基 + 移轴）。
    pub fn lens(&self) -> &Lens {
        &self.lens
    }

    /// 整体替换镜头；FOV 与投影矩阵由新镜头派生。
    ///
    /// 焦距、垂直片基、移轴按传入值生效；**横向片基**（`h_aperture`）由
    /// [`Self::recompute`] 按当前宽高比重算（§11.2），传入值不保留。
    pub fn set_lens(&mut self, lens: Lens) {
        self.lens = lens;
        self.recompute();
    }

    /// 当前焦距（`Lens.focal_length`）。
    pub fn focal_length(&self) -> f32 {
        self.lens.focal_length
    }

    /// 设焦距：非有限 / 非正数忽略（与 [`Self::set_aspect`] 同口径）。
    /// 片基不动，FOV 随之变窄/变宽。
    pub fn set_focal_length(&mut self, focal_length: f32) {
        if focal_length.is_finite() && focal_length > 0.0 {
            self.lens.focal_length = focal_length;
            self.recompute();
        }
    }

    /// 当前垂直视场角（弧度），由镜头派生。
    pub fn fov_y_rad(&self) -> f32 {
        self.lens.fov_y_rad()
    }

    /// 按垂直视场角（弧度）设视角：折算成焦距写进 `lens`，**片基保持不变**。
    ///
    /// 只接受有限且落在 `(0, π)` 的值；非法输入忽略（与 `Rig::set_fov_y_deg`
    /// 夹 `(0, 180°)` 的行为一致）。读回 [`Self::fov_y_rad`] 与输入一致。
    pub fn set_fov_y(&mut self, fov_y_rad: f32) {
        if fov_y_rad.is_finite() && fov_y_rad > 0.0 && fov_y_rad < core::f32::consts::PI {
            self.lens.focal_length =
                Lens::focal_from_fov_y(self.lens.v_aperture, fov_y_rad);
            self.recompute();
        }
    }

    /// 换视图矩阵（相机移动后调）。
    pub fn set_view(&mut self, view: Mat4, eye: Vec3) {
        self.view = view;
        self.eye = eye;
        self.recompute();
    }

    /// 换投影参数（视口尺寸变化后调 `set_aspect` / [`Self::set_resolution`] 或这个）。
    ///
    /// 入参里的 `fov_y_rad` 不是留存真值：合法时立即按当前垂直片基折算成焦距写进
    /// `lens`；`aspect` / 近远平面 / 深度范围 / Y 翻转照抄。之后 `recompute`
    /// 会从 `lens` 重新派生 FOV 与矩阵。
    pub fn set_perspective(&mut self, perspective: Perspective) {
        if perspective.fov_y_rad.is_finite()
            && perspective.fov_y_rad > 0.0
            && perspective.fov_y_rad < core::f32::consts::PI
        {
            self.lens.focal_length =
                Lens::focal_from_fov_y(self.lens.v_aperture, perspective.fov_y_rad);
        }
        self.aspect = perspective.aspect;
        self.znear = perspective.znear;
        self.zfar = perspective.zfar;
        self.depth_range = perspective.depth_range;
        self.y_flip = perspective.y_flip;
        self.recompute();
    }

    /// 只改宽高比（resize 时最常用）。
    ///
    /// 横向片基由 [`Self::recompute`] 跟着 `v_aperture · aspect` 走（§11.2：宽高比的
    /// 唯一来源是分辨率），垂直片基与焦距不动。
    pub fn set_aspect(&mut self, aspect: f32) {
        if aspect.is_finite() && aspect > 0.0 {
            self.aspect = aspect;
            self.recompute();
        }
    }

    /// 按视口像素尺寸设宽高比（§11.2）：`aspect = width / height`。
    /// 零尺寸忽略（与 [`Self::set_aspect`] 的非法值口径一致）。
    ///
    /// 片基横向随宽高比同步（见 [`Self::set_aspect`]）；USD 文档侧的
    /// `horizontalAperture` 仍由导出路径（`sync_document` 一类）按 §11.2 自己写。
    pub fn set_resolution(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.set_aspect(width as f32 / height as f32);
        }
    }

    /// 视图投影的逆矩阵。奇数尺寸或退化视口时为 `None`。
    pub fn inverse_view_projection(&self) -> Option<Mat4> {
        self.view_projection.inverse()
    }

    /// 视锥，剔除用。
    pub fn frustum(&self) -> Frustum {
        Frustum::from_view_projection(&self.view_projection)
    }

    /// 世界坐标 → NDC。点在相机后方（`w <= 0`）时返回 `None`。
    ///
    /// 反向 Z 下 `z` 越大越近：近平面 `1.0`、远平面 `0.0`。
    pub fn world_to_ndc(&self, point: Vec3) -> Option<Vec3> {
        let clip = self.view_projection.mul_vec4(point.extend(1.0));
        if clip.w <= 0.0 || !clip.w.is_finite() {
            return None;
        }
        Some(Vec3::new(clip.x / clip.w, clip.y / clip.w, clip.z / clip.w))
    }

    /// NDC 屏幕射线（拾取用）。
    ///
    /// `ndc` 的 `y` 向上；`z` 不参与，内部固定取近平面的 `z = 1` 与远平面的 `z = 0` 两点。
    /// 相机矩阵奇异时返回 `None`（见模块头「不返回单位矩阵兜底」）。
    // 方向与符号约定：入参 `ndc.y` 向上，出参 `dir` 由近及远、指向场景（不是指向相机）；
    // 屏幕像素转 NDC 时的那次 `y` 翻转由调用方做，本函数不再翻（`11` §四）。
    pub fn screen_ray(&self, ndc: Vec2) -> Option<Ray> {
        let inv = self.inverse_view_projection()?;
        self.screen_ray_with_inv(&inv, ndc)
    }

    /// NDC 屏幕射线（**复用一份逆矩阵**）：热路径每帧只求一次逆，逐像素把它传进来。
    ///
    /// 为什么要有这一条：[`Self::screen_ray`] 每调一次就求一次 `view_projection` 的逆
    /// （完整 4×4 求逆），而光追是**每像素每样本一条相机射线**——1280×800 一帧就是
    /// 一百万次矩阵求逆，比追一条简单场景的射线贵得多。追图这类「一帧几十万条射线」
    /// 的调用方应当：帧首 `let inv = camera.inverse_view_projection();` 求一次，
    /// 之后逐像素调本函数。
    ///
    /// 口径与 [`Self::screen_ray`] 完全一致（同一个 `unproject`、同样的近/远平面取点）。
    pub fn screen_ray_with_inv(&self, inv: &Mat4, ndc: Vec2) -> Option<Ray> {
        let near = unproject(inv, ndc, 1.0)?;
        let far = unproject(inv, ndc, 0.0)?;
        let dir = (far - near).try_normalized()?;
        Some(Ray::new(near, dir))
    }

    /// 视锥测试的便捷封装：`true` 表示「可能在视锥内」（含边界相交）。
    pub fn aabb_visible(&self, aabb: &Aabb3) -> bool {
        !matches!(self.frustum().test_aabb(aabb), Intersect::Out)
    }
}

/// 把一个 NDC 点反变换回世界坐标（透视除法在 `mul_point` 里做）。
fn unproject(inv_view_projection: &Mat4, ndc: Vec2, z: f32) -> Option<Vec3> {
    inv_view_projection.mul_point(Vec3::new(ndc.x, ndc.y, z))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 微基准：逐射线求逆 vs 复用一份逆矩阵（光追每像素每样本一条相机射线）。
    ///
    /// 跑法：`cargo test --offline --release -p geom23-render --lib bench_screen_ray -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_screen_ray() {
        let cam = Camera::from_eye_target(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            16.0 / 9.0,
        );
        let n = 200_000u32;
        let t0 = std::time::Instant::now();
        let mut acc = 0.0f32;
        for i in 0..n {
            let ndc = Vec2::new((i % 1000) as f32 / 1000.0, (i / 1000) as f32 / 200.0);
            if let Some(r) = cam.screen_ray(ndc) {
                acc += r.direction.x;
            }
        }
        let per_call = t0.elapsed().as_secs_f64() * 1e9 / n as f64;
        let inv = cam.inverse_view_projection().unwrap();
        let t1 = std::time::Instant::now();
        let mut acc2 = 0.0f32;
        for i in 0..n {
            let ndc = Vec2::new((i % 1000) as f32 / 1000.0, (i / 1000) as f32 / 200.0);
            if let Some(r) = cam.screen_ray_with_inv(&inv, ndc) {
                acc2 += r.direction.x;
            }
        }
        let per_call2 = t1.elapsed().as_secs_f64() * 1e9 / n as f64;
        assert_eq!(acc.to_bits(), acc2.to_bits(), "两条路必须给同一条射线");
        println!(
            "BENCH camera.screen_ray: {per_call:.1} ns/条 · 复用逆矩阵 {per_call2:.1} ns/条 · 提速 {:.1}×",
            per_call / per_call2
        );
    }

    fn camera() -> Camera {
        // 站在 +Z 上看向原点。
        Camera::from_eye_target(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y, 16.0 / 9.0)
    }

    #[test]
    fn eye_and_frustum_are_consistent() {
        let cam = camera();
        assert!((cam.eye() - Vec3::new(0.0, 0.0, 5.0)).length() < 1e-5);
        assert!(cam.aabb_visible(&Aabb3::from_center_extents(Vec3::ZERO, Vec3::ONE)));
        // 相机背后
        assert!(!cam.aabb_visible(&Aabb3::from_center_extents(
            Vec3::new(0.0, 0.0, 50.0),
            Vec3::ONE
        )));
    }

    #[test]
    fn center_point_maps_to_ndc_center() {
        let cam = camera();
        let ndc = cam.world_to_ndc(Vec3::ZERO).unwrap();
        assert!(ndc.x.abs() < 1e-5);
        assert!(ndc.y.abs() < 1e-5);
        // 反向 Z：深度 ≈ znear / 距离 = 0.1 / 5 = 0.02，落在 (0, 1) 且离 1 很远。
        assert!((ndc.z - 0.02).abs() < 1e-3, "z={}", ndc.z);
    }

    #[test]
    fn closer_points_have_larger_reverse_z() {
        let cam = camera();
        let near = cam.world_to_ndc(Vec3::new(0.0, 0.0, 1.0)).unwrap();
        let far = cam.world_to_ndc(Vec3::new(0.0, 0.0, -100.0)).unwrap();
        assert!(near.z > far.z, "near={} far={}", near.z, far.z);
        assert!((0.0..=1.0).contains(&near.z) && (0.0..=1.0).contains(&far.z));
    }

    #[test]
    fn right_of_camera_maps_to_positive_x() {
        let cam = camera();
        let ndc = cam.world_to_ndc(Vec3::new(1.0, 0.0, 0.0)).unwrap();
        assert!(ndc.x > 0.0);
    }

    #[test]
    fn points_behind_camera_have_no_ndc() {
        let cam = camera();
        assert!(cam.world_to_ndc(Vec3::new(0.0, 0.0, 10.0)).is_none());
    }

    #[test]
    fn center_ray_points_forward() {
        let cam = camera();
        let ray = cam.screen_ray(Vec2::ZERO).unwrap();
        assert!((ray.direction - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-4);
        // 起点在近平面上。
        assert!((ray.origin.z - (5.0 - DEFAULT_ZNEAR)).abs() < 1e-3);
    }

    #[test]
    fn ray_through_ndc_of_point_reaches_point() {
        let cam = camera();
        let target = Vec3::new(1.5, -0.5, 0.0);
        let ndc = cam.world_to_ndc(target).unwrap();
        let ray = cam.screen_ray(ndc.xy()).unwrap();
        // 射线到目标点的垂直距离应接近 0。
        let to_target = target - ray.origin;
        let proj = ray.direction * to_target.dot(ray.direction);
        let dist = (to_target - proj).length();
        assert!(dist < 1e-4, "dist={dist}");
    }

    #[test]
    fn inverse_view_projection_round_trips() {
        let cam = camera();
        let inv = cam.inverse_view_projection().unwrap();
        let p = Vec3::new(0.3, -0.2, -1.0);
        let ndc = cam.world_to_ndc(p).unwrap();
        let back = inv.mul_point(ndc).unwrap();
        assert!((back - p).length() < 1e-4, "back={back:?}");
    }

    #[test]
    fn set_aspect_updates_projection_only() {
        let mut cam = camera();
        let before = *cam.projection();
        cam.set_aspect(4.0 / 3.0);
        assert_ne!(cam.projection().cols[0], before.cols[0]);
        // 非法宽高比被忽略，矩阵保持不变。
        let keep = *cam.projection();
        cam.set_aspect(0.0);
        assert_eq!(cam.projection().cols, keep.cols);
    }

    /// 验收：35mm 焦距 + 垂直片基 15.29 建相机后，FOV 与投影矩阵必须对齐
    /// **手算公式** `2·atan(15.29/(2·35))`，而不是拿代码自己和自己比（§11.1）。
    #[test]
    fn focal_length_roundtrip() {
        let lens = Lens {
            focal_length: 35.0,
            v_aperture: 15.29,
            h_aperture: 20.955,
            ..Lens::default()
        };
        let aspect = 16.0 / 9.0;
        let cam = Camera::from_lens(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            &lens,
            aspect,
        );

        // 手算垂直 FOV：θy = 2·atan(15.29 / (2·35)) ≈ 0.4301 rad（≈24.64°）。
        let expected_fov = 2.0_f32 * (15.29_f32 / (2.0_f32 * 35.0_f32)).atan();
        assert!(
            (cam.fov_y_rad() - expected_fov).abs() < 1e-4,
            "相机 fov={}，手算={expected_fov}",
            cam.fov_y_rad()
        );
        assert!(
            (cam.lens().fov_y_rad() - expected_fov).abs() < 1e-4,
            "Lens.fov_y={}",
            cam.lens().fov_y_rad()
        );

        // m11（列主序第 1 列第 1 行，即 cols[1][1]）= 1/tan(fov_y/2)。
        let m11 = cam.projection().cols[1][1];
        let expected_m11 = 1.0 / (expected_fov * 0.5).tan();
        assert!(
            (m11 - expected_m11).abs() < 1e-5,
            "m11={m11}，手算={expected_m11}"
        );

        // 与同 fov / aspect / 近远面的 `Perspective` 逐元素一致
        // （深度范围、Y 翻转都取默认：ZeroToOne、不翻 Y）。
        let expected = Perspective::new(expected_fov, aspect, DEFAULT_ZNEAR, DEFAULT_ZFAR);
        let expected_mat = expected.to_mat4();
        for (col, want) in cam.projection().cols.iter().zip(expected_mat.cols.iter()) {
            for (a, b) in col.iter().zip(want.iter()) {
                assert!((a - b).abs() < 1e-5, "投影矩阵元素 {a} vs {b}");
            }
        }
    }

    /// 焦距 35→85：FOV 单调变小，而垂直/水平片基不动——焦距是视场真值。
    #[test]
    fn longer_focal_length_narrows_fov_and_keeps_aperture() {
        let lens = Lens {
            focal_length: 35.0,
            v_aperture: 15.29,
            h_aperture: 20.955,
            ..Lens::default()
        };
        let mut cam = Camera::from_lens(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            &lens,
            16.0 / 9.0,
        );
        let fov_35 = cam.fov_y_rad();
        let v_aperture = cam.lens().v_aperture;
        let h_aperture = cam.lens().h_aperture;

        cam.set_focal_length(85.0);
        let fov_85 = cam.fov_y_rad();

        assert!(
            fov_85 < fov_35,
            "35mm fov={fov_35} 应大于 85mm fov={fov_85}"
        );
        assert!((cam.lens().focal_length - 85.0).abs() < 1e-6);
        assert!(
            (cam.lens().v_aperture - v_aperture).abs() < 1e-6,
            "改焦距不许动垂直片基"
        );
        assert!(
            (cam.lens().h_aperture - h_aperture).abs() < 1e-6,
            "改焦距不许动水平片基"
        );
    }

    /// `set_fov_y`（按视角设）写进去的是折算焦距：片基不变，再读回 FOV 与输入一致。
    #[test]
    fn set_fov_y_writes_focal_and_round_trips() {
        let lens = Lens {
            focal_length: 35.0,
            v_aperture: 15.29,
            h_aperture: 20.955,
            ..Lens::default()
        };
        let mut cam = Camera::from_lens(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            &lens,
            16.0 / 9.0,
        );
        let v_aperture = cam.lens().v_aperture;
        let input_fov = 40.0_f32.to_radians();

        cam.set_fov_y(input_fov);

        // 片基不动；焦距 = v / (2·tan(fov/2))。
        assert!((cam.lens().v_aperture - v_aperture).abs() < 1e-6);
        let expected_focal = Lens::focal_from_fov_y(v_aperture, input_fov);
        assert!(
            (cam.focal_length() - expected_focal).abs() < 1e-4,
            "折算焦距={}，应为 {expected_focal}",
            cam.focal_length()
        );
        // FOV 是派生量：从焦距读回与输入一致（tan/atan 往返误差）。
        assert!(
            (cam.fov_y_rad() - input_fov).abs() < 1e-4,
            "读回 fov={}，输入={input_fov}",
            cam.fov_y_rad()
        );
        assert!(
            (cam.perspective().fov_y_rad - input_fov).abs() < 1e-4,
            "派生投影缓存的 fov 也要与输入一致"
        );

        // 非法视角（0、π、NaN）忽略，焦距保持上一次合法值。
        let keep_focal = cam.focal_length();
        cam.set_fov_y(0.0);
        cam.set_fov_y(core::f32::consts::PI);
        cam.set_fov_y(f32::NAN);
        assert_eq!(cam.focal_length().to_bits(), keep_focal.to_bits());
    }

    #[test]
    fn set_view_moves_eye() {
        let mut cam = camera();
        let new_eye = Vec3::new(2.0, 2.0, 2.0);
        let view = Mat4::look_at_rh(new_eye, Vec3::ZERO, Vec3::Y);
        cam.set_view(view, new_eye);
        assert!((cam.eye() - new_eye).length() < 1e-5);
        assert!(cam.world_to_ndc(Vec3::ZERO).unwrap().x.abs() < 1e-5);
    }

    #[test]
    fn new_derives_eye_from_view() {
        let eye = Vec3::new(3.0, 4.0, 5.0);
        let view = Mat4::look_at_rh(eye, Vec3::ZERO, Vec3::Y);
        let persp = Perspective::new(DEFAULT_FOV_Y, 1.0, DEFAULT_ZNEAR, DEFAULT_ZFAR);
        let cam = Camera::new(&persp, view);
        assert!((cam.eye() - eye).length() < 1e-4, "eye={:?}", cam.eye());
    }

    #[test]
    fn screen_space_camera_is_identity() {
        let cam = Camera::screen_space();
        // 顶点按裁剪空间直接给：VP 必须是单位阵，任何缩放都会让整幅贴片偏一半。
        assert_eq!(cam.view_projection().cols, Mat4::IDENTITY.cols);
        assert_eq!(cam.projection().cols, Mat4::IDENTITY.cols);
        let inv = cam.inverse_view_projection().unwrap();
        assert_eq!(inv.cols, Mat4::IDENTITY.cols);
    }

    /// 水平视角只有一个答案：片基横向按 `aspect` 补齐后，
    /// `lens().fov_x_rad()` 与 `perspective().fov_x_rad()` 必须相等
    /// （否则同一台相机会报两个水平 FOV，§11.2 的宽高比也会被悄悄绕开）。
    #[test]
    fn lens_horizontal_fov_matches_aspect() {
        // 兼容入口（拿 `Perspective` 换焦距）：默认片基比 20.955/15.29 与 16:9 不一致，
        // 构造时必须按 aspect 补横向片基。
        let persp = Perspective::new(DEFAULT_FOV_Y, 16.0 / 9.0, DEFAULT_ZNEAR, DEFAULT_ZFAR);
        let mut cam = Camera::from_look_at(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            &persp,
        );
        assert!(
            (cam.lens().fov_x_rad() - cam.perspective().fov_x_rad()).abs() < 1e-5,
            "lens fov_x={} perspective fov_x={}",
            cam.lens().fov_x_rad(),
            cam.perspective().fov_x_rad()
        );

        // resize：改宽高比同样同步横向片基，垂直片基与焦距不动。
        let (v_aperture, focal) = (cam.lens().v_aperture, cam.lens().focal_length);
        cam.set_aspect(4.0 / 3.0);
        assert!((cam.lens().v_aperture - v_aperture).abs() < 1e-6);
        assert!((cam.lens().focal_length - focal).abs() < 1e-6);
        assert!(
            (cam.lens().h_aperture - v_aperture * 4.0 / 3.0).abs() < 1e-5,
            "h_aperture={}",
            cam.lens().h_aperture
        );
        assert!(
            (cam.lens().fov_x_rad() - cam.perspective().fov_x_rad()).abs() < 1e-5,
            "resize 之后水平视角仍要一个答案"
        );

        // 同一份 `Lens` 换一个分辨率：垂直 FOV 不变，水平 FOV 随宽高比走。
        let lens = *cam.lens();
        let wide = Camera::from_lens(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            &lens,
            2.0,
        );
        let tall = Camera::from_lens(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            &lens,
            1.0,
        );
        assert!((wide.fov_y_rad() - tall.fov_y_rad()).abs() < 1e-6, "垂直 FOV 只看片基与焦距");
        assert!(wide.perspective().fov_x_rad() > tall.perspective().fov_x_rad());
    }
}
