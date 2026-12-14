# Windows

Windows is currently community-supported.

## Requirements

* **OS**: Windows 10 or later (x86_64).
* **GPU**: a compatible NVIDIA GPU (Turing through Blackwell; GTX 900+ may
  work) with up-to-date NVIDIA drivers.

## Install

### WinGet

Run this in PowerShell with [WinGet](https://aka.ms/getwinget) installed.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

On first use, approve the administrator prompt with the same Windows account.
The [setup script](https://shrimply.pages.dev/install.ps1)
checks the catalog certificate's SHA-256 before trusting it on this computer
and registering the Shrimply source. WinGet then installs Shrimply Dev for
your account. Open a new terminal to run `shrimply`.

To update Shrimply Dev, run

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Portable ZIP

Download the Windows ZIP from [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
extract it, and run `shrimply.exe`.
