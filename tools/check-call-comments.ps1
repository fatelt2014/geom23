# 检查「调用 sdk / toolkit 处是否写了来源注释」（见 00_doc/00_必读/03_geom23 USD 规范.md §〇之二）。
#
#   .\tools\check-call-comments.ps1            # 只报告，退出码恒为 0
#   .\tools\check-call-comments.ps1 -Strict    # 01/02 有缺注释的调用点就退出 1
#
# 判据（够用即可，不做语法分析）：
#   1. 只看 .rs 里出现 `geom23_` / `geom23::` 的代码行，注释行不算。
#   2. 该行上方 3 行内出现「来源」二字的，视为已标注，见 84 号的六项字段。
#   3. 同一文件内同一 API 的后续调用允许紧凑式，紧凑式同样含「来源」。
#   4. 按 84 号 §0 的职责分层：01/02（与门面调用点）缺失算失败；
#      03_geom23_demo 与 examples 只报告、不拦截——案例是需求来源，不承担六项注释。

param(
    [switch]$Strict,
    [int]$MaxShow = 15
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$scanDirs = @('src', 'examples', '01_geom23_sdk', '02_geom23_toolkit', '03_geom23_demo') |
    ForEach-Object { Join-Path $root $_ } |
    Where-Object { Test-Path -LiteralPath $_ }

$callPattern = 'geom23_[a-z0-9_]*::|geom23::'
$importPattern = '^\s*(pub\s+)?use\s'
$files = foreach ($d in $scanDirs) {
    Get-ChildItem -LiteralPath $d -Recurse -Filter *.rs -File -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '[\\/](target|vendor)[\\/]' }
}

$missing = New-Object System.Collections.Generic.List[string]
$demoMissing = New-Object System.Collections.Generic.List[string]
$total = 0

# 案例侧只报告不拦截（84 号 §0）
$reportOnly = '[\\/](03_geom23_demo|examples)[\\/]'

foreach ($f in $files) {
    $lines = Get-Content -LiteralPath $f.FullName -Encoding utf8
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        if ($line.TrimStart().StartsWith('//')) { continue }
        if ($line -match $importPattern) { continue }
        if ($line -notmatch $callPattern) { continue }
        $total++
        $from = [Math]::Max(0, $i - 3)
        $window = ($from..$i) | ForEach-Object { $lines[$_] }
        if (($window -join "`n") -match '来源') { continue }
        $rel = $f.FullName.Substring($root.Length).TrimStart('\', '/')
        $entry = "${rel}:$($i + 1)  $($line.Trim())"
        if ($f.FullName -match $reportOnly) { $demoMissing.Add($entry) } else { $missing.Add($entry) }
    }
}

Write-Host ("调用点 {0} 处，缺「来源」注释 {1} 处（其中案例/示例 {2} 处，只报告不拦截）" -f `
    $total, ($missing.Count + $demoMissing.Count), $demoMissing.Count)
foreach ($entry in @($missing + $demoMissing) | Select-Object -First $MaxShow) {
    Write-Host "  $entry" -ForegroundColor Yellow
}
if (($missing.Count + $demoMissing.Count) -gt $MaxShow) {
    Write-Host ("  … 另有 {0} 处未列出" -f ($missing.Count + $demoMissing.Count - $MaxShow)) -ForegroundColor Yellow
}
if ($missing.Count -gt 0) {
    Write-Host '01/02 里的调用点按 00_doc/00_必读/03_geom23 USD 规范.md §〇之二 补注释。' -ForegroundColor Yellow
    if ($Strict) { exit 1 }
}
exit 0