# Funktionsweise

`shrimply-project-server` hostet geteilte Shrimply-Projekte, Revisionsverläufe, inhaltsadressierte Medien und Live-Aufnahmesitzungen über gRPC auf Basis von HTTP/2 (Protokoll 6, Standardport `27486`).

- **`GET /v1`** meldet Protokollversion, Build-Version, Git-Revision und Servernamen für Kompatibilitätsprüfungen vor der Anmeldung.
- **LAN-Erkennung** kündigt `_shrimply._tcp.local.` über DNS-SD auf Nicht-Loopback-Adressen an, sofern nicht `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0` gesetzt ist.
- **Speicherung** hält Metadaten, Revisionen und eingebettete Textdateien in einer SQLite-Datenbank und deduplizierte binäre Medien in `<database>.blobs/<sha256>` (fortsetzbare Chunk-Uploads, Byte-Range-Lesezugriffe, geteilte Wellenform-Peaks). **Cache leeren** entfernt lokal heruntergeladene Medien und Ebi-Assets.

## Geteilte Projekte

Wähle beim Erstellen eines Projekts deinen [Projektserver](install.md) unter **Speicherort** aus oder öffne ein bestehendes geteiltes Projekt im Launcher. Mitwirkende behalten unabhängige Abspielköpfe und Auswahlen; nicht überlappende Bearbeitungen werden auf die neueste Revision zusammengeführt, während aktive Bearbeitungen eine Serververbindung erfordern.

Verwende **Speichern unter**, um eine lokale `.shrimp`-Datei und einen zugehörigen `.media`-Ordner zu exportieren (verschiebe immer beide zusammen). Rendere Blender- und Manim-Quellen zu Medien, bevor du sie in ein geteiltes Projekt importierst. Bei Bedarf leitet der Server außerdem geteilte Live-Aufnahmestreams und Remote-Aufnahmen zwischen verbundenen Hosts weiter.

## Versionsverlauf

Jede veröffentlichte Bearbeitung erzeugt eine Revision. Aktualisiere Shrimply und den Projektserver immer gemeinsam. Adressiere ein geteiltes Projekt in der CLI mit `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Lass `--dry-run` weg, um die wiederhergestellte Revision als neuen Stand zu veröffentlichen (`--expected-head` lehnt die Wiederherstellung ab, falls zwischenzeitlich neuere Bearbeitungen eingetroffen sind).

## Projekt-Textdateien

Projekte können Skripte und Textdaten unter Pfaden mit Beachtung der Groß-/Kleinschreibung einbetten (bis zu 512 Dateien, je 256 KiB, insgesamt 2 MiB). Digest-Prüfungen verhindern, dass veraltete Schreibvorgänge gleichzeitige Bearbeitungen überschreiben:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Eingebettete Ebi-Skripte lösen relative Importe innerhalb des Projektdateibaums auf; entfernte HTTP-Assets, die von einem geteilten Ebi-Skript abgerufen werden, werden auf dem Server für alle Mitwirkenden fixiert.
