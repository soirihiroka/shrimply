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

Beide Befehle geben ein `target` zurück, das du an `--project` übergeben oder über `SHRIMPLY_PROJECT` festlegen kannst (ein lokaler `.shrimp`-Pfad oder `SERVER_URL#PROJECT_UUID`). Setze `SHRIMPLY_CLIP` auf eine Clip-UUID aus `clips list`, um das Wiederholen des Clip-Ziels zu vermeiden. Explizite Flags überschreiben Umgebungsvorgaben.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Ein Projekt rendern

Rendere ein `.shrimp`-Projekt, ohne den Editor zu öffnen (falls eine aktive Sitzung existiert, verwendet das Rendering deren aktuellen Schnappschuss):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Importiere [externe Zeitleisten](interchange.md) und speichere sie zuerst als `.shrimp` im Editor. Blender- und Manim-Quellen müssen bereits unter **Einstellungen → Vertrauenswürdige Quellen** genehmigt sein.

## Wiedergabe-Benchmark

- `shrimply player performance --project project.shrimp` liest gleitende Durchschnitts-, P95- und P99-Zeiten (in Nanosekunden) aus einer geöffneten Editorsitzung aus.
- `shrimply player benchmark --project project.shrimp --frames 120` führt Headless-Cold- und Warm-Durchläufe auf dem nativen Vorschau-Worker aus und meldet Durchsatz, Latenzen und Profiling pro Phase.
