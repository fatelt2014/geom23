# l1_geom23_anim API

模块 13 个 / 函数 124 个 / 类型 21 个 / 常量 6 个 / 再导出 1 个；✅️完成 152 条 / ❌️骨架 0 条。

口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），类型写定义头与字段名，再导出写整行 `pub use …;`。标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`](00_使用说明.md)）。

## 模块目录

| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |
|---|---:|---:|---:|---:|---:|---:|---:|
| [`l1_geom23_anim::error`](#l1_geom23_animerror) | 2 | 2 | 0 | 2 | 0 | 0 | 0 |
| [`l1_geom23_anim::time`](#l1_geom23_animtime) | 20 | 20 | 0 | 3 | 11 | 5 | 1 |
| [`l1_geom23_anim::keyframe`](#l1_geom23_animkeyframe) | 17 | 17 | 0 | 4 | 12 | 1 | 0 |
| [`l1_geom23_anim::curve`](#l1_geom23_animcurve) | 15 | 15 | 0 | 1 | 14 | 0 | 0 |
| [`l1_geom23_anim::property`](#l1_geom23_animproperty) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_anim::track`](#l1_geom23_animtrack) | 8 | 8 | 0 | 1 | 7 | 0 | 0 |
| [`l1_geom23_anim::clip`](#l1_geom23_animclip) | 17 | 17 | 0 | 1 | 16 | 0 | 0 |
| [`l1_geom23_anim::nested`](#l1_geom23_animnested) | 14 | 14 | 0 | 1 | 13 | 0 | 0 |
| [`l1_geom23_anim::driven`](#l1_geom23_animdriven) | 13 | 13 | 0 | 3 | 10 | 0 | 0 |
| [`l1_geom23_anim::bake`](#l1_geom23_animbake) | 8 | 8 | 0 | 0 | 8 | 0 | 0 |
| [`l1_geom23_anim::eval`](#l1_geom23_animeval) | 16 | 16 | 0 | 2 | 14 | 0 | 0 |
| [`l1_geom23_anim::parallel`](#l1_geom23_animparallel) | 4 | 4 | 0 | 1 | 3 | 0 | 0 |
| [`l1_geom23_anim::playback`](#l1_geom23_animplayback) | 10 | 10 | 0 | 1 | 9 | 0 | 0 |

## `l1_geom23_anim::error`

文件：`src/00_base/01_error.rs` · 共 2 条（✅️完成 2 / ❌️骨架 0；类型 2 / 函数 0 / 常量 0 / 再导出 0）

```rust
enum AnimError
```
成员：`CyclicDriven`, `InvalidFrameRate`, `InvalidRange`, `ValueMismatch`, `EmptyCurve`, `InvalidParams`, `Unsupported`
✅️完成 · 动画层的失败。

```rust
type AnimResult<T> = core::result::Result<T, AnimError>
```
✅️完成 · 动画层对外统一返回类型（`00_契约.md` §10-14：`Result` 一名只在契约 `error` 定义一次； 跨 crate 边界经 `From<AnimError> for ContractError` 折叠）。

## `l1_geom23_anim::time`

文件：`src/01_time/01_time.rs` · 共 20 条（✅️完成 20 / ❌️骨架 0；类型 3 / 函数 11 / 常量 5 / 再导出 1）

```rust
pub use geom23_contracts::anim::TimeRange;
```
✅️完成

```rust
struct TimeCode
```
成员：`seconds`
✅️完成 · 时间码：对外统一用秒。  与契约 `anim::TimeRange` 的字段同单位、同精度，跨 crate 直接传 `f64` 也不失真。

```rust
const ZERO: Self = Self { seconds: 0.0 }
```
✅️完成 · 原点。

```rust
TimeCode::new(seconds: f64) -> Self
```
✅️完成 · 由秒构造。

```rust
TimeCode::seconds(self) -> f64
```
✅️完成 · 取秒数。

```rust
TimeCode::offset(self, delta: f64) -> Self
```
✅️完成 · 平移 `delta` 秒。

```rust
struct FrameRate
```
成员：`numerator`, `denominator`
✅️完成 · 有理帧率：`numerator / denominator`（如 `30000 / 1001`）。  契约 `playback::Timeline::fps` 是 `f64`，两者用 [`FrameRate::from_fps`] / [`FrameRate::fps`] 互换；精确比值请直接 [`FrameRate::new`]，别经过 `f64`。

```rust
const FILM_24: Self = Self::new(24, 1)
```
✅️完成 · 24 fps（USD 默认，`00_doc/00_契约.md` §2.5）。

```rust
const PAL_25: Self = Self::new(25, 1)
```
✅️完成 · 25 fps（PAL）。

```rust
const NTSC_2997: Self = Self::new(30_000, 1_001)
```
✅️完成 · 29.97 fps（NTSC，`30000 / 1001`）。

```rust
const NTSC_5994: Self = Self::new(60_000, 1_001)
```
✅️完成 · 59.94 fps（NTSC 双倍，`60000 / 1001`）。

```rust
FrameRate::new(numerator: u32, denominator: u32) -> Self
```
✅️完成 · 按分子分母构造；不做校验，用 [`FrameRate::validate`] 检查。

```rust
FrameRate::validate(self) -> Result<()>
```
✅️完成 · 校验：分子与分母都必须为正。

```rust
FrameRate::fps(self) -> f64
```
✅️完成 · 换算成 `f64` 帧率；非法帧率返回 `0.0`（调用前请 `validate`）。

```rust
FrameRate::from_fps(fps: f64) -> Result<Self>
```
✅️完成 · 从契约侧的 `f64` 帧率还原，精度 1/1000。  例：`29.97` → `2997 / 100`；`24.0` → `24 / 1`。 NTSC 的精确比值（`30000 / 1001`）请直接 [`FrameRate::new`]。

```rust
frame_at(t: TimeCode, fps: FrameRate) -> i64
```
✅️完成 · 秒 → 帧号，取整规则固定为「向下取整加半帧」（`动画.md` §7），避免浮点抖动跳帧。  帧率非法时返回 `0`；需要报错时先 [`FrameRate::validate`]。

```rust
time_at(frame: i64, fps: FrameRate) -> TimeCode
```
✅️完成 · 帧号 → 秒，与 [`frame_at`] 互逆（非整数帧率下也不跳帧）。  先乘分母再除分子（而不是乘 `1/fps`），只要一次舍入，`12` 帧在 24fps 下 精确等于 `0.5s`，烘焙出的关键帧时间不会带浮点毛刺。  帧率非法时返回 [`TimeCode::ZERO`]。

```rust
clamp(t: TimeCode, range: &TimeRange) -> TimeCode
```
✅️完成 · 把时间夹进区间；区间非法（`end < start`）时取起点。

```rust
struct Folded
```
成员：`time`, `loops`, `direction`
✅️完成 · 时间折叠的结果：折回区间后的时刻 + 圈数 + 当前方向。

```rust
fold(t: TimeCode, range: &TimeRange, mode: PlayMode) -> Folded
```
✅️完成 · 求值流程第 1 步（`动画.md` §6）：按播放模式把时间折回区间。  循环模式本身归契约 `playback` 管，这里只借它的 [`PlayMode`] 做纯计算。

## `l1_geom23_anim::keyframe`

文件：`src/02_curve/01_keyframe.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 4 / 函数 12 / 常量 1 / 再导出 0）

```rust
enum KeyValue
```
成员：`Bool`, `Int`, `Float`, `Vec2`, `Vec3`, `Quat`, `Color`
✅️完成 · 一个关键帧上存的值。  `Quat` / `Color` 直接复用契约 `base` 的量（`00_doc/00_契约.md` §10-12 「一个名词一处定义」）：四元数只有 `Quat` 一份、颜色只有 `Color4` 一份。

```rust
KeyValue::kind_name(&self) -> &'static str
```
✅️完成 · 类型名，用于报错与调试。

```rust
KeyValue::is_scalar(&self) -> bool
```
✅️完成 · 是否是标量（缓动对它的手感最直接，`动画.md` §5）。

```rust
KeyValue::to_channel(self) -> Option<ChannelValue>
```
✅️完成 · 换算成契约通道值，交给 render / document / scene3d。  - `Bool` → `Scalar(0.0 / 1.0)`、`Int` → `Scalar`：下游按标量处理最省事； - `Vec2` → `None`：契约没有二维通道，2D 侧请拆成两条标量轨道，或升成 `Vec3` 补 0。

```rust
KeyValue::from_channel(value: ChannelValue) -> Self
```
✅️完成 · 从契约通道值构造；`Scalar` 一律落成 [`KeyValue::Float`]。

```rust
KeyValue::lerp(self, rhs: Self, w: f64) -> Option<Self>
```
✅️完成 · 同类型之间按权重 `w ∈ [0, 1]` 插值；类型不同返回 `None`。  - `Bool` / `Int` 走步进（`w < 0.5` 保持左值），整数不做小数插值； - `Quat` 走最短弧球面插值（`geom23_math::quat3::slerp`）； - `Color` 分量线性插值，保持线性非预乘（契约 §2.3）。

```rust
KeyValue::max_abs_diff(self, rhs: Self) -> f64
```
✅️完成 · 两个值的最大分量绝对差；类型不同返回 [`f64::INFINITY`]。  供 [`crate::bake::reduce`] 判误差、供测试判逐位一致。

```rust
enum KeyInterpolation
```
成员：`Linear`, `Bezier`, `Hold`, `Step`
✅️完成 · 插值方式（`动画.md` §5）。  与 USD 的一一对应：`held` → [`KeyInterpolation::Hold`]、`linear` → [`KeyInterpolation::Linear`]、 `cubic` → [`KeyInterpolation::Bezier`]（USD 的切线在 io 边界换算成 Adobe 风格的 「(时间, 值)」手柄，本 crate 只认手柄）。  [`KeyInterpolation::Step`] 与 [`KeyInterpolation::Hold`] 语义相同（保持左值到下一帧）， 之所以两个都留：`动画.md` §5 的枚举列了四个，Adobe 叫「定格」、USD 叫 `held`、 有的 DCC 叫 `step`；本 crate 按文档原样保留两个名字，做法上走同一条分支。

```rust
KeyInterpolation::is_step(self) -> bool
```
✅️完成 · 是否是「保持左值」的阶跃类插值（`Hold` / `Step`）。

```rust
const STEP: Self = Self::Step
```
✅️完成 · `Step` 的别名常量，写法上更贴近 USD / DCC 的口径。

```rust
enum Easing
```
成员：`None`, `Smooth`, `EaseInCubic`, `EaseOutCubic`, `EaseInOutCubic`, `EaseInOutSine`, `OutBack`
✅️完成 · 缓动：只作用于权重，`Float` 类分量的手感由它决定（`动画.md` §5）。  具体曲线全部取自 `geom23_math::curve`，本 crate 不重复实现缓动公式。

```rust
Easing::apply(self, t: f64) -> f64
```
✅️完成 · 把线性权重 `t ∈ [0, 1]` 映射成缓动后的权重。

```rust
struct Keyframe
```
成员：`time`, `value`, `interpolation`, `easing`, `tangent_in`, `tangent_out`
✅️完成 · 一个关键帧。

```rust
Keyframe::new(time: TimeCode, value: KeyValue) -> Self
```
✅️完成 · 线性关键帧。

```rust
Keyframe::with_interpolation(mut self, interpolation: KeyInterpolation) -> Self
```
✅️完成 · 改插值方式。

```rust
Keyframe::with_easing(mut self, easing: Easing) -> Self
```
✅️完成 · 改缓动。

```rust
Keyframe::with_tangents(mut self, tangent_in: [f64; 2], tangent_out: [f64; 2]) -> Self
```
✅️完成 · 给两侧手柄（相对本关键帧的 `(时间, 值)`）。

## `l1_geom23_anim::curve`

文件：`src/02_curve/02_curve.rs` · 共 15 条（✅️完成 15 / ❌️骨架 0；类型 1 / 函数 14 / 常量 0 / 再导出 0）

```rust
struct AnimCurve
```
✅️完成 · 一条关键帧曲线。  不变量：`keys` 恒按 [`TimeCode`] 升序；同时间的关键帧按插入顺序稳定排列 （后插入的排在后面，求值时取后者，等价于「覆盖」）。

```rust
AnimCurve::new() -> Self
```
✅️完成 · 空曲线。

```rust
AnimCurve::from_keys(keys: Vec<Keyframe>) -> Self
```
✅️完成 · 由关键帧构造：内部稳定排序，调用方不必自己排。

```rust
AnimCurve::keys(&self) -> &[Keyframe]
```
✅️完成 · 全部关键帧，升序。

```rust
AnimCurve::len(&self) -> usize
```
✅️完成 · 关键帧数量。

```rust
AnimCurve::is_empty(&self) -> bool
```
✅️完成 · 是否没有关键帧。

```rust
AnimCurve::time_range(&self) -> Option<TimeRange>
```
✅️完成 · 关键帧覆盖的时间范围；空曲线返回 `None`。

```rust
AnimCurve::insert(&mut self, key: Keyframe) -> usize
```
✅️完成 · 插入一个关键帧，保持升序；返回它最终所在的下标。  与已有时间相同的关键帧会落在已有者之后（后写覆盖）。

```rust
AnimCurve::index_at(&self, t: TimeCode) -> Option<usize>
```
✅️完成 · 按时间查关键帧下标（同一时间取最后一个）。

```rust
AnimCurve::remove(&mut self, index: usize) -> Option<Keyframe>
```
✅️完成 · 删除第 `index` 个关键帧。

```rust
AnimCurve::remove_nearest(&mut self, t: TimeCode) -> Option<Keyframe>
```
✅️完成 · 删除时间最接近 `t` 的关键帧。

```rust
AnimCurve::clear(&mut self)
```
✅️完成 · 清空。

```rust
AnimCurve::evaluate(&self, t: TimeCode) -> Option<KeyValue>
```
✅️完成 · 在 `t` 时刻求值；空曲线返回 `None`，两端之外保持首尾值。  求值规则： 1. 二分定位 `keys[i] <= t < keys[i+1]`； 2. `Hold` → 取 `keys[i]`，`Linear` → 按时间权重插值， `Bezier` → 由手柄决定三次贝塞尔；`Float` 用手柄的「值」通道精确求值， 其余类型只借手柄的「时间」通道重映射权重后线性插值； 3. 非 `Bezier` 时再叠加 [`Easing`](crate::keyframe::Easing)（只改权重，所以对手感的影响是不分类型的）。

```rust
AnimCurve::validate(&self) -> Result<()>
```
✅️完成 · 校验同一曲线的关键帧是否同为一种值类型（`动画.md` §5）。

```rust
sample_linear(times: &[f64], values: &[f64], t: f64) -> f64
```
✅️完成 · 采样表线性插值（先采样、后插值，USD `timeSamples` 口径；帧外夹到端点值）。  - `times` / `values` 按短的一列截断对齐； - 样本为空返回 `0.0`；`t <= 首时刻` 取首值，`t >= 末时刻` 取末值； - 落在两样本之间按线性插值；相邻时刻相等（跨度为 0）取右值。  供舞台旋转关键帧等「等距采样表」直接求值；需要缓动 / 贝塞尔 / 阶跃等曲线语义时用 [`AnimCurve`]。

## `l1_geom23_anim::property`

文件：`src/03_track/01_property.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct PropertyPath(String)
```
✅️完成 · 一条被动画属性的路径。

```rust
PropertyPath::new(path: impl Into<String>) -> Self
```
✅️完成 · 由字符串构造。

```rust
PropertyPath::as_str(&self) -> &str
```
✅️完成 · 取原文。

```rust
PropertyPath::is_empty(&self) -> bool
```
✅️完成 · 是否为空路径（未绑定属性的轨道）。

```rust
PropertyPath::child(&self, name: &str) -> Self
```
✅️完成 · 拼接子路径：父路径尾部的 `/` 会被吃掉，避免出现 `//`。

```rust
PropertyPath::parent(&self) -> Option<Self>
```
✅️完成 · 父路径；顶层或空路径返回 `None`。

```rust
PropertyPath::segments(&self) -> Vec<&str>
```
✅️完成 · 按 `/` 切段，空段（首尾 `/`、重复 `/`）丢掉。  供 2D / 3D 绑定侧按层级理解路径，例如 `/World/Cube.xformOp:translate` → `["World", "Cube.xformOp:translate"]`。 本 crate 仍不解释各段含义。

```rust
PropertyPath::is_under(&self, prefix: &Self) -> bool
```
✅️完成 · 本路径是否位于 `prefix` 之下（`prefix` 自身也算）。  按**段边界**比较，不是裸字符串前缀：`/World/Cube` 不匹配 `/World/CubeX/opacity`。 3D 侧一次绑定节点的全部属性、2D 侧一次绑定图层的全部属性都走这里。

## `l1_geom23_anim::track`

文件：`src/03_track/02_track.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 1 / 函数 7 / 常量 0 / 再导出 0）

```rust
struct AnimTrack
```
成员：`property`, `curve`
✅️完成 · 一条动画轨道。

```rust
AnimTrack::new(property: impl Into<PropertyPath>, curve: AnimCurve) -> Self
```
✅️完成 · 由属性与曲线构造（可编辑轨道）。

```rust
AnimTrack::baked(property: impl Into<PropertyPath>, curve: AnimCurve) -> Self
```
✅️完成 · 由属性与曲线构造一条**只读**轨道（导入、烘焙产物的口径，契约 `TrackSource::editable`）。

```rust
AnimTrack::is_editable(&self) -> bool
```
✅️完成 · 是否可编辑。  与契约 [`TrackSource::editable`] 同义；本体方法叫 `is_editable`， 避免与 trait 方法在方法解析里互相遮蔽。

```rust
AnimTrack::set_editable(&mut self, editable: bool)
```
✅️完成 · 改可编辑标记（例如把烘焙结果解锁成可手调）。

```rust
AnimTrack::value_at(&self, t: TimeCode) -> Option<KeyValue>
```
✅️完成 · 在 `t` 时刻取值；空曲线返回 `None`，区间外保持首尾（`动画.md` §5）。  这是本 crate 内部**唯一**的取数口径（两端保持）； 契约 `TrackSource::sample` 的「区间外 `None`」只在跨 crate 出口处生效。

```rust
AnimTrack::time_range(&self) -> Option<TimeRange>
```
✅️完成 · 本轨道关键帧覆盖的时间范围。

```rust
AnimTrack::is_empty(&self) -> bool
```
✅️完成 · 是否没有任何关键帧。

## `l1_geom23_anim::clip`

文件：`src/04_clip/01_clip.rs` · 共 17 条（✅️完成 17 / ❌️骨架 0；类型 1 / 函数 16 / 常量 0 / 再导出 0）

```rust
struct AnimClip
```
成员：`range`
✅️完成 · 一个动画片段。

```rust
AnimClip::new(range: TimeRange) -> Self
```
✅️完成 · 空片段。

```rust
AnimClip::with_tracks(range: TimeRange, tracks: Vec<AnimTrack>) -> Self
```
✅️完成 · 由轨道集合构造。

```rust
AnimClip::version(&self) -> u64
```
✅️完成 · 数据版本号；任何写操作都会让它变，缓存据此失效。

```rust
AnimClip::touch(&mut self) -> u64
```
✅️完成 · 手动标记一次变更（例如直接改了 `range`）。

```rust
AnimClip::duration(&self) -> f64
```
✅️完成 · 片段时长，秒。

```rust
AnimClip::tracks(&self) -> &[AnimTrack]
```
✅️完成 · 全部轨道。

```rust
AnimClip::len(&self) -> usize
```
✅️完成 · 轨道数量。

```rust
AnimClip::is_empty(&self) -> bool
```
✅️完成 · 是否没有轨道。

```rust
AnimClip::track(&self, property: &PropertyPath) -> Option<&AnimTrack>
```
✅️完成 · 按属性查轨道。

```rust
AnimClip::tracks_under(&self, prefix: &PropertyPath) -> Vec<&AnimTrack>
```
✅️完成 · 按节点 / 图层前缀批量取轨道，顺序同 `tracks()`。  绑定侧用它一次拿走某个节点的全部属性轨道：3D 是 `/World/Cube`， 2D 是 `/Layer/Background`。匹配按段边界（[`PropertyPath::is_under`]）， 所以 `/World/Cube` 不会误配 `/World/CubeX/...`。

```rust
AnimClip::track_mut(&mut self, property: &PropertyPath) -> Option<&mut AnimTrack>
```
✅️完成 · 按属性取可写轨道；**调用即自增版本**（改了内容就必须让缓存失效）。

```rust
AnimClip::insert_track(&mut self, track: AnimTrack)
```
✅️完成 · 插入轨道；同属性已存在时**原地替换**（不改变顺序）并自增版本。

```rust
AnimClip::remove_track(&mut self, property: &PropertyPath) -> Option<AnimTrack>
```
✅️完成 · 按属性删除轨道。

```rust
AnimClip::evaluate(&self, t: TimeCode) -> Vec<(PropertyPath, KeyValue)>
```
✅️完成 · 在 `t` 时刻求值（不带缓存）：先把时间夹进片段范围，再逐轨道取值。  循环 / 往返折叠归 [`crate::eval::Evaluator`] 与契约 `playback`， 这里按 `Once` 口径只夹取，保证同一片段的求值只依赖 `t`（`动画.md` §2）。

```rust
AnimClip::evaluate_into(&self, t: TimeCode, out: &mut Vec<(PropertyPath, KeyValue)>)
```
✅️完成 · [`AnimClip::evaluate`] 的复用缓冲版本。

```rust
AnimClip::validate(&self) -> Result<()>
```
✅️完成 · 校验片段：范围合法、每条曲线内值类型一致（`动画.md` §5 / §13-4）。

## `l1_geom23_anim::nested`

文件：`src/04_clip/02_nested.rs` · 共 14 条（✅️完成 14 / ❌️骨架 0；类型 1 / 函数 13 / 常量 0 / 再导出 0）

```rust
struct NestedClip
```
✅️完成 · 摆在宿主片段时间轴上的一个子片段。

```rust
NestedClip::new(clip: AnimClip) -> Self
```
✅️完成 · 从宿主时间 `0` 开始、原速播放。

```rust
NestedClip::with_offset(mut self, offset: f64) -> Self
```
✅️完成 · 改在宿主上的起始时刻（秒）。

```rust
NestedClip::with_time_scale(mut self, time_scale: f64) -> Self
```
✅️完成 · 改时间伸缩：`2.0` 两倍速、`0.5` 慢放。

```rust
NestedClip::clip(&self) -> &AnimClip
```
✅️完成 · 子片段本体。

```rust
NestedClip::clip_mut(&mut self) -> &mut AnimClip
```
✅️完成 · 子片段本体（可改；改了要自己 [`AnimClip::touch`]，宿主侧不跟踪子片段版本）。

```rust
NestedClip::offset(&self) -> f64
```
✅️完成 · 在宿主上的起始时刻，秒。

```rust
NestedClip::time_scale(&self) -> f64
```
✅️完成 · 时间伸缩（原样返回，可能非法）。

```rust
NestedClip::span(&self) -> TimeRange
```
✅️完成 · 在宿主时间轴上的占用区间。

```rust
NestedClip::contains(&self, host_time: f64) -> bool
```
✅️完成 · 宿主时间 `host_time` 是否落在本子片段的占用区间内（含两端）。

```rust
NestedClip::local_time(&self, host_time: f64) -> Option<f64>
```
✅️完成 · 宿主时间 → 子片段时间；区间外返回 `None`。

```rust
NestedClip::sample(&self, host_time: f64) -> Vec<(PropertyPath, KeyValue)>
```
✅️完成 · 在宿主时间 `host_time` 求子片段的值；区间外返回空表（不出值，不覆盖下层）。

```rust
evaluate_stack( host: Option<&AnimClip>, nested: &[NestedClip], t: TimeCode, ) -> Vec<(PropertyPath, KeyValue)>
```
✅️完成 · 「宿主 + 一串子片段」在 `t` 时刻的合成值：底是宿主，`nested` 依序往上盖。  与 [`crate::bake::bake_nested`] 用的是**同一份**合并口径： 后放的层覆盖同属性；子片段只在 [`NestedClip::span`] 内出值，区间外由下层顶上。 预览 / 拖拽时直接调它，不必先烘焙。

```rust
evaluate_stack_into( host: Option<&AnimClip>, nested: &[NestedClip], t: TimeCode, out: &mut Vec<(PropertyPath, KeyValue)>, )
```
✅️完成 · [`evaluate_stack`] 的复用缓冲版本（逐帧预览 / 烘焙内部用）。

## `l1_geom23_anim::driven`

文件：`src/05_driven/01_driven.rs` · 共 13 条（✅️完成 13 / ❌️骨架 0；类型 3 / 函数 10 / 常量 0 / 再导出 0）

```rust
enum DrivenMap
```
成员：`Identity`, `Scale`, `Offset`, `Remap`, `Custom`
✅️完成 · 驱动关系的映射函数。

```rust
DrivenMap::apply(&self, value: &KeyValue) -> Option<KeyValue>
```
✅️完成 · 按映射算出目标值；类型不匹配返回 `None`（该帧驱动不生效）。

```rust
struct DrivenLink
```
成员：`source`, `target`, `map`
✅️完成 · 一条驱动关系。

```rust
DrivenLink::new(source: impl Into<PropertyPath>, target: impl Into<PropertyPath>) -> Self
```
✅️完成 · 构造一条关系。

```rust
DrivenLink::with_map(mut self, map: DrivenMap) -> Self
```
✅️完成 · 改映射。

```rust
struct DrivenGraph
```
✅️完成 · 驱动关系集合（有向无环图）。

```rust
DrivenGraph::new() -> Self
```
✅️完成 · 空图。

```rust
DrivenGraph::links(&self) -> &[DrivenLink]
```
✅️完成 · 全部关系，按加入顺序。

```rust
DrivenGraph::len(&self) -> usize
```
✅️完成 · 关系数量。

```rust
DrivenGraph::is_empty(&self) -> bool
```
✅️完成 · 是否没有任何关系。

```rust
DrivenGraph::push(&mut self, link: DrivenLink) -> Result<()>
```
✅️完成 · 加入一条关系；加入后若成环，**回滚并报错**（`动画.md` §8）。

```rust
DrivenGraph::order(&self) -> Result<Vec<PropertyPath>>
```
✅️完成 · 拓扑排序：所有属性按「源在前、目标在后」排列。  顺序是确定的：节点按首次出现顺序入列，边按加入顺序松弛， 因此同一份关系集合永远给出同一个顺序（`动画.md` §13-1）。

```rust
DrivenGraph::apply(&self, values: &mut Vec<(PropertyPath, KeyValue)>) -> Result<()>
```
✅️完成 · 按拓扑序把驱动写回值表。  - 目标属性已在表里就改写，不在就追加； - 源属性缺失时跳过该关系（该帧驱动不生效）； - 同一目标有多条关系时，按加入顺序后者覆盖前者。

## `l1_geom23_anim::bake`

文件：`src/06_bake/01_bake.rs` · 共 8 条（✅️完成 8 / ❌️骨架 0；类型 0 / 函数 8 / 常量 0 / 再导出 0）

```rust
bake(clip: &AnimClip, fps: FrameRate, range: Option<TimeRange>) -> Result<AnimClip>
```
✅️完成 · 烘焙：把片段按 `fps` 逐帧展开成关键帧（`动画.md` §9）。  `range` 缺省用片段自己的范围；时间点由 [`time::time_at`] 生成， 所以非整数帧率（29.97 / 59.94）也不会累积漂移。结果关键帧一律 `Linear`。

```rust
bake_layers( layers: &[AnimClip], fps: FrameRate, range: Option<TimeRange>, driven: Option<&DrivenGraph>, ) -> Result<AnimClip>
```
✅️完成 · 多层烘焙：`动画.md` §9 说的「把驱动、嵌套片段展开为逐帧关键帧」。  - `layers` 按**从底到顶**排列，同一属性由靠后的层覆盖（与 2D 图层叠放一致）； - `driven` 给了就在每帧求值后跑一遍驱动，**烘焙结果再求值不需要图**； - 属性集合取各层轨道与驱动输出的并集，顺序按首次出现（底 → 顶），保证确定性； - 结果关键帧一律 `Linear`，范围取 `range` 或首层的范围。

```rust
bake_nested( host: Option<&AnimClip>, nested: &[NestedClip], fps: FrameRate, range: Option<TimeRange>, driven: Option<&DrivenGraph>, ) -> Result<AnimClip>
```
✅️完成 · 嵌套烘焙：把子片段按放置关系展开进宿主（`动画.md` §9「嵌套片段」）。  - `host` 是底层片段（可以没有），`nested` 按**从底到顶**排列，后放的层覆盖前面的； - 覆盖是**按时间**的：子片段只在 [`NestedClip::span`] 内出值，区间之外由下层顶上； - 属性集合 = 宿主轨道 + 各子片段轨道（顺序按首次出现），保证列序逐帧固定； - `driven` 给了就在每帧求值后跑一遍驱动，结果再求值不需要图； - 结果关键帧一律 `Linear`、轨道一律只读；范围取 `range`，缺省用宿主范围， 没宿主时用第一个子片段的占用区间。  某个属性只在「永远没激活」的子片段里出现时，它不会留下任何关键帧，也不会出现在结果里。

```rust
resample(curve: &AnimCurve, fps: FrameRate, range: Option<TimeRange>) -> Result<AnimCurve>
```
✅️完成 · 重采样：把一条曲线按 `fps` 重新取点（`动画.md` §9）。

```rust
resample_clip( clip: &AnimClip, fps: FrameRate, range: Option<TimeRange>, ) -> Result<AnimClip>
```
✅️完成 · 整段片段重采样：每条轨道按 `fps` 重新取点，范围缺省用片段自己的范围。  与 [`resample`] 的区别只是作用对象；轨道原有的只读标记原样保留 （重采样不会把烘焙结果变成可编辑轨道）。

```rust
reduce_clip(clip: &AnimClip, tolerance: f64) -> AnimClip
```
✅️完成 · 整段片段精简：逐轨道跑 [`reduce`]，范围与只读标记原样保留。  这是烘焙后的常规收尾：[`bake`] → [`reduce_clip`]，逐帧关键帧按误差阈值压回曲线。

```rust
reduce(curve: &AnimCurve, tolerance: f64) -> AnimCurve
```
✅️完成 · 精简：在误差阈值内删掉多余关键帧（`动画.md` §9）。  Ramer–Douglas–Peucker：在区间里找误差最大的关键帧，超过 `tolerance` 就保留并把 区间一分为二继续；两端关键帧永远保留。误差按「该关键帧的实际值」与 「两侧保留帧的时间线性插值」之间的最大分量差算（[`KeyValue::max_abs_diff`]）。  用显式栈展开递归，十万关键帧的退化输入也不会把栈打穿；遍历顺序固定， 结果与递归版本逐位一致。  `tolerance` 为负数或非有限值按 `0` 处理（只合并严格共线的点）。

```rust
curve_from_samples(frames: &[f64], values: &[f64], fps: f64) -> Result<AnimCurve>
```
✅️完成 · 帧号采样表 → `AnimCurve`（线性关键帧：帧折成秒 `frame / fps`，值落成 [`KeyValue::Float`]）。  采样表（`frames` 与 `values` 等长，帧号可小数）是美术 / 编辑器常见的导入形态： 第 `i` 个点的时间取 `frames[i] / fps` 秒、值取 `values[i]`；不做缓动烘焙（线性插值即原采样折线）。 `fps` 非正或不是有限数时返回 [`AnimError`]；两张表长度不等也报错（不截断凑合）。

## `l1_geom23_anim::eval`

文件：`src/07_eval/01_eval.rs` · 共 16 条（✅️完成 16 / ❌️骨架 0；类型 2 / 函数 14 / 常量 0 / 再导出 0）

```rust
evaluate(clip: &AnimClip, t: TimeCode) -> Vec<(PropertyPath, KeyValue)>
```
✅️完成 · 不带缓存的求值（`动画.md` §6 的 `evaluate(clip, t)`）。  时间按 `Once` 口径夹进片段范围；需要循环 / 往返折叠时用 [`Evaluator`]。

```rust
struct CacheStats
```
成员：`hits`, `misses`
✅️完成 · 缓存命中计数（性能面板与冒烟测试用；纯观测，不影响求值结果）。

```rust
CacheStats::calls(&self) -> u64
```
✅️完成 · 总调用次数。

```rust
CacheStats::hit_rate(&self) -> f64
```
✅️完成 · 命中率，`[0, 1]`；没有调用过时返回 `0.0`。

```rust
struct Evaluator
```
✅️完成 · 带缓存的求值器。  无状态求值 + 有状态缓存：把 [`Evaluator`] 丢掉再重建，结果逐位相同。

```rust
Evaluator::new() -> Self
```
✅️完成 · 新建（无驱动、`Once` 口径：时间只夹取，不折叠）。  默认取 `Once` 而不是契约 `PlayMode` 的默认 `Loop`：本 crate 只回答 「t 时刻值是多少」，循环是播放层的语义，要循环就用 [`Evaluator::set_mode`] 打开， 这样 [`Evaluator::evaluate`] 与 [`crate::clip::AnimClip::evaluate`] 默认逐位一致。

```rust
Evaluator::with_driven(graph: DrivenGraph) -> Result<Self>
```
✅️完成 · 带驱动关系新建；成环直接拒绝（`动画.md` §8）。

```rust
Evaluator::set_driven(&mut self, graph: Option<DrivenGraph>) -> Result<()>
```
✅️完成 · 换驱动关系（`None` 表示拆掉驱动）；成环返回 [`crate::error::AnimError::CyclicDriven`]。

```rust
Evaluator::driven(&self) -> Option<&DrivenGraph>
```
✅️完成 · 当前驱动关系。

```rust
Evaluator::set_mode(&mut self, mode: PlayMode)
```
✅️完成 · 设置播放模式（只影响时间折叠）。

```rust
Evaluator::mode(&self) -> PlayMode
```
✅️完成 · 当前播放模式。

```rust
Evaluator::invalidate(&mut self)
```
✅️完成 · 丢弃缓存（外部改了数据但没走 [`AnimClip`] 的写入口时用）。

```rust
Evaluator::stats(&self) -> CacheStats
```
✅️完成 · 缓存命中统计（只观测，不影响结果）。

```rust
Evaluator::reset_stats(&mut self)
```
✅️完成 · 清零统计。

```rust
Evaluator::evaluate(&mut self, clip: &AnimClip, t: TimeCode) -> &[(PropertyPath, KeyValue)]
```
✅️完成 · 求值：版本与时间都没变时直接返回上次结果。

```rust
Evaluator::evaluate_into(&self, clip: &AnimClip, t: TimeCode, out: &mut Values)
```
✅️完成 · [`Evaluator::evaluate`] 的复用缓冲版本：跳过缓存，直接算进 `out`。  逐帧烘焙、倒放预览这类「每帧都不同」的场景用它，省掉一次缓存字段比较。

## `l1_geom23_anim::parallel`

文件：`src/07_eval/02_parallel.rs` · 共 4 条（✅️完成 4 / ❌️骨架 0；类型 1 / 函数 3 / 常量 0 / 再导出 0）

```rust
struct TrackEvalJob
```
✅️完成 · 按轨道切分的求值任务。  ```ignore let job = TrackEvalJob::new(&clip, t); let parts = job.split(4);          // 交给工作池 for mut part in parts { part.run(&cancel, &mut |_| {}); } let values = job.values();         // 顺序与串行求值一致 ```

```rust
TrackEvalJob::new(clip: &AnimClip, time: TimeCode) -> Self
```
✅️完成 · 建根任务：覆盖全部轨道。

```rust
TrackEvalJob::values(&self) -> Vec<(PropertyPath, KeyValue)>
```
✅️完成 · 取结果：按槽位顺序压紧，取消时未完成的轨道直接丢弃。  结果与 [`AnimClip::evaluate`] 同序同值（含「空轨道不出条目」的口径）。

```rust
TrackEvalJob::track_count(&self) -> usize
```
✅️完成 · 本次任务负责的轨道数。

## `l1_geom23_anim::playback`

文件：`src/08_playback/01_playback.rs` · 共 10 条（✅️完成 10 / ❌️骨架 0；类型 1 / 函数 9 / 常量 0 / 再导出 0）

```rust
struct PlaybackState
```
✅️完成 · 播放状态机。  与 [`crate::eval::Evaluator`] 的分工：本结构回答「现在播到哪」， 求值器回答「这一刻值是多少」；两者都只认秒，可独立使用。

```rust
PlaybackState::new(timeline: Timeline) -> Self
```
✅️完成 · 由时间轴构造，播放头停在区间起点、暂停、1 倍速、正向。

```rust
PlaybackState::with_range(range: geom23_contracts::anim::TimeRange) -> Self
```
✅️完成 · 只给区间构造：`24 fps`、`Loop`，其余同 [`PlaybackState::new`]。

```rust
PlaybackState::frame_rate(&self) -> FrameRate
```
✅️完成 · 时间轴里的帧率；非法（0 / NaN）时按 24 fps 兜底，吸附不会失败。

```rust
PlaybackState::time_code(&self) -> TimeCode
```
✅️完成 · 当前时刻的时间码。

```rust
PlaybackState::frame(&self) -> i64
```
✅️完成 · 当前帧号（按 [`PlaybackState::frame_rate`] 换算）。

```rust
PlaybackState::at_end(&self) -> bool
```
✅️完成 · 是否已停在区间端点（`Once` 播完、或手动 seek 到端点）。

```rust
PlaybackState::set_speed(&mut self, speed: f64)
```
✅️完成 · 设置倍速；非有限或非正值按 `1.0` 处理（暂停请用 [`Playback::pause`]）。

```rust
PlaybackState::speed(&self) -> f64
```
✅️完成 · 当前倍速。

```rust
loop_frame(seconds: f64, fps: f64, range: (f64, f64)) -> f64
```
✅️完成 · 墙钟秒 → 舞台帧号（帧区间内循环回放）：`seconds × fps` 对 `range = (起帧, 止帧)` 的跨度取模。  舞台帧号 = 起点 + `(seconds × fps) mod 跨度`（负秒数按正向绕回）；`跨度 <= 0`、`fps` 非正或 `seconds` 非有限时停在起点（静态画）。墙钟回放 / 实时预览用它，不碰播放头状态。

