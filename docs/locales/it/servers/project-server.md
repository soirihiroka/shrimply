# Server di progetti

Ospita progetti condivisi di Shrimply, cronologia delle revisioni, file
multimediali sincronizzati e sessioni di acquisizione dal vivo su una macchina
locale o remota (porta predefinita `27486`).

## Esecuzione con Docker Compose

Crea `project-server.env` con le credenziali (questo account accede a tutti i
progetti sul server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Salva `compose.yaml` accanto a `project-server.env` e avvia il container con
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Questo si mette in ascolto su `127.0.0.1:27486` per l’accesso locale o tramite
reverse proxy. Per l’accesso LAN diretto con rilevamento automatico DNS-SD,
sostituisci `ports` con `network_mode: host` e imposta
`SHRIMPLY_PROJECT_SERVER_NAME` affinché Docker non annunci l’ID del container.

## Connessione a Shrimply

1. Apri **Impostazioni → Server → Server di progetto**, aggiungi l’URL del
   server (ad esempio `http://127.0.0.1:27486`) e accedi, oppure esegui
   `shrimply project login` dalla [CLI](../editor/cli.md). I nomi host nudi
   provano prima HTTPS e poi HTTP sulla porta `27486`.
2. Scegli il server sotto **Posizione** quando crei un nuovo progetto, oppure
   apri un progetto condiviso esistente dal launcher.

Dietro un reverse proxy, termina HTTPS e inoltra `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` e
`/shrimply.project.v4.ProjectService/*` su HTTP/2 in chiaro, rimuovendo
eventuali prefissi di percorso URL.

## Progetti condivisi e cronologia delle versioni

I collaboratori mantengono testine di riproduzione e selezioni indipendenti. Le
modifiche non sovrapposte si uniscono automaticamente sull’ultima revisione;
l’editing attivo richiede una connessione al server.

- Usa **Salva con nome** per esportare un file `.shrimp` autonomo insieme alla
  sua cartella `.media` adiacente (spostali entrambi insieme).
- Esegui il rendering delle scene di [Blender](../editor/integrations/blender.md)
  e [Manim](../editor/integrations/manim.md) in file multimediali prima di
  aggiungerle a un progetto condiviso.
- **Impostazioni → Cache → Svuota** rimuove i file multimediali scaricati in
  locale e le risorse Ebi remote fissate senza influire sull’archiviazione del
  server.

### Cronologia delle versioni da CLI

Aggiorna insieme Shrimply e il server di progetti. Indica un progetto condiviso
nella CLI con `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Ometti `--dry-run` per pubblicare la revisione ripristinata come nuova testa
(`--expected-head` interrompe l’operazione se nel frattempo sono arrivate
modifiche più recenti).

### File di testo incorporati nel progetto

I progetti possono incorporare script e dati testuali in percorsi sensibili
alle maiuscole/minuscole:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Gli script Ebi incorporati risolvono le importazioni relative nell’albero dei
file del progetto, e le risorse HTTP remote recuperate da uno script Ebi
condiviso vengono fissate sul server per tutti i collaboratori.

## Archiviazione, configurazione e aggiornamenti

Il container salva `/data/projects.sqlite` accanto a
`/data/projects.sqlite.blobs/`. Per montare in bind directory dell’host invece
di un volume nominato, rendile scrivibili da UID/GID `10001` (ad esempio,
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) e montale su
`/data`. Arresta il server prima di eseguire il backup o spostare insieme
entrambi i percorsi.

### Variabili d’ambiente e CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` ha come valore predefinito `0.0.0.0:27486`; `DATABASE_PATH` ha
come valore predefinito `/data/projects.sqlite` in Docker (`--version` e
`--build-info` stampano i metadati di versione ed escono).

| Variabile | Obbligatoria | Predefinito | Descrizione |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Sì | Nessuno | Nome utente di accesso (non vuoto, senza `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Sì | Nessuno | Password di accesso (non vuota). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | Nome host | Nome visualizzato per catalogo e rilevamento LAN (max 80 caratteri). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | Attivo (non loopback) | Imposta `0` per disattivare il DNS-SD in LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Disattivo | Percorso socket Unix di `packaging/project-server-maintenance.py` per riavvio/aggiornamento remoto. |
| `SHRIMPLY_BUILD_GIT_HASH` | No | Nessuno | SHA del commit di 40 caratteri richiesto per verificare la manutenzione remota. |

### Riavvio e aggiornamento remoti

Su un host Linux con Docker Compose, esegui il gestore di manutenzione accanto
a Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Monta in bind `./project-server-maintenance:/maintenance` nel container (monta
la directory, non il file socket stesso), imposta
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` e
inoltra `/shrimply.project.maintenance.v1.ProjectMaintenance/*` se usi un
reverse proxy.

| Opzione | Predefinito | Descrizione |
| --- | --- | --- |
| `--compose-file` | Obbligatoria | Percorso di `compose.yaml`. |
| `--socket` | Obbligatoria | Percorso sull’host del socket Unix. |
| `--service` | `shrimply-project-server` | Nome del servizio Compose. |
| `--server-uid` | `10001` | UID dell’host autorizzato a connettersi al socket. |
| `--pull` | Disattivo | Controlla il registro ogni 5 min per aggiornamenti (altrimenti controlla l’immagine locale ogni 15 s per i riavvii). |
