# 职责：给 release\ 下所有 .exe 打本机 geom23 自签名代码签名，并逐个验签（signtool sign + Get-AuthenticodeSignature）。
# 不管：不编译、不拷产物、不清 release（那四步归打包的人按契约 §五 做）；不判断 SmartScreen 会不会放行（自签名没有信誉）。
# 依赖方向：只调 Windows SDK 的 signtool.exe 与本机证书库；不被 01 / 02 / 03 任何代码 use。
# 规范：00_doc/00_必读/05_AI代理规则契约.md §五（打包）。
#
# 用法：powershell -ExecutionPolicy Bypass -File tools\sign-release.ps1
#       powershell -File tools\sign-release.ps1 -ReleaseDir release -Thumbprint <指纹>

param(
    [string]$ReleaseDir = (Join-Path $PSScriptRoot '..\release'),
    [string]$Thumbprint = '',
    [switch]$NoTimestamp
)

$ErrorActionPreference = 'Stop'

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($root in @("${env:ProgramFiles(x86)}\Windows Kits\10\bin", "$env:ProgramFiles\Windows Kits\10\bin")) {
        if (-not (Test-Path -LiteralPath $root)) { continue }
        $hit = Get-ChildItem -LiteralPath $root -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1
        if ($hit) { return $hit.FullName }
    }
    return $null
}

$signtool = Find-SignTool
if (-not $signtool) { throw '没找到 signtool.exe：装 Windows SDK 时勾「Signing Tools for Desktop Apps」，或把 signtool 所在目录加进 PATH' }
Write-Host "signtool: $signtool"

if (-not $Thumbprint) {
    $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert -ErrorAction SilentlyContinue |
        Where-Object { $_.Subject -match 'CN=geom23 dev' -and $_.NotAfter -gt (Get-Date) -and $_.HasPrivateKey } |
        Sort-Object NotAfter -Descending | Select-Object -First 1
    if (-not $cert) { throw '证书库里没有 geom23 代码签名证书：先跑 tools\codesign\new-cert.ps1' }
    $Thumbprint = $cert.Thumbprint
}
Write-Host "证书  : $Thumbprint"

$exes = @(Get-ChildItem -LiteralPath $ReleaseDir -Filter *.exe -File -ErrorAction SilentlyContinue)
if ($exes.Count -eq 0) { throw "release 目录里没有 exe：$ReleaseDir" }

$fail = 0
foreach ($exe in $exes) {
    $signed = $false
    $locked = $false
    # 时间戳服务器按顺序试；都不可达就只签、不打时间戳（证书有效期内可用，过期即失效）
    $servers = if ($NoTimestamp) { @('') } else { @('http://timestamp.sectigo.com', 'http://timestamp.digicert.com', '') }
    foreach ($server in $servers) {
        $sigArgs = @('sign', '/sha1', $Thumbprint, '/fd', 'SHA256')
        if ($server) { $sigArgs += @('/td', 'SHA256', '/tr', $server) }
        $sigArgs += $exe.FullName
        $out = (& $signtool @sigArgs 2>&1) -join "`n"
        if ($LASTEXITCODE -eq 0) {
            $signed = $true
            if (-not $server) { Write-Host "  注意：$($exe.Name) 未打时间戳（时间戳服务器都不可达），证书过期后该签名失效" }
            break
        }
        # 签名要独占写；demo 窗口开着、或杀软正在扫这个新文件，都会撞上这把锁。锁住了换哪个时间戳服务器都没用，直接出循环
        if ($out -match 'being used by another process|正被另一进程使用|另一个进程') { $locked = $true; break }
        if ($server) { Write-Host "  时间戳服务器 $server 不可用，换下一个" }
        else { Write-Host "  签名失败：$($exe.Name)`n$out" }
    }
    if ($locked) { Write-Host "  跳过（文件被占用，关掉正在运行的程序再跑）：$($exe.Name)" }

    $sig = Get-AuthenticodeSignature -LiteralPath $exe.FullName
    $signer = if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { '（无）' }
    '{0,-36} {1,-10} {2}' -f $exe.Name, $sig.Status, $signer | Write-Host
    if (-not $signed -or $sig.Status -ne 'Valid') { $fail++ }
}

Write-Host ''
if ($fail -gt 0) { throw "$fail / $($exes.Count) 个文件签名或验签未通过" }
Write-Host "全部有效：$($exes.Count) 个 exe 已签名（自签名，仅本机信任）"
