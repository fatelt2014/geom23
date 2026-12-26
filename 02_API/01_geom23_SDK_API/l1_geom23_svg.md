# l1_geom23_svg API

模块 21 个 / 函数 123 个 / 类型 51 个 / 常量 4 个 / 再导出 3 个；✅️完成 180 条 / ❌️骨架 1 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_svg::error`](#l1_geom23_svgerror) | 4 | 4 | 0 | 2 | 2 | 0 | 0 |
| [`l1_geom23_svg::xml`](#l1_geom23_svgxml) | 7 | 7 | 0 | 1 | 5 | 1 | 0 |
| [`l1_geom23_svg::syntax`](#l1_geom23_svgsyntax) | 15 | 15 | 0 | 0 | 15 | 0 | 0 |
| [`l1_geom23_svg::node`](#l1_geom23_svgnode) | 11 | 11 | 0 | 2 | 9 | 0 | 0 |
| [`l1_geom23_svg::refs`](#l1_geom23_svgrefs) | 12 | 12 | 0 | 1 | 11 | 0 | 0 |
| [`l1_geom23_svg::property`](#l1_geom23_svgproperty) | 11 | 11 | 0 | 1 | 8 | 1 | 1 |
| [`l1_geom23_svg::cascade`](#l1_geom23_svgcascade) | 15 | 15 | 0 | 4 | 10 | 1 | 0 |
| [`l1_geom23_svg::length`](#l1_geom23_svglength) | 12 | 12 | 0 | 4 | 8 | 0 | 0 |
| [`l1_geom23_svg::viewbox`](#l1_geom23_svgviewbox) | 9 | 9 | 0 | 2 | 7 | 0 | 0 |
| [`l1_geom23_svg::pathdata`](#l1_geom23_svgpathdata) | 5 | 5 | 0 | 2 | 3 | 0 | 0 |
| [`l1_geom23_svg::arc`](#l1_geom23_svgarc) | 3 | 3 | 0 | 1 | 2 | 0 | 0 |
| [`l1_geom23_svg::shapes`](#l1_geom23_svgshapes) | 6 | 6 | 0 | 0 | 5 | 0 | 1 |
| [`l1_geom23_svg::path`](#l1_geom23_svgpath) | 17 | 17 | 0 | 2 | 15 | 0 | 0 |
| [`l1_geom23_svg::paint`](#l1_geom23_svgpaint) | 8 | 8 | 0 | 2 | 5 | 0 | 1 |
| [`l1_geom23_svg::gradient`](#l1_geom23_svggradient) | 9 | 9 | 0 | 4 | 5 | 0 | 0 |
| [`l1_geom23_svg::pattern`](#l1_geom23_svgpattern) | 6 | 6 | 0 | 4 | 2 | 0 | 0 |
| [`l1_geom23_svg::clip_mask`](#l1_geom23_svgclip_mask) | 5 | 5 | 0 | 3 | 2 | 0 | 0 |
| [`l1_geom23_svg::filter`](#l1_geom23_svgfilter) | 7 | 6 | 1 | 4 | 3 | 0 | 0 |
| [`l1_geom23_svg::text`](#l1_geom23_svgtext) | 7 | 7 | 0 | 5 | 2 | 0 | 0 |
| [`l1_geom23_svg::builder`](#l1_geom23_svgbuilder) | 6 | 6 | 0 | 3 | 2 | 1 | 0 |
| [`l1_geom23_svg::write`](#l1_geom23_svgwrite) | 6 | 6 | 0 | 4 | 2 | 0 | 0 |

## `l1_geom23_svg::error`

文件：`src/00_base/01_error.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 2 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum SvgError
```
成员：`Unsupported`, `Syntax`, `MissingAttribute`, `InvalidAttribute`, `UnknownReference`, `CyclicReference`, `NoViewport`
✅️完成 · `geom23_svg` 的错误。

```rust
SvgError::syntax(line: u32, column: u32, message: impl Into<String>) -> Self
```
✅️完成 · 构造带位置的语法错误。

```rust
SvgError::invalid(name: &'static str, value: impl Into<String>) -> Self
```
✅️完成 · 构造属性值非法错误。

```rust
type SvgResult<T> = core::result::Result<T, SvgError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 跨 crate 边界经 `From<SvgError> for ContractError` 折叠）。

## `l1_geom23_svg::xml`

文件：`src/01_parser/01_xml.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 5 / 常量 1 / 再导出 0）

```rust
const MAX_DEPTH: u32 = 256
```
✅️完成 · 元素最大嵌套层数，防止恶意输入把栈打爆。

```rust
struct XmlNode
```
成员：`name`, `attributes`, `children`, `text`, `line`, `column`
✅️完成 · 解析出的 XML 元素（纯数据，属性查询在 [`crate::syntax`]）。

```rust
XmlNode::new(name: impl Into<String>, line: u32, column: u32) -> Self
```
✅️完成 · 造一个空元素。

```rust
local_name(name: &str) -> &str
```
✅️完成 · 取本地名：最后一个 `:` 之后的部分（没有前缀就是自己）。

```rust
parse(source: &str) -> Result<XmlNode>
```
✅️完成 · 解析一份完整 XML 文档，返回包着唯一根元素的 `#document` 节点。

```rust
parse_fragment(source: &str) -> Result<Vec<XmlNode>>
```
✅️完成 · 解析一段 XML 片段，返回顶层元素序列（SVG 增量补丁会用到）。

```rust
decode_entities(raw: &str) -> String
```
✅️完成 · 解码 XML 实体（`&lt;` / `&#65;` / `&#x41;`，未识别的原样保留）。

## `l1_geom23_svg::syntax`

文件：`src/01_parser/02_syntax.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 0 / 函数 15 / 常量 0 / 再导出 0）

```rust
attr_from<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str>
```
✅️完成 · 在一串属性里取值：先按原名精确匹配，再按本地名回退（`xlink:href` 能被 `href` 取到）。

```rust
attr<'a>(node: &'a XmlNode, name: &str) -> Option<&'a str>
```
✅️完成 · 取属性：语义同 [`attr_from`]，作用在 XML 节点上。

```rust
require_attr<'a>(node: &'a XmlNode, name: &'static str) -> Result<&'a str>
```
✅️完成 · 取必需属性，缺失就报 [`SvgError::MissingAttribute`]。

```rust
scan_number(text: &str) -> Option<(f64, &str)>
```
✅️完成 · 从字符串开头读一个 SVG 数字（允许前导空白、正负号、小数、指数），返回剩余部分。

```rust
parse_number(text: &str) -> Result<f64>
```
✅️完成 · 解析单个数字（整串必须只有一个数）。

```rust
parse_number_list(text: &str) -> Result<Vec<f64>>
```
✅️完成 · 解析逗号/空白分隔的数字列表。

```rust
mul(a: AffineTransform, b: AffineTransform) -> AffineTransform
```
✅️完成 · 行向量左乘语义下的矩阵乘法：`mul(a, b)` 表示先 `a` 后 `b`（`p' = p * a * b`）。  转发契约 `AffineTransform::multiply`（行主序、行向量左乘口径的唯一真值）。

```rust
apply(matrix: &AffineTransform, point: Point2D) -> Point2D
```
✅️完成 · 用一个仿射变换作用到平面点（`p' = p * M`）；转发契约 `AffineTransform::apply`。

```rust
translate(tx: f64, ty: f64) -> AffineTransform
```
✅️完成 · 平移（转发 `geom23_scene2d::transform::translation`）。

```rust
scale(sx: f64, sy: f64) -> AffineTransform
```
✅️完成 · 缩放（转发 `geom23_scene2d::transform::scaling`）。

```rust
rotate(degrees: f64) -> AffineTransform
```
✅️完成 · 绕原点旋转（角度制；屏幕上看是顺时针，因为 2D 画布 Y 向下）。  角度制是 SVG 的口径，弧度换算在这里做；矩阵本身由 `geom23_scene2d::transform::rotation` 造。

```rust
rotate_about(degrees: f64, cx: f64, cy: f64) -> AffineTransform
```
✅️完成 · 绕指定点旋转：平移 → 旋转 → 平移回来（与 `2D图形生成器` 的 `rotate_about` 同一组合）。

```rust
skew_x(degrees: f64) -> AffineTransform
```
✅️完成 · 沿 X 轴斜切（角度制；SVG 的 `skewX(a)` 是斜率 `tan a`）。

```rust
skew_y(degrees: f64) -> AffineTransform
```
✅️完成 · 沿 Y 轴斜切（角度制；SVG 的 `skewY(a)` 是斜率 `tan a`）。

```rust
parse_transform(text: &str) -> Result<AffineTransform>
```
✅️完成 · 解析 `transform` 属性：`matrix / translate / scale / rotate / skewX / skewY` 的组合。  列表按文档顺序「左边先作用到元素内容」，也就是行向量语义下 `acc = mul(new, acc)`。

## `l1_geom23_svg::node`

文件：`src/02_dom/01_node.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 2 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct SvgNode
```
成员：`tag`, `attributes`, `style`, `children`, `text`, `path`, `line`, `column`
✅️完成 · 文档里的一个元素。

```rust
SvgNode::attribute(&self, name: &str) -> Option<&str>
```
✅️完成 · 取属性（原名优先，按本地名回退）。

```rust
SvgNode::is_container(&self) -> bool
```
✅️完成 · 是图形元素还是容器（`g` / `svg` / `a` / `use` / `switch`）。

```rust
SvgNode::is_definition_only(&self) -> bool
```
✅️完成 · 是否只提供定义、不直接绘制（`defs` / 资源类元素 / 元信息）。

```rust
struct SvgDocument
```
成员：`root`, `defs`, `view_box`, `width`, `height`, `preserve`
✅️完成 · 一份解析好的 SVG 文档。

```rust
SvgDocument::parse(source: &str) -> Result<Self>
```
✅️完成 · 解析 SVG 文本。

```rust
SvgDocument::node_at(&self, path: &[usize]) -> Option<&SvgNode>
```
✅️完成 · 按下标路径取元素。

```rust
SvgDocument::walk(&self, visit: &mut impl FnMut(&SvgNode))
```
✅️完成 · 深度优先遍历（文档序）。

```rust
SvgDocument::viewport(&self, parent: Rect2D, ctx: &LengthContext) -> Result<Rect2D>
```
✅️完成 · 视口矩形：`width` / `height` / `viewBox` 三者互相补。

```rust
SvgDocument::root_transform(&self, viewport: Rect2D) -> AffineTransform
```
✅️完成 · 「用户坐标系 → 视口坐标系」矩阵；没有 `viewBox` 时是单位阵。

```rust
SvgDocument::undo_depth(&self) -> usize
```
✅️完成 · 还能回退几次。

## `l1_geom23_svg::refs`

文件：`src/02_dom/02_refs.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 1 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct Defs
```
✅️完成 · `id` → 下标路径 的表，按文档序保存。

```rust
Defs::get(&self, id: &str) -> Option<&[usize]>
```
✅️完成 · 查一个 `id` 对应的下标路径。

```rust
Defs::len(&self) -> usize
```
✅️完成 · 条目数。

```rust
Defs::is_empty(&self) -> bool
```
✅️完成 · 是否为空。

```rust
Defs::ids(&self) -> impl Iterator<Item = &str>
```
✅️完成 · 全部 `id`（文档序）。

```rust
Defs::entries(&self) -> impl Iterator<Item = (&str, &[usize])>
```
✅️完成 · 遍历 `id` 与路径。

```rust
Defs::insert(&mut self, id: String, path: Vec<usize>)
```
✅️完成 · 插入一条；重复 `id` 保留第一个（与浏览器的 `getElementById` 一致）。

```rust
collect_ids(root: &SvgNode) -> Defs
```
✅️完成 · 收集整棵树的 `id`。

```rust
references_of(node: &SvgNode) -> Vec<String>
```
✅️完成 · 一个元素引用了哪些 `id`（去重、保持出现顺序）。

```rust
check_cycles(document: &SvgDocument) -> Result<()>
```
✅️完成 · 检查引用成环。

```rust
resolve<'a>(document: &'a SvgDocument, id: &str) -> Result<&'a SvgNode>
```
✅️完成 · 按 `id` 找元素，找不到就报 [`SvgError::UnknownReference`]。

```rust
child_paths(base: &[usize], count: usize) -> Vec<Vec<usize>>
```
✅️完成 · 把「元素内子下标」拼成绝对下标路径（图案 / 标记 / 裁剪 / 蒙版的内容定位）。

## `l1_geom23_svg::property`

文件：`src/03_style/01_property.rs` · 共 11 条（✅️完成 11 / ❌️骨架 0；类型 1 / 函数 8 / 常量 1 / 再导出 1）

```rust
pub use geom23_contracts::curve::{CapStyle, FillRule, JoinStyle};
```
✅️完成 · 样式属性枚举（`svg.md` §4 `style`、§6.3）。  枚举能换成契约类型的就换成契约的（[`FillRule`] / [`CapStyle`] / [`JoinStyle`] 直接复用 `geom23_contracts::curve`），本层只补契约里没有的 `visibility`。

```rust
enum Visibility
```
成员：`Visible`, `Hidden`, `Collapse`
✅️完成 · `visibility` 取值（`collapse` 在 SVG 里等同 `hidden`，这里保留区分）。

```rust
const INHERITED: [&str; 12] = …
```
✅️完成 · 可继承属性名单（`svg.md` §6.3）：这些沿树向下继承，其余一律用默认值。

```rust
is_inherited(name: &str) -> bool
```
✅️完成 · 是否是可继承属性。

```rust
parse_fill_rule(text: &str) -> Result<FillRule>
```
✅️完成 · 解析 `fill-rule`。

```rust
parse_cap(text: &str) -> Result<CapStyle>
```
✅️完成 · 解析 `stroke-linecap`。

```rust
parse_join(text: &str) -> Result<JoinStyle>
```
✅️完成 · 解析 `stroke-linejoin`。

```rust
parse_visibility(text: &str) -> Result<Visibility>
```
✅️完成 · 解析 `visibility`。

```rust
parse_opacity(text: &str) -> Result<f32>
```
✅️完成 · 解析 0..=1 的 opacity（支持 `50%`）。

```rust
parse_length_value(text: &str, ctx: &LengthContext) -> Result<f32>
```
✅️完成 · 解析长度型属性（`stroke-width`、`stroke-dashoffset`）。

```rust
parse_dasharray(text: &str, ctx: &LengthContext) -> Result<Vec<f32>>
```
✅️完成 · 解析 `stroke-dasharray`；`none` 给空表。

## `l1_geom23_svg::cascade`

文件：`src/03_style/02_cascade.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 4 / 函数 10 / 常量 1 / 再导出 0）

```rust
struct ComputedStyle
```
成员：`fill`, `fill_rule`, `fill_opacity`, `stroke`, `stroke_width`, `stroke_opacity`, `stroke_linecap`, `stroke_linejoin`, `stroke_miterlimit`, `stroke_dasharray`, `stroke_dashoffset`, `opacity`, `display`, `visibility`, `transform`, `clip_path`, `mask`, `filter`, `color`, `marker_start`, `marker_mid`, `marker_end`
✅️完成 · 计算后的样式：一层元素上最终生效的绘制参数（`svg.md` §5）。

```rust
ComputedStyle::inherited_from(parent: &Self) -> Self
```
✅️完成 · 从父样式继承可继承项，不可继承项回到初始值。

```rust
ComputedStyle::apply_declarations( &mut self, declarations: &[(String, String)], ctx: &LengthContext, ) -> Result<()>
```
✅️完成 · 应用一批声明（`style=""` 或样式表规则体）。

```rust
ComputedStyle::apply_declaration( &mut self, name: &str, value: &str, ctx: &LengthContext, ) -> Result<()>
```
✅️完成 · 应用一条声明；本层不认识的属性直接忽略（SVG 里大量属性与本层无关）。

```rust
enum Selector
```
成员：`Universal`, `Tag`, `Class`, `Id`
✅️完成 · 一条样式表规则的简单选择器。

```rust
Selector::parse(text: &str) -> Result<Self>
```
✅️完成 · 解析一个简单选择器。

```rust
Selector::matches(&self, node: &XmlNode) -> bool
```
✅️完成 · 是否命中该元素。

```rust
struct Rule
```
成员：`selector`, `declarations`
✅️完成 · 一条样式表规则。

```rust
struct StyleSheet
```
成员：`rules`
✅️完成 · 一份样式表。

```rust
StyleSheet::empty() -> Self
```
✅️完成 · 空表。

```rust
StyleSheet::parse(source: &str) -> Result<Self>
```
✅️完成 · 解析 CSS 文本：只认 `selector { decls }`，注释先剔掉。

```rust
StyleSheet::matching<'a>(&'a self, node: &'a XmlNode) -> impl Iterator<Item = &'a Rule> + 'a
```
✅️完成 · 命中该元素的规则（保持出现顺序，后面的覆盖前面的）。

```rust
inline_declarations(text: &str) -> Vec<(String, String)>
```
✅️完成 · 解析 `style=""` 或规则体：按 `;` 切声明、按第一个 `:` 切名值。

```rust
const PRESENTATION_ATTRIBUTES: [&str; 22] = …
```
✅️完成 · 本层认的 presentation attribute 名单（顺序即应用顺序，`transform` 放最后）。

```rust
compute( node: &XmlNode, parent: &ComputedStyle, sheet: &StyleSheet, ctx: &LengthContext, ) -> Result<ComputedStyle>
```
✅️完成 · 算出一个元素的最终样式：继承 → 样式表 → 元素属性 → 内联 `style`。

## `l1_geom23_svg::length`

文件：`src/04_units/01_length.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 4 / 函数 8 / 常量 0 / 再导出 0）

```rust
enum Unit
```
成员：`None`, `Px`, `Pt`, `Pc`, `In`, `Cm`, `Mm`, `Em`, `Ex`, `Percent`
✅️完成 · 长度单位。

```rust
Unit::is_absolute(self) -> bool
```
✅️完成 · 是否为绝对单位（与上下文无关）。

```rust
struct Length
```
成员：`value`, `unit`
✅️完成 · 带单位的长度。

```rust
Length::new(value: f64, unit: Unit) -> Self
```
✅️完成 · 用数值与单位构造。

```rust
Length::zero() -> Self
```
✅️完成 · 零长度。

```rust
Length::parse(text: &str) -> Result<Self>
```
✅️完成 · 解析 `"12"`、`"1.5em"`、`"50%"`、`"2cm"` 这类写法。

```rust
Length::user_units(&self, ctx: &LengthContext) -> Result<f64>
```
✅️完成 · 换算成用户单位；百分比缺参考长度时报错。

```rust
struct LengthContext
```
成员：`font_size`, `ex_height`, `percent_base`
✅️完成 · 单位换算上下文：字号、x 高、百分比参考长度。

```rust
LengthContext::with_base(mut self, base: f64) -> Self
```
✅️完成 · 换一份百分比参考长度（宽、高、对角线各用各的）。

```rust
LengthContext::with_font_size(mut self, font_size: f64) -> Self
```
✅️完成 · 换一份字号。

```rust
enum Units
```
成员：`UserSpaceOnUse`, `ObjectBoundingBox`
✅️完成 · 坐标单位口径（`gradientUnits` / `patternUnits` / `maskUnits` 共用）。

```rust
parse_units(text: &str) -> Result<Units>
```
✅️完成 · 解析 `userSpaceOnUse` / `objectBoundingBox`。

## `l1_geom23_svg::viewbox`

文件：`src/04_units/02_viewbox.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 7 / 常量 0 / 再导出 0）

```rust
enum Align
```
成员：`None`, `XMinYMin`, `XMidYMin`, `XMaxYMin`, `XMinYMid`, `XMidYMid`, `XMaxYMid`, `XMinYMax`, `XMidYMax`, `XMaxYMax`
✅️完成 · `preserveAspectRatio` 的九宫格对齐。

```rust
Align::fraction_x(self) -> f64
```
✅️完成 · X 方向的对齐比例（0 = 左，0.5 = 中，1 = 右）。

```rust
Align::fraction_y(self) -> f64
```
✅️完成 · Y 方向的对齐比例（0 = 上，0.5 = 中，1 = 下）。

```rust
struct PreserveAspectRatio
```
成员：`align`, `slice`
✅️完成 · `preserveAspectRatio` 取值。

```rust
parse_view_box(text: &str) -> Result<Rect2D>
```
✅️完成 · 解析 `viewBox`：四个数且宽高为正。

```rust
parse_preserve_aspect_ratio(text: &str) -> Result<PreserveAspectRatio>
```
✅️完成 · 解析 `preserveAspectRatio`（`defer` 前缀按标准忽略）。

```rust
viewport_transform( view_box: Rect2D, viewport: Rect2D, preserve: PreserveAspectRatio, ) -> AffineTransform
```
✅️完成 · 求「用户坐标系 → 视口坐标系」的矩阵。

```rust
fits(view_box: Rect2D, viewport: Rect2D, preserve: PreserveAspectRatio) -> bool
```
✅️完成 · `slice` 时内容是否溢出视口（溢出要由 scene2d 裁剪）。

```rust
resolve_viewport( width: Option<Length>, height: Option<Length>, parent: Rect2D, view_box: Option<Rect2D>, ctx: &LengthContext, ) -> Result<Rect2D>
```
✅️完成 · 把 `width` / `height` 属性解析成视口矩形；缺一个就按 `viewBox` 比例补，两个都缺用父视口。

## `l1_geom23_svg::pathdata`

文件：`src/05_geometry/01_pathdata.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 2 / 函数 3 / 常量 0 / 再导出 0）

```rust
enum CommandKind
```
成员：`MoveTo`, `LineTo`, `HorizontalTo`, `VerticalTo`, `CubicTo`, `SmoothCubicTo`, `QuadTo`, `SmoothQuadTo`, `ArcTo`, `Close`
✅️完成 · 路径指令的种类（大小写由 [`PathCommand::absolute`] 表示）。

```rust
CommandKind::arity(self) -> usize
```
✅️完成 · 该指令的参数个数。

```rust
struct PathCommand
```
成员：`kind`, `absolute`, `args`
✅️完成 · 一条路径命令。

```rust
PathCommand::arg(&self, index: usize) -> f64
```
✅️完成 · 取第 `index` 个参数（调用方保证下标合法）。

```rust
parse_d(text: &str) -> Result<Vec<PathCommand>>
```
✅️完成 · 解析 `d` 属性。

## `l1_geom23_svg::arc`

文件：`src/05_geometry/02_arc.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 1 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct Arc
```
成员：`from`, `to`, `radii`, `rotation_deg`, `large_arc`, `sweep`
✅️完成 · 一段椭圆弧的端点参数化描述。

```rust
Arc::is_degenerate(&self) -> bool
```
✅️完成 · 半径为 0 或起终点重合时为退化弧。

```rust
arc_to_cubics(arc: &Arc) -> Vec<[Point2D; 4]>
```
✅️完成 · 把一段弧拆成若干三次贝塞尔，返回 `[起点, 控制点1, 控制点2, 终点]`。

## `l1_geom23_svg::shapes`

文件：`src/05_geometry/03_shapes.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 0 / 函数 5 / 常量 0 / 再导出 1）

```rust
pub use geom23_geom2d::KAPPA;
```
✅️完成 · 圆弧贝塞尔逼近常数 `κ`（`4/3·(√2−1)`）：唯一真值在 `geom23_geom2d::KAPPA`，本层只再导出。

```rust
rect(x: f64, y: f64, width: f64, height: f64, corner: Option<(f64, f64)>) -> Path
```
✅️完成 · 矩形（`rx` / `ry` 都给才有圆角，按标准夹到半宽半高）。  直角矩形转发 `geom23_geom2d::basic::rect_path`；圆角带 `rx ≠ ry` 的椭圆角是 SVG 专有语义 （CSS 式 border-radius），在这里用同一个 `KAPPA` 拼，形状本身不另算公式。

```rust
ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Path
```
✅️完成 · 椭圆（`circle` 是 `rx == ry` 的特例）；几何转发 `geom23_geom2d::conic::ellipse_path`。

```rust
circle(cx: f64, cy: f64, r: f64) -> Path
```
✅️完成 · 圆；转发 `geom23_geom2d::conic::circle_path`。

```rust
line(from: Point2D, to: Point2D) -> Path
```
✅️完成 · 直线段。

```rust
polyline(points: &[Point2D], closed: bool) -> Path
```
✅️完成 · 折线 / 多边形（`closed` 决定是否补 `Z`）。

## `l1_geom23_svg::path`

文件：`src/05_geometry/04_path.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 2 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct SubPath
```
成员：`start`, `segments`, `closed`
✅️完成 · 一条子路径。

```rust
SubPath::new(start: Point2D) -> Self
```
✅️完成 · 造一条以 `start` 起笔的空子路径。

```rust
SubPath::end(&self) -> Point2D
```
✅️完成 · 子路径终点：没有段时就是起点。

```rust
SubPath::to_desc(&self, fill: FillRule, stroke: Option<StrokeStyle>) -> PathDesc
```
✅️完成 · 导出成契约的单条路径描述（`PathDesc` 只描述一条子路径）。

```rust
struct Path
```
成员：`subpaths`
✅️完成 · 一条完整路径（含多条子路径，例如带洞的图形）。

```rust
Path::new() -> Self
```
✅️完成 · 空路径。

```rust
Path::is_empty(&self) -> bool
```
✅️完成 · 是否没有任何子路径。

```rust
Path::segment_count(&self) -> usize
```
✅️完成 · 段总数（跨子路径）。

```rust
Path::move_to(&mut self, point: Point2D)
```
✅️完成 · 起笔：开一条新子路径。

```rust
Path::line_to(&mut self, point: Point2D)
```
✅️完成 · 画直线到 `point`；当前子路径已闭合时就另起一条。

```rust
Path::cubic_to(&mut self, c1: Point2D, c2: Point2D, to: Point2D)
```
✅️完成 · 画三次贝塞尔到 `to`。

```rust
Path::quad_to(&mut self, control: Point2D, to: Point2D)
```
✅️完成 · 画二次贝塞尔到 `to`（内部升成三次，契约段里不会出现 `Quad`）。

```rust
Path::close(&mut self)
```
✅️完成 · 闭合当前子路径（补一条回起点的直线，已重合就不补）。

```rust
Path::bbox(&self) -> Option<Rect2D>
```
✅️完成 · 紧包围盒（端点 + 每段导数零点）；空路径返回 `None`。  单段紧盒转发 `geom23_math::curve`（`bezier_*_bounds_2d`），累加用 `vec2::union_rect`， 本层不再自留「控制点包络」的保守盒。

```rust
Path::from_geom2d(source: &geom23_geom2d::path::Path) -> Self
```
✅️完成 · 从 SDK 的 2D 几何内核（`geom23_geom2d::path::Path`）取几何：逐子路径搬运段。  本层不重算几何，只换模型（SVG 侧 `Path` 多带指令解析与 `Z` 闭口语义）。

```rust
Path::transformed(&self, matrix: &AffineTransform) -> Self
```
✅️完成 · 用一个仿射变换作用到整条路径。

```rust
Path::from_commands(commands: &[PathCommand]) -> Result<Self>
```
✅️完成 · 把 `d` 命令序列展开成路径：相对转绝对、`S`/`T` 反射、`H`/`V` 补坐标、`A` 转三次。

## `l1_geom23_svg::paint`

文件：`src/06_paint/01_paint.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 2 / 函数 5 / 常量 0 / 再导出 1）

```rust
pub use geom23_math::transfer::{linear_to_srgb, srgb_to_linear};
```
✅️完成 · sRGB 编码值 → 线性（转发 `geom23_math::transfer::srgb_to_linear`）。

```rust
struct Reference
```
成员：`id`
✅️完成 · 指向 `id` 的引用（渐变、图案、蒙版、裁剪、滤镜、标记都走它，`svg.md` §6.5）。

```rust
Reference::new(id: impl Into<String>) -> Self
```
✅️完成 · 由裸 `id` 构造。

```rust
Reference::parse(text: &str) -> Option<Self>
```
✅️完成 · 解析 `url(#id)`、`url('#id')`、`#id` 三种写法。

```rust
Reference::selector(&self) -> String
```
✅️完成 · 回写成 `#id`，方便选择器与日志。

```rust
enum Paint
```
成员：`None`, `Color`, `Url`, `CurrentColor`
✅️完成 · 绘制方式。

```rust
parse_paint(text: &str) -> Result<Paint>
```
✅️完成 · 解析 `fill` / `stroke` 的取值。

```rust
parse_color(text: &str) -> Result<Color4>
```
✅️完成 · 解析颜色：`#rgb` / `#rgba` / `#rrggbb` / `#rrggbbaa`、`rgb()` / `rgba()` / `hsl()` / `hsla()` 与常用命名色。返回值是**线性** `Color4`。

## `l1_geom23_svg::gradient`

文件：`src/06_paint/02_gradient.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 4 / 函数 5 / 常量 0 / 再导出 0）

```rust
struct Stop
```
成员：`offset`, `color`, `opacity`
✅️完成 · 一个色标。

```rust
enum SpreadMethod
```
成员：`Pad`, `Reflect`, `Repeat`
✅️完成 · 渐变在边界之外的填充方式。

```rust
struct LinearGradient
```
成员：`id`, `units`, `transform`, `x1`, `y1`, `x2`, `y2`, `spread`, `href`, `stops`
✅️完成 · 线性渐变。

```rust
struct RadialGradient
```
成员：`id`, `units`, `transform`, `cx`, `cy`, `r`, `fx`, `fy`, `fr`, `spread`, `href`, `stops`
✅️完成 · 径向渐变。

```rust
parse_linear(node: &XmlNode, id: impl Into<String>) -> Result<LinearGradient>
```
✅️完成 · 解析 `<linearGradient>`。

```rust
parse_radial(node: &XmlNode, id: impl Into<String>) -> Result<RadialGradient>
```
✅️完成 · 解析 `<radialGradient>`。

```rust
parse_stops(node: &XmlNode) -> Result<Vec<Stop>>
```
✅️完成 · 解析 `<stop>` 子元素；offset 夹到 0..=1 并按标准修正成非降序。

```rust
normalize_stops(stops: &mut [Stop])
```
✅️完成 · 把色标按 offset 排序并把回落值抬到前一个色标之上（SVG 1.1 的规定）。  注意与 `geom23_geom2d::gradient::normalize_stops` 的分工：那一条是**渲染档位**的整理 （夹 0..=1、至少两档、校验颜色），本函数是 **SVG 格式规则**（允许 0/1 档、按 1.1 抬回落值）。 SVG 的 [`Stop`] 保留独立的 `stop-opacity` 通道，故不合并成渲染档位类型； 需要交给渲染侧时用 [`to_gradient_stops`] 折叠。

```rust
to_gradient_stops(stops: &[Stop]) -> Vec<geom23_geom2d::gradient::GradientStop>
```
✅️完成 · 折叠成 SDK 渲染档位：`stop-opacity` 乘进 `Color4` 的 alpha。  档位插值与校验只有 `geom23_geom2d::gradient` 一份实现，本层只做格式 → 渲染的转写。

## `l1_geom23_svg::pattern`

文件：`src/06_paint/03_pattern.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 4 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct Pattern
```
成员：`id`, `units`, `content_units`, `transform`, `x`, `y`, `width`, `height`, `view_box`, `preserve`, `children`
✅️完成 · `<pattern>` 的描述。

```rust
enum MarkerOrient
```
成员：`Auto`, `AutoStartReverse`, `Angle`
✅️完成 · 标记方向。

```rust
enum MarkerUnits
```
成员：`StrokeWidth`, `UserSpaceOnUse`
✅️完成 · 标记的尺寸基准。

```rust
struct Marker
```
成员：`id`, `units`, `ref_x`, `ref_y`, `marker_width`, `marker_height`, `orient`, `view_box`, `preserve`, `children`
✅️完成 · `<marker>` 的描述。

```rust
parse_pattern(node: &XmlNode, id: impl Into<String>) -> Result<Pattern>
```
✅️完成 · 解析 `<pattern>`。

```rust
parse_marker(node: &XmlNode, id: impl Into<String>) -> Result<Marker>
```
✅️完成 · 解析 `<marker>`。

## `l1_geom23_svg::clip_mask`

文件：`src/07_effects/01_clip_mask.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 3 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct ClipPath
```
成员：`id`, `units`, `transform`, `children`
✅️完成 · `<clipPath>` 的描述。

```rust
ClipPath::parse(node: &XmlNode, id: impl Into<String>) -> Result<Self>
```
✅️完成 · 解析 `<clipPath>`。

```rust
enum MaskType
```
成员：`Luminance`, `Alpha`
✅️完成 · 蒙版取值方式。

```rust
struct Mask
```
成员：`id`, `units`, `content_units`, `region`, `mask_type`, `children`
✅️完成 · `<mask>` 的描述。

```rust
Mask::parse(node: &XmlNode, id: impl Into<String>) -> Result<Self>
```
✅️完成 · 解析 `<mask>`。

## `l1_geom23_svg::filter`

文件：`src/07_effects/02_filter.rs` · 共 7 条（✅️完成 6 / ❌️骨架 1；类型 4 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct Region
```
成员：`x`, `y`, `width`, `height`
✅️完成 · 滤镜区域（`x` / `y` / `width` / `height`，默认各溢出 10%）。

```rust
Region::parse(node: &XmlNode) -> Result<Self>
```
✅️完成 · 从携带 `x` / `y` / `width` / `height` 的元素上读区域（`filter` / `mask` 共用）。

```rust
enum ColorMatrixKind
```
成员：`Matrix`, `Saturate`, `HueRotate`, `LuminanceToAlpha`
✅️完成 · `feColorMatrix` 的四种形态。

```rust
enum Primitive
```
成员：`GaussianBlur`, `ColorMatrix`, `Blend`, `Offset`, `Flood`, `Composite`, `Merge`, `Unknown`
✅️完成 · 一个滤镜原语。

```rust
struct Filter
```
成员：`id`, `units`, `primitive_units`, `region`, `transform`, `primitives`
✅️完成 · 一个 `<filter>`。

```rust
Filter::parse(node: &XmlNode, id: impl Into<String>) -> Result<Self>
```
✅️完成 · 解析 `<filter>`。

```rust
Filter::evaluate_pixels(&self) -> Result<()>
```
❌️骨架 · 像素求值：归 `geom23_image`，本层不做。

## `l1_geom23_svg::text`

文件：`src/08_text/01_text.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 5 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum TextAnchor
```
成员：`Start`, `Middle`, `End`
✅️完成 · 文本锚点。

```rust
enum TextPathMethod
```
成员：`Align`, `Stretch`
✅️完成 · `textPath` 的排布方式。

```rust
enum TextPathSide
```
成员：`Left`, `Right`
✅️完成 · `textPath` 挂在路径的哪一侧。

```rust
struct TextPath
```
成员：`href`, `start_offset`, `method`, `side`
✅️完成 · `<textPath>` 的描述。

```rust
struct TextChunk
```
成员：`content`, `x`, `y`, `dx`, `dy`, `rotate`, `anchor`, `spans`, `text_path`
✅️完成 · 一段文字（`text` 或 `tspan`）。

```rust
parse(node: &SvgNode) -> Result<TextChunk>
```
✅️完成 · 解析 `<text>` 或 `<tspan>`。

```rust
parse_lengths(text: &str) -> Result<Vec<Length>>
```
✅️完成 · 解析一串长度（逗号或空白分隔）。

## `l1_geom23_svg::builder`

文件：`src/09_builder/01_scene.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 3 / 函数 2 / 常量 1 / 再导出 0）

```rust
enum Geometry
```
成员：`Group`, `Path`, `Text`
✅️完成 · 节点几何。

```rust
struct SceneNode
```
成员：`source`, `tag`, `geometry`, `style`, `transform`
✅️完成 · 场景里的一个节点。

```rust
struct Scene
```
成员：`nodes`, `view_box`, `viewport`, `transform`
✅️完成 · 组装后的 2D 场景。

```rust
build(document: &SvgDocument, viewport: Rect2D) -> Result<Scene>
```
✅️完成 · 组装场景：百分比按视口宽度取参考（`svg.md` §6.1）。

```rust
build_with_context( document: &SvgDocument, viewport: Rect2D, ctx: &LengthContext, ) -> Result<Scene>
```
✅️完成 · 组装场景，百分比参考由调用方给（宽、高、对角线各自不同时用这个入口）。

```rust
const MAX_USE_DEPTH: u32 = 32
```
✅️完成 · `use` 展开的最大深度，防止引用链把栈拉爆（成环已在 [`crate::refs`] 拒绝）。

## `l1_geom23_svg::write`

文件：`src/10_write/01_write.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 4 / 函数 2 / 常量 0 / 再导出 0）

```rust
struct Stroke
```
成员：`color`, `width`
✅️完成 · 线样式（颜色 + 线宽，单位像素）。

```rust
enum TextAnchor
```
成员：`Start`, `Middle`, `End`
✅️完成 · 文本水平锚点：`x` 是文本的左端 / 中点 / 右端。

```rust
enum TextBaseline
```
成员：`Top`, `Middle`, `Bottom`
✅️完成 · 文本垂直锚点：`y` 是文本的顶 / 中 / 底。

```rust
enum Element
```
成员：`Rect`, `Line`, `Polyline`, `Polygon`, `Circle`, `Text`
✅️完成 · 一个可序列化为 SVG 的图元（画布像素坐标，Y 向下）。

```rust
color_to_hex(color: Color4) -> String
```
✅️完成 · 把线性 RGBA 颜色写回 sRGB 十六进制（`#RRGGBB`；alpha 不写进色值）。

```rust
to_svg(width: f64, height: f64, elements: &[Element]) -> String
```
✅️完成 · 把图元序列写成 SVG 文本（`width × height` 像素视口）。

