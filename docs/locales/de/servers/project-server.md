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

Desktop-Datenbanken und geteilte Projekte verwenden denselben Verlaufsgraphen. Öffne **Projekteinstellungen → Verlauf** im Editor oder **Eigenschaften → Verlauf** im Launcher. Der Graph zeigt alle Branches, die neueste Revision zuerst. Jeder Punkt ist eine Revision. Folge einer farbigen Linie nach unten, um zu sehen, wo ein Branch begann. **HEAD** markiert den geöffneten Branch und ein Stern markiert den Standard-Branch.

Wähle eine Revision aus, um unterhalb des Graphen ihre Beschreibung und die Änderungen seit dem Vorgänger anzuzeigen. Jede bearbeitete Eigenschaft zeigt den alten und neuen Wert nebeneinander an, zum Beispiel **Leinwandbreite** 1920 → 1080. Wähle einen Branch oder Checkpoint in der Seitenleiste, um dorthin zu springen. Klicke mit der rechten Maustaste auf eine Zeile oder öffne das **⋮**-Menü, um mit dieser Revision zu arbeiten. **Ab hier vergleichen** verwendet die ausgewählte Revision als Ausgangspunkt, bis du den Vergleich beendest.

Verwende die Pfeile, um Bearbeitungen auf- oder zuzuklappen. Ein Verzweigungspunkt bleibt sichtbar, auch wenn seine Gruppe zugeklappt ist. Der Graph zeigt geerbte Bearbeitungen einmalig auf dem Branch an, auf dem sie vorgenommen wurden.

- **Vorschau** öffnet eine schreibgeschützte Kopie in einem separaten Desktop-Fenster.
- **Zu dieser Version wechseln** öffnet eine bearbeitbare Kopie einer beliebigen Revision. Die erste gespeicherte Änderung erstellt einen Branch an dieser Revision. Beim Schließen ohne Bearbeitung entsteht kein neuer Branch.
- Wähle eine Revision aus, um ihren Branch zu öffnen, ihn umzubenennen oder **Als Standard festlegen** auszuführen. Das Ändern des Standards wirkt sich auf künftige Öffnungen aus. Editoren, die bereits an einem Branch arbeiten, bleiben dort.
- **Checkpoint erstellen…** versieht eine Revision mit einem Titel und einer optionalen Beschreibung. Ein Checkpoint gruppiert alle Bearbeitungen seit dem vorherigen Checkpoint, einschließlich der Arbeit von Mitwirkenden. Spätere Bearbeitungen bilden eine Gruppe an der Branch-Spitze. Klappe eine beliebige Gruppe auf, um einzelne Bearbeitungen zu vergleichen, auszuchecken oder dort einen Checkpoint zu erstellen. Das Aufklappen gilt nur lokal für deine Ansicht.
- Ein Checkpoint erscheint auf jedem Branch, der seine Revision enthält. Fügst du beispielsweise bei Revision 20 einen Checkpoint zwischen Checkpoints bei Revision 10 und 30 hinzu, teilt dies die Gruppe bei einem linearen Verlauf in 11–20 und 21–30. Durch Entfernen werden die Gruppen wieder vereint. Jede Revision bleibt verfügbar.

Mitwirkende auf demselben Branch behalten unabhängige Abspielköpfe und Auswahlen. Shrimply wendet kompatible Bearbeitungen automatisch auf die neueste Revision an. Bei Konflikten zwischen gleichzeitigen Bearbeitungen sichert **Als neuen Branch speichern** deinen Entwurf auf einem separaten Branch und öffnet ihn. **Branch neu laden** bittet um Bestätigung, bevor dein Entwurf durch die geteilte Version ersetzt wird. Aktives Bearbeiten erfordert eine Serververbindung. Jede Revision hat höchstens einen Vorgänger. Ein Branch-übergreifendes Zusammenführen gibt es nicht.

- **Speichern unter…** speichert die aktuelle geteilte Revision als neues lokales `.shrimplydb`-Projekt oder als `.shrimp`-Momentaufnahme. Der Serververlauf bleibt auf dem Server. Bewahre den benachbarten `.media`-Ordner zusammen mit der gespeicherten Datei auf.
- [Blender](../editor/integrations/blender.md)- und [Manim](../editor/integrations/manim.md)-Szenen werden nur in lokalen Desktop-Projekten unterstützt – sie führen externe lokale Tools aus und greifen auf lokale Importe oder externe Assets zu, die nicht auf dem Server gebündelt sind. Rendere sie als Mediendateien, bevor du sie einem geteilten Projekt hinzufügst.
- **Einstellungen → Cache → Leeren** entfernt lokal heruntergeladene Medien und angepinnte entfernte Ebi-Assets, ohne den Serverspeicher zu beeinflussen.

### Versionsverlauf per CLI

Aktualisiere Shrimply und den Projektserver gemeinsam. Sprich ein geteiltes Projekt in der CLI mit `SERVER_URL#PROJECT_UUID` an, um seinem aktuellen Standard-Branch zu folgen.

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

Verwende das zurückgegebene `target` aus `checkout` oder `branches` als nächstes `--project`-Argument, um auf diesem Branch zu bleiben. Ein Checkout erstellt jedes Mal ein neues Ziel. Verwende dasselbe Ziel weiter, um es weiterzubearbeiten. Nutze `project history rename-branch --branch UUID --name NAME` und `project history make-default --branch UUID` mit der Branch-ID aus `branches`. Lasse `--grouped` weg, um jede einzelne Bearbeitung aufzulisten.

Lasse `--dry-run` bei `restore` weg, um die wiederhergestellte Revision als neuen Head zu veröffentlichen (`--expected-head` bricht ab, falls in der Zwischenzeit neuere Bearbeitungen eingetroffen sind).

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

Der Container speichert `/data/projects.sqlite` zusammen mit `/data/projects.sqlite.blobs/`. Wenn du Host-Verzeichnisse statt eines benannten Volumes per Bind-Mount einbindest, mache sie für UID/GID `10001` beschreibbar (zum Beispiel `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) und binde sie unter `/data` ein. Stoppe den Server, bevor du beide Pfade gemeinsam sicherst oder verschiebst.

Aktualisiere Editor und Server gemeinsam auf Projektprotokoll 7. Sichere beide Pfade vor dem ersten Start. Das Upgrade platziert bestehende Revisionen auf **Main**, behält ihre IDs bei und wandelt bestehende Versionsnamen in Checkpoints um. Für ein Rollback stelle die Datenbank und die Blobs von vor dem Upgrade gemeinsam wieder her.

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
