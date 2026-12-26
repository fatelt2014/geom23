#!/usr/bin/env python3
"""生成 `raytrace_v2.spv`：光线追踪 V2 的多弹射路径追踪 Vulkan 计算内核。

为什么是生成器而不是 GLSL 编译器：本机没有 glslc，仓库既定路线是
「纯 Python 生成器入库 + 产物入库」（同 `spirv.py` 的生成器约定）。

语义源是 `../integrator.rs`（CPU 完整路径追踪）与 SDK `pbr.rs` / `brdf.rs`
（`00_doc/00_必读/03_geom23 USD 规范.md` §二十六 / §二十五）：两档（CPU / GPU）必须同式，参数表布局
与 `../gpu_v2.rs` 的常量一一对应，改一边必须同步改另一边。

内核口径（与 CPU 积分器同式，主射线抖动除外）：
  - 主射线：NDC → `inv_vp` 反变换取近/远点；**逐样本抖动只在 GPU 档**（CPU 档固定像素中心，见 `00_doc/知识库/渲染基本公式.md` 第 7、8 条）；DOF 薄透镜（P_APERTURE）。
  - 几何：地面（z 平面）+ 解析球（暴力遍历，球数很少；V2 GPU 不做 BVH）；
    球面 uv / 切线基与 `geometry.rs::Sphere` 逐式一致。
  - 材质：Cook-Torrance（逐行复刻 SDK `brdf.rs`）+ 纹理球（四套 256² 贴图从参数表读，
    basecolor / metalrough / normal / ao；AO 只压漫反射，直接光不带 AO）。
  - 光照：NEE（太阳圆盘 / 点 / 聚 / 面灯 + 软影 taps）+ 环境余弦半球 NEE + MIS；
    BSDF 采样（透射支 / GGX VNDF / 余弦半球）续径；多弹射（漫/镜上限分开）；
    RR 无偏补偿；firefly 抑制；贡献剪枝。
  - 调试视图：Beauty / Direct / Indirect / Albedo / Normal / Depth / Shadow。
  - 每个像素、每轮在像素内循环 `P_SPP` 次路径采样取均值（与 CPU 档同一个 `spp` 参数），
    外层由插件按轮累积；总样本数 = `spp × 已完成轮数`。

用法（在本目录下）：
    python gen_v2.py
"""

from __future__ import annotations

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# 唯一一份 SPIR-V 生成器在 SDK：`01_sdk/l1_geom23_3d/gpu/src/shader/spirv.py`。从本文件向上 4 层是仓库根
# （shaders → raytrace → renderer → 03_product → 仓库根）。
_ROOTS = [
    # V3：`01_geom23/l1_geom23_gpu/src/shader/raytrace` 的上一层就是 `src/shader`。
    os.path.normpath(os.path.join(HERE, "..")),
    # V2 历史布局回退。
    os.path.normpath(os.path.join(HERE, "../../../../01_sdk/l1_geom23_3d/gpu/src/shader")),
    os.path.normpath(os.path.join(HERE, "../../../../01_geom23_sdk/gpu/src/shader")),
]
SPIRV_DIR = next((p for p in _ROOTS if os.path.isfile(os.path.join(p, "spirv.py"))), _ROOTS[0])
if not os.path.isfile(os.path.join(SPIRV_DIR, "spirv.py")):
    raise SystemExit(f"找不到 spirv.py，试过：{_ROOTS}")
sys.path.insert(0, SPIRV_DIR)

from spirv import (  # noqa: E402
    BUILTIN_FRAG_COORD,
    BUILTIN_GLOBAL_INVOCATION_ID,
    BUILTIN_NUM_WORKGROUPS,
    Shader,
)

LOCAL = 64
PI = 3.141592653589793
TAU = 6.283185307179586

# ── 参数表下标（与 `../gpu.rs` 同源，改一边必须改另一边）────────────────────
P_W = 0
P_H = 1
P_INV_VP = 2  # 2..18
P_AMBIENT = 18
# 19..26 是头槽保留区：旧「太阳兜底」的方向（19..22）/ 颜色（22..25）/ 半径（25）三个槽已废，
# 太阳一律走灯表（`L_TYPE` / `L_DIR` / `L_COLOR` / `L_PARAM`，半径 = 角直径折半，见
# `00_doc/知识库/渲染基本公式.md` §16「复刻方」）。Rust 侧从来没有写过这三个槽。
P_ENV_ON = 26
P_ENV_STRENGTH = 27
P_SKY_ZENITH = 28  # 28..31
P_SKY_HORIZON = 31  # 31..34
P_EPS = 34
P_FAR = 35
P_GROUND_ON = 36  # 已废：原「承接面」五个槽（36..42）。宿主恒写 0（见 gpu_v2.rs），
P_GROUND_Z = 37  # 重新生成本内核时这几行与所有 `P_GROUND_*` 引用一并删除。
P_GROUND_METALLIC = 38
P_GROUND_ROUGHNESS = 39
P_GROUND_BASECOLOR = 40  # 40..43
P_SEED = 43
P_MAX_DEPTH = 44
P_DIFFUSE_MAX = 45
P_SPECULAR_MAX = 46
P_RR_START = 47
P_RR_MIN = 48
P_RR_MAX = 49
P_FIREFLY = 50
P_CLIP = 51
P_MIS = 52
P_NEE = 53
P_DIFFUSE_ON = 54
P_SPECULAR_ON = 55
P_TWO_SIDED = 56
P_SMOOTH_NORMAL = 57
P_SHADE = 58
P_APERTURE = 59
P_FOCUS_DIST = 60
P_SPHERE_COUNT = 61
P_LAMP_COUNT = 62
P_LIGHT_SAMPLES = 63
P_SHADOW_TAPS = 64
P_BODY_COUNT = 65  # 三角网格体（「体」）数：几何在几何表里（局部空间），这里是它们的体记录
P_NODE_COUNT = 66  # 已废（旧「整帧一个 BVH」的结点总数）；槽位号不复用，宿主写 0
P_PIX_BASE = 67  # 本批派发从第几个像素开始（分批派发用；单批写 0）
P_SPP = 68  # 每轮每像素样本数（与 CPU 档同一参数；内核像素内循环 spp 次取均值）
P_TEX_SIZE = 69  # 贴图采样边长（CPU / GPU 同一档，见 parameter.rs 的 TEXTURE_SAMPLE_SIZE）
P_WORLD_NODE_COUNT = 36  # 世界体 BVH 结点数（0 = 体数未超直连槽位）
P_WORLD_NODE_BASE = 37  # 世界体 BVH 结点表在几何表里的 f32 基址
P_WORLD_ID_BASE = 38  # 世界 BVH 叶内体编号表在几何表里的 f32 基址（每体 4 f32 槽）
P_BODY_GEO_BASE = 39  # 每体几何头（vbase/tbase/nbase/node_cnt）在几何表里的 f32 基址
HEAD = 72

SPHERE_BASE = 72
SPHERE_STRIDE = 24
SPHERE_SLOTS = 256
S_CENTER = 0
S_RADIUS = 3
S_BASECOLOR = 4
S_METALLIC = 7
S_ROUGHNESS = 8
S_IOR = 9
S_TRANSMIT = 10
S_TEXKIND = 11  # -1 = 无贴图；0..3 = 木/石/铁锈/铜锈
S_F0 = 12  # 占位反射率 F0.rgb（gpu_v2.rs 由 pbr::Material::f0() 派生后写入，内核只读不重算）
S_EXTRAS = 16  # 16..23：emissive.rgb / clearcoat / clearcoatRoughness / occlusion / opacity / opacityThreshold

LAMP_BASE = 72 + SPHERE_SLOTS * SPHERE_STRIDE  # 6216
LAMP_STRIDE = 16
LAMP_SLOTS = 8
L_TYPE = 0  # 0 sun / 1 point / 2 spot / 3 area
L_CENTER = 1
L_DIR = 4
L_COLOR = 7
L_PARAM = 10  # sun: radius(rad) / spot: cos(outer) / area: half.x
L_PARAM2 = 11  # area: half.y
L_DIFFUSE = 12  # USD inputs:diffuse（0..1，默认 1.0；漫反射瓣权重）
L_SPECULAR = 13  # USD inputs:specular（0..1，默认 1.0；镜面瓣权重）

# 贴图布局：每套 7 条通道紧排（3+2+3+1+3+2+2 = 16 f32 / 像素）；实际边长 n 由参数槽
# `P_TEX_SIZE` 在运行时给出（与 CPU 档共用 parameter.rs 的采样级别），偏移按 n² 现算。
# 贴图不占主参数表，改为独立附加表：Vulkan binding 3/4，GLES `u_params2`/`u_params3`；
# 每张附加表最多装 3 套（A：槽 0..3，B：槽 3..6），1024² 时也低于 GL_MAX_TEXTURE_SIZE。
MAP_BC_N = 3
MAP_MR_N = 2
MAP_N_N = 3
MAP_AO_N = 1
MAP_EMISSIVE_N = 3
MAP_COAT_N = 2
MAP_OPACITY_N = 2
TEX_PIXEL_CHANNELS = 16
TEX_SETS = 6
TEX_TABLE_SETS = 3

# ── 体记录（小参数表里，每只网格体一格）：模型变换 + 材质 + 几何表偏移 ─────────
# 为什么不再把三角 / 结点摊进参数表：它们随网格面数线性长（3,244,800 面 ≈ 1.4 亿 f32），
# 而参数表要整张塞进 1024 宽、高 ≤ GL_MAX_TEXTURE_SIZE 的 2D 纹理，装不下。
# 几何（顶点 / 三角 / 结点）改放**几何表**（`geo`：Vulkan 第二个 SSBO；GLES `u_params1`
# RGBA32F 纹理，4 个 f32 / texel），按体分块、局部空间建树：物体动（转动 / 平移）只改
# 体记录里的逆模型矩阵 & 法线矩阵，几何表一个字节都不重传。
BODY_BASE = LAMP_BASE + LAMP_SLOTS * LAMP_STRIDE
BODY_STRIDE = 24
BODY_SLOTS = 500000
BD_INV = 0  # 0..11：逆模型矩阵（行主序 3 行 vec4，第 4 列 = 平移）
BD_BASECOLOR = 12  # 12..14
BD_METALLIC = 15
BD_ROUGHNESS = 16
BD_IOR = 17
BD_TRANSMIT = 18
BD_TEXKIND = 19
BD_F0 = 20  # 20..22：占位反射率 F0；第 23 槽保留
BD_EXTRAS_IDX = 23  # 附加通道稀疏表下标；-1 = 全部取缺省（不占额外槽）
BD_GEOM_HEAD = 4  # 每体几何头在几何表里占 4 f32：vbase/tbase/nbase/node_cnt

# ── 几何表（与 `gpu_geo.rs` / `gpu_v2.rs` 一一对应）──────────────────────────
# 顶点 8 f32：两个 vec4 = (px,py,pz,u) + (nx,ny,nz,v)
GEO_V = 8
# 三角 4 f32：vec4 = (i0,i1,i2,_)，下标是**本体的局部顶点号**
GEO_T = 4
# 结点 8 f32：vec4 = (bmin.xyz, first) + (bmax.xyz, escape*8 + count)
# count ∈ 0..4（3 bit），escape ∈ 0..NODE_END（21 bit）→ 打包值 ≤ 2^24-1，f32 精确。
GEO_N = 8
NODE_END = 0x1FFFFF  # 「没有下一个了」的哨兵；同时是结点数上限（f32 精确上限）

# 贴图已迁到附加表；主参数表在体记录之后直接是稀疏附加通道表。
EXTRA_BASE = BODY_BASE + BODY_SLOTS * BODY_STRIDE
# 稀疏附加通道表（只给非缺省的纯数值体分配槽）：8 f32 / 体，位于体记录区之后。
EXTRA_STRIDE = 8
EXTRA_SLOTS = 4096

SHADE_BEAUTY = 0
SHADE_DIRECT = 1
SHADE_INDIRECT = 2
SHADE_ALBEDO = 3
SHADE_NORMAL = 4
SHADE_DEPTH = 5
SHADE_SHADOW = 6


def emit_module(target: str):
    """按 `target` 出两种同源模块：
    - `"vulkan"`：Vulkan 计算内核（SSBO 读参数、SSBO 写 3 通道结果、`GlobalInvocationId` 当像素号）；
    - `"gles"`：GLSL ES 3.00 片元内核（`u_params` 是 2D 参数表纹理、`gl_FragCoord` 当像素号、
      `out vec4` 写结果）。语义逐句相同，只差「参/出」两条通道，供 `gen_gles.py` 转译成 GLSL 文本。
    返回 `(shader, pix, rd, write_out)`。
    """
    if target == "vulkan":
        s = Shader("compute", local_size=LOCAL)
        # binding 0 = 小参数表（头/球/灯/体记录）；1 = 输出；2 = 几何表；
        # 3/4 = 贴图附加表 A/B（槽 0..3 / 3..6，按 `P_TEX_SIZE` 动态寻址）。
        arrays, builtins = s.header(
            bindings=5,
            builtins=[
                (BUILTIN_GLOBAL_INVOCATION_ID, s.t_uv3()),
                (BUILTIN_NUM_WORKGROUPS, s.t_uv3()),
            ],
        )
        ins, outs, geo, tex_a, tex_b = arrays
        gid, nwg = builtins
        s.begin_body()
        tex = None
        geo_tex = None
        # 像素号 = `pix_base + gid.x + gid.y * (nwg.x * LOCAL)`。
        #
        # 为什么要二维：`vkCmdDispatch` 的 `groupCountX` 上限是
        # `maxComputeWorkGroupCount[0]`（Vulkan 保证的最小值是 65535），一维派发的组数
        # 是 `ceil(像素/64)`——1280×960 只要 19200 组没事，2880×1779 就是 80055 组，
        # 超限的派发是**未定义行为**：本机实测围栏 5 秒不回来（设备卡死），整档回落 CPU。
        # 主机侧按 `groups_for_2d` 拆成 `(gx ≤ 65535, gy)`，这里再用 `nwg.x` 折回线性号；
        # 一维派发（`gy == 1`）时这一项恒为 0，语义与旧内核完全一致。
        #
        # 为什么要 `pix_base`（`P_PIX_BASE`）：主机把一幅图切成几批派发，每批一个像素区间。
        # 理由是 Windows 的 TDR 死线（GPU 单次提交约 2 秒）——2880×1879 一次派发要 8 秒级，
        # 驱动会直接把设备摘掉（下一次派发 `-4` = `VK_ERROR_DEVICE_LOST`），所以只能分批。
        # 一维 / 单批派发时主机写 0，表达式退化成纯 `gid` 口径。
        pix_local = s.u_add(
            s.comp_u(s.load(gid), 0),
            s.u_mul(
                s.comp_u(s.load(gid), 1),
                s.u_mul(s.comp_u(s.load(nwg), 0), s.c_u32(LOCAL)),
            ),
        )
    elif target == "gles":
        s = Shader("fragment")
        arrays, builtins = s.header(
            bindings=0, builtins=[(BUILTIN_FRAG_COORD, s.t_v(4))]
        )
        ins, outs = arrays, None
        frag_coord = builtins[0]
        # `image_uniform_setup` 必须在 `begin_body()` **之前**调：它发射的 `OpVariable(UniformConstant)`
        # 是模块级全局变量（`emit` 在 `in_global=False` 后会写进 body，那会被当成函数局部指针变量）。
        tex, img_uv2 = s.image_uniform_setup(0)
        # 几何表（RGBA32F，4 个 f32 / texel）：`u_params1`。binding 顺序 = 采样器命名顺序
        # （build_gles：第 0 张 u_params、第 1 张 u_params1、第 2 张 u_params2、第 3 张 u_params3）。
        geo_tex, _ = s.image_uniform_setup(1)
        # 贴图附加表 A / B：`u_params2` / `u_params3`（槽 0..3 / 3..6）。
        tex_a, _ = s.image_uniform_setup(2)
        tex_b, _ = s.image_uniform_setup(3)
        s.begin_body()
        # 片元没有一维 `GlobalInvocationId`：线性像素序号要等主流程读到表头宽度后才能重建
        # （`y*W + x`，见下面「主流程」开头），这里先留空。
        pix = None
    else:
        raise ValueError(f"未知 target: {target}")

    f32 = s.t_f32()
    u32 = s.t_u32()
    v3 = s.t_v(3)
    bool_t = s.t_bool()
    ZERO = s.c_f32(0.0)
    ONE = s.c_f32(1.0)
    HALF = s.c_f32(0.5)
    TWO = s.c_f32(2.0)

    if target == "vulkan":
        def rd(i):
            return s.read_at(ins, s.c_u32(i))

        def rd_at(idx):
            return s.read_at(ins, idx)

        def geo4(addr):
            # 几何表是 SSBO 的 f32 运行数组：连读 4 个当 vec4（与 GLES 的 RGBA32F 一个 texel 等宽）。
            return s.vec4(
                s.read_at(geo, addr),
                s.read_at(geo, s.u_add(addr, s.c_u32(1))),
                s.read_at(geo, s.u_add(addr, s.c_u32(2))),
                s.read_at(geo, s.u_add(addr, s.c_u32(3))),
            )

        def tex_read_a(idx):
            return s.read_at(tex_a, idx)

        def tex_read_b(idx):
            return s.read_at(tex_b, idx)
    else:
        # GLSL ES：u_params 是宽 1024 的 2D R32F 纹理，第 i 个参数在 (i % 1024, i / 1024)。
        W1024 = s.c_u32(1024)

        def rd_at(idx):
            return s.image_read(tex, (s.u_mod(idx, W1024), s.u_div(idx, W1024)), 0)

        def rd(i):
            return rd_at(s.c_u32(i))

        def geo4(addr):
            # 几何表是宽 1024 的 RGBA32F 纹理：第 addr 个 f32 在第 (addr/4) 个 texel 的 (addr%4) 分量；
            # 调用点一律按 4 对齐整只 vec4 取（顶点 / 三角 / 结点都是 vec4 的整倍数）。
            t = s.u_div(addr, s.c_u32(4))
            return s.image_read4(geo_tex, (s.u_and(t, s.c_u32(1023)), s.u_shr(t, s.c_u32(10))))

        def extra_read(texvar, idx):
            # 贴图附加表与几何表同布局：宽 1024 的 RGBA32F，第 idx 个 f32 在 texel idx/4 的 idx%4 分量。
            t = s.u_div(idx, s.c_u32(4))
            v4 = s.image_read4(texvar, (s.u_and(t, s.c_u32(1023)), s.u_shr(t, s.c_u32(10))))
            comp = s.u_and(idx, s.c_u32(3))
            return s.select(
                s.u_lt(comp, s.c_u32(1)),
                s.comp(v4, 0),
                s.select(
                    s.u_lt(comp, s.c_u32(2)),
                    s.comp(v4, 1),
                    s.select(s.u_lt(comp, s.c_u32(3)), s.comp(v4, 2), s.comp(v4, 3)),
                ),
            )

        def tex_read_a(idx):
            return extra_read(tex_a, idx)

        def tex_read_b(idx):
            return extra_read(tex_b, idx)

    def rd4p(addr):
        """小参数表里读一整只 vec4（addr 必须是 4 的倍数）：逆模型矩阵 / 法线矩阵的行。"""
        return s.vec4(
            rd_at(addr),
            rd_at(s.u_add(addr, s.c_u32(1))),
            rd_at(s.u_add(addr, s.c_u32(2))),
            rd_at(s.u_add(addr, s.c_u32(3))),
        )

    def rd3(i):
        return s.vec3(rd(i), rd(i + 1), rd(i + 2))

    def add3(a, b):
        return s.vadd(a, b)

    def sub3(a, b):
        return s.vsub(a, b)

    def scale3(v, k):
        return s.vmul(v, k)

    def neg3(v):
        return s.op(v3, 127, v)  # OpFNegate（向量）

    def splat3(x):
        return s.vec3(x, x, x)

    def mul3(a, b):
        return s.vec3(
            s.fmul(s.comp(a, 0), s.comp(b, 0)),
            s.fmul(s.comp(a, 1), s.comp(b, 1)),
            s.fmul(s.comp(a, 2), s.comp(b, 2)),
        )

    def cross3(a, b):
        return s.vec3(
            s.fsub(s.fmul(s.comp(a, 1), s.comp(b, 2)), s.fmul(s.comp(a, 2), s.comp(b, 1))),
            s.fsub(s.fmul(s.comp(a, 2), s.comp(b, 0)), s.fmul(s.comp(a, 0), s.comp(b, 2))),
            s.fsub(s.fmul(s.comp(a, 0), s.comp(b, 1)), s.fmul(s.comp(a, 1), s.comp(b, 0))),
        )

    def norm3(v):
        length = s.length(v)
        safe_inv = s.fdiv(ONE, s.fmax(length, s.c_f32(1.0e-12)))
        return s.select(s.gt(length, s.c_f32(1.0e-12)), scale3(v, safe_inv), splat3(ZERO))

    def min3(a, b):
        return s.vec3(
            s.fmin(s.comp(a, 0), s.comp(b, 0)),
            s.fmin(s.comp(a, 1), s.comp(b, 1)),
            s.fmin(s.comp(a, 2), s.comp(b, 2)),
        )

    def max3(a, b):
        return s.vec3(
            s.fmax(s.comp(a, 0), s.comp(b, 0)),
            s.fmax(s.comp(a, 1), s.comp(b, 1)),
            s.fmax(s.comp(a, 2), s.comp(b, 2)),
        )

    def safe_inv1(x):
        """1/x，但 x 接近 0 时夹成 ±1e9（`0 * inf` 会出 NaN，直接毁掉整帧）。"""
        big = s.select(s.lt(x, ZERO), s.c_f32(-1.0e9), s.c_f32(1.0e9))
        return s.select(
            s.lt(s.fabs(x), s.c_f32(1.0e-9)), big, s.fdiv(ONE, x)
        )

    def safe_inv3(v):
        return s.vec3(
            safe_inv1(s.comp(v, 0)),
            safe_inv1(s.comp(v, 1)),
            safe_inv1(s.comp(v, 2)),
        )

    def maxf(a, b):
        return s.fmax(a, b)

    def minf(a, b):
        return s.fmin(a, b)

    def clampf(x, lo, hi):
        return minf(maxf(x, lo), hi)

    def sinf(x):
        return s.ext(13, f32, x)

    def cosf(x):
        return s.ext(14, f32, x)

    def acosf(x):
        return s.ext(17, f32, x)

    def atan2f(y, x):
        return s.ext(25, f32, y, x)

    def fractf(x):
        return s.fsub(x, s.floorf(x))

    def eq_u(a, b):
        return s.op(s.t_bool(), 170, a, b)  # OpIEqual

    def not_(x):
        return s.not_(x)

    def and_(a, b):
        return s.and_(a, b)

    def or_(a, b):
        return s.or_(a, b)

    def u32_param(idx, floor=0):
        u = s.to_u32(maxf(rd(idx), s.c_f32(float(floor))))
        return u if floor <= 0 else s.select(s.u_ult(u, s.c_u32(1)), s.c_u32(1), u)

    # ── 随机数（无状态哈希；禁用 xor/右移，理由见 `spirv.py` 的同一段说明）───────
    def mix_u(a, b):
        return s.u_add(a, b)

    seed_h = s.var(u32, s.c_u32(0))
    rng_ctr = s.var(u32, s.c_u32(0))

    def next_u():
        c = s.load(rng_ctr)
        s.store(rng_ctr, s.u_add(c, s.c_u32(1)))
        h = mix_u(
            s.load(seed_h),
            s.u_add(s.u_mul(c, s.c_u32(0x9E3779B9)), s.c_u32(0x27D4EB2F)),
        )
        h = s.u_mul(h, s.c_u32(747796405))
        h = mix_u(h, s.u_div(h, s.c_u32(65536)))
        h = s.u_mul(h, s.c_u32(2246822519))
        h = mix_u(h, s.u_div(h, s.c_u32(8192)))
        h = s.u_mul(h, s.c_u32(3266489917))
        return mix_u(h, s.u_div(h, s.c_u32(65536)))

    def rand_f():
        return s.fmul(
            s.to_f32(s.u_and(next_u(), s.c_u32(0x00FFFFFF))),
            s.c_f32(1.0 / 16777216.0),
        )

    # ── 正交基 / 天空 ────────────────────────────────────────────────────────
    def ortho_basis(n):
        """与 SDK `pbr::orthonormal_basis` 同式。"""
        dz = s.fabs(s.comp(n, 2))
        helper = s.select(
            s.lt(dz, s.c_f32(0.9)),
            s.vec3(ZERO, ZERO, ONE),
            s.vec3(ONE, ZERO, ZERO),
        )
        t = norm3(cross3(helper, n))
        b = cross3(n, t)
        return t, b

    def sky_radiance(dirn):
        t = s.powf(maxf(s.comp(dirn, 2), ZERO), s.c_f32(0.45))
        h = rd3(P_SKY_HORIZON)
        z = rd3(P_SKY_ZENITH)
        return scale3(add3(h, scale3(sub3(z, h), t)), rd(P_ENV_STRENGTH))

    # ── 贴图采样（附加表，边长由 P_TEX_SIZE 决定；CPU / GPU 同一采样级别）──────────
    def tex_index(n_u, stride_u, map_off_u, nch, setk_u, ix_u, iy_u, ch):
        # 紧排布局下第 pix 像素第 ch 通道的 f32 偏移 = map_off + (pix*nch + ch)。
        pix_i = s.u_add(s.u_mul(iy_u, n_u), ix_u)
        inner = s.u_add(s.u_mul(pix_i, s.c_u32(nch)), s.c_u32(ch))
        # 槽 0..3 在表 A（setk*stride），槽 3..6 在表 B（(setk-3)*stride）。
        in_a = s.u_lt(setk_u, s.c_u32(TEX_TABLE_SETS))
        off_a = s.u_add(map_off_u, s.u_add(inner, s.u_mul(setk_u, stride_u)))
        setk_b = s.select(in_a, s.c_u32(0), s.u_sub(setk_u, s.c_u32(TEX_TABLE_SETS)))
        off_b = s.u_add(map_off_u, s.u_add(inner, s.u_mul(setk_b, stride_u)))
        # 未被选中的那张表只读下标 0，避免越界访问短表/空表。
        idx_a = s.select(in_a, off_a, s.c_u32(0))
        idx_b = s.select(in_a, s.c_u32(0), off_b)
        return s.select(in_a, tex_read_a(idx_a), tex_read_b(idx_b))

    def tex_coords(uvx, uvy, n_u):
        u = fractf(uvx)
        v = fractf(uvy)
        tn = s.to_f32(n_u)
        x = s.fsub(s.fmul(u, tn), HALF)
        y = s.fsub(s.fmul(v, tn), HALF)
        x0f = s.floorf(x)
        y0f = s.floorf(y)
        fx = s.fsub(x, x0f)
        fy = s.fsub(y, y0f)
        # 环绕取模：先加尺寸保证非负再 `OpConvertFToU` + `OpUMod`。
        xf = s.fadd(x0f, tn)
        yf = s.fadd(y0f, tn)
        ix0 = s.u_mod(s.to_u32(xf), n_u)
        ix1 = s.u_mod(s.to_u32(s.fadd(xf, ONE)), n_u)
        iy0 = s.u_mod(s.to_u32(yf), n_u)
        iy1 = s.u_mod(s.to_u32(s.fadd(yf, ONE)), n_u)
        return {"ix0": ix0, "ix1": ix1, "iy0": iy0, "iy1": iy1, "fx": fx, "fy": fy}

    def bilin(tc, n_u, stride_u, setk_u, map_off_u, nch, ch):
        v00 = tex_index(n_u, stride_u, map_off_u, nch, setk_u, tc["ix0"], tc["iy0"], ch)
        v10 = tex_index(n_u, stride_u, map_off_u, nch, setk_u, tc["ix1"], tc["iy0"], ch)
        v01 = tex_index(n_u, stride_u, map_off_u, nch, setk_u, tc["ix0"], tc["iy1"], ch)
        v11 = tex_index(n_u, stride_u, map_off_u, nch, setk_u, tc["ix1"], tc["iy1"], ch)
        wx0 = s.fsub(ONE, tc["fx"])
        wy0 = s.fsub(ONE, tc["fy"])
        top = s.fadd(s.fmul(v00, wx0), s.fmul(v10, tc["fx"]))
        bot = s.fadd(s.fmul(v01, wx0), s.fmul(v11, tc["fx"]))
        return s.fadd(s.fmul(top, wy0), s.fmul(bot, tc["fy"]))

    def sample_textures(setk_u, uvx, uvy):
        # 实际边长读参数槽（CPU / GPU 共用 parameter.rs）；面积与各通道偏移现算。
        n_u = u32_param(P_TEX_SIZE, 16)
        area = s.u_mul(n_u, n_u)
        a2 = s.u_mul(area, s.c_u32(2))
        a3 = s.u_mul(area, s.c_u32(3))
        off_bc = s.c_u32(0)
        off_mr = a3
        off_n = s.u_add(off_mr, a2)
        off_ao = s.u_add(off_n, a3)
        off_em = s.u_add(off_ao, area)
        off_coat = s.u_add(off_em, a3)
        off_opa = s.u_add(off_coat, a2)
        stride = s.u_add(off_opa, a2)  # 16 * area
        tc = tex_coords(uvx, uvy, n_u)
        bc = s.vec3(
            bilin(tc, n_u, stride, setk_u, off_bc, MAP_BC_N, 0),
            bilin(tc, n_u, stride, setk_u, off_bc, MAP_BC_N, 1),
            bilin(tc, n_u, stride, setk_u, off_bc, MAP_BC_N, 2),
        )
        met = bilin(tc, n_u, stride, setk_u, off_mr, MAP_MR_N, 0)
        rgh = bilin(tc, n_u, stride, setk_u, off_mr, MAP_MR_N, 1)
        nm = s.vec3(
            bilin(tc, n_u, stride, setk_u, off_n, MAP_N_N, 0),
            bilin(tc, n_u, stride, setk_u, off_n, MAP_N_N, 1),
            bilin(tc, n_u, stride, setk_u, off_n, MAP_N_N, 2),
        )
        ao = bilin(tc, n_u, stride, setk_u, off_ao, MAP_AO_N, 0)
        em = s.vec3(
            bilin(tc, n_u, stride, setk_u, off_em, MAP_EMISSIVE_N, 0),
            bilin(tc, n_u, stride, setk_u, off_em, MAP_EMISSIVE_N, 1),
            bilin(tc, n_u, stride, setk_u, off_em, MAP_EMISSIVE_N, 2),
        )
        coat = bilin(tc, n_u, stride, setk_u, off_coat, MAP_COAT_N, 0)
        coat_r = bilin(tc, n_u, stride, setk_u, off_coat, MAP_COAT_N, 1)
        opa = bilin(tc, n_u, stride, setk_u, off_opa, MAP_OPACITY_N, 0)
        opa_thr = bilin(tc, n_u, stride, setk_u, off_opa, MAP_OPACITY_N, 1)
        return {
            "basecolor": bc,
            "metallic": clampf(met, ZERO, ONE),
            "roughness": clampf(rgh, s.c_f32(0.04), ONE),
            "normal": s.vec3(
                s.fsub(s.fmul(s.comp(nm, 0), TWO), ONE),
                s.fsub(s.fmul(s.comp(nm, 1), TWO), ONE),
                s.fsub(s.fmul(s.comp(nm, 2), TWO), ONE),
            ),
            "ao": clampf(ao, ZERO, ONE),
            "emissive": em,
            "clearcoat": clampf(coat, ZERO, ONE),
            "clearcoat_rough": clampf(coat_r, s.c_f32(0.04), ONE),
            "opacity": clampf(opa, ZERO, ONE),
            "opacity_threshold": clampf(opa_thr, ZERO, ONE),
        }

    # ── 求交：地面 + 解析球 + 三角网格体（逐体局部 BVH）─────────────────────────
    def body_traverse(bi, origin, dirn, limit, eps, on_hit, stop=None):
        """对第 `bi` 只网格体发射「局部空间 BVH 遍历」代码。

        `origin` / `dirn` 是世界空间射线（`dirn` 已归一）；`limit()` 返回当前最近的 t（f32 值）；
        `stop()`（可选）返回 bool：为真时叶内扫描提前收手（阴影射线）。
        `on_hit(tt, tri_i, uu, vv, i0, i1, i2)` 在命中时被调：写 kind/prim/bu/bv（或 occluded 的 hit）。

        体记录里是逆模型矩阵：局部射线 `o_l = invM·(o,1)`、`d_l = invM·(d,0)`。于是局部点
        = o_l + t·d_l，和三世界射线是**同一个参数 t**（不必按缩放换算）——包围盒的 enter/exit、
        `best` 比较全部沿用世界 t 口径。
        """
        bb = s.u_add(s.c_u32(BODY_BASE), s.u_mul(bi, s.c_u32(BODY_STRIDE)))

        def rxyz(r):
            return s.vec3(s.comp(r, 0), s.comp(r, 1), s.comp(r, 2))

        r0 = rd4p(s.u_add(bb, s.c_u32(BD_INV)))
        r1 = rd4p(s.u_add(bb, s.c_u32(BD_INV + 4)))
        r2 = rd4p(s.u_add(bb, s.c_u32(BD_INV + 8)))
        o_l = s.var(
            v3,
            s.vec3(
                s.fadd(s.dot(rxyz(r0), origin), s.comp(r0, 3)),
                s.fadd(s.dot(rxyz(r1), origin), s.comp(r1, 3)),
                s.fadd(s.dot(rxyz(r2), origin), s.comp(r2, 3)),
            ),
        )
        d_l = s.var(
            v3,
            s.vec3(s.dot(rxyz(r0), dirn), s.dot(rxyz(r1), dirn), s.dot(rxyz(r2), dirn)),
        )
        inv_dir = safe_inv3(s.load(d_l))
        # 几何头在几何表尾部：每体 4 f32 = (vbase, tbase, nbase, node_cnt)。
        gh = s.u_add(s.to_u32(rd_at(s.c_u32(P_BODY_GEO_BASE))), s.u_mul(bi, s.c_u32(BD_GEOM_HEAD)))
        g4 = geo4(gh)
        vbase = s.to_u32(s.comp(g4, 0))
        tbase = s.to_u32(s.comp(g4, 1))
        nbase = s.to_u32(s.comp(g4, 2))
        node_cnt = s.to_u32(s.comp(g4, 3))
        node = s.var(u32, s.c_u32(0))
        with s.loop() as lp:
            if stop is None:
                lp.until(s.u_ge(s.load(node), node_cnt))
            else:
                # 阴影射线：一命中就整棵子树都不走了（外层的叶内扫描同样按 `stop()` 提前收手）。
                lp.until(or_(s.u_ge(s.load(node), node_cnt), stop()))
            na_addr = s.u_add(nbase, s.u_mul(s.load(node), s.c_u32(GEO_N)))
            a4 = geo4(na_addr)
            b4 = geo4(s.u_add(na_addr, s.c_u32(4)))
            bmin = s.vec3(s.comp(a4, 0), s.comp(a4, 1), s.comp(a4, 2))
            bmax = s.vec3(s.comp(b4, 0), s.comp(b4, 1), s.comp(b4, 2))
            first_val = s.to_u32(s.comp(a4, 3))
            packed = s.to_u32(s.comp(b4, 3))
            count_val = s.u_and(packed, s.c_u32(7))
            escape_val = s.u_shr(packed, s.c_u32(3))
            # 盒测试：射线 × AABB（入口 ≤ 出口，且入口在最近 t 之内）。
            t1 = mul3(sub3(bmin, s.load(o_l)), inv_dir)
            t2 = mul3(sub3(bmax, s.load(o_l)), inv_dir)
            lo = min3(t1, t2)
            hi = max3(t1, t2)
            enter = s.fmax(s.fmax(s.comp(lo, 0), s.comp(lo, 1)), s.comp(lo, 2))
            exit_ = s.fmin(s.fmin(s.comp(hi, 0), s.comp(hi, 1)), s.comp(hi, 2))
            accept = and_(
                and_(s.ge(exit_, enter), s.ge(limit(), enter)),
                s.ge(exit_, ZERO),
            )
            is_leaf = s.u_ge(count_val, s.c_u32(1))
            with s.if_(and_(accept, is_leaf)):
                # 叶内线性扫：Möller–Trumbore（与 CPU `geometry::Triangle` 同式）。
                k = s.var(u32, s.c_u32(0))
                with s.loop() as lp2:
                    # `s.load(k)` 必须在 `until` 里现发（发射点落在内层循环头块里）：先算再传
                    # 会把 OpLoad 发在循环之外，读到的永远是初始值 0。
                    if stop is None:
                        lp2.until(s.u_ge(s.load(k), count_val))
                    else:
                        lp2.until(or_(s.u_ge(s.load(k), count_val), stop()))
                    tri_i = s.u_add(first_val, s.load(k))
                    t4 = geo4(s.u_add(tbase, s.u_mul(tri_i, s.c_u32(GEO_T))))
                    i0 = s.to_u32(s.comp(t4, 0))
                    i1 = s.to_u32(s.comp(t4, 1))
                    i2 = s.to_u32(s.comp(t4, 2))
                    pa = geo4(s.u_add(vbase, s.u_mul(i0, s.c_u32(GEO_V))))
                    pb = geo4(s.u_add(vbase, s.u_mul(i1, s.c_u32(GEO_V))))
                    pc = geo4(s.u_add(vbase, s.u_mul(i2, s.c_u32(GEO_V))))
                    ta = s.vec3(s.comp(pa, 0), s.comp(pa, 1), s.comp(pa, 2))
                    tbb = s.vec3(s.comp(pb, 0), s.comp(pb, 1), s.comp(pb, 2))
                    tcc = s.vec3(s.comp(pc, 0), s.comp(pc, 1), s.comp(pc, 2))
                    e1 = sub3(tbb, ta)
                    e2 = sub3(tcc, ta)
                    pvec = cross3(s.load(d_l), e2)
                    det = s.dot(e1, pvec)
                    with s.if_(s.gt(s.fabs(det), s.c_f32(1.0e-9))):
                        inv_det = s.fdiv(ONE, det)
                        sv = sub3(s.load(o_l), ta)
                        uu = s.fmul(s.dot(sv, pvec), inv_det)
                        with s.if_(and_(s.ge(uu, ZERO), s.ge(ONE, uu))):
                            qvec = cross3(sv, e1)
                            vv = s.fmul(s.dot(s.load(d_l), qvec), inv_det)
                            with s.if_(and_(s.ge(vv, ZERO), s.ge(ONE, s.fadd(uu, vv)))):
                                tt = s.fmul(s.dot(e2, qvec), inv_det)
                                with s.if_(and_(s.gt(tt, eps), s.lt(tt, limit()))):
                                    on_hit(tt, tri_i, uu, vv, i0, i1, i2)
                    s.store(k, s.u_add(s.load(k), s.c_u32(1)))
            # 下一站：叶子扫完 → 逃逸；内部结点 → 第一个孩子；被拒 → 逃逸。
            next_hit = s.select(is_leaf, escape_val, first_val)
            s.store(node, s.select(accept, next_hit, escape_val))

    def world_traverse(origin, dirn, limit, eps, on_body, stop=None):
        """走世界体 BVH（体数 > 32 时启用）：叶内逐个调 `body_traverse` 进局部树。"""
        node_cnt = s.to_u32(rd(P_WORLD_NODE_COUNT))
        nbase = s.to_u32(rd(P_WORLD_NODE_BASE))
        idbase = s.to_u32(rd(P_WORLD_ID_BASE))
        inv_dir = safe_inv3(dirn)
        node = s.var(u32, s.c_u32(0))
        with s.loop() as lp:
            if stop is None:
                lp.until(s.u_ge(s.load(node), node_cnt))
            else:
                lp.until(or_(s.u_ge(s.load(node), node_cnt), stop()))
            na_addr = s.u_add(nbase, s.u_mul(s.load(node), s.c_u32(GEO_N)))
            a4 = geo4(na_addr)
            b4 = geo4(s.u_add(na_addr, s.c_u32(4)))
            bmin = s.vec3(s.comp(a4, 0), s.comp(a4, 1), s.comp(a4, 2))
            bmax = s.vec3(s.comp(b4, 0), s.comp(b4, 1), s.comp(b4, 2))
            first_val = s.to_u32(s.comp(a4, 3))
            packed = s.to_u32(s.comp(b4, 3))
            count_val = s.u_and(packed, s.c_u32(7))
            escape_val = s.u_shr(packed, s.c_u32(3))
            t1 = mul3(sub3(bmin, origin), inv_dir)
            t2 = mul3(sub3(bmax, origin), inv_dir)
            lo = min3(t1, t2)
            hi = max3(t1, t2)
            enter = s.fmax(s.fmax(s.comp(lo, 0), s.comp(lo, 1)), s.comp(lo, 2))
            exit_ = s.fmin(s.fmin(s.comp(hi, 0), s.comp(hi, 1)), s.comp(hi, 2))
            accept = and_(
                and_(s.ge(exit_, enter), s.ge(limit(), enter)),
                s.ge(exit_, ZERO),
            )
            is_leaf = s.u_ge(count_val, s.c_u32(1))
            with s.if_(and_(accept, is_leaf)):
                k = s.var(u32, s.c_u32(0))
                with s.loop() as lp2:
                    if stop is None:
                        lp2.until(s.u_ge(s.load(k), count_val))
                    else:
                        lp2.until(or_(s.u_ge(s.load(k), count_val), stop()))
                    idx = s.u_add(first_val, s.load(k))
                    bid = s.to_u32(s.comp(geo4(s.u_add(idbase, s.u_mul(idx, s.c_u32(4)))), 0))
                    on_body(bid)
                    s.store(k, s.u_add(s.load(k), s.c_u32(1)))
            next_hit = s.select(is_leaf, escape_val, first_val)
            s.store(node, s.select(accept, next_hit, escape_val))

    def intersect(origin, dirn):
        kind = s.var(u32, s.c_u32(0))
        prim = s.var(u32, s.c_u32(0))
        best = s.var(f32, rd(P_FAR))
        # 命中三角的重心坐标（法线插值用；没命中就是 0）。
        bu = s.var(f32, ZERO)
        bv = s.var(f32, ZERO)
        # 命中三角的三个局部顶点号（着色时按它们去几何表取法线 / UV）。
        v_a = s.var(u32, s.c_u32(0))
        v_b = s.var(u32, s.c_u32(0))
        v_c = s.var(u32, s.c_u32(0))
        eps = rd(P_EPS)
        with s.if_(and_(s.gt(rd(P_GROUND_ON), HALF), s.lt(s.comp(dirn, 2), s.c_f32(-1.0e-9)))):
            tg = s.fdiv(
                s.fsub(rd(P_GROUND_Z), s.comp(origin, 2)),
                s.comp(dirn, 2),
            )
            with s.if_(and_(s.gt(tg, eps), s.lt(tg, s.load(best)))):
                s.store(best, tg)
                s.store(kind, s.c_u32(1))
        cnt = s.to_u32(rd(P_SPHERE_COUNT))
        i = s.var(u32, s.c_u32(0))
        with s.loop() as lp:
            lp.until(s.u_ge(s.load(i), cnt))
            base = s.u_add(s.c_u32(SPHERE_BASE), s.u_mul(s.load(i), s.c_u32(SPHERE_STRIDE)))
            center = s.vec3(
                rd_at(s.u_add(base, s.c_u32(S_CENTER))),
                rd_at(s.u_add(base, s.c_u32(S_CENTER + 1))),
                rd_at(s.u_add(base, s.c_u32(S_CENTER + 2))),
            )
            radius = rd_at(s.u_add(base, s.c_u32(S_RADIUS)))
            with s.if_(s.gt(radius, ZERO)):
                oc = sub3(origin, center)
                b = s.dot(oc, dirn)
                c = s.fsub(s.dot(oc, oc), s.fmul(radius, radius))
                disc = s.fsub(s.fmul(b, b), c)
                with s.if_(s.ge(disc, ZERO)):
                    sq = s.sqrt(disc)
                    t0 = s.fsub(s.fneg(b), sq)
                    t1 = s.fadd(s.fneg(b), sq)
                    t = s.select(s.gt(t0, eps), t0, t1)
                    with s.if_(and_(s.gt(t, eps), s.lt(t, s.load(best)))):
                        s.store(best, t)
                        s.store(kind, s.c_u32(2))
                        s.store(prim, s.load(i))
            s.store(i, s.u_add(s.load(i), s.c_u32(1)))
        # ── 三角网格体：统一走世界体 BVH（叶内进局部 BVH）；无体时 wcnt=0 跳过 ──
        wcnt = s.to_u32(rd(P_WORLD_NODE_COUNT))
        with s.if_(s.u_ge(wcnt, s.c_u32(1))):
            def on_world_body(bid):
                def on_tri(tt, tri_i, uu, vv, i0, i1, i2):
                    s.store(best, tt)
                    s.store(kind, s.c_u32(3))
                    s.store(prim, bid)
                    s.store(bu, uu)
                    s.store(bv, vv)
                    s.store(v_a, i0)
                    s.store(v_b, i1)
                    s.store(v_c, i2)

                body_traverse(bid, origin, dirn, lambda: s.load(best), eps, on_tri)

            world_traverse(origin, dirn, lambda: s.load(best), eps, on_world_body)
        return {
            "kind": kind,
            "prim": prim,
            "t": best,
            "bu": bu,
            "bv": bv,
            "v0": v_a,
            "v1": v_b,
            "v2": v_c,
        }

    def occluded(origin, dirn, tmax):
        hit = s.var(bool_t, s.c_bool_false())
        eps = rd(P_EPS)
        with s.if_(and_(s.gt(rd(P_GROUND_ON), HALF), s.lt(s.comp(dirn, 2), s.c_f32(-1.0e-9)))):
            tg = s.fdiv(
                s.fsub(rd(P_GROUND_Z), s.comp(origin, 2)),
                s.comp(dirn, 2),
            )
            with s.if_(and_(s.gt(tg, eps), s.lt(tg, tmax))):
                s.store(hit, s.c_bool_true())
        cnt = s.to_u32(rd(P_SPHERE_COUNT))
        i = s.var(u32, s.c_u32(0))
        with s.loop() as lp:
            lp.until(or_(s.u_ge(s.load(i), cnt), s.load(hit)))
            base = s.u_add(s.c_u32(SPHERE_BASE), s.u_mul(s.load(i), s.c_u32(SPHERE_STRIDE)))
            center = s.vec3(
                rd_at(s.u_add(base, s.c_u32(S_CENTER))),
                rd_at(s.u_add(base, s.c_u32(S_CENTER + 1))),
                rd_at(s.u_add(base, s.c_u32(S_CENTER + 2))),
            )
            radius = rd_at(s.u_add(base, s.c_u32(S_RADIUS)))
            with s.if_(s.gt(radius, ZERO)):
                oc = sub3(origin, center)
                b = s.dot(oc, dirn)
                c = s.fsub(s.dot(oc, oc), s.fmul(radius, radius))
                disc = s.fsub(s.fmul(b, b), c)
                with s.if_(s.ge(disc, ZERO)):
                    sq = s.sqrt(disc)
                    t0 = s.fsub(s.fneg(b), sq)
                    t1 = s.fadd(s.fneg(b), sq)
                    with s.if_(
                        or_(
                            and_(s.gt(t0, eps), s.lt(t0, tmax)),
                            and_(s.gt(t1, eps), s.lt(t1, tmax)),
                        )
                    ):
                        s.store(hit, s.c_bool_true())
            s.store(i, s.u_add(s.load(i), s.c_u32(1)))
        # ── 三角网格体：统一走世界体 BVH（与 `intersect` 同构；命中即收手）─────────
        wcnt_o = s.to_u32(rd(P_WORLD_NODE_COUNT))
        with s.if_(s.u_ge(wcnt_o, s.c_u32(1))):
            def on_world_body_o(bid):
                def on_tri(tt, tri_i, uu, vv, i0, i1, i2):
                    s.store(hit, s.c_bool_true())

                body_traverse(
                    bid,
                    origin,
                    dirn,
                    lambda: tmax,
                    eps,
                    on_tri,
                    stop=lambda: s.load(hit),
                )

            world_traverse(
                origin,
                dirn,
                lambda: tmax,
                eps,
                on_world_body_o,
                stop=lambda: s.load(hit),
            )
        return s.load(hit)

    # ── 材质：BRDF / PDF / 采样（逐式复刻 SDK brdf.rs / pbr.rs）───────────────
    def ggx_d_scalar(nh, alpha):
        a2 = s.fmul(alpha, alpha)
        d = s.fadd(s.fmul(s.fmul(nh, nh), s.fsub(a2, ONE)), ONE)
        denom = maxf(s.fmul(s.fmul(s.c_f32(PI), d), d), s.c_f32(1.0e-8))
        return s.fdiv(a2, denom)

    def smith_g1_scalar(nx, alpha):
        a2 = s.fmul(alpha, alpha)
        c = clampf(nx, ZERO, ONE)
        inner = s.fadd(a2, s.fmul(s.fsub(ONE, a2), s.fmul(c, c)))
        den = maxf(s.fadd(c, s.sqrt(inner)), s.c_f32(1.0e-6))
        return s.fdiv(s.fmul(TWO, c), den)

    def brdf_lum(c):
        return s.fadd(
            s.fadd(
                s.fmul(s.c_f32(0.2126), s.comp(c, 0)),
                s.fmul(s.c_f32(0.7152), s.comp(c, 1)),
            ),
            s.fmul(s.c_f32(0.0722), s.comp(c, 2)),
        )

    def eval_brdf(mat, n, v, l, with_ao, diff_w=None, spec_w=None, lobe_only=None):
        alb = mat["basecolor"]
        m = clampf(mat["metallic"], ZERO, ONE)
        r = clampf(mat["roughness"], ZERO, ONE)
        ao = mat["ao"] if with_ao else ONE
        nl = s.dot(n, l)
        nv = s.dot(n, v)
        valid = and_(s.gt(nl, ZERO), s.gt(nv, ZERO))
        nl_s = s.select(valid, nl, ONE)
        nv_s = s.select(valid, nv, ONE)
        hvec = norm3(add3(v, l))
        nh = maxf(s.dot(n, hvec), ZERO)
        vh = clampf(s.dot(v, hvec), ZERO, ONE)
        alpha = maxf(s.fmul(r, r), s.c_f32(1.0e-3))
        d = ggx_d_scalar(nh, alpha)
        g = s.fmul(smith_g1_scalar(nv_s, alpha), smith_g1_scalar(nl_s, alpha))
        common = s.fdiv(
            s.fmul(d, g),
            maxf(s.fmul(s.fmul(s.c_f32(4.0), nv_s), nl_s), s.c_f32(1.0e-6)),
        )
        c5 = s.powf(s.fsub(ONE, vh), s.c_f32(5.0))
        f0s = []
        fs = []
        f0_vec = mat["f0"]
        for ch in range(3):
            # 与 `geom23_render::brdf::f0_of` 同值：F0 由 SDK 在打包时算好，内核只传参不重算。
            f0 = s.comp(f0_vec, ch)
            f0s.append(f0)
            fs.append(s.fadd(f0, s.fmul(s.fsub(ONE, f0), c5)))
        f_avg = s.fdiv(s.fadd(s.fadd(fs[0], fs[1]), fs[2]), s.c_f32(3.0))
        kd = s.fmul(s.fsub(ONE, f_avg), s.fsub(ONE, m))
        inv_pi = s.c_f32(1.0 / PI)
        # 清漆高光瓣：独立介电层（F0 = 0.04），粗糙度取 `clearcoatRoughness`，按 `clearcoat` 加权。
        cc_w = mat["clearcoat"]
        r_c = clampf(mat["clearcoat_rough"], s.c_f32(0.04), ONE)
        alpha_c = maxf(s.fmul(r_c, r_c), s.c_f32(1.0e-3))
        d_c = ggx_d_scalar(nh, alpha_c)
        g_c = s.fmul(smith_g1_scalar(nv_s, alpha_c), smith_g1_scalar(nl_s, alpha_c))
        common_c = s.fdiv(
            s.fmul(d_c, g_c),
            maxf(s.fmul(s.fmul(s.c_f32(4.0), nv_s), nl_s), s.c_f32(1.0e-6)),
        )
        f_coat = s.fadd(s.c_f32(0.04), s.fmul(s.c_f32(0.96), c5))
        coat_spec = s.fmul(s.fmul(cc_w, f_coat), common_c)
        # USD §10：灯带 `inputs:diffuse` / `inputs:specular` 两权重（0..1，默认 1.0）。
        # 漫反射瓣 f_d 乘 diffuse 权重、镜面瓣 f_s 乘 specular 权重。
        #
        # 两者是**互相独立**的两个输入，不是互补量化：以前没传权重时写 `spec_w = 1 - diff_w`，
        # 而 `diff_w` 默认 1 → 环境那一瓣的镜面权重恒为 0，金属面（`kd = (1-m) = 0`）在环境 NEE 下
        # 直接算成 0——立方体在 Vulkan 档整块纯黑就是这么来的（台账「两档主射线」那条的实测现场）。
        # 环境（Dome）的两权重目前还没有进 GPU 参数表，缺省都取 1，与 CPU `integrator.rs`
        # 吃 `scene.env_diff_w / env_spec_w` 的默认值一致。
        if diff_w is None:
            diff_w = mat.get("dome_diff_w", ONE)
        if spec_w is None:
            spec_w = mat.get("dome_spec_w", ONE)
        out = []
        for ch in range(3):
            alb_c = s.comp(alb, ch)
            f_d = s.fmul(s.fmul(s.fmul(kd, alb_c), inv_pi), ao)
            f_d = s.fmul(f_d, diff_w)
            f_s = s.fmul(s.fmul(fs[ch], common), spec_w)
            f_s = s.fadd(f_s, s.fmul(coat_spec, spec_w))
            # `lobe_only`：BSDF 采样选到哪一瓣就只带哪一瓣的权重（避免 `f_s·spec_w/pdf_diff`
            # 被镜面权重复计；NEE 处 `lobe_only=None` 两瓣都算，因那里本来就按整个 BRDF 求值）。
            val = s.fadd(f_d, f_s)
            if lobe_only == "diff":
                val = f_d
            elif lobe_only == "spec":
                val = f_s
            out.append(s.select(valid, val, ZERO))
        return s.vec3(out[0], out[1], out[2])

    def mat_split(mat):
        # 依据：`14` §九 条文6 / §25.3 分支概率固定一半一半；
        # 依据：`14` §25.4 透射界面不是第三种 BRDF 通道，走内核里的独立玻璃分支（不参与这里的分支）。
        return ZERO, HALF, HALF

    def ggx_pdf(n, v, l, alpha):
        hvec = norm3(add3(v, l))
        nh = maxf(s.dot(n, hvec), ZERO)
        nv = maxf(s.dot(n, v), s.c_f32(1.0e-4))
        g1 = smith_g1_scalar(nv, alpha)
        val = s.fdiv(s.fmul(ggx_d_scalar(nh, alpha), g1), s.fmul(s.c_f32(4.0), nv))
        return maxf(val, s.c_f32(1.0e-6))

    def cosine_pdf(nl):
        return s.fdiv(maxf(nl, ZERO), s.c_f32(PI))

    def pdf_bsdf(mat, n, v, l):
        p_trans, p_spec, p_diff = mat_split(mat)
        pd = s.fmul(p_diff, cosine_pdf(s.dot(n, l)))
        alpha = maxf(s.fmul(mat["roughness"], mat["roughness"]), s.c_f32(1.0e-3))
        ps = s.fmul(p_spec, ggx_pdf(n, v, l, alpha))
        return s.fadd(pd, ps)

    def sample_ggx(n, v, roughness, xi0, xi1):
        rc = clampf(roughness, ZERO, ONE)
        alpha = maxf(s.fmul(rc, rc), s.c_f32(1.0e-3))
        nv_raw = s.dot(n, v)
        nv = maxf(nv_raw, s.c_f32(1.0e-4))
        t, b = ortho_basis(n)
        v_local = s.vec3(s.dot(v, t), s.dot(v, b), nv)
        vh = norm3(
            s.vec3(
                s.fmul(alpha, s.comp(v_local, 0)),
                s.fmul(alpha, s.comp(v_local, 1)),
                s.comp(v_local, 2),
            )
        )
        lensq = s.fadd(
            s.fmul(s.comp(vh, 0), s.comp(vh, 0)),
            s.fmul(s.comp(vh, 1), s.comp(vh, 1)),
        )
        inv_len = s.fdiv(ONE, maxf(s.sqrt(lensq), s.c_f32(1.0e-6)))
        t1_raw = s.vec3(
            s.fmul(s.fneg(s.comp(vh, 1)), inv_len),
            s.fmul(s.comp(vh, 0), inv_len),
            ZERO,
        )
        t1 = s.select(s.gt(lensq, s.c_f32(1.0e-12)), t1_raw, s.vec3(ONE, ZERO, ZERO))
        t2 = cross3(vh, t1)
        r = s.sqrt(clampf(xi0, ZERO, ONE))
        phi = s.fmul(s.c_f32(TAU), xi1)
        p1 = s.fmul(r, cosf(phi))
        s_cap = s.fmul(HALF, s.fadd(ONE, s.comp(vh, 2)))
        p2 = s.fadd(
            s.fmul(
                s.fsub(ONE, s_cap),
                s.sqrt(maxf(s.fsub(ONE, s.fmul(p1, p1)), ZERO)),
            ),
            s.fmul(s_cap, s.fmul(r, sinf(phi))),
        )
        nh = add3(
            add3(scale3(t1, p1), scale3(t2, p2)),
            scale3(
                vh,
                s.sqrt(maxf(s.fsub(s.fsub(ONE, s.fmul(p1, p1)), s.fmul(p2, p2)), ZERO)),
            ),
        )
        h_local = norm3(
            s.vec3(
                s.fmul(alpha, s.comp(nh, 0)),
                s.fmul(alpha, s.comp(nh, 1)),
                maxf(s.comp(nh, 2), s.c_f32(1.0e-6)),
            )
        )
        hw = norm3(
            add3(
                add3(scale3(t, s.comp(h_local, 0)), scale3(b, s.comp(h_local, 1))),
                scale3(n, s.comp(h_local, 2)),
            )
        )
        l_dir = norm3(sub3(scale3(hw, s.fmul(TWO, s.dot(v, hw))), v))
        mirror = norm3(sub3(scale3(n, s.fmul(TWO, nv_raw)), v))
        return s.select(s.gt(nv_raw, s.c_f32(1.0e-4)), l_dir, mirror)

    def sample_cosine(n, xi0, xi1):
        t, b = ortho_basis(n)
        r = s.sqrt(clampf(xi0, ZERO, ONE))
        phi = s.fmul(s.c_f32(TAU), xi1)
        return norm3(
            add3(
                add3(scale3(t, s.fmul(r, cosf(phi))), scale3(b, s.fmul(r, sinf(phi)))),
                scale3(n, s.sqrt(maxf(s.fsub(ONE, xi0), ZERO))),
            )
        )

    def fresnel(f0, cos_t):
        c = clampf(s.fsub(ONE, cos_t), ZERO, ONE)
        return s.fadd(f0, s.fmul(s.fsub(ONE, f0), s.powf(c, s.c_f32(5.0))))

    # ── 灯光：采样 / pdf ─────────────────────────────────────────────────────
    def lamp_fields(lamp_idx):
        base = s.u_add(s.c_u32(LAMP_BASE), s.u_mul(lamp_idx, s.c_u32(LAMP_STRIDE)))
        ltype = s.to_u32(rd_at(base))
        center = s.vec3(
            rd_at(s.u_add(base, s.c_u32(L_CENTER))),
            rd_at(s.u_add(base, s.c_u32(L_CENTER + 1))),
            rd_at(s.u_add(base, s.c_u32(L_CENTER + 2))),
        )
        ldir = s.vec3(
            rd_at(s.u_add(base, s.c_u32(L_DIR))),
            rd_at(s.u_add(base, s.c_u32(L_DIR + 1))),
            rd_at(s.u_add(base, s.c_u32(L_DIR + 2))),
        )
        color = s.vec3(
            rd_at(s.u_add(base, s.c_u32(L_COLOR))),
            rd_at(s.u_add(base, s.c_u32(L_COLOR + 1))),
            rd_at(s.u_add(base, s.c_u32(L_COLOR + 2))),
        )
        par = rd_at(s.u_add(base, s.c_u32(L_PARAM)))
        par2 = rd_at(s.u_add(base, s.c_u32(L_PARAM2)))
        diff_w = rd_at(s.u_add(base, s.c_u32(L_DIFFUSE)))
        spec_w = rd_at(s.u_add(base, s.c_u32(L_SPECULAR)))
        return ltype, center, ldir, color, par, par2, diff_w, spec_w

    def sample_lamp(p, lamp_idx):
        ltype, center, ldir, color, par, par2, diff_w, spec_w = lamp_fields(lamp_idx)
        res = {
            "valid": s.var(bool_t, s.c_bool_false()),
            "dir": s.var(v3, s.vec3(ZERO, ZERO, ONE)),
            "pdf": s.var(f32, ONE),
            "rad": s.var(v3, splat3(ZERO)),
            "dist": s.var(f32, s.c_f32(1.0e30)),
            "delta": s.var(bool_t, s.c_bool_true()),
            "diff_w": s.var(f32, diff_w),
            "spec_w": s.var(f32, spec_w),
        }
        with s.if_(eq_u(ltype, s.c_u32(0))):
            t, b = ortho_basis(ldir)
            radius = par
            rho = s.sqrt(clampf(rand_f(), ZERO, ONE))
            phi = s.fmul(s.c_f32(TAU), rand_f())
            px = s.fmul(rho, cosf(phi))
            py = s.fmul(rho, sinf(phi))
            tan_r = s.fdiv(sinf(radius), maxf(cosf(radius), s.c_f32(1.0e-6)))
            dd = norm3(
                add3(
                    add3(ldir, scale3(t, s.fmul(px, tan_r))),
                    scale3(b, s.fmul(py, tan_r)),
                )
            )
            pdfv = s.fdiv(
                ONE,
                maxf(s.fmul(s.c_f32(TAU), s.fsub(ONE, cosf(radius))), s.c_f32(1.0e-9)),
            )
            s.store(res["dir"], dd)
            s.store(res["pdf"], pdfv)
            s.store(res["rad"], color)
            s.store(res["dist"], s.c_f32(float("inf")))
            s.store(res["delta"], s.c_bool_false())
            s.store(res["valid"], s.c_bool_true())
        with s.if_(eq_u(ltype, s.c_u32(1))):
            d = sub3(center, p)
            dist2 = s.dot(d, d)
            with s.if_(s.gt(dist2, s.c_f32(1.0e-8))):
                dist = s.sqrt(dist2)
                s.store(res["dir"], s.vdiv(d, dist))
                s.store(res["pdf"], ONE)
                s.store(res["rad"], s.vdiv(color, splat3(dist2)))
                s.store(res["dist"], dist)
                s.store(res["delta"], s.c_bool_true())
                s.store(res["valid"], s.c_bool_true())
        with s.if_(eq_u(ltype, s.c_u32(2))):
            d = sub3(center, p)
            dist2 = s.dot(d, d)
            with s.if_(s.gt(dist2, s.c_f32(1.0e-8))):
                dist = s.sqrt(dist2)
                dd = s.vdiv(d, dist)
                neg_dir = s.fneg(norm3(ldir))
                with s.if_(s.ge(s.dot(dd, neg_dir), par)):
                    s.store(res["dir"], dd)
                    s.store(res["pdf"], ONE)
                    s.store(res["rad"], s.vdiv(color, splat3(dist2)))
                    s.store(res["dist"], dist)
                    s.store(res["delta"], s.c_bool_true())
                    s.store(res["valid"], s.c_bool_true())
        with s.if_(eq_u(ltype, s.c_u32(3))):
            t, b = ortho_basis(ldir)
            hx = par
            hy = par2
            uu = s.fmul(s.fsub(rand_f(), HALF), s.fmul(TWO, hx))
            vv = s.fmul(s.fsub(rand_f(), HALF), s.fmul(TWO, hy))
            q = add3(add3(center, scale3(t, uu)), scale3(b, vv))
            d = sub3(q, p)
            dist2 = s.dot(d, d)
            with s.if_(s.gt(dist2, s.c_f32(1.0e-8))):
                dist = s.sqrt(dist2)
                dd = s.vdiv(d, dist)
                cos_l = maxf(s.dot(s.fneg(ldir), dd), ZERO)
                with s.if_(s.gt(cos_l, ZERO)):
                    area = s.fmul(s.c_f32(4.0), s.fmul(hx, hy))
                    pdfv = s.fdiv(dist2, s.fmul(area, cos_l))
                    s.store(res["dir"], dd)
                    s.store(res["pdf"], pdfv)
                    s.store(res["rad"], color)
                    s.store(res["dist"], dist)
                    s.store(res["delta"], s.c_bool_false())
                    s.store(res["valid"], s.c_bool_true())
        with s.if_(eq_u(ltype, s.c_u32(4))):
            # USD `CylinderLight`：侧面面积采样，与 CPU `light.rs` 同式——
            # 只在**可见弧段** `|φ| < φ_max = arccos(r/D)` 上取（`A = 2rφ_max·L`），
            # 法线取径向，`pdf = d²/(A·|cos_l|)`；于是 `∫pdf dω = A_vis/A = 1`。
            ax = norm3(ldir)
            dvec = sub3(p, center)
            dax = s.dot(dvec, ax)
            perp = sub3(dvec, scale3(ax, dax))
            perp2 = s.dot(perp, perp)
            cu = s.var(v3, s.vec3(ONE, ZERO, ZERO))
            with s.if_(s.gt(perp2, s.c_f32(1.0e-12))):
                s.store(cu, norm3(perp))
            with s.if_(not_(s.gt(perp2, s.c_f32(1.0e-12)))):
                ob_t, _ob_b = ortho_basis(ax)
                s.store(cu, ob_t)
            cw = norm3(cross3(ax, s.load(cu)))
            cphimax = acosf(
                clampf(
                    s.fdiv(par, maxf(s.sqrt(perp2), s.c_f32(1.0e-6))),
                    ZERO,
                    ONE,
                )
            )
            cphi = s.fmul(s.fsub(rand_f(), HALF), s.fmul(TWO, cphimax))
            crad = norm3(
                add3(scale3(s.load(cu), cosf(cphi)), scale3(cw, sinf(cphi)))
            )
            calong = s.fmul(s.fsub(rand_f(), HALF), par2)
            cq = add3(add3(center, scale3(ax, calong)), scale3(crad, par))
            cd = sub3(cq, p)
            cdist2 = s.dot(cd, cd)
            with s.if_(s.gt(cdist2, s.c_f32(1.0e-8))):
                cdist = s.sqrt(cdist2)
                cdd = s.vdiv(cd, cdist)
                ccos = maxf(s.dot(s.fneg(cdd), crad), ZERO)
                with s.if_(s.gt(ccos, ZERO)):
                    carea = s.fmul(s.fmul(s.c_f32(PI), par), par2)
                    cpdf = s.fdiv(cdist2, s.fmul(carea, ccos))
                    s.store(res["dir"], cdd)
                    s.store(res["pdf"], cpdf)
                    s.store(res["rad"], color)
                    s.store(res["dist"], cdist)
                    s.store(res["delta"], s.c_bool_false())
                    s.store(res["valid"], s.c_bool_true())
        return res

    def lamp_pdf(p, dirn, lamp_idx):
        ltype, center, ldir, _color, par, par2, _diff_w, _spec_w = lamp_fields(lamp_idx)
        out = s.var(f32, ZERO)
        with s.if_(eq_u(ltype, s.c_u32(0))):
            radius = par
            theta = acosf(clampf(s.dot(dirn, norm3(ldir)), s.c_f32(-1.0), ONE))
            with s.if_(s.lt(theta, radius)):
                pdfv = s.fdiv(
                    ONE,
                    maxf(s.fmul(s.c_f32(TAU), s.fsub(ONE, cosf(radius))), s.c_f32(1.0e-9)),
                )
                s.store(out, pdfv)
        with s.if_(eq_u(ltype, s.c_u32(3))):
            t, b = ortho_basis(ldir)
            hx = par
            hy = par2
            cos_l = s.dot(s.fneg(ldir), dirn)
            denom = s.dot(dirn, ldir)
            with s.if_(and_(s.gt(cos_l, ZERO), s.gt(s.fabs(denom), s.c_f32(1.0e-6)))):
                tt = s.fdiv(s.dot(sub3(center, p), ldir), denom)
                with s.if_(s.gt(tt, ZERO)):
                    q = add3(p, scale3(dirn, tt))
                    du = s.dot(sub3(q, center), t)
                    dv = s.dot(sub3(q, center), b)
                    with s.if_(and_(s.lt(s.fabs(du), hx), s.lt(s.fabs(dv), hy))):
                        area = s.fmul(s.c_f32(4.0), s.fmul(hx, hy))
                        s.store(out, s.fdiv(s.fmul(tt, tt), s.fmul(area, cos_l)))
        with s.if_(eq_u(ltype, s.c_u32(4))):
            # 柱面灯的反算式：射线与柱面求交取最近正根，`pdf = t²/(A·|cos_l|)`，
            # `A = 2r·arccos(r/D)·L`（只覆盖可见弧段，与 `sample_lamp` 同一口径）。
            ax = norm3(ldir)
            o = sub3(p, center)
            oax = s.dot(o, ax)
            operp = sub3(o, scale3(ax, oax))
            dax = s.dot(dirn, ax)
            dperp = sub3(dirn, scale3(ax, dax))
            aa = s.dot(dperp, dperp)
            with s.if_(s.gt(aa, s.c_f32(1.0e-12))):
                bb = s.fmul(TWO, s.dot(operp, dperp))
                cc = s.fsub(s.dot(operp, operp), s.fmul(par, par))
                disc = s.fsub(s.fmul(bb, bb), s.fmul(s.c_f32(4.0), s.fmul(aa, cc)))
                with s.if_(s.ge(disc, ZERO)):
                    sqd = s.sqrt(disc)
                    tt_best = s.var(f32, s.c_f32(1.0e30))
                    for sgn in (-1.0, 1.0):
                        cand = s.fdiv(
                            s.fadd(s.fneg(bb), s.fmul(s.c_f32(sgn), sqd)),
                            s.fmul(TWO, aa),
                        )
                        with s.if_(s.gt(cand, ZERO)):
                            with s.if_(
                                not_(
                                    s.gt(
                                        s.fabs(s.fadd(oax, s.fmul(cand, dax))),
                                        s.fmul(par2, HALF),
                                    )
                                )
                            ):
                                with s.if_(s.lt(cand, s.load(tt_best))):
                                    s.store(tt_best, cand)
                    with s.if_(s.lt(s.load(tt_best), s.c_f32(1.0e29))):
                        hitq = add3(p, scale3(dirn, s.load(tt_best)))
                        dq = sub3(hitq, center)
                        crad = norm3(sub3(dq, scale3(ax, s.dot(dq, ax))))
                        operp2 = s.dot(operp, operp)
                        # 采样弧段就是可见弧段：判据 `radial·o_perp > r`（等价 `|φ| < arccos(r/D)`），
                        # 面积 `A = 2rφ_max·L`，与 `sample_lamp` 同一口径。
                        cphimax = acosf(
                            clampf(
                                s.fdiv(par, maxf(s.sqrt(operp2), s.c_f32(1.0e-6))),
                                ZERO,
                                ONE,
                            )
                        )
                        ccos = maxf(s.dot(s.fneg(dirn), crad), ZERO)
                        with s.if_(
                            and_(s.gt(s.dot(crad, operp), par), s.gt(ccos, ZERO))
                        ):
                            carea = s.fmul(s.fmul(s.fmul(TWO, par), cphimax), par2)
                            s.store(
                                out,
                                s.fdiv(
                                    s.fmul(s.load(tt_best), s.load(tt_best)),
                                    s.fmul(carea, ccos),
                                ),
                            )
        return s.load(out)

    # ── 主流程 ────────────────────────────────────────────────────────────────
    w_u = s.to_u32(rd(P_W))
    h_u = s.to_u32(rd(P_H))
    total = s.u_mul(w_u, h_u)
    if target == "vulkan":
        # 分批派发的批起始像素号（单批时主机写 0）；见上面 `pix_local` 的说明。
        pix = s.u_add(s.to_u32(rd(P_PIX_BASE)), pix_local)
    if target == "gles":
        # GLES 片元的线性像素序号：`y*W + x`（`gl_FragCoord` 是窗口坐标，`.x` 列 `.y` 行，
        # 像素中心已在 `.5`，取整即列/行号）。
        # 旧实现只取 `.x`，`y_u = pix / W` 恒为 0 ⇒ 整幅图都追同一条射线，出图是常数色
        # （`probe_three_kinds` 的 `[gles hist] distinct=3` 就是这条）。
        pix = s.u_add(
            s.u_mul(s.to_u32(s.comp(s.load(frag_coord), 1)), w_u),
            s.to_u32(s.comp(s.load(frag_coord), 0)),
        )

    with s.if_(s.u_ult(pix, total)):
        x_u = s.u_mod(pix, w_u)
        y_u = s.u_div(pix, w_u)
        # 每轮每像素样本数：与 CPU 档同一个 `spp` 参数；GPU 内核在像素内循环追 spp 条路径取均值。
        spp_u = u32_param(P_SPP, 1)
        sum_rgb = s.var(v3, splat3(ZERO))
        rgb = s.var(v3, splat3(ZERO))
        sample_i = s.var(u32, s.c_u32(0))
        with s.loop() as sample_lp:
            sample_lp.until(s.u_ge(s.load(sample_i), spp_u))
            # 种子 = 像素 + 轮数种子 + 样本序号；spp=1 时与旧单样本种子逐位相同。
            s.store(
                seed_h,
                mix_u(
                    mix_u(
                        s.u_mul(pix, s.c_u32(0x9E3779B9)),
                        s.u_mul(s.to_u32(rd(P_SEED)), s.c_u32(0x85EBCA6B)),
                    ),
                    s.u_mul(s.load(sample_i), s.c_u32(0x27D4EB2F)),
                ),
            )
            s.store(rng_ctr, s.c_u32(0))

            # 相机射线：inv_vp 反变换近/远点 + 像素抖动 + DOF。
            jx = rand_f()
            jy = rand_f()
            uu = s.fdiv(s.fadd(s.to_f32(x_u), jx), rd(P_W))
            vv = s.fdiv(s.fadd(s.to_f32(y_u), jy), rd(P_H))
            ndc_x = s.fsub(s.fmul(uu, TWO), ONE)
            ndc_y = s.fsub(ONE, s.fmul(vv, TWO))

            def unproject(z):
                p0 = ndc_x
                p1 = ndc_y
                acc = scale3(rd3(P_INV_VP), p0)
                acc = add3(acc, scale3(rd3(P_INV_VP + 4), p1))
                acc = add3(acc, scale3(rd3(P_INV_VP + 8), z))
                acc = add3(acc, scale3(rd3(P_INV_VP + 12), ONE))
                ws = s.fmul(rd(P_INV_VP + 3), p0)
                ws = s.fadd(ws, s.fmul(rd(P_INV_VP + 7), p1))
                ws = s.fadd(ws, s.fmul(rd(P_INV_VP + 11), z))
                ws = s.fadd(ws, s.fmul(rd(P_INV_VP + 15), ONE))
                return s.vdiv(acc, ws)

            near = unproject(ONE)
            far_pt = unproject(ZERO)
            cam_dir = norm3(sub3(far_pt, near))
            origin = s.var(v3, near)
            direction = s.var(v3, cam_dir)
            with s.if_(s.gt(rd(P_APERTURE), ZERO)):
                bt, bb = ortho_basis(cam_dir)
                rho = s.sqrt(clampf(rand_f(), ZERO, ONE))
                phi = s.fmul(s.c_f32(TAU), rand_f())
                lens = add3(
                    scale3(bt, s.fmul(rho, cosf(phi))),
                    scale3(bb, s.fmul(rho, sinf(phi))),
                )
                lens = scale3(lens, rd(P_APERTURE))
                focus = add3(near, scale3(cam_dir, rd(P_FOCUS_DIST)))
                o = add3(near, lens)
                s.store(origin, o)
                s.store(direction, norm3(sub3(focus, o)))

            eps = rd(P_EPS)
            far = rd(P_FAR)
            radiance = s.var(v3, splat3(ZERO))
            direct_acc = s.var(v3, splat3(ZERO))
            indirect_acc = s.var(v3, splat3(ZERO))
            throughput = s.var(v3, splat3(ONE))
            cur_o = s.var(v3, s.load(origin))
            cur_d = s.var(v3, s.load(direction))
            depth = s.var(u32, s.c_u32(0))
            n_diff = s.var(u32, s.c_u32(0))
            n_spec = s.var(u32, s.c_u32(0))
            done = s.var(bool_t, s.c_bool_false())
            hit_any = s.var(bool_t, s.c_bool_false())
            first_once = s.var(bool_t, s.c_bool_true())
            first_depth = s.var(f32, ZERO)
            first_n = s.var(v3, s.vec3(ZERO, ZERO, ONE))
            first_base = s.var(v3, splat3(ZERO))

            with s.loop() as lp:
                lp.until(s.load(done))
                inter = intersect(s.load(cur_o), s.load(cur_d))
                kind = s.load(inter["kind"])

                # ① 未命中 → 环境背景。
                with s.if_(eq_u(kind, s.c_u32(0))):
                    env_v = sky_radiance(s.load(cur_d))
                    add_r = mul3(s.load(throughput), env_v)
                    s.store(radiance, add3(s.load(radiance), add_r))
                    with s.if_(eq_u(s.load(depth), s.c_u32(0))):
                        s.store(direct_acc, add3(s.load(direct_acc), add_r))
                    with s.if_(not_(eq_u(s.load(depth), s.c_u32(0)))):
                        s.store(indirect_acc, add3(s.load(indirect_acc), add_r))
                    s.store(done, s.c_bool_true())

                # ② 命中：解析命中属性。
                with s.if_(not_(eq_u(kind, s.c_u32(0)))):
                    p = s.var(v3, add3(s.load(cur_o), scale3(s.load(cur_d), s.load(inter["t"]))))
                    sn = s.var(v3, s.vec3(ZERO, ZERO, ONE))
                    tang = s.var(v3, s.vec3(ONE, ZERO, ZERO))
                    bitang = s.var(v3, s.vec3(ZERO, ONE, ZERO))
                    uvx = s.var(f32, ZERO)
                    uvy = s.var(f32, ZERO)
                    basecolor = s.var(v3, splat3(ZERO))
                    metallic = s.var(f32, ZERO)
                    roughness = s.var(f32, s.c_f32(0.5))
                    ior_v = s.var(f32, ONE)
                    transmit_v = s.var(f32, ZERO)
                    texkind = s.var(f32, s.c_f32(-1.0))
                    f0_v = s.var(v3, splat3(ZERO))
                    front_v = s.var(bool_t, s.c_bool_true())
                    ao_v = s.var(f32, ONE)
                    tnorm = s.var(v3, s.vec3(ZERO, ZERO, ONE))
                    emissive_v = s.var(v3, splat3(ZERO))
                    clearcoat_v = s.var(f32, ZERO)
                    clearcoat_r_v = s.var(f32, s.c_f32(0.04))
                    opacity_v = s.var(f32, ONE)
                    opacity_thr_v = s.var(f32, ZERO)

                    with s.if_(eq_u(kind, s.c_u32(1))):
                        s.store(sn, s.vec3(ZERO, ZERO, ONE))
                        s.store(tang, s.vec3(ONE, ZERO, ZERO))
                        s.store(bitang, s.vec3(ZERO, ONE, ZERO))
                        s.store(uvx, s.comp(s.load(p), 0))
                        s.store(uvy, s.comp(s.load(p), 1))
                        s.store(basecolor, rd3(P_GROUND_BASECOLOR))
                        s.store(metallic, rd(P_GROUND_METALLIC))
                        s.store(roughness, clampf(rd(P_GROUND_ROUGHNESS), s.c_f32(0.04), ONE))
                        s.store(ior_v, ONE)
                        s.store(transmit_v, ZERO)
                        s.store(texkind, s.c_f32(-1.0))
                        # 地面 ior=1 ⇒ f0_from_ior=0；工作流 = metallic 混合：F0 = 基色 × metallic（与 f0_of 同式）。
                        s.store(
                            f0_v,
                            scale3(rd3(P_GROUND_BASECOLOR), rd(P_GROUND_METALLIC)),
                        )
                        s.store(front_v, s.c_bool_true())

                    with s.if_(eq_u(kind, s.c_u32(2))):
                        prim_u = s.load(inter["prim"])
                        base = s.u_add(
                            s.c_u32(SPHERE_BASE), s.u_mul(prim_u, s.c_u32(SPHERE_STRIDE))
                        )
                        center = s.vec3(
                            rd_at(s.u_add(base, s.c_u32(S_CENTER))),
                            rd_at(s.u_add(base, s.c_u32(S_CENTER + 1))),
                            rd_at(s.u_add(base, s.c_u32(S_CENTER + 2))),
                        )
                        outward = norm3(sub3(s.load(p), center))
                        s.store(sn, outward)
                        s.store(front_v, s.lt(s.dot(outward, s.load(cur_d)), ZERO))
                        uu_s = clampf(
                            s.fadd(
                                s.fdiv(
                                    atan2f(s.comp(outward, 0), s.comp(outward, 2)),
                                    s.c_f32(TAU),
                                ),
                                HALF,
                            ),
                            ZERO,
                            ONE,
                        )
                        vv_s = s.fdiv(
                            acosf(clampf(s.comp(outward, 1), s.c_f32(-1.0), ONE)),
                            s.c_f32(PI),
                        )
                        s.store(uvx, uu_s)
                        s.store(uvy, clampf(vv_s, ZERO, ONE))
                        t_raw = cross3(s.vec3(ZERO, ONE, ZERO), outward)
                        t_len2 = s.dot(t_raw, t_raw)
                        t_fb, b_fb = ortho_basis(outward)
                        t_use = norm3(t_raw)
                        b_use = norm3(cross3(t_use, outward))
                        t_good = s.gt(t_len2, s.c_f32(1.0e-8))
                        s.store(tang, s.select(t_good, t_use, t_fb))
                        s.store(bitang, s.select(t_good, b_use, b_fb))
                        s.store(
                            basecolor,
                            s.vec3(
                                rd_at(s.u_add(base, s.c_u32(S_BASECOLOR))),
                                rd_at(s.u_add(base, s.c_u32(S_BASECOLOR + 1))),
                                rd_at(s.u_add(base, s.c_u32(S_BASECOLOR + 2))),
                            ),
                        )
                        s.store(
                            metallic,
                            clampf(rd_at(s.u_add(base, s.c_u32(S_METALLIC))), ZERO, ONE),
                        )
                        s.store(
                            roughness,
                            clampf(rd_at(s.u_add(base, s.c_u32(S_ROUGHNESS))), s.c_f32(0.04), ONE),
                        )
                        s.store(ior_v, maxf(rd_at(s.u_add(base, s.c_u32(S_IOR))), ONE))
                        s.store(
                            transmit_v,
                            clampf(rd_at(s.u_add(base, s.c_u32(S_TRANSMIT))), ZERO, ONE),
                        )
                        s.store(texkind, rd_at(s.u_add(base, s.c_u32(S_TEXKIND))))
                        s.store(
                            f0_v,
                            s.vec3(
                                rd_at(s.u_add(base, s.c_u32(S_F0))),
                                rd_at(s.u_add(base, s.c_u32(S_F0 + 1))),
                                rd_at(s.u_add(base, s.c_u32(S_F0 + 2))),
                            ),
                        )
                        # 纯数值材质的附加通道（无贴图时生效；有贴图时由 sample_textures 覆盖）。
                        s.store(
                            emissive_v,
                            s.vec3(
                                rd_at(s.u_add(base, s.c_u32(S_EXTRAS))),
                                rd_at(s.u_add(base, s.c_u32(S_EXTRAS + 1))),
                                rd_at(s.u_add(base, s.c_u32(S_EXTRAS + 2))),
                            ),
                        )
                        s.store(clearcoat_v, clampf(rd_at(s.u_add(base, s.c_u32(S_EXTRAS + 3))), ZERO, ONE))
                        s.store(
                            clearcoat_r_v,
                            clampf(rd_at(s.u_add(base, s.c_u32(S_EXTRAS + 4))), s.c_f32(0.04), ONE),
                        )
                        s.store(ao_v, clampf(rd_at(s.u_add(base, s.c_u32(S_EXTRAS + 5))), ZERO, ONE))
                        s.store(opacity_v, clampf(rd_at(s.u_add(base, s.c_u32(S_EXTRAS + 6))), ZERO, ONE))
                        s.store(opacity_thr_v, clampf(rd_at(s.u_add(base, s.c_u32(S_EXTRAS + 7))), ZERO, ONE))

                    # ③ 命中三角网格体：法线 / UV 从几何表按命中三角的三个顶点取（局部空间，
                    #    法线再用体记录的法线矩阵转到世界）；材质取体记录（整只网格体一份材质）。
                    with s.if_(eq_u(kind, s.c_u32(3))):
                        bd = s.u_add(
                            s.c_u32(BODY_BASE),
                            s.u_mul(s.load(inter["prim"]), s.c_u32(BODY_STRIDE)),
                        )
                        vb = s.to_u32(s.comp(geo4(s.u_add(s.to_u32(rd_at(s.c_u32(P_BODY_GEO_BASE))), s.u_mul(s.load(inter["prim"]), s.c_u32(BD_GEOM_HEAD)))), 0))
                        uu_b = s.load(inter["bu"])
                        vv_b = s.load(inter["bv"])
                        # 重心坐标 (1-u-v, u, v) 三顶点插值。
                        w0 = s.fsub(ONE, s.fadd(uu_b, vv_b))
                        vw = (w0, uu_b, vv_b)
                        vkeys = ("v0", "v1", "v2")
                        # 法线：每顶点取 (nx,ny,nz,v) 那半只 vec4（顶点记录 +4）。
                        n_parts = []
                        uv_parts = []
                        for k in (0, 1, 2):
                            vi = s.load(inter[vkeys[k]])
                            pa = geo4(s.u_add(vb, s.u_mul(vi, s.c_u32(GEO_V))))
                            pb = geo4(s.u_add(vb, s.u_add(s.u_mul(vi, s.c_u32(GEO_V)), s.c_u32(4))))
                            n_parts.append(
                                scale3(
                                    s.vec3(s.comp(pb, 0), s.comp(pb, 1), s.comp(pb, 2)),
                                    vw[k],
                                )
                            )
                            # UV：顶点记录前半只 vec4 的 .w 是 u、后半只的 .w 是 v。
                            uv_parts.append((s.comp(pa, 3), s.comp(pb, 3)))
                        n_loc = add3(add3(n_parts[0], n_parts[1]), n_parts[2])
                        # 局部法线 → 世界：法线矩阵 = 逆模型 3×3 的转置（内核现算，不占体记录槽位）。
                        ir0 = rd4p(s.u_add(bd, s.c_u32(BD_INV)))
                        ir1 = rd4p(s.u_add(bd, s.c_u32(BD_INV + 4)))
                        ir2 = rd4p(s.u_add(bd, s.c_u32(BD_INV + 8)))
                        nr0 = s.vec4(s.comp(ir0, 0), s.comp(ir1, 0), s.comp(ir2, 0), ZERO)
                        nr1 = s.vec4(s.comp(ir0, 1), s.comp(ir1, 1), s.comp(ir2, 1), ZERO)
                        nr2 = s.vec4(s.comp(ir0, 2), s.comp(ir1, 2), s.comp(ir2, 2), ZERO)
                        n_tri = norm3(
                            s.vec3(
                                s.dot(
                                    s.vec3(s.comp(nr0, 0), s.comp(nr0, 1), s.comp(nr0, 2)),
                                    n_loc,
                                ),
                                s.dot(
                                    s.vec3(s.comp(nr1, 0), s.comp(nr1, 1), s.comp(nr1, 2)),
                                    n_loc,
                                ),
                                s.dot(
                                    s.vec3(s.comp(nr2, 0), s.comp(nr2, 1), s.comp(nr2, 2)),
                                    n_loc,
                                ),
                            )
                        )
                        s.store(sn, n_tri)
                        # 正面判定：法线与射线同向即背面（与 CPU `Hit.front` 同口径）。
                        s.store(front_v, s.lt(s.dot(n_tri, s.load(cur_d)), ZERO))
                        t_raw = cross3(s.vec3(ZERO, ONE, ZERO), n_tri)
                        t_len2 = s.dot(t_raw, t_raw)
                        t_fb, b_fb = ortho_basis(n_tri)
                        t_use = norm3(t_raw)
                        b_use = norm3(cross3(t_use, n_tri))
                        t_good = s.gt(t_len2, s.c_f32(1.0e-8))
                        s.store(tang, s.select(t_good, t_use, t_fb))
                        s.store(bitang, s.select(t_good, b_use, b_fb))
                        s.store(uvx, uu_b)
                        s.store(uvy, vv_b)
                        # UV 按同一组重心坐标插值（`ua·w0 + ub·u + uc·v`，与 CPU
                        # `Triangle::intersect` 填 `Hit::u/v` 之后的那一式同源）。
                        for k in (0, 1):
                            acc = ZERO
                            for j in (0, 1, 2):
                                acc = s.fadd(acc, s.fmul(uv_parts[j][k], vw[j]))
                            if k == 0:
                                s.store(uvx, acc)
                            else:
                                s.store(uvy, acc)
                        s.store(
                            basecolor,
                            s.vec3(
                                rd_at(s.u_add(bd, s.c_u32(BD_BASECOLOR))),
                                rd_at(s.u_add(bd, s.c_u32(BD_BASECOLOR + 1))),
                                rd_at(s.u_add(bd, s.c_u32(BD_BASECOLOR + 2))),
                            ),
                        )
                        s.store(
                            metallic,
                            clampf(rd_at(s.u_add(bd, s.c_u32(BD_METALLIC))), ZERO, ONE),
                        )
                        s.store(
                            roughness,
                            clampf(rd_at(s.u_add(bd, s.c_u32(BD_ROUGHNESS))), s.c_f32(0.04), ONE),
                        )
                        s.store(ior_v, maxf(rd_at(s.u_add(bd, s.c_u32(BD_IOR))), ONE))
                        s.store(
                            transmit_v,
                            clampf(rd_at(s.u_add(bd, s.c_u32(BD_TRANSMIT))), ZERO, ONE),
                        )
                        s.store(texkind, rd_at(s.u_add(bd, s.c_u32(BD_TEXKIND))))
                        s.store(
                            f0_v,
                            s.vec3(
                                rd_at(s.u_add(bd, s.c_u32(BD_F0))),
                                rd_at(s.u_add(bd, s.c_u32(BD_F0 + 1))),
                                rd_at(s.u_add(bd, s.c_u32(BD_F0 + 2))),
                            ),
                        )
                        exi = s.var(f32, rd_at(s.u_add(bd, s.c_u32(BD_EXTRAS_IDX))))
                        with s.if_(s.ge(s.load(exi), ZERO)):
                            eb = s.u_add(
                                s.c_u32(EXTRA_BASE),
                                s.u_mul(s.to_u32(s.load(exi)), s.c_u32(EXTRA_STRIDE)),
                            )
                            s.store(
                                emissive_v,
                                s.vec3(
                                    rd_at(s.u_add(eb, s.c_u32(0))),
                                    rd_at(s.u_add(eb, s.c_u32(1))),
                                    rd_at(s.u_add(eb, s.c_u32(2))),
                                ),
                            )
                            s.store(clearcoat_v, clampf(rd_at(s.u_add(eb, s.c_u32(3))), ZERO, ONE))
                            s.store(
                                clearcoat_r_v,
                                clampf(rd_at(s.u_add(eb, s.c_u32(4))), s.c_f32(0.04), ONE),
                            )
                            s.store(ao_v, clampf(rd_at(s.u_add(eb, s.c_u32(5))), ZERO, ONE))
                            s.store(opacity_v, clampf(rd_at(s.u_add(eb, s.c_u32(6))), ZERO, ONE))
                            s.store(opacity_thr_v, clampf(rd_at(s.u_add(eb, s.c_u32(7))), ZERO, ONE))

                    with s.if_(s.ge(s.load(texkind), ZERO)):
                        ts = sample_textures(
                            s.to_u32(s.load(texkind)), s.load(uvx), s.load(uvy)
                        )
                        s.store(basecolor, ts["basecolor"])
                        s.store(metallic, ts["metallic"])
                        s.store(roughness, ts["roughness"])
                        s.store(ao_v, ts["ao"])
                        s.store(tnorm, ts["normal"])
                        s.store(emissive_v, ts["emissive"])
                        s.store(clearcoat_v, ts["clearcoat"])
                        s.store(clearcoat_r_v, ts["clearcoat_rough"])
                        s.store(opacity_v, ts["opacity"])
                        s.store(opacity_thr_v, ts["opacity_threshold"])

                    n_sh = s.var(v3, s.load(sn))
                    with s.if_(
                        and_(s.gt(rd(P_SMOOTH_NORMAL), HALF), s.ge(s.load(texkind), ZERO))
                    ):
                        tn = norm3(s.load(tnorm))
                        pert = norm3(
                            add3(
                                add3(
                                    scale3(s.load(tang), s.comp(tn, 0)),
                                    scale3(s.load(bitang), s.comp(tn, 1)),
                                ),
                                scale3(s.load(sn), s.comp(tn, 2)),
                            )
                        )
                        # 朝向修正必须走 OpSelect：写成 `if (...) pert = -pert` 会让取反结果只在
                        # 分支内定义、分支外使用，SPIR-V 里是未定义 SSA 值，GLSL ES 转译后就是
                        # 一个未初始化的局部变量（着色法线恒 0 → N·L 恒 0 → 直射光全灭）。
                        pert = s.select(
                            s.lt(s.dot(pert, s.load(sn)), ZERO), neg3(pert), pert
                        )
                        s.store(n_sh, pert)
                    with s.if_(s.lt(s.dot(s.load(n_sh), s.load(sn)), ZERO)):
                        s.store(n_sh, neg3(s.load(n_sh)))
                    with s.if_(and_(not_(s.load(front_v)), s.gt(rd(P_TWO_SIDED), HALF))):
                        s.store(n_sh, neg3(s.load(n_sh)))

                    with s.if_(s.load(first_once)):
                        s.store(hit_any, s.c_bool_true())
                        s.store(first_depth, s.load(inter["t"]))
                        s.store(first_n, s.load(n_sh))
                        s.store(first_base, s.load(basecolor))
                        s.store(first_once, s.c_bool_false())

                    mat = {
                        "basecolor": s.load(basecolor),
                        "metallic": s.load(metallic),
                        "roughness": s.load(roughness),
                        "ao": s.load(ao_v),
                        "transmit": s.load(transmit_v),
                        "ior": s.load(ior_v),
                        "f0": s.load(f0_v),
                        "emissive": s.load(emissive_v),
                        "clearcoat": s.load(clearcoat_v),
                        "clearcoat_rough": s.load(clearcoat_r_v),
                        "opacity": s.load(opacity_v),
                        "opacity_threshold": s.load(opacity_thr_v),
                    }
                    vdir = neg3(s.load(cur_d))
                    nval = s.load(n_sh)
                    pval = s.load(p)
                    has_lamps = s.gt(rd(P_LAMP_COUNT), HALF)

                    # 自发光（USD emissiveColor × emissiveStrength）：直接加到辐亮度。
                    with s.if_(s.gt(brdf_lum(mat["emissive"]), ZERO)):
                        s.store(
                            radiance,
                            add3(
                                s.load(radiance),
                                mul3(s.load(throughput), mat["emissive"]),
                            ),
                        )

                    # USD `inputs:opacity`（`opacityThreshold` 先折算）：随机透明，未通过则直穿。
                    alpha_v = s.var(f32, mat["opacity"])
                    with s.if_(s.gt(mat["opacity_threshold"], ZERO)):
                        s.store(
                            alpha_v,
                            s.select(
                                s.lt(mat["opacity"], mat["opacity_threshold"]),
                                ZERO,
                                ONE,
                            ),
                        )
                    transparent_v = s.var(bool_t, s.c_bool_false())
                    with s.if_(s.lt(s.load(alpha_v), ONE)):
                        rv_t = rand_f()
                        s.store(
                            transparent_v,
                            or_(
                                not_(s.gt(s.load(alpha_v), ZERO)),
                                s.ge(rv_t, s.load(alpha_v)),
                            ),
                        )

                    # ── NEE：显式灯采样 + MIS ────────────────────────────────
                    # 依据：`14` §25.4 透射界面本侧无漫反射、镜面 delta 采不到灯 → 玻璃不做灯 NEE。
                    with s.if_(
                        and_(
                            and_(
                                and_(s.gt(rd(P_NEE), HALF), has_lamps),
                                not_(s.gt(s.load(transmit_v), ZERO)),
                            ),
                            not_(s.load(transparent_v)),
                        )
                    ):
                        n_ls = u32_param(P_LIGHT_SAMPLES, 1)
                        nl_lamps = rd(P_LAMP_COUNT)
                        lsi = s.var(u32, s.c_u32(0))
                        with s.loop() as lpl:
                            lpl.until(s.u_ge(s.load(lsi), n_ls))
                            pick = minf(s.fmul(rand_f(), nl_lamps), s.fsub(nl_lamps, ONE))
                            pick_u = s.to_u32(maxf(pick, ZERO))
                            ls = sample_lamp(pval, pick_u)
                            with s.if_(s.load(ls["valid"])):
                                nl_light = s.dot(nval, s.load(ls["dir"]))
                                with s.if_(s.gt(nl_light, ZERO)):
                                    taps = u32_param(P_SHADOW_TAPS, 1)
                                    vis_hits = s.var(f32, ZERO)
                                    ki = s.var(u32, s.c_u32(0))
                                    with s.loop() as lpt:
                                        lpt.until(s.u_ge(s.load(ki), taps))
                                        tdir = s.var(v3, s.load(ls["dir"]))
                                        with s.if_(not_(s.load(ls["delta"]))):
                                            bt, bb = ortho_basis(s.load(ls["dir"]))
                                            j0 = s.fmul(s.fsub(rand_f(), HALF), s.c_f32(0.01))
                                            j1 = s.fmul(s.fsub(rand_f(), HALF), s.c_f32(0.01))
                                            s.store(
                                                tdir,
                                                norm3(
                                                    add3(
                                                        add3(s.load(ls["dir"]), scale3(bt, j0)),
                                                        scale3(bb, j1),
                                                    )
                                                ),
                                            )
                                        dist_l = s.load(ls["dist"])
                                        tmax = s.select(
                                            s.lt(dist_l, s.c_f32(1.0e30)),
                                            s.fsub(dist_l, s.c_f32(1.0e-3)),
                                            s.c_f32(1.0e4),
                                        )
                                        with s.if_(s.gt(tmax, ZERO)):
                                            so = add3(pval, scale3(s.load(tdir), s.c_f32(1.0e-4)))
                                            occ_s = occluded(so, s.load(tdir), tmax)
                                            with s.if_(not_(occ_s)):
                                                s.store(vis_hits, s.fadd(s.load(vis_hits), ONE))
                                        s.store(ki, s.u_add(s.load(ki), s.c_u32(1)))
                                    vis = s.fdiv(s.load(vis_hits), s.to_f32(taps))
                                    with s.if_(s.gt(vis, ZERO)):
                                        # USD §10：灯带 `inputs:diffuse` / `inputs:specular`——NEE 按灯的两权重
                                        # 分别压漫反射瓣与镜面瓣（与光栅 `GpuLight.diffuse_specular` 同口径）。
                                        ldiff = clampf(s.load(ls["diff_w"]), ZERO, ONE)
                                        lspec = clampf(s.load(ls["spec_w"]), ZERO, ONE)
                                        fdir = eval_brdf(
                                            mat,
                                            nval,
                                            vdir,
                                            s.load(ls["dir"]),
                                            False,
                                            ldiff,
                                            lspec,
                                        )
                                        light_pdf = maxf(
                                            s.fdiv(s.load(ls["pdf"]), nl_lamps),
                                            s.c_f32(1.0e-9),
                                        )
                                        bpdf = pdf_bsdf(mat, nval, vdir, s.load(ls["dir"]))
                                        # MIS 三路同一分母（与 CPU `strategy_pdfs` 同式）：灯策略的分母
                                        # 里也要有环境那一路，否则三路权重之和 > 1。
                                        env_p = s.var(f32, ZERO)
                                        with s.if_(s.gt(rd(P_ENV_ON), HALF)):
                                            with s.if_(s.gt(nl_light, ZERO)):
                                                s.store(env_p, cosine_pdf(nl_light))
                                        wv = s.var(f32, ONE)
                                        with s.if_(
                                            and_(s.gt(rd(P_MIS), HALF), not_(s.load(ls["delta"])))
                                        ):
                                            sag = s.fadd(s.fadd(light_pdf, s.load(env_p)), bpdf)
                                            s.store(
                                                wv,
                                                s.select(
                                                    s.gt(sag, ZERO),
                                                    s.fdiv(light_pdf, maxf(sag, s.c_f32(1.0e-9))),
                                                    ZERO,
                                                ),
                                            )
                                        kfac = s.fdiv(
                                            s.fmul(s.fmul(s.load(wv), vis), nl_light),
                                            s.fmul(light_pdf, s.to_f32(n_ls)),
                                        )
                                        add_direct = scale3(mul3(fdir, s.load(ls["rad"])), kfac)
                                        add_rad = mul3(add_direct, s.load(throughput))
                                        s.store(radiance, add3(s.load(radiance), add_rad))
                                        with s.if_(eq_u(s.load(depth), s.c_u32(0))):
                                            s.store(direct_acc, add3(s.load(direct_acc), add_rad))
                                        with s.if_(not_(eq_u(s.load(depth), s.c_u32(0)))):
                                            s.store(
                                                indirect_acc, add3(s.load(indirect_acc), add_rad)
                                            )
                            s.store(lsi, s.u_add(s.load(lsi), s.c_u32(1)))

                    # ── 环境 NEE（余弦半球采样 + MIS）────────────────────────
                    # 依据：`14` §25.4 玻璃的环境项通过反射/折射两支命中天空得到，不做余弦半球 NEE。
                    with s.if_(
                        and_(
                            and_(
                                and_(s.gt(rd(P_NEE), HALF), s.gt(rd(P_ENV_ON), HALF)),
                                not_(s.gt(s.load(transmit_v), ZERO)),
                            ),
                            not_(s.load(transparent_v)),
                        )
                    ):
                        xi0 = rand_f()
                        xi1 = rand_f()
                        edir = sample_cosine(nval, xi0, xi1)
                        nl_env = s.dot(nval, edir)
                        with s.if_(s.gt(nl_env, ZERO)):
                            eo = add3(pval, scale3(nval, s.c_f32(1.0e-4)))
                            occ_e = occluded(eo, edir, far)
                            with s.if_(not_(occ_e)):
                                le = sky_radiance(edir)
                                fenv = eval_brdf(mat, nval, vdir, edir, True)
                                env_pdf = maxf(s.fdiv(nl_env, s.c_f32(PI)), s.c_f32(1.0e-6))
                                bpdf = pdf_bsdf(mat, nval, vdir, edir)
                                # MIS 三路同一分母：环境策略的分母里也要有灯那一路（均匀选灯的边际密度）。
                                lamp_p = s.var(f32, ZERO)
                                with s.if_(has_lamps):
                                    cnt_e = s.to_u32(rd(P_LAMP_COUNT))
                                    ei = s.var(u32, s.c_u32(0))
                                    esum = s.var(f32, ZERO)
                                    with s.loop() as lpe:
                                        lpe.until(s.u_ge(s.load(ei), cnt_e))
                                        s.store(
                                            esum,
                                            s.fadd(
                                                s.load(esum),
                                                lamp_pdf(pval, edir, s.load(ei)),
                                            ),
                                        )
                                        s.store(ei, s.u_add(s.load(ei), s.c_u32(1)))
                                    s.store(lamp_p, s.fdiv(s.load(esum), rd(P_LAMP_COUNT)))
                                w_env = s.var(f32, ONE)
                                with s.if_(s.gt(rd(P_MIS), HALF)):
                                    sag = s.fadd(s.fadd(env_pdf, s.load(lamp_p)), bpdf)
                                    s.store(
                                        w_env,
                                        s.select(
                                            s.gt(sag, ZERO),
                                            s.fdiv(env_pdf, maxf(sag, s.c_f32(1.0e-9))),
                                            ZERO,
                                        ),
                                    )
                                kfac = minf(
                                    s.fdiv(
                                        s.fmul(s.load(w_env), nl_env),
                                        maxf(env_pdf, s.c_f32(1.0e-4)),
                                    ),
                                    s.c_f32(1000.0),
                                )
                                add_env = scale3(mul3(fenv, le), kfac)
                                add_rad = mul3(add_env, s.load(throughput))
                                s.store(radiance, add3(s.load(radiance), add_rad))
                                with s.if_(eq_u(s.load(depth), s.c_u32(0))):
                                    s.store(direct_acc, add3(s.load(direct_acc), add_rad))
                                with s.if_(not_(eq_u(s.load(depth), s.c_u32(0)))):
                                    s.store(indirect_acc, add3(s.load(indirect_acc), add_rad))

                    # ── 调试视图：首批命中可提前收尾 ─────────────────────────
                    with s.if_(and_(eq_u(s.load(depth), s.c_u32(0)), not_(s.load(transparent_v)))):
                        shade_u = s.to_u32(rd(P_SHADE))
                        with s.if_(eq_u(shade_u, s.c_u32(SHADE_DIRECT))):
                            s.store(radiance, s.load(direct_acc))
                            s.store(done, s.c_bool_true())
                        with s.if_(eq_u(shade_u, s.c_u32(SHADE_ALBEDO))):
                            s.store(radiance, s.load(basecolor))
                            s.store(done, s.c_bool_true())
                        with s.if_(eq_u(shade_u, s.c_u32(SHADE_NORMAL))):
                            s.store(radiance, scale3(add3(nval, splat3(ONE)), HALF))
                            s.store(done, s.c_bool_true())
                        with s.if_(eq_u(shade_u, s.c_u32(SHADE_DEPTH))):
                            dv = clampf(s.fdiv(s.load(inter["t"]), s.c_f32(20.0)), ZERO, ONE)
                            s.store(radiance, splat3(dv))
                            s.store(done, s.c_bool_true())
                        with s.if_(eq_u(shade_u, s.c_u32(SHADE_SHADOW))):
                            s.store(radiance, splat3(brdf_lum(s.load(direct_acc))))
                            s.store(done, s.c_bool_true())

                    # ── 弹射：BSDF 采样续径 ──────────────────────────────────
                    # 透明（`opacity < 1` 未通过抽样）：沿原方向直穿，不消耗弹射次数。
                    with s.if_(
                        and_(not_(s.load(done)), s.load(transparent_v))
                    ):
                        s.store(
                            cur_o,
                            add3(pval, scale3(s.load(cur_d), s.c_f32(1.0e-4))),
                        )
                    with s.if_(and_(not_(s.load(done)), not_(s.load(transparent_v)))):
                        s.store(depth, s.u_add(s.load(depth), s.c_u32(1)))
                        # 自写：深度计数是 u32，必须用无符号比较（u_ge），不能走浮点 gt。
                        # 依据：SPIR-V 规范 OpFOrdGreaterThan 只接受浮点操作数；对 u32 下浮点比较会被驱动判非法，
                        # 本机 AMD 驱动表现为 vkCreateComputePipelines 直接 0xC0000005。depth > max ⇔ depth >= max+1。
                        with s.if_(
                            s.u_ge(
                                s.load(depth),
                                s.u_add(u32_param(P_MAX_DEPTH, 1), s.c_u32(1)),
                            )
                        ):
                            s.store(done, s.c_bool_true())
                        with s.if_(not_(s.load(done))):
                            pick_s = rand_f()
                            xi_a = rand_f()
                            xi_b = rand_f()
                            p_trans, p_spec, p_diff = mat_split(mat)
                            bs_ok = s.var(bool_t, s.c_bool_false())
                            bs_delta = s.var(bool_t, s.c_bool_false())
                            bs_lobe = s.var(u32, s.c_u32(0))
                            bs_dir = s.var(v3, s.vec3(ZERO, ZERO, ONE))
                            bs_f = s.var(v3, splat3(ZERO))
                            bs_pdf = s.var(f32, ONE)

                            # 自写：透射界面（`14` §25.4）——GPU 内核是单路径迭代，用 Fresnel 抽签
                            # （反射概率 F、折射概率 1−F；全内反射 F=1 自然只剩反射）代替 CPU 的两支同时追。
                            # delta 支权重经 `f·cos/pdf` 归约：反射 = 1，折射 = T·basecolor；多帧累积收敛。
                            with s.if_(s.gt(mat["transmit"], ZERO)):
                                ior_c = maxf(mat["ior"], ONE)
                                eta = s.select(s.load(front_v), s.fdiv(ONE, ior_c), ior_c)
                                cos_i = maxf(s.dot(vdir, nval), s.c_f32(1.0e-5))
                                kk = s.fsub(
                                    ONE,
                                    s.fmul(
                                        s.fmul(eta, eta),
                                        s.fsub(ONE, s.fmul(cos_i, cos_i)),
                                    ),
                                )
                                tir = s.lt(kk, ZERO)
                                # 反射方向：r = 2(n·v)n − v（v 朝观察者，n 朝来光侧）。
                                rdir = norm3(
                                    sub3(
                                        scale3(nval, s.fmul(TWO, s.dot(vdir, nval))),
                                        vdir,
                                    )
                                )
                                # 折射方向：-v 为入射方向，t = -v·eta + n·(eta·cos_i − √k)。
                                tdir = norm3(
                                    add3(
                                        scale3(s.fneg(vdir), eta),
                                        scale3(
                                            nval,
                                            s.fsub(s.fmul(eta, cos_i), s.sqrt(maxf(kk, ZERO))),
                                        ),
                                    )
                                )
                                # F0 = ((n_from − n_to)/(n_from + n_to))²：进出对称，直接用 (ior−1)/(ior+1) 平方。
                                f0d = s.fmul(
                                    s.fdiv(s.fsub(ior_c, ONE), s.fadd(ior_c, ONE)),
                                    s.fdiv(s.fsub(ior_c, ONE), s.fadd(ior_c, ONE)),
                                )
                                fdie = s.select(tir, ONE, fresnel(f0d, cos_i))
                                rv = rand_f()
                                with s.if_(s.lt(rv, fdie)):
                                    dn_r = s.dot(rdir, nval)
                                    s.store(bs_dir, rdir)
                                    s.store(bs_f, s.vec3(ONE, ONE, ONE))
                                    s.store(bs_pdf, maxf(dn_r, s.c_f32(1.0e-4)))
                                    s.store(bs_delta, s.c_bool_true())
                                    s.store(bs_lobe, s.c_u32(1))
                                    s.store(bs_ok, s.gt(dn_r, ZERO))
                                with s.if_(not_(s.lt(rv, fdie))):
                                    dn_t = s.fneg(s.dot(tdir, nval))
                                    basec = mat["basecolor"]
                                    s.store(bs_dir, tdir)
                                    s.store(
                                        bs_f,
                                        s.vec3(
                                            s.fmul(s.comp(basec, 0), mat["transmit"]),
                                            s.fmul(s.comp(basec, 1), mat["transmit"]),
                                            s.fmul(s.comp(basec, 2), mat["transmit"]),
                                        ),
                                    )
                                    s.store(bs_pdf, maxf(dn_t, s.c_f32(1.0e-4)))
                                    s.store(bs_delta, s.c_bool_true())
                                    s.store(bs_lobe, s.c_u32(2))
                                    s.store(bs_ok, s.gt(dn_t, ZERO))

                            with s.if_(not_(s.load(bs_ok))):
                                pick2 = s.var(f32, pick_s)
                                with s.if_(s.gt(p_trans, ZERO)):
                                    s.store(
                                        pick2,
                                        s.fdiv(
                                            s.fsub(pick_s, p_trans),
                                            maxf(s.fsub(ONE, p_trans), s.c_f32(1.0e-4)),
                                        ),
                                    )
                                spec_chosen = s.var(bool_t, s.c_bool_false())
                                with s.if_(
                                    and_(s.lt(s.load(pick2), HALF), s.gt(p_spec, ZERO))
                                ):
                                    s.store(spec_chosen, s.c_bool_true())
                                    sdir = sample_ggx(nval, vdir, mat["roughness"], xi_a, xi_b)
                                    with s.if_(s.gt(s.dot(sdir, nval), ZERO)):
                                        alpha = maxf(
                                            s.fmul(mat["roughness"], mat["roughness"]),
                                            s.c_f32(1.0e-3),
                                        )
                                        fval = eval_brdf(
                                            mat, nval, vdir, sdir, True, lobe_only="spec"
                                        )
                                        s.store(bs_dir, sdir)
                                        s.store(bs_f, fval)
                                        s.store(
                                            bs_pdf,
                                            s.fmul(p_spec, ggx_pdf(nval, vdir, sdir, alpha)),
                                        )
                                        s.store(bs_delta, s.c_bool_false())
                                        s.store(bs_lobe, s.c_u32(1))
                                        s.store(bs_ok, s.c_bool_true())
                                with s.if_(not_(s.load(spec_chosen))):
                                    cdir = sample_cosine(nval, xi_a, xi_b)
                                    fval = eval_brdf(
                                        mat, nval, vdir, cdir, True, lobe_only="diff"
                                    )
                                    s.store(bs_dir, cdir)
                                    s.store(bs_f, fval)
                                    s.store(
                                        bs_pdf,
                                        s.fmul(p_diff, cosine_pdf(s.dot(nval, cdir))),
                                    )
                                    s.store(bs_delta, s.c_bool_false())
                                    s.store(bs_lobe, s.c_u32(0))
                                    s.store(bs_ok, s.c_bool_true())

                            with s.if_(s.load(bs_ok)):
                                dnd = s.dot(s.load(bs_dir), nval)
                                with s.if_(eq_u(s.load(bs_lobe), s.c_u32(0))):
                                    s.store(n_diff, s.u_add(s.load(n_diff), s.c_u32(1)))
                                    with s.if_(
                                        or_(
                                            s.lt(rd(P_DIFFUSE_ON), HALF),
                                            # 自写：n_diff 为 u32 计数，用无符号 u_ge；> max ⇔ >= max+1。
                                            s.u_ge(
                                                s.load(n_diff),
                                                s.u_add(u32_param(P_DIFFUSE_MAX, 0), s.c_u32(1)),
                                            ),
                                        )
                                    ):
                                        s.store(bs_ok, s.c_bool_false())
                                with s.if_(not_(eq_u(s.load(bs_lobe), s.c_u32(0)))):
                                    s.store(n_spec, s.u_add(s.load(n_spec), s.c_u32(1)))
                                    with s.if_(
                                        or_(
                                            s.lt(rd(P_SPECULAR_ON), HALF),
                                            # 自写：n_spec 为 u32 计数，用无符号 u_ge；> max ⇔ >= max+1。
                                            s.u_ge(
                                                s.load(n_spec),
                                                s.u_add(u32_param(P_SPECULAR_MAX, 0), s.c_u32(1)),
                                            ),
                                        )
                                    ):
                                        s.store(bs_ok, s.c_bool_false())
                                cos_v = s.var(f32, dnd)
                                with s.if_(eq_u(s.load(bs_lobe), s.c_u32(2))):
                                    s.store(cos_v, maxf(s.fneg(dnd), ZERO))
                                with s.if_(not_(s.gt(s.load(cos_v), ZERO))):
                                    s.store(bs_ok, s.c_bool_false())
                                # 瓣上限门 / 余弦失败：续径中断必须收尾（与 CPU `break` 同口径），
                                # 否则循环带同一根射线重入，NEE 会在同一命中点重复累加。
                                with s.if_(not_(s.load(bs_ok))):
                                    s.store(done, s.c_bool_true())
                                with s.if_(s.load(bs_ok)):
                                    bsdf_w = s.var(f32, ONE)
                                    with s.if_(
                                        and_(
                                            and_(s.gt(rd(P_MIS), HALF), s.gt(rd(P_NEE), HALF)),
                                            not_(s.load(bs_delta)),
                                        )
                                    ):
                                        lpdf = s.var(f32, ZERO)
                                        with s.if_(has_lamps):
                                            cnt_l = s.to_u32(rd(P_LAMP_COUNT))
                                            li = s.var(u32, s.c_u32(0))
                                            lsum = s.var(f32, ZERO)
                                            with s.loop() as lpp:
                                                lpp.until(s.u_ge(s.load(li), cnt_l))
                                                s.store(
                                                    lsum,
                                                    s.fadd(
                                                        s.load(lsum),
                                                        lamp_pdf(pval, s.load(bs_dir), s.load(li)),
                                                    ),
                                                )
                                                s.store(li, s.u_add(s.load(li), s.c_u32(1)))
                                            s.store(
                                                lpdf,
                                                s.fadd(
                                                    s.load(lpdf),
                                                    s.fdiv(s.load(lsum), rd(P_LAMP_COUNT)),
                                                ),
                                            )
                                        with s.if_(s.gt(rd(P_ENV_ON), HALF)):
                                            with s.if_(s.gt(dnd, ZERO)):
                                                s.store(lpdf, s.fadd(s.load(lpdf), cosine_pdf(dnd)))
                                        with s.if_(s.gt(s.load(lpdf), ZERO)):
                                            bsp = maxf(s.load(bs_pdf), s.c_f32(1.0e-6))
                                            sag = s.fadd(bsp, s.load(lpdf))
                                            s.store(
                                                bsdf_w,
                                                s.fdiv(bsp, maxf(sag, s.c_f32(1.0e-9))),
                                            )
                                    inv_pdf = s.fdiv(ONE, maxf(s.load(bs_pdf), s.c_f32(1.0e-6)))
                                    ff = rd(P_FIREFLY)
                                    chans = []
                                    for ch in range(3):
                                        cv = s.fmul(
                                            s.fmul(s.comp(s.load(bs_f), ch), s.load(cos_v)),
                                            s.fmul(s.load(bsdf_w), inv_pdf),
                                        )
                                        chans.append(s.select(s.gt(ff, ZERO), minf(cv, ff), cv))
                                    contrib = s.vec3(chans[0], chans[1], chans[2])
                                    # 贡献剪枝**只判零贡献**（三通道全零）：按 `P_CLIP` 阈值丢非零小权重是
                                    # 有偏截断（与 CPU 同改，台账「`clip` 丢非零小权重」）。
                                    with s.if_(s.lt(brdf_lum(contrib), s.c_f32(1.0e-30))):
                                        s.store(bs_ok, s.c_bool_false())
                                    # 零贡献中断同样收尾，不重入循环重复累加首撞 NEE。
                                    with s.if_(not_(s.load(bs_ok))):
                                        s.store(done, s.c_bool_true())
                                    with s.if_(s.load(bs_ok)):
                                        s.store(throughput, mul3(s.load(throughput), contrib))
                                        rr0 = rd(P_RR_START)
                                        with s.if_(
                                            and_(
                                                s.gt(rr0, ZERO),
                                                s.ge(s.to_f32(s.load(depth)), rr0),
                                            )
                                        ):
                                            lum = brdf_lum(s.load(throughput))
                                            q = clampf(lum, rd(P_RR_MIN), rd(P_RR_MAX))
                                            rv = rand_f()
                                            with s.if_(s.gt(rv, q)):
                                                s.store(done, s.c_bool_true())
                                            with s.if_(not_(s.gt(rv, q))):
                                                s.store(
                                                    throughput,
                                                    s.vdiv(
                                                        s.load(throughput),
                                                        maxf(q, s.c_f32(1.0e-4)),
                                                    ),
                                                )
                                        with s.if_(not_(s.load(done))):
                                            off = s.var(v3, nval)
                                            # 折射支（lobe 2）射向表面内侧：偏移沿 −n，避免自相交。
                                            with s.if_(eq_u(s.load(bs_lobe), s.c_u32(2))):
                                                s.store(off, neg3(nval))
                                            s.store(
                                                cur_o,
                                                add3(pval, scale3(s.load(off), s.c_f32(1.0e-4))),
                                            )
                                            s.store(cur_d, s.load(bs_dir))

            # ── 输出：按调试视图挑选 ─────────────────────────────────────────────
            shade_u = s.to_u32(rd(P_SHADE))
            s.store(rgb, s.load(radiance))
            with s.if_(eq_u(shade_u, s.c_u32(SHADE_DIRECT))):
                s.store(rgb, s.load(direct_acc))
            with s.if_(eq_u(shade_u, s.c_u32(SHADE_INDIRECT))):
                s.store(rgb, s.load(indirect_acc))
            with s.if_(eq_u(shade_u, s.c_u32(SHADE_ALBEDO))):
                with s.if_(s.load(hit_any)):
                    s.store(rgb, s.load(first_base))
            with s.if_(eq_u(shade_u, s.c_u32(SHADE_NORMAL))):
                with s.if_(s.load(hit_any)):
                    s.store(rgb, scale3(add3(s.load(first_n), splat3(ONE)), HALF))
            with s.if_(eq_u(shade_u, s.c_u32(SHADE_DEPTH))):
                with s.if_(s.load(hit_any)):
                    dv = clampf(s.fdiv(s.load(first_depth), s.c_f32(20.0)), ZERO, ONE)
                    s.store(rgb, splat3(dv))
            with s.if_(eq_u(shade_u, s.c_u32(SHADE_SHADOW))):
                s.store(rgb, splat3(brdf_lum(s.load(direct_acc))))
            s.store(sum_rgb, add3(s.load(sum_rgb), s.load(rgb)))
            s.store(sample_i, s.u_add(s.load(sample_i), s.c_u32(1)))

        # 与 CPU 档同口径：一轮输出 = spp 个样本的均值。
        inv_spp = s.fdiv(ONE, s.to_f32(spp_u))
        s.store(rgb, scale3(s.load(sum_rgb), inv_spp))

        if target == "vulkan":
            out_base = s.u_mul(pix, s.c_u32(3))
            for channel in range(3):
                s.write_at(
                    outs,
                    s.u_add(out_base, s.c_u32(channel)),
                    s.comp(s.load(rgb), channel),
                )
        else:
            s.store_out(rgb)

    s.finish()
    return s


def build() -> bytes:
    """Vulkan 计算内核（`raytrace_v2.spv`）。"""
    s = emit_module("vulkan")
    return s.build()


def build_gles() -> str:
    """GLSL ES 3.00 片元内核源码（`raytrace_v2_gles.glsl`），由 `gen_gles.py` 转译 SPIR-V。"""
    s = emit_module("gles")
    return s.build_gles()


def main() -> None:
    data = build()
    path = os.path.join(HERE, "raytrace_v2.spv")
    with open(path, "wb") as handle:
        handle.write(data)
    print(f"wrote {path} ({len(data)} bytes, {len(data) // 4} words)")
    glsl = build_gles()
    gpath = os.path.join(HERE, "raytrace_v2_gles.glsl")
    with open(gpath, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(glsl)
    print(f"wrote {gpath} ({len(glsl)} chars)")


if __name__ == "__main__":
    main()
