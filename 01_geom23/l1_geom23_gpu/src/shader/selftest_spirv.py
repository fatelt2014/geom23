#!/usr/bin/env python3
"""生成 `compute/selfcheck.spv`：用 `spirv.py` 生成器（而不是手写指令表）出的内核。

语义（与 `compute/gradient.spv` 同式，刻意撞车好对读）：

    out[i] = in[i] * 2.0 + 1.0

这条内核的唯一用途是**证明生成器本身是对的**：类型登记、常量缓存、SSBO 索引、
结果类型推断，任何一处写错都会在 GPU 上读回错误值。生成器的控制流（`if_` / `loop`）
另有一条内核覆盖（`loopcheck.spv`），因为控制流写错的表现是驱动崩进程或设备丢失，
不能和「算术写错」混在一次自检里。

用法：python 01_geom23_sdk/gpu/src/shader/selftest_spirv.py
"""

from __future__ import annotations

import os

from spirv import BUILTIN_GLOBAL_INVOCATION_ID, Shader, Ext

LOCAL = 64


def build_selfcheck() -> bytes:
    s = Shader("compute", local_size=LOCAL)
    arrays, builtins = s.header(
        bindings=2, builtins=[(BUILTIN_GLOBAL_INVOCATION_ID, s.t_uv3())]
    )
    ins, outs = arrays
    gid = builtins[0]
    s.begin_body()

    index = s.comp_u(s.load(gid), 0)  # gl_GlobalInvocationID.x
    value = s.read_at(ins, index)
    doubled = s.fmul(value, s.c_f32(2.0))
    s.write_at(outs, index, s.fadd(doubled, s.c_f32(1.0)))
    s.finish()
    return s.build()


def build_loopcheck() -> bytes:
    """`out[0] = Σ_{i<8} (i * 0.5)`，外加一条 `if`：`in[0] > 0` 时再加 1。

    控制流自检：循环 8 次（期望 14.0）+ 条件块。两个数都写进出口，读回逐位比对。
    """
    s = Shader("compute", local_size=1)
    arrays, _ = s.header(bindings=2)
    ins, outs = arrays
    s.begin_body()

    counter = s.var(s.t_u32(), s.c_u32(0))
    acc = s.var(s.t_f32(), s.c_f32(0.0))
    eight = s.c_u32(8)
    with s.loop() as lp:
        lp.until(s.u_lt(s.c_u32(7), s.load(counter)))  # 7 < counter（即 counter ≥ 8）→ 跳出
        i = s.load(counter)
        term = s.fmul(s.to_f32(i), s.c_f32(0.5))
        s.store(acc, s.fadd(s.load(acc), term))
        s.store(counter, s.u_add(i, s.c_u32(1)))

    flag = s.gt(s.read_at(ins, s.c_u32(0)), s.c_f32(0.0))
    bonus = s.var(s.t_f32(), s.c_f32(0.0))
    with s.if_(flag):
        s.store(bonus, s.c_f32(1.0))

    total = s.fadd(s.load(acc), s.load(bonus))
    s.write_at(outs, s.c_u32(0), total)
    s.write_at(outs, s.c_u32(1), s.sqrt(s.c_f32(16.0)))  # 扩展集自检：sqrt(16)=4
    s.finish()
    return s.build()


def main() -> None:
    here = os.path.dirname(os.path.abspath(__file__))
    for name, builder in (
        ("compute/selfcheck.spv", build_selfcheck),
        ("compute/loopcheck.spv", build_loopcheck),
    ):
        data = builder()
        path = os.path.join(here, name)
        with open(path, "wb") as handle:
            handle.write(data)
        print(f"wrote {path} ({len(data)} bytes, {len(data) // 4} words)")


if __name__ == "__main__":
    main()

