#!/bin/sh
# Linux / macOS 主机上的 aarch64 鸿蒙交叉编译链接器包装。
# 用法：把 .cargo/config.toml 里 aarch64 目标的 linker 改成 tools/ohos-clang-aarch64.sh
# 并 chmod +x；NDK 通过 OHOS_NDK 指定。
set -e
: "${OHOS_NDK:?请先设置 OHOS_NDK 指向 openharmony/native 目录}"
exec "$OHOS_NDK/llvm/bin/clang" --target=aarch64-unknown-linux-ohos --sysroot="$OHOS_NDK/sysroot" "$@"