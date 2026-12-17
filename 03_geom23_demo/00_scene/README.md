# 00_scene —— 场景

职责：装配点从这里取一份**只读快照**交给渲染器；模型、灯光、相机、帧动画、天空环境、提示词都归这里，渲染器不回头读场景。

```text
00_scene/
  lib.rs              门面：挂 light / camera / anim / sky / input / select / handle / demo_mini，`pub use light::*`（老路径 geom23_demo_light::Lighting 照旧）
  00_model/           一切皆模型：一份 geom23_usd::Stage 是唯一真值（stage.rs）+ 网格 / 材质派生缓存，
                      Material 是材质 → 消费者的唯一转换点；library/example 是展示样例（13 颗材质球 + 4 个形状 + 性能参数面板）
  01_light/           灯光系统（原 demo_light）：太阳 / 大气 / 环境 / 点·聚·面，fold 后整表交出
  02_camera/          相机 → view_projection（相机不进 stamp）；Rig = 所有相机共用的视窗操作
  03_anim/            帧动画：Frame { index, time, dt, rounds } + 每帧求值
  04_sky/             天空与背景的模型：Sky（把 world.sky 两色包成梯度给渲染器；颜色曲线仍由 01_light 写）
  05_input/           全仓唯一的鼠标 / 键盘事件维护点：Input::pump 收全部事件，壳不再 match Event
  06_select/          全仓唯一的选中集：Selection 存 ObjId、不认种类；Anchor = 选中后出把手的锚点表
  07_handle/          把手层装配：选中集 + 锚点表 → Handler（几何仍只在 handler）
  example/demo_mini/  最小装配样例：白平面 + 白立方体 + 材质 + 天空 + 太阳 → 相机 → 选中 → 把手 → 内置视口
  prompt.rs           生成式提示词（归场景，不进渲染器）
  image_import.rs     图片导入：PNG / JPEG / SVG / PPM → Image → quad 模型
  snapshot.rs         一帧一份 SceneSnapshot，同帧所有渲染器读到逐位相同的数据
```

已落地：`00_model`（舞台真值 + 13 项材质库 + 程序化形状 + 展示样例）、`01_light`、`02_camera`、`04_sky`（最小 `Sky` 模型）、`05_input`、`06_select`、`07_handle`、`example/demo_mini` 是真代码；
`03_anim` 挂上模块但只有头注释或部分实现。

**边界**：管什么、不管什么、依赖方向与已知越界，见 [BOUNDARY.md](BOUNDARY.md)。

规范：`00_doc/00_必读/03_geom23 USD 规范.md`（场景树 §4 / 变换树 §5 / 可见性 §6 / 场景根 §13 / 光 §10）。