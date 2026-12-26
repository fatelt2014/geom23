# 内嵌着色器

`triangle.vert.spv` / `triangle.frag.spv` / `compute/gradient.spv` 是**编译产物**，运行期只 `include_bytes!`，不做源码解析（`render` 层边界同款口径）。

## 计算内核（`compute/gradient.spv`）

- 语义源码：`compute/gradient.comp`（给人看的那份，`dst[i] = src[i] * 2.0 + 1.0`，`local_size_x = 64`，`set 0 / binding 0/1` 两个 SSBO）。
- 生成器：`gen_spirv.py`（**手写指令表**，Python 标准库，无外部工具）。
- 重新生成：

  ```powershell
  python 01_geom23_sdk/gpu/src/shader/gen_spirv.py
  ```

- 为什么不用 `glslc`：本机没有 Vulkan SDK（`winget install` 要交互式提权）；Windows SDK 的 `dxc.exe` 未编入 SPIR-V codegen（报 `SPIR-V CodeGen not available`）。生成器的存在保证了「改内核 + 重跑脚本」这条闭环，产物随仓库提交，构建期不需要任何着色器工具。

### 场景着色器（`scene.vert.spv` / `scene.frag.spv`）

- **顶点**：`location 0` 位置、`location 1` 法线、`location 2` UV（`vec2`，`primvars:st`，左下原点、V 向上、**不翻 V**）；出参 `location 0` 线性 `vec4 v_color`、`location 1` `vec2 vUv`。UV 在顶点侧**原样透传**给片元，不做任何变换（契约 §27.5；行 0 = V0 由解码处保证，采样器不再翻行）。推送常量 256 B 与灯表 UBO（set 0 / binding 0，656 B）布局不变。
- **片元**：入参 `location 0` `v_color`、`location 1` `vUv`；`set 1 / binding 0` 是 combined image sampler（基色贴图，一张一集）。函数体：`vec3 t = texture(uTex, vUv).rgb; frag = vec4(enc(v_color.r·t.r), enc(v_color.g·t.g), enc(v_color.b·t.b), v_color.a)`——逐通道相乘后各自做一次 sRGB 编码，alpha 原样透传；`enc()` 与现有实现逐项同式（IEC 61966-2-1 分段函数）。
- **片元一句推送常量都不读**：本机 AMD 驱动在 `vkCreateGraphicsPipelines` 里对「片元读推送常量」会 `0xC0000005` 崩进程（最小复现是只含三个 `vec4` 推送成员的片元模块）；片元读描述符（set 1 的 sampler）是允许的。所以贴图坐标只走 varying `vUv`，片元不碰推送常量。
- SPIR-V 1.0 的接口表只列 `Input`/`Output`：`uTex` 是 `UniformConstant`，**不许**进 `OpEntryPoint` 的接口表。

### 手写 SPIR-V 的三条硬约束（本轮踩过）

1. **`OpEntryPoint` 的名字串必须紧跟入口 id**，接口变量表放在串**之后**。顺序错了的现象是「着色器模块创建成功、`vkCreateComputePipelines` 返回 `-3`」——因为驱动按错位去读字符串，找不到 `main`。
2. **SPIR-V 1.0 的接口表只能列 `Input` / `Output` 变量**。把 SSBO（`Uniform`）也列进去是 1.4 才允许的，列了同样在管线创建时报 `-3`。
3. **`OpTypeRuntimeArray` 必须带 `ArrayStride` 装饰**（`float` 是 4）。漏了它模块照样能建，管线仍然 `-3`。

三条都不是「编译器会兜住」的错误，所以 `gen_spirv.py` 里有对应注释；`cargo test -p geom23-gpu` 的 `spirv_assets_are_well_formed` 只查魔数、4 字节对齐与指令字数自洽，**不查语义**——语义由 `gpu_probe --stage compute` 的逐位比对兜底。


## 为什么是 SPIR-V 而不是 GLSL 源码

仓库要求「零第三方依赖」，不可能在内置一条 glslang / glslc / dxc 工具链。所以：

- WGSL 源码与生成器**放在仓库外**（一次性工具，不参与构建）；
- 只把生成好的 `.spv` 带回仓库。

生成器用的是 `naga`（纯 Rust，`wgsl-in` + `spv-out`），逻辑等价于：

```rust
let module = naga::front::wgsl::parse_str(SRC)?;
let info = naga::valid::Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)?;
let words = naga::back::spv::write_vec(&module, &info, &Options::default(), Some(&PipelineOptions {
    shader_stage: ShaderStage::Vertex,
    entry_point: "main".to_string(),
}))?;
```

## 三条硬约束（踩过，别再踩）

1. **入口名必须叫 `main`**。管线里 `pName` 写的是 `main`；模块入口叫 `vs_main` 时，`vkCreateGraphicsPipelines` 在 AMD 驱动上不是返回错误，而是**直接崩进程**。
2. **顶点与片元各一个模块**。同一模块内不允许两个同名入口，所以不能用一份 WGSL 同时导出两个阶段。
3. **`pCode` 必须 4 字节对齐**。`include_bytes!` 只保证 1 字节对齐，必须先用 `chunks_exact(4)` 还原成 `Vec<u32>` 再交指针。

## 换图之后的验证方式

`tools/gpu_probe`：

```powershell
target\debug\gpu_probe.exe --stage triangle --frames 600
target\debug\gpu_probe.exe --stage compute
```

`--stage compute` 的判据是**逐位相等**：`读回 256 个 f32 · 与 CPU 逐位一致 · 不一致 0`。

窗口底色应为 `#1A1A20`，三角形为 `#FF731A`。抓图取证要**先声明 DPI 感知**，否则 `PrintWindow` 只拍到左上角 1/4：

```powershell
[void][W]::SetProcessDPIAware()
```

形状判据：按扫描线量橙色段宽度——从上到下必须**单调变宽**，那才是一个面片，而不是一块矩形。
