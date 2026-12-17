// USD 符合性待核：未过契约 §21 三闸
//! 是什么：每帧渲染统计：绘制次数、批次、上传字节。
//! 参数和返回：RenderStats 的累加与读取。
//! 一般用法：与帧耗时统计分开，这里只记「这一帧做了什么」。
//! 用在案例：3D 案例 性能面板的绘制计数

use geom23_core::time::StutterSnapshot;

/// GPU 时间回读的延迟帧数：时间戳查询要等 fence，最多滞后两帧。
const GPU_TIME_DELAY_FRAMES: usize = 2;

/// GPU 时间读数的显式状态（#3 / #36 / #43）。
///
/// 不能只靠 `gpu_frame_ms == 0.0` 判断「没读到」：真实的 0 ms 与「查询没接 / 走 CPU 软渲染」
/// 在打印层长得一模一样。采集侧必须显式填状态，面板据此区分「未填数」与「无 GPU 侧读数」，
/// 绝不把缺失读数退化成 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuReadout {
    /// 本帧没有 GPU 时间来源。`reason` 是固定的降级说明（CPU 软渲染 / GLES 未开 timestamp /
    /// 查询池未接 / 运行时缺失），面板与案例原样展示，不允许动态分配字符串。
    Unavailable(&'static str),
    /// 时间戳已写入查询池、结果尚未回读（滞后 1～2 帧）。
    Pending,
    /// 已回读到真实纳秒，`gpu_frame_ms` 为换算值。
    Ready,
}

impl Default for GpuReadout {
    /// 默认「未采集」：在采集点接上之前，面板印未填数，而不是 0.0 ms。
    fn default() -> Self {
        Self::Unavailable("未采集")
    }
}

/// 每帧渲染统计。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RenderStats {
    /// 帧号（调用方给，通常来自 `core::time` 的帧计数）。
    pub frame_index: u64,

    // ---- 本帧渲染量 ----
    /// 本帧 draw call 次数。
    pub draw_calls: u32,
    /// 本帧批次数（管线 / 纹理切换次数 + 1）。
    pub batches: u32,
    /// 本帧三角形数（多 pass 累加）。
    pub triangles: u64,
    /// 本帧顶点数（多 pass 累加）。
    pub vertices: u64,

    // ---- 本帧资源活动 ----
    /// 本帧上传字节数。
    pub uploaded_bytes: u64,
    /// 本帧上传次数。**次数超了是设计问题（没合并 staging），字节超了才是数据量问题。**
    pub upload_count: u32,
    /// 本帧新建管线数。首帧之后这个数应为 0。
    pub pipeline_creations: u32,
    /// 本帧描述符集更新次数。
    pub descriptor_updates: u32,

    // ---- 本帧时间（毫秒，展示用；内部按纳秒累加）----
    /// 主线程 CPU 每帧耗时（进 `Frame` → 提交完命令缓冲），不含 `present_wait_ms`。
    pub cpu_frame_ms: f32,
    /// GPU 时间，滞后 1～2 帧。仅在 [`GpuReadout::Ready`] 时是已回读的真实值；
    /// 其余状态下为 0，不能当成「GPU 耗时为 0」（#36/#43）。
    pub gpu_frame_ms: f32,
    /// 等垂直同步的耗时，单列。
    pub present_wait_ms: f32,

    // ---- 累计值（不清零）----
    /// 累计 draw call。
    pub draw_calls_total: u64,
    /// 累计三角形。
    pub triangles_total: u64,
    /// 累计上传字节。
    pub uploaded_bytes_total: u64,

    // ---- 内部状态 ----
    cpu_frame_ns: u64,
    present_wait_ns: u64,
    gpu_pending: [u64; GPU_TIME_DELAY_FRAMES],
    gpu_pending_len: usize,
    /// GPU 时间读数状态；默认 `Unavailable("未采集")`，由回读 / 降级路径显式改写。
    gpu_state: GpuReadout,
    in_frame: bool,
}

impl RenderStats {
    /// 全零开始。
    pub fn new() -> Self {
        Self::default()
    }

    /// 开始一帧：清本帧计数，保留累计值。
    ///
    /// 重复调用（上一帧忘了 `end_frame`）只在 debug 下断言，release 下照常重置——
    /// 统计出错不该让渲染停摆。
    pub fn begin_frame(&mut self, tick: u64) {
        debug_assert!(!self.in_frame, "上一帧没有 end_frame 就被重置了");
        self.frame_index = tick;
        self.draw_calls = 0;
        self.batches = 0;
        self.triangles = 0;
        self.vertices = 0;
        self.uploaded_bytes = 0;
        self.upload_count = 0;
        self.pipeline_creations = 0;
        self.descriptor_updates = 0;
        self.cpu_frame_ms = 0.0;
        self.present_wait_ms = 0.0;
        self.cpu_frame_ns = 0;
        self.present_wait_ns = 0;
        self.in_frame = true;
    }

    /// 结束一帧：把纳秒换算成展示用毫秒。
    pub fn end_frame(&mut self) {
        self.cpu_frame_ms = ns_to_ms(self.cpu_frame_ns);
        self.present_wait_ms = ns_to_ms(self.present_wait_ns);
        self.in_frame = false;
    }

    /// 记一次 draw。
    pub fn record_draw(&mut self, vertices: u64, triangles: u64) {
        self.draw_calls = self.draw_calls.saturating_add(1);
        self.vertices = self.vertices.saturating_add(vertices);
        self.triangles = self.triangles.saturating_add(triangles);
        self.draw_calls_total = self.draw_calls_total.saturating_add(1);
        self.triangles_total = self.triangles_total.saturating_add(triangles);
    }

    /// 记一次批次切换（管线或纹理变了，必须重新绑定）。
    pub fn record_batch(&mut self) {
        self.batches = self.batches.saturating_add(1);
    }

    /// 记一次上传。`bytes` 是本批实际上传的字节数。
    pub fn record_upload(&mut self, bytes: u64) {
        self.upload_count = self.upload_count.saturating_add(1);
        self.uploaded_bytes = self.uploaded_bytes.saturating_add(bytes);
        self.uploaded_bytes_total = self.uploaded_bytes_total.saturating_add(bytes);
    }

    /// 记一次管线创建。首帧之后就应该是 0，不是 0 说明有东西在每帧重建管线。
    pub fn record_pipeline_creation(&mut self) {
        self.pipeline_creations = self.pipeline_creations.saturating_add(1);
    }

    /// 记一次描述符集更新。
    pub fn record_descriptor_update(&mut self) {
        self.descriptor_updates = self.descriptor_updates.saturating_add(1);
    }

    /// 记主线程 CPU 每帧耗时（纳秒）。**不含** `present_wait`。
    pub fn record_cpu_frame(&mut self, ns: u64) {
        self.cpu_frame_ns = ns;
    }

    /// 记等垂直同步的耗时（纳秒）。
    pub fn record_present_wait(&mut self, ns: u64) {
        self.present_wait_ns = ns;
    }

    /// 时间戳查询回读后调用。
    ///
    /// 先入队，队满则把最早的一格吐给 `gpu_frame_ms` —— 这就是那 1～2 帧延迟的来源。
    /// 首次真正吐出数值时状态置为 [`GpuReadout::Ready`]；队未满时是 [`GpuReadout::Pending`]。
    pub fn resolve_gpu_time(&mut self, ns: u64) {
        if self.gpu_pending_len < GPU_TIME_DELAY_FRAMES {
            self.gpu_pending[self.gpu_pending_len] = ns;
            self.gpu_pending_len += 1;
            self.gpu_state = GpuReadout::Pending;
            return;
        }
        // 队满：最早的一格出队成为本帧可见值，其余左移，最新值落到末尾。
        let oldest = self.gpu_pending[0];
        self.gpu_pending.copy_within(1.., 0);
        self.gpu_pending[GPU_TIME_DELAY_FRAMES - 1] = ns;
        self.gpu_frame_ms = ns_to_ms(oldest);
        self.gpu_state = GpuReadout::Ready;
    }

    /// 本帧没有 GPU 侧读数时显式标记（#3）。
    ///
    /// 适用：CPU 软渲染路径、GLES 未开 timestamp 查询、Vulkan 运行时 / 查询池缺失。
    /// 会清掉尚未吐出的延迟队列与 `gpu_frame_ms`，避免把上一后端的旧值显示成当前帧。
    /// `reason` 是固定降级说明，面板与案例原样展示，不许用 0 冒充实测。
    pub fn mark_gpu_unavailable(&mut self, reason: &'static str) {
        self.gpu_pending_len = 0;
        self.gpu_pending = [0; GPU_TIME_DELAY_FRAMES];
        self.gpu_frame_ms = 0.0;
        self.gpu_state = GpuReadout::Unavailable(reason);
    }

    /// 当前 GPU 时间读数状态（面板据此区分「未填数 / 无 GPU 侧读数 / 等待回读 / 已回读」）。
    pub fn gpu_readout(&self) -> GpuReadout {
        self.gpu_state
    }

    /// 还没回读到 GPU 时间的帧数（0 表示 `gpu_frame_ms` 已经是本帧的）。
    pub fn gpu_pending(&self) -> usize {
        self.gpu_pending_len
    }

    /// 把本帧渲染量与外部计数分配器的 alloc 增量合成卡顿归因快照（#35）。
    ///
    /// 调用时机：帧末 `end_frame()` 之后、`FrameStats::push_with_snapshot` 之前。
    /// `allocations` 由计数分配器（`tools/steady_alloc`）给每帧增量；
    /// CPU 软渲染路径没有 GPU 上传，`uploaded_bytes` 为 0 是「该路径无上传」而非漏记。
    pub fn stutter_snapshot(&self, allocations: u64) -> StutterSnapshot {
        StutterSnapshot {
            draw_calls: self.draw_calls,
            uploaded_bytes: self.uploaded_bytes,
            allocations,
        }
    }

    /// `cpu_frame_ms + present_wait_ms`。**只用于展示「这一帧实际占用了多久」**，
    /// 不要拿它跟 `00_doc/00_必读/03_geom23 USD 规范.md` §7 的预算比——预算用的是 `cpu_frame_ms`。
    pub fn wall_frame_ms(&self) -> f32 {
        self.cpu_frame_ms + self.present_wait_ms
    }

    /// 清累计值（切换场景 / 重开性能面板时用）。
    pub fn reset_totals(&mut self) {
        self.draw_calls_total = 0;
        self.triangles_total = 0;
        self.uploaded_bytes_total = 0;
    }
}

fn ns_to_ms(ns: u64) -> f32 {
    ns as f32 / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_counters_reset_but_totals_accumulate() {
        let mut st = RenderStats::new();
        st.begin_frame(1);
        st.record_draw(3, 1);
        st.record_draw(3, 1);
        st.record_batch();
        st.end_frame();
        assert_eq!(st.draw_calls, 2);
        assert_eq!(st.triangles, 2);
        assert_eq!(st.batches, 1);

        st.begin_frame(2);
        assert_eq!(st.draw_calls, 0);
        assert_eq!(st.triangles, 0);
        st.record_draw(6, 4);
        st.end_frame();
        assert_eq!(st.draw_calls_total, 3);
        assert_eq!(st.triangles_total, 6);
    }

    #[test]
    fn uploads_count_calls_and_bytes_separately() {
        let mut st = RenderStats::new();
        st.begin_frame(0);
        st.record_upload(1024);
        st.record_upload(2048);
        st.end_frame();
        assert_eq!(st.upload_count, 2);
        assert_eq!(st.uploaded_bytes, 3072);
        assert_eq!(st.uploaded_bytes_total, 3072);
    }

    #[test]
    fn cpu_time_excludes_present_wait() {
        let mut st = RenderStats::new();
        st.begin_frame(0);
        st.record_cpu_frame(1_500_000); // 1.5 ms
        st.record_present_wait(8_000_000); // 8 ms
        st.end_frame();
        assert!((st.cpu_frame_ms - 1.5).abs() < 1e-6);
        assert!((st.present_wait_ms - 8.0).abs() < 1e-6);
        assert!((st.wall_frame_ms() - 9.5).abs() < 1e-6);
    }

    #[test]
    fn gpu_time_is_delayed_by_the_ring() {
        let mut st = RenderStats::new();
        st.begin_frame(0);
        st.resolve_gpu_time(1_000_000);
        assert_eq!(st.gpu_pending(), 1);
        assert_eq!(st.gpu_frame_ms, 0.0);

        st.resolve_gpu_time(2_000_000);
        assert_eq!(st.gpu_pending(), 2);
        assert_eq!(st.gpu_frame_ms, 0.0);

        st.resolve_gpu_time(3_000_000);
        // 队满后吐出最早的一格（1 ms）。
        assert!((st.gpu_frame_ms - 1.0).abs() < 1e-6);

        st.resolve_gpu_time(4_000_000);
        assert!((st.gpu_frame_ms - 2.0).abs() < 1e-6);
    }

    #[test]
    fn begin_frame_keeps_gpu_delay_state() {
        let mut st = RenderStats::new();
        st.begin_frame(0);
        st.resolve_gpu_time(1_000_000);
        st.resolve_gpu_time(2_000_000);
        st.resolve_gpu_time(3_000_000);
        st.end_frame();

        // GPU 延迟状态跨帧保留：下一帧不该从头再攒两格。
        st.begin_frame(1);
        assert_eq!(st.gpu_pending(), 2);
        st.resolve_gpu_time(9_000_000);
        assert!((st.gpu_frame_ms - 2.0).abs() < 1e-6);
    }

    #[test]
    fn pipeline_creations_visible_per_frame() {
        let mut st = RenderStats::new();
        st.begin_frame(0);
        st.record_pipeline_creation();
        st.record_pipeline_creation();
        st.end_frame();
        assert_eq!(st.pipeline_creations, 2);

        st.begin_frame(1);
        assert_eq!(
            st.pipeline_creations, 0,
            "首帧之后管线数没归零，说明在每帧重建管线"
        );
    }

    #[test]
    fn gpu_state_moves_pending_ready_and_unavailable() {
        let mut st = RenderStats::new();
        assert_eq!(
            st.gpu_readout(),
            GpuReadout::Unavailable("未采集"),
            "默认必须是显式未采集，而不是 Ready 的 0"
        );

        st.resolve_gpu_time(1_000_000);
        assert_eq!(st.gpu_readout(), GpuReadout::Pending);
        st.resolve_gpu_time(2_000_000);
        assert_eq!(st.gpu_readout(), GpuReadout::Pending);
        st.resolve_gpu_time(3_000_000);
        assert_eq!(st.gpu_readout(), GpuReadout::Ready);
        assert!((st.gpu_frame_ms - 1.0).abs() < 1e-6);

        // 切到 CPU 软渲染 / 无查询路径：清队列、清值、带固定原因。
        st.mark_gpu_unavailable("CPU 软渲染路径无 GPU 时间戳");
        assert_eq!(
            st.gpu_readout(),
            GpuReadout::Unavailable("CPU 软渲染路径无 GPU 时间戳")
        );
        assert_eq!(st.gpu_pending(), 0);
        assert_eq!(st.gpu_frame_ms, 0.0);
    }

    #[test]
    fn stutter_snapshot_takes_draw_upload_and_external_alloc() {
        let mut st = RenderStats::new();
        st.begin_frame(0);
        st.record_draw(100, 1000);
        st.record_draw(100, 1000);
        st.record_upload(4096);
        st.end_frame();

        let snap = st.stutter_snapshot(33);
        assert_eq!(snap.draw_calls, 2);
        assert_eq!(snap.uploaded_bytes, 4096);
        assert_eq!(snap.allocations, 33);
    }
}
