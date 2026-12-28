# CLI

Wähle auf dem Desktop **Installieren** unter **Einstellungen → Integrationen → Befehlszeile**, um `shrimply` und `ebi` zu deinem `PATH` hinzuzufügen (öffne danach dein Terminal neu). Der `ebi`-Link führt die [Ebi-CLI](../ebi/cli.md) über dieselbe ausführbare Datei aus.

## Einen Befehl finden

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Verwende `--project PATH`, um ein Projekt auszuwählen, und `--dry-run`, um unterstützte Bearbeitungen vorab anzuzeigen.

## Projekte und aktive Sitzungen

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Beide Befehle geben ein `target` zurück, das du an `--project` übergeben oder über `SHRIMPLY_PROJECT` festlegen kannst (ein lokaler `.shrimplydb`-Pfad oder `SERVER_URL#PROJECT_UUID`). Setze `SHRIMPLY_CLIP` auf eine Clip-UUID aus `clips list`, um das Clip-Ziel nicht wiederholen zu müssen. Explizite Flags überschreiben Umgebungsvariablen.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Wähle für ein neues Desktop-Projekt einen ungenutzten Datenbankpfad. Öffne eine vorhandene `.shrimp`-Momentaufnahme, um eine neue Kopie zu importieren. Lasse `--destination` weg, um einen ungenutzten Dateinamen neben der Momentaufnahme zu verwenden.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Verwende das zurückgegebene `target` als nächstes `--project`-Argument, um diesen Checkout zu bearbeiten. Ein reiner Datenbankpfad folgt dem Standard-Branch. Lokale und geteilte Projekte verwenden dieselben [Verlaufsbefehle](../servers/project-server.md#cli-version-history).

## Ein Projekt rendern

Rendere ein `.shrimplydb`-Projekt, ohne den Editor zu öffnen (falls eine aktive Sitzung existiert, verwendet das Rendern deren aktuelle Momentaufnahme):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Importiere [externe Zeitleisten](interchange.md) und speichere sie zuerst im Editor als `.shrimplydb`. Blender- und Manim-Quellen müssen bereits unter **Einstellungen → Vertrauenswürdige Quellen** genehmigt sein.

## Wiedergabe-Benchmark

- `shrimply player performance --project project.shrimplydb` liest gleitende Durchschnitts-/P95-/P99-Zeiten (in Nanosekunden) aus einer geöffneten Editor-Sitzung aus.
- `shrimply player benchmark --project project.shrimplydb --frames 120` misst allein den Vorschau-Worker. Es werden Durchsatz, Latenzen und Profiling pro Phase gemeldet. Füge `--replays 1` hinzu für eine erste Wiedergabe und eine Wiederholung mit der Projekt-Bildrate vor den Durchsatzdurchläufen. Verwende `--preview-extent '[1280,720]'`, um die Vorschaubegrenzung des Workers festzulegen.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` öffnet ein separates Editor-Fenster, spielt die ersten 120 Frames zweimal ab, schließt das Fenster wieder und gibt das Ergebnis aus. Der Editor verwendet seine tatsächliche Vorschaugröße.

Beide Benchmark-Modi lesen das gespeicherte Projekt. Verwende `--dry-run`, um die Anfrage ohne Start der Wiedergabe zu validieren, und `--if-revision REVISION`, um eine bestimmte Inhaltsrevision vorauszusetzen.

Halte das Benchmark-Fenster sichtbar und verändere weder Transportsteuerung noch Fenstergröße. Der Editor-Modus erfordert eine lokale Datenbank oder ein geteiltes Projekt. Der Editor spielt mit seinen üblichen Audio-, Zeitleisten- und Vorschaueinstellungen ab. Ein Durchlauf meldet die angeforderte Vorschaubegrenzung in Pixeln sowie die Texturabmessungen jedes dargestellten Bildes. Unbegrenztes Vorschaurendering hat eine Null-Ausdehnung.

Jeder Eintrag in `presentations` entspricht einem geplanten Projekt-Frame. Er protokolliert Anfrage-, Worker-Abschluss- und Fenster-Präsentationszeiten relativ zum Wiedergabestart. Präsentation bedeutet, dass der Editor den Fensterpuffer an den Compositor übergeben hat. Der physische Display-Scanout wird dabei nicht gemessen.

- `latency_ns` misst von der geplanten Frame-Grenze auf der Wiedergabe-Uhr bis zur Präsentation, mit der tatsächlichen Anfragedauer als Untergrenze.
- `missed_frames` umfasst verspätete, übersprungene und nicht dargestellte Frames. `max_consecutive_misses` gibt die längste Serie an.
- `p95_ns` bewertet den gesamten Durchlauf. Eine fehlende Präsentation rangiert hinter jeder gemessenen Latenz. Fällt das 95. Perzentil dadurch auf fehlende Frames, ist das Ergebnis null.
- `p95_delivery_interval_ns` misst Abstände zwischen aufeinanderfolgenden dargestellten Bildern. Die Zeitzeilen in `profile` decken nur die jüngsten Messwerte ab.
