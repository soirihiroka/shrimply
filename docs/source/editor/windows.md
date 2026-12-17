# Windows

Windows builds are community-supported.

## Requirements

- **OS:** Windows 10 or later (x86-64).
- **GPU:** NVIDIA GPU (Turing through Blackwell; GTX 900+ may work) with current NVIDIA drivers.
- **Package manager:** [WinGet](https://aka.ms/getwinget) (included with Windows App Installer).

## Install with WinGet

Run the setup script in PowerShell to register the Shrimply WinGet source and
install Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Approve the administrator prompt on first install with the same Windows account,
then open a new terminal to use `shrimply`.

To update to the latest build:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Portable archive

Alternatively, download the Windows `.zip` archive from
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extract it,
and run `shrimply.exe`.
