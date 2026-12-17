// USD 符合性待核：未过契约 §21 三闸
//! 是什么：绘制指令表与指令类型。
//! 参数和返回：PaintList（指令 + 字符串池）；PaintCmd 枚举。
//! 一般用法：控件生成指令，由后端消费，不在控件里直接绘制。
//! 用在案例：暂无

use geom23_core::math::color::Color;
use geom23_core::math::rect::Rect;

/// 池内文本区间：`(offset, len)` 指向 [`PaintList::pool`](PaintList) 的字节段。
///
/// 指令里不存 `String` / `&str`：池在 `clear()` 时只清长度，区间只在本帧有效。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSpan {
    /// 起始字节偏移（UTF-8 字符边界）。
    pub offset: usize,
    /// 字节长度。
    pub len: usize,
}

/// 绘制指令。几何与颜色来自布局 / 主题；本层不做排版反推。
#[derive(Clone, Debug, PartialEq)]
pub enum PaintCmd {
    /// 圆角矩形填充。
    Rect {
        rect: Rect,
        color: Color,
        radius: f32,
    },
    /// 圆角矩形边框。
    Border {
        rect: Rect,
        color: Color,
        width: f32,
        radius: f32,
    },
    /// 一行文本：`span` 指向字符串池片段，`size_pt` 为字号 pt。
    Text {
        pos: (f32, f32),
        span: TextSpan,
        size_pt: f32,
        color: Color,
        /// 可用宽度上限；超出由排版层处理，指令层不截断、不换行。
        max_width: f32,
    },
    /// 压入裁剪矩形。
    PushClip(Rect),
    /// 弹出裁剪矩形。
    PopClip,
    /// 投影。
    Shadow {
        rect: Rect,
        color: Color,
        blur: f32,
        offset: (f32, f32),
    },
}

/// 字符串池首帧预留字节数：面板一行约 60–80 字符，五行一屏；预留 512 字节让首帧
/// 不必逐行 realloc。`clear()` 不清容量，第二帧起稳态零分配。
const POOL_INITIAL_CAPACITY: usize = 512;

/// 一帧的绘制指令表 + 文本字符串池。
///
/// 复用方式：每帧 [`clear`](Self::clear) 后重新 push；`cmds` 与 `pool` 的容量都保留，
/// 稳态帧不再分配。池内容只在本帧有效，跨帧保留的指令必须重新落文本。
#[derive(Clone, Debug, Default)]
pub struct PaintList {
    cmds: Vec<PaintCmd>,
    pool: String,
}

impl PaintList {
    /// 建一个空指令表；字符串池按 [`POOL_INITIAL_CAPACITY`] 预留。
    pub fn new() -> Self {
        Self {
            cmds: Vec::new(),
            pool: String::with_capacity(POOL_INITIAL_CAPACITY),
        }
    }

    /// 往池里追加一行文本，生成一条 [`PaintCmd::Text`] 并返回它在池内的区间。
    ///
    /// 收 `&str`：调用方不必为一行读数分配 `String`；内容由池持有，指令只存区间。
    /// 同一行在同一帧内重复出现时，调用方可复用返回的 span，不必重复 push。
    pub fn text(
        &mut self,
        s: &str,
        x: f32,
        y: f32,
        size_pt: f32,
        color: Color,
        max_width: f32,
    ) -> TextSpan {
        let offset = self.pool.len();
        self.pool.push_str(s);
        let span = TextSpan {
            offset,
            len: s.len(),
        };
        self.cmds.push(PaintCmd::Text {
            pos: (x, y),
            span,
            size_pt,
            color,
            max_width,
        });
        span
    }

    /// 追加一条圆角矩形填充指令。
    pub fn rect(&mut self, rect: Rect, color: Color, radius: f32) {
        self.cmds.push(PaintCmd::Rect {
            rect,
            color,
            radius,
        });
    }

    /// 追加一条圆角矩形边框指令。
    pub fn border(&mut self, rect: Rect, color: Color, width: f32, radius: f32) {
        self.cmds.push(PaintCmd::Border {
            rect,
            color,
            width,
            radius,
        });
    }

    /// 压入裁剪矩形。
    pub fn push_clip(&mut self, rect: Rect) {
        self.cmds.push(PaintCmd::PushClip(rect));
    }

    /// 弹出裁剪矩形。
    pub fn pop_clip(&mut self) {
        self.cmds.push(PaintCmd::PopClip);
    }

    /// 追加一条投影指令。
    pub fn shadow(&mut self, rect: Rect, color: Color, blur: f32, offset: (f32, f32)) {
        self.cmds.push(PaintCmd::Shadow {
            rect,
            color,
            blur,
            offset,
        });
    }

    /// 清空本帧指令与池；只清长度，保留两者容量，稳态帧不分配。
    pub fn clear(&mut self) {
        self.cmds.clear();
        self.pool.clear();
    }

    /// 逐条遍历本帧指令。
    pub fn iter(&self) -> impl Iterator<Item = &PaintCmd> {
        self.cmds.iter()
    }

    /// 取出池内片段；越界或落在字符边界外时返回 `None`。
    pub fn span_text(&self, span: TextSpan) -> Option<&str> {
        self.pool.get(span.offset..span.offset + span.len)
    }

    /// 本帧指令条数。
    pub fn len(&self) -> usize {
        self.cmds.len()
    }

    /// 是否没有指令。
    pub fn is_empty(&self) -> bool {
        self.cmds.is_empty()
    }

    /// 池当前容量（字节）；测试与门禁用来检查复用是否成立。
    pub fn pool_capacity(&self) -> usize {
        self.pool.capacity()
    }

    /// 指令表当前容量（条数）。
    pub fn cmd_capacity(&self) -> usize {
        self.cmds.capacity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color::WHITE;

    #[test]
    fn text_push_records_span_in_pool() {
        let mut list = PaintList::new();
        let first = list.text("FPS 60.0", 10.0, 20.0, 12.0, WHITE, 200.0);
        let second = list.text("CPU 25.0%", 10.0, 40.0, 12.0, WHITE, 200.0);

        assert_eq!(list.len(), 2);
        assert_eq!(list.span_text(first), Some("FPS 60.0"));
        assert_eq!(list.span_text(second), Some("CPU 25.0%"));
        // 两段区间不重叠、首尾相接。
        assert_eq!(first.offset + first.len, second.offset);
    }

    #[test]
    fn clear_keeps_pool_and_cmd_capacity() {
        let mut list = PaintList::new();
        // 首帧：五行面板。
        for row in [
            "FPS 60.0",
            "CPU 25.0%",
            "MEM WS 187 MB",
            "GPU N/A",
            "WAIT 3.25",
        ] {
            list.text(row, 10.0, 20.0, 12.0, WHITE, 200.0);
        }
        let pool_cap = list.pool_capacity();
        let cmd_cap = list.cmd_capacity();

        // 第二帧：清空后重 push，容量不该再增长。
        list.clear();
        assert!(list.is_empty());
        for row in [
            "FPS 59.8",
            "CPU 26.1%",
            "MEM WS 188 MB",
            "GPU 30.0%",
            "WAIT 3.20",
        ] {
            list.text(row, 10.0, 20.0, 12.0, WHITE, 200.0);
        }
        assert_eq!(list.pool_capacity(), pool_cap, "池容量复用，不该重新分配");
        assert_eq!(list.cmd_capacity(), cmd_cap, "指令表容量复用，不该重新分配");
        let first = list.iter().next().expect("应有指令");
        match first {
            PaintCmd::Text { span, .. } => {
                assert_eq!(list.span_text(*span), Some("FPS 59.8"));
            }
            other => panic!("首条指令应为 Text，得到 {other:?}"),
        }
    }

    #[test]
    fn empty_list_has_no_commands() {
        let list = PaintList::new();
        assert!(list.is_empty());
        assert_eq!(list.len(), 0);
    }
}
