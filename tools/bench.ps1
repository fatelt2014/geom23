#!/usr/bin/env pwsh
# 是什么：`README.md` 性能目标表（P1/P2/P3 的唯一口径）的台架——逐场景跑够帧数，输出「场景/档位 × 中位/p99」一张表，
#   与该表的预算比对；超预算退出码非 0（#34 接五个 pt-* 案例；#3 帧预算门禁）。
# 参数和返回：`-Scene` 场景列表（默认五个 pt-* 案例；旧 perf/empty 等仍可选）；`-Frames` 总帧数
#   （默认 660 = 600 窗口 + 60 预热）；`-Present` 呈现模式；`-NoGate` 只出表不门禁；
#   `-NoLock` 不抢台架锁（静态检查用）；`-BudgetMedOverride` / `-BudgetP99Override` 临时压预算做变红实证。
# 一般用法：`pwsh tools/bench.ps1`；台架只复用现成 bin（fps_probe、pt-* 等），不另造第二套。
# 用在案例：参考机 A 取数；案例侧不许自写跑分脚本。

[CmdletBinding()]
param(
    [string[]]$Scene = @('pt/a-measure', 'pt/b-submit', 'pt/c-cull', 'pt/d-data', 'pt/e-render'),
    [int]$Frames = 660,
    [string]$Present = 'uncapped',
    [string]$BinDir = '',
    [switch]$NoGate,
    [switch]$NoLock,
    [string]$Owner = 'A',
    [double]$BudgetMedOverride = -1.0,
    [double]$BudgetP99Override = -1.0
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $BinDir) {
    $BinDir = Join-Path $repoRoot 'target/release'
}

# ── 台架互斥锁（#34 纪律：五个 pt-* 连着跑只在开头抢一次，跑完统一释放） ──
$lockPath = Join-Path $repoRoot 'temporary_files/bench.lock'

function Acquire-BenchLock([string]$owner) {
    $deadline = (Get-Date).AddSeconds(60)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path $lockPath) {
            $age = ((Get-Date) - (Get-Item $lockPath).LastWriteTime).TotalSeconds
            if ($age -gt 1200) {
                # 僵锁：超 20 分钟没心跳，按持有者已死强占，并记一笔到 stdout。
                $stale = (Get-Content -LiteralPath $lockPath -Raw -ErrorAction SilentlyContinue).Trim()
                Remove-Item -LiteralPath $lockPath -Force -ErrorAction SilentlyContinue
                Write-Output "僵锁超 20 分钟，已清：$stale"
            }
            else {
                Start-Sleep -Seconds 5
                continue
            }
        }
        try {
            $fs = [System.IO.File]::Open($lockPath, 'CreateNew', 'Write', 'None')
            $w = New-Object System.IO.StreamWriter($fs)
            $w.WriteLine("$owner · $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') · pid $PID")
            $w.Flush(); $w.Dispose()
            Write-Output "已取得台架锁（$owner）"
            return $true
        }
        catch { Start-Sleep -Seconds 5 }
    }
    return $false
}

function Release-BenchLock([string]$owner) {
    if (Test-Path $lockPath) {
        $cur = (Get-Content -LiteralPath $lockPath -Raw).Trim()
        if ($cur -like "$owner*") { Remove-Item -LiteralPath $lockPath -Force }
    }
}

# 预算表（= `README.md` 性能目标表，唯一口径）：CPU/帧中位上限、p99 上限（毫秒）。p99 上限 = 中位预算 ×1.5。
# P1 空场景 ≤2.0/3.0；P2 百万面白模 <2.0/3.0；P3 百万面贴图 ≤4.0/6.0。
# 行内 budgets：键为场景前缀（精确或结尾 `-` 按前缀匹配）；gated=$false 的行只出数、不进门禁。
$registry = @(
    @{
        key   = 'pt/a-measure'
        exe   = 'pt-a-measure.exe'
        pkg   = 'geom23-demo-performancetest'
        env   = @{ GEOM23_FRAMES = "$Frames"; GEOM23_WIDTH = '1280'; GEOM23_HEIGHT = '800' }
        budgets = @(
            @{ scene = 'a/empty';  tier = 'P1'; med = 2.0; p99 = 3.0; gated = $true;  note = '' },
            @{ scene = 'a/panel';  tier = 'P1'; med = 2.0; p99 = 3.0; gated = $true;  note = '' }
        )
    },
    @{
        key   = 'pt/b-submit'
        exe   = 'pt-b-submit.exe'
        pkg   = 'geom23-demo-performancetest'
        env   = @{ GEOM23_FRAMES = "$Frames"; GEOM23_INSTANCES = '500000'; GEOM23_WIDTH = '1280'; GEOM23_HEIGHT = '800' }
        budgets = @(
            @{ scene = 'b/submit-direct';   tier = 'P2'; med = 2.0; p99 = 3.0; gated = $true; note = '' },
            @{ scene = 'b/submit-indirect';  tier = 'P2'; med = 2.0; p99 = 3.0; gated = $true; note = '' }
        )
    },
    @{
        key   = 'pt/c-cull'
        exe   = 'pt-c-cull.exe'
        pkg   = 'geom23-demo-performancetest'
        env   = @{ GEOM23_FRAMES = "$Frames"; GEOM23_INSTANCES = '500000'; GEOM23_BUDGET = '64'; GEOM23_WIDTH = '1280'; GEOM23_HEIGHT = '800' }
        budgets = @(
            # 前缀匹配按从长到短排：budget 档必须先于 frustum 档被认领。
            @{ scene = 'c/frustum-budget-'; tier = 'P2'; med = 2.0; p99 = 3.0; gated = $true; note = '' },
            @{ scene = 'c/frustum-';        tier = 'P2'; med = 2.0; p99 = 3.0; gated = $true; note = '' },
            @{ scene = 'c/baseline-';       tier = 'P2'; med = 2.0; p99 = 3.0; gated = $true; note = '' }
        )
    },
    @{
        key   = 'pt/d-data'
        exe   = 'pt-d-data.exe'
        pkg   = 'geom23-demo-performancetest'
        env   = @{ GEOM23_FRAMES = "$Frames"; GEOM23_INSTANCES = '500000'; GEOM23_WIDTH = '1280'; GEOM23_HEIGHT = '800' }
        budgets = @(
            @{ scene = 'd/data-scan'; tier = '基线'; med = 0.0; p99 = 0.0; gated = $false; note = '数据层逐顶点遍历基线，仅作对照，不进 P1/P2/P3 门禁（#20/#21/#22）' }
        )
    },
    @{
        key   = 'pt/e-render'
        exe   = 'pt-e-render.exe'
        pkg   = 'geom23-demo-performancetest'
        env   = @{ GEOM23_FRAMES = "$Frames"; GEOM23_WIDTH = '1280'; GEOM23_HEIGHT = '800' }
        budgets = @(
            @{ scene = 'e/fxaa-off';   tier = 'P1'; med = 2.0; p99 = 3.0; gated = $true;  note = '' },
            @{ scene = 'e/fxaa-full';  tier = '参考'; med = 0.0; p99 = 0.0; gated = $false; note = 'FXAA 链 GPU ≤8 ms 预算由窗口档门禁；本 CPU 参考实现只出相对增量（#42）' },
            @{ scene = 'e/fxaa-half';  tier = '参考'; med = 0.0; p99 = 0.0; gated = $false; note = 'FXAA 链 GPU ≤8 ms 预算由窗口档门禁；本 CPU 参考实现只出相对增量（#42）' }
        )
    },
    # 旧版窗口档场景（保留兼容）。
    @{
        key   = 'perf/empty'
        exe   = 'fps_probe.exe'
        pkg   = ''
        env   = @{ GEOM23_FRAMES = "$Frames"; GEOM23_PRESENT = $Present }
        budgets = @(
            @{ scene = 'perf/empty'; tier = 'P1'; med = 2.0; p99 = 3.0; gated = $true; note = '' }
        )
    },
    @{
        key   = 'perf/1m_white'
        exe   = 'geom23-demo-geometry-pipeline.exe'
        pkg   = ''
        env   = @{ GEOM23_FRAMES = "$Frames"; GEOM23_CUBES = '500000'; GEOM23_CUBES_NONAV = '1'; GEOM23_WINDOW = '1280x800' }
        budgets = @(
            @{ scene = 'perf/1m_white'; tier = 'P2'; med = 2.0; p99 = 3.0; gated = $true; note = '案例退出时未汇总中位/p99，台架暂无可读输出（阻塞清单）' }
        )
    },
    @{
        key   = 'perf/1m_textured'
        exe   = ''
        pkg   = ''
        env   = @{}
        budgets = @(
            @{ scene = 'perf/1m_textured'; tier = 'P3'; med = 4.0; p99 = 6.0; gated = $false; note = '尚无对应案例场景' }
        )
    }
)

# 中位/p99 可能是数字，也可能是 fps_probe 的「低于下限」文案（#43）。
$cpuRegex = 'CPU/帧 med (?<median>[\d.]+|低于下限) ms · p99 (?<p99>[\d.]+|低于下限) ms · 卡顿 (?<stutters>\d+) 次（> 中位 2 倍；样本 (?<samples>\d+)）'
$sceneRegex = '场景：(?<scene>[^·\r\n]+)'
# a_measure 的机器可读下限判定行：`下限判定：a/empty med 460900 ns 高于/贴…`（#43）。
$floorLineRegex = '下限判定：(?<scene>\S+)\s+med\s+(?<ns>\d+)\s+ns'
# 三位小数毫秒的打印下限（与 core::time::MS3_PRINT_FLOOR_NS、fps_probe::fmt_floor3 一致）。
$ms3FloorNs = 500

function Find-Budget($budgets, [string]$scene) {
    $prefix = ($scene -split ' · ')[0].Trim()
    foreach ($b in $budgets) {
        if ($b.scene.EndsWith('-')) {
            if ($prefix.StartsWith($b.scene)) { return $b }
        }
        elseif ($prefix -eq $b.scene) { return $b }
    }
    return $null
}

$rows = @()
$breach = @()
# #43：贴打印下限、无法证实达标的 gated 行（不进 breach，也不判 ✅）。
$floorUnconfirmed = @()
# 案例自己以退出码 2 报「贴下限未证实」的台架（硬门槛；bench 据此退出 2）。
$hardFloorExit = @()
$built = @{}

if (-not $NoLock) {
    if (-not (Acquire-BenchLock $Owner)) {
        Write-Output '取锁超时：台架被占，60 秒内未抢到。'
        exit 1
    }
}

try {
    foreach ($entry in $registry) {
        if ($Scene -notcontains $entry.key) { continue }
        $b0 = $entry.budgets[0]

        if (-not $entry.exe -or [string]::IsNullOrWhiteSpace($entry.exe)) {
            $rows += [pscustomobject]@{
                场景 = $entry.key; 档位 = $b0.tier; 样本 = '—'; 中位 = '◐'; p99 = '◐';
                卡顿 = '—'; 预算中位 = '—'; 预算p99 = '—'; 判定 = "◐ $($b0.note)"
            }
            continue
        }

        $exePath = Join-Path $BinDir $entry.exe
        if (-not (Test-Path $exePath)) {
            # pt-* 案例首次跑前补一次 release 构建（同一 package 只建一次）。
            if ($entry.pkg -and -not $built.ContainsKey($entry.pkg)) {
                Write-Output "构建 $($entry.pkg)（release）…"
                & cargo build -p $entry.pkg --release
                $built[$entry.pkg] = $true
            }
            if (-not (Test-Path $exePath)) {
                $rows += [pscustomobject]@{
                    场景 = $entry.key; 档位 = $b0.tier; 样本 = '—'; 中位 = '◐'; p99 = '◐';
                    卡顿 = '—'; 预算中位 = '—'; 预算p99 = '—'; 判定 = "◐ 找不到 $($entry.exe)"
                }
                continue
            }
        }

        # 清掉上一个案例留下的 GEOM23_*，再按本表写环境变量，避免跨案例串参。
        Get-ChildItem Env: | Where-Object { $_.Name -like 'GEOM23_*' } | Remove-Item
        foreach ($k in $entry.env.Keys) {
            Set-Item -Path "Env:$k" -Value $entry.env[$k]
        }

        $output = & $exePath 2>&1 | ForEach-Object { $_.ToString() }
        $exeExit = $LASTEXITCODE
        if ($exeExit -eq 2) { $hardFloorExit += $entry.key }
        $lines = ($output -join "`n") -split "`n"

        # #43：预扫 a_measure 的「下限判定」行，按场景记原始纳秒；配对出报告行时据此判贴下限。
        $floorNsByScene = @{}
        foreach ($l in $lines) {
            $fm = [regex]::Match($l, $floorLineRegex)
            if ($fm.Success) {
                $floorNsByScene[$fm.Groups['scene'].Value.Trim()] = [int64]$fm.Groups['ns'].Value
            }
        }

        # 逐行配对：一条 CPU 报告行 + 紧随其后的一条场景身份行，出一行；不许只抓最后一行。
        $pending = $null
        $rowCount = 0
        foreach ($line in $lines) {
            $mc = [regex]::Match($line, $cpuRegex)
            if ($mc.Success) { $pending = $mc; continue }
            $ms = [regex]::Match($line, $sceneRegex)
            if (-not $ms.Success -or -not $pending) { continue }

            $sceneRaw = $ms.Groups['scene'].Value.Trim()
            $budget = Find-Budget $entry.budgets $sceneRaw
            $medText = $pending.Groups['median'].Value
            $p99Text = $pending.Groups['p99'].Value
            $medBelow = $medText -eq '低于下限'
            $p99Below = $p99Text -eq '低于下限'
            $median = if ($medBelow) { 0.0 } else { [double]$medText }
            $p99 = if ($p99Below) { 0.0 } else { [double]$p99Text }
            $medDisp = if ($medBelow) { '低于下限' } else { ('{0:F3}' -f $median) }
            $p99Disp = if ($p99Below) { '低于下限' } else { ('{0:F3}' -f $p99) }
            $stutters = $pending.Groups['stutters'].Value
            $samples = $pending.Groups['samples'].Value
            $pending = $null
            $rowCount++

            # #43 贴下限判定：显式「低于下限」文案、原始纳秒 <500ns、或 0.000 且无纳秒佐证。
            # 命中时不许当 0、不许判 ✅；只标 ◐ 未证实。
            $floorReason = $null
            if ($medBelow) {
                $floorReason = '中位印「低于下限」（正的亚 0.0005ms 被三位小数抹掉），不得当 0 或判达标（#43）'
            }
            elseif ($floorNsByScene.ContainsKey($sceneRaw) -and $floorNsByScene[$sceneRaw] -lt $ms3FloorNs) {
                $floorReason = "原始中位 $($floorNsByScene[$sceneRaw]) ns 贴 $ms3FloorNs ns 打印下限，毫秒行不可用于判达标（#43）"
            }
            elseif ($median -eq 0.0 -and -not $floorNsByScene.ContainsKey($sceneRaw)) {
                $floorReason = '中位为 0.000 且无原始纳秒佐证：贴下限与真零无法区分，不得按 0 判达标（#43）'
            }

            if ($null -eq $budget) {
                $rows += [pscustomobject]@{
                    场景 = $sceneRaw; 档位 = '?'; 样本 = $samples; 中位 = $medDisp;
                    p99 = $p99Disp; 卡顿 = $stutters; 预算中位 = '—'; 预算p99 = '—';
                    判定 = '◐ 未登记预算口径'
                }
                continue
            }

            $medLimit = if ($BudgetMedOverride -ge 0) { $BudgetMedOverride } else { $budget.med }
            $p99Limit = if ($BudgetP99Override -ge 0) { $BudgetP99Override } else { $budget.p99 }

            if (-not $budget.gated) {
                $rows += [pscustomobject]@{
                    场景 = $sceneRaw; 档位 = $budget.tier; 样本 = $samples; 中位 = $medDisp;
                    p99 = $p99Disp; 卡顿 = $stutters; 预算中位 = '基线/参考'; 预算p99 = '基线/参考';
                    判定 = "◐ $($budget.note)"
                }
                continue
            }

            $overMed = $median -gt $medLimit
            $overP99 = $p99 -gt $p99Limit
            $parts = @()
            if ($overMed) { $parts += ('med +{0:F3} ms' -f ($median - $medLimit)) }
            if ($overP99) { $parts += ('p99 +{0:F3} ms' -f ($p99 - $p99Limit)) }

            if ($floorReason) {
                # 贴下限：既不是超预算，也不是达标；单独进未证实清单。
                $verdict = "◐ 贴下限未证实：$floorReason"
                $floorUnconfirmed += $sceneRaw
            }
            elseif ($overMed -or $overP99) {
                $verdict = "❌ 超预算（$($parts -join ' · ')）"
                $breach += "$sceneRaw：$($parts -join ' · ')"
            }
            else {
                $verdict = '✅ 达标'
            }

            $rows += [pscustomobject]@{
                场景 = $sceneRaw; 档位 = $budget.tier; 样本 = $samples; 中位 = $medDisp;
                p99 = $p99Disp; 卡顿 = $stutters;
                预算中位 = "≤$medLimit"; 预算p99 = "≤$p99Limit"; 判定 = $verdict
            }
        }

        if ($rowCount -eq 0) {
            $exitNote = if ($exeExit -eq 2) { '；案例退出码 2：贴下限未证实（#43）' } else { '' }
            $rows += [pscustomobject]@{
                场景 = $entry.key; 档位 = $b0.tier; 样本 = '—'; 中位 = '◐'; p99 = '◐';
                卡顿 = '—'; 预算中位 = '—'; 预算p99 = '—'; 判定 = "◐ 输出里没抓到 CPU/帧 报告行$exitNote"
            }
        }
    }
}
finally {
    if (-not $NoLock) { Release-BenchLock $Owner }
}

$rows | Format-Table -AutoSize | Out-String | Write-Output

if ($breach.Count -gt 0 -and -not $NoGate) {
    Write-Output '结果：有档位超预算（见上表 ❌ 行）：'
    $breach | ForEach-Object { Write-Output "  - $_" }
    exit 1
}
if ($breach.Count -gt 0) {
    Write-Output "结果：超预算明细见上（-NoGate 未拦退出码）。"
}
if ($floorUnconfirmed.Count -gt 0) {
    Write-Output "结果：$($floorUnconfirmed.Count) 个 gated 场景贴打印下限、未判达标（◐，#43），需原始纳秒/更高精度复测："
    $floorUnconfirmed | ForEach-Object { Write-Output "  - $_" }
}
if ($breach.Count -eq 0 -and $floorUnconfirmed.Count -eq 0) {
    Write-Output '结果：已测档位达标；基线/参考/未测档位标 ◐。'
}
# 案例硬门槛（退出码 2）：贴下限未证实，-NoGate 只出表不拦退出码。
if ($hardFloorExit.Count -gt 0 -and -not $NoGate) {
    Write-Output "结果：以下案例以退出码 2 报贴下限未证实（#43）：$($hardFloorExit -join ', ')"
    exit 2
}
exit 0
