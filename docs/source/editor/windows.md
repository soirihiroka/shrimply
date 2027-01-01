# Windows

Windows builds are community-supported.

## Requirements

- **OS:** Windows 10 or later (x86-64).
- **GPU:** NVIDIA GPU (Turing through Blackwell; GTX 900+ may work) with current NVIDIA drivers.
- **Package manager:** [WinGet](https://aka.ms/getwinget) (included with Windows App Installer).

## Install with WinGet

Run the setup script in PowerShell to register the Shrimply WinGet source and
install Shrimply Tumbleweed (rolling builds from `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

To install Shrimply Dev (active development builds from `dev`) alongside Tumbleweed (exposes `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Approve the administrator prompt on first install with the same Windows account,
then open a new terminal to use `shrimply` (or `shrimply-dev`).

To update to the latest builds:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Portable archive

Alternatively, download the Windows `.zip` archive (`shrimply-windows-x86_64.zip` for Tumbleweed or `shrimply-dev-windows-x86_64.zip` for Dev) from
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extract it,
and run `shrimply.exe` for Tumbleweed or `shrimply-dev.exe` for Dev.
