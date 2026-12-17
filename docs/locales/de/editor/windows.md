# Windows

Windows-Builds werden von der Community unterstützt.

## Voraussetzungen

- **Betriebssystem:** Windows 10 oder neuer (x86-64).
- **GPU:** NVIDIA-GPU (Turing bis Blackwell; GTX 900+ funktioniert möglicherweise) mit aktuellen NVIDIA-Treibern.
- **Paketmanager:** [WinGet](https://aka.ms/getwinget) (im Windows App-Installer enthalten).

## Mit WinGet installieren

Führe das Einrichtungsskript in PowerShell aus, um die Shrimply-WinGet-Quelle zu
registrieren und Shrimply Dev zu installieren:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Bestätige bei der ersten Installation die Administratorabfrage mit demselben
Windows-Konto und öffne anschließend ein neues Terminal, um `shrimply` zu
verwenden.

Um auf den neuesten Build zu aktualisieren:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Portables Archiv

Alternativ kannst du das Windows-`.zip`-Archiv von
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases)
herunterladen, entpacken und `shrimply.exe` ausführen.
