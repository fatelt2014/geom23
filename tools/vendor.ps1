# 刷新 vendor/：把「唯一允许的三方依赖」egui 及其锁定闭包的源码固化到仓库里。
#
#   .\tools\vendor.ps1            # 重新生成 vendor/ 并校验完整性
#
# 什么时候要跑：改了 egui 版本（原则上一年最多一次）之后。平时不用管——
# `.cargo/config.toml` 里已经写死了 source replacement + 离线模式，
# 构建时只会读 vendor/，不会访问 crates.io。
#
# 校验思路：cargo vendor 会给每个 crate 生成 `.cargo-checksum.json`（逐文件 sha256），
# 这里确认每个目录都有它，避免出现「vendor 里少一个文件，构建时才报错」的情况。

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$vendorDir = Join-Path $root 'vendor'

Write-Host '==> cargo vendor --versioned-dirs vendor' -ForegroundColor Cyan
& cargo vendor --versioned-dirs vendor | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'cargo vendor 失败（检查网络，或先把 crates.io 缓存补齐）' }

$dirs = Get-ChildItem -LiteralPath $vendorDir -Directory
$missing = @()
foreach ($d in $dirs) {
    if (-not (Test-Path -LiteralPath (Join-Path $d.FullName '.cargo-checksum.json'))) {
        $missing += $d.Name
    }
}

$stat = Get-ChildItem -LiteralPath $vendorDir -Recurse -File | Measure-Object -Property Length -Sum
Write-Host ("    {0} 个 crate，{1} 个文件，{2:N1} MB" -f $dirs.Count, $stat.Count, ($stat.Sum / 1MB)) -ForegroundColor Green

if ($missing.Count -gt 0) {
    Write-Host "以下目录缺少 .cargo-checksum.json，完整性无法校验：" -ForegroundColor Red
    $missing | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    exit 1
}

$config = Join-Path $root '.cargo\config.toml'
if (-not (Select-String -LiteralPath $config -Pattern 'vendored-sources' -Quiet)) {
    Write-Host '.cargo/config.toml 里没有 source replacement —— 离线构建会失效，请补上。' -ForegroundColor Red
    exit 1
}

Write-Host 'vendor/ 完整，source replacement 与离线模式已生效。' -ForegroundColor Green
Write-Host '提示：cargo vendor 只负责「拷源码」，入库仍要 git add vendor/。' -ForegroundColor DarkGray