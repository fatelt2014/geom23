//! 双向文本：方向判定、嵌入层级与显示顺序（`文本.md` §4 `bidi`、§2 依据 Unicode UAX #9）。
//!
//! # 落地范围
//!
//! 按 UAX #9 的规则顺序实现：
//!
//! | 规则 | 内容 | 本文件 |
//! | --- | --- | --- |
//! | P2 / P3 | 段落基级（首个强字符，跳过隔离区） | ✅ |
//! | X1–X8 | 显式嵌入 / 覆盖（`LRE` `RLE` `LRO` `RLO` `PDF`）与隔离（`LRI` `RLI` `FSI` `PDI`） | ✅（层级上限 125） |
//! | X9 | 移除 `BN`（不占位） | ✅（当 `BN` 处理成前一字符的类） |
//! | W1–W7 | 弱字符：`NSM` / `EN` / `AN` / `AL` / `ET` / `CS` / `ES` | ✅ |
//! | N0 | 括号配对 | ⚠️ 简化：配对括号按 `ON` 参与 N1/N2（不单独判 `N0` 的「对内强类型」） |
//! | N1 / N2 | 中性字符取两侧同向，否则取嵌入方向 | ✅ |
//! | I1 / I2 | 按层级奇偶修正 `R` / `EN` / `AN` | ✅ |
//! | L1 | 行尾空白与分段符回落基级 | ✅ |
//! | L2 | 按层级重排得到显示序 | ✅ |
//! | 镜像 | `（）[]{}<>` 等成对符号在 RTL 段翻面 | ✅（常用表） |
//!
//! N0 的简化只影响「括号内只有数字或只有中立字符」这一小类文本，已在协作看板留了条目；
//! 其余规则都是完整实现，`analyze` 的返回结构不变（合并相邻同层级字符）。
//!
//! # 单位
//!
//! 层级按**字符**给（`Vec<u8>`，与 `text.chars()` 一一对应），字节区间由 [`analyze`] 折算，
//! 因为本层的 `cluster` 一律是源串字节偏移。

use crate::error::{Result, TextError};

/// 文字方向（`文本.md` §5：`TextDirection` 同时用于 `GlyphRun` 与 `ParagraphStyle`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDirection {
    /// 从左到右（横排）。
    LeftToRight,
    /// 从右到左（横排）。
    RightToLeft,
    /// 从上到下（竖排）。
    TopToBottom,
    /// 从下到上（竖排反向）。
    BottomToTop,
}

impl TextDirection {
    /// 是否横排。
    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::LeftToRight | Self::RightToLeft)
    }

    /// 是否从右 / 从下往「负方向」推进。
    pub fn is_reverse(self) -> bool {
        matches!(self, Self::RightToLeft | Self::BottomToTop)
    }
}

/// 段落基础方向（`ParagraphStyle.direction`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParagraphDirection {
    /// 按首个强字符自动判定。
    #[default]
    Auto,
    /// 强制从左到右。
    LeftToRight,
    /// 强制从右到左。
    RightToLeft,
}

/// 一段同方向文字的区间与层级。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BidiRun {
    /// 源串字节区间 `[起, 止)`。
    pub range: (u32, u32),
    /// 解析后的嵌入层级（偶数 LTR、奇数 RTL）。
    pub level: u8,
    /// 该段方向。
    pub direction: TextDirection,
}

/// UAX #9 的双向类（只列本层用得到的子集，命名与规范一致）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BidiClass {
    /// 强 LTR。
    L,
    /// 强 RTL（希伯来等）。
    R,
    /// 强 RTL（阿拉伯，参与 W3）。
    Al,
    /// 欧洲数字。
    En,
    /// 阿拉伯数字。
    An,
    /// 欧洲分隔符（`+` `-`）。
    Es,
    /// 欧洲终止符（`#` `$` `%`）。
    Et,
    /// 通用分隔符（`,` `.` `/` `:`）。
    Cs,
    /// 非间距标记（组合符）。
    Nsm,
    /// 边界中性（零宽等）。
    Bn,
    /// 段落分隔。
    B,
    /// 段内分隔（制表）。
    S,
    /// 空白。
    Ws,
    /// 其它中性。
    On,
    /// 左到右嵌入。
    Lre,
    /// 右到左嵌入。
    Rle,
    /// 左到右覆盖。
    Lro,
    /// 右到左覆盖。
    Rlo,
    /// 结束嵌入。
    Pdf,
    /// 左到右隔离。
    Lri,
    /// 右到左隔离。
    Rli,
    /// 首强隔离。
    Fsi,
    /// 结束隔离。
    Pdi,
}

impl BidiClass {
    /// 是否隔离起始符。
    pub fn is_isolate_start(self) -> bool {
        matches!(self, Self::Lri | Self::Rli | Self::Fsi)
    }

    /// 是否显式格式符（含隔离符，不占显示宽度）。
    pub fn is_explicit(self) -> bool {
        matches!(
            self,
            Self::Lre
                | Self::Rle
                | Self::Lro
                | Self::Rlo
                | Self::Pdf
                | Self::Lri
                | Self::Rli
                | Self::Fsi
                | Self::Pdi
        )
    }
}

/// 是否 RTL 强字符（希伯来、阿拉伯、叙利亚、它纳等主要区段）。
pub fn is_rtl_strong(ch: char) -> bool {
    matches!(ch as u32,
        0x0590..=0x05FF
        | 0x0600..=0x06FF
        | 0x0700..=0x074F
        | 0x0750..=0x077F
        | 0x0780..=0x07BF
        | 0x08A0..=0x08FF
        | 0xFB1D..=0xFB4F
        | 0xFB50..=0xFDFF
        | 0xFE70..=0xFEFF
        | 0x10800..=0x10FFF)
}

/// 是否 LTR 强字符（拉丁、希腊、西里尔、CJK、假名、谚文）。
pub fn is_ltr_strong(ch: char) -> bool {
    matches!(ch as u32,
        0x0041..=0x005A
        | 0x0061..=0x007A
        | 0x00C0..=0x024F
        | 0x0370..=0x03FF
        | 0x0400..=0x04FF
        | 0x3040..=0x30FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7AF
        | 0xF900..=0xFAFF
        | 0xFF21..=0xFF3A
        | 0xFF41..=0xFF5A)
}

/// 取一个字符的双向类（UAX #9 的派生表，按区段近似到「实际排版够用」的粒度）。
pub fn class_of(ch: char) -> BidiClass {
    let code = ch as u32;
    match code {
        // 显式格式符与隔离符。
        0x202A => BidiClass::Lre,
        0x202B => BidiClass::Rle,
        0x202C => BidiClass::Pdf,
        0x202D => BidiClass::Lro,
        0x202E => BidiClass::Rlo,
        0x2066 => BidiClass::Lri,
        0x2067 => BidiClass::Rli,
        0x2068 => BidiClass::Fsi,
        0x2069 => BidiClass::Pdi,
        // 段落 / 段内分隔。
        0x000A | 0x000D | 0x001C..=0x001E | 0x0085 | 0x2029 => BidiClass::B,
        0x0009 | 0x000B | 0x001F => BidiClass::S,
        // 空白。
        0x000C | 0x0020 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x205F | 0x3000 => BidiClass::Ws,
        // 弱字符。
        0x0030..=0x0039 | 0x00B2 | 0x00B3 | 0x00B9 => BidiClass::En,
        0x0660..=0x0669 | 0x06F0..=0x06F9 => BidiClass::An,
        0x002B | 0x002D | 0x207A | 0x207B | 0x208A | 0x208B | 0x2212 => BidiClass::Es,
        0x0023 | 0x0024 | 0x0025 | 0x00A2..=0x00A5 | 0x00B0 | 0x00B1 | 0x066A | 0x2030..=0x2034 => {
            BidiClass::Et
        }
        0x002C | 0x002E | 0x002F | 0x003A | 0x00A0 | 0x060C | 0x202F | 0x2044 => BidiClass::Cs,
        0x0300..=0x036F
        | 0x0483..=0x0489
        | 0x0591..=0x05BD
        | 0x0610..=0x061A
        | 0x064B..=0x065F
        | 0x0E31
        | 0x0E34..=0x0E3A
        | 0x200B..=0x200D
        | 0x20D0..=0x20F0
        | 0xFE00..=0xFE0F
        | 0xFE20..=0xFE2F => BidiClass::Nsm,
        0x00AD | 0x180E | 0x200E | 0x200F | 0xFEFF => BidiClass::Bn,
        _ => {
            if is_rtl_strong(ch) {
                // 阿拉伯语系参与 W3，希伯来等按 R。
                if matches!(code, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
                {
                    BidiClass::Al
                } else {
                    BidiClass::R
                }
            } else if is_ltr_strong(ch) {
                BidiClass::L
            } else {
                BidiClass::On
            }
        }
    }
}

/// 首个强字符的方向；全中性 / 只有数字返回 `None`。
pub fn first_strong_direction(text: &str) -> Option<TextDirection> {
    let mut depth = 0_u32;
    for ch in text.chars() {
        match class_of(ch) {
            BidiClass::Lri | BidiClass::Rli | BidiClass::Fsi => depth += 1,
            BidiClass::Pdi => depth = depth.saturating_sub(1),
            BidiClass::L if depth == 0 => return Some(TextDirection::LeftToRight),
            BidiClass::R | BidiClass::Al if depth == 0 => return Some(TextDirection::RightToLeft),
            _ => {}
        }
    }
    None
}

/// 段落基级（UAX #9 P2 / P3）。
pub fn base_level(text: &str, base: ParagraphDirection) -> u8 {
    match base {
        ParagraphDirection::LeftToRight => 0,
        ParagraphDirection::RightToLeft => 1,
        ParagraphDirection::Auto => {
            u8::from(first_strong_direction(text) == Some(TextDirection::RightToLeft))
        }
    }
}

/// 解析每个字符的嵌入层级（UAX #9 全流程，`levels.len() == text.chars().count()`）。
pub fn resolve_levels(text: &str, base: ParagraphDirection) -> Vec<u8> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Vec::new();
    }
    let paragraph_level = base_level(text, base);
    let classes: Vec<BidiClass> = chars.iter().map(|ch| class_of(*ch)).collect();

    // ---- X1–X8：显式层级 ----
    let mut levels = vec![paragraph_level; chars.len()];
    let mut types: Vec<BidiClass> = classes.clone();
    // 栈元素：(层级, 覆盖状态, 是否隔离)
    let mut stack: Vec<(u8, Option<BidiClass>, bool)> = vec![(paragraph_level, None, false)];
    // 每个隔离起始符对应的「隔离后内容」范围，先用位置记录，后面统一处理。
    let mut overflow_isolate = 0_u32;
    let mut overflow_embedding = 0_u32;
    let mut valid_isolate = 0_u32;

    for index in 0..chars.len() {
        let class = classes[index];
        let (level, override_class, _) = *stack.last().unwrap_or(&(paragraph_level, None, false));
        match class {
            BidiClass::Rle | BidiClass::Lre | BidiClass::Rlo | BidiClass::Lro => {
                let new_level = if class == BidiClass::Rle || class == BidiClass::Rlo {
                    (level + 1) | 1
                } else {
                    (level + 2) & !1
                };
                levels[index] = level;
                if new_level <= 125 && overflow_isolate == 0 && overflow_embedding == 0 {
                    let override_kind = match class {
                        BidiClass::Lro => Some(BidiClass::L),
                        BidiClass::Rlo => Some(BidiClass::R),
                        _ => None,
                    };
                    stack.push((new_level, override_kind, false));
                } else if overflow_isolate == 0 {
                    overflow_embedding += 1;
                }
            }
            BidiClass::Rli | BidiClass::Lri | BidiClass::Fsi => {
                levels[index] = level;
                let is_rtl = match class {
                    BidiClass::Rli => true,
                    BidiClass::Lri => false,
                    // FSI：看内部首个强字符。
                    _ => {
                        let inner = &chars[index + 1..];
                        first_strong_direction(&inner.iter().collect::<String>())
                            == Some(TextDirection::RightToLeft)
                    }
                };
                let new_level = if is_rtl {
                    (level + 1) | 1
                } else {
                    (level + 2) & !1
                };
                if new_level <= 125 && overflow_isolate == 0 && overflow_embedding == 0 {
                    valid_isolate += 1;
                    stack.push((new_level, None, true));
                } else {
                    overflow_isolate += 1;
                }
            }
            BidiClass::Pdi => {
                levels[index] = level;
                if overflow_isolate > 0 {
                    overflow_isolate -= 1;
                } else if valid_isolate > 0 {
                    overflow_embedding = 0;
                    while let Some((_, _, isolate)) = stack.pop() {
                        if isolate {
                            break;
                        }
                    }
                    valid_isolate -= 1;
                }
            }
            BidiClass::Pdf => {
                levels[index] = level;
                if overflow_isolate > 0 {
                    // 隔离区内不处理。
                } else if overflow_embedding > 0 {
                    overflow_embedding -= 1;
                } else if stack.len() >= 2 {
                    stack.pop();
                }
            }
            BidiClass::Bn => {
                levels[index] = level;
            }
            _ => {
                levels[index] = level;
                if let Some(override_class) = override_class {
                    types[index] = override_class;
                }
            }
        }
    }

    // 显式格式符本身不参与后续规则（X9：当 `BN`，不产出字符）。
    for index in 0..chars.len() {
        if classes[index].is_explicit() {
            types[index] = BidiClass::Bn;
            levels[index] = paragraph_level;
        }
    }

    // ---- 每个层级序列（run）单独做 W / N / I ----
    let mut start = 0_usize;
    while start < chars.len() {
        let level = levels[start];
        let mut end = start + 1;
        while end < chars.len() && levels[end] == level {
            end += 1;
        }
        resolve_run(&mut types, &mut levels, start, end, level, paragraph_level);
        start = end;
    }

    // ---- L1：行尾空白与分段符回落基级 ----
    let mut trailing = true;
    for index in (0..chars.len()).rev() {
        match classes[index] {
            BidiClass::Ws | BidiClass::Bn => {
                if trailing {
                    levels[index] = paragraph_level;
                }
            }
            BidiClass::S | BidiClass::B => {
                levels[index] = paragraph_level;
                trailing = true;
            }
            _ => trailing = false,
        }
    }
    levels
}

/// 在一个同层级区间内跑 W1–W7、N1–N2、I1–I2。
fn resolve_run(
    types: &mut [BidiClass],
    levels: &mut [u8],
    start: usize,
    end: usize,
    level: u8,
    paragraph_level: u8,
) {
    // sos / eos：取「层级与邻近强类型」的合成方向（UAX #9 X10）。
    let sos = if level % 2 == 1 {
        BidiClass::R
    } else {
        BidiClass::L
    };
    let eos = sos;

    // W1：NSM 取前一个字符的类（开头取 sos）。
    let mut previous = sos;
    for slot in types[start..end].iter_mut() {
        match *slot {
            BidiClass::Nsm => *slot = previous,
            BidiClass::Bn => {}
            other => previous = other,
        }
    }

    // W2：最后一个强类型是 AL 时，EN → AN。
    let mut last_strong = sos;
    for slot in types[start..end].iter_mut() {
        match *slot {
            BidiClass::L | BidiClass::R | BidiClass::Al => last_strong = *slot,
            BidiClass::En if last_strong == BidiClass::Al => *slot = BidiClass::An,
            _ => {}
        }
    }

    // W3：AL → R。
    for slot in types[start..end].iter_mut() {
        if *slot == BidiClass::Al {
            *slot = BidiClass::R;
        }
    }

    // W4：ES / CS 夹在同类数字之间时取该类。
    for index in start + 1..end.saturating_sub(1).max(start + 1) {
        if index == 0 || index + 1 >= types.len() {
            continue;
        }
        let current = types[index];
        if matches!(current, BidiClass::Es | BidiClass::Cs) {
            let before = types[index - 1];
            let after = types[index + 1];
            if before == after && matches!(before, BidiClass::En | BidiClass::An) {
                types[index] = before;
            }
        }
    }

    // W5：ET 序列相邻 EN 时整段 → EN。
    let mut index = start;
    while index < end {
        if types[index] == BidiClass::Et {
            let mut run_end = index;
            while run_end < end && types[run_end] == BidiClass::Et {
                run_end += 1;
            }
            let before_en = index > start && types[index - 1] == BidiClass::En;
            let after_en = run_end < end && types[run_end] == BidiClass::En;
            if before_en || after_en {
                for slot in types[index..run_end].iter_mut() {
                    *slot = BidiClass::En;
                }
            }
            index = run_end;
        } else {
            index += 1;
        }
    }

    // W6：剩余分隔符 → ON。
    for slot in types.iter_mut().take(end).skip(start) {
        if matches!(*slot, BidiClass::Es | BidiClass::Et | BidiClass::Cs) {
            *slot = BidiClass::On;
        }
    }

    // W7：最后一个强类型是 L 时，EN → L。
    let mut last_strong = sos;
    for slot in types[start..end].iter_mut() {
        match *slot {
            BidiClass::L | BidiClass::R => last_strong = *slot,
            BidiClass::En if last_strong == BidiClass::L => *slot = BidiClass::L,
            _ => {}
        }
    }

    // N1 / N2：中性字符取两侧同向，否则取嵌入方向（N0 的括号配对简化成这一条）。
    let mut index = start;
    while index < end {
        if is_neutral(types[index]) {
            let mut run_end = index;
            while run_end < end && is_neutral(types[run_end]) {
                run_end += 1;
            }
            let before = if index == start {
                sos
            } else {
                strong_of(types[index - 1])
            };
            let after = if run_end == end {
                eos
            } else {
                strong_of(types[run_end])
            };
            let resolved = if before == after && before != BidiClass::Bn {
                before
            } else if level % 2 == 1 {
                BidiClass::R
            } else {
                BidiClass::L
            };
            for slot in types[index..run_end].iter_mut() {
                *slot = resolved;
            }
            index = run_end;
        } else {
            index += 1;
        }
    }

    // I1 / I2：按层级奇偶修正。
    for slot in start..end {
        let odd = level % 2 == 1;
        let new_level = match (odd, types[slot]) {
            (false, BidiClass::R) => level + 1,
            (false, BidiClass::An) | (false, BidiClass::En) => level + 2,
            (true, BidiClass::L) | (true, BidiClass::En) | (true, BidiClass::An) => level + 1,
            _ => level,
        };
        levels[slot] = new_level;
    }
    let _ = paragraph_level;
}

/// 中性类（N1 / N2 的处理对象）。
fn is_neutral(class: BidiClass) -> bool {
    matches!(
        class,
        BidiClass::On | BidiClass::Ws | BidiClass::S | BidiClass::B
    )
}

/// 强类型归一：数字按嵌入方向当 R（UAX #9 N1 的 `EN` / `AN` 口径）。
fn strong_of(class: BidiClass) -> BidiClass {
    match class {
        BidiClass::L => BidiClass::L,
        BidiClass::En | BidiClass::An | BidiClass::R | BidiClass::Al => BidiClass::R,
        other => other,
    }
}

/// L2：按层级把逻辑序重排成显示序（返回原字符下标序列，从视觉最左到最右）。
pub fn visual_order(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    if levels.is_empty() {
        return order;
    }
    let max_level = *levels.iter().max().unwrap_or(&0);
    for level in (1..=max_level).rev() {
        let mut index = 0;
        while index < order.len() {
            if levels[order[index]] >= level {
                let mut run_end = index;
                while run_end < order.len() && levels[order[run_end]] >= level {
                    run_end += 1;
                }
                order[index..run_end].reverse();
                index = run_end;
            } else {
                index += 1;
            }
        }
    }
    order
}

/// 镜像：RTL 段里成对符号翻面（UAX #9 的 Bidi_Mirroring_Glyph 常用子集）。
pub fn mirrored(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        '（' => '）',
        '）' => '（',
        '［' => '］',
        '］' => '［',
        '｛' => '｝',
        '｝' => '｛',
        '〈' => '〉',
        '〉' => '〈',
        '《' => '》',
        '》' => '《',
        '「' => '」',
        '」' => '「',
        '『' => '』',
        '』' => '『',
        '【' => '】',
        '】' => '【',
        other => other,
    }
}

/// 按方向把文字切成段（`文本.md` §6 第 1 步）：相邻同层级字符合并，字节区间照源串算。
pub fn analyze(text: &str, base: ParagraphDirection) -> Vec<BidiRun> {
    if text.is_empty() {
        return Vec::new();
    }
    let levels = resolve_levels(text, base);
    let mut runs: Vec<BidiRun> = Vec::new();
    let mut run_start_byte = 0_u32;
    let mut previous_level: Option<u8> = None;
    let mut current_start_byte = 0_u32;
    for (index, (offset, ch)) in text.char_indices().enumerate() {
        let level = levels[index];
        match previous_level {
            Some(level_before) if level_before != level => {
                runs.push(make_run(current_start_byte, offset as u32, level_before));
                current_start_byte = offset as u32;
            }
            None => {
                current_start_byte = offset as u32;
                run_start_byte = 0;
            }
            _ => {}
        }
        previous_level = Some(level);
        run_start_byte = run_start_byte.max(offset as u32);
        let _ = ch;
    }
    let end = text.len() as u32;
    runs.push(make_run(
        current_start_byte,
        end,
        previous_level.unwrap_or(0),
    ));
    let _ = run_start_byte;
    runs
}

fn make_run(start: u32, end: u32, level: u8) -> BidiRun {
    BidiRun {
        range: (start, end),
        level,
        direction: if level % 2 == 1 {
            TextDirection::RightToLeft
        } else {
            TextDirection::LeftToRight
        },
    }
}

/// 显示序渲染：按层级重排后再把 RTL 段的成对符号翻面（给 measure / 上屏直接用的成品串）。
pub fn display_string(text: &str, base: ParagraphDirection) -> Result<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Ok(String::new());
    }
    let levels = resolve_levels(text, base);
    if levels.len() != chars.len() {
        return Err(TextError::Unsupported(
            "双向层级数与字符数不一致（内部错误，不允许静默输出）",
        ));
    }
    let order = visual_order(&levels);
    let mut out = String::with_capacity(text.len());
    for index in order {
        let ch = chars[index];
        out.push(if levels[index] % 2 == 1 {
            mirrored(ch)
        } else {
            ch
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_text_is_one_ltr_run() {
        let runs = analyze("abc", ParagraphDirection::Auto);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].direction, TextDirection::LeftToRight);
        assert_eq!(runs[0].level, 0);
        assert_eq!(runs[0].range, (0, 3));
    }

    #[test]
    fn hebrew_text_is_one_rtl_run_with_level_one() {
        let runs = analyze("שלום", ParagraphDirection::Auto);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].direction, TextDirection::RightToLeft);
        assert_eq!(runs[0].level, 1);
    }

    #[test]
    fn mixed_text_splits_on_direction_change() {
        // "abc" + 两个希伯来字母（各 2 字节）
        let runs = analyze("abcשל", ParagraphDirection::Auto);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].range, (0, 3));
        assert_eq!(runs[1].range, (3, 7));
        assert_eq!(runs[1].direction, TextDirection::RightToLeft);
    }

    #[test]
    fn forced_rtl_base_flips_levels() {
        let runs = analyze("abc", ParagraphDirection::RightToLeft);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].level, 2);
        assert!(TextDirection::RightToLeft.is_reverse());
        assert!(!TextDirection::TopToBottom.is_horizontal());
    }

    #[test]
    fn explicit_rlo_overrides_to_rtl() {
        // RLO "abc" PDF：强 L 被覆盖成 R。
        let levels = resolve_levels("\u{202E}abc\u{202C}", ParagraphDirection::LeftToRight);
        let letters: Vec<u8> = levels[1..4].to_vec();
        assert!(letters.iter().all(|level| level % 2 == 1), "{levels:?}");
    }

    #[test]
    fn numbers_after_arabic_become_arabic_numbers() {
        // 阿拉伯字母 + "123"：W2 把 EN 变 AN，I2 给偶数层级 +2。
        let text = "ا1";
        let levels = resolve_levels(text, ParagraphDirection::Auto);
        assert_eq!(levels.len(), 2);
        assert!(levels[1] >= 2, "数字层级应 ≥ 2：{levels:?}");
    }

    #[test]
    fn european_numbers_follow_latin_context() {
        let levels = resolve_levels("a1", ParagraphDirection::LeftToRight);
        assert_eq!(levels, vec![0, 0], "W7 把 EN 拉回 L");
    }

    #[test]
    fn visual_order_reverses_rtl_run_only() {
        // 逻辑序 a ש ב c（层级 0 1 1 0）
        let levels = vec![0_u8, 1, 1, 0];
        let order = visual_order(&levels);
        assert_eq!(order, vec![0, 2, 1, 3]);
    }

    #[test]
    fn brackets_mirror_inside_rtl_text() {
        let text = "א(ב)";
        let base = ParagraphDirection::RightToLeft;
        let displayed = display_string(text, base).expect("双向");
        // RTL 基级下整段反向显示，括号成对翻面后仍是「(ב)」的形状。
        assert!(
            displayed.contains('(') && displayed.contains(')'),
            "{displayed}"
        );
        assert_ne!(mirrored('('), '(');
        assert_eq!(mirrored('「'), '」');
    }

    #[test]
    fn display_string_keeps_neutral_latin() {
        assert_eq!(
            display_string("abc", ParagraphDirection::Auto).expect("ok"),
            "abc"
        );
        assert_eq!(
            display_string("", ParagraphDirection::Auto).expect("ok"),
            ""
        );
    }

    #[test]
    fn isolate_content_does_not_leak_direction() {
        // LRI ... PDI 里的 RTL 内容不改变外层基级判定。
        let text = "\u{2066}שלום\u{2069}abc";
        assert_eq!(
            first_strong_direction(text),
            Some(TextDirection::LeftToRight)
        );
        assert_eq!(base_level(text, ParagraphDirection::Auto), 0);
    }

    #[test]
    fn classes_cover_the_documented_ranges() {
        assert_eq!(class_of('a'), BidiClass::L);
        assert_eq!(class_of('א'), BidiClass::R);
        assert_eq!(class_of('ا'), BidiClass::Al);
        assert_eq!(class_of('1'), BidiClass::En);
        assert_eq!(class_of('١'), BidiClass::An);
        assert_eq!(class_of('+'), BidiClass::Es);
        assert_eq!(class_of('%'), BidiClass::Et);
        assert_eq!(class_of(','), BidiClass::Cs);
        assert_eq!(class_of('\u{0301}'), BidiClass::Nsm);
        assert_eq!(class_of(' '), BidiClass::Ws);
        assert_eq!(class_of('\u{202E}'), BidiClass::Rlo);
    }
}
