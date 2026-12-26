#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""扫描 01_geom23 与 03_engine 下所有 crate 的公有 API，生成 02_API 的 Markdown 清单。

输出布局：
- `02_API/01_geom23_SDK_API/`：SDK 23 个 crate（`lN_geom23_*.md` + `00_索引.md`）；
- `02_API/02_geom23_engine_API/`：引擎 `geom23_studio.md` + `00_索引.md`；
- `02_API/00_索引.md`：两分区汇总入口。

口径：
- 收 `pub` 项（fn / struct / enum / union / trait / type / const / static）以及 `trait` 体里的
  `fn` / `type` / `const`（trait 方法天然是对外 API）；
- 收 `pub use ...;` 再导出（含内联 `pub mod x { ... }` 里的，如 `kernel::prelude`）；
- 跳过 `#[cfg(test)]` 项（模块、函数、常量一律跳过）；
- 函数/方法一行展示：``名字(参数) -> 返回``，方法带 ``类型::`` 前缀；
- 类型给定义头与字段/变体名；签名里的 `;` 只在括号外才截断（`[T; N]` 不会被切坏）；
- 每个库文件开头给模块目录，每个模块标题下给源文件与条数；
- 每条给 `✅️完成` / `❌️骨架` 标记与库/模块/索引统计（口径见下方 classify_fn / classify_type）。
用法：python 02_API/00_工具/api_scan.py
"""

from __future__ import annotations

import os
import re
import sys
from collections import OrderedDict
from dataclasses import dataclass, field

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SDK = os.path.join(ROOT, "01_geom23")
ENGINE = os.path.join(ROOT, "03_engine")
OUT = os.path.join(ROOT, "02_API")
SDK_OUT = os.path.join(OUT, "01_geom23_SDK_API")
ENGINE_OUT = os.path.join(OUT, "02_geom23_engine_API")
USAGE_LINK = "00_使用说明.md"
SDK_USAGE_LINK = "../01_geom23_SDK_API/00_使用说明.md"

PUB_RE = re.compile(
    r"^\s*pub\s+(?:const\s+|unsafe\s+|async\s+)*(fn|struct|enum|trait|type|const|static|union)\s+([A-Za-z_]\w*)"
)
PUB_USE_RE = re.compile(r"^\s*pub\s+use\s+")
TRAIT_MEMBER_RE = re.compile(r"^\s*(?:pub\s+)?(fn|type|const)\s+([A-Za-z_]\w*)")
IMPL_HEAD_RE = re.compile(r"^\s*(?:unsafe\s+)?impl\b")
INLINE_MOD_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*\{")
CFG_TEST_RE = re.compile(r"cfg\s*\(\s*test\s*\)")


@dataclass
class Item:
    kind: str
    name: str
    sig: str
    doc: str
    owner: str
    line: int
    members: list[str] = field(default_factory=list)
    status: str = "done"  # "done"（✅️完成）| "skel"（❌️骨架）


def strip_comments(text: str) -> str:
    return re.sub(r"/\*.*?\*/", "", text, flags=re.S)


def one_line(text: str) -> str:
    return re.sub(r"\s+", " ", text).strip()


def mask_line(s: str) -> str:
    """同长掩码：`//` 注释、字符串与字符字面量的内容换成空格，字符位置不变。

    签名解析、括号配平都在掩码上做，截断时按列号回原文切，字符串里的 `{ ; "` 不再搅局。
    """
    out = list(s)
    i, n = 0, len(s)
    while i < n:
        ch = s[i]
        if ch == "/" and i + 1 < n and s[i + 1] == "/":
            for k in range(i, n):
                out[k] = " "
            break
        if ch == '"':
            j = i + 1
            while j < n:
                if s[j] == "\\":
                    j += 2
                    continue
                if s[j] == '"':
                    j += 1
                    break
                j += 1
            for k in range(i, min(j, n)):
                out[k] = " "
            i = j
            continue
        if ch == "'":
            # 字符字面量有三字符 `'a'` 或四字符 `'\\n'`
            if i + 2 < n and s[i + 2] == "'":
                for k in range(i, i + 3):
                    out[k] = " "
                i += 3
                continue
            if i + 3 < n and s[i + 1] == "\\" and s[i + 3] == "'":
                for k in range(i, i + 4):
                    out[k] = " "
                i += 4
                continue
            # 生命周期 `'a` 原样保留
        i += 1
    return "".join(out)


def brace_delta(masked: str) -> int:
    return masked.count("{") - masked.count("}")


def _strip_leading_generics(text: str) -> str:
    t = text.lstrip()
    if not t.startswith("<"):
        return t
    depth = 0
    for idx, ch in enumerate(t):
        if ch == "<":
            depth += 1
        elif ch == ">":
            depth -= 1
            if depth == 0:
                return t[idx + 1 :]
    return t


def impl_owner(line: str) -> str:
    """`impl Trait for Foo<T>` → `Foo`；`impl<'a> Foo<'a>` → `Foo`。"""
    m = IMPL_HEAD_RE.match(line)
    if not m:
        return ""
    rest = _strip_leading_generics(line[m.end() :])
    depth = 0
    for k, ch in enumerate(rest):
        if ch in "<([":
            depth += 1
        elif ch in ">)]":
            depth -= 1
        elif depth == 0 and rest.startswith("for ", k) and (k == 0 or rest[k - 1] == " "):
            rest = rest[k + 3 :]
            break
    m2 = re.match(r"\s*([A-Za-z_]\w*)", rest)
    return m2.group(1) if m2 else ""


def parse_signature(lines: list[str], start: int, kind: str) -> tuple[str, int]:
    """从 start 行起收集一条签名，返回（去掉 `pub` 与结尾 `{`/`;` 的单行文本, 末行号）。

    `const/static/type/use` 的值里允许出现 `{}`（结构体字面量），只在括号外 `;` 收尾；
    `fn/struct/enum/trait/union` 在括号外 `{` 或 `;` 收尾。`[T; N]` 里的 `;` 不算。
    """
    is_value = kind in ("const", "static", "type", "use")
    buf: list[str] = []
    depth = 0
    i = start
    cut_line = cut_col = None
    while i < len(lines):
        raw = lines[i]
        masked = mask_line(raw)
        buf.append(raw)
        for j, ch in enumerate(masked):
            if ch == "{" and depth == 0 and not is_value:
                cut_line, cut_col = i, j
                break
            if ch in "([{":
                depth += 1
            elif ch in ")]}":
                depth -= 1
            elif depth == 0 and ch == ";":
                cut_line, cut_col = i, j
                break
        if cut_line is not None:
            break
        i += 1
    if cut_line is not None:
        idx = cut_line - start
        buf[idx] = buf[idx][:cut_col]
    return one_line(" ".join(buf)), i


def collect_members(lines: list[str], start: int) -> tuple[list[str], int]:
    """结构体/枚举的 `pub` 字段名与变体名；元组结构体/单元结构体没有具名成员。"""
    i = start
    open_pos = None
    depth = 0
    while i < len(lines):
        masked = mask_line(lines[i])
        for j, ch in enumerate(masked):
            if ch == "{":
                open_pos = (i, j + 1)
                break
            if ch == ";":
                return [], i
            if ch in "([":
                depth += 1
            elif ch in ")]":
                depth -= 1
        if open_pos is not None:
            break
        i += 1
    if open_pos is None:
        return [], len(lines) - 1

    members: list[str] = []
    depth = 1
    li, col = open_pos
    while li < len(lines):
        masked = mask_line(lines[li])
        seg = masked[col:] if li == open_pos[0] else masked
        if depth == 1:
            m = re.match(r"\s*pub\s+([A-Za-z_]\w*)\s*:", seg)
            if m:
                members.append(m.group(1))
            else:
                m = re.match(r"\s*([A-Z][A-Za-z0-9_]*)\s*(?:[({,=]|$)", seg)
                if m:
                    members.append(m.group(1))
        for ch in seg:
            if ch in "({[":
                depth += 1
            elif ch in ")}]":
                depth -= 1
        if depth <= 0:
            return members, li
        li += 1
    return members, len(lines) - 1


def item_end(lines: list[str], start: int) -> int:
    """一条项（含块体）的末行号，用于整条跳过 `#[cfg(test)]` 项。"""
    depth = 0
    saw_brace = False
    for i in range(start, len(lines)):
        masked = mask_line(lines[i])
        for ch in masked:
            if ch == "{":
                depth += 1
                saw_brace = True
            elif ch == "}":
                depth -= 1
            elif ch == ";" and depth == 0 and not saw_brace:
                return i
        if saw_brace and depth <= 0:
            return i
    return len(lines) - 1


def pop_scopes(scopes: list[dict], depth: int) -> None:
    while scopes and depth <= scopes[-1]["open"]:
        scopes.pop()


# ---------------------------------------------------------------------------
# ✅️完成 / ❌️骨架 判定
#
# 口径（只认源码事实，不靠文档关键词猜）：
# 1. 函数体里有 `todo!(` / `unimplemented!(` → 骨架；
# 2. 剥掉开头「单分支校验守卫」（块里只有一条 `return ...;` 的 `if ... { ... }`）后，
#    最后一个顶层表达式是 `Err(...)` 且带 `Unsupported` → 骨架（无条件返回未支持）；
# 3. 函数体里存在 `let _ = …;` 丢弃语句，且去掉这些语句后什么都不剩（或只剩常量
#    `0` / `false` / `None` / `vec![]` / `Ok(())` / `Self::default()` 等）→ 骨架；
# 4. 文档自己写明「骨架期……返回 Unsupported」→ 骨架（如默认整形器未接通的外层封装）；
# 5. 其余函数、无体 trait 方法、`pub use`、常量/静态量 → 完成；
# 6. 类型（struct/enum/union/type/trait）：其名下方法（`类型::方法`）全部为骨架且至少
#    有一个 → 骨架；或文档写明「骨架期 + 空预览 / 只是编号 / 先只 / 只定义 / 只有结构」→ 骨架。
# ---------------------------------------------------------------------------

_TRIVIAL_BODY_RE = re.compile(
    r"^(?:0(?:\.0)?(?:_?[A-Za-z0-9]+)?|false|true|None|\(\)|\{\}|vec!\[\]|Vec::new\(\)|"
    r"String::new\(\)|Self::default\(\)|Default::default\(\)|Ok\(\(\)\))$"
)
_DISCARD_RE = re.compile(r"let\s+_\s*=\s*[^;]*;")
_DOC_SKEL_FN_RE = re.compile(r"骨架期[^。\n]*Unsupported")
_DOC_SKEL_TYPE_RE = re.compile(r"骨架期[^。\n]*(?:空预览|只是编号|先只|只定义|只有结构)")


def _top_brace(text: str) -> int:
    """第一个处于 `()` / `[]` 之外的 `{` 下标；没有返回 -1。"""
    depth = 0
    for idx, ch in enumerate(text):
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
        elif ch == "{" and depth == 0:
            return idx
    return -1


def _match_brace(text: str, open_idx: int) -> int:
    depth = 0
    for idx in range(open_idx, len(text)):
        if text[idx] == "{":
            depth += 1
        elif text[idx] == "}":
            depth -= 1
            if depth == 0:
                return idx
    return -1


def _strip_outer_braces(text: str) -> str:
    s = text.strip()
    while s.startswith("{") and _match_brace(s, 0) == len(s) - 1:
        s = s[1:-1].strip()
    return s


def _top_semi_chunks(text: str) -> tuple[list[str], bool]:
    """按顶层 `;` 切分；返回（各段, 是否以 `;` 收尾）。"""
    chunks: list[str] = []
    depth = 0
    start = 0
    for idx, ch in enumerate(text):
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        elif ch == ";" and depth == 0:
            chunks.append(text[start:idx])
            start = idx + 1
    rest = text[start:]
    ended = rest.strip() == ""
    if not ended:
        chunks.append(rest)
    return chunks, ended


def _top_semi_count(text: str) -> int:
    return len(_top_semi_chunks(text)[0])


def classify_fn(doc: str, body: str, has_body: bool, in_trait: bool = False) -> str:
    """返回 "skel" 或 "done"。`body` 是掩码（注释、字符串已抹掉）后的函数体原文。

    `in_trait=True` 表示 trait 的默认实现：`let _ = …; None` / `0` 这类「无组 / 默认行为」
    是刻意兜底，不算骨架。
    """
    if not has_body:
        return "done"
    flat = one_line(body)
    if "todo!(" in flat or "unimplemented!(" in flat:
        return "skel"
    if _DOC_SKEL_FN_RE.search(doc or ""):
        return "skel"
    inner = _strip_outer_braces(flat)
    had_discard = bool(_DISCARD_RE.search(inner))
    if had_discard:
        inner = _DISCARD_RE.sub("", inner).strip()
    # 剥开头校验守卫：`if cond { return ...; }`（块里只有一条 return）
    changed = True
    while changed:
        changed = False
        if not re.match(r"if\b", inner):
            break
        b = _top_brace(inner)
        if b < 0:
            break
        e = _match_brace(inner, b)
        if e < 0:
            break
        block = inner[b + 1 : e].strip()
        if re.fullmatch(r"return\b[^;]*;", block) and _top_semi_count(block) == 1:
            inner = inner[e + 1 :].strip()
            changed = True
    chunks, _ended = _top_semi_chunks(inner)
    tail = chunks[-1].strip() if chunks else ""
    if tail.startswith("return "):
        tail = tail[len("return ") :].strip()
    if tail.startswith("Err(") and "Unsupported" in tail:
        return "skel"
    if had_discard and not in_trait:
        leftover = _strip_outer_braces(inner)
        if leftover == "" or _TRIVIAL_BODY_RE.match(leftover):
            return "skel"
    return "done"


def classify_type(doc: str, method_statuses: list[str]) -> str:
    if method_statuses and all(s == "skel" for s in method_statuses):
        return "skel"
    if _DOC_SKEL_TYPE_RE.search(doc or ""):
        return "skel"
    return "done"


def fn_body(lines: list[str], start: int) -> tuple[str, bool]:
    """取 `start` 行起一个 fn 的块体（掩码文本）；`;` 收尾（无体）返回 ("", False)。"""
    depth = 0
    started = False
    brace = 0
    parts: list[str] = []
    for i in range(start, len(lines)):
        masked = mask_line(lines[i])
        if not started:
            cut = -1
            for j, ch in enumerate(masked):
                if ch in "([":
                    depth += 1
                elif ch in ")]":
                    depth -= 1
                elif ch == ";" and depth == 0:
                    return "", False
                elif ch == "{" and depth == 0:
                    cut = j
                    break
            if cut < 0:
                continue
            started = True
            rest = masked[cut:]
            parts.append(rest)
            brace = rest.count("{") - rest.count("}")
            if brace <= 0:
                break
        else:
            parts.append(masked)
            brace += masked.count("{") - masked.count("}")
            if brace <= 0:
                break
    return "\n".join(parts), started


def scan_file(path: str) -> list[tuple[tuple[str, ...], Item]]:
    """扫描一个 `.rs` 文件，返回 `[(内联模块路径, Item), ...]`。"""
    with open(path, encoding="utf-8") as fh:
        lines = strip_comments(fh.read()).splitlines()
    items: list[tuple[tuple[str, ...], Item]] = []
    doc: list[str] = []
    depth = 0
    scopes: list[dict] = []  # {open, kind: impl|trait|mod, name}
    expect_test = False

    def mod_suffix() -> tuple[str, ...]:
        return tuple(s["name"] for s in scopes if s["kind"] == "mod")

    def owner_name() -> str:
        for s in reversed(scopes):
            if s["kind"] in ("impl", "trait"):
                return s["name"]
        return ""

    i = 0
    while i < len(lines):
        line = lines[i]
        stripped = line.strip()

        if stripped.startswith("///") or stripped.startswith("//!"):
            doc.append(stripped[3:].strip())
            i += 1
            continue
        if stripped.startswith("#["):
            if CFG_TEST_RE.search(stripped.replace(" ", "")):
                expect_test = True
            i += 1
            continue
        if not stripped:
            i += 1
            continue
        if expect_test:
            expect_test = False
            i = item_end(lines, i) + 1
            doc = []
            continue

        masked = mask_line(line)

        # 内联模块（如 `pub mod prelude { ... }`）：压栈，里面的条目记到该模块名下。
        mm = INLINE_MOD_RE.match(masked)
        if mm:
            scopes.append({"open": depth, "kind": "mod", "name": mm.group(1)})
            depth += brace_delta(masked)
            pop_scopes(scopes, depth)
            doc = []
            i += 1
            continue

        # 再导出 `pub use ...;`
        if PUB_USE_RE.match(masked):
            sig, end = parse_signature(lines, i, "use")
            items.append(
                (mod_suffix(), Item("use", "", sig + ";", " ".join(doc).strip(), "", i + 1))
            )
            doc = []
            for li in range(i, min(end, len(lines) - 1) + 1):
                depth += brace_delta(mask_line(lines[li]))
            i = end + 1
            pop_scopes(scopes, depth)
            continue

        m = PUB_RE.match(masked)
        if m:
            kind, name = m.group(1), m.group(2)
            sig, end = parse_signature(lines, i, kind)
            members: list[str] = []
            if kind in ("struct", "enum", "union"):
                members, end = collect_members(lines, i)
            owner = owner_name()
            doc_text = " ".join(doc).strip()
            status = "done"
            if kind == "fn":
                sig = re.sub(r"^pub\s+(?:const\s+|unsafe\s+|async\s+)*fn\s+" + re.escape(name), name, sig)
                body_text, has_body = fn_body(lines, i)
                status = classify_fn(doc_text, body_text, has_body)
            else:
                sig = re.sub(r"^pub\s+", "", sig)
            items.append(
                (mod_suffix(), Item(kind, name, sig, doc_text, owner, i + 1, members, status))
            )
            doc = []
            before = depth
            for li in range(i, min(end, len(lines) - 1) + 1):
                depth += brace_delta(mask_line(lines[li]))
            if kind == "trait":
                scopes.append({"open": before, "kind": "trait", "name": name})
            i = end + 1
            pop_scopes(scopes, depth)
            continue

        if scopes and scopes[-1]["kind"] == "trait":
            tm = TRAIT_MEMBER_RE.match(masked)
            if tm:
                kind, name = tm.group(1), tm.group(2)
                sig, end = parse_signature(lines, i, kind)
                sig = re.sub(r"^(?:pub\s+)?(fn|type|const)\s+" + re.escape(name), name, sig)
                doc_text = " ".join(doc).strip()
                status = "done"
                if kind == "fn":
                    body_text, has_body = fn_body(lines, i)
                    status = classify_fn(doc_text, body_text, has_body, in_trait=True)
                items.append(
                    (mod_suffix(), Item(kind, name, sig, doc_text, scopes[-1]["name"], i + 1, [], status))
                )
                doc = []
                for li in range(i, min(end, len(lines) - 1) + 1):
                    depth += brace_delta(mask_line(lines[li]))
                i = end + 1
                pop_scopes(scopes, depth)
                continue

        if IMPL_HEAD_RE.match(masked):
            owner = impl_owner(masked)
            if owner:
                scopes.append({"open": depth, "kind": "impl", "name": owner})
            depth += brace_delta(masked)
            pop_scopes(scopes, depth)
            doc = []
            i += 1
            continue

        depth += brace_delta(masked)
        pop_scopes(scopes, depth)
        doc = []
        i += 1
    return items


def child_dir(file_path: str) -> str:
    """非 lib/mod/main 的文件，其子模块目录是 `<文件名去扩展名>/`（Rust 规则）。"""
    folder, base = os.path.split(file_path)
    stem = os.path.splitext(base)[0]
    if stem in ("lib", "mod", "main"):
        return folder
    return os.path.join(folder, stem)


_PATH_MOD_RE = re.compile(
    r'#\[path\s*=\s*"([^"]+)"\s*\](?:\s*#\[[^\]]*\])*\s*'
    r"(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*;"
)
_BARE_MOD_RE = re.compile(r"(?:^|\n)\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*;")
_INLINE_MOD_RE = re.compile(r"(?:^|\n)\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*\{")


def walk_mods(
    text: str, attr_dir: str, mod_dir: str, prefix: list[str], out: dict[str, list[str]]
) -> None:
    """把一份源码的 `mod` 声明解析成 `{文件绝对路径: 模块路径}`。

    按 Rust 规则：`#[path]` 相对**声明所在文件**的目录；裸 `mod x;` 找
    `x.rs` / `x/mod.rs`；内联块 `mod x { ... }` 递归进去（本项目无嵌套，够用）。
    """
    text = strip_comments(text)

    # 1. `#[path = "..."] mod x;` —— 显式路径，最可靠，目录名不代表模块名。
    for m in _PATH_MOD_RE.finditer(text):
        rel, name = m.group(1), m.group(2)
        target = os.path.normpath(os.path.join(attr_dir, rel))
        out[target] = prefix + [name]
        if os.path.exists(target):
            with open(target, encoding="utf-8") as fh:
                walk_mods(
                    fh.read(), os.path.dirname(target), child_dir(target), prefix + [name], out
                )

    # 2. 内联块 `mod x { ... }` —— 括号配平后递归。
    for m in _INLINE_MOD_RE.finditer(text):
        name = m.group(1)
        start = text.find("{", m.start())
        depth, i = 0, start
        while i < len(text):
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        walk_mods(text[start + 1 : i], attr_dir, os.path.join(mod_dir, name), prefix + [name], out)

    # 3. 裸 `mod x;` —— 默认路径规则（已带 #[path] 的先去干净，免得重复）。
    bare = _PATH_MOD_RE.sub("", text)
    for m in _BARE_MOD_RE.finditer(bare):
        name = m.group(1)
        target = None
        for cand in (
            os.path.join(mod_dir, name + ".rs"),
            os.path.join(mod_dir, name, "mod.rs"),
        ):
            if os.path.exists(cand):
                target = os.path.normpath(cand)
                break
        if target is None:
            continue
        out[target] = prefix + [name]
        with open(target, encoding="utf-8") as fh:
            walk_mods(
                fh.read(), os.path.dirname(target), child_dir(target), prefix + [name], out
            )


def build_module_map(crate_root: str) -> dict[str, list[str]]:
    """从 `src/lib.rs`（没有就读 `main.rs`）出发，建整棵模块树。"""
    for root_name in ("lib.rs", "main.rs"):
        root = os.path.join(crate_root, "src", root_name)
        if os.path.exists(root):
            out: dict[str, list[str]] = {}
            with open(root, encoding="utf-8") as fh:
                walk_mods(fh.read(), os.path.dirname(root), os.path.dirname(root), [], out)
            return out
    return {}


def module_path(path: str, crate_root: str, mod_map: dict[str, list[str]]) -> list[str]:
    """文件 → 模块路径。根 `lib.rs`/`main.rs` 是 crate 根（空路径），其余查表，查不到按目录名猜。"""
    src_dir = os.path.join(crate_root, "src")
    if os.path.dirname(os.path.normpath(path)) == os.path.normpath(src_dir) and os.path.basename(
        path
    ) in ("lib.rs", "main.rs"):
        return []
    hit = mod_map.get(os.path.normpath(path))
    if hit:
        return hit
    rel = os.path.relpath(path, src_dir)
    parts = rel.replace("\\", "/").split("/")
    names = [re.sub(r"^\d+_", "", p) for p in parts[:-1]]
    names.append(re.sub(r"^\d+_", "", os.path.splitext(parts[-1])[0]))
    names = [n for n in names if n != "src"]
    out: list[str] = []
    for n in names:
        if not out or out[-1] != n:
            out.append(n)
    return out


def slug(text: str) -> str:
    """GitHub 标题锚点：小写、去标点（保留字母数字下划线与连字符）、空格转连字符。"""
    return re.sub(r"[^\w\- ]", "", text.lower()).replace(" ", "-")


def shorten(sig: str, kind: str, limit: int = 220) -> str:
    """超长签名收成可读的短形态：常量只留类型（值收成 `= …`），其余在分隔符处截断。"""
    if len(sig) <= limit:
        return sig
    if kind in ("const", "static"):
        masked = mask_line(sig)
        depth = 0
        for j, ch in enumerate(masked):
            if ch in "([{<":
                depth += 1
            elif ch in ")]}>":
                depth -= 1
            elif ch == "=" and depth == 0:
                return sig[:j].rstrip() + " = …"
    cut = sig.rfind(", ", 0, limit)
    if cut < limit // 2:
        cut = sig.rfind(" ", 0, limit)
    if cut < limit // 2:
        cut = limit
    return sig[:cut].rstrip().rstrip(",") + " …"


def kind_of_stats(items: list[Item]) -> tuple[int, int, int, int, int]:
    fns = sum(1 for it in items if it.kind == "fn")
    types = sum(1 for it in items if it.kind in ("struct", "enum", "trait", "union", "type"))
    consts = sum(1 for it in items if it.kind in ("const", "static"))
    uses = sum(1 for it in items if it.kind == "use")
    return len(items), fns, types, consts, uses


def status_of_stats(items: list[Item]) -> tuple[int, int]:
    skel = sum(1 for it in items if it.status == "skel")
    return len(items) - skel, skel


def apply_type_status(modules: "OrderedDict[str, list[Item]]") -> None:
    """类型骨架判定：名下方法全骨架（≥1）或文档写明骨架期占位。"""
    owners: dict[str, list[str]] = {}
    for items in modules.values():
        for it in items:
            if it.kind == "fn" and it.owner:
                owners.setdefault(it.owner, []).append(it.status)
    for items in modules.values():
        for it in items:
            if it.kind in ("struct", "enum", "union", "trait", "type"):
                it.status = classify_type(it.doc, owners.get(it.name, []))


def package_name(crate_root: str) -> str:
    """从 Cargo.toml 读 `[package] name`（读不到就退回目录名）。"""
    manifest = os.path.join(crate_root, "Cargo.toml")
    try:
        with open(manifest, encoding="utf-8") as fh:
            in_package = False
            for line in fh:
                stripped = line.strip()
                if stripped.startswith("["):
                    in_package = stripped == "[package]"
                    continue
                if in_package:
                    m = re.match(r'name\s*=\s*"([^"]+)"', stripped)
                    if m:
                        return m.group(1)
    except OSError:
        pass
    return os.path.basename(crate_root)


def scan_crate(crate_root: str, display: str, out_dir: str, usage_link: str):
    """扫一个 crate，写 `<out_dir>/<display>.md`，返回索引行。"""
    files: list[str] = []
    for base, _dirs, names in os.walk(os.path.join(crate_root, "src")):
        for name in names:
            if name.endswith(".rs"):
                files.append(os.path.join(base, name))
    # 根文件（lib.rs / main.rs）放最前，其余按路径排序
    root_file = os.path.join(crate_root, "src", "lib.rs")
    files.sort(key=lambda p: (os.path.normpath(p) != os.path.normpath(root_file), p))
    modules: "OrderedDict[str, list[Item]]" = OrderedDict()
    mod_files: "dict[str, list[str]]" = {}
    mod_map = build_module_map(crate_root)
    for path in files:
        base_mod = module_path(path, crate_root, mod_map)
        rel = os.path.relpath(path, crate_root).replace("\\", "/")
        for suffix, it in scan_file(path):
            mod = "::".join(base_mod + list(suffix))
            modules.setdefault(mod, []).append(it)
            mod_files.setdefault(mod, [])
            if rel not in mod_files[mod]:
                mod_files[mod].append(rel)
    apply_type_status(modules)
    total_items = fns = types = consts = uses = done = skel = 0
    for items in modules.values():
        _c, f, t, k, u = kind_of_stats(items)
        d, s = status_of_stats(items)
        total_items += len(items)
        fns += f
        types += t
        consts += k
        uses += u
        done += d
        skel += s

    with open(os.path.join(out_dir, f"{display}.md"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write(f"# {display} API\n\n")
        fh.write(
            f"模块 {len(modules)} 个 / 函数 {fns} 个 / 类型 {types} 个 / 常量 {consts} 个 / 再导出 {uses} 个；"
            f"✅️完成 {done} 条 / ❌️骨架 {skel} 条。\n\n"
        )
        fh.write(
            "口径：只列 `pub` 项、trait 方法与 `pub use` 再导出；函数写 `名字(参数) -> 返回`（方法带 `类型::` 前缀），"
            "类型写定义头与字段名，再导出写整行 `pub use …;`。"
            "标记：`✅️完成` = 有实现，`❌️骨架` = 函数体无条件返回 `Unsupported` / `todo!` / 空占位，"
            f"或类型名下方法全为骨架（判定规则见 [`00_使用说明.md`]({usage_link})）。\n\n"
        )
        if not modules:
            fh.write("本库目前没有 `pub` 项（空壳 crate，模块表待定，见库内文档）。\n")
        else:
            # 模块目录
            fh.write("## 模块目录\n\n")
            fh.write(
                "| 模块 | 条目 | 完成 | 骨架 | 类型 | 函数 | 常量 | 再导出 |\n"
                "|---|---:|---:|---:|---:|---:|---:|---:|\n"
            )
            for mod, items in modules.items():
                mod_display = f"{display}::{mod}" if mod else display
                count, f, t, k, u = kind_of_stats(items)
                d, s = status_of_stats(items)
                fh.write(
                    f"| [`{mod_display}`](#{slug(mod_display)}) | {count} | {d} | {s} | {t} | {f} | {k} | {u} |\n"
                )
            fh.write("\n")
            for mod, items in modules.items():
                mod_display = f"{display}::{mod}" if mod else display
                count, f, t, k, u = kind_of_stats(items)
                d, s = status_of_stats(items)
                fh.write(f"## `{mod_display}`\n\n")
                meta = (
                    f"共 {count} 条（✅️完成 {d} / ❌️骨架 {s}；"
                    f"类型 {t} / 函数 {f} / 常量 {k} / 再导出 {u}）"
                )
                if mod in mod_files and mod_files[mod]:
                    meta = "文件：" + "、".join(f"`{p}`" for p in mod_files[mod]) + " · " + meta
                fh.write(meta + "\n\n")
                for it in items:
                    if it.kind == "fn":
                        sig = f"{it.owner}::{it.sig}" if it.owner else it.sig
                        fh.write("```rust\n" + sig + "\n```\n")
                    elif it.kind == "use":
                        fh.write("```rust\n" + it.sig + "\n```\n")
                    else:
                        head = shorten(it.sig, it.kind)
                        fh.write("```rust\n" + head + "\n```\n")
                        if it.members:
                            fh.write("成员：" + ", ".join(f"`{m}`" for m in it.members) + "\n")
                    mark = "✅️完成" if it.status == "done" else "❌️骨架"
                    fh.write(mark + (f" · {it.doc}" if it.doc else "") + "\n")
                    fh.write("\n")
    print(
        f"{display}: 模块 {len(modules)} / 条目 {total_items} / 函数 {fns} / 类型 {types} / 常量 {consts} / 再导出 {uses} "
        f"/ ✅️完成 {done} / ❌️骨架 {skel}"
    )
    return (display, len(modules), fns, types, consts, uses, done, skel)


def write_index(out_dir: str, title: str, intro: str, rows, usage_link: str) -> None:
    with open(os.path.join(out_dir, "00_索引.md"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write(f"# {title}\n\n")
        fh.write(intro + "\n\n")
        fh.write(f"看法、重跑方式与 `✅️完成` / `❌️骨架` 的判定口径见 [`00_使用说明.md`]({usage_link})。\n\n")
        fh.write(
            "| 层 | 库 | 模块 | 函数 | 类型 | 常量 | 再导出 | ✅️完成 | ❌️骨架 | 明细 |\n"
            "|---|---|---|---|---|---|---|---|---|---|\n"
        )
        for crate, mods, fns, types, consts, uses, done, skel in rows:
            layer = crate.split("_")[0]
            fh.write(
                f"| `{layer}` | `{crate}` | {mods} | {fns} | {types} | {consts} | {uses} | {done} | {skel} | "
                f"[{crate}.md]({crate}.md) |\n"
            )
        total = [sum(r[i] for r in rows) for i in (1, 2, 3, 4, 5, 6, 7)]
        fh.write(
            f"| **合计** | {len(rows)} 个库 | {total[0]} | {total[1]} | {total[2]} | {total[3]} | {total[4]} | "
            f"{total[5]} | {total[6]} | — |\n"
        )
        layers: "OrderedDict[str, list[int]]" = OrderedDict()
        for crate, _mods, _fns, _types, _consts, _uses, done, skel in rows:
            layer = crate.split("_")[0]
            row = layers.setdefault(layer, [0, 0, 0, 0])
            row[0] += 1
            row[1] += done
            row[2] += skel
            row[3] += done + skel
        fh.write("\n## 完成度总览\n\n")
        fh.write("| 层 | 库数 | 条目 | ✅️完成 | ❌️骨架 | 完成率 |\n|---|---:|---:|---:|---:|---:|\n")
        all_done = all_skel = 0
        for layer, (n, d, s, t) in layers.items():
            all_done += d
            all_skel += s
            rate = f"{d / t * 100:.1f}%" if t else "—"
            fh.write(f"| `{layer}` | {n} | {t} | {d} | {s} | {rate} |\n")
        all_total = all_done + all_skel
        rate = f"{all_done / all_total * 100:.1f}%" if all_total else "—"
        fh.write(
            f"| **合计** | {len(rows)} | {all_total} | {all_done} | {all_skel} | {rate} |\n"
        )


def main() -> int:
    os.makedirs(OUT, exist_ok=True)
    os.makedirs(SDK_OUT, exist_ok=True)
    os.makedirs(ENGINE_OUT, exist_ok=True)

    # ① SDK：01_geom23/lN_geom23_*（文档名沿用目录名 `lN_geom23_*`）
    sdk_crates = sorted(
        d
        for d in os.listdir(SDK)
        if os.path.isdir(os.path.join(SDK, d)) and os.path.exists(os.path.join(SDK, d, "Cargo.toml"))
    )
    sdk_rows = [
        scan_crate(os.path.join(SDK, crate), crate, SDK_OUT, USAGE_LINK) for crate in sdk_crates
    ]
    write_index(
        SDK_OUT,
        "geom23 SDK API 索引",
        "由 `02_API/00_工具/api_scan.py` 从 `01_geom23/*/src` 扫出，改完代码重跑即可。",
        sdk_rows,
        USAGE_LINK,
    )

    # ② 引擎：03_engine/*（文档名用 Cargo.toml 的包名，如 `geom23_studio`）
    engine_dirs = sorted(
        d
        for d in os.listdir(ENGINE)
        if os.path.isdir(os.path.join(ENGINE, d)) and os.path.exists(os.path.join(ENGINE, d, "Cargo.toml"))
    )
    engine_rows = []
    for crate in engine_dirs:
        crate_root = os.path.join(ENGINE, crate)
        display = package_name(crate_root)
        engine_rows.append(scan_crate(crate_root, display, ENGINE_OUT, SDK_USAGE_LINK))
    write_index(
        ENGINE_OUT,
        "geom23 引擎 API 索引",
        "由 `02_API/00_工具/api_scan.py` 从 `03_engine/*/src` 扫出，改完代码重跑即可（只列引擎对外 `pub` 项）。",
        engine_rows,
        SDK_USAGE_LINK,
    )

    # ③ 根索引：只做两分区入口与汇总，不把明细平铺到 02_API 根目录
    def summary(rows):
        return [sum(r[i] for r in rows) for i in (1, 2, 3, 4, 5, 6, 7)]

    with open(os.path.join(OUT, "00_索引.md"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("# geom23 API 索引\n\n")
        fh.write("由 `02_API/00_工具/api_scan.py` 从 `01_geom23/*/src`（SDK）与 `03_engine/*/src`（引擎）扫出，改完代码重跑即可。\n\n")
        fh.write(f"看法、重跑方式与 `✅️完成` / `❌️骨架` 的判定口径见 [`00_使用说明.md`](01_geom23_SDK_API/{USAGE_LINK})。\n\n")
        fh.write("| 分区 | 库数 | 模块 | 函数 | 类型 | 常量 | 再导出 | ✅️完成 | ❌️骨架 | 明细 |\n")
        fh.write("|---|---:|---:|---:|---:|---:|---:|---:|---:|---|\n")
        for name, rows, link in (
            ("SDK（`01_geom23`）", sdk_rows, "01_geom23_SDK_API/00_索引.md"),
            ("引擎（`03_engine`）", engine_rows, "02_geom23_engine_API/00_索引.md"),
        ):
            s = summary(rows)
            fh.write(
                f"| {name} | {len(rows)} | {s[0]} | {s[1]} | {s[2]} | {s[3]} | {s[4]} | {s[5]} | {s[6]} | "
                f"[{link}]({link}) |\n"
            )
        all_rows = sdk_rows + engine_rows
        s = summary(all_rows)
        fh.write(
            f"| **合计** | {len(all_rows)} | {s[0]} | {s[1]} | {s[2]} | {s[3]} | {s[4]} | {s[5]} | {s[6]} | — |\n"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())