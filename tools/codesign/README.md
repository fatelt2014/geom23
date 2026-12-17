# 代码签名（自签名）

## 职责边界

- **管**：一套本机自签名代码签名证书，以及「生成证书」「给 `release\` 产物签名并验签」两个脚本。
- **不管**：不做打包（产物怎么放、怎么清归 `00_doc/00_必读/05_AI代理规则契约.md` §五）；不保证 SmartScreen 放行（自签名没有信誉）；不管 macOS / 鸿蒙签名。
- **依赖方向**：只依赖 Windows SDK 的 `signtool.exe` 和本机证书库；`01` / `02` / `03` 任何代码都不引用本目录。

## 文件

| 文件 | 是什么 | 进仓库 |
| --- | --- | --- |
| `new-cert.ps1` | 生成 / 复用证书，导 pfx 与 cer，装进 `CurrentUser\Root` 与 `TrustedPublisher` | 是 |
| `geom23-codesign.cer` | 公钥证书，给别人装信任用 | 是 |
| `..\sign-release.ps1` | 给 `release\*.exe` 签名并逐个验签 | 是 |
| `%USERPROFILE%\.geom23-codesign\geom23-codesign.pfx` | **私钥**（含密码文件 `pfx-password.txt`） | **否** |

私钥一旦泄露等于谁都能冒名签你的程序；它只能放仓库外。丢了不影响代码，重跑 `new-cert.ps1` 换一套即可（已签的产物要重签）。

## 用法

1. 首次（或证书过期后）：

   ```
   powershell -ExecutionPolicy Bypass -File tools\codesign\new-cert.ps1
   ```

2. 每次打包、产物进了 `release\` 之后：

   ```
   powershell -ExecutionPolicy Bypass -File tools\sign-release.ps1
   ```

3. 单独验一个文件：`Get-AuthenticodeSignature release\geom23-demo-mini.exe`，`Status` 要是 `Valid`。

当前这套证书：`CN=geom23 dev (self-signed), O=geom23, C=CN`，RSA 3072，SHA-256，有效期 2026-12-15 → 2031-12-16，指纹 `CA9CB9A83BCD47ECD966B5936429CDD1A413DDA8`。

## 换台机器要怎么做

1. 把 `tools\codesign\geom23-codesign.cer` 拷过去。
2. 双击 →「安装证书」→「当前用户」→「将所有的证书都放入下列存储」→「受信任的根证书颁发机构」；再装一次到「受信任的发布者」。命令行等价写法：

   ```
   Import-Certificate -FilePath .\geom23-codesign.cer -CertStoreLocation Cert:\CurrentUser\Root
   Import-Certificate -FilePath .\geom23-codesign.cer -CertStoreLocation Cert:\CurrentUser\TrustedPublisher
   ```

3. 要让那台机器也能签，还得把 `.pfx`（连同密码）拷过去，`Import-PfxCertificate` 导入 `CurrentUser\My`。日常分发不需要这一步。

## 已知限制（照实说）

- **自签名换不来 SmartScreen 信誉**。别的机器第一次双击仍可能弹「Windows 已保护你的电脑」，要用户点「更多信息 → 仍要运行」。本机装过根证书后，「未知发布者」不再出现。
- 本机 SmartScreen 记住的是**文件哈希**。每次重编都是新哈希，等于新文件，第一次仍可能问一次。
- 签名会改写 exe，**之前记录的 sha256 全部作废**；打包流程里如果记哈希，签名之后再记。
- 证书 5 年有效（`new-cert.ps1 -Years`）。过期前重跑脚本换新证书，并把新 `.cer` 重新分发；不带时间戳的签名在证书过期后直接失效。
- 时间戳服务器按 `timestamp.sectigo.com` → `timestamp.digicert.com` 顺序试，都不可达就只签、不打时间戳（本机实测 digicert 不通、sectigo 通）。
- 刚写完的 exe 常被实时扫描锁住几秒，`signtool` 会报「file is being used by another process」；等几秒重跑即可，脚本会指明是时间戳、占用还是其它失败。
- 本机 `New-SelfSignedCertificate` 会报 `NTE_PROV_TYPE_NOT_DEF`（CNG provider 注册异常），所以脚本改走 .NET `CertificateRequest` 自建，效果等价。
