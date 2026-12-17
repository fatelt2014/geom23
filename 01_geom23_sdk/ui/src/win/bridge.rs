// USD 符合性待核：未过契约 §21 三闸
//! 是什么：egui 隔离层的边界契约。
//! 参数和返回：只用本 crate 的类型做转换入口，不出现任何 egui 类型。
//! 一般用法：新增转换时先在这里加中立类型。
//! 用在案例：所有 Windows 案例

/// 一帧的输入。由 `input_bridge` 填好，`backend` 消费。
#[derive(Debug, Clone)]
pub struct FrameInput {
    /// 逻辑点为单位的内容区尺寸。
    pub screen_size: [f32; 2],
    /// 物理像素 / 逻辑点。
    pub pixels_per_point: f32,
    /// 单调时钟，秒。
    pub time: f64,
    /// 窗口是否有键盘焦点。为假时 backend 不会把按键送进 egui。
    pub focused: bool,
    pub events: Vec<InputEvent>,
}

impl FrameInput {
    pub fn new(screen_size: [f32; 2], pixels_per_point: f32, time: f64) -> Self {
        Self {
            screen_size,
            pixels_per_point,
            time,
            focused: true,
            events: Vec::new(),
        }
    }
}

impl Default for FrameInput {
    fn default() -> Self {
        Self::new([1280.0, 720.0], 1.0, 0.0)
    }
}

/// 输入事件。**带顺序**：同一帧内 A 按下又抬起必须能区分，不能合并。
#[derive(Debug, Clone)]
pub enum InputEvent {
    PointerMoved {
        x: f32,
        y: f32,
    },
    PointerButton {
        x: f32,
        y: f32,
        button: PointerButton,
        pressed: bool,
        modifiers: Modifiers,
    },
    Wheel {
        dx: f32,
        dy: f32,
        /// 为真表示单位是「行」，需要乘行高；为假表示已经是逻辑点。
        lines: bool,
        modifiers: Modifiers,
    },
    /// 已经过输入法处理的文本，一次可含多个字符。
    Text(String),
    Key {
        key: Key,
        pressed: bool,
        repeat: bool,
        modifiers: Modifiers,
    },
    PointerGone,
    /// 指针捕获被别处抢走（`WM_CAPTURECHANGED` 一类）。
    ///
    /// 语义是「所有按键都当已抬起」：不这么处理，滑块与拖拽会「粘住」——
    /// 用户松手了，界面还在拖。它和 [`InputEvent::PointerGone`] 不是一回事：
    /// 前者是「指针离开了窗口」，后者是「按住这件事本身作废了」。
    PointerCancel,
    Zoom(f32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        shift: false,
        ctrl: false,
        alt: false,
        super_key: false,
    };
}

/// 本项目的逻辑键。缺的键走 `Unknown`，**不丢弃、不 panic**。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Named(NamedKey),
    Unknown(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedKey {
    Escape,
    Enter,
    Tab,
    Backspace,
    Delete,
    Space,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    /// `F(n)`，`n` 取 1..=12。
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Extra1,
    Extra2,
}

/// 纹理 id。`user` 为真表示应用自己上传的图，为假表示 egui 的字体图集。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextureId {
    pub user: bool,
    pub value: u64,
}

/// 一个可绘制的三角网格。
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    /// 裁剪矩形 `[min_x, min_y, max_x, max_y]`，逻辑点。
    pub clip: [f32; 4],
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub texture: TextureId,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    /// 预乘 alpha 的 sRGB，`0xAARRGGBB`。
    pub color: u32,
}

#[derive(Debug, Clone)]
pub struct TextureUpload {
    pub id: TextureId,
    pub size: [u32; 2],
    /// `None` 表示整张替换；`Some` 表示从该偏移开始的部分更新。
    pub offset: Option<[u32; 2]>,
    /// RGBA8，预乘 alpha。
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorShape {
    #[default]
    Default,
    PointingHand,
    Text,
    ResizeHorizontal,
    ResizeVertical,
    Grab,
    Grabbing,
    Crosshair,
    NotAllowed,
    Hidden,
}

/// 一帧的绘制结果。`render` 只认这个结构，不认识 egui。
#[derive(Debug, Clone, Default)]
pub struct FrameOutput {
    pub meshes: Vec<Mesh>,
    /// 画之前必须按顺序上传。
    pub textures: Vec<TextureUpload>,
    /// 画完之后才允许释放。
    pub freed_textures: Vec<TextureId>,
    pub cursor: CursorShape,
    /// 本帧是否有内容变化导致的动画请求（决定是否立刻再要一帧）。
    pub repaint_requested: bool,
}
