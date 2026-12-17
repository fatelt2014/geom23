# steady_alloc 稳态零分配门禁（89 §10 第 1 条）

计数用的 `#[global_allocator]` 包装：内部转发 `System`，统计 `alloc` / `dealloc` / `realloc` 的次数与字节数；第 100 帧 `begin_steady` 做基线，之后分配增量必须为 0。

## 怎么 include（案例 / crate 的 `tests/` 里用）

```rust
include!("../../../tools/steady_alloc/mod.rs");

#[test]
fn case_steady_loop_is_zero_alloc() {
    start_warmup();
    for frame in 0..100 {
        // 冷路径：允许一次性分配（惰性初始化、预分配缓冲）。
    }
    begin_steady(100);

    for frame in 100..300 {
        // 稳态帧：缓冲提前 reserve 挂字段，这里不 new / 不 format! / 不 collect。
        let report = Gate::check(frame).expect("稳态零分配");
        assert_eq!(report.alloc_delta, 0);
        assert_eq!(report.realloc_delta, 0);
    }
}
```

## 跑多少帧、失败信息怎么读

- 预热 100 帧（允许惰性初始化），稳态至少跑到 300 帧（89 §8：稳态跑 300 帧后计数不再增长）。
- 报错形如 `steady-state alloc violation: frame 143 first alloc, +7 allocs, 3.2 KB, 见 89 §10-1`：`first alloc` 是首次违规帧号，`+N allocs` 是基线后的分配增量，字节数是在持占用净增量；按 `suggestion()` 查该帧附近的 `Vec::new` / `format!` / `collect` / `Box::new`。

## 为什么不能放 core

`unsafe impl GlobalAlloc` 只能放 `tests/` 或 `tools/`；`core` 是 `#![forbid(unsafe_code)]`，放进去编译即失败。本目录**不是独立 crate**，不写进 workspace members，只被测试 `include!` 引入。

## 约束

- 工具自身在稳态路径不做堆分配：计数全是 `AtomicUsize`（`Relaxed`），失败信息只在报错路径构造（89 §4）。
- 全局分配器计数是进程级的，不能跨用例分片：一个测试二进制里只放一段稳态自检，多段场景在同一个用例里顺序执行、段间 `start_warmup` 清零，避免互相污染基线。
