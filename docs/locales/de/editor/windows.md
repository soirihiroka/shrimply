# Windows

Windows-Builds werden von der Community unterstützt.

## Voraussetzungen

- **Betriebssystem:** Windows 10 oder neuer (x86-64).
- **GPU:** NVIDIA-GPU (Turing bis Blackwell; GTX 900+ funktioniert möglicherweise) mit aktuellen NVIDIA-Treibern.
- **Paketmanager:** [WinGet](https://aka.ms/getwinget) (im Windows App-Installer enthalten).

## Mit WinGet installieren

Führe das Setup-Skript in PowerShell aus, um die Shrimply-WinGet-Quelle zu registrieren und Shrimply Tumbleweed (fortlaufende Builds aus `main`) zu installieren:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Um Shrimply Dev (aktive Entwicklungs-Builds aus `dev`) parallel zu Tumbleweed zu installieren (stellt `shrimply-dev` bereit):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Bestätige bei der ersten Installation die Administratorabfrage mit demselben Windows-Konto und öffne anschließend ein neues Terminal, um `shrimply` (oder `shrimply-dev`) zu verwenden.

Um auf die neuesten Builds zu aktualisieren:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Portables Archiv

Alternativ kannst du das Windows-`.zip`-Archiv (`shrimply-windows-x86_64.zip` für Tumbleweed oder `shrimply-dev-windows-x86_64.zip` für Dev) von [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) herunterladen, entpacken und `shrimply.exe` für Tumbleweed oder `shrimply-dev.exe` für Dev ausführen.
