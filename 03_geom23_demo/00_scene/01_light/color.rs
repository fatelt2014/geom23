// USD 符合性待核：未过契约 §21 三闸
//! 是什么：面板上的**色值输入**（`#RRGGBB`）——一个编辑缓冲 + 一个严格的解析器。
//! 参数和返回：`HexEdit::{sync, parse, commit}`；`parse_hex("#FFFFFF") -> Option<[f32;3]>`。
//! 一般用法：面板每帧 `sync(第几盏, 它现在的颜色)` → 文本框那一行用 `text_for(第几盏, 它现在的颜色)`
//!   出文本（同一盏灯就回缓冲里那份，别每帧重写）→ 用户改了就 `accept(第几盏, 新文本)`，
//!   解析成功才写回 `Lamp::color`。
//! 用在案例：`Lighting::spec` 的颜色行（`Row::Color` / `Row::TextField`）；任何要「输入色值」的地方都可以复用这一份解析。
//!
//! 为什么要有缓冲：文本框每帧都得有个 `&mut String`，而真值是 `Lamp::color` 的三个 f32。
//! 不给它一块缓冲，就只能「每帧从颜色生成字符串」——那样用户打到一半的 `#FF0` 会被
//! 下一帧的 `#8B95FF` 冲掉，永远输不完一个色值。
//!
//! 为什么解析要严格：色值写错却「看起来生效了」（比如悄悄当成黑色），比报错更糟。

/// 面板色值输入框的编辑状态。**只是缓冲**，真值还在 `Lamp::color`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexEdit {
    /// 输入框里的文本（`#RRGGBB`）。
    pub text: String,
    /// 这段文本对应哪一盏灯（换盏就要重新填）。
    lamp: usize,
    /// 上次同步时的颜色（颜色被别处改过——比如拖了 RGB 滑条——也要重新填）。
    rgb: [u8; 3],
}

impl Default for HexEdit {
    /// `lamp` 用 `usize::MAX` 开头：0 是真实存在的下标，用它当「还没同步」就会漏掉
    /// 「第 0 盏正好是纯黑」这一种情况（文本会一直是空的）。
    fn default() -> Self {
        Self {
            text: String::new(),
            lamp: usize::MAX,
            rgb: [0, 0, 0],
        }
    }
}

impl HexEdit {
    /// 对齐到「第 `lamp` 盏、颜色 `color`」。**只在灯换了或颜色变了时才改文本**：
    /// 用户正在打字（文本暂时解析不出色值）的时候不能覆盖他刚敲的字符。
    pub fn sync(&mut self, lamp: usize, color: [f32; 3]) {
        let rgb = rgb8(color);
        if self.lamp != lamp || self.rgb != rgb {
            self.lamp = lamp;
            self.rgb = rgb;
            self.text = to_hex(rgb);
        }
    }

    /// 当前文本解析出的颜色（解析不了就是 `None`：调用方据此决定写不写回、要不要提示）。
    pub fn parse(&self) -> Option<[f32; 3]> {
        parse_hex(&self.text)
    }

    /// 面板那一行该显示的文本：**同一盏灯就用缓冲**（保住用户打到一半的字符），
    /// 换了灯或缓冲还没同步过就现算一份。
    ///
    /// 为什么不是无条件 `to_hex(color)`：那样每帧都把框里的字重写一遍，
    /// 用户敲的 `#FF0` 会被下一帧的 `#8B95FF` 冲掉——永远输不完一个色值。
    /// 为什么不是无条件 `self.text`：换灯那一帧缓冲里还是上一盏的字，会显示错的色值。
    pub fn text_for(&self, lamp: usize, color: [f32; 3]) -> String {
        if self.lamp == lamp {
            self.text.clone()
        } else {
            to_hex(rgb8(color))
        }
    }

    /// 用户改了这个框：记下「第几盏 + 原文」，解析成功才交出颜色（失败保留原文，不猜、不回落）。
    pub fn accept(&mut self, lamp: usize, text: &str) -> Option<[f32; 3]> {
        self.lamp = lamp;
        self.text = text.to_owned();
        self.commit()
    }

    /// 解析成功就顺手记下「现在文本对应这个颜色」，返回颜色供写回。
    pub fn commit(&mut self) -> Option<[f32; 3]> {
        let v = parse_hex(&self.text)?;
        self.rgb = rgb8(v);
        Some(v)
    }
}

/// `0..=1` 的三通道 → 8 bit（面板上的 `Color::rgb` 就是这么量化的，两边必须同一口径）。
pub fn rgb8(color: [f32; 3]) -> [u8; 3] {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [q(color[0]), q(color[1]), q(color[2])]
}

/// 8 bit → `#RRGGBB`（显示用，永远大写、永远带 `#`）。
pub fn to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// 解析色值：接受 `#RRGGBB` / `RRGGBB` / `#RGB`（`#F0A` 展开成 `#FF00AA`，与 CSS 同一条规则）。
/// 大小写不敏感；长度不对或有非十六进制字符就返回 `None`——**不猜、不兜底成黑色**。
pub fn parse_hex(s: &str) -> Option<[f32; 3]> {
    let t = s.trim().trim_start_matches('#');
    let v = match t.len() {
        6 => u32::from_str_radix(t, 16).ok()?,
        3 => {
            let d: Vec<u32> = t.chars().map(|c| c.to_digit(16)).collect::<Option<Vec<_>>>()?;
            // 每位重复一次：`F` → `FF`（`15 × 17 = 255`），这样 `#FFF` 正好是纯白。
            ((d[0] * 17) << 16) | ((d[1] * 17) << 8) | (d[2] * 17)
        }
        _ => return None,
    };
    Some([
        ((v >> 16) & 0xFF) as f32 / 255.0,
        ((v >> 8) & 0xFF) as f32 / 255.0,
        (v & 0xFF) as f32 / 255.0,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_through_the_panel_text() {
        for hex in ["#000000", "#FFFFFF", "#8B95FF", "#FF8000", "#0E0F1C"] {
            let c = parse_hex(hex).expect(hex);
            assert_eq!(to_hex(rgb8(c)), hex, "面板显示与解析必须互逆");
        }
    }

    #[test]
    fn hex_accepts_the_usual_spellings() {
        let white = [1.0, 1.0, 1.0];
        assert_eq!(parse_hex("#FFFFFF"), Some(white));
        assert_eq!(parse_hex("ffffff"), Some(white), "不带 # 也认，大小写不敏感");
        assert_eq!(parse_hex(" #FFF "), Some(white), "三位简写与两侧空白都认");
        let c = parse_hex("#F80").unwrap();
        assert!((c[0] - 1.0).abs() < 1e-6 && (c[2] - 0.0).abs() < 1e-6, "#F80 = 纯红到绿的一半");
    }

    #[test]
    fn hex_rejects_garbage_instead_of_guessing() {
        for bad in ["", "#", "#FFFFF", "#FFFFFFF", "#GGGGGG", "white", "-123456"] {
            assert!(parse_hex(bad).is_none(), "{bad:?} 不该解析成功");
        }
    }

    #[test]
    fn the_buffer_only_refills_when_it_should() {
        let mut edit = HexEdit::default();
        edit.sync(0, [1.0, 1.0, 1.0]);
        assert_eq!(edit.text, "#FFFFFF");
        // 用户敲到一半：解析不出来，但文本不能被下一帧冲掉。
        edit.text = "#FF8".to_owned();
        edit.sync(0, [1.0, 1.0, 1.0]);
        assert_eq!(edit.text, "#FF8", "同灯同色，sync 不许动文本");
        // 换了灯，必须重填。
        edit.sync(1, [0.0, 0.5, 1.0]);
        assert_eq!(edit.text, "#0080FF");
        // 同一盏灯但颜色被滑条改了，也要重填（两个控件是同一份真值的两个入口）。
        edit.sync(1, [1.0, 0.0, 0.0]);
        assert_eq!(edit.text, "#FF0000");
    }
}
