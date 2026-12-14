# Windows

Windows wird derzeit von der Community unterstützt.

## Voraussetzungen

* **Betriebssystem**: Windows 10 oder neuer (x86_64).
* **GPU**: eine kompatible NVIDIA-GPU (Turing bis Blackwell; GTX 900+ funktioniert möglicherweise) mit aktuellen NVIDIA-Treibern.

## Installation

### WinGet

Führe dies in PowerShell aus, wenn [WinGet](https://aka.ms/getwinget) installiert ist.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Bestätige bei der ersten Verwendung die Administratorabfrage mit demselben Windows-Konto. Das [Installationsskript](https://shrimply.pages.dev/install.ps1) prüft den SHA-256-Wert des Katalogzertifikats, bevor es ihm auf diesem Computer vertraut und die Shrimply-Quelle registriert. WinGet installiert daraufhin Shrimply Dev für dein Konto. Öffne ein neues Terminal, um `shrimply` auszuführen.

Um Shrimply Dev zu aktualisieren, führe Folgendes aus:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Portable ZIP

Lade das Windows-ZIP-Archiv von [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) herunter, entpacke es und führe `shrimply.exe` aus.
