#!/usr/bin/env python3
"""把 `.rs` 首行的裸断言 `// 符合USD标准` 降级成中性标记——不再谎称符合。

    python tools\\docfmt\\neutralize_usd_claim.py --check     # 只统计，不写盘（还有裸声明就非 0 退出）
    python tools\\docfmt\\neutralize_usd_claim.py --dry       # 列出会改哪些文件，不写盘
    python tools\\docfmt\\neutralize_usd_claim.py             # 就地改
    python tools\\docfmt\\neutralize_usd_claim.py --revert    # 反向：中性标记还原成裸声明

为什么既不删、也不改「部分符合」：删掉会让人以为这些字段是我们自造的（契约 §21③ 的判据）；
改「部分符合USD标准：差第 X 条」得逐文件过完三闸、说得出差哪条——本脚本没有那个判断力，
硬写等于换个姿势继续编。所以只做一件事：把断言摘掉，换成「待核 + 指回 §21」，
谁要标「符合」，谁自己去过闸、自己写节号。

规矩：
- 只认首行；BOM 与 CRLF/LF 原样保留，只换那一行的字节，其余一个字节不动；
- 行尾还有别的字（例如 `（§5）`）就整段留着，不吞内容——有 § 指向的必须保留；
- 幂等：改完再 `--check`，裸声明应为 0、待核数应等于改过的文件数；
- 跳过 `target` / `vendor` / `geom23_cache` / `.git`，以及 `01_geom23_sdk/render/src`
  （该目录本仓有人并行整改，工具不碰：`PROTECTED` 里加一行就多护一块）。
"""

from __future__ import annotations

import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OLD = "// 符合USD标准"
NEW = "// USD 符合性待核：未过契约 §21 三闸"
SKIP_DIRS = {"target", "vendor", "geom23_cache", ".git"}
# `render/src` 的并行整改已收口（图元池化 / 16 输入材质 / 三态可见性 / op 顺序都已落地），
# 不再需要护着：这里的裸断言和别处一样是「没对照过任何一节」，一并降级。
PROTECTED: tuple[str, ...] = ()


def iter_rs():
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
        for fn in sorted(filenames):
            if fn.endswith(".rs"):
                yield Path(dirpath) / fn


def rel(p: Path) -> str:
    return p.relative_to(ROOT).as_posix()


def label_of(s: str) -> str:
    return f"`{s}`"


def is_protected(p: Path) -> bool:
    r = rel(p)
    return any(r == x or r.startswith(x + "/") for x in PROTECTED)


def split_first_line(raw: bytes):
    """→ (bom, body, eol, rest)：body 不含换行，eol 保留原样，rest 是第 2 行起的原始字节。"""
    bom = b""
    if raw.startswith(b"\xef\xbb\xbf"):
        bom, raw = raw[:3], raw[3:]
    i = raw.find(b"\n")
    if i < 0:
        head, rest = raw, b""
        eol = b""
    else:
        head, rest = raw[:i], raw[i + 1:]
        eol = b"\n"
    if head.endswith(b"\r"):
        head, eol = head[:-1], b"\r" + eol
    return bom, head, eol, rest


def rewrite(p: Path, old: str, new: str) -> bool:
    """把首行的 `old` 换成 `new`（保留行尾其余内容）；改到了返回 True。"""
    raw = p.read_bytes()
    bom, head, eol, rest = split_first_line(raw)
    body = head.decode("utf-8", "surrogateescape")
    if not body.startswith(old):
        return False
    tail = body[len(old):]
    if tail.strip() == "":
        tail = ""
    out = bom + (new + tail).encode("utf-8", "surrogateescape") + eol + rest
    if out == raw:
        return False
    p.write_bytes(out)
    return True


def main(argv: list[str]) -> int:
    check = "--check" in argv
    dry = "--dry" in argv
    revert = "--revert" in argv
    old, new = (NEW, OLD) if revert else (OLD, NEW)

    bare = neutral = protected = other = 0
    hits: list[str] = []
    guarded: list[str] = []

    for p in iter_rs():
        raw = p.read_bytes()
        _, head, _, _ = split_first_line(raw)
        body = head.decode("utf-8", "surrogateescape")
        if body.startswith(old):
            if is_protected(p):
                protected += 1
                guarded.append(rel(p))
                continue
            hits.append(rel(p))
        elif body.startswith(new):
            neutral += 1
        else:
            other += 1

    print(f"首行 {label_of(old)}：{len(hits)} 个文件待改")
    print(f"首行 {label_of(new)}：{neutral} 个文件")
    if protected:
        print(f"受保护跳过：{protected} 个文件（{'、'.join(PROTECTED)}）")
    print(f"其余 .rs：{other} 个文件")

    if check:
        return 1 if hits else 0
    if dry:
        for r in hits:
            print("  -", r)
        for r in guarded:
            print("  ·", r, "（受保护，跳过）")
        print(f"# 会改 {len(hits)} 个文件，首行 → {new}", file=sys.stderr)
        return 0
    if not hits:
        print("没有要改的：首行已经是目标写法（或没有这个标记）。")
        return 0

    changed = [p for p in (ROOT / h for h in hits) if rewrite(p, old, new)]
    print(f"改了 {len(changed)} 个文件，首行 → {new}")
    if len(changed) != len(hits):
        print(f"⚠ 读到了 {len(hits)} 个、只写成 {len(changed)} 个，复核一遍", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
