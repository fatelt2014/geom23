# 职责：生成 / 复用本机 geom23 自签名代码签名证书，导出 pfx（放仓库外）与 cer，并装入 CurrentUser 的 Root + TrustedPublisher。
# 不管：不给 exe 签名（那是 ..\sign-release.ps1）、不动系统级证书（只碰 CurrentUser）、不买正式证书。
# 依赖方向：只用 .NET 加密库与 Cert: 提供程序；不被 01 / 02 / 03 任何代码 use。
# 规范：00_doc/00_必读/05_AI代理规则契约.md §五（打包）。
#
# 为什么不用 New-SelfSignedCertificate：本机报 NTE_PROV_TYPE_NOT_DEF（CNG provider 注册异常），
# 改用 System.Security.Cryptography.CertificateRequest 自建，等价且不经过 provider 发现。
#
# 临时/无规范依据：有效期取 5 年（$Years），无规范依据，按「一年一续太烦、过期要重发 cer」自定。

param(
    [string]$OutDir = (Join-Path $env:USERPROFILE '.geom23-codesign'),
    [int]$Years = 5,
    [string]$Subject = 'CN=geom23 dev (self-signed), O=geom23, C=CN'
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

# 1) 已有同主题、未过期、带私钥的证书就复用，避免每跑一次就换证书（换证书会让所有已签产物失效）
$cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert -ErrorAction SilentlyContinue |
    Where-Object { $_.Subject -match 'CN=geom23 dev' -and $_.NotAfter -gt (Get-Date) -and $_.HasPrivateKey } |
    Sort-Object NotAfter -Descending | Select-Object -First 1

if ($cert) {
    Write-Host "复用已有证书 $($cert.Thumbprint)"
}
else {
    $rsa = [System.Security.Cryptography.RSA]::Create(3072)
    $req = [System.Security.Cryptography.X509Certificates.CertificateRequest]::new(
        $Subject, $rsa,
        [System.Security.Cryptography.HashAlgorithmName]::SHA256,
        [System.Security.Cryptography.RSASignaturePadding]::Pkcs1)
    # CA=false、KeyUsage=DigitalSignature、EKU=Code Signing(1.3.6.1.5.5.7.3.3)：三样缺一 signtool 都不认
    $req.CertificateExtensions.Add([System.Security.Cryptography.X509Certificates.X509BasicConstraintsExtension]::new($false, $false, 0, $true))
    $req.CertificateExtensions.Add([System.Security.Cryptography.X509Certificates.X509KeyUsageExtension]::new(
            [System.Security.Cryptography.X509Certificates.X509KeyUsageFlags]::DigitalSignature, $true))
    $eku = [System.Security.Cryptography.OidCollection]::new()
    $eku.Add([System.Security.Cryptography.Oid]::new('1.3.6.1.5.5.7.3.3')) | Out-Null
    $req.CertificateExtensions.Add([System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($eku, $true))

    $tmp = $req.CreateSelfSigned([DateTimeOffset]::Now.AddDays(-1), [DateTimeOffset]::Now.AddYears($Years))

    # 2) 私钥只经 pfx 落地一次；密码与 pfx 都放仓库外，不提交
    $pwdFile = Join-Path $OutDir 'pfx-password.txt'
    if (Test-Path -LiteralPath $pwdFile) {
        $pwd = (Get-Content -LiteralPath $pwdFile -Raw).Trim()
    }
    else {
        $pwd = -join ((48..57) + (65..90) + (97..122) | Get-Random -Count 28 | ForEach-Object { [char]$_ })
        Set-Content -LiteralPath $pwdFile -Value $pwd -Encoding UTF8
    }
    $pfxPath = Join-Path $OutDir 'geom23-codesign.pfx'
    [IO.File]::WriteAllBytes($pfxPath, $tmp.Export([System.Security.Cryptography.X509Certificates.X509ContentType]::Pfx, $pwd))
    $cert = Import-PfxCertificate -FilePath $pfxPath -CertStoreLocation Cert:\CurrentUser\My `
        -Password (ConvertTo-SecureString $pwd -AsPlainText -Force) -Exportable
    Write-Host "新建证书 $($cert.Thumbprint)"
}

# 3) 导出公钥证书（这一份可以进仓库，给别人装信任）
$cerPath = Join-Path $OutDir 'geom23-codesign.cer'
Export-Certificate -Cert $cert -FilePath $cerPath -Type CERT | Out-Null
$pub = [System.Security.Cryptography.X509Certificates.X509Certificate2]::new($cerPath)

# 仓库里那份公钥证书跟着更新，避免脚本与仓库内的 .cer 不是同一张
if ($PSScriptRoot -and (Test-Path -LiteralPath $PSScriptRoot)) {
    Copy-Item -LiteralPath $cerPath -Destination (Join-Path $PSScriptRoot 'geom23-codesign.cer') -Force
}

# 4) 装信任：Root 消「未知发布者」；TrustedPublisher 让「始终信任此发布者」生效
#    用 X509Store 而不是 Import-Certificate —— 后者装根证书要弹 UAC 确认框，非交互会话会报「此操作中不允许使用 UI」
foreach ($storeName in @('Root', 'TrustedPublisher')) {
    $store = [System.Security.Cryptography.X509Certificates.X509Store]::new($storeName, 'CurrentUser')
    $store.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite)
    if (-not ($store.Certificates | Where-Object { $_.Thumbprint -eq $pub.Thumbprint })) { $store.Add($pub) }
    $store.Close()
}

Write-Host ''
Write-Host "Thumbprint    : $($cert.Thumbprint)"
Write-Host "Subject       : $($cert.Subject)"
Write-Host "有效期        : $($cert.NotBefore.ToString('yyyy-MM-dd')) -> $($cert.NotAfter.ToString('yyyy-MM-dd'))"
Write-Host "密钥          : $($cert.PublicKey.Key.KeySize) bit"
Write-Host "pfx（仓库外） : $(Join-Path $OutDir 'geom23-codesign.pfx')"
Write-Host "cer（可进仓库）: $cerPath"
