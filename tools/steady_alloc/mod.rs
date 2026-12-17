// USD 符合性待核：未过契约 §21 三闸
// 稳态零分配门禁：计数用的 `#[global_allocator]` 包装。
//
// # 位置约束
//
// `unsafe impl GlobalAlloc` 只能放 `tests/` 或 `tools/`，**绝不能进 `core`**
// （`core` 是 `#![forbid(unsafe_code)]`）。本文件由案例 / crate 的测试用 `include!`
// 引入，**不是独立 crate**，也不写进 workspace members。
//
// # 工作方式
//
// 包装内部转发 [`System`]，只记录 `alloc` / `dealloc` / `realloc` 的次数与字节数：
//
// 1. `start_warmup()`：清零计数与基线（冷路径、首帧惰性初始化允许分配）。
// 2. `begin_steady(frame)`：第 100 帧做基线，此后分配增量必须为 0。
// 3. `Gate::check(frame)`：对照基线返回 [`Report`]；有增量时返回 [`Violation`]。
//
// # 自身零分配
//
// 工具在稳态路径上不做任何堆分配：统计全是 [`AtomicUsize`]（`Relaxed` 足够），
// 失败信息只在报错路径构造（`format!` 只允许冷路径 / 错误路径）。

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// 累计 alloc 次数。
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
/// 累计 dealloc 次数。
static DEALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
/// 累计 realloc 次数。
static REALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
/// 当前在持字节数（alloc 加、dealloc 减、realloc 按差额调整）。
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

/// 基线快照：稳态起点的累计值与帧号。
static BASELINE_ALLOCS: AtomicUsize = AtomicUsize::new(0);
static BASELINE_DEALLOCS: AtomicUsize = AtomicUsize::new(0);
static BASELINE_REALLOCS: AtomicUsize = AtomicUsize::new(0);
static BASELINE_BYTES: AtomicUsize = AtomicUsize::new(0);
static BASELINE_FRAME: AtomicUsize = AtomicUsize::new(0);

/// 首次违规帧号；0 表示尚未记录。存 `frame + 1`，让 0 保持「未设置」语义。
static FIRST_VIOLATION: AtomicUsize = AtomicUsize::new(0);

/// 串行化测试对门禁基线的访问。全局分配器本身不加锁，这里只包控制面。
static GATE_LOCK: Mutex<()> = Mutex::new(());

/// 计数分配器：内部转发 [`System`]，只记录次数与字节数，不替换系统分配器。
pub struct CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Relaxed);
        // SAFETY: 透传给系统分配器，layout 由调用方保证合法。
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        DEALLOC_COUNT.fetch_add(1, Relaxed);
        ALLOC_BYTES.fetch_sub(layout.size(), Relaxed);
        // SAFETY: 透传给系统分配器，ptr / layout 与申请时一致。
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOC_COUNT.fetch_add(1, Relaxed);
        if new_size >= layout.size() {
            ALLOC_BYTES.fetch_add(new_size - layout.size(), Relaxed);
        } else {
            ALLOC_BYTES.fetch_sub(layout.size() - new_size, Relaxed);
        }
        // SAFETY: 透传给系统分配器，ptr / layout / new_size 由调用方保证合法。
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// 全局分配器挂点。随本文件被 `include!` 进测试 crate。
#[global_allocator]
pub static GLOBAL: CountingAlloc = CountingAlloc;

/// 预热：清零所有计数与基线。冷路径（启动、首帧惰性初始化、一次性缓冲）允许分配。
pub fn start_warmup() {
    let _guard = GATE_LOCK.lock().unwrap();
    ALLOC_COUNT.store(0, Relaxed);
    DEALLOC_COUNT.store(0, Relaxed);
    REALLOC_COUNT.store(0, Relaxed);
    ALLOC_BYTES.store(0, Relaxed);
    BASELINE_ALLOCS.store(0, Relaxed);
    BASELINE_DEALLOCS.store(0, Relaxed);
    BASELINE_REALLOCS.store(0, Relaxed);
    BASELINE_BYTES.store(0, Relaxed);
    BASELINE_FRAME.store(0, Relaxed);
    FIRST_VIOLATION.store(0, Relaxed);
}

/// 稳态起点：快照当前累计值。第 100 帧调用（100 帧之后增量为 0）。
pub fn begin_steady(frame: usize) {
    let _guard = GATE_LOCK.lock().unwrap();
    BASELINE_ALLOCS.store(ALLOC_COUNT.load(Relaxed), Relaxed);
    BASELINE_DEALLOCS.store(DEALLOC_COUNT.load(Relaxed), Relaxed);
    BASELINE_REALLOCS.store(REALLOC_COUNT.load(Relaxed), Relaxed);
    BASELINE_BYTES.store(ALLOC_BYTES.load(Relaxed), Relaxed);
    BASELINE_FRAME.store(frame, Relaxed);
}

/// 稳态检查结果：基线之后的增量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// 本次检查所在帧号。
    pub frame: usize,
    /// 基线帧号（`begin_steady` 传入的帧）。
    pub baseline_frame: usize,
    /// 基线之后的 alloc 次数增量。
    pub alloc_delta: usize,
    /// 基线之后的 dealloc 次数增量。
    pub dealloc_delta: usize,
    /// 基线之后的 realloc 次数增量。
    pub realloc_delta: usize,
    /// 基线之后在持字节数净增量；可为负，表示占用回落。
    pub bytes_delta: isize,
}

/// 稳态违规描述。字段可直接贴进检查报告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// 本次检查所在帧号。
    pub frame: usize,
    /// 首次出现稳态分配的帧号（0 表示记录时取不到）。
    pub first_alloc_frame: usize,
    /// 基线之后的 alloc 次数增量。
    pub alloc_delta: usize,
    /// 基线之后的 realloc 次数增量。
    pub realloc_delta: usize,
    /// 基线之后在持字节数净增量。
    pub bytes_delta: isize,
}

impl Violation {
    /// 整改建议（固定文案，不分配）。
    pub fn suggestion(&self) -> &'static str {
        "稳态帧出现新的堆分配：缓冲应提前 reserve 并挂字段复用，首帧惰性初始化只许发生一次（89 §4、§8）"
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "steady-state alloc violation: frame {} first alloc, +{} allocs, {}, 见 89 §10-1",
            self.first_alloc_frame,
            self.alloc_delta + self.realloc_delta,
            format_bytes(self.bytes_delta)
        )
    }
}

/// 门禁入口。对照基线检查稳态增量。
pub struct Gate;

impl Gate {
    /// 检查稳态帧是否出现新的堆分配。alloc / realloc 增量 > 0 即判违规。
    pub fn check(frame: usize) -> Result<Report, Violation> {
        let _guard = GATE_LOCK.lock().unwrap();

        let allocs = ALLOC_COUNT.load(Relaxed);
        let deallocs = DEALLOC_COUNT.load(Relaxed);
        let reallocs = REALLOC_COUNT.load(Relaxed);
        let bytes = ALLOC_BYTES.load(Relaxed) as isize;

        let base_allocs = BASELINE_ALLOCS.load(Relaxed);
        let base_deallocs = BASELINE_DEALLOCS.load(Relaxed);
        let base_reallocs = BASELINE_REALLOCS.load(Relaxed);
        let base_bytes = BASELINE_BYTES.load(Relaxed) as isize;

        let alloc_delta = allocs.saturating_sub(base_allocs);
        let dealloc_delta = deallocs.saturating_sub(base_deallocs);
        let realloc_delta = reallocs.saturating_sub(base_reallocs);
        let bytes_delta = bytes - base_bytes;

        if alloc_delta + realloc_delta > 0 {
            let first = FIRST_VIOLATION.load(Relaxed);
            let first_alloc_frame = if first == 0 {
                FIRST_VIOLATION.store(frame + 1, Relaxed);
                frame
            } else {
                first - 1
            };
            return Err(Violation {
                frame,
                first_alloc_frame,
                alloc_delta,
                realloc_delta,
                bytes_delta,
            });
        }

        Ok(Report {
            frame,
            baseline_frame: BASELINE_FRAME.load(Relaxed),
            alloc_delta,
            dealloc_delta,
            realloc_delta,
            bytes_delta,
        })
    }
}

/// 字节数人类可读。只在违规展示（冷路径）调用，稳态路径不走这里。
///
/// 换算不在这里写：`geom23_core::mem::bytes::format_size` 是全仓唯一出口。
/// 本文件被测试 `include!` 进来、跑在 `geom23-gpu`
/// 的测试 crate 内，那个 crate 已依赖 `geom23-core`，所以推进同一个出口即可；
/// 工具仍不是 crate、不进 workspace。
fn format_bytes(bytes: isize) -> String {
    // 净释放（负数）在报告里要留符号，所以先格式化绝对值再补 `-`。
    let text = geom23_core::mem::bytes::format_size(bytes.unsigned_abs() as u64);
    if bytes < 0 {
        format!("-{text}")
    } else {
        text.to_string()
    }
}
