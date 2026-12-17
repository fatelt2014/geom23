// USD 符合性待核：未过契约 §21 三闸
//! `usda` 递归下降解析：层元数据、prim（def/over/class）、属性（常量 / timeSamples / connect / 元数据）。

use super::ast::{Layer, Prim, Prop, Val};
use super::lexer::{lex, Tok};
use crate::IoError;
use geom23_usd::Limits;

struct P {
    toks: Vec<Tok>,
    i: usize,
    max_prims: usize,
    max_props: usize,
    max_array: usize,
    prims: usize,
}

impl P {
    fn peek(&self) -> &Tok {
        self.toks.get(self.i).unwrap_or(&Tok::Eof)
    }

    fn peek_at(&self, n: usize) -> &Tok {
        self.toks.get(self.i + n).unwrap_or(&Tok::Eof)
    }

    fn bump(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.i < self.toks.len() {
            self.i += 1;
        }
        t
    }

    fn eat_punct(&mut self, c: char) -> bool {
        if matches!(self.peek(), Tok::Punct(x) if *x == c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, c: char) -> Result<(), IoError> {
        if self.eat_punct(c) {
            Ok(())
        } else {
            Err(IoError::new(
                "usd.err.syntax.punct",
                format!("expected `{c}`, found {:?}", self.peek()),
            ))
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<String, IoError> {
        match self.bump() {
            Tok::Ident(s) => Ok(s),
            other => Err(IoError::new(
                "usd.err.syntax.ident",
                format!("expected {what}, found {other:?}"),
            )),
        }
    }

    fn parse_meta_list(&mut self) -> Result<Vec<(String, Val)>, IoError> {
        let mut out = Vec::new();
        if !self.eat_punct('(') {
            return Ok(out);
        }
        loop {
            if self.eat_punct(')') {
                break;
            }
            if matches!(self.peek(), Tok::Eof) {
                return Err(IoError::new("usd.err.syntax.meta", "unterminated metadata list"));
            }
            // prepend / append / delete / add 前缀（列表合并算子），这里不需要区分。
            if let Tok::Ident(s) = self.peek() {
                if matches!(s.as_str(), "prepend" | "append" | "delete" | "add" | "reorder") {
                    self.i += 1;
                }
            }
            let key = match self.bump() {
                Tok::Ident(s) => s,
                Tok::Str(s) => s,
                Tok::Punct(',') => continue,
                other => {
                    return Err(IoError::new(
                        "usd.err.syntax.meta",
                        format!("expected metadata key, found {other:?}"),
                    ));
                }
            };
            self.expect_punct('=')?;
            let val = self.parse_value(0)?;
            out.push((key, val));
            let _ = self.eat_punct(',');
        }
        Ok(out)
    }

    fn parse_value(&mut self, depth: u32) -> Result<Val, IoError> {
        if depth > 64 {
            return Err(IoError::new("usd.err.security.limit", "value nesting too deep"));
        }
        match self.bump() {
            Tok::Str(s) => Ok(Val::Str(s)),
            Tok::Asset(s) => Ok(Val::Asset(s)),
            Tok::Path(s) => Ok(Val::Path(s)),
            Tok::Num(n, is_int) => {
                if !n.is_finite() {
                    return Err(IoError::new(
                        "usd.err.security.value",
                        "non-finite number literal is not allowed",
                    ));
                }
                Ok(Val::Num(n, is_int))
            }
            Tok::Ident(s) => match s.as_str() {
                "true" => Ok(Val::Bool(true)),
                "false" => Ok(Val::Bool(false)),
                _ => Ok(Val::Token(s)),
            },
            Tok::Punct('(') => {
                let mut items = Vec::new();
                loop {
                    if self.eat_punct(')') {
                        break;
                    }
                    if matches!(self.peek(), Tok::Eof) {
                        return Err(IoError::new("usd.err.syntax.tuple", "unterminated tuple"));
                    }
                    items.push(self.parse_value(depth + 1)?);
                    let _ = self.eat_punct(',');
                }
                Ok(Val::Tuple(items))
            }
            Tok::Punct('[') => {
                let mut items = Vec::new();
                loop {
                    if self.eat_punct(']') {
                        break;
                    }
                    if matches!(self.peek(), Tok::Eof) {
                        return Err(IoError::new("usd.err.syntax.array", "unterminated array"));
                    }
                    if items.len() >= self.max_array {
                        return Err(IoError::new(
                            "usd.err.security.limit",
                            format!("array exceeds {} elements", self.max_array),
                        ));
                    }
                    items.push(self.parse_value(depth + 1)?);
                    let _ = self.eat_punct(',');
                }
                Ok(Val::Array(items))
            }
            Tok::Punct('{') => {
                let mut entries = Vec::new();
                loop {
                    if self.eat_punct('}') {
                        break;
                    }
                    if matches!(self.peek(), Tok::Eof) {
                        return Err(IoError::new("usd.err.syntax.dict", "unterminated dict"));
                    }
                    if self.eat_punct(',') {
                        continue;
                    }
                    // OpenUSD usda 字典条目是「类型 键 = 值」（如 `float occlusionStrength = 1`）；
                    // 旧写法 `"键": 值` 也兼容保留。
                    let (key, typed) = match (self.peek().clone(), self.peek_at(1).clone()) {
                        (Tok::Ident(ty), Tok::Ident(key))
                            if matches!(self.peek_at(2), Tok::Punct('=')) =>
                        {
                            let _ = ty;
                            (key, true)
                        }
                        (Tok::Ident(key), Tok::Punct(':')) | (Tok::Ident(key), Tok::Punct('=')) => {
                            (key, false)
                        }
                        (Tok::Str(key), Tok::Punct(':')) | (Tok::Str(key), Tok::Punct('=')) => {
                            (key, false)
                        }
                        (Tok::Num(n, _), Tok::Punct(':')) | (Tok::Num(n, _), Tok::Punct('=')) => {
                            (format!("{n}"), false)
                        }
                        (other, _) => {
                            return Err(IoError::new(
                                "usd.err.syntax.dict",
                                format!("expected dict key, found {other:?}"),
                            ));
                        }
                    };
                    if typed {
                        // 吃掉类型名和键名，再吃 `=`。
                        self.i += 2;
                        self.expect_punct('=')?;
                    } else {
                        self.i += 1;
                        self.expect_punct(':').or_else(|_| self.expect_punct('='))?;
                    }
                    let v = self.parse_value(depth + 1)?;
                    entries.push((key, v));
                    let _ = self.eat_punct(',');
                }
                Ok(Val::Dict(entries))
            }
            Tok::Punct(';') => self.parse_value(depth),
            other => Err(IoError::new(
                "usd.err.syntax.value",
                format!("unexpected token in value: {other:?}"),
            )),
        }
    }

    fn parse_prim(&mut self) -> Result<Prim, IoError> {
        self.prims += 1;
        if self.prims > self.max_prims {
            return Err(IoError::new(
                "usd.err.security.limit",
                format!("prim count exceeds {}", self.max_prims),
            ));
        }
        let spec = self.expect_ident("prim spec")?;
        if !matches!(spec.as_str(), "def" | "over" | "class") {
            return Err(IoError::new(
                "usd.err.syntax.spec",
                format!("unexpected prim keyword `{spec}`"),
            ));
        }
        let type_name = if matches!(self.peek(), Tok::Str(_)) {
            None
        } else {
            Some(self.expect_ident("prim type name")?)
        };
        let name = match self.bump() {
            Tok::Str(s) => s,
            other => {
                return Err(IoError::new(
                    "usd.err.syntax.prim",
                    format!("expected prim name string, found {other:?}"),
                ));
            }
        };
        let meta = if matches!(self.peek(), Tok::Punct('(')) {
            self.parse_meta_list()?
        } else {
            Vec::new()
        };
        self.expect_punct('{')?;
        let mut props = Vec::new();
        let mut children = Vec::new();
        loop {
            match self.peek() {
                Tok::Punct('}') => {
                    self.i += 1;
                    break;
                }
                Tok::Eof => {
                    return Err(IoError::new("usd.err.syntax.prim", "unterminated prim body"));
                }
                Tok::Ident(s)
                    if matches!(s.as_str(), "def" | "over" | "class") =>
                {
                    children.push(self.parse_prim()?);
                }
                Tok::Ident(s) if s == "variantSet" => {
                    // variantSet "name" = { ... } —— 变体展开由组合层处理，这里读不了就跳过整块。
                    self.i += 1;
                    let _ = self.bump();
                    self.expect_punct('=')?;
                    self.skip_balanced('{', '}')?;
                }
                Tok::Punct(';') => {
                    self.i += 1;
                }
                _ => {
                    if props.len() >= self.max_props {
                        return Err(IoError::new(
                            "usd.err.security.limit",
                            format!("properties per prim exceed {}", self.max_props),
                        ));
                    }
                    props.push(self.parse_prop()?);
                }
            }
        }
        Ok(Prim {
            spec,
            type_name,
            name,
            meta,
            props,
            children,
            line: 0,
        })
    }

    fn skip_balanced(&mut self, open: char, close: char) -> Result<(), IoError> {
        self.expect_punct(open)?;
        let mut depth = 1usize;
        while depth > 0 {
            match self.bump() {
                Tok::Punct(c) if c == open => depth += 1,
                Tok::Punct(c) if c == close => depth -= 1,
                Tok::Eof => {
                    return Err(IoError::new("usd.err.syntax.brace", "unbalanced braces"));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn parse_prop(&mut self) -> Result<Prop, IoError> {
        loop {
            match self.peek() {
                Tok::Ident(s) if matches!(s.as_str(), "custom" | "uniform" | "varying") => {
                    self.i += 1;
                }
                Tok::Punct(';') => {
                    self.i += 1;
                }
                _ => break,
            }
        }
        if let Tok::Ident(s) = self.peek() {
            if s == "rel" {
                self.i += 1;
                let mut name = self.expect_ident("relationship name")?;
                // 兼容 `material:binding.connect` 之类写法
                while self.eat_punct('.') {
                    let suf = self.expect_ident("suffix")?;
                    name.push('.');
                    name.push_str(&suf);
                }
                self.expect_punct('=')?;
                let value = match self.peek() {
                    Tok::Punct('[') | Tok::Punct('(') => self.parse_value(0)?,
                    _ => self.parse_value(0)?,
                };
                let meta = if matches!(self.peek(), Tok::Punct('(')) {
                    self.parse_meta_list()?
                } else {
                    Vec::new()
                };
                return Ok(Prop {
                    name,
                    type_name: None,
                    is_rel: true,
                    value: Some(value),
                    samples: None,
                    meta,
                    line: 0,
                });
            }
        }

        // 判断「裸属性名」（`inputs:foo.connect = ...`）还是「类型 属性名」。
        let first = self.expect_ident("property or type name")?;
        let mut type_name: Option<String> = None;
        let mut name;
        if matches!(self.peek(), Tok::Punct('.')) {
            name = first;
        } else {
            let mut ty = first;
            if matches!(self.peek(), Tok::Punct('['))
                && matches!(self.peek_at(1), Tok::Punct(']'))
            {
                self.i += 2;
                ty.push_str("[]");
            }
            type_name = Some(ty);
            name = self.expect_ident("property name")?;
        }
        let mut time_samples = false;
        let mut connect = false;
        while self.eat_punct('.') {
            let suf = self.expect_ident("property suffix")?;
            match suf.as_str() {
                "timeSamples" => time_samples = true,
                "connect" => connect = true,
                _ => {
                    name.push('.');
                    name.push_str(&suf);
                }
            }
        }
        let mut value = None;
        let mut samples = None;
        // USDA 允许只声明不赋值（如 `token outputs:surface`、`float outputs:r`）。
        let has_eq = self.eat_punct('=');
        if has_eq && time_samples {
            self.expect_punct('{')?;
            let mut list: Vec<(f64, Val)> = Vec::new();
            loop {
                if self.eat_punct('}') {
                    break;
                }
                if matches!(self.peek(), Tok::Eof) {
                    return Err(IoError::new("usd.err.syntax.samples", "unterminated timeSamples"));
                }
                let t = match self.bump() {
                    Tok::Num(t, _) => t,
                    Tok::Punct(',') => continue,
                    other => {
                        return Err(IoError::new(
                            "usd.err.syntax.samples",
                            format!("expected time code, found {other:?}"),
                        ));
                    }
                };
                self.expect_punct(':')?;
                let v = self.parse_value(0)?;
                if !t.is_finite() {
                    return Err(IoError::new(
                        "usd.err.security.value",
                        "non-finite time code in timeSamples",
                    ));
                }
                list.push((t, v));
                let _ = self.eat_punct(',');
            }
            samples = Some(list);
        } else if has_eq {
            value = Some(self.parse_value(0)?);
        }
        if connect {
            name.push_str(".connect");
        }
        let meta = if matches!(self.peek(), Tok::Punct('(')) {
            self.parse_meta_list()?
        } else {
            Vec::new()
        };
        Ok(Prop {
            name,
            type_name,
            is_rel: false,
            value,
            samples,
            meta,
            line: 0,
        })
    }
}

/// 解析整份 `usda` 文本为语法树；安全上限来自 `limits`。
pub(crate) fn parse_layer(src: &str, limits: &Limits) -> Result<Layer, IoError> {
    if src.len() as u64 > limits.file_bytes {
        return Err(IoError::new(
            "usd.err.security.limit",
            format!("file exceeds {} bytes", limits.file_bytes),
        ));
    }
    if src.contains('\0') {
        return Err(IoError::new(
            "usd.err.security.value",
            "NUL byte in usda text",
        ));
    }
    let toks = lex(src, limits.string_bytes)?;
    let mut p = P {
        toks,
        i: 0,
        max_prims: limits.prims,
        max_props: limits.props_per_prim,
        max_array: limits.array_len,
        prims: 0,
    };
    let meta = if matches!(p.peek(), Tok::Punct('(')) {
        p.parse_meta_list()?
    } else {
        Vec::new()
    };
    let mut prims = Vec::new();
    while !matches!(p.peek(), Tok::Eof) {
        if matches!(p.peek(), Tok::Punct(';')) {
            p.i += 1;
            continue;
        }
        prims.push(p.parse_prim()?);
    }
    Ok(Layer { meta, prims })
}
