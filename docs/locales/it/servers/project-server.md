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

I database desktop e i progetti condivisi utilizzano lo stesso grafo della cronologia. Apri **Impostazioni del progetto → Cronologia** nell'editor o **Proprietà → Cronologia** nel launcher. Il grafo mostra tutti i rami, dalla revisione più recente. Ogni punto è una revisione. Segui una linea colorata verso il basso per vedere dove è iniziato un ramo. **HEAD** contrassegna il ramo aperto e una stella contrassegna il ramo predefinito.

Seleziona una revisione per vederne la descrizione e le modifiche rispetto al genitore sotto il grafo. Ogni proprietà modificata mostra insieme il vecchio e il nuovo valore, ad esempio **Larghezza area di lavoro** 1920 → 1080. Seleziona un ramo o un checkpoint nella barra laterale per passare a esso. Fai clic con il tasto destro su una riga o apri il menu **⋮** per lavorare con quella revisione. **Confronta da qui** usa la revisione selezionata come punto di partenza finché non interrompi il confronto.

Usa le frecce per espandere o comprimere le modifiche. Un punto di diramazione rimane visibile anche quando il suo gruppo è compresso. Il grafo mostra le modifiche ereditate una sola volta, sul ramo in cui sono state apportate.

- **Anteprima** apre una copia in sola lettura in una finestra desktop separata.
- **Passa alla versione** apre una copia modificabile di qualsiasi revisione. La prima modifica salvata crea un ramo in corrispondenza di quella revisione. Chiudere senza modificare non crea alcun nuovo ramo.
- Seleziona una revisione per aprire il suo ramo, rinominarlo o scegliere **Imposta come predefinito**. La modifica del ramo predefinito influisce sulle aperture future. Gli editor che stanno già lavorando su un ramo rimangono lì.
- **Crea checkpoint…** assegna a una revisione un titolo e una descrizione facoltativa. Un checkpoint raggruppa tutte le modifiche dal checkpoint precedente, incluso il lavoro dei collaboratori. Le modifiche successive formano un gruppo all'estremità del ramo. Espandi qualsiasi gruppo per confrontare, eseguire il check out o creare un checkpoint su una singola modifica. L'espansione è locale alla tua vista.
- Un checkpoint appare su ogni ramo che include la sua revisione. Ad esempio, aggiungere un checkpoint alla revisione 20 tra i checkpoint alle revisioni 10 e 30 divide il gruppo in 11–20 e 21–30 su una cronologia lineare. Rimuoverlo riunisce i gruppi. Ogni revisione rimane disponibile.

I collaboratori sullo stesso ramo mantengono indicatori di riproduzione e selezioni indipendenti. Shrimply applica automaticamente le modifiche compatibili alla revisione più recente. Se modifiche simultanee entrano in conflitto, **Salva come nuovo ramo** conserva la tua bozza su un ramo separato e lo apre. **Ricarica ramo** chiede conferma prima di sostituire la tua bozza con la versione condivisa. La modifica attiva richiede una connessione al server. Ogni revisione ha al massimo un genitore. Non esiste l'unione tra rami.

- **Salva con nome…** salva la revisione condivisa corrente come nuovo progetto locale `.shrimplydb` o come istantanea `.shrimp`. La cronologia del server rimane sul server. Conserva la cartella `.media` adiacente insieme al file salvato.
- Le scene [Blender](../editor/integrations/blender.md) e [Manim](../editor/integrations/manim.md) sono supportate solo nei progetti desktop locali: eseguono strumenti locali esterni e dipendono da importazioni locali o risorse esterne non incluse sul server. Esegui il rendering in file multimediali prima di aggiungerle a un progetto condiviso.
- **Impostazioni → Cache → Pulisci** rimuove i file multimediali scaricati localmente e le risorse Ebi remote bloccate senza influire sullo spazio di archiviazione del server.

### Cronologia delle versioni da CLI

Aggiorna Shrimply e il server di progetto insieme. Indirizza un progetto condiviso nella CLI con `SERVER_URL#PROJECT_UUID` per seguire il suo ramo predefinito corrente.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Usa il `target` restituito da `checkout` o `branches` come successivo argomento `--project` per rimanere su quel ramo. Un checkout crea ogni volta un nuovo target. Riutilizza lo stesso target per continuare a modificarlo. Usa `project history rename-branch --branch UUID --name NAME` e `project history make-default --branch UUID` con l'ID del ramo ottenuto da `branches`. Ometti `--grouped` per elencare ogni modifica.

Ometti `--dry-run` in `restore` per pubblicare la revisione ripristinata come nuovo head (`--expected-head` interrompe l'operazione se nel frattempo sono state salvate modifiche più recenti).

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

Il container archivia `/data/projects.sqlite` accanto a `/data/projects.sqlite.blobs/`. Per eseguire il bind-mount di directory host invece di un volume con nome, rendile scrivibili da UID/GID `10001` (ad esempio, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) e montale in `/data`. Arresta il server prima di eseguire il backup o spostare entrambi i percorsi insieme.

Aggiorna l'editor e il server insieme per il protocollo di progetto 7. Esegui il backup di entrambi i percorsi prima del primo avvio. L'aggiornamento colloca le revisioni esistenti su **Main**, ne preserva gli ID e trasforma i nomi delle versioni esistenti in checkpoint. Per eseguire il rollback, ripristina insieme il database e i blob precedenti all'aggiornamento.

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
