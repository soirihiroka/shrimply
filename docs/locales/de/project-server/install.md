# Installation des Projektservers

## Mit Docker ausführen

Erstelle `project-server.env` mit den Zugangsdaten (dieses Konto greift auf alle Projekte auf dem Server zu):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Speichere `compose.yaml` neben `project-server.env` und starte den Dienst mit `docker compose up -d`:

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

Dies bindet an `127.0.0.1:27486` für die lokale Nutzung oder einen Reverse-Proxy. Für direkten LAN-Zugriff mit DNS-SD-Erkennung ersetze `ports` durch `network_mode: host` und setze `SHRIMPLY_PROJECT_SERVER_NAME`, damit Docker nicht die Container-ID meldet.

## Speicher

Der Server speichert `/data/projects.sqlite` (Metadaten und eingebetteter Text) neben `/data/projects.sqlite.blobs/` (inhaltsadressierte Medien, abgeleitet durch Anhängen von `.blobs` an den Datenbankpfad).

Um Host-Verzeichnisse anstelle eines benannten Volumes per Bind-Mount einzuhängen, mache sie für die Container-UID/GID `10001` beschreibbar (z. B. `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) und hänge sie unter `/data` ein (sowie optional eine zweite Festplatte unter `/data/projects.sqlite.blobs`). Stoppe den Server, bevor du beide Pfade zusammen sicherst oder verschiebst.

## Konfiguration

### Umgebungsvariablen

| Variable | Erforderlich | Standard | Beschreibung |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Ja | — | Anmelde-Benutzername (nicht leer, kein `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Ja | — | Anmelde-Passwort (nicht leer). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Nein | Hostname | Anzeigename für `GET /v1`, Katalog und LAN-Erkennung (max. 80 Zeichen). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Nein | Ein (Nicht-Loopback) | Auf `0` setzen, um LAN-DNS-SD (`_shrimply._tcp.local.`) zu deaktivieren. |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Nein | Aus | Unix-Socket-Pfad von `packaging/project-server-maintenance.py` für Neustart/Upgrade per Fernzugriff. |
| `SHRIMPLY_BUILD_GIT_HASH` | Nein | — | 40-stelliger Commit-SHA, gemeldet von `GET /v1` und `--build-info` (erforderlich für Fernwartung). |

### CLI-Argumente

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` verwendet standardmäßig `0.0.0.0:27486`.
- `DATABASE_PATH` verwendet unter Docker standardmäßig `/data/projects.sqlite`.
- `--version` und `--build-info` geben Versions-/Protokollmetadaten aus und beenden das Programm.

## Von Shrimply aus verbinden

1. Füge die Server-URL (z. B. `http://127.0.0.1:27486`) unter **Einstellungen → Server → Projektserver** hinzu und melde dich an (oder nutze `shrimply project login`). Bei bloßen Hostnamen wird zuerst HTTPS und danach HTTP auf Port `27486` versucht.
2. [Erstelle oder öffne ein geteiltes Projekt](index.md#shared-projects) über den Launcher.

Hinter einem Reverse-Proxy terminiere HTTPS und leite `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` und `/shrimply.project.v4.ProjectService/*` über unverschlüsseltes HTTP/2 weiter (wobei ein eventuelles URL-Pfadpräfix entfernt wird).

## Neustart und Upgrade per Fernzugriff

Führe auf einem Linux-Docker-Compose-Host den Wartungsmanager aus:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Binde `./project-server-maintenance:/maintenance` als Bind-Mount in den Container ein (nicht die Socket-Datei selbst), setze `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` und leite `/shrimply.project.maintenance.v1.ProjectMaintenance/*` weiter, sofern ein Reverse-Proxy verwendet wird.

| Option | Standard | Beschreibung |
| --- | --- | --- |
| `--compose-file` | Erforderlich | Pfad zur `compose.yaml`. |
| `--socket` | Erforderlich | Host-Pfad für den Unix-Socket. |
| `--service` | `shrimply-project-server` | Name des Compose-Dienstes. |
| `--server-uid` | `10001` | Host-UID, die sich mit dem Socket verbinden darf. |
| `--pull` | Aus | Prüft alle 5 Min. die Registry auf Upgrades (andernfalls wird alle 15 s das lokale Image auf Neustarts geprüft). |
