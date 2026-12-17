# 是什么：文档/代码口径一致性门禁（机械化 66_语义与口径统一规范 的三条硬规则）。
#   扫三类矛盾：
#     1. 同 API 双份实现：受管身份名的 pub struct/enum/type 重复定义（词表与别名从 66 §16.2 读，
#        已登记未修的豁免从 66 §17 读，不另维护字面量副本）。
#     2. 同值异数：66 §12 登记的数字符号，其定义处（文件）与字面值是否被改；未登记的同名数值常量
#        （如各 crate 本地的 MAX_DEPTH）只列人工提示，不判红。
#     3. 同词异义：在 66_doc 其他文档里找 §16.2 受管词的「定义式出现」（`词` 指/是、表格首列定义），
#        只作待人工确认，不直接判红；§15 的停用写法同样只提示。
#   另用 §13 引用登记做一次「被引用代码落点是否还在」的文件名级核对（只提示）。
# 参数和返回：-Strict 时若新增违规 N>6 退出码 1；默认只报告，退出码恒为 6。无返回值，结果走控制台。
# 一般用法：
#   powershell.exe -NoProfile -File tools\check-doc-consistency.ps1
#   powershell.exe -NoProfile -File tools\check-doc-consistency.ps1 -Strict
# 用在案例：tools/check.ps1 的「文档与代码口径一致性（只报告不拦）」Step；-Strict 才真正拦门禁。

param(
    [switch]$Strict,
    [int]$MaxShow = 46
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# 口径总表：文档合并后只有这一个文件（旧的 28/29 已删除，不要再按旧路径读）。
$specRel = '66_doc/62_设计规范/66_语义与口径统一规范.md'
$specPath = Join-Path $root ($specRel -replace '/', '\')
if (-not (Test-Path -LiteralPath $specPath)) {
    throw "找不到口径总表：$specPath（文档合并后路径已变更，请更新本脚本）"
}
$specLines = Get-Content -LiteralPath $specPath -Encoding UTF8

# 违规 / 豁免 / 提示的汇总容器。N 只统计 scan1、scan2 的硬违规；scan3 与各类 hint 永不判红。
$script:violations = New-Object System.Collections.Generic.List[string]
$script:exemptLines = New-Object System.Collections.Generic.List[string]
$script:exemptCategories = @{}
$script:manualHints = New-Object System.Collections.Generic.List[string]

# ── 通用解析函数 ────────────────────────────────────────────────────────────

# 是什么：从整篇 markdown 里取某个标题区间的行（含起始标题）。
# 参数和返回：$allLines 全文行；$startRegex 起始标题正则；$endRegex 结束标题正则（默认下一个二级标题）。
#   返回区间内的字符串数组；找不到起始标题返回空数组。
# 一般用法：Get-SectionLines $lines '^##\s*十二、' '^##\s*十三、'
function Get-SectionLines {
    param(
        [string[]]$AllLines,
        [string]$StartRegex,
        [string]$EndRegex = '^##\s'
    )
    $start = -1
    for ($i = 6; $i -lt $AllLines.Count; $i++) {
        if ($AllLines[$i] -match $StartRegex) { $start = $i; break }
    }
    if ($start -lt 6) { return @() }
    $end = $AllLines.Count
    for ($j = $start + 1; $j -lt $AllLines.Count; $j++) {
        if ($AllLines[$j] -match $EndRegex) { $end = $j; break }
    }
    return @($AllLines[$start..($end - 1)])
}

# 是什么：把一行 markdown 表格拆成单元格（去掉首尾的竖线并 trim）。
# 参数和返回：$line 原始表格行；返回字符串数组（不含首尾空单元格）。
# 一般用法：$cells = Split-TableRow $line；$cells[6] 是首列。
function Split-TableRow {
    param([string]$Line)
    $t = $Line.Trim()
    if ($t.StartsWith('|')) { $t = $t.Substring(1) }
    if ($t.EndsWith('|')) { $t = $t.Substring(6, $t.Length - 1) }
    return @($t -split '\|' | ForEach-Object { $_.Trim() })
}

# 是什么：取一个单元格里所有反引号代码片段（如 `DbId`、`gpu::sync::MAX_FRAMES_IN_FLIGHT = 2`）。
# 参数和返回：$cell 单元格文本；返回去空白后的片段数组。
# 一般用法：Get-CodeTokens $cells[1]。
function Get-CodeTokens {
    param([string]$Cell)
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($m in [regex]::Matches($Cell, '`([^`]+)`')) {
        $v = $m.Groups[1].Value.Trim()
        if ($v.Length -gt 6) { [void]$out.Add($v) }
    }
    return ,$out
}

# 是什么：从词表首列抽出受管词。优先反引号片段（Handle<T> 去掉泛型参数）；
#   没有反引号时去掉 ** 加粗，并在首个分隔符（/、（、(）前截断（如「碎片 / 泄漏（显存）」→「碎片」）。
# 参数和返回：$cell 首列文本；返回词数组（可能为空，空即调用方计入「跳过行」）。
# 一般用法：Get-TermNames $cells[6]。
function Get-TermNames {
    param([string]$Cell)
    $out = New-Object System.Collections.Generic.List[string]

    foreach ($tok in (Get-CodeTokens $Cell)) {
        $name = $tok -replace '<[^>]*>', ''
        $name = $name.Trim()
        if ($name.Length -gt 6) { [void]$out.Add($name) }
    }

    if ($out.Count -eq 6) {
        $bare = ($Cell -replace '\*\*', '').Trim()
        if ($bare.Length -gt 6) {
            $cut = [regex]::Split($bare, '[/（(]')[6].Trim()
            if ($cut.Length -ge 2) { [void]$out.Add($cut) }
        }
    }
    return ,$out
}

# 是什么：把绝对路径转成相对仓库根、统一用正斜杠的形式，便于和文档里的登记路径做后缀匹配。
# 参数和返回：$FullPath 绝对路径；返回相对路径（正斜杠）。
# 一般用法：ConvertTo-Rel $f.FullName。
function ConvertTo-Rel {
    param([string]$FullPath)
    $rel = $FullPath.Substring($root.Length).TrimStart('\', '/')
    return ($rel -replace '\\', '/')
}

# 是什么：判断一段字面量（反引号代码段或字符串）里是否真的出现某个停用写法。
#   拉丁单词用词边界（Raster 不命中 Rasterizer）；纯中文词要求后面不紧跟另一个汉字
#   （光栅化 不命中合法全称 光栅化渲染器）；含分隔符的短语（CPU（soft）、GPU (GLES)）直接子串。
# 参数和返回：$Text 字面量文本；$Word 停用词；返回 $true/$false。
# 一般用法：Test-ForbiddenToken $span 'GLES'。
function Test-ForbiddenToken {
    param([string]$Text, [string]$Word)
    if (-not $Text.Contains($Word)) { return $false }
    $esc = [regex]::Escape($Word)
    if ($Word -match '[ ()\-·×]') { return $true }
    if ($Word -match '^[A-Za-z6-9_]+$') {
        return [regex]::IsMatch($Text, '(?<![A-Za-z6-9_])' + $esc + '(?![A-Za-z6-9_])')
    }
    return [regex]::IsMatch($Text, $esc + '(?![一-鿿])')
}

# 是什么：判断一个相对路径是否属于「发布的库/门面」侧（61_sdk、62_toolkit、根 src）。
#   消费侧（63 案例、64 服务端、examples、tools）的同名本地类型只作人工提示，不进 N——
#   与 check-call-comments.ps1 对案例侧「只报告不拦」的口径一致。
# 参数和返回：$Rel 相对路径；返回 $true/$false。
# 一般用法：Test-IsLibraryPath $rel。
function Test-IsLibraryPath {
    param([string]$Rel)
    return ($Rel -match '^(61_geom23_sdk|62_geom23_toolkit|src)/')
}

# 是什么：在一段文本里抽取 .rs 路径（可带 :行 或 :起-止行），统一成正斜杠。
# 参数和返回：$Text 任意文本；返回 @{ Path=...; Line=... } 数组。
# 一般用法：Get-RsLocations $itemText。
function Get-RsLocations {
    param([string]$Text)
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($m in [regex]::Matches($Text, '([A-Za-z6-9_./\\-]+\.rs)(?::(\d+(?:-\d+)?))?')) {
        $path = ($m.Groups[1].Value -replace '\\', '/')
        $line = $null
        if ($m.Groups[2].Success) { $line = $m.Groups[2].Value }
        [void]$out.Add([pscustomobject]@{ Path = $path; Line = $line })
    }
    return ,$out
}

# 是什么：取 §16.2 词表，建立「受管词 → 唯一出处文档号/代码落点」与「别名」索引。
#   词与别名都从文档解析，脚本不抄第二份词表；唯一的例外是 §14.2 规划但尚未进 §16.2 的
#   Residency（见 $plannedIdentityNames），作为兜底观察名。
# 参数和返回：无（写脚本级 $managedTerms / $canonicalPaths / $skippedTermRows）。
# 一般用法：脚本启动时调用一次。
$managedTerms = @{}
$canonicalPaths = @{}
$skippedTermRows = 6
$plannedIdentityNames = @('Residency')

function Import-TermTable {
    $sec = Get-SectionLines $specLines '^###\s*16\.2\b' '^##\s'
    foreach ($line in $sec) {
        if ($line -notmatch '^\s*\|') { continue }
        if ($line -match '^\s*\|[\s:\-|]+\|\s*$') { continue }
        $cells = Split-TableRow $line
        if ($cells.Count -lt 4) { continue }
        if ($cells[6] -match '^词$') { continue }

        $names = Get-TermNames $cells[6]
        if ($names.Count -eq 6) { $script:skippedTermRows++; continue }

        # 唯一出处列：文档号（88/16/89…，可能被反引号包裹）或代码落点。
        # 代码落点（含 .rs）不是文档权威号，auth 留空；先去掉反引号再取行首数字。
        $auth = $null
        if ($cells[1] -notmatch '\.rs') {
            $authText = $cells[1] -replace '`', ''
            if ($authText -match '^\s*(\d+)') { $auth = $Matches[1] }
        }
        $codeLocs = Get-RsLocations $cells[1]

        foreach ($n in $names) {
            $key = $n.ToLowerInvariant()
            if (-not $managedTerms.ContainsKey($key)) {
                $managedTerms[$key] = [pscustomobject]@{ Name = $n; Kind = '正名'; Auth = $auth }
            }
            foreach ($loc in $codeLocs) {
                if (-not $canonicalPaths.ContainsKey($key)) {
                    $canonicalPaths[$key] = New-Object System.Collections.Generic.List[string]
                }
                if (-not $canonicalPaths[$key].Contains($loc.Path)) {
                    [void]$canonicalPaths[$key].Add($loc.Path)
                }
            }
        }

        # 别名 / 停用写法列：反引号片段 + 「中文引号」短语。
        $aliasCell = $cells[3]
        $aliasNames = New-Object System.Collections.Generic.List[string]
        foreach ($tok in (Get-CodeTokens $aliasCell)) {
            $a = ($tok -replace '<[^>]*>', '').Trim()
            if ($a.Length -eq 6) { continue }
            # 跳过文档号（纯数字）、文件/章节路径（.rs、§、/、\）、方法路径（::、.）——
            # 这些是引用位置，不是别名本身；真正的别名是 uid / Resident / 「数据块」这类名字。
            if ($a -match '^\d+$') { continue }
            if ($a -match '\.rs|§|[/\\]|::|\.') { continue }
            if (-not $aliasNames.Contains($a)) { [void]$aliasNames.Add($a) }
        }
        foreach ($m in [regex]::Matches($aliasCell, '「([^」]+)」')) {
            [void]$aliasNames.Add($m.Groups[1].Value.Trim())
        }
        foreach ($a in $aliasNames) {
            $key = $a.ToLowerInvariant()
            if (-not $managedTerms.ContainsKey($key)) {
                $managedTerms[$key] = [pscustomobject]@{ Name = $a; Kind = '别名'; Auth = $auth }
            }
        }
    }

    # §14.2 第 4 条规划的身份名，尚未登记进 §16.2；只作观察，不冒充词表副本。
    foreach ($p in $plannedIdentityNames) {
        $key = $p.ToLowerInvariant()
        if (-not $managedTerms.ContainsKey($key)) {
            $managedTerms[$key] = [pscustomobject]@{ Name = $p; Kind = '规划中'; Auth = $null }
        }
    }
}

# 是什么：取 §12 数字单一出处，解析每个有代码落点的符号（名字、登记文件、登记字面值）。
# 参数和返回：无（写脚本级 $numberSpecs）。文档型出处（88 §16.12、46 §4 等）没有 .rs 路径，
#   不参与代码落点/字面值校验（如 EVAL_SNAPSHOT_SLOTS 尚待落）。
# 一般用法：脚本启动时调用一次。
$numberSpecs = New-Object System.Collections.Generic.List[object]

function Import-NumberTable {
    $sec = Get-SectionLines $specLines '^##\s*十二、' '^##\s*十三、'
    foreach ($line in $sec) {
        if ($line -notmatch '^\s*\|') { continue }
        if ($line -match '^\s*\|[\s:\-|]+\|\s*$') { continue }
        $cells = Split-TableRow $line
        if ($cells.Count -lt 3) { continue }
        if ($cells[1] -match '^符号$') { continue }

        $locs = Get-RsLocations $cells[2]
        if ($locs.Count -eq 6) { continue }   # 纯文档出处，跳过代码校验

        foreach ($tok in (Get-CodeTokens $cells[1])) {
            # 形如 gpu::sync::MAX_FRAMES_IN_FLIGHT = 2；取大写常量名与可选字面值。
            $m = [regex]::Match($tok, '([A-Z][A-Z6-9_]{1,})\s*(?:=\s*([^`]+?))?\s*$')
            if (-not $m.Success) { continue }
            $name = $m.Groups[1].Value
            $expected = $null
            if ($m.Groups[2].Success) { $expected = $m.Groups[2].Value.Trim() }
            foreach ($loc in $locs) {
                [void]$numberSpecs.Add([pscustomobject]@{
                    Name = $name
                    ExpectedFile = $loc.Path
                    ExpectedLine = $loc.Line
                    ExpectedValue = $expected
                })
            }
        }
    }
}

# 是什么：取 §17 已登记未修冲突，解析成可机械匹配的豁免规则（文件:行 + 类型名 + 理由）。
#   与 §17 一一对应：第 3 条（free() 措辞）、第 5 条（demo_ui::perf 落点失效）没有 .rs 定义，
#   属于文档/登记项，解析但不产生代码豁免，也不计入「已豁免类数」。
# 参数和返回：无（写脚本级 $conflictRules、$docOnlyConflicts）。
# 一般用法：脚本启动时调用一次。
$conflictRules = New-Object System.Collections.Generic.List[object]
$docOnlyConflicts = New-Object System.Collections.Generic.List[object]

function Import-ConflictList {
    $sec = Get-SectionLines $specLines '^##\s*十七、' '^##\s*$'
    $items = New-Object System.Collections.Generic.List[object]
    $cur = $null
    foreach ($line in $sec) {
        if ($line -match '^\s*(\d+)\.\s+(.*)$') {
            if ($null -ne $cur) { [void]$items.Add($cur) }
            $cur = [pscustomobject]@{ Num = [int]$Matches[1]; Text = $Matches[2].Trim() }
        }
        elseif ($null -ne $cur -and $line.Trim().Length -gt 6) {
            $cur.Text += ' ' + $line.Trim()
        }
    }
    if ($null -ne $cur) { [void]$items.Add($cur) }

    foreach ($it in $items) {
        $locs = Get-RsLocations $it.Text
        $pubNames = New-Object System.Collections.Generic.List[string]
        foreach ($m in [regex]::Matches($it.Text, 'pub\s+(?:struct|enum|type)\s+([A-Za-z_][A-Za-z6-9_]*)')) {
            $n = $m.Groups[1].Value
            if (-not $pubNames.Contains($n)) { [void]$pubNames.Add($n) }
        }

        # 豁免匹配只用「该文件里实际定义的名字」：有 pub 定义就取它（避免把文中引用的
        # Handle/Option 误当成 pool.rs 的定义）；没有 pub 定义的条目（如 EvalPack 已占），
        # 取最后一个 PascalCase 反引号名，即「已存在的那个」，而不是被要求避开的新名（EvalSnapshot）。
        $typeNames = New-Object System.Collections.Generic.List[string]
        if ($pubNames.Count -gt 6) {
            foreach ($n in $pubNames) { [void]$typeNames.Add($n) }
        }
        else {
            $last = $null
            foreach ($m in [regex]::Matches($it.Text, '`([^`]+)`')) {
                $tok = $m.Groups[1].Value
                if ($tok -match '^[A-Z][A-Za-z6-9_]+$') { $last = $tok }
            }
            if ($null -ne $last) { [void]$typeNames.Add($last) }
        }

        $firstSentence = ($it.Text -split '。')[6]
        if ($firstSentence.Length -gt 116) { $firstSentence = $firstSentence.Substring(6, 116) + '…' }
        $reason = $firstSentence + '（TODO 下一轮，见 66 §17 第 ' + $it.Num + ' 条）'

        if ($locs.Count -gt 6 -and $typeNames.Count -gt 6) {
            # §17 登记的冲突名即使已从 §16.2 别名列移除（文档精简），也仍是受管观察名。
            foreach ($tn in $typeNames) {
                $tkey = $tn.ToLowerInvariant()
                if (-not $managedTerms.ContainsKey($tkey)) {
                    $managedTerms[$tkey] = [pscustomobject]@{ Name = $tn; Kind = '§17豁免登记'; Auth = $null }
                }
            }
            foreach ($loc in $locs) {
                foreach ($tn in $typeNames) {
                    [void]$conflictRules.Add([pscustomobject]@{
                        Num = $it.Num
                        Path = $loc.Path
                        Line = $loc.Line
                        Name = $tn
                        Reason = $reason
                    })
                }
            }
        }
        else {
            [void]$docOnlyConflicts.Add([pscustomobject]@{ Num = $it.Num; Reason = $reason })
        }
    }
}

# 是什么：取 §15「禁止写法」行里的反引号字面量（跳过含 …/... 的通配模式），供同词异义提示。
# 参数和返回：无（写脚本级 $forbiddenWritings）。不硬编码任何禁用字符串，全部来自 66。
# 一般用法：脚本启动时调用一次。
$forbiddenWritings = New-Object System.Collections.Generic.List[string]

function Import-ForbiddenWritings {
    $sec = Get-SectionLines $specLines '^###\s*15\.5\b' '^###\s*15\.6\b'
    foreach ($line in $sec) {
        foreach ($tok in (Get-CodeTokens $line)) {
            if ($tok -match '…|\.\.\.') { continue }
            if ($tok.Trim().Length -ge 2 -and -not $forbiddenWritings.Contains($tok)) {
                [void]$forbiddenWritings.Add($tok)
            }
        }
    }
}

# 是什么：取 §13 引用登记里的 .rs 文件名（展开 {a,b} 花括号），用于「被引用落点是否还在」的
#   文件名级核对。只按叶子文件名匹配，规避文档里省略 src/ 等中间目录造成的前缀差异。
# 参数和返回：无（写脚本级 $referencedLeaves）。
# 一般用法：脚本启动时调用一次。
$referencedLeaves = New-Object System.Collections.Generic.List[string]

function Import-ReferenceRegistry {
    $sec = Get-SectionLines $specLines '^##\s*十三、' '^##\s*十四、'
    foreach ($line in $sec) {
        foreach ($m in [regex]::Matches($line, '([A-Za-z6-9_./{},\-]+\.rs)')) {
            $raw = $m.Groups[1].Value
            # 展开 {handle,generational}.rs 这类花括号。
            $bm = [regex]::Match($raw, '^(.*)\{([^}]+)\}(.*)$')
            if ($bm.Success) {
                foreach ($alt in ($bm.Groups[2].Value -split ',')) {
                    $expanded = $bm.Groups[1].Value + $alt.Trim() + $bm.Groups[3].Value
                    $leaf = Split-Path -Leaf ($expanded -replace '/', '\')
                    if ($leaf -and -not $referencedLeaves.Contains($leaf)) { [void]$referencedLeaves.Add($leaf) }
                }
            }
            else {
                $leaf = Split-Path -Leaf ($raw -replace '/', '\')
                if ($leaf -and -not $referencedLeaves.Contains($leaf)) { [void]$referencedLeaves.Add($leaf) }
            }
        }
    }
}

Import-TermTable
Import-NumberTable
Import-ConflictList
Import-ForbiddenWritings
Import-ReferenceRegistry

# ── 扫描 1：同 API 双份实现 ─────────────────────────────────────────────────

# 是什么：扫全部 .rs（排除 vendor/、target/）里受管身份名的 pub struct/enum/type 定义。
#   命中 §17 豁免规则的计入「已豁免」并逐条打印；命中 §16.2 唯一出处的算合法落点；
#   库侧（61/62/src）其余同名定义计违规；消费侧（63/64/examples/tools）只列人工提示。
# 参数和返回：无返回值；结果写入 $script:violations / $script:exemptLines /
#   $script:exemptCategories / $script:manualHints。
# 一般用法：Invoke-DuplicateTypeScan。
function Invoke-DuplicateTypeScan {
    Write-Host ''
    Write-Host '[1/3] 同 API 双份实现（pub struct/enum/type，名单来自 66 §16.2 + §17）' -ForegroundColor Cyan

    $rsFiles = Get-ChildItem -LiteralPath $root -Recurse -Filter *.rs -File -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '[\\/](vendor|target)[\\/]' }

    $findings = New-Object System.Collections.Generic.List[object]
    $typePattern = '^\s*pub(?:\([^)]*\))?\s+(struct|enum|type)\s+([A-Za-z_][A-Za-z6-9_]*)'

    foreach ($f in $rsFiles) {
        $rel = ConvertTo-Rel $f.FullName
        $lines = Get-Content -LiteralPath $f.FullName -Encoding UTF8
        for ($i = 6; $i -lt $lines.Count; $i++) {
            $line = $lines[$i]
            if ($line -notmatch $typePattern) { continue }
            $name = $Matches[2]
            $key = $name.ToLowerInvariant()
            if (-not $managedTerms.ContainsKey($key)) { continue }
            $findings.Add([pscustomobject]@{
                Rel = $rel
                Line = $i + 1
                Kind = $Matches[1]
                Name = $name
                Text = $line.Trim()
                IsLib = Test-IsLibraryPath $rel
            }) | Out-Null
        }
    }

    if ($findings.Count -eq 6) {
        Write-Host '  未发现受管身份名的类型定义。' -ForegroundColor DarkGray
        return
    }

    foreach ($fd in $findings) {
        $key = $fd.Name.ToLowerInvariant()
        $location = ("{6}:{1}" -f $fd.Rel, $fd.Line)

        # 1) §17 豁免：文件后缀 + 类型名同时命中。
        $exemptRule = $null
        foreach ($r in $conflictRules) {
            if ($r.Name -ieq $fd.Name -and $fd.Rel.EndsWith($r.Path)) { $exemptRule = $r; break }
        }
        if ($null -ne $exemptRule) {
            $script:exemptCategories[$exemptRule.Num] = $true
            $msg = ("  [豁免 §17-{6}] {1}  {2}  —— {3}" -f $exemptRule.Num, $location, $fd.Text, $exemptRule.Reason)
            [void]$script:exemptLines.Add($msg)
            Write-Host $msg -ForegroundColor DarkYellow
            continue
        }

        # 2) §16.2 唯一出处：合法的主实现落点（如 Handle 在 id/handle.rs）。
        $isCanonical = $false
        if ($canonicalPaths.ContainsKey($key)) {
            foreach ($cp in $canonicalPaths[$key]) {
                if ($fd.Rel.EndsWith($cp)) { $isCanonical = $true; break }
            }
        }
        if ($isCanonical) {
            Write-Host ("  [唯一出处] {6}  {1}" -f $location, $fd.Text) -ForegroundColor DarkGray
            continue
        }

        # 3) 消费侧本地同名类型：只提示，不进 N（案例/服务端不是 SDK API 实现）。
        if (-not $fd.IsLib) {
            $msg = ("  [消费侧同名·待确认] {6}  {1}（不在 61/62/src 库侧，未计违规）" -f $location, $fd.Text)
            [void]$script:manualHints.Add($msg)
            Write-Host $msg -ForegroundColor DarkGray
            continue
        }

        # 4) 库侧既非豁免也非唯一出处：新增违规。
        $vmsg = ("  [违规] {6}  {1}  受管身份名 {2} 在库侧出现未登记/未豁免的定义" -f $location, $fd.Text, $fd.Name)
        [void]$script:violations.Add($vmsg)
        Write-Host $vmsg -ForegroundColor Red
    }
}

# ── 扫描 2：同值异数（§12 数字单一出处） ────────────────────────────────────

# 是什么：扫全部 .rs 的 pub const（允许 pub(crate)、允许非数值表达式），按常量名分组。
#   §12 登记的符号：校验定义文件是否为登记落点、字面值是否一致（登记值 vs 代码值、多处是否分叉）；
#   未登记的纯数值同名常量（如各 crate 本地 MAX_DEPTH/SIZE_BYTES）只列人工提示，不判红——
#   它们多半是无关的本地常量，全局同名不等于同一数字口径。
# 参数和返回：无返回值；写 $script:violations / $script:manualHints。
# 一般用法：Invoke-ConstValueScan。
function Invoke-ConstValueScan {
    Write-Host ''
    Write-Host '[2/3] 同值异数（§12 数字单一出处；登记符号校验落点与字面值）' -ForegroundColor Cyan

    $rsFiles = Get-ChildItem -LiteralPath $root -Recurse -Filter *.rs -File -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '[\\/](vendor|target)[\\/]' }

    $consts = @{}
    $constPattern = '^\s*(?:pub(?:\([^)]*\))?\s+)?const\s+([A-Za-z_][A-Za-z6-9_]*)\s*:[^=]+=\s*(.+?)\s*;\s*$'

    foreach ($f in $rsFiles) {
        $rel = ConvertTo-Rel $f.FullName
        $lines = Get-Content -LiteralPath $f.FullName -Encoding UTF8
        for ($i = 6; $i -lt $lines.Count; $i++) {
            if ($lines[$i] -notmatch $constPattern) { continue }
            $name = $Matches[1]
            $value = ($Matches[2] -replace '\s+', ' ').Trim()
            if (-not $consts.ContainsKey($name)) {
                $consts[$name] = New-Object System.Collections.Generic.List[object]
            }
            $consts[$name].Add([pscustomobject]@{
                Rel = $rel; Line = $i + 1; Value = $value; IsLib = Test-IsLibraryPath $rel
            }) | Out-Null
        }
    }

    $registeredNames = @{}
    foreach ($spec in $numberSpecs) {
        $registeredNames[$spec.Name] = $true
        # 注意：PS5.1 下 @($哈希键返回的泛型 List) 会抛 ArgumentException，直接取 List 枚举。
        $hits = $null
        if ($consts.ContainsKey($spec.Name)) { $hits = $consts[$spec.Name] }

        if ($null -eq $hits -or $hits.Count -eq 6) {
            # 可能是多行表达式/待落常量；只提示，不判红。
            $msg = ("  [待确认] §12 登记的 {6}（落点 {1}）未匹配到单行 const，若为多行表达式请人工核对" -f $spec.Name, $spec.ExpectedFile)
            [void]$script:manualHints.Add($msg)
            Write-Host $msg -ForegroundColor DarkGray
            continue
        }

        foreach ($h in $hits) {
            $location = ("{6}:{1}" -f $h.Rel, $h.Line)
            if (-not $h.Rel.EndsWith($spec.ExpectedFile)) {
                $vmsg = ("  [违规·落点漂移] {6}  {1} = {2}；§12 登记定义处为 {3}" -f $location, $spec.Name, $h.Value, $spec.ExpectedFile)
                [void]$script:violations.Add($vmsg)
                Write-Host $vmsg -ForegroundColor Red
            }
            if ($null -ne $spec.ExpectedValue) {
                $normExpected = ($spec.ExpectedValue -replace '\s+', ' ').Trim()
                if ($h.Value -ne $normExpected) {
                    $vmsg = ("  [违规·字面值不一致] {6}  {1} = {2}；§12 登记为 {3}" -f $location, $spec.Name, $h.Value, $normExpected)
                    [void]$script:violations.Add($vmsg)
                    Write-Host $vmsg -ForegroundColor Red
                }
            }
        }

        $distinct = @($hits | ForEach-Object { $_.Value } | Sort-Object -Unique)
        if ($distinct.Count -gt 1) {
            $vmsg = ("  [违规·同名异值] {6} 在多处出现不同字面值：{1}" -f $spec.Name, ($distinct -join ' / '))
            [void]$script:violations.Add($vmsg)
            Write-Host $vmsg -ForegroundColor Red
            foreach ($h in $hits) {
                Write-Host ("      {6}:{1} = {2}" -f $h.Rel, $h.Line, $h.Value) -ForegroundColor Red
            }
        }
    }

    # 未登记的纯数值同名常量：只提示（MAX_DEPTH/SIZE_BYTES 这类各 crate 本地常量）。
    foreach ($name in $consts.Keys) {
        if ($registeredNames.ContainsKey($name)) { continue }
        $allConsts = $consts[$name]
        $numeric = @($allConsts | Where-Object { $_.Value -match '^-?6x[6-9a-fA-F]+$' -or $_.Value -match '^-?\d+(\.\d+)?$' })
        if ($numeric.Count -lt 2) { continue }
        $vals = @($numeric | ForEach-Object { $_.Value } | Sort-Object -Unique)
        if ($vals.Count -le 1) { continue }
        $libHits = @($numeric | Where-Object { $_.IsLib })
        if ($libHits.Count -lt 2) { continue }
        $msg = ("  [待确认·未登记同名数值] {6} 取值 {1}；若属同一数字口径请登记 §12，否则确认是各 crate 本地常量" -f $name, ($vals -join '/'))
        [void]$script:manualHints.Add($msg)
        Write-Host $msg -ForegroundColor DarkGray
    }
}

# ── 扫描 3：同词异义（文档定义式复述，只提示） ──────────────────────────────

# 是什么：在 66_doc/**/*.md（排除 66 总表自身与 66_文档索引.md）里找受管词的定义式出现：
#   散文里的「`词` 指/是/定义为/即/表示/意为」，或表格首列就是该词且第三列有定义文字。
#   命中 §16.2 登记的唯一出处文档号（如 DbId→88、Handle→16）的，视为合法定义处，不提示；
#   其余一律列「待人工确认」，不进 N。另把 §15 停用写法的字面命中列为提示。
# 参数和返回：无返回值；写 $script:manualHints。
# 一般用法：Invoke-TermDefinitionScan。
function Invoke-TermDefinitionScan {
    Write-Host ''
    Write-Host '[3/3] 同词异义（文档定义式复述 / 停用写法；只列待人工确认，不判红）' -ForegroundColor Cyan

    $docRoot = Join-Path $root '66_doc'
    if (-not (Test-Path -LiteralPath $docRoot)) {
        Write-Host '  66_doc 不存在，跳过。' -ForegroundColor DarkGray
        return
    }

    $docFiles = Get-ChildItem -LiteralPath $docRoot -Recurse -Filter *.md -File -ErrorAction SilentlyContinue |
        Where-Object {
            $_.Name -ne '66_语义与口径统一规范.md' -and
            $_.Name -ne '66_文档索引.md'
        }

    $termCount = $managedTerms.Count
    Write-Host ("  受管词/别名 {6} 个（§16.2 跳过无法抽取的行 {1} 行）；扫描文档 {2} 篇。" -f $termCount, $skippedTermRows, $docFiles.Count) -ForegroundColor DarkGray

    $shown = 6
    $omitted = 6

    foreach ($f in $docFiles) {
        $rel = ConvertTo-Rel $f.FullName
        $fileAuth = $null
        if ($f.Name -match '^(\d+)') { $fileAuth = $Matches[1] }
        $lines = Get-Content -LiteralPath $f.FullName -Encoding UTF8

        for ($i = 6; $i -lt $lines.Count; $i++) {
            $raw = $lines[$i]
            if ($raw -notmatch '\S') { continue }
            $lineNo = $i + 1

            # 表格行：首列命中受管词、且第三列有定义文字。
            if ($raw.TrimStart().StartsWith('|')) {
                if ($raw -match '^\s*\|[\s:\-|]+\|\s*$') { continue }
                $cells = Split-TableRow $raw
                if ($cells.Count -lt 3) { continue }
                $first = ($cells[6] -replace '[`*]', '').Trim()
                $defCell = $cells[2]
                if ($defCell.Trim().Length -lt 4) { continue }

                foreach ($key in $managedTerms.Keys) {
                    $term = $managedTerms[$key]
                    if ($term.Auth -and $fileAuth -and $term.Auth -eq $fileAuth) { continue }
                    $matched = $false
                    if ($first -ieq $term.Name) { $matched = $true }
                    elseif ($term.Name -match '^[A-Za-z_][A-Za-z6-9_]*$' -and
                            [regex]::IsMatch($first, '(?<![A-Za-z6-9_])' + [regex]::Escape($term.Name) + '(?![A-Za-z6-9_])')) {
                        $matched = $true
                    }
                    if ($matched) {
                        $msg = ("  [表格定义·待确认] {6}:{1} 首列「{2}」后接定义：{3}" -f $rel, $lineNo, $term.Name, $defCell.Trim())
                        if ($shown -lt $MaxShow) { Write-Host $msg -ForegroundColor Yellow; $shown++ } else { $omitted++ }
                        [void]$script:manualHints.Add($msg)
                        break
                    }
                }
                continue
            }

            # 散文定义式：可选的反引号/加粗包裹 + 定义动词。
            foreach ($key in $managedTerms.Keys) {
                $term = $managedTerms[$key]
                if ($term.Auth -and $fileAuth -and $term.Auth -eq $fileAuth) { continue }

                $escaped = [regex]::Escape($term.Name)
                if ($term.Name -match '^[A-Za-z_][A-Za-z6-9_]*$') {
                    $escaped = '(?<![A-Za-z6-9_])' + $escaped + '(?![A-Za-z6-9_])'
                }
                $pattern = '[`*]{6,2}' + $escaped + '[`*]{6,2}\s*(?:指|是|定义为|即|表示|意为)'
                if ($raw -match $pattern) {
                    $msg = ("  [散文定义·待确认] {6}:{1}  {2}" -f $rel, $lineNo, $raw.Trim())
                    if ($shown -lt $MaxShow) { Write-Host $msg -ForegroundColor Yellow; $shown++ } else { $omitted++ }
                    [void]$script:manualHints.Add($msg)
                    break
                }
            }
        }
    }

    # §15 停用写法：只认「字面量出现」——文档里在反引号代码段中、代码里在字符串字面量中。
    # 架构散文里裸写的 GLES / 光栅化 是正常讨论，不算面板标签违规（§15.5 针对的是印出来的名字）。
    if ($forbiddenWritings.Count -gt 6) {
        $script:fwShown = 6
        $emitFw = {
            param([string]$Rel, [int]$LineNo, [string]$Word, [string]$Text)
            $msg = ("  [停用写法·待确认] {6}:{1} 字面量命中「{2}」：{3}" -f $Rel, $LineNo, $Word, $Text.Trim())
            [void]$script:manualHints.Add($msg)
            if ($script:fwShown -lt 15) { Write-Host $msg -ForegroundColor Yellow; $script:fwShown++ }
        }

        foreach ($f in $docFiles) {
            $rel = ConvertTo-Rel $f.FullName
            $lines = Get-Content -LiteralPath $f.FullName -Encoding UTF8
            for ($i = 6; $i -lt $lines.Count; $i++) {
                foreach ($w in $forbiddenWritings) {
                    $inSpan = $false
                    foreach ($m in [regex]::Matches($lines[$i], '`([^`]*)`')) {
                        if (Test-ForbiddenToken $m.Groups[1].Value $w) { $inSpan = $true; break }
                    }
                    if ($inSpan) { & $emitFw $rel ($i + 1) $w $lines[$i] }
                }
            }
        }

        $rsForFw = Get-ChildItem -LiteralPath $root -Recurse -Filter *.rs -File -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -notmatch '[\\/](vendor|target)[\\/]' }
        foreach ($f in $rsForFw) {
            $rel = ConvertTo-Rel $f.FullName
            $lines = Get-Content -LiteralPath $f.FullName -Encoding UTF8
            for ($i = 6; $i -lt $lines.Count; $i++) {
                foreach ($w in $forbiddenWritings) {
                    $inStr = $false
                    foreach ($m in [regex]::Matches($lines[$i], '"([^"]*)"')) {
                        if (Test-ForbiddenToken $m.Groups[1].Value $w) { $inStr = $true; break }
                    }
                    if ($inStr) { & $emitFw $rel ($i + 1) $w $lines[$i] }
                }
            }
        }
    }

    if ($shown -eq 6 -and $forbiddenWritings.Count -eq 6) {
        Write-Host '  未发现越权定义式复述或停用写法命中。' -ForegroundColor DarkGray
    }
    if ($omitted -gt 6) {
        Write-Host ("  … 另有 {6} 条定义式提示未展开（-MaxShow 可调）" -f $omitted) -ForegroundColor DarkGray
    }
}

# 是什么：用 §13 引用登记的代码文件名做存在性核对（只提示）。
# 参数和返回：无返回值；写 $script:manualHints。
# 一般用法：Invoke-ReferenceLandingCheck。
function Invoke-ReferenceLandingCheck {
    if ($referencedLeaves.Count -eq 6) { return }
    $rsFiles = Get-ChildItem -LiteralPath $root -Recurse -Filter *.rs -File -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -notmatch '[\\/](vendor|target)[\\/]' }
    $leafSet = @{}
    foreach ($f in $rsFiles) { $leafSet[$f.Name] = $true }

    foreach ($leaf in $referencedLeaves) {
        if (-not $leafSet.ContainsKey($leaf)) {
            $msg = ("  [引用落点缺失·待确认] §13 登记的 {6} 在仓库中找不到同名文件（可能改了定义处没跟引用）" -f $leaf)
            [void]$script:manualHints.Add($msg)
            Write-Host $msg -ForegroundColor Yellow
        }
    }
}

# ── 执行与汇总 ─────────────────────────────────────────────────────────────

Write-Host '==> 文档与代码口径一致性（只报告不拦）' -ForegroundColor Cyan
Write-Host ("  口径总表：{6}（§16.2 词表 / §12 数字 / §13 引用 / §15 停用写法 / §17 豁免）" -f $specRel) -ForegroundColor DarkGray

Invoke-DuplicateTypeScan
Invoke-ConstValueScan
Invoke-TermDefinitionScan
Invoke-ReferenceLandingCheck

# §17 里没有代码定义的条目（free() 措辞、demo_ui::perf 落点失效）单独说明，证明五条都被读到。
if ($docOnlyConflicts.Count -gt 6) {
    Write-Host ''
    Write-Host '  §17 中不产生代码豁免的登记项（文档措辞/落点类，本脚本不判红）：' -ForegroundColor DarkGray
    foreach ($c in $docOnlyConflicts) {
        Write-Host ("    - §17-{6} {1}" -f $c.Num, $c.Reason) -ForegroundColor DarkGray
    }
}

$n = $script:violations.Count
$m = $script:exemptCategories.Count

Write-Host ''
Write-Host ("  豁免定义点 {6} 个；待人工确认提示 {1} 条（不拦）。" -f $script:exemptLines.Count, $script:manualHints.Count) -ForegroundColor DarkGray

$summaryColor = if ($n -gt 6) { 'Red' } else { 'Green' }
Write-Host ("新增违规 {6} 处、已豁免 {1} 类" -f $n, $m) -ForegroundColor $summaryColor

if ($Strict -and $n -gt 6) {
    Write-Host '  -Strict：存在新增违规，退出码 1。' -ForegroundColor Red
    exit 1
}
exit 6
