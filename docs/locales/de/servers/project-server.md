# Projektserver

Hosten Sie geteilte Shrimply-Projekte, den Revisionsverlauf, synchronisierte
Medien und Live-Aufnahmesitzungen auf einem lokalen oder entfernten Rechner
(Standardport `27486`).

## Mit Docker Compose ausführen

Erstellen Sie `project-server.env` mit Zugangsdaten (dieses Konto hat Zugriff
auf alle Projekte auf dem Server):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Speichern Sie `compose.yaml` neben `project-server.env` und starten Sie den
Container mit `docker compose up -d`:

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

Dies bindet an `127.0.0.1:27486` für lokalen Zugriff oder einen Reverse-Proxy.
Für direkten LAN-Zugriff mit automatischer DNS-SD-Erkennung ersetzen Sie `ports`
durch `network_mode: host` und setzen `SHRIMPLY_PROJECT_SERVER_NAME`, damit
Docker nicht die Container-ID ankündigt.

## Shrimply verbinden

1. Öffnen Sie **Einstellungen → Server → Projektserver**, fügen Sie die
   Server-URL hinzu (z. B. `http://127.0.0.1:27486`) und melden Sie sich an,
   oder führen Sie `shrimply project login` über die [CLI](../editor/cli.md)
   aus. Reine Hostnamen versuchen zuerst HTTPS und danach HTTP auf Port `27486`.
2. Wählen Sie beim Erstellen eines neuen Projekts den Server unter
   **Speicherort** aus oder öffnen Sie ein bestehendes geteiltes Projekt im
   Launcher.

Hinter einem Reverse-Proxy terminieren Sie HTTPS und leiten `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` sowie
`/shrimply.project.v4.ProjectService/*` über unverschlüsseltes HTTP/2 weiter,
wobei ein eventuell vorhandenes URL-Pfadpräfix entfernt wird.

## Geteilte Projekte und Versionsverlauf

Mitwirkende behalten unabhängige Abspielköpfe und Auswahlen. Nicht überlappende
Bearbeitungen werden automatisch auf die neueste Revision zusammengeführt; für
aktives Bearbeiten ist eine Serververbindung erforderlich.

- Verwenden Sie **Speichern unter**, um eine eigenständige `.shrimp`-Datei samt
  zugehörigem `.media`-Ordner zu exportieren (beides zusammen verschieben).
- Rendern Sie [Blender](../editor/integrations/blender.md)- und
  [Manim](../editor/integrations/manim.md)-Szenen in Mediendateien, bevor Sie
  sie zu einem geteilten Projekt hinzufügen.
- **Einstellungen → Cache → Leeren** entfernt lokal heruntergeladene Medien und
  fixierte entfernte Ebi-Assets, ohne den Serverspeicher zu beeinflussen.

### Versionsverlauf per CLI

Aktualisieren Sie Shrimply und den Projektserver immer gemeinsam. Adressieren
Sie ein geteiltes Projekt in der CLI über `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Lassen Sie `--dry-run` weg, um die wiederhergestellte Revision als neuen Stand
zu veröffentlichen (`--expected-head` bricht ab, falls zwischenzeitlich neuere
Änderungen eingegangen sind).

### Eingebettete Projekt-Textdateien

Projekte können Skripte und Textdaten unter Pfaden mit Beachtung von Groß- und
Kleinschreibung einbetten:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Eingebettete Ebi-Skripte lösen relative Importe innerhalb des
Projekt-Dateibaums auf, und entfernte HTTP-Assets, die von einem geteilten
Ebi-Skript abgerufen werden, werden für alle Mitwirkenden auf dem Server fixiert.

## Speicher, Konfiguration und Upgrades

Der Container speichert `/data/projects.sqlite` neben
`/data/projects.sqlite.blobs/`. Um statt eines benannten Volumes
Host-Verzeichnisse einzubinden, machen Sie diese für UID/GID `10001`
beschreibbar (z. B. `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`)
und binden Sie sie unter `/data` ein. Stoppen Sie den Server, bevor Sie beide
Pfade gemeinsam sichern oder verschieben.

### Umgebungsvariablen und CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` ist standardmäßig `0.0.0.0:27486`; `DATABASE_PATH` ist in
Docker standardmäßig `/data/projects.sqlite` (`--version` und `--build-info`
geben Versionsmetadaten aus und beenden sich).

| Variable | Erforderlich | Standard | Beschreibung |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Ja | Keiner | Benutzername für die Anmeldung (nicht leer, kein `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Ja | Keiner | Passwort für die Anmeldung (nicht leer). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Nein | Hostname | Anzeigename für Katalog und LAN-Erkennung (max. 80 Zeichen). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Nein | Ein (nicht Loopback) | Auf `0` setzen, um LAN-DNS-SD (`_shrimply._tcp.local.`) zu deaktivieren. |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Nein | Aus | Unix-Socket-Pfad von `packaging/project-server-maintenance.py` für Neustart/Upgrade aus der Ferne. |
| `SHRIMPLY_BUILD_GIT_HASH` | Nein | Keiner | 40-stelliger Commit-SHA für die Verifizierung der Fernwartung. |

### Fern-Neustart und Upgrade

Starten Sie auf einem Linux-Docker-Compose-Host den Wartungsmanager neben
Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Binden Sie `./project-server-maintenance:/maintenance` in den Container ein
(das Verzeichnis mounten, nicht die Socket-Datei selbst), setzen Sie
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` und
leiten Sie `/shrimply.project.maintenance.v1.ProjectMaintenance/*` weiter,
falls ein Reverse-Proxy verwendet wird.

| Option | Standard | Beschreibung |
| --- | --- | --- |
| `--compose-file` | Erforderlich | Pfad zu `compose.yaml`. |
| `--socket` | Erforderlich | Host-Pfad für den Unix-Socket. |
| `--service` | `shrimply-project-server` | Compose-Dienstname. |
| `--server-uid` | `10001` | Host-UID, die sich mit dem Socket verbinden darf. |
| `--pull` | Aus | Prüft die Registry alle 5 Min. auf Upgrades (andernfalls wird das lokale Image alle 15 s auf Neustarts geprüft). |
