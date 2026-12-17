# `geom23-demo-perf` — 性能读数卡

视窗左上角一块黑底（80% 黑、圆角 4、四周 12 pt 内边距）、12 pt 白字的只读卡，**只印性能参数**：

- 谁在画：渲染器 / 驱动 / 抗锯齿
- 多快：FPS ｜ 帧间隔、等屏幕、逻辑（拆场景 / 阴影 / 网格 / 面板 / 其它）、绘制、CPU 成本、p99 / 中位 / 卡顿
- 吃多少：CPU ｜ GPU 占用、内存（CPU / GPU）
- 画了多少：当前总面数 / 渲染总面数 / 模型数量 / 灯光数量 + 剔除面数 + 光栅 / 上屏耗时
- 渲染量三指标：GPU 时间 / Draw Call / 上传（采集点没接时印「未填数」）

**它不是案例**：没有场景、没有窗口、没有 `[[bin]]`。位置与宽钉在 `INSET = 4 pt`、`WIDTH = 240 pt`。

规范：`00_doc/00_必读/03_geom23 USD 规范.md` §4.11 / §4.12、`00_必读/10_参数读写规范.md`。

## 谁在用

`00_scene/example/demo_mini`（最小场景）。案例每帧末尾交一份 `Snapshot`：

```rust
let snap = geom23_demo_perf::Snapshot {
    models, total_tris, drawn_tris, lights, culled,
    scene_ms, raster_ms, present_ms, frame_ms,
    driver: Some(self.view.kind().label()),
    gpu: self.view.gpu_painted(),
};
self.perf.present(frame, &snap);   // 3D 上屏之后
```

指针是否压在卡上问 `self.perf.blocks(x, y)`（压着时案例不转视角、不点选）。

## 规矩

- 读数行只由 `demo_ui::Perf` 生成，案例不排版、不定字号行距颜色（`21` §4.11 / §4.12）。
- 案例自有读数只许性能参数：件数 / 细分 / 视口尺寸是场景描述，印在卡上就是噪音。
- 先贴 3D 整帧，再贴卡；反过来卡会被整帧盖掉。
- 「未启用」「未填数」不许印成 `0.0ms`（`00_必读/11` §一 条 3）。
