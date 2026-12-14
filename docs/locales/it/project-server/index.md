# Come funziona

`shrimply-project-server` ospita progetti Shrimply condivisi, cronologia delle revisioni, file multimediali indirizzati per contenuto e sessioni di acquisizione dal vivo su gRPC tramite HTTP/2 (protocollo 6, porta predefinita `27486`).

- **`GET /v1`** riporta la versione del protocollo, la versione della build, la revisione Git e il nome del server per i controlli di compatibilità prima dell'accesso.
- **Rilevamento LAN** annuncia `_shrimply._tcp.local.` tramite DNS-SD sugli indirizzi non loopback, a meno che `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Archiviazione** conserva metadati, revisioni e file di testo incorporati in un unico database SQLite e i file multimediali binari deduplicati in `<database>.blobs/<sha256>` (caricamenti suddivisi in blocchi riprendibili, letture per intervalli di byte, picchi della forma d'onda condivisi). **Svuota cache** rimuove i file multimediali scaricati localmente e le risorse Ebi.

## Progetti condivisi

Seleziona il tuo [server di progetto](install.md) sotto **Posizione** quando crei un progetto, oppure apri un progetto condiviso esistente dal launcher. I collaboratori mantengono testine di riproduzione e selezioni indipendenti; le modifiche non sovrapposte vengono unite sull'ultima revisione, mentre le modifiche attive richiedono una connessione al server.

Usa **Salva con nome** per esportare un file locale `.shrimp` e la cartella adiacente `.media` (spostali sempre insieme). Esegui il rendering dei sorgenti Blender e Manim in file multimediali prima di importarli in un progetto condiviso. Il server inoltre inoltra su richiesta flussi condivisi di acquisizione dal vivo e registrazioni remote tra gli host connessi.

## Cronologia delle versioni

Ogni modifica pubblicata crea una revisione. Aggiorna Shrimply e il server di progetto insieme. Fai riferimento a un progetto condiviso nella CLI con `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Ometti `--dry-run` per pubblicare la revisione ripristinata come nuova head (`--expected-head` rifiuta il ripristino se nel frattempo sono arrivate modifiche più recenti).

## File di testo del progetto

I progetti possono incorporare script e dati di testo in percorsi che distinguono tra maiuscole e minuscole (fino a 512 file, 256 KiB ciascuno, 2 MiB in totale). I controlli del digest impediscono a scritture obsolete di sovrascrivere modifiche concorrenti:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Gli script Ebi incorporati risolvono le importazioni relative all'interno dell'albero dei file del progetto; le risorse HTTP remote recuperate da uno script Ebi condiviso vengono fissate sul server per tutti i collaboratori.
