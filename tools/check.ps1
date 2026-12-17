# 全仓门禁：一次跑完「隔离 + 依赖来源 + 两个平台能编过」。
#
#   .\tools\check.ps1               # 全查（默认）
#   .\tools\check.ps1 -SkipOhos     # 没装 NDK 时跳过鸿蒙目标
#
# 设计原则：这个脚本红了就不许提交。它检查的是「事实」，不是风格：
#   1. egui 只在 ui/src/win/backend.rs 里出现（注释里提到不算）。
#   2. 构建全程离线，依赖只来自 vendor/。
#   3. Windows 全仓、鸿蒙 aarch64/x86_64 两个目标都能编过。
#   4. 调用 sdk / toolkit 处是否写了「来源」注释（84 号契约，只报告不拦）。

param(
    [switch]$SkipOhos
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$failed = New-Object System.Collections.Generic.List[string]

function Step([string]$name, [scriptblock]$body) {
    Write-Host "==> $name" -ForegroundColor Cyan
    $global:LASTEXITCODE = 0
    try {
        & $body
        if ($LASTEXITCODE -ne 0) { throw "退出码 $LASTEXITCODE" }
        Write-Host "    ok" -ForegroundColor Green
    }
    catch {
        Write-Host "    失败：$_" -ForegroundColor Red
        $failed.Add($name)
    }
}

Step 'egui 隔离' { & (Join-Path $PSScriptRoot 'check-isolation.ps1') }

Step '依赖来源只认 vendor/' {
    $cfg = Get-Content -LiteralPath (Join-Path $root '.cargo/config.toml') -Raw
    if ($cfg -notmatch 'vendored-sources') { throw '.cargo/config.toml 缺少 source replacement' }
    if ($cfg -notmatch 'offline\s*=\s*true') { throw '.cargo/config.toml 未开启离线模式' }
    if (-not (Test-Path -LiteralPath (Join-Path $root 'vendor'))) { throw 'vendor/ 不存在' }
}

Step 'Windows 全仓构建（离线）' {
    cargo build --workspace --offline
}

Step '关掉 egui 也能编（离线）' {
    # 「可删除性」的唯一可验证形式：关掉 feature 之后 Windows 上仍然编得过。
    # 只写文档不写这一步，等真要换框架时才发现桥断层，代价是全仓停摆。
    cargo build -p geom23-ui --no-default-features --offline
}

Step 'Windows clippy（离线，仅报告不拦）' {
    # 这里刻意不加 `-D warnings`：仓库现有不少文档缩进类风格 lint，
    # 归零是另一件事（M4 一起清），不该挡住「能不能编、是不是离线」这两条硬事实。
    cargo clippy --workspace --offline
}

Step 'SDK 调用注释（只报告不拦）' {
    # 见 00_doc/00_必读/03_geom23 USD 规范.md §〇之二：调用 sdk / toolkit 处要写「来源」等六项。
    # 加 -Strict 才会真拦；现在先只报数量，避免存量调用点把门禁卡红。
    & (Join-Path $PSScriptRoot 'check-call-comments.ps1')
}

Step '文档与代码口径一致性（只报告不拦）' {
    # 词表/数字单一出处/引用登记/停用写法/冲突豁免全部来自
    # 00_doc/00_必读/03_geom23 USD 规范.md §27（§10.2/§12/§13/§15.5/§17）。
    # 默认只报告、退出 0；仅当显式 -Strict 且出现新增违规时才退出 1。
    & (Join-Path $PSScriptRoot 'check-doc-consistency.ps1')
}

if (-not $SkipOhos) {
    Step '鸿蒙 aarch64 构建（离线）' {
        cargo build -p geom23-demo-ohos --target aarch64-unknown-linux-ohos --offline
    }
    Step '鸿蒙 x86_64 构建（离线）' {
        cargo build -p geom23-demo-ohos --target x86_64-unknown-linux-ohos --offline
    }
}

Write-Host ''
if ($failed.Count -gt 0) {
    Write-Host "门禁未通过（$($failed.Count) 项）：" -ForegroundColor Red
    $failed | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    exit 1
}

Write-Host '全部门禁通过。' -ForegroundColor Green
exit 0