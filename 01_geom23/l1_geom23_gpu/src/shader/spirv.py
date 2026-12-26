#!/usr/bin/env python3
"""极小的 SPIR-V 1.0 生成器：类型/常量/变量/算术/结构化控制流，够写计算与片元内核。

收编：2026-12-15 20:14 以 demo_render V2 增强版整体替换旧版（生成期类型自检 + `u_lt` 修复；与 `3D/src/render/raytrace/shaders/gen_v2.py` 共用本处唯一一份）。

为什么要它：本机没有 `glslc`/`glslangValidator`（`winget install` 要交互提权；
Windows SDK 自带的 `dxc.exe` 报 `SPIR-V CodeGen not available`），仓库既定路线是
「生成器入库 + 产物入库」。`gen_spirv.py` 里那几个着色器是逐条指令手写的，
控制流一多就不可维护；这里把「怎么发指令」抽出来，算法侧只写表达式。

写内核必守的七条（都踩过，代价是驱动崩进程或整条管线无效）：

1. `OpEntryPoint` 的名字串必须**紧跟入口 id**、在接口表之前；
2. SPIR-V 1.0 的接口表**只列 Input/Output**（把 Uniform 列进去 = 初始化失败）；
3. `OpTypeRuntimeArray` 必须带 `ArrayStride`；
4. 片元必须有 `OriginUpperLeft`；计算必须有 `LocalSize`；
5. `OpMemberDecorate ColMajor` **不带操作数**（带操作数的是 `MatrixStride`）；
6. `OpCompositeExtract` 多下标只用于逐层取域（vec4→vec3 要三次单取 + 构造）；
7. `pCode` 必须 4 字节对齐（`include_bytes!` 是 1 字节对齐 → 先转 `Vec<u32>`）。

用法：

    from spirv import Shader, Ext
    s = Shader("compute", local_size=64)
    s.header(...)                        # 能力/内存模型/扩展/入口
    ins, outs = s.storage_array(0), s.storage_array(1)
    ...
    open(path, "wb").write(s.build())
"""

from __future__ import annotations

import struct

MAGIC = 0x07230203
VERSION = 0x00010000


def f32_bits(value: float) -> int:
    return struct.unpack("<I", struct.pack("<f", value))[0]


# ---- 操作码 ----
OP_CAPABILITY = 17
OP_EXT_INST_IMPORT = 11
OP_MEMORY_MODEL = 14
OP_ENTRY_POINT = 15
OP_EXECUTION_MODE = 16
OP_TYPE_VOID = 19
OP_TYPE_BOOL = 20
OP_TYPE_INT = 21
OP_TYPE_FLOAT = 22
OP_TYPE_VECTOR = 23
OP_TYPE_ARRAY = 28
OP_TYPE_RUNTIME_ARRAY = 29
OP_TYPE_STRUCT = 30
OP_TYPE_POINTER = 32
OP_TYPE_FUNCTION = 33
OP_CONSTANT = 43
OP_CONSTANT_COMPOSITE = 44
OP_FUNCTION = 54
OP_FUNCTION_END = 56
OP_VARIABLE = 59
OP_LOAD = 61
OP_STORE = 62
OP_ACCESS_CHAIN = 65
OP_DECORATE = 71
OP_MEMBER_DECORATE = 72
OP_COMPOSITE_CONSTRUCT = 80
OP_COMPOSITE_EXTRACT = 81
OP_EXT_INST = 12
OP_FNEGATE = 127
OP_FADD = 129
OP_FSUB = 131
OP_FMUL = 133
OP_FDIV = 136
OP_IMUL = 132
OP_IADD = 128
OP_ISUB = 130
OP_BITWISE_AND = 199
OP_BITWISE_XOR = 201
OP_BITWISE_OR = 200
OP_SHIFT_RIGHT_LOGICAL = 194
OP_CONVERT_U_TO_F = 112
OP_CONVERT_F_TO_U = 109
OP_CONVERT_F_TO_S = 110
OP_BITCAST = 124
OP_IMAGE = 100
OP_IMAGE_READ = 98
OP_TYPE_IMAGE = 25
OP_TYPE_SAMPLED_IMAGE = 27
OP_I_EQUAL = 170
OP_DOT = 148
OP_F_ORD_LESS_THAN = 184
OP_F_ORD_GREATER_THAN = 186
OP_F_ORD_GREATER_THAN_EQUAL = 190
OP_I_S_LESS_THAN = 177
OP_I_U_LESS_THAN = 176
OP_I_U_GREATER_THAN_EQUAL = 174
OP_LOGICAL_OR = 166
OP_LOGICAL_AND = 167
OP_LOGICAL_NOT = 168
OP_F_UNORD_GREATER_THAN_EQUAL = 191
OP_SELECT = 169
OP_VECTOR_TIMES_SCALAR = 142
OP_LABEL = 248
OP_BRANCH = 249
OP_BRANCH_CONDITIONAL = 250
OP_SELECTION_MERGE = 247
OP_LOOP_MERGE = 246
OP_RETURN = 253
OP_RETURN_VALUE = 254
OP_FUNCTION_PARAMETER = 55
OP_PHI = 245

STORAGE_INPUT = 1
STORAGE_UNIFORM = 2
STORAGE_OUTPUT = 3
STORAGE_FUNCTION = 7
STORAGE_UNIFORM_CONSTANT = 0

EXECUTION_MODEL_VERTEX = 0
EXECUTION_MODEL_FRAGMENT = 4
EXECUTION_MODEL_GLCOMPUTE = 5
EXECUTION_MODE_ORIGIN_UPPER_LEFT = 7
EXECUTION_MODE_LOCAL_SIZE = 17

DECORATION_BUFFER_BLOCK = 3
# `Block`（值 2）：UBO 的顶层结构体必须带它，否则驱动把整块当普通 uniform 结构体拒掉。
DECORATION_BLOCK = 2
DECORATION_ARRAY_STRIDE = 6
DECORATION_BUILTIN = 11
DECORATION_LOCATION = 30
DECORATION_BINDING = 33
DECORATION_DESCRIPTOR_SET = 34
DECORATION_OFFSET = 35

BUILTIN_POSITION = 0
BUILTIN_FRAG_COORD = 15
# 派发网格的组数（x/y/z）：一维派发撞上 `maxComputeWorkGroupCount` 上限时，
# 内核要靠它把「二维组号」折回一维元素号（`gid.x + gid.y * nwg.x * local`）。
BUILTIN_NUM_WORKGROUPS = 24
BUILTIN_GLOBAL_INVOCATION_ID = 28

CAPABILITY_SHADER = 1


class Ext:
    """`GLSL.std.450` 的指令号（只列用到的）。"""

    ROUND = 1
    FABS = 4
    FLOOR = 8
    SIN = 13
    COS = 14
    POW = 26
    SQRT = 31
    FMIN = 37
    FMAX = 40
    FCLAMP = 43
    FMIX = 46
    LENGTH = 66
    NORMALIZE = 69


class Shader:
    """一条模块。每个结果 id 的类型都登记在 `self.type_of` 里，`op()` 只认显式类型。"""

    def __init__(self, model: str = "compute", local_size: int = 64) -> None:
        self.next_id = 1
        # SPIR-V 的模块级段落顺序是死的：能力 → 扩展/导入 → 内存模型 → 入口点 →
        # 执行模式 → 装饰 → 类型/常量/变量 → 函数。分成四条list来保证顺序，
        # 否则"调用方先建了类型"就会把 OpTypeInt 写到 OpCapability 前面，驱动直接崩。
        self.head: list[int] = []
        self.decos: list[int] = []
        self.globals: list[int] = []
        self.body: list[int] = []
        self.type_of: dict[int, int] = {}
        self.interface: list[int] = []
        self.model_name = model
        self.local_size = local_size
        self.in_global = True
        self._cache: dict[tuple, int] = {}
        #: 向量类型 id → 分量数（`splat` / `dim_of` 用）。
        self._vec_dim: dict[int, int] = {}
        #: 待插入函数第一块的 `OpVariable` 字表（见 `var()`）。
        self._func_vars: list[int] = []
        #: 函数体里插入局部变量声明的位置（`begin_body` 记下，`finish` 用）。
        self._var_insert: int | None = None
        self._label_stack: list[dict] = []
        self._image_type: int | None = None
        self._block_ptrs: list[tuple[int, int]] = []
        self._ssbo_ptr_type: int | None = None
        self._globals_before_output: int | None = None
        self._out_ptr_type: int | None = None
        self._output_var: int | None = None
        self._output_value: int | None = None
        self._output_location: int | None = None

    # ---- 发射 ----
    def new_id(self, type_id: int | None = None) -> int:
        ident = self.next_id
        self.next_id += 1
        if type_id is not None:
            self.type_of[ident] = type_id
        return ident

    #: 属于"入口点之前"那一段的指令。
    _HEAD_OPS = frozenset(
        {
            17,  # OpCapability
            10,  # OpExtension
            11,  # OpExtInstImport
            14,  # OpMemoryModel
            15,  # OpEntryPoint
            16,  # OpExecutionMode
        }
    )
    #: 属于"装饰"那一段的指令。
    _DECO_OPS = frozenset({71, 72, 331, 332})  # OpDecorate / OpMemberDecorate / DecorateId / DecorateString

    def emit(self, opcode: int, *operands: int) -> None:
        word = ((1 + len(operands)) << 16) | opcode
        if opcode in self._TYPE_OPS:
            # 类型与常量永远属于模块级"类型段"——在函数体里第一次用到 `t_ptr` ／ `c_u32`
            # 时也必须回到那里去，否则会出现 `OpTypePointer` 夹在函数体内的非法模块。
            target = self.globals
        elif not self.in_global:
            target = self.body
        elif opcode in self._HEAD_OPS:
            target = self.head
        elif opcode in self._DECO_OPS:
            target = self.decos
        else:
            target = self.globals
        target.append(word)
        target.extend(operands)

    #: 类型 / 常量（模块级，永远写在函数体之前）。`OpVariable` 不在内：句柄变量要看存储类。
    _TYPE_OPS = frozenset(set(range(19, 40)) | set(range(41, 47)) | {39})

    def emit_string(self, opcode: int, prefix: list[int], text: str, suffix: list[int]) -> None:
        raw = text.encode("utf-8") + b"\x00"
        raw += b"\x00" * ((4 - len(raw) % 4) % 4)
        self.emit(opcode, *prefix, *struct.unpack(f"<{len(raw) // 4}I", raw), *suffix)

    def op(self, type_id: int, opcode: int, *operands: int) -> int:
        out = self.new_id(type_id)
        self.emit(opcode, type_id, out, *operands)
        return out

    # ---- 类型 ----
    def _memo(self, key: tuple, build) -> int:
        if key not in self._cache:
            self._cache[key] = build()
        return self._cache[key]

    def t_void(self) -> int:
        return self._memo(("void",), lambda: self._type(OP_TYPE_VOID))

    def t_bool(self) -> int:
        return self._memo(("bool",), lambda: self._type(OP_TYPE_BOOL))

    def t_f32(self) -> int:
        return self._memo(("f32",), lambda: self._type(OP_TYPE_FLOAT, 32))

    def t_u32(self) -> int:
        return self._memo(("u32",), lambda: self._type(OP_TYPE_INT, 32, 0))

    def t_i32(self) -> int:
        return self._memo(("i32",), lambda: self._type(OP_TYPE_INT, 32, 1))

    def t_uv3(self) -> int:
        if "uv3" not in self._cache:
            out = self.new_id()
            self.emit(OP_TYPE_VECTOR, out, self.t_u32(), 3)
            self._vec_dim[out] = 3
            self._cache["uv3"] = out
        return self._cache["uv3"]

    def t_v(self, n: int) -> int:
        def build() -> int:
            out = self._type(OP_TYPE_VECTOR, self.t_f32(), n)
            self._vec_dim[out] = n
            return out

        return self._memo(("vec", n), build)

    def _type(self, opcode: int, *operands: int) -> int:
        out = self.new_id()
        self.emit(opcode, out, *operands)
        return out

    def t_ptr(self, storage: int, pointee: int) -> int:
        def build() -> int:
            out = self.new_id()
            self.emit(OP_TYPE_POINTER, out, storage, pointee)
            self.type_of[out] = pointee
            return out

        return self._memo(("ptr", storage, pointee), build)

    def ptr_to(self, ptr_type: int) -> int:
        """指针类型的指向类型。"""
        return self.type_of[ptr_type]

    # ---- 常量 ----
    def c_f32(self, value: float) -> int:
        return self._memo(
            ("f", f32_bits(value)),
            lambda: self.op(self.t_f32(), OP_CONSTANT, f32_bits(value)),
        )

    def c_u32(self, value: int) -> int:
        return self._memo(
            ("u", value), lambda: self.op(self.t_u32(), OP_CONSTANT, value & 0xFFFFFFFF)
        )

    def c_i32(self, value: int) -> int:
        return self._memo(
            ("i", value), lambda: self.op(self.t_i32(), OP_CONSTANT, value & 0xFFFFFFFF)
        )

    def c_vec(self, values: list[float]) -> int:
        return self._memo(
            ("cv", tuple(values)),
            lambda: self.op(
                self.t_v(len(values)), OP_CONSTANT_COMPOSITE, *[self.c_f32(v) for v in values]
            ),
        )

    # ---- 头部 ----
    def header(self, entry: str = "main", bindings: int = 0, builtins: list[tuple[int, int]] | None = None):
        """能力 / 内存模型 / 扩展 / 入口点 / 执行模式 / SSBO 与内建变量。

        `bindings`：声明几个 `f32` 运行数组 SSBO（binding 0..n-1，set 0），返回它们的变量 id 表。
        `builtins`：内建输入 `(builtin_id, vec_type)` 列表，返回变量 id 表（同时登记进接口表）。
        """
        self.emit(OP_CAPABILITY, CAPABILITY_SHADER)
        self.emit(OP_MEMORY_MODEL, 0, 1)
        self.ext_set = self.new_id()
        self.emit_string(OP_EXT_INST_IMPORT, [self.ext_set], "GLSL.std.450", [])

        arrays = [self._storage_array(b) for b in range(bindings)]
        builtin_vars = []
        for flag, vtype in builtins or []:
            ptr = self.t_ptr(STORAGE_INPUT, vtype)
            var = self.new_id()
            self.emit(OP_DECORATE, var, DECORATION_BUILTIN, flag)
            self.emit(OP_VARIABLE, ptr, var, STORAGE_INPUT)
            self.type_of[var] = ptr
            self.interface.append(var)
            builtin_vars.append(var)

        self.entry = self.new_id()
        model = {
            "compute": EXECUTION_MODEL_GLCOMPUTE,
            "fragment": EXECUTION_MODEL_FRAGMENT,
            "vertex": EXECUTION_MODEL_VERTEX,
        }[self.model_name]
        self.emit_string(OP_ENTRY_POINT, [model, self.entry], entry, self.interface)
        if self.model_name == "compute":
            self.emit(
                OP_EXECUTION_MODE, self.entry, EXECUTION_MODE_LOCAL_SIZE, self.local_size, 1, 1
            )
        elif self.model_name == "fragment":
            self.emit(OP_EXECUTION_MODE, self.entry, EXECUTION_MODE_ORIGIN_UPPER_LEFT)

        self.t_fn = self._type(OP_TYPE_FUNCTION, self.t_void())
        self.fn_id = self.entry
        self.arrays = arrays
        return arrays, builtin_vars

    def _storage_array(self, binding: int) -> int:
        struct = self.new_id()
        rt = self.new_id()
        self.emit(OP_TYPE_RUNTIME_ARRAY, rt, self.t_f32())
        self.emit(OP_DECORATE, rt, DECORATION_ARRAY_STRIDE, 4)
        self.emit(OP_TYPE_STRUCT, struct, rt)
        self.emit(OP_DECORATE, struct, DECORATION_BUFFER_BLOCK)
        self.emit(OP_MEMBER_DECORATE, struct, 0, DECORATION_OFFSET, 0)
        ptr = self.t_ptr(STORAGE_UNIFORM, struct)
        var = self.new_id()
        self.emit(OP_DECORATE, var, DECORATION_DESCRIPTOR_SET, 0)
        self.emit(OP_DECORATE, var, DECORATION_BINDING, binding)
        self.emit(OP_VARIABLE, ptr, var, STORAGE_UNIFORM)
        self.type_of[var] = ptr
        self._block_ptrs.append((ptr, struct))
        return var

    def array_ptr(self, var: int, index: int) -> int:
        """`block[index]` 的 `OpAccessChain` 结果 id。

        结果指针类型是 **`ptr<Uniform, f32>`**（指向运行数组元素），不是 SSBO 变量自己的
        `ptr<Uniform, struct>`——`load()` 通过 `type_of[type_of[ptr]]` 取 pointee，若登记成
        ptr-to-struct 会把 struct 的 id 当成 f32 类型（类型 id 混淆，`fdiv` 报「6 vs 4」）。
        """
        return self.op(
            self.t_ptr(STORAGE_UNIFORM, self.t_f32()), OP_ACCESS_CHAIN, var, self.c_u32(0), index
        )

    def image_uniform_setup(self, binding: int = 0):
        """为**只用 `OpImageRead` 的**片元内核补一张图像输入（GLSL 转译：`uniform highp sampler2D u_params`）。

        必须在 `header()` 之后调用，返回 `(tex_var, uv2)`：`uv2` 是 `v2<u32>` 坐标类型。
        `OpTypeImage` 取 Sampled=0（未知采样方式）+ `OpImageRead` 显式 texel 坐标，
        对应 GLSL `texelFetch(sampler2D, ivec2, 0)`（折行读参数见 `gen_v2.py::read_param`）。
        """
        f32 = self.t_f32()
        # OpTypeImage 参数：SampledType f32, Dim=1(2D), Depth=0, Arrayed=0, MS=0, Sampled=0, Format=0
        img = self._type(OP_TYPE_IMAGE, f32, 1, 0, 0, 0, 0, 0)
        ptr = self.t_ptr(STORAGE_UNIFORM_CONSTANT, img)
        var = self.new_id()
        self.emit(OP_DECORATE, var, DECORATION_DESCRIPTOR_SET, 0)
        self.emit(OP_DECORATE, var, DECORATION_BINDING, binding)
        self.emit(OP_VARIABLE, ptr, var, STORAGE_UNIFORM_CONSTANT)
        self.type_of[var] = ptr
        self._patch_entry_interface([var])
        self._image_type = img
        uv2 = self.new_id()
        self.emit(OP_TYPE_VECTOR, uv2, self.t_u32(), 2)
        self._vec_dim[uv2] = 2
        return var, uv2

    def _patch_entry_interface(self, extra: list[int]) -> None:
        """把额外变量 id 追加进 `OpEntryPoint` 的接口表（`self.head` 中）。"""
        out: list[int] = []
        i = 0
        while i < len(self.head):
            wc = self.head[i] >> 16
            op = self.head[i] & 0xFFFF
            if op == OP_ENTRY_POINT:
                # 旧指令：wordcount | op, model, entry, <name words>（带 NUL + 4 字节对齐）。
                j = i + 3
                while j < i + wc:
                    w = self.head[j] & 0xFFFFFFFF
                    j += 1
                    if (w & 0xFF) == 0 or (w & 0xFF00) == 0 or (w & 0xFF0000) == 0 or (w & 0xFF000000) == 0:
                        break
                operands = self.head[i + 1 : j] + extra
                out.append(((1 + len(operands)) << 16) | OP_ENTRY_POINT)
                out.extend(operands)
                i += wc
                continue
            out.extend(self.head[i : i + wc])
            i += wc
        self.head = out

    def image_addr(self, tex_var: int, coord):
        """`texelFetch` 的共有前半段：`OpImage` + ivec2 坐标。返回 `(img_ty, img, ivec)`。"""
        i32 = self.t_i32()
        iv2 = self._vec_type(i32, 2)
        x_i = self.op(i32, OP_BITCAST, coord[0])
        y_i = self.op(i32, OP_BITCAST, coord[1])
        ivec = self.op(iv2, OP_COMPOSITE_CONSTRUCT, x_i, y_i)
        # 图像类型从变量自己的指针类型取（`ptr<UniformConstant, image>`）：
        # 一个模块里有几张图像时，`self._image_type` 只剩「最后一次 setup」的那张。
        img_ty = self.type_of[self.type_of[tex_var]]
        img = self.op(img_ty, OP_IMAGE, tex_var)
        return img_ty, img, ivec

    def image_read(self, tex_var: int, coord, component: int = 0) -> int:
        """`texelFetch(tex_var, ivec2(coord), 0)[component]`。`coord` = `(x_u32, y_u32)` 两个标量。"""
        _, img, ivec = self.image_addr(tex_var, coord)
        v4t = self._vec_type(self.t_f32(), 4)
        val4 = self.op(v4t, OP_IMAGE_READ, img, ivec)
        return self.op(self.t_f32(), OP_COMPOSITE_EXTRACT, val4, component)

    def image_read4(self, tex_var: int, coord) -> int:
        """`texelFetch(tex_var, ivec2(coord), 0)` 的整只 vec4（4 个 f32 一次取回，不拆分量）。"""
        _, img, ivec = self.image_addr(tex_var, coord)
        v4t = self._vec_type(self.t_f32(), 4)
        return self.op(v4t, OP_IMAGE_READ, img, ivec)

    def _vec_type(self, scalar: int, n: int) -> int:
        key = ("iv", scalar, n)
        if key not in self._cache:
            out = self._type(OP_TYPE_VECTOR, scalar, n)
            self._cache[key] = out
        return self._cache[key]

    def begin_body(self) -> None:
        self.in_global = False
        self.emit(OP_FUNCTION, self.t_void(), self.fn_id, 0, self.t_fn)
        self.label()
        # 入口块的头之后就是局部变量声明区（`var()` 攒着，`finish()` 一次性插进来）。
        self._var_insert = len(self.body)

    def build(self, forbid_amd_xor_shift: bool = True) -> bytes:
        header = [MAGIC, VERSION, 0, self.next_id, 0]
        words = header + self.head + self.decos + self.globals + self.body
        if forbid_amd_xor_shift:
            self._check_amd_xor_shift(words)
        return struct.pack(f"<{len(words)}I", *words)

    def _check_amd_xor_shift(self, words: list[int]) -> None:
        """拦住「`OpBitwiseXor` 与 `OpShiftRightLogical` 同框」的模块。

        为什么要有这道闸：AMD Adrenalin 32.0.13054.4002 的 SPIR-V 编译器在同一条模块里
        同时看到这两条指令时，会在 `vkCreateComputePipelines` 里直接崩进程
        （`0xC0000005`，不返回错误码，所以上层看到的是「启动即死」而不是 VkResult）。
        单独留任一条都正常；本仓库老内核（15972 字节）一条移位都没有，所以一直没事。
        无符号移位用 `u_div(x, 2^k)` 等价替换即可——本机实测满档内核换完就跑通了。

        想生成「只在 GLES 用」或「确认驱动已修」的模块时，传
        `build(forbid_amd_xor_shift=False)` 显式放行。
        """
        ops = set()
        i = 5
        while i < len(words):
            wc = words[i] >> 16
            ops.add(words[i] & 0xFFFF)
            i += max(wc, 1)
        if OP_BITWISE_XOR in ops and OP_SHIFT_RIGHT_LOGICAL in ops:
            raise RuntimeError(
                "模块里同时有 OpBitwiseXor 和 OpShiftRightLogical：AMD Vulkan 驱动会崩进程。"
                "把移位换成 u_div(x, 2^k)（见 build() 的 docstring），"
                "或 build(forbid_amd_xor_shift=False) 显式放行。"
            )


    # ---- 标签与结构化控制流 ----
    def label(self) -> int:
        out = self.new_id()
        self.emit(OP_LABEL, out)
        return out

    def br(self, target: int) -> None:
        self.emit(OP_BRANCH, target)

    def br_cond(self, cond: int, yes: int, no: int) -> None:
        self.emit(OP_BRANCH_CONDITIONAL, cond, yes, no)

    def if_(self, cond: int):
        """`with s.if_(c):` —— 无 else 的条件块（合并点自动收口）。"""
        merge = self.new_id()
        then = self.new_id()
        self.emit(OP_SELECTION_MERGE, merge, 0)
        self.br_cond(cond, then, merge)
        self.emit(OP_LABEL, then)
        return _Block(self, merge)

    def loop(self):
        """`with s.loop() as lp:` +`lp.until(cond)`（必须紧跟 `with` 的第一句）。

        结构固定为 header(OpLoopMerge) → body → cont → header，SPIR-V 校验器只认这一套；
        条件在 body 开头算（计数器是函数变量，不许用 Phi 拼）。
        """
        header = self.new_id()
        cont = self.new_id()
        merge = self.new_id()
        body = self.new_id()
        self.br(header)
        self.emit(OP_LABEL, header)
        self.emit(OP_LOOP_MERGE, merge, cont, 0)
        self.br(body)
        self.emit(OP_LABEL, body)
        return _Loop(self, header, body, cont, merge)

    def c_bool_true(self) -> int:
        return self._memo(("true",), lambda: self.op(self.t_bool(), OP_CONSTANT, 1))

    def c_bool_false(self) -> int:
        return self._memo(("false",), lambda: self.op(self.t_bool(), OP_CONSTANT, 0))

    # ---- 变量 ----
    def var(self, value_type: int, init: int | None = None) -> int:
        """函数作用域的局部变量（指针）。

        SPIR-V 有一条硬规定：函数里的 `OpVariable` 必须是**第一个块的头部连续指令**。
        所以这里只登记，等 `finish()` 时统一插到函数第一个 `OpLabel` 之后——
        在循环体/分支里第一次调 `var()` 也不会产出非法模块（这条踩过，表现是驱动崩）。
        """
        ptr_type = self.t_ptr(STORAGE_FUNCTION, value_type)
        out = self.new_id()
        self._func_vars.extend(
            [(4 << 16) | OP_VARIABLE, ptr_type, out, STORAGE_FUNCTION]
        )
        self.type_of[out] = ptr_type
        if init is not None:
            self.emit(OP_STORE, out, init)
        return out

    def load(self, ptr: int) -> int:
        value_type = self.type_of[self.type_of[ptr]]
        return self.op(value_type, OP_LOAD, ptr)

    def store(self, ptr: int, value: int) -> None:
        pt = self.type_of.get(ptr)
        pointee = self.type_of.get(pt)
        vt = self.type_of.get(value)
        if pt is None or pointee is None:
            raise RuntimeError(f"store: 目标 {ptr} 不是指针（type_of={pt}）")
        if vt != pointee:
            raise RuntimeError(
                f"store: 值 {value} 类型 {vt} 与指针 {ptr} 指向类型 {pointee} 不符"
            )
        self.emit(OP_STORE, ptr, value)

    def index(self, array_var: int, index: int) -> int:
        """`array[index]` 的指针（运行数组的元素指针，`float`）。"""
        return self.array_ptr(array_var, index)

    def read_at(self, array_var: int, index: int) -> int:
        self._u32("read_at index", index)
        return self.load(self.index(array_var, index))

    def write_at(self, array_var: int, index: int, value: int) -> None:
        self._u32("write_at index", index)
        self.store(self.index(array_var, index), value)

    # ---- 算术与向量 ----
    def _need(self, cond: bool, msg: str) -> None:
        if not cond:
            raise RuntimeError("SPIR-V 类型错误：" + msg)

    def _same(self, op: str, a: int, b: int) -> int:
        ta, tb = self.ty(a), self.ty(b)
        self._need(ta == tb, f"{op} 操作数类型不一致 {ta} vs {tb}")
        return ta

    def _is_float(self, ty: int) -> bool:
        """该类型 id 是否为 f32 或 vecN<f32>（不新建类型，只查缓存）。"""
        if ty == self.t_f32():
            return True
        return any(self._cache.get(("vec", n)) == ty for n in (2, 3, 4))

    def _f32(self, op: str, x: int) -> None:
        """浮点指令的操作数必须是浮点类型。

        自写：浮点指令（OpFAdd/OpFOrdLessThan/…）吃到整数操作数时 SPIR-V 本身即非法，
        但没有 spirv-val 时驱动往往在 vkCreateComputePipelines 直接崩进程（0xC0000005），
        所以把这类错误提前到生成期报 Python 异常。
        """
        self._need(self._is_float(self.ty(x)), f"{op} 参数不是浮点：{x}->{self.ty(x)}")

    def fneg(self, a: int) -> int:
        self._f32("fneg", a)
        return self.op(self.ty(a), OP_FNEGATE, a)

    def fadd(self, a: int, b: int) -> int:
        ty = self._same("fadd", a, b)
        self._f32("fadd", a)
        return self.op(ty, OP_FADD, a, b)

    def fsub(self, a: int, b: int) -> int:
        ty = self._same("fsub", a, b)
        self._f32("fsub", a)
        return self.op(ty, OP_FSUB, a, b)

    def fmul(self, a: int, b: int) -> int:
        ty = self._same("fmul", a, b)
        self._f32("fmul", a)
        return self.op(ty, OP_FMUL, a, b)

    def fdiv(self, a: int, b: int) -> int:
        ty = self._same("fdiv", a, b)
        self._f32("fdiv", a)
        return self.op(ty, OP_FDIV, a, b)

    def vmul(self, vec: int, scalar: int) -> int:
        self._need(self.ty(scalar) == self.t_f32() or self.ty(scalar) == ('float', 32), f"vmul scalar 类型不对 {self.ty(scalar)}")
        return self.op(self.ty(vec), OP_VECTOR_TIMES_SCALAR, vec, scalar)

    def vadd(self, a: int, b: int) -> int:
        ty = self._same("vadd", a, b)
        self._f32("vadd", a)
        return self.op(ty, OP_FADD, a, b)

    def vsub(self, a: int, b: int) -> int:
        ty = self._same("vsub", a, b)
        self._f32("vsub", a)
        return self.op(ty, OP_FSUB, a, b)

    def dot(self, a: int, b: int) -> int:
        self._same("dot", a, b)
        self._f32("dot", a)
        return self.op(self.t_f32(), OP_DOT, a, b)

    def ty(self, value: int) -> int:
        return self.type_of[value]

    def ext(self, number: int, type_id: int, *args: int) -> int:
        f32 = self.t_f32()
        for a in args:
            if number in (13, 14, 17, 31, 4, 8):
                self._need(self.ty(a) == f32, f"ext {number} 参数应为 f32")
            elif number in (25, 26):
                self._need(self.ty(a) == f32, f"ext {number} 参数应为 f32")
            elif number in (37, 40):
                self._need(self.ty(a) == type_id, f"ext {number} 参数应与结果同型")
            elif number == 66:
                pass
            elif number == 69:
                self._need(self.ty(a) == type_id, "normalize 参数应与结果同型")
        return self.op(type_id, OP_EXT_INST, self.ext_set, number, *args)

    def sqrt(self, a: int) -> int:
        return self.ext(Ext.SQRT, self.t_f32(), a)

    def powf(self, a: int, b: int) -> int:
        return self.ext(Ext.POW, self.t_f32(), a, b)

    def floorf(self, a: int) -> int:
        return self.ext(Ext.FLOOR, self.t_f32(), a)

    def fabs(self, a: int) -> int:
        return self.ext(Ext.FABS, self.t_f32(), a)

    def fmin(self, a: int, b: int) -> int:
        return self.ext(Ext.FMIN, self.ty(a), a, b)

    def fmax(self, a: int, b: int) -> int:
        return self.ext(Ext.FMAX, self.ty(a), a, b)

    def length(self, v: int) -> int:
        return self.ext(Ext.LENGTH, self.t_f32(), v)

    def normalize(self, v: int) -> int:
        return self.ext(Ext.NORMALIZE, self.ty(v), v)

    def vec3(self, x: int, y: int, z: int) -> int:
        # SPIR-V 的 OpCompositeConstruct 允许同一标量重复出现（`vec3(x,x,x)` 合法），
        # 但 GLSL ES 3.00 的 `vec3(x, x, x)` 是「构造函数参数过多」——
        # 标量摊成同维向量只用 vec3(x)；GLSL 转译层见到三参同一个 id 也要出这个写法。
        return self.op(self.t_v(3), OP_COMPOSITE_CONSTRUCT, x, y, z)

    def vec2(self, x: int, y: int) -> int:
        return self.op(self.t_v(2), OP_COMPOSITE_CONSTRUCT, x, y)

    def vec4(self, x: int, y: int, z: int, w: int) -> int:
        return self.op(self.t_v(4), OP_COMPOSITE_CONSTRUCT, x, y, z, w)

    def comp_u(self, vec: int, index: int) -> int:
        return self.op(self.t_u32(), OP_COMPOSITE_EXTRACT, vec, index)

    def comp(self, vec: int, index: int) -> int:
        return self.op(self.t_f32(), OP_COMPOSITE_EXTRACT, vec, index)

    def lt(self, a: int, b: int) -> int:
        self._same("lt", a, b)
        self._f32("lt", a)
        return self.op(self.t_bool(), OP_F_ORD_LESS_THAN, a, b)

    def gt(self, a: int, b: int) -> int:
        self._same("gt", a, b)
        self._f32("gt", a)
        return self.op(self.t_bool(), OP_F_ORD_GREATER_THAN, a, b)

    def ge(self, a: int, b: int) -> int:
        self._same("ge", a, b)
        self._f32("ge", a)
        return self.op(self.t_bool(), OP_F_ORD_GREATER_THAN_EQUAL, a, b)

    def select(self, cond: int, yes: int, no: int) -> int:
        self._need(self.ty(cond) == self.t_bool() or self.ty(cond) == ('bool',), f"select cond 不是 bool：{self.ty(cond)}")
        ty = self._same("select", yes, no)
        return self.op(ty, OP_SELECT, cond, yes, no)

    def and_(self, a: int, b: int) -> int:
        return self._logical(OP_LOGICAL_AND, a, b)

    def or_(self, a: int, b: int) -> int:
        return self._logical(OP_LOGICAL_OR, a, b)

    def not_(self, a: int) -> int:
        return self.op(self.t_bool(), OP_LOGICAL_NOT, a)

    def _logical(self, opcode: int, a: int, b: int) -> int:
        return self.op(self.t_bool(), opcode, a, b)

    def to_f32(self, uint_value: int) -> int:
        return self.op(self.t_f32(), OP_CONVERT_U_TO_F, uint_value)

    def to_u32(self, float_value: int) -> int:
        return self.op(self.t_u32(), OP_CONVERT_F_TO_U, float_value)

    def to_i32(self, float_value: int) -> int:
        """`float → int`（有符号，`OpConvertFToS`）。

        明暗格那类「可正可负的格子坐标」必须走这条：`to_u32` 对负数是**未定义**，
        驱动上表现为格子花纹整片消失或乱跳（踩过）。
        """
        return self.op(self.t_i32(), OP_CONVERT_F_TO_S, float_value)

    def i_add(self, a: int, b: int) -> int:
        return self.op(self.t_i32(), OP_IADD, a, b)

    def i_and(self, a: int, b: int) -> int:
        return self.op(self.t_i32(), OP_BITWISE_AND, a, b)

    def i_eq(self, a: int, b: int) -> int:
        return self.op(self.t_bool(), OP_I_EQUAL, a, b)

    def _u32(self, op: str, x: int) -> None:
        self._need(self.ty(x) == self.t_u32() or self.ty(x) == ('int', 32, 0), f"{op} 参数不是 u32：{x}->{self.ty(x)}")

    def u_mul(self, a: int, b: int) -> int:
        self._u32("u_mul", a); self._u32("u_mul", b)
        return self.op(self.t_u32(), OP_IMUL, a, b)

    def u_add(self, a: int, b: int) -> int:
        self._u32("u_add", a); self._u32("u_add", b)
        return self.op(self.t_u32(), OP_IADD, a, b)

    def u_sub(self, a: int, b: int) -> int:
        self._u32("u_sub", a); self._u32("u_sub", b)
        return self.op(self.t_u32(), OP_ISUB, a, b)

    def u_xor(self, a: int, b: int) -> int:
        self._u32("u_xor", a); self._u32("u_xor", b)
        return self.op(self.t_u32(), OP_BITWISE_XOR, a, b)

    def u_and(self, a: int, b: int) -> int:
        self._u32("u_and", a); self._u32("u_and", b)
        return self.op(self.t_u32(), OP_BITWISE_AND, a, b)

    def u_shr(self, a: int, shift: int) -> int:
        return self.op(self.t_u32(), OP_SHIFT_RIGHT_LOGICAL, a, shift)

    def u_lt(self, a: int, b: int) -> int:
        self._u32("u_lt", a); self._u32("u_lt", b)
        return self.op(self.t_bool(), OP_I_U_LESS_THAN, a, b)

    def u_ge(self, a: int, b: int) -> int:
        """无符号 `a >= b`（`OpUGreaterThanEqual`；下标/循环计数一律走这条）。"""
        self._u32("u_ge", a); self._u32("u_ge", b)
        return self.op(self.t_bool(), OP_I_U_GREATER_THAN_EQUAL, a, b)

    def u_ult(self, a: int, b: int) -> int:
        """无符号 `a < b`。"""
        self._u32("u_ult", a); self._u32("u_ult", b)
        return self.op(self.t_bool(), OP_I_U_LESS_THAN, a, b)

    def u_mod(self, a: int, b: int) -> int:
        self._u32("u_mod", a); self._u32("u_mod", b)
        return self.op(self.t_u32(), 137, a, b)

    def u_div(self, a: int, b: int) -> int:
        self._u32("u_div", a); self._u32("u_div", b)
        return self.op(self.t_u32(), 134, a, b)

    def vdiv(self, vector: int, scalar: int) -> int:
        """`vec / 标量`（逐分量）：SPIR-V 的 `OpFDiv` 两端类型必须一致，先摊成同维向量。"""
        return self.op(self.ty(vector), OP_FDIV, vector, self.splat(vector, scalar))

    def splat(self, like: int, scalar: int) -> int:
        """把标量摊成与 `like` 同维的向量（`vec3(x,x,x)`）。"""
        dim = self.dim_of(like)
        return self.op(self.ty(like), OP_COMPOSITE_CONSTRUCT, *([scalar] * dim))

    def dim_of(self, value: int) -> int:
        """`value` 的向量维度（标量/未知给 1）。"""
        ty = self.type_of.get(value, value)
        return self._vec_dim.get(ty, 1)

    # ---- GLSL ES 3.00 转译（片元内核：gl_FragCoord + 一张图像 uniform + out vec4）----
    def store_out(self, rgb) -> None:
        """GLSL 路径：记录最终 `vec3`；`finish()` 时补发 `OpStore` 到片元输出 `frag_color`（Location 0）。"""
        self._output_value = rgb

    def _emit_output(self) -> None:
        """补发片元输出变量的声明与写入（在 `finish()` 里调用，位于函数体之后）。

        SPIR-V 的模块布局是 类型/常量 → 全局变量 → 函数体；全局变量区在 `self.globals`，
        函数体在 `self.body`。但 `emit()` 在 `in_global=False` 之后会把 `OpVariable` 写进 `body`。
        这里手工把 `OpVariable`（以及它的 `Location` 装饰）放回 `globals` 末尾。
        """
        if self._output_value is None or self._output_var is not None:
            return
        v4t = self.t_v(4)
        alpha = self.c_f32(1.0)
        v4 = self.op(v4t, OP_COMPOSITE_CONSTRUCT, self._output_value, alpha)
        ptr = self.t_ptr(STORAGE_OUTPUT, v4t)
        self._out_ptr_type = ptr
        var = self.new_id()
        self.type_of[var] = ptr
        # Location 装饰：`emit()` 会把 OP_DECORATE 放进 self.decos（恒为模块级段）。
        self.emit(OP_DECORATE, var, DECORATION_LOCATION, 0)
        # OpVariable：storage class = Output；手工追加到 globals 尾部（紧跟之前的全局变量）。
        self.globals.extend([(4 << 16) | OP_VARIABLE, ptr, var, STORAGE_OUTPUT])
        self._output_var = var
        self.emit(OP_STORE, var, v4)

    def build_gles(self) -> str:
        """把**片元**模块整条转成 GLSL ES 3.00 文本（只认本生成器会发出的指令子集）。

        本生成器产出的控制流只有三种结构（见 `if_` / `loop`）：
          - `OpSelectionMerge` 条件块：`br_cond(cond, then, merge)`，then 块在模块布局里
            紧跟 header，以 `br(merge)` 收口 → `if (cond) { <then 区段> }`；
          - `OpLoopMerge` 循环头：header `br(body)`；body 是条件块 `br_cond(cond, merge, next)`
            （`loop().until()`）→ `while (true) { ... if (cond) break; ... }`；
          - 其余块按模块内布局顺序顺序翻译。
        结构块用「布局下标区间」表示：header..merge-1 属于本结构，merge 之后回到外层继续。
        """
        assert self.model_name == "fragment", "build_gles 只支持片元内核"

        def split(seq):
            ops = []
            i = 0
            while i < len(seq):
                wc = seq[i] >> 16
                ops.append((seq[i] & 0xFFFF, seq[i + 1 : i + wc]))
                i += wc
            return ops

        globs = split(self.globals)
        body = split(self.body)
        decos = split(self.decos)

        # ---- 类型表 ----
        types: dict[int, str] = {}
        for op, a in globs:
            if op == OP_TYPE_POINTER:
                types[a[0]] = "ptr:" + str(a[2])
        for op, a in globs:
            if op == OP_TYPE_VOID: types[a[0]] = "void"
            elif op == OP_TYPE_BOOL: types[a[0]] = "bool"
            elif op == OP_TYPE_INT: types[a[0]] = ("int" if a[2] else "uint")
            elif op == OP_TYPE_FLOAT: types[a[0]] = "float"
            elif op == OP_TYPE_IMAGE: types[a[0]] = "image2D"
            elif op == OP_TYPE_SAMPLED_IMAGE: types[a[0]] = "sampler2D"
            elif op == 33: types[a[0]] = "fn"
            elif op == OP_TYPE_VECTOR:
                pref = {"float": "vec", "int": "ivec", "uint": "uvec", "bool": "bvec"}[types[a[1]]]
                types[a[0]] = f"{pref}{a[2]}"

        builtin_ids: set[int] = set()
        for op, a in decos:
            if op == OP_DECORATE and a[1] == DECORATION_BUILTIN:
                builtin_ids.add(a[0])
        # 图像 uniform（`UniformConstant` 的 image 变量）按声明顺序命名：
        # 第 0 张 `u_params`，其后 `u_params1`、`u_params2`…（与 `image_uniform_setup(binding)` 的 binding 顺序一致）。
        samplers: list[str] = []
        sampler_of: dict[int, str] = {}
        for op, a in globs:
            if op == OP_VARIABLE and a[2] == STORAGE_UNIFORM_CONSTANT:
                ptr_ty = types.get(a[0], "")
                if ptr_ty.startswith("ptr:") and types.get(int(ptr_ty[4:])) == "image2D":
                    idx = len(samplers)
                    name = "u_params" if idx == 0 else f"u_params{idx}"
                    samplers.append(name)
                    sampler_of[a[1]] = name
        out_var = None
        for op, a in globs:
            if op == OP_VARIABLE and a[2] == STORAGE_OUTPUT:
                out_var = a[1]
        assert out_var is not None, "片元模块缺输出变量"
        builtin_ids.discard(out_var)
        out_name = "frag_color"

        # ---- 常量表：id → GLSL 字面量 ----
        # 生成器把常量都放在 globals（OpType*/OpConstant*）；`val()` 遇到这些 id 直接内联字面量，
        # 它们不占局部变量，也不出现在 body 里。
        import struct as _struct
        def _f32(u):
            return _struct.unpack("<f", _struct.pack("<I", u & 0xFFFFFFFF))[0]
        const_val: dict[int, str] = {}
        for op, a in globs:
            if op == OP_CONSTANT:
                rt, res, bits = a[0], a[1], a[2]
                ty = types.get(rt)
                if ty == "float":
                    v = _f32(bits)
                    if v != v or v in (float("inf"), float("-inf")):
                        # GLSL ES 3.00 没有 inf/nan 字面量（`inf.0` 会被 ANGLE 报
                        # `'inf' : undeclared identifier`）；用位重解释保留精确语义。
                        if v != v:
                            const_val[res] = f"uintBitsToFloat(0x{bits & 0xFFFFFFFF:08x}u)"
                        elif v > 0:
                            const_val[res] = "uintBitsToFloat(0x7f800000u)"
                        else:
                            const_val[res] = "uintBitsToFloat(0xff800000u)"
                        continue
                    s_ = repr(float(v))
                    if "e" not in s_ and "." not in s_:
                        s_ += ".0"
                    const_val[res] = s_
                elif ty == "uint":
                    const_val[res] = f"{bits & 0xFFFFFFFF}u"
                elif ty == "int":
                    b = bits & 0xFFFFFFFF
                    if b >= 0x80000000: b -= 0x100000000
                    const_val[res] = str(b)
                elif ty == "bool":
                    const_val[res] = "true" if bits else "false"
                else:
                    raise RuntimeError(f"build_gles: 不支持的常量类型 {rt}->{ty}")
            elif op == OP_CONSTANT_COMPOSITE:
                rt, res = a[0], a[1]
                ty = types.get(rt)
                dim = int(ty[-1]) if ty and ty[-1].isdigit() else 0
                parts = [const_val.get(c, f"<c{c}>") for c in a[2:2+dim]]
                const_val[res] = f"{tname(rt)}(" + ", ".join(parts) + ")"
        const_ids = set(const_val)

        # 每个结果类型 id → GLSL 类型名（函数返回类型/形参/局部变量都用这个）。
        gtype: dict[int, str] = {}
        gtype_def: dict[int, str] = {}
        def tname(rt: int) -> str:
            if rt not in gtype:
                ty = types.get(rt)
                if ty not in ("void", "float", "int", "uint", "bool", "vec2", "vec3", "vec4", "ivec2", "uvec2", "sampler2D", "image2D"):
                    raise RuntimeError(f"build_gles: 无法映射类型 id {rt} -> {ty}")
                if ty == "void":
                    # `void` 是 GLSL 关键字，不能 `#define tyN void` 再拿 `tyN` 当返回类型——
                    # ANGLE 报 `'ty7' : syntax error`。void 直接写 `void`，不进 gtype_def。
                    gtype[rt] = "void"
                else:
                    gtype[rt] = f"ty{rt}"
                    gtype_def[rt] = ty
            return gtype[rt]

        names: dict[int, str] = {}
        counter = [0]
        def newname(prefix: str) -> str:
            counter[0] += 1
            return f"{prefix}{counter[0]}"
        def val(x: int) -> str:
            if x in builtin_ids:
                return "gl_FragCoord"
            if x in const_val:
                return const_val[x]
            return names.get(x, f"<unk{x}>")

        names[out_var] = out_name

        # ---- 函数体：形参 / 局部变量 / 中间结果命名 ----
        fn_start = next(i for i, (op, _) in enumerate(body) if op == OP_FUNCTION)
        fn_end = next(i for i, (op, _) in enumerate(body) if op == OP_FUNCTION_END)
        fseg = body[fn_start + 1 : fn_end]

        local_decls: list[str] = []
        # 中间结果（tN）与局部变量（sN）一样在 SPIR-V 里是整函数作用域：定义在 `if {}`
        # 分支里、合并点再用的结果，若按定义处声明就会被块作用域截断（ANGLE 报
        # `'t2408' : undeclared identifier`）。所以 tN 一律在 main_fn 顶部声明、定义处只赋值。
        t_decls: list[str] = []
        for op, a in fseg:
            if op == OP_FUNCTION_PARAMETER:
                rt, res = a[0], a[1]
                names[res] = newname("p")
                builtin_ids.add(res)
            elif op == OP_VARIABLE:
                ptr_ty, res = a[0], a[1]
                if ptr_ty not in types:
                    continue  # 全局（uniform/sampler/输出）变量，不是函数局部
                pointee = int(types[ptr_ty].split(":", 1)[1])
                names[res] = newname("s")
                local_decls.append(f"    {tname(pointee)} {names[res]};")
            elif op in (OP_LABEL, OP_BRANCH, OP_BRANCH_CONDITIONAL, OP_RETURN, OP_RETURN_VALUE,
                        OP_LOOP_MERGE, OP_SELECTION_MERGE, OP_STORE, OP_PHI, OP_FUNCTION,
                        OP_FUNCTION_END):
                continue
            elif op == OP_IMAGE:
                continue  # 图像对象只服务 OpImageRead，GLSL 里不产生变量
            else:
                rt, res = a[0], a[1]
                if res in const_ids:
                    continue
                if res not in builtin_ids and res not in names:
                    names[res] = newname("t")
                    t_decls.append(f"    {tname(rt)} {names[res]};")

        # `OpImage` 的结果（图像对象）→ 它取样的那个 sampler 变量：GLSL 里没有中间变量，直接写 uniform 名。
        image_of: dict[int, int] = {}
        for op, a in fseg:
            if op == OP_IMAGE:
                image_of[a[1]] = a[2]

        # ---- 块表（按模块布局顺序）----
        blocks: dict[int, tuple[list, tuple]] = {}
        order: list[int] = []
        i = 0
        while i < len(fseg) and fseg[i][0] != OP_LABEL:
            i += 1
        while i < len(fseg):
            op, a = fseg[i]
            assert op == OP_LABEL, f"build_gles: 期望 OpLabel，实得 {op}"
            lbl = a[0]
            j = i + 1
            while j < len(fseg) and fseg[j][0] not in (OP_LABEL, OP_BRANCH, OP_BRANCH_CONDITIONAL, OP_RETURN, OP_RETURN_VALUE):
                j += 1
            blocks[lbl] = (fseg[i + 1 : j], fseg[j] if j < len(fseg) else (OP_RETURN, []))
            order.append(lbl)
            i = j + 1
        pos = {lbl: k for k, lbl in enumerate(order)}

        # ---- 合并点 / 循环信息 ----
        loop_head: dict[int, tuple[int, int]] = {}  # header -> (merge, cont)
        sel_head: dict[int, int] = {}               # header -> merge 标签
        for lbl in order:
            ops, _term = blocks[lbl]
            for op, a in ops:
                if op == OP_LOOP_MERGE:
                    loop_head[lbl] = (a[0], a[1])
                elif op == OP_SELECTION_MERGE:
                    sel_head[lbl] = a[0]
        for lbl, (merge, _cont) in loop_head.items():
            assert pos[merge] > pos[lbl], f"build_gles: 循环 merge {merge} 不在 header {lbl} 之后"
        cont_blocks = {cont: hdr for hdr, (_m, cont) in loop_head.items()}
        for lbl, merge in sel_head.items():
            assert pos[merge] > pos[lbl], f"build_gles: merge {merge} 不在 header {lbl} 之后"

        lines: list[str] = []
        ind = [1]
        def emit(text: str) -> None:
            lines.append("    " * ind[0] + text)

        def emit_ops(ops) -> None:
            for op, a in ops:
                if op in (OP_LOOP_MERGE, OP_SELECTION_MERGE, OP_VARIABLE, OP_DECORATE):
                    continue
                if op == OP_LOAD:
                    rt, res, ptr = a
                    if res in builtin_ids:
                        emit(f"{names[res]} = gl_FragCoord;")
                    else:
                        emit(f"{names[res]} = {val(ptr)};")
                elif op == OP_STORE:
                    ptr, obj = a
                    if ptr == out_var:
                        emit(f"{out_name} = {val(obj)};")
                    else:
                        emit(f"{val(ptr)} = {val(obj)};")
                elif op == OP_ACCESS_CHAIN:
                    raise RuntimeError("build_gles: 片元模块不应出现 OpAccessChain（SSBO 只走 Vulkan 计算内核）")
                elif op == OP_EXT_INST:
                    rt, res, _set, number = a[0], a[1], a[2], a[3]
                    # GLSL.std.450 指令号 → GLSL 内建函数名（只列本内核用到的）
                    fn = {4: "abs", 8: "floor", 13: "sin", 14: "cos", 16: "asin", 17: "acos", 25: "atan", 26: "pow", 31: "sqrt",
                          37: "min", 38: "min", 40: "max", 41: "max", 43: "clamp", 46: "mix",
                          47: "step", 49: "smoothstep", 50: "fma", 66: "length", 69: "normalize",
                          70: "faceforward", 71: "reflect", 72: "refract"}.get(number)
                    if fn is None:
                        raise RuntimeError(f"build_gles: 未知 GLSL.std.450 指令 {number}")
                    emit(f"{names[res]} = {fn}({', '.join(val(x) for x in a[4:])});")
                elif op == OP_IMAGE:
                    continue
                elif op == OP_IMAGE_READ:
                    rt, res, img, coord = a
                    # coord 是 <2 x u32>（uvec2）；texelFetch 要 ivec2
                    sampler = sampler_of[image_of[img]]
                    emit(f"{names[res]} = texelFetch({sampler}, ivec2({val(coord)}), 0);")
                elif op in (OP_FADD, OP_FSUB, OP_FMUL, OP_FDIV, OP_IADD, OP_ISUB, OP_IMUL, OP_BITWISE_AND, OP_BITWISE_XOR, OP_BITWISE_OR, 137, 134):
                    rt, res, x, y = a
                    oper = {OP_FADD: "+", OP_FSUB: "-", OP_FMUL: "*", OP_FDIV: "/", OP_IADD: "+", OP_ISUB: "-", OP_IMUL: "*", OP_BITWISE_AND: "&", OP_BITWISE_XOR: "^", OP_BITWISE_OR: "|", 137: "%", 134: "/"}[op]
                    emit(f"{names[res]} = {val(x)} {oper} {val(y)};")
                elif op == OP_SHIFT_RIGHT_LOGICAL:
                    rt, res, x, y = a
                    emit(f"{names[res]} = {val(x)} >> {val(y)};")
                elif op == OP_VECTOR_TIMES_SCALAR:
                    rt, res, v, s_ = a
                    emit(f"{names[res]} = {val(v)} * {val(s_)};")
                elif op in (OP_F_ORD_LESS_THAN, OP_F_ORD_GREATER_THAN, OP_F_ORD_GREATER_THAN_EQUAL, OP_I_U_LESS_THAN, OP_I_U_GREATER_THAN_EQUAL, OP_I_EQUAL, OP_I_S_LESS_THAN):
                    rt, res, x, y = a
                    oper = {OP_F_ORD_LESS_THAN: "<", OP_F_ORD_GREATER_THAN: ">", OP_F_ORD_GREATER_THAN_EQUAL: ">=", OP_I_U_LESS_THAN: "<", OP_I_U_GREATER_THAN_EQUAL: ">=", OP_I_EQUAL: "==", OP_I_S_LESS_THAN: "<"}[op]
                    emit(f"{names[res]} = {val(x)} {oper} {val(y)};")
                elif op in (OP_LOGICAL_AND, OP_LOGICAL_OR):
                    rt, res, x, y = a
                    emit(f"{names[res]} = {val(x)} {'&&' if op == OP_LOGICAL_AND else '||'} {val(y)};")
                elif op == OP_LOGICAL_NOT:
                    rt, res, x = a
                    emit(f"{names[res]} = !{val(x)};")
                elif op == OP_SELECT:
                    rt, res, c, x, y = a
                    emit(f"{names[res]} = {val(c)} ? {val(x)} : {val(y)};")
                elif op == OP_FNEGATE:
                    rt, res, x = a
                    emit(f"{names[res]} = -{val(x)};")
                elif op == OP_CONVERT_U_TO_F:
                    rt, res, x = a
                    emit(f"{names[res]} = float({val(x)});")
                elif op == OP_CONVERT_F_TO_U:
                    rt, res, x = a
                    emit(f"{names[res]} = uint({val(x)});")
                elif op == OP_CONVERT_F_TO_S:
                    rt, res, x = a
                    emit(f"{names[res]} = int({val(x)});")
                elif op == OP_BITCAST:
                    rt, res, x = a
                    emit(f"{names[res]} = {tname(rt)}({val(x)});")
                elif op == OP_COMPOSITE_CONSTRUCT:
                    rt, res = a[0], a[1]
                    comps = [val(c) for c in a[2:]]
                    # SPIR-V 允许 `vec3(x,x,x)`（标量摊成向量），GLSL ES 不接受三参同值
                    # （`'constructor' : too many arguments`）；同 id 重复只保留一份。
                    if len(a) - 2 >= 2 and all(c == a[2] for c in a[2:]):
                        comps = comps[:1]
                    emit(f"{names[res]} = {tname(rt)}({', '.join(comps)});")
                elif op == OP_COMPOSITE_EXTRACT:
                    rt, res, vec, idx = a
                    emit(f"{names[res]} = {val(vec)}[{idx}];")
                elif op == OP_DOT:
                    rt, res, x, y = a
                    emit(f"{names[res]} = dot({val(x)}, {val(y)});")
                else:
                    raise RuntimeError(f"build_gles: 未覆盖指令 opcode={op} operands={a}")

        def block_ops_clean(ops):
            return [(op, a) for op, a in ops if op not in (OP_LOOP_MERGE, OP_SELECTION_MERGE)]

        def translate_range(lo: int, hi: int) -> bool:
            """翻译布局区间 [lo, hi)；返回 True 表示已以 return 收尾（后续块不可达）。"""
            k = lo
            while k < hi:
                lbl = order[k]
                ops, term = blocks[lbl]
                emit_ops(block_ops_clean(ops))
                t = term[0]
                if t == OP_RETURN:
                    emit("return;" if is_void_ret else "return ret_val;")
                    return True
                if t == OP_RETURN_VALUE:
                    emit(f"ret_val = {val(term[1][0])};")
                    emit("return ret_val;")
                    return True
                if t == OP_BRANCH:
                    tgt = term[1][0]
                    if lbl in loop_head:
                        # 循环头：`br(body)`；body 段 = [k+1, pos[merge])，merge 是循环出口。
                        merge, cont = loop_head[lbl]
                        mpos = pos[merge]
                        emit("while (true) {")
                        ind[0] += 1
                        translate_range(k + 1, mpos)
                        ind[0] -= 1
                        emit("}")
                        k = mpos
                        continue
                    if tgt in cont_blocks or tgt in loop_head:
                        # 循环收尾块（`br(cont)` / `br(header)`）：循环体到此结束，直接跳出本层 body。
                        # 注意：不能 emit `continue;` —— 它只在 GLSL while 内合法，而在结构翻译里
                        # 该块常出现在 while 之外（header 的 br 目标由 header 自身展开，收尾块只在
                        # 嵌套区间里被翻译），会变成语法错误。
                        k += 1
                        continue
                    nxt = pos[tgt]
                    if nxt == k + 1:
                        k += 1
                        continue
                    raise RuntimeError(f"build_gles: 非顺序跳转 块 {lbl} -> {tgt}")
                cond, yes, no = term[1][0], term[1][1], term[1][2]
                if lbl in loop_head:
                    raise RuntimeError(f"build_gles: 循环头 {lbl} 以条件终止，未支持")
                if lbl in sel_head:
                    mpos = pos[sel_head[lbl]]
                    # 本生成器：`br_cond(cond, then, merge)`，then 在布局上紧跟 header，
                    # 以 `br_merge` 收口 → `if (cond) { <[k+1, mpos)> }`。
                    # `br_cond(cond, merge, then)`（反相）：then = no = k+1。
                    if pos.get(yes, -1) == k + 1:
                        emit(f"if ({val(cond)}) {{")
                        then_lo, then_hi = k + 1, mpos
                    elif pos.get(no, -1) == k + 1:
                        emit(f"if (!({val(cond)})) {{")
                        then_lo, then_hi = k + 1, mpos
                    else:
                        raise RuntimeError(f"build_gles: 选择块 {lbl} 的 then 不在顺序位置 cond={cond} yes={yes} no={no}")
                    ind[0] += 1
                    translate_range(then_lo, then_hi)
                    ind[0] -= 1
                    emit("}")
                    k = mpos
                    continue
                # 非 header 条件块：通常是循环体开头的 `loop().until()` 判定
                if pos.get(yes, -1) > k and pos.get(no, -1) == k + 1:
                    emit(f"if ({val(cond)}) break;")
                    k += 1
                    continue
                if pos.get(no, -1) > k and pos.get(yes, -1) == k + 1:
                    emit(f"if (!({val(cond)})) break;")
                    k += 1
                    continue
                raise RuntimeError(f"build_gles: 未识别的条件块 {lbl} cond={cond} yes={yes} no={no}")

        fn_op = body[fn_start][1]
        ret_ty_id = fn_op[0]
        ret_ty_id = self.type_of.get(ret_ty_id, ret_ty_id)  # OP_TYPE_FUNCTION 的操作数是函数类型 id
        is_void_ret = types.get(ret_ty_id) == "void"

        body_lines: list[str] = []
        saved_lines = lines
        lines = body_lines
        ind[0] = 1
        translate_range(0, len(order))
        lines = saved_lines

        p_decl = []
        for op, a in fseg:
            if op == OP_FUNCTION_PARAMETER:
                p_decl.append(f"{tname(a[0])} {names[a[1]]}")

        out_lines: list[str] = [
            "#version 300 es",
            "// 本文件由 02_geom23_toolkit/3D/src/render/raytrace/shaders/gen_v2.py 自动生成，请勿手改。",
            "// 与 raytrace_v2.spv（Vulkan 计算内核）同源：同一份 SPIR-V 模块转译成 GLSL ES 3.00。",
            "precision highp float;",
            "precision highp int;",
            "",
            *[f"uniform highp sampler2D {name};" for name in samplers],
            f"out vec4 {out_name};",
            "",
        ]
        for rt, ty in gtype_def.items():
            if ty in ("float", "int", "uint", "bool", "vec2", "vec3", "vec4", "ivec2", "uvec2"):
                out_lines.append(f"#define {gtype[rt]} {ty}")
            # 图像/采样器类型只为 OpImage/OpImageRead 的 SPIR-V 类型登记服务，GLSL 里没有对应 #define
        out_lines.append("")
        out_lines.append(f"{tname(ret_ty_id)} main_fn({', '.join(p_decl)}) {{")
        if not is_void_ret:
            out_lines.append(f"    {tname(ret_ty_id)} ret_val;")
        out_lines.extend(local_decls)
        out_lines.extend(t_decls)
        out_lines.extend(body_lines)
        out_lines.append("}")
        out_lines.append("")
        out_lines.append("void main() {")
        if is_void_ret:
            # 结果在 main_fn 里直接写进 `frag_color`（`store_out` → `OP_STORE out_var`）。
            out_lines.append("    main_fn();")
        else:
            out_lines.append(f"    {out_name} = vec4(main_fn(), 1.0);")
        out_lines.append("}")
        return "\n".join(out_lines) + "\n"
    def finish(self) -> None:
        if self._output_value is not None and self._output_var is None:
            self._emit_output()
            # 输出变量按 SPIR-V 模块结构（类型/常量 → 全局变量 → 函数）必须排在所有 globals 之后，
            # 但 `self.emit` 会把它插在 globals 末尾、函数体之前——正好，无需调整。
        # 局部变量统一插到函数第一个块的头（SPIR-V 规定），再收口。
        if self._var_insert is not None and self._func_vars:
            self.body[self._var_insert:self._var_insert] = self._func_vars
            self._func_vars = []
        self.emit(OP_RETURN)
        self.emit(OP_FUNCTION_END)


class _Block:
    def __init__(self, shader: Shader, merge: int) -> None:
        self.s = shader
        self.merge = merge

    def __enter__(self) -> "_Block":
        return self

    def __exit__(self, *exc) -> None:
        self.s.br(self.merge)
        self.s.emit(OP_LABEL, self.merge)


class _Loop:
    def __init__(self, shader: Shader, header, body, cont, merge) -> None:
        self.s = shader
        self.header = header
        self.body = body
        self.cont = cont
        self.merge = merge
        self.armed = False

    def until(self, cond: int) -> None:
        """条件成立就跳出（必须在 `with` 的第一句调用）。

        实现：body 的第一条就是 `br_cond(cond, 继续块, merge)`——跳出到合并点，
        在结构化控制流里等于 `break`，校验器接受。多开一个块是因为
        `OpLabel` 之后只能有一条终止指令，同一个块里写不了第二支。
        """
        if self.armed:
            raise RuntimeError("until() 只能调用一次（body 开头）")
        self.armed = True
        nxt = self.s.new_id()
        # cond 为真 → **跳出去**（merge），为假 → 走下一块继续循环体。
        self.s.br_cond(cond, self.merge, nxt)
        self.s.emit(OP_LABEL, nxt)

    def __enter__(self) -> "_Loop":
        return self

    def __exit__(self, *exc) -> None:
        s = self.s
        s.br(self.cont)
        s.emit(OP_LABEL, self.cont)
        s.br(self.header)
        s.emit(OP_LABEL, self.merge)


