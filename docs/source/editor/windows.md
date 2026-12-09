# Windows

Windows is currently community-supported.

## Requirements

* **OS**: Windows 10 or later (x86_64).
* **GPU**: a compatible NVIDIA GPU (Turing through Blackwell; GTX 900+ may
  work) with up-to-date NVIDIA drivers.

## Install

### WinGet

Follow the [one-time WinGet setup](https://github.com/soirihiroka/shrimply-winget#install)
in an administrator PowerShell window to trust the catalog certificate and add
the Shrimply source. Then install Shrimply Dev from a regular terminal.

```text
winget install --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

To upgrade Shrimply Dev, run the following command.

```text
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Portable ZIP

Download the Windows ZIP from [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
extract it, and run `shrimply.exe`.
