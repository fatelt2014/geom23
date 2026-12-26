//! `geom23_ui`：界面层（内核层 `l2_`，设计见 `l2_geom23_ui/ui.md`）。
//!
//! # 定位
//!
//! **以 ArkUI 为准**，负责组件树、布局、状态、事件和手势，输出每帧的绘制列表。
//! 只回答「界面上有哪些组件、放在哪、状态变了怎么响应」：**不负责**上屏
//! （属 `geom23_render`）、不含业务（属 product 侧的编辑器）、不做文本排版算法
//! （属 `geom23_text`）、不做软键盘本身（属 `geom23_platform`）。
//!
//! # 依据（`ui.md` §2）
//!
//! | 内容 | 依据 | 本层落点 |
//! | --- | --- | --- |
//! | 组件体系、布局、状态、手势 | ArkUI | [`tree`] [`flow`] [`measure`] [`place`] [`state`] [`recognize`] |
//! | 文字排版 | `geom23_text` | [`measure`] 只经契约 `text::TextMeasure` 取尺寸，不碰字形 |
//! | 状态过渡动画 | `geom23_anim` | [`transition`] 用 `keyframe::Easing`，不重复实现缓动公式 |
//! | 界面合成 | `geom23_image` | [`image_source`] 保管句柄像素，[`op`] 的图片项只带句柄 |
//! | 输入、窗口、字体 | `geom23_platform` | [`dispatch`] [`focus`] 只吃契约事件形状 |
//!
//! # 目录（`ui.md` §5 的八个模块 + 通用组件）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误与几何量（`Size` / `SizeConstraint` / `Insets`） | [`error`] [`geom`] |
//! | `01_component` | 组件树、通用属性、生命周期 | [`id`] [`attr`] [`lifecycle`] [`tree`] |
//! | `02_state` | 六种状态、刷新调度、应用级共享 | [`state`] [`dirty`] [`storage`] |
//! | `03_layout` | 主轴与交叉轴口径、测量、排布 | [`flow`] [`measure`] [`place`] |
//! | `04_event` | 指针 / 键盘下发、焦点 | [`dispatch`] [`focus`] |
//! | `05_gesture` | 点击 / 长按 / 拖动等识别与仲裁 | [`recognize`] [`arbitrate`] |
//! | `06_draw` | 绘制列表、录制、图片句柄像素表、对接契约 `LayerContent` | [`op`] [`display_list`] [`record`] [`image_source`] |
//! | `07_animation` | 过渡与补间 | [`transition`] [`tween`] |
//! | `08_list` | 长列表懒加载 | [`lazy`] |
//! | `09_widget` | 通用组件：Text / Button / Image / TextInput / Scroll / List / Grid | [`text`] [`button`] [`image`] [`text_input`] [`scroll`] [`list`] [`grid`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，序号即 `ui.md` §5 的模块顺序；`lib.rs` 用 `#[path]`
//! 把物理路径与对外模块名解耦（与 `l0_geom23_contracts`、`l1_geom23_text` 一致）。
//! 数据模型的单向引用只有两处：`01_component` 的节点带一份 `03_layout` 的
//! [`flow::LayoutSpec`] 与 `06_draw` 的 [`op::ImageRef`]（组件要知道怎么摆、图从哪来），
//! 反向没有引用，不构成循环。
//!
//! # 骨架状态（2026-12-25，对应 `ui.md` §16 的五期）
//!
//! | 期 | 模块 | 状态 |
//! | --- | --- | --- |
//! | 一 | [`tree`] [`state`] [`dirty`] [`flow`] [`measure`] [`place`] | 组件增删、六种状态、刷新合并、Row / Column / Stack 测量与排布已落地；Flex / Grid / List / Scroll 暂按 Column / Stack 兜底 |
//! | 二 | [`op`] [`display_list`] [`record`] [`image_source`] | 绘制列表、录制（背景 / 边框 / 圆角 / 文字 / 图片 / 裁剪 / 效果）已落地；[`image_source::ImageStore`] 保管图片句柄的像素来源与固有尺寸，[`measure`] 可按句柄量图 |
//! | 三 | [`dispatch`] [`focus`] [`recognize`] [`arbitrate`] | 指针与键盘下发、声明序焦点链、Tap / LongPress / Pan 与三种仲裁关系已落地；Swipe / Pinch 未接通 |
//! | 四 | [`transition`] [`tween`] [`lazy`] | 过渡口径与补间求值、十万条懒加载区间已落地；位移动画的真正驱动待 kernel `AnimTick` |
//! | 五 | [`text_input`] [`focus`] | 描述符与「拿到焦点请求软键盘」的判据已落地；**软键盘与 IME 对接未开始**（需 `geom23_platform` 的 `ime` 先就绪） |
//!
//! 未接通的入口一律在文件顶部写明归属与期次并返回 [`error::UiError::Unsupported`]，
//! **禁止静默降级**（`00_doc/00_契约.md` §7 口径）。
//!
//! # 交接提醒（缺 API / 缺契约的地方，都在对应文件顶部留了块）
//!
//! 1. `ui.md` §12 列 `geom23_num`，workspace 里**不存在**；`geom23_math` 本层无调用点
//!    （布局只有加减、取大与对齐），两者都不挂空依赖，等真正要用时再加。
//! 2. 契约 `text::TextMeasure::measure` 只给「推进量 + 首行 ascent + 末行 descent」，
//!    多行总高与逐行行盒要等契约补入口；[`measure`] 现在按 `ascent + descent` 折算，
//!    并把行数与行高塞进 [`measure::NodeMeasurer`] 的注释里写明折算口径。
//! 3. `Scroll` / `List` / `Flex` / `Grid` 的测量与排布在骨架期分别按 `Column` / `Stack`
//!    兜底（文件顶部 TODO 逐条写明差异），二期按 ArkUI 规则补齐。
//! 4. 事件只做「子组件优先 + 逐级向父冒泡」，ArkUI 的手势抢占（`PointerKind::Cancel`）与
//!    契约 `input_capture` 的捕获 / 模态还没接线，要和 `l3_geom23_ui_scene` 的仲裁一起做。
//! 5. 位移动画默认开启（`ui.md` §10）目前只有 [`transition::Transition::displaced`] 一处口径，
//!    真正驱动要等 kernel 的 `AnimTick` 阶段把 [`tween::Tween`] 逐帧求值。

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;
#[path = "00_base/02_geom.rs"]
pub mod geom;

#[path = "01_component/01_id.rs"]
pub mod id;
#[path = "01_component/02_attr.rs"]
pub mod attr;
#[path = "01_component/03_lifecycle.rs"]
pub mod lifecycle;
#[path = "01_component/04_tree.rs"]
pub mod tree;

#[path = "02_state/01_state.rs"]
pub mod state;
#[path = "02_state/02_dirty.rs"]
pub mod dirty;
#[path = "02_state/03_storage.rs"]
pub mod storage;

#[path = "03_layout/01_flow.rs"]
pub mod flow;
#[path = "03_layout/02_measure.rs"]
pub mod measure;
#[path = "03_layout/03_place.rs"]
pub mod place;

#[path = "04_event/01_dispatch.rs"]
pub mod dispatch;
#[path = "04_event/02_focus.rs"]
pub mod focus;

#[path = "05_gesture/01_recognize.rs"]
pub mod recognize;
#[path = "05_gesture/02_arbitrate.rs"]
pub mod arbitrate;

#[path = "06_draw/01_op.rs"]
pub mod op;
#[path = "06_draw/02_list.rs"]
pub mod display_list;
#[path = "06_draw/03_record.rs"]
pub mod record;
#[path = "06_draw/04_image_source.rs"]
pub mod image_source;

#[path = "07_animation/01_transition.rs"]
pub mod transition;
#[path = "07_animation/02_tween.rs"]
pub mod tween;

#[path = "08_list/01_lazy.rs"]
pub mod lazy;

#[path = "09_widget/01_text.rs"]
pub mod text;
#[path = "09_widget/02_button.rs"]
pub mod button;
#[path = "09_widget/03_image.rs"]
pub mod image;
#[path = "09_widget/04_text_input.rs"]
pub mod text_input;
#[path = "09_widget/05_scroll.rs"]
pub mod scroll;
#[path = "09_widget/06_list.rs"]
pub mod list;
#[path = "09_widget/07_grid.rs"]
pub mod grid;

#[path = "10_frame/01_stage.rs"]
pub mod stage;
#[path = "11_theme/01_antd.rs"]
pub mod antd;
