# 用法（PowerShell）
#   .\tools\build-ohos.ps1                     # 默认真机 aarch64
#   .\tools\build-ohos.ps1 -Arch x86_64        # 模拟器 / 预览器
#   .\tools\build-ohos.ps1 -Arch all
#   .\tools\build-ohos.ps1 -Profile release
# 若 DevEco 装在非默认路径，先设置环境变量，例如：
#   $env:OHOS_NDK = 'D:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\native'

param(
    [ValidateSet('aarch64', 'x86_64', 'all')]
    [string]$Arch = 'aarch64',
    [ValidateSet('dev', 'release')]
    [string]$Profile = 'dev'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not (Test-Path Env:OHOS_NDK)) {
    Write-Host 'OHOS_NDK 未设置，将使用 tools\ohos-clang-*.cmd 里的默认 DevEco 路径。' -ForegroundColor Yellow
}

$targets = if ($Arch -eq 'all') { @('aarch64-unknown-linux-ohos', 'x86_64-unknown-linux-ohos') }
           else { @("$Arch-unknown-linux-ohos") }

$flags = if ($Profile -eq 'release') { @('--release') } else { @() }

# 链接器由 .cargo/config.toml 里的 tools\ohos-clang-*.cmd 提供，这里不用再传环境变量。
foreach ($t in $targets) {
    Write-Host "==> cargo build -p geom23-demo-ohos --target $t" -ForegroundColor Cyan
    & cargo build -p geom23-demo-ohos --target $t @flags
    if ($LASTEXITCODE -ne 0) { throw "构建失败：$t" }
    $outDir = if ($Profile -eq 'release') { 'release' } else { 'debug' }
    $so = Join-Path $root "target\$t\$outDir\libgeom23_demo_ohos.so"
    if (Test-Path $so) {
        $item = Get-Item $so
        Write-Host ("    产物 {0}  ({1:N0} 字节)" -f $so, $item.Length) -ForegroundColor Green
    }
}