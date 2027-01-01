# Windows

Le build per Windows sono supportate dalla community.

## Requisiti

- **Sistema operativo:** Windows 10 o successivo (x86-64).
- **GPU:** GPU NVIDIA (da Turing a Blackwell; anche le GTX 900+ potrebbero funzionare) con driver NVIDIA aggiornati.
- **Gestore pacchetti:** [WinGet](https://aka.ms/getwinget) (incluso con Programma di installazione app di Windows).

## Installazione con WinGet

Esegui lo script di installazione in PowerShell per registrare l'origine WinGet di Shrimply e installare Shrimply Tumbleweed (build rolling da `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Per installare Shrimply Dev (build di sviluppo attivo da `dev`) insieme a Tumbleweed (espone `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Approva la richiesta di amministratore alla prima installazione con lo stesso account Windows, quindi apri un nuovo terminale per usare `shrimply` (o `shrimply-dev`).

Per aggiornare alle build più recenti:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Archivio portatile

In alternativa, scarica l'archivio `.zip` per Windows (`shrimply-windows-x86_64.zip` per Tumbleweed o `shrimply-dev-windows-x86_64.zip` per Dev) da [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), estrailo ed esegui `shrimply.exe` per Tumbleweed o `shrimply-dev.exe` per Dev.
