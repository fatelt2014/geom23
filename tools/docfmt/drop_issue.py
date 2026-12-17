#!/usr/bin/env python3
"""按关键词删条目：台账里修完的条目不标状态、不归档，整块删掉。

    python tools\\docfmt\\drop_issue.py 三路 MIS 分母     # 删「问题」那行含这串字的条目
    python tools\\docfmt\\drop_issue.py --list            # 先看看有哪些条
    python tools\\docfmt\\drop_issue.py 太阳角直径 --dry   # 只看结果不写盘

没有编号这回事，所以按「问题」那行认条目：给几个关键词，命中几条删几条。
规矩：
- 整块删（五字段一起走），其余条目不动、不重排；
- 只删条目，不删分类：某类条目删空了，`## 类目` 照旧留着，分类按管线定死、不随条目死活增减；
- 删前把上一版整份拷进 `temporary_files\\`，要回查去那儿翻；
- 删完把顶栏那行统计按实际条目重算（`未修` / `在修…`）。
"""

from __future__ import annotations

import re
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_DOC = ROOT / "00_doc" / "00_必读" / "09_问题清单.md"
TMP = ROOT / "temporary_files"

ENTRY_RE = re.compile(r"^\*\*(?:(?:R)?\d+\.\s*)?问题\*\*[：:](.*)$")
HEAD_RE = re.compile(r"^(#{2,3})\s+(\S.*)$")
STAT_RE = re.compile(r"^> 台账：.*$", re.MULTILINE)


def main(argv: list[str]) -> int:
    dry = "--dry" in argv
    listing = "--list" in argv
    args = [a for a in argv[1:] if not a.startswith("--")]

    path = DEFAULT_DOC
    keys: list[str] = []
    for a in args:
        if a.lower().endswith(".md"):
            path = Path(a)
        else:
            keys.append(a)

    text = path.read_text(encoding="utf-8").replace("\r\n", "\n")
    lines = text.split("\n")

    # 切块：条目块 + 非条目行
    seq: list[object] = []
    i = 0
    while i < len(lines):
        m = ENTRY_RE.match(lines[i])
        if not m:
            seq.append(lines[i])
            i += 1
            continue
        j = i + 1
        while j < len(lines) and not ENTRY_RE.match(lines[j]) and not HEAD_RE.match(lines[j]):
            j += 1
        block = lines[i:j]
        while block and block[-1].strip() == "":
            block.pop()
        seq.append(block)
        i = j

    if listing:
        for b in seq:
            if isinstance(b, list):
                print("-", ENTRY_RE.match(b[0]).group(1).strip()[:60])
        return 0
    if not keys:
        print("要删哪条？给「问题」里的几个字，例：python tools\\docfmt\\drop_issue.py 三路 MIS 分母")
        return 2

    kept: list[object] = []
    dropped: list[str] = []
    for b in seq:
        if isinstance(b, list):
            head = ENTRY_RE.match(b[0]).group(1).strip()
            if any(k in head for k in keys):
                dropped.append(head)
                continue
        kept.append(b)

    # 只删条目、不删分类标题（原「删空节」逻辑已废弃）
    # 只删条目，分类标题一律留着：某类条目删空了，`## 类目` 仍在原位（分类按管线定死，不随条目增减）
    flat: list[str] = []
    for item in kept:
        if isinstance(item, list):
            flat.extend(item + [""])
        else:
            flat.append(item)
    new = re.sub(r"\n{3,}", "\n\n", "\n".join(flat)).rstrip("\n") + "\n"

    # 顶栏统计按实际条目重算
    body_lines = new.split("\n")
    total = len([1 for l in body_lines if ENTRY_RE.match(l)])
    doing = len([1 for l in body_lines if re.match(r"^\*\*状态\*\*[：:]\s*在修", l)])
    stat = f"> 台账：问题 {total} 条 · 在修… {doing} 条 · 未修 {total - doing} 条。"
    if STAT_RE.search(new):
        new = STAT_RE.sub(stat, new, count=1)
    else:
        new = new.replace("\n", f"\n\n{stat}\n", 1)

    if dry:
        print(new)
        print(f"# 会删 {len(dropped)} 条：{'；'.join(x[:24] for x in dropped) or '—'}", file=sys.stderr)
        return 0
    if not dropped:
        print(f"没命中：{'、'.join(keys)}（`--list` 看现有条目）")
        return 1

    TMP.mkdir(exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M")
    bak = TMP / f"{path.stem}.drop-bak-{stamp}{path.suffix}"
    bak.write_text(text, encoding="utf-8", newline="")
    path.write_text(new, encoding="utf-8", newline="")
    print(f"删了 {len(dropped)} 条，剩 {total} 条，上一版在 {bak.relative_to(ROOT)}")
    for d in dropped:
        print("  -", d[:60])
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
