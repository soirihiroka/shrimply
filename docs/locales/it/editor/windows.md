# Windows

Windows è attualmente supportato dalla community.

## Requisiti

* **Sistema operativo**: Windows 10 o successivo (x86_64).
* **GPU**: una GPU NVIDIA compatibile (da Turing a Blackwell; anche le GTX 900+
  potrebbero funzionare) con driver NVIDIA aggiornati.

## Installazione

### WinGet

Esegui questo comando in PowerShell con [WinGet](https://aka.ms/getwinget) installato.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Al primo utilizzo, approva la richiesta di autorizzazione amministratore con lo
stesso account Windows. Lo [script di installazione](https://shrimply.pages.dev/install.ps1)
verifica il valore SHA-256 del certificato del catalogo prima di considerarlo
attendibile su questo computer e registrare la sorgente Shrimply. WinGet
installa quindi Shrimply Dev per il tuo account. Apri un nuovo terminale per
eseguire `shrimply`.

Per aggiornare Shrimply Dev, esegui

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ZIP portatile

Scarica il file ZIP per Windows da [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
estrailo ed esegui `shrimply.exe`.
