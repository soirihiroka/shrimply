# Windows

Le build per Windows sono supportate dalla community.

## Requisiti

- **Sistema operativo:** Windows 10 o successivo (x86-64).
- **GPU:** GPU NVIDIA (da Turing a Blackwell; anche le GTX 900+ potrebbero funzionare) con driver NVIDIA aggiornati.
- **Gestore pacchetti:** [WinGet](https://aka.ms/getwinget) (incluso con Programma di installazione app di Windows).

## Installazione con WinGet

Esegui lo script di installazione in PowerShell per registrare la sorgente
WinGet di Shrimply e installare Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Approva la richiesta di autorizzazione amministratore alla prima installazione
con lo stesso account Windows, quindi apri un nuovo terminale per usare
`shrimply`.

Per aggiornare all'ultima build:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Archivio portatile

In alternativa, scarica l'archivio `.zip` per Windows da
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), estrailo ed
esegui `shrimply.exe`.
