# 编辑模式案例（`geom23-demo-editmod`）

**一个立方体 + 一把把手 + 一套点线面选择**。左侧面板有「＋ 新建立方体」；键盘 `1` 切物体模式、`2` 切编辑模式；
两个模式共用 `3D::gizmo` 那一套把手（`G` 平移 / `R` 旋转 / `S` 缩放），
区别只在把手**带动谁**：物体模式带动整个对象，编辑模式只带动选中的点 / 线 / 面。

它回答一个问题：**同一套把手，作用在「对象」和「选中的元素」上，行为对不对**。

## 跑起来

```powershell
cargo run -p geom23-demo-editmod --release
```

## 操作

| 操作 | 效果 |
| --- | --- |
| `1` | 物体模式（拖把手变换整个对象，点模型选对象） |
| `2` | 编辑模式（点模型选点 / 线 / 面，拖把手变换选中元素） |
| `3` / `V` | 编辑模式下按顶点选 |
| `4` / `E` | 编辑模式下按边选 |
| `5` / `F` | 编辑模式下按面选 |
| `G` / `R` / `S` | 平移 / 旋转 / 缩放（三种把手） |
| 左键点面板 | 模式 / 新建 / 工具 / 元素类型 / 选对象 |
| 左键点画面 | 选对象或选元素（`Shift` 加选，点空白清空） |
| 左键拖空白 | 环绕视角（动够 4 pt 才起，避免点选抖一下把视角带歪） |
| 右键拖 | 环绕视角 |
| 滚轮 | 推拉 |
| `Tab` | 物体模式 ⇄ 编辑模式 |
| `Home` | 回到开局视角 |
| `Esc` | 清空选择 |

## 三条约定（写错就会「看着像但手感不对」）

1. **把手原点**：物体模式 = 对象枢轴；编辑模式 = 选中元素的世界中心。**编辑模式空选时不出把手**——
   否则把手正好压在物体中心，想点中间那些面先被把手抢走，「点不中」比「少一种用法」更难受。
2. **编辑模式的变换**：`p' = origin + T(p − origin)`，`T` 由 `gizmo::Drag` 给出；写回对象空间必须乘
   模型逆矩阵，否则「对象转过 30° 之后，拖 X 轴会往斜里跑」。
3. **拖动起点只读一次**：`Drag` 与 `EditSnapshot`（选中的顶点下标 + 起点世界坐标 + 逆矩阵）都在按下的那一刻冻结，
   拖动中只从起点累加，从不在上一帧结果上叠加。

## 几何为什么不用 `primitive::cube`

`primitive::cube` 给的是**渲染用**的网格：24 个顶点（每面 4 个独立顶点，硬边）、12 个三角形，没有拓扑。
编辑要的是另一套数据，所以案例里自建 `EditMesh`：**8 个共享顶点 + 6 个四边面 + 12 条唯一边**，
拾取、选择、变换都在这套数据上做；渲染前再展开成 `Mesh`（每面复制 4 个顶点、写死面法线，两个三角形）。
两套数据同时存在，但**只有一套是真相**：`EditMesh` 是，`Mesh` 是每帧派生的。

## 接进来的层

| 层 | 用到的部分 | 在哪看 |
| --- | --- | --- |
| `platform` | 窗口、消息循环、键鼠事件（含修饰键与物理键） | 面板按钮、点选、拖把手、转视角 |
| `engine` | `App` 回调、`Frame::present_bgra`、`Frame::rect` / `text` / `measure`、`Frame::scale` | 面板与底部读数、DPI 换算 |
| `render::soft` | `SoftRenderer`、`SoftTarget::clear_depth` | 方块遮挡、线框被前脸挡住、把手永远在最上层 |
| `3D::gizmo` | `pick_mode` / `Drag::begin` / `Drag::update` / `widget_world_len` / 三个 `draw_*` | 轴与平面块都能抓 |
| `3D::picking` | `pick_scene` / `ray_through_pixel` | 点中哪个对象就是哪个 |
| `3D::camera` | `OrbitController` + `Camera` | 环绕、推拉、屏幕拾取与画面一致 |
| `3D::geom` | `Mesh::from_triangles` / `Vertex3D` / `plane(...).subdivide(n)` | 立方体与地面 |

## 面板不用 egui

面板上只有按钮，`Frame::rect` + `Frame::text` 两笔就够，省掉一整条合成通路。
版式与命中用**同一份** `Panel`（`src/ui.rs::layout`）：画在哪就能点在哪，不会两处各写一遍坐标。

## 环境变量（全部可选）

| 变量 | 作用 | 默认 |
| --- | --- | --- |
| `GEOM23_WINDOW=WxH` | 客户区尺寸（pt，最小 480×320） | `1180x720` |
| `GEOM23_FRAMES=N` | 画满 N 帧自动退出（冒烟测试） | 0 = 不限 |
| `GEOM23_EDIT_DUMP=路径.ppm` | 第 3 帧把软目标原样导出（没有 GPU 也能留画面证据） | 关 |

## 单测在钉什么（`cargo test -p geom23-demo-editmod`，14 条）

| 测试 | 钉住的约定 |
| --- | --- |
| `cube_has_shared_vertices_and_six_quads` | 8 顶点 / 12 边 / 6 面，边不重复 |
| `render_mesh_is_twelve_triangles_with_hard_normals` | 渲染网格 12 三角、同面法线一致 |
| `clicking_a_projected_corner_picks_that_vertex` | 屏幕点选与 `project` 同一套投影 |
| `clicking_a_face_center_picks_the_top_face` | 面拾取按最近的三角形 |
| `edit_transform_moves_only_the_selected_vertex` | 编辑变换只动选中的顶点 |
| `edit_transform_can_rotate_and_scale_the_selection` | 旋转 / 缩放绕面心走，不漂 |
| `object_transform_moves_the_model_but_not_local_vertices` | 物体变换不动局部顶点 |
| `empty_selection_affects_the_whole_object` | 空选 = 全体（数据层规则） |
| `mode_and_element_switch_clear_the_selection` | 换模式 / 换元素类型时清选择 |
| `add_cube_places_objects_side_by_side_and_selects_the_new_one` | 新立方体沿 X 排开并自动选中 |
| `hit_finds_the_new_cube_button_and_misses_the_notes` | 面板命中与提示行不重叠 |
| `edit_mode_adds_the_element_row_and_object_rows_follow_the_scene` | 编辑模式多一行元素类型，对象列表跟着场景走 |
| `one_frame_paints_geometry_and_the_gizmo` | 一帧真的写出像素、深度不是全 0 |
| `pressing_and_dragging_through_the_handlers_selects_and_moves` | 窗口里那条链路：点顶面选中 +Z 面，拖蓝轴对象升高 |

## 这一份刻意不做的事

不做拓扑编辑（挤出 / 切分 / 环切）、不做撤销栈、不做导入导出、不做多选窗口、不做框选。
这些都不影响「同一套把手在两种目标上行为对不对」这个结论，塞进来只会让案例变长。
