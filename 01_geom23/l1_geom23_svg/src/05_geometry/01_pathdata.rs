//! `d` 路径数据解析（`svg.md` §4 `geometry`、§6.2）。
//!
//! 覆盖全部指令 `M L H V C S Q T A Z`，大小写区分绝对/相对；隐式重复按标准展开
//! （`M` 后续的多余坐标对变成 `L`，`m` 变成 `l`）。宽容处理多余空白、逗号与指数记法，
//! 弧线命令的两个标志位允许不带分隔符（`a1 1 0 011 1`）。
//!
//! 这里只产出**命令序列**，相对坐标转绝对、`S`/`T` 反射、弧线转贝塞尔都在
//! [`crate::path`] 里做；这样命令层能原样回写（后续增量编辑要用）。

use crate::error::{Result, SvgError};
use crate::syntax::scan_number;

/// 路径指令的种类（大小写由 [`PathCommand::absolute`] 表示）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    /// 起笔。
    MoveTo,
    /// 直线。
    LineTo,
    /// 水平直线。
    HorizontalTo,
    /// 竖直直线。
    VerticalTo,
    /// 三次贝塞尔。
    CubicTo,
    /// 平滑三次贝塞尔。
    SmoothCubicTo,
    /// 二次贝塞尔。
    QuadTo,
    /// 平滑二次贝塞尔。
    SmoothQuadTo,
    /// 椭圆弧。
    ArcTo,
    /// 闭合。
    Close,
}

impl CommandKind {
    /// 该指令的参数个数。
    pub fn arity(self) -> usize {
        match self {
            Self::MoveTo | Self::LineTo | Self::SmoothQuadTo => 2,
            Self::HorizontalTo | Self::VerticalTo => 1,
            Self::CubicTo => 6,
            Self::SmoothCubicTo | Self::QuadTo => 4,
            Self::ArcTo => 7,
            Self::Close => 0,
        }
    }
}

/// 一条路径命令。
#[derive(Clone, Debug, PartialEq)]
pub struct PathCommand {
    /// 指令种类。
    pub kind: CommandKind,
    /// 是否绝对坐标（大写为绝对）。
    pub absolute: bool,
    /// 参数，按指令顺序展开（弧线为 `rx ry rotation large-arc sweep x y`）。
    pub args: Vec<f64>,
}

impl PathCommand {
    /// 取第 `index` 个参数（调用方保证下标合法）。
    pub fn arg(&self, index: usize) -> f64 {
        self.args[index]
    }
}

/// 解析 `d` 属性。
pub fn parse_d(text: &str) -> Result<Vec<PathCommand>> {
    let mut lexer = Lexer::new(text);
    let mut commands = Vec::new();
    let mut current: Option<(CommandKind, bool)> = None;
    loop {
        lexer.skip_separators();
        if lexer.peek().is_none() {
            break;
        }
        let (kind, absolute) = match lexer.peek() {
            Some(letter) if letter.is_ascii_alphabetic() => {
                lexer.advance(1);
                let parsed = from_letter(letter)
                    .ok_or_else(|| d_error(text, lexer.pos, &format!("未知指令 `{letter}`")))?;
                current = Some(parsed);
                parsed
            }
            _ => {
                let Some((previous, absolute)) = current else {
                    return Err(d_error(text, lexer.pos, "第一条指令必须是 M 或 m"));
                };
                let kind = match previous {
                    CommandKind::MoveTo => CommandKind::LineTo,
                    CommandKind::Close => {
                        return Err(d_error(text, lexer.pos, "Z 之后必须给新指令"));
                    }
                    other => other,
                };
                (kind, absolute)
            }
        };

        if kind == CommandKind::Close {
            commands.push(PathCommand {
                kind,
                absolute: true,
                args: Vec::new(),
            });
            continue;
        }

        let mut args = Vec::with_capacity(kind.arity());
        for index in 0..kind.arity() {
            let value = if kind == CommandKind::ArcTo && (index == 3 || index == 4) {
                let flag = lexer
                    .take_flag()
                    .ok_or_else(|| d_error(text, lexer.pos, "弧线标志位必须是 0 或 1"))?;
                if flag {
                    1.0
                } else {
                    0.0
                }
            } else {
                lexer
                    .take_number()
                    .ok_or_else(|| d_error(text, lexer.pos, "参数不足"))?
            };
            args.push(value);
        }
        commands.push(PathCommand {
            kind,
            absolute,
            args,
        });
    }
    Ok(commands)
}

fn from_letter(letter: char) -> Option<(CommandKind, bool)> {
    let kind = match letter.to_ascii_lowercase() {
        'm' => CommandKind::MoveTo,
        'l' => CommandKind::LineTo,
        'h' => CommandKind::HorizontalTo,
        'v' => CommandKind::VerticalTo,
        'c' => CommandKind::CubicTo,
        's' => CommandKind::SmoothCubicTo,
        'q' => CommandKind::QuadTo,
        't' => CommandKind::SmoothQuadTo,
        'a' => CommandKind::ArcTo,
        'z' => CommandKind::Close,
        _ => return None,
    };
    Some((kind, letter.is_ascii_uppercase()))
}

/// 出错时把字节偏移写进提示：`d` 数据是单个属性值，没有独立行列。
fn d_error(text: &str, pos: usize, message: &str) -> SvgError {
    let _ = text;
    SvgError::invalid("d", format!("第 {pos} 字节：{message}"))
}

/// `d` 的极简词法器：只认分隔符、数字与标志位。
struct Lexer<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn advance(&mut self, bytes: usize) {
        self.pos += bytes;
    }

    fn skip_separators(&mut self) {
        while let Some(ch) = self.peek() {
            if ch.is_whitespace() || ch == ',' {
                self.advance(ch.len_utf8());
            } else {
                break;
            }
        }
    }

    fn take_number(&mut self) -> Option<f64> {
        self.skip_separators();
        let rest = &self.text[self.pos..];
        let (value, tail) = scan_number(rest)?;
        self.pos += rest.len() - tail.len();
        Some(value)
    }

    fn take_flag(&mut self) -> Option<bool> {
        self.skip_separators();
        match self.peek() {
            Some('0') => {
                self.advance(1);
                Some(false)
            }
            Some('1') => {
                self.advance(1);
                Some(true)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_absolute_and_relative_commands() {
        let commands = parse_d("M10 20 L30,40 h5 v-5").unwrap();
        assert_eq!(commands.len(), 4);
        assert_eq!(commands[0].kind, CommandKind::MoveTo);
        assert!(commands[0].absolute);
        assert_eq!(commands[1].args, vec![30.0, 40.0]);
        assert_eq!(commands[2].kind, CommandKind::HorizontalTo);
        assert!(!commands[2].absolute);
    }

    #[test]
    fn implicit_repeat_after_moveto_becomes_lineto() {
        let commands = parse_d("M0 0 10 10 20 20").unwrap();
        assert_eq!(
            commands.iter().map(|c| c.kind).collect::<Vec<_>>(),
            vec![
                CommandKind::MoveTo,
                CommandKind::LineTo,
                CommandKind::LineTo
            ]
        );
        assert!(commands[1].absolute);
    }

    #[test]
    fn relative_moveto_keeps_relative_repeat() {
        let commands = parse_d("m1 2 3 4").unwrap();
        assert_eq!(commands[1].kind, CommandKind::LineTo);
        assert!(!commands[1].absolute);
    }

    #[test]
    fn arc_flags_may_touch_numbers() {
        let commands = parse_d("M0 0 a50 50 0 01100 0").unwrap();
        assert_eq!(commands[1].kind, CommandKind::ArcTo);
        assert_eq!(commands[1].args[3], 0.0);
        assert_eq!(commands[1].args[4], 1.0);
        assert_eq!(commands[1].args[5], 100.0);
        assert_eq!(commands[1].args[6], 0.0);
    }

    #[test]
    fn rejects_unknown_letter_and_missing_args() {
        assert!(parse_d("M0 0 X1 1").is_err());
        assert!(parse_d("M0 0 C1 2 3").is_err());
        assert!(parse_d("10 10").is_err());
    }
}
