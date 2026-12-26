//! `.usda` 文本解析（`usd.md` §3 方案 B：自己实现 OpenUSD，不绑定它的库）。
//!
//! # 认得的子集（其余一律带行号报错，不静默丢内容）
//!
//! - 头 `#usda <version>`；
//! - stage 元数据块 `( … )`：`upAxis` / `metersPerUnit` / `kilogramsPerUnit` /
//!   `timeCodesPerSecond` / `framesPerSecond` / `startTimeCode` / `endTimeCode` /
//!   `defaultPrim` 建模，其余键按「键 = 值」原样留在
//!   [`StageData::extra_metadata`](crate::data::StageData::extra_metadata) 里，写出时照抄；
//! - 节点 `def` / `over` / `class`，带类型名、嵌套块、节点元数据（原样保留）与 `active`；
//! - 属性：`[custom] [uniform|varying|config] <类型> <名字> [= 值] [(元数据)]`；
//!   类型覆盖 `bool` / `int` / `float` / `double` / `string` / `token` / `asset` /
//!   `float2|3|4`（含 `point*` / `vector*` / `normal*` / `color*` / `texCoord*`）/
//!   `quatf` / `quatd` 与它们的 `[]` 数组；
//! - 关系 `rel <名字> [= <目标> | [<目标>, …]]`；连接 `(connect = [<路径>])`；
//!   - 时间采样 `(<类型> <属性名>.timeSamples = { timecode: 值, … } [(interpolation = "held")])`，
//!     timecode 按 `timeCodesPerSecond` 换算回秒存进
//!     [`AttrData::time_samples`](crate::data::AttrData::time_samples)。
//!
//! 组合元数据：`subLayers`（含 `offset` / `scale`）、节点元数据里的
//! `references` / `payload` / `inherits` / `specializes` / `variants` / `variantSets`，
//! 以及节点体里的 `variantSet "set" = { "name" { … } }`；解析成 `PrimData` /
//! `StageData::sub_layers`，组合由 `04_compose` 负责。

use std::collections::BTreeMap;

use crate::data::{
    AttrData, PrimData, PrimKind, ReferenceArc, StageData, SubLayerRef, VariantContent,
    VariantSetData,
};
use crate::error::{Result, UsdError};
use crate::metadata::StageMetadata;
use crate::path::{parse, SdfPath};
use crate::time_sample::TimeInterpolation;
use crate::value::Value;

/// 解析一份 `.usda` 文本。
pub fn parse_stage(text: &str) -> Result<StageData> {
    let tokens = tokenize(text)?;
    let mut parser = Parser { tokens, index: 0 };
    parser.parse_file()
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Str(String),
    Num(f64),
    Ident(String),
    Asset(String),
    Path(String),
    Punct(char),
    Header(String),
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    kind: Tok,
    line: usize,
}

/// 词法：输出带行号的记号流。
fn tokenize(text: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;
    let mut line = 1usize;
    let mut out: Vec<Token> = Vec::new();

    // 头 `#usda 1.0`
    if chars.starts_with(&['#', 'u', 's', 'd', 'a']) {
        let mut cursor = 5usize;
        while cursor < chars.len() && chars[cursor] != '\n' {
            cursor += 1;
        }
        let version: String = chars[5..cursor].iter().collect();
        out.push(Token {
            kind: Tok::Header(version.trim().to_string()),
            line,
        });
        index = cursor;
    }

    while index < chars.len() {
        let ch = chars[index];
        if ch == '\n' {
            line += 1;
            index += 1;
            continue;
        }
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch == '#' {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
            continue;
        }
        match ch {
            '"' => {
                let start_line = line;
                index += 1;
                // 三引号块
                let triple =
                    index + 1 < chars.len() && chars[index] == '"' && chars[index + 1] == '"';
                if triple {
                    index += 2;
                }
                let mut value = String::new();
                loop {
                    if index >= chars.len() {
                        return Err(parse_error(start_line, "字符串没有结束引号"));
                    }
                    let current = chars[index];
                    if triple
                        && current == '"'
                        && chars.get(index + 1) == Some(&'"')
                        && chars.get(index + 2) == Some(&'"')
                    {
                        index += 3;
                        break;
                    }
                    if !triple && current == '"' {
                        index += 1;
                        break;
                    }
                    if current == '\n' {
                        line += 1;
                    }
                    if current == '\\' {
                        index += 1;
                        let Some(escaped) = chars.get(index).copied() else {
                            return Err(parse_error(start_line, "转义符后没有字符"));
                        };
                        value.push(match escaped {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            other => other,
                        });
                        index += 1;
                        continue;
                    }
                    value.push(current);
                    index += 1;
                }
                out.push(Token {
                    kind: Tok::Str(value),
                    line: start_line,
                });
            }
            '@' => {
                let start_line = line;
                index += 1;
                let mut value = String::new();
                while index < chars.len() && chars[index] != '@' {
                    if chars[index] == '\n' {
                        line += 1;
                    }
                    value.push(chars[index]);
                    index += 1;
                }
                if index >= chars.len() {
                    return Err(parse_error(start_line, "资源路径没有结束 @"));
                }
                index += 1;
                out.push(Token {
                    kind: Tok::Asset(value),
                    line: start_line,
                });
            }
            '<' => {
                let start_line = line;
                index += 1;
                let mut value = String::new();
                while index < chars.len() && chars[index] != '>' {
                    value.push(chars[index]);
                    index += 1;
                }
                if index >= chars.len() {
                    return Err(parse_error(start_line, "路径没有结束 >"));
                }
                index += 1;
                out.push(Token {
                    kind: Tok::Path(value),
                    line: start_line,
                });
            }
            '(' | ')' | '{' | '}' | '[' | ']' | ',' | '=' | ':' | ';' => {
                out.push(Token {
                    kind: Tok::Punct(ch),
                    line,
                });
                index += 1;
            }
            '-' | '0'..='9' => {
                let start_line = line;
                let start = index;
                index += 1;
                while index < chars.len() {
                    let current = chars[index];
                    if current.is_ascii_alphanumeric()
                        || current == '.'
                        || current == '+'
                        || current == '-'
                    {
                        index += 1;
                    } else {
                        break;
                    }
                }
                let text: String = chars[start..index].iter().collect();
                let number = match text.as_str() {
                    "inf" | "+inf" => f64::INFINITY,
                    "-inf" => f64::NEG_INFINITY,
                    "nan" | "-nan" => f64::NAN,
                    other => other.parse::<f64>().map_err(|error| {
                        parse_error(start_line, &format!("数字 {other} 不合法：{error}"))
                    })?,
                };
                out.push(Token {
                    kind: Tok::Num(number),
                    line: start_line,
                });
            }
            _ if ch.is_ascii_alphabetic() || ch == '_' => {
                let start_line = line;
                let start = index;
                while index < chars.len() {
                    let current = chars[index];
                    if current.is_ascii_alphanumeric()
                        || current == '_'
                        || current == ':'
                        || current == '.'
                    {
                        index += 1;
                    } else {
                        break;
                    }
                }
                let text: String = chars[start..index].iter().collect();
                out.push(Token {
                    kind: Tok::Ident(text),
                    line: start_line,
                });
            }
            other => {
                return Err(parse_error(line, &format!("无法识别的字符 {other:?}")));
            }
        }
    }
    out.push(Token {
        kind: Tok::Eof,
        line,
    });
    Ok(out)
}

fn parse_error(line: usize, detail: &str) -> UsdError {
    UsdError::Parse {
        line,
        detail: detail.to_string(),
    }
}

/// 同一层里同一路径的两条语句叠加（`def` 之后再来 `over` 是覆盖，不是替换）。
fn merge_prim(existing: PrimData, incoming: PrimData, explicit_active: Option<bool>) -> PrimData {
    let mut merged = existing;
    // 类型：后写的非空类型覆盖；后写是 `def` 则整条升级成 `def`
    if !incoming.type_name.is_empty() {
        merged.type_name = incoming.type_name;
    }
    if incoming.kind == PrimKind::Def {
        merged.kind = PrimKind::Def;
    }
    if let Some(active) = explicit_active {
        merged.active = active;
        merged.has_active = true;
    }
    merged.attrs.extend(incoming.attrs);
    merged.relations.extend(incoming.relations);
    if !incoming.references.is_empty() {
        merged.references = incoming.references;
    }
    if !incoming.payloads.is_empty() {
        merged.payloads = incoming.payloads;
    }
    if !incoming.inherits.is_empty() {
        merged.inherits = incoming.inherits;
    }
    if !incoming.specializes.is_empty() {
        merged.specializes = incoming.specializes;
    }
    for (set, definition) in incoming.variant_sets {
        merged.variant_sets.insert(set, definition);
    }
    for (set, selected) in incoming.variant_selections {
        merged.variant_selections.insert(set, selected);
    }
    for line in incoming.extra_metadata {
        if !merged.extra_metadata.contains(&line) {
            merged.extra_metadata.push(line);
        }
    }
    merged
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
}

/// 组合弧 / 子层关键字统一走结构化解析；`reorder` 等未知项仍原样保留。
const DEFERRED_KEYWORDS: [&str; 2] = ["subLayers", "reorder"];

impl Parser {
    fn peek(&self) -> &Tok {
        &self.tokens[self.index].kind
    }

    fn line(&self) -> usize {
        self.tokens[self.index].line
    }

    fn advance(&mut self) -> Tok {
        let kind = self.tokens[self.index].kind.clone();
        if self.index + 1 < self.tokens.len() {
            self.index += 1;
        }
        kind
    }

    fn eat_punct(&mut self, wanted: char) -> bool {
        if *self.peek() == Tok::Punct(wanted) {
            self.advance();
            return true;
        }
        false
    }

    fn expect_punct(&mut self, wanted: char) -> Result<()> {
        if self.eat_punct(wanted) {
            return Ok(());
        }
        Err(parse_error(
            self.line(),
            &format!("需要 {wanted:?}，实际是 {:?}", self.peek()),
        ))
    }

    fn expect_ident(&mut self) -> Result<String> {
        match self.advance() {
            Tok::Ident(text) => Ok(text),
            other => Err(parse_error(
                self.line(),
                &format!("需要一个名字，实际是 {other:?}"),
            )),
        }
    }

    fn expect_string(&mut self) -> Result<String> {
        match self.advance() {
            Tok::Str(text) => Ok(text),
            other => Err(parse_error(
                self.line(),
                &format!("需要字符串，实际是 {other:?}"),
            )),
        }
    }

    fn parse_file(&mut self) -> Result<StageData> {
        match self.advance() {
            Tok::Header(_version) => {}
            other => return Err(parse_error(1, &format!("缺 #usda 头，实际是 {other:?}"))),
        }
        let mut data = StageData::new();
        if *self.peek() == Tok::Punct('(') {
            self.parse_stage_metadata_block(&mut data)?;
        }
        let root = SdfPath::root();
        loop {
            match self.peek().clone() {
                Tok::Eof => break,
                Tok::Ident(keyword) => {
                    if PrimKind::from_keyword(&keyword).is_none() {
                        return Err(parse_error(
                            self.line(),
                            &format!("顶层只认 def / over / class，碰到 {keyword}"),
                        ));
                    }
                    self.parse_prim(&mut data, &root)?;
                }
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("顶层出现意外记号 {other:?}"),
                    ))
                }
            }
        }
        Ok(data)
    }

    /// 解析 stage 元数据块：`subLayers` 单独按资产列表读，其余仍走键值文本。
    fn parse_stage_metadata_block(&mut self, data: &mut StageData) -> Result<()> {
        self.expect_punct('(')?;
        let mut entries = Vec::new();
        while !self.eat_punct(')') {
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "元数据块没有结束 )"));
            }
            if self.eat_punct(';') || self.eat_punct(',') {
                continue;
            }
            let key = self.expect_ident()?;
            if key == "subLayers" {
                if self.eat_punct('=') {
                    data.sub_layers = self.parse_sub_layers_value()?;
                }
                entries.push((key, String::new()));
                continue;
            }
            let mut value = String::new();
            if self.eat_punct('=') {
                value = self.parse_raw_value_text()?;
            }
            entries.push((key, value));
        }
        self.apply_stage_metadata(data, &entries)
    }

    /// `subLayers = [ @a.usda@, @b.usda@ (offset = -1; scale = 2) ]`。
    fn parse_sub_layers_value(&mut self) -> Result<Vec<SubLayerRef>> {
        let mut out = Vec::new();
        let list = self.eat_punct('[');
        loop {
            if list && self.eat_punct(']') {
                break;
            }
            if self.eat_punct(';') || self.eat_punct(',') {
                continue;
            }
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "subLayers 没有结束 ]"));
            }
            let asset = match self.advance() {
                Tok::Asset(text) => text,
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("subLayers 元素需要 @资产路径@，实际是 {other:?}"),
                    ))
                }
            };
            let mut layer = SubLayerRef::new(asset);
            if self.eat_punct('(') {
                while !self.eat_punct(')') {
                    if self.eat_punct(';') || self.eat_punct(',') {
                        continue;
                    }
                    let key = self.expect_ident()?;
                    self.expect_punct('=')?;
                    let value = match self.advance() {
                        Tok::Num(number) => number,
                        other => {
                            return Err(parse_error(
                                self.line(),
                                &format!("层时间映射需要数字，实际是 {other:?}"),
                            ))
                        }
                    };
                    match key.as_str() {
                        "offset" => layer.offset = value,
                        "scale" => layer.scale = value,
                        _ => {}
                    }
                }
            }
            out.push(layer);
            if !list {
                break;
            }
        }
        Ok(out)
    }

    /// 引用 / payload 元数据值：单个或列表形式的 `@asset@<path>`。
    fn parse_reference_list(&mut self) -> Result<Vec<ReferenceArc>> {
        let list = self.eat_punct('[');
        let mut out = Vec::new();
        loop {
            if list && self.eat_punct(']') {
                break;
            }
            if self.eat_punct(';') || self.eat_punct(',') {
                continue;
            }
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "引用列表没有结束"));
            }
            let asset = match self.advance() {
                Tok::Asset(text) => text,
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("引用需要 @资产路径@，实际是 {other:?}"),
                    ))
                }
            };
            let mut prim_path = None;
            if let Tok::Path(text) = self.peek().clone() {
                self.advance();
                if !text.is_empty() {
                    prim_path = Some(parse(&text)?);
                }
            }
            out.push(ReferenceArc { asset, prim_path });
            if !list {
                break;
            }
        }
        Ok(out)
    }

    /// `inherits` / `specializes` 元数据值：单个或列表 `<路径>`。
    fn parse_path_list(&mut self) -> Result<Vec<SdfPath>> {
        let list = self.eat_punct('[');
        let mut out = Vec::new();
        loop {
            if list && self.eat_punct(']') {
                break;
            }
            if self.eat_punct(';') || self.eat_punct(',') {
                continue;
            }
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "路径列表没有结束"));
            }
            match self.advance() {
                Tok::Path(text) => out.push(parse(&text)?),
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("继承列表需要 <路径>，实际是 {other:?}"),
                    ))
                }
            }
            if !list {
                break;
            }
        }
        Ok(out)
    }

    /// `variants = { token look = "red" string model = "hi" }` → 选择表。
    fn parse_variant_selections(&mut self) -> Result<BTreeMap<String, String>> {
        self.expect_punct('{')?;
        let mut out = BTreeMap::new();
        while !self.eat_punct('}') {
            if self.eat_punct(';') || self.eat_punct(',') {
                continue;
            }
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "variants 选择没有结束 }"));
            }
            // 可选值类型名（token / string / …）
            let first = self.expect_ident()?;
            let set = if *self.peek() == Tok::Punct('=') {
                first
            } else {
                match self.advance() {
                    Tok::Ident(name) | Tok::Str(name) => name,
                    other => {
                        return Err(parse_error(
                            self.line(),
                            &format!("变体集名不合法：{other:?}"),
                        ))
                    }
                }
            };
            self.expect_punct('=')?;
            let selected = match self.advance() {
                Tok::Str(text) | Tok::Ident(text) => text,
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("变体名需要字符串，实际是 {other:?}"),
                    ))
                }
            };
            out.insert(set, selected);
        }
        Ok(out)
    }

    /// `variantSets = ["look", "model"]`。
    fn parse_variant_set_names(&mut self) -> Result<Vec<String>> {
        self.expect_punct('[')?;
        let mut out = Vec::new();
        while !self.eat_punct(']') {
            if self.eat_punct(',') || self.eat_punct(';') {
                continue;
            }
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "variantSets 没有结束 ]"));
            }
            out.push(self.expect_string()?);
        }
        Ok(out)
    }

    /// `variantSet "look" = { "red" { over "Cube" { … } } }`。
    fn parse_variant_set(&mut self, data: &mut StageData, owner: &SdfPath) -> Result<()> {
        let set_name = self.expect_string()?;
        self.expect_punct('=')?;
        self.expect_punct('{')?;
        let mut definition = VariantSetData::default();
        while !self.eat_punct('}') {
            if self.eat_punct(';') || self.eat_punct(',') {
                continue;
            }
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "variantSet 没有结束 }"));
            }
            let variant_name = match self.advance() {
                Tok::Str(text) | Tok::Ident(text) => text,
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("变体名需要字符串，实际是 {other:?}"),
                    ))
                }
            };
            let _ = self.eat_punct('=');
            self.expect_punct('{')?;
            let mut scratch = StageData::new();
            // 只放属主自身，不让 `define` 顺手补出祖先（祖先会被误当成变体覆盖项）。
            scratch
                .prims
                .insert(owner.clone(), PrimData::new(PrimKind::Def, ""));
            while !self.eat_punct('}') {
                if self.eat_punct(';') || self.eat_punct(',') {
                    continue;
                }
                if *self.peek() == Tok::Eof {
                    return Err(parse_error(self.line(), "变体块没有结束 }"));
                }
                match self.peek().clone() {
                    Tok::Ident(word) if PrimKind::from_keyword(&word).is_some() => {
                        self.parse_prim(&mut scratch, owner)?;
                    }
                    Tok::Ident(word) if word == "variantSet" => {
                        return Err(parse_error(self.line(), "不支持嵌套 variantSet"));
                    }
                    Tok::Ident(_) => {
                        self.parse_attr(&mut scratch, owner)?;
                    }
                    other => {
                        return Err(parse_error(
                            self.line(),
                            &format!("变体块里出现意外记号 {other:?}"),
                        ))
                    }
                }
            }
            let mut content = VariantContent::default();
            for (path, prim) in scratch.prims {
                if path == *owner {
                    content.owner = prim;
                } else {
                    content.overrides.insert(path, prim);
                }
            }
            definition.variants.insert(variant_name, content);
        }
        data.prims
            .get_mut(owner)
            .ok_or_else(|| UsdError::NotFound(owner.to_string()))?
            .variant_sets
            .insert(set_name, definition);
        Ok(())
    }

    /// 解析 `( key = value … )`，返回原样的「键 = 值」文本行（未知项靠它保真）。
    fn parse_metadata_block(&mut self) -> Result<Vec<(String, String)>> {
        self.expect_punct('(')?;
        let mut entries = Vec::new();
        while !self.eat_punct(')') {
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "元数据块没有结束 )"));
            }
            if self.eat_punct(',') || self.eat_punct(';') {
                continue;
            }
            let key = self.expect_ident()?;
            let mut value = String::new();
            if self.eat_punct('=') {
                value = self.parse_raw_value_text()?;
            }
            entries.push((key, value));
        }
        Ok(entries)
    }

    /// 元数据的「原样文本」：标量取一个字面量，括号 / 方括号按层级回填。
    fn parse_raw_value_text(&mut self) -> Result<String> {
        if !matches!(
            self.peek(),
            Tok::Punct('(') | Tok::Punct('[') | Tok::Punct('{')
        ) {
            let token = self.advance();
            let mut text = render_token(&token);
            // `@asset@<prim>` 是引用写法：资产后紧跟路径，不能只取资产那一半。
            if let Tok::Path(path) = self.peek() {
                let path = path.clone();
                self.advance();
                text.push('<');
                text.push_str(&path);
                text.push('>');
            }
            return Ok(text);
        }
        let mut depth = 0i32;
        let mut out = String::new();
        loop {
            match self.peek().clone() {
                Tok::Punct('(') | Tok::Punct('[') => {
                    depth += 1;
                    out.push(open_char(self.peek()));
                    self.advance();
                }
                Tok::Punct('{') => {
                    depth += 1;
                    out.push_str("{ ");
                    self.advance();
                }
                Tok::Punct('=') => {
                    out.push_str(" = ");
                    self.advance();
                }
                Tok::Punct(')') | Tok::Punct(']') => {
                    depth -= 1;
                    out.push(close_char(self.peek()));
                    self.advance();
                    if depth <= 0 {
                        break;
                    }
                }
                Tok::Punct('}') => {
                    depth -= 1;
                    out.push_str(" }");
                    self.advance();
                    if depth <= 0 {
                        break;
                    }
                }
                Tok::Punct(',') => {
                    out.push_str(", ");
                    self.advance();
                }
                Tok::Eof => return Err(parse_error(self.line(), "值没有写完")),
                other => {
                    out.push_str(&render_token(&other));
                    self.advance();
                }
            }
        }
        Ok(out)
    }

    fn apply_stage_metadata(
        &mut self,
        data: &mut StageData,
        entries: &[(String, String)],
    ) -> Result<()> {
        let mut up_axis: Option<String> = None;
        let mut meters: Option<f64> = None;
        let mut kilograms: Option<f64> = None;
        let mut time_codes: Option<f64> = None;
        let mut frames: Option<f64> = None;
        for (key, value) in entries {
            match key.as_str() {
                "upAxis" => up_axis = Some(value.trim_matches('"').to_string()),
                "metersPerUnit" => meters = value.parse().ok(),
                "kilogramsPerUnit" => kilograms = value.parse().ok(),
                "timeCodesPerSecond" => time_codes = value.parse().ok(),
                "framesPerSecond" => frames = value.parse().ok(),
                "startTimeCode" => data.start_time_code = value.parse().ok(),
                "endTimeCode" => data.end_time_code = value.parse().ok(),
                "defaultPrim" => data.default_prim = Some(value.trim_matches('"').to_string()),
                "subLayers" => {}
                _ => data.extra_metadata.push(format!("{key} = {value}")),
            }
        }
        data.metadata =
            StageMetadata::from_tokens(up_axis.as_deref(), meters, kilograms, time_codes, frames)?;
        Ok(())
    }

    fn parse_prim(&mut self, data: &mut StageData, parent: &SdfPath) -> Result<()> {
        let keyword = self.expect_ident()?;
        let kind = PrimKind::from_keyword(&keyword)
            .ok_or_else(|| parse_error(self.line(), &format!("不是节点关键字：{keyword}")))?;
        let mut type_name = String::new();
        if let Tok::Ident(candidate) = self.peek().clone() {
            type_name = candidate;
            self.advance();
        }
        let name = self.expect_string()?;
        let path = parent
            .child(&name)
            .map_err(|_| parse_error(self.line(), &format!("节点名不合法：{name}")))?;

        let mut prim = PrimData::new(kind, type_name);
        let mut explicit_active: Option<bool> = None;
        if *self.peek() == Tok::Punct('(') {
            self.advance();
            while !self.eat_punct(')') {
                if self.eat_punct(',') || self.eat_punct(';') {
                    continue;
                }
                if *self.peek() == Tok::Eof {
                    return Err(parse_error(self.line(), "节点元数据没有结束 )"));
                }
                let key = self.expect_ident()?;
                match key.as_str() {
                    "references" | "payload" => {
                        let _ = self.eat_punct('=');
                        let arcs = self.parse_reference_list()?;
                        if key == "references" {
                            prim.references = arcs;
                        } else {
                            prim.payloads = arcs;
                        }
                    }
                    "inherits" | "specializes" => {
                        let _ = self.eat_punct('=');
                        let paths = self.parse_path_list()?;
                        if key == "inherits" {
                            prim.inherits = paths;
                        } else {
                            prim.specializes = paths;
                        }
                    }
                    "variants" => {
                        let _ = self.eat_punct('=');
                        prim.variant_selections = self.parse_variant_selections()?;
                    }
                    "variantSets" => {
                        let _ = self.eat_punct('=');
                        for name in self.parse_variant_set_names()? {
                            prim.variant_sets.entry(name).or_default();
                        }
                    }
                    "active" => {
                        let _ = self.eat_punct('=');
                        let value = self.parse_raw_value_text()?;
                        explicit_active = Some(value.trim() != "false");
                    }
                    _ => {
                        if self.eat_punct('=') {
                            let value = self.parse_raw_value_text()?;
                            prim.extra_metadata.push(format!("{key} = {value}"));
                        } else {
                            prim.extra_metadata.push(key);
                        }
                    }
                }
            }
        }
        self.expect_punct('{')?;
        // 同一层里同路径的第二条语句（典型是 `def` 后面跟 `over`）是叠加，不是整条替换
        let merged = match data.prims.remove(&path) {
            Some(existing) => merge_prim(existing, prim, explicit_active),
            None => {
                if let Some(active) = explicit_active {
                    prim.active = active;
                    prim.has_active = true;
                }
                prim
            }
        };
        data.prims.insert(path.clone(), merged);

        while !self.eat_punct('}') {
            if *self.peek() == Tok::Eof {
                return Err(parse_error(self.line(), "节点块没有结束 }"));
            }
            match self.peek().clone() {
                Tok::Ident(word) if PrimKind::from_keyword(&word).is_some() => {
                    self.parse_prim(data, &path)?;
                }
                Tok::Ident(word) if word == "variantSet" => {
                    self.advance();
                    self.parse_variant_set(data, &path)?;
                }
                Tok::Ident(word) if word == "rel" => {
                    self.advance();
                    self.parse_relation(data, &path)?;
                }
                Tok::Ident(word) if word == "active" => {
                    self.advance();
                    self.expect_punct('=')?;
                    let value = self.parse_raw_value_text()?;
                    if let Some(prim) = data.prims.get_mut(&path) {
                        prim.active = value.trim() != "false";
                        prim.has_active = true;
                    }
                }
                Tok::Ident(word) if word == "reorder" => {
                    self.advance();
                    let _ = self.expect_ident();
                    if self.eat_punct('=') {
                        let _ = self.parse_raw_value_text()?;
                    }
                }
                Tok::Ident(word) if DEFERRED_KEYWORDS.contains(&word.as_str()) => {
                    return Err(parse_error(
                        self.line(),
                        &format!("节点块里不认识的组合关键字 {word}"),
                    ));
                }
                Tok::Ident(_) => {
                    self.parse_attr(data, &path)?;
                }
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("节点块里出现意外记号 {other:?}"),
                    ))
                }
            }
        }
        Ok(())
    }

    fn parse_attr(&mut self, data: &mut StageData, path: &SdfPath) -> Result<()> {
        let mut custom = false;
        let mut uniform = false;
        loop {
            match self.peek().clone() {
                Tok::Ident(word) if word == "custom" => {
                    custom = true;
                    self.advance();
                }
                Tok::Ident(word) if word == "uniform" => {
                    uniform = true;
                    self.advance();
                }
                Tok::Ident(word) if word == "varying" || word == "config" => {
                    self.advance();
                }
                Tok::Ident(word) if DEFERRED_KEYWORDS.contains(&word.as_str()) => {
                    return Err(UsdError::Unsupported(
                        "usda 解析：references / payload / inherits / variant 属期四",
                    ));
                }
                _ => break,
            }
        }
        let mut type_name = self.expect_ident()?;
        if self.eat_punct('[') {
            self.expect_punct(']')?;
            type_name.push_str("[]");
        }
        let name = self.expect_ident()?;

        // `属性名.timeSamples = { timecode: 值, … }`：点号并进了名字，按后缀识别。
        if let Some(attr_name) = name.strip_suffix(".timeSamples") {
            return self.parse_time_samples(data, path, attr_name, &type_name, custom, uniform);
        }

        // 元数据可以写在值前面（`float3 c (connect = …)`），也可以写在值后面
        let mut metadata: Vec<(String, String)> = Vec::new();
        if *self.peek() == Tok::Punct('(') {
            metadata.extend(self.parse_metadata_block()?);
        }
        let mut value: Option<Value> = None;
        if self.eat_punct('=') {
            value = self.parse_value(&type_name)?;
        }
        if *self.peek() == Tok::Punct('(') {
            metadata.extend(self.parse_metadata_block()?);
        }
        let mut attr = AttrData {
            type_name: type_name.clone(),
            value,
            custom,
            uniform,
            ..AttrData::default()
        };
        for (key, entry) in metadata {
            if key == "connect" {
                for target in split_paths(&entry) {
                    if let Ok(target) = parse(&target) {
                        attr.connections.push(target);
                    }
                }
            } else if entry.is_empty() {
                attr.extra_metadata.push(key);
            } else {
                attr.extra_metadata.push(format!("{key} = {entry}"));
            }
        }
        data.prims
            .get_mut(path)
            .ok_or_else(|| parse_error(self.line(), "节点在解析中丢失"))?
            .attrs
            .insert(name, attr);
        Ok(())
    }

    /// 解析 `类型 属性名.timeSamples = { timecode: 值, … } [(interpolation = "held")]`。
    ///
    /// timecode 按 stage 的 `timeCodesPerSecond` 换算成秒存进 `AttrData::time_samples`；
    /// 同一属性在文件里再出现一块 `.timeSamples` 时整块覆盖（与 USD 文本语义一致）。
    fn parse_time_samples(
        &mut self,
        data: &mut StageData,
        path: &SdfPath,
        attr_name: &str,
        type_name: &str,
        custom: bool,
        uniform: bool,
    ) -> Result<()> {
        self.expect_punct('=')?;
        self.expect_punct('{')?;
        let tcps = data.metadata.time_codes_per_second;
        let mut samples: Vec<(f64, Value)> = Vec::new();
        while !self.eat_punct('}') {
            let time_code = match self.advance() {
                Tok::Num(number) => number,
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("timeSamples 的时间点应为数字，实际是 {other:?}"),
                    ))
                }
            };
            self.expect_punct(':')?;
            let value = self
                .parse_value(type_name)?
                .ok_or_else(|| parse_error(self.line(), "timeSamples 的采样缺少值"))?;
            let seconds = if tcps != 0.0 {
                time_code / tcps
            } else {
                time_code
            };
            samples.push((seconds, value));
            let _ = self.eat_punct(',');
        }
        let mut interpolation = None;
        if *self.peek() == Tok::Punct('(') {
            for (key, entry) in self.parse_metadata_block()? {
                if key == "interpolation" {
                    interpolation = Some(match entry.trim().trim_matches('"') {
                        "held" => TimeInterpolation::Held,
                        "bezier" => TimeInterpolation::Bezier,
                        _ => TimeInterpolation::Linear,
                    });
                }
            }
        }
        samples.sort_by(|a, b| a.0.total_cmp(&b.0));
        let node = data
            .prims
            .get_mut(path)
            .ok_or_else(|| parse_error(self.line(), "节点在解析中丢失"))?;
        let attr = node
            .attrs
            .entry(attr_name.to_string())
            .or_insert_with(|| AttrData::declared(type_name));
        if attr.type_name.is_empty() {
            attr.type_name = type_name.to_string();
        }
        attr.custom |= custom;
        attr.uniform |= uniform;
        attr.time_samples = samples;
        if let Some(kind) = interpolation {
            attr.interpolation = Some(kind);
        }
        Ok(())
    }

    fn parse_relation(&mut self, data: &mut StageData, path: &SdfPath) -> Result<()> {
        let name = self.expect_ident()?;
        let mut targets: Vec<SdfPath> = Vec::new();
        if self.eat_punct('=') {
            match self.advance() {
                Tok::Path(text) => targets.push(parse_relation_target(&text)?),
                Tok::Punct('[') => {
                    while !self.eat_punct(']') {
                        match self.advance() {
                            Tok::Path(text) => targets.push(parse_relation_target(&text)?),
                            Tok::Punct(',') => {}
                            other => {
                                return Err(parse_error(
                                    self.line(),
                                    &format!("关系目标列表里出现 {other:?}"),
                                ))
                            }
                        }
                    }
                }
                other => {
                    return Err(parse_error(
                        self.line(),
                        &format!("关系目标写法不认识：{other:?}"),
                    ))
                }
            }
        }
        if *self.peek() == Tok::Punct('(') {
            let _ = self.parse_metadata_block()?;
        }
        data.prims
            .get_mut(path)
            .ok_or_else(|| parse_error(self.line(), "节点在解析中丢失"))?
            .relations
            .insert(name, targets);
        Ok(())
    }

    fn parse_value(&mut self, type_name: &str) -> Result<Option<Value>> {
        let array = type_name.ends_with("[]");
        let element_type = if array {
            type_name.trim_end_matches("[]")
        } else {
            type_name
        };
        if array {
            self.expect_punct('[')?;
            let mut items: Vec<Value> = Vec::new();
            while !self.eat_punct(']') {
                if self.eat_punct(',') {
                    continue;
                }
                let item = self.parse_scalar(element_type)?;
                match item {
                    Some(value) => items.push(value),
                    None => return Err(parse_error(self.line(), "数组里有空元素")),
                }
            }
            return self.combine_array(items, element_type).map(Some);
        }
        self.parse_scalar(element_type)
    }

    fn parse_scalar(&mut self, type_name: &str) -> Result<Option<Value>> {
        match self.peek().clone() {
            Tok::Punct('(') => {
                self.advance();
                let mut numbers: Vec<f64> = Vec::new();
                while !self.eat_punct(')') {
                    if self.eat_punct(',') {
                        continue;
                    }
                    match self.advance() {
                        Tok::Num(number) => numbers.push(number),
                        Tok::Ident(word) => numbers.push(match word.as_str() {
                            "inf" => f64::INFINITY,
                            "-inf" => f64::NEG_INFINITY,
                            "nan" => f64::NAN,
                            _ => {
                                return Err(parse_error(self.line(), &format!("元组里出现 {word}")))
                            }
                        }),
                        other => {
                            return Err(parse_error(self.line(), &format!("元组里出现 {other:?}")))
                        }
                    }
                }
                Ok(Some(tuple_value(type_name, &numbers)?))
            }
            Tok::Num(number) => {
                self.advance();
                Ok(Some(scalar_value(type_name, number)))
            }
            Tok::Str(text) => {
                self.advance();
                Ok(Some(if type_name == "token" {
                    Value::Token(text)
                } else {
                    Value::String(text)
                }))
            }
            Tok::Asset(text) => {
                self.advance();
                Ok(Some(Value::Asset(text)))
            }
            Tok::Path(text) => {
                self.advance();
                Ok(Some(Value::Path(parse(&text).map_err(|_| {
                    parse_error(self.line(), &format!("路径不合法：{text}"))
                })?)))
            }
            Tok::Ident(word) => match word.as_str() {
                "true" => {
                    self.advance();
                    Ok(Some(Value::Bool(true)))
                }
                "false" => {
                    self.advance();
                    Ok(Some(Value::Bool(false)))
                }
                "None" | "none" => {
                    self.advance();
                    Ok(None)
                }
                other => Err(parse_error(
                    self.line(),
                    &format!("值 {other} 不认识（期四的字面量？）"),
                )),
            },
            other => Err(parse_error(self.line(), &format!("值位置出现 {other:?}"))),
        }
    }

    fn combine_array(&self, items: Vec<Value>, element_type: &str) -> Result<Value> {
        match element_type {
            "int" => Ok(Value::IntArray(
                items
                    .iter()
                    .map(|item| match item {
                        Value::Int(number) => *number,
                        _ => 0,
                    })
                    .collect(),
            )),
            "float" => Ok(Value::FloatArray(
                items
                    .iter()
                    .map(|item| match item {
                        Value::Float(number) => *number,
                        Value::Double(number) => *number as f32,
                        _ => 0.0,
                    })
                    .collect(),
            )),
            "string" => Ok(Value::StringArray(
                items
                    .into_iter()
                    .map(|item| match item {
                        Value::String(text) | Value::Token(text) => text,
                        _ => String::new(),
                    })
                    .collect(),
            )),
            "token" => Ok(Value::TokenArray(
                items
                    .into_iter()
                    .map(|item| match item {
                        Value::String(text) | Value::Token(text) => text,
                        _ => String::new(),
                    })
                    .collect(),
            )),
            "float2" | "texCoord2f" | "point2f" | "vector2f" => Ok(Value::Vec2Array(
                items
                    .into_iter()
                    .map(|item| match item {
                        Value::Vec2(pair) => pair,
                        _ => [0.0; 2],
                    })
                    .collect(),
            )),
            "float3" | "point3f" | "vector3f" | "normal3f" | "color3f" => Ok(Value::Vec3Array(
                items
                    .into_iter()
                    .map(|item| match item {
                        Value::Vec3(triple) | Value::Color3(triple) => triple,
                        _ => [0.0; 3],
                    })
                    .collect(),
            )),
            other => Err(UsdError::Unsupported(match other {
                "float4" | "point4f" | "color4f" | "quatf" | "quatd" | "double" | "bool"
                | "asset" | "matrix4d" => "usda 解析：这种数组类型暂不支持",
                _ => "usda 解析：未知数组元素类型",
            })),
        }
    }
}

fn parse_relation_target(text: &str) -> Result<SdfPath> {
    parse(text).map_err(|_| UsdError::InvalidPath(text.to_string()))
}

fn split_paths(text: &str) -> Vec<String> {
    text.split(&[',', '[', ']', '<', '>'][..])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn open_char(kind: &Tok) -> char {
    match kind {
        Tok::Punct('[') => '[',
        Tok::Punct('{') => '{',
        _ => '(',
    }
}

fn close_char(kind: &Tok) -> char {
    match kind {
        Tok::Punct(']') => ']',
        Tok::Punct('}') => '}',
        _ => ')',
    }
}

fn render_token(kind: &Tok) -> String {
    match kind {
        Tok::Str(text) => format!("\"{text}\""),
        Tok::Num(number) => crate::usda_write::format_f64(*number),
        Tok::Ident(word) => word.clone(),
        Tok::Asset(text) => format!("@{text}@"),
        Tok::Path(text) => format!("<{text}>"),
        Tok::Punct(ch) => ch.to_string(),
        Tok::Header(version) => format!("#usda {version}"),
        Tok::Eof => String::new(),
    }
}

fn scalar_value(type_name: &str, number: f64) -> Value {
    match type_name {
        "int" => Value::Int(number as i32),
        "float" => Value::Float(number as f32),
        "double" | "timecode" => Value::Double(number),
        _ => Value::Double(number),
    }
}

fn tuple_value(type_name: &str, numbers: &[f64]) -> Result<Value> {
    match (type_name, numbers.len()) {
        ("float2" | "texCoord2f" | "point2f" | "vector2f", 2) => {
            Ok(Value::Vec2([numbers[0], numbers[1]]))
        }
        ("float3" | "point3f" | "vector3f" | "normal3f", 3) => {
            Ok(Value::Vec3([numbers[0], numbers[1], numbers[2]]))
        }
        ("double3" | "point3d" | "vector3d", 3) => {
            Ok(Value::Vec3([numbers[0], numbers[1], numbers[2]]))
        }
        ("double2" | "point2d" | "vector2d", 2) => Ok(Value::Vec2([numbers[0], numbers[1]])),
        ("double4" | "point4d" | "vector4d", 4) => Ok(Value::Vec4([
            numbers[0], numbers[1], numbers[2], numbers[3],
        ])),
        ("color3f", 3) => Ok(Value::Color3([numbers[0], numbers[1], numbers[2]])),
        ("float4" | "point4f" | "vector4f", 4) => Ok(Value::Vec4([
            numbers[0], numbers[1], numbers[2], numbers[3],
        ])),
        ("color4f", 4) => Ok(Value::Color4(geom23_contracts::base::Color4 {
            r: numbers[0] as f32,
            g: numbers[1] as f32,
            b: numbers[2] as f32,
            a: numbers[3] as f32,
        })),
        ("quatf" | "quatd", 4) => Ok(Value::Quat(geom23_contracts::base::Quat {
            w: numbers[0],
            x: numbers[1],
            y: numbers[2],
            z: numbers[3],
        })),
        // `matrix4d` 文本是 16 个数、按行主序排（见 `usda_write::format_value`）。
        ("matrix4d", 16) => Ok(Value::Matrix4d([
            [numbers[0], numbers[1], numbers[2], numbers[3]],
            [numbers[4], numbers[5], numbers[6], numbers[7]],
            [numbers[8], numbers[9], numbers[10], numbers[11]],
            [numbers[12], numbers[13], numbers[14], numbers[15]],
        ])),
        _ => Err(UsdError::Unsupported(
            "usda 解析：这种元组类型 / 维度暂不支持",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usda_write::write_stage;

    fn sample_text() -> &'static str {
        r#"#usda 1.0
(
    defaultPrim = "World"
    upAxis = "Z"
    metersPerUnit = 1
    timeCodesPerSecond = 24
    startTimeCode = 0
    endTimeCode = 48
    customLayerData = { "note" = "keep me" }
)

def Xform "World"
(
    kind = "component"
)
{
    def Mesh "Cube"
    {
        custom uniform token subdivisionScheme = "none"
        float3[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
        int[] faceVertexCounts = [3]
        double size = 2.5
        bool visible = true
        asset texture = @a/b.png@
        rel material:binding = </World/Looks/Mat>
        float3 color (connect = [</World/Shader>])
    }

    over "Cube" (active = false)
    {
    }
}
"#
    }

    #[test]
    fn reads_stage_metadata_and_unknown_keys() {
        let data = parse_stage(sample_text()).unwrap();
        assert_eq!(data.metadata.meters_per_unit, 1.0);
        assert_eq!(data.metadata.up_axis, geom23_contracts::space::UpAxis::Z);
        assert_eq!(data.start_time_code, Some(0.0));
        assert_eq!(data.end_time_code, Some(48.0));
        assert_eq!(data.default_prim.as_deref(), Some("World"));
        assert_eq!(
            data.extra_metadata,
            vec!["customLayerData = { \"note\" = \"keep me\" }".to_string()]
        );
    }

    #[test]
    fn reads_prims_attrs_relations_and_flags() {
        let data = parse_stage(sample_text()).unwrap();
        let cube = parse("/World/Cube").unwrap();
        let world = parse("/World").unwrap();
        assert_eq!(data.prim(&world).unwrap().type_name, "Xform");
        assert_eq!(
            data.prim(&world).unwrap().extra_metadata,
            vec!["kind = \"component\"".to_string()]
        );
        let node = data.prim(&cube).unwrap();
        assert_eq!(node.type_name, "Mesh");
        assert!(!node.active, "over 块里 active = false");

        let scheme = node.attrs.get("subdivisionScheme").unwrap();
        assert!(scheme.custom && scheme.uniform);
        assert_eq!(scheme.type_name, "token");
        assert_eq!(scheme.value, Some(Value::Token("none".into())));

        let points = node.attrs.get("points").unwrap();
        assert_eq!(points.type_name, "float3[]");
        assert_eq!(
            points.value,
            Some(Value::Vec3Array(vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0]
            ]))
        );
        assert_eq!(
            node.attrs.get("faceVertexCounts").unwrap().value,
            Some(Value::IntArray(vec![3]))
        );
        assert_eq!(
            node.attrs.get("size").unwrap().value,
            Some(Value::Double(2.5))
        );
        assert_eq!(
            node.attrs.get("visible").unwrap().value,
            Some(Value::Bool(true))
        );
        assert_eq!(
            node.attrs.get("texture").unwrap().value,
            Some(Value::Asset("a/b.png".into()))
        );
        assert_eq!(
            node.relations.get("material:binding").unwrap(),
            &vec![parse("/World/Looks/Mat").unwrap()]
        );
        assert_eq!(
            node.attrs.get("color").unwrap().connections,
            vec![parse("/World/Shader").unwrap()]
        );
    }

    #[test]
    fn write_then_parse_is_lossless_for_the_modelled_layer() {
        let first = parse_stage(sample_text()).unwrap();
        let text = write_stage(&first, "1.0").unwrap();
        let second = parse_stage(&text).unwrap();
        assert_eq!(first.metadata, second.metadata);
        assert_eq!(first.default_prim, second.default_prim);
        assert_eq!(first.start_time_code, second.start_time_code);
        assert_eq!(first.end_time_code, second.end_time_code);
        assert_eq!(first.extra_metadata, second.extra_metadata);
        assert_eq!(first.prims, second.prims);
        // 再写一遍逐字相同
        assert_eq!(text, write_stage(&second, "1.0").unwrap());
    }

    #[test]
    fn broken_input_reports_a_line() {
        let cases = [
            "def Xform \"World\"\n{\n",
            "#usda 1.0\n(\n    upAxis = \"Y\"\n",
            "#usda 1.0\n\ndef Xform \"1Bad\"\n{\n}\n",
            "#usda 1.0\n\ndef Xform \"World\"\n{\n    double = 1\n}\n",
            "notausda\n",
        ];
        for text in cases {
            let error = parse_stage(text).unwrap_err();
            assert!(
                matches!(
                    error,
                    UsdError::Parse { .. } | UsdError::InvalidPath(_) | UsdError::InvalidValue(_)
                ),
                "应该报错：{text} → {error:?}"
            );
        }
    }

    #[test]
    fn composition_features_parse_into_prim_data() {
        let text = "#usda 1.0\n(\n    subLayers = [@./base.usda@, @./weak.usda@ (offset = 2; scale = 0.5)]\n)\n\ndef Xform \"World\" (\n    references = @./asset.usda@</Asset>\n    payload = [@./p.usda@]\n    inherits = </_class_Base>\n    specializes = [</_class_S>]\n    variants = { token look = \"red\" }\n    variantSets = [\"look\"]\n)\n{\n    variantSet \"look\" = {\n        \"red\" {\n            over \"Cube\" {\n                token color = \"red\"\n            }\n        }\n        \"blue\" {\n            over \"Cube\" {\n                token color = \"blue\"\n            }\n        }\n    }\n\n    def Mesh \"Cube\" {\n        int a = 1\n    }\n}\n";
        let parsed = parse_stage(text).expect("组合元数据应可解析");
        assert_eq!(parsed.sub_layers.len(), 2);
        assert_eq!(parsed.sub_layers[0].asset, "./base.usda");
        assert_eq!(parsed.sub_layers[1].offset, 2.0);
        assert_eq!(parsed.sub_layers[1].scale, 0.5);
        let world = parse("/World").unwrap();
        let prim = parsed.prim(&world).unwrap();
        assert_eq!(prim.references.len(), 1);
        assert_eq!(prim.references[0].asset, "./asset.usda");
        assert_eq!(prim.references[0].prim_path, Some(parse("/Asset").unwrap()));
        assert_eq!(prim.payloads[0].asset, "./p.usda");
        assert_eq!(prim.inherits, vec![parse("/_class_Base").unwrap()]);
        assert_eq!(prim.specializes, vec![parse("/_class_S").unwrap()]);
        assert_eq!(prim.variant_selections.get("look").map(String::as_str), Some("red"));
        let set = prim.variant_sets.get("look").unwrap();
        assert_eq!(set.variants.len(), 2);
        let cube = parse("/World/Cube").unwrap();
        assert!(set.variants["red"].overrides.contains_key(&cube));
        // 写回归再解析，组合字段仍在
        let written = write_stage(&parsed, "1.0").unwrap();
        let again = parse_stage(&written).unwrap();
        assert_eq!(again.prim(&world).unwrap().references, prim.references);
        assert_eq!(again.prim(&world).unwrap().variant_sets, prim.variant_sets);
        assert_eq!(again.sub_layers, parsed.sub_layers);
    }

    #[test]
    fn time_samples_are_kept_alongside_composition() {
        let samples = "#usda 1.0\n\ndef Xform \"World\"\n{\n    double size.timeSamples = { 0: 1 }\n}\n";
        let parsed = parse_stage(samples).expect("timeSamples 应可解析");
        let attr = parsed.attr(&parse("/World").unwrap(), "size").expect("属性 size");
        assert_eq!(attr.time_samples, vec![(0.0, Value::Double(1.0))]);
    }

    #[test]
    fn time_samples_roundtrip_with_timecode_conversion() {
        // timeCodesPerSecond = 24：timecode 24 = 1 秒。
        let text = "#usda 1.0\n(\n    timeCodesPerSecond = 24\n)\n\ndef Xform \"World\"\n{\n    float3 xformOp:rotateXYZ = (0, 0, 0)\n    float3 xformOp:rotateXYZ.timeSamples = {\n        0: (0, 0, 0),\n        24: (0, 90, 0),\n        72: (0, 270, 0),\n    }\n    token kind.timeSamples = {\n        0: \"box\",\n        12: \"sphere\",\n    } (interpolation = \"held\")\n}\n";
        let parsed = parse_stage(text).expect("解析");
        let world = parse("/World").unwrap();
        let rotate = parsed.attr(&world, "xformOp:rotateXYZ").expect("旋转属性");
        assert_eq!(
            rotate.time_samples,
            vec![
                (0.0, Value::Vec3([0.0, 0.0, 0.0])),
                (1.0, Value::Vec3([0.0, 90.0, 0.0])),
                (3.0, Value::Vec3([0.0, 270.0, 0.0])),
            ]
        );
        let kind = parsed.attr(&world, "kind").expect("kind 属性");
        assert_eq!(kind.time_samples.len(), 2);
        assert_eq!(kind.time_samples[1].0, 0.5);
        assert_eq!(kind.interpolation, Some(TimeInterpolation::Held));

        // 写回再解析：采样时间、值与插值方式不丢。
        let rewritten = crate::usda_write::write_stage(&parsed, "1.0").expect("写出");
        assert!(
            rewritten.contains("float3 xformOp:rotateXYZ.timeSamples = {\n        0.0: (0.0, 0.0, 0.0),\n        24.0: (0.0, 90.0, 0.0),\n        72.0: (0.0, 270.0, 0.0),\n    }"),
            "{rewritten}"
        );
        let again = parse_stage(&rewritten).expect("重解析");
        assert_eq!(
            again.attr(&world, "xformOp:rotateXYZ").expect("旋转属性").time_samples,
            rotate.time_samples
        );
    }

    #[test]
    fn tuples_and_paths_roundtrip_through_text() {
        let text = r#"#usda 1.0

def Xform "A"
{
    double3 translate = (1, 2.5, -3)
    quatd orient = (1, 0, 0, 0)
    color4f tint = (0.1, 0.2, 0.3, 1)
    texCoord2f[] st = [(0, 0), (1, 1)]
}
"#;
        let data = parse_stage(text).unwrap();
        let node = data.prim(&parse("/A").unwrap()).unwrap();
        assert_eq!(
            node.attrs.get("translate").unwrap().value,
            Some(Value::Vec3([1.0, 2.5, -3.0]))
        );
        assert_eq!(
            node.attrs.get("orient").unwrap().value,
            Some(Value::Quat(geom23_contracts::base::Quat {
                w: 1.0,
                x: 0.0,
                y: 0.0,
                z: 0.0
            }))
        );
        match node.attrs.get("tint").unwrap().value.clone().unwrap() {
            Value::Color4(color) => {
                assert!((color.r - 0.1).abs() < 1e-6);
                assert!((color.a - 1.0).abs() < 1e-6);
            }
            other => panic!("unexpected {other:?}"),
        }
        match node.attrs.get("st").unwrap().value.clone().unwrap() {
            Value::Vec2Array(items) => assert_eq!(items.len(), 2),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn matrix4d_parses_by_rows_and_survives_a_rewrite() {
        let text = r#"#usda 1.0

def Xform "A"
{
    matrix4d xformOp:transform = (1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 2, 3, 4, 1)
    uniform token[] xformOpOrder = ["xformOp:transform"]
}
"#;
        let data = parse_stage(text).unwrap();
        let node = data.prim(&parse("/A").unwrap()).unwrap();
        let attr = node.attrs.get("xformOp:transform").unwrap();
        assert_eq!(attr.type_name, "matrix4d");
        match attr.value.clone().unwrap() {
            Value::Matrix4d(rows) => {
                assert_eq!(rows[0], [1.0, 0.0, 0.0, 0.0]);
                // 平移在第 4 行（行向量口径 `p' = p · M`）。
                assert_eq!(rows[3], [2.0, 3.0, 4.0, 1.0]);
            }
            other => panic!("unexpected {other:?}"),
        }
        let stage = crate::stage::Stage::from_data(data, "matrix.usda");
        let rewritten = stage.to_text("1.0").unwrap();
        assert!(rewritten.contains("matrix4d xformOp:transform"));
    }
}
