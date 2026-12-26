#!/usr/bin/env python3
"""生成二维 GPU 档的两份 SPIR-V：`canvas2d.vert.spv` / `canvas2d.frag.spv`。

着色器（与 GLES 档 `canvas2d` 的 GLSL 同义）：

    // vertex: 顶点已是像素坐标下的 NDC（CPU 侧折好），颜色是线性直通（非预乘）RGBA
    layout(location=0) in vec2 a_pos;  layout(location=1) in vec4 a_col;
    layout(location=0) out vec4 v_col;
    gl_Position = vec4(a_pos, 0.0, 1.0); v_col = a_col;
    // fragment（线性预乘色输出）
    layout(location=0) in vec4 v_col; layout(location=0) out vec4 o_color;
    o_color = vec4(v_col.rgb * v_col.a, v_col.a);

混合交给图形管线固定功能：`blend_premul = true`（`ONE / ONE_MINUS_SRC_ALPHA`），
片元吐**线性预乘色**（`rgb * a, a`），目标存线性预乘结果（与 CPU 档 `Target` 同一口径）。

用法：python 01_sdk/l1_geom23_3d/gpu/src/shader/gen_canvas2d.py
"""

from __future__ import annotations

import os
import struct

MAGIC = 0x07230203
VERSION = 0x00010000

# 操作码
OP_CAPABILITY = 17
OP_MEMORY_MODEL = 14
OP_ENTRY_POINT = 15
OP_EXECUTION_MODE = 16
OP_TYPE_VOID = 19
OP_TYPE_FLOAT = 22
OP_TYPE_VECTOR = 23
OP_TYPE_POINTER = 32
OP_TYPE_FUNCTION = 33
OP_CONSTANT = 43
OP_FUNCTION = 54
OP_FUNCTION_END = 56
OP_VARIABLE = 59
OP_LOAD = 61
OP_STORE = 62
OP_DECORATE = 71
OP_COMPOSITE_CONSTRUCT = 80
OP_COMPOSITE_EXTRACT = 81
OP_FMUL = 133
OP_RETURN = 253

# 存储类 / 执行模型 / 装饰
INPUT = 1
OUTPUT = 3
VERTEX = 0
FRAGMENT = 4
ORIGIN_UPPER_LEFT = 7
LOCATION = 30
BUILTIN = 11
POSITION = 0


class Builder:
    def __init__(self) -> None:
        self.next_id = 1
        self.words: list[int] = []

    def id(self) -> int:
        i = self.next_id
        self.next_id += 1
        return i

    def op(self, opcode: int, *operands: int) -> None:
        self.words.append(((1 + len(operands)) << 16) | opcode)
        self.words.extend(operands)

    def string(self, text: str) -> list[int]:
        raw = text.encode("utf-8") + b"\x00"
        while len(raw) % 4:
            raw += b"\x00"
        return list(struct.unpack(f"<{len(raw) // 4}I", raw))

    def f32(self, value: float) -> int:
        return struct.unpack("<I", struct.pack("<f", value))[0]

    def finish(self) -> bytes:
        header = struct.pack("<5I", MAGIC, VERSION, 0, self.next_id, 0)
        body = struct.pack(f"<{len(self.words)}I", *self.words)
        return header + body


def build_vertex() -> bytes:
    b = Builder()
    # 先占位 main（id 必须稳定：入口点名要写它的 id）
    main = b.id()
    void = b.id()
    fn_type = b.id()
    f32 = b.id()
    v2 = b.id()
    v4 = b.id()
    ptr_in_v2 = b.id()
    ptr_in_v4 = b.id()
    ptr_out_v4 = b.id()
    f0 = b.id()
    f1 = b.id()
    a_pos = b.id()
    a_col = b.id()
    v_col = b.id()
    gl_pos = b.id()
    p = b.id()
    px = b.id()
    py = b.id()
    pos = b.id()
    c = b.id()
    label = b.id()

    b.op(OP_CAPABILITY, 1)  # Shader
    b.op(OP_MEMORY_MODEL, 0, 1)  # Logical GLSL450
    # 接口表只列 Input/Output（spirv.py 铁律 2）
    b.op(OP_ENTRY_POINT, VERTEX, main, *b.string("main"), gl_pos, v_col, a_pos, a_col)
    b.op(OP_DECORATE, gl_pos, BUILTIN, POSITION)
    b.op(OP_DECORATE, a_pos, LOCATION, 0)
    b.op(OP_DECORATE, a_col, LOCATION, 1)
    b.op(OP_DECORATE, v_col, LOCATION, 0)

    b.op(OP_TYPE_VOID, void)
    b.op(OP_TYPE_FUNCTION, fn_type, void)
    b.op(OP_TYPE_FLOAT, f32, 32)
    b.op(OP_TYPE_VECTOR, v2, f32, 2)
    b.op(OP_TYPE_VECTOR, v4, f32, 4)
    b.op(OP_TYPE_POINTER, ptr_in_v2, INPUT, v2)
    b.op(OP_TYPE_POINTER, ptr_in_v4, INPUT, v4)
    b.op(OP_TYPE_POINTER, ptr_out_v4, OUTPUT, v4)
    b.op(OP_CONSTANT, f32, f0, b.f32(0.0))
    b.op(OP_CONSTANT, f32, f1, b.f32(1.0))
    b.op(OP_VARIABLE, ptr_in_v2, a_pos, INPUT)
    b.op(OP_VARIABLE, ptr_in_v4, a_col, INPUT)
    b.op(OP_VARIABLE, ptr_out_v4, v_col, OUTPUT)
    b.op(OP_VARIABLE, ptr_out_v4, gl_pos, OUTPUT)

    b.op(OP_FUNCTION, void, main, 0, fn_type)
    b.op(OP_LABEL := 248, label)
    b.op(OP_LOAD, v2, p, a_pos)
    b.op(OP_COMPOSITE_EXTRACT, f32, px, p, 0)
    b.op(OP_COMPOSITE_EXTRACT, f32, py, p, 1)
    b.op(OP_COMPOSITE_CONSTRUCT, v4, pos, px, py, f0, f1)
    b.op(OP_STORE, gl_pos, pos)
    b.op(OP_LOAD, v4, c, a_col)
    b.op(OP_STORE, v_col, c)
    b.op(OP_RETURN)
    b.op(OP_FUNCTION_END)
    return b.finish()


def build_fragment() -> bytes:
    """片元：`o_color = vec4(v_col.rgb * v_col.a, v_col.a)`（线性预乘色；管线走 ONE/ONE_MINUS_SRC_ALPHA）。"""
    b = Builder()
    main = b.id()
    void = b.id()
    fn_type = b.id()
    f32 = b.id()
    v4 = b.id()
    ptr_in_v4 = b.id()
    ptr_out_v4 = b.id()
    v_col = b.id()
    o_color = b.id()
    c = b.id()
    r = b.id()
    g = b.id()
    bl = b.id()
    a = b.id()
    pr = b.id()
    pg = b.id()
    pb = b.id()
    o = b.id()
    label = b.id()

    b.op(OP_CAPABILITY, 1)
    b.op(OP_MEMORY_MODEL, 0, 1)
    b.op(OP_ENTRY_POINT, FRAGMENT, main, *b.string("main"), v_col, o_color)
    b.op(OP_EXECUTION_MODE, main, ORIGIN_UPPER_LEFT)
    b.op(OP_DECORATE, v_col, LOCATION, 0)
    b.op(OP_DECORATE, o_color, LOCATION, 0)

    b.op(OP_TYPE_VOID, void)
    b.op(OP_TYPE_FUNCTION, fn_type, void)
    b.op(OP_TYPE_FLOAT, f32, 32)
    b.op(OP_TYPE_VECTOR, v4, f32, 4)
    b.op(OP_TYPE_POINTER, ptr_in_v4, INPUT, v4)
    b.op(OP_TYPE_POINTER, ptr_out_v4, OUTPUT, v4)
    b.op(OP_VARIABLE, ptr_in_v4, v_col, INPUT)
    b.op(OP_VARIABLE, ptr_out_v4, o_color, OUTPUT)

    b.op(OP_FUNCTION, void, main, 0, fn_type)
    b.op(248, label)
    b.op(OP_LOAD, v4, c, v_col)
    b.op(OP_COMPOSITE_EXTRACT, f32, r, c, 0)
    b.op(OP_COMPOSITE_EXTRACT, f32, g, c, 1)
    b.op(OP_COMPOSITE_EXTRACT, f32, bl, c, 2)
    b.op(OP_COMPOSITE_EXTRACT, f32, a, c, 3)
    b.op(OP_FMUL, f32, pr, r, a)
    b.op(OP_FMUL, f32, pg, g, a)
    b.op(OP_FMUL, f32, pb, bl, a)
    b.op(OP_COMPOSITE_CONSTRUCT, v4, o, pr, pg, pb, a)
    b.op(OP_STORE, o_color, o)
    b.op(OP_RETURN)
    b.op(OP_FUNCTION_END)
    return b.finish()


def main() -> None:
    here = os.path.dirname(os.path.abspath(__file__))
    for name, data in [("canvas2d.vert.spv", build_vertex()), ("canvas2d.frag.spv", build_fragment())]:
        path = os.path.join(here, name)
        with open(path, "wb") as f:
            f.write(data)
        print(f"{name}: {len(data)} bytes")


if __name__ == "__main__":
    main()