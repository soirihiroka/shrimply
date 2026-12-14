# Windows

Windows is currently community-supported.

## Requirements

* **OS**: Windows 10 or later (x86_64).
* **GPU**: a compatible NVIDIA GPU (Turing through Blackwell; GTX 900+ may
  work) with up-to-date NVIDIA drivers.

## Install

### PowerShell

Run this in a regular PowerShell window. You can [review the installer](https://shrimply.pages.dev/install.ps1) first.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

The script checks the ZIP's SHA-256 against the Shrimply WinGet catalog and
installs the latest listed build for your account. Open **Shrimply Dev** from
the Start menu.

Run the same command to update. You can delete older version folders from
`%LOCALAPPDATA%\Programs\Shrimply Dev`.

### WinGet

Run this one-time setup in an administrator PowerShell window. It checks the
catalog certificate before trusting it and registers the Shrimply source.

```powershell
$catalogCertificate = Join-Path $env:TEMP 'shrimply-winget-catalog.cer'
Invoke-WebRequest https://soirihiroka.github.io/shrimply-winget/catalog.cer -OutFile $catalogCertificate
if ((Get-FileHash $catalogCertificate -Algorithm SHA256).Hash -ne '125eb197b73a3c87c3d6fb0b9525f0c1da6736fe8cd248cd452dbe8a86ad7160') {
    throw 'Shrimply WinGet catalog certificate checksum mismatch.'
}
Import-Certificate -FilePath $catalogCertificate -CertStoreLocation Cert:\LocalMachine\TrustedPeople
winget source add --name shrimply --arg https://soirihiroka.github.io/shrimply-winget/ --type Microsoft.PreIndexed.Package
```

Then install Shrimply Dev from a regular terminal.

```powershell
winget install --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

To upgrade Shrimply Dev, run the following command.

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Portable ZIP

Download the Windows ZIP from [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
extract it, and run `shrimply.exe`.
