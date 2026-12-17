#!/usr/bin/env python3
"""去掉文档级序号：标题里的 `08`、节名里的 `一、` `五、` `六、`、整改节里的 `甲、`～`庚、`。

条目号（`**1. 问题**`）不动——那是被索引表和其他文档引用的稳定 ID，去了就对不上。
"""

import re
from pathlib import Path

DOC = Path(__file__).resolve().parents[2] / "00_doc" / "00_必读" / "09_问题清单.md"

CIRCLED = "一二三四五六七八九十"
GANS = "甲乙丙丁戊己庚辛壬癸"

text = DOC.read_text(encoding="utf-8").replace("\r\n", "\n")
lines = text.split("\n")

for i, line in enumerate(lines):
    if line.startswith("# ") and re.match(r"^# \d+ ", line):
        lines[i] = re.sub(r"^# \d+ ", "# ", line)
        continue
    if re.match(rf"^###\s+[{CIRCLED}]、", line):
        lines[i] = re.sub(rf"^###\s+[{CIRCLED}]、", "### ", line)
        continue
    if re.match(rf"^###\s+[{GANS}]、", line):
        lines[i] = re.sub(rf"^###\s+[{GANS}]、", "### ", line)

DOC.write_text("\n".join(lines), encoding="utf-8", newline="")
print("序号已清")
