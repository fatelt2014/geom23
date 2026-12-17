# egui 隔离检查（构建期门禁）
#
# 用法：在仓库根目录执行
#   .\tools\check-isolation.ps1
#   .\tools\check-isolation.ps1 -CheckDeps:$false   # 只跑源码扫描，不跑 cargo tree
#
# 退出码：0 = 通过，1 = 有违规。
#
# 检查六项：
#   1. 源码扫描：除 allowlist 里的文件，任何 .rs 里都不许出现 egui（注释里的提及不算）。
#   2. 公共 API：allowlist 文件里的 pub 签名也不许出现 egui 类型（跨行签名也算）。
#   3. 依赖图：鸿蒙 / macOS 目标的 geom23-ui 依赖树里不许出现 egui。
#   4. 依赖版本：ui/Cargo.toml 里 egui 必须是 `=` 精确锁定。
#   5. 可关闭性：ui/Cargo.toml 必须声明 `egui` feature 且默认开启，依赖必须 optional。
#   6. 关掉之后：Windows 目标 + `--no-default-features` 的依赖树里不许出现 egui。
#
# 3–6 是「隔离」与「可删除」的分界：3/4 保证别的平台看不见它，5/6 保证 Windows 上也能关掉它。

param(
    [switch]$CheckDeps = $true,
    [switch]$Verbose
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# 唯一允许接触 egui 的文件（相对仓库根，统一用小写正斜杠比较）。
$allowlist = @(
    '01_geom23_sdk/ui/src/win/backend.rs'
)

$violations = New-Object System.Collections.Generic.List[string]

function Normalize([string]$p) {
    $rel = $p.Substring($root.Length).TrimStart('\', '/')
    return $rel.Replace('\', '/').ToLowerInvariant()
}

# 去掉行内注释，只留代码部分。egui 出现在注释里是允许的（文档里大量引用它作对照）。
function Strip-Comment([string]$line) {
    $idx = $line.IndexOf('//')
    if ($idx -ge 0) { return $line.Substring(0, $idx) }
    return $line
}

# ---- 1 & 2：源码扫描 -------------------------------------------------------
# vendor/ 是第三方源码，不参与本项目规则；target/ 是产物。
$rsFiles = Get-ChildItem -LiteralPath $root -Recurse -File -Filter *.rs |
    Where-Object { $_.FullName -notmatch '\\target\\' -and $_.FullName -notmatch '\\vendor\\' }

foreach ($f in $rsFiles) {
    $rel = Normalize $f.FullName
    $isAllowed = $allowlist -contains $rel
    $lineNo = 0
    # 跨行签名：`pub fn f(` 之后到 `{` / `;` 之间的行都属于 pub 签名。
    # 不做这个跟踪就会漏掉「参数换行写」这种最常见的泄漏姿势。
    $inPubSignature = $false

    foreach ($raw in [System.IO.File]::ReadAllLines($f.FullName)) {
        $lineNo++
        $code = Strip-Comment $raw
        # `cfg(feature = "egui")` 里的 egui 是 feature 名，不是 egui 类型——
        # 把 feature 门控当成违规会让「可关闭」这条改动本身过不了门禁。
        $code = $code -replace 'feature\s*=\s*"egui"', ''
        if ($code.Trim().Length -eq 0) { continue }

        $startsPub = $code -match '^\s*pub\b'
        $signature = $inPubSignature -or $startsPub

        if ($code -match 'egui') {
            if (-not $isAllowed) {
                $violations.Add("$rel`:$lineNo  非 allowlist 文件引用了 egui：$($raw.Trim())")
            }
            elseif ($signature) {
                $violations.Add("$rel`:$lineNo  pub 签名里出现 egui（会泄漏到调用方）：$($raw.Trim())")
            }
        }

        if ($signature) {
            # 签名在本行结束（`{` 开始实现、`;` 是声明）；否则延续到下一行。
            $inPubSignature = -not ($code -match '[\{;]')
        }
    }
}

# ---- 3–6：依赖图与清单 -----------------------------------------------------
if ($CheckDeps) {
    foreach ($target in @('aarch64-unknown-linux-ohos', 'x86_64-apple-darwin')) {
        $tree = & cargo tree -p geom23-ui --target $target 2>&1
        if ($LASTEXITCODE -ne 0) {
            $violations.Add("cargo tree 失败（$target）：$($tree | Select-Object -First 3)")
            continue
        }
        if ($tree -match '\begui v') {
            $violations.Add("依赖图里出现 egui（$target）——cfg 门控被破坏")
        }
        elseif ($Verbose) {
            Write-Host "[ok] $target 的 geom23-ui 依赖树里没有 egui" -ForegroundColor DarkGray
        }
    }

    # ---- 4：版本必须精确锁定 ---------------------------------------------
    $manifest = Get-Content -LiteralPath (Join-Path $root '01_geom23_sdk/ui/Cargo.toml') -Raw
    if ($manifest -notmatch 'egui\s*=\s*\{\s*version\s*=\s*"=') {
        $violations.Add('ui/Cargo.toml 里 egui 不是 `=` 精确锁定版本')
    }

    # ---- 5：feature 必须存在、默认开、依赖 optional ------------------------
    # 缺任何一条，Windows 上就删不掉 egui：`--no-default-features` 变成空话，
    # 「先关掉再动刀」这种最安全的改法也就做不了。
    if ($manifest -notmatch '(?m)^default\s*=\s*\[[^\]]*"egui"') {
        $violations.Add('ui/Cargo.toml 的 [features] 里没有 `default = ["egui"]`——关掉后 UI 会静默消失')
    }
    if ($manifest -notmatch '(?m)^egui\s*=\s*\[\s*"dep:egui"\s*\]') {
        $violations.Add('ui/Cargo.toml 的 [features] 里没有 `egui = ["dep:egui"]`')
    }
    if ($manifest -notmatch 'egui\s*=\s*\{[^}]*\boptional\s*=\s*true') {
        $violations.Add('ui/Cargo.toml 里 egui 依赖没有 `optional = true`——feature 关不掉它')
    }

    # ---- 6：关掉之后，Windows 目标的树里也不能有 egui ----------------------
    $offTree = & cargo tree -p geom23-ui --no-default-features --target x86_64-pc-windows-msvc 2>&1
    if ($LASTEXITCODE -ne 0) {
        $violations.Add("cargo tree 失败（windows + --no-default-features）：$($offTree | Select-Object -First 3)")
    }
    elseif ($offTree -match '\begui v') {
        $violations.Add('`--no-default-features` 下 Windows 目标仍拉进 egui——optional / feature 写反了')
    }
    elseif ($Verbose) {
        Write-Host '[ok] 关掉 egui feature 后，Windows 目标的依赖树里也没有 egui' -ForegroundColor DarkGray
    }
}

# ---- 汇总 ------------------------------------------------------------------
if ($violations.Count -gt 0) {
    Write-Host "egui 隔离检查未通过（$($violations.Count) 处）：" -ForegroundColor Red
    $violations | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    Write-Host ''
    Write-Host '规则：只有 01_geom23_sdk/ui/src/win/backend.rs 能接触 egui，不能在 pub 签名里泄漏，且必须能靠 feature 关掉。' -ForegroundColor Yellow
    exit 1
}

Write-Host "egui 隔离检查通过：$($rsFiles.Count) 个 .rs 文件，仅 backend.rs 接触 egui。" -ForegroundColor Green
exit 0