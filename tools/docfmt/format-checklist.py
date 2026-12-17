#!/usr/bin/env python3
"""问题清单排版工具：按 `05_AI代理规则契约` 第 12 条整理台账。

只做排版，不动一个字：段序、条间空行、正文折叠、断行，全部可在同一份文件上反复跑。
默认就地改写，改前把上一版拷到 temporary_files/ 下；`--check` 只体检不写盘。

    python tools\\docfmt\\format-checklist.py                      # 整理 00_doc/00_必读/09_问题清单.md
    python tools\\docfmt\\format-checklist.py 路径.md --check       # 只体检
    python tools\\docfmt\\format-checklist.py 路径.md --dry         # 打印结果，不落盘

排出来的形状（每段一行，条间空一行，正文折进注释、一条一行以「；」或「。」收尾）：

    **问题**：……（20 字以内，不写序号）
    **发现时间**：2026-12-15
    **现状**：……（文件:行 / 章节号）
    **如何改**：<!--
    ……；
    ……。
    -->
    **状态**：未修。

字段名只认这一套：`问题` / `发现时间` / `现状` / `如何改` / `状态`；
旧名 `时间` / `位置` / `建议`（及 `解决方案` 等）一律按别名收进新名，写文档时不许再用。
条目不带序号：`**1. 问题**`、`**R3. 问题**` 这类老写法一律收成 `**问题**`。
`状态` 只有 `未修` 与 `在修…`：**没有 `✅`**——修完的条目直接删（见 05 §三 第 22 条），台账不留痕。
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_DOC = ROOT / "00_doc" / "00_必读" / "09_问题清单.md"
TMP = ROOT / "temporary_files"

FIELDS = ("问题", "现状", "如何改", "状态")
ALIASES = {
    "时间": "发现时间",
    "位置": "现状",
    "建议": "如何改",
    "解决方案": "如何改",
    "修复方案": "如何改",
    "解决办法": "如何改",
}
DONE_TOKENS = ("✅", "已修", "已解决", "已完成", "已关闭")
OPEN_MARK = "未修"
DOING_MARK = "在修"

# 新写法 `**问题**：`；老写法 `**12. 问题**：` / `**R3. 问题**：` 照收，输出时抹掉序号
ENTRY_RE = re.compile(r"^\*\*(?:(?:R)?\d+\.\s*)?问题\*\*[：:](.*)$")
FIELD_RE = re.compile(
    r"^\*\*(问题|发现时间|时间|现状|位置|如何改|建议|解决方案|修复方案|解决办法|状态|解决时间)\*\*[：:](.*)$"
)
CIRCLED = "①②③④⑤⑥⑦⑧⑨"


@dataclass
class Entry:
    fields: dict[str, str] = field(default_factory=dict)
    extra: list[str] = field(default_factory=list)

    @property
    def label(self) -> str:
        """没有编号，靠「问题」那行认；报错、打印都用它。"""
        text = " ".join(self.fields.get("问题", "").split())
        return text[:24] + ("…" if len(text) > 24 else "")


# ---------- 拆句与断行 ----------


def strip_comments(text: str) -> str:
    return text.replace("<!--", "").replace("-->", "")


def sentence_units(body: str) -> list[str]:
    """把一段正文切成句子单元：①②③ 起新句（只认行首或标点后的序号），句末标点是「；」或「。」。"""
    text = " ".join(strip_comments(body).split())
    units: list[str] = []
    for chunk in re.split(rf"(?:^|(?<=[。；、\s]))(?=[{CIRCLED}])", text):
        chunk = chunk.strip()
        if not chunk:
            continue
        units.extend(s.strip() for s in re.findall(r"[^；。]*[；。]|[^；。]+$", chunk) if s.strip())
    return units


def render_fields(name: str, body: str) -> list[str]:
    """把字段渲染成：标签 + 注释块 + 逐条一行；一句话的短正文不包注释。"""
    units = sentence_units(body)
    if not units:
        return []
    if len(units) == 1 and len(units[0]) <= 40:
        return [f"**{name}**：{units[0]}"]
    return [f"**{name}**：<!--", *units, "-->"]


def split_status(body: str) -> tuple[str, str]:
    """拆出判定标记（未修 / 在修）和正文；标记必须留在注释外面。

    只抠开头的标记，抠完为止：`**状态**：未修 <!-- 未修。 -->` 这种叠出来的写法，
    跑一遍要收敛成 `**状态**：未修。`，不能越跑越长。
    """
    text = " ".join(strip_comments(body).split())
    mark = OPEN_MARK
    if any(t in text for t in ("在修", "◐", "修中")):
        mark = DOING_MARK
    elif any(t in text for t in DONE_TOKENS):
        mark = DONE_TOKENS[0]

    tokens = (*DONE_TOKENS, "在修", "◐", "修中", OPEN_MARK)
    while True:
        for token in tokens:
            if text.startswith(token):
                text = text[len(token):].lstrip("。，；、 ")
                break
        else:
            break

    body = text.strip()
    if not re.search(r"[\u4e00-\u9fffA-Za-z0-9`]", body):
        body = ""
    # 只有「在修」带正文（改到哪、剩什么）；没正文就是没动
    mark = DOING_MARK if body else OPEN_MARK
    return mark, body


# ---------- 解析 ----------


def parse(text: str) -> tuple[list[str], list[Entry], list[str]]:
    """返回（开头部分，条目列表，文末只有标题没有条目的尾巴）。

    条目之间的标题行挂到后一条的 extra 上；文末单剩的 `## 类目`（空的分类）走第三个返回值，
    否则会被当成「上一条的小节标题」搬到上一条前面去。
    """
    lines = text.replace("\r\n", "\n").split("\n")
    head: list[str] = []
    entries: list[Entry] = []
    pending_headings: list[str] = []

    i = 0
    while i < len(lines):
        line = lines[i]
        m = ENTRY_RE.match(line)
        if not m:
            if entries:
                pending_headings.append(line)
            else:
                head.append(line)
            i += 1
            continue

        entry = Entry(fields={"问题": m.group(1).strip()})
        entry.extra = [h for h in pending_headings if h.strip()]
        pending_headings = []
        i += 1

        # `**问题**：` 下面换行接正文的老写法也要收进 `问题`
        current: str | None = "问题"
        while i < len(lines):
            raw = lines[i]
            if ENTRY_RE.match(raw) or raw.startswith("#"):
                break
            fm = FIELD_RE.match(raw)
            if fm:
                name = ALIASES.get(fm.group(1), fm.group(1))
                entry.fields[name] = fm.group(2)
                current = name
                i += 1
                continue
            if raw.strip() in ("", "---"):
                current = None
                i += 1
                continue
            if current:
                entry.fields[current] += "\n" + raw
            i += 1

        entries.append(entry)

    if pending_headings:
        tail = [h for h in pending_headings if h.strip()]
        if tail:
            # 末尾只有分类标题、没有条目（例如空的「其他问题」）是合法的：整块留在文末，
            # 别焊到上一条前面，否则标题会跑到上一条头上、条目反倒挂到新分类下
            if tail[0].startswith("#"):
                return head, entries, tail
            if entries:
                entries[-1].extra.extend(tail)
    return head, entries, []


# ---------- 渲染 ----------


def format_entry(entry: Entry) -> tuple[list[str], list[str]]:
    """返回（条目前的标题/小节文字，条目本体）；两块之间留空行。"""
    body: list[str] = []
    body.append(f"**问题**：{entry.fields.get('问题', '').strip()}")
    found = entry.fields.get("发现时间", "").strip()
    if found:
        body.append(f"**发现时间**：{found}")
    body.append(f"**现状**：{entry.fields.get('现状', '').strip()}")
    body.extend(render_fields("如何改", entry.fields.get("如何改", "")))

    mark, text = split_status(entry.fields.get("状态", ""))
    if not text:
        body.append(f"**状态**：{OPEN_MARK}。" if mark == OPEN_MARK else f"**状态**：{mark}")
    else:
        body.append(f"**状态**：{mark} <!--")
        body.extend(sentence_units(text))
        body.append("-->")
    return [line for line in entry.extra if line.strip()], body


def format_doc(text: str) -> str:
    head, entries, tail = parse(text)
    blocks: list[str] = []
    head_text = "\n".join(head).strip("\n")
    if head_text:
        blocks.append(head_text)

    for entry in entries:
        extra, body = format_entry(entry)
        if extra:
            blocks.append("\n".join(extra).strip("\n"))
        blocks.append("\n".join(body))

    tail_text = "\n".join(tail).strip("\n")
    if tail_text:
        blocks.append(tail_text)

    return "\n\n".join(blocks).rstrip("\n") + "\n"


# ---------- 体检 ----------


def check(text: str) -> tuple[list[str], list[str]]:
    """返回（硬问题，软提示）。硬问题影响退出码，软提示只是待办。"""
    issues: list[str] = []
    notes: list[str] = []
    head, entries, tail = parse(text)

    if re.search(r"^\*\*(解决方案|修复方案|解决办法)\*\*", text, re.MULTILINE):
        issues.append("字段名混用：只许叫「如何改」")

    if re.search(r"^\*\*(位置|建议|时间)\*\*", text, re.MULTILINE):
        issues.append("字段名混用：旧名「位置/建议/时间」已废，改「现状/如何改/发现时间」")

    if re.search(r"(?m)^\*\*(?:R)?\d+\.\s*问题\*\*", text):
        issues.append("条目带序号：`**1. 问题**` / `**R3. 问题**` 一律写成 `**问题**`")

    if text.count("<!--") != text.count("-->"):
        issues.append(f"注释不成对：`<!--` {text.count('<!--')} 个，`-->` {text.count('-->')} 个")

    for line in text.split("\n"):
        if "<!--" not in line or not line.rstrip().endswith("<!--"):
            if "**状态**" in line and any(t in line for t in DONE_TOKENS):
                tail = line.split("✅", 1)[-1]
                if "-->" in tail:
                    issues.append("状态判定标记被折进注释里了")

    for entry in entries:
        missing = [f for f in FIELDS if not entry.fields.get(f, "").strip()]
        if missing:
            issues.append(f"「{entry.label}」缺字段：{'、'.join(missing)}")
        found = entry.fields.get("发现时间", "").strip()
        if found and not re.fullmatch(r"\d{4}-\d{2}-\d{2}", found):
            issues.append(f"「{entry.label}」`发现时间` 不是 YYYY-MM-DD：{found!r}")
        status = entry.fields.get("状态", "")
        if any(t in status for t in DONE_TOKENS):
            issues.append(f"「{entry.label}」标了 ✅／已修：台账不留已修，直接删（drop_issue.py 关键词）")
        elif not (status.strip().startswith(OPEN_MARK) or status.strip().startswith(DOING_MARK)):
            issues.append(f"「{entry.label}」状态只许 `未修` / `在修…`：{status.strip()[:20]!r}")
        if len(entry.fields.get("问题", "")) > 120:
            notes.append(f"「{entry.label}」问题超过 120 字（规则要求 20 字以内，攒够再拆条）")

    # 条间空行
    lines = text.replace("\r\n", "\n").split("\n")
    for i in range(len(lines) - 1):
        if ENTRY_RE.match(lines[i + 1]) and lines[i].strip() and not lines[i].startswith("#"):
            issues.append(f"第 {i + 1} 行与下一条之间没有空行")
    return issues, notes


def main(argv: list[str]) -> int:
    args = [a for a in argv[1:] if not a.startswith("--")]
    flags = {a for a in argv[1:] if a.startswith("--")}
    path = Path(args[0]) if args else DEFAULT_DOC
    if not path.exists():
        print(f"找不到文件：{path}")
        return 2

    original = path.read_text(encoding="utf-8")
    if "--check" in flags:
        issues, notes = check(original)
        for note in notes:
            print("⚠", note)
        for issue in issues:
            print("✗", issue)
        print("体检通过。" if not issues else f"共 {len(issues)} 项。")
        return 0 if not issues else 1

    formatted = format_doc(original)
    if formatted == original.replace("\r\n", "\n"):
        print("已是目标格式，未改动。")
        return 0

    if "--dry" in flags:
        print(formatted)
        return 0

    TMP.mkdir(exist_ok=True)
    backup = TMP / f"{path.stem}.fmt-bak{path.suffix}"
    backup.write_text(original, encoding="utf-8", newline="")
    path.write_text(formatted, encoding="utf-8", newline="")
    head, entries, _ = parse(formatted)
    print(f"已整理 {len(entries)} 条，上一版备份在 {backup.relative_to(ROOT)}")
    for note in check(formatted)[1]:
        print("  ⚠", note)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
