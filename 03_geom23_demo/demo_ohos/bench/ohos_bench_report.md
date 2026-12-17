# 同构对照：hello_window 最小开窗案例

- Windows：参考机 A（Ryzen 7 255 / Radeon 780M / 31.3 GiB / Windows 11），台架 `fps_probe`，420×240，uncapped，120 帧丢前 60
- 鸿蒙：缺鸿蒙设备与 NDK（◐），未取数
- 鸿蒙取数命令：`tools/build-ohos.ps1 -Arch aarch64 -Profile release && hdc shell <bundle> --bench <scene> --format tsv`

| 指标 | 单位 | Windows | 鸿蒙 | 备注 |
| --- | --- | --- | --- | --- |
| 单帧 CPU（逻辑+画，剔除等屏） | ms | 0.00 | ◐ | 同口径：遥测 phases.logic + phases.paint 中位 |
| 回调总耗时（数字块） | ms | 0.01 | ◐ | 同口径：overlay.run 开场收尾+光栅+贴层中位 |
| 帧间隔（墙钟） | ms | 0.10 | ◐ | uncapped 不等垂直同步；节拍非 CPU 成本 |
| 覆盖像素 | px | 100800 | ◐ | 420×240；鸿蒙侧按实际窗口回填 |

## 口径与回填说明

- 两列必须同场景、同分辨率、同样本数、同 present 模式；Windows 列来自本机探针真数，鸿蒙列在
  设备 / NDK 齐备前一律留 `◐`，不许填估算值或 0。
- 回填入口：`src/bench.rs` 的 `BenchTable::set_ohos(key, value)`；指标键 `frame_cpu_ms` /
  `frame_total_ms` / `frame_interval_ms` / `covered_px`。
- 取数前提：DevEco / OHOS NDK 可用，`hdc` 能连真机或模拟器；先 `tools/build-ohos.ps1` 编出
  `libgeom23_demo_ohos.so`，再在 ArkTS 壳工程里挂同一场景探针回灌 TSV。
- 测量时刻：2026-12-14 16:25（UTC+8）；测量时机仓内有其他 cargo/rustc 并发编译，**非空载**。
