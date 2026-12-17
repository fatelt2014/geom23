# 01_renderer —— 渲染器

职责：渲染器只交一块**线性预乘 `FrameBuf`**，交完就结束——不调后期、不做编码、不知道后面有几步。按 `03` §29 只有四条出图路径（A/B/C 走内置视口、D 走光追），`raster` 是内置视口系（A）的内部件，不算一台渲染器、案例不许拿它出图（见 `00_必读/09_问题清单.md`「货架光栅化渲染器没有路径代号」）。

```text
01_renderer/
  mod.rs              plugins() 唯一登记处（登记 raster / raytrace_v2 两台；生成式未上架）
  frame_buf.rs        出帧契约：FrameBuf { rgba, w, h, depth }
  name.rs             显示串唯一出口（渲染器 / 驱动 / 后期 / 抗锯齿四组）
  panel.rs            参数表摊成 Section / Row，控件归 demo_ui
  pick.rs             屏幕点 → 模型 id（读快照，不吃渲染器私有状态）
  viewport/           内置视口渲染器（三模式 × 三条执行链）
  raster/             内置视口系的内部件（阴影贴图 / 光照贴图），不是一条 §29 路径
  raytrace_v2/        光线追踪渲染器（完整路径追踪，只声明 CPU / Vulkan）
  generative/         生成式渲染器（已登记、未实现）
```

每台目录同一套四件：`mod.rs`（门面）/ `plugin.rs`（Renderer 实现）/ `params.rs`（参数集）/ `bind.rs`（接入口），外加算法文件（`cpu.rs` / `vk.rs` / `gles.rs`，光栅再加 `map.rs` / `lightmap.rs`）。

规范：`00_doc/00_必读/03_geom23 USD 规范.md`（渲染器集合 = §29 的 A/B/C/D，后端回落口径同在此）、§27（方向契约）、§29（出图路径一致性）。

状态：`Cargo.toml` 在、是 workspace member（包名 `geom23-pipeline`），参与编译；`demo_aa` 与各案例按 `plugins()` 取渲染器。