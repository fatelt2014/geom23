#!/usr/bin/env python3
"""生成 `compute/gradient.spv`（手写 SPIR-V 指令表，无外部工具链）。

为什么不是 `glslc`：本机没有 Vulkan SDK（`winget install` 需要交互式提权，装不上），
Windows SDK 自带的 `dxc.exe` 是**未编入 SPIR-V codegen** 的版本（直接报
`SPIR-V CodeGen not available`）。仓库的既定做法是「产物入库、生成器入库」，
所以这里按 `gradient.comp` 的语义手写指令表——**改内核就必须同时改这里并重跑**。

用法：
    python 01_geom23_sdk/gpu/src/shader/gen_spirv.py

输出：同目录 `compute/gradient.spv`（小端、4 字节对齐）。

语义（与 `gradient.comp` 逐句对应）：
    dst.values[gl_GlobalInvocationID.x] = src.values[gl_GlobalInvocationID.x] * 2.0 + 1.0
"""

from __future__ import annotations

import os
import struct

# ---- SPIR-V 常量（只抄本条内核用到的）----
MAGIC = 0x07230203
VERSION = 0x00010000  # SPIR-V 1.0：与 Vulkan 1.0 设备（本仓实例上送 1.0）严格对齐

OP_CAPABILITY = 17
OP_MEMORY_MODEL = 14
OP_ENTRY_POINT = 15
OP_EXECUTION_MODE = 16
OP_TYPE_VOID = 19
OP_TYPE_INT = 21
OP_TYPE_FLOAT = 22
OP_TYPE_VECTOR = 23
# 贴图通路（片元采样 `set 1 / binding 0` 的 combined image sampler）。
# `OpTypeImage` 参数：`SampledType f32, Dim=2D(1), Depth=0, Arrayed=0, MS=0, Sampled=1, Format=0`。
# 编号在这套手写指令表里没有校验器兜底，写错不会崩、只会静默算错，必须与规范表逐号对齐。
OP_TYPE_IMAGE = 25
OP_TYPE_SAMPLER = 26
OP_TYPE_SAMPLED_IMAGE = 27
OP_IMAGE_SAMPLE_IMPLICIT_LOD = 87
OP_TYPE_RUNTIME_ARRAY = 29
OP_TYPE_STRUCT = 30
OP_TYPE_POINTER = 32
OP_TYPE_FUNCTION = 33
OP_CONSTANT = 43
OP_FUNCTION = 54
OP_FUNCTION_END = 56
OP_VARIABLE = 59
OP_LOAD = 61
OP_STORE = 62
OP_ACCESS_CHAIN = 65
OP_DECORATE = 71
OP_MEMBER_DECORATE = 72
OP_FADD = 129
# `OpFSub` / `OpFNegate`：没有 `GLSL.std.450` 扩展也能用，用来做 `1 − metallic`。
OP_FSUB = 131
OP_FMUL = 133
OP_FDIV = 136
# `normalize` / Smith-G 需要开方：唯一用到的扩展是 `GLSL.std.450` 的 `Sqrt`。
OP_EXT_INST_IMPORT = 11
OP_EXT_INST = 12
GLSL450_SQRT = 31
# 浮动位移要用 `Sin`：`GLSL.std.450` 的第 13 号指令（Sqrt 是 31）。
GLSL450_SIN = 13
# 出口 sRGB 编码要用 `Pow`：`GLSL.std.450` 的第 26 号指令（`x^y`，两个 float 操作数）。
GLSL450_POW = 26
OP_F_ORD_LESS_THAN = 184
# 整数算术与控制流（anim_eval 内核用：下标计算 + 尾块保护）
OP_IADD = 128
OP_IMUL = 132
OP_CONVERT_F_TO_U = 109
# 172 是 OpUGreaterThan，OpULessThan 是 176 —— 写错值的后果不是画错，是「全部线程早退」，
# 输出缓冲原封不动（读回全零），所以这里必须与规范表逐号对齐。
OP_U_LESS_THAN = 176
OP_SELECTION_MERGE = 247
OP_BRANCH = 249
OP_BRANCH_CONDITIONAL = 250
OP_LABEL = 248
OP_RETURN = 253

CAP_SHADER = 1
# 灯表槽数：与 `gpu::scene::LIGHT_CAP` 必须相等（`LightTable::bytes` 的 16 + 64×8 = 528 B）。
LIGHT_SLOTS = 8
ADDRESSING_LOGICAL = 0
MEMORY_MODEL_GLSL450 = 1
EXECUTION_MODEL_VERTEX = 0
EXECUTION_MODEL_FRAGMENT = 4
EXECUTION_MODEL_GLCOMPUTE = 5
EXECUTION_MODE_LOCAL_SIZE = 17
# 片元着色器**必须**声明 `OriginUpperLeft`（7）——漏了它模块本身建得出来，
# 但 AMD 驱动在 `vkCreateGraphicsPipelines` 编译期直接崩进程（0xC0000005），
# 不是返回错误码。本内核踩过一次，记录在此。
EXECUTION_MODE_ORIGIN_UPPER_LEFT = 7

DECORATION_BLOCK = 2
DECORATION_BUFFER_BLOCK = 3
DECORATION_COL_MAJOR = 5
DECORATION_MATRIX_STRIDE = 7
DECORATION_BUILTIN = 11
DECORATION_LOCATION = 30
DECORATION_BINDING = 33
DECORATION_DESCRIPTOR_SET = 34
DECORATION_OFFSET = 35
# 运行时数组**必须**带 `ArrayStride`（元素 4 字节）；漏了它驱动直接判管线无效，
# 而模块本身还能创建成功——现象就是「着色器模块就绪，管线报 -3」。
DECORATION_ARRAY_STRIDE = 6
BUILTIN_POSITION = 0
BUILTIN_FRAG_COORD = 15
BUILTIN_GLOBAL_INVOCATION_ID = 28
# 天空顶点着色器不取顶点缓冲，只靠 `gl_VertexIndex` 决定三个角（42 是 Builtin VertexIndex）。
BUILTIN_VERTEX_INDEX = 42
# `OpIEqual`：把 `gl_VertexIndex` 与常量比大小，选三个角的坐标。
OP_I_EQUAL = 170

STORAGE_UNIFORM_CONSTANT = 0  # 贴图采样器：`UniformConstant`，不进 `OpEntryPoint` 接口表
STORAGE_INPUT = 1
STORAGE_UNIFORM = 2  # SPIR-V 1.0 的 SSBO 用 Uniform + BufferBlock
STORAGE_OUTPUT = 3
STORAGE_PUSH_CONSTANT = 9
FUNCTION_CONTROL_NONE = 0

OP_TYPE_MATRIX = 24
# 定长数组（灯表的 `items[8]`）：`OpTypeArray` = 28（`OpTypeRuntimeArray` 才是 29）。
# 用定长而不是运行时数组：UBO 的尺寸必须是编制期常量，着色器才能用常量下标取槽。
OP_TYPE_ARRAY = 28
OP_TYPE_BOOL = 20
OP_COMPOSITE_CONSTRUCT = 80
OP_COMPOSITE_EXTRACT = 81
# 只能出现在**模块全局区**（任何 `OpFunction` 之前）的指令。生成器的写法是
# 「先写函数头、再就地 `const(...)`」，所以这里列出来让 `Assembler.emit` 把它们
# 自动挪到第一条 `OpFunction` 前面（见 `Assembler.global_insert` 的注释）。
OP_UNDEF = 1
OP_CONSTANT_TRUE = 41
OP_CONSTANT_FALSE = 42
OP_CONSTANT_COMPOSITE = 44
GLOBAL_ONLY_OPCODES = frozenset(
    {OP_UNDEF, OP_CONSTANT_TRUE, OP_CONSTANT_FALSE, OP_CONSTANT, OP_CONSTANT_COMPOSITE}
)
OP_VECTOR_TIMES_SCALAR = 142
OP_MATRIX_TIMES_VECTOR = 145
# `OpDot` = 148（**不是 147**）：SPIR-V 1.6 里 146 = `OpMatrixTimesMatrix`、
# 147 = `OpOuterProduct`、148 = `OpDot`、149 = `OpIAddCarry`。
# 曾经写成 147：拿 `OpOuterProduct` 去算一个 `float` 结果，是非法指令，这台 AMD 驱动
# 在 `vkCreateGraphicsPipelines` 里直接 `0xC0000005` 崩进程（2026-12-16 实测）。
# 现在全文件**不使用** `OpDot`：`vdot` 已展开成乘加（`vcomp` + `fmul` + `fadd`），
# 少一条「编号靠记」的指令。这套手写指令表没有校验器，写错编号不会崩就是静默算错。
OP_DOT = 148
OP_SELECT = 169
OP_F_ORD_GREATER_THAN = 186

LOCAL_SIZE_X = 64


class Assembler:
    """极小的 id 分配 + 指令拼装器（够写这条内核，不追求通用）。"""

    def __init__(self) -> None:
        self.next_id = 1
        self.words: list[int] = []
        self.named: dict[str, int] = {}
        # 全局区插入点：第一条 `OpFunction` 在 `self.words` 里的起始下标。
        # `None` 表示还没进函数体，常量照常追加即可。
        self.global_insert: int | None = None

    def new_id(self, name: str) -> int:
        ident = self.next_id
        self.next_id += 1
        self.named[name] = ident
        return ident

    def emit(self, opcode: int, *operands: int) -> None:
        words = [((1 + len(operands)) << 16) | opcode]
        words.extend(operands)
        if self.global_insert is not None and opcode in GLOBAL_ONLY_OPCODES:
            # 常量必须落在**模块全局区**（任何 `OpFunction` 之前）。生成器习惯「写完函数头
            # 再就地 const(...)」，直接追加会把 `OpConstant` 塞进函数体——这是非法布局，
            # AMD 驱动不报错、照样建管线，但读到的是 0（现象：整幅天空写成黑，
            # 2026-12-16 定位）。这里统一把它们挪到第一条 `OpFunction` 之前。
            at = self.global_insert
            self.words[at:at] = words
            self.global_insert = at + len(words)
            return
        if opcode == OP_FUNCTION and self.global_insert is None:
            self.global_insert = len(self.words)
        self.words.extend(words)

    def emit_string(self, opcode: int, prefix: list[int], text: str, suffix: list[int]) -> None:
        """带字符串字面量的指令：`[prefix..., 字符串字, ..., suffix...]`。

        `OpEntryPoint` 的布局是「执行模型、入口 id、**名字串**、接口变量表」——
        串必须紧跟在入口 id 后面。把接口表塞到串前面，驱动读到的名字就是乱码，
        现象是「模块能建、管线报 `VK_ERROR_INITIALIZATION_FAILED`」（本内核实测踩过）。
        """
        raw = text.encode("utf-8") + b"\x00"
        raw += b"\x00" * ((4 - len(raw) % 4) % 4)
        operands = list(prefix)
        operands.extend(struct.unpack(f"<{len(raw) // 4}I", raw))
        operands.extend(suffix)
        self.emit(opcode, *operands)

    def build(self) -> bytes:
        header = [MAGIC, VERSION, 0, self.next_id, 0]
        return struct.pack(f"<{len(header) + len(self.words)}I", *header, *self.words)


def build_gradient() -> bytes:
    a = Assembler()

    # 类型与常量先分配 id，指令顺序上允许「先用后声明」（SPIR-V 允许前向引用）。
    fn = a.new_id("%main")
    void = a.new_id("%void")
    fn_type = a.new_id("%fn_void")
    uint = a.new_id("%uint")
    float_t = a.new_id("%float")
    v3uint = a.new_id("%v3uint")
    uint_0 = a.new_id("%uint_0")
    float_2 = a.new_id("%float_2")
    float_1 = a.new_id("%float_1")
    ptr_in_v3uint = a.new_id("%ptr_in_v3uint")
    gid = a.new_id("%gl_GlobalInvocationID")
    ptr_in_uint = a.new_id("%ptr_in_uint")
    rt_float = a.new_id("%rt_float")
    src_struct = a.new_id("%src_struct")
    ptr_src_struct = a.new_id("%ptr_src_struct")
    ptr_float = a.new_id("%ptr_float")
    src = a.new_id("%src")
    dst_struct = a.new_id("%dst_struct")
    ptr_dst_struct = a.new_id("%ptr_dst_struct")
    dst = a.new_id("%dst")
    uint_1 = a.new_id("%uint_1")
    index_ptr = a.new_id("%index_ptr")
    index = a.new_id("%index")
    p_src = a.new_id("%p_src")
    v_src = a.new_id("%v_src")
    doubled = a.new_id("%doubled")
    plus_one = a.new_id("%plus_one")
    p_dst = a.new_id("%p_dst")
    label = a.new_id("%entry")

    # ---- 头部声明 ----
    a.emit(OP_CAPABILITY, CAP_SHADER)
    a.emit(OP_MEMORY_MODEL, ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450)
    # SPIR-V 1.0 的接口表**只许列 Input/Output 变量**；把 Uniform 缓冲也列进来是 1.4 才允许的，
    # 列了会被驱动直接判 `VK_ERROR_INITIALIZATION_FAILED`（本内核实测踩过）。
    a.emit_string(
        OP_ENTRY_POINT,
        [EXECUTION_MODEL_GLCOMPUTE, fn],
        "main",
        [gid],
    )
    a.emit(OP_EXECUTION_MODE, fn, EXECUTION_MODE_LOCAL_SIZE, LOCAL_SIZE_X, 1, 1)
    a.emit(OP_DECORATE, gid, DECORATION_BUILTIN, BUILTIN_GLOBAL_INVOCATION_ID)
    a.emit(OP_DECORATE, rt_float, DECORATION_ARRAY_STRIDE, 4)
    a.emit(OP_DECORATE, src_struct, DECORATION_BUFFER_BLOCK)
    a.emit(OP_MEMBER_DECORATE, src_struct, 0, DECORATION_OFFSET, 0)
    a.emit(OP_DECORATE, src, DECORATION_DESCRIPTOR_SET, 0)
    a.emit(OP_DECORATE, src, DECORATION_BINDING, 0)
    a.emit(OP_DECORATE, dst_struct, DECORATION_BUFFER_BLOCK)
    a.emit(OP_MEMBER_DECORATE, dst_struct, 0, DECORATION_OFFSET, 0)
    a.emit(OP_DECORATE, dst, DECORATION_DESCRIPTOR_SET, 0)
    a.emit(OP_DECORATE, dst, DECORATION_BINDING, 1)

    # ---- 类型、常量 ----
    a.emit(OP_TYPE_VOID, void)
    a.emit(OP_TYPE_INT, uint, 32, 0)
    a.emit(OP_TYPE_FLOAT, float_t, 32)
    a.emit(OP_TYPE_VECTOR, v3uint, uint, 3)
    a.emit(OP_CONSTANT, uint, uint_0, 0)
    a.emit(OP_CONSTANT, uint, uint_1, 1)
    a.emit(OP_CONSTANT, float_t, float_2, struct.unpack("<I", struct.pack("<f", 2.0))[0])
    a.emit(OP_CONSTANT, float_t, float_1, struct.unpack("<I", struct.pack("<f", 1.0))[0])
    a.emit(OP_TYPE_POINTER, ptr_in_v3uint, STORAGE_INPUT, v3uint)
    a.emit(OP_TYPE_POINTER, ptr_in_uint, STORAGE_INPUT, uint)
    a.emit(OP_TYPE_RUNTIME_ARRAY, rt_float, float_t)
    a.emit(OP_TYPE_STRUCT, src_struct, rt_float)
    a.emit(OP_TYPE_STRUCT, dst_struct, rt_float)
    a.emit(OP_TYPE_POINTER, ptr_src_struct, STORAGE_UNIFORM, src_struct)
    a.emit(OP_TYPE_POINTER, ptr_dst_struct, STORAGE_UNIFORM, dst_struct)
    a.emit(OP_TYPE_POINTER, ptr_float, STORAGE_UNIFORM, float_t)
    a.emit(OP_TYPE_FUNCTION, fn_type, void)
    a.emit(OP_VARIABLE, ptr_in_v3uint, gid, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_src_struct, src, STORAGE_UNIFORM)
    a.emit(OP_VARIABLE, ptr_dst_struct, dst, STORAGE_UNIFORM)

    # ---- 函数体 ----
    a.emit(OP_FUNCTION, void, fn, FUNCTION_CONTROL_NONE, fn_type)
    a.emit(OP_LABEL, label)
    a.emit(OP_ACCESS_CHAIN, ptr_in_uint, index_ptr, gid, uint_0)
    a.emit(OP_LOAD, uint, index, index_ptr)
    a.emit(OP_ACCESS_CHAIN, ptr_float, p_src, src, uint_0, index)
    a.emit(OP_LOAD, float_t, v_src, p_src)
    a.emit(OP_FMUL, float_t, doubled, v_src, float_2)
    a.emit(OP_FADD, float_t, plus_one, doubled, float_1)
    a.emit(OP_ACCESS_CHAIN, ptr_float, p_dst, dst, uint_0, index)
    a.emit(OP_STORE, p_dst, plus_one)
    a.emit(OP_RETURN)
    a.emit(OP_FUNCTION_END)

    return a.build()


PUSH_MATRIX = 0
PUSH_LIGHT = 1
PUSH_BASE = 2
PUSH_PARAMS = 3
# 第 5 个 vec4：`x` 粗糙度（见 `gpu::scene::PushConstants::extra`）。
PUSH_EXTRA = 4
# 第 6 个 vec4：`x` = 时间 t（秒），`y` = 振幅（米），`z` = 相位（弧度），`w` 未用。
# 顶点着色器里 `y += amp · sin(t + phase)`——浮动位移不在 CPU 上算。
PUSH_ANIM = 5
# 第 7–9 个 vec4：模型矩阵的三行 `[m0_x, m0_y, m0_z, t_x] …`（把平移塞进 `.w`，省一个 vec4）。
PUSH_MODEL0 = 6
# 第 10–12 个 vec4：逆转置法线矩阵的三行（`w` 用于天顶色，见 `PUSH_SKY`）。
PUSH_NMAT0 = 9
# 第 13 个 vec4：`xyz` = 地平色（线性），`a` = 是否带方向色（0 = 纯标量环境光）。
# 天顶色借 `nmat` 三行的 `.w`（那三个分量本来没用），这样不必把推送常量撑到 272 字节：
# 桌面 Vulkan 普遍只报 256，超了就只能整条链回落 CPU（`12` 第四编 E10）。
PUSH_SKY = 12
PUSH_SIZE = 256


def _f32(value: float) -> int:
    return struct.unpack("<I", struct.pack("<f", value))[0]


def _common_head(a: Assembler, fn: int) -> None:
    a.emit(OP_CAPABILITY, CAP_SHADER)
    a.emit(OP_MEMORY_MODEL, ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450)


def build_scene_vert() -> bytes:
    """场景顶点着色器：位置/法线进，按**灯表 UBO** 逐盏累加 Cook-Torrance。

    等价 GLSL（语义寄存于此，产物入库，仓库里没有离线 glslc）：

    ```glsl
    #version 450
    layout(location = 0) in vec3 a_pos;
    layout(location = 1) in vec3 a_normal;
    layout(location = 2) in vec2 a_uv;      // 新增：primvars:st（左下原点、V 向上、不翻 V）
    layout(location = 0) out vec4 v_color;  // 线性
    layout(location = 1) out vec2 v_uv;     // 新增：原样透传给片元采样贴图
    layout(push_constant) uniform Push {
        mat4 mvp;    // 模型 × 视图 × 投影
        vec4 light;  // **已废**（灯表进 UBO 后不再读；字段留着是为了不改推送常量的字节口径）
        vec4 base;   // rgb = 基色（线性），a = 金属度
        vec4 params; // x = 环境光，yzw = **已废**（旧单灯颜色）
        vec4 extra;  // x = 粗糙度，yzw = 眼睛位置（**世界空间**）
        vec4 anim;   // x = 时间 t（秒），y = 振幅（米），z = 相位（弧度），w = 角速度（rad/s）
        vec4 model0; // 模型矩阵第 0 行，w = 平移 x
        vec4 model1; // 模型矩阵第 1 行，w = 平移 y
        vec4 model2; // 模型矩阵第 2 行，w = 平移 z
        vec4 nmat0;  // 逆转置法线矩阵第 0 行（w = 天顶色 r）
        vec4 nmat1;  // 逆转置法线矩阵第 1 行（w = 天顶色 g）
        vec4 nmat2;  // 逆转置法线矩阵第 2 行（w = 天顶色 b）
        vec4 sky;    // rgb = 地平色，a = 方向色开关 + 2·双面
    } pc;
    // 灯表：**一份 = 一整帧**（不是逐实例）。set 0 / binding 0，656 B。
    layout(set = 0, binding = 0) uniform Lights {
        vec4 header;      // x = 盏数（超 8 盏的部分 CPU 侧已按上限截断并报数）
        vec4 items[8][5]; // [i][0] = place+kind、[i][1] = color+intensity、
                          // [i][2] = axis+num、[i][3] = cone/flags、
                          // [i][4] = diffuse/specular（USD `inputs:diffuse` / `inputs:specular`）
    } lights;
    const float PI = 3.141592653589793;
    float ggx_d(float nh, float alpha) {
        float a2 = alpha * alpha;
        float d = nh * nh * (a2 - 1.0) + 1.0;
        return a2 / max(PI * d * d, 1e-8);
    }
    float smith_g1(float nx, float alpha) {
        float a2 = alpha * alpha;
        float c = clamp(nx, 0.0, 1.0);
        return 2.0 * c / max(c + sqrt(a2 + (1.0 - a2) * c * c), 1e-6);
    }
    void main() {
        // 先在模型空间做浮动位移，再换世界空间——世界坐标与裁剪坐标都基于同一次位移。
        vec3 p_m = a_pos;
        p_m.y += pc.anim.y * sin(pc.anim.x * pc.anim.w + pc.anim.z);
        vec3 p_w = vec3(dot(pc.model0, vec4(p_m, 1.0)),
                        dot(pc.model1, vec4(p_m, 1.0)),
                        dot(pc.model2, vec4(p_m, 1.0)));
        // 法线换世界空间：逆转置（`w = 0` 只吃方向），归一化顺带吃掉非等比缩放的长度差。
        vec3 n_raw = vec3(dot(pc.nmat0, vec4(a_normal, 0.0)),
                          dot(pc.nmat1, vec4(a_normal, 0.0)),
                          dot(pc.nmat2, vec4(a_normal, 0.0)));
        vec3 n = normalize(n_raw);
        vec3 v = normalize(pc.extra.yzw - p_w);
        float m = clamp(pc.base.a, 0.0, 1.0);
        float r = clamp(pc.extra.x, 0.0, 1.0);
        vec3 albedo = pc.base.rgb;
        float nl = max(dot(n, l), 0.0);
        float nv = dot(n, v);
        vec3 f_d = vec3(0.0);
        vec3 f_s = vec3(0.0);
        if (nl > 0.0 && nv > 0.0) {
            vec3 h = normalize(v + l);
            float nh = max(dot(n, h), 0.0);
            float vh = clamp(dot(v, h), 0.0, 1.0);
            float alpha = max(r * r, 1e-3);
            float common = ggx_d(nh, alpha) * smith_g1(nv, alpha) * smith_g1(nl, alpha)
                / max(4.0 * nv * nl, 1e-6);
            vec3 f0 = vec3(0.04) + (albedo - vec3(0.04)) * m;
            vec3 f = f0 + (vec3(1.0) - f0) * pow(1.0 - vh, 5.0);
            f_s = f * common;
            float f_avg = (f.r + f.g + f.b) / 3.0;
            f_d = (1.0 - f_avg) * (1.0 - m) * albedo / PI;
        }
        vec3 direct = (f_d + f_s) * pc.params.yzw * (nl * pc.light.w);
        v_color = vec4(albedo * pc.params.x + direct, 1.0);
        gl_Position = pc.mvp * vec4(p_m, 1.0);
        v_uv = a_uv;  // 直接透传：不翻 V、不做任何变换（契约 §27.5）
    }
    ```

    SPIR-V 手写没有代码块，所以上面 `if` 的效果用 `OpSelect` 实现：把负的 `n·l` / `n·v`
    归零，再让 `common` 里的两个 `G1` 拿到 0（`G1(0)=0`），镜面自然为 0。
    `pow(x, 5)` 写成 `x²·x²·x`，只有开方走 `GLSL.std.450` 的 `Sqrt`。
    """
    a = Assembler()
    fn = a.new_id("%main")
    void = a.new_id("%void")
    fn_type = a.new_id("%fn_void")
    float_t = a.new_id("%float")
    v3f = a.new_id("%v3f")
    v4f = a.new_id("%v4f")
    v2f = a.new_id("%v2f")
    mat4 = a.new_id("%mat4")
    uint = a.new_id("%uint")
    uint_0 = a.new_id("%uint_0")
    uint_1 = a.new_id("%uint_1")
    uint_2 = a.new_id("%uint_2")
    uint_3 = a.new_id("%uint_3")
    uint_4 = a.new_id("%uint_4")
    uint_5 = a.new_id("%uint_5")
    uint_6 = a.new_id("%uint_6")
    uint_7 = a.new_id("%uint_7")
    uint_8 = a.new_id("%uint_8")
    uint_9 = a.new_id("%uint_9")
    uint_10 = a.new_id("%uint_10")
    uint_11 = a.new_id("%uint_11")
    float_1 = a.new_id("%float_1")
    float_004 = a.new_id("%float_004")
    ptr_in_v3f = a.new_id("%ptr_in_v3f")
    ptr_in_v2f = a.new_id("%ptr_in_v2f")
    ptr_out_v4f = a.new_id("%ptr_out_v4f")
    ptr_out_v2f = a.new_id("%ptr_out_v2f")
    a_pos = a.new_id("%a_pos")
    a_normal = a.new_id("%a_normal")
    a_uv = a.new_id("%a_uv")
    out_color = a.new_id("%v_color")
    out_pos = a.new_id("%gl_Position")
    out_uv = a.new_id("%v_uv")
    out_emissive = a.new_id("%v_emissive")
    out_linear = a.new_id("%v_linear")
    ptr_out_v3f = a.new_id("%ptr_out_v3f")
    ptr_out_f32 = a.new_id("%ptr_out_f32")
    emissive_raw = a.new_id("%emissive_raw")
    em_r = a.new_id("%em_r")
    em_g = a.new_id("%em_g")
    em_b = a.new_id("%em_b")
    em_xyz = a.new_id("%em_xyz")
    p_opacity = a.new_id("%p_params")
    v_params_c = a.new_id("%v_params_c")
    opacity_raw = a.new_id("%opacity_raw")
    linear_flag = a.new_id("%linear_flag")
    opacity = a.new_id("%opacity")
    uv_val = a.new_id("%uv_val")
    push = a.new_id("%push")
    ptr_push = a.new_id("%ptr_push")
    ptr_push_mat4 = a.new_id("%ptr_push_mat4")
    ptr_push_v4f = a.new_id("%ptr_push_v4f")
    pc = a.new_id("%pc")
    label = a.new_id("%entry")
    v_normal = a.new_id("%v_normal")
    p_light = a.new_id("%p_light")
    v_light = a.new_id("%v_light")
    light_x = a.new_id("%light_x")
    light_y = a.new_id("%light_y")
    light_z = a.new_id("%light_z")
    light_xyz = a.new_id("%light_xyz")
    ndl = a.new_id("%ndl")
    p_params = a.new_id("%p_params")
    v_params = a.new_id("%v_params")
    ambient = a.new_id("%ambient")
    dome_diff_w = a.new_id("%dome_diff_w")
    p_light = a.new_id("%p_light")
    v_light = a.new_id("%v_light")
    ior_raw = a.new_id("%ior_raw")
    diffuse = a.new_id("%diffuse")
    scaled = a.new_id("%scaled")
    shade = a.new_id("%shade")
    p_base = a.new_id("%p_base")
    v_base = a.new_id("%v_base")
    p_extra = a.new_id("%p_extra")
    v_extra = a.new_id("%v_extra")
    p_anim = a.new_id("%p_anim")
    v_anim = a.new_id("%v_anim")
    anim_t = a.new_id("%anim_t")
    anim_phase = a.new_id("%anim_phase")
    anim_rate = a.new_id("%anim_rate")
    anim_tw = a.new_id("%anim_tw")
    anim_arg = a.new_id("%anim_arg")
    anim_sin = a.new_id("%anim_sin")
    anim_amp = a.new_id("%anim_amp")
    anim_dy = a.new_id("%anim_dy")
    pos_x = a.new_id("%pos_x")
    pos_y = a.new_id("%pos_y")
    pos_z = a.new_id("%pos_z")
    pos_y2 = a.new_id("%pos_y2")
    pos_anim = a.new_id("%pos_anim")
    roughness = a.new_id("%roughness")
    metallic = a.new_id("%metallic")
    one_minus_m = a.new_id("%one_minus_m")
    one_minus_r = a.new_id("%one_minus_r")
    gain = a.new_id("%gain")
    albedo = a.new_id("%albedo")
    f0_rx = a.new_id("%f0_rx")
    f0_ry = a.new_id("%f0_ry")
    f0_rz = a.new_id("%f0_rz")
    f0_xyz = a.new_id("%f0_xyz")
    ndl2 = a.new_id("%ndl2")
    scaled2 = a.new_id("%scaled2")
    lit2 = a.new_id("%lit2")
    spec_acc = a.new_id("%spec_acc")
    diffuse_part = a.new_id("%diffuse_part")
    f0_gain = a.new_id("%f0_gain")
    spec_part = a.new_id("%spec_part")
    base_x = a.new_id("%base_x")
    base_y = a.new_id("%base_y")
    base_z = a.new_id("%base_z")
    base_xyz = a.new_id("%base_xyz")
    float_0 = a.new_id("%float_0")
    bool_t = a.new_id("%bool")
    light_r = a.new_id("%light_r")
    light_g = a.new_id("%light_g")
    light_b = a.new_id("%light_b")
    light_rgb = a.new_id("%light_rgb")
    lit = a.new_id("%lit")
    ambient3 = a.new_id("%ambient3")
    cmp = a.new_id("%cmp")
    face = a.new_id("%face")
    rgb = a.new_id("%rgb")
    color = a.new_id("%color")
    v_pos = a.new_id("%v_pos")
    pos4 = a.new_id("%pos4")
    # 世界空间的三样：世界坐标、世界法线、（世界空间的）眼位取自 `extra.yzw`。
    p_model = [a.new_id("%%p_model%d" % i) for i in range(3)]
    v_model = [a.new_id("%%v_model%d" % i) for i in range(3)]
    p_nmat = [a.new_id("%%p_nmat%d" % i) for i in range(3)]
    v_nmat = [a.new_id("%%v_nmat%d" % i) for i in range(3)]
    p_scene4 = a.new_id("%p_scene4")
    p_w_comp = [a.new_id("%%p_w%d" % i) for i in range(3)]
    p_scene = a.new_id("%p_scene")
    n_scene4 = a.new_id("%n_scene4")
    n_w_comp = [a.new_id("%%n_w%d" % i) for i in range(3)]
    n_scene_raw = a.new_id("%n_scene_raw")
    p_mvp = a.new_id("%p_mvp")
    mvp = a.new_id("%mvp")
    clip = a.new_id("%clip")
    # Cook-Torrance 用到的标量常数：`OpConstant` 只能出现在「类型/常量」段（`OpFunction` 之前）。
    float_2 = a.new_id("%float_2")
    float_3 = a.new_id("%float_3")
    float_4 = a.new_id("%float_4")
    float_1e3 = a.new_id("%float_1e3")
    float_1e6 = a.new_id("%float_1e6")
    float_1e8 = a.new_id("%float_1e8")
    float_pi = a.new_id("%float_pi")
    float_inv_pi = a.new_id("%float_inv_pi")
    float_inv3 = a.new_id("%float_inv3")
    eye_x = a.new_id("%eye_x")
    eye_y = a.new_id("%eye_y")
    eye_z = a.new_id("%eye_z")
    eye_xyz = a.new_id("%eye_xyz")
    coeff_rgb = a.new_id("%coeff_rgb")
    lit_rgb = a.new_id("%lit_rgb")
    direct_rgb = a.new_id("%direct_rgb")
    amb_rgb = a.new_id("%amb_rgb")

    # `OpExtInstImport` 必须排在 `OpCapability` 之后、`OpMemoryModel` 之前（SPIR-V 段序），
    # 所以这里不走 `_common_head`，手工铺三段。
    ext_set = a.new_id("%glsl450")
    a.emit(OP_CAPABILITY, CAP_SHADER)
    a.emit_string(OP_EXT_INST_IMPORT, [ext_set], "GLSL.std.450", [])
    a.emit(OP_MEMORY_MODEL, ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450)
    # 接口表只列 Input/Output（SPIR-V 1.0 口径）；推送常量与灯表 UBO 都不进表。
    a.emit_string(
        OP_ENTRY_POINT,
        [EXECUTION_MODEL_VERTEX, fn],
        "main",
        [a_pos, a_normal, a_uv, out_color, out_pos, out_uv, out_emissive, out_linear],
    )
    a.emit(OP_DECORATE, a_pos, DECORATION_LOCATION, 0)
    a.emit(OP_DECORATE, a_normal, DECORATION_LOCATION, 1)
    a.emit(OP_DECORATE, a_uv, DECORATION_LOCATION, 2)
    a.emit(OP_DECORATE, out_color, DECORATION_LOCATION, 0)
    a.emit(OP_DECORATE, out_uv, DECORATION_LOCATION, 1)
    a.emit(OP_DECORATE, out_emissive, DECORATION_LOCATION, 2)
    a.emit(OP_DECORATE, out_linear, DECORATION_LOCATION, 3)
    a.emit(OP_DECORATE, out_pos, DECORATION_BUILTIN, BUILTIN_POSITION)
    a.emit(OP_DECORATE, push, DECORATION_BLOCK)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_MATRIX, DECORATION_OFFSET, 0)
    # `ColMajor` **不带操作数**（写成 `ColMajor 1` 指令字数会多一个字，驱动按错位解析直接崩进程）；
    # 带操作数的是 `MatrixStride`（列跨度，字节）。
    a.emit(OP_MEMBER_DECORATE, push, PUSH_MATRIX, DECORATION_COL_MAJOR)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_MATRIX, DECORATION_MATRIX_STRIDE, 16)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_LIGHT, DECORATION_OFFSET, 64)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_BASE, DECORATION_OFFSET, 80)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_PARAMS, DECORATION_OFFSET, 96)
    # 第 5 个 vec4（`extra.x` = 粗糙度）：偏移 112。
    a.emit(OP_MEMBER_DECORATE, push, PUSH_EXTRA, DECORATION_OFFSET, 112)
    # 第 6 个 vec4（`anim` = t / 振幅 / 相位 / 未用）：偏移 128，总长 144。
    a.emit(OP_MEMBER_DECORATE, push, PUSH_ANIM, DECORATION_OFFSET, 128)
    # deepseek发现问题-20161215：问题 3，光照的 N/L/V 不在同一个空间——旧版算法线在模型空间、
    # 灯向却是世界空间，模型一带旋转就整片偏暗，非等比缩放时法线长度也不对；解决方案：把
    # 模型矩阵三行（平移塞进 `.w`）与逆转置法线矩阵三行推进来，着色统一在**世界空间**做。
    a.emit(OP_MEMBER_DECORATE, push, PUSH_MODEL0, DECORATION_OFFSET, 144)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_MODEL0 + 1, DECORATION_OFFSET, 160)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_MODEL0 + 2, DECORATION_OFFSET, 176)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_NMAT0, DECORATION_OFFSET, 192)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_NMAT0 + 1, DECORATION_OFFSET, 208)
    a.emit(OP_MEMBER_DECORATE, push, PUSH_NMAT0 + 2, DECORATION_OFFSET, 224)
    # 第 13 个 `vec4`（`sky` = 地平色 rgb + 方向色开关）：偏移 240，总长 256。
    a.emit(OP_MEMBER_DECORATE, push, PUSH_SKY, DECORATION_OFFSET, 240)

    a.emit(OP_TYPE_VOID, void)
    a.emit(OP_TYPE_INT, uint, 32, 0)
    a.emit(OP_TYPE_BOOL, bool_t)
    a.emit(OP_TYPE_FLOAT, float_t, 32)
    a.emit(OP_TYPE_VECTOR, v3f, float_t, 3)
    a.emit(OP_TYPE_VECTOR, v4f, float_t, 4)
    a.emit(OP_TYPE_VECTOR, v2f, float_t, 2)
    a.emit(OP_TYPE_MATRIX, mat4, v4f, 4)
    a.emit(OP_CONSTANT, uint, uint_0, 0)
    a.emit(OP_CONSTANT, uint, uint_1, 1)
    a.emit(OP_CONSTANT, uint, uint_2, 2)
    a.emit(OP_CONSTANT, uint, uint_3, 3)
    a.emit(OP_CONSTANT, uint, uint_4, 4)
    a.emit(OP_CONSTANT, uint, uint_5, 5)
    a.emit(OP_CONSTANT, uint, uint_6, 6)
    a.emit(OP_CONSTANT, uint, uint_7, 7)
    a.emit(OP_CONSTANT, uint, uint_8, 8)
    a.emit(OP_CONSTANT, uint, uint_9, 9)
    a.emit(OP_CONSTANT, uint, uint_10, 10)
    a.emit(OP_CONSTANT, uint, uint_11, 11)
    a.emit(OP_CONSTANT, float_t, float_1, _f32(1.0))
    a.emit(OP_CONSTANT, float_t, float_004, _f32(0.04))
    a.emit(OP_CONSTANT, float_t, float_0, 0)
    a.emit(OP_CONSTANT, float_t, float_2, _f32(2.0))
    a.emit(OP_CONSTANT, float_t, float_3, _f32(3.0))
    a.emit(OP_CONSTANT, float_t, float_4, _f32(4.0))
    a.emit(OP_CONSTANT, float_t, float_1e3, _f32(1.0e-3))
    a.emit(OP_CONSTANT, float_t, float_1e6, _f32(1.0e-6))
    a.emit(OP_CONSTANT, float_t, float_1e8, _f32(1.0e-8))
    a.emit(OP_CONSTANT, float_t, float_pi, _f32(3.141592653589793))
    a.emit(OP_CONSTANT, float_t, float_inv_pi, _f32(0.3183098861837907))
    a.emit(OP_CONSTANT, float_t, float_inv3, _f32(1.0 / 3.0))
    # 环境项用到的三个量：`sky` 成员下标、半球插值的 0.5、Rec.709 三系数。
    uint_12 = a.new_id("%uint_12")
    a.emit(OP_CONSTANT, uint, uint_12, 12)
    for name, value in (
        ("float_05", 0.5),
        ("float_lum_r", 0.2126),
        ("float_lum_g", 0.7152),
        ("float_lum_b", 0.0722),
    ):
        const = a.new_id("%" + name)
        a.emit(OP_CONSTANT, float_t, const, _f32(value))
        if name == "float_05":
            float_05 = const
        elif name == "float_lum_r":
            float_lum_r = const
        elif name == "float_lum_g":
            float_lum_g = const
        else:
            float_lum_b = const
    a.emit(OP_TYPE_POINTER, ptr_in_v3f, STORAGE_INPUT, v3f)
    a.emit(OP_TYPE_POINTER, ptr_in_v2f, STORAGE_INPUT, v2f)
    a.emit(OP_TYPE_POINTER, ptr_out_v4f, STORAGE_OUTPUT, v4f)
    a.emit(OP_TYPE_POINTER, ptr_out_v2f, STORAGE_OUTPUT, v2f)
    a.emit(OP_TYPE_POINTER, ptr_out_v3f, STORAGE_OUTPUT, v3f)
    a.emit(OP_TYPE_POINTER, ptr_out_f32, STORAGE_OUTPUT, float_t)
    a.emit(OP_TYPE_STRUCT, push, mat4, v4f, v4f, v4f, v4f, v4f, v4f, v4f, v4f, v4f, v4f, v4f, v4f)
    a.emit(OP_TYPE_POINTER, ptr_push, STORAGE_PUSH_CONSTANT, push)
    a.emit(OP_TYPE_POINTER, ptr_push_mat4, STORAGE_PUSH_CONSTANT, mat4)
    a.emit(OP_TYPE_POINTER, ptr_push_v4f, STORAGE_PUSH_CONSTANT, v4f)

    # ── 灯表 UBO（set 0 / binding 0）───────────────────────────────────────────
    # 为什么不在推送常量里塞灯：推送常量 256 B 已被逐实例的 mvp/model/nmat/sky 排满，
    # 「一盏平行光 + 一盏 Dome」就是旧上限（`09_问题清单` 第 58 条）。灯表改成 UBO 后
    # 每帧一份（不逐实例重复），容量由 `LIGHT_CAP` 决定。
    # 布局与 `gpu::scene::LightTable::bytes` 逐字节对应：
    #   header: vec4（x = 盏数）
    #   items[8]: 每个 64 B = place_kind / color_int / axis_num / cone_flags 四个 vec4
    gl_item = a.new_id("%gl_item")
    arr8 = a.new_id("%arr8")
    arr9 = a.new_id("%arr9")
    lights_t = a.new_id("%lights_t")
    ptr_uni_lights = a.new_id("%ptr_uni_lights")
    ptr_uni_v4f = a.new_id("%ptr_uni_v4f")
    lights_var = a.new_id("%lights")
    # 每槽 5 × vec4 = 80 B（第 5 个 vec4 = `diffuse_specular`，见 `gpu::scene::GpuLight`）。
    # 尾部 `env[9]` = Dome 漫反射 SH9 权重（每项 vec4，xyz 为已乘 SH_A 的 RGB）。
    a.emit(OP_TYPE_STRUCT, gl_item, v4f, v4f, v4f, v4f, v4f)
    a.emit(OP_TYPE_ARRAY, arr8, gl_item, uint_8)
    a.emit(OP_TYPE_ARRAY, arr9, v4f, uint_9)
    a.emit(OP_TYPE_STRUCT, lights_t, v4f, arr8, arr9)
    a.emit(OP_TYPE_POINTER, ptr_uni_lights, STORAGE_UNIFORM, lights_t)
    a.emit(OP_TYPE_POINTER, ptr_uni_v4f, STORAGE_UNIFORM, v4f)
    # `Block`（2）**必须**加在 UBO 的顶层结构体上；漏了它驱动把整块当普通 uniform 结构体，
    # 布局建得出来、管线报无效。定长数组同样**必须**带 `ArrayStride`（槽 64 B）。
    a.emit(OP_DECORATE, lights_t, DECORATION_BLOCK)
    a.emit(OP_MEMBER_DECORATE, lights_t, 0, DECORATION_OFFSET, 0)
    a.emit(OP_MEMBER_DECORATE, lights_t, 1, DECORATION_OFFSET, 16)
    a.emit(OP_MEMBER_DECORATE, lights_t, 2, DECORATION_OFFSET, 16 + LIGHT_SLOTS * 80)
    a.emit(OP_DECORATE, arr8, DECORATION_ARRAY_STRIDE, 80)
    a.emit(OP_DECORATE, arr9, DECORATION_ARRAY_STRIDE, 16)
    for member in range(5):
        a.emit(OP_MEMBER_DECORATE, gl_item, member, DECORATION_OFFSET, member * 16)
    a.emit(OP_DECORATE, lights_var, DECORATION_DESCRIPTOR_SET, 0)
    a.emit(OP_DECORATE, lights_var, DECORATION_BINDING, 0)

    a.emit(OP_TYPE_FUNCTION, fn_type, void)
    a.emit(OP_VARIABLE, ptr_in_v3f, a_pos, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_v3f, a_normal, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_v2f, a_uv, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_out_v4f, out_color, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_v4f, out_pos, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_v2f, out_uv, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_v3f, out_emissive, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_f32, out_linear, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_push, pc, STORAGE_PUSH_CONSTANT)
    a.emit(OP_VARIABLE, ptr_uni_lights, lights_var, STORAGE_UNIFORM)

    a.emit(OP_FUNCTION, void, fn, FUNCTION_CONTROL_NONE, fn_type)
    a.emit(OP_LABEL, label)
    a.emit(OP_LOAD, v3f, v_normal, a_normal)
    a.emit(OP_LOAD, v3f, v_pos, a_pos)
    # UV 原样透传给片元：不翻 V、不做任何变换（契约 §27.5；行 0 = V0 在解码处保证）。
    a.emit(OP_LOAD, v2f, uv_val, a_uv)
    a.emit(OP_STORE, out_uv, uv_val)
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_params, pc, uint_3)
    a.emit(OP_LOAD, v4f, v_params, p_params)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, ambient, v_params, 0)
    # `params.y` = Dome 漫反射权重（`inputs:diffuse`；镜面权重 = 1 − 它）。
    a.emit(OP_COMPOSITE_EXTRACT, float_t, dome_diff_w, v_params, 1)
    # `params.z` = 不透明度（≤0 按 1，兼容未填的旧调用方）；`params.w` = 1 时输出线性值。
    a.emit(OP_COMPOSITE_EXTRACT, float_t, opacity_raw, v_params, 2)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, linear_flag, v_params, 3)
    # `light.x` = ior（`brdf::f0_of` 的来源；灯向在 `yzw` 不再参与着色）。
    p_light = a.new_id("%p_light")
    v_light = a.new_id("%v_light")
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_light, pc, uint_1)
    a.emit(OP_LOAD, v4f, v_light, p_light)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, ior_raw, v_light, 0)
    # `light.yzw` = 自发光（加法项）：透传成 varying，片元在贴图相乘之后加上。
    a.emit(OP_COMPOSITE_EXTRACT, float_t, em_r, v_light, 1)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, em_g, v_light, 2)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, em_b, v_light, 3)
    a.emit(OP_COMPOSITE_CONSTRUCT, v3f, em_xyz, em_r, em_g, em_b)
    a.emit(OP_STORE, out_emissive, em_xyz)
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_base, pc, uint_2)
    a.emit(OP_LOAD, v4f, v_base, p_base)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, base_x, v_base, 0)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, base_y, v_base, 1)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, base_z, v_base, 2)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, metallic, v_base, 3)
    a.emit(OP_COMPOSITE_CONSTRUCT, v3f, base_xyz, base_x, base_y, base_z)
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_extra, pc, uint_4)
    a.emit(OP_LOAD, v4f, v_extra, p_extra)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, roughness, v_extra, 0)

    def _id(tag):
        return a.new_id("%" + tag)

    def fadd(x, y):
        r = _id("add")
        a.emit(OP_FADD, float_t, r, x, y)
        return r

    def fsub(x, y):
        r = _id("sub")
        a.emit(OP_FSUB, float_t, r, x, y)
        return r

    def fmul(x, y):
        r = _id("mul")
        a.emit(OP_FMUL, float_t, r, x, y)
        return r

    def fdiv(x, y):
        r = _id("div")
        a.emit(OP_FDIV, float_t, r, x, y)
        return r

    def fsqrt(x):
        r = _id("sqrt")
        a.emit(OP_EXT_INST, float_t, r, ext_set, GLSL450_SQRT, x)
        return r

    def vcomp(vec, index, tag):
        """`OpCompositeExtract` 取 `vec3` 的一个分量（单下标 = 取标量，合法）。"""
        part = a.new_id("%" + tag)
        a.emit(OP_COMPOSITE_EXTRACT, float_t, part, vec, index)
        return part

    def vdot(x, y):
        """`vec3` 点积，**展开成 3 次乘 + 2 次加**，不发射 `OpDot`。

        为什么不直接一条 `OpDot`：这套手写指令表没有校验器，`OpDot` 的编号在本机驱动上
        取 147 / 148 都没法离线证实——147 让 `vkCreateGraphicsPipelines` 直接
        `0xC0000005` 崩进程，148 不崩但天空那处的乘积成了负数（`sqrt(负数)` = NaN，
        整幅天空被写成黑）。`OpFMul` / `OpFAdd` 是同一份表里被全部着色器反复用过的，
        行为稳定，所以这里只用这两个，把不确定的那一条指令从生成器里彻底摘掉。
        """
        xs = [vcomp(x, index, f"dotx{index}") for index in range(3)]
        ys = [vcomp(y, index, f"doty{index}") for index in range(3)]
        acc = fmul(xs[0], ys[0])
        for index in (1, 2):
            acc = fadd(acc, fmul(xs[index], ys[index]))
        return acc

    def fgt(x, y):
        r = _id("gt")
        a.emit(OP_F_ORD_GREATER_THAN, bool_t, r, x, y)
        return r

    def flt(x, y):
        r = _id("lt")
        a.emit(OP_F_ORD_LESS_THAN, bool_t, r, x, y)
        return r

    def fsel(cond, x, y):
        r = _id("sel")
        a.emit(OP_SELECT, float_t, r, cond, x, y)
        return r

    def fmax0(x):
        return fsel(fgt(x, float_0), x, float_0)

    def fmin1(x):
        return fsel(flt(x, float_1), x, float_1)

    def clamp01(x):
        return fmin1(fmax0(x))

    def fmaxc(x, c):
        return fsel(fgt(x, c), x, c)

    def vscale(v, s):
        r = _id("vscale")
        a.emit(OP_VECTOR_TIMES_SCALAR, v3f, r, v, s)
        return r

    def make3(x, y, z):
        r = _id("v3")
        a.emit(OP_COMPOSITE_CONSTRUCT, v3f, r, x, y, z)
        return r

    def vadd(x, y):
        r = _id("vadd")
        a.emit(OP_FADD, v3f, r, x, y)
        return r

    def vsub(x, y):
        r = _id("vsub")
        a.emit(OP_FSUB, v3f, r, x, y)
        return r

    def vnorm(v):
        return vscale(v, fdiv(float_1, fsqrt(fmaxc(vdot(v, v), float_1e6))))

    def vmul(x, y):
        # 逐分量乘：`OP_FMUL` 的结果类型允许是向量（不是 `OP_VECTOR_TIMES_SCALAR`）。
        r = _id("vmul")
        a.emit(OP_FMUL, v3f, r, x, y)
        return r

    def vsel(cond, x, y):
        r = _id("vsel")
        a.emit(OP_SELECT, v3f, r, cond, x, y)
        return r

    # deepseek发现问题-20161215：问题 3，旧版在这里用模型空间的 `a_pos` 与 `a_normal` 直接点乘
    # 世界空间的灯向：模型带旋转时「朝光面」整个转到别处（实测模型转 30° 后整球变暗），
    # 非等比缩放时法线也不是逆转置；解决方案：先把顶点与法线换到**世界空间**——位置用带平移的
    # 三行模型矩阵，法线用逆转置法线矩阵——然后 N/L/V 三个方向全在世界空间里算。
    # 浮动位移先做：它在模型空间加在 `y` 上，世界坐标必须基于位移后的点（否则摆动时高光抖）。
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_anim, pc, uint_5)
    a.emit(OP_LOAD, v4f, v_anim, p_anim)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, anim_t, v_anim, 0)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, anim_amp, v_anim, 1)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, anim_phase, v_anim, 2)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, anim_rate, v_anim, 3)
    # 角速度也逐实例给：`t·rate + phase`，否则 248 块会以同一频率整齐起伏。
    a.emit(OP_FMUL, float_t, anim_tw, anim_t, anim_rate)
    a.emit(OP_FADD, float_t, anim_arg, anim_tw, anim_phase)
    a.emit(OP_EXT_INST, float_t, anim_sin, ext_set, GLSL450_SIN, anim_arg)
    a.emit(OP_FMUL, float_t, anim_dy, anim_amp, anim_sin)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, pos_x, v_pos, 0)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, pos_y, v_pos, 1)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, pos_z, v_pos, 2)
    a.emit(OP_FADD, float_t, pos_y2, pos_y, anim_dy)
    a.emit(OP_COMPOSITE_CONSTRUCT, v3f, pos_anim, pos_x, pos_y2, pos_z)

    for slot in range(3):
        a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_model[slot], pc, [uint_6, uint_7, uint_8][slot])
        a.emit(OP_LOAD, v4f, v_model[slot], p_model[slot])
    for slot in range(3):
        a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_nmat[slot], pc, [uint_9, uint_10, uint_11][slot])
        a.emit(OP_LOAD, v4f, v_nmat[slot], p_nmat[slot])

    # `p_scene = M · (p, 1)`：三行各取一次 `dot(row_i, (p,1))`，平移在第 4 分量里。
    # `vec4` 点积同样展开成乘加（不用 `OpDot`，原因见 `vdot` 的说明）。
    a.emit(OP_COMPOSITE_CONSTRUCT, v4f, p_scene4, pos_anim, float_1)
    for slot in range(3):
        acc = None
        for index in range(4):
            row_c = a.new_id("%m_row")
            a.emit(OP_COMPOSITE_EXTRACT, float_t, row_c, v_model[slot], index)
            p_c = a.new_id("%p_c")
            a.emit(OP_COMPOSITE_EXTRACT, float_t, p_c, p_scene4, index)
            prod = a.new_id("%m_prod")
            a.emit(OP_FMUL, float_t, prod, row_c, p_c)
            if acc is None:
                acc = prod
            else:
                total = a.new_id("%m_sum")
                a.emit(OP_FADD, float_t, total, acc, prod)
                acc = total
        p_w_comp[slot] = acc
    a.emit(OP_COMPOSITE_CONSTRUCT, v3f, p_scene, p_w_comp[0], p_w_comp[1], p_w_comp[2])

    # `n_scene = N · n`（N 是逆转置，`w = 0` 只吃方向），再归一化——归一化把非等比缩放的
    # 长度差一并吃掉，所以这里不需要再单独除一次行列式。
    a.emit(OP_COMPOSITE_CONSTRUCT, v4f, n_scene4, v_normal, float_0)
    for slot in range(3):
        acc = None
        for index in range(4):
            row_c = a.new_id("%n_row")
            a.emit(OP_COMPOSITE_EXTRACT, float_t, row_c, v_nmat[slot], index)
            n_c = a.new_id("%n_c")
            a.emit(OP_COMPOSITE_EXTRACT, float_t, n_c, n_scene4, index)
            prod = a.new_id("%n_prod")
            a.emit(OP_FMUL, float_t, prod, row_c, n_c)
            if acc is None:
                acc = prod
            else:
                total = a.new_id("%n_sum")
                a.emit(OP_FADD, float_t, total, acc, prod)
                acc = total
        n_w_comp[slot] = acc
    a.emit(OP_COMPOSITE_CONSTRUCT, v3f, n_scene_raw, n_w_comp[0], n_w_comp[1], n_w_comp[2])
    # 三个方向（全部世界空间）：`n`（法线）、`l`（指向光源）、`v`（指向眼睛，`extra.yzw` 是世界眼位）。
    a.emit(OP_COMPOSITE_EXTRACT, float_t, eye_x, v_extra, 1)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, eye_y, v_extra, 2)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, eye_z, v_extra, 3)
    a.emit(OP_COMPOSITE_CONSTRUCT, v3f, eye_xyz, eye_x, eye_y, eye_z)
    # 双面（规范 §27.3 / §29.2）：`sky.a` 的高位是 `doubleSided`（`a = dir + 2·two`）。
    # 判据与软光栅 `draw_mesh_surface` 逐字相同：`n·(eye − p) < 0` 就把法线取反——
    # **不是画两遍**（画两遍法线翻不开，背面明暗是错的），也不是两档各写一套符号。
    p_sky_flag = a.new_id("%p_sky_flag")
    v_sky_flag = a.new_id("%v_sky_flag")
    sky_a = a.new_id("%sky_a")
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_sky_flag, pc, uint_12)
    a.emit(OP_LOAD, v4f, v_sky_flag, p_sky_flag)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, sky_a, v_sky_flag, 3)
    # `sky.a` 三位：`dir`（位 0）+ `2·two`（位 1）+ `4·spec`（位 2）= dir + 2·two + 4·spec。
    spec_bit = fsel(fgt(sky_a, float_3), float_1, float_0)
    sky_a2 = fsub(sky_a, fmul(spec_bit, float_4))
    two = fsel(fgt(sky_a2, float_1), float_1, float_0)  # a2 > 1 ⇒ 双面
    sky_dir = fsub(sky_a2, fmul(two, float_2))  # 解回 0/1 的方向色开关
    # 判据用**未归一化**法线：只看符号，归一化与否不改符号（省一次 sqrt）。
    facing = vdot(n_scene_raw, vsub(eye_xyz, p_scene))
    back = fsel(flt(facing, float_0), float_1, float_0)
    flip = fgt(fmul(two, back), float_0)
    n_shaded = vsel(flip, vscale(n_scene_raw, fsub(float_0, float_1)), n_scene_raw)
    n_vec = vnorm(n_shaded)
    v_vec = vnorm(vsub(eye_xyz, p_scene))
    nv = clamp01(vdot(n_vec, v_vec))

    # GGX `D`：`α = max(r², 1e-3)`，`D = α² / (π · ((n·h)²(α²−1)+1)²)`。与灯无关，算一次。
    alpha = fmaxc(fmul(roughness, roughness), float_1e3)
    a2 = fmul(alpha, alpha)

    # Smith `G1(c) = 2c / (c + √(α² + (1−α²)c²))`，逐项与 `brdf.rs::smith_g1` 同式。
    def g1(c):
        root = fsqrt(fadd(a2, fmul(fsub(float_1, a2), fmul(c, c))))
        return fdiv(fmul(float_2, c), fmaxc(fadd(c, root), float_1e6))

    def fconst(tag, value):
        """在函数体里造一个 float 常量：`OP_CONSTANT` 会被 `global_insert` 自动挪进全局区。"""
        r = _id(tag)
        a.emit(OP_CONSTANT, float_t, r, _f32(value))
        return r

    def smoothstep(lo, hi, x):
        """`smoothstep(lo, hi, x)`，与 `light.rs::Shaping::weight` 同式（分母兜底 1e-6）。"""
        t = clamp01(fdiv(fsub(x, lo), fmaxc(fsub(hi, lo), float_1e6)))
        return fmul(fmul(t, t), fsub(float_3, fmul(float_2, t)))

    # 种类码分界：`< 0.5` 是平行光、`< 1.5` 是球、其余是面/盘/柱（见 `gpu::scene::LIGHT_KIND_*`）。
    float_15 = fconst("float_15", 1.5)

    # 表头 `x` = 盏数（CPU 侧写，见 `gpu::scene::LightTable::bytes`）。
    p_lcount = a.new_id("%p_lcount")
    v_lcount = a.new_id("%v_lcount")
    a.emit(OP_ACCESS_CHAIN, ptr_uni_v4f, p_lcount, lights_var, uint_0)
    a.emit(OP_LOAD, v4f, v_lcount, p_lcount)
    lcount = vcomp(v_lcount, 0, "lcount")

    slot_index = [uint_0, uint_1, uint_2, uint_3, uint_4, uint_5, uint_6, uint_7][:LIGHT_SLOTS]
    field_index = [uint_0, uint_1, uint_2, uint_3, uint_4]

    def slot_field(index, field):
        """取第 `index` 个灯槽的第 `field` 个 `vec4`（`lights.items[i]`，常量下标）。"""
        ptr = a.new_id("%p_lslot")
        a.emit(
            OP_ACCESS_CHAIN,
            ptr_uni_v4f,
            ptr,
            lights_var,
            *(uint_1, slot_index[index], field_index[field]),
        )
        val = a.new_id("%v_lslot")
        a.emit(OP_LOAD, v4f, val, ptr)
        return val

    def emit_light(index):
        """把第 `index` 盏灯折进直接光，返回该盏的 `(f_d + f_s)·irradiance·color`。

        与 CPU `Light::incident` 同式：平行光恒 1；球 `num/(num+d²)`（`d = r` 时 0.5）；
        面/盘/柱 `min(num/d², 1)` 再乘面朝向 `max(axis·(−L), 0)`；锥形 `smoothstep` 收口。
        `num` 与颜色在 CPU 侧已折好（见 `gpu::scene::GpuLight`），这里只算**点相关**的几步。
        """
        place = slot_field(index, 0)
        color = slot_field(index, 1)
        number = slot_field(index, 2)
        flags = slot_field(index, 3)
        dspec = slot_field(index, 4)
        px = vcomp(place, 0, f"lx{index}")
        py = vcomp(place, 1, f"ly{index}")
        pz = vcomp(place, 2, f"lz{index}")
        kind = vcomp(place, 3, f"lk{index}")
        cr = vcomp(color, 0, f"lr{index}")
        cg = vcomp(color, 1, f"lg{index}")
        cb = vcomp(color, 2, f"lb{index}")
        inten = vcomp(color, 3, f"li{index}")
        ax = vcomp(number, 0, f"ax{index}")
        ay = vcomp(number, 1, f"ay{index}")
        az = vcomp(number, 2, f"az{index}")
        num = vcomp(number, 3, f"nm{index}")
        cos_out = vcomp(flags, 0, f"co{index}")
        cos_in = vcomp(flags, 1, f"ci{index}")
        face_flag = vcomp(flags, 2, f"ff{index}")
        cone_flag = vcomp(flags, 3, f"cf{index}")
        # USD `inputs:diffuse` / `inputs:specular`（0..1）：漫反射项与镜面项各自收权重。
        diff_w = vcomp(dspec, 0, f"dw{index}")
        spec_w = vcomp(dspec, 1, f"sw{index}")
        center = make3(px, py, pz)
        axis = make3(ax, ay, az)
        to_light = vsub(center, p_scene)  # 点 → 灯（平行光这一路不用）
        d2 = fmaxc(vdot(to_light, to_light), float_1e6)
        neg_l = vscale(vnorm(to_light), fsub(float_0, float_1))
        face_cos = fmax0(vdot(axis, neg_l))  # `axis·(−L)`：面光与锥都用它
        # 三种衰减式各算一遍再选（`OpSelect` 比分支稳：手写 SPIR-V 里块结构错了是崩进程）。
        sphere_atten = clamp01(fdiv(fmaxc(num, float_1e6), fadd(fmaxc(num, float_1e6), d2)))
        body_atten = fmul(fmin1(fdiv(num, d2)), fsel(fgt(face_flag, float_0), face_cos, float_1))
        # 种类码：0 = 平行光（恒定 1）、1 = 球（软形式因子）、2..4 = 面/盘/柱（面光衰减）。
        local = fsel(flt(kind, float_15), sphere_atten, body_atten)
        atten = fsel(flt(kind, float_05), float_1, local)
        # 锥形收口只对非平行光生效（CPU `Distant::incident` 不吃 shaping）。
        cone_gate = fmul(cone_flag, fsel(fgt(kind, float_0), float_1, float_0))
        cone_amt = fsel(fgt(cone_gate, float_0), smoothstep(cos_out, cos_in, face_cos), float_1)
        # 方向：平行光的位置字段存的是「指向光源」的单位向量，其余是灯心。
        dir = vsel(fgt(kind, float_0), vnorm(to_light), vnorm(center))

        nl_i = fmax0(vdot(n_vec, dir))
        h_i = vnorm(vadd(v_vec, dir))
        nh_i = fmax0(vdot(n_vec, h_i))
        vh_i = clamp01(vdot(v_vec, h_i))
        dd_i = fadd(fmul(fmul(nh_i, nh_i), fsub(a2, float_1)), float_1)
        d_den_i = fmaxc(fmul(float_pi, fmul(dd_i, dd_i)), float_1e8)
        # `common = D·G1(n·v)·G1(n·l) / max(4(n·v)(n·l), 1e-6)`；`nv` / `nl` 被 clamp 到 0 时
        # `G1=0`，等价于 GLSL 里 `if (nv > 0 && nl > 0)` 的整块跳过。
        common_i = fdiv(
            fmul(fdiv(a2, d_den_i), fmul(g1(nv), g1(nl_i))),
            fmaxc(fmul(fmul(float_4, nv), nl_i), float_1e6),
        )
        # 菲涅尔：`F = F0 + (1−F0)(1−v·h)⁵`（`(1−v·h)` 逐盏不同，不能提到循环外）。
        x1_i = fsub(float_1, vh_i)
        x2_i = fmul(x1_i, x1_i)
        c5_i = fmul(fmul(x2_i, x2_i), x1_i)

        def fren(alb, f0_alb):
            # F0 由宿主按 `brdf::f0_of` 派生好（`f0_alb` 是派生后的基色槽：金属工作流按 ior 混向
            # `albedo`，镜面工作流 `0.08·specularColor`）；这里只做 Schlick。
            return fadd(f0_alb, fmul(fsub(float_1, f0_alb), c5_i))

        f_r = fren(base_x, f0_r_alb)
        f_g = fren(base_y, f0_g_alb)
        f_b = fren(base_z, f0_b_alb)
        f_avg = fmul(fadd(fadd(f_r, f_g), f_b), float_inv3)
        # 漫反射项：`f_d = (1−F_avg)(1−m)·albedo/π`。
        inv_pi_kd = fmul(fmul(fsub(float_1, f_avg), fsub(float_1, metallic)), float_inv_pi)
        # 镜面项：`f_s = F·common`（基色已在 `F0` 里）。
        # 两路各收各的权重：漫反射项 × diffuse、镜面项 × specular（`zero_specular_kills_specular_term`）。
        inv_pi_kd = fmul(inv_pi_kd, diff_w)
        coeff = make3(
            fadd(fmul(inv_pi_kd, base_x), fmul(fmul(f_r, spec_w), common_i)),
            fadd(fmul(inv_pi_kd, base_y), fmul(fmul(f_g, spec_w), common_i)),
            fadd(fmul(inv_pi_kd, base_z), fmul(fmul(f_b, spec_w), common_i)),
        )
        # 辐照度 = `max(n·l,0) · 强度 · 衰减 · 锥形`；槽位超过盏数时整盏乘 0（不贡献亮度）。
        irr = fmul(fmul(fmul(nl_i, inten), atten), cone_amt)
        irr = fsel(fgt(lcount, fconst(f"ln{index}", float(index))), irr, float_0)
        return vmul(vscale(coeff, irr), make3(cr, cg, cb))

    # F0 派生（`brdf::f0_of` 逐式）：金属工作流 `f0 = ((n−1)/(n+1))²` 混向基色；镜面工作流
    # `0.08·specularColor`（灰度 0.5 缺省；`sky.a` 的第 3 位 `spec_bit` 选工作流）。
    ior_c = fmaxc(ior_raw, float_1)
    ior_r = fdiv(fsub(ior_c, float_1), fmaxc(fadd(ior_c, float_1), float_1e6))
    f0_d = fmul(ior_r, ior_r)
    f0_m_x = fadd(f0_d, fmul(fsub(base_x, f0_d), metallic))
    f0_m_y = fadd(f0_d, fmul(fsub(base_y, f0_d), metallic))
    f0_m_z = fadd(f0_d, fmul(fsub(base_z, f0_d), metallic))
    f0_s = fconst("f0s", 0.04)
    f0_r_alb = fsel(fgt(spec_bit, float_0), f0_s, f0_m_x)
    f0_g_alb = fsel(fgt(spec_bit, float_0), f0_s, f0_m_y)
    f0_b_alb = fsel(fgt(spec_bit, float_0), f0_s, f0_m_z)
    # 8 槽**展开**（不写 `OpLoopMerge`）：空槽由上面的 `mask` 归零，槽数固定 ⇒ 指令数固定。
    direct_rgb = emit_light(0)
    for slot in range(1, LIGHT_SLOTS):
        direct_rgb = vadd(direct_rgb, emit_light(slot))
    # 间接项：**两项**，与 CPU `pbr::ambient_term` + `pbr::specular_ambient` 同口径。
    #   漫反射 = albedo·(1−m)·ambient（金属没有漫反射，这一项为 0）
    #   镜面   = F0·ambient（金属取基色；没有环境贴图时它是金属唯一的环境反射）
    # 旧版只写 `albedo · ambient`：金属球因此被染成哑光基色，金属度看起来没生效。
    kd_amb = fsub(float_1, metallic)
    # ── 环境项的**颜色**：天顶 ↔ 地平按法线取（`12` 第四编 E7–E9；公式出自 `16` §7.4 P1）──
    # 与 CPU `soft::shade_surface_sky` 逐项同式：
    #   t = 0.5 + 0.5·n.z；c = lerp(horizon, zenith, t)；E = c / lum(c) · ambient
    #   lum(c) ≤ 1e-6 时退回纯标量 ambient（CPU 同一个兜底）。
    # 两端色从哪来：地平色在推送常量 `sky`（成员 12）的 `xyz`，开关在 `.a`；
    #   天顶色借 `nmat` 三行的 `.w`（那三个分量本来空着，见 `gpu::scene` 的字段注释）。
    p_sky = a.new_id("%p_sky")
    v_sky = a.new_id("%v_sky")
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_sky, pc, uint_12)
    a.emit(OP_LOAD, v4f, v_sky, p_sky)
    sky_r = a.new_id("%sky_r")
    sky_g = a.new_id("%sky_g")
    sky_b = a.new_id("%sky_b")
    a.emit(OP_COMPOSITE_EXTRACT, float_t, sky_r, v_sky, 0)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, sky_g, v_sky, 1)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, sky_b, v_sky, 2)
    horizon_rgb = make3(sky_r, sky_g, sky_b)
    zen_w = []
    for slot in range(3):
        w = a.new_id("%zen_w")
        a.emit(OP_COMPOSITE_EXTRACT, float_t, w, v_nmat[slot], 3)
        zen_w.append(w)
    zenith_rgb = make3(zen_w[0], zen_w[1], zen_w[2])
    nz = a.new_id("%nz")
    a.emit(OP_COMPOSITE_EXTRACT, float_t, nz, n_vec, 2)
    t_env = fmul(fadd(float_1, nz), float_05)  # (1 + n.z) / 2
    c_env = vadd(horizon_rgb, vscale(vsub(zenith_rgb, horizon_rgb), t_env))
    c_r = a.new_id("%c_r")
    c_g = a.new_id("%c_g")
    c_b = a.new_id("%c_b")
    a.emit(OP_COMPOSITE_EXTRACT, float_t, c_r, c_env, 0)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, c_g, c_env, 1)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, c_b, c_env, 2)
    # Rec.709 亮度（与 `soft/mod.rs` 的 0.2126 / 0.7152 / 0.0722 同系数）。
    lum = fadd(
        fadd(fmul(c_r, float_lum_r), fmul(c_g, float_lum_g)),
        fmul(c_b, float_lum_b),
    )
    flat_env = make3(ambient, ambient, ambient)
    # 亮度归一到 `ambient`：朝上的面偏天顶、朝下的面偏地平，**平均亮度不变**（老截图不变亮）。
    dir_env = vscale(c_env, fdiv(ambient, lum))
    env_rgb = vsel(fgt(lum, float_1e6), dir_env, flat_env)
    # 方向色开关是 `sky.a` **解出来的** `dir` 位（`a = dir + 2·two`，见上面双面那段）：
    # 直接拿 `a` 去比 0 会把「双面但关方向色」（a = 2）当成开着，环境项就多了一层色。
    env_rgb = vsel(fgt(sky_dir, float_0), env_rgb, flat_env)
    # Dome 漫反射 SH9（GPU 与 CPU `DomeField::diffuse_irradiance` 同式）：
    # 灯表尾部 `l_env[9]` 存已乘 SH_A 的系数，表头 `.y > 0` 表示有效；无效时退回旧环境色。
    sh_index = [uint_0, uint_1, uint_2, uint_3, uint_4, uint_5, uint_6, uint_7, uint_8]
    env_sh_on = vcomp(v_lcount, 1, "env_sh_on")

    def env_sh_coeff(k):
        ptr = a.new_id("%p_esh")
        a.emit(OP_ACCESS_CHAIN, ptr_uni_v4f, ptr, lights_var, uint_2, sh_index[k])
        val = a.new_id("%v_esh")
        a.emit(OP_LOAD, v4f, val, ptr)
        return make3(
            vcomp(val, 0, "eshr"),
            vcomp(val, 1, "eshg"),
            vcomp(val, 2, "eshb"),
        )

    bnx = vcomp(n_vec, 0, "shnx")
    bny = vcomp(n_vec, 1, "shny")
    bnz = vcomp(n_vec, 2, "shnz")
    c0 = fconst("shc0", 0.28209479177387814)
    c1 = fconst("shc1", 0.4886025119029199)
    c2a = fconst("shc2a", 1.0925484305920794)
    c20 = fconst("shc20", 0.315391525252001)
    c2b = fconst("shc2b", 0.5462742152960397)
    sh_sum = vscale(env_sh_coeff(0), c0)
    sh_sum = vadd(sh_sum, vscale(env_sh_coeff(1), fmul(c1, bny)))
    sh_sum = vadd(sh_sum, vscale(env_sh_coeff(2), fmul(c1, bnz)))
    sh_sum = vadd(sh_sum, vscale(env_sh_coeff(3), fmul(c1, bnx)))
    sh_sum = vadd(sh_sum, vscale(env_sh_coeff(4), fmul(c2a, fmul(bnx, bny))))
    sh_sum = vadd(sh_sum, vscale(env_sh_coeff(5), fmul(c2a, fmul(bny, bnz))))
    sh_sum = vadd(
        sh_sum,
        vscale(
            env_sh_coeff(6),
            fmul(c20, fsub(fmul(float_3, fmul(bnz, bnz)), float_1)),
        ),
    )
    sh_sum = vadd(sh_sum, vscale(env_sh_coeff(7), fmul(c2a, fmul(bnx, bnz))))
    sh_sum = vadd(
        sh_sum,
        vscale(
            env_sh_coeff(8),
            fmul(c2b, fsub(fmul(bnx, bnx), fmul(bny, bny))),
        ),
    )
    diffuse_env = vsel(fgt(env_sh_on, float_0), sh_sum, env_rgb)
    # Dome 两路权重（`inputs:diffuse` / `inputs:specular`）：漫反射项 × dome_diff_w，镜面项 × (1 − dome_diff_w)。
    amb_diff = vscale(vmul(base_xyz, diffuse_env), fmul(kd_amb, dome_diff_w))
    f0_xyz = make3(f0_r_alb, f0_g_alb, f0_b_alb)
    # 与 GLES / CPU 同口径：镜面环境项取满权重（默认 dome.specular = 1）；
    # 旧式 `(1 − dome_diff_w)` 会在 diffuse=1 时把金属/粗糙面的环境镜面整项丢掉，整图偏暗。
    amb_spec = vmul(f0_xyz, env_rgb)
    amb_rgb = vadd(amb_diff, amb_spec)
    a.emit(OP_FADD, v3f, rgb, direct_rgb, amb_rgb)
    opacity = clamp01(fsel(fgt(opacity_raw, float_0), opacity_raw, float_1))
    a.emit(OP_COMPOSITE_CONSTRUCT, v4f, color, rgb, opacity)
    a.emit(OP_STORE, out_color, color)
    a.emit(OP_STORE, out_linear, linear_flag)
    # 裁剪空间：位移后的点同时用于世界坐标（上面）与 `mvp`，两处不会各算一份。
    a.emit(OP_COMPOSITE_CONSTRUCT, v4f, pos4, pos_anim, float_1)
    a.emit(OP_ACCESS_CHAIN, ptr_push_mat4, p_mvp, pc, uint_0)
    a.emit(OP_LOAD, mat4, mvp, p_mvp)
    a.emit(OP_MATRIX_TIMES_VECTOR, v4f, clip, mvp, pos4)
    a.emit(OP_STORE, out_pos, clip)
    a.emit(OP_RETURN)
    a.emit(OP_FUNCTION_END)
    return a.build()


def build_scene_frag() -> bytes:
    """场景片元着色器：把顶点带下来的**线性**颜色做 sRGB 编码，再写进附件。

    等价 GLSL：

    ```glsl
    #version 450
    layout(location = 0) in vec4 v_color;
    layout(location = 1) in vec2 v_uv;
    layout(set = 1, binding = 0) uniform sampler2D u_tex;
    layout(location = 0) out vec4 frag;
    float enc(float c) {                     // IEC 61966-2-1 分段函数，与 `core::math::linear_to_srgb` 同式
        return c > 0.0031308 ? 1.055 * pow(max(c, 0.0), 1.0 / 2.4) - 0.055 : 12.92 * c;
    }
    void main() {
        vec3 t = texture(u_tex, v_uv).rgb;   // 已是线性、已含 tint；wrap 由采样器处理
        frag = vec4(enc(v_color.r * t.r), enc(v_color.g * t.g), enc(v_color.b * t.b), v_color.a);
    }
    ```

    **片元仍然一句推送常量都不读**：本机 AMD 驱动在 `vkCreateGraphicsPipelines` 里对「片元
    读推送常量」会 `0xC0000005` 崩进程（最小复现是只含三个 `vec4` 推送成员的片元模块）。
    片元读描述符（set 1 的 combined image sampler）是允许的；贴图坐标只走 varying `v_uv`。
    `u_tex` 是 `UniformConstant` 存储类，按 SPIR-V 1.0 口径**不进** `OpEntryPoint` 接口表。

    deepseek发现问题-20161215：问题 2，顶点着色器算出来的颜色已经是线性值，旧版片元
    「原样写进 `B8G8R8A8_UNORM` 附件」等于把线性当 sRGB 上屏——画面整体偏暗、与 CPU 软光栅
    不是同一幅图；解决方案：编码只在这一处做（顶点继续输出线性，插值也留在线性空间），
    与 CPU 的 `Rgba::to_srgb8`、GLES 片元的同一段公式逐项同式。

    为什么编码放片元而不是顶点：插值必须发生在线性值上，先编码再插值会在大三角形上
    出现色带（两种做法不是同一个函数）。着色（兰伯特 + 环境光）仍在顶点侧，因为网格是
    平面着色、顶点数远少于像素数；选中描边也不在这里做（避开几何着色器与多 pass）。
    """
    a = Assembler()
    fn = a.new_id("%main")
    void = a.new_id("%void")
    fn_type = a.new_id("%fn_void")
    float_t = a.new_id("%float")
    bool_t = a.new_id("%bool")
    v4f = a.new_id("%v4f")
    v2f = a.new_id("%v2f")
    v3f = a.new_id("%v3f")
    ptr_in_v4f = a.new_id("%ptr_in_v4f")
    ptr_in_v2f = a.new_id("%ptr_in_v2f")
    ptr_in_v3f = a.new_id("%ptr_in_v3f")
    ptr_in_f32 = a.new_id("%ptr_in_f32")
    ptr_out_v4f = a.new_id("%ptr_out_v4f")
    in_color = a.new_id("%v_color")
    in_uv = a.new_id("%v_uv")
    in_emissive = a.new_id("%v_emissive")
    in_linear = a.new_id("%v_linear")
    out_color = a.new_id("%frag")
    value = a.new_id("%value")
    uv_val = a.new_id("%uv_val")
    light_val = a.new_id("%light_val")
    linear_val = a.new_id("%linear_val")
    linear_cmp = a.new_id("%linear_cmp")
    is_linear = a.new_id("%is_linear")
    img_t = a.new_id("%img_t")
    sampler_t = a.new_id("%sampler_t")
    sampled_img_t = a.new_id("%sampled_img_t")
    ptr_uni_sampled = a.new_id("%ptr_uni_sampled")
    u_tex = a.new_id("%u_tex")
    sampled = a.new_id("%sampled")
    tex = a.new_id("%tex")
    tex_rgb = [a.new_id("%tex_r"), a.new_id("%tex_g"), a.new_id("%tex_b")]
    prod = [a.new_id("%prod_r"), a.new_id("%prod_g"), a.new_id("%prod_b")]
    label = a.new_id("%entry")
    ext_set = a.new_id("%glsl450")
    k_zero = a.new_id("%f0")
    k_threshold = a.new_id("%f0_0031308")
    k_lo_gain = a.new_id("%f12_92")
    k_hi_gain = a.new_id("%f1_055")
    k_hi_bias = a.new_id("%f0_055")
    k_inv24 = a.new_id("%f_inv2_4")
    k_one = a.new_id("%f1")
    k_half = a.new_id("%f_half")
    k_mask = a.new_id("%f_mask")
    chan = [a.new_id("%c_r"), a.new_id("%c_g"), a.new_id("%c_b")]
    alpha = a.new_id("%c_a")
    encoded = [a.new_id("%e_r"), a.new_id("%e_g"), a.new_id("%e_b")]
    result = a.new_id("%encoded")

    # 段序同顶点着色器：`OpExtInstImport` 必须在 `OpCapability` 之后、`OpMemoryModel` 之前。
    a.emit(OP_CAPABILITY, CAP_SHADER)
    a.emit_string(OP_EXT_INST_IMPORT, [ext_set], "GLSL.std.450", [])
    a.emit(OP_MEMORY_MODEL, ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450)
    # 接口表只列 Input/Output：`u_tex` 是 `UniformConstant`，SPIR-V 1.0 不许进表。
    a.emit_string(
        OP_ENTRY_POINT,
        [EXECUTION_MODEL_FRAGMENT, fn],
        "main",
        [in_color, in_uv, in_emissive, in_linear, out_color],
    )
    a.emit(OP_EXECUTION_MODE, fn, EXECUTION_MODE_ORIGIN_UPPER_LEFT)
    a.emit(OP_DECORATE, in_color, DECORATION_LOCATION, 0)
    a.emit(OP_DECORATE, in_uv, DECORATION_LOCATION, 1)
    a.emit(OP_DECORATE, in_emissive, DECORATION_LOCATION, 2)
    a.emit(OP_DECORATE, in_linear, DECORATION_LOCATION, 3)
    a.emit(OP_DECORATE, out_color, DECORATION_LOCATION, 0)
    a.emit(OP_DECORATE, u_tex, DECORATION_DESCRIPTOR_SET, 1)
    a.emit(OP_DECORATE, u_tex, DECORATION_BINDING, 0)
    a.emit(OP_TYPE_VOID, void)
    a.emit(OP_TYPE_BOOL, bool_t)
    a.emit(OP_TYPE_FLOAT, float_t, 32)
    a.emit(OP_TYPE_VECTOR, v4f, float_t, 4)
    a.emit(OP_TYPE_VECTOR, v2f, float_t, 2)
    a.emit(OP_TYPE_VECTOR, v3f, float_t, 3)
    a.emit(OP_CONSTANT, float_t, k_zero, 0)
    a.emit(OP_CONSTANT, float_t, k_threshold, _f32(0.0031308))
    a.emit(OP_CONSTANT, float_t, k_lo_gain, _f32(12.92))
    a.emit(OP_CONSTANT, float_t, k_hi_gain, _f32(1.055))
    a.emit(OP_CONSTANT, float_t, k_hi_bias, _f32(0.055))
    a.emit(OP_CONSTANT, float_t, k_inv24, _f32(1.0 / 2.4))
    a.emit(OP_CONSTANT, float_t, k_one, _f32(1.0))
    a.emit(OP_CONSTANT, float_t, k_half, _f32(0.5))
    a.emit(OP_CONSTANT, float_t, k_mask, _f32(1.5))
    # `OpTypeImage`：`SampledType f32, Dim=2D(1), Depth=0, Arrayed=0, MS=0, Sampled=1, Format=0`。
    # `Format=0`（Unknown）只允许配 `Sampled=1` 的采样图；存储图才需要显式格式。
    a.emit(OP_TYPE_IMAGE, img_t, float_t, 1, 0, 0, 0, 1, 0)
    a.emit(OP_TYPE_SAMPLER, sampler_t)
    a.emit(OP_TYPE_SAMPLED_IMAGE, sampled_img_t, img_t)
    a.emit(OP_TYPE_POINTER, ptr_in_v4f, STORAGE_INPUT, v4f)
    a.emit(OP_TYPE_POINTER, ptr_in_v2f, STORAGE_INPUT, v2f)
    a.emit(OP_TYPE_POINTER, ptr_in_v3f, STORAGE_INPUT, v3f)
    a.emit(OP_TYPE_POINTER, ptr_in_f32, STORAGE_INPUT, float_t)
    a.emit(OP_TYPE_POINTER, ptr_out_v4f, STORAGE_OUTPUT, v4f)
    a.emit(OP_TYPE_POINTER, ptr_uni_sampled, STORAGE_UNIFORM_CONSTANT, sampled_img_t)
    a.emit(OP_TYPE_FUNCTION, fn_type, void)
    a.emit(OP_VARIABLE, ptr_in_v4f, in_color, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_v2f, in_uv, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_v3f, in_emissive, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_f32, in_linear, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_out_v4f, out_color, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_uni_sampled, u_tex, STORAGE_UNIFORM_CONSTANT)
    a.emit(OP_FUNCTION, void, fn, FUNCTION_CONTROL_NONE, fn_type)
    a.emit(OP_LABEL, label)
    a.emit(OP_LOAD, v4f, value, in_color)
    a.emit(OP_LOAD, v2f, uv_val, in_uv)
    a.emit(OP_LOAD, v3f, light_val, in_emissive)
    a.emit(OP_LOAD, float_t, linear_val, in_linear)
    a.emit(OP_F_ORD_GREATER_THAN, bool_t, linear_cmp, linear_val, k_half)
    mask_cmp = a.new_id("%mask_cmp")
    a.emit(OP_F_ORD_GREATER_THAN, bool_t, mask_cmp, linear_val, k_mask)
    # 取 combined image sampler：`u_tex` 本身是 `sampled image`，先 load 再按 `v_uv` 隐式 LOD 采样。
    a.emit(OP_LOAD, sampled_img_t, sampled, u_tex)
    a.emit(OP_IMAGE_SAMPLE_IMPLICIT_LOD, v4f, tex, sampled, uv_val)
    for index in range(3):
        a.emit(OP_COMPOSITE_EXTRACT, float_t, chan[index], value, index)
        a.emit(OP_COMPOSITE_EXTRACT, float_t, tex_rgb[index], tex, index)
    a.emit(OP_COMPOSITE_EXTRACT, float_t, alpha, value, 3)
    # 逐通道：`v_color.k × t.k + emissive.k`（受光项 × 贴图 + 自发光加项）。
    lit = [a.new_id("%lit_r"), a.new_id("%lit_g"), a.new_id("%lit_b")]
    em_ch = []
    for index in range(3):
        em = a.new_id("%em")
        em_ch.append(em)
        a.emit(OP_COMPOSITE_EXTRACT, float_t, em, light_val, index)
        a.emit(OP_FMUL, float_t, prod[index], chan[index], tex_rgb[index])
        a.emit(OP_FADD, float_t, lit[index], prod[index], em)

    for index in range(3):
        c = lit[index]
        # `lo = 12.92 c`（线性段），`hi = 1.055·pow(max(c,0), 1/2.4) − 0.055`（幂段）。
        lo = a.new_id("%lo")
        a.emit(OP_FMUL, float_t, lo, c, k_lo_gain)
        positive = a.new_id("%pos")
        pos_cmp = a.new_id("%pos_cmp")
        a.emit(OP_F_ORD_GREATER_THAN, bool_t, pos_cmp, c, k_zero)
        a.emit(OP_SELECT, float_t, positive, pos_cmp, c, k_zero)
        pw = a.new_id("%pow")
        a.emit(OP_EXT_INST, float_t, pw, ext_set, GLSL450_POW, positive, k_inv24)
        hi = a.new_id("%hi")
        a.emit(OP_FMUL, float_t, hi, pw, k_hi_gain)
        hi2 = a.new_id("%hi2")
        a.emit(OP_FSUB, float_t, hi2, hi, k_hi_bias)
        pick = a.new_id("%pick")
        a.emit(OP_F_ORD_GREATER_THAN, bool_t, pick, c, k_threshold)
        a.emit(OP_SELECT, float_t, encoded[index], pick, hi2, lo)

    out_ch = []
    for index in range(3):
        raw = a.new_id("%raw_ch")
        a.emit(OP_SELECT, float_t, raw, mask_cmp, em_ch[index], lit[index])
        ch = a.new_id("%out_ch")
        a.emit(OP_SELECT, float_t, ch, linear_cmp, raw, encoded[index])
        out_ch.append(ch)
    alpha_out = a.new_id("%alpha_out")
    a.emit(OP_SELECT, float_t, alpha_out, mask_cmp, k_one, alpha)
    a.emit(OP_COMPOSITE_CONSTRUCT, v4f, result, out_ch[0], out_ch[1], out_ch[2], alpha_out)
    a.emit(OP_STORE, out_color, result)
    a.emit(OP_RETURN)
    a.emit(OP_FUNCTION_END)
    return a.build()


def build_anim_eval() -> bytes:
    """属性动画 S1 求值内核（GPU 通道）：12 条通道数组 → 三轴位置。

    等价 GLSL（语义寄存于此，产物入库）：

    ```glsl
    #version 450
    layout(local_size_x = 64) in;
    layout(std430, binding = 0) readonly buffer In { float src[]; };
    layout(std430, binding = 1) writeonly buffer Out { float dst[]; };
    // src[0] = t（秒）  src[1] = n（节点数，浮点写）
    // 其后 12 条数组，每条 n 个 float，按「轴优先、通道次之」排列：
    //   src[2 + (axis*4 + k)*n + i]，k = 0 偏置 / 1 幅度 / 2 角速度 / 3 相位
    // dst[axis*n + i] = 偏置 + 幅度 * sin(t * 角速度 + 相位)，axis = 0/1/2 → x/y/z
    void main() {
        uint i = gl_GlobalInvocationID.x;
        uint n = uint(src[1]);
        if (i >= n) { return; }
        float t = src[0];
        // 三轴展开（生成器里是 Python 循环，产物里是 36 条指令）
    }
    ```

    两处硬约束：

    1. **`n` 放进 `src[1]` 而不是推送常量**：`ComputeJob` 的描述符固定两条 SSBO、没有推送
       常量区（`compute.rs` 的口径）。头两个 float 的位置由 `gpu::anim_eval::HEADER` 钉住。
    2. **尾块保护必须写**：派发按 64 向上取整，最后一块多出来的线程若不早退就会写越界
       （现象是驱动丢设备，不是画错）。
    """
    a = Assembler()

    fn = a.new_id("%main")
    void = a.new_id("%void")
    bool_t = a.new_id("%bool")
    fn_type = a.new_id("%fn_void")
    uint = a.new_id("%uint")
    float_t = a.new_id("%float")
    v3uint = a.new_id("%v3uint")
    uint_0 = a.new_id("%uint_0")
    uint_1 = a.new_id("%uint_1")
    uint_2 = a.new_id("%uint_2")
    ext_set = a.new_id("%GLSL.std.450")

    ptr_in_v3uint = a.new_id("%ptr_in_v3uint")
    gid = a.new_id("%gl_GlobalInvocationID")
    ptr_in_uint = a.new_id("%ptr_in_uint")
    ptr_float = a.new_id("%ptr_float")
    rt_float = a.new_id("%rt_float")
    in_struct = a.new_id("%in_struct")
    out_struct = a.new_id("%out_struct")
    ptr_in_struct = a.new_id("%ptr_in_struct")
    ptr_out_struct = a.new_id("%ptr_out_struct")
    in_var = a.new_id("%in")
    out_var = a.new_id("%out")

    entry = a.new_id("%entry")
    idx0 = a.new_id("%idx0")
    index = a.new_id("%index")
    n_ptr = a.new_id("%n_ptr")
    n_f = a.new_id("%n_f")
    n = a.new_id("%n")
    n2 = a.new_id("%n2")
    n3 = a.new_id("%n3")
    n4 = a.new_id("%n4")
    n8 = a.new_id("%n8")
    t_ptr = a.new_id("%t_ptr")
    t = a.new_id("%t")
    ok = a.new_id("%ok")
    body = a.new_id("%body")
    merge = a.new_id("%merge")

    # ---- 头部 ----
    a.emit(OP_CAPABILITY, CAP_SHADER)
    a.emit(OP_MEMORY_MODEL, ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450)
    a.emit_string(OP_EXT_INST_IMPORT, [ext_set], "GLSL.std.450", [])
    a.emit_string(OP_ENTRY_POINT, [EXECUTION_MODEL_GLCOMPUTE, fn], "main", [gid])
    a.emit(OP_EXECUTION_MODE, fn, EXECUTION_MODE_LOCAL_SIZE, LOCAL_SIZE_X, 1, 1)
    a.emit(OP_DECORATE, gid, DECORATION_BUILTIN, BUILTIN_GLOBAL_INVOCATION_ID)
    a.emit(OP_DECORATE, rt_float, DECORATION_ARRAY_STRIDE, 4)
    a.emit(OP_DECORATE, in_struct, DECORATION_BUFFER_BLOCK)
    a.emit(OP_MEMBER_DECORATE, in_struct, 0, DECORATION_OFFSET, 0)
    a.emit(OP_DECORATE, in_var, DECORATION_DESCRIPTOR_SET, 0)
    a.emit(OP_DECORATE, in_var, DECORATION_BINDING, 0)
    a.emit(OP_DECORATE, out_struct, DECORATION_BUFFER_BLOCK)
    a.emit(OP_MEMBER_DECORATE, out_struct, 0, DECORATION_OFFSET, 0)
    a.emit(OP_DECORATE, out_var, DECORATION_DESCRIPTOR_SET, 0)
    a.emit(OP_DECORATE, out_var, DECORATION_BINDING, 1)

    # ---- 类型与常量 ----
    a.emit(OP_TYPE_VOID, void)
    a.emit(OP_TYPE_BOOL, bool_t)
    a.emit(OP_TYPE_INT, uint, 32, 0)
    a.emit(OP_TYPE_FLOAT, float_t, 32)
    a.emit(OP_TYPE_VECTOR, v3uint, uint, 3)
    a.emit(OP_CONSTANT, uint, uint_0, 0)
    a.emit(OP_CONSTANT, uint, uint_1, 1)
    a.emit(OP_CONSTANT, uint, uint_2, 2)
    a.emit(OP_TYPE_POINTER, ptr_in_v3uint, STORAGE_INPUT, v3uint)
    a.emit(OP_TYPE_POINTER, ptr_in_uint, STORAGE_INPUT, uint)
    a.emit(OP_TYPE_RUNTIME_ARRAY, rt_float, float_t)
    a.emit(OP_TYPE_STRUCT, in_struct, rt_float)
    a.emit(OP_TYPE_STRUCT, out_struct, rt_float)
    a.emit(OP_TYPE_POINTER, ptr_in_struct, STORAGE_UNIFORM, in_struct)
    a.emit(OP_TYPE_POINTER, ptr_out_struct, STORAGE_UNIFORM, out_struct)
    a.emit(OP_TYPE_POINTER, ptr_float, STORAGE_UNIFORM, float_t)
    a.emit(OP_TYPE_FUNCTION, fn_type, void)
    a.emit(OP_VARIABLE, ptr_in_v3uint, gid, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_struct, in_var, STORAGE_UNIFORM)
    a.emit(OP_VARIABLE, ptr_out_struct, out_var, STORAGE_UNIFORM)

    # ---- 函数体 ----
    a.emit(OP_FUNCTION, void, fn, FUNCTION_CONTROL_NONE, fn_type)
    a.emit(OP_LABEL, entry)

    # uint i = gl_GlobalInvocationID.x
    a.emit(OP_ACCESS_CHAIN, ptr_in_uint, idx0, gid, uint_0)
    a.emit(OP_LOAD, uint, index, idx0)

    # uint n = uint(src[1]);  float t = src[0];
    a.emit(OP_ACCESS_CHAIN, ptr_float, n_ptr, in_var, uint_0, uint_1)
    a.emit(OP_LOAD, float_t, n_f, n_ptr)
    a.emit(OP_CONVERT_F_TO_U, uint, n, n_f)
    a.emit(OP_ACCESS_CHAIN, ptr_float, t_ptr, in_var, uint_0, uint_0)
    a.emit(OP_LOAD, float_t, t, t_ptr)

    # 预乘：n2 / n3 / n4 / n8（省掉每轴里的重复乘法）
    a.emit(OP_IADD, uint, n2, n, n)
    a.emit(OP_IADD, uint, n3, n2, n)
    a.emit(OP_IADD, uint, n4, n2, n2)
    a.emit(OP_IADD, uint, n8, n4, n4)

    # 尾块保护：if (i >= n) { 跳到 merge }
    a.emit(OP_U_LESS_THAN, bool_t, ok, index, n)
    a.emit(OP_SELECTION_MERGE, merge, 0)
    a.emit(OP_BRANCH_CONDITIONAL, ok, body, merge)

    a.emit(OP_LABEL, body)

    # 三轴的起点元素号：2 + axis*4n
    base0 = uint_2
    base1 = a.new_id("%base1")
    base2 = a.new_id("%base2")
    a.emit(OP_IADD, uint, base1, base0, n4)
    a.emit(OP_IADD, uint, base2, base0, n8)
    bases = [base0, base1, base2]
    # 输出起点：axis*n
    out_bases = [uint_0, n, n2]

    for axis in range(3):
        def load_channel(offset_id: int, tag: str) -> int:
            slot = a.new_id(f"%{tag}_slot{axis}")
            ptr = a.new_id(f"%{tag}_ptr{axis}")
            val = a.new_id(f"%{tag}{axis}")
            a.emit(OP_IADD, uint, slot, bases[axis], offset_id)
            # **不许在同一个 id 上累加**：SPIR-V 是 SSA 形式，result id 不得再出现在操作数里。
            # 复用 id 时驱动不报错，而是按「第一次定义」求值 —— 现象是每个线程都读到第 0 个
            # 节点的通道（输出看着像「整条轴被复制成节点 0 的值」），极难反推。必须新开 id。
            slot_i = a.new_id(f"%{tag}_slot_i{axis}")
            a.emit(OP_IADD, uint, slot_i, slot, index)
            a.emit(OP_ACCESS_CHAIN, ptr_float, ptr, in_var, uint_0, slot_i)
            a.emit(OP_LOAD, float_t, val, ptr)
            return val

        off = load_channel(uint_0, "off")
        amp = load_channel(n, "amp")
        rate = load_channel(n2, "rate")
        phase = load_channel(n3, "phase")

        tw = a.new_id(f"%tw{axis}")
        arg = a.new_id(f"%arg{axis}")
        sn = a.new_id(f"%sin{axis}")
        dy = a.new_id(f"%dy{axis}")
        val = a.new_id(f"%val{axis}")
        a.emit(OP_FMUL, float_t, tw, t, rate)
        a.emit(OP_FADD, float_t, arg, tw, phase)
        a.emit(OP_EXT_INST, float_t, sn, ext_set, GLSL450_SIN, arg)
        a.emit(OP_FMUL, float_t, dy, amp, sn)
        a.emit(OP_FADD, float_t, val, off, dy)

        o_slot = a.new_id(f"%oslot{axis}")
        o_ptr = a.new_id(f"%optr{axis}")
        a.emit(OP_IADD, uint, o_slot, out_bases[axis], index)
        a.emit(OP_ACCESS_CHAIN, ptr_float, o_ptr, out_var, uint_0, o_slot)
        a.emit(OP_STORE, o_ptr, val)

    a.emit(OP_BRANCH, merge)
    a.emit(OP_LABEL, merge)
    a.emit(OP_RETURN)
    a.emit(OP_FUNCTION_END)
    return a.build()


def build_sky_vert() -> bytes:
    """天空顶点着色器：不取任何顶点缓冲，靠 `gl_VertexIndex` 铺满全屏的一个大三角形。

    等价 GLSL：

    ```glsl
    #version 450
    layout(location = 0) out vec3 v_far;   // 远平面上的世界点（本像素方向的一端）
    layout(location = 1) out vec3 v_near;  // 近平面上的世界点
    layout(location = 2) out vec4 v_zen;   // rgb = 天顶色（线性），a = 暖调权重
    layout(location = 3) out vec4 v_hor;   // rgb = 地平色（线性），a = 未用
    layout(push_constant) uniform Push {
        mat4 inv_vp;
        vec4 zen;
        vec4 hor;
    } pc;
    void main() {
        float x = (gl_VertexIndex == 1u) ? 3.0 : -1.0;
        float y = (gl_VertexIndex == 2u) ? 3.0 : -1.0;
        vec4 fh = pc.inv_vp * vec4(x, y, 0.0, 1.0);   // 反向 Z：0 = 远
        vec4 nh = pc.inv_vp * vec4(x, y, 1.0, 1.0);   //           1 = 近
        v_far = fh.xyz / fh.w;
        v_near = nh.xyz / nh.w;
        v_zen = pc.zen;
        v_hor = pc.hor;
        gl_Position = vec4(x, y, 0.0, 1.0);
    }
    ```

    **为什么矩阵乘法放在顶点阶段**：本机 AMD 驱动在
    `vkCreateGraphicsPipelines` 里，只要**片元着色器读推送常量**就 `0xC0000005` 崩进程
    （最小复现：一个 60 行的片元模块，推送块里只有三个 `vec4` 也照样崩；同一模块去掉
    推送块就正常）。顶点阶段读推送常量一直是好的（`scene.vert` 从 M5 起就这么用）。
    所以把「逆投影 × NDC」搬到顶点：三个顶点的 `w` 恒为 1，世界点是 NDC 的**线性**函数，
    插值到片元就是该像素自己的世界点，结果与在片元里算逐位同源。

    （旧写法把 NDC 递下去、片元里乘逆矩阵，语义一样但过不了这台驱动。）
    """
    a = Assembler()
    fn = a.new_id("%main")
    void = a.new_id("%void")
    fn_type = a.new_id("%fn_void")
    float_t = a.new_id("%float")
    bool_t = a.new_id("%bool")
    v3f = a.new_id("%v3f")
    v4f = a.new_id("%v4f")
    mat4 = a.new_id("%mat4")
    uint = a.new_id("%uint")
    ptr_out_v3f = a.new_id("%ptr_out_v3f")
    ptr_out_v4f = a.new_id("%ptr_out_v4f")
    ptr_in_uint = a.new_id("%ptr_in_uint")
    out_far = a.new_id("%v_far")
    out_near = a.new_id("%v_near")
    out_zen = a.new_id("%v_zen")
    out_hor = a.new_id("%v_hor")
    out_pos = a.new_id("%gl_Position")
    vert_index = a.new_id("%gl_VertexIndex")
    push = a.new_id("%push")
    ptr_push = a.new_id("%ptr_push")
    ptr_push_mat4 = a.new_id("%ptr_push_mat4")
    ptr_push_v4f = a.new_id("%ptr_push_v4f")
    pc = a.new_id("%pc")
    label = a.new_id("%entry")
    k_one_u = a.new_id("%u1")
    k_two_u = a.new_id("%u2")
    k_neg1 = a.new_id("%f_neg1")
    k_pos3 = a.new_id("%f_3")
    k_zero = a.new_id("%f0")
    k_fone = a.new_id("%f1")

    a.emit(OP_CAPABILITY, CAP_SHADER)
    a.emit(OP_MEMORY_MODEL, ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450)
    a.emit_string(
        OP_ENTRY_POINT,
        [EXECUTION_MODEL_VERTEX, fn],
        "main",
        [out_far, out_near, out_zen, out_hor, out_pos],
    )
    a.emit(OP_DECORATE, out_far, DECORATION_LOCATION, 0)
    a.emit(OP_DECORATE, out_near, DECORATION_LOCATION, 1)
    a.emit(OP_DECORATE, out_zen, DECORATION_LOCATION, 2)
    a.emit(OP_DECORATE, out_hor, DECORATION_LOCATION, 3)
    a.emit(OP_DECORATE, out_pos, DECORATION_BUILTIN, BUILTIN_POSITION)
    a.emit(OP_DECORATE, vert_index, DECORATION_BUILTIN, BUILTIN_VERTEX_INDEX)
    a.emit(OP_DECORATE, push, DECORATION_BLOCK)
    a.emit(OP_MEMBER_DECORATE, push, 0, DECORATION_OFFSET, 0)
    a.emit(OP_MEMBER_DECORATE, push, 0, DECORATION_COL_MAJOR)
    a.emit(OP_MEMBER_DECORATE, push, 0, DECORATION_MATRIX_STRIDE, 16)
    a.emit(OP_MEMBER_DECORATE, push, 1, DECORATION_OFFSET, 64)
    a.emit(OP_MEMBER_DECORATE, push, 2, DECORATION_OFFSET, 80)
    a.emit(OP_TYPE_VOID, void)
    a.emit(OP_TYPE_BOOL, bool_t)
    a.emit(OP_TYPE_FLOAT, float_t, 32)
    a.emit(OP_TYPE_INT, uint, 32, 0)
    a.emit(OP_TYPE_VECTOR, v3f, float_t, 3)
    a.emit(OP_TYPE_VECTOR, v4f, float_t, 4)
    a.emit(OP_TYPE_MATRIX, mat4, v4f, 4)
    a.emit(OP_TYPE_STRUCT, push, mat4, v4f, v4f)
    a.emit(OP_TYPE_POINTER, ptr_out_v3f, STORAGE_OUTPUT, v3f)
    a.emit(OP_TYPE_POINTER, ptr_out_v4f, STORAGE_OUTPUT, v4f)
    a.emit(OP_TYPE_POINTER, ptr_in_uint, STORAGE_INPUT, uint)
    a.emit(OP_TYPE_POINTER, ptr_push, STORAGE_PUSH_CONSTANT, push)
    a.emit(OP_TYPE_POINTER, ptr_push_mat4, STORAGE_PUSH_CONSTANT, mat4)
    a.emit(OP_TYPE_POINTER, ptr_push_v4f, STORAGE_PUSH_CONSTANT, v4f)
    a.emit(OP_TYPE_FUNCTION, fn_type, void)
    a.emit(OP_CONSTANT, uint, k_one_u, 1)
    a.emit(OP_CONSTANT, uint, k_two_u, 2)
    a.emit(OP_CONSTANT, float_t, k_neg1, _f32(-1.0))
    a.emit(OP_CONSTANT, float_t, k_pos3, _f32(3.0))
    a.emit(OP_CONSTANT, float_t, k_zero, 0)
    a.emit(OP_CONSTANT, float_t, k_fone, _f32(1.0))
    a.emit(OP_VARIABLE, ptr_out_v3f, out_far, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_v3f, out_near, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_v4f, out_zen, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_v4f, out_hor, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_out_v4f, out_pos, STORAGE_OUTPUT)
    a.emit(OP_VARIABLE, ptr_in_uint, vert_index, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_push, pc, STORAGE_PUSH_CONSTANT)
    a.emit(OP_FUNCTION, void, fn, FUNCTION_CONTROL_NONE, fn_type)
    a.emit(OP_LABEL, label)

    def ptr_index(index: int) -> int:
        ident = a.new_id("%uint_idx")
        a.emit(OP_CONSTANT, uint, ident, index)
        return ident

    idx = a.new_id("%idx")
    a.emit(OP_LOAD, uint, idx, vert_index)
    for axis, hit in (("x", k_one_u), ("y", k_two_u)):
        cond = a.new_id("%is" + axis)
        a.emit(OP_I_EQUAL, bool_t, cond, idx, hit)
        picked = a.new_id("%" + axis)
        a.emit(OP_SELECT, float_t, picked, cond, k_pos3, k_neg1)
        if axis == "x":
            x = picked
        else:
            y = picked

    mat = a.new_id("%inv_vp")
    a.emit(OP_ACCESS_CHAIN, ptr_push_mat4, mat, pc, ptr_index(0))
    inv = a.new_id("%inv")
    a.emit(OP_LOAD, mat4, inv, mat)

    def scene_point(z: float, tag: str) -> int:
        """`inv_vp * vec4(x, y, z, 1)` 再齐次除法成世界点。"""
        clip = a.new_id("%" + tag + "_clip")
        a.emit(OP_COMPOSITE_CONSTRUCT, v4f, clip, x, y, z, k_fone)
        hom = a.new_id("%" + tag + "_h")
        a.emit(OP_MATRIX_TIMES_VECTOR, v4f, hom, inv, clip)
        parts = []
        for index in range(3):
            part = a.new_id("%" + tag + "_" + str(index))
            a.emit(OP_COMPOSITE_EXTRACT, float_t, part, hom, index)
            parts.append(part)
        xyz = a.new_id("%" + tag + "_xyz")
        a.emit(OP_COMPOSITE_CONSTRUCT, v3f, xyz, *parts)
        w = a.new_id("%" + tag + "_w")
        a.emit(OP_COMPOSITE_EXTRACT, float_t, w, hom, 3)
        inv_w = a.new_id("%" + tag + "_iw")
        a.emit(OP_FDIV, float_t, inv_w, k_fone, w)
        out = a.new_id("%" + tag)
        a.emit(OP_VECTOR_TIMES_SCALAR, v3f, out, xyz, inv_w)
        return out

    far = scene_point(k_zero, "far")  # 反向 Z：0 = 远平面
    near = scene_point(k_fone, "near")  # 1 = 近平面
    a.emit(OP_STORE, out_far, far)
    a.emit(OP_STORE, out_near, near)

    p_zen = a.new_id("%p_zen")
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_zen, pc, ptr_index(1))
    v_zen = a.new_id("%v_zen")
    a.emit(OP_LOAD, v4f, v_zen, p_zen)
    a.emit(OP_STORE, out_zen, v_zen)
    p_hor = a.new_id("%p_hor")
    a.emit(OP_ACCESS_CHAIN, ptr_push_v4f, p_hor, pc, ptr_index(2))
    v_hor = a.new_id("%v_hor")
    a.emit(OP_LOAD, v4f, v_hor, p_hor)
    a.emit(OP_STORE, out_hor, v_hor)

    # `gl_Position` 这里是**原样**写 `(x, y)`，不要自己再取反：
    # 交进来的 `inv_vp` 已经是 `(flip_y · VP)⁻¹`（见 `gpu/viewport.rs` 的
    # `let vp = flip_y() * *frame.camera.view_projection()`），Y 翻转已经折在矩阵里。
    # 再取反一次就是「上下颠倒的天空」——2026-12-16 实测：加了 `neg_y` 那一版
    # 天空出现但上下镜像，去掉即正。
    pos = a.new_id("%pos")
    a.emit(OP_COMPOSITE_CONSTRUCT, v4f, pos, x, y, k_zero, k_fone)
    a.emit(OP_STORE, out_pos, pos)
    a.emit(OP_RETURN)
    a.emit(OP_FUNCTION_END)
    return a.build()


def build_sky_frag() -> bytes:
    """天空片元着色器：按像素反解视线方向，算 `SkyGradient::color` 的同一段公式。

    等价 GLSL：

    ```glsl
    #version 450
    layout(location = 0) in vec3 v_far;
    layout(location = 1) in vec3 v_near;
    layout(location = 2) in vec4 v_zen;
    layout(location = 3) in vec4 v_hor;
    layout(location = 0) out vec4 frag;
    float enc(float c) { ... 同 scene.frag ... }
    void main() {
        vec3 dir = normalize(v_far - v_near);
        float t = pow(max(dir.z, 0.0), 0.45);              // 与 `SkyGradient::color` 同一个指数
        vec3 base = v_hor.rgb + (v_zen.rgb - v_hor.rgb) * t;
        vec3 w = vec3(1.0 + 0.35 * v_zen.a, 1.0 + 0.08 * v_zen.a, 1.0 - 0.20 * v_zen.a);
        vec3 c = base * w;
        frag = vec4(enc(c.r), enc(c.g), enc(c.b), 1.0);
    }
    ```

    **这条模块里不出现推送常量**：本机 AMD 驱动只要片元读推送常量就在建管线时崩
    （见 `build_sky_vert` 的说明），所以逆矩阵乘法全在顶点阶段做完，这里只吃 varying。
    """
    a = Assembler()
    fn = a.new_id("%main")
    void = a.new_id("%void")
    fn_type = a.new_id("%fn_void")
    float_t = a.new_id("%float")
    bool_t = a.new_id("%bool")
    v3f = a.new_id("%v3f")
    v4f = a.new_id("%v4f")
    ptr_in_v3f = a.new_id("%ptr_in_v3f")
    ptr_in_v4f = a.new_id("%ptr_in_v4f")
    ptr_out_v4f = a.new_id("%ptr_out_v4f")
    in_far = a.new_id("%v_far")
    in_near = a.new_id("%v_near")
    in_zen = a.new_id("%v_zen")
    in_hor = a.new_id("%v_hor")
    out_color = a.new_id("%frag")
    label = a.new_id("%entry")
    ext_set = a.new_id("%glsl450")

    a.emit(OP_CAPABILITY, CAP_SHADER)
    a.emit_string(OP_EXT_INST_IMPORT, [ext_set], "GLSL.std.450", [])
    a.emit(OP_MEMORY_MODEL, ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450)
    a.emit_string(
        OP_ENTRY_POINT,
        [EXECUTION_MODEL_FRAGMENT, fn],
        "main",
        [in_far, in_near, in_zen, in_hor, out_color],
    )
    a.emit(OP_EXECUTION_MODE, fn, EXECUTION_MODE_ORIGIN_UPPER_LEFT)
    a.emit(OP_DECORATE, in_far, DECORATION_LOCATION, 0)
    a.emit(OP_DECORATE, in_near, DECORATION_LOCATION, 1)
    a.emit(OP_DECORATE, in_zen, DECORATION_LOCATION, 2)
    a.emit(OP_DECORATE, in_hor, DECORATION_LOCATION, 3)
    a.emit(OP_DECORATE, out_color, DECORATION_LOCATION, 0)

    a.emit(OP_TYPE_VOID, void)
    a.emit(OP_TYPE_BOOL, bool_t)
    a.emit(OP_TYPE_FLOAT, float_t, 32)
    a.emit(OP_TYPE_VECTOR, v3f, float_t, 3)
    a.emit(OP_TYPE_VECTOR, v4f, float_t, 4)
    a.emit(OP_TYPE_POINTER, ptr_in_v3f, STORAGE_INPUT, v3f)
    a.emit(OP_TYPE_POINTER, ptr_in_v4f, STORAGE_INPUT, v4f)
    a.emit(OP_TYPE_POINTER, ptr_out_v4f, STORAGE_OUTPUT, v4f)
    a.emit(OP_TYPE_FUNCTION, fn_type, void)
    a.emit(OP_VARIABLE, ptr_in_v3f, in_far, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_v3f, in_near, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_v4f, in_zen, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_in_v4f, in_hor, STORAGE_INPUT)
    a.emit(OP_VARIABLE, ptr_out_v4f, out_color, STORAGE_OUTPUT)
    a.emit(OP_FUNCTION, void, fn, FUNCTION_CONTROL_NONE, fn_type)
    a.emit(OP_LABEL, label)

    def const(value: float, tag: str) -> int:
        ident = a.new_id("%" + tag)
        a.emit(OP_CONSTANT, float_t, ident, _f32(value))
        return ident

    k_zero = const(0.0, "f0")
    k_one = const(1.0, "f1")
    k_exp = const(0.45, "f0_45")
    k_warm_r = const(0.35, "f0_35")
    k_warm_g = const(0.08, "f0_08")
    k_warm_b = const(0.20, "f0_20")

    def extract3(vec: int, tag: str) -> int:
        """从 `vec4` 里取前三元拼回 `vec3`。

        **不能**写成 `OpCompositeExtract %v3f %v4 0`：那是「逐层取域」，第一个下标取出的
        是标量，再拿 v3 去解释它是非法指令（AMD 驱动直接崩进程）。
        """
        parts = []
        for index in range(3):
            part = a.new_id("%" + tag + "_" + str(index))
            a.emit(OP_COMPOSITE_EXTRACT, float_t, part, vec, index)
            parts.append(part)
        out = a.new_id("%" + tag)
        a.emit(OP_COMPOSITE_CONSTRUCT, v3f, out, *parts)
        return out

    far = a.new_id("%far")
    a.emit(OP_LOAD, v3f, far, in_far)
    near = a.new_id("%near")
    a.emit(OP_LOAD, v3f, near, in_near)
    delta = a.new_id("%delta")
    a.emit(OP_FSUB, v3f, delta, far, near)
    # 长度平方：展开成乘加，不发射 `OpDot`（原因见 `build_scene_vert` 里 `vdot` 的说明）。
    len2 = a.new_id("%len2")
    d_parts = []
    for dindex in range(3):
        d_part = a.new_id(f"%d{dindex}")
        a.emit(OP_COMPOSITE_EXTRACT, float_t, d_part, delta, dindex)
        d_sq = a.new_id(f"%d{dindex}_sq")
        a.emit(OP_FMUL, float_t, d_sq, d_part, d_part)
        d_parts.append(d_sq)
    d_sum = a.new_id("%d_sum")
    a.emit(OP_FADD, float_t, d_sum, d_parts[0], d_parts[1])
    a.emit(OP_FADD, float_t, len2, d_sum, d_parts[2])
    len = a.new_id("%len")
    a.emit(OP_EXT_INST, float_t, len, ext_set, GLSL450_SQRT, len2)
    inv_len = a.new_id("%inv_len")
    a.emit(OP_FDIV, float_t, inv_len, k_one, len)
    dir_vec = a.new_id("%dir")
    a.emit(OP_VECTOR_TIMES_SCALAR, v3f, dir_vec, delta, inv_len)
    dz = a.new_id("%dz")
    a.emit(OP_COMPOSITE_EXTRACT, float_t, dz, dir_vec, 2)
    # `t = pow(max(dir.z, 0), 0.45)`。底数夹到 `1e-6` 是**保险**，不是当轮黑屏的根因
    # （那轮黑屏是「常量被塞进函数体，驱动读到 0」，见 `Assembler.global_insert`）；
    # 但 `pow(0, 正)` 在个别驱动上给 NaN 是公开的坑，夹一下零成本，语义与 CPU
    # `SkyGradient::color` 的 `dir.z.max(0.0)` 一致。
    k_eps = const(0.000001, "f_eps")
    up_cmp = a.new_id("%up_cmp")
    a.emit(OP_F_ORD_GREATER_THAN, bool_t, up_cmp, dz, k_zero)
    safe = a.new_id("%safe")
    a.emit(OP_SELECT, float_t, safe, up_cmp, dz, k_eps)
    pw = a.new_id("%pw")
    a.emit(OP_EXT_INST, float_t, pw, ext_set, GLSL450_POW, safe, k_exp)
    t = a.new_id("%t")
    a.emit(OP_SELECT, float_t, t, up_cmp, pw, k_zero)

    v_zen = a.new_id("%zen")
    a.emit(OP_LOAD, v4f, v_zen, in_zen)
    v_hor = a.new_id("%hor")
    a.emit(OP_LOAD, v4f, v_hor, in_hor)
    zen_rgb = extract3(v_zen, "zen_rgb")
    hor_rgb = extract3(v_hor, "hor_rgb")
    tint = a.new_id("%tint")
    a.emit(OP_COMPOSITE_EXTRACT, float_t, tint, v_zen, 3)
    span = a.new_id("%span")
    a.emit(OP_FSUB, v3f, span, zen_rgb, hor_rgb)
    step = a.new_id("%step")
    a.emit(OP_VECTOR_TIMES_SCALAR, v3f, step, span, t)
    base = a.new_id("%base")
    a.emit(OP_FADD, v3f, base, hor_rgb, step)
    # 暖调权重 `(1+0.35τ, 1+0.08τ, 1-0.20τ)`，与 `SkyGradient::warm` 逐项同式。
    wr0 = a.new_id("%wr0")
    a.emit(OP_FMUL, float_t, wr0, tint, k_warm_r)
    wr = a.new_id("%wr")
    a.emit(OP_FADD, float_t, wr, wr0, k_one)
    wg0 = a.new_id("%wg0")
    a.emit(OP_FMUL, float_t, wg0, tint, k_warm_g)
    wg = a.new_id("%wg")
    a.emit(OP_FADD, float_t, wg, wg0, k_one)
    wb0 = a.new_id("%wb0")
    a.emit(OP_FMUL, float_t, wb0, tint, k_warm_b)
    wb = a.new_id("%wb")
    a.emit(OP_FSUB, float_t, wb, k_one, wb0)
    warm = a.new_id("%warm")
    a.emit(OP_COMPOSITE_CONSTRUCT, v3f, warm, wr, wg, wb)
    color = a.new_id("%color")
    a.emit(OP_FMUL, v3f, color, base, warm)

    # sRGB 编码：与 `scene.frag` / CPU `Rgba::to_srgb8` 同一段分段函数。
    k_threshold = const(0.0031308, "f0_0031308")
    k_lo_gain = const(12.92, "f12_92")
    k_hi_gain = const(1.055, "f1_055")
    k_hi_bias = const(0.055, "f0_055")
    k_inv24 = const(1.0 / 2.4, "f_inv2_4")
    encoded = []
    raw_ch = []
    for index, tag in enumerate(("r", "g", "b")):
        c = a.new_id("%c_" + tag)
        a.emit(OP_COMPOSITE_EXTRACT, float_t, c, color, index)
        raw_ch.append(c)
        lo = a.new_id("%lo_" + tag)
        a.emit(OP_FMUL, float_t, lo, c, k_lo_gain)
        positive = a.new_id("%pos_" + tag)
        pos_cmp = a.new_id("%pos_cmp_" + tag)
        a.emit(OP_F_ORD_GREATER_THAN, bool_t, pos_cmp, c, k_zero)
        a.emit(OP_SELECT, float_t, positive, pos_cmp, c, k_zero)
        pw = a.new_id("%pow_" + tag)
        a.emit(OP_EXT_INST, float_t, pw, ext_set, GLSL450_POW, positive, k_inv24)
        hi = a.new_id("%hi_" + tag)
        a.emit(OP_FMUL, float_t, hi, pw, k_hi_gain)
        hi2 = a.new_id("%hi2_" + tag)
        a.emit(OP_FSUB, float_t, hi2, hi, k_hi_bias)
        pick = a.new_id("%pick_" + tag)
        a.emit(OP_F_ORD_GREATER_THAN, bool_t, pick, c, k_threshold)
        out = a.new_id("%e_" + tag)
        a.emit(OP_SELECT, float_t, out, pick, hi2, lo)
        encoded.append(out)

    k_half = const(0.5, "f0_5")
    mode_val = a.new_id("%mode_val")
    a.emit(OP_COMPOSITE_EXTRACT, float_t, mode_val, v_hor, 3)
    mode_cmp = a.new_id("%mode_cmp")
    a.emit(OP_F_ORD_GREATER_THAN, bool_t, mode_cmp, mode_val, k_half)
    final_ch = []
    for index in range(3):
        ch = a.new_id("%sky_ch")
        a.emit(OP_SELECT, float_t, ch, mode_cmp, raw_ch[index], encoded[index])
        final_ch.append(ch)
    result = a.new_id("%result")
    a.emit(OP_COMPOSITE_CONSTRUCT, v4f, result, final_ch[0], final_ch[1], final_ch[2], k_one)
    a.emit(OP_STORE, out_color, result)
    a.emit(OP_RETURN)
    a.emit(OP_FUNCTION_END)
    return a.build()


def main() -> None:
    here = os.path.dirname(os.path.abspath(__file__))
    jobs = [
        (os.path.join(here, "compute", "gradient.spv"), build_gradient),
        (os.path.join(here, "compute", "anim_eval.spv"), build_anim_eval),
        (os.path.join(here, "scene.vert.spv"), build_scene_vert),
        (os.path.join(here, "scene.frag.spv"), build_scene_frag),
        (os.path.join(here, "sky.vert.spv"), build_sky_vert),
        (os.path.join(here, "sky.frag.spv"), build_sky_frag),
    ]
    for out, builder in jobs:
        data = builder()
        with open(out, "wb") as handle:
            handle.write(data)
        print(f"wrote {out} ({len(data)} bytes, {len(data) // 4} words)")


if __name__ == "__main__":
    main()
