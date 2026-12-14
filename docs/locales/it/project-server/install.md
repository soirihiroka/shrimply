# Installazione del server di progetto

## Esecuzione con Docker

Crea `project-server.env` con le credenziali (questo account accede a tutti i progetti sul server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Salva `compose.yaml` accanto a `project-server.env` e avvialo con `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

Questo associa il servizio a `127.0.0.1:27486` per uso locale o dietro un reverse proxy. Per l'accesso LAN diretto con rilevamento DNS-SD, sostituisci `ports` con `network_mode: host` e imposta `SHRIMPLY_PROJECT_SERVER_NAME` affinché Docker non riporti l'ID del container.

## Archiviazione

Il server archivia `/data/projects.sqlite` (metadati e testo incorporato) insieme a `/data/projects.sqlite.blobs/` (file multimediali indirizzati per contenuto, ottenuto aggiungendo `.blobs` al percorso del database).

Per eseguire il bind-mount di directory dell'host invece di un volume con nome, rendile scrivibili dall'UID/GID `10001` del container (es. `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) e montale su `/data` (e facoltativamente un secondo disco su `/data/projects.sqlite.blobs`). Arresta il server prima di eseguire il backup o spostare entrambi i percorsi insieme.

## Configurazione

### Variabili d'ambiente

| Variabile | Obbligatoria | Predefinita | Descrizione |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Sì | — | Nome utente per l'accesso (non vuoto, senza `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Sì | — | Password per l'accesso (non vuota). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | Hostname | Nome visualizzato per `GET /v1`, catalogo e rilevamento LAN (max 80 caratteri). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | Attivo (non loopback) | Imposta a `0` per disabilitare il DNS-SD LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Disattivato | Percorso del socket Unix da `packaging/project-server-maintenance.py` per riavvio/aggiornamento remoto. |
| `SHRIMPLY_BUILD_GIT_HASH` | No | — | SHA di commit a 40 caratteri riportato da `GET /v1` e `--build-info` (richiesto per la manutenzione remota). |

### Argomenti della CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` ha come valore predefinito `0.0.0.0:27486`.
- `DATABASE_PATH` ha come valore predefinito `/data/projects.sqlite` in Docker.
- `--version` e `--build-info` stampano i metadati di versione/protocollo ed escono.

## Connessione da Shrimply

1. Aggiungi l'URL del server (es. `http://127.0.0.1:27486`) in **Impostazioni → Server → Server di progetto** ed effettua l'accesso (oppure usa `shrimply project login`). I nomi host privi di schema provano prima HTTPS, poi HTTP sulla porta `27486`.
2. [Crea o apri un progetto condiviso](index.md#shared-projects) dal launcher.

Dietro un reverse proxy, termina HTTPS e inoltra `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` e `/shrimply.project.v4.ProjectService/*` su HTTP/2 in chiaro (rimuovendo eventuale prefisso del percorso URL).

## Riavvio e aggiornamento remoti

Su un host Linux Docker Compose, avvia il gestore della manutenzione:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Esegui il bind-mount di `./project-server-maintenance:/maintenance` nel container (non il file socket stesso), imposta `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` e inoltra `/shrimply.project.maintenance.v1.ProjectMaintenance/*` se usi un reverse proxy.

| Opzione | Predefinita | Descrizione |
| --- | --- | --- |
| `--compose-file` | Obbligatoria | Percorso di `compose.yaml`. |
| `--socket` | Obbligatoria | Percorso sull'host per il socket Unix. |
| `--service` | `shrimply-project-server` | Nome del servizio Compose. |
| `--server-uid` | `10001` | UID dell'host autorizzato a connettersi al socket. |
| `--pull` | Disattivato | Interroga il registry ogni 5 min per gli aggiornamenti (altrimenti controlla l'immagine locale ogni 15 s per i riavvii). |
