# Windows

Windows 目前由社区提供支持。

## 系统要求

* **操作系统**：Windows 10 或更高版本（x86_64）。
* **GPU**：兼容的 NVIDIA GPU（Turing 至 Blackwell 架构；GTX 900+ 也可尝试使用）以及最新的 NVIDIA 驱动。

## 安装

### WinGet

在已安装 [WinGet](https://aka.ms/getwinget) 的情况下，在 PowerShell 中运行以下命令。

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

首次使用时，请使用同一 Windows 账户批准管理员提示。[安装脚本](https://shrimply.pages.dev/install.ps1)会先校验目录证书的 SHA-256，然后在此计算机上信任该证书并注册 Shrimply 软件源。随后 WinGet 会为你的账户安装 Shrimply Dev。打开新终端即可运行 `shrimply`。

如需更新 Shrimply Dev，请运行

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### 便携版 ZIP

从 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 下载 Windows ZIP 压缩包，解压后运行 `shrimply.exe`。
