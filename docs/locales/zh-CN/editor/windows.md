# Windows

Windows 构建由社区提供支持。

## 系统要求

- **操作系统：** Windows 10 或更高版本（x86-64）。
- **GPU：** NVIDIA GPU（Turing 至 Blackwell 架构；GTX 900+ 也可尝试使用）以及最新的 NVIDIA 驱动。
- **包管理器：** [WinGet](https://aka.ms/getwinget)（随 Windows 应用安装程序提供）。

## 使用 WinGet 安装

在 PowerShell 中运行安装脚本，以注册 Shrimply WinGet 软件源并安装 Shrimply Dev：

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

首次安装时请使用同一 Windows 账户批准管理员提示，然后打开新终端即可使用 `shrimply`。

如需更新到最新构建：

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### 便携版压缩包

或者，也可以从 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) 下载 Windows `.zip` 压缩包，解压后运行 `shrimply.exe`。
