#!/usr/bin/env python3
"""去掉 `.rs` 注释里指向已废止分散文档的「篇号 + 节号」。

2026-12-16 单规范收口后，`12`–`16` 的旧设计规范、`30`/`40`/`50`/`60`/`70`/`80` 功能支持、
`82`/`84`/`88`/`89`/`90` 号清单都已归档（处置表见 `03_geom23 USD 规范.md` §28），
读者按号找不到原文。本脚本按台账「注释里还有约 275 处废止篇号」一条的口径处理：

- **只删号、留结论**：`（89 §10 第 2 条：碎片与泄漏分开判）` → `（碎片与泄漏分开判）`；
- 现行文档 `03`–`11` 的引用一律不动（`03 §29`、`04 §2`、`08_API清单.md` … 都是合法落点）；
- 只碰注释文本：匹配位置必须在 `//` 之后，且不在字符串字面量里；
- 删完只剩标点的括号整段丢掉，连着标点的残留（`：：`、`，,`、`、、`）收成一个。

用法（仓库根目录）：

    python tools\\docfmt\\strip_doc_refs.py --dry                  # 全仓 .rs 只看结果不写盘
    python tools\\docfmt\\strip_doc_refs.py --dry 01_geom23_sdk        # 只看某个目录
    python tools\\docfmt\\strip_doc_refs.py 03_geom23_demo 02_geom23_toolkit

写盘前把原文件按相对路径拷进 `temporary_files\\strip-doc-refs-<时间戳>\\`，要回滚直接拷回去。
同一份文件反复跑结果不变（幂等：删完就没有可匹配的篇号了）。
"""

from __future__ import annotations

import re
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TMP = ROOT / "temporary_files"

SKIP_DIRS = {"target", "vendor", "temporary_files", "geom23_cache", ".git", ".vscode", "release"}

DOCNUM = r"(?<![\d§])(?:1[2-9]|[2-9]\d)(?!\d)"      # 12–99：现行文档只有 00–11
CN_NUM = r"[0-9一二三四五六七八九十]{1,3}"
SEC = (
    rf"§\s*[0-9一二三四五六七八九十]+(?:之[一二三四五六七八九十]+)?"
    rf"(?:[.\-–][0-9]+)*(?:[a-z][0-9]*(?:\.[0-9]+)*)?"
)
ART = rf"(?:第\s*{CN_NUM}\s*条|条\s*{CN_NUM}|{CN_NUM}\s*条)"
BIAN = rf"第\s*{CN_NUM}\s*编"

# 「篇号 §节号」：`89 §10`、`（`50` §9）`、`18 第二编 §五`、`80 §3.3 第 2 条`、`21 §3b.1`、`21 §三之二`
CITE = re.compile(
    rf"(?:"
    rf"`?{DOCNUM}\s*`?\s*(?:{BIAN}\s*)?`?\s*{SEC}"  # 篇号 [编] §节
    rf"|`?(?:{DOCNUM}\s*)?`?\s*{BIAN}\s*(?:`?\s*{SEC})?"  # [篇号] 编 [§节]
    rf"|`?{DOCNUM}\s*号\s*(?:清单|规范|文档)"  # NN 号清单 / 规范
    rf")(?:[ /／·、]{{1,3}}\s*{SEC})?(?:\s*{ART})?(?:\s*[、,]\s*{ART})?"
)

EMPTY_BRACKET = [
    # 全角括号才可能是「只剩引用的括注」；半角 `()` 在注释里多是函数调用 `len()`，一律不碰
    re.compile(r"（\s*[，,、：:；;]?[\s，,、：:；;]*）"),
    re.compile(r"（\s*(?:见|详见|参见|按|依据|照)\s*[\s，,、：:；;]*）"),
    # 只删号会剩下「（条 4）」「（红线 4）」「（第 2 条）」这类空壳，一并丢掉
    re.compile(r"（\s*(?:条|红线)\s*[0-9一二三四五六七八九十、]+\s*）"),
    re.compile(r"（\s*第\s*[0-9一二三四五六七八九十]+\s*条\s*）"),
]
TIDY = [
    (re.compile(r"、\s*、"), "、"),
    (re.compile(r"，\s*，"), "，"),
    (re.compile(r"：\s*："), "："),
    (re.compile(r"，\s*([。）])"), r"\1"),
    (re.compile(r"\s+(）)"), r"\1"),
    (re.compile(r"（\s*[，、：]"), "（"),
    (re.compile(r"见\s*（\s*）"), ""),
    (re.compile(r"(?<=[：，。（、])\s+(?=[\u4e00-\u9fff])"), ""),
    (re.compile(r"(?<=[\u4e00-\u9fff])\s{2,}(?=[\u4e00-\u9fff])"), ""),
    (re.compile(r"(?<=[\u4e00-\u9fff]) (?=[\u4e00-\u9fff])"), ""),
]
# 注释起始符后面残留的标点：`//：延迟回收…` → `// 延迟回收…`；`/// 。判据…` → `/// 判据…`
HEAD_PUNCT = re.compile(r"^(//[/!]?)\s*[：:，,、；;。]\s*")


def in_string(line: str, pos: int) -> bool:
    """匹配点是否落在字符串字面量里（引号奇数个即在串内）。"""
    return line.count('"', 0, pos) % 2 == 1


def in_code_span(line: str, pos: int) -> bool:
    """匹配点是否落在 `…` 里（反引号奇数个即在段内）。

    引用自己带反引号的写法（`` `50` §9 ``）从反引号处起匹配、奇偶为偶，不算落进段里；
    `` …md 第三编` `` 这种才是真落在段内，跳过不动。
    """
    return line.count("`", 0, pos) % 2 == 1


def clean_line(line: str) -> tuple[str, int]:
    """返回（新行，删掉的篇号个数）。不动非注释行。"""
    cut = line.find("//")
    if cut < 0:
        return line, 0  # 没有行注释：不碰（块注释另由人工看）
    head, body = line[:cut], line[cut:]
    n = 0

    def sub(m: re.Match[str]) -> str:
        nonlocal n
        if in_string(body, m.start()) or in_code_span(body, m.start()):
            return m.group(0)
        n += 1
        return ""

    for pat in (CITE,):
        body = pat.sub(sub, body)
    if n == 0:
        return line, 0

    for pat in EMPTY_BRACKET:
        body = pat.sub("", body)
    for pat, rep in TIDY:
        body = pat.sub(rep, body)
    body = HEAD_PUNCT.sub(r"\1 ", body)
    body = re.sub(r"[ \t]+$", "", body)
    if re.fullmatch(r"//[/!]?\s*", body):
        body = ""  # 整行只剩空注释：这一行本来就是纯引用
    return head + body, n


def collect(args: list[str]) -> list[Path]:
    roots = [Path(a) for a in args] or [ROOT]
    out: list[Path] = []
    for r in roots:
        r = r if r.is_absolute() else ROOT / r
        if r.is_file():
            out.append(r)
            continue
        for p in r.rglob("*.rs"):
            if any(part in SKIP_DIRS for part in p.relative_to(ROOT).parts[:-1]):
                continue
            out.append(p)
    return sorted(set(out))


def main(argv: list[str]) -> int:
    dry = "--dry" in argv
    args = [a for a in argv[1:] if not a.startswith("--")]
    files = collect(args)
    if not files:
        print("没找到 .rs")
        return 1

    stamp = datetime.now().strftime("%Y%m%d-%H%M")
    backdir = TMP / f"strip-doc-refs-{stamp}"
    total_lines = total_files = removed = 0
    for p in files:
        raw = p.read_text(encoding="utf-8")
        crlf = "\r\n" in raw
        lines = raw.replace("\r\n", "\n").split("\n")
        new_lines: list[str] = []
        changed: list[tuple[int, str, str]] = []
        for i, line in enumerate(lines, 1):
            new, n = clean_line(line)
            if n:
                removed += n
                if new == "":
                    changed.append((i, line, "<整行删除：只剩篇号>"))
                    continue
                changed.append((i, line, new))
            new_lines.append(new)
        if not changed:
            continue
        total_files += 1
        total_lines += len(changed)
        rel = p.relative_to(ROOT)
        print(f"\n=== {rel}  ({len(changed)} 行) ===")
        for i, old, new in changed:
            print(f"  {i}: - {old.strip()[:150]}")
            print(f"  {i}: + {new.strip()[:150]}")
        if dry:
            continue
        back = backdir / rel
        back.parent.mkdir(parents=True, exist_ok=True)
        back.write_bytes(raw.encode("utf-8"))
        text = "\n".join(new_lines)
        if crlf:
            text = text.replace("\n", "\r\n")
        p.write_text(text, encoding="utf-8", newline="")

    print(
        f"\n{'[dry] ' if dry else ''}篇号 {removed} 处 · 涉及 {total_files} 文件 / {total_lines} 行"
    )
    if removed and not dry:
        print(f"上一版在 {backdir.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
