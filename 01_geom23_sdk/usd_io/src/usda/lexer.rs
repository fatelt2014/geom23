// USD 符合性待核：未过契约 §21 三闸
//! `usda` 词法：标识符（含 `:` 命名空间）、字符串、`@asset@`、`<path>`、数字与标点。

use crate::IoError;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tok {
    Ident(String),
    Str(String),
    Asset(String),
    Path(String),
    Num(f64, bool),
    Punct(char),
    Eof,
}

pub(crate) fn lex(src: &str, max_string_bytes: usize) -> Result<Vec<Tok>, IoError> {
    let b: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '#' {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
            continue;
        }
        match c {
            '"' => {
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < b.len() {
                    let d = b[i];
                    i += 1;
                    if d == '\\' && i < b.len() {
                        let e = b[i];
                        i += 1;
                        match e {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            '\\' => s.push('\\'),
                            '"' => s.push('"'),
                            '\'' => s.push('\''),
                            other => s.push(other),
                        }
                        continue;
                    }
                    if d == '"' {
                        closed = true;
                        break;
                    }
                    s.push(d);
                }
                if !closed {
                    return Err(IoError::new("usd.err.syntax.string", "unterminated string literal"));
                }
                if s.len() > max_string_bytes {
                    return Err(IoError::new(
                        "usd.err.security.limit",
                        format!("string exceeds {max_string_bytes} bytes"),
                    ));
                }
                out.push(Tok::Str(s));
            }
            '@' => {
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < b.len() {
                    let d = b[i];
                    i += 1;
                    if d == '@' {
                        if i < b.len() && b[i] == '@' {
                            s.push('@');
                            i += 1;
                            continue;
                        }
                        closed = true;
                        break;
                    }
                    s.push(d);
                }
                if !closed {
                    return Err(IoError::new("usd.err.syntax.asset", "unterminated asset path"));
                }
                if s.len() > max_string_bytes {
                    return Err(IoError::new(
                        "usd.err.security.limit",
                        format!("asset path exceeds {max_string_bytes} bytes"),
                    ));
                }
                out.push(Tok::Asset(s));
            }
            '<' => {
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < b.len() {
                    let d = b[i];
                    i += 1;
                    if d == '>' {
                        closed = true;
                        break;
                    }
                    s.push(d);
                }
                if !closed {
                    return Err(IoError::new("usd.err.syntax.path", "unterminated path literal"));
                }
                out.push(Tok::Path(s.trim().to_string()));
            }
            '(' | ')' | '{' | '}' | '[' | ']' | '=' | ',' | ':' | '.' | ';' => {
                i += 1;
                out.push(Tok::Punct(c));
            }
            _ => {
                let numeric = c.is_ascii_digit()
                    || ((c == '-' || c == '+') && i + 1 < b.len() && (b[i + 1].is_ascii_digit() || b[i + 1] == '.'))
                    || (c == '.' && i + 1 < b.len() && b[i + 1].is_ascii_digit());
                if numeric {
                    let start = i;
                    i += 1;
                    let mut is_int = true;
                    while i < b.len() {
                        let d = b[i];
                        if d.is_ascii_digit() || d == '_' {
                            i += 1;
                        } else if d == '.' {
                            is_int = false;
                            i += 1;
                        } else if d == 'e' || d == 'E' {
                            is_int = false;
                            i += 1;
                            if i < b.len() && (b[i] == '+' || b[i] == '-') {
                                i += 1;
                            }
                        } else {
                            break;
                        }
                    }
                    let raw: String = b[start..i].iter().filter(|&&ch| ch != '_').collect();
                    let n: f64 = raw.parse().map_err(|_| {
                        IoError::new("usd.err.syntax.number", format!("invalid number `{raw}`"))
                    })?;
                    out.push(Tok::Num(n, is_int));
                } else if c.is_alphabetic() || c == '_' {
                    let start = i;
                    i += 1;
                    while i < b.len() {
                        let d = b[i];
                        if d.is_alphanumeric() || d == '_' || d == ':' {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    out.push(Tok::Ident(b[start..i].iter().collect()));
                } else {
                    return Err(IoError::new(
                        "usd.err.syntax.char",
                        format!("unexpected character `{c}`"),
                    ));
                }
            }
        }
    }
    out.push(Tok::Eof);
    Ok(out)
}
