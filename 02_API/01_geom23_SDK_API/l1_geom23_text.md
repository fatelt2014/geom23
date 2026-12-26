# l1_geom23_text API

模块 21 个 / 函数 147 个 / 类型 48 个 / 常量 24 个 / 再导出 0 个；✅️完成 219 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_text::error`](#l1_geom23_texterror) | 3 | 3 | 0 | 2 | 1 | 0 | 0 |
| [`l1_geom23_text::face`](#l1_geom23_textface) | 9 | 9 | 0 | 2 | 5 | 2 | 0 |
| [`l1_geom23_text::sfnt`](#l1_geom23_textsfnt) | 22 | 22 | 0 | 4 | 8 | 10 | 0 |
| [`l1_geom23_text::resolver`](#l1_geom23_textresolver) | 5 | 5 | 0 | 2 | 3 | 0 | 0 |
| [`l1_geom23_text::cmap`](#l1_geom23_textcmap) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_text::metrics`](#l1_geom23_textmetrics) | 7 | 7 | 0 | 1 | 6 | 0 | 0 |
| [`l1_geom23_text::glyf`](#l1_geom23_textglyf) | 8 | 8 | 0 | 3 | 4 | 1 | 0 |
| [`l1_geom23_text::fontdata`](#l1_geom23_textfontdata) | 16 | 16 | 0 | 1 | 15 | 0 | 0 |
| [`l1_geom23_text::store`](#l1_geom23_textstore) | 12 | 12 | 0 | 1 | 11 | 0 | 0 |
| [`l1_geom23_text::feature`](#l1_geom23_textfeature) | 14 | 14 | 0 | 2 | 7 | 5 | 0 |
| [`l1_geom23_text::shaping`](#l1_geom23_textshaping) | 25 | 25 | 0 | 6 | 19 | 0 | 0 |
| [`l1_geom23_text::bidi`](#l1_geom23_textbidi) | 18 | 18 | 0 | 4 | 14 | 0 | 0 |
| [`l1_geom23_text::line_break`](#l1_geom23_textline_break) | 5 | 5 | 0 | 3 | 2 | 0 | 0 |
| [`l1_geom23_text::kinsoku`](#l1_geom23_textkinsoku) | 6 | 6 | 0 | 2 | 4 | 0 | 0 |
| [`l1_geom23_text::style`](#l1_geom23_textstyle) | 12 | 12 | 0 | 4 | 7 | 1 | 0 |
| [`l1_geom23_text::line`](#l1_geom23_textline) | 25 | 25 | 0 | 5 | 19 | 1 | 0 |
| [`l1_geom23_text::layout`](#l1_geom23_textlayout) | 7 | 7 | 0 | 1 | 5 | 1 | 0 |
| [`l1_geom23_text::outline`](#l1_geom23_textoutline) | 5 | 5 | 0 | 1 | 4 | 0 | 0 |
| [`l1_geom23_text::measure`](#l1_geom23_textmeasure) | 5 | 5 | 0 | 2 | 3 | 0 | 0 |
| [`l1_geom23_text::text_measure`](#l1_geom23_texttext_measure) | 7 | 7 | 0 | 1 | 3 | 3 | 0 |
| [`l1_geom23_text::tests_support`](#l1_geom23_texttests_support) | 3 | 3 | 0 | 0 | 3 | 0 | 0 |

## `l1_geom23_text::error`

文件：`src/00_base/01_error.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 2 / 函数 1 / 常量 0 / 再导出 0）

```rust
type TextResult<T> = core::result::Result<T, TextError>
```
✅️完成 · 本层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 跨 crate 边界经 `From<TextError> for ContractError` 折叠）。

```rust
enum TextError
```
成员：`Unsupported`, `Io`, `Font`, `MissingFace`, `Invalid`
✅️完成 · 本层错误。

```rust
TextError::invalid(what: &'static str) -> Self
```
✅️完成 · 构造 [`TextError::Invalid`]。

## `l1_geom23_text::face`

文件：`src/01_font/01_face.rs` · 共 9 条（✅️完成 9 / ❌️骨架 0；类型 2 / 函数 5 / 常量 2 / 再导出 0）

```rust
const WEIGHT_NORMAL: u16 = 400
```
✅️完成 · 常规字重。

```rust
const WEIGHT_BOLD: u16 = 700
```
✅️完成 · 粗体字重。

```rust
struct FontFamily
```
成员：`name`, `faces`
✅️完成 · 字体族：一个族名下的全部面（`文本.md` §5）。

```rust
FontFamily::new(name: impl Into<String>) -> Self
```
✅️完成 · 建一个空族。

```rust
FontFamily::push(&mut self, face: FontFace)
```
✅️完成 · 追加一个面。

```rust
FontFamily::nearest(&self, weight: u16, italic: bool) -> Option<&FontFace>
```
✅️完成 · 族内按字重 / 斜体挑最近的面。

```rust
nearest_face(faces: &[FontFace], weight: u16, italic: bool) -> Option<&FontFace>
```
✅️完成 · 在面表里挑最近的面：先保证斜体一致，不一致时退而求其次； 同斜体下取字重差最小，差相同则**偏粗**（Adobe / CSS 的常用兜底口径）。

```rust
struct FontFaceRef
```
成员：`face`, `family`
✅️完成 · 排版期使用的面句柄：只带排版要用到的编号与族名。

```rust
FontFaceRef::from_contract(face: &FontFace) -> Self
```
✅️完成 · 由契约面描述构造。

## `l1_geom23_text::sfnt`

文件：`src/01_font/02_sfnt.rs` · 共 22 条（✅️完成 22 / ❌️骨架 0；类型 4 / 函数 8 / 常量 10 / 再导出 0）

```rust
struct TableTag(pub [u8; 4])
```
✅️完成 · 四字节表标签。

```rust
TableTag::new(bytes: [u8; 4]) -> Self
```
✅️完成 · 由字面量构造。

```rust
TableTag::bytes(&self) -> [u8; 4]
```
✅️完成 · 取原始字节。

```rust
const HEAD: TableTag = TableTag::new(*b"head")
```
✅️完成 · `head` 表。

```rust
const MAXP: TableTag = TableTag::new(*b"maxp")
```
✅️完成 · `maxp` 表。

```rust
const HHEA: TableTag = TableTag::new(*b"hhea")
```
✅️完成 · `hhea` 表。

```rust
const HMTX: TableTag = TableTag::new(*b"hmtx")
```
✅️完成 · `hmtx` 表。

```rust
const CMAP: TableTag = TableTag::new(*b"cmap")
```
✅️完成 · `cmap` 表。

```rust
const LOCA: TableTag = TableTag::new(*b"loca")
```
✅️完成 · `loca` 表。

```rust
const GLYF: TableTag = TableTag::new(*b"glyf")
```
✅️完成 · `glyf` 表。

```rust
const GSUB: TableTag = TableTag::new(*b"GSUB")
```
✅️完成 · `GSUB` 表。

```rust
const GPOS: TableTag = TableTag::new(*b"GPOS")
```
✅️完成 · `GPOS` 表。

```rust
const CFF: TableTag = TableTag::new(*b"CFF ")
```
✅️完成 · `CFF ` 表。

```rust
enum SfntKind
```
成员：`TrueType`, `OpenTypeCff`, `AppleTrueType`
✅️完成 · 容器种类，由文件头版本决定。

```rust
struct TableRecord
```
成员：`tag`, `offset`, `length`
✅️完成 · 表目录项。

```rust
struct SfntFont<'a>
```
成员：`kind`, `tables`
✅️完成 · 一个已解析表目录的 sfnt 字体。

```rust
SfntFont::parse(data: &'a [u8]) -> Result<Self>
```
✅️完成 · 解析表目录；只校验结构，不解析任何表体。  单字体文件（TrueType / OTTO / `true`）与 TTC 合集（`ttcf`，取第 0 个面）都认； 合集里选别的面用 [`SfntFont::parse_collection`]。

```rust
SfntFont::parse_collection(data: &'a [u8], face_index: usize) -> Result<Self>
```
✅️完成 · 解析 TTC 合集里第 `face_index` 个面的表目录（`face_index` 从 0 起）。  `ttcf` 头：`tag(4) + version(4) + numFonts(4) + offsets[numFonts](4×n)`；每个 offset 指向一个 sfnt 表目录，目录里各表的 `offset` 是**从文件头算的绝对偏移**（OpenType 规范），所以表体仍从 整份字节里取，只把目录起点换掉。单字体文件传进来时等价于 [`SfntFont::parse`]（仅接受 `face_index == 0`）。

```rust
SfntFont::collection_len(data: &[u8]) -> Option<usize>
```
✅️完成 · TTC 合集的面数；单字体文件返回 `None`。

```rust
SfntFont::table(&self, tag: TableTag) -> Option<&'a [u8]>
```
✅️完成 · 取某张表的字节；表缺失返回 `None`。

```rust
SfntFont::units_per_em(&self) -> Result<u16>
```
✅️完成 · 设计网格大小（`head` +18）。

```rust
SfntFont::glyph_count(&self) -> Result<u16>
```
✅️完成 · 字形数量（`maxp` +4）。

## `l1_geom23_text::resolver`

文件：`src/01_font/03_resolver.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 2 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct ResolvedFace
```
成员：`reference`, `metrics`
✅️完成 · 解析结果：面句柄 + 已按字号换算好的度量（逻辑单位）。

```rust
struct FontResolver<'a>
```
✅️完成 · 契约 [`FontProvider`] 的排版侧封装。  只包一次取面流程，不做缓存：字形缓存、按字符串缓存度量是二期的事， 且缓存的键要跟着 platform 的字体列表一起失效，放这里会分叉。

```rust
FontResolver::new(provider: &'a dyn FontProvider) -> Self
```
✅️完成 · 用平台侧提供者构造。

```rust
FontResolver::resolve( &self, chain: &FallbackChain, weight: u16, italic: bool, size: f64, ) -> Result<ResolvedFace>
```
✅️完成 · 按回退链取面，并取回按 `size`（pt）换算的度量。

```rust
FontResolver::metrics(&self, face: FaceId, size: f64) -> Result<FontMetrics>
```
✅️完成 · 取某面的度量。

## `l1_geom23_text::cmap`

文件：`src/01_font/04_cmap.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct CharMap
```
成员：`wide`
✅️完成 · 一张已解析的字符映射表。

```rust
CharMap::glyph(&self, ch: char) -> Option<u32>
```
✅️完成 · 字符 → 字形编号；缺字返回 `None`。

```rust
CharMap::glyph_of(&self, code: u32) -> Option<u32>
```
✅️完成 · 码点 → 字形编号；缺字返回 `None`。

```rust
CharMap::covers(&self, ch: char) -> bool
```
✅️完成 · 是否覆盖某个字符。

```rust
parse(font: &SfntFont<'_>) -> Result<CharMap>
```
✅️完成 · 从字体里解析字符映射表。

## `l1_geom23_text::metrics`

文件：`src/01_font/05_metrics.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 6 / 常量 0 / 再导出 0）

```rust
struct HorizontalMetrics
```
成员：`ascender`, `descender`, `line_gap`
✅️完成 · 横向度量。

```rust
HorizontalMetrics::advance(&self, glyph_id: u32) -> u16
```
✅️完成 · 某字形的横向前进量；越界返回最后一条（`hmtx` 的规范行为）。

```rust
HorizontalMetrics::left_side_bearing(&self, glyph_id: u32) -> Option<i16>
```
✅️完成 · 某字形的左边距；越界返回 `None`。

```rust
HorizontalMetrics::long_metric_count(&self) -> usize
```
✅️完成 · 度量条数（`numberOfHMetrics`）。

```rust
parse(font: &SfntFont<'_>) -> Result<HorizontalMetrics>
```
✅️完成 · 解析横向度量。

```rust
index_to_loc_format(font: &SfntFont<'_>) -> Result<i16>
```
✅️完成 · `head.indexToLocFormat`：`0` = 短项（偏移 ÷2），`1` = 长项。

```rust
glyph_count(font: &SfntFont<'_>) -> Result<u16>
```
✅️完成 · `maxp` 的 `numGlyphs`（转发，便于度量与轮廓共用一处错误文案）。

## `l1_geom23_text::glyf`

文件：`src/01_font/06_glyf.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 3 / 函数 4 / 常量 1 / 再导出 0）

```rust
const MAX_COMPOSITE_DEPTH: usize = 8
```
✅️完成 · 复合字形递归深度上限（防自引用与病态嵌套）。

```rust
struct OutlinePoint
```
成员：`x`, `y`, `on_curve`
✅️完成 · 轮廓上的一个点。

```rust
struct Contour
```
成员：`points`
✅️完成 · 一条闭合轮廓。

```rust
struct GlyphOutline
```
成员：`contours`
✅️完成 · 一个字形的轮廓（可能多条，含复合字形展开后的结果）。

```rust
GlyphOutline::point_count(&self) -> usize
```
✅️完成 · 点总数（空轮廓 = 空格之类无轮廓字形）。

```rust
GlyphOutline::is_empty(&self) -> bool
```
✅️完成 · 是否没有轮廓（空格、`U+200B` 之类）。

```rust
parse_outline(font: &SfntFont<'_>, glyph_id: u32) -> Result<GlyphOutline>
```
✅️完成 · 解析某字形的轮廓。

```rust
glyph_count(font: &SfntFont<'_>) -> Result<u16>
```
✅️完成 · `maxp` 的字形数量（转发，便于调用方先做范围校验）。

## `l1_geom23_text::fontdata`

文件：`src/01_font/07_fontdata.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 1 / 函数 15 / 常量 0 / 再导出 0）

```rust
struct FontData
```
✅️完成 · 一份已解析的字体。

```rust
FontData::parse(bytes: Vec<u8>) -> Result<Self>
```
✅️完成 · 从字体文件字节建；结构不合规直接报错（不猜）。TTC 合集取第 0 个面。

```rust
FontData::parse_face(bytes: Vec<u8>, face_index: usize) -> Result<Self>
```
✅️完成 · 从字体文件字节建，TTC 合集按 `face_index` 选面（0 起；单字体文件只接受 `0`）。

```rust
FontData::face_index(&self) -> usize
```
✅️完成 · 这份字体在 TTC 合集里的面序号（单字体文件为 0）。

```rust
FontData::collection_len(bytes: &[u8]) -> Option<usize>
```
✅️完成 · TTC 合集的面数；单字体文件返回 `None`。

```rust
FontData::units_per_em(&self) -> u16
```
✅️完成 · 设计网格（em）单位数。

```rust
FontData::glyph_count(&self) -> u16
```
✅️完成 · 字形数量。

```rust
FontData::is_cff(&self) -> bool
```
✅️完成 · 是否是 CFF 轮廓（OTTO）。

```rust
FontData::char_map(&self) -> &CharMap
```
✅️完成 · 字符映射表。

```rust
FontData::horizontal_metrics(&self) -> &HorizontalMetrics
```
✅️完成 · 横向度量（原始设计网格单位）。

```rust
FontData::glyph_index(&self, ch: char) -> Option<u32>
```
✅️完成 · 字符 → 字形编号；缺字返回 `None`。

```rust
FontData::advance(&self, glyph_id: u32, size: f64) -> f64
```
✅️完成 · 字号 `size`（pt）下某字形的推进量（pt）。

```rust
FontData::scaled_metrics(&self, size: f64) -> (f64, f64, f64)
```
✅️完成 · 字号 `size`（pt）下的 `(ascender, descender, line_gap)`，单位 pt； `descender` 保持字体表里的符号（负值在基线以下）。

```rust
FontData::scale(&self, size: f64) -> f64
```
✅️完成 · 设计网格 → pt 的换算系数。

```rust
FontData::outline(&self, glyph_id: u32) -> Result<GlyphOutline>
```
✅️完成 · 某字形的轮廓点（设计网格，Y 向上）。

```rust
FontData::bytes(&self) -> &[u8]
```
✅️完成 · 原始字节（平台侧回写、缓存比对用）。

## `l1_geom23_text::store`

文件：`src/01_font/08_store.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 1 / 函数 11 / 常量 0 / 再导出 0）

```rust
struct FontStore
```
✅️完成 · 面编号 → 字体数据。

```rust
FontStore::new() -> Self
```
✅️完成 · 空仓库。

```rust
FontStore::insert(&mut self, face: FaceId, font: FontData) -> Option<FontData>
```
✅️完成 · 放一份字体；同一面编号覆盖旧的。

```rust
FontStore::insert_face(&mut self, face: &FontFace, font: FontData) -> Option<FontData>
```
✅️完成 · 按契约面描述放一份字体。

```rust
FontStore::get(&self, face: FaceId) -> Option<&FontData>
```
✅️完成 · 取字体；没有返回 `None`。

```rust
FontStore::require(&self, face: FaceId) -> Result<&FontData>
```
✅️完成 · 取字体；没有就报「缺这个面的字体」（不静默画空）。

```rust
FontStore::require_ref(&self, reference: &FontFaceRef) -> Result<&FontData>
```
✅️完成 · 按排版期的面句柄取字体。

```rust
FontStore::contains(&self, face: FaceId) -> bool
```
✅️完成 · 是否已有某个面。

```rust
FontStore::len(&self) -> usize
```
✅️完成 · 面数量。

```rust
FontStore::is_empty(&self) -> bool
```
✅️完成 · 是否空。

```rust
FontStore::remove(&mut self, face: FaceId) -> Option<FontData>
```
✅️完成 · 移除一个面。

```rust
FontStore::faces(&self) -> Vec<FaceId>
```
✅️完成 · 已登记的面编号（按编号升序）。

## `l1_geom23_text::feature`

文件：`src/02_shaping/01_feature.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 2 / 函数 7 / 常量 5 / 再导出 0）

```rust
struct FeatureTag(pub [u8; 4])
```
✅️完成 · 四字节 OpenType 特性标签，如 `liga` / `kern` / `smcp`。

```rust
FeatureTag::new(bytes: [u8; 4]) -> Self
```
✅️完成 · 由字面量构造。

```rust
FeatureTag::parse(text: &str) -> Result<Self>
```
✅️完成 · 解析一个 4 字符标签；必须全为 ASCII 字母或数字。

```rust
FeatureTag::as_bytes(&self) -> [u8; 4]
```
✅️完成 · 取原始字节。

```rust
const LIGA: FeatureTag = FeatureTag::new(*b"liga")
```
✅️完成 · 标准连字。

```rust
const KERN: FeatureTag = FeatureTag::new(*b"kern")
```
✅️完成 · 字距调整。

```rust
const SMCP: FeatureTag = FeatureTag::new(*b"smcp")
```
✅️完成 · 小型大写字母。

```rust
const ONUM: FeatureTag = FeatureTag::new(*b"onum")
```
✅️完成 · 旧式数字。

```rust
const TNUM: FeatureTag = FeatureTag::new(*b"tnum")
```
✅️完成 · 表格数字。

```rust
struct FontFeature
```
成员：`tag`, `value`
✅️完成 · 一条特性设置（`文本.md` §5）。

```rust
FontFeature::on(tag: FeatureTag) -> Self
```
✅️完成 · 打开某特性。

```rust
FontFeature::off(tag: FeatureTag) -> Self
```
✅️完成 · 关闭某特性。

```rust
FontFeature::parse(text: &str) -> Result<Self>
```
✅️完成 · 解析 `liga` / `liga=2` / `+liga` / `-liga` 四种写法。

```rust
default_features() -> Vec<FontFeature>
```
✅️完成 · 缺省开关：连字与字距调整打开（与浏览器默认一致）。

## `l1_geom23_text::shaping`

文件：`src/02_shaping/02_shaping.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 6 / 函数 19 / 常量 0 / 再导出 0）

```rust
struct ShapedGlyph
```
成员：`glyph_id`, `cluster`, `advance`, `offset`
✅️完成 · 一个排好位的字形（`文本.md` §5）。  `advance` 是笔位推进量，`offset` 是相对笔位的附加偏移（组合符号、字距微调）， 两者都是 `[x, y]`，单位 pt，Y 向下。

```rust
ShapedGlyph::new(glyph_id: u32, cluster: u32, advance: f64) -> Self
```
✅️完成 · 只有横向推进量、无附加偏移的常见情形。

```rust
struct GlyphRun
```
成员：`font`, `direction`, `glyphs`
✅️完成 · 一段同一字体、同一方向的字形序列（`文本.md` §5）。

```rust
GlyphRun::advance(&self) -> f64
```
✅️完成 · 整段横向推进量之和。

```rust
GlyphRun::cluster_span(&self) -> Option<(u32, u32)>
```
✅️完成 · 本段覆盖的字节区间 `[起, 止)`；空段返回 `None`。

```rust
trait TextShaper
```
✅️完成 · 整形器：把一段**单一字体、单一方向**的文字整成 [`GlyphRun`]。  拆段（双向、字体回退）由调用方做，整形器只回答「这一段里字形怎么排」。

```rust
TextShaper::shape(&self, text: &str, style: &CharStyle) -> Result<Vec<GlyphRun>>
```
✅️完成 · 整形一段文字；返回按逻辑序排列的运行结果。

```rust
struct OpenTypeShaper
```
✅️完成 · OpenType 整形器：默认整形入口。  默认字体链由调用方在装配期登记（[`Self::add_font`] / [`Self::set_fonts`]， 与 V2 `FontSet` 同一口径：按面顺序回退，`cmap` 取字形、`hmtx` 取推进量）。 没有登记字体时恒返回 [`TextError::Unsupported`]，**不编造字形**：上层拿到错误就知道 「这段文字没被排出」，而不是拿到一条零宽的空行。  字体里有 `GSUB` / `GPOS` 时本层仍按 V2 口径不解释布局表（无连字 / 字距 / mark 定位）； [`FontShaper::has_layout_tables`] 可查。

```rust
OpenTypeShaper::add_font(font: crate::fontdata::FontData, face: FontFaceRef)
```
✅️完成 · 追加一份默认字体（按登记顺序参与缺字回退）。

```rust
OpenTypeShaper::set_fonts(fonts: Vec<(crate::fontdata::FontData, FontFaceRef)>)
```
✅️完成 · 替换整条默认字体链（空表等价于清空）。

```rust
OpenTypeShaper::clear_fonts()
```
✅️完成 · 清空默认字体链。

```rust
OpenTypeShaper::font_count() -> usize
```
✅️完成 · 当前默认字体链长度。

```rust
struct FontShaper
```
✅️完成 · 带字体字节的整形器：`cmap` 取字形、`hmtx` 取推进量（`文本.md` §4 `shaping`）。  # 已接通  - 字符 → 字形（`cmap` 格式 4 / 12）； - 横向推进量（`hmtx`，`size / units_per_em` 换算成 pt）； - `cluster` 记源串**字节偏移**（与契约 `TextLine::text_range` 同口径）。  # 未接通（显式差异，不假装做过）  `GSUB`（连字 / 上下文替换）与 `GPOS`（字距、组合符号定位、mark 挂接）需要 OpenType 布局表解释器，本层没写：每个字符各出一个字形、`offset` 恒 0，段内不做字距调整。 这对「每个字符一个字形、无字偶距」的文字（拉丁常规文本、CJK）是正确结果， 对阿拉伯文连写、天城文重排、以及带字偶距的排版不适用——调用方看 [`FontShaper::has_layout_tables`] 就知道该不该指望它。

```rust
FontShaper::new(font: crate::fontdata::FontData, face: FontFaceRef) -> Self
```
✅️完成 · 用一份字体与它对应的面描述建整形器，默认从左到右。

```rust
FontShaper::with_direction(mut self, direction: TextDirection) -> Self
```
✅️完成 · 改段方向（调用方按 `bidi` 分段后给）。

```rust
FontShaper::font(&self) -> &crate::fontdata::FontData
```
✅️完成 · 读字体。

```rust
FontShaper::has_layout_tables(&self) -> bool
```
✅️完成 · 字体里是否有 `GSUB` / `GPOS`（有也不代表本层会用：见类型文档的未接通口径）。

```rust
FontShaper::missing_clusters(&self, text: &str) -> usize
```
✅️完成 · 缺字统计：整形时被映射到 0 号 `.notdef` 的簇数。

```rust
struct FallbackShaper
```
✅️完成 · 缺字回退整形器：一串字体按顺序试，取第一个**有这个字形**的（`文本.md` §7.3 段内回退）。  连续落在同一字体的字符合并成一个 [`GlyphRun`]，所以一段文字里出现多种字体时， 返回的是多个运行段——上层 `PlacedRun` 已经带 `GlyphRun::font`，不用另加字段。 所有字体都没有该字形时，落到**首个字体**的 0 号 `.notdef`（不在字体之间乱跳）。

```rust
FallbackShaper::new(fonts: Vec<(crate::fontdata::FontData, FontFaceRef)>) -> Self
```
✅️完成 · 按优先级给一串字体。

```rust
FallbackShaper::with_direction(mut self, direction: TextDirection) -> Self
```
✅️完成 · 改段方向。

```rust
FallbackShaper::len(&self) -> usize
```
✅️完成 · 字体链长度。

```rust
FallbackShaper::is_empty(&self) -> bool
```
✅️完成 · 是否没有字体（此时 [`TextShaper::shape`] 显式报错，不编造字形）。

```rust
FallbackShaper::font_for(&self, ch: char) -> Option<usize>
```
✅️完成 · 某个字符会被哪一份字体接住（下标）；都没有返回 `None`。

```rust
FallbackShaper::missing_clusters(&self, text: &str) -> usize
```
✅️完成 · 缺字统计（与 [`FontShaper::missing_clusters`] 同口径，但算「整条链都没有」）。

## `l1_geom23_text::bidi`

文件：`src/03_bidi/01_bidi.rs` · 共 18 条（✅️完成 18 / ❌️骨架 0；类型 4 / 函数 14 / 常量 0 / 再导出 0）

```rust
enum TextDirection
```
成员：`LeftToRight`, `RightToLeft`, `TopToBottom`, `BottomToTop`
✅️完成 · 文字方向（`文本.md` §5：`TextDirection` 同时用于 `GlyphRun` 与 `ParagraphStyle`）。

```rust
TextDirection::is_horizontal(self) -> bool
```
✅️完成 · 是否横排。

```rust
TextDirection::is_reverse(self) -> bool
```
✅️完成 · 是否从右 / 从下往「负方向」推进。

```rust
enum ParagraphDirection
```
成员：`Auto`, `LeftToRight`, `RightToLeft`
✅️完成 · 段落基础方向（`ParagraphStyle.direction`）。

```rust
struct BidiRun
```
成员：`range`, `level`, `direction`
✅️完成 · 一段同方向文字的区间与层级。

```rust
enum BidiClass
```
成员：`L`, `R`, `Al`, `En`, `An`, `Es`, `Et`, `Cs`, `Nsm`, `Bn`, `B`, `S`, `Ws`, `On`, `Lre`, `Rle`, `Lro`, `Rlo`, `Pdf`, `Lri`, `Rli`, `Fsi`, `Pdi`
✅️完成 · UAX #9 的双向类（只列本层用得到的子集，命名与规范一致）。

```rust
BidiClass::is_isolate_start(self) -> bool
```
✅️完成 · 是否隔离起始符。

```rust
BidiClass::is_explicit(self) -> bool
```
✅️完成 · 是否显式格式符（含隔离符，不占显示宽度）。

```rust
is_rtl_strong(ch: char) -> bool
```
✅️完成 · 是否 RTL 强字符（希伯来、阿拉伯、叙利亚、它纳等主要区段）。

```rust
is_ltr_strong(ch: char) -> bool
```
✅️完成 · 是否 LTR 强字符（拉丁、希腊、西里尔、CJK、假名、谚文）。

```rust
class_of(ch: char) -> BidiClass
```
✅️完成 · 取一个字符的双向类（UAX #9 的派生表，按区段近似到「实际排版够用」的粒度）。

```rust
first_strong_direction(text: &str) -> Option<TextDirection>
```
✅️完成 · 首个强字符的方向；全中性 / 只有数字返回 `None`。

```rust
base_level(text: &str, base: ParagraphDirection) -> u8
```
✅️完成 · 段落基级（UAX #9 P2 / P3）。

```rust
resolve_levels(text: &str, base: ParagraphDirection) -> Vec<u8>
```
✅️完成 · 解析每个字符的嵌入层级（UAX #9 全流程，`levels.len() == text.chars().count()`）。

```rust
visual_order(levels: &[u8]) -> Vec<usize>
```
✅️完成 · L2：按层级把逻辑序重排成显示序（返回原字符下标序列，从视觉最左到最右）。

```rust
mirrored(ch: char) -> char
```
✅️完成 · 镜像：RTL 段里成对符号翻面（UAX #9 的 Bidi_Mirroring_Glyph 常用子集）。

```rust
analyze(text: &str, base: ParagraphDirection) -> Vec<BidiRun>
```
✅️完成 · 按方向把文字切成段（`文本.md` §6 第 1 步）：相邻同层级字符合并，字节区间照源串算。

```rust
display_string(text: &str, base: ParagraphDirection) -> Result<String>
```
✅️完成 · 显示序渲染：按层级重排后再把 RTL 段的成对符号翻面（给 measure / 上屏直接用的成品串）。

## `l1_geom23_text::line_break`

文件：`src/04_line_break/01_line_break.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 3 / 函数 2 / 常量 0 / 再导出 0）

```rust
enum BreakClass
```
成员：`Mandatory`, `Space`, `Zwsp`, `Hyphen`, `Ideograph`, `ClosePunctuation`, `OpenPunctuation`, `Alphabetic`, `Numeric`, `Other`
✅️完成 · 换行机会（`文本.md` §4 `break`、§2 依据 Unicode UAX #14）。  # 已落地  - 简化字符类：[`BreakClass`]，只保留排版真正用到的十类； - 机会点：[`break_opportunities`] 给出「空格之后、CJK 逐字、连字符之后、 零宽空格处、以及必须断处（换行符 / 串尾）」。  # 未落地（三期 `文本.md` §13）  - UAX #14 的完整成对规则（`LB7`…`LB31`）、区域指示符与表情序列； - 行首 / 行尾禁则**不在本模块做**：那是 [`crate::kinsoku`] 与 `layout` 的职责， 本模块只回答「可以断」，禁则再决定「允不允许用这个断点」。  模块名说明：`文本.md` §4 叫 `break`，`break` 是 Rust 关键字，对外模块名取 `line_break`（`lib.rs` 的 `#[path]` 只解耦物理路径，标识符仍要合法）。 简化字符类（UAX #14 的子集）。

```rust
enum BreakStrength
```
成员：`Allowed`, `Mandatory`
✅️完成 · 断点强度。

```rust
struct BreakPoint
```
成员：`offset`, `strength`
✅️完成 · 一个换行机会：`offset` 是**断点之后的字节偏移**。

```rust
class_of(ch: char) -> BreakClass
```
✅️完成 · 判定字符类。

```rust
break_opportunities(text: &str) -> Vec<BreakPoint>
```
✅️完成 · 找出全部换行机会（含串尾的强制断点）。  只在**允许断**的位置出点：连续空格只在最后一个之后出点，避免行尾留一串空格。

## `l1_geom23_text::kinsoku`

文件：`src/04_line_break/02_kinsoku.rs` · 共 6 条（✅️完成 6 / ❌️骨架 0；类型 2 / 函数 4 / 常量 0 / 再导出 0）

```rust
enum Kinsoku
```
成员：`None`, `Basic`, `Strict`
✅️完成 · 避头尾与标点挤压（`文本.md` §4 `layout` 的排版规则、§2 依据 Adobe、§7.2）。  # 口径  - **行首禁则**：这些字符不能出现在行首（`。、，）」』】` 等）； - **行尾禁则**：这些字符不能出现在行尾（`（「『【` 等）； - [`allows_break`] 把两者合起来，供 `layout` 在候选断点上做二次过滤； - [`Mojikumi::squeeze`] 给标点两侧的挤压量（em 比例）， **一期只给近似值**：Adobe 的完整标点挤压表（含行首 / 行中 / 行尾三档）随三期细化， 数值改动只动本文件，`layout` 只消费返回值。 避头尾档位。

```rust
enum Mojikumi
```
成员：`None`, `Normal`, `Strict`
✅️完成 · 标点挤压档位。

```rust
is_line_start_prohibited(ch: char) -> bool
```
✅️完成 · 是否行首禁则字符（**严格档合集**；`line_break` 用它给标点归类）。

```rust
is_line_end_prohibited(ch: char) -> bool
```
✅️完成 · 是否行尾禁则字符（**严格档合集**）。

```rust
allows_break(kinsoku: Kinsoku, prev: char, next: char) -> bool
```
✅️完成 · 在 `prev` 与 `next` 之间是否允许断行：同时满足 「`next` 不是行首禁则」与「`prev` 不是行尾禁则」。

```rust
Mojikumi::squeeze(self, ch: char) -> (f64, f64)
```
✅️完成 · 标点两侧的挤压量（左, 右），单位 em。

## `l1_geom23_text::style`

文件：`src/05_layout/01_style.rs` · 共 12 条（✅️完成 12 / ❌️骨架 0；类型 4 / 函数 7 / 常量 1 / 再导出 0）

```rust
const DEFAULT_LINE_HEIGHT_RATIO: f64 = 1.2
```
✅️完成 · 缺省行高倍率（行高 / 字号）。  字体度量接入前用它兜底；二期改成 `FontMetrics::ascent + descent + line_gap`。

```rust
struct CharStyle
```
成员：`family`, `weight`, `italic`, `size`, `letter_spacing`, `word_spacing`, `features`, `underline`, `strike`
✅️完成 · 字符样式（`文本.md` §5）。

```rust
CharStyle::new(size: f64) -> Self
```
✅️完成 · 按字号建缺省样式。

```rust
CharStyle::with_family(mut self, family: impl Into<String>) -> Self
```
✅️完成 · 设族名。

```rust
CharStyle::with_weight(mut self, weight: u16) -> Self
```
✅️完成 · 设字重。

```rust
enum TextAlign
```
成员：`Start`, `End`, `Left`, `Right`, `Center`, `Justify`
✅️完成 · 水平对齐。

```rust
TextAlign::is_justified(self) -> bool
```
✅️完成 · 是否两端对齐。

```rust
enum LineHeight
```
成员：`Normal`, `Absolute`, `Multiple`
✅️完成 · 行高（`文本.md` §5 `LineHeight`）。

```rust
LineHeight::resolve(self, size: f64) -> f64
```
✅️完成 · 折算成 pt；非法值按 [`LineHeight::Normal`] 处理，保证排版不会得到负行高。

```rust
struct ParagraphStyle
```
成员：`align`, `line_height`, `indent`, `direction`, `vertical`, `kinsoku`, `mojikumi`, `max_width`
✅️完成 · 段落样式（`文本.md` §5）。

```rust
ParagraphStyle::with_width(max_width: f64) -> Self
```
✅️完成 · 限宽段落。

```rust
ParagraphStyle::line_direction(&self) -> TextDirection
```
✅️完成 · 排完后的行方向（横排由基础方向决定；竖排为从上到下）。

## `l1_geom23_text::line`

文件：`src/05_layout/02_line.rs` · 共 25 条（✅️完成 25 / ❌️骨架 0；类型 5 / 函数 19 / 常量 1 / 再导出 0）

```rust
struct PlacedRun
```
成员：`run`, `origin`, `size`
✅️完成 · 摆在行内的一段文字（`文本.md` §5）。

```rust
PlacedRun::new(run: GlyphRun, origin: [f64; 2], size: f64) -> Self
```
✅️完成 · 建一段。

```rust
struct Line
```
成员：`runs`, `baseline`, `width`, `top`, `height`
✅️完成 · 一行排好的文字（`文本.md` §5）。

```rust
Line::new(top: f64, height: f64, baseline: f64, runs: Vec<PlacedRun>, width: f64) -> Self
```
✅️完成 · 建一行。

```rust
Line::empty(top: f64, height: f64, baseline: f64) -> Self
```
✅️完成 · 空行（只有行高，没有段）。

```rust
Line::cluster_span(&self) -> Option<(u32, u32)>
```
✅️完成 · 本行覆盖的字节区间 `[起, 止)`。

```rust
Line::cluster_x(&self, cluster: u32) -> Option<f64>
```
✅️完成 · 某个字节偏移对应的光标 x；偏移落在行尾之后时返回 `None`。

```rust
Line::rect(&self) -> Rect2D
```
✅️完成 · 行盒矩形。

```rust
struct Column
```
成员：`runs`, `left`, `width`, `baseline`, `height`
✅️完成 · 一列排好的竖排文字（`文本.md` §7.1；与 [`Line`] **并存**，不把行盒宽高对调）。  # 为什么单独一个类型  竖排的几何与横排不是同一套东西：字沿 **y 向下**推进、列沿 **x 从右到左**排列、 基线是一条**竖线**（用 `baseline` 的 x 表示），列盒的「行高」横过来才是列宽。 把 `Line` 的 `width` / `height` 对调会同时丢掉「光标高度是列宽」和「行盒上沿是列左沿」 两条语义，故按协作看板 2026-12-25 裁定新开此类型。  # 坐标口径  沿用文字块坐标系（原点在文字块**右上**、x 向右、y 向下）： 第一列贴右边界，占 `x ∈ [left, left + width]` 且 `left ≤ 0`；第二列在它左边， 依此类推。这样上屏只需平移，不必再翻一次坐标系。

```rust
const EM_ADVANCE_RATIO: f64 = 1.0
```
✅️完成 · 缺 `vmtx` 时 CJK 竖排的推进兜底：按 **em**（= 字号）推进。  不拿水平 `hmtx` 当竖排推进——半角字的 `hmtx` 只有 em 的一半， 直接拿来用会让整列字挤在一起（协作看板 2026-12-25 裁定 ①）。

```rust
Column::new(left: f64, width: f64, baseline: f64, runs: Vec<PlacedRun>, height: f64) -> Self
```
✅️完成 · 建一列。

```rust
Column::empty(left: f64, width: f64, baseline: f64) -> Self
```
✅️完成 · 空列（只有列宽，没有段）。

```rust
Column::vertical_advance(size: f64, vmtx_advance: Option<f64>) -> f64
```
✅️完成 · 竖排的逐字推进量：有 `vmtx` 用它，缺表时按 [`EM_ADVANCE_RATIO`] × 字号兜底。  `vmtx_advance` 由字体度量层给出（`None` = 字体没有 `vmtx` 或该字形没登记）。

```rust
Column::cluster_span(&self) -> Option<(u32, u32)>
```
✅️完成 · 本列覆盖的字节区间 `[起, 止)`。

```rust
Column::cluster_y(&self, cluster: u32) -> Option<f64>
```
✅️完成 · 某个字节偏移对应的光标 y（沿列向下的位置）；偏移不在本列时返回 `None`。

```rust
Column::rect(&self) -> Rect2D
```
✅️完成 · 列盒矩形（`x` 为列左沿，`height` 为列高）。

```rust
struct VerticalLayout
```
成员：`columns`, `bounds`
✅️完成 · 竖排的整段结果：列从右到左，`bounds` 的原点在文字块右上。

```rust
VerticalLayout::from_columns(columns: Vec<Column>) -> Self
```
✅️完成 · 由列表算范围：宽取最左列到 0 的距离，高取最高列。

```rust
VerticalLayout::column_count(&self) -> usize
```
✅️完成 · 列数。

```rust
VerticalLayout::locate(&self, offset: u32) -> Option<usize>
```
✅️完成 · 某个字节偏移落在第几列。

```rust
struct Layout
```
成员：`lines`, `bounds`
✅️完成 · 整段排版结果（`文本.md` §5）。

```rust
Layout::from_lines(lines: Vec<Line>) -> Self
```
✅️完成 · 由行表算范围：宽取最宽行，高取末行下沿。

```rust
Layout::line_count(&self) -> usize
```
✅️完成 · 行数。

```rust
Layout::height(&self) -> f64
```
✅️完成 · 文字块高。

```rust
Layout::locate(&self, offset: u32) -> Option<usize>
```
✅️完成 · 某个字节偏移落在第几行；越界返回 `None`。

## `l1_geom23_text::layout`

文件：`src/05_layout/03_layout.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 5 / 常量 1 / 再导出 0）

```rust
const ASCENT_RATIO: f64 = 0.8
```
✅️完成 · 基线以上高度占字号的比例（字体度量接入前的兜底）。

```rust
layout(text: &str, paragraph: &ParagraphStyle, style: &CharStyle) -> Result<Layout>
```
✅️完成 · 排版一段**单一字体、单一方向**的文字。  走默认整形器 [`OpenTypeShaper`]：字体链由装配期经 [`OpenTypeShaper::add_font`] 登记；未登记字体时返回 [`TextError::Unsupported`]——这是刻意显式报错，不是崩。

```rust
layout_with( shaper: &dyn TextShaper, text: &str, paragraph: &ParagraphStyle, style: &CharStyle, ) -> Result<Layout>
```
✅️完成 · 用指定整形器排版；`layout` 的实现与测试都走这里。

```rust
layout_paragraphs( shaper: &dyn TextShaper, texts: &[&str], paragraph: &ParagraphStyle, style: &CharStyle, gap: f64, ) -> Result<Layout>
```
✅️完成 · 多段拼接：逐段排版，再按累计高度把多段行表串成一个 [`Layout`]（`文本.md` §6 流程 1）。  `gap` 是段间距（pt），只加在段与段之间，串首串尾不加。 每段用同一样式；段与段之间的双向隔离由调用方按 [`crate::bidi::analyze`] 分段后决定（本函数不合并段落）。

```rust
align_offset(align: TextAlign, free: f64) -> f64
```
✅️完成 · 一行里可分配的空余量按对齐方式折算成起始偏移。  `Start` / `End` 按 LTR 口径处理；RTL 段的镜像交换随三期双向排版一起做。

```rust
struct ParagraphLayouter<'a>
```
✅️完成 · 契约 `text::TextLayout` 的落地口：持一个整形器，按契约样式排一段文字。  这是本层**对外**的排版入口（`00_doc/00_契约.md` §10-12 一名词一处定义）； [`TextShaper`] 只是本层内部的整形缝——整形本身在上位契约里没有对应项。

```rust
ParagraphLayouter::new(shaper: &'a dyn TextShaper) -> Self
```
✅️完成 · 用给定整形器建排版口。

## `l1_geom23_text::outline`

文件：`src/06_outline/01_outline.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 1 / 函数 4 / 常量 0 / 再导出 0）

```rust
struct Contour
```
成员：`segments`, `closed`
✅️完成 · 一条闭合轮廓（字体网格坐标，Y 向上）。

```rust
glyph_outline( font: &FontData, glyph_id: u32, size: f64, baseline: f64, ) -> Result<Vec<PathDesc>>
```
✅️完成 · 取某字形的轮廓路径（§7.4 签名）。  `size` 是字号（pt），`baseline` 是基线在文字块里的 y（pt，Y 向下）。 返回「一条轮廓一个 [`PathDesc`]」，已按字号缩放并翻转 Y。

```rust
contour_of(contour: &GlyfContour) -> Result<Contour>
```
✅️完成 · TrueType 轮廓点 → 段序列（还在字体网格里）。  规则按 OpenType `glyf` 的「隐含落点」：两个相邻点都不在曲线上时，中间补一个中点当落点。

```rust
place(segments: &[Segment], scale: f64, baseline: f64) -> Vec<Segment>
```
✅️完成 · 把字体网格坐标的段映射到 2D 画布：`x' = x * scale`，`y' = baseline - y * scale`。

```rust
contour_to_path(contour: &Contour, scale: f64, baseline: f64) -> PathDesc
```
✅️完成 · 一条轮廓转 [`PathDesc`]，填充规则固定 `NonZero`。

## `l1_geom23_text::measure`

文件：`src/07_measure/01_measure.rs` · 共 5 条（✅️完成 5 / ❌️骨架 0；类型 2 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct Caret
```
成员：`offset`, `position`, `height`, `secondary`
✅️完成 · 光标（§8）。

```rust
struct TextHit
```
成员：`offset`, `line`, `trailing`
✅️完成 · 文本命中结果（§8）：字节偏移、所在行与前后半侧。  不叫 `Hit`：契约 `frame::Hit` 是屏幕/射线拾取结果（实例、深度、uv）， 两者语义不同；按 `00_契约.md` §10-12 改名为 [`TextHit`]。

```rust
caret_at(layout: &Layout, offset: u32) -> Result<Caret>
```
✅️完成 · 字节偏移 → 光标。

```rust
hit_test(layout: &Layout, point: [f64; 2]) -> Result<TextHit>
```
✅️完成 · 位置 → 最近的字节偏移：先按 y 选行，再按每个字形的推进中点判定落哪一侧。

```rust
line_bounds(layout: &Layout, offset: u32) -> Result<Rect2D>
```
✅️完成 · 字节偏移 → 所在行盒。行盒 x 从文字块原点起算，对齐偏移已含在段的原点上。

## `l1_geom23_text::text_measure`

文件：`src/07_measure/02_text_measure.rs` · 共 7 条（✅️完成 7 / ❌️骨架 0；类型 1 / 函数 3 / 常量 3 / 再导出 0）

```rust
const FALLBACK_ADVANCE_RATIO: f32 = 0.55
```
✅️完成 · 无字体时非汉字字符的推进量系数（× 字号）。

```rust
const FALLBACK_CJK_ADVANCE_RATIO: f32 = 1.0
```
✅️完成 · 无字体时汉字字符的推进量系数（× 字号）。

```rust
const FALLBACK_LINE_HEIGHT_RATIO: f32 = 1.5
```
✅️完成 · 无字体时的行高系数（× 字号，`line_height == 0` 时用）。

```rust
struct TextMeasurer<'a>
```
✅️完成 · 契约 `TextMeasure` 的实现：真排版优先，无字体时显式估算并计数。

```rust
TextMeasurer::new(shaper: &'a dyn TextShaper) -> Self
```
✅️完成 · 注入整形器：度量走真排版（分行、行宽、基线、行数都来自 [`ParagraphLayouter`]）。

```rust
TextMeasurer::estimate_only() -> Self
```
✅️完成 · 无字体：每次度量都按显式估算返回，并让 [`Self::fallback_count`] 递增。

```rust
TextMeasurer::fallback_count(&self) -> u32
```
✅️完成 · 已经用估算顶替真排版的次数（`> 0` 表示调用方看到过估算值）。

## `l1_geom23_text::tests_support`

文件：`src/09_tests_support.rs` · 共 3 条（✅️完成 3 / ❌️骨架 0；类型 0 / 函数 3 / 常量 0 / 再导出 0）

```rust
tiny_font_bytes() -> Vec<u8>
```
✅️完成 · 拼一份最小 TrueType 字体。

```rust
tiny_cff_font_bytes() -> Vec<u8>
```
✅️完成 · 拼一份 OTTO（CFF 容器）字体：表结构合法但轮廓表不存在。

```rust
tiny_font() -> FontData
```
✅️完成 · 直接拿到解析好的字体。

