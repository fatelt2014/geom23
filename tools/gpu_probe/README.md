# gpu_probe —— GPU 通路读数工具（P1/P2/P3 全程 + 排障常驻）

跑法：`cargo run -p gpu_probe`（默认一路跑到最远能到的那一步），或逐段：

```text
cargo run -p gpu_probe -- --stage instance     # 只建实例，列 adapter 五项
cargo run -p gpu_probe -- --stage device       # 再建逻辑设备（图形队列族号）
cargo run -p gpu_probe -- --stage surface      # 再建 surface，读 currentExtent / caps
cargo run -p gpu_probe -- --stage swapchain    # 再建交换链，读张数 / 格式 / 尺寸（P3）
```

## 为什么常驻成工具而不是 example

`swapchain / pipeline / command / sync` 每一期都要看同一组读数（`adapter / caps / 张数 / 格式`），
P3 收口后它们也不会失去价值：换机器、换驱动、报「GPU 画面不对」时，第一件事就是跑它。
example 每轮都要删，工具才是归宿。

## 参数

- `--stage <instance|device|surface|swapchain>`：跑到哪一步为止（默认 `swapchain`，该步没实现就停在上一步）。
- `--size <宽>x<高>`：窗口尺寸，**单位 pt**（默认 `1280x800`）。
- `--title <文本>`：窗口标题（默认 `geom23 — gpu_probe`）。

## 单位坑（踩过一次，别再踩）

`EngineConfig::new(title, w, h)` 与 `Frame::size()` 是 **pt**；Vulkan 的 `currentExtent` 是 **px**。
本机 112.5% 缩放时 `2560x1600 pt` 的客户区是 `2880x1879 px`——`currentExtent` 必须对
`Frame::size_px()`，对 pt 那个数会以为驱动报错了。工具里两个数都打出来，就是为了让这行永远可见。

## 失败口径

`gpu` 只如实报 `NoRuntime / Vk(code) / Unsupported(..)`。**本工具不做降级**：
`NoRuntime → CPU`、`有库但 Vulkan 建不出 → 切 GLES` 都属于渲染器装配点的事，
探针的职责是把「哪一步、什么码、什么原因」原样打出来。
