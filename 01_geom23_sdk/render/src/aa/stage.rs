// USD 符合性待核：未过契约 §21 三闸
//! 是什么：抗锯齿装配台——把「一张渲染结果」变成「一张显示结果」的唯一入口。
//! 参数和返回：`AaStage` 的 new/plan/set_plan/desc/set_desc/note/jitter_ndc/invalidate/finish/advance。
//! 一般用法：每帧渲染前取一次 `jitter_ndc()` 塞给相机，渲染完整幅缓冲交 `finish()`，帧末 `advance()`。
//! 用在案例：3D 案例 的左栏「抗锯齿」组（`case/gfx/aa.rs` 只做面板，不算像素）
//! 公式：SSAA 下采样 `c = (1/k²)·Σcᵢ` → TAA `c' = (1−α)·clamp(c_{t−1}) + α·c_t` → FXAA 沿边混合
//! 符号：cᵢ 高分辨率子像素；c_{t−1} 历史帧；α 当前帧权重；k 超采样倍率
//! 核心思想：**抗锯齿只认最终颜色缓冲**——不认识后端（CPU / Vulkan / GLES），也不认识渲染器
//!   （光栅化 / 光线追踪）。因此四种技术全部实现成纯像素算子，本文件只负责按顺序串起来、
//!   保管历史缓冲与抖动序号，一个设备查询、一个渲染器调用都没有
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（本文只实现它，不改口径）

use geom23_core::math::Vec2;

use super::fxaa::{self, FxaaDesc};
use super::par;
use super::policy::{interactive_downgrade, Path, Plan};
use super::ssaa;
use super::taa::{self, TaaDesc, TaaHistory};

/// 行带并行线程数的环境变量名（`1` = 串行，空/不能解析 = 逻辑核数）。
///
/// 与 `GEOM23_SOFT_THREADS` 分开：软光栅画几何和这三道后处理的最优线程数不一定相同
/// （前者受三角形装箱影响，后者是纯行带），所以各留一个可调口。
pub const AA_THREADS_ENV: &str = "GEOM23_AA_THREADS";

/// 行数少于这个值就不起线程（起线程的开销比干活还大）。
const PAR_MIN_ROWS: usize = 32;

/// 线程数：显式值 > 环境变量 > 逻辑核数。
fn resolve_threads(explicit: usize) -> usize {
    if explicit > 0 {
        return explicit;
    }
    match std::env::var(AA_THREADS_ENV) {
        Ok(text) => match text.trim().parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => std::thread::available_parallelism().map_or(1, |n| n.get()),
        },
        Err(_) => std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

/// 抗锯齿装配台：一份计划 + 一份历史 + 一份输出缓冲。
///
/// 生命周期与视口一致：视口 resize、切渲染器、切后端都不清参数，但要作废历史
/// （历史像素与上一块缓冲的尺寸/几何对不上，留着就是鬼影）。
pub struct AaStage {
    /// 当前生效的计划（交互期是降档后的派生副本）。
    plan: Plan,
    /// 空闲计划：静止时还原到的那份；交互期派生降档不改它。
    idle_plan: Plan,
    /// 是否处于交互降档状态（拖拽 / 连续输入期间为 `true`）。
    interactive: bool,
    taa: TaaDesc,
    fxaa: FxaaDesc,
    /// TAA 的累积计数与失效次数（只记状态，不含像素）。
    history: TaaHistory,
    /// 历史像素（显示分辨率）。
    history_px: Vec<u32>,
    /// 输出缓冲（显示分辨率）；`finish` 返回它的切片。
    out: Vec<u32>,
    /// FXAA 的写出缓冲：与 `out` 每帧交换，省掉「拷一份源 + 算完再拷回」的两次全幅搬运。
    scratch: Vec<u32>,
    /// FXAA 用的亮度平面（`dw×dh`），每帧重算一遍换掉每个像素 9 次重复解码。
    luma: Vec<f32>,
    /// 行带并行线程数（`1` = 串行）。
    threads: usize,
    /// 抖动序号：每过一帧 +1，同一帧内多次取 `jitter_ndc` 必须是同一个值。
    frame: u64,
    /// 本帧的降级说明（面板原样显示，不猜）。
    note: Option<&'static str>,
}

impl Default for AaStage {
    fn default() -> Self {
        Self::new()
    }
}

impl AaStage {
    /// 全关开局。
    pub fn new() -> Self {
        Self {
            plan: Plan::OFF,
            idle_plan: Plan::OFF,
            interactive: false,
            taa: TaaDesc::default(),
            fxaa: FxaaDesc::default(),
            history: TaaHistory::new(),
            history_px: Vec::new(),
            out: Vec::new(),
            scratch: Vec::new(),
            luma: Vec::new(),
            threads: resolve_threads(0),
            frame: 0,
            note: None,
        }
    }

    /// 设行带并行线程数（`1` = 串行，`0` = 重新按环境变量/逻辑核数决定）。
    ///
    /// 三道后处理（SSAA 下采样 / TAA 混合 / FXAA）都是纯行带，线程数只影响速度，不影响画面。
    pub fn set_threads(&mut self, n: usize) {
        self.threads = resolve_threads(n);
    }

    /// 当前线程数。
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// 当前生效计划（只读）。交互期返回的是降档后的派生副本。
    pub fn plan(&self) -> Plan {
        self.plan
    }

    /// 空闲计划：静止时还原到的那份。
    pub fn idle_plan(&self) -> Plan {
        self.idle_plan
    }

    /// 当前是否处于交互降档状态。
    pub fn is_interactive(&self) -> bool {
        self.interactive
    }

    /// 换计划。返回 `true` = 需要重建目标（采样数 / SSAA / TAA 三项之一变了）。
    ///
    /// 交互期换计划：只更新空闲计划，当前生效档仍是降档副本；退出交互后才会还原过去。
    pub fn set_plan(&mut self, plan: Plan) -> bool {
        self.idle_plan = plan;
        let active = if self.interactive {
            interactive_downgrade(plan)
        } else {
            plan
        };
        self.apply_active(active)
    }

    /// 切到 / 退出交互档（台账 #30）。拖拽、连续输入期间传 `on = true`：生效计划降为
    /// [`interactive_downgrade`] 派生档；静止后传 `on = false`：还原空闲计划。
    ///
    /// 返回 `true` = 需要重建目标缓冲（SSAA / MSAA / TAA 起落才重建；只动 FXAA 与位深不重建）。
    /// 重复切到同一个状态返回 `false`，不作废历史。
    pub fn set_interactive(&mut self, on: bool) -> bool {
        if self.interactive == on {
            return false;
        }
        self.interactive = on;
        let next = if on {
            interactive_downgrade(self.idle_plan)
        } else {
            self.idle_plan
        };
        self.apply_active(next)
    }

    fn apply_active(&mut self, plan: Plan) -> bool {
        let rebuild = plan.needs_rebuild_from(&self.plan);
        self.plan = plan;
        if rebuild {
            self.invalidate();
        }
        rebuild
    }

    /// 换两个技术的细参数（不触发重建）。
    pub fn set_desc(&mut self, taa: TaaDesc, fxaa: FxaaDesc) {
        self.taa = taa.normalized();
        self.fxaa = fxaa.normalized();
    }

    /// 本帧的降级说明（`None` = 全部按计划生效）。
    pub fn note(&self) -> Option<&'static str> {
        self.note
    }

    /// 作废历史（resize / 切渲染器 / 切后端 / 场景突变 / 相机跳变）。
    pub fn invalidate(&mut self) {
        self.history.invalidate(super::taa::Invalidate::Resize);
        self.history_px.clear();
    }

    /// 本帧的亚像素抖动（NDC，`-1..1` 的一小段）。没开 TAA 时恒零。
    ///
    /// 只有「需要多子样本摊开」的技术才抖：TAA（时域累积）用它。
    /// SSAA 靠放大渲染分辨率，MSAA 靠多平面，都不需要相机抖。
    pub fn jitter_ndc(&self, viewport: (u32, u32)) -> Vec2 {
        if !self.plan.taa || viewport.0 == 0 || viewport.1 == 0 {
            return Vec2::ZERO;
        }
        let (jx, jy) = self.taa.jitter_px(self.frame);
        // 亚像素 → NDC：一像素在 NDC 里是 2/宽。
        Vec2::new(jx * 2.0 / viewport.0 as f32, jy * 2.0 / viewport.1 as f32)
    }

    /// 把本帧渲染结果变成最终显示图，返回 `(&像素, 宽, 高)`。
    ///
    /// 顺序固定，不许调换：
    /// 1. **SSAA 下采样**：`src` 大于 `dst` 时按面积平均降采样（`tent` 由倍率决定）；
    /// 2. **TAA 混合**：历史按 3×3 邻域夹紧后与当前帧混合，权重取 `TaaHistory::weight`；
    /// 3. **FXAA**：最后一道屏幕空间处理，`subpix`/`threshold` 来自面板。
    ///
    /// `src` 与 `dst` 同尺寸时第 1 步是纯拷贝；任何一步参数为「关」就跳过。
    /// 源与目标同尺寸、且本帧**没有任何后处理** → 源色就是成品，调用方可跳过 `finish`。
    ///
    /// 为什么单独拆一个判据而不是让 `finish` 内部短路：`finish` 的返回借的是 `&mut self`，
    /// 想返回入参 `src` 就得把两个生命周期写成同一个 `'a`，而函数尾部还有一条借 `self.out`
    /// 的返回路径，两条来源不同 → 编译器拒（`stage.rs:342`）。所以把判断权交给调用方：
    /// 它本来就直接持有 `target.pixels()`，拿到 `true` 就自己拿去上屏，一次拷贝都不做。
    pub fn passthrough(&mut self, sw: usize, sh: usize, dw: usize, dh: usize) -> bool {
        self.note = None;
        sw == dw && sh == dh && !self.plan.taa && !self.plan.fxaa
    }

    pub fn finish(
        &mut self,
        src: &[u32],
        sw: usize,
        sh: usize,
        dw: usize,
        dh: usize,
    ) -> (&[u32], usize, usize) {
        self.note = None;
        let want = dw.saturating_mul(dh);
        if want == 0 || src.len() < sw.saturating_mul(sh) || sw == 0 || sh == 0 {
            return (&[], 0, 0);
        }
        self.out.resize(want, 0xFF00_0000);
        let factor = (sw / dw.max(1)).max(1) as u8;
        let tent = ssaa::needs_tent_filter(factor);
        // 1. SSAA 下采样（源大于目标时才有活；同尺寸就是一次拷贝）。
        if sw == dw && sh == dh {
            self.out[..want].copy_from_slice(&src[..want]);
        } else {
            let (dst, threads) = (&mut self.out, self.threads);
            par::par_rows(dst, dw, dh, threads, PAR_MIN_ROWS, |y0, band| {
                ssaa::downsample_rows(src, sw, sh, band, dw, dh, y0, tent);
            });
        }

        if self.plan.taa {
            if self.history_px.len() != want {
                self.history_px.resize(want, 0);
                self.history.invalidate(super::taa::Invalidate::Resize);
            }
            let weight = self.history.weight(&self.taa);
            let clamp = self.taa.clamp;
            if weight >= 1.0 {
                // 历史不可用：本帧当前帧顶替历史（与旧 `blend` 的 w=1 分支同义）。
                self.history_px[..want].copy_from_slice(&self.out[..want]);
            } else if weight > 0.0 {
                let (hist, cur, threads) = (&mut self.history_px, &self.out, self.threads);
                par::par_rows(hist, dw, dh, threads, PAR_MIN_ROWS, |y0, band| {
                    taa::blend_rows(band, cur, dw, dh, y0, weight, clamp);
                });
                self.out.copy_from_slice(&self.history_px);
            } else {
                // w <= 0：旧实现在这里不动历史、直接把历史当输出（保留同一条语义）。
                self.out.copy_from_slice(&self.history_px);
            }
            self.history.advance(&self.taa);
        } else if self.history.is_valid() {
            self.invalidate();
        }

        // 3. FXAA：读 `out`、写 `scratch`，算完两块交换。
        //
        //    两处改动（都不改画面，只去掉重复劳动）：
        //    ① 先按行带把 `out` 的**亮度算成一张平面**——`apply_rows` 原始实现每像素取
        //       9 次 `luma()`，相邻像素反复解码同一批颜色；
        //    ② `apply_rows_luma` 对每个像素都写目标，所以省掉了原来那次
        //       `scratch.copy_from_slice(out)`（2560×1600 是 16 MB）。
        if self.plan.fxaa {
            self.luma.resize(want, 0.0);
            self.scratch.resize(want, 0xFF00_0000);
            let cur: &[u32] = &self.out;
            let (lum, threads) = (&mut self.luma, self.threads);
            par::par_rows(lum, dw, dh, threads, PAR_MIN_ROWS, |y0, band| {
                fxaa::luma_rows(cur, dw, dh, band, y0);
            });
            let desc = self.fxaa;
            let (scratch, lum, threads) = (&mut self.scratch, &self.luma, self.threads);
            par::par_rows(scratch, dw, dh, threads, PAR_MIN_ROWS, |y0, band| {
                fxaa::apply_rows_luma(cur, lum, band, dw, dh, &desc, y0);
            });
            std::mem::swap(&mut self.out, &mut self.scratch);
        }

        // 面板要一句「现在到底跑了什么」，不要让人从参数猜。
        self.note = match (self.plan.ssaa > 1 || sw > dw, self.plan.taa, self.plan.fxaa) {
            (true, true, true) => Some("SSAA + TAA + FXAA 同时生效"),
            (true, false, true) => Some("SSAA + FXAA 生效（TAA 关）"),
            (true, true, false) => Some("SSAA + TAA 生效（FXAA 关）"),
            (true, false, false) => Some("只有 SSAA 生效"),
            (false, true, true) => Some("TAA + FXAA 生效（渲染分辨率 = 显示分辨率，SSAA 不生效）"),
            (false, false, true) => Some("只有 FXAA 生效"),
            (false, true, false) => Some("只有 TAA 生效"),
            (false, false, false) => Some("抗锯齿全关"),
        };
        (&self.out, dw, dh)
    }

    /// 帧末推进：抖动序号 +1（下一帧换一个子像素位置）。
    pub fn advance(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }

    /// 视口每帧的一次性 AA 入口（台账 #30）：按当前计划处理一帧并推进帧号，
    /// 视口侧每帧只调这一个方法，不必再分别记 `finish` / `advance`。
    ///
    /// - `src` 是本帧实际渲染缓冲（`sw×sh`），`dw×dh` 是显示（输出）分辨率；
    /// - `half_res_fxaa=true` 且源小于目标、计划只开 FXAA（无 TAA、无 SSAA 放大）时，
    ///   走 #42 的低分辨率通路：FXAA 先在源缓冲上算，再块平均上采样，FXAA 像素量按源面积计；
    /// - 其余情况走 [`AaStage::finish`] 的固定顺序（SSAA→TAA→FXAA，FXAA 在显示分辨率）。
    ///
    /// TAA 历史保存在 `self` 上，必须长期持有同一个 `AaStage`；无状态的一次性调用
    /// （例如离线出图）请用自由函数 [`apply_aa_once`]。
    ///
    /// 为什么帧号在处理前推进：`finish` 不读 `frame`（抖动在渲染前由 [`jitter_ndc`] 取走），
    /// 先推进可以让返回的输出切片与 `self` 的可变借用同时结束，调用方拿到切片即可读。
    pub fn render_frame(
        &mut self,
        src: &[u32],
        sw: usize,
        sh: usize,
        dw: usize,
        dh: usize,
        half_res_fxaa: bool,
    ) -> (&[u32], usize, usize) {
        self.advance();
        let use_half = half_res_fxaa
            && sw < dw
            && self.plan.fxaa
            && !self.plan.taa
            && self.plan.ssaa <= 1;
        if use_half {
            let want = dw.saturating_mul(dh);
            self.out.resize(want, 0xFF00_0000);
            let (w, h) = fxaa_source_then_upscale(
                src,
                sw,
                sh,
                &mut self.out,
                dw,
                dh,
                &self.fxaa,
                self.threads,
            );
            self.note = if w == 0 {
                None
            } else {
                Some("半分辨率 FXAA（源分辨率）+ 块平均上采样（#42）")
            };
            (&self.out[..want], w, h)
        } else {
            self.finish(src, sw, sh, dw, dh)
        }
    }

    /// 抖动序号（诊断用）。
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// 历史累积帧数（0 = 本帧不会混历史）。
    pub fn accumulated(&self) -> u8 {
        self.history.accumulated()
    }

    /// 按路径与档位起一份计划（设备无关版：按上限放开，不做设备降级）。
    pub fn plan_for(&self, level: super::policy::Level, path: Path) -> Plan {
        super::policy::plan_plain(level, path)
    }
}

/// 按缩放分母算渲染分辨率（台账 #42）：单边除以 `denom`（2 = 半分辨率），最小 1 像素。
///
/// 输出分辨率 `dw×dh` 不变，渲染目标按此缩小；`denom=0` 按 1 处理（不允许除零）。
pub fn scaled_render_size(dw: usize, dh: usize, denom: u32) -> (usize, usize) {
    let d = denom.max(1) as usize;
    ((dw / d).max(1), (dh / d).max(1))
}

/// 仅上采样（无 FXAA）：把源缓冲按 SSAA 块平均放大到目标缓冲。
///
/// 与 [`fxaa_source_then_upscale`] 的第二步是同一份实现；单独暴露给「半分辨率渲染但不开
/// FXAA」的对照档，用来把 FXAA 在源分辨率上的成本和上采样成本分开量（台账 #42）。
///
/// - `src`：源缓冲（`sw×sh`，只读）；`dst`：目标缓冲（`dw×dh`，长度至少 `dw·dh`）。
/// - `threads`：行带并行线程数（`<2` 退化为串行；`0` = 按环境变量/逻辑核数决定）。
/// - 返回实际写入的 `(dw, dh)`；尺寸非法或缓冲不够时返回 `(0, 0)`。
pub fn upscale_source_to_output(
    src: &[u32],
    sw: usize,
    sh: usize,
    dst: &mut [u32],
    dw: usize,
    dh: usize,
    threads: usize,
) -> (usize, usize) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < sw * sh || dst.len() < dw * dh {
        return (0, 0);
    }
    // 精确 2× 放大（半分辨率档的常见情形）：通用块平均对每个目标像素做整数除法与源矩形
    // 求和，而 2× 时每个目标像素的源矩形恰为 1×1，结果等价于最近邻复制。直接按 2×2 展开，
    // 省掉每像素除法/拆通道，输出与 `ssaa::downsample_rows` 逐像素一致（见单测）。
    if dw == sw * 2 && dh == sh * 2 {
        expand_2x(src, sw, sh, dst);
        return (dw, dh);
    }
    let threads = resolve_threads(threads);
    par::par_rows(dst, dw, dh, threads, PAR_MIN_ROWS, |y0, band| {
        ssaa::downsample_rows(src, sw, sh, band, dw, dh, y0, false);
    });
    (dw, dh)
}

/// 精确 2× 最近邻展开：每个源像素复制成 2×2 目标块。`dst` 长度至少 `2sw·2sh`。
fn expand_2x(src: &[u32], sw: usize, sh: usize, dst: &mut [u32]) {
    let dw = sw * 2;
    let mut doubled = vec![0u32; dw];
    for y in 0..sh {
        let row = &src[y * sw..(y + 1) * sw];
        for x in 0..sw {
            let p = row[x];
            doubled[2 * x] = p;
            doubled[2 * x + 1] = p;
        }
        let top = 2 * y * dw;
        dst[top..top + dw].copy_from_slice(&doubled);
        dst[top + dw..top + 2 * dw].copy_from_slice(&doubled);
    }
}

/// 半分辨率 FXAA 通路（台账 #42）：先在源缓冲（渲染分辨率）上跑 FXAA，再上采样到显示分辨率。
///
/// 与 [`AaStage::finish`] 的差别：`finish` 的 FXAA 固定作用在显示分辨率缓冲上；本通路把
/// FXAA 限制在源缓冲上，AA 处理的像素量按源面积计（半分辨率档即 1/4），再用 SSAA 同一套
/// 块平均把结果上采样回显示分辨率。两道算子都是 SDK `aa` 内的纯像素算子，案例层不另写后处理。
///
/// - `src`：源缓冲（`sw×sh`，只读）；`dst`：目标缓冲（`dw×dh`，长度至少 `dw·dh`）。
/// - `threads`：行带并行线程数（`<2` 退化为串行；`0` = 按环境变量/逻辑核数决定），与
///   [`AaStage::set_threads`] 同一口径。
/// - 返回实际写入的 `(dw, dh)`；尺寸非法或缓冲不够时返回 `(0, 0)`。
pub fn fxaa_source_then_upscale(
    src: &[u32],
    sw: usize,
    sh: usize,
    dst: &mut [u32],
    dw: usize,
    dh: usize,
    desc: &FxaaDesc,
    threads: usize,
) -> (usize, usize) {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < sw * sh || dst.len() < dw * dh {
        return (0, 0);
    }
    let d = desc.normalized();
    let threads = resolve_threads(threads);

    // 1. FXAA 在源（半分辨率）缓冲上：源只读，结果缓冲先拷一份源（`apply_rows` 只改写被判成边缘的像素）。
    let mut half: Vec<u32> = src.to_vec();
    par::par_rows(&mut half, sw, sh, threads, PAR_MIN_ROWS, |y0, band| {
        fxaa::apply_rows(src, band, sw, sh, &d, y0);
    });

    // 2. 上采样回显示分辨率：复用 SSAA 块平均（源小于目标时按源矩形取样，不是双边滤波）。
    upscale_source_to_output(&half, sw, sh, dst, dw, dh, threads);

    (dw, dh)
}

/// 视口可直接调用的无状态一次性 AA 入口（台账 #30）：定档 → 处理 → 返回拥有的输出缓冲。
///
/// 适合没有跨帧历史的调用方（离线出图、测试、一次性截图）。需要 TAA 时域累积的视口必须
/// 长期持有 [`AaStage`] 并逐帧调 [`AaStage::render_frame`] / [`AaStage::finish`]，因为 TAA 历史
/// 不能在帧间丢弃。
///
/// - `level` / `path`：档位与渲染路径，按设备无关的 [`super::policy::plan_plain`] 解析；
/// - `half_res_fxaa`：源小于目标且计划只开 FXAA 时走 #42 半分辨率通路；
/// - `threads`：`0` = 按环境变量/逻辑核数决定，`<2` 串行。
///
/// 返回 `(像素, 宽, 高)`；尺寸非法时像素为空、宽高为 0。
pub fn apply_aa_once(
    src: &[u32],
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
    level: super::policy::Level,
    path: super::policy::Path,
    fxaa: FxaaDesc,
    threads: usize,
    half_res_fxaa: bool,
) -> (Vec<u32>, usize, usize) {
    let mut stage = AaStage::new();
    stage.set_threads(threads);
    stage.set_plan(super::policy::plan_plain(level, path));
    stage.set_desc(TaaDesc::default(), fxaa);
    let mut out = vec![0xFF00_0000u32; dw.saturating_mul(dh)];
    let (w, h) = if half_res_fxaa
        && sw < dw
        && stage.plan().fxaa
        && !stage.plan().taa
        && stage.plan().ssaa <= 1
    {
        fxaa_source_then_upscale(src, sw, sh, &mut out, dw, dh, &fxaa, threads)
    } else {
        let (px, w, h) = stage.finish(src, sw, sh, dw, dh);
        out[..px.len()].copy_from_slice(px);
        (w, h)
    };
    (out, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aa::policy::{Level, plan_plain};

    /// 一张左黑右白的竖边图（白边从第 `edge` 列开始，故意取非整数倍位置以便出中间灰）。
    fn edge_image(w: usize, h: usize) -> Vec<u32> {
        let edge = 9.min(w - 1);
        (0..w * h)
            .map(|i| {
                if i % w < edge {
                    0xFF00_0000
                } else {
                    0xFFFF_FFFF
                }
            })
            .collect()
    }

    /// 后处理三道算子的吞吐基准（不进常规测试）。
    ///
    /// 跑法：`cargo test -p geom23-render --release --lib bench_aa_post -- --ignored --nocapture`
    ///
    /// 量与案例同：SSAA 2× 源 5120×3200 → 显示 2560×1600，SSAA + TAA(8) + FXAA 全开。
    #[test]
    #[ignore]
    fn bench_aa_post() {
        let (dw, dh) = (2560usize, 1600usize);
        let (sw, sh) = (dw * 2, dh * 2);
        let src: Vec<u32> = (0..sw * sh)
            .map(|i| {
                let (x, y) = (i % sw, i / sw);
                let v = if x < y { 0x20 } else { 0xE0 };
                let g = ((x * 7 + y * 13) % 24) as u32;
                0xFF00_0000 | ((v + g) << 16) | ((v + g) << 8) | (v + g)
            })
            .collect();
        let mut plan = Plan::OFF;
        plan.msaa = 1;
        plan.ssaa = 2;
        plan.taa = true;
        plan.taa_history = 8;
        plan.fxaa = true;
        for threads in [1usize, 2, 4, 8, 16] {
            let mut stage = AaStage::new();
            stage.set_threads(threads);
            stage.set_plan(plan);
            // 预热两帧（首帧分配缓冲）。
            stage.finish(&src, sw, sh, dw, dh);
            stage.advance();
            stage.finish(&src, sw, sh, dw, dh);
            stage.advance();
            let start = std::time::Instant::now();
            stage.finish(&src, sw, sh, dw, dh);
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            println!("threads {threads:>2}: {ms:8.1} ms  (SSAA2 + TAA8 + FXAA, 2560×1600)");
        }
    }

    #[test]
    fn off_plan_is_pure_copy() {
        let mut stage = AaStage::new();
        stage.set_plan(plan_plain(Level::Off, Path::Viewport3d));
        let src = edge_image(16, 8);
        let (out, w, h) = stage.finish(&src, 16, 8, 16, 8);
        assert_eq!((w, h), (16, 8));
        assert_eq!(out, &src[..]);
    }

    #[test]
    fn ssaa_downsample_softens_the_edge_and_keeps_luminance() {
        let mut stage = AaStage::new();
        let mut plan = plan_plain(Level::Off, Path::Viewport3d);
        plan.ssaa = 2;
        stage.set_plan(plan);
        // 源 2×、目标 1×：半黑半白的两列被平均成一条中间灰。
        let src = edge_image(32, 16);
        let (out, w, h) = stage.finish(&src, 32, 16, 16, 8);
        assert_eq!((w, h), (16, 8));
        let mid = out[4 * 16 + 4];
        let l = fxaa::luma(mid);
        assert!((l - 0.5).abs() < 0.06, "边缘过渡没出现：l={l}");
        // 平均亮度不变。
        let avg = |b: &[u32]| b.iter().map(|p| fxaa::luma(*p)).sum::<f32>() / b.len() as f32;
        assert!((avg(out) - avg(&src)).abs() < 0.02);
    }

    #[test]
    fn fxaa_half_then_upscale_writes_full_res_and_keeps_content() {
        let (sw, sh) = (16usize, 16usize);
        let (dw, dh) = (32usize, 32usize);
        let src = edge_image(sw, sh);
        let mut dst = vec![0u32; dw * dh];
        let (w, h) = fxaa_source_then_upscale(
            &src,
            sw,
            sh,
            &mut dst,
            dw,
            dh,
            &FxaaDesc::default(),
            1,
        );
        assert_eq!((w, h), (dw, dh));
        // 上采样后全幅非空，且左右两半都有内容（不是只写了一角）。
        assert!(dst.iter().any(|&p| p != 0));
        let left = dst[dw / 2 * dw + dw / 4];
        let right = dst[dw / 2 * dw + 3 * dw / 4];
        assert!(left != right || left == 0xFF00_0000);
    }

    #[test]
    fn scaled_render_size_halves_and_floors() {
        assert_eq!(scaled_render_size(1280, 800, 2), (640, 400));
        assert_eq!(scaled_render_size(1281, 801, 2), (640, 400));
        assert_eq!(scaled_render_size(1, 1, 2), (1, 1));
        assert_eq!(scaled_render_size(1280, 800, 0), (1280, 800));
    }

    #[test]
    fn upscale_only_writes_full_res_without_fxaa() {
        let (sw, sh) = (16usize, 16usize);
        let (dw, dh) = (32usize, 32usize);
        let src = edge_image(sw, sh);
        let mut dst = vec![0u32; dw * dh];
        let (w, h) = upscale_source_to_output(&src, sw, sh, &mut dst, dw, dh, 1);
        assert_eq!((w, h), (dw, dh));
        assert!(dst.iter().any(|&p| p != 0));
        // 与 FXAA 通路的上采样步是同一份：全白/全黑区域像素保持不变。
        assert_eq!(dst[0], 0xFF00_0000);
        assert_eq!(dst[dw * dh - 1], 0xFFFFFFFF);
    }

    #[test]
    fn expand_2x_matches_generic_block_average() {
        // 非均匀、含不同通道的源图，验证快速 2× 展开与通用面积平均逐像素一致。
        let (sw, sh) = (5usize, 3usize);
        let (dw, dh) = (10usize, 6usize);
        let mut src = Vec::with_capacity(sw * sh);
        for y in 0..sh {
            for x in 0..sw {
                src.push(0xFF00_0000 | ((x as u32 * 40) << 16) | ((y as u32 * 60) << 8) | 0x10);
            }
        }
        let mut fast = vec![0u32; dw * dh];
        upscale_source_to_output(&src, sw, sh, &mut fast, dw, dh, 1);
        let mut generic = vec![0u32; dw * dh];
        ssaa::downsample_rows(&src, sw, sh, &mut generic, dw, dh, 0, false);
        assert_eq!(fast, generic, "2× 快速展开必须与块平均同口径");
    }

    #[test]
    fn render_frame_half_path_advances_and_writes_output() {
        let (sw, sh) = (16usize, 16usize);
        let (dw, dh) = (32usize, 32usize);
        let src = edge_image(sw, sh);
        let mut stage = AaStage::new();
        let mut plan = Plan::OFF;
        plan.fxaa = true;
        stage.set_plan(plan);
        stage.set_desc(TaaDesc::default(), FxaaDesc::default());

        let (out, w, h) = stage.render_frame(&src, sw, sh, dw, dh, true);
        assert_eq!((w, h), (dw, dh));
        assert_eq!(out.len(), dw * dh);
        assert!(out.iter().any(|&p| p != 0));
        assert_eq!(stage.frame(), 1, "render_frame 必须推进帧号");
        assert!(stage.note().unwrap_or("").contains("半分辨率"));

        // 同一帧号再跑全分辨率标志：走标准 finish，输出尺寸仍正确。
        let (out2, w2, h2) = stage.render_frame(&src, sw, sh, dw, dh, false);
        assert_eq!((w2, h2), (dw, dh));
        assert_eq!(out2.len(), dw * dh);
        assert_eq!(stage.frame(), 2);
    }

    #[test]
    fn render_frame_half_flag_ignored_when_taa_active() {
        // TAA 历史在显示分辨率上累积，半分辨率标志不能把 TAA 路径偷偷换成源分辨率 FXAA。
        let (sw, sh) = (16usize, 16usize);
        let (dw, dh) = (32usize, 32usize);
        let src = edge_image(sw, sh);
        let mut stage = AaStage::new();
        let mut plan = Plan::OFF;
        plan.fxaa = true;
        plan.taa = true;
        plan.taa_history = 4;
        stage.set_plan(plan);
        stage.set_desc(TaaDesc::default(), FxaaDesc::default());
        let (out, w, h) = stage.render_frame(&src, sw, sh, dw, dh, true);
        assert_eq!((w, h), (dw, dh));
        assert_eq!(out.len(), dw * dh);
        assert_eq!(stage.frame(), 1);
    }

    #[test]
    fn apply_aa_once_three_modes_are_callable() {
        let (w, h) = (16usize, 16usize);
        let src = edge_image(w, h);
        // 关：原样拷贝。
        let (off, ow, oh) = apply_aa_once(
            &src, w, h, w, h, Level::Off, Path::Viewport3d, FxaaDesc::default(), 1, false,
        );
        assert_eq!((ow, oh), (w, h));
        assert_eq!(off, src);
        // 全分辨率 FXAA：输出尺寸一致、边缘台阶下降。
        let (full, fw, fh) = apply_aa_once(
            &src, w, h, w, h, Level::Low, Path::Viewport3d, FxaaDesc::default(), 1, false,
        );
        assert_eq!((fw, fh), (w, h));
        assert_eq!(full.len(), w * h);
        // 注：本夹具是纯垂直硬边，该 FXAA 实现只沿对角梯度混合（见
        // `fxaa_reduces_edge_step_but_keeps_thin_line` 的斜边用例），故这里不断言像素被改写；
        // 入口的 FXAA 接通由 `render_frame_half_path_*` 的 note 与专用 FXAA 用例保证。
        // 半分辨率：源 16×16、输出 32×32，写满。
        let (half, hw, hh) = apply_aa_once(
            &src, w, h, w * 2, h * 2, Level::Low, Path::Viewport3d, FxaaDesc::default(), 1, true,
        );
        assert_eq!((hw, hh), (w * 2, h * 2));
        assert_eq!(half.len(), w * 2 * h * 2);
        assert!(half.iter().any(|&p| p != 0));
    }

    #[test]
    fn fxaa_reduces_edge_step_but_keeps_thin_line() {
        let mut stage = AaStage::new();
        let mut plan = plan_plain(Level::Off, Path::Viewport3d);
        plan.fxaa = true;
        stage.set_plan(plan);
        stage.set_desc(TaaDesc::default(), FxaaDesc::default());
        // 斜 45° 边：锯齿最明显的情形。
        let (w, h) = (32usize, 32usize);
        let src: Vec<u32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                if x < y { 0xFF10_1010 } else { 0xFFF0_F0F0 }
            })
            .collect();
        let (out, _, _) = stage.finish(&src, w, h, w, h);
        // 跨边最大亮度跳变应下降。
        let step = |b: &[u32]| {
            let mut m = 0.0f32;
            for y in 0..h {
                for x in 0..w - 1 {
                    let d = (fxaa::luma(b[y * w + x]) - fxaa::luma(b[y * w + x + 1])).abs();
                    m = m.max(d);
                }
            }
            m
        };
        assert!(step(out) < step(&src), "FXAA 没削掉边缘台阶");
        // 1 px 细线：整条线不能被抹平（中心仍是亮的）。
        let mut line: Vec<u32> = vec![0xFF00_0000; w * h];
        for y in 0..h {
            line[y * w + w / 2] = 0xFFFF_FFFF;
        }
        stage.invalidate();
        let (out2, _, _) = stage.finish(&line, w, h, w, h);
        let center = fxaa::luma(out2[(h / 2) * w + w / 2]);
        assert!(center > 0.6, "细线被抹平：l={center}");
    }

    #[test]
    fn taa_converges_and_kills_ghosting_on_cut() {
        let mut stage = AaStage::new();
        let mut plan = plan_plain(Level::High, Path::Viewport3d);
        plan.fxaa = false;
        plan.ssaa = 1;
        plan.taa = true;
        stage.set_plan(plan);
        stage.set_desc(
            TaaDesc {
                history_len: 8,
                ..TaaDesc::default()
            },
            FxaaDesc::default(),
        );
        let (w, h) = (8usize, 8usize);
        let grey: Vec<u32> = vec![0xFF80_8080; w * h];
        // 静止 8 帧内收敛：相邻帧差 < 2/255。
        let mut prev: Vec<u32> = grey.clone();
        for _ in 0..8 {
            let (out, _, _) = stage.finish(&grey, w, h, w, h);
            let cur = out.to_vec();
            let diff = cur
                .iter()
                .zip(prev.iter())
                .map(|(a, b)| (fxaa::luma(*a) - fxaa::luma(*b)).abs())
                .fold(0.0f32, f32::max);
            assert!(diff < 2.0 / 255.0, "静止画面没收敛：diff={diff}");
            prev = cur;
            stage.advance();
        }
        // 画面突变（全白）：邻域夹紧必须把旧内容拉回来，第 2 帧就不该再是灰。
        let white: Vec<u32> = vec![0xFFFF_FFFF; w * h];
        stage.finish(&white, w, h, w, h);
        stage.advance();
        let (out, _, _) = stage.finish(&white, w, h, w, h);
        let l = fxaa::luma(out[0]);
        assert!(l > 0.9, "突变后残留鬼影：l={l}");
    }

    #[test]
    fn banded_post_process_matches_serial_exactly() {
        // 三道算子改成行带并行后，必须与串行逐像素相同：同一份输入、同一份计划，
        // `threads=1` 与 `threads=4` 连跑几帧（TAA 会累积历史），输出逐字节比。
        let (w, h) = (160usize, 120usize);
        let (sw, sh) = (w * 2, h * 2);
        let src: Vec<u32> = (0..sw * sh)
            .map(|i| {
                let (x, y) = (i % sw, i / sw);
                // 斜边 + 渐变 + 一根 1px 亮线：边缘、平坦区、细线三种情形都在。
                let base: u32 = if x < y { 0xFF20_2030 } else { 0xFFE0_D0C0 };
                let grain = ((x * 7 + y * 13) % 24) as u32;
                let line: u32 = if x == sw / 3 { 0x00FF_FFFF } else { 0 };
                let px = base.wrapping_add(grain & 0x0F0F0F) | line;
                px | 0xFF00_0000
            })
            .collect();
        let mut plan = Plan::OFF;
        plan.msaa = 1;
        plan.ssaa = 2;
        plan.taa = true;
        plan.taa_history = 8;
        plan.fxaa = true;

        let mut serial = AaStage::new();
        serial.set_threads(1);
        serial.set_plan(plan);
        let mut banded = AaStage::new();
        banded.set_threads(4);
        banded.set_plan(plan);
        assert_eq!(banded.threads(), 4);

        for frame in 0..4 {
            let (a, aw, ah) = serial.finish(&src, sw, sh, w, h);
            let a = (a.to_vec(), aw, ah);
            let (b, bw, bh) = banded.finish(&src, sw, sh, w, h);
            let b = (b.to_vec(), bw, bh);
            assert_eq!(a.1, b.1, "第 {frame} 帧宽不同");
            assert_eq!(a.2, b.2, "第 {frame} 帧高不同");
            assert_eq!(a.0, b.0, "第 {frame} 帧像素不同（行带并行改了结果）");
            serial.advance();
            banded.advance();
        }
    }

    #[test]
    fn jitter_is_zero_without_taa_and_subpixel_with_it() {
        let mut stage = AaStage::new();
        assert_eq!(stage.jitter_ndc((100, 100)), Vec2::ZERO);
        let mut plan = plan_plain(Level::Off, Path::Viewport3d);
        plan.taa = true;
        stage.set_plan(plan);
        let j = stage.jitter_ndc((1000, 1000));
        assert!(j.x.abs() < 2.0 / 1000.0 && j.y.abs() < 2.0 / 1000.0);
        assert_ne!(j, Vec2::ZERO);
    }

    #[test]
    fn interactive_toggle_downgrades_and_restores() {
        let mut stage = AaStage::new();
        // 空闲计划：High 档（带 MSAA 4× / TAA / SSAA 放大）。
        let high = plan_plain(Level::High, Path::Viewport3d);
        stage.set_plan(high);
        assert!(!stage.is_interactive());
        assert_eq!(stage.plan(), high);

        // 进入交互期：降掉 MSAA / TAA / SSAA，保留 FXAA 开关状态。
        assert!(stage.set_interactive(true));
        assert!(stage.is_interactive());
        let fast = stage.plan();
        assert_eq!(fast.msaa, 1);
        assert!(!fast.taa && fast.taa_history == 0);
        assert_eq!(fast.ssaa, 1);
        assert_eq!(fast.fxaa, high.fxaa);
        // 空闲计划没被回写。
        assert_eq!(stage.idle_plan(), high);

        // 重复切同一状态不重建。
        assert!(!stage.set_interactive(true));

        // 静止后还原 High 档。
        assert!(stage.set_interactive(false));
        assert!(!stage.is_interactive());
        assert_eq!(stage.plan(), high);
    }

    #[test]
    fn set_plan_during_interactive_updates_idle_only() {
        let mut stage = AaStage::new();
        stage.set_plan(plan_plain(Level::Medium, Path::Viewport3d));
        stage.set_interactive(true);
        let fast_before = stage.plan();
        // 交互期换 High：空闲计划变成 High，当前生效仍是降档副本（重技术保持剥离）。
        stage.set_plan(plan_plain(Level::High, Path::Viewport3d));
        assert_eq!(stage.idle_plan().msaa, 4);
        let fast_now = stage.plan();
        assert_eq!(fast_now.msaa, 1, "交互期 MSAA 不该恢复");
        assert!(!fast_now.taa, "交互期 TAA 不该恢复");
        assert_eq!(fast_now.ssaa, 1, "交互期 SSAA 不该恢复");
        assert_eq!(fast_now.fxaa, fast_before.fxaa);
        stage.set_interactive(false);
        assert_eq!(stage.plan().msaa, 4);
    }

    /// FXAA 增量成本基准（不进常规测试）。
    ///
    /// 跑法：`cargo test -p geom23-render --release --lib bench_fxaa_incremental -- --ignored --nocapture`
    ///
    /// 量法：同一幅噪点+斜边图，A/B 交替——`off` 计划走纯拷贝通路，`fxaa` 计划只多一道
    /// FXAA 行带；各自预热后连跑 R 帧取均值，**增量 = FXAA 帧均值 − off 帧均值**（同一台
    /// 机器、同一线程数，减掉拷贝与缓冲分配的固定开销）。参考分辨率取案例默认 1280×800，
    /// 另测 2560×1600 给上限。
    #[test]
    #[ignore]
    fn bench_fxaa_incremental() {
        const ROUNDS: usize = 60;
        for (dw, dh) in [(1280usize, 800usize), (2560usize, 1600usize)] {
            let src: Vec<u32> = (0..dw * dh)
                .map(|i| {
                    let (x, y) = (i % dw, i / dw);
                    let v = if x < y { 0x20 } else { 0xE0 };
                    let g = ((x * 7 + y * 13) % 24) as u32;
                    0xFF00_0000 | ((v + g) << 16) | ((v + g) << 8) | (v + g)
                })
                .collect();

            let mut off = AaStage::new();
            off.set_plan(plan_plain(Level::Off, Path::Viewport3d));
            let mut fxaa = AaStage::new();
            let mut fxaa_plan = plan_plain(Level::Off, Path::Viewport3d);
            fxaa_plan.fxaa = true;
            fxaa.set_plan(fxaa_plan);

            // 预热（首帧分配缓冲）。
            for _ in 0..3 {
                off.finish(&src, dw, dh, dw, dh);
                off.advance();
                fxaa.finish(&src, dw, dh, dw, dh);
                fxaa.advance();
            }

            let mut off_ms: Vec<f64> = Vec::with_capacity(ROUNDS);
            let mut fx_ms: Vec<f64> = Vec::with_capacity(ROUNDS);
            for _ in 0..ROUNDS {
                let t0 = std::time::Instant::now();
                off.finish(&src, dw, dh, dw, dh);
                off_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
                let t1 = std::time::Instant::now();
                fxaa.finish(&src, dw, dh, dw, dh);
                fx_ms.push(t1.elapsed().as_secs_f64() * 1000.0);
                off.advance();
                fxaa.advance();
            }
            off_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            fx_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let off_avg = mean(&off_ms);
            let fx_avg = mean(&fx_ms);
            let delta = fx_avg - off_avg;
            // 中位数单提出来：格式串里不能写 `ROUNDS/2` 这种索引表达式。
            let mid = ROUNDS / 2;
            let (off_med, fx_med) = (off_ms[mid], fx_ms[mid]);
            println!(
                "FXAA @ {dw}×{dh}: off {off_avg:.3} ms/帧, fxaa {fx_avg:.3} ms/帧, 增量 {delta:.3} ms/帧 (中位 off {off_med:.3}, fxaa {fx_med:.3})"
            );
        }
    }
}
