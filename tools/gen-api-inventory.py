#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""生成《08 渲染 API 总清单》的「模块底账」三节（SDK / Toolkit / 服务端）。

只重写 `00_doc/00_必读/08_API清单.md` 里三对 `BEGIN GEN:x / END GEN:x` 标记之间的内容，
标记之外的章节（契约、统计）是手写的，脚本不碰。

扫描 01_geom23_sdk/*/src、02_geom23_toolkit/*/src、04_geom23_server/*/src 下全部 .rs，
取 84 号规范的文件头字段（是什么 / 参数和返回 / 一般用法），判定是否真有实现，
输出成**列表**（不用表格）：每条 = 是否完成 + 模块名 + 中文 + 传参 + 返回 + 落点。

字段缺失写「—」，不猜。

用法（仓库根目录）：
    python tools/gen-api-inventory.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "00_doc" / "00_必读" / "08_API清单.md"

REGIONS = [
    ("mod-sdk", "01_geom23_sdk"),
    ("mod-toolkit", "02_geom23_toolkit"),
    ("mod-server", "04_geom23_server"),
]

SKIP_DIRS = {"target"}


def crate_name(crate_dir: Path) -> str:
    cargo = crate_dir / "Cargo.toml"
    if cargo.exists():
        for line in cargo.read_text(encoding="utf-8").splitlines():
            m = re.match(r'\s*name\s*=\s*"([^"]+)"', line)
            if m:
                return m.group(1)
    return crate_dir.name


def module_path(rel_in_src: Path) -> str:
    parts = list(rel_in_src.parts)
    parts[-1] = parts[-1][:-3]  # strip .rs
    if parts[-1] == "lib":
        parts.pop()
    if parts and parts[-1] == "mod":
        parts.pop()
    return "::".join(parts) if parts else "(crate 根)"


def leading_doc(text: str) -> list[str]:
    """取文件开头连续的 //! 注释行。"""
    out: list[str] = []
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("//!"):
            out.append(s[3:].lstrip(" ").rstrip())
        elif s == "" and not out:
            continue
        else:
            break
    return out


def field(doc: list[str], name: str) -> str:
    """取文件头里的某个字段；值可跨续行。"""
    out: list[str] = []
    grabbing = False
    for line in doc:
        s = line.strip()
        head, sep, rest = s.partition("：")
        if sep and head in ("是什么", "参数和返回", "一般用法", "用在案例", "公式", "符号", "核心思想"):
            if grabbing:
                break
            if head == name:
                grabbing = True
                out.append(rest.strip())
            continue
        if grabbing and s:
            out.append(s)
    return " ".join(x for x in out if x).strip()


def summarize(doc: list[str]) -> str:
    v = field(doc, "是什么")
    if v:
        return v
    for line in doc:
        s = line.strip()
        if not s or s.startswith("#") or s.startswith("|") or s.startswith("-"):
            continue
        return s.split("。")[0].rstrip("。：；")
    return ""


def split_sig(text: str) -> tuple[str, str]:
    """把「参数和返回」一行拆成（传参, 返回）。只在 `->` 与「返回」两处拆。"""
    ps: list[str] = []
    rs: list[str] = []
    for seg in text.split("；"):
        seg = seg.strip()
        if not seg:
            continue
        if "->" in seg:
            a, b = seg.split("->", 1)
            ps.append(a.strip())
            rs.append(b.strip())
        elif "返回" in seg:
            a, b = seg.split("返回", 1)
            a = a.strip().rstrip("，,：:")
            ps.append((a + "　→") if a else "—")
            rs.append(b.strip())
        else:
            ps.append(seg)
    left = "；".join(x for x in ps if x).strip("； 。、") or "—"
    right = "；".join(x for x in rs if x).strip("； 。、") or "—"
    return left, right


IMPL_IGNORE = re.compile(
    r"^(pub(\([^)]*\))?\s+mod\s+\w+\s*;|pub\s+use\s+.*;|use\s+.*;|#!?\[.*\]|\{|\})\s*$"
)


def has_impl(text: str) -> bool:
    for line in text.splitlines():
        s = line.strip()
        if not s or s.startswith("//"):
            continue
        if IMPL_IGNORE.match(s):
            continue
        return True
    return False


def flat(s: str) -> str:
    return " ".join(s.split())


def scan_layer(group: Path) -> list[dict]:
    crates: list[dict] = []
    if not group.exists():
        return crates
    for crate_dir in sorted(p for p in group.iterdir() if p.is_dir()):
        src = crate_dir / "src"
        if not src.exists():
            continue
        mods = []
        for f in sorted(p for p in src.rglob("*.rs") if not (SKIP_DIRS & set(p.parts))):
            text = f.read_text(encoding="utf-8", errors="replace")
            doc = leading_doc(text)
            sg = field(doc, "参数和返回")
            params, rets = split_sig(sg) if sg else ("—", "—")
            mods.append(
                {
                    "module": module_path(f.relative_to(src)),
                    "rel": f.relative_to(ROOT).as_posix(),
                    "summary": flat(summarize(doc)),
                    "usage": flat(field(doc, "一般用法")),
                    "params": params,
                    "rets": rets,
                    "impl": has_impl(text),
                }
            )
        crates.append(
            {
                "name": crate_name(crate_dir),
                "rel": crate_dir.relative_to(ROOT).as_posix(),
                "mods": mods,
            }
        )
    return crates


def render_region(crates: list[dict]) -> str:
    L: list[str] = []
    add = L.append
    total = sum(len(c["mods"]) for c in crates)
    impl_n = sum(1 for c in crates for m in c["mods"] if m["impl"])
    pct = (100.0 * impl_n / total) if total else 0.0

    add(f"共 {len(crates)} 个 crate、{total} 个模块：**✅ 有实现 {impl_n} / ✗ 骨架 {total - impl_n}**（可调用率 {pct:.0f}%）。")
    add("")
    add("> `✅` 只代表文件里有真实代码，**不等于功能完备**；`✗` 是骨架文件（除注释与 `pub mod` / `use` / 属性外没有代码），不可调用。")
    add("> 「传参 / 返回」取自文件头 `参数和返回：`，按 `->` 与「返回」拆开；拆不出来就整体留在传参。")
    add("")

    for c in crates:
        n = len(c["mods"])
        impl = sum(1 for m in c["mods"] if m["impl"])
        p = (100.0 * impl / n) if n else 0.0
        add(f"### `{c['name']}`（`{c['rel']}`）")
        add("")
        add(f"共 {n} 个模块：✅ {impl} / ✗ {n - impl}（{p:.0f}%）。")
        add("")
        for state_ok in (True, False):
            for m in c["mods"]:
                if m["impl"] is not state_ok:
                    continue
                mark = "✅" if m["impl"] else "✗"
                add(f"- **{mark} `{m['module']}`** — {m['summary'] or '（无注释）'}")
                if m["usage"]:
                    add(f"  - 用法：{m['usage']}")
                if m["params"] == "—" and m["rets"] == "—":
                    note = "—（文件头未写）" if m["impl"] else "—（骨架，不可调用）"
                    add(f"  - 传参 / 返回：{note}")
                else:
                    add(f"  - 传参：{m['params']}")
                    add(f"  - 返回：{m['rets']}")
                add(f"  - 落点：`{m['rel']}`")
        add("")
    return "\n".join(L)


def replace_region(text: str, tag: str, body: str) -> str:
    b = f"<!-- BEGIN GEN:{tag} -->"
    e = f"<!-- END GEN:{tag} -->"
    if b not in text or e not in text:
        raise KeyError(f"缺少标记 {b} / {e}")
    head, rest = text.split(b, 1)
    _, tail = rest.split(e, 1)
    return head + b + "\n" + body + e + tail


def main() -> int:
    if not OUT.exists():
        print(f"!! {OUT} 不存在：先生成骨架再跑本脚本", file=sys.stderr)
        return 1
    text = OUT.read_text(encoding="utf-8")
    total = 0
    ncrate = 0
    for tag, layer in REGIONS:
        crates = scan_layer(ROOT / layer)
        text = replace_region(text, tag, render_region(crates))
        total += sum(len(c["mods"]) for c in crates)
        ncrate += len(crates)
    OUT.write_text(text, encoding="utf-8")
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes, {ncrate} crates, {total} modules)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
