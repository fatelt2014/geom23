"""把品牌 logo 的 PNG 转成面板直接能吃的裸 RGBA 像素。

为什么要转：UI 走 egui，它只接收解码后的 `ColorImage`；而本 workspace 用
`vendor/` 目录离线构建，为了一个 40 pt 的图标去 vendor 一个 PNG 解码器不划算。
logo 是构建期就固定的资源，转成 `128×128×4` 的裸字节后用 `include_bytes!`
嵌进二进制，运行时零解码、零文件依赖。

换图流程：替换 `03_geom23_demo/aseets/geom23.png`，再跑

    python tools/make_logo_raw.py

它会重写 `03_geom23_demo/aseets/geom23_128.rgba`。尺寸改了就同步改
`case/ui/panel_live.rs` 里 `LOGO.size`（两处必须一致，`Bitmap` 会校验长度）。
"""

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "03_geom23_demo" / "aseets" / "geom23.png"
DST = ROOT / "03_geom23_demo" / "aseets" / "geom23_128.rgba"
SIDE = 128


def main() -> None:
    im = Image.open(SRC).convert("RGBA").resize((SIDE, SIDE), Image.LANCZOS)
    DST.write_bytes(im.tobytes())
    print(f"{SRC} -> {DST} ({SIDE}x{SIDE}, {DST.stat().st_size} B)")


if __name__ == "__main__":
    main()
