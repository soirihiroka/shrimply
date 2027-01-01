# CLI

Das [Desktop-CLI-Installationsprogramm](../editor/cli.md) richtet sowohl `ebi` als auch
`shrimply` ein. Du kannst Ebi-Werkzeuge direkt über `ebi` oder über `shrimply ebi` ausführen.
Die eigenständige `ebi`-Programmdatei unterstützt diese Werkzeuge ebenfalls.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Skripte und interaktive Sitzungen

`ebi run FILE` gibt den Wert des letzten Ausdrucks oder eines expliziten
`return` aus. Ein Einstiegspunkt ohne Ergebnis gibt `()` aus. Verwende `ebi run -` für die
Standardeingabe oder `--json` für ein strukturiertes Ergebnis.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

An der Ebi-Eingabeaufforderung kannst du Ausdrücke eingeben oder Funktionen definieren.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

Drücke in der REPL die Tab-Taste, um Ebi-Namen, Member und benannte Argumente zu
vervollständigen. Verwende die Pfeiltasten, um die Zeile zu bearbeiten oder den Sitzungsverlauf
aufzurufen. Offene Blöcke und Aufrufe werden an der Eingabeaufforderung `...` fortgesetzt. Strg-C
löscht die aktuelle Eingabe, `.reset` setzt die Definitionen der Sitzung zurück, und Strg-D oder
`.exit` beendet die Sitzung. Importe und Assets werden für stdin und die REPL relativ zum
aktuellen Verzeichnis und für `ebi run FILE` relativ zum Skriptverzeichnis aufgelöst. Beide
Unterbefehle funktionieren auch unter `shrimply ebi`.

## Unterbefehle

* `lint`: parst und typprüft die Einstiegsdatei sowie deren Importe und meldet
  statische Leistungswarnungen, ohne Daten-Assets zu laden oder Einzelbilder zu erstellen.
* `check`: wertet Werte vollständig aus, validiert visuelle Verträge und erzwingt
  native Geometrieprüfungen.
* `fmt FILE`: gibt den kanonisch formatierten Quelltext aus, ohne ihn auszuwerten. Verwende
  `--check`, um mit Exit-Code 1 zu beenden, falls Änderungen erforderlich sind, `--write` für eine
  atomare Aktualisierung direkt in der Datei oder `-` für stdin. Layout-Flags: `--indent-width 2`,
  `--line-width 80`, `--tabs`. Kombiniere `lint`/`check --check-format`
  mit `--deny-warnings`, um die Formatierung zu erzwingen (Code `F101`).
* `duration`: berechnet die exakte Dauer auf der Zeitleiste ohne Rendering. Meldet
  `forever` (samt endlichem Präfix) für explizit unbegrenzte Animationen.
* `inspect`: exportiert Quellabhängigkeiten, reflektierte Eingaben, aufgelöste Typen
  und Symbole, das zeitliche Layout, Verifikationsnachweise sowie Diagnosen als JSON.
* `render` / `pages` / `video` / `watch`: Rendere einen einzelnen Frame (`--time`, `--frame` oder 1-basiertes `--page`), rendere jede Präsentationsseite in ein Ausgabeverzeichnis (`pages --output DIR`), exportiere H.264-MP4-Video oder überwache Dateisystemänderungen für automatisches Neurendern. Der Videoexport erfordert für unbegrenzte Szenen eine endliche `--duration`.
* `profile`: misst die Vorbereitung sowie kalte und warme Frame-Durchläufe ohne
  Rasterisierung oder PNG-Kodierung.

Die Desktop-Installation sendet GPU-Einzelbilder über `ebi video` oder `shrimply ebi video` an
den H.264-Encoder der Plattform. Die separat erstellte eigenständige ausführbare Datei
akzeptiert `--ffmpeg PATH` und streamt RGBA an die ausgewählte FFmpeg-Programmdatei.

## Reflektierte Eingaben überschreiben

Übergib typisierte JSON-Werte mit `--set` an `reflect(...)`-Eingaben. Speichere dieses Beispiel als `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Standardwerte, Flags und Exit-Codes

* Standardwerte: `1920×1080`, `30` FPS und `96` DPI (überschreibbar mit
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` gibt phasenbezogenen JSON-Fortschritt auf stderr aus, ohne stdout zu
  verändern.
* `--warn-operations N` und `--warn-prepare-ms N` passen Warnschwellenwerte an
  (keine Ausführungslimits).
* Exit-Status: `0` bei Erfolg, `1` bei Validierungs-/Auswertungsfehlern oder
  durch `--deny-warnings` abgelehnten Warnungen, `2` bei ungültigen Argumenten.
