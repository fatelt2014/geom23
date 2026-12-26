# `geom23_svg` 设计
## 1. 定位
SVG 层。**以 W3C SVG 标准为准**，把 SVG 文本解析成 2D 场景能用的几何与绘制描述。
一句话：只回答“这个 SVG 文件里有什么、怎么画”，不负责上屏、不负责文字排版、不含业务。
## 2. 实现的契约
| 契约 / 复用 | 实现内容 |
|---|---|
| `svg`（experimental） | SVG 文档模型、可编辑接口与解析/构建的契约形状；像素级出口在管线接通前显式 `Unsupported` |
| `curve` / `base` / `math` | 路径几何（`Segment`、`FillRule` 等）、变换、矩形与标量；**不另立 `path` 契约模块**，避免第二份几何名词 |
| 本层 `dom`/`paint`/`style` | 渐变、图案、标记、样式层叠等 SVG 专有描述；`layer::BlendMode` 只是名字标签，混合算子语义归 `geom23_image`（见 `00_契约.md` §6/§9） |
| `format` + `fs::FileSystem`（未来 `l5_io`） | SVG 字节读写与格式探测；本层不直接 `std::fs`，**不另立 `io` 契约模块** |

> 模块名以契约层实际名称为准（`curve` 位于 `06_resource/05_curve.rs`，文件系统在 `platform::fs`）。
> `path`/`paint`/`io` 不新增独立契约：契约准入要求「至少两个真实 crate 消费 + 跨 crate 交换的边界名词」，
> 当前只有 `geom23_svg` 一个实现方；待 `l4_geom23_2d`/`l5_geom23_io` 产生真实交换需求并通过 RFC 后再提升
> （见 `00_契约.md` §3）。
## 3. 架构
```
SVG 文本
   │
   ▼
┌──────────────────── geom23_svg ────────────────────┐
│  parser   XML 与 SVG 语法解析                        │
│  dom      元素树、id 引用、引用解析（use / href）      │
│  style    样式层叠、继承、presentation attributes     │
│  units    单位换算、viewBox、坐标系变换                 │
│  geometry 路径数据、基本形状转路径                      │
│  paint    填充、描边、渐变、图案、标记                  │
│  effects  裁剪、蒙版、滤镜的描述                       │
│  text     文字元素描述（只解析，不排版）                │
│  builder  组装为 scene2d 可用的场景                    │
│  write    全仓唯一 `<svg>` 序列化（图元 → SVG 文本）     │
└──────┬───────────────┬──────────────┬───────────────┘
       │               │              │
   scene2d          geom23_text    geom23_image
```
## 4. 模块划分
| 模块 | 职责 | 依据 |
|---|---|---|
| `parser` | XML 解析、SVG 元素与属性解析、错误定位 | XML、SVG |
| `dom` | 元素树、id 与引用、`use` 展开、嵌套 svg | SVG |
| `style` | 样式表、层叠、继承、属性默认值 | SVG、CSS |
| `units` | 绝对/相对单位、百分比、`viewBox` 与preserveAspectRatio | SVG |
| `geometry` | `d` 路径、弧线、矩形/圆/椭圆/多边形/折线转路径 | SVG |
| `paint` | `fill`、`stroke`、`linearGradient`、`radialGradient`、`pattern`、`marker` | SVG |
| `effects` | `clipPath`、`mask`、`filter` 及滤镜原语 | SVG |
| `text` | `text` / `tspan` / `textPath` 的结构描述 | SVG |
| `builder` | 按文档顺序组装为 2D 场景节点 | — |
| `write` | 全仓唯一 `<svg>` 序列化：`Element` 图元 → SVG 文本（线性 `Color4` 写回 sRGB） | SVG |
## 5. 数据模型
```rust
pub struct SvgDocument { root: SvgNode, defs: Defs, view_box: Option<Rect> }
pub struct SvgNode { tag, attrs, style: ComputedStyle, children: Vec<SvgNode> }
pub struct ComputedStyle {
    pub fill: Option<Paint>, pub fill_rule: FillRule, pub fill_opacity: f32,
    pub stroke: Option<Paint>, pub stroke_width: f32, pub stroke_opacity: f32,
    pub stroke_linecap: LineCap, pub stroke_linejoin: LineJoin,
    pub stroke_miterlimit: f32, pub stroke_dasharray: Vec<f32>, pub stroke_dashoffset: f32,
    pub opacity: f32, pub display: bool, pub visibility: Visibility,
    pub transform: AffineTransform, pub clip_path: Option<Reference>,
    pub mask: Option<Reference>, pub filter: Option<Reference>,
}
pub enum Paint { None, Color(Color), Url(Reference), CurrentColor }
```
输出给 scene2d 的是“路径 + 绘制方式 + 变换 + 效果引用”，不含任何已渲染像素。
## 6. 关键规则
### 6.1 坐标与单位
- 使用 `viewBox` 建立用户坐标系，再由 `preserveAspectRatio` 映射到视口；
- `px`、`pt`、`pc`、`mm`、`cm`、`in`、百分比都换算为用户单位；
- 遵循 2D 画布约定：Y 向下，行向量左乘。
### 6.2 路径数据
- `d` 支持全部指令：`M L H V C S Q T A Z`，大小写区分绝对与相对；
- 椭圆弧按 SVG 标准的端点参数化转成三次贝塞尔；
- 解析器对格式要求宽容（多余空白、逗号、指数记法），对语法错误给出位置。
### 6.3 样式
- 优先级从高到低：内联 `style` → 元素属性 → 样式表 → 继承值 → 默认值；
- 可继承属性（`fill`、`font` 等）沿树向下继承，不可继承属性（如 `opacity`）不继承；
- `fill-rule` 支持 `nonzero` 与 `evenodd`。
### 6.4 描边转填充
- 细线宽或需要统一处理时，可把描边转成填充路径；
- 转换交给路径算法模块，本 crate 只给出参数。
### 6.5 引用
- `use`、渐变、图案、蒙版、裁剪、滤镜、`marker` 都通过 `id` 引用；
- 引用成环时拒绝并报错，不递归展开。
## 7. 滤镜与文字
| 内容 | 归属 |
|---|---|
| 滤镜原语的结构与参数（`feGaussianBlur`、`feColorMatrix`、`feBlend` 等） | 本 crate 解析 |
| 滤镜的实际像素计算 | `geom23_image` |
| 文字的排版、字形选择、换行 | `geom23_text` |
| 文字的位置、锚点、`textPath` 的几何描述 | 本 crate |
## 8. 依赖
- `geom23_contracts`：SVG 文档模型、既有几何/格式/文件系统名词（`svg`、`curve`、`base`、`format`、`platform::fs` 等，以实际模块为准）
- `geom23_math`：仿射变换、矩形等纯数据类型
- 不依赖 kernel、render、scene2d 的内部实现（只输出契约类型）。

> 历史稿中的 `geom23_num` 未建包（数值能力由 `geom23_math` 承担），不得把它写成现存依赖；
> 新增依赖须满足「能力层只依赖契约 + 数学」的依赖方向。
## 9. 与相邻 crate 的边界
| 相邻 crate | 归属 |
|---|---|
| `scene2d` | 场景树、显示列表、绘制顺序的最终执行 |
| `geom23_text` | 文字排版与光栅化 |
| `geom23_image` | 像素级滤镜计算、渐变的光栅化 |
| `geom23_render` | 上屏 |
| `geom23_anim` | SMIL 或 CSS 动画的时间求值 |
| `geom23_io` | 文件读写入口 |
## 10. 不包含
上屏、文字排版、像素级滤镜计算、脚本、交互、业务语义。
## 11. 验收
1. W3C SVG 1.1 一致性测试集中，静态图形子集通过率 ≥ 95%；
2. `d` 路径的弧线与浏览器结果逐点比对，误差 < 0.01 用户单位；
3. 样式层叠与继承结果和浏览器一致（抽样 50 例）；
4. 引用成环、语法错误均给出带位置的错误，不崩溃；
5. 万级元素的 SVG 解析耗时在百毫秒级。
## 12. 落地顺序
| 期 | 内容 |
|---|---|
| 一 | parser + dom + units + geometry：无样式的路径可正确输出 |
| 二 | style + paint：填充、描边、渐变、图案 |
| 三 | effects（裁剪、蒙版、标记）+ text 结构描述 |
| 四 | 滤镜对接 image、动画对接 anim，一致性验收 |
建议先展开 `geometry` 的路径解析与弧线转换，它是 SVG 正确性的基础。

## 13. 增量编辑与滤镜出口（2026-12-25 裁定）

- **增量编辑**：本期采用「全量重新解析 + 结构 diff + 撤销栈」（`builder::apply` 已落地并测试：
  非 UTF-8 拒绝、`display:none` 跳过、`use` 展开、撤销恢复）。撤销/重做栈属于实现侧能力
  （`00_契约.md` §9 明确不进契约）；节点级 patch / `EditOp` 提升为 Experimental 契约，
  需满足两个真实消费方与 RFC 准入，待 `l4_geom23_2d` 或编辑器出现细粒度命令、增量性能证据后再做。
- **滤镜像素计算**：SVG 层只解析滤镜原语、区域与引用（`filter` 模块，未知原语保留可观测）；
  实际像素算子归 `geom23_image`（如 `07_filter`）。「原语序列 → 像素」的编排入口在出现真实调用方时
  由 image 侧提供；当前 `evaluate_pixels` 保持显式 `Unsupported`（有专测），不静默返回空白或错误图像。